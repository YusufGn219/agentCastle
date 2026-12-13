use crate::hooks::HookEvent;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TabStatus {
    Idle,
    Running,
    Permission,
    YourTurn,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabState {
    pub tab: String,
    pub status: TabStatus,
    pub since: u64,
}

fn asks_permission(event: &HookEvent) -> bool {
    match event.kind.as_deref() {
        Some(kind) => kind == "permission_prompt",
        None => event.detail.as_deref().is_some_and(|m| m.to_lowercase().contains("permission")),
    }
}

pub fn next(current: TabStatus, event: &HookEvent) -> TabStatus {
    use TabStatus::*;
    match event.name.as_str() {
        "SessionStart" if event.detail.as_deref() == Some("compact") => current,
        "SessionStart" | "SessionEnd" => Idle,
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" => Running,
        "PermissionRequest" => Permission,
        "Notification" if asks_permission(event) => Permission,
        "Notification" if event.kind.as_deref() == Some("idle_prompt") && current == Running => YourTurn,
        "Stop" => YourTurn,
        "StopFailure" => Error,
        _ => current,
    }
}

#[derive(Default)]
pub struct Tracker {
    tabs: Mutex<HashMap<String, (TabStatus, u64)>>,
}

impl Tracker {
    pub fn apply(&self, event: &HookEvent) -> Option<TabState> {
        let mut tabs = self.tabs.lock().unwrap_or_else(|e| e.into_inner());
        let known = tabs.get(&event.tab).copied();
        let current = known.map_or(TabStatus::Idle, |(s, _)| s);
        let status = next(current, event);
        if known.is_some() && status == current {
            return None;
        }
        tabs.insert(event.tab.clone(), (status, event.at));
        Some(TabState { tab: event.tab.clone(), status, since: event.at })
    }

    pub fn interrupt(&self, tab: &str, at: u64) -> Option<TabState> {
        let mut tabs = self.tabs.lock().unwrap_or_else(|e| e.into_inner());
        let entry = tabs.get_mut(tab)?;
        if !matches!(entry.0, TabStatus::Running | TabStatus::Permission) {
            return None;
        }
        *entry = (TabStatus::YourTurn, at);
        Some(TabState { tab: tab.to_string(), status: TabStatus::YourTurn, since: at })
    }

    pub fn resume(&self, tab: &str, at: u64) -> Option<TabState> {
        let mut tabs = self.tabs.lock().unwrap_or_else(|e| e.into_inner());
        let entry = tabs.get_mut(tab)?;
        if entry.0 != TabStatus::Permission {
            return None;
        }
        *entry = (TabStatus::Running, at);
        Some(TabState { tab: tab.to_string(), status: TabStatus::Running, since: at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TabStatus::*;

    #[test]
    fn api_error_ends_the_turn_as_error_and_next_prompt_clears_it() {
        assert_eq!(next(Running, &ev("StopFailure", Some("rate_limit"), None)), Error);
        assert_eq!(next(Error, &ev("UserPromptSubmit", None, None)), Running);
        assert_eq!(next(Error, &ev("SubagentStart", None, None)), Error);
    }

    fn ev(name: &str, detail: Option<&str>, kind: Option<&str>) -> HookEvent {
        HookEvent {
            tab: "t".into(),
            project: None,
            name: name.into(),
            session: None,
            detail: detail.map(Into::into),
            summary: None,
            kind: kind.map(Into::into),
            chat: None,
            full: None,
            at: 0,
        }
    }

    #[test]
    fn prompt_and_tools_mean_running() {
        for name in ["UserPromptSubmit", "PreToolUse", "PostToolUse"] {
            for from in [Idle, YourTurn, Permission] {
                assert_eq!(next(from, &ev(name, None, None)), Running, "{name} from {from:?}");
            }
        }
    }

    #[test]
    fn permission_request_and_permission_notification_wait_for_approval() {
        assert_eq!(next(Running, &ev("PermissionRequest", Some("Bash"), None)), Permission);
        assert_eq!(next(Running, &ev("Notification", Some("x"), Some("permission_prompt"))), Permission);
        assert_eq!(next(Running, &ev("Notification", Some("Claude needs your permission to use Bash"), None)), Permission);
    }

    #[test]
    fn idle_notification_only_ends_a_stuck_run() {
        let idle = ev("Notification", Some("Claude is waiting for your input"), Some("idle_prompt"));
        assert_eq!(next(Running, &idle), YourTurn);
        assert_eq!(next(Permission, &idle), Permission);
        assert_eq!(next(Idle, &idle), Idle);
        assert_eq!(next(Running, &ev("Notification", Some("something else"), None)), Running);
    }

    #[test]
    fn stop_hands_the_turn_back() {
        assert_eq!(next(Running, &ev("Stop", None, None)), YourTurn);
        assert_eq!(next(Permission, &ev("Stop", None, None)), YourTurn);
    }

    #[test]
    fn session_start_resets_except_compact() {
        assert_eq!(next(YourTurn, &ev("SessionStart", Some("startup"), None)), Idle);
        assert_eq!(next(YourTurn, &ev("SessionStart", Some("clear"), None)), Idle);
        assert_eq!(next(Running, &ev("SessionStart", Some("compact"), None)), Running);
        assert_eq!(next(Running, &ev("SessionEnd", Some("other"), None)), Idle);
    }

    #[test]
    fn unrelated_events_keep_state() {
        assert_eq!(next(Permission, &ev("SubagentStop", None, None)), Permission);
        assert_eq!(next(YourTurn, &ev("Unknown", None, None)), YourTurn);
    }

    #[test]
    fn tracker_reports_only_changes_with_their_time() {
        let tracker = Tracker::default();
        let mut e = ev("SessionStart", Some("startup"), None);
        e.at = 1;
        assert_eq!(tracker.apply(&e), Some(TabState { tab: "t".into(), status: Idle, since: 1 }));
        e = ev("UserPromptSubmit", None, None);
        e.at = 2;
        assert_eq!(tracker.apply(&e).map(|s| (s.status, s.since)), Some((Running, 2)));
        e = ev("PreToolUse", Some("Bash"), None);
        e.at = 3;
        assert_eq!(tracker.apply(&e), None);
        e = ev("Stop", None, None);
        e.at = 4;
        assert_eq!(tracker.apply(&e).map(|s| (s.status, s.since)), Some((YourTurn, 4)));
    }

    #[test]
    fn interrupt_ends_a_run_or_a_pending_approval_only() {
        let tracker = Tracker::default();
        assert_eq!(tracker.interrupt("t", 1), None);
        tracker.apply(&ev("UserPromptSubmit", None, None));
        assert_eq!(tracker.interrupt("t", 5).map(|s| (s.status, s.since)), Some((YourTurn, 5)));
        assert_eq!(tracker.interrupt("t", 6), None);
        tracker.apply(&ev("PermissionRequest", None, None));
        assert_eq!(tracker.interrupt("t", 7).unwrap().status, YourTurn);
        assert_eq!(tracker.apply(&ev("UserPromptSubmit", None, None)).unwrap().status, Running);
    }

    #[test]
    fn tracker_keeps_tabs_apart() {
        let tracker = Tracker::default();
        let mut a = ev("UserPromptSubmit", None, None);
        a.tab = "a".into();
        let mut b = ev("PermissionRequest", None, None);
        b.tab = "b".into();
        assert_eq!(tracker.apply(&a).unwrap().status, Running);
        assert_eq!(tracker.apply(&b).unwrap().status, Permission);
        assert_eq!(tracker.apply(&a), None);
    }

    #[test]
    fn decision_from_the_app_moves_a_pending_approval_back_to_running() {
        let tracker = Tracker::default();
        assert_eq!(tracker.resume("t", 1), None);
        tracker.apply(&ev("UserPromptSubmit", None, None));
        assert_eq!(tracker.resume("t", 2), None);
        tracker.apply(&ev("PermissionRequest", None, None));
        assert_eq!(tracker.resume("t", 3).map(|s| (s.status, s.since)), Some((Running, 3)));
        assert_eq!(tracker.apply(&ev("Stop", None, None)).unwrap().status, YourTurn);
    }
}
