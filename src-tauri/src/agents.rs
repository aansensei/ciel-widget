//! Tells when Claude Code, Codex or Antigravity finish a run.
//!
//! Claude Code and Antigravity call `ciel.exe --agent-done <tool>` from their Stop hooks.
//! Codex already uses its own notify setting, so its session files are read instead.
//! Kept on this PC only: the folder, the outcome, the time and one short line of the
//! closing message, which fills the work in progress list.

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HOOK_FLAG: &str = "--agent-done";
const KEEP_SECS: i64 = 48 * 3600;
const MAX_SHOWN: usize = 8;
const MAX_NOTE_CHARS: usize = 120;
const MAX_STDIN_BYTES: u64 = 16 * 1024 * 1024;
const CODEX_TAIL_BYTES: u64 = 1024 * 1024;
const CLAUDE_EVENTS: [&str; 3] = ["Stop", "StopFailure", "Notification"];
const ANTIGRAVITY_HOOK_NAME: &str = "ciel-done";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentSource {
    Claude,
    Codex,
    Antigravity,
}

impl AgentSource {
    fn id(self) -> &'static str {
        match self {
            AgentSource::Claude => "claude",
            AgentSource::Codex => "codex",
            AgentSource::Antigravity => "antigravity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentOutcome {
    Done,
    Failed,
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    pub key: String,
    pub source: AgentSource,
    pub outcome: AgentOutcome,
    pub project: String,
    pub session: String,
    /// Unix seconds.
    pub at: i64,
    /// Error type such as "rate_limit".
    pub detail: Option<String>,
    #[serde(default)]
    pub cwd: String,
    /// First meaningful line of the closing message.
    #[serde(default)]
    pub note: Option<String>,
}

impl AgentEvent {
    fn new(
        source: AgentSource,
        outcome: AgentOutcome,
        cwd: &str,
        session: &str,
        at: i64,
        detail: Option<String>,
    ) -> Self {
        Self {
            key: format!("{}:{session}:{at}", source.id()),
            source,
            outcome,
            project: folder_name(cwd),
            session: session.to_string(),
            at,
            detail,
            cwd: cwd.to_string(),
            note: None,
        }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// Outside AppData, which packaged apps such as Claude desktop redirect to a private copy.
pub fn events_dir() -> Option<PathBuf> {
    Some(home()?.join(".ciel").join("agent-events"))
}

fn folder_name(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_string()
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// One plain line out of a markdown message, or None when nothing is safe to show.
pub fn note_line(message: &str) -> Option<String> {
    const SECRET_MARKS: [&str; 7] = ["sk-", "ghp_", "gho_", "AIza", "GOCSPX-", "Bearer ", ".ics"];
    let mut fenced = false;
    for raw in message.lines() {
        let line = raw.trim();
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.starts_with('|') || SECRET_MARKS.iter().any(|m| line.contains(m)) {
            continue;
        }
        let mut plain = String::new();
        let mut rest = line.trim_start_matches(['#', '>', '-', '*', ' ']);
        // [label](target) keeps the label only.
        while let Some(open) = rest.find("](") {
            plain.push_str(&rest[..open]);
            let after = &rest[open + 2..];
            rest = after.find(')').map_or("", |end| &after[end + 1..]);
        }
        plain.push_str(rest);
        let plain: String = plain.chars().filter(|c| !"*`[]".contains(*c)).collect();
        let plain = plain.trim();
        if plain.chars().filter(|c| c.is_alphabetic()).count() < 3 {
            continue;
        }
        return Some(if plain.chars().count() > MAX_NOTE_CHARS {
            let cut: String = plain.chars().take(MAX_NOTE_CHARS).collect();
            format!("{}…", cut.trim_end())
        } else {
            plain.to_string()
        });
    }
    None
}

/// What a hook payload means, or None when it is not worth showing.
pub fn event_from_hook(source: AgentSource, payload: &Value, at: i64) -> Option<AgentEvent> {
    let text = |key: &str| payload[key].as_str().unwrap_or("");
    let (outcome, session, detail) = match source {
        AgentSource::Claude => {
            let (outcome, detail) = match text("hook_event_name") {
                "Stop" => (AgentOutcome::Done, None),
                "StopFailure" => (AgentOutcome::Failed, Some(text("error").to_string())),
                // Idle and login notices would bury the finished state.
                "Notification"
                    if matches!(
                        text("notification_type"),
                        "permission_prompt" | "agent_needs_input" | "elicitation_dialog"
                    ) =>
                {
                    (AgentOutcome::Waiting, None)
                }
                _ => return None,
            };
            (outcome, text("session_id"), detail)
        }
        AgentSource::Antigravity => {
            if payload["fullyIdle"].as_bool() == Some(false) {
                return None;
            }
            let outcome = if text("error").is_empty() {
                AgentOutcome::Done
            } else {
                AgentOutcome::Failed
            };
            (outcome, text("conversationId"), None)
        }
        AgentSource::Codex => return None,
    };
    if session.is_empty() {
        return None;
    }
    let cwd = payload["cwd"]
        .as_str()
        .or_else(|| payload["workspacePaths"][0].as_str())
        .unwrap_or("");
    let mut event = AgentEvent::new(source, outcome, cwd, session, at, detail);
    event.note = note_line(text("last_assistant_message"));
    Some(event)
}

/// One file per tool and session, so parallel runs never write over each other.
pub fn record(dir: &Path, event: &AgentEvent) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let session: String = event
        .session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(80)
        .collect();
    let path = dir.join(format!("{}-{session}.json", event.source.id()));
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(event)?)?;
    fs::rename(tmp, path)
}

/// Body of `ciel.exe --agent-done <tool>`. It always succeeds so it can never stall an agent.
pub fn run_hook_mode(tool: &str) -> i32 {
    let source = match tool {
        "claude" => AgentSource::Claude,
        "antigravity" => AgentSource::Antigravity,
        _ => return 0,
    };
    let mut input = String::new();
    let _ = std::io::stdin()
        .take(MAX_STDIN_BYTES)
        .read_to_string(&mut input);
    if let (Ok(payload), Some(dir)) = (serde_json::from_str::<Value>(&input), events_dir()) {
        if let Some(event) = event_from_hook(source, &payload, now_secs()) {
            let _ = record(&dir, &event);
        }
    }
    // Antigravity treats anything but JSON on stdout as a failed hook.
    if source == AgentSource::Antigravity {
        println!("{{}}");
    }
    0
}

pub fn load_hook_events(dir: &Path, now: i64) -> Vec<AgentEvent> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(event) = fs::read(&path)
            .ok()
            .and_then(|raw| serde_json::from_slice::<AgentEvent>(&raw).ok())
        else {
            continue;
        };
        if event.at < now - KEEP_SECS {
            let _ = fs::remove_file(path);
            continue;
        }
        events.push(event);
    }
    events
}

