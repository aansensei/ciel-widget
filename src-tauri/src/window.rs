use crate::store::{ManagedState, WidgetSize, WindowPos};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Size, WebviewWindow,
};

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const PILL_WIDTH: f64 = 256.0;
pub const PILL_HEIGHT: f64 = 56.0;

pub const EVENT_STATE_CHANGED: &str = "ciel://state-changed";
pub const EVENT_OPEN_SETTINGS: &str = "ciel://open-settings";

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN_WINDOW_LABEL)
}

pub fn logical_size_for(collapsed: bool, size: WidgetSize) -> LogicalSize<f64> {
    if collapsed {
        return LogicalSize::new(PILL_WIDTH, PILL_HEIGHT);
    }
    match size {
        WidgetSize::Large => LogicalSize::new(360.0, 620.0),
        WidgetSize::Medium => LogicalSize::new(330.0, 500.0),
        WidgetSize::Small => LogicalSize::new(300.0, 400.0),
    }
}

fn current_size(window: &WebviewWindow) -> WidgetSize {
    window
        .try_state::<ManagedState>()
        .map(|state| state.data.lock().expect("state mutex poisoned").widget_size)
        .unwrap_or_default()
}

/// Resizes to the chosen preset and keeps the window on screen.
pub fn set_widget_size(app: &AppHandle, size: WidgetSize) -> Result<(), String> {
    let state = app.state::<ManagedState>();
    let collapsed = {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.widget_size = size;
        data.collapsed
    };
    if let Some(window) = main_window(app) {
        window
            .set_size(Size::Logical(logical_size_for(collapsed, size)))
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không đổi được kích thước cửa sổ", "Could not resize the window")))?;
        if let Ok(pos) = window.outer_position() {
            let wp = WindowPos { x: pos.x, y: pos.y };
            if is_reasonable_position(wp) {
                let clamped = clamp_to_visible_monitor(&window, wp, collapsed);
                let _ = window.set_position(PhysicalPosition::new(clamped.x, clamped.y));
            }
        }
    }
    state.save_now()?;
    emit_state(app);
    Ok(())
}

pub fn apply_window_geometry(window: &WebviewWindow, collapsed: bool, saved_pos: Option<WindowPos>) {
    let size = logical_size_for(collapsed, current_size(window));
    let _ = window.set_size(Size::Logical(size));

    if let Some(pos) = saved_pos {
        if is_reasonable_position(pos) {
            let clamped = clamp_to_visible_monitor(window, pos, collapsed);
            let _ = window.set_position(PhysicalPosition::new(clamped.x, clamped.y));
            return;
        }
    }

    position_default_top_right(window, collapsed);
}

pub fn toggle_visibility(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    if visible {
        hide_and_flush(app, &window);
    } else {
        show_and_focus(&window);
    }
}

pub fn show_and_focus(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

pub fn hide_and_flush(app: &AppHandle, window: &WebviewWindow) {
    if let Some(state) = app.try_state::<ManagedState>() {
        capture_current_position(window, &state);
        let _ = state.save_now();
    }
    let _ = window.hide();
}

/// Saves position and state, then ends the process.
pub fn quit(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        let state = app.state::<ManagedState>();
        capture_current_position(&win, &state);
        let _ = state.save_now();
    }
    app.exit(0);
}

pub fn capture_current_position(window: &WebviewWindow, state: &ManagedState) {
    if let Ok(pos) = window.outer_position() {
        let wp = WindowPos { x: pos.x, y: pos.y };
        if is_reasonable_position(wp) {
            let mut data = state.data.lock().expect("state mutex poisoned");
            data.position = Some(wp);
        }
    }
}

pub fn set_pinned(app: &AppHandle, pinned: bool) -> Result<bool, String> {
    let state = app.state::<ManagedState>();
    if let Some(window) = main_window(app) {
        window
            .set_always_on_top(pinned)
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không đổi được chế độ ghim", "Could not change always on top")))?;
    }
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.pinned = pinned;
    }
    state.save_now()?;
    crate::tray::sync_pin_item(app, pinned);
    emit_state(app);
    Ok(pinned)
}

