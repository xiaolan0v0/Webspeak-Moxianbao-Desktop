use super::{local_page, Profile, MAIN};
use tauri::{
    webview::NewWindowResponse, Manager, PhysicalPosition, PhysicalSize, Webview, WebviewUrl,
    WebviewWindowBuilder,
};

fn place(start: i32, space: u32, size: u32, percent: u8) -> i32 {
    start + (f64::from(space.saturating_sub(size)) * f64::from(percent) / 100.).round() as i32
}

// Only the bundled parent window can request one of these two fixed local pages.
#[tauri::command]
pub async fn set_layer(
    webview: Webview,
    kind: String,
    visible: bool,
    locked: bool,
    x: u8,
    y: u8,
) -> Result<(), String> {
    if webview.label() != MAIN || x > 100 || y > 100 || !matches!(kind.as_str(), "voice" | "lyrics")
    {
        return Err("无效窗口请求".into());
    }
    update(&webview, &kind, visible, locked, x, y).map_err(|e| e.to_string())
}

fn update(
    webview: &Webview,
    kind: &str,
    visible: bool,
    locked: bool,
    x: u8,
    y: u8,
) -> tauri::Result<()> {
    let app = webview.app_handle();
    let prior = app.get_webview_window(kind);
    if !visible {
        if let Some(w) = prior {
            w.hide()?;
        }
        return Ok(());
    }
    let voice = kind == "voice";
    let main = app
        .get_webview_window(MAIN)
        .ok_or(tauri::Error::WindowNotFound)?;
    let Some(monitor) = main.current_monitor()?.or(app.primary_monitor()?) else {
        return Err(tauri::Error::WindowNotFound);
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let width = (((if voice { 246. } else { 840. }) * scale) as u32).min(area.size.width);
    let height = (((if voice { 326. } else { 164. }) * scale) as u32).min(area.size.height);
    let pos = PhysicalPosition::new(
        place(area.position.x, area.size.width, width, x),
        place(area.position.y, area.size.height, height, y),
    );
    let created = prior.is_none();
    let w = if let Some(win) = prior {
        win
    } else {
        let path = format!("/{kind}.html");
        WebviewWindowBuilder::new(app, kind, WebviewUrl::App(format!("{kind}.html").into()))
            .data_directory(app.state::<Profile>().0.clone())
            .title(if voice {
                "魔仙堡 · 语音覆盖层"
            } else {
                "魔仙堡 · 桌面歌词"
            })
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .focused(false)
            .focusable(!voice)
            .resizable(false)
            .closable(false)
            .on_navigation(move |url| local_page(url, &path))
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .build()?
    };
    if voice || created || !w.is_visible()? {
        w.set_size(PhysicalSize::new(width, height))?;
        w.set_position(pos)?;
    }
    w.set_ignore_cursor_events(voice || locked)?;
    if !w.is_visible()? {
        w.show()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn placement_respects_work_area() {
        assert_eq!(super::place(-1920, 1920, 220, 100), -220);
        assert_eq!(super::place(0, 1080, 280, 50), 400);
        assert_eq!(super::place(10, 200, 280, 90), 10);
    }
}
