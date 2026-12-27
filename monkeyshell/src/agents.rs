use std::cmp::Reverse;
use std::time::{Duration, Instant};

use monkeyshell_vt::{AgentKind, AgentStatus, Rgb};

use crate::layout::PaneId;

pub(crate) const AGENTS_REFRESH: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PaneSnapshot {
    pub(crate) tab_index: usize,
    pub(crate) tab_name: String,
    pub(crate) pane: PaneId,
    pub(crate) title: String,
    pub(crate) status: AgentStatus,
    pub(crate) status_heuristic: bool,
    pub(crate) cwd: Option<String>,
    pub(crate) agent_label: Option<String>,
    pub(crate) agent_color: Option<Rgb>,
    pub(crate) since_secs: Option<u64>,
    pub(crate) kind: Option<AgentKind>,
    pub(crate) agent_id: Option<String>,
    pub(crate) remote: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentRow {
    pub(crate) tab_index: usize,
    pub(crate) tab_name: String,
    pub(crate) pane: PaneId,
    pub(crate) title: String,
    pub(crate) status: AgentStatus,
    pub(crate) status_heuristic: bool,
    pub(crate) folder: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) agent_label: Option<String>,
    pub(crate) agent_color: Option<Rgb>,
    pub(crate) since_secs: Option<u64>,
    pub(crate) kind: Option<AgentKind>,
    pub(crate) agent_id: Option<String>,
    pub(crate) remote: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct StatusCounts {
    pub(crate) blocked: usize,
    pub(crate) error: usize,
    pub(crate) working: usize,
    pub(crate) done: usize,
    pub(crate) idle: usize,
}

pub(crate) fn status_label(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Blocked => monkeyshell_ui::tr("agents.status.blocked"),
        AgentStatus::Error => monkeyshell_ui::tr("agents.status.error"),
        AgentStatus::Working => monkeyshell_ui::tr("agents.status.working"),
        AgentStatus::Done => monkeyshell_ui::tr("agents.status.done"),
        AgentStatus::Idle => monkeyshell_ui::tr("agents.status.idle"),
    }
}

pub(crate) fn status_label_for(status: AgentStatus, heuristic: bool) -> &'static str {
    if heuristic && status == AgentStatus::Done {
        monkeyshell_ui::tr("agents.status.done_or_waiting")
    } else {
        status_label(status)
    }
}

pub(crate) fn abbreviate_home(path: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(|home| home.trim_end_matches('/')).filter(|home| !home.is_empty()) else {
        return path.to_string();
    };
    if path == home {
        return "~".to_string();
    }
    match path.strip_prefix(home) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

pub(crate) fn build_agent_rows(
    snapshots: &[PaneSnapshot],
    home: Option<&str>,
    mut branch_of: impl FnMut(&str) -> Option<String>,
) -> Vec<AgentRow> {
    let mut rows: Vec<AgentRow> = snapshots
        .iter()
        .map(|snapshot| {
            let cwd = snapshot.cwd.as_deref().filter(|cwd| !cwd.is_empty());
            AgentRow {
                tab_index: snapshot.tab_index,
                tab_name: snapshot.tab_name.clone(),
                pane: snapshot.pane,
                title: snapshot.title.clone(),
                status: snapshot.status,
                status_heuristic: snapshot.status_heuristic,
                folder: cwd.map(|cwd| abbreviate_home(cwd, home)),
                branch: cwd.and_then(&mut branch_of),
                agent_label: snapshot.agent_label.clone(),
                agent_color: snapshot.agent_color,
                since_secs: snapshot.since_secs,
                kind: snapshot.kind,
                agent_id: snapshot.agent_id.clone(),
                remote: snapshot.remote.clone(),
            }
        })
        .collect();
    rows.sort_by_key(|row| (Reverse(status_priority(row.status)), row.tab_index));
    rows
}

pub(crate) fn count_by_status(rows: &[AgentRow]) -> StatusCounts {
    let mut counts = StatusCounts::default();
    for row in rows {
        match row.status {
            AgentStatus::Blocked => counts.blocked += 1,
            AgentStatus::Error => counts.error += 1,
            AgentStatus::Working => counts.working += 1,
            AgentStatus::Done => counts.done += 1,
            AgentStatus::Idle => counts.idle += 1,
        }
    }
    counts
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentGroup {
    Attention,
    Working,
    Done,
    Idle,
}

pub(crate) fn group_of(status: AgentStatus) -> AgentGroup {
    match status {
        AgentStatus::Blocked | AgentStatus::Error => AgentGroup::Attention,
        AgentStatus::Working => AgentGroup::Working,
        AgentStatus::Done => AgentGroup::Done,
        AgentStatus::Idle => AgentGroup::Idle,
    }
}

pub(crate) fn has_activity(rows: &[AgentRow]) -> bool {
    rows.iter().any(|row| row.agent_label.is_some() || row.remote.is_some() || row.status != AgentStatus::Idle)
}

pub(crate) fn selected_index(rows: &[AgentRow], selected: Option<PaneId>) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    Some(selected.and_then(|pane| rows.iter().position(|row| row.pane == pane)).unwrap_or(0))
}

pub(crate) fn step_selection(rows: &[AgentRow], selected: Option<PaneId>, step: isize) -> Option<PaneId> {
    let current = selected_index(rows, selected)?;
    let next = (current as isize).saturating_add(step).clamp(0, rows.len() as isize - 1) as usize;
    Some(rows[next].pane)
}

pub(crate) fn refresh_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| now.saturating_duration_since(last) >= AGENTS_REFRESH)
}

