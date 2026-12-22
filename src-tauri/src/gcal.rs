use crate::ics::{DeadlineItem, DeadlineKind};
use crate::secrets;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::{form_urlencoded, Url};

const GOOGLE_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_REVOKE_ENDPOINT: &str = "https://oauth2.googleapis.com/revoke";
const GOOGLE_EVENTS_BASE: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const GOOGLE_SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";

const OAUTH_TIMEOUT_SECS: u64 = 180;
const FETCH_DAYS_AHEAD: i64 = 60;
const DEFAULT_DURATION_MINS: i64 = 60;
const MAX_DURATION_DAYS: i64 = 31;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GcalEvent {
    pub id: String,
    pub title: String,
    /// Unix timestamp in seconds (local end of day for all-day events).
    pub due_at: i64,
    pub all_day: bool,
    /// YYYY-MM-DD local date key.
    pub date_key: String,
    /// HH:MM local time when timed, None when all-day.
    pub start_time: Option<String>,
    /// Duration in minutes for timed events.
    pub duration_mins: i64,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Google,
    Outlook,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GcalView {
    pub provider: Provider,
    pub has_credentials: bool,
    pub connected: bool,
    pub connecting: bool,
    pub fetched_at: Option<i64>,
    pub error: Option<String>,
    pub events: Vec<GcalEvent>,
}

pub struct GcalStore {
    pub provider: Provider,
    pub(crate) access_token: Mutex<Option<(String, i64)>>,
    pub events: Mutex<Vec<GcalEvent>>,
    pub fetched_at: Mutex<Option<i64>>,
    pub last_error: Mutex<Option<String>>,
    pub connecting: Arc<AtomicBool>,
}

impl Default for GcalStore {
    fn default() -> Self {
        Self {
            provider: Provider::Google,
            access_token: Mutex::new(None),
            events: Mutex::new(Vec::new()),
            fetched_at: Mutex::new(None),
            last_error: Mutex::new(None),
            connecting: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl GcalStore {
    pub fn view(&self) -> GcalView {
        GcalView {
            provider: self.provider,
            has_credentials: self.has_credentials(),
            connected: self.has_refresh_token(),
            connecting: self.connecting.load(Ordering::Relaxed),
            fetched_at: *self.fetched_at.lock().expect("gcal fetched_at poisoned"),
            error: self.last_error.lock().expect("gcal error poisoned").clone(),
            events: self.events.lock().expect("gcal events poisoned").clone(),
        }
    }

    pub fn new(provider: Provider) -> Self {
        Self {
            provider,
            ..Self::default()
        }
    }

    pub fn has_credentials(&self) -> bool {
        match self.provider {
            Provider::Google => secrets::has_gcal_credentials(),
            Provider::Outlook => secrets::has_outlook_client_id(),
        }
    }

    pub fn has_refresh_token(&self) -> bool {
        match self.provider {
            Provider::Google => secrets::has_gcal_refresh_token(),
            Provider::Outlook => secrets::has_outlook_refresh_token(),
        }
    }

    pub fn deadline_items(&self) -> Vec<DeadlineItem> {
        self.events
            .lock()
            .expect("gcal events poisoned")
            .iter()
            .map(|ev| event_to_deadline(self.provider, ev))
            .collect()
    }

    pub fn clear_runtime(&self) {
        *self.access_token.lock().expect("gcal token poisoned") = None;
        *self.events.lock().expect("gcal events poisoned") = Vec::new();
        *self.fetched_at.lock().expect("gcal fetched_at poisoned") = None;
    }
}

pub fn event_to_deadline(provider: Provider, ev: &GcalEvent) -> DeadlineItem {
    let prefix = match provider {
        Provider::Google => "gcal",
        Provider::Outlook => "outlook",
    };
    DeadlineItem {
        uid: format!("{prefix}:{}", ev.id),
        base_uid: format!("{prefix}:{}", ev.id),
        title: ev.title.clone(),
        course: None,
        kind: DeadlineKind::Event,
        due_at: ev.due_at,
        all_day: ev.all_day,
        date_key: ev.date_key.clone(),
        url: ev.url.clone(),
        completed: false,
    }
}

pub fn pkce_challenge_for(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn generate_pkce_pair() -> Result<(String, String), String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tạo PKCE", "PKCE generation failed")))?;
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let challenge = pkce_challenge_for(&verifier);
    Ok((verifier, challenge))
}

pub fn generate_state() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Lỗi tạo state", "State generation failed")))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn verify_state(expected: &str, received: Option<&str>) -> Result<(), String> {
    let Some(got) = received else {
        return Err(crate::lang::tr(
            "Thiếu tham số state khi đăng nhập Google",
            "Missing OAuth state parameter",
        )
        .to_string());
    };
    if expected.is_empty() || expected.len() != got.len() {
        return Err(crate::lang::tr(
            "Tham số state không khớp, đã hủy đăng nhập",
            "OAuth state mismatch, sign-in cancelled",
        )
        .to_string());
    }
    let mut diff: u8 = 0;
    for (a, b) in expected.bytes().zip(got.bytes()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        return Err(crate::lang::tr(
            "Tham số state không khớp, đã hủy đăng nhập",
            "OAuth state mismatch, sign-in cancelled",
        )
        .to_string());
    }
    Ok(())
}

pub fn parse_oauth_callback(
    request_line: &str,
) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let target = request_line.split_whitespace().nth(1)?;
    if !target.starts_with('/') {
        return None;
    }
    let full = format!("http://127.0.0.1{target}");
    let url = Url::parse(&full).ok()?;
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }
    if code.is_none() && error.is_none() {
        return None;
    }
    Some((code, state, error))
}

pub fn build_auth_url(
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> Result<String, String> {
    let mut url = Url::parse(GOOGLE_AUTH_ENDPOINT)
        .map_err(|e| format!("URL auth error: {e}"))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", GOOGLE_SCOPE)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    Ok(url.to_string())
}

pub fn build_event_payload(
    title: &str,
    date_key: &str,
    start_time: Option<&str>,
    duration_mins: Option<i64>,
) -> Result<serde_json::Value, String> {
    let summary = title.trim();
    if summary.is_empty() {
        return Err(crate::lang::tr(
            "Tên sự kiện không được để trống",
            "Event title cannot be empty",
        )
        .to_string());
    }
    let date = NaiveDate::parse_from_str(date_key.trim(), "%Y-%m-%d").map_err(|_| {
        crate::lang::tr("Ngày không hợp lệ (YYYY-MM-DD)", "Invalid date (YYYY-MM-DD)").to_string()
    })?;

    let time_trimmed = start_time.map(str::trim).filter(|s| !s.is_empty());
    match time_trimmed {
        None => {
            let days = duration_mins.map_or(1, |m| (m / 1440).clamp(1, MAX_DURATION_DAYS));
            let end_date = date + ChronoDuration::days(days);
            Ok(serde_json::json!({
                "summary": summary,
                "start": { "date": date.format("%Y-%m-%d").to_string() },
                "end": { "date": end_date.format("%Y-%m-%d").to_string() }
            }))
        }
        Some(hhmm) => {
            let time = NaiveTime::parse_from_str(hhmm, "%H:%M").map_err(|_| {
                crate::lang::tr("Giờ không hợp lệ (HH:MM)", "Invalid time (HH:MM)").to_string()
            })?;
            let naive = date.and_time(time);
            let start_dt = match Local.from_local_datetime(&naive) {
                chrono::LocalResult::Single(dt) => dt,
                chrono::LocalResult::Ambiguous(a, _) => a,
                chrono::LocalResult::None => {
                    return Err(crate::lang::tr(
                        "Giờ này không tồn tại ở múi giờ hiện tại",
                        "This time does not exist in the local time zone",
                    )
                    .to_string());
                }
            };
            let mins = duration_mins
                .unwrap_or(DEFAULT_DURATION_MINS)
                .clamp(5, MAX_DURATION_DAYS * 1440);
            let end_dt = start_dt + ChronoDuration::minutes(mins);
            Ok(serde_json::json!({
                "summary": summary,
                "start": { "dateTime": start_dt.to_rfc3339() },
                "end": { "dateTime": end_dt.to_rfc3339() }
            }))
        }
    }
}

pub(crate) fn local_end_of_day(date: NaiveDate) -> i64 {
    let naive = date.and_hms_opt(23, 59, 59).expect("valid eod time");
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => dt.timestamp(),
        chrono::LocalResult::Ambiguous(a, b) => a.max(b).timestamp(),
        chrono::LocalResult::None => Utc.from_utc_datetime(&naive).timestamp(),
    }
}

pub fn parse_events_response(value: &serde_json::Value) -> Vec<GcalEvent> {
    let Some(items) = value.get("items").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        if item.get("status").and_then(|v| v.as_str()) == Some("cancelled") {
            continue;
        }
        let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let title = item
            .get("summary")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::lang::tr("(Không có tên)", "(Untitled)"))
            .to_string();
        let url = item
            .get("htmlLink")
            .and_then(|v| v.as_str())
            .filter(|u| secrets::is_valid_https_url(u))
            .map(str::to_string);

        let Some(start) = item.get("start") else {
            continue;
        };
        if let Some(date_str) = start.get("date").and_then(|v| v.as_str()) {
            let Ok(date) = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d") else {
                continue;
            };
            let days = item
                .pointer("/end/date")
                .and_then(|v| v.as_str())
                .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
                .map_or(1, |end| (end - date).num_days().clamp(1, MAX_DURATION_DAYS));
            out.push(GcalEvent {
                id: id.to_string(),
                title,
                due_at: local_end_of_day(date),
                all_day: true,
                date_key: date.format("%Y-%m-%d").to_string(),
                start_time: None,
                duration_mins: days * 1440,
                url,
            });
            continue;
        }

        if let Some(dt_str) = start.get("dateTime").and_then(|v| v.as_str()) {
            let Ok(start_dt) = DateTime::parse_from_rfc3339(dt_str.trim()) else {
                continue;
            };
            let local_start = start_dt.with_timezone(&Local);
            let duration_mins = item
                .pointer("/end/dateTime")
                .and_then(|v| v.as_str())
                .and_then(|s| DateTime::parse_from_rfc3339(s.trim()).ok())
                .map(|end_dt| (end_dt - start_dt).num_minutes().clamp(5, MAX_DURATION_DAYS * 1440))
                .unwrap_or(DEFAULT_DURATION_MINS);
            out.push(GcalEvent {
                id: id.to_string(),
                title,
                due_at: start_dt.timestamp(),
                all_day: false,
                date_key: local_start.format("%Y-%m-%d").to_string(),
                start_time: Some(local_start.format("%H:%M").to_string()),
                duration_mins,
                url,
            });
        }
    }
    out.sort_by_key(|ev| (ev.due_at, ev.id.clone()));
    out
}

