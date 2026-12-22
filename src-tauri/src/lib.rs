mod hotkey;
mod ics;
mod secrets;
mod store;
mod tray;
mod window;

use crate::ics::{
    apply_completed_flags, fetch_ics_text, load_cache, parse_ics_feed, save_cache_atomic,
    DeadlinesCache, DeadlinesView, DEADLINES_CACHE_FILE,
};
use crate::store::{load_state, AppSnapshot, ManagedState, ThemeMode, WindowPos, STATE_FILE_NAME};
use chrono::Utc;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::ShortcutState;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const EVENT_DEADLINES_CHANGED: &str = "ciel://deadlines-changed";
const REFRESH_INTERVAL_SECS: u64 = 30 * 60;

pub struct DeadlinesStore {
    pub cache_path: PathBuf,
    pub cache: Mutex<DeadlinesCache>,
    pub last_error: Mutex<Option<String>>,
}

impl DeadlinesStore {
    pub fn new(cache_path: PathBuf) -> Self {
        let cache = load_cache(&cache_path);
        Self {
            cache_path,
            cache: Mutex::new(cache),
            last_error: Mutex::new(None),
        }
    }

    pub fn view(&self, state: &ManagedState) -> DeadlinesView {
        let completed: HashSet<String> = state
            .data
            .lock()
            .expect("state mutex poisoned")
            .completed_uids
            .iter()
            .cloned()
            .collect();
        let mut cache = self.cache.lock().expect("deadlines cache poisoned").clone();
        apply_completed_flags(&mut cache.items, &completed);
        let error = self.last_error.lock().expect("deadlines error poisoned").clone();
        DeadlinesView {
            has_feed_url: secrets::has_canvas_url(),
            fetched_at: cache.fetched_at,
            error,
            items: cache.items,
        }
    }
}

pub fn emit_deadlines(app: &AppHandle) {
    let state = app.state::<ManagedState>();
    let dl = app.state::<DeadlinesStore>();
    let _ = app.emit(EVENT_DEADLINES_CHANGED, dl.view(&state));
}

pub fn perform_deadlines_refresh(app: &AppHandle) -> Result<DeadlinesView, String> {
    let url = match secrets::get_canvas_url()? {
        Some(u) => u,
        None => {
            let dl = app.state::<DeadlinesStore>();
            *dl.last_error.lock().expect("deadlines error poisoned") = None;
            emit_deadlines(app);
            return Ok(dl.view(&app.state::<ManagedState>()));
        }
    };

    let fetch_res = fetch_ics_text(&url).and_then(|raw| {
        let now_secs = Utc::now().timestamp();
        let completed: HashSet<String> = app
            .state::<ManagedState>()
            .data
            .lock()
            .expect("state mutex poisoned")
            .completed_uids
            .iter()
            .cloned()
            .collect();
        parse_ics_feed(&raw, now_secs, &completed).map(|items| DeadlinesCache {
            fetched_at: Some(now_secs),
            items,
        })
    });

    let dl = app.state::<DeadlinesStore>();
    let state = app.state::<ManagedState>();

    match fetch_res {
        Ok(cache) => {
            let _ = save_cache_atomic(&dl.cache_path, &cache);
            *dl.cache.lock().expect("deadlines cache poisoned") = cache;
            *dl.last_error.lock().expect("deadlines error poisoned") = None;
            emit_deadlines(app);
            Ok(dl.view(&state))
        }
        Err(err) => {
            *dl.last_error.lock().expect("deadlines error poisoned") = Some(err.clone());
            emit_deadlines(app);
            Err(err)
        }
    }
}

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

#[tauri::command]
fn get_deadlines(
    state: tauri::State<'_, ManagedState>,
    dl: tauri::State<'_, DeadlinesStore>,
) -> DeadlinesView {
    dl.view(&state)
}

#[tauri::command]
fn set_canvas_url(app: AppHandle, url: String) -> Result<DeadlinesView, String> {
    secrets::set_canvas_url(&url)?;
    perform_deadlines_refresh(&app)
}

#[tauri::command]
fn clear_canvas_url(app: AppHandle) -> Result<DeadlinesView, String> {
    secrets::clear_canvas_url()?;
    let dl = app.state::<DeadlinesStore>();
    let empty = DeadlinesCache::default();
    let _ = save_cache_atomic(&dl.cache_path, &empty);
    *dl.cache.lock().expect("deadlines cache poisoned") = empty;
    *dl.last_error.lock().expect("deadlines error poisoned") = None;
    emit_deadlines(&app);
    Ok(dl.view(&app.state::<ManagedState>()))
}

#[tauri::command]
async fn refresh_deadlines(app: AppHandle) -> Result<DeadlinesView, String> {
    tauri::async_runtime::spawn_blocking(move || perform_deadlines_refresh(&app))
        .await
        .map_err(|e| format!("Lỗi tác vụ nền: {e}"))?
}

#[tauri::command]
fn toggle_deadline_completed(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    dl: tauri::State<'_, DeadlinesStore>,
    uid: String,
) -> Result<DeadlinesView, String> {
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        if let Some(pos) = data.completed_uids.iter().position(|id| id == &uid) {
            data.completed_uids.remove(pos);
        } else {
            data.completed_uids.push(uid);
        }
    }
    state.save_now()?;
    let view = dl.view(&state);
    let _ = app.emit(EVENT_DEADLINES_CHANGED, view.clone());
    Ok(view)
}

#[tauri::command]
fn open_https_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !secrets::is_valid_https_url(trimmed) {
        return Err("Chỉ mở đường dẫn https:// an toàn".to_string());
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["url.dll,FileProtocolHandler", trimmed]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()
            .map_err(|e| format!("Không mở được liên kết: {e}"))?;
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
        Err("Chỉ hỗ trợ trên Windows".to_string())
    }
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
            let cache_path = data_dir.join(DEADLINES_CACHE_FILE);
            let initial = load_state(&state_path);
            let pinned = initial.pinned;
            let collapsed = initial.collapsed;
            let saved_pos = initial.position;
            let initial_hotkey = initial.hotkey.clone();

            app.manage(ManagedState::new(state_path, initial));
            app.manage(DeadlinesStore::new(cache_path));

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

            // Background Canvas ICS refresh on startup and every 30 minutes.
            let refresh_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                if secrets::has_canvas_url() {
                    let _ = perform_deadlines_refresh(&refresh_handle);
                }
                std::thread::sleep(Duration::from_secs(REFRESH_INTERVAL_SECS));
            });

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
            get_deadlines,
            set_canvas_url,
            clear_canvas_url,
            refresh_deadlines,
            toggle_deadline_completed,
            open_https_url,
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
