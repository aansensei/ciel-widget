mod hotkey;
mod store;
mod tray;
mod window;

use crate::store::{load_state, AppSnapshot, ManagedState, ThemeMode, WindowPos, STATE_FILE_NAME};
use std::time::Duration;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{ManagerExt, MacosLauncher};
use tauri_plugin_global_shortcut::ShortcutState;

pub fn is_autostart_enabled(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn get_app_state(app: AppHandle, state: tauri::State<'_, ManagedState>) -> AppSnapshot {
    state.snapshot(is_autostart_enabled(&app))
}

#[tauri::command]
fn ready_to_show(app: AppHandle) {
    if let Some(win) = window::main_window(&app) {
        if !win.is_visible().unwrap_or(false) {
            window::show_and_focus(&win);
        }
    }
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    if let Some(win) = window::main_window(&app) {
        window::hide_and_flush(&app, &win);
    }
}

#[tauri::command]
fn toggle_pin(app: AppHandle, state: tauri::State<'_, ManagedState>) -> Result<bool, String> {
    let next = !state.data.lock().expect("state mutex poisoned").pinned;
    window::set_pinned(&app, next)
}

#[tauri::command]
fn toggle_collapse(app: AppHandle, state: tauri::State<'_, ManagedState>) -> Result<bool, String> {
    let next = !state.data.lock().expect("state mutex poisoned").collapsed;
    window::set_collapsed(&app, next)
}

#[tauri::command]
fn set_theme(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    theme: ThemeMode,
) -> Result<ThemeMode, String> {
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.theme = theme;
    }
    state.save_now()?;
    window::emit_state(&app);
    Ok(theme)
}

#[tauri::command]
fn set_hotkey(app: AppHandle, hotkey_str: String) -> Result<String, String> {
    hotkey::update_hotkey(&app, &hotkey_str)
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Không bật được tự chạy khi mở Windows: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Không tắt được tự chạy khi mở Windows: {e}"))?;
    }
    let actual = manager.is_enabled().unwrap_or(enabled);
    window::emit_state(&app);
    Ok(actual)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        window::toggle_visibility(app);
                    }
                })
                .build(),
        )
        .manage(tray::TrayHandles::default())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let state_path = data_dir.join(STATE_FILE_NAME);
            let initial = load_state(&state_path);
            let pinned = initial.pinned;
            let collapsed = initial.collapsed;
            let saved_pos = initial.position;
            let initial_hotkey = initial.hotkey.clone();

            app.manage(ManagedState::new(state_path, initial));

            if let Some(win) = window::main_window(app.handle()) {
                let _ = win.set_always_on_top(pinned);
                window::apply_window_geometry(&win, collapsed, saved_pos);

                let handle = app.handle().clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::Moved(pos) => {
                        let wp = WindowPos { x: pos.x, y: pos.y };
                        if !window::is_reasonable_position(wp) {
                            return;
                        }
                        let state = handle.state::<ManagedState>();
                        let gen = {
                            let mut data = state.data.lock().expect("state mutex poisoned");
                            if data.position == Some(wp) {
                                return;
                            }
                            data.position = Some(wp);
                            state.next_save_gen()
                        };
                        let bg_handle = handle.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(350));
                            let st = bg_handle.state::<ManagedState>();
                            if st.current_save_gen() == gen {
                                let _ = st.save_now();
                            }
                        });
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        if let Some(w) = window::main_window(&handle) {
                            window::hide_and_flush(&handle, &w);
                        }
                    }
                    _ => {}
                });
            }

            tray::init(app.handle(), pinned, collapsed)?;
            hotkey::register_initial(app.handle(), &initial_hotkey);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            ready_to_show,
            hide_window,
            toggle_pin,
            toggle_collapse,
            set_theme,
            set_hotkey,
            set_autostart,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Ciel");

    app.run(|handle, event| {
        if let RunEvent::ExitRequested { .. } = event {
            if let Some(win) = window::main_window(handle) {
                let state = handle.state::<ManagedState>();
                window::capture_current_position(&win, &state);
                let _ = state.save_now();
            }
        }
    });
}
