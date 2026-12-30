use std::{collections::HashMap, sync::Mutex};
use tauri::{Emitter, Manager, Webview, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Default)]
pub struct Active(Mutex<HashMap<u32, Shortcut>>);

pub fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app: &tauri::AppHandle, key, event| {
            if event.state == ShortcutState::Pressed {
                let _ = app.emit_to("main", "shortcut", key.id());
            }
        })
        .build()
}

fn parse(spec: &str) -> Result<Shortcut, String> {
    let mut parts = spec.split('+');
    let code = parts.next_back().unwrap_or("");
    let modifiers: Vec<_> = parts.collect();
    let function = code
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n) && n != 12);
    let letter = code
        .strip_prefix("Key")
        .is_some_and(|k| k.len() == 1 && k.as_bytes()[0].is_ascii_uppercase());
    let digit = code
        .strip_prefix("Digit")
        .or_else(|| code.strip_prefix("Numpad"))
        .is_some_and(|k| k.len() == 1 && k.as_bytes()[0].is_ascii_digit());
    if spec.len() > 38
        || !(function || letter || digit)
        || (!function && !modifiers.contains(&"Ctrl") && !modifiers.contains(&"Alt"))
        || modifiers
            .iter()
            .any(|m| !matches!(*m, "Ctrl" | "Alt" | "Shift"))
        || (code == "F4" && modifiers.contains(&"Alt"))
    {
        return Err(format!("不支持的组合键 {spec}"));
    }
    spec.parse().map_err(|_| format!("无法识别 {spec}"))
}

// Register additions first. A conflict never discards the previous working bindings.
#[tauri::command]
pub fn configure_keys(webview: Webview, keys: Vec<String>) -> Result<Vec<u32>, String> {
    if webview.label() != super::MAIN || keys.len() > 64 {
        return Err("最多绑定 64 个快捷键".into());
    }
    let state = webview.state::<Active>();
    let mut previous = state.0.lock().map_err(|_| "快捷键不可用")?;
    let mut next = HashMap::new();
    let mut ids = Vec::new();
    for spec in &keys {
        let key = parse(spec)?;
        if next.insert(key.id(), key).is_some() {
            return Err(format!("快捷键重复 {spec}"));
        }
        ids.push(key.id());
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
    fn supported_bindings() {
        for s in [
            "Ctrl+Alt+Digit1",
            "Alt+Numpad7",
            "Ctrl+Shift+KeyA",
            "F9",
            "F13",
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