pub(crate) fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent()
}

pub(crate) fn wait_for_oauth_code(
    listener: TcpListener,
    expected_state: &str,
    account: &str,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| crate::lang::tr("Không mở được cổng chờ đăng nhập", "Could not configure local callback port").to_string())?;
    let deadline = Instant::now() + Duration::from_secs(OAUTH_TIMEOUT_SECS);

    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let Some((code, state, oauth_err)) = parse_oauth_callback(first_line) else {
                    let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                    continue;
                };

                let result = if let Some(err) = oauth_err {
                    Err(format!(
                        "{}: {err}",
                        crate::lang::tr("{} từ chối đăng nhập", "{} sign-in denied").replace("{}", account)
                    ))
                } else {
                    verify_state(expected_state, state.as_deref()).and_then(|()| {
                        code.ok_or_else(|| {
                            crate::lang::tr("Thiếu mã xác thực {}", "Missing {} authorization code")
                                .replace("{}", account)
                        })
                    })
                };

                let msg = if result.is_ok() {
                    crate::lang::tr(
                        "Đã kết nối lịch. Bạn có thể đóng tab này và quay lại Ciel.",
                        "Google Calendar connected. You can close this tab and return to Ciel.",
                    )
                } else {
                    crate::lang::tr(
                        "Kết nối chưa thành công. Hãy đóng tab này và thử lại trong Ciel.",
                        "Sign-in failed. Please close this tab and try again in Ciel.",
                    )
                };
                let body = format!(
                    "<!doctype html><html><head><meta charset='utf-8'><title>Ciel</title></head><body style='font-family:Segoe UI,sans-serif;background:#0b1233;color:#edf5ff;display:grid;place-items:center;height:100vh;margin:0'><p>{msg}</p></body></html>"
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
                return result;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(_) => {
                return Err(crate::lang::tr("Lỗi kết nối khi chờ đăng nhập {}", "Connection error while waiting for {} sign-in").replace("{}", account));
            }
        }
    }

    Err(crate::lang::tr("Hết thời gian chờ đăng nhập {} (3 phút)", "{} sign-in timed out (3 minutes)").replace("{}", account))
}

