use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use ical::parser::ical::component::IcalEvent;
use ical::IcalParser;
use rrule::RRuleSet;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

pub const DEADLINES_CACHE_FILE: &str = "deadlines-cache.json";
const PAST_HORIZON_DAYS: i64 = 7;
const FUTURE_HORIZON_DAYS: i64 = 35;
const MAX_ICS_BYTES: u64 = 15 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeadlineKind {
    Assignment,
    Event,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadlineItem {
    pub uid: String,
    pub base_uid: String,
    pub title: String,
    pub course: Option<String>,
    pub kind: DeadlineKind,
    /// Unix timestamp in seconds. For all-day items, local end of that date (23:59:59).
    pub due_at: i64,
    pub all_day: bool,
    /// Local calendar date YYYY-MM-DD (always matches Canvas date for VALUE=DATE items).
    pub date_key: String,
    pub url: Option<String>,
    pub completed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadlinesCache {
    pub fetched_at: Option<i64>,
    pub items: Vec<DeadlineItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadlinesView {
    pub has_feed_url: bool,
    pub has_outlook_link: bool,
    pub has_apple_link: bool,
    pub fetched_at: Option<i64>,
    pub error: Option<String>,
    pub items: Vec<DeadlineItem>,
}

pub fn classify_uid(uid: &str) -> DeadlineKind {
    if uid.starts_with("event-assignment-") {
        DeadlineKind::Assignment
    } else {
        DeadlineKind::Event
    }
}

/// Split trailing `[COURSE CODE]` from Canvas SUMMARY strings for cleaner display.
/// Never used to classify assignment vs event.
pub fn split_summary_course(raw: &str) -> (String, Option<String>) {
    let text = unescape_ical_text(raw).trim().to_string();
    if let Some(open) = text.rfind('[') {
        if text.ends_with(']') && open > 0 {
            let course = text[open + 1..text.len() - 1].trim();
            let title = text[..open].trim();
            if !course.is_empty() && !title.is_empty() {
                return (title.to_string(), Some(course.to_string()));
            }
        }
    }
    (text, None)
}

fn unescape_ical_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push(' '),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Canvas emits duplicate parameters like `DTSTART;VALUE=DATE;VALUE=DATE:20261225`.
/// Deduplicate identical parameter pairs on property lines before feeding `ical`.
fn sanitize_duplicate_params(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for stripped in raw.lines() {
        // Keep folded continuation lines untouched.
        if stripped.starts_with(' ') || stripped.starts_with('\t') || stripped.is_empty() {
            out.push_str(stripped);
            out.push('\n');
            continue;
        }
        if let Some(colon_idx) = find_unquoted_colon(stripped) {
            let head = &stripped[..colon_idx];
            let tail = &stripped[colon_idx..];
            if head.contains(';') {
                let mut parts = head.split(';');
                if let Some(name) = parts.next() {
                    out.push_str(name);
                    let mut seen = HashSet::new();
                    for param in parts {
                        let key = param.to_ascii_uppercase();
                        if seen.insert(key) {
                            out.push(';');
                            out.push_str(param);
                        }
                    }
                    out.push_str(tail);
                    out.push('\n');
                    continue;
                }
            }
        }
        out.push_str(stripped);
        out.push('\n');
    }
    out
}

fn find_unquoted_colon(line: &str) -> Option<usize> {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => return Some(idx),
            _ => {}
        }
    }
    None
}

fn get_prop<'a>(ev: &'a IcalEvent, name: &str) -> Option<&'a ical::property::Property> {
    ev.properties
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
}

fn get_param(prop: &ical::property::Property, key: &str) -> Option<String> {
    let params = prop.params.as_ref()?;
    for (k, values) in params {
        if k.eq_ignore_ascii_case(key) {
            if let Some(v) = values.first() {
                return Some(v.clone());
            }
        }
    }
    None
}

fn is_date_only(prop: &ical::property::Property, value: &str) -> bool {
    if let Some(v) = get_param(prop, "VALUE") {
        if v.eq_ignore_ascii_case("DATE") {
            return true;
        }
    }
    value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit())
}

