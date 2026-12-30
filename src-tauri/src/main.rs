#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::NewWindowResponse,
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder,
};

const SITE: &str = "https://ts.xiaolan0v0.online/";
const MAIN: &str = "main";

fn allow_navigation(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("ts.xiaolan0v0.online")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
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
        .setup(|app| {
            let title = app.package_info().name.clone();
            WebviewWindowBuilder::new(app, MAIN, WebviewUrl::External(Url::parse(SITE)?))
                .title(&title)
                .inner_size(1280., 820.)
                .min_inner_size(860., 560.)
                .center()
                .on_navigation(allow_navigation)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()?;

            let open = MenuItem::with_id(app, "open", "显示主窗口", true, None::<&str>)?;
            let hide =
                MenuItem::with_id(app, "hide", "隐藏到托盘（保持通话）", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "退出魔仙堡", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &hide, &exit])?;
            let icon = app.default_window_icon().ok_or("缺少托盘图标")?.clone();
            TrayIconBuilder::new()
                .icon(icon)
                .tooltip(title)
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
    fn accepts_the_voice_site_and_its_routes() {
        for address in [SITE, "https://ts.xiaolan0v0.online:443/wt/?room=demo"] {
            assert!(allow_navigation(&Url::parse(address).unwrap()));
        }
    }

    #[test]
    fn rejects_other_origins_and_embedded_credentials() {
        for address in [
            "http://ts.xiaolan0v0.online/",
            "https://ts.xiaolan0v0.online:8443/",
            "https://ts.xiaolan0v0.online.example.org/",
            "https://ts.xiaolan0v0.online@example.org/",
            "https://user@ts.xiaolan0v0.online/",
            "file:///C:/example.html",
            "data:text/html,hello",
        ] {
            assert!(
                !allow_navigation(&Url::parse(address).unwrap()),
                "{address}"
            );
        }
    }
}