pub(crate) fn status_priority(status: AgentStatus) -> u8 {
    match status {
        AgentStatus::Blocked => 4,
        AgentStatus::Error => 3,
        AgentStatus::Working => 2,
        AgentStatus::Done => 1,
        AgentStatus::Idle => 0,
    }
}

pub(crate) fn aggregate_status(statuses: impl IntoIterator<Item = AgentStatus>) -> Option<AgentStatus> {
    statuses
        .into_iter()
        .filter(|status| *status != AgentStatus::Idle)
        .max_by_key(|status| status_priority(*status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_tab_or_only_idle_panes_have_no_status() {
        assert_eq!(aggregate_status([]), None);
        assert_eq!(aggregate_status([AgentStatus::Idle, AgentStatus::Idle]), None);
    }

    #[test]
    fn a_single_pane_reports_its_own_status() {
        for status in [AgentStatus::Working, AgentStatus::Done, AgentStatus::Blocked, AgentStatus::Error] {
            assert_eq!(aggregate_status([status]), Some(status));
        }
    }

    #[test]
    fn priorities_are_blocked_then_error_then_working_then_done() {
        use AgentStatus::*;
        assert_eq!(aggregate_status([Done, Working, Error, Blocked, Idle]), Some(Blocked));
        assert_eq!(aggregate_status([Done, Working, Error, Idle]), Some(Error));
        assert_eq!(aggregate_status([Done, Working, Idle]), Some(Working));
        assert_eq!(aggregate_status([Idle, Done]), Some(Done));
    }

    #[test]
    fn priority_values_are_strictly_ordered() {
        use AgentStatus::*;
        let order = [Blocked, Error, Working, Done, Idle];
        for pair in order.windows(2) {
            assert!(status_priority(pair[0]) > status_priority(pair[1]));
        }
    }

    fn snap(tab_index: usize, pane: u64, status: AgentStatus, cwd: Option<&str>) -> PaneSnapshot {
        PaneSnapshot {
            tab_index,
            tab_name: format!("tab{tab_index}"),
            pane: PaneId::new(pane),
            title: format!("pane{pane}"),
            status,
            status_heuristic: false,
            cwd: cwd.map(str::to_string),
            agent_label: None,
            agent_color: None,
            since_secs: None,
            kind: None,
            agent_id: None,
            remote: None,
        }
    }

    fn rows(snapshots: &[PaneSnapshot]) -> Vec<AgentRow> {
        build_agent_rows(snapshots, Some("/home/me"), |_| None)
    }

    #[test]
    fn rows_are_ordered_blocked_error_working_done_idle_then_by_tab() {
        use AgentStatus::*;
        let built = rows(&[
            snap(0, 1, Idle, None),
            snap(0, 2, Done, None),
            snap(1, 3, Working, None),
            snap(0, 4, Working, None),
            snap(2, 5, Error, None),
            snap(1, 6, Blocked, None),
            snap(0, 7, Blocked, None),
        ]);
        let order: Vec<u64> = built.iter().map(|row| row.pane.raw()).collect();
        assert_eq!(order, vec![7, 6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn panes_of_the_same_tab_and_status_keep_their_original_order() {
        let built = rows(&[
            snap(0, 9, AgentStatus::Working, None),
            snap(0, 3, AgentStatus::Working, None),
            snap(0, 5, AgentStatus::Working, None),
        ]);
        assert_eq!(built.iter().map(|row| row.pane.raw()).collect::<Vec<_>>(), vec![9, 3, 5]);
    }

    #[test]
    fn no_panes_give_no_rows_and_no_selection() {
        let built = rows(&[]);
        assert!(built.is_empty());
        assert_eq!(selected_index(&built, None), None);
        assert_eq!(step_selection(&built, None, 1), None);
        assert_eq!(count_by_status(&built), StatusCounts::default());
    }

    #[test]
    fn counts_add_up_per_status() {
        use AgentStatus::*;
        let built = rows(&[snap(0, 1, Idle, None), snap(0, 2, Idle, None), snap(0, 3, Blocked, None), snap(1, 4, Done, None)]);
        assert_eq!(
            count_by_status(&built),
            StatusCounts { blocked: 1, error: 0, working: 0, done: 1, idle: 2 }
        );
    }

    #[test]
    fn folders_are_abbreviated_with_a_tilde_and_branches_come_from_the_lookup() {
        let built = build_agent_rows(
            &[
                snap(0, 1, AgentStatus::Idle, Some("/home/me/proj/app")),
                snap(0, 2, AgentStatus::Idle, Some("/etc")),
                snap(0, 3, AgentStatus::Idle, None),
                snap(0, 4, AgentStatus::Idle, Some("")),
            ],
            Some("/home/me"),
            |cwd| (cwd == "/home/me/proj/app").then(|| "main".to_string()),
        );
        assert_eq!(built[0].folder.as_deref(), Some("~/proj/app"));
        assert_eq!(built[0].branch.as_deref(), Some("main"));
        assert_eq!(built[1].folder.as_deref(), Some("/etc"));
        assert_eq!(built[1].branch, None);
        assert_eq!(built[2].folder, None);
        assert_eq!(built[3].folder, None);
    }

    #[test]
    fn abbreviate_home_only_matches_whole_path_components() {
        assert_eq!(abbreviate_home("/home/me", Some("/home/me")), "~");
        assert_eq!(abbreviate_home("/home/me/x", Some("/home/me/")), "~/x");
        assert_eq!(abbreviate_home("/home/menace/x", Some("/home/me")), "/home/menace/x");
        assert_eq!(abbreviate_home("/a", None), "/a");
        assert_eq!(abbreviate_home("/a", Some("")), "/a");
        assert_eq!(abbreviate_home("/a", Some("/")), "/a");
    }

    #[test]
    fn every_status_has_a_distinct_text_label_so_color_is_never_the_only_cue() {
        use AgentStatus::*;
        let labels: Vec<_> = [Blocked, Error, Working, Done, Idle].into_iter().map(status_label).collect();
        for (i, a) in labels.iter().enumerate() {
            assert!(!a.is_empty());
            assert!(!labels[i + 1..].contains(a));
        }
        assert!(status_label(Blocked).contains("needs you"));
        assert_eq!(status_label_for(Done, true), "Done or waiting");
        assert_eq!(status_label_for(Done, false), "Done");
        assert_eq!(status_label_for(Working, true), "Working");
    }

    #[test]
    fn selection_follows_the_pane_when_the_order_changes_and_clamps_at_the_ends() {
        use AgentStatus::*;
        let built = rows(&[snap(0, 1, Working, None), snap(0, 2, Idle, None), snap(0, 3, Done, None)]);
        assert_eq!(step_selection(&built, None, 0), Some(PaneId::new(1)));
        assert_eq!(step_selection(&built, Some(PaneId::new(1)), 1), Some(PaneId::new(3)));
        assert_eq!(step_selection(&built, Some(PaneId::new(2)), 5), Some(PaneId::new(2)));
        assert_eq!(step_selection(&built, Some(PaneId::new(1)), -1), Some(PaneId::new(1)));
        assert_eq!(selected_index(&built, Some(PaneId::new(99))), Some(0));
        assert_eq!(step_selection(&built, Some(PaneId::new(2)), isize::MAX), Some(PaneId::new(2)));
    }

    #[test]
    fn the_refresh_is_throttled() {
        let now = Instant::now();
        assert!(refresh_due(None, now));
        assert!(!refresh_due(Some(now), now + Duration::from_millis(100)));
        assert!(refresh_due(Some(now), now + AGENTS_REFRESH));
        assert!(!refresh_due(Some(now + Duration::from_secs(1)), now));
    }

    #[test]
    fn rows_carry_the_detected_agent_label_and_color() {
        let mut with_agent = snap(0, 1, AgentStatus::Working, None);
        with_agent.agent_label = Some("Codex".to_string());
        with_agent.agent_color = Some(Rgb { r: 1, g: 2, b: 3 });
        let built = rows(&[with_agent, snap(0, 2, AgentStatus::Idle, None)]);
        assert_eq!(built[0].agent_label.as_deref(), Some("Codex"));
        assert_eq!(built[0].agent_color, Some(Rgb { r: 1, g: 2, b: 3 }));
        assert_eq!(built[1].agent_label, None);
        assert_eq!(built[1].agent_color, None);
    }

    #[test]
    fn groups_split_urgent_from_the_rest_and_follow_the_row_order() {
        use AgentStatus::*;
        assert_eq!(group_of(Blocked), AgentGroup::Attention);
        assert_eq!(group_of(Error), AgentGroup::Attention);
        assert_eq!(group_of(Working), AgentGroup::Working);
        assert_eq!(group_of(Done), AgentGroup::Done);
        assert_eq!(group_of(Idle), AgentGroup::Idle);
        let built = rows(&[
            snap(0, 1, Idle, None),
            snap(0, 2, Done, None),
            snap(1, 3, Working, None),
            snap(0, 4, Error, None),
            snap(0, 5, Blocked, None),
        ]);
        let groups: Vec<_> = built.iter().map(|row| group_of(row.status)).collect();
        assert_eq!(
            groups,
            vec![AgentGroup::Attention, AgentGroup::Attention, AgentGroup::Working, AgentGroup::Done, AgentGroup::Idle]
        );
    }

    #[test]
    fn activity_needs_a_detected_agent_or_a_non_idle_state() {
        assert!(!has_activity(&rows(&[snap(0, 1, AgentStatus::Idle, None)])));
        assert!(!has_activity(&[]));
        assert!(has_activity(&rows(&[snap(0, 1, AgentStatus::Done, None)])));
        let mut with_agent = snap(0, 1, AgentStatus::Idle, None);
        with_agent.agent_label = Some("Claude Code".to_string());
        assert!(has_activity(&rows(&[with_agent])));
    }

    #[test]
    fn the_time_since_the_last_change_travels_into_the_row() {
        let mut snapshot = snap(0, 1, AgentStatus::Working, None);
        snapshot.since_secs = Some(42);
        assert_eq!(rows(&[snapshot])[0].since_secs, Some(42));
    }

    #[test]
    fn a_remote_session_counts_as_activity_and_carries_its_label_into_the_row() {
        let mut remote = snap(0, 1, AgentStatus::Idle, None);
        remote.remote = Some("ssh \u{b7} prod".to_string());
        let built = rows(&[snap(0, 2, AgentStatus::Idle, None), remote]);
        assert!(has_activity(&built));
        assert_eq!(built.iter().find(|row| row.pane.raw() == 1).unwrap().remote.as_deref(), Some("ssh \u{b7} prod"));
        assert_eq!(built.iter().find(|row| row.pane.raw() == 2).unwrap().remote, None);
        assert!(!has_activity(&rows(&[snap(0, 3, AgentStatus::Idle, None)])));
    }
}