/// Runs that ended after `since` and have not been announced yet.
pub fn take_new<'a>(
    events: &'a [AgentEvent],
    since: i64,
    seen: &mut HashSet<String>,
) -> Vec<&'a AgentEvent> {
    events
        .iter()
        .filter(|e| e.at >= since && seen.insert(e.key.clone()))
        .collect()
}

/// Title and body of the Windows notification for a run.
pub fn notice(event: &AgentEvent) -> (String, String) {
    use crate::lang::tr;
    let tool = match event.source {
        AgentSource::Claude => "Claude",
        AgentSource::Codex => "Codex",
        AgentSource::Antigravity => "Antigravity",
    };
    let status = match event.outcome {
        AgentOutcome::Done => tr("xong rồi", "finished"),
        AgentOutcome::Waiting => tr("đang chờ bạn", "is waiting for you"),
        AgentOutcome::Failed if event.detail.as_deref() == Some("rate_limit") => {
            tr("hết hạn mức", "hit the usage limit")
        }
        AgentOutcome::Failed => tr("bị lỗi", "failed"),
    };
    let title = if event.project.is_empty() {
        tool.to_string()
    } else {
        event.project.clone()
    };
    let mut body = format!("{tool}, {status}");
    if let Some(note) = &event.note {
        body.push('\n');
        body.push_str(note);
    }
    (title, body)
}

