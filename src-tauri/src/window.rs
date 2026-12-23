use crate::store::{ManagedState, WidgetSize, WindowPos};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Size, WebviewWindow,
};

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const PILL_WIDTH: f64 = 256.0;
pub const PILL_HEIGHT: f64 = 56.0;
pub const MINI_SIDE: f64 = 216.0;

static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);

const PILL_WIDTHS: std::ops::RangeInclusive<u32> = 180..=420;
const PILL_SCALES: std::ops::RangeInclusive<u32> = 80..=150;

fn pill_size(width: u32, scale: u32) -> LogicalSize<f64> {
    let width = width.clamp(*PILL_WIDTHS.start(), *PILL_WIDTHS.end());
    let scale = f64::from(scale.clamp(*PILL_SCALES.start(), *PILL_SCALES.end())) / 100.0;
    LogicalSize::new(f64::from(width) * scale, PILL_HEIGHT * scale)
}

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
        WidgetSize::Mini => LogicalSize::new(MINI_SIDE, MINI_SIDE),
    }
}

/// The settings screen does not fit in the tiny widget, so it borrows the large frame.
fn shown_size(chosen: WidgetSize, settings_open: bool) -> WidgetSize {
    match chosen {
        WidgetSize::Mini if settings_open => WidgetSize::Large,
        other => other,
    }
}

fn current_size(window: &WebviewWindow) -> WidgetSize {
    let chosen = window
        .try_state::<ManagedState>()
        .map(|state| state.data.lock().expect("state mutex poisoned").widget_size)
        .unwrap_or_default();
    shown_size(chosen, SETTINGS_OPEN.load(Ordering::Relaxed))
}

/// Window size for the current state, including the chosen collapsed bar size.
fn frame(window: &WebviewWindow, collapsed: bool) -> LogicalSize<f64> {
    match window.try_state::<ManagedState>() {
        Some(state) if collapsed => {
            let data = state.data.lock().expect("state mutex poisoned");
            pill_size(data.pill_width, data.pill_scale)
        }
        _ => logical_size_for(collapsed, current_size(window)),
    }
}

/// `keep_right` names the edge that stays put when the size comes from dragging an edge.
pub fn set_pill_size(
    app: &AppHandle,
    width: u32,
    scale: u32,
    keep_right: Option<bool>,
) -> Result<(), String> {
    let state = app.state::<ManagedState>();
    let collapsed = {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.pill_width = width.clamp(*PILL_WIDTHS.start(), *PILL_WIDTHS.end());
        data.pill_scale = scale.clamp(*PILL_SCALES.start(), *PILL_SCALES.end());
        data.collapsed
    };
    if collapsed {
        if let Some(window) = main_window(app) {
            match keep_right {
                Some(keep_right) => resize_from_edge(&window, keep_right, frame(&window, collapsed))?,
                None => resize_in_place(&window, collapsed)?,
            }
            capture_current_position(&window, &state);
        }
    }
    state.save_now()?;
    emit_state(app);
    Ok(())
}

/// Gives the pill room to grow while an edge is dragged. The extra area is transparent,
/// so the pill can follow the pointer without the window changing on every step.
pub fn open_pill_drag(app: &AppHandle, keep_right: bool) -> Result<(), String> {
    match main_window(app) {
        Some(window) => {
            let largest = pill_size(*PILL_WIDTHS.end(), *PILL_SCALES.end());
            resize_from_edge(&window, keep_right, largest)
        }
        None => Ok(()),
    }
}

fn resize_from_edge(window: &WebviewWindow, keep_right: bool, size: LogicalSize<f64>) -> Result<(), String> {
    let failed = |e: String| format!("{}: {e}", crate::lang::tr("Không đổi được kích thước cửa sổ", "Could not resize the window"));
    let pos = window.outer_position().map_err(|e| failed(e.to_string()))?;
    let old = window.outer_size().map_err(|e| failed(e.to_string()))?;
    let factor = window.scale_factor().map_err(|e| failed(e.to_string()))?;
    let new_w = (size.width * factor).round() as i32;
    let new_h = (size.height * factor).round() as i32;
    let x = if keep_right { pos.x + old.width as i32 - new_w } else { pos.x };
    set_bounds(window, x, pos.y, new_w, new_h).map_err(failed)
}

