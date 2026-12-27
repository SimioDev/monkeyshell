use std::cmp::Reverse;
use std::time::Instant;

use monkeyshell_config::{AgentProfile, sanitize_agent_keys};
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args};
use monkeyshell_vt::{AgentKind, AgentStatus};

use crate::app::App;
use crate::layout::PaneId;
use crate::session::Pane;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendKind {
    Approve,
    Deny,
}

impl SendKind {
    fn tag(self) -> &'static str {
        match self {
            SendKind::Approve => "approve",
            SendKind::Deny => "deny",
        }
    }

    fn from_tag(tag: &str) -> Option<SendKind> {
        match tag {
            "approve" => Some(SendKind::Approve),
            "deny" => Some(SendKind::Deny),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PendingSend {
    pub(crate) pane: PaneId,
    pub(crate) kind: SendKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attention {
    pub(crate) pane: PaneId,
    pub(crate) tab_index: usize,
    pub(crate) age_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentNotice {
    pub(crate) pane: PaneId,
    pub(crate) title: Option<String>,
    pub(crate) status: AgentStatus,
    pub(crate) kind: Option<AgentKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyOffer {
    pub(crate) profile_id: String,
    pub(crate) agent_label: String,
    pub(crate) keys: String,
    pub(crate) confirm: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SendStep {
    Confirm,
    Send(Vec<u8>),
}

pub(crate) fn needs_attention(status: AgentStatus) -> bool {
    matches!(status, AgentStatus::Blocked | AgentStatus::Error)
}

pub(crate) fn next_attention(items: &[Attention], current: Option<PaneId>) -> Option<PaneId> {
    let mut ordered: Vec<Attention> = items.to_vec();
    ordered.sort_by_key(|item| (Reverse(item.age_ms), item.tab_index, item.pane.raw()));
    let first = ordered.first()?.pane;
    let Some(position) = current.and_then(|pane| ordered.iter().position(|item| item.pane == pane)) else {
        return Some(first);
    };
    Some(ordered[(position + 1) % ordered.len()].pane)
}

pub(crate) fn keys_for(profile: &AgentProfile, kind: SendKind) -> Option<String> {
    let raw = match kind {
        SendKind::Approve => &profile.approve_keys,
        SendKind::Deny => &profile.deny_keys,
    };
    let keys = sanitize_agent_keys(raw);
    (!keys.is_empty()).then_some(keys)
}

pub(crate) fn plan_send(keys: &str, confirm_required: bool, confirmed: bool) -> Option<SendStep> {
    let keys = sanitize_agent_keys(keys);
    if keys.is_empty() {
        return None;
    }
    if confirm_required && !confirmed {
        return Some(SendStep::Confirm);
    }
    Some(SendStep::Send(keys.into_bytes()))
}

pub(crate) fn display_keys(keys: &str) -> String {
    keys.chars()
        .map(|c| match c {
            '\r' | '\n' => '\u{23ce}',
            '\t' => '\u{21e5}',
            other => other,
        })
        .collect()
}

pub(crate) fn kind_label(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Permission => tr("agents.kind.permission"),
        AgentKind::Question => tr("agents.kind.question"),
        AgentKind::Auth => tr("agents.kind.auth"),
    }
}

pub(crate) fn blocked_kind(pane: &Pane) -> Option<AgentKind> {
    if pane.agent_status() != AgentStatus::Blocked {
        return None;
    }
    pane.vt.agent_report().kind
}

pub(crate) fn agent_id_of(pane: &Pane) -> Option<String> {
    pane.agent().map(|agent| agent.id.clone()).or_else(|| pane.vt.agent_report().app)
}

fn toast_tag(action: &str, pane: PaneId) -> String {
    format!("{action}:{}", pane.raw())
}

fn send_tag(action: &str, kind: SendKind, pane: PaneId) -> String {
    format!("{action}:{}:{}", kind.tag(), pane.raw())
}

fn parse_pane(raw: &str) -> Option<PaneId> {
    raw.parse::<u64>().ok().map(PaneId::new)
}

impl App {
    pub(crate) fn attention_items(&self) -> Vec<Attention> {
        let now = Instant::now();
        let mut items = Vec::new();
        for (tab_index, tab) in self.tabs.iter().enumerate() {
            for id in &tab.panes {
                let Some(pane) = self.panes.get(id) else {
                    continue;
                };
                if needs_attention(pane.agent_status()) {
                    items.push(Attention {
                        pane: *id,
                        tab_index,
                        age_ms: now.saturating_duration_since(pane.agent_status_since).as_millis(),
                    });
                }
            }
        }
        items
    }

    pub(crate) fn jump_next_attention(&mut self) {
        let items = self.attention_items();
        let current = self.tabs.get(self.active_tab).map(|tab| tab.focused);
        match next_attention(&items, current) {
            Some(pane) => {
                self.focus_pane_anywhere(pane);
            }
            None => self.push_toast(ToastKind::Info, tr("agents.attention.none"), None, None),
        }
    }

    pub(crate) fn agent_key_offer(&self, pane_id: PaneId, kind: SendKind) -> Option<KeyOffer> {
        let pane = self.panes.get(&pane_id)?;
        if pane.agent_status() != AgentStatus::Blocked {
            return None;
        }
        let id = agent_id_of(pane)?;
        let profile = self.config.agents.profile(&id).filter(|profile| profile.enabled)?;
        let keys = keys_for(profile, kind)?;
        Some(KeyOffer { profile_id: profile.id.clone(), agent_label: profile.label.clone(), keys, confirm: profile.confirm_keys })
    }

    pub(crate) fn pane_folder_label(&self, pane_id: PaneId) -> String {
        let home = monkeyshell_platform::dirs::home_dir().and_then(|home| home.into_os_string().into_string().ok());
        self.panes
            .get(&pane_id)
            .and_then(|pane| pane.vt.cwd().filter(|cwd| !cwd.is_empty()).map(|cwd| crate::agents::abbreviate_home(cwd, home.as_deref())))
            .unwrap_or_else(|| tr("agents.confirm.no_folder").to_string())
    }

    pub(crate) fn agent_confirm_text(&self, pane_id: PaneId, kind: SendKind) -> Option<String> {
        let offer = self.agent_key_offer(pane_id, kind)?;
        Some(tr_args(
            "agents.confirm.send",
            &[("keys", &display_keys(&offer.keys)), ("agent", &offer.agent_label), ("folder", &self.pane_folder_label(pane_id))],
        ))
    }

    pub(crate) fn request_agent_send(&mut self, pane_id: PaneId, kind: SendKind, inline_confirm: bool) -> bool {
        let Some(offer) = self.agent_key_offer(pane_id, kind) else {
            return false;
        };
        match plan_send(&offer.keys, offer.confirm, false) {
            Some(SendStep::Send(bytes)) => self.deliver_agent_keys(pane_id, &bytes),
            Some(SendStep::Confirm) => {
                self.agent_send_pending = Some(PendingSend { pane: pane_id, kind });
                if !inline_confirm && let Some(text) = self.agent_confirm_text(pane_id, kind) {
                    let send = send_tag("send", kind, pane_id);
                    let always = send_tag("send_always", kind, pane_id);
                    let (yes, no, never) = (tr("agents.action.send"), tr("agents.action.cancel"), tr("agents.action.send_always"));
                    self.push_toast_actions(
                        ToastKind::Warning,
                        &text,
                        None,
                        &[(yes, &send), (never, &always), (no, "cancel_send")],
                    );
                }
                false
            }
            None => false,
        }
    }

    pub(crate) fn resolve_agent_send(&mut self, pane_id: PaneId, kind: SendKind, always: bool) -> bool {
        let expected = PendingSend { pane: pane_id, kind };
        if self.agent_send_pending != Some(expected) {
            return false;
        }
        self.agent_send_pending = None;
        let Some(offer) = self.agent_key_offer(pane_id, kind) else {
            return false;
        };
        if always && let Some(profile) = self.config.agents.known.iter_mut().find(|profile| profile.id == offer.profile_id) {
            profile.confirm_keys = false;
            let _ = self.config.save(&self.config_path);
        }
        match plan_send(&offer.keys, offer.confirm, true) {
            Some(SendStep::Send(bytes)) => self.deliver_agent_keys(pane_id, &bytes),
            _ => false,
        }
    }

    pub(crate) fn cancel_agent_send(&mut self) {
        self.agent_send_pending = None;
    }

    fn deliver_agent_keys(&mut self, pane_id: PaneId, bytes: &[u8]) -> bool {
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return false;
        };
        if pane.agent_status() != AgentStatus::Blocked {
            return false;
        }
        pane.queue_write(bytes);
        true
    }

    pub(crate) fn push_toast_actions(&mut self, kind: ToastKind, title: &str, body: Option<&str>, actions: &[(&str, &str)]) {
        if !self.config.ui.toasts {
            return;
        }
        let now = self.toasts.seconds();
        self.toasts.queue.push_with_actions(now, kind, title, body, actions);
    }

    pub(crate) fn handle_agent_toast_action(&mut self, tag: &str) -> bool {
        let mut parts = tag.split(':');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("jump"), Some(pane), None) => {
                if let Some(pane) = parse_pane(pane) {
                    self.focus_pane_anywhere(pane);
                }
                true
            }
            (Some(action @ ("approve" | "deny")), Some(pane), None) => {
                if let (Some(kind), Some(pane)) = (SendKind::from_tag(action), parse_pane(pane)) {
                    self.request_agent_send(pane, kind, false);
                }
                true
            }
            (Some(action @ ("send" | "send_always")), Some(kind), Some(pane)) => {
                if let (Some(kind), Some(pane)) = (SendKind::from_tag(kind), parse_pane(pane)) {
                    self.resolve_agent_send(pane, kind, action == "send_always");
                }
                true
            }
            (Some("cancel_send"), None, None) => {
                self.cancel_agent_send();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn notify_agent_status(&mut self, notice: AgentNotice) {
        let name = notice.title.clone().unwrap_or_else(|| tr("agent.pane_fallback").to_string());
        let mut body = tr_args("agent.notice.body", &[("name", &name), ("status", crate::agent_status_text(notice.status))]);
        if let Some(kind) = notice.kind {
            body.push_str(&format!(" ({})", kind_label(kind)));
        }
        let kind = match notice.status {
            AgentStatus::Blocked => ToastKind::Warning,
            AgentStatus::Error => ToastKind::Error,
            AgentStatus::Done => ToastKind::Success,
            _ => ToastKind::Info,
        };
        if !crate::ui_panels::should_use_toast(self.window_focused, self.config.ui.toasts) {
            crate::notify_agent_status_change(notice.title.as_deref(), notice.status);
            return;
        }
        let mut tags: Vec<(&'static str, String)> = Vec::new();
        if needs_attention(notice.status) {
            tags.push((tr("agents.action.jump"), toast_tag("jump", notice.pane)));
        }
        if self.agent_key_offer(notice.pane, SendKind::Approve).is_some() {
            tags.push((tr("agents.action.approve"), toast_tag("approve", notice.pane)));
        }
        if self.agent_key_offer(notice.pane, SendKind::Deny).is_some() {
            tags.push((tr("agents.action.deny"), toast_tag("deny", notice.pane)));
        }
        let actions: Vec<(&str, &str)> = tags.iter().map(|(label, tag)| (*label, tag.as_str())).collect();
        self.push_toast_actions(kind, tr("agent.notice.title"), Some(&body), &actions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Orientation;
    use crate::test_support::{read_until_contains, test_app};

    fn item(pane: u64, tab_index: usize, age_ms: u128) -> Attention {
        Attention { pane: PaneId::new(pane), tab_index, age_ms }
    }

    #[test]
    fn only_blocked_and_error_need_attention() {
        use AgentStatus::*;
        assert!(needs_attention(Blocked) && needs_attention(Error));
        for status in [Idle, Working, Done] {
            assert!(!needs_attention(status));
        }
    }

    #[test]
    fn the_cycle_starts_at_the_oldest_and_wraps() {
        let items = [item(1, 0, 500), item(2, 0, 9_000), item(3, 1, 2_000)];
        assert_eq!(next_attention(&items, None), Some(PaneId::new(2)));
        assert_eq!(next_attention(&items, Some(PaneId::new(2))), Some(PaneId::new(3)));
        assert_eq!(next_attention(&items, Some(PaneId::new(3))), Some(PaneId::new(1)));
        assert_eq!(next_attention(&items, Some(PaneId::new(1))), Some(PaneId::new(2)));
    }

    #[test]
    fn a_focused_pane_that_does_not_need_you_restarts_at_the_oldest() {
        let items = [item(1, 0, 10), item(2, 1, 20)];
        assert_eq!(next_attention(&items, Some(PaneId::new(99))), Some(PaneId::new(2)));
    }

    #[test]
    fn a_single_item_jumps_to_itself_and_nothing_gives_none() {
        assert_eq!(next_attention(&[item(7, 0, 1)], Some(PaneId::new(7))), Some(PaneId::new(7)));
        assert_eq!(next_attention(&[], None), None);
        assert_eq!(next_attention(&[], Some(PaneId::new(1))), None);
    }

    #[test]
    fn equal_ages_break_ties_by_tab_then_pane_so_the_order_is_stable() {
        let items = [item(5, 1, 100), item(4, 1, 100), item(9, 0, 100)];
        assert_eq!(next_attention(&items, None), Some(PaneId::new(9)));
        assert_eq!(next_attention(&items, Some(PaneId::new(9))), Some(PaneId::new(4)));
        assert_eq!(next_attention(&items, Some(PaneId::new(4))), Some(PaneId::new(5)));
    }

    fn profile(approve: &str, deny: &str) -> AgentProfile {
        let mut profile = monkeyshell_config::default_known_agents().remove(0);
        profile.approve_keys = approve.to_string();
        profile.deny_keys = deny.to_string();
        profile
    }

    #[test]
    fn a_profile_without_keys_offers_nothing() {
        let plain = profile("", "");
        assert_eq!(keys_for(&plain, SendKind::Approve), None);
        assert_eq!(keys_for(&plain, SendKind::Deny), None);
        assert_eq!(keys_for(&profile("y", ""), SendKind::Approve), Some("y".to_string()));
        assert_eq!(keys_for(&profile("y", ""), SendKind::Deny), None);
    }

    #[test]
    fn keys_made_only_of_control_bytes_offer_nothing() {
        assert_eq!(keys_for(&profile("\u{1b}\u{3}", "\u{7f}"), SendKind::Approve), None);
        assert_eq!(keys_for(&profile("\u{1b}\u{3}", "\u{7f}"), SendKind::Deny), None);
    }

    #[test]
    fn sent_bytes_carry_no_escape_or_control_sequences_except_cr_lf_tab() {
        let step = plan_send("1\r\u{1b}[A\u{3}\t\n", false, false);
        assert_eq!(step, Some(SendStep::Send(b"1\r[A\t\n".to_vec())));
    }

    #[test]
    fn nothing_is_sent_while_confirmation_is_required() {
        assert_eq!(plan_send("y", true, false), Some(SendStep::Confirm));
        assert_eq!(plan_send("y", true, true), Some(SendStep::Send(b"y".to_vec())));
        assert_eq!(plan_send("y", false, false), Some(SendStep::Send(b"y".to_vec())));
        assert_eq!(plan_send("", false, true), None);
    }

    #[test]
    fn keys_are_shown_readably() {
        assert_eq!(display_keys("1\r"), "1\u{23ce}");
        assert_eq!(display_keys("y"), "y");
    }

    fn blocked(app: &mut crate::app::App, pane: PaneId, app_id: &str) {
        let report = format!("\x1b]7501;state=blocked:kind=permission:app={app_id}\x07");
        app.panes.get_mut(&pane).unwrap().vt.feed(report.as_bytes());
    }

    fn give_keys(app: &mut crate::app::App, id: &str, approve: &str, deny: &str, confirm: bool) {
        let profile = app.config.agents.known.iter_mut().find(|profile| profile.id == id).unwrap();
        profile.approve_keys = approve.to_string();
        profile.deny_keys = deny.to_string();
        profile.confirm_keys = confirm;
    }

    #[cfg(unix)]
    #[test]
    fn the_counter_counts_blocked_and_error_panes() {
        let mut app = test_app("attention-counter");
        app.split_focused(Orientation::Vertical);
        app.new_tab();
        assert_eq!(app.agents_needing_attention(), 0);
        let ids: Vec<PaneId> = app.tabs.iter().flat_map(|tab| tab.panes.clone()).collect();
        app.panes.get_mut(&ids[0]).unwrap().vt.feed(b"\x1b]7501;state=blocked\x07");
        app.panes.get_mut(&ids[1]).unwrap().vt.feed(b"\x1b]7501;state=error\x07");
        app.panes.get_mut(&ids[2]).unwrap().vt.feed(b"\x1b]7501;state=working\x07");
        assert_eq!(app.agents_needing_attention(), 2);
        app.panes.get_mut(&ids[0]).unwrap().vt.feed(b"\x1b]7501;state=done\x07");
        assert_eq!(app.agents_needing_attention(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn next_attention_walks_blocked_and_error_panes_across_tabs() {
        let mut app = test_app("attention-walk");
        app.split_focused(Orientation::Vertical);
        app.new_tab();
        let first_tab = app.tabs[0].panes.clone();
        let second_tab = app.tabs[1].panes.clone();
        blocked(&mut app, first_tab[1], "x");
        app.panes.get_mut(&second_tab[0]).unwrap().vt.feed(b"\x1b]7501;state=error\x07");
        app.panes.get_mut(&second_tab[0]).unwrap().agent_status_since = Instant::now() - std::time::Duration::from_secs(30);
        app.panes.get_mut(&first_tab[1]).unwrap().agent_status_since = Instant::now() - std::time::Duration::from_secs(5);
        app.active_tab = 0;
        app.tabs[0].focused = first_tab[0];
        app.jump_next_attention();
        assert_eq!((app.active_tab, app.tabs[1].focused), (1, second_tab[0]));
        app.jump_next_attention();
        assert_eq!((app.active_tab, app.tabs[0].focused), (0, first_tab[1]));
        app.jump_next_attention();
        assert_eq!((app.active_tab, app.tabs[1].focused), (1, second_tab[0]));
    }

    #[cfg(unix)]
    #[test]
    fn next_attention_with_nobody_waiting_changes_nothing_and_says_so() {
        let mut app = test_app("attention-none");
        app.config.ui.toasts = true;
        let before = (app.active_tab, app.tabs[0].focused);
        app.perform_key_action_without_loop(monkeyshell_config::KeyAction::NextAttention);
        assert_eq!((app.active_tab, app.tabs[0].focused), before);
        assert_eq!(app.toasts.queue.toasts().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_new_action_is_listed_in_the_palette_and_has_a_free_default_shortcut() {
        let app = test_app("attention-palette");
        let entries = app.build_palette_entries();
        let found: Vec<_> = entries.iter().filter(|entry| entry.label == "Jump to the next agent that needs you").collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].shortcut.as_deref(), Some("ctrl+shift+h"));
        let defaults = monkeyshell_config::Keybindings::default();
        let owners = defaults.iter().filter(|(_, combo)| combo.format() == "ctrl+shift+h").count();
        assert_eq!(owners, 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_profile_without_keys_shows_no_approve_or_deny() {
        let mut app = test_app("offer-none");
        let pane = app.tabs[0].focused;
        blocked(&mut app, pane, "claude");
        assert_eq!(app.agent_key_offer(pane, SendKind::Approve), None);
        assert_eq!(app.agent_key_offer(pane, SendKind::Deny), None);
        assert!(!app.request_agent_send(pane, SendKind::Approve, true));
        assert_eq!(app.agent_send_pending, None);
    }

    #[cfg(unix)]
    #[test]
    fn the_offer_only_exists_while_the_pane_is_blocked() {
        let mut app = test_app("offer-blocked");
        give_keys(&mut app, "claude", "y", "", false);
        let pane = app.tabs[0].focused;
        assert_eq!(app.agent_key_offer(pane, SendKind::Approve), None);
        blocked(&mut app, pane, "claude");
        assert!(app.agent_key_offer(pane, SendKind::Approve).is_some());
        app.panes.get_mut(&pane).unwrap().vt.feed(b"\x1b]7501;state=working:app=claude\x07");
        assert_eq!(app.agent_key_offer(pane, SendKind::Approve), None);
        assert!(!app.request_agent_send(pane, SendKind::Approve, true));
    }

    #[cfg(unix)]
    #[test]
    fn with_confirmation_required_nothing_is_written_until_the_user_confirms() {
        let mut app = test_app("confirm-gate");
        give_keys(&mut app, "claude", "echo RESCONF$((20+22))\r", "", true);
        let pane = app.tabs[0].focused;
        blocked(&mut app, pane, "claude");
        assert!(!app.request_agent_send(pane, SendKind::Approve, true));
        assert_eq!(app.agent_send_pending, Some(PendingSend { pane, kind: SendKind::Approve }));
        assert!(!app.resolve_agent_send(pane, SendKind::Deny, false));
        assert!(!app.resolve_agent_send(PaneId::new(424242), SendKind::Approve, false));
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.panes.get_mut(&pane).unwrap().drain_output();
        assert!(!app.panes.get(&pane).unwrap().vt.recent_text(None).contains("RESCONF42"));
        assert!(app.resolve_agent_send(pane, SendKind::Approve, false));
        assert!(read_until_contains(&mut app, pane, "RESCONF42"));
        assert_eq!(app.agent_send_pending, None);
        assert!(app.config.agents.profile("claude").unwrap().confirm_keys);
    }

    #[cfg(unix)]
    #[test]
    fn cancelling_drops_the_pending_send_and_a_later_confirm_does_nothing() {
        let mut app = test_app("confirm-cancel");
        give_keys(&mut app, "claude", "y", "", true);
        let pane = app.tabs[0].focused;
        blocked(&mut app, pane, "claude");
        app.request_agent_send(pane, SendKind::Approve, true);
        app.cancel_agent_send();
        assert_eq!(app.agent_send_pending, None);
        assert!(!app.resolve_agent_send(pane, SendKind::Approve, false));
    }

    #[cfg(unix)]
    #[test]
    fn dont_ask_again_is_saved_to_the_config_and_skips_the_confirmation_next_time() {
        let mut app = test_app("confirm-always");
        give_keys(&mut app, "claude", "echo RESALW$((1+1))\r", "", true);
        let pane = app.tabs[0].focused;
        blocked(&mut app, pane, "claude");
        app.request_agent_send(pane, SendKind::Approve, true);
        assert!(app.resolve_agent_send(pane, SendKind::Approve, true));
        assert!(read_until_contains(&mut app, pane, "RESALW2"));
        assert!(!app.config.agents.profile("claude").unwrap().confirm_keys);
        let saved = monkeyshell_config::Config::load_or_default(&app.config_path);
        assert!(!saved.agents.profile("claude").unwrap().confirm_keys);
        assert_eq!(saved.agents.profile("claude").unwrap().approve_keys, "echo RESALW$((1+1))\r");
        blocked(&mut app, pane, "claude");
        assert!(app.request_agent_send(pane, SendKind::Approve, true));
        assert_eq!(app.agent_send_pending, None);
    }

    #[cfg(unix)]
    #[test]
    fn keys_go_only_to_the_chosen_pane_even_with_several_panes_and_tabs() {
        let mut app = test_app("send-target");
        app.split_focused(Orientation::Vertical);
        app.new_tab();
        app.split_focused(Orientation::Vertical);
        give_keys(&mut app, "claude", "echo RESONLY$((3+4))\r", "", false);
        let all: Vec<PaneId> = app.tabs.iter().flat_map(|tab| tab.panes.clone()).collect();
        assert_eq!(all.len(), 4);
        for pane in &all {
            blocked(&mut app, *pane, "claude");
        }
        let target = all[2];
        let focused_before = (app.active_tab, app.tabs[app.active_tab].focused);
        assert!(app.request_agent_send(target, SendKind::Approve, true));
        assert!(read_until_contains(&mut app, target, "RESONLY7"));
        std::thread::sleep(std::time::Duration::from_millis(300));
        for pane in all.iter().filter(|pane| **pane != target) {
            let pane = app.panes.get_mut(pane).unwrap();
            pane.drain_output();
            assert!(!pane.vt.recent_text(None).contains("RESONLY"));
        }
        assert_eq!((app.active_tab, app.tabs[app.active_tab].focused), focused_before);
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_toast_tag_for_another_pane_or_kind_does_not_send() {
        let mut app = test_app("toast-stale");
        give_keys(&mut app, "claude", "echo RESSTALE$((1+1))\r", "n\r", true);
        app.split_focused(Orientation::Vertical);
        let panes = app.tabs[0].panes.clone();
        for pane in &panes {
            blocked(&mut app, *pane, "claude");
        }
        assert!(app.handle_agent_toast_action(&format!("approve:{}", panes[0].raw())));
        assert_eq!(app.agent_send_pending, Some(PendingSend { pane: panes[0], kind: SendKind::Approve }));
        assert!(app.handle_agent_toast_action(&format!("send:approve:{}", panes[1].raw())));
        assert!(app.handle_agent_toast_action(&format!("send:deny:{}", panes[0].raw())));
        assert_eq!(app.agent_send_pending, Some(PendingSend { pane: panes[0], kind: SendKind::Approve }));
        assert!(app.handle_agent_toast_action("cancel_send"));
        assert_eq!(app.agent_send_pending, None);
        assert!(app.handle_agent_toast_action(&format!("send:approve:{}", panes[0].raw())));
        std::thread::sleep(std::time::Duration::from_millis(300));
        for pane in &panes {
            let pane = app.panes.get_mut(pane).unwrap();
            pane.drain_output();
            assert!(!pane.vt.recent_text(None).contains("RESSTALE"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn toast_tags_jump_and_unknown_tags_are_not_swallowed() {
        let mut app = test_app("toast-jump");
        app.new_tab();
        let first = app.tabs[0].panes[0];
        assert!(app.handle_agent_toast_action(&format!("jump:{}", first.raw())));
        assert_eq!(app.active_tab, 0);
        assert!(!app.handle_agent_toast_action("reveal"));
        assert!(!app.handle_agent_toast_action("tab:1"));
        assert!(app.handle_agent_toast_action("jump:notanumber"));
    }

    #[cfg(unix)]
    #[test]
    fn a_blocked_toast_carries_jump_and_only_offers_keys_the_profile_defines() {
        let mut app = test_app("toast-buttons");
        app.config.ui.toasts = true;
        app.window_focused = true;
        let pane = app.tabs[0].focused;
        blocked(&mut app, pane, "claude");
        let notice = || AgentNotice { pane, title: Some("t".into()), status: AgentStatus::Blocked, kind: Some(AgentKind::Permission) };
        app.notify_agent_status(notice());
        let labels = |app: &crate::app::App| -> Vec<String> {
            app.toasts.queue.toasts().last().unwrap().actions.iter().map(|(label, _)| label.clone()).collect()
        };
        assert_eq!(labels(&app), ["Jump"]);
        give_keys(&mut app, "claude", "y", "n", true);
        app.notify_agent_status(notice());
        assert_eq!(labels(&app), ["Jump", "Approve", "Deny"]);
        give_keys(&mut app, "claude", "y", "", true);
        app.notify_agent_status(notice());
        assert_eq!(labels(&app), ["Jump", "Approve"]);
    }
}
