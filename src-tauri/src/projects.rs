use crate::agents::{AgentEvent, AgentOutcome, AgentSource};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    pub is_repo: bool,
    pub last_commit: Option<String>,
    pub last_commit_at: Option<i64>,
    pub dirty_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEntry {
    pub id: String,
    pub name: String,
    pub folder: Option<String>,
    pub url: Option<String>,
    pub next_step: Option<String>,
    pub due_at: Option<i64>,
    pub last_modified_at: Option<i64>,
    #[serde(default)]
    pub agent: Option<AgentTouch>,
}

/// The latest run of a linked AI tool inside this folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTouch {
    pub source: AgentSource,
    pub outcome: AgentOutcome,
    pub note: Option<String>,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub id: String,
    pub name: String,
    pub folder: Option<String>,
    pub url: Option<String>,
    pub next_step: Option<String>,
    pub due_at: Option<i64>,
    pub last_modified_at: Option<i64>,
    pub git: Option<GitInfo>,
    pub agent: Option<AgentTouch>,
}

#[cfg(test)]
pub fn is_safe_https_url(raw: &str) -> bool {
    crate::secrets::is_valid_https_url(raw)
}

pub fn normalize_project_fields(
    name: &str,
    next_step: Option<&str>,
    url: Option<&str>,
    due_at: Option<i64>,
) -> Result<(String, Option<String>, Option<String>, Option<i64>), String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(crate::lang::tr("Tên việc không được để trống", "Item name cannot be empty").to_string());
    }
    let clean_next = next_step
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_url = match url.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(raw) => {
            if !crate::secrets::is_valid_https_url(raw) {
                return Err(crate::lang::tr(
                    "Link chỉ nhận đường dẫn https:// an toàn",
                    "Links must start with https://",
                )
                .to_string());
            }
            Some(raw.to_string())
        }
    };
    let clean_due = due_at.filter(|ts| *ts > 0);
    Ok((clean_name.to_string(), clean_next, clean_url, clean_due))
}

pub fn build_manual_project(
    name: &str,
    next_step: Option<&str>,
    url: Option<&str>,
    due_at: Option<i64>,
) -> Result<ProjectEntry, String> {
    let (clean_name, clean_next, clean_url, clean_due) =
        normalize_project_fields(name, next_step, url, due_at)?;
    let now_ms = crate::quota::now_millis();
    Ok(ProjectEntry {
        id: format!("proj-{now_ms}-manual"),
        name: clean_name,
        folder: None,
        url: clean_url,
        next_step: clean_next,
        due_at: clean_due,
        last_modified_at: Some(now_ms / 1000),
        agent: None,
    })
}

pub fn apply_project_update(
    entry: &mut ProjectEntry,
    name: &str,
    next_step: Option<&str>,
    url: Option<&str>,
    due_at: Option<i64>,
) -> Result<(), String> {
    let (clean_name, clean_next, clean_url, clean_due) =
        normalize_project_fields(name, next_step, url, due_at)?;
    entry.name = clean_name;
    entry.next_step = clean_next;
    entry.url = clean_url;
    entry.due_at = clean_due;
    entry.last_modified_at = Some(crate::quota::now_millis() / 1000);
    Ok(())
}

pub fn build_project_from_folder(folder_path: &Path) -> Result<ProjectEntry, String> {
    if !folder_path.is_dir() {
        return Err(crate::lang::tr("Đường dẫn này không phải thư mục", "That path is not a folder").to_string());
    }
    let name = folder_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| folder_path.to_string_lossy().to_string());
    let now_ms = crate::quota::now_millis();
    let folder_str = folder_path.to_string_lossy().to_string();
    let mtime = folder_last_modified(folder_path);
    Ok(ProjectEntry {
        id: format!("proj-{now_ms}-{}", name.chars().take(12).collect::<String>()),
        name,
        folder: Some(folder_str),
        url: None,
        next_step: None,
        due_at: None,
        last_modified_at: mtime,
        agent: None,
    })
}

