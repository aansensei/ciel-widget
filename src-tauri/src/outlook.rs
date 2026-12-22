//! Outlook Calendar through Microsoft Graph, signed in as a public desktop client with PKCE.

use crate::gcal::{
    build_event_payload, generate_pkce_pair, generate_state, http_agent, local_end_of_day,
    wait_for_oauth_code, GcalEvent, GcalStore,
};
use crate::secrets;
use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use std::net::TcpListener;
use std::sync::atomic::Ordering;
use std::time::Duration;
use url::{form_urlencoded, Url};

const AUTH_ENDPOINT: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN_ENDPOINT: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const CALENDAR_VIEW: &str = "https://graph.microsoft.com/v1.0/me/calendarView";
const EVENTS_BASE: &str = "https://graph.microsoft.com/v1.0/me/events";
const SCOPE: &str = "offline_access https://graph.microsoft.com/Calendars.ReadWrite";
const FETCH_DAYS_AHEAD: i64 = 60;
const GRAPH_TIME: &str = "%Y-%m-%dT%H:%M:%S";

fn tr(vi: &'static str, en: &'static str) -> String {
    crate::lang::tr(vi, en).to_string()
}

pub fn build_auth_url(
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> Result<String, String> {
    let mut url = Url::parse(AUTH_ENDPOINT).map_err(|e| format!("URL auth error: {e}"))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("response_mode", "query")
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("prompt", "select_account");
    Ok(url.to_string())
}

/// Status plus JSON body of a token request. The body carries secrets, so it is never logged.
fn token_request(body: &str) -> Result<(u16, serde_json::Value), String> {
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();
    let mut resp = agent
        .post(TOKEN_ENDPOINT)
        .header("content-type", "application/x-www-form-urlencoded")
        .send(body)
        .map_err(|_| tr("Không kết nối được máy chủ Microsoft", "Could not reach Microsoft"))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    Ok((status, serde_json::from_str(&text).unwrap_or_default()))
}

fn keep_access_token(store: &GcalStore, json: &serde_json::Value) -> Result<String, String> {
    let access = json["access_token"]
        .as_str()
        .ok_or_else(|| {
            tr(
                "Microsoft không trả về access token",
                "Microsoft returned no access token",
            )
        })?
        .to_string();
    let expires_at = Utc::now().timestamp() + json["expires_in"].as_i64().unwrap_or(3600) - 60;
    *store.access_token.lock().expect("outlook token poisoned") =
        Some((access.clone(), expires_at));
    Ok(access)
}

fn client_id() -> Result<String, String> {
    secrets::get_outlook_client_id()?.ok_or_else(|| {
        tr(
            "Chưa lưu Microsoft Client ID",
            "Microsoft Client ID is not saved",
        )
    })
}

fn ensure_access_token(store: &GcalStore) -> Result<String, String> {
    let cached = store.access_token.lock().expect("outlook token poisoned").clone();
    if let Some((token, expires_at)) = cached {
        if expires_at > Utc::now().timestamp() {
            return Ok(token);
        }
    }

    let client_id = client_id()?;
    let refresh = secrets::get_outlook_refresh_token()?.ok_or_else(|| {
        tr(
            "Chưa kết nối Outlook Calendar",
            "Outlook Calendar is not connected",
        )
    })?;
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &client_id)
        .append_pair("refresh_token", &refresh)
        .append_pair("grant_type", "refresh_token")
        .append_pair("scope", SCOPE)
        .finish();
    let (status, json) = token_request(&body)?;

    if json["error"] == "invalid_grant" {
        let _ = secrets::clear_outlook_refresh_token();
        store.clear_runtime();
        return Err(tr(
            "Phiên Microsoft đã hết hạn hoặc bị thu hồi. Hãy kết nối lại.",
            "Microsoft session expired or was revoked. Please reconnect.",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(tr(
            "Không làm mới được phiên Outlook Calendar",
            "Could not refresh the Outlook Calendar session",
        ));
    }
    // Microsoft rotates refresh tokens, so the newest one replaces the stored one.
    if let Some(next) = json["refresh_token"].as_str() {
        secrets::set_outlook_refresh_token(next)?;
    }
    keep_access_token(store, &json)
}

pub fn connect_interactive(
    store: &GcalStore,
    open_browser: impl Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    if store.connecting.swap(true, Ordering::SeqCst) {
        return Err(tr(
            "Đang chờ đăng nhập Microsoft...",
            "Microsoft sign-in is already in progress...",
        ));
    }

    let outcome: Result<(), String> = (|| {
        let client_id = client_id()?;
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| {
            tr(
                "Không mở được cổng localhost để nhận mã Microsoft",
                "Could not bind a localhost port for Microsoft sign-in",
            )
        })?;
        let port = listener
            .local_addr()
            .map_err(|_| tr("Không đọc được cổng localhost", "Could not read local port"))?
            .port();
        // Entra ignores the port only for the registered "http://localhost" redirect.
        let redirect_uri = format!("http://localhost:{port}");

        let (verifier, challenge) = generate_pkce_pair()?;
        let state = generate_state()?;
        open_browser(&build_auth_url(&client_id, &redirect_uri, &challenge, &state)?)?;
        let code = wait_for_oauth_code(listener, &state, "Microsoft")?;

        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", &client_id)
            .append_pair("code", &code)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("code_verifier", &verifier)
            .append_pair("grant_type", "authorization_code")
            .append_pair("scope", SCOPE)
            .finish();
        let (status, json) = token_request(&body)?;
        let refresh = json["refresh_token"].as_str();
        let (true, Some(refresh)) = ((200..300).contains(&status), refresh) else {
            return Err(tr(
                "Microsoft không cấp quyền. Kiểm tra Client ID và thử lại.",
                "Microsoft did not grant access. Check the Client ID and try again.",
            ));
        };
        secrets::set_outlook_refresh_token(refresh)?;
        keep_access_token(store, &json)?;
        *store.last_error.lock().expect("outlook error poisoned") = None;
        Ok(())
    })();

    store.connecting.store(false, Ordering::SeqCst);
    if let Err(ref err) = outcome {
        *store.last_error.lock().expect("outlook error poisoned") = Some(err.clone());
    }
    outcome
}

/// Microsoft has no revoke endpoint for public clients, so disconnecting forgets the token.
pub fn disconnect(store: &GcalStore) -> Result<(), String> {
    secrets::clear_outlook_refresh_token()?;
    store.clear_runtime();
    *store.last_error.lock().expect("outlook error poisoned") = None;
    Ok(())
}

fn parse_graph_time(value: &serde_json::Value) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value.as_str()?, "%Y-%m-%dT%H:%M:%S%.f").ok()
}