fn exchange_code_for_tokens(
    client_id: &str,
    client_secret: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<(String, i64, String), String> {
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("code", code)
        .append_pair("client_id", client_id)
        .append_pair("client_secret", client_secret)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_verifier", verifier)
        .append_pair("grant_type", "authorization_code")
        .finish();

    let mut resp = http_agent()
        .post(GOOGLE_TOKEN_ENDPOINT)
        .header("content-type", "application/x-www-form-urlencoded")
        .send(&body)
        .map_err(|_| {
            crate::lang::tr(
                "Không đổi được mã đăng nhập với Google",
                "Could not exchange sign-in code with Google",
            )
            .to_string()
        })?;
    let text = resp.body_mut().read_to_string().map_err(|_| {
        crate::lang::tr("Không đọc được phản hồi token", "Could not read token response")
            .to_string()
    })?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        crate::lang::tr("Phản hồi token không hợp lệ", "Invalid token response").to_string()
    })?;
    let access = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            crate::lang::tr("Google không trả về access token", "Google returned no access token")
                .to_string()
        })?
        .to_string();
    let expires_in = json
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);
    let refresh = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            crate::lang::tr(
                "Google không trả về refresh token. Hãy thử kết nối lại.",
                "Google returned no refresh token. Please try connecting again.",
            )
            .to_string()
        })?
        .to_string();
    let expires_at = Utc::now().timestamp() + expires_in - 60;
    Ok((access, expires_at, refresh))
}