fn resolve_tz(tzid: &str) -> Option<Tz> {
    if let Ok(tz) = Tz::from_str(tzid) {
        return Some(tz);
    }
    // Common Windows TZID names sometimes seen in non-Canvas feeds.
    match tzid.trim() {
        "Eastern Standard Time" => Some(chrono_tz::America::New_York),
        "Central Standard Time" => Some(chrono_tz::America::Chicago),
        "Mountain Standard Time" => Some(chrono_tz::America::Denver),
        "Pacific Standard Time" => Some(chrono_tz::America::Los_Angeles),
        "SE Asia Standard Time" => Some(chrono_tz::Asia::Ho_Chi_Minh),
        "Alaskan Standard Time" => Some(chrono_tz::America::Anchorage),
        "Hawaiian Standard Time" => Some(chrono_tz::Pacific::Honolulu),
        "UTC" | "GMT" | "Coordinated Universal Time" => Some(chrono_tz::UTC),
        _ => None,
    }
}

fn iana_name(tzid: &str) -> String {
    resolve_tz(tzid).map_or_else(|| tzid.to_string(), |tz| tz.name().to_string())
}

fn parse_naive_date(val: &str) -> Option<NaiveDate> {
    let trimmed = val.trim();
    if trimmed.len() < 8 {
        return None;
    }
    NaiveDate::parse_from_str(&trimmed[..8], "%Y%m%d").ok()
}

fn local_end_of_day(date: NaiveDate) -> i64 {
    let naive = date.and_hms_opt(23, 59, 59).expect("valid eod time");
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => dt.timestamp(),
        chrono::LocalResult::Ambiguous(a, b) => a.max(b).timestamp(),
        chrono::LocalResult::None => Utc.from_utc_datetime(&naive).timestamp(),
    }
}

fn local_date_key_for_ts(ts: i64) -> String {
    match Local.timestamp_opt(ts, 0) {
        chrono::LocalResult::Single(dt) => dt.format("%Y-%m-%d").to_string(),
        _ => match Utc.timestamp_opt(ts, 0) {
            chrono::LocalResult::Single(dt) => dt.format("%Y-%m-%d").to_string(),
            _ => String::new(),
        },
    }
}

fn parse_event_datetime(prop: &ical::property::Property) -> Option<(i64, bool, String)> {
    let value = prop.value.as_deref()?.trim();
    if value.is_empty() {
        return None;
    }

    if is_date_only(prop, value) {
        let date = parse_naive_date(value)?;
        let ts = local_end_of_day(date);
        return Some((ts, true, date.format("%Y-%m-%d").to_string()));
    }

    if let Some(utc_str) = value.strip_suffix('Z').or_else(|| value.strip_suffix('z')) {
        let naive = NaiveDateTime::parse_from_str(utc_str, "%Y%m%dT%H%M%S").ok()?;
        let dt = Utc.from_utc_datetime(&naive);
        let ts = dt.timestamp();
        return Some((ts, false, local_date_key_for_ts(ts)));
    }

    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    if let Some(tzid) = get_param(prop, "TZID") {
        if let Some(tz) = resolve_tz(&tzid) {
            let ts = match tz.from_local_datetime(&naive) {
                chrono::LocalResult::Single(dt) => dt.timestamp(),
                chrono::LocalResult::Ambiguous(a, b) => a.min(b).timestamp(),
                chrono::LocalResult::None => Utc.from_utc_datetime(&naive).timestamp(),
            };
            return Some((ts, false, local_date_key_for_ts(ts)));
        }
    }

    let ts = match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => dt.timestamp(),
        chrono::LocalResult::Ambiguous(a, b) => a.min(b).timestamp(),
        chrono::LocalResult::None => Utc.from_utc_datetime(&naive).timestamp(),
    };
    Some((ts, false, local_date_key_for_ts(ts)))
}