/// Events of a calendarView answer requested in UTC.
pub fn parse_events_response(value: &serde_json::Value) -> Vec<GcalEvent> {
    let mut out: Vec<GcalEvent> = value["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            if item["isCancelled"].as_bool() == Some(true) {
                return None;
            }
            let id = item["id"].as_str().filter(|s| !s.is_empty())?.to_string();
            let title = item["subject"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| crate::lang::tr("(Không có tên)", "(Untitled)"))
                .to_string();
            let url = item["webLink"]
                .as_str()
                .filter(|u| secrets::is_valid_https_url(u))
                .map(str::to_string);
            let start = parse_graph_time(&item["start"]["dateTime"])?;
            let end = parse_graph_time(&item["end"]["dateTime"]);

            if item["isAllDay"].as_bool() == Some(true) {
                let date: NaiveDate = start.date();
                let days = end.map_or(1, |e| (e.date() - date).num_days().max(1));
                return Some(GcalEvent {
                    id,
                    title,
                    due_at: local_end_of_day(date),
                    all_day: true,
                    date_key: date.format("%Y-%m-%d").to_string(),
                    start_time: None,
                    duration_mins: days * 1440,
                    url,
                });
            }

            let start_utc: DateTime<Utc> = Utc.from_utc_datetime(&start);
            let local = start_utc.with_timezone(&Local);
            Some(GcalEvent {
                id,
                title,
                due_at: start_utc.timestamp(),
                all_day: false,
                date_key: local.format("%Y-%m-%d").to_string(),
                start_time: Some(local.format("%H:%M").to_string()),
                duration_mins: end.map_or(60, |e| (e - start).num_minutes().max(5)),
                url,
            })
        })
        .collect();
    out.sort_by_key(|ev| (ev.due_at, ev.id.clone()));
    out
}

