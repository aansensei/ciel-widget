use crate::lang::tr;
use crate::store::ManagedState;
use crate::window;
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

pub struct TrayHandles {
    pub toggle_item: Mutex<Option<MenuItem<Wry>>>,
    pub settings_item: Mutex<Option<MenuItem<Wry>>>,
    pub quit_item: Mutex<Option<MenuItem<Wry>>>,
    pub pin_item: Mutex<Option<CheckMenuItem<Wry>>>,
    pub collapse_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl Default for TrayHandles {
    fn default() -> Self {
        Self {
            toggle_item: Mutex::new(None),
            settings_item: Mutex::new(None),
            quit_item: Mutex::new(None),
            pin_item: Mutex::new(None),
            collapse_item: Mutex::new(None),
        }
    }
}

struct Labels {
    toggle: &'static str,
    collapse: &'static str,
    pin: &'static str,
    settings: &'static str,
    quit: &'static str,
}

fn labels() -> Labels {
    Labels {
        toggle: tr("Hiện / Ẩn Ciel", "Show / Hide Ciel"),
        collapse: tr("Thu gọn thành viên", "Collapse to pill"),
        pin: tr("Ghim trên cùng", "Always on top"),
        settings: tr("Cài đặt", "Settings"),
        quit: tr("Thoát", "Quit"),
    }
}

pub fn sync_language(app: &AppHandle) {
    let Some(handles) = app.try_state::<TrayHandles>() else {
        return;
    };
    let text = labels();
    if let Some(item) = handles.toggle_item.lock().expect("tray toggle poisoned").as_ref() {
        let _ = item.set_text(text.toggle);
    }
    if let Some(item) = handles.collapse_item.lock().expect("tray collapse poisoned").as_ref() {
        let _ = item.set_text(text.collapse);
    }
    if let Some(item) = handles.pin_item.lock().expect("tray pin poisoned").as_ref() {
        let _ = item.set_text(text.pin);
    }
    if let Some(item) = handles.settings_item.lock().expect("tray settings poisoned").as_ref() {
        let _ = item.set_text(text.settings);
    }
    if let Some(item) = handles.quit_item.lock().expect("tray quit poisoned").as_ref() {
        let _ = item.set_text(text.quit);
    };
}

pub fn init(app: &AppHandle, pinned: bool, collapsed: bool) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", labels().toggle, true, None::<&str>)?;
    let collapse_item = CheckMenuItem::with_id(
        app,
        "collapse",
        labels().collapse,
        true,
        collapsed,
        None::<&str>,
    )?;
    let pin_item = CheckMenuItem::with_id(
        app,
        "pin",
        labels().pin,
        true,
        pinned,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(app, "settings", labels().settings, true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", labels().quit, true, None::<&str>)?;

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
    *handles.toggle_item.lock().expect("tray toggle poisoned") = Some(toggle_item);
    *handles.settings_item.lock().expect("tray settings poisoned") = Some(settings_item);
    *handles.quit_item.lock().expect("tray quit poisoned") = Some(quit_item);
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
            "quit" => window::quit(app),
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