fn expand_rrule_instances(
    ev: &IcalEvent,
    dtstart_prop: &ical::property::Property,
    rrule_val: &str,
    from_ts: i64,
    to_ts: i64,
    all_day: bool,
) -> Option<Vec<(i64, String)>> {
    let dtstart_val = dtstart_prop.value.as_deref()?.trim();
    let tzid = get_param(dtstart_prop, "TZID");
    let dtstart_line = if all_day {
        format!("DTSTART;VALUE=DATE:{}", &dtstart_val[..8.min(dtstart_val.len())])
    } else if let Some(tz) = tzid {
        format!("DTSTART;TZID={}:{dtstart_val}", iana_name(&tz))
    } else {
        format!("DTSTART:{dtstart_val}")
    };

    let mut lines = vec![dtstart_line, format!("RRULE:{rrule_val}")];
    for prop in &ev.properties {
        if prop.name.eq_ignore_ascii_case("EXDATE") {
            if let Some(val) = prop.value.as_deref() {
                if let Some(tz) = get_param(prop, "TZID") {
                    lines.push(format!("EXDATE;TZID={}:{val}", iana_name(&tz)));
                } else if is_date_only(prop, val) {
                    lines.push(format!("EXDATE;VALUE=DATE:{val}"));
                } else {
                    lines.push(format!("EXDATE:{val}"));
                }
            }
        }
    }

    let rrule_block = lines.join("\n");
    let rrule_set: RRuleSet = rrule_block.parse().ok()?;
    let after = DateTime::<Utc>::from_timestamp(from_ts, 0)?.with_timezone(&rrule::Tz::UTC);
    let before = DateTime::<Utc>::from_timestamp(to_ts, 0)?.with_timezone(&rrule::Tz::UTC);
    let result = rrule_set.after(after).before(before).all(100);

    let mut out = Vec::new();
    for dt in result.dates {
        if all_day {
            let date = dt.date_naive();
            out.push((local_end_of_day(date), date.format("%Y-%m-%d").to_string()));
        } else {
            let ts = dt.timestamp();
            out.push((ts, local_date_key_for_ts(ts)));
        }
    }
    Some(out)
}

pub fn parse_ics_feed(
    raw: &str,
    now_secs: i64,
    completed_uids: &HashSet<String>,
) -> Result<Vec<DeadlineItem>, String> {
    let cleaned = sanitize_duplicate_params(raw);
    let reader = BufReader::new(cleaned.as_bytes());
    let parser = IcalParser::new(reader);

    let from_ts = now_secs - PAST_HORIZON_DAYS * 86_400;
    let to_ts = now_secs + FUTURE_HORIZON_DAYS * 86_400;

    let mut items = Vec::new();
    let mut seen_ids = HashSet::new();

    for cal_res in parser {
        let cal = cal_res.map_err(|e| format!("{}: {e}", crate::lang::tr("Không parse được file ICS", "Could not parse the ICS file")))?;
        for ev in cal.events {
            let base_uid = get_prop(&ev, "UID")
                .and_then(|p| p.value.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_string();
            if base_uid.is_empty() {
                continue;
            }

            let raw_summary = get_prop(&ev, "SUMMARY")
                .and_then(|p| p.value.as_deref())
                .unwrap_or(crate::lang::tr("(Không có tên)", "(Untitled)"));
            let (title, course) = split_summary_course(raw_summary);
            let kind = classify_uid(&base_uid);

            // Never expose non-https URLs from external feeds.
            let url = get_prop(&ev, "URL")
                .and_then(|p| p.value.as_deref())
                .map(str::trim)
                .filter(|u| crate::secrets::is_valid_https_url(u))
                .map(str::to_string);

            let Some(dtstart_prop) = get_prop(&ev, "DTSTART") else {
                continue;
            };
            let Some((start_ts, all_day, start_date_key)) = parse_event_datetime(dtstart_prop)
            else {
                continue;
            };

            if let Some(rrule_val) = get_prop(&ev, "RRULE").and_then(|p| p.value.as_deref()) {
                if let Some(instances) =
                    expand_rrule_instances(&ev, dtstart_prop, rrule_val, from_ts, to_ts, all_day)
                {
                    for (inst_ts, inst_key) in instances {
                        let uid = format!("{base_uid}::{inst_key}");
                        if !seen_ids.insert(uid.clone()) {
                            continue;
                        }
                        let completed =
                            completed_uids.contains(&uid) || completed_uids.contains(&base_uid);
                        items.push(DeadlineItem {
                            uid,
                            base_uid: base_uid.clone(),
                            title: title.clone(),
                            course: course.clone(),
                            kind,
                            due_at: inst_ts,
                            all_day,
                            date_key: inst_key,
                            url: url.clone(),
                            completed,
                        });
                    }
                    continue;
                }
            }

            if !seen_ids.insert(base_uid.clone()) {
                continue;
            }
            let completed = completed_uids.contains(&base_uid);
            items.push(DeadlineItem {
                uid: base_uid.clone(),
                base_uid,
                title,
                course,
                kind,
                due_at: start_ts,
                all_day,
                date_key: start_date_key,
                url,
                completed,
            });
        }
    }

    items.sort_by_key(|item| (item.due_at, item.uid.clone()));
    Ok(items)
}

pub fn fetch_ics_text(url: &str) -> Result<String, String> {
    if !crate::secrets::is_valid_https_url(url) {
        return Err(crate::lang::tr("Chỉ nhận link Calendar Feed bắt đầu bằng https://", "Only Calendar Feed links starting with https:// are accepted").to_string());
    }
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(25)))
        .build()
        .new_agent();
    let mut resp = agent
        .get(url)
        .call()
        .map_err(|_| crate::lang::tr("Không tải được lịch (kiểm tra mạng hoặc link)", "Could not download the calendar (check your network or the link)").to_string())?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(MAX_ICS_BYTES)
        .read_to_string()
        .map_err(|_| crate::lang::tr("Không đọc được nội dung lịch", "Could not read the calendar").to_string())?;
    Ok(body)
}

