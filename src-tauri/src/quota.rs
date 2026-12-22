use chrono::Datelike;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const CLAUDE_STALE_AFTER_MS: i64 = 30 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuotaProvider {
    Claude,
    Codex,
    Antigravity,
}

impl QuotaProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaStatus {
    Ok,
    Stale,
    NotInstalled,
    NotLoggedIn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub label: String,
    #[serde(default)]
    pub duration_mins: Option<i64>,
    pub used_percent: f64,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quota {
    pub provider: QuotaProvider,
    pub windows: Vec<QuotaWindow>,
    pub fetched_at: i64,
    pub status: QuotaStatus,
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn window_label_from_minutes(mins: Option<i64>) -> String {
    let Some(n) = mins else {
        return "không rõ cửa sổ".to_string();
    };
    if n <= 0 {
        return "không rõ cửa sổ".to_string();
    }
    if n % 1440 == 0 {
        let days = n / 1440;
        return format!("{days} ngày");
    }
    if n % 60 == 0 {
        return format!("{} giờ", n / 60);
    }
    format!("{n} phút")
}

fn agy_window_minutes(raw: &str) -> Option<i64> {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "5h" => Some(5 * 60),
        "weekly" | "7d" => Some(7 * 1440),
        other if other.ends_with('h') => other
            .trim_end_matches('h')
            .parse::<i64>()
            .ok()
            .filter(|&n| n > 0)
            .map(|h| h * 60),
        other if other.ends_with('d') => other
            .trim_end_matches('d')
            .parse::<i64>()
            .ok()
            .filter(|&n| n > 0)
            .map(|d| d * 1440),
        other if other.ends_with('m') => other
            .trim_end_matches('m')
            .parse::<i64>()
            .ok()
            .filter(|&n| n > 0),
        _ => None,
    }
}

fn agy_window_label(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "5h" => "5 giờ".to_string(),
        "weekly" | "7d" => "7 ngày".to_string(),
        other if other.ends_with('h') => match other.trim_end_matches('h').parse::<i64>() {
            Ok(h) => format!("{h} giờ"),
            Err(_) => raw.to_string(),
        },
        other if other.ends_with('d') => match other.trim_end_matches('d').parse::<i64>() {
            Ok(d) => format!("{d} ngày"),
            Err(_) => raw.to_string(),
        },
        _ => raw.to_string(),
    }
}

/// Minimal ISO-8601 UTC timestamp parser (e.g. "2026-12-23T04:00:00Z" or with fractional secs / offset).
pub fn parse_iso_utc_secs(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() < 19 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || (bytes.get(10) != Some(&b'T') && bytes.get(10) != Some(&b' '))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let year: i64 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: i64 = s[11..13].parse().ok()?;
    let min: i64 = s[14..16].parse().ok()?;
    let sec: i64 = s[17..19].parse().ok()?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=60).contains(&sec)
    {
        return None;
    }

    let mut rest = &s[19..];
    if let Some(stripped) = rest.strip_prefix('.') {
        let digits = stripped.bytes().take_while(|b| b.is_ascii_digit()).count();
        rest = &stripped[digits..];
    }

    let offset_secs: i64 = if rest.is_empty() || rest == "Z" || rest == "z" {
        0
    } else if (rest.starts_with('+') || rest.starts_with('-')) && rest.len() >= 6 {
        let sign = if rest.starts_with('+') { 1 } else { -1 };
        let oh: i64 = rest[1..3].parse().ok()?;
        let sep = rest.as_bytes()[3];
        let om: i64 = if sep == b':' {
            rest[4..6].parse().ok()?
        } else {
            rest[3..5].parse().ok()?
        };
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + min * 60 + sec - offset_secs)
}