/// Moves the window with the pointer for as long as the primary button is held.
#[cfg(windows)]
pub fn follow_pointer(app: &AppHandle) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, SetWindowPos, SM_SWAPBUTTON, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };

    static DRAGGING: AtomicBool = AtomicBool::new(false);

    let Some(window) = main_window(app) else { return Ok(()) };
    let origin = window.outer_position().map_err(|e| e.to_string())?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let mut start = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut start) } == 0 || DRAGGING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    // GetAsyncKeyState reads the physical buttons, so a left handed mouse reports the right one.
    let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    std::thread::spawn(move || {
        let mut last = (origin.x, origin.y);
        while unsafe { GetAsyncKeyState(button as i32) } < 0 {
            let mut now = POINT { x: 0, y: 0 };
            if unsafe { GetCursorPos(&mut now) } != 0 {
                let next = (origin.x + now.x - start.x, origin.y + now.y - start.y);
                if next != last {
                    last = next;
                    unsafe {
                        SetWindowPos(
                            hwnd as _,
                            std::ptr::null_mut(),
                            next.0,
                            next.1,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    };
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        DRAGGING.store(false, Ordering::SeqCst);
    });
    Ok(())
}

#[cfg(not(windows))]
pub fn follow_pointer(app: &AppHandle) -> Result<(), String> {
    match main_window(app) {
        Some(window) => window.start_dragging().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// Moves and resizes in one step. Doing it in two makes the pill jump while its left edge is dragged.
#[cfg(windows)]
fn set_bounds(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    // The window has no frame or shadow, so its outer and inner sizes are the same.
    let done = unsafe {
        SetWindowPos(hwnd.0 as _, std::ptr::null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE)
    };
    if done == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_bounds(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) -> Result<(), String> {
    window
        .set_size(Size::Physical(tauri::PhysicalSize::new(width as u32, height as u32)))
        .map_err(|e| e.to_string())?;
    window.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string())
}

/// Resizes while keeping the corner nearest to the screen edge where it is, so growing and
/// shrinking again leaves the widget in the same place.
fn resize_in_place(window: &WebviewWindow, collapsed: bool) -> Result<(), String> {
    let before = (window.outer_position(), window.outer_size(), window.current_monitor());
    let size = frame(window, collapsed);
    window
        .set_size(Size::Logical(size))
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không đổi được kích thước cửa sổ", "Could not resize the window")))?;

    let (Ok(pos), Ok(old), Ok(Some(monitor))) = before else {
        return Ok(());
    };
    if !is_reasonable_position(WindowPos { x: pos.x, y: pos.y }) {
        return Ok(());
    }
    let scale = monitor.scale_factor();
    let new_w = (size.width * scale).round() as i32;
    let new_h = (size.height * scale).round() as i32;
    let work = monitor.work_area();
    let right_half = pos.x + old.width as i32 / 2 > work.position.x + work.size.width as i32 / 2;
    let bottom_half = pos.y + old.height as i32 / 2 > work.position.y + work.size.height as i32 / 2;
    let moved = WindowPos {
        x: if right_half { pos.x + old.width as i32 - new_w } else { pos.x },
        y: if bottom_half { pos.y + old.height as i32 - new_h } else { pos.y },
    };
    let clamped = clamp_to_visible_monitor(window, moved, collapsed);
    let _ = window.set_position(PhysicalPosition::new(clamped.x, clamped.y));
    Ok(())
}

pub fn set_settings_open(app: &AppHandle, open: bool) -> Result<(), String> {
    if SETTINGS_OPEN.swap(open, Ordering::Relaxed) == open {
        return Ok(());
    }
    let state = app.state::<ManagedState>();
    let (collapsed, size) = {
        let data = state.data.lock().expect("state mutex poisoned");
        (data.collapsed, data.widget_size)
    };
    if size != WidgetSize::Mini || collapsed {
        return Ok(());
    }
    match main_window(app) {
        Some(window) => resize_in_place(&window, collapsed),
        None => Ok(()),
    }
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
        resize_in_place(&window, collapsed)?;
    }
    state.save_now()?;
    emit_state(app);
    Ok(())
}

pub fn apply_window_geometry(window: &WebviewWindow, collapsed: bool, saved_pos: Option<WindowPos>) {
    let size = frame(window, collapsed);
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
        let size = frame(&window, collapsed);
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
    let size = frame(window, collapsed);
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

    let size = frame(window, collapsed);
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
        let mini = logical_size_for(false, WidgetSize::Mini);
        assert_eq!(mini.width, mini.height);
        assert!(mini.height < small.height);
        assert_eq!(shown_size(WidgetSize::Mini, true), WidgetSize::Large);
        assert_eq!(shown_size(WidgetSize::Mini, false), WidgetSize::Mini);
        let pill = logical_size_for(true, WidgetSize::Small);
        assert!(pill.width < full.width);
        assert!(pill.height < 64.0);
        let longer = pill_size(400, 100);
        assert_eq!((longer.width, longer.height), (400.0, PILL_HEIGHT));
        let clamped = pill_size(9999, 10);
        assert_eq!(clamped.width, 420.0 * 0.8);
    }
}