fn folder_key(path: &str) -> String {
    path.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Scratch folders, the home folder and drive roots are not pieces of work.
fn is_work_folder(path: &Path) -> bool {
    let key = folder_key(&path.to_string_lossy());
    let home = std::env::var("USERPROFILE").map(|h| folder_key(&h)).unwrap_or_default();
    let temp = folder_key(&std::env::temp_dir().to_string_lossy());
    path.is_dir()
        && path.parent().is_some()
        && key != home
        && !key.starts_with(&temp)
        && !key.contains("\\appdata\\")
}

/// Puts runs newer than `seen_at` on their projects, adding the folder when it is missing.
/// The watermark keeps a removed item away until the folder is worked on again.
pub fn apply_agent_runs(
    projects: &mut Vec<ProjectEntry>,
    mut events: Vec<AgentEvent>,
    seen_at: &mut i64,
    accepts: impl Fn(&Path) -> bool,
) -> bool {
    events.retain(|e| e.at > *seen_at);
    events.sort_by_key(|e| e.at);
    let mut changed = false;
    for event in events {
        *seen_at = event.at;
        changed = true;
        let path = PathBuf::from(&event.cwd);
        if event.cwd.is_empty() || !accepts(&path) {
            continue;
        }
        let key = folder_key(&event.cwd);
        let found = projects
            .iter()
            .position(|p| p.folder.as_deref().map(folder_key).as_deref() == Some(key.as_str()));
        let index = match found {
            Some(index) => index,
            None => {
                let Ok(mut entry) = build_project_from_folder(&path) else {
                    continue;
                };
                entry.id = format!("{}-{}", entry.id, projects.len());
                projects.push(entry);
                projects.len() - 1
            }
        };
        let project = &mut projects[index];
        project.last_modified_at = project.last_modified_at.max(Some(event.at));
        project.agent = Some(AgentTouch {
            source: event.source,
            outcome: event.outcome,
            note: event.note,
            at: event.at,
        });
    }
    changed
}

/// The rule `apply_agent_runs` uses outside tests.
pub fn accepts_work_folder(path: &Path) -> bool {
    is_work_folder(path)
}

pub fn enrich_project(entry: &ProjectEntry) -> ProjectView {
    let git = entry
        .folder
        .as_deref()
        .map(Path::new)
        .and_then(read_git_info);
    let mtime = entry
        .folder
        .as_deref()
        .map(Path::new)
        .and_then(folder_last_modified);
    let last_modified_at = [
        entry.last_modified_at,
        mtime,
        git.as_ref().and_then(|g| g.last_commit_at),
    ]
    .into_iter()
    .flatten()
    .max();

    ProjectView {
        id: entry.id.clone(),
        name: entry.name.clone(),
        folder: entry.folder.clone(),
        url: entry.url.clone(),
        next_step: entry.next_step.clone(),
        due_at: entry.due_at,
        last_modified_at,
        git,
        agent: entry.agent.clone(),
    }
}

fn run_git(dir: &Path, args: &[&str]) -> Option<String> {
    let dir_str = dir.to_string_lossy();
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.fsmonitor=false", "-C", dir_str.as_ref()])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn read_git_info(folder: &Path) -> Option<GitInfo> {
    if !folder.is_dir() {
        return None;
    }
    let inside = run_git(folder, &["rev-parse", "--is-inside-work-tree"])?;
    if inside.trim() != "true" {
        return None;
    }
    let log_raw = run_git(folder, &["log", "-1", "--format=%s%n%ct"]);
    let (last_commit, last_commit_at) = match log_raw {
        Some(text) => {
            let mut lines = text.lines();
            let msg = lines
                .next()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let ts = lines.next().and_then(|s| s.trim().parse::<i64>().ok());
            (msg, ts)
        }
        None => (None, None),
    };
    let dirty_files = run_git(folder, &["status", "--porcelain"])
        .map(|out| out.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);

    Some(GitInfo {
        is_repo: true,
        last_commit,
        last_commit_at,
        dirty_files,
    })
}

pub fn folder_last_modified(folder: &Path) -> Option<i64> {
    let meta = std::fs::metadata(folder).ok()?;
    let modified = meta.modified().ok()?;
    let secs = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    Some(secs)
}

fn find_exe(name: &str) -> Option<PathBuf> {
    let mut cmd = Command::new("where.exe");
    cmd.arg(name).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    pick_launchable(&String::from_utf8_lossy(&out.stdout))
}

/// `where.exe` also lists extensionless shell scripts, which Windows cannot start.
fn pick_launchable(listing: &str) -> Option<PathBuf> {
    listing
        .lines()
        .map(str::trim)
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            [".exe", ".cmd", ".bat"].iter().any(|ext| lower.ends_with(ext))
        })
        .map(PathBuf::from)
}

pub fn open_folder(folder: &str) -> Result<(), String> {
    let path = Path::new(folder);
    if !path.is_dir() {
        return Err(crate::lang::tr("Thư mục không còn tồn tại", "The folder no longer exists").to_string());
    }
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mở được thư mục", "Could not open the folder")))?;
    Ok(())
}

pub fn open_editor(folder: &str) -> Result<(), String> {
    let path = Path::new(folder);
    if !path.is_dir() {
        return Err(crate::lang::tr("Thư mục không còn tồn tại", "The folder no longer exists").to_string());
    }
    let editor = find_exe("cursor")
        .or_else(|| find_exe("code"))
        .ok_or_else(|| crate::lang::tr("Không tìm thấy Cursor hoặc VS Code trên PATH", "Cursor or VS Code was not found on PATH").to_string())?;
    let mut cmd = Command::new(editor);
    cmd.arg(path);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn()
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mở được editor", "Could not open the editor")))?;
    Ok(())
}

