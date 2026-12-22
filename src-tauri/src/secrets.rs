use keyring::Entry;

const SERVICE_NAME: &str = "com.annguyen.ciel";
const CANVAS_URL_USER: &str = "canvas-ics-feed-url";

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

fn canvas_entry() -> Result<Entry, String> {
    Entry::new(SERVICE_NAME, CANVAS_URL_USER)
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không mở được Windows Credential Manager", "Could not open Windows Credential Manager")))
}

pub fn has_canvas_url() -> bool {
    get_canvas_url().ok().flatten().is_some()
}

pub fn get_canvas_url() -> Result<Option<String>, String> {
    let entry = canvas_entry()?;
    match entry.get_password() {
        Ok(val) => {
            let trimmed = val.trim().to_string();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed))
            }
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("{}: {e}", crate::lang::tr("Không đọc được link từ Credential Manager", "Could not read the link from Credential Manager"))),
    }
}

pub fn set_canvas_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_valid_https_url(trimmed) {
        return Err(crate::lang::tr("Chỉ nhận link Calendar Feed bắt đầu bằng https://", "Only Calendar Feed links starting with https:// are accepted").to_string());
    }
    let entry = canvas_entry()?;
    entry
        .set_password(trimmed)
        .map_err(|e| format!("{}: {e}", crate::lang::tr("Không lưu được link vào Credential Manager", "Could not save the link to Credential Manager")))
}

pub fn clear_canvas_url() -> Result<(), String> {
    let entry = canvas_entry()?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("{}: {e}", crate::lang::tr("Không xóa được link khỏi Credential Manager", "Could not remove the link from Credential Manager"))),
    }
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
