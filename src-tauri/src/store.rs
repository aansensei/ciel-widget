use crate::resets::PendingReset;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";
pub const STATE_FILE_NAME: &str = "state.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Dark
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPos {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetSize {
    #[default]
    Large,
    Medium,
    Small,
    /// Square AI quota widget.
    Mini,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuotaTab {
    #[default]
    Hourly,
    Weekly,
}

/// Parts of the home screen the user can switch off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    Action,
    Agents,
    Upcoming,
    Projects,
    Quota,
}

use crate::lang::Language;
use crate::projects::ProjectEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub version: u32,
    pub theme: ThemeMode,
    pub language: Language,
    pub pinned: bool,
    pub collapsed: bool,
    pub hotkey: String,
    pub position: Option<WindowPos>,
    pub completed_uids: Vec<String>,
    pub projects: Vec<ProjectEntry>,
    pub widget_size: WidgetSize,
    pub hidden_sections: Vec<Section>,
    pub dismissed_agents: Vec<String>,
    pub quota_tab: QuotaTab,
    /// Linked AI tools add their folders to work in progress.
    pub auto_projects: bool,
    /// Unix seconds of the newest run already put on the list.
    pub agent_seen_at: i64,
    /// Windows notification when a run ends.
    pub notify_runs: bool,
    /// Windows notification when a used quota window resets.
    pub notify_resets: bool,
    pub quota_resets: Vec<PendingReset>,
    /// Collapsed bar width in pixels before scaling.
    pub pill_width: u32,
    /// Collapsed bar scale in percent.
    pub pill_scale: u32,
    /// The sky behind the header moves.
    pub scene_motion: bool,
    /// An unpinned widget stays behind every app window.
    pub desktop_layer: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            version: 1,
            theme: ThemeMode::Dark,
            language: Language::Vi,
            pinned: false,
            collapsed: false,
            hotkey: DEFAULT_HOTKEY.to_string(),
            position: None,
            completed_uids: Vec::new(),
            projects: Vec::new(),
            widget_size: WidgetSize::Large,
            hidden_sections: Vec::new(),
            dismissed_agents: Vec::new(),
            quota_tab: QuotaTab::Hourly,
            auto_projects: true,
            agent_seen_at: 0,
            notify_runs: true,
            notify_resets: true,
            quota_resets: Vec::new(),
            pill_width: 256,
            pill_scale: 100,
            scene_motion: true,
            desktop_layer: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub theme: ThemeMode,
    pub language: Language,
    pub pinned: bool,
    pub collapsed: bool,
    pub hotkey: String,
    pub hotkey_error: Option<String>,
    pub autostart: bool,
    pub position: Option<WindowPos>,
    pub widget_size: WidgetSize,
    pub hidden_sections: Vec<Section>,
    pub quota_tab: QuotaTab,
    pub pill_width: u32,
    pub pill_scale: u32,
    pub scene_motion: bool,
    pub desktop_layer: bool,
}

pub struct ManagedState {
    pub data: Mutex<AppState>,
    pub hotkey_error: Mutex<Option<String>>,
    pub state_path: PathBuf,
    pub save_gen: AtomicU64,
}

impl ManagedState {
    pub fn new(state_path: PathBuf, initial: AppState) -> Self {
        Self {
            data: Mutex::new(initial),
            hotkey_error: Mutex::new(None),
            state_path,
            save_gen: AtomicU64::new(0),
        }
    }

    pub fn snapshot(&self, autostart: bool) -> AppSnapshot {
        let state = self.data.lock().expect("state mutex poisoned").clone();
        let hotkey_error = self
            .hotkey_error
            .lock()
            .expect("hotkey error mutex poisoned")
            .clone();
        AppSnapshot {
            theme: state.theme,
            language: state.language,
            pinned: state.pinned,
            collapsed: state.collapsed,
            hotkey: state.hotkey,
            hotkey_error,
            autostart,
            position: state.position,
            widget_size: state.widget_size,
            hidden_sections: state.hidden_sections,
            quota_tab: state.quota_tab,
            pill_width: state.pill_width,
            pill_scale: state.pill_scale,
            scene_motion: state.scene_motion,
            desktop_layer: state.desktop_layer,
        }
    }