/// Time and closing line of the last finished turn, or None while a turn is still running
/// or was interrupted.
pub fn parse_codex_tail(tail: &str) -> Option<(i64, Option<String>)> {
    for line in tail.lines().rev() {
        if !line.contains("task_") && !line.contains("turn_aborted") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["type"] != "event_msg" {
            continue;
        }
        match value["payload"]["type"].as_str() {
            Some("task_complete") => {
                let stamp = value["timestamp"].as_str()?;
                let at = DateTime::parse_from_rfc3339(stamp).ok()?.timestamp();
                let message = value["payload"]["last_agent_message"].as_str();
                return Some((at, message.and_then(note_line)));
            }
            Some("task_started" | "turn_aborted") => return None,
            _ => {}
        }
    }
    None
}

fn read_codex_session(path: &Path) -> Option<AgentEvent> {
    let mut file = File::open(path).ok()?;
    let mut first = String::new();
    BufReader::new(&file).read_line(&mut first).ok()?;
    let meta: Value = serde_json::from_str(&first).ok()?;
    let meta = &meta["payload"];
    // Helper agents finish many times inside one visible run.
    if meta["source"].is_object() || meta["thread_source"] == "subagent" {
        return None;
    }
    let session = meta["id"].as_str()?;
    let cwd = meta["cwd"].as_str().unwrap_or("");

    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(CODEX_TAIL_BYTES)))
        .ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let (at, note) = parse_codex_tail(&String::from_utf8_lossy(&tail))?;
    let mut event = AgentEvent::new(
        AgentSource::Codex,
        AgentOutcome::Done,
        cwd,
        session,
        at,
        None,
    );
    event.note = note;
    Some(event)
}

fn recent_rollouts(dir: &Path, since: SystemTime, depth: u8, out: &mut Vec<(PathBuf, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                recent_rollouts(&path, since, depth - 1, out);
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                if modified >= since {
                    out.push((path, modified));
                }
            }
        }
    }
}

/// Parsed session files, reused until a file changes.
#[derive(Default)]
pub struct CodexCache(HashMap<PathBuf, (SystemTime, Option<AgentEvent>)>);

impl CodexCache {
    pub fn events(&mut self, sessions: &Path) -> Vec<AgentEvent> {
        let since = SystemTime::now() - std::time::Duration::from_secs(KEEP_SECS as u64);
        let mut files = Vec::new();
        recent_rollouts(sessions, since, 3, &mut files);
        let mut next = HashMap::new();
        for (path, modified) in files {
            let event = match self.0.get(&path) {
                Some((seen, event)) if *seen == modified => event.clone(),
                _ => read_codex_session(&path),
            };
            next.insert(path, (modified, event));
        }
        self.0 = next;
        self.0.values().filter_map(|(_, event)| event.clone()).collect()
    }
}

fn visible(mut events: Vec<AgentEvent>, dismissed: &[String], now: i64) -> Vec<AgentEvent> {
    events.retain(|e| e.at >= now - KEEP_SECS && !dismissed.contains(&e.key));
    events.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.key.cmp(&b.key)));
    events.truncate(MAX_SHOWN);
    events
}

/// Every run of the last two days, dismissed ones included.
pub fn all_events(codex: &mut CodexCache) -> Vec<AgentEvent> {
    let now = now_secs();
    let mut events = events_dir().map_or_else(Vec::new, |dir| load_hook_events(&dir, now));
    if let Some(home) = home() {
        events.extend(codex.events(&home.join(".codex").join("sessions")));
    }
    events
}

/// The runs worth showing right now, newest first.
pub fn recent(events: Vec<AgentEvent>, dismissed: &[String]) -> Vec<AgentEvent> {
    visible(events, dismissed, now_secs())
}

fn hook_config_path(source: AgentSource) -> Option<PathBuf> {
    match source {
        AgentSource::Claude => Some(home()?.join(".claude").join("settings.json")),
        AgentSource::Antigravity => Some(home()?.join(".gemini").join("config").join("hooks.json")),
        AgentSource::Codex => None,
    }
}

fn read_config(path: &Path) -> Result<Value, String> {
    let unreadable = || {
        crate::lang::tr(
            "File cài đặt của công cụ không đọc được, Ciel không sửa gì",
            "The tool's settings file could not be read, so Ciel changed nothing",
        )
        .to_string()
    };
    match fs::read_to_string(path) {
        Ok(raw) if raw.trim().is_empty() => Ok(json!({})),
        Ok(raw) => serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}'))
            .ok()
            .filter(Value::is_object)
            .ok_or_else(unreadable),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(_) => Err(unreadable()),
    }
}

