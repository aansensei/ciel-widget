use crate::store::ManagedState;
use std::str::FromStr;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

pub fn normalize_hotkey(input: &str) -> String {
    input
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("+")
}

pub fn parse_shortcut(raw: &str) -> Result<Shortcut, String> {
    let normalized = normalize_hotkey(raw);
    if normalized.is_empty() {
        return Err("Phím tắt không được để trống.".to_string());
    }
    Shortcut::from_str(&normalized)
        .map_err(|_| format!("Phím tắt \"{normalized}\" không hợp lệ. Ví dụ: Ctrl+Alt+Space"))
}

pub fn register_initial(app: &AppHandle, raw: &str) {
    let state = app.state::<ManagedState>();
    let parsed = match parse_shortcut(raw) {
        Ok(shortcut) => shortcut,
        Err(msg) => {
            *state.hotkey_error.lock().expect("hotkey error poisoned") = Some(msg);
            return;
        }
    };
    if let Err(err) = app.global_shortcut().register(parsed) {
        *state.hotkey_error.lock().expect("hotkey error poisoned") = Some(format!(
            "Không đăng ký được phím tắt \"{raw}\" (có thể đang bị app khác dùng): {err}"
        ));
    } else {
        *state.hotkey_error.lock().expect("hotkey error poisoned") = None;
    }
}

pub fn update_hotkey(app: &AppHandle, raw: &str) -> Result<String, String> {
    let normalized = normalize_hotkey(raw);
    let new_shortcut = parse_shortcut(&normalized)?;

    let state = app.state::<ManagedState>();
    let prev_raw = state.data.lock().expect("state mutex poisoned").hotkey.clone();
    let prev_shortcut = parse_shortcut(&prev_raw).ok();

    if prev_raw.eq_ignore_ascii_case(&normalized)
        && state
            .hotkey_error
            .lock()
            .expect("hotkey error poisoned")
            .is_none()
    {
        return Ok(normalized);
    }

    let gs = app.global_shortcut();
    if let Some(prev) = prev_shortcut {
        let _ = gs.unregister(prev);
    }

    if let Err(err) = gs.register(new_shortcut) {
        if let Some(prev) = prev_shortcut {
            let _ = gs.register(prev);
        }
        return Err(format!(
            "Không đăng ký được \"{normalized}\" (có thể đang bị app khác dùng): {err}"
        ));
    }

    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.hotkey = normalized.clone();
    }
    *state.hotkey_error.lock().expect("hotkey error poisoned") = None;
    state.save_now()?;
    crate::window::emit_state(app);
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_spacing() {
        assert_eq!(normalize_hotkey(" Ctrl + Alt + Space "), "Ctrl+Alt+Space");
    }

    #[test]
    fn accepts_default_shortcut() {
        assert!(parse_shortcut("Ctrl+Alt+Space").is_ok());
        assert!(parse_shortcut("Ctrl+Shift+K").is_ok());
    }

    #[test]
    fn rejects_empty_or_invalid_shortcut() {
        assert!(parse_shortcut("").is_err());
        assert!(parse_shortcut("NotARealKey").is_err());
    }
}
