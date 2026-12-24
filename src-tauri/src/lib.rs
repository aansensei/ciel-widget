mod agents;
mod gcal;
mod hotkey;
mod ics;
mod layer;
mod lang;
mod next_action;
mod outlook;
mod projects;
mod quota;
mod resets;
mod secrets;
mod store;
mod tray;
mod window;

use crate::agents::{AgentEvent, AgentSource, CodexCache};
use crate::gcal::{GcalStore, GcalView, Provider};
use crate::secrets::FeedSlot;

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
    fetch_antigravity_quota, fetch_claude_quota, fetch_codex_quota, handle_claude_statusline_cli,
    load_claude_quota, now_millis, Quota, QuotaProvider, QuotaStatus, CLAUDE_STALE_AFTER_MS,
};
use crate::store::{
    load_state, AppSnapshot, ManagedState, Section, ThemeMode, WidgetSize, WindowPos, STATE_FILE_NAME,
};
use chrono::Utc;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_notification::NotificationExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const EVENT_DEADLINES_CHANGED: &str = "ciel://deadlines-changed";
pub const EVENT_GCAL_CHANGED: &str = "ciel://gcal-changed";
pub const EVENT_QUOTAS_CHANGED: &str = "ciel://quotas-changed";
pub const EVENT_PROJECTS_CHANGED: &str = "ciel://projects-changed";
pub const EVENT_AGENTS_CHANGED: &str = "ciel://agents-changed";
const AGENT_POLL_SECS: u64 = 5;
const RESET_POLL_SECS: u64 = 30;
const MAX_DISMISSED_AGENTS: usize = 200;
const MAX_NOTICES_AT_ONCE: usize = 3;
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

pub fn run_agent_hook_mode(tool: &str) -> i32 {
    agents::run_hook_mode(tool)
}

pub fn run_claude_statusline_mode() -> i32 {
    let quota_path = default_claude_quota_path();
    lang::set(load_state(&quota_path.with_file_name(STATE_FILE_NAME)).language);
    handle_claude_statusline_cli(&quota_path)
}

pub struct QuotaStore {
    pub claude_path: PathBuf,
    /// Last answer from the Claude CLI; the status line file is used until there is one.
    pub claude_cli: Mutex<Option<Quota>>,
    pub codex: Mutex<Quota>,
    pub antigravity: Mutex<Quota>,
}