fn ensure_access_token(store: &GcalStore) -> Result<String, String> {
    let now = Utc::now().timestamp();
    if let Some((tok, exp)) = store.access_token.lock().expect("gcal token poisoned").clone() {
        if exp > now {
            return Ok(tok);
        }
    }

    let Some(client_id) = secrets::get_gcal_client_id()? else {
        return Err(crate::lang::tr("Chưa có Google Client ID", "Missing Google Client ID").to_string());
    };
    let Some(client_secret) = secrets::get_gcal_client_secret()? else {
        return Err(crate::lang::tr("Chưa có Google Client secret", "Missing Google Client secret").to_string());
    };
    let Some(refresh_token) = secrets::get_gcal_refresh_token()? else {
        return Err(crate::lang::tr("Chưa kết nối Google Calendar", "Google Calendar is not connected").to_string());
    };

    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &client_id)
        .append_pair("client_secret", &client_secret)
        .append_pair("refresh_token", &refresh_token)
        .append_pair("grant_type", "refresh_token")
        .finish();

    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();

    let mut resp = agent
        .post(GOOGLE_TOKEN_ENDPOINT)
        .header("content-type", "application/x-www-form-urlencoded")
        .send(&body)
        .map_err(|_| {
            crate::lang::tr(
                "Không kết nối được máy chủ Google để làm mới token",
                "Could not reach Google to refresh token",
            )
            .to_string()
        })?;

    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if status == 400 || status == 401 {
        let is_revoked = text.contains("invalid_grant") || status == 401;
        if is_revoked {
            let _ = secrets::clear_gcal_refresh_token();
            store.clear_runtime();
            return Err(crate::lang::tr(
                "Phiên Google đã hết hạn hoặc bị thu hồi. Hãy kết nối lại.",
                "Google session expired or was revoked. Please reconnect.",
            )
            .to_string());
        }
        return Err(crate::lang::tr(
            "Không làm mới được phiên Google Calendar",
            "Could not refresh Google Calendar session",
        )
        .to_string());
    }
    if !(200..300).contains(&status) {
        return Err(crate::lang::tr(
            "Không làm mới được phiên Google Calendar",
            "Could not refresh Google Calendar session",
        )
        .to_string());
    }

    let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        crate::lang::tr("Phản hồi làm mới token không hợp lệ", "Invalid token refresh response")
            .to_string()
    })?;
    let access = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            crate::lang::tr("Google không trả về access token", "Google returned no access token")
                .to_string()
        })?
        .to_string();
    let expires_in = json
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);
    let expires_at = now + expires_in - 60;
    *store.access_token.lock().expect("gcal token poisoned") = Some((access.clone(), expires_at));
    Ok(access)
}

