mod gcal;
mod hotkey;
mod ics;
mod lang;
mod next_action;
mod projects;
mod quota;
mod secrets;
mod store;
mod tray;
mod window;

use crate::gcal::{GcalStore, GcalView};

use crate::ics::{
    apply_completed_flags, fetch_ics_text, load_cache, parse_ics_feed, save_cache_atomic,
    DeadlinesCache, DeadlinesView, DEADLINES_CACHE_FILE,
};
use crate::next_action::{compute_next_action, NextActionResponse};
use crate::projects::{
    apply_project_update, build_manual_project, build_project_from_folder, enrich_project,
    open_editor, open_folder, open_terminal, ProjectEntry, ProjectView,
};
use crate::quota::{
    fetch_antigravity_quota, fetch_codex_quota, handle_claude_statusline_cli, load_claude_quota,
    now_millis, Quota, QuotaProvider, QuotaStatus,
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
pub const EVENT_GCAL_CHANGED: &str = "ciel://gcal-changed";
pub const EVENT_QUOTAS_CHANGED: &str = "ciel://quotas-changed";
pub const EVENT_PROJECTS_CHANGED: &str = "ciel://projects-changed";
const REFRESH_INTERVAL_SECS: u64 = 30 * 60;
const QUOTA_REFRESH_INTERVAL_SECS: u64 = 10 * 60;
const CLAUDE_QUOTA_FILE: &str = "claude-quota.json";

pub fn default_claude_quota_path() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata)
            .join("com.annguyen.ciel")
            .join(CLAUDE_QUOTA_FILE)
    } else {
        std::env::temp_dir().join("ciel").join(CLAUDE_QUOTA_FILE)
    }
}

pub fn run_claude_statusline_mode() -> i32 {
    let quota_path = default_claude_quota_path();
    lang::set(load_state(&quota_path.with_file_name(STATE_FILE_NAME)).language);
    handle_claude_statusline_cli(&quota_path)
}

pub struct QuotaStore {
    pub claude_path: PathBuf,
    pub codex: Mutex<Quota>,
    pub antigravity: Mutex<Quota>,
}

impl QuotaStore {
    pub fn new(claude_path: PathBuf) -> Self {
        Self {
            claude_path,
            codex: Mutex::new(Quota {
                provider: QuotaProvider::Codex,
                windows: Vec::new(),
                fetched_at: 0,
                status: QuotaStatus::Error,
            }),
            antigravity: Mutex::new(Quota {
                provider: QuotaProvider::Antigravity,
                windows: Vec::new(),
                fetched_at: 0,
                status: QuotaStatus::Error,
            }),
        }
    }

    pub fn snapshot(&self) -> Vec<Quota> {
        let claude = load_claude_quota(&self.claude_path, now_millis());
        let codex = self.codex.lock().expect("codex quota poisoned").clone();
        let agy = self
            .antigravity
            .lock()
            .expect("antigravity quota poisoned")
            .clone();
        vec![claude, codex, agy]
    }
}

pub fn perform_quotas_refresh(app: &AppHandle) -> Vec<Quota> {
    let codex_handle = std::thread::spawn(fetch_codex_quota);
    let agy_handle = std::thread::spawn(fetch_antigravity_quota);

    let codex = codex_handle.join().unwrap_or(Quota {
        provider: QuotaProvider::Codex,
        windows: Vec::new(),
        fetched_at: now_millis(),
        status: QuotaStatus::Error,
    });
    let agy = agy_handle.join().unwrap_or(Quota {
        provider: QuotaProvider::Antigravity,
        windows: Vec::new(),
        fetched_at: now_millis(),
        status: QuotaStatus::Error,
    });

    let qs = app.state::<QuotaStore>();
    *qs.codex.lock().expect("codex quota poisoned") = codex;
    *qs.antigravity.lock().expect("antigravity quota poisoned") = agy;

    let list = qs.snapshot();
    let _ = app.emit(EVENT_QUOTAS_CHANGED, list.clone());
    list
}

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
fn quit_app(app: AppHandle) {
    window::quit(&app);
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

pub fn emit_gcal(app: &AppHandle) {
    let gs = app.state::<GcalStore>();
    let _ = app.emit(EVENT_GCAL_CHANGED, gs.view());
}

fn perform_gcal_refresh(app: &AppHandle) -> Result<GcalView, String> {
    let gs = app.state::<GcalStore>();
    if !secrets::has_gcal_refresh_token() {
        *gs.last_error.lock().expect("gcal error poisoned") = None;
        emit_gcal(app);
        return Ok(gs.view());
    }
    let res = gcal::fetch_events(&gs);
    if let Err(ref err) = res {
        *gs.last_error.lock().expect("gcal error poisoned") = Some(err.clone());
    }
    emit_gcal(app);
    res.map(|_| gs.view())
}

#[tauri::command]
fn set_language(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    dl: tauri::State<'_, DeadlinesStore>,
    gs: tauri::State<'_, GcalStore>,
    language: lang::Language,
) -> Result<(), String> {
    state.data.lock().expect("state mutex poisoned").language = language;
    lang::set(language);
    hotkey::relocalize_error(&state);
    *dl.last_error.lock().expect("deadlines error poisoned") = None;
    *gs.last_error.lock().expect("gcal error poisoned") = None;
    state.save_now()?;
    tray::sync_language(&app);
    window::emit_state(&app);
    emit_deadlines(&app);
    emit_gcal(&app);
    Ok(())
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
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không bật được tự chạy khi mở Windows", "Could not enable start with Windows")))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không tắt được tự chạy khi mở Windows", "Could not disable start with Windows")))?;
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
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tác vụ nền", "Background task failed")))?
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
fn get_quotas(qs: tauri::State<'_, QuotaStore>) -> Vec<Quota> {
    qs.snapshot()
}