// Howard Hinnant's civil-to-days algorithm (UTC days since 1970-01-01).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = m as i64 + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_codex_rate_limits(value: &serde_json::Value, fetched_at: i64) -> Quota {
    let mut windows = Vec::new();
    let bucket = value.get("rateLimits").unwrap_or(value);
    for key in ["primary", "secondary"] {
        let Some(win) = bucket.get(key) else {
            continue;
        };
        let Some(used) = win.get("usedPercent").and_then(|v| v.as_f64()) else {
            continue;
        };
        let mins = win.get("windowDurationMins").and_then(|v| v.as_i64());
        let resets_at = win.get("resetsAt").and_then(|v| v.as_i64());
        windows.push(QuotaWindow {
            label: window_label_from_minutes(mins),
            duration_mins: mins.filter(|&n| n > 0),
            used_percent: used.clamp(0.0, 100.0),
            resets_at,
        });
    }

    Quota {
        provider: QuotaProvider::Codex,
        status: if windows.is_empty() {
            QuotaStatus::Error
        } else {
            QuotaStatus::Ok
        },
        windows,
        fetched_at,
    }
}

pub fn parse_antigravity_usage(value: &serde_json::Value, fetched_at: i64) -> Quota {
    let mut windows = Vec::new();
    let groups = value
        .pointer("/command/data/groups")
        .and_then(|v| v.as_array());

    if let Some(groups) = groups {
        let multi_group = groups.len() > 1;
        for group in groups {
            let group_name = group.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let Some(buckets) = group.get("buckets").and_then(|v| v.as_array()) else {
                continue;
            };
            for bucket in buckets {
                let Some(rem) = bucket.get("remaining_fraction").and_then(|v| v.as_f64()) else {
                    continue;
                };
                let raw_window = bucket
                    .get("window")
                    .and_then(|v| v.as_str())
                    .or_else(|| bucket.get("name").and_then(|v| v.as_str()))
                    .unwrap_or("không rõ");
                let base_label = agy_window_label(raw_window);
                let duration_mins = agy_window_minutes(raw_window);
                let label = if multi_group && !group_name.is_empty() {
                    format!("{group_name} ({base_label})")
                } else {
                    base_label
                };
                let resets_at = bucket
                    .get("reset_time")
                    .and_then(|v| v.as_str())
                    .and_then(parse_iso_utc_secs);
                let used_percent = ((1.0 - rem).clamp(0.0, 1.0)) * 100.0;
                windows.push(QuotaWindow {
                    label,
                    duration_mins,
                    used_percent,
                    resets_at,
                });
            }
        }
    }

    Quota {
        provider: QuotaProvider::Antigravity,
        status: if windows.is_empty() {
            QuotaStatus::Error
        } else {
            QuotaStatus::Ok
        },
        windows,
        fetched_at,
    }
}

pub fn parse_claude_statusline_stdin(raw: &str, fetched_at: i64) -> Option<Quota> {
    let payload: serde_json::Value = serde_json::from_str(raw).ok()?;
    let rate = payload.get("rate_limits")?;
    let mut windows = Vec::new();
    for (key, label, duration_mins) in [
        ("five_hour", "5 giờ", 5 * 60),
        ("seven_day", "7 ngày", 7 * 1440),
    ] {
        let Some(win) = rate.get(key) else {
            continue;
        };
        let Some(used) = win.get("used_percentage").and_then(|v| v.as_f64()) else {
            continue;
        };
        let resets_at = win.get("resets_at").and_then(|v| v.as_i64());
        windows.push(QuotaWindow {
            label: label.to_string(),
            duration_mins: Some(duration_mins),
            used_percent: used.clamp(0.0, 100.0),
            resets_at,
        });
    }
    if windows.is_empty() {
        return None;
    }
    Some(Quota {
        provider: QuotaProvider::Claude,
        windows,
        fetched_at,
        status: QuotaStatus::Ok,
    })
}