pub fn connect_interactive(store: &GcalStore, open_browser: impl Fn(&str) -> Result<(), String>) -> Result<(), String> {
    if store.provider == Provider::Outlook {
        return crate::outlook::connect_interactive(store, open_browser);
    }
    if store.connecting.swap(true, Ordering::SeqCst) {
        return Err(crate::lang::tr(
            "Đang chờ đăng nhập Google...",
            "Google sign-in is already in progress...",
        )
        .to_string());
    }

    let outcome: Result<(), String> = (|| {
        let client_id = secrets::get_gcal_client_id()?.ok_or_else(|| {
            crate::lang::tr("Chưa lưu Google Client ID", "Google Client ID is not saved").to_string()
        })?;
        let client_secret = secrets::get_gcal_client_secret()?.ok_or_else(|| {
            crate::lang::tr("Chưa lưu Google Client secret", "Google Client secret is not saved")
                .to_string()
        })?;

        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| {
            crate::lang::tr(
                "Không mở được cổng localhost để nhận mã Google",
                "Could not bind localhost port for Google sign-in",
            )
            .to_string()
        })?;
        let port = listener
            .local_addr()
            .map_err(|_| crate::lang::tr("Không đọc được cổng localhost", "Could not read local port").to_string())?
            .port();
        let redirect_uri = format!("http://127.0.0.1:{port}/");

        let (verifier, challenge) = generate_pkce_pair()?;
        let state = generate_state()?;
        let auth_url = build_auth_url(&client_id, &redirect_uri, &challenge, &state)?;
        open_browser(&auth_url)?;

        let code = wait_for_oauth_code(listener, &state, "Google")?;
        let (access, expires_at, refresh) =
            exchange_code_for_tokens(&client_id, &client_secret, &code, &verifier, &redirect_uri)?;
        secrets::set_gcal_refresh_token(&refresh)?;
        *store.access_token.lock().expect("gcal token poisoned") = Some((access, expires_at));
        *store.last_error.lock().expect("gcal error poisoned") = None;
        Ok(())
    })();

    store.connecting.store(false, Ordering::SeqCst);
    if let Err(ref err) = outcome {
        *store.last_error.lock().expect("gcal error poisoned") = Some(err.clone());
    }
    outcome
}

pub fn disconnect(store: &GcalStore) -> Result<(), String> {
    if store.provider == Provider::Outlook {
        return crate::outlook::disconnect(store);
    }
    if let Ok(Some(token)) = secrets::get_gcal_refresh_token() {
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("token", &token)
            .finish();
        let _ = http_agent()
            .post(GOOGLE_REVOKE_ENDPOINT)
            .header("content-type", "application/x-www-form-urlencoded")
            .send(&body);
    }
    secrets::clear_gcal_refresh_token()?;
    store.clear_runtime();
    *store.last_error.lock().expect("gcal error poisoned") = None;
    Ok(())
}