pub fn open_terminal(folder: &str) -> Result<(), String> {
    let path = Path::new(folder);
    if !path.is_dir() {
        return Err(crate::lang::tr("Thư mục không còn tồn tại", "The folder no longer exists").to_string());
    }
    if let Some(wt) = find_exe("wt.exe") {
        Command::new(wt)
            // Windows Terminal reads a bare ";" as a command separator.
            .args(["-d", &folder.replace(';', "\\;")])
            .spawn()
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mở được Windows Terminal", "Could not open Windows Terminal")))?;
        return Ok(());
    }
    // Use current_dir instead of interpolating folder into a shell string.
    Command::new("powershell.exe")
        .current_dir(path)
        .arg("-NoExit")
        .spawn()
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mở được terminal", "Could not open a terminal")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_shell_scripts_when_picking_an_editor() {
        let listing = "C:\\VS\\bin\\code\r\nC:\\VS\\bin\\code.cmd\r\n";
        assert_eq!(pick_launchable(listing), Some(PathBuf::from("C:\\VS\\bin\\code.cmd")));
        assert_eq!(pick_launchable("C:\\VS\\bin\\code\r\n"), None);
    }

    #[test]
    fn agent_runs_add_folders_once_and_respect_removal() {
        let dir = std::env::temp_dir().join("ciel-agent-run-test");
        std::fs::create_dir_all(&dir).unwrap();
        let run = |at, note: &str| AgentEvent {
            key: format!("codex:s:{at}"),
            source: AgentSource::Codex,
            outcome: AgentOutcome::Done,
            project: "x".into(),
            session: "s".into(),
            at,
            detail: None,
            cwd: dir.to_string_lossy().to_string(),
            note: Some(note.to_string()),
        };
        let mut list = Vec::new();
        let mut seen = 0;
        assert!(apply_agent_runs(&mut list, vec![run(20, "new"), run(10, "old")], &mut seen, |_| true));
        assert_eq!((list.len(), seen), (1, 20));
        assert_eq!(list[0].agent.as_ref().unwrap().note.as_deref(), Some("new"));

        list.clear();
        assert!(!apply_agent_runs(&mut list, vec![run(20, "new")], &mut seen, |_| true));
        assert!(list.is_empty());

        assert!(!accepts_work_folder(&dir), "temp folders are not work");
    }

    #[test]
    fn only_allows_https_urls() {
        assert!(is_safe_https_url("https://canvas.example.edu/courses/1"));
        assert!(is_safe_https_url("HTTPS://example.com"));
        assert!(!is_safe_https_url("http://example.com"));
        assert!(!is_safe_https_url("javascript:alert(1)"));
        assert!(!is_safe_https_url("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_safe_https_url("https://"));
    }

    #[test]
    fn rejects_non_directory_for_project_drop() {
        let missing = Path::new("Z:\\definitely_missing_ciel_folder_12345");
        assert!(build_project_from_folder(missing).is_err());
    }

    #[test]
    fn builds_project_from_existing_temp_dir() {
        let dir = std::env::temp_dir();
        let entry = build_project_from_folder(&dir).expect("temp dir exists");
        assert_eq!(entry.folder.as_deref(), Some(dir.to_string_lossy().as_ref()));
        assert!(!entry.name.is_empty());
    }

    #[test]
    fn manual_project_and_update_validate_fields() {
        assert!(build_manual_project("   ", None, None, None).is_err());
        assert!(build_manual_project("Task", None, Some("http://insecure.example"), None).is_err());
        assert!(build_manual_project("Task", None, Some("javascript:alert(1)"), None).is_err());

        let mut entry = build_manual_project(
            "  Portfolio  ",
            Some("  Fix contact form "),
            Some(" https://example.com/work "),
            Some(1_800_000_000),
        )
        .expect("valid manual project");
        assert_eq!(entry.name, "Portfolio");
        assert!(entry.folder.is_none());
        assert_eq!(entry.next_step.as_deref(), Some("Fix contact form"));
        assert_eq!(entry.url.as_deref(), Some("https://example.com/work"));
        assert_eq!(entry.due_at, Some(1_800_000_000));

        apply_project_update(&mut entry, "Portfolio v2", Some("  "), Some(""), None)
            .expect("valid update clearing optional fields");
        assert_eq!(entry.name, "Portfolio v2");
        assert!(entry.next_step.is_none());
        assert!(entry.url.is_none());
        assert!(entry.due_at.is_none());
    }
}