#[tauri::command]
async fn refresh_quotas(app: AppHandle) -> Result<Vec<Quota>, String> {
    tauri::async_runtime::spawn_blocking(move || perform_quotas_refresh(&app))
        .await
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tác vụ nền quota", "Quota background task failed")))
}

fn projects_snapshot(state: &ManagedState) -> Vec<ProjectView> {
    let entries: Vec<ProjectEntry> = state
        .data
        .lock()
        .expect("state mutex poisoned")
        .projects
        .clone();
    let mut views: Vec<ProjectView> = entries.iter().map(enrich_project).collect();
    views.sort_by(|a, b| {
        b.last_modified_at
            .unwrap_or(0)
            .cmp(&a.last_modified_at.unwrap_or(0))
    });
    views
}

fn emit_projects(app: &AppHandle) {
    let state = app.state::<ManagedState>();
    let _ = app.emit(EVENT_PROJECTS_CHANGED, projects_snapshot(&state));
}

#[tauri::command]
async fn get_projects(app: AppHandle) -> Result<Vec<ProjectView>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ManagedState>();
        projects_snapshot(&state)
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi đọc việc đang dở", "Could not read your work in progress")))
}

#[tauri::command]
fn add_project_folder(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    folder: String,
) -> Result<Vec<ProjectView>, String> {
    let path = PathBuf::from(folder.trim());
    let entry = build_project_from_folder(&path)?;
    let normalized = path.to_string_lossy().to_lowercase();
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        let exists = data.projects.iter().any(|p| {
            p.folder
                .as_deref()
                .map(|f| f.to_lowercase() == normalized)
                .unwrap_or(false)
        });
        if !exists {
            data.projects.push(entry);
        }
    }
    state.save_now()?;
    let views = projects_snapshot(&state);
    let _ = app.emit(EVENT_PROJECTS_CHANGED, views.clone());
    Ok(views)
}

#[tauri::command]
fn remove_project(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    id: String,
) -> Result<Vec<ProjectView>, String> {
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.projects.retain(|p| p.id != id);
    }
    state.save_now()?;
    let views = projects_snapshot(&state);
    let _ = app.emit(EVENT_PROJECTS_CHANGED, views.clone());
    Ok(views)
}

#[tauri::command]
fn update_project_next_step(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    id: String,
    next_step: String,
) -> Result<Vec<ProjectView>, String> {
    let trimmed = next_step.trim();
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        if let Some(proj) = data.projects.iter_mut().find(|p| p.id == id) {
            proj.next_step = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
    }
    state.save_now()?;
    let views = projects_snapshot(&state);
    let _ = app.emit(EVENT_PROJECTS_CHANGED, views.clone());
    Ok(views)
}

#[tauri::command]
fn create_project(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    name: String,
    next_step: Option<String>,
    url: Option<String>,
    due_at: Option<i64>,
) -> Result<Vec<ProjectView>, String> {
    let entry = build_manual_project(&name, next_step.as_deref(), url.as_deref(), due_at)?;
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.projects.push(entry);
    }
    state.save_now()?;
    let views = projects_snapshot(&state);
    let _ = app.emit(EVENT_PROJECTS_CHANGED, views.clone());
    Ok(views)
}