pub fn fetch_events(store: &GcalStore) -> Result<Vec<GcalEvent>, String> {
    if store.provider == Provider::Outlook {
        return crate::outlook::fetch_events(store);
    }
    let token = ensure_access_token(store)?;
    let now = Utc::now();
    let time_min = now.to_rfc3339();
    let time_max = (now + ChronoDuration::days(FETCH_DAYS_AHEAD)).to_rfc3339();

    let mut url = Url::parse(GOOGLE_EVENTS_BASE).map_err(|e| format!("URL error: {e}"))?;
    url.query_pairs_mut()
        .append_pair("timeMin", &time_min)
        .append_pair("timeMax", &time_max)
        .append_pair("singleEvents", "true")
        .append_pair("orderBy", "startTime")
        .append_pair("maxResults", "250");

    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();
    let mut resp = agent
        .get(url.as_str())
        .header("authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|_| {
            crate::lang::tr(
                "Không tải được sự kiện Google Calendar",
                "Could not fetch Google Calendar events",
            )
            .to_string()
        })?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if status == 401 {
        *store.access_token.lock().expect("gcal token poisoned") = None;
        return Err(crate::lang::tr(
            "Phiên Google đã hết hạn, vui lòng tải lại",
            "Google session expired, please refresh",
        )
        .to_string());
    }
    if !(200..300).contains(&status) {
        return Err(crate::lang::tr(
            "Google Calendar trả lỗi khi tải sự kiện",
            "Google Calendar returned an error while loading events",
        )
        .to_string());
    }

    let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        crate::lang::tr("Dữ liệu Google Calendar không hợp lệ", "Invalid Google Calendar response")
            .to_string()
    })?;
    let events = parse_events_response(&json);
    *store.events.lock().expect("gcal events poisoned") = events.clone();
    *store.fetched_at.lock().expect("gcal fetched_at poisoned") = Some(now.timestamp());
    *store.last_error.lock().expect("gcal error poisoned") = None;
    Ok(events)
}

pub fn create_event(
    store: &GcalStore,
    title: &str,
    date_key: &str,
    start_time: Option<&str>,
    duration_mins: Option<i64>,
) -> Result<Vec<GcalEvent>, String> {
    if store.provider == Provider::Outlook {
        return crate::outlook::create_event(store, title, date_key, start_time, duration_mins);
    }
    let payload = build_event_payload(title, date_key, start_time, duration_mins)?;
    let body = serde_json::to_string(&payload).map_err(|e| format!("JSON error: {e}"))?;
    let token = ensure_access_token(store)?;

    let mut resp = http_agent()
        .post(GOOGLE_EVENTS_BASE)
        .header("authorization", &format!("Bearer {token}"))
        .header("content-type", "application/json")
        .send(&body)
        .map_err(|_| {
            crate::lang::tr(
                "Không tạo được sự kiện trên Google Calendar",
                "Could not create event on Google Calendar",
            )
            .to_string()
        })?;
    let _ = resp.body_mut().read_to_string();
    fetch_events(store)
}

fn event_url(event_id: &str) -> Result<String, String> {
    let mut url = Url::parse(GOOGLE_EVENTS_BASE).map_err(|e| format!("URL error: {e}"))?;
    url.path_segments_mut()
        .map_err(|_| "URL path error".to_string())?
        .push(event_id.trim());
    Ok(url.to_string())
}

/// PATCH merges nested objects, so switching between all-day and timed must null the other field.
fn clear_other_time_kind(payload: &mut serde_json::Value) {
    for side in ["start", "end"] {
        let unused = if payload[side].get("date").is_some() {
            "dateTime"
        } else {
            "date"
        };
        payload[side][unused] = serde_json::Value::Null;
    }
}

pub fn update_event(
    store: &GcalStore,
    event_id: &str,
    title: &str,
    date_key: &str,
    start_time: Option<&str>,
    duration_mins: Option<i64>,
) -> Result<Vec<GcalEvent>, String> {
    if store.provider == Provider::Outlook {
        return crate::outlook::update_event(
            store,
            event_id,
            title,
            date_key,
            start_time,
            duration_mins,
        );
    }
    let mut payload = build_event_payload(title, date_key, start_time, duration_mins)?;
    clear_other_time_kind(&mut payload);
    let body = serde_json::to_string(&payload).map_err(|e| format!("JSON error: {e}"))?;
    let token = ensure_access_token(store)?;
    let target = event_url(event_id)?;

    let mut resp = http_agent()
        .patch(&target)
        .header("authorization", &format!("Bearer {token}"))
        .header("content-type", "application/json")
        .send(&body)
        .map_err(|_| {
            crate::lang::tr(
                "Không cập nhật được sự kiện Google Calendar",
                "Could not update Google Calendar event",
            )
            .to_string()
        })?;
    let _ = resp.body_mut().read_to_string();
    fetch_events(store)
}

