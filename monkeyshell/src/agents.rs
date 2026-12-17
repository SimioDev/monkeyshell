use monkeyshell_vt::AgentStatus;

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
}
