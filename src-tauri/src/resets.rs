//! Tracks when each quota window is due to reset, so one notice goes out per reset.

use crate::quota::{Quota, QuotaProvider, QuotaStatus};
use serde::{Deserialize, Serialize};

/// Reset times closer together than this belong to the same window.
const SAME_WINDOW_SECS: i64 = 600;
/// A reset that passed longer ago than this while Ciel was closed is not announced.
const TOO_LATE_SECS: i64 = 6 * 3600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingReset {
    pub provider: QuotaProvider,
    pub label: String,
    pub duration_mins: Option<i64>,
    pub resets_at: i64,
    pub announced: bool,
}

/// Updates the tracked windows from the latest readings and returns the ones that just reset.
pub fn step(tracked: &mut Vec<PendingReset>, quotas: &[Quota], now: i64) -> Vec<PendingReset> {
    let mut due = Vec::new();
    for entry in tracked.iter_mut() {
        if !entry.announced && entry.resets_at <= now {
            entry.announced = true;
            if now - entry.resets_at <= TOO_LATE_SECS {
                due.push(entry.clone());
            }
        }
    }

    for quota in quotas {
        for window in &quota.windows {
            let used = window.used_percent >= 1.0;
            let next = window.resets_at.filter(|&at| at > now);
            let known = tracked
                .iter_mut()
                .find(|e| e.provider == quota.provider && e.label == window.label);
            match known {
                Some(entry) => {
                    let moved = next.map_or(true, |at| at > entry.resets_at + SAME_WINDOW_SECS);
                    // The provider can empty a window before its announced time.
                    let early = !used
                        && moved
                        && quota.status == QuotaStatus::Ok
                        && !entry.announced
                        && entry.resets_at > now + SAME_WINDOW_SECS;
                    if early {
                        entry.announced = true;
                        due.push(entry.clone());
                    } else if let Some(at) = next {
                        if used && (moved || !entry.announced) {
                            entry.resets_at = at;
                            entry.announced = false;
                        }
                    }
                }
                None => {
                    if let (true, Some(at)) = (used, next) {
                        tracked.push(PendingReset {
                            provider: quota.provider.clone(),
                            label: window.label.clone(),
                            duration_mins: window.duration_mins,
                            resets_at: at,
                            announced: false,
                        });
                    }
                }
            }
        }
    }
    due
}

/// Title and body of the Windows notification for one reset window.
pub fn notice(reset: &PendingReset) -> (String, String) {
    use crate::lang::tr;
    let tool = match reset.provider {
        QuotaProvider::Claude => "Claude",
        QuotaProvider::Codex => "Codex (ChatGPT)",
        QuotaProvider::Antigravity => "Antigravity",
    };
    let window = match reset.duration_mins {
        Some(300) => tr("Quota 5 giờ đã reset", "Your 5 hour quota has reset").to_string(),
        Some(10080) => tr("Quota tuần đã reset", "Your weekly quota has reset").to_string(),
        _ => format!("{}: {}", tr("Quota đã reset", "Quota has reset"), reset.label),
    };
    // Antigravity labels carry the model group in front of the window length.
    let title = match reset.label.split_once(" (") {
        Some((group, _)) => format!("{tool}, {group}"),
        None => tool.to_string(),
    };
    (title, window)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::QuotaWindow;

    const HOUR: i64 = 3600;

    fn reading(used: f64, resets_at: Option<i64>) -> Vec<Quota> {
        vec![Quota {
            provider: QuotaProvider::Claude,
            windows: vec![QuotaWindow {
                label: "5 giờ".into(),
                duration_mins: Some(300),
                used_percent: used,
                resets_at,
            }],
            fetched_at: 0,
            status: QuotaStatus::Ok,
        }]
    }

    #[test]
    fn announces_a_reset_once() {
        let mut tracked = Vec::new();
        assert!(step(&mut tracked, &reading(40.0, Some(HOUR)), 0).is_empty());
        assert!(step(&mut tracked, &reading(40.0, Some(HOUR)), HOUR - 1).is_empty());
        assert_eq!(step(&mut tracked, &reading(40.0, Some(HOUR)), HOUR).len(), 1);
        assert!(step(&mut tracked, &reading(40.0, Some(HOUR)), HOUR + 30).is_empty());
    }

    #[test]
    fn arms_again_for_the_next_window() {
        let mut tracked = Vec::new();
        step(&mut tracked, &reading(40.0, Some(HOUR)), 0);
        step(&mut tracked, &[], HOUR);
        step(&mut tracked, &reading(5.0, Some(6 * HOUR)), 2 * HOUR);
        assert_eq!(step(&mut tracked, &[], 6 * HOUR).len(), 1);
    }

    #[test]
    fn ignores_windows_that_were_never_used() {
        let mut tracked = Vec::new();
        step(&mut tracked, &reading(0.0, Some(HOUR)), 0);
        assert!(step(&mut tracked, &[], HOUR).is_empty());
    }

    #[test]
    fn announces_an_early_reset() {
        let mut tracked = Vec::new();
        step(&mut tracked, &reading(80.0, Some(4 * HOUR)), 0);
        assert_eq!(step(&mut tracked, &reading(0.0, None), HOUR).len(), 1);
        assert!(step(&mut tracked, &reading(0.0, None), 4 * HOUR).is_empty());
    }

    #[test]
    fn stays_quiet_about_a_reset_long_past() {
        let mut tracked = Vec::new();
        step(&mut tracked, &reading(40.0, Some(HOUR)), 0);
        assert!(step(&mut tracked, &[], HOUR + TOO_LATE_SECS + 1).is_empty());
    }
}
