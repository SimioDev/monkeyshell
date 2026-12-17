use std::time::{Duration, Instant};

use monkeyshell_config::{Appearance, CursorShapeSetting, UnfocusedCursor};
use monkeyshell_vt::{CursorShape, Vt};

use crate::BroadcastMode;

pub(crate) fn vt_cursor_shape(setting: CursorShapeSetting) -> CursorShape {
    match setting {
        CursorShapeSetting::Block => CursorShape::Block,
        CursorShapeSetting::Underline => CursorShape::Underline,
        CursorShapeSetting::Beam => CursorShape::Beam,
    }
}

pub(crate) fn apply_to_vt(vt: &mut Vt, appearance: &Appearance) {
    vt.set_palette(appearance.palette);
    vt.set_bold_style(appearance.bold_is_bright, appearance.allow_bold);
    vt.set_cursor_defaults(vt_cursor_shape(appearance.cursor.shape), appearance.cursor.blink);
}

pub(crate) fn unfocused_cursor_shape(
    shape: CursorShape,
    is_focused_pane: bool,
    window_focused: bool,
    mode: UnfocusedCursor,
) -> Option<CursorShape> {
    if is_focused_pane && window_focused {
        return Some(shape);
    }
    match mode {
        UnfocusedCursor::Hollow => Some(crate::cursor_shape_for_pane(shape, is_focused_pane, window_focused)),
        UnfocusedCursor::None => None,
        UnfocusedCursor::Same => Some(shape),
    }
}

pub(crate) fn pane_in_broadcast(mode: BroadcastMode, group_member: bool) -> bool {
    match mode {
        BroadcastMode::Off => false,
        BroadcastMode::All => true,
        BroadcastMode::Group => group_member,
    }
}

pub(crate) fn pane_dim(amount: f32, is_focused_pane: bool, in_broadcast: bool, pane_count: usize) -> f32 {
    if is_focused_pane || in_broadcast || pane_count < 2 || !amount.is_finite() {
        return 0.0;
    }
    amount.clamp(0.0, monkeyshell_config::MAX_INACTIVE_PANE_DIM)
}

pub(crate) fn blink_phase_visible(elapsed: Duration, interval: Duration) -> bool {
    let interval_ms = interval.as_millis().max(1);
    (elapsed.as_millis() / interval_ms).is_multiple_of(2)
}

pub(crate) fn time_until_blink_flip(elapsed: Duration, interval: Duration) -> Duration {
    let interval_ms = interval.as_millis().max(1);
    let into_phase = elapsed.as_millis() % interval_ms;
    Duration::from_millis((interval_ms - into_phase) as u64)
}

