use std::process::ExitStatus;
use std::time::Duration;

use std::collections::HashMap;

use monkeyshell_config::{ExitAction, FocusMode, KeyCombo, TerminalSettings};

use crate::layout::{PaneId, PixelRect, hit_test_pane};
use monkeyshell_vt::{Scroll, Vt};

pub fn scroll_for_keystroke(vt: &mut Vt, settings: &TerminalSettings) -> bool {
    if settings.scroll_on_keystroke && vt.is_scrolled_back() {
        vt.scroll(Scroll::Bottom);
        return true;
    }
    false
}

pub fn scroll_for_output(vt: &mut Vt, settings: &TerminalSettings) -> bool {
    if settings.scroll_on_output && vt.is_scrolled_back() {
        vt.scroll(Scroll::Bottom);
        return true;
    }
    false
}

pub fn pane_to_focus_on_hover(
    mode: FocusMode,
    rects: &HashMap<PaneId, PixelRect>,
    x: f64,
    y: f64,
    focused: PaneId,
    blocked: bool,
) -> Option<PaneId> {
    if mode != FocusMode::Sloppy || blocked || !x.is_finite() || !y.is_finite() {
        return None;
    }
    hit_test_pane(rects, x as f32, y as f32).filter(|hit| *hit != focused)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionCopy {
    pub primary: bool,
    pub clipboard: bool,
}

pub fn selection_copy_targets(settings: &TerminalSettings) -> SelectionCopy {
    SelectionCopy { primary: true, clipboard: settings.copy_on_selection }
}

pub fn middle_click_pastes(settings: &TerminalSettings) -> bool {
    !settings.disable_mouse_paste
}

pub fn smart_copy_text(settings: &TerminalSettings, combo: Option<&KeyCombo>, vt: &Vt) -> Option<String> {
    if !settings.smart_copy || combo != Some(&KeyCombo::new(true, false, "c")) {
        return None;
    }
    vt.selected_text().filter(|text| !text.is_empty())
}

pub const FAST_EXIT_WINDOW: Duration = Duration::from_secs(2);
pub const MAX_FAST_EXITS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitDecision {
    Close,
    Hold,
    Restart,
    HoldAfterRestartLoop,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RestartTracker {
    fast_exits: u32,
}

impl RestartTracker {
    pub fn decide(&mut self, action: ExitAction, uptime: Duration) -> ExitDecision {
        if uptime < FAST_EXIT_WINDOW {
            self.fast_exits = self.fast_exits.saturating_add(1);
        } else {
            self.fast_exits = 0;
        }
        match action {
            ExitAction::Close => ExitDecision::Close,
            ExitAction::Hold => ExitDecision::Hold,
            ExitAction::Restart if self.fast_exits >= MAX_FAST_EXITS => ExitDecision::HoldAfterRestartLoop,
            ExitAction::Restart => ExitDecision::Restart,
        }
    }
}

pub fn exit_code_of(status: ExitStatus) -> i32 {
    monkeyshell_platform::process::exit_code_of(status)
}

pub const TERMINAL_STATE_RESET: &str = "\x1b[?1049l\x1b[?1047l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1005l\x1b[?1006l\x1b[?2004l\x1b[?1l\x1b>\x1b[?7h\x1b[?25h\x1b[0m";

pub fn hold_message(code: i32) -> String {
    format!("\r\n\x1b[2m{}\x1b[0m\r\n", monkeyshell_ui::tr_args("session.exited_hold", &[("code", &code.to_string())]))
}

pub fn restart_message(code: i32) -> String {
    format!("\r\n\x1b[2m{}\x1b[0m\r\n", monkeyshell_ui::tr_args("session.exited_restart", &[("code", &code.to_string())]))
}

pub fn restart_loop_message(code: i32) -> String {
    format!(
        "\r\n\x1b[2m{}\x1b[0m\r\n",
        monkeyshell_ui::tr_args(
            "session.exited_loop",
            &[("code", &code.to_string()), ("count", &MAX_FAST_EXITS.to_string())]
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_vt::Rgb;

    fn two_panes() -> HashMap<PaneId, PixelRect> {
        HashMap::from([
            (PaneId::new(1), PixelRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 }),
            (PaneId::new(2), PixelRect { x: 100.0, y: 0.0, width: 100.0, height: 100.0 }),
        ])
    }

    #[test]
    fn sloppy_focus_picks_the_pane_under_the_pointer_when_it_differs() {
        let rects = two_panes();
        let hit = pane_to_focus_on_hover(FocusMode::Sloppy, &rects, 150.0, 50.0, PaneId::new(1), false);
        assert_eq!(hit, Some(PaneId::new(2)));
    }

    #[test]
    fn sloppy_focus_does_nothing_over_the_focused_pane_or_outside_every_pane() {
        let rects = two_panes();
        assert_eq!(pane_to_focus_on_hover(FocusMode::Sloppy, &rects, 50.0, 50.0, PaneId::new(1), false), None);
        assert_eq!(pane_to_focus_on_hover(FocusMode::Sloppy, &rects, 500.0, 50.0, PaneId::new(1), false), None);
        assert_eq!(pane_to_focus_on_hover(FocusMode::Sloppy, &rects, f64::NAN, 50.0, PaneId::new(1), false), None);
    }

    #[test]
    fn click_mode_and_blockers_never_move_the_focus() {
        let rects = two_panes();
        assert_eq!(pane_to_focus_on_hover(FocusMode::Click, &rects, 150.0, 50.0, PaneId::new(1), false), None);
        assert_eq!(pane_to_focus_on_hover(FocusMode::Sloppy, &rects, 150.0, 50.0, PaneId::new(1), true), None);
    }

    fn scrolled_back_vt() -> Vt {
        let mut vt = Vt::new(3, 20, Rgb { r: 255, g: 255, b: 255 }, Rgb { r: 0, g: 0, b: 0 });
        for i in 0..50 {
            vt.feed(format!("line{i}\r\n").as_bytes());
        }
        vt.scroll(Scroll::Top);
        assert!(vt.is_scrolled_back());
        vt
    }

    #[test]
    fn keystroke_returns_to_the_bottom_only_when_enabled() {
        let mut settings = TerminalSettings::default();
        let mut vt = scrolled_back_vt();
        settings.scroll_on_keystroke = false;
        assert!(!scroll_for_keystroke(&mut vt, &settings));
        assert!(vt.is_scrolled_back());
        settings.scroll_on_keystroke = true;
        assert!(scroll_for_keystroke(&mut vt, &settings));
        assert!(!vt.is_scrolled_back());
        assert!(!scroll_for_keystroke(&mut vt, &settings));
    }

    #[test]
    fn the_defaults_scroll_on_keystroke_but_not_on_output() {
        let settings = TerminalSettings::default();
        let mut vt = scrolled_back_vt();
        assert!(!scroll_for_output(&mut vt, &settings));
        assert!(vt.is_scrolled_back());
        assert!(scroll_for_keystroke(&mut vt, &settings));
    }

    #[test]
    fn output_returns_to_the_bottom_when_enabled_and_new_lines_arrive() {
        let settings = TerminalSettings { scroll_on_output: true, ..TerminalSettings::default() };
        let mut vt = scrolled_back_vt();
        vt.feed(b"fresh output\r\n");
        assert!(vt.is_scrolled_back());
        assert!(scroll_for_output(&mut vt, &settings));
        assert!(!vt.is_scrolled_back());
    }

    #[test]
    fn a_pane_that_is_already_at_the_bottom_is_left_alone() {
        let settings = TerminalSettings { scroll_on_output: true, ..TerminalSettings::default() };
        let mut vt = Vt::new(3, 20, Rgb { r: 255, g: 255, b: 255 }, Rgb { r: 0, g: 0, b: 0 });
        assert!(!scroll_for_output(&mut vt, &settings));
        assert!(!scroll_for_keystroke(&mut vt, &settings));
    }

    #[test]
    fn close_and_hold_follow_the_configured_action_whatever_the_uptime() {
        let mut tracker = RestartTracker::default();
        assert_eq!(tracker.decide(ExitAction::Close, Duration::from_millis(1)), ExitDecision::Close);
        assert_eq!(tracker.decide(ExitAction::Hold, Duration::from_secs(60)), ExitDecision::Hold);
    }

    #[test]
    fn restart_stops_after_three_fast_exits_in_a_row() {
        let mut tracker = RestartTracker::default();
        let fast = Duration::from_millis(500);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::Restart);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::Restart);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::HoldAfterRestartLoop);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::HoldAfterRestartLoop);
    }

    #[test]
    fn a_long_lived_run_resets_the_fast_exit_counter() {
        let mut tracker = RestartTracker::default();
        let fast = Duration::from_millis(100);
        tracker.decide(ExitAction::Restart, fast);
        tracker.decide(ExitAction::Restart, fast);
        assert_eq!(tracker.decide(ExitAction::Restart, Duration::from_secs(30)), ExitDecision::Restart);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::Restart);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::Restart);
        assert_eq!(tracker.decide(ExitAction::Restart, fast), ExitDecision::HoldAfterRestartLoop);
    }

    #[test]
    fn exactly_two_seconds_counts_as_a_normal_run() {
        let mut tracker = RestartTracker::default();
        for _ in 0..5 {
            assert_eq!(tracker.decide(ExitAction::Restart, FAST_EXIT_WINDOW), ExitDecision::Restart);
        }
    }

    #[cfg(unix)]
    #[test]
    fn exit_code_reports_status_codes_and_signals() {
        #[cfg(unix)]
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(exit_code_of(ExitStatus::from_raw(3 << 8)), 3);
        assert_eq!(exit_code_of(ExitStatus::from_raw(9)), 137);
    }

    #[test]
    fn messages_carry_the_exit_code() {
        assert!(hold_message(7).contains("Process exited with code 7, press Enter to close"));
        assert!(restart_message(1).contains("code 1, restarting"));
        assert!(restart_loop_message(2).contains("not restarting"));
    }

    #[test]
    fn primary_is_always_copied_and_the_clipboard_unless_turned_off() {
        let mut settings = TerminalSettings::default();
        assert_eq!(selection_copy_targets(&settings), SelectionCopy { primary: true, clipboard: true });
        settings.copy_on_selection = false;
        assert_eq!(selection_copy_targets(&settings), SelectionCopy { primary: true, clipboard: false });
    }

    #[test]
    fn middle_click_paste_can_be_disabled() {
        let mut settings = TerminalSettings::default();
        assert!(middle_click_pastes(&settings));
        settings.disable_mouse_paste = true;
        assert!(!middle_click_pastes(&settings));
    }

    fn vt_with_selection() -> Vt {
        let mut vt = Vt::new(2, 20, monkeyshell_vt::Rgb { r: 1, g: 1, b: 1 }, monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"hello world");
        vt.start_selection(monkeyshell_vt::SelectionKind::Simple, 0, 0, monkeyshell_vt::CellEdge::Left);
        vt.update_selection(0, 4, monkeyshell_vt::CellEdge::Right);
        vt
    }

    #[test]
    fn smart_copy_copies_the_selection_on_ctrl_c_only_when_enabled() {
        let vt = vt_with_selection();
        let ctrl_c = KeyCombo::new(true, false, "c");
        let mut settings = TerminalSettings::default();
        assert_eq!(smart_copy_text(&settings, Some(&ctrl_c), &vt), None);
        settings.smart_copy = true;
        assert_eq!(smart_copy_text(&settings, Some(&ctrl_c), &vt).as_deref(), Some("hello"));
    }

    #[test]
    fn smart_copy_falls_through_to_sigint_without_a_selection_or_with_other_keys() {
        let settings = TerminalSettings { smart_copy: true, ..TerminalSettings::default() };
        let ctrl_c = KeyCombo::new(true, false, "c");
        let empty = Vt::new(2, 20, monkeyshell_vt::Rgb { r: 1, g: 1, b: 1 }, monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 });
        assert_eq!(smart_copy_text(&settings, Some(&ctrl_c), &empty), None);
        let vt = vt_with_selection();
        assert_eq!(smart_copy_text(&settings, Some(&KeyCombo::new(true, false, "x")), &vt), None);
        assert_eq!(smart_copy_text(&settings, Some(&KeyCombo::new(true, true, "c")), &vt), None);
        assert_eq!(smart_copy_text(&settings, Some(&KeyCombo::new(false, false, "c")), &vt), None);
        assert_eq!(smart_copy_text(&settings, None, &vt), None);
    }
}
