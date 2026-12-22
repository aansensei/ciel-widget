use keyring::Entry;

const SERVICE_NAME: &str = "com.annguyen.ciel";
const CANVAS_URL_USER: &str = "canvas-ics-feed-url";
const GCAL_CLIENT_ID_USER: &str = "gcal-client-id";
const GCAL_CLIENT_SECRET_USER: &str = "gcal-client-secret";
const GCAL_REFRESH_TOKEN_USER: &str = "gcal-refresh-token";

pub fn is_valid_https_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() <= 8 || !trimmed[..8].eq_ignore_ascii_case("https://") {
        return false;
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    true
}

fn entry_for(user: &str) -> Result<Entry, String> {
    Entry::new(SERVICE_NAME, user).map_err(|e| {
        format!(
            "{}: {e}",
            crate::lang::tr(
                "Không mở được Windows Credential Manager",
                "Could not open Windows Credential Manager"
            )
        )
    })
}

fn get_secret(user: &str) -> Result<Option<String>, String> {
    let entry = entry_for(user)?;
    match entry.get_password() {
        Ok(val) => {
            let trimmed = val.trim().to_string();
            Ok(if trimmed.is_empty() { None } else { Some(trimmed) })
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!(
            "{}: {e}",
            crate::lang::tr(
                "Không đọc được khóa từ Credential Manager",
                "Could not read secret from Credential Manager"
            )
        )),
    }
}

fn set_secret(user: &str, value: &str) -> Result<(), String> {
    let entry = entry_for(user)?;
    entry.set_password(value.trim()).map_err(|e| {
        format!(
            "{}: {e}",
            crate::lang::tr(
                "Không lưu được khóa vào Credential Manager",
                "Could not save secret to Credential Manager"
            )
        )
    })
}

fn clear_secret(user: &str) -> Result<(), String> {
    let entry = entry_for(user)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!(
            "{}: {e}",
            crate::lang::tr(
                "Không xóa được khóa khỏi Credential Manager",
                "Could not remove secret from Credential Manager"
            )
        )),
    }
}

pub fn has_canvas_url() -> bool {
    get_canvas_url().ok().flatten().is_some()
}

pub fn get_canvas_url() -> Result<Option<String>, String> {
    get_secret(CANVAS_URL_USER)
}

pub fn set_canvas_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_valid_https_url(trimmed) {
        return Err(crate::lang::tr(
            "Chỉ nhận link Calendar Feed bắt đầu bằng https://",
            "Calendar Feed link must start with https://",
        )
        .to_string());
    }
    set_secret(CANVAS_URL_USER, trimmed)
}

pub fn clear_canvas_url() -> Result<(), String> {
    clear_secret(CANVAS_URL_USER)
}

pub fn has_gcal_credentials() -> bool {
    get_gcal_client_id().ok().flatten().is_some()
        && get_gcal_client_secret().ok().flatten().is_some()
}

pub fn has_gcal_refresh_token() -> bool {
    get_gcal_refresh_token().ok().flatten().is_some()
}

pub fn get_gcal_client_id() -> Result<Option<String>, String> {
    get_secret(GCAL_CLIENT_ID_USER)
}

pub fn get_gcal_client_secret() -> Result<Option<String>, String> {
    get_secret(GCAL_CLIENT_SECRET_USER)
}

pub fn get_gcal_refresh_token() -> Result<Option<String>, String> {
    get_secret(GCAL_REFRESH_TOKEN_USER)
}

pub fn set_gcal_credentials(client_id: &str, client_secret: &str) -> Result<(), String> {
    let id = client_id.trim();
    let secret = client_secret.trim();
    if id.is_empty() || secret.is_empty() {
        return Err(crate::lang::tr(
            "Cần nhập đủ Client ID và Client secret",
            "Both Client ID and Client secret are required",
        )
        .to_string());
    }
    set_secret(GCAL_CLIENT_ID_USER, id)?;
    set_secret(GCAL_CLIENT_SECRET_USER, secret)
}

pub fn set_gcal_refresh_token(token: &str) -> Result<(), String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(crate::lang::tr("Token rỗng", "Empty token").to_string());
    }
    set_secret(GCAL_REFRESH_TOKEN_USER, trimmed)
}

pub fn clear_gcal_refresh_token() -> Result<(), String> {
    clear_secret(GCAL_REFRESH_TOKEN_USER)
}

pub fn clear_gcal_credentials() -> Result<(), String> {
    let _ = clear_secret(GCAL_REFRESH_TOKEN_USER);
    let _ = clear_secret(GCAL_CLIENT_ID_USER);
    clear_secret(GCAL_CLIENT_SECRET_USER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_https_feed_urls() {
        assert!(is_valid_https_url("https://example.edu/feeds/calendars/user_abc.ics"));
        assert!(is_valid_https_url("  HTTPS://example.edu/cal.ics  "));
        assert!(!is_valid_https_url("http://example.edu/cal.ics"));
        assert!(!is_valid_https_url("https://"));
        assert!(!is_valid_https_url("https://example.edu/bad url.ics"));
        assert!(!is_valid_https_url("file:///C:/cal.ics"));
    }
}
