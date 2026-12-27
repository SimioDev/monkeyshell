use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub const NOTIFY_MIN_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Prompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    AllowOnce,
    AllowSession,
    Deny,
}

#[derive(Debug, Default, Clone, Copy)]
struct Grants {
    read_all: bool,
    run: bool,
}

#[derive(Debug, Default)]
pub struct Policy {
    grants: HashMap<u64, Grants>,
    owned: HashMap<u64, u64>,
    last_notify: HashMap<u64, Instant>,
}

impl Policy {
    pub fn is_own(&self, requester: u64, target: u64) -> bool {
        target == requester || self.owned.get(&target) == Some(&requester)
    }

    pub fn own_panes(&self, requester: u64) -> Vec<u64> {
        let mut panes: Vec<u64> = self.owned.iter().filter(|(_, owner)| **owner == requester).map(|(pane, _)| *pane).collect();
        panes.push(requester);
        panes.sort_unstable();
        panes
    }

    pub fn read_decision(&self, requester: u64, target: u64, remember_enabled: bool) -> Decision {
        if self.is_own(requester, target) {
            return Decision::Allow;
        }
        self.read_all_decision(requester, remember_enabled)
    }

    pub fn read_all_decision(&self, requester: u64, remember_enabled: bool) -> Decision {
        if remember_enabled && self.grants.get(&requester).is_some_and(|grants| grants.read_all) {
            Decision::Allow
        } else {
            Decision::Prompt
        }
    }

    pub fn run_decision(&self, requester: u64, remember_enabled: bool) -> Decision {
        if remember_enabled && self.grants.get(&requester).is_some_and(|grants| grants.run) {
            Decision::Allow
        } else {
            Decision::Prompt
        }
    }

    pub fn grant_read_all(&mut self, requester: u64) {
        self.grants.entry(requester).or_default().read_all = true;
    }

    pub fn grant_run(&mut self, requester: u64) {
        self.grants.entry(requester).or_default().run = true;
    }

    pub fn record_spawn(&mut self, owner: u64, spawned: u64) {
        self.owned.insert(spawned, owner);
    }

    pub fn notify_allowed(&mut self, requester: u64, now: Instant) -> bool {
        match self.last_notify.get(&requester) {
            Some(last) if now.duration_since(*last) < NOTIFY_MIN_INTERVAL => false,
            _ => {
                self.last_notify.insert(requester, now);
                true
            }
        }
    }

    pub fn retain_panes(&mut self, alive: &HashSet<u64>) {
        self.grants.retain(|pane, _| alive.contains(pane));
        self.owned.retain(|spawned, owner| alive.contains(spawned) && alive.contains(owner));
        self.last_notify.retain(|pane, _| alive.contains(pane));
    }

    pub fn grant_count(&self) -> usize {
        self.grants.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_own_pane_is_always_allowed_and_another_one_prompts() {
        let policy = Policy::default();
        assert_eq!(policy.read_decision(1, 1, true), Decision::Allow);
        assert_eq!(policy.read_decision(1, 2, true), Decision::Prompt);
        assert_eq!(policy.read_decision(1, 2, false), Decision::Prompt);
    }

    #[test]
    fn a_session_grant_opens_other_panes_only_while_remembering_is_enabled() {
        let mut policy = Policy::default();
        policy.grant_read_all(1);
        assert_eq!(policy.read_decision(1, 2, true), Decision::Allow);
        assert_eq!(policy.read_decision(1, 2, false), Decision::Prompt);
        assert_eq!(policy.read_decision(3, 2, true), Decision::Prompt);
    }

    #[test]
    fn run_prompts_by_default_and_is_remembered_per_requesting_pane() {
        let mut policy = Policy::default();
        assert_eq!(policy.run_decision(1, true), Decision::Prompt);
        policy.grant_run(1);
        assert_eq!(policy.run_decision(1, true), Decision::Allow);
        assert_eq!(policy.run_decision(1, false), Decision::Prompt);
        assert_eq!(policy.run_decision(2, true), Decision::Prompt);
    }

    #[test]
    fn a_run_grant_does_not_open_reading() {
        let mut policy = Policy::default();
        policy.grant_run(1);
        assert_eq!(policy.read_decision(1, 2, true), Decision::Prompt);
        policy.grant_read_all(5);
        assert_eq!(policy.run_decision(5, true), Decision::Prompt);
    }

    #[test]
    fn panes_an_agent_opened_are_its_own_and_nobody_elses() {
        let mut policy = Policy::default();
        policy.record_spawn(1, 10);
        assert!(policy.is_own(1, 10));
        assert!(!policy.is_own(2, 10));
        assert_eq!(policy.read_decision(1, 10, true), Decision::Allow);
        assert_eq!(policy.read_decision(2, 10, true), Decision::Prompt);
        assert_eq!(policy.own_panes(1), vec![1, 10]);
        assert_eq!(policy.own_panes(2), vec![2]);
    }

    #[test]
    fn grants_and_ownership_expire_when_the_panes_close() {
        let mut policy = Policy::default();
        policy.grant_read_all(1);
        policy.grant_run(1);
        policy.record_spawn(1, 10);
        policy.record_spawn(2, 11);
        let alive: HashSet<u64> = [1, 10, 11].into_iter().collect();
        policy.retain_panes(&alive);
        assert_eq!(policy.read_decision(1, 5, true), Decision::Allow);
        assert!(policy.is_own(1, 10));
        assert!(!policy.is_own(2, 11));
        let alive: HashSet<u64> = [10].into_iter().collect();
        policy.retain_panes(&alive);
        assert_eq!(policy.grant_count(), 0);
        assert_eq!(policy.read_decision(1, 5, true), Decision::Prompt);
        assert_eq!(policy.run_decision(1, true), Decision::Prompt);
        assert!(!policy.is_own(1, 10));
    }

    #[test]
    fn notifications_are_rate_limited_per_pane() {
        let mut policy = Policy::default();
        let start = Instant::now();
        assert!(policy.notify_allowed(1, start));
        assert!(!policy.notify_allowed(1, start + Duration::from_millis(10)));
        assert!(policy.notify_allowed(2, start + Duration::from_millis(10)));
        assert!(policy.notify_allowed(1, start + NOTIFY_MIN_INTERVAL + Duration::from_millis(1)));
    }
}