impl QuotaStore {
    pub fn new(claude_path: PathBuf) -> Self {
        Self {
            claude_path,
            claude_cli: Mutex::new(None),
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
        let cli = self.claude_cli.lock().expect("claude quota poisoned").clone();
        let claude = match cli {
            Some(mut q) => {
                if now_millis() - q.fetched_at > CLAUDE_STALE_AFTER_MS {
                    q.status = QuotaStatus::Stale;
                }
                q
            }
            None => load_claude_quota(&self.claude_path, now_millis()),
        };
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
    let claude_handle = std::thread::spawn(fetch_claude_quota);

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
    // A failed fetch keeps the previous numbers, which then age into stale.
    if let Some(claude) = claude_handle.join().ok().flatten() {
        *qs.claude_cli.lock().expect("claude quota poisoned") = Some(claude);
    }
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
            has_outlook_link: secrets::has_feed_url(FeedSlot::Outlook),
            has_apple_link: secrets::has_feed_url(FeedSlot::Apple),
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

/// Uid prefixes of the read only subscriptions; Canvas items carry none.
const LINK_FEEDS: [(&str, FeedSlot); 2] = [
    ("outlook-link:", FeedSlot::Outlook),
    ("apple-link:", FeedSlot::Apple),
];

fn feed_name(prefix: &str) -> &'static str {
    match prefix {
        "outlook-link:" => "Outlook",
        "apple-link:" => "Apple",
        _ => "Canvas",
    }
}

fn feed_sources() -> Result<Vec<(&'static str, String)>, String> {
    let mut sources = Vec::new();
    if let Some(url) = secrets::get_canvas_url()? {
        sources.push(("", url));
    }
    for (prefix, slot) in LINK_FEEDS {
        if let Some(url) = secrets::get_feed_url(slot)? {
            sources.push((prefix, url));
        }
    }
    Ok(sources)
}

fn belongs_to(prefix: &str, uid: &str) -> bool {
    if prefix.is_empty() {
        !LINK_FEEDS.iter().any(|(other, _)| uid.starts_with(other))
    } else {
        uid.starts_with(prefix)
    }
}

pub fn perform_deadlines_refresh(app: &AppHandle) -> Result<DeadlinesView, String> {
    let sources = feed_sources()?;
    let dl = app.state::<DeadlinesStore>();
    let state = app.state::<ManagedState>();
    if sources.is_empty() {
        *dl.last_error.lock().expect("deadlines error poisoned") = None;
        emit_deadlines(app);
        return Ok(dl.view(&state));
    }

    let now_secs = Utc::now().timestamp();
    let completed: HashSet<String> = state
        .data
        .lock()
        .expect("state mutex poisoned")
        .completed_uids
        .iter()
        .cloned()
        .collect();
    let previous = dl.cache.lock().expect("deadlines cache poisoned").clone();

    let mut items = Vec::new();
    let mut error = None;
    let mut any_ok = false;
    for (prefix, url) in sources {
        match fetch_ics_text(&url).and_then(|raw| parse_ics_feed(&raw, now_secs, &completed)) {
            Ok(mut fetched) => {
                any_ok = true;
                if !prefix.is_empty() {
                    // Personal calendars carry years of history; only what is ahead matters.
                    fetched.retain(|item| {
                        item.due_at >= now_secs - 3600 && item.due_at <= now_secs + 35 * 86_400
                    });
                    for item in &mut fetched {
                        item.uid = format!("{prefix}{}", item.uid);
                        item.base_uid = format!("{prefix}{}", item.base_uid);
                    }
                }
                items.extend(fetched);
            }
            // A source that fails keeps what it showed last time.
            Err(err) => {
                items.extend(
                    previous
                        .items
                        .iter()
                        .filter(|item| belongs_to(prefix, &item.uid))
                        .cloned(),
                );
                error = Some(format!("{}: {err}", feed_name(prefix)));
            }
        }
    }
    items.sort_by_key(|item| (item.due_at, item.uid.clone()));

    let cache = DeadlinesCache {
        fetched_at: if any_ok { Some(now_secs) } else { previous.fetched_at },
        items,
    };
    let _ = save_cache_atomic(&dl.cache_path, &cache);
    *dl.cache.lock().expect("deadlines cache poisoned") = cache;
    *dl.last_error.lock().expect("deadlines error poisoned") = error.clone();
    emit_deadlines(app);
    match error {
        Some(err) => Err(err),
        None => Ok(dl.view(&state)),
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

pub struct Calendars {
    google: GcalStore,
    outlook: GcalStore,
}

impl Calendars {
    fn get(&self, provider: Provider) -> &GcalStore {
        match provider {
            Provider::Google => &self.google,
            Provider::Outlook => &self.outlook,
        }
    }

    fn all(&self) -> [&GcalStore; 2] {
        [&self.google, &self.outlook]
    }
}

pub fn emit_gcal(app: &AppHandle, provider: Provider) {
    let calendars = app.state::<Calendars>();
    let _ = app.emit(EVENT_GCAL_CHANGED, calendars.get(provider).view());
}

fn perform_gcal_refresh(app: &AppHandle, provider: Provider) -> Result<GcalView, String> {
    let calendars = app.state::<Calendars>();
    let gs = calendars.get(provider);
    if !gs.has_refresh_token() {
        *gs.last_error.lock().expect("gcal error poisoned") = None;
        emit_gcal(app, provider);
        return Ok(gs.view());
    }
    let res = gcal::fetch_events(gs);
    if let Err(ref err) = res {
        *gs.last_error.lock().expect("gcal error poisoned") = Some(err.clone());
    }
    emit_gcal(app, provider);
    res.map(|_| gs.view())
}

#[tauri::command]
fn set_quota_tab(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    tab: store::QuotaTab,
) -> Result<(), String> {
    state.data.lock().expect("state mutex poisoned").quota_tab = tab;
    state.save_now()?;
    window::emit_state(&app);
    Ok(())
}

#[tauri::command]
fn set_language(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    dl: tauri::State<'_, DeadlinesStore>,
    calendars: tauri::State<'_, Calendars>,
    language: lang::Language,
) -> Result<(), String> {
    state.data.lock().expect("state mutex poisoned").language = language;
    lang::set(language);
    hotkey::relocalize_error(&state);
    *dl.last_error.lock().expect("deadlines error poisoned") = None;
    for store in calendars.all() {
        *store.last_error.lock().expect("gcal error poisoned") = None;
    }
    state.save_now()?;
    tray::sync_language(&app);
    window::emit_state(&app);
    emit_deadlines(&app);
    emit_gcal(&app, Provider::Google);
    emit_gcal(&app, Provider::Outlook);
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
    Ok(forget_feed(&app, ""))
}

fn forget_feed(app: &AppHandle, prefix: &str) -> DeadlinesView {
    let dl = app.state::<DeadlinesStore>();
    let cache = {
        let mut cache = dl.cache.lock().expect("deadlines cache poisoned");
        cache.items.retain(|item| !belongs_to(prefix, &item.uid));
        cache.clone()
    };
    let _ = save_cache_atomic(&dl.cache_path, &cache);
    *dl.last_error.lock().expect("deadlines error poisoned") = None;
    emit_deadlines(app);
    dl.view(&app.state::<ManagedState>())
}

#[tauri::command]
async fn set_link_feed(
    app: AppHandle,
    slot: FeedSlot,
    url: String,
) -> Result<DeadlinesView, String> {
    secrets::set_feed_url(slot, &url)?;
    tauri::async_runtime::spawn_blocking(move || perform_deadlines_refresh(&app))
        .await
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tác vụ nền", "Background task failed")))?
}

#[tauri::command]
fn clear_link_feed(app: AppHandle, slot: FeedSlot) -> Result<DeadlinesView, String> {
    secrets::clear_feed_url(slot)?;
    let prefix = LINK_FEEDS
        .iter()
        .find(|(_, s)| *s == slot)
        .map_or("outlook-link:", |(p, _)| p);
    Ok(forget_feed(&app, prefix))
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
fn get_gcal(calendars: tauri::State<'_, Calendars>, provider: Provider) -> GcalView {
    calendars.get(provider).view()
}

/// Runs a calendar call off the UI thread and publishes the account's state afterwards.
async fn with_calendar(
    app: AppHandle,
    provider: Provider,
    job: impl FnOnce(&AppHandle, &GcalStore) -> Result<(), String> + Send + 'static,
) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let calendars = app.state::<Calendars>();
        let store = calendars.get(provider);
        let result = job(&app, store);
        emit_gcal(&app, provider);
        result.map(|()| store.view())
    })
    .await
    .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tác vụ lịch", "Calendar task failed")))?
}

#[tauri::command]
fn save_gcal_credentials(
    app: AppHandle,
    provider: Provider,
    client_id: String,
    client_secret: String,
) -> Result<GcalView, String> {
    match provider {
        Provider::Google => secrets::set_gcal_credentials(&client_id, &client_secret)?,
        Provider::Outlook => secrets::set_outlook_client_id(&client_id)?,
    }
    let calendars = app.state::<Calendars>();
    let gs = calendars.get(provider);
    *gs.last_error.lock().expect("gcal error poisoned") = None;
    emit_gcal(&app, provider);
    Ok(gs.view())
}

#[tauri::command]
fn clear_gcal_credentials(app: AppHandle, provider: Provider) -> Result<GcalView, String> {
    let calendars = app.state::<Calendars>();
    let gs = calendars.get(provider);
    let _ = gcal::disconnect(gs);
    match provider {
        Provider::Google => secrets::clear_gcal_credentials()?,
        Provider::Outlook => secrets::clear_outlook_client_id()?,
    }
    gs.clear_runtime();
    *gs.last_error.lock().expect("gcal error poisoned") = None;
    emit_gcal(&app, provider);
    Ok(gs.view())
}

#[tauri::command]
async fn connect_gcal(app: AppHandle, provider: Provider) -> Result<GcalView, String> {
    with_calendar(app, provider, move |app, store| {
        gcal::connect_interactive(store, |url| open_https_url(url.to_string()))?;
        let _ = perform_gcal_refresh(app, provider);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn disconnect_gcal(app: AppHandle, provider: Provider) -> Result<GcalView, String> {
    with_calendar(app, provider, |_, store| gcal::disconnect(store)).await
}

#[tauri::command]
async fn refresh_gcal(app: AppHandle, provider: Provider) -> Result<GcalView, String> {
    tauri::async_runtime::spawn_blocking(move || perform_gcal_refresh(&app, provider))
        .await
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tải lịch", "Calendar refresh failed")))?
}

#[tauri::command]
async fn create_gcal_event(
    app: AppHandle,
    provider: Provider,
    title: String,
    date_key: String,
    start_time: Option<String>,
    duration_mins: Option<i64>,
) -> Result<GcalView, String> {
    with_calendar(app, provider, move |_, store| {
        gcal::create_event(store, &title, &date_key, start_time.as_deref(), duration_mins)
            .map(|_| ())
    })
    .await
}

#[tauri::command]
async fn update_gcal_event(
    app: AppHandle,
    provider: Provider,
    event_id: String,
    title: String,
    date_key: String,
    start_time: Option<String>,
    duration_mins: Option<i64>,
) -> Result<GcalView, String> {
    with_calendar(app, provider, move |_, store| {
        gcal::update_event(
            store,
            &event_id,
            &title,
            &date_key,
            start_time.as_deref(),
            duration_mins,
        )
        .map(|_| ())
    })
    .await
}

#[tauri::command]
async fn delete_gcal_event(
    app: AppHandle,
    provider: Provider,
    event_id: String,
) -> Result<GcalView, String> {
    with_calendar(app, provider, move |_, store| {
        gcal::delete_event(store, &event_id).map(|_| ())
    })
    .await
}

pub struct AgentStore {
    codex: Mutex<CodexCache>,
    last: Mutex<Option<AgentsView>>,
    /// Keys of runs already announced since launch.
    announced: Mutex<HashSet<String>>,
    launched_at: i64,
}

impl Default for AgentStore {
    fn default() -> Self {
        Self {
            codex: Mutex::default(),
            last: Mutex::default(),
            announced: Mutex::default(),
            launched_at: Utc::now().timestamp(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsView {
    events: Vec<AgentEvent>,
    claude_hook: bool,
    antigravity_hook: bool,
    auto_projects: bool,
    notify_runs: bool,
    notify_resets: bool,
}

fn agents_view(app: &AppHandle) -> AgentsView {
    let store = app.state::<AgentStore>();
    let events = agents::all_events(&mut store.codex.lock().expect("codex cache poisoned"));
    let state = app.state::<ManagedState>();

    let (dismissed, auto_projects, notify_runs, notify_resets, logged) = {
        let mut data = state.data.lock().expect("state mutex poisoned");
        let data = &mut *data;
        let logged = data.auto_projects
            && projects::apply_agent_runs(
                &mut data.projects,
                events.clone(),
                &mut data.agent_seen_at,
                projects::accepts_work_folder,
            );
        (data.dismissed_agents.clone(), data.auto_projects, data.notify_runs, data.notify_resets, logged)
    };
    if logged {
        let _ = state.save_now();
        emit_projects(app);
    }

    AgentsView {
        events: agents::recent(events, &dismissed),
        claude_hook: agents::hook_installed(AgentSource::Claude),
        antigravity_hook: agents::hook_installed(AgentSource::Antigravity),
        auto_projects,
        notify_runs,
        notify_resets,
    }
}

/// Shows a Windows notification for each run that ended while Ciel was running.
fn announce_runs(app: &AppHandle, view: &AgentsView) {
    let store = app.state::<AgentStore>();
    let fresh = agents::take_new(
        &view.events,
        store.launched_at,
        &mut store.announced.lock().expect("agents poisoned"),
    );
    // Turning the switch back on must not replay what ended in between.
    if !view.notify_runs {
        return;
    }
    for event in fresh.into_iter().take(MAX_NOTICES_AT_ONCE) {
        let (title, body) = agents::notice(event);
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

/// Shows a Windows notification when a used quota window resets.
fn announce_resets(app: &AppHandle) {
    let quotas = app.state::<QuotaStore>().snapshot();
    let state = app.state::<ManagedState>();
    let (due, enabled, changed) = {
        let mut data = state.data.lock().expect("state mutex poisoned");
        let before = data.quota_resets.clone();
        let due = resets::step(&mut data.quota_resets, &quotas, now_millis() / 1000);
        (due, data.notify_resets, before != data.quota_resets)
    };
    if changed {
        let _ = state.save_now();
    }
    if !enabled {
        return;
    }
    for reset in due {
        let (title, body) = resets::notice(&reset);
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

/// Emits only when something changed since the last look.
fn publish_agents(app: &AppHandle) -> AgentsView {
    let view = agents_view(app);
    announce_runs(app, &view);
    let store = app.state::<AgentStore>();
    let mut last = store.last.lock().expect("agents poisoned");
    if last.as_ref() != Some(&view) {
        *last = Some(view.clone());
        let _ = app.emit(EVENT_AGENTS_CHANGED, view.clone());
    }
    view
}

#[tauri::command]
fn get_agents(app: AppHandle) -> AgentsView {
    agents_view(&app)
}

#[tauri::command]
fn set_agent_hook(app: AppHandle, source: AgentSource, enabled: bool) -> Result<AgentsView, String> {
    agents::set_hook(source, enabled)?;
    Ok(publish_agents(&app))
}

#[tauri::command]
fn set_auto_projects(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    enabled: bool,
) -> Result<AgentsView, String> {
    state.data.lock().expect("state mutex poisoned").auto_projects = enabled;
    state.save_now()?;
    Ok(publish_agents(&app))
}

#[tauri::command]
fn set_notify_runs(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    enabled: bool,
) -> Result<AgentsView, String> {
    state.data.lock().expect("state mutex poisoned").notify_runs = enabled;
    state.save_now()?;
    Ok(publish_agents(&app))
}

#[tauri::command]
fn set_notify_resets(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    enabled: bool,
) -> Result<AgentsView, String> {
    state.data.lock().expect("state mutex poisoned").notify_resets = enabled;
    state.save_now()?;
    Ok(publish_agents(&app))
}

#[tauri::command]
fn dismiss_agents(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    keys: Vec<String>,
) -> Result<AgentsView, String> {
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.dismissed_agents.extend(keys);
        let extra = data.dismissed_agents.len().saturating_sub(MAX_DISMISSED_AGENTS);
        data.dismissed_agents.drain(..extra);
    }
    state.save_now()?;
    Ok(publish_agents(&app))
}

#[tauri::command]
fn set_widget_size(app: AppHandle, size: WidgetSize) -> Result<(), String> {
    window::set_widget_size(&app, size)
}

#[tauri::command]
fn set_scene_motion(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    enabled: bool,
) -> Result<(), String> {
    state.data.lock().expect("state mutex poisoned").scene_motion = enabled;
    state.save_now()?;
    window::emit_state(&app);
    Ok(())
}

#[tauri::command]
fn set_desktop_layer(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    enabled: bool,
) -> Result<(), String> {
    state.data.lock().expect("state mutex poisoned").desktop_layer = enabled;
    state.save_now()?;
    layer::apply(&app);
    window::emit_state(&app);
    Ok(())
}

#[tauri::command]
fn set_pill_size(
    app: AppHandle,
    width: u32,
    scale: u32,
    keep_right: Option<bool>,
) -> Result<(), String> {
    window::set_pill_size(&app, width, scale, keep_right)
}

#[tauri::command]
fn drag_window(app: AppHandle) -> Result<(), String> {
    window::follow_pointer(&app)
}

#[tauri::command]
fn open_pill_drag(app: AppHandle, keep_right: bool) -> Result<(), String> {
    window::open_pill_drag(&app, keep_right)
}

#[tauri::command]
fn set_settings_open(app: AppHandle, open: bool) -> Result<(), String> {
    window::set_settings_open(&app, open)
}

#[tauri::command]
fn set_section_visible(
    app: AppHandle,
    state: tauri::State<'_, ManagedState>,
    section: Section,
    visible: bool,
) -> Result<(), String> {
    {
        let mut data = state.data.lock().expect("state mutex poisoned");
        data.hidden_sections.retain(|s| *s != section);
        if !visible {
            data.hidden_sections.push(section);
        }
    }
    state.save_now()?;
    window::emit_state(&app);
    Ok(())
}

#[tauri::command]
fn get_next_action(
    state: tauri::State<'_, ManagedState>,
    dl: tauri::State<'_, DeadlinesStore>,
    calendars: tauri::State<'_, Calendars>,
    qs: tauri::State<'_, QuotaStore>,
    skip_index: usize,
) -> NextActionResponse {
    let mut combined = dl.view(&state).items;
    for store in calendars.all() {
        combined.extend(store.deadline_items());
    }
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
        .plugin(tauri_plugin_notification::init())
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
            app.manage(Calendars {
                google: GcalStore::new(Provider::Google),
                outlook: GcalStore::new(Provider::Outlook),
            });
            app.manage(QuotaStore::new(claude_path));
            app.manage(AgentStore::default());

            if let Some(win) = window::main_window(app.handle()) {
                window::apply_window_geometry(&win, collapsed, saved_pos);
                layer::watch(app.handle());
                layer::apply(app.handle());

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
                let _ = perform_deadlines_refresh(&refresh_handle);
                for provider in [Provider::Google, Provider::Outlook] {
                    let _ = perform_gcal_refresh(&refresh_handle, provider);
                }
                std::thread::sleep(Duration::from_secs(REFRESH_INTERVAL_SECS));
            });

            // Watch for finished agent runs.
            let agent_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                publish_agents(&agent_handle);
                std::thread::sleep(Duration::from_secs(AGENT_POLL_SECS));
            });

            // Watch for quota windows reaching their reset time.
            let reset_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                announce_resets(&reset_handle);
                std::thread::sleep(Duration::from_secs(RESET_POLL_SECS));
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
            set_link_feed,
            get_agents,
            set_agent_hook,
            dismiss_agents,
            set_auto_projects,
            set_notify_runs,
            set_notify_resets,
            set_widget_size,
            set_settings_open,
            set_pill_size,
            set_scene_motion,
            set_desktop_layer,
            open_pill_drag,
            drag_window,
            set_section_visible,
            set_quota_tab,
            clear_link_feed,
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