pub fn delete_event(store: &GcalStore, event_id: &str) -> Result<Vec<GcalEvent>, String> {
    if store.provider == Provider::Outlook {
        return crate::outlook::delete_event(store, event_id);
    }
    let token = ensure_access_token(store)?;
    let target = event_url(event_id)?;

    let mut resp = http_agent()
        .delete(&target)
        .header("authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|_| {
            crate::lang::tr(
                "Không xóa được sự kiện Google Calendar",
                "Could not delete Google Calendar event",
            )
            .to_string()
        })?;
    let _ = resp.body_mut().read_to_string();
    fetch_events(store)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        // RFC 7636 Appendix B test vector.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_challenge_for(verifier), expected);

        let (v, c) = generate_pkce_pair().expect("random pkce");
        assert_eq!(v.len(), 43);
        assert_eq!(pkce_challenge_for(&v), c);
    }

    #[test]
    fn verifies_oauth_state_strictly() {
        assert!(verify_state("abc123", Some("abc123")).is_ok());
        assert!(verify_state("abc123", Some("abc124")).is_err());
        assert!(verify_state("abc123", Some("abc12")).is_err());
        assert!(verify_state("abc123", None).is_err());
        assert!(verify_state("", Some("")).is_err());
    }

    #[test]
    fn parses_callback_query_and_ignores_favicon() {
        assert!(parse_oauth_callback("GET /favicon.ico HTTP/1.1").is_none());
        let (code, state, err) =
            parse_oauth_callback("GET /?code=xyz&state=s123 HTTP/1.1").expect("callback parsed");
        assert_eq!(code.as_deref(), Some("xyz"));
        assert_eq!(state.as_deref(), Some("s123"));
        assert!(err.is_none());
    }

    #[test]
    fn builds_all_day_and_timed_rfc3339_payloads() {
        let all_day = build_event_payload("Trip", "2026-12-25", None, None).expect("all day");
        assert_eq!(all_day["summary"], "Trip");
        assert_eq!(all_day["start"]["date"], "2026-12-25");
        assert_eq!(all_day["end"]["date"], "2026-12-26");

        let timed = build_event_payload("Study", "2026-12-25", Some("14:30"), None).expect("timed");
        let start = timed["start"]["dateTime"].as_str().expect("start rfc3339");
        let end = timed["end"]["dateTime"].as_str().expect("end rfc3339");
        let s_dt = DateTime::parse_from_rfc3339(start).expect("valid start");
        let e_dt = DateTime::parse_from_rfc3339(end).expect("valid end");
        assert_eq!((e_dt - s_dt).num_minutes(), 60);
    }

    #[test]
    fn parses_events_list_skipping_cancelled_and_handling_all_day() {
        let fixture = serde_json::json!({
            "items": [
                {
                    "id": "ev-cancelled",
                    "status": "cancelled",
                    "summary": "Gone"
                },
                {
                    "id": "ev-all-day",
                    "summary": "Holiday",
                    "start": { "date": "2026-12-25" },
                    "end": { "date": "2026-12-26" },
                    "htmlLink": "https://calendar.google.com/event?eid=1"
                },
                {
                    "id": "ev-timed",
                    "summary": "Lab Meeting",
                    "start": { "dateTime": "2026-12-23T15:00:00Z" },
                    "end": { "dateTime": "2026-12-23T16:30:00Z" },
                    "htmlLink": "javascript:alert(1)"
                }
            ]
        });

        let events = parse_events_response(&fixture);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].id, "ev-timed");
        assert!(!events[0].all_day);
        assert_eq!(events[0].duration_mins, 90);
        assert!(events[0].url.is_none());

        assert_eq!(events[1].id, "ev-all-day");
        assert!(events[1].all_day);
        assert_eq!(events[1].date_key, "2026-12-25");
        assert_eq!(
            events[1].url.as_deref(),
            Some("https://calendar.google.com/event?eid=1")
        );
    }
}