/// Parses "Dec 22, 5pm (America/New_York)"; the date is omitted by some CLI versions.
fn parse_claude_reset(text: &str, now_secs: i64) -> Option<i64> {
    let (when, zone) = text.trim().split_once(" (")?;
    let zone: chrono_tz::Tz = zone.split(')').next()?.parse().ok()?;
    let (date, time) = match when.split_once(", ").or_else(|| when.split_once(" at ")) {
        Some((date, time)) => (Some(date), time),
        None => (None, when),
    };

    let time = time.trim().to_ascii_lowercase();
    let (clock, pm) = match time.strip_suffix("pm") {
        Some(rest) => (rest, true),
        None => (time.strip_suffix("am")?, false),
    };
    let (hour, minute) = clock.split_once(':').unwrap_or((clock, "0"));
    let hour = hour.trim().parse::<u32>().ok()? % 12 + if pm { 12 } else { 0 };
    let minute = minute.trim().parse::<u32>().ok()?;

    let now = chrono::DateTime::from_timestamp(now_secs, 0)?.with_timezone(&zone);
    let at = |day: chrono::NaiveDate| {
        let local = day.and_hms_opt(hour, minute, 0)?;
        Some(local.and_local_timezone(zone).earliest()?.timestamp())
    };
    match date {
        Some(date) => {
            let (month, day) = date.trim().split_once(' ')?;
            let month = month.parse::<chrono::Month>().ok()?.number_from_month();
            let day = day.parse::<u32>().ok()?;
            let this_year = at(chrono::NaiveDate::from_ymd_opt(now.year(), month, day)?)?;
            if this_year >= now_secs - 86_400 {
                Some(this_year)
            } else {
                at(chrono::NaiveDate::from_ymd_opt(now.year() + 1, month, day)?)
            }
        }
        None => {
            let today = at(now.date_naive())?;
            if today >= now_secs {
                Some(today)
            } else {
                at(now.date_naive().succ_opt()?)
            }
        }
    }
}

/// Reads the plan limits out of `claude -p /usage`. None when the CLI is not on a subscription login.
pub fn parse_claude_usage(text: &str, now_secs: i64, fetched_at: i64) -> Option<Quota> {
    let mut windows = Vec::new();
    for (prefix, label, duration_mins) in [
        ("Current session:", "5 giờ", 5 * 60),
        ("Current week (all models):", "7 ngày", 7 * 1440),
    ] {
        let Some(rest) = text.lines().find_map(|l| l.trim().strip_prefix(prefix)) else {
            continue;
        };
        let Some(used) = rest
            .split_once("% used")
            .and_then(|(n, _)| n.trim().parse::<f64>().ok())
        else {
            continue;
        };
        windows.push(QuotaWindow {
            label: label.to_string(),
            duration_mins: Some(duration_mins),
            used_percent: used.clamp(0.0, 100.0),
            resets_at: rest
                .split_once("resets ")
                .and_then(|(_, when)| parse_claude_reset(when, now_secs)),
        });
    }
    if windows.is_empty() {
        return None;
    }
    Some(Quota {
        provider: QuotaProvider::Claude,
        windows,
        fetched_at,
        status: QuotaStatus::Ok,
    })
}

fn find_claude() -> Option<PathBuf> {
    if let Some(p) = which("claude.exe").or_else(|| which("claude.cmd")) {
        return Some(p);
    }
    let home = std::env::var_os("USERPROFILE")?;
    let native = PathBuf::from(home).join(".local").join("bin").join("claude.exe");
    native.is_file().then_some(native)
}

/// `/usage` is answered by the CLI itself, without a model call, so polling it costs no quota.
pub fn fetch_claude_quota() -> Option<Quota> {
    let mut cmd = Command::new(find_claude()?);
    cmd.args([
        "-p",
        "/usage",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--setting-sources",
        "project",
    ])
    .current_dir(std::env::temp_dir())
    // Either variable would switch the CLI from the signed in plan to API billing.
    .env_remove("ANTHROPIC_API_KEY")
    .env_remove("ANTHROPIC_AUTH_TOKEN")
    .env_remove("ANTHROPIC_BASE_URL")
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    hide_window(&mut cmd);

    let out = cmd.output().ok()?;
    let fetched_at = now_millis();
    parse_claude_usage(
        &String::from_utf8_lossy(&out.stdout),
        fetched_at / 1000,
        fetched_at,
    )
}

