use crate::store::ManagedState;
use crate::window;
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

pub struct TrayHandles {
    pub pin_item: Mutex<Option<CheckMenuItem<Wry>>>,
    pub collapse_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl Default for TrayHandles {
    fn default() -> Self {
        Self {
            pin_item: Mutex::new(None),
            collapse_item: Mutex::new(None),
        }
    }
}

pub fn init(app: &AppHandle, pinned: bool, collapsed: bool) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", "Hiện / Ẩn Ciel", true, None::<&str>)?;
    let collapse_item = CheckMenuItem::with_id(
        app,
        "collapse",
        "Thu gọn thành viên",
        true,
        collapsed,
        None::<&str>,
    )?;
    let pin_item = CheckMenuItem::with_id(
        app,
        "pin",
        "Ghim trên cùng",
        true,
        pinned,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(app, "settings", "Cài đặt", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "Thoát", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_item,
            &collapse_item,
            &pin_item,
            &settings_item,
            &sep,
            &quit_item,
        ],
    )?;

    let handles = app.state::<TrayHandles>();
    *handles.pin_item.lock().expect("tray pin poisoned") = Some(pin_item);
    *handles.collapse_item.lock().expect("tray collapse poisoned") = Some(collapse_item);

    let mut builder = TrayIconBuilder::with_id("ciel-tray")
        .menu(&menu)
        .tooltip("Ciel")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => window::toggle_visibility(app),
            "collapse" => {
                let next = {
                    let state = app.state::<ManagedState>();
                    let cur = state.data.lock().expect("state mutex poisoned").collapsed;
                    !cur
                };
                let _ = window::set_collapsed(app, next);
            }
            "pin" => {
                let next = {
                    let state = app.state::<ManagedState>();
                    let cur = state.data.lock().expect("state mutex poisoned").pinned;
                    !cur
                };
                let _ = window::set_pinned(app, next);
            }
            "settings" => window::open_settings(app),
            "quit" => {
                if let Some(win) = window::main_window(app) {
                    let state = app.state::<ManagedState>();
                    window::capture_current_position(&win, &state);
                    let _ = state.save_now();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::toggle_visibility(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

pub fn sync_pin_item(app: &AppHandle, pinned: bool) {
    if let Some(handles) = app.try_state::<TrayHandles>() {
        if let Some(item) = handles.pin_item.lock().expect("tray pin poisoned").as_ref() {
            let _ = item.set_checked(pinned);
        }
    }
}

pub fn sync_collapse_item(app: &AppHandle, collapsed: bool) {
    if let Some(handles) = app.try_state::<TrayHandles>() {
        if let Some(item) = handles
            .collapse_item
            .lock()
            .expect("tray collapse poisoned")
            .as_ref()
        {
            let _ = item.set_checked(collapsed);
        }
    }
}