/// Turns a validated Google style payload into the shape Graph expects.
pub fn to_graph_payload(payload: &serde_json::Value) -> Result<serde_json::Value, String> {
    let bad = || tr("Ngày giờ không hợp lệ", "Invalid date or time");
    let all_day = payload["start"]["date"].is_string();
    let side = |key: &str| -> Result<serde_json::Value, String> {
        let at = if all_day {
            format!("{}T00:00:00", payload[key]["date"].as_str().ok_or_else(bad)?)
        } else {
            let raw = payload[key]["dateTime"].as_str().ok_or_else(bad)?;
            DateTime::parse_from_rfc3339(raw)
                .map_err(|_| bad())?
                .with_timezone(&Utc)
                .format(GRAPH_TIME)
                .to_string()
        };
        Ok(serde_json::json!({ "dateTime": at, "timeZone": "UTC" }))
    };
    Ok(serde_json::json!({
        "subject": payload["summary"],
        "isAllDay": all_day,
        "start": side("start")?,
        "end": side("end")?,
    }))
}

pub fn fetch_events(store: &GcalStore) -> Result<Vec<GcalEvent>, String> {
    let token = ensure_access_token(store)?;
    let now = Utc::now();
    let mut url = Url::parse(CALENDAR_VIEW).map_err(|e| format!("URL error: {e}"))?;
    url.query_pairs_mut()
        .append_pair("startDateTime", &now.format(GRAPH_TIME).to_string())
        .append_pair(
            "endDateTime",
            &(now + ChronoDuration::days(FETCH_DAYS_AHEAD))
                .format(GRAPH_TIME)
                .to_string(),
        )
        .append_pair("$orderby", "start/dateTime")
        .append_pair("$top", "250")
        .append_pair("$select", "id,subject,start,end,isAllDay,isCancelled,webLink");

    let failed = || {
        tr(
            "Không tải được sự kiện Outlook Calendar",
            "Could not fetch Outlook Calendar events",
        )
    };
    let mut resp = http_agent()
        .get(url.as_str())
        .header("authorization", &format!("Bearer {token}"))
        .header("prefer", "outlook.timezone=\"UTC\"")
        .call()
        .map_err(|_| failed())?;
    let text = resp.body_mut().read_to_string().map_err(|_| failed())?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| failed())?;

    let events = parse_events_response(&json);
    *store.events.lock().expect("outlook events poisoned") = events.clone();
    *store.fetched_at.lock().expect("outlook fetched_at poisoned") = Some(now.timestamp());
    *store.last_error.lock().expect("outlook error poisoned") = None;
    Ok(events)
}

fn event_url(event_id: &str) -> Result<String, String> {
    let mut url = Url::parse(EVENTS_BASE).map_err(|e| format!("URL error: {e}"))?;
    url.path_segments_mut()
        .map_err(|_| "URL path error".to_string())?
        .push(event_id.trim());
    Ok(url.to_string())
}

fn graph_body(
    title: &str,
    date_key: &str,
    start_time: Option<&str>,
    duration_mins: Option<i64>,
) -> Result<String, String> {
    let payload = build_event_payload(title, date_key, start_time, duration_mins)?;
    serde_json::to_string(&to_graph_payload(&payload)?).map_err(|e| format!("JSON error: {e}"))
}