pub(crate) fn blink_active(blinking: bool, cursor_visible: bool, window_focused: bool) -> bool {
    blinking && cursor_visible && window_focused
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CursorBlink {
    epoch: Instant,
    seen_phase: Option<bool>,
}

impl CursorBlink {
    pub(crate) fn new(now: Instant) -> CursorBlink {
        CursorBlink { epoch: now, seen_phase: None }
    }

    pub(crate) fn reset(&mut self, now: Instant) {
        self.epoch = now;
        self.seen_phase = None;
    }

    pub(crate) fn visible(&self, now: Instant, interval: Duration) -> bool {
        blink_phase_visible(now.saturating_duration_since(self.epoch), interval)
    }

    pub(crate) fn tick(&mut self, active: bool, now: Instant, interval: Duration) -> bool {
        if !active {
            self.seen_phase = None;
            return false;
        }
        let phase = self.visible(now, interval);
        let changed = self.seen_phase != Some(phase);
        self.seen_phase = Some(phase);
        changed
    }

    pub(crate) fn next_wake(&self, now: Instant, interval: Duration) -> Duration {
        time_until_blink_flip(now.saturating_duration_since(self.epoch), interval)
    }
}

pub(crate) fn cursor_visible_for_pane(
    blink_enabled: bool,
    is_focused_pane: bool,
    window_focused: bool,
    phase_visible: bool,
) -> bool {
    !(blink_enabled && is_focused_pane && window_focused) || phase_visible
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_millis(500);

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_blink_phase_alternates_every_interval_starting_visible() {
        assert!(blink_phase_visible(ms(0), INTERVAL));
        assert!(blink_phase_visible(ms(499), INTERVAL));
        assert!(!blink_phase_visible(ms(500), INTERVAL));
        assert!(!blink_phase_visible(ms(999), INTERVAL));
        assert!(blink_phase_visible(ms(1000), INTERVAL));
        assert!(!blink_phase_visible(ms(1_000_000_500), INTERVAL));
    }

    #[test]
    fn a_zero_interval_never_divides_by_zero() {
        assert!(blink_phase_visible(ms(0), Duration::ZERO));
        assert_eq!(time_until_blink_flip(ms(5), Duration::ZERO), ms(1));
    }

    #[test]
    fn the_time_to_the_next_flip_counts_down_inside_a_phase() {
        assert_eq!(time_until_blink_flip(ms(0), INTERVAL), ms(500));
        assert_eq!(time_until_blink_flip(ms(120), INTERVAL), ms(380));
        assert_eq!(time_until_blink_flip(ms(500), INTERVAL), ms(500));
        assert_eq!(time_until_blink_flip(ms(999), INTERVAL), ms(1));
    }

    #[test]
    fn blinking_needs_a_blinking_visible_cursor_in_a_focused_window() {
        assert!(blink_active(true, true, true));
        assert!(!blink_active(false, true, true));
        assert!(!blink_active(true, false, true));
        assert!(!blink_active(true, true, false));
    }

    #[test]
    fn the_blink_timer_requests_a_redraw_only_when_the_phase_flips() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(start);
        assert!(blink.tick(true, start, INTERVAL));
        assert!(!blink.tick(true, start + ms(100), INTERVAL));
        assert!(!blink.tick(true, start + ms(499), INTERVAL));
        assert!(blink.tick(true, start + ms(500), INTERVAL));
        assert!(!blink.tick(true, start + ms(700), INTERVAL));
        assert!(blink.tick(true, start + ms(1000), INTERVAL));
    }

    #[test]
    fn an_inactive_blink_never_schedules_redraws() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(start);
        for step in 0..50 {
            assert!(!blink.tick(false, start + ms(step * 137), INTERVAL));
        }
    }

    #[test]
    fn typing_resets_the_phase_so_the_cursor_is_solid() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(start);
        assert!(!blink.visible(start + ms(600), INTERVAL));
        blink.reset(start + ms(600));
        assert!(blink.visible(start + ms(600), INTERVAL));
        assert!(blink.visible(start + ms(1000), INTERVAL));
        assert!(!blink.visible(start + ms(1100), INTERVAL));
        assert_eq!(blink.next_wake(start + ms(700), INTERVAL), ms(400));
    }

    #[test]
    fn deactivating_and_reactivating_the_blink_redraws_once() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(start);
        assert!(blink.tick(true, start, INTERVAL));
        assert!(!blink.tick(false, start + ms(10), INTERVAL));
        assert!(blink.tick(true, start + ms(20), INTERVAL));
    }

    #[test]
    fn only_the_focused_pane_of_a_focused_window_blinks() {
        assert!(cursor_visible_for_pane(true, true, true, true));
        assert!(!cursor_visible_for_pane(true, true, true, false));
        assert!(cursor_visible_for_pane(true, false, true, false));
        assert!(cursor_visible_for_pane(true, true, false, false));
        assert!(cursor_visible_for_pane(false, true, true, false));
    }

    #[test]
    fn unfocused_cursor_modes_decide_the_shape_or_hide_it() {
        let block = CursorShape::Block;
        for mode in [UnfocusedCursor::Hollow, UnfocusedCursor::None, UnfocusedCursor::Same] {
            assert_eq!(unfocused_cursor_shape(block, true, true, mode), Some(block));
        }
        assert_eq!(unfocused_cursor_shape(block, false, true, UnfocusedCursor::Hollow), Some(CursorShape::HollowBlock));
        assert_eq!(unfocused_cursor_shape(block, true, false, UnfocusedCursor::Hollow), Some(CursorShape::HollowBlock));
        assert_eq!(unfocused_cursor_shape(block, false, true, UnfocusedCursor::None), None);
        assert_eq!(unfocused_cursor_shape(block, true, false, UnfocusedCursor::None), None);
        assert_eq!(unfocused_cursor_shape(block, false, false, UnfocusedCursor::Same), Some(block));
        assert_eq!(
            unfocused_cursor_shape(CursorShape::Beam, false, false, UnfocusedCursor::Hollow),
            Some(CursorShape::Beam)
        );
    }

    #[test]
    fn inactive_panes_dim_only_with_several_panes_and_outside_a_broadcast() {
        assert_eq!(pane_dim(0.5, false, false, 2), 0.5);
        assert_eq!(pane_dim(0.5, true, false, 2), 0.0);
        assert_eq!(pane_dim(0.5, false, true, 2), 0.0);
        assert_eq!(pane_dim(0.5, false, false, 1), 0.0);
        assert_eq!(pane_dim(0.0, false, false, 4), 0.0);
        assert_eq!(pane_dim(9.0, false, false, 4), 0.8);
        assert_eq!(pane_dim(f32::NAN, false, false, 4), 0.0);
        assert_eq!(pane_dim(-1.0, false, false, 4), 0.0);
    }

    #[test]
    fn a_pane_is_in_a_broadcast_when_all_panes_or_its_group_receive() {
        assert!(!pane_in_broadcast(BroadcastMode::Off, true));
        assert!(pane_in_broadcast(BroadcastMode::All, false));
        assert!(pane_in_broadcast(BroadcastMode::Group, true));
        assert!(!pane_in_broadcast(BroadcastMode::Group, false));
    }

    #[test]
    fn applying_an_appearance_configures_the_engine() {
        let mut vt = Vt::new(2, 10, monkeyshell_vt::Rgb { r: 9, g: 9, b: 9 }, monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 });
        let mut appearance = Appearance::default();
        appearance.palette[1] = monkeyshell_vt::Rgb { r: 1, g: 2, b: 3 };
        appearance.bold_is_bright = true;
        appearance.cursor.shape = CursorShapeSetting::Beam;
        appearance.cursor.blink = true;
        apply_to_vt(&mut vt, &appearance);
        vt.feed(b"\x1b[31mA\x1b[0;1;34mB");
        assert_eq!(vt.cell(0, 0).fg, monkeyshell_vt::Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(vt.cell(0, 1).fg, appearance.palette[12]);
        assert_eq!(vt.cursor_shape(), CursorShape::Beam);
        assert!(vt.cursor_blinking());
    }
}