pub fn load_cache(path: &Path) -> DeadlinesCache {
    let Ok(raw) = fs::read_to_string(path) else {
        return DeadlinesCache::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_cache_atomic(path: &Path, cache: &DeadlinesCache) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không tạo được thư mục dữ liệu", "Could not create the data folder")))?;
    }
    let payload = serde_json::to_vec_pretty(cache)
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mã hóa được cache lịch", "Could not encode the calendar cache")))?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file =
            File::create(&tmp).map_err(|e| format!("{}: {e}", crate::lang::tr("Không tạo được file cache tạm", "Could not create the temporary cache file")))?;
        file.write_all(&payload)
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không ghi được cache tạm", "Could not write the temporary cache")))?;
        file.sync_all()
            .map_err(|e| format!("{}: {e}", crate::lang::tr("Không đồng bộ được cache tạm", "Could not flush the temporary cache")))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", crate::lang::tr("Không lưu được cache lịch", "Could not save the calendar cache"))
    })
}

pub fn apply_completed_flags(items: &mut [DeadlineItem], completed_uids: &HashSet<String>) {
    for item in items.iter_mut() {
        item.completed =
            completed_uids.contains(&item.uid) || completed_uids.contains(&item.base_uid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CANVAS_ICS: &str = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
PRODID:-//Canvas//Synthetic Test//EN\r\n\
BEGIN:VEVENT\r\n\
UID:event-assignment-101\r\n\
DTSTART;VALUE=DATE;VALUE=DATE:20261225\r\n\
SUMMARY:Homework 9 [MATH 234]\r\n\
URL:https://canvas.example.edu/calendar#assignment_101\r\n\
X-ALT-DESC;FMTTYPE=text/html:<p><b>HTML ignored</b></p>\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:event-assignment-202\r\n\
DTSTART:20261223T045900Z\r\n\
SUMMARY:Project 4 [CS 300]\r\n\
URL:https://canvas.example.edu/calendar#assignment_202\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:event-calendar-event-303\r\n\
DTSTART:20261224T150000Z\r\n\
DTEND:20261224T160000Z\r\n\
SUMMARY:Review Session [CS 300]\r\n\
URL:https://canvas.example.edu/calendar#calendar_event_303\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:event-calendar-event-404\r\n\
DTSTART;TZID=America/New_York:20261226T100000\r\n\
SUMMARY:Office Hours\r\n\
URL:javascript:alert(1)\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:event-calendar-event-505\r\n\
DTSTART:20261222T180000Z\r\n\
RRULE:FREQ=WEEKLY;COUNT=3\r\n\
SUMMARY:Lab Check-in [CS 300]\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn parses_canvas_quirks_classification_and_rrule() {
        let now = Utc.with_ymd_and_hms(2026, 12, 22, 12, 0, 0).unwrap().timestamp();
        let mut completed = HashSet::new();
        completed.insert("event-assignment-101".to_string());

        let items = parse_ics_feed(SAMPLE_CANVAS_ICS, now, &completed).expect("should parse");

        // 4 single events + 3 weekly recurring instances = 7 items.
        assert_eq!(items.len(), 7);

        let hw = items
            .iter()
            .find(|i| i.uid == "event-assignment-101")
            .expect("hw missing");
        assert_eq!(hw.kind, DeadlineKind::Assignment);
        assert!(hw.all_day);
        assert_eq!(hw.date_key, "2026-12-25");
        assert_eq!(hw.title, "Homework 9");
        assert_eq!(hw.course.as_deref(), Some("MATH 234"));
        assert!(hw.completed);

        let proj = items
            .iter()
            .find(|i| i.uid == "event-assignment-202")
            .expect("proj missing");
        assert_eq!(proj.kind, DeadlineKind::Assignment);
        assert!(!proj.all_day);
        assert_eq!(
            proj.due_at,
            Utc.with_ymd_and_hms(2026, 12, 23, 4, 59, 0).unwrap().timestamp()
        );

        let session = items
            .iter()
            .find(|i| i.uid == "event-calendar-event-303")
            .expect("session missing");
        assert_eq!(session.kind, DeadlineKind::Event);
        assert_eq!(session.title, "Review Session");
        assert_eq!(session.course.as_deref(), Some("CS 300"));

        let office = items
            .iter()
            .find(|i| i.uid == "event-calendar-event-404")
            .expect("office missing");
        assert_eq!(office.kind, DeadlineKind::Event);
        // 10:00 EST (UTC-5) = 15:00 UTC.
        assert_eq!(
            office.due_at,
            Utc.with_ymd_and_hms(2026, 12, 26, 15, 0, 0).unwrap().timestamp()
        );
        // Non-https URLs must be stripped.
        assert!(office.url.is_none());

        let recurring: Vec<&DeadlineItem> = items
            .iter()
            .filter(|i| i.base_uid == "event-calendar-event-505")
            .collect();
        assert_eq!(recurring.len(), 3);
    }

    #[test]
    fn duplicate_param_sanitizer_preserves_quoted_values() {
        let input = "DTSTART;VALUE=DATE;VALUE=DATE:20261225\r\nSUMMARY;LANGUAGE=en:Test: Value\r\n";
        let cleaned = sanitize_duplicate_params(input);
        assert_eq!(
            cleaned,
            "DTSTART;VALUE=DATE:20261225\nSUMMARY;LANGUAGE=en:Test: Value\n"
        );
    }

    #[test]
    fn splits_summary_course_safely() {
        assert_eq!(
            split_summary_course("Project 4 [CS 300]"),
            ("Project 4".to_string(), Some("CS 300".to_string()))
        );
        assert_eq!(
            split_summary_course("Office Hours"),
            ("Office Hours".to_string(), None)
        );
        assert_eq!(
            split_summary_course("[Only Bracket]"),
            ("[Only Bracket]".to_string(), None)
        );
    }

    #[test]
    fn weekly_events_with_windows_zone_names_still_repeat() {
        let raw = "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:class-1\nSUMMARY:Class\n\
            DTSTART;TZID=Central Standard Time:20260901T090000\nRRULE:FREQ=WEEKLY\n\
            END:VEVENT\nEND:VCALENDAR\n";
        let now = 1_797_000_000;
        let items = parse_ics_feed(raw, now, &HashSet::new()).expect("parsed");
        assert!(items.len() > 3, "expected weekly instances, got {}", items.len());
        assert!(items.iter().all(|item| item.due_at >= now - PAST_HORIZON_DAYS * 86_400));
    }
}