pub fn create_event(
    store: &GcalStore,
    title: &str,
    date_key: &str,
    start_time: Option<&str>,
    duration_mins: Option<i64>,
) -> Result<Vec<GcalEvent>, String> {
    let body = graph_body(title, date_key, start_time, duration_mins)?;
    let token = ensure_access_token(store)?;
    http_agent()
        .post(EVENTS_BASE)
        .header("authorization", &format!("Bearer {token}"))
        .header("content-type", "application/json")
        .send(&body)
        .map_err(|_| {
            tr(
                "Không tạo được sự kiện trên Outlook",
                "Could not create the event on Outlook",
            )
        })?;
    fetch_events(store)
}

pub fn update_event(
    store: &GcalStore,
    event_id: &str,
    title: &str,
    date_key: &str,
    start_time: Option<&str>,
    duration_mins: Option<i64>,
) -> Result<Vec<GcalEvent>, String> {
    let body = graph_body(title, date_key, start_time, duration_mins)?;
    let token = ensure_access_token(store)?;
    http_agent()
        .patch(&event_url(event_id)?)
        .header("authorization", &format!("Bearer {token}"))
        .header("content-type", "application/json")
        .send(&body)
        .map_err(|_| {
            tr(
                "Không cập nhật được sự kiện Outlook",
                "Could not update the Outlook event",
            )
        })?;
    fetch_events(store)
}

pub fn delete_event(store: &GcalStore, event_id: &str) -> Result<Vec<GcalEvent>, String> {
    let token = ensure_access_token(store)?;
    http_agent()
        .delete(&event_url(event_id)?)
        .header("authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|_| {
            tr(
                "Không xóa được sự kiện Outlook",
                "Could not delete the Outlook event",
            )
        })?;
    fetch_events(store)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_calendar_view_with_timed_all_day_and_cancelled() {
        let fixture = serde_json::json!({ "value": [
            { "id": "gone", "isCancelled": true, "subject": "x",
              "start": { "dateTime": "2026-12-23T10:00:00.0000000" } },
            { "id": "trip", "subject": "Trip", "isAllDay": true,
              "start": { "dateTime": "2026-12-25T00:00:00.0000000" },
              "end": { "dateTime": "2026-12-28T00:00:00.0000000" } },
            { "id": "lab", "subject": "Lab", "webLink": "http://insecure.example",
              "start": { "dateTime": "2026-12-23T15:00:00.0000000" },
              "end": { "dateTime": "2026-12-23T16:30:00.0000000" } },
        ]});
        let events = parse_events_response(&fixture);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].id, "lab");
        assert_eq!(events[0].duration_mins, 90);
        assert!(events[0].url.is_none());
        assert!(events[1].all_day);
        assert_eq!(events[1].date_key, "2026-12-25");
        assert_eq!(events[1].duration_mins, 3 * 1440);
    }

    #[test]
    fn graph_payload_keeps_all_day_span_and_sends_utc() {
        let all_day = build_event_payload("Trip", "2026-12-25", None, Some(2 * 1440)).unwrap();
        let graph = to_graph_payload(&all_day).unwrap();
        assert_eq!(graph["isAllDay"], true);
        assert_eq!(graph["end"]["dateTime"], "2026-12-27T00:00:00");

        let timed = serde_json::json!({ "summary": "Study",
            "start": { "dateTime": "2026-12-25T14:30:00-05:00" },
            "end": { "dateTime": "2026-12-25T15:30:00-05:00" } });
        let graph = to_graph_payload(&timed).unwrap();
        assert_eq!(graph["subject"], "Study");
        assert_eq!(graph["start"]["dateTime"], "2026-12-25T19:30:00");
        assert_eq!(graph["start"]["timeZone"], "UTC");
    }
}