pub fn set_collapsed(app: &AppHandle, collapsed: bool) -> Result<bool, String> {
    let state = app.state::<ManagedState>();
    if let Some(window) = main_window(app) {
        let current_pos = window
            .outer_position()
            .ok()
            .map(|p| WindowPos { x: p.x, y: p.y })
            .filter(|p| is_reasonable_position(*p));
        let size = logical_size_for(collapsed, current_size(&window));
        window
            .set_size(Size::Logical(size))
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không đổi được kích thước cửa sổ", "Could not resize the window")))?;
        if let Some(pos) = current_pos {
            let clamped = clamp_to_visible_monitor(&window, pos, collapsed);
            let _ = window.set_position(PhysicalPosition::new(clamped.x, clamped.y));
            let mut data = state.data.lock().expect("state mutex poisoned");
            data.position = Some(clamped);
        }
    }
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.collapsed = collapsed;
    }
    state.save_now()?;
    crate::tray::sync_collapse_item(app, collapsed);
    emit_state(app);
    Ok(collapsed)
}

pub fn emit_state(app: &AppHandle) {
    let state = app.state::<ManagedState>();
    let autostart = crate::is_autostart_enabled(app);
    let snapshot = state.snapshot(autostart);
    let _ = app.emit(EVENT_STATE_CHANGED, snapshot);
}

pub fn open_settings(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let state = app.state::<ManagedState>();
        let is_collapsed = state.data.lock().expect("state mutex poisoned").collapsed;
        if is_collapsed {
            let _ = set_collapsed(app, false);
        }
        show_and_focus(&window);
    }
    let _ = app.emit(EVENT_OPEN_SETTINGS, ());
}

pub fn is_reasonable_position(pos: WindowPos) -> bool {
    // Windows places minimized or detached windows near -32000.
    pos.x > -10000 && pos.y > -10000 && pos.x < 30000 && pos.y < 30000
}

fn position_default_top_right(window: &WebviewWindow, collapsed: bool) {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
    let size = logical_size_for(collapsed, current_size(window));
    let win_w = (size.width * scale).round() as i32;
    let margin = (20.0 * scale).round() as i32;
    let x = work.position.x + work.size.width as i32 - win_w - margin;
    let y = work.position.y + margin;
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

fn clamp_to_visible_monitor(window: &WebviewWindow, pos: WindowPos, collapsed: bool) -> WindowPos {
    let monitors = window.available_monitors().unwrap_or_default();
    if monitors.is_empty() {
        return pos;
    }

    let size = logical_size_for(collapsed, current_size(window));
    let anchor = monitors
        .iter()
        .find(|m| {
            let mp = m.position();
            let ms = m.size();
            pos.x >= mp.x - 100
                && pos.y >= mp.y - 100
                && pos.x < mp.x + ms.width as i32
                && pos.y < mp.y + ms.height as i32
        })
        .or_else(|| monitors.first());

    let Some(monitor) = anchor else {
        return pos;
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
    let win_w = (size.width * scale).round() as i32;
    let win_h = (size.height * scale).round() as i32;

    let min_x = work.position.x;
    let min_y = work.position.y;
    let max_x = (work.position.x + work.size.width as i32 - win_w).max(min_x);
    let max_y = (work.position.y + work.size.height as i32 - win_h).max(min_y);

    WindowPos {
        x: pos.x.clamp(min_x, max_x),
        y: pos.y.clamp(min_y, max_y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_minimized_sentinel_positions() {
        assert!(!is_reasonable_position(WindowPos { x: -32000, y: -32000 }));
        assert!(is_reasonable_position(WindowPos { x: -1920, y: 40 }));
        assert!(is_reasonable_position(WindowPos { x: 100, y: 120 }));
    }

    #[test]
    fn logical_sizes_match_approved_design() {
        let full = logical_size_for(false, WidgetSize::Large);
        assert_eq!(full.width, 360.0);
        assert_eq!(full.height, 620.0);
        let small = logical_size_for(false, WidgetSize::Small);
        assert!(small.width < full.width && small.height < full.height);
        let pill = logical_size_for(true, WidgetSize::Small);
        assert!(pill.width < full.width);
        assert!(pill.height < 64.0);
    }
}
