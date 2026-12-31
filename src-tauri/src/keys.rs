use std::{collections::HashMap, sync::Mutex};
use tauri::{Emitter, Manager, Webview, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Default)]
pub struct Active(Mutex<HashMap<u32, Shortcut>>);

pub fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app: &tauri::AppHandle, key, event| {
            if event.state == ShortcutState::Pressed {
                pressed(app, key.id());
            }
        })
        .build()
}

pub(crate) fn pressed(app: &tauri::AppHandle, id: u32) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // The focused settings page may be recording the same key. Otherwise
        // the native window can open even when the main WebView is suspended.
        #[cfg(windows)]
        let handled = match super::wheel::background_toggle(&handle) {
            Ok(value) => value,
            Err(err) => {
                eprintln!("wheel: {err}");
                false
            }
        };
        #[cfg(not(windows))]
        let handled = false;
        let _ = handle.emit_to("main", "shortcut", (id, handled));
    });
}

fn parse(spec: &str) -> Result<Shortcut, String> {
    let mut parts = spec.split('+');
    let code = parts.next_back().unwrap_or("");
    let modifiers: Vec<_> = parts.collect();
    let letter = code
        .strip_prefix("Key")
        .is_some_and(|k| k.len() == 1 && k.as_bytes()[0].is_ascii_uppercase());
    let digit = code
        .strip_prefix("Digit")
        .or_else(|| code.strip_prefix("Numpad"))
        .is_some_and(|k| k.len() == 1 && k.as_bytes()[0].is_ascii_digit());
    if spec.len() > 38
        || !(letter || digit)
        || (!modifiers.contains(&"Ctrl") && !modifiers.contains(&"Alt"))
        || modifiers
            .iter()
            .any(|m| !matches!(*m, "Ctrl" | "Alt" | "Shift"))
    {
        return Err(format!("不支持的组合键 {spec}"));
    }
    spec.parse().map_err(|_| format!("无法识别 {spec}"))
}

// Register additions first. A conflict never discards the previous working bindings.
#[tauri::command]
pub async fn configure_keys(webview: Webview, keys: Vec<String>) -> Result<Vec<u32>, String> {
    if webview.label() != super::MAIN || keys.len() > 64 {
        return Err("最多绑定 64 个快捷键".into());
    }
    let mut next = HashMap::new();
    let mut ids = Vec::new();
    for spec in &keys {
        let key = parse(spec)?;
        if next.insert(key.id(), key).is_some() {
            return Err(format!("快捷键重复 {spec}"));
        }
        ids.push(key.id());
    }
    #[cfg(windows)]
    if !keys.is_empty() {
        super::desktop::prepare_wheel(webview.app_handle()).map_err(|e| e.to_string())?;
    }
    let state = webview.state::<Active>();
    let mut previous = state.0.lock().map_err(|_| "快捷键不可用")?;
    if *previous == next {
        return Ok(ids);
    }
    let manager = webview.app_handle().global_shortcut();
    let mut added: Vec<Shortcut> = Vec::new();
    for (id, spec) in ids.iter().zip(&keys) {
        if !previous.contains_key(id) {
            let key = next[id];
            if manager.register(key).is_err() {
                for k in added {
                    let _ = manager.unregister(k);
                }
                return Err(format!("{spec} 已被占用或无法注册，请换一个组合键"));
            }
            added.push(key);
        }
    }
    for (id, key) in previous.iter() {
        if !next.contains_key(id) {
            let _ = manager.unregister(*key);
        }
    }
    *previous = next;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn function_keys_are_unsupported() {
        for n in 1..=24 {
            for prefix in ["", "Ctrl+", "Alt+", "Ctrl+Alt+Shift+"] {
                let spec = format!("{prefix}F{n}");
                assert!(parse(&spec).is_err(), "{spec}");
            }
        }
    }
    #[test]
    fn supported_bindings() {
        for s in [
            "Ctrl+Alt+Digit1",
            "Alt+Numpad7",
            "Ctrl+Shift+KeyA",
            "Alt+Digit1",
        ] {
            assert!(parse(s).is_ok(), "{s}");
        }
        for s in [
            "KeyA",
            "Shift+Digit1",
            "Alt+F4",
            "F12",
            "Ctrl+F12",
            "Meta+KeyD",
            "",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
        assert_eq!(
            parse("Alt+Ctrl+KeyA").unwrap().id(),
            parse("Ctrl+Alt+KeyA").unwrap().id()
        );
    }
}