pub fn load_claude_quota(path: &Path, now_ms: i64) -> Quota {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => {
            return Quota {
                provider: QuotaProvider::Claude,
                windows: Vec::new(),
                fetched_at: 0,
                status: QuotaStatus::NotInstalled,
            };
        }
    };
    let parsed: Quota = match serde_json::from_str(&raw) {
        Ok(q) => q,
        Err(_) => {
            return Quota {
                provider: QuotaProvider::Claude,
                windows: Vec::new(),
                fetched_at: 0,
                status: QuotaStatus::Error,
            };
        }
    };
    if parsed.windows.is_empty() {
        return Quota {
            status: QuotaStatus::Error,
            ..parsed
        };
    }
    let stale = now_ms - parsed.fetched_at > CLAUDE_STALE_AFTER_MS;
    Quota {
        status: if stale {
            QuotaStatus::Stale
        } else {
            QuotaStatus::Ok
        },
        ..parsed
    }
}

pub fn handle_claude_statusline_cli(out_path: &Path) -> i32 {
    use std::io::Read;
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        println!("Ciel: {}", crate::lang::tr("lỗi đọc stdin", "could not read stdin"));
        return 0;
    }
    let now_ms = now_millis();
    let Some(quota) = parse_claude_statusline_stdin(&input, now_ms) else {
        println!("Ciel: {}", crate::lang::tr("chưa có quota", "no quota yet"));
        return 0;
    };
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(payload) = serde_json::to_vec_pretty(&quota) {
        let tmp = out_path.with_extension("json.tmp");
        if std::fs::write(&tmp, payload).is_ok() {
            let _ = std::fs::rename(&tmp, out_path);
        }
    }
    let summary = quota
        .windows
        .iter()
        .map(|w| {
            let rem = (100.0 - w.used_percent).clamp(0.0, 100.0).round() as i64;
            if crate::lang::is_english() {
                format!("{} {}% left", w.label, rem)
            } else {
                format!("{} còn {}%", w.label, rem)
            }
        })
        .collect::<Vec<_>>()
        .join(" | ");
    println!("Ciel: {summary}");
    0
}

fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