#[tauri::command]
fn update_project(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    id: String,
    name: String,
    next_step: Option<String>,
    url: Option<String>,
    due_at: Option<i64>,
) -> Result<Vec<ProjectView>, String> {
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        let proj = data
            .projects
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| crate::lang::tr("Không tìm thấy việc này", "This item no longer exists").to_string())?;
        apply_project_update(proj, &name, next_step.as_deref(), url.as_deref(), due_at)?;
    }
    state.save_now()?;
    let views = projects_snapshot(&state);
    let _ = app.emit(EVENT_PROJECTS_CHANGED, views.clone());
    Ok(views)
}

#[tauri::command]
fn open_project_target(
    state: tauri::State<'_, ManagedState>,
    id: String,
    target: String,
) -> Result<(), String> {
    let entry = state
        .data
        .lock()
        .expect("state mutex poisoned")
        .projects
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| crate::lang::tr("Không tìm thấy việc này", "This item no longer exists").to_string())?;

    match target.as_str() {
        "folder" => {
            let folder = entry.folder.ok_or_else(|| crate::lang::tr("Việc này chưa gắn thư mục", "No folder is attached to this item").to_string())?;
            open_folder(&folder)
        }
        "editor" => {
            let folder = entry.folder.ok_or_else(|| crate::lang::tr("Việc này chưa gắn thư mục", "No folder is attached to this item").to_string())?;
            open_editor(&folder)
        }
        "terminal" => {
            let folder = entry.folder.ok_or_else(|| crate::lang::tr("Việc này chưa gắn thư mục", "No folder is attached to this item").to_string())?;
            open_terminal(&folder)
        }
        "link" => {
            let url = entry.url.ok_or_else(|| crate::lang::tr("Việc này chưa gắn link", "No link is attached to this item").to_string())?;
            open_https_url(url)
        }
        _ => Err(crate::lang::tr("Hành động mở không hợp lệ", "Unknown open action").to_string()),
    }
}

#[tauri::command]
fn get_gcal(gs: tauri::State<'_, GcalStore>) -> GcalView {
    gs.view()
}

#[tauri::command]
fn save_gcal_credentials(
    app: AppHandle,
    client_id: String,
    client_secret: String,
) -> Result<GcalView, String> {
    secrets::set_gcal_credentials(&client_id, &client_secret)?;
    let gs = app.state::<GcalStore>();
    *gs.last_error.lock().expect("gcal error poisoned") = None;
    emit_gcal(&app);
    Ok(gs.view())
}

#[tauri::command]
fn clear_gcal_credentials(app: AppHandle) -> Result<GcalView, String> {
    let gs = app.state::<GcalStore>();
    let _ = gcal::disconnect(&gs);
    secrets::clear_gcal_credentials()?;
    gs.clear_runtime();
    *gs.last_error.lock().expect("gcal error poisoned") = None;
    emit_gcal(&app);
    Ok(gs.view())
}

#[tauri::command]
async fn connect_gcal(app: AppHandle) -> Result<GcalView, String> {
    let app_for_task = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let gs = app_for_task.state::<GcalStore>();
        let browser_app = app_for_task.clone();
        let res = gcal::connect_interactive(&gs, move |url| {
            open_https_url(url.to_string()).or_else(|e| {
                let _ = browser_app;
                Err(e)
            })
        });
        emit_gcal(&app_for_task);
        res?;
        let _ = perform_gcal_refresh(&app_for_task);
        Ok(gs.view())
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tác vụ Google", "Google task failed")))?
}

#[tauri::command]
async fn disconnect_gcal(app: AppHandle) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let gs = app.state::<GcalStore>();
        let res = gcal::disconnect(&gs);
        emit_gcal(&app);
        res.map(|()| gs.view())
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi ngắt kết nối Google", "Google disconnect failed")))?
}

#[tauri::command]
async fn refresh_gcal(app: AppHandle) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || perform_gcal_refresh(&app))
        .await
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tải lịch Google", "Google refresh failed")))?
}

#[tauri::command]
async fn create_gcal_event(
    app: AppHandle,
    title: String,
    date_key: String,
    start_time: Option<String>,
    duration_mins: Option<i64>,
) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let gs = app.state::<GcalStore>();
        let res = gcal::create_event(&gs, &title, &date_key, start_time.as_deref(), duration_mins);
        emit_gcal(&app);
        res.map(|_| gs.view())
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tạo sự kiện Google", "Google event create failed")))?
}