fn is_ciel_claude_hook(hook: &Value) -> bool {
    hook["args"][0] == HOOK_FLAG
        && hook["command"]
            .as_str()
            .is_some_and(|c| folder_name(c).eq_ignore_ascii_case("ciel.exe"))
}

/// Adds or removes Ciel's entries and leaves every other setting as it was.
pub fn edit_claude_settings(mut root: Value, exe: &str, enabled: bool) -> Result<Value, String> {
    let shape = || {
        crate::lang::tr(
            "Mục hooks trong cài đặt Claude có dạng lạ, Ciel không sửa gì",
            "The hooks entry in Claude's settings looks unusual, so Ciel changed nothing",
        )
        .to_string()
    };
    let object = root.as_object_mut().ok_or_else(shape)?;
    let hooks = object.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(shape)?;

    for name in CLAUDE_EVENTS {
        let list = hooks.entry(name).or_insert_with(|| json!([]));
        let list = list.as_array_mut().ok_or_else(shape)?;
        for group in list.iter_mut() {
            if let Some(inner) = group["hooks"].as_array_mut() {
                inner.retain(|h| !is_ciel_claude_hook(h));
            }
        }
        list.retain(|g| !g["hooks"].as_array().is_some_and(Vec::is_empty));
        if enabled {
            list.push(json!({ "hooks": [{
                "type": "command",
                "command": exe,
                "args": [HOOK_FLAG, "claude"],
                "async": true,
                "timeout": 10
            }]}));
        }
        if list.is_empty() {
            hooks.remove(name);
        }
    }
    if hooks.is_empty() {
        object.remove("hooks");
    }
    Ok(root)
}

pub fn edit_antigravity_hooks(mut root: Value, exe: &str, enabled: bool) -> Result<Value, String> {
    let object = root.as_object_mut().ok_or_else(|| "hooks.json".to_string())?;
    if enabled {
        object.insert(
            ANTIGRAVITY_HOOK_NAME.to_string(),
            json!({ "Stop": [{
                "type": "command",
                "command": format!("\"{exe}\" {HOOK_FLAG} antigravity"),
                "timeout": 10
            }]}),
        );
    } else {
        object.remove(ANTIGRAVITY_HOOK_NAME);
    }
    Ok(root)
}

pub fn hook_installed(source: AgentSource) -> bool {
    let Some(root) = hook_config_path(source).and_then(|p| read_config(&p).ok()) else {
        return false;
    };
    match source {
        AgentSource::Claude => root["hooks"]["Stop"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g["hooks"].as_array())
            .flatten()
            .any(is_ciel_claude_hook),
        AgentSource::Antigravity => root[ANTIGRAVITY_HOOK_NAME].is_object(),
        AgentSource::Codex => true,
    }
}