    pub fn save_now(&self) -> Result<(), String> {
        let snapshot = self.data.lock().expect("state mutex poisoned").clone();
        save_state_atomic(&self.state_path, &snapshot)
    }

    pub fn next_save_gen(&self) -> u64 {
        self.save_gen.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_save_gen(&self) -> u64 {
        self.save_gen.load(Ordering::SeqCst)
    }
}

pub fn load_state(path: &Path) -> AppState {
    let raw = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(_) => return AppState::default(),
    };
    match serde_json::from_str::<AppState>(&raw) {
        Ok(mut state) => {
            if state.hotkey.trim().is_empty() {
                state.hotkey = DEFAULT_HOTKEY.to_string();
            }
            if state.version == 0 {
                state.version = 1;
            }
            state
        }
        Err(_) => AppState::default(),
    }
}

pub fn save_state_atomic(path: &Path, state: &AppState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không tạo được thư mục dữ liệu", "Could not create the data folder")))?;
    }

    let payload = serde_json::to_vec_pretty(state)
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mã hóa được dữ liệu", "Could not encode the data")))?;

    let tmp_path = temp_path_for(path);
    {
        let mut file = File::create(&tmp_path)
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không tạo được file tạm", "Could not create a temporary file")))?;
        file.write_all(&payload)
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không ghi được file tạm", "Could not write the temporary file")))?;
        file.sync_all()
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không đồng bộ được file tạm", "Could not flush the temporary file")))?;
    }

    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("{}: {e}", crate::lang::tr("Không lưu được file dữ liệu", "Could not save the data file"))
    })
}

fn temp_path_for(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock error")
            .as_nanos();
        std::env::temp_dir().join(format!("ciel_store_test_{name}_{stamp}"))
    }

    #[test]
    fn round_trip_atomic_save_and_load() {
        let dir = test_dir("roundtrip");
        let path = dir.join(STATE_FILE_NAME);

        let expected = AppState {
            version: 1,
            language: Language::En,
            theme: ThemeMode::Light,
            pinned: true,
            collapsed: true,
            hotkey: "Ctrl+Shift+C".to_string(),
            position: Some(WindowPos { x: 120, y: 240 }),
            completed_uids: vec!["event-assignment-1".to_string()],
            projects: Vec::new(),
            ..AppState::default()
        };

        save_state_atomic(&path, &expected).expect("save should succeed");
        assert!(!temp_path_for(&path).exists(), "temp file should be renamed away");

        let loaded = load_state(&path);
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert!(loaded.pinned);
        assert!(loaded.collapsed);
        assert_eq!(loaded.hotkey, "Ctrl+Shift+C");
        assert_eq!(loaded.position, Some(WindowPos { x: 120, y: 240 }));
        assert_eq!(loaded.completed_uids, vec!["event-assignment-1".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn overwrite_existing_state_file() {
        let dir = test_dir("overwrite");
        let path = dir.join(STATE_FILE_NAME);

        let first = AppState {
            pinned: false,
            position: Some(WindowPos { x: 10, y: 20 }),
            ..AppState::default()
        };
        let second = AppState {
            pinned: true,
            position: Some(WindowPos { x: 300, y: 400 }),
            ..AppState::default()
        };

        save_state_atomic(&path, &first).expect("first save");
        save_state_atomic(&path, &second).expect("second save");

        let loaded = load_state(&path);
        assert!(loaded.pinned);
        assert_eq!(loaded.position, Some(WindowPos { x: 300, y: 400 }));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_file_falls_back_to_default() {
        let dir = test_dir("corrupt");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(STATE_FILE_NAME);
        fs::write(&path, "{not valid json").expect("write corrupt");

        let loaded = load_state(&path);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.hotkey, DEFAULT_HOTKEY);
        assert!(!loaded.pinned);
        assert!(loaded.position.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_json_keeps_defaults_and_non_empty_hotkey() {
        let dir = test_dir("partial");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(STATE_FILE_NAME);
        fs::write(&path, r#"{"hotkey": "   ", "pinned": true}"#).expect("write partial");

        let loaded = load_state(&path);
        assert!(loaded.pinned);
        assert_eq!(loaded.hotkey, DEFAULT_HOTKEY);
        assert_eq!(loaded.theme, ThemeMode::Dark);

        let _ = fs::remove_dir_all(&dir);
    }
}
