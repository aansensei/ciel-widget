use crate::ics::DeadlineItem;
use crate::projects::ProjectView;
use crate::quota::{Quota, QuotaProvider, QuotaStatus};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextActionKind {
    Deadline,
    Project,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextAction {
    pub kind: NextActionKind,
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub reason: String,
    pub urgent: bool,
    pub due_at: Option<i64>,
    pub folder: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSuggestion {
    pub provider: String,
    pub label: String,
    pub remaining_percent: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextActionResponse {
    pub action: Option<NextAction>,
    pub total_candidates: usize,
    pub index: usize,
    pub suggested_tool: Option<ToolSuggestion>,
}

pub const SECS_HOUR: i64 = 3600;
pub const SECS_DAY: i64 = 24 * SECS_HOUR;
pub const URGENT_WINDOW_SECS: i64 = SECS_DAY;
pub const SOON_WINDOW_SECS: i64 = 3 * SECS_DAY;

/// Return ordered candidates for "Lam gi gio?":
/// 1. Uncompleted overdue or <24h deadlines (soonest first)
/// 2. Uncompleted deadlines within 3 days (soonest first)
/// 3. Active projects sorted by most recently modified first
pub fn rank_next_actions(
    deadlines: &[DeadlineItem],
    projects: &[ProjectView],
    now_secs: i64,
) -> Vec<NextAction> {
    let mut urgent_deadlines: Vec<&DeadlineItem> = deadlines
        .iter()
        .filter(|d| !d.completed && d.due_at <= now_secs + URGENT_WINDOW_SECS)
        .collect();
    urgent_deadlines.sort_by_key(|d| d.due_at);

    let mut soon_deadlines: Vec<&DeadlineItem> = deadlines
        .iter()
        .filter(|d| {
            !d.completed
                && d.due_at > now_secs + URGENT_WINDOW_SECS
                && d.due_at <= now_secs + SOON_WINDOW_SECS
        })
        .collect();
    soon_deadlines.sort_by_key(|d| d.due_at);

    let mut recent_projects: Vec<&ProjectView> = projects.iter().collect();
    recent_projects.sort_by(|a, b| {
        b.last_modified_at
            .unwrap_or(0)
            .cmp(&a.last_modified_at.unwrap_or(0))
    });

    let mut out = Vec::new();
    for d in urgent_deadlines {
        let diff = d.due_at - now_secs;
        let reason = if diff < 0 {
            crate::lang::tr("Đã quá hạn", "Overdue").to_string()
        } else {
            crate::lang::tr("Còn dưới 24 giờ", "Less than 24 hours left").to_string()
        };
        out.push(NextAction {
            kind: NextActionKind::Deadline,
            id: d.uid.clone(),
            title: d.title.clone(),
            subtitle: d.course.clone(),
            reason,
            urgent: true,
            due_at: Some(d.due_at),
            folder: None,
            url: d.url.clone(),
        });
    }

    for d in soon_deadlines {
        out.push(NextAction {
            kind: NextActionKind::Deadline,
            id: d.uid.clone(),
            title: d.title.clone(),
            subtitle: d.course.clone(),
            reason: crate::lang::tr("Hạn trong 3 ngày", "Due within 3 days").to_string(),
            urgent: false,
            due_at: Some(d.due_at),
            folder: None,
            url: d.url.clone(),
        });
    }

    for p in recent_projects {
        let subtitle = p
            .next_step
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                p.git.as_ref().and_then(|g| {
                    if g.dirty_files > 0 {
                        Some(format!(
                            "{} {}",
                            g.dirty_files,
                            crate::lang::tr("file chưa commit", "uncommitted files")
                        ))
                    } else {
                        g.last_commit.clone()
                    }
                })
            });
        out.push(NextAction {
            kind: NextActionKind::Project,
            id: p.id.clone(),
            title: p.name.clone(),
            subtitle,
            reason: crate::lang::tr("Việc đang dở sửa gần nhất", "Most recently edited work").to_string(),
            urgent: false,
            due_at: p.due_at,
            folder: p.folder.clone(),
            url: p.url.clone(),
        });
    }

    out
}

pub fn suggest_best_tool(quotas: &[Quota]) -> Option<ToolSuggestion> {
    let mut best: Option<ToolSuggestion> = None;
    for q in quotas {
        if q.status != QuotaStatus::Ok || q.windows.is_empty() {
            continue;
        }
        let min_remaining = q
            .windows
            .iter()
            .map(|w| (100.0 - w.used_percent).clamp(0.0, 100.0))
            .fold(f64::INFINITY, f64::min);
        if !min_remaining.is_finite() {
            continue;
        }
        let label = match q.provider {
            QuotaProvider::Claude => "Claude",
            QuotaProvider::Codex => "Codex",
            QuotaProvider::Antigravity => "Antigravity",
        };
        let replace = match &best {
            None => true,
            Some(prev) => min_remaining > prev.remaining_percent,
        };
        if replace {
            best = Some(ToolSuggestion {
                provider: q.provider.as_str().to_string(),
                label: label.to_string(),
                remaining_percent: min_remaining,
            });
        }
    }
    best
}

pub fn compute_next_action(
    deadlines: &[DeadlineItem],
    projects: &[ProjectView],
    quotas: &[Quota],
    now_secs: i64,
    skip_index: usize,
) -> NextActionResponse {
    let ranked = rank_next_actions(deadlines, projects, now_secs);
    let total = ranked.len();
    let (action, index) = if total == 0 {
        (None, 0)
    } else {
        let idx = skip_index % total;
        (Some(ranked[idx].clone()), idx)
    };
    NextActionResponse {
        action,
        total_candidates: total,
        index,
        suggested_tool: suggest_best_tool(quotas),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ics::DeadlineKind;
    use crate::quota::QuotaWindow;

    fn dl(uid: &str, due_at: i64, completed: bool) -> DeadlineItem {
        DeadlineItem {
            uid: uid.to_string(),
            base_uid: uid.to_string(),
            title: uid.to_string(),
            course: None,
            kind: DeadlineKind::Assignment,
            due_at,
            all_day: false,
            date_key: "2026-12-22".to_string(),
            url: None,
            completed,
        }
    }

    fn proj(id: &str, last_modified_at: i64) -> ProjectView {
        ProjectView {
            id: id.to_string(),
            name: id.to_string(),
            folder: None,
            url: None,
            next_step: None,
            due_at: None,
            last_modified_at: Some(last_modified_at),
            git: None,
            agent: None,
        }
    }

    #[test]
    fn prioritizes_overdue_then_under_24h_then_3d_then_recent_project() {
        let now = 1_000_000;
        let deadlines = vec![
            dl("done-overdue", now - 5000, true),
            dl("far-future", now + 10 * SECS_DAY, false),
            dl("in-2-days", now + 2 * SECS_DAY, false),
            dl("in-5-hours", now + 5 * SECS_HOUR, false),
            dl("overdue", now - 600, false),
        ];
        let projects = vec![proj("older-proj", now - 10_000), proj("newer-proj", now - 100)];

        let ranked = rank_next_actions(&deadlines, &projects, now);
        let ids: Vec<&str> = ranked.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["overdue", "in-5-hours", "in-2-days", "newer-proj", "older-proj"]
        );
        assert!(ranked[0].urgent);
        assert!(ranked[1].urgent);
        assert!(!ranked[2].urgent);
        assert_eq!(ranked[0].reason, "Đã quá hạn");
        assert_eq!(ranked[1].reason, "Còn dưới 24 giờ");
        assert_eq!(ranked[2].reason, "Hạn trong 3 ngày");
    }

    #[test]
    fn skip_index_cycles_cleanly() {
        let now = 1_000_000;
        let deadlines = vec![dl("a", now + 100, false), dl("b", now + 200, false)];
        let r0 = compute_next_action(&deadlines, &[], &[], now, 0);
        let r1 = compute_next_action(&deadlines, &[], &[], now, 1);
        let r2 = compute_next_action(&deadlines, &[], &[], now, 2);
        assert_eq!(r0.action.unwrap().id, "a");
        assert_eq!(r1.action.unwrap().id, "b");
        assert_eq!(r2.action.unwrap().id, "a");
        assert_eq!(r2.index, 0);
        assert!(compute_next_action(&[], &[], &[], now, 0).action.is_none());
    }

    #[test]
    fn tool_suggestion_ignores_stale_and_empty() {
        let quotas = vec![
            Quota {
                provider: QuotaProvider::Claude,
                windows: vec![QuotaWindow {
                    label: "5 giờ".to_string(),
                    duration_mins: Some(300),
                    used_percent: 5.0,
                    resets_at: None,
                }],
                fetched_at: 100,
                status: QuotaStatus::Stale,
            },
            Quota {
                provider: QuotaProvider::Codex,
                windows: vec![QuotaWindow {
                    label: "5 giờ".to_string(),
                    duration_mins: Some(300),
                    used_percent: 60.0,
                    resets_at: None,
                }],
                fetched_at: 100,
                status: QuotaStatus::Ok,
            },
            Quota {
                provider: QuotaProvider::Antigravity,
                windows: vec![
                    QuotaWindow {
                        label: "5 giờ".to_string(),
                        duration_mins: Some(300),
                        used_percent: 15.0,
                        resets_at: None,
                    },
                    QuotaWindow {
                        label: "7 ngày".to_string(),
                        duration_mins: Some(10080),
                        used_percent: 30.0,
                        resets_at: None,
                    },
                ],
                fetched_at: 100,
                status: QuotaStatus::Ok,
            },
        ];

        let suggestion = suggest_best_tool(&quotas).expect("should suggest antigravity");
        assert_eq!(suggestion.provider, "antigravity");
        assert!((suggestion.remaining_percent - 70.0).abs() < 0.01);
        assert!(suggest_best_tool(&[]).is_none());
    }
}
