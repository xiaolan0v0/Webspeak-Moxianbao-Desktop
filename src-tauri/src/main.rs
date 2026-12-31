#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod keys;
#[cfg(all(test, windows))]
mod native_test;
#[cfg(windows)]
mod wheel;

use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::NewWindowResponse,
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

const MAIN: &str = "main";

fn local_page(url: &Url, page: &str) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str() == Some("tauri.localhost")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (url.path() == page || (page == "/index.html" && url.path() == "/"))
}

fn writable(dir: &Path) -> io::Result<()> {
    // Test the process's effective access to the folder actually used by WebView2.
    let profile = dir.join("EBWebView");
    fs::create_dir_all(&profile)?;
    let probe = profile.join(format!(".mxb-probe-{}", std::process::id()));
    drop(fs::File::create_new(&probe)?);
    fs::remove_file(probe)
}

struct Profile(PathBuf);

fn create_main(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let portable = std::env::current_exe()?.with_file_name("WebspeakData");
    let mut candidates = Vec::new();
    if let Ok(default) = app.path().app_local_data_dir() {
        candidates.push(default);
    }
    candidates.push(portable);
    let mut failures = Vec::new();
    for path in candidates {
        if let Err(err) = writable(&path) {
            failures.push(format!("{}: {err}", path.display()));
            continue;
        }
        let result = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
            .data_directory(path.clone())
            .title(format!(
                "{}  {}",
                app.package_info().name,
                app.package_info().version
            ))
            .inner_size(1280., 840.)
            .min_inner_size(870., 590.)
            .center()
            .on_navigation(|url| local_page(url, "/index.html"))
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .build();
        match result {
            Ok(_) => {
                app.manage(Profile(path));
                return Ok(());
            }
            Err(err) => failures.push(format!("{}: {err}", path.display())),
        }
    }
    Err(format!(
        "无法启动 WebView2，请将程序放在可写的用户目录。{}",
        failures.join(" / ")
    )
    .into())
}

fn restore(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MAIN) {
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = restore(app);
        }))
        .plugin(keys::plugin())
        .manage(keys::Active::default())
        .invoke_handler(tauri::generate_handler![
            keys::configure_keys,
            desktop::set_layer
        ])
        .on_window_event(|window, event| {
            if window.label() == MAIN && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .setup(|app| {
            create_main(app.handle())?;
            let open = MenuItem::with_id(app, "open", "显示主窗口", true, None::<&str>)?;
            let hide =
                MenuItem::with_id(app, "hide", "隐藏到托盘（保持通话）", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "退出魔仙堡", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &hide, &exit])?;
            let icon = app.default_window_icon().ok_or("缺少托盘图标")?.clone();
            TrayIconBuilder::new()
                .icon(icon)
                .tooltip(&app.package_info().name)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => {
                        let _ = restore(app);
                    }
                    "hide" => {
                        if let Some(window) = app.get_webview_window(MAIN) {
                            let _ = window.hide();
                        }
                    }
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        let _ = restore(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("魔仙堡桌面端启动失败");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_shell_can_navigate() {
        assert!(local_page(
            &Url::parse("http://tauri.localhost/").unwrap(),
            "/index.html"
        ));
        for url in [
            "https://ts.xiaolan0v0.online/",
            "http://tauri.localhost:8888/",
            "http://tauri.localhost/lyrics.html",
            "https://tauri.localhost.example/",
            "https://user@tauri.localhost/",
            "file:///C:/test",
        ] {
            assert!(
                !local_page(&Url::parse(url).unwrap(), "/index.html"),
                "{url}"
            );
        }
    }
    #[test]
    fn profile_probe_detects_unusable_directories_and_leaves_no_file() {
        let p = std::env::current_exe()
            .unwrap()
            .with_file_name(format!("mxb-test-{}", std::process::id()));
        fs::File::create_new(&p).unwrap();
        assert!(writable(&p).is_err());
        fs::remove_file(&p).unwrap();
        writable(&p).unwrap();
        fs::remove_dir(p.join("EBWebView")).unwrap();
        fs::remove_dir(p).unwrap();
    }
}
