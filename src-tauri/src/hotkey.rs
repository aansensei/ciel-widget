use crate::store::ManagedState;
use std::str::FromStr;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

/// Tried in order when the saved shortcut is already taken at startup.
const FALLBACK_HOTKEYS: [&str; 2] = ["Ctrl+Alt+C", "Ctrl+Shift+Space"];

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
        return Err(crate::lang::tr("Phím tắt không được để trống.", "The hotkey cannot be empty.").to_string());
    }
    Shortcut::from_str(&normalized)
        .map_err(|_| {
            format!(
                "{}: \"{normalized}\"",
                crate::lang::tr("Phím tắt không hợp lệ. Ví dụ Ctrl+Alt+Space", "Invalid hotkey. Example Ctrl+Alt+Space")
            )
        })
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
    if app.global_shortcut().register(parsed).is_ok() {
        *state.hotkey_error.lock().expect("hotkey error poisoned") = None;
        return;
    }
    for fallback in FALLBACK_HOTKEYS {
        let Ok(shortcut) = parse_shortcut(fallback) else {
            continue;
        };
        if app.global_shortcut().register(shortcut).is_ok() {
            state.data.lock().expect("state mutex poisoned").hotkey = fallback.to_string();
            *state.hotkey_error.lock().expect("hotkey error poisoned") = None;
            let _ = state.save_now();
            return;
        }
    }
    *state.hotkey_error.lock().expect("hotkey error poisoned") = Some(format!(
        "{raw} {}",
        crate::lang::tr(
            "đang bị app khác dùng. Đổi phím khác trong Cài đặt.",
            "is taken by another app. Pick another one in Settings."
        )
    ));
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

    if gs.register(new_shortcut).is_err() {
        if let Some(prev) = prev_shortcut {
            let _ = gs.register(prev);
        }
        return Err(format!(
            "{normalized} {}",
            crate::lang::tr(
                "đang bị app khác dùng. Chọn phím khác.",
                "is taken by another app. Pick another one."
            )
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

pub fn relocalize_error(state: &ManagedState) {
    let mut err_guard = state.hotkey_error.lock().expect("hotkey error poisoned");
    if err_guard.is_none() {
        return;
    }
    let raw = state.data.lock().expect("state mutex poisoned").hotkey.clone();
    *err_guard = Some(match parse_shortcut(&raw) {
        Err(msg) => msg,
        Ok(_) => format!(
            "{raw} {}",
            crate::lang::tr(
                "đang bị app khác dùng. Đổi phím khác trong Cài đặt.",
                "is taken by another app. Pick another one in Settings."
            )
        ),
    });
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
        assert!(FALLBACK_HOTKEYS.iter().all(|k| parse_shortcut(k).is_ok()));
    }

    #[test]
    fn rejects_empty_or_invalid_shortcut() {
        assert!(parse_shortcut("").is_err());
        assert!(parse_shortcut("NotARealKey").is_err());
    }
}