#[tauri::command]
async fn update_gcal_event(
    app: AppHandle,
    event_id: String,
    title: String,
    date_key: String,
    start_time: Option<String>,
    duration_mins: Option<i64>,
) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let gs = app.state::<GcalStore>();
        let res = gcal::update_event(
            &gs,
            &event_id,
            &title,
            &date_key,
            start_time.as_deref(),
            duration_mins,
        );
        emit_gcal(&app);
        res.map(|_| gs.view())
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi sửa sự kiện Google", "Google event update failed")))?
}

#[tauri::command]
async fn delete_gcal_event(app: AppHandle, event_id: String) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let gs = app.state::<GcalStore>();
        let res = gcal::delete_event(&gs, &event_id);
        emit_gcal(&app);
        res.map(|_| gs.view())
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi xóa sự kiện Google", "Google event delete failed")))?
}

#[tauri::command]
fn get_next_action(
    state: tauri::State<'_, ManagedState>,
    dl: tauri::State<'_, DeadlinesStore>,
    gs: tauri::State<'_, GcalStore>,
    qs: tauri::State<'_, QuotaStore>,
    skip_index: usize,
) -> NextActionResponse {
    let mut combined = dl.view(&state).items;
    combined.extend(gs.deadline_items());
    let projects = projects_snapshot(&state);
    let quotas = qs.snapshot();
    let now_secs = Utc::now().timestamp();
    compute_next_action(&combined, &projects, &quotas, now_secs, skip_index)
}

#[tauri::command]
fn open_https_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !secrets::is_valid_https_url(trimmed) {
        return Err(crate::lang::tr("Chỉ mở đường dẫn https:// an toàn", "Only safe https:// links can be opened").to_string());
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["url.dll,FileProtocolHandler", trimmed]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mở được liên kết", "Could not open the link")))?;
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
        Err(crate::lang::tr("Chỉ hỗ trợ trên Windows", "Windows only").to_string())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Must stay the first plugin: a second launch only brings the running window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = window::main_window(app) {
                window::show_and_focus(&win);
            }
        }))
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
            let claude_path = data_dir.join(CLAUDE_QUOTA_FILE);
            let initial = load_state(&state_path);
            lang::set(initial.language);
            let pinned = initial.pinned;
            let collapsed = initial.collapsed;
            let saved_pos = initial.position;
            let initial_hotkey = initial.hotkey.clone();

            app.manage(ManagedState::new(state_path, initial));
            app.manage(DeadlinesStore::new(cache_path));
            app.manage(GcalStore::default());
            app.manage(QuotaStore::new(claude_path));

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
                    WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                        let mut changed = false;
                        for path in paths {
                            if path.is_dir() {
                                if let Ok(entry) = build_project_from_folder(path) {
                                    let norm = path.to_string_lossy().to_lowercase();
                                    let st = handle.state::<ManagedState>();
                                    let mut data = st.data.lock().expect("state mutex poisoned");
                                    let exists = data.projects.iter().any(|p| {
                                        p.folder
                                            .as_deref()
                                            .map(|f| f.to_lowercase() == norm)
                                            .unwrap_or(false)
                                    });
                                    if !exists {
                                        data.projects.push(entry);
                                        changed = true;
                                    }
                                }
                            }
                        }
                        if changed {
                            let st = handle.state::<ManagedState>();
                            let _ = st.save_now();
                            emit_projects(&handle);
                        }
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

            // Background Canvas ICS and Google Calendar refresh on startup and every 30 minutes.
            let refresh_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                if secrets::has_canvas_url() {
                    let _ = perform_deadlines_refresh(&refresh_handle);
                }
                if secrets::has_gcal_refresh_token() {
                    let _ = perform_gcal_refresh(&refresh_handle);
                }
                std::thread::sleep(Duration::from_secs(REFRESH_INTERVAL_SECS));
            });

            // Background Quota refresh on startup and every 10 minutes.
            let quota_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                let _ = perform_quotas_refresh(&quota_handle);
                std::thread::sleep(Duration::from_secs(QUOTA_REFRESH_INTERVAL_SECS));
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            ready_to_show,
            hide_window,
            quit_app,
            toggle_pin,
            toggle_collapse,
            set_theme,
            set_language,
            set_hotkey,
            set_autostart,
            get_deadlines,
            set_canvas_url,
            clear_canvas_url,
            refresh_deadlines,
            toggle_deadline_completed,
            get_quotas,
            refresh_quotas,
            get_projects,
            add_project_folder,
            create_project,
            update_project,
            remove_project,
            update_project_next_step,
            open_project_target,
            get_next_action,
            get_gcal,
            save_gcal_credentials,
            clear_gcal_credentials,
            connect_gcal,
            disconnect_gcal,
            refresh_gcal,
            create_gcal_event,
            update_gcal_event,
            delete_gcal_event,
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
