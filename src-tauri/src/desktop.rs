use super::{local_page, Profile, MAIN};
use tauri::{
    webview::NewWindowResponse, AppHandle, Manager, PhysicalPosition, PhysicalSize, Webview,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

fn place(start: i32, space: u32, size: u32, percent: u8) -> i32 {
    start + (f64::from(space.saturating_sub(size)) * f64::from(percent) / 100.).round() as i32
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn set_layer(
    webview: Webview,
    kind: String,
    visible: bool,
    locked: bool,
    x: u8,
    y: u8,
    expanded: Option<bool>,
    blur: Option<u8>,
    session: Option<u32>,
) -> Result<(), String> {
    if webview.label() != MAIN
        || x > 100
        || y > 100
        || blur.unwrap_or_default() > 2
        || !matches!(kind.as_str(), "voice" | "lyrics" | "wheel")
        || (kind == "wheel" && visible && session.is_none())
    {
        return Err("无效窗口请求".into());
    }
    let options = Layout {
        visible,
        locked,
        x,
        y,
        expanded: expanded.unwrap_or_default() && !locked,
        blur: blur.unwrap_or_default(),
        session,
    };
    update(webview.app_handle(), &kind, options, None).map_err(|e| e.to_string())
}
struct Layout {
    visible: bool,
    locked: bool,
    x: u8,
    y: u8,
    expanded: bool,
    blur: u8,
    session: Option<u32>,
}

#[cfg(windows)]
pub fn prepare_wheel(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window("wheel").is_none() {
        create_layer(app, "wheel")?;
    }
    Ok(())
}

#[cfg(windows)]
use super::wheel::Press;
#[cfg(not(windows))]
type Press = ();

#[cfg(windows)]
pub fn show_wheel(app: &AppHandle, session: u32, trigger: Option<Press>) -> tauri::Result<()> {
    update(
        app,
        "wheel",
        Layout {
            visible: true,
            locked: false,
            x: 50,
            y: 50,
            expanded: false,
            blur: 0,
            session: Some(session),
        },
        trigger,
    )
}

fn update(app: &AppHandle, kind: &str, opts: Layout, trigger: Option<Press>) -> tauri::Result<()> {
    let prior = app.get_webview_window(kind);
    let wheel = kind == "wheel";
    let voice = kind == "voice";
    if !opts.visible {
        if let Some(w) = prior {
            #[cfg(windows)]
            if wheel {
                return super::wheel::dismiss(&w, opts.session);
            }
            visibility(&w, false)?;
        }
        return Ok(());
    }
    let main = app
        .get_webview_window(MAIN)
        .ok_or(tauri::Error::WindowNotFound)?;
    let target = if voice {
        app.primary_monitor()?
    } else if wheel {
        let p = main.cursor_position()?;
        main.monitor_from_point(p.x, p.y)?
    } else {
        main.current_monitor()?
    };
    let monitor = target
        .or(app.primary_monitor()?)
        .ok_or(tauri::Error::WindowNotFound)?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let px = |v: f64| (v * scale).round() as u32;
    let created = prior.is_none();
    let w = match prior {
        Some(w) => w,
        None => create_layer(app, kind)?,
    };
    if wheel {
        let extent = monitor.size();
        let dim = px(508.).min(extent.width).min(extent.height);
        let start = monitor.position();
        // While holding, Windows can route wheel messages to the surface
        // under the physical pointer, far from the centred virtual pointer.
        // Keep the manual preview compact so the settings remain accessible.
        if trigger.is_some() {
            w.set_size(*extent)?;
            w.set_position(*start)?;
        } else {
            w.set_size(PhysicalSize::new(dim, dim))?;
            w.set_position(PhysicalPosition::new(
                place(start.x, extent.width, dim, 50),
                place(start.y, extent.height, dim, 50),
            ))?;
        }
    } else if voice {
        let width = px(220.).min(area.size.width);
        let height = px(268.).min(area.size.height);
        let pos = PhysicalPosition::new(
            place(area.position.x, area.size.width, width, opts.x),
            place(area.position.y, area.size.height, height, opts.y),
        );
        let size = PhysicalSize::new(width, height);
        if w.outer_size()? != size {
            w.set_size(size)?
        }
        if w.outer_position()? != pos {
            w.set_position(pos)?
        }
    } else {
        if created {
            let width = px(960.).min(area.size.width.saturating_sub(px(32.)).max(1));
            w.set_size(PhysicalSize::new(width, px(208.)))?;
            w.set_position(PhysicalPosition::new(
                place(area.position.x, area.size.width, width, 50),
                area.position.y + area.size.height.saturating_sub(px(240.)) as i32,
            ))?;
        }
        lyric_layout(&w, &opts)?;
    }
    w.set_ignore_cursor_events(voice || (!wheel && opts.locked))?;
    #[cfg(windows)]
    if wheel {
        return super::wheel::attach(&w, opts.session.expect("wheel session"), trigger);
    }
    if !w.is_visible()? {
        visibility(&w, true)?
    }
    Ok(())
}

fn create_layer(app: &AppHandle, kind: &str) -> tauri::Result<WebviewWindow> {
    let path = format!("/{kind}.html");
    let title = match kind {
        "voice" => "语音覆盖层",
        "wheel" => "音效轮盘",
        _ => "桌面歌词",
    };
    WebviewWindowBuilder::new(app, kind, WebviewUrl::App(format!("{kind}.html").into()))
        .data_directory(app.state::<Profile>().0.clone())
        .title(format!("魔仙堡 · {title}"))
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .closable(false)
        .on_navigation(move |url| local_page(url, &path))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()
}

// Tao's normal show() can activate a window again after its first display.
// On Windows all three layers use the same non-activating show/hide path.
#[cfg(windows)]
fn visibility(w: &WebviewWindow, visible: bool) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let handle = w.hwnd()?.0 as usize;
    w.run_on_main_thread(move || unsafe {
        let flags = if visible {
            SWP_SHOWWINDOW
        } else {
            SWP_HIDEWINDOW | SWP_NOZORDER
        };
        SetWindowPos(
            handle as _,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | flags,
        );
    })
}
#[cfg(not(windows))]
fn visibility(w: &WebviewWindow, visible: bool) -> tauri::Result<()> {
    if visible {
        w.show()
    } else {
        w.hide()
    }
}

fn lyric_layout(w: &WebviewWindow, opts: &Layout) -> tauri::Result<()> {
    let frosted = opts.blur > 0 && !opts.expanded;
    let logical = if opts.expanded {
        480.
    } else if frosted {
        152.
    } else {
        208.
    };
    if let Some(monitor) = w.current_monitor()? {
        let area = monitor.work_area();
        let height = ((logical * w.scale_factor()?).round() as u32).min(area.size.height);
        let size = w.outer_size()?;
        let pos = w.outer_position()?;
        if size.height != height {
            let top = (pos.y + size.height as i32 - height as i32).clamp(
                area.position.y,
                area.position.y + (area.size.height - height) as i32,
            );
            w.set_size(PhysicalSize::new(size.width, height))?;
            w.set_position(PhysicalPosition::new(pos.x, top))?;
        }
    }
    #[cfg(windows)]
    {
        use tauri::window::{Effect, EffectsBuilder};
        let effect = frosted.then(|| {
            EffectsBuilder::new()
                .effect(if opts.blur == 1 {
                    Effect::Blur
                } else {
                    Effect::Acrylic
                })
                .build()
        });
        // Tint, stroke and shadow remain available on systems without native blur.
        let _ = w.set_effects(effect);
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