fn which(binary: &str) -> Option<PathBuf> {
    let mut cmd = Command::new("where.exe");
    cmd.arg(binary).stdout(Stdio::piped()).stderr(Stdio::null());
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().map(str::trim).find(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn find_codex() -> Option<PathBuf> {
    if let Some(p) = which("codex").or_else(|| which("codex.exe")) {
        return Some(p);
    }
    let local = std::env::var_os("LOCALAPPDATA")?;
    let root = PathBuf::from(local).join("OpenAI").join("Codex").join("bin");
    let entries = std::fs::read_dir(root).ok()?;
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path().join("codex.exe");
        if path.is_file() {
            let mtime = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                best = Some((mtime, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub fn find_agy() -> Option<PathBuf> {
    if let Some(p) = which("agy").or_else(|| which("agy.exe")) {
        return Some(p);
    }
    let local = std::env::var_os("LOCALAPPDATA")?;
    let documented = PathBuf::from(local).join("agy").join("bin").join("agy.exe");
    documented.is_file().then_some(documented)
}

pub fn fetch_codex_quota() -> Quota {
    let fetched_at = now_millis();
    let Some(exe) = find_codex() else {
        return Quota {
            provider: QuotaProvider::Codex,
            windows: Vec::new(),
            fetched_at,
            status: QuotaStatus::NotInstalled,
        };
    };

    let mut cmd = Command::new(exe);
    cmd.arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_window(&mut cmd);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            return Quota {
                provider: QuotaProvider::Codex,
                windows: Vec::new(),
                fetched_at,
                status: QuotaStatus::Error,
            };
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        return Quota {
            provider: QuotaProvider::Codex,
            windows: Vec::new(),
            fetched_at,
            status: QuotaStatus::Error,
        };
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        return Quota {
            provider: QuotaProvider::Codex,
            windows: Vec::new(),
            fetched_at,
            status: QuotaStatus::Error,
        };
    };

    let init = serde_json::json!({
        "method": "initialize",
        "id": 0,
        "params": {
            "clientInfo": {
                "name": "ciel",
                "title": "Ciel",
                "version": env!("CARGO_PKG_VERSION")
            }
        }
    });
    if writeln!(stdin, "{init}").and_then(|_| stdin.flush()).is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Quota {
            provider: QuotaProvider::Codex,
            windows: Vec::new(),
            fetched_at,
            status: QuotaStatus::Error,
        };
    }

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if let Ok(msg) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                if tx.send(msg).is_err() {
                    break;
                }
            }
        }
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let mut result_quota: Option<Quota> = None;
    let mut status = QuotaStatus::Error;

    while std::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        let Ok(msg) = rx.recv_timeout(remaining.min(Duration::from_millis(500))) else {
            continue;
        };
        if msg.get("id").and_then(|v| v.as_i64()) == Some(0) {
            if msg.get("result").is_some() {
                let _ = writeln!(stdin, r#"{{"method":"initialized","params":{{}}}}"#);
                let _ = writeln!(
                    stdin,
                    r#"{{"method":"account/rateLimits/read","id":1}}"#
                );
                let _ = stdin.flush();
            } else {
                status = QuotaStatus::NotLoggedIn;
                break;
            }
        } else if msg.get("id").and_then(|v| v.as_i64()) == Some(1) {
            if let Some(res) = msg.get("result") {
                result_quota = Some(parse_codex_rate_limits(res, now_millis()));
            } else {
                status = QuotaStatus::NotLoggedIn;
            }
            break;
        }
    }

    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();

    result_quota.unwrap_or(Quota {
        provider: QuotaProvider::Codex,
        windows: Vec::new(),
        fetched_at: now_millis(),
        status,
    })
}

pub fn fetch_antigravity_quota() -> Quota {
    let fetched_at = now_millis();
    let Some(exe) = find_agy() else {
        return Quota {
            provider: QuotaProvider::Antigravity,
            windows: Vec::new(),
            fetched_at,
            status: QuotaStatus::NotInstalled,
        };
    };

    let tmp_dir = std::env::temp_dir().join(format!("ciel-agy-{fetched_at}"));
    let _ = std::fs::create_dir_all(&tmp_dir);

    let mut cmd = Command::new(exe);
    cmd.args(["usage", "--json"])
        .current_dir(&tmp_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut cmd);

    let output = cmd.output();
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let Ok(out) = output else {
        return Quota {
            provider: QuotaProvider::Antigravity,
            windows: Vec::new(),
            fetched_at,
            status: QuotaStatus::Error,
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) else {
        let stderr = String::from_utf8_lossy(&out.stderr).to_lowercase();
        let status = if stderr.contains("login") || stderr.contains("auth") {
            QuotaStatus::NotLoggedIn
        } else {
            QuotaStatus::Error
        };
        return Quota {
            provider: QuotaProvider::Antigravity,
            windows: Vec::new(),
            fetched_at,
            status,
        };
    };

    parse_antigravity_usage(&value, now_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codex_fixture_and_labels_by_duration() {
        let fixture = serde_json::json!({
            "rateLimits": {
                "primary": { "usedPercent": 29.0, "windowDurationMins": 300, "resetsAt": 1797960000 },
                "secondary": { "usedPercent": 42.5, "windowDurationMins": 10080, "resetsAt": 1798500000 }
            }
        });
        let q = parse_codex_rate_limits(&fixture, 1234);
        assert_eq!(q.status, QuotaStatus::Ok);
        assert_eq!(q.windows.len(), 2);
        assert_eq!(q.windows[0].label, "5 giờ");
        assert_eq!(q.windows[0].duration_mins, Some(300));
        assert!((q.windows[0].used_percent - 29.0).abs() < 0.01);
        assert_eq!(q.windows[1].label, "7 ngày");
        assert_eq!(q.windows[1].duration_mins, Some(10080));
        assert_eq!(q.windows[1].resets_at, Some(1798500000));
    }

    #[test]
    fn parses_antigravity_fixture_remaining_to_used() {
        let fixture = serde_json::json!({
            "status": "SUCCESS",
            "command": {
                "data": {
                    "groups": [{
                        "name": "Gemini Models",
                        "buckets": [
                            { "window": "5h", "remaining_fraction": 0.84, "reset_time": "2026-12-22T20:00:00Z" },
                            { "window": "weekly", "remaining_fraction": 0.25, "reset_time": "2026-12-29T00:00:00Z" },
                            { "window": "custom", "remaining_fraction": 0.5, "reset_time": "2026-12-25T00:00:00Z" }
                        ]
                    }]
                }
            }
        });
        let q = parse_antigravity_usage(&fixture, 555);
        assert_eq!(q.status, QuotaStatus::Ok);
        assert_eq!(q.windows.len(), 3);
        assert_eq!(q.windows[0].label, "5 giờ");
        assert_eq!(q.windows[0].duration_mins, Some(300));
        assert!((q.windows[0].used_percent - 16.0).abs() < 0.01);
        assert!(q.windows[0].resets_at.is_some());
        assert_eq!(q.windows[1].label, "7 ngày");
        assert_eq!(q.windows[1].duration_mins, Some(10080));
        assert!((q.windows[1].used_percent - 75.0).abs() < 0.01);
        assert_eq!(q.windows[2].duration_mins, None);
    }

    #[test]
    fn claude_missing_rate_limits_returns_none_not_zero() {
        let raw = r#"{"cost":{"total_cost_usd":0.12},"model":{"id":"claude"}}"#;
        assert!(parse_claude_statusline_stdin(raw, 1000).is_none());

        let valid = r#"{"rate_limits":{"five_hour":{"used_percentage":88,"resets_at":1797960000},"seven_day":{"used_percentage":35,"resets_at":1798500000}}}"#;
        let q = parse_claude_statusline_stdin(valid, 1000).expect("should parse");
        assert_eq!(q.windows.len(), 2);
        assert_eq!(q.windows[0].label, "5 giờ");
        assert_eq!(q.windows[0].duration_mins, Some(300));
        assert!((q.windows[0].used_percent - 88.0).abs() < 0.01);
        assert_eq!(q.windows[1].label, "7 ngày");
        assert_eq!(q.windows[1].duration_mins, Some(10080));
    }

    #[test]
    fn iso_utc_parser_handles_epoch_and_z() {
        assert_eq!(parse_iso_utc_secs("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso_utc_secs("1970-01-02T01:02:03Z"), Some(90123));
        assert_eq!(parse_iso_utc_secs("2026-12-22T20:00:00.500Z"), parse_iso_utc_secs("2026-12-22T20:00:00Z"));
        assert_eq!(parse_iso_utc_secs("invalid"), None);
    }

    #[test]
    fn parses_plan_limits_from_the_usage_command() {
        let text = "You are currently using your subscription to power your Claude Code usage\n\n\
            Current session: 25% used · 2h of 5h · resets Dec 22, 5pm (America/New_York)\n\
            Current week (all models): 40% used · day 2 of 7 · resets Dec 27, 6:30pm (America/New_York)\n";
        let now = parse_iso_utc_secs("2026-12-22T19:00:00Z").unwrap();
        let q = parse_claude_usage(text, now, 1).expect("plan limits");
        assert_eq!(q.windows.len(), 2);
        assert_eq!(q.windows[0].label, "5 giờ");
        assert_eq!(q.windows[0].duration_mins, Some(300));
        assert_eq!(q.windows[0].used_percent, 25.0);
        assert_eq!(q.windows[0].resets_at, parse_iso_utc_secs("2026-12-22T22:00:00Z"));
        assert_eq!(q.windows[1].duration_mins, Some(10080));
        assert_eq!(q.windows[1].used_percent, 40.0);
        assert_eq!(q.windows[1].resets_at, parse_iso_utc_secs("2026-12-27T23:30:00Z"));
    }

    #[test]
    fn reset_times_roll_over_to_the_next_day_and_year() {
        let now = parse_iso_utc_secs("2026-12-31T23:00:00Z").unwrap();
        assert_eq!(
            parse_claude_reset("Jan 2, 9am (UTC)", now),
            parse_iso_utc_secs("2027-01-02T09:00:00Z")
        );
        assert_eq!(
            parse_claude_reset("1am (UTC)", now),
            parse_iso_utc_secs("2027-01-01T01:00:00Z")
        );
        assert_eq!(parse_claude_reset("soon", now), None);
    }

    #[test]
    fn api_key_output_has_no_plan_limits() {
        assert_eq!(parse_claude_usage("Estimated cost: $0.0000", 0, 0), None);
    }
}