/// Only runs when the user flips the switch in Settings. The old file is kept beside the new one.
pub fn set_hook(source: AgentSource, enabled: bool) -> Result<(), String> {
    let Some(path) = hook_config_path(source) else {
        return Ok(());
    };
    let failed = |_| {
        crate::lang::tr(
            "Không ghi được file cài đặt của công cụ",
            "Could not write the tool's settings file",
        )
        .to_string()
    };
    let exe = std::env::current_exe().map_err(failed)?;
    let exe = exe.to_string_lossy();
    let current = read_config(&path)?;
    let next = match source {
        AgentSource::Claude => edit_claude_settings(current, &exe, enabled)?,
        AgentSource::Antigravity => edit_antigravity_hooks(current, &exe, enabled)?,
        AgentSource::Codex => return Ok(()),
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    if path.exists() {
        fs::copy(&path, path.with_extension("json.ciel-backup")).map_err(failed)?;
    }
    let tmp = path.with_extension("json.ciel-tmp");
    let text = serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?;
    fs::write(&tmp, text + "\n").map_err(failed)?;
    fs::rename(&tmp, &path).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_payloads_map_to_outcomes() {
        let claude = |name: &str, extra: Value| {
            let mut payload = json!({ "hook_event_name": name, "session_id": "s1",
                "cwd": "C:\\work\\my-app" });
            payload.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            event_from_hook(AgentSource::Claude, &payload, 100)
        };
        let done = claude("Stop", json!({})).unwrap();
        assert_eq!((done.outcome, done.project.as_str()), (AgentOutcome::Done, "my-app"));
        let failed = claude("StopFailure", json!({ "error": "rate_limit" })).unwrap();
        assert_eq!(failed.detail.as_deref(), Some("rate_limit"));
        assert!(claude("Notification", json!({ "notification_type": "idle_prompt" })).is_none());
        assert_eq!(
            claude("Notification", json!({ "notification_type": "permission_prompt" }))
                .unwrap()
                .outcome,
            AgentOutcome::Waiting
        );

        let busy = json!({ "conversationId": "c1", "fullyIdle": false });
        assert!(event_from_hook(AgentSource::Antigravity, &busy, 1).is_none());
        let idle = json!({ "conversationId": "c1", "fullyIdle": true, "error": "",
            "workspacePaths": ["/home/me/site/"] });
        let event = event_from_hook(AgentSource::Antigravity, &idle, 1).unwrap();
        assert_eq!((event.outcome, event.project.as_str()), (AgentOutcome::Done, "site"));
    }

    #[test]
    fn codex_tail_needs_a_finished_last_turn() {
        let line = |kind: &str, at: &str| {
            format!("{{\"timestamp\":\"{at}\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"{kind}\"}}}}")
        };
        let finished = [
            line("task_started", "2026-12-22T01:00:00Z"),
            line("task_complete", "2026-12-22T03:12:00.500Z"),
        ]
        .join("\n");
        assert_eq!(parse_codex_tail(&finished), Some((1_797_909_120, None)));
        let running = format!("{finished}\n{}", line("task_started", "2026-12-22T04:00:00Z"));
        assert_eq!(parse_codex_tail(&running), None);
        assert_eq!(parse_codex_tail("no events"), None);
    }

    #[test]
    fn each_new_run_is_announced_once() {
        let event = |session: &str, at| {
            AgentEvent::new(AgentSource::Codex, AgentOutcome::Done, "a/site", session, at, None)
        };
        let events = vec![event("before-launch", 10), event("after", 30)];
        let mut seen = HashSet::new();
        let first = take_new(&events, 20, &mut seen);
        assert_eq!(first.len(), 1);
        assert_eq!(notice(first[0]).0, "site");
        assert!(notice(first[0]).1.starts_with("Codex, "));
        assert!(take_new(&events, 20, &mut seen).is_empty());
    }

    #[test]
    fn note_is_one_plain_safe_line() {
        let message = "```\ncode\n```\n\n## **Done**, see [the file](src/a.rs:3)\nmore";
        assert_eq!(note_line(message).as_deref(), Some("Done, see the file"));
        assert_eq!(note_line("key sk-abc123\nTests pass").as_deref(), Some("Tests pass"));
        assert_eq!(note_line("---\n| a | b |"), None);
        assert_eq!(note_line(&"word ".repeat(60)).unwrap().chars().count(), 120);
    }

    #[test]
    fn claude_settings_keep_other_entries() {
        let before = json!({ "model": "x", "hooks": { "Stop": [
            { "hooks": [{ "type": "command", "command": "other.sh" }] } ] } });
        let exe = "C:\\Apps\\Ciel\\ciel.exe";
        let on = edit_claude_settings(before.clone(), exe, true).unwrap();
        assert_eq!(on["model"], "x");
        assert_eq!(on["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(on["hooks"]["StopFailure"][0]["hooks"][0]["args"][1], "claude");
        let twice = edit_claude_settings(on, exe, true).unwrap();
        assert_eq!(twice["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(edit_claude_settings(twice, exe, false).unwrap(), before);

        let ag = edit_antigravity_hooks(json!({ "mine": {} }), exe, true).unwrap();
        assert!(ag[ANTIGRAVITY_HOOK_NAME]["Stop"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("--agent-done antigravity"));
        assert_eq!(edit_antigravity_hooks(ag, exe, false).unwrap(), json!({ "mine": {} }));
    }

    #[test]
    fn newest_first_and_dismissed_hidden() {
        let event = |session: &str, at| {
            AgentEvent::new(AgentSource::Codex, AgentOutcome::Done, "a", session, at, None)
        };
        let all = vec![event("old", 10), event("new", 20), event("seen", 30)];
        let shown = visible(all, &["codex:seen:30".to_string()], 40);
        assert_eq!(
            shown.iter().map(|e| e.session.as_str()).collect::<Vec<_>>(),
            ["new", "old"]
        );
    }
}
