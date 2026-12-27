use std::time::{Duration, Instant};

use monkeyshell_config::ScrollbarMode;
use monkeyshell_vt::{Rgb, ScrollMetrics};

use crate::tokens::blend;

pub const WIDTH_PX: f32 = 8.0;
pub const HOT_WIDTH_PX: f32 = 12.0;
pub const CAPTURE_PX: f32 = 14.0;
pub const MIN_THUMB_PX: f32 = 24.0;
pub const EDGE_MARGIN_PX: f32 = 2.0;
pub const END_ZONE_PX: f32 = 20.0;
pub const MARK_HIT_PX: f32 = 4.0;
pub const MARK_MERGE_PX: f32 = 3.0;
pub const MARK_HEIGHT_PX: f32 = 2.0;
pub const HOLD: Duration = Duration::from_millis(1200);
pub const FADE: Duration = Duration::from_millis(300);
pub const FADE_STEP: Duration = Duration::from_millis(16);
pub const REPEAT_DELAY: Duration = Duration::from_millis(350);
pub const REPEAT_INTERVAL: Duration = Duration::from_millis(60);
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub track: Rect,
    pub thumb: Rect,
    pub zone: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Thumb,
    TrackAbove,
    TrackBelow,
    Mark(i64),
}

fn finite(value: f32) -> bool {
    value.is_finite()
}

pub fn drawable(mode: ScrollbarMode, metrics: ScrollMetrics, alt_screen: bool) -> bool {
    mode != ScrollbarMode::Never && !alt_screen && metrics.history > 0 && metrics.rows > 0
}

pub fn geometry(content: Rect, metrics: ScrollMetrics, hot: bool, scale: f32) -> Option<Geometry> {
    let scale = if finite(scale) && scale > 0.0 { scale } else { 1.0 };
    if ![content.x, content.y, content.w, content.h].iter().all(|v| finite(*v)) {
        return None;
    }
    if metrics.history == 0 || metrics.rows == 0 {
        return None;
    }
    let margin = EDGE_MARGIN_PX * scale;
    let width = if hot { HOT_WIDTH_PX } else { WIDTH_PX } * scale;
    let track = Rect::new(content.right() - margin - width, content.y + margin, width, content.h - 2.0 * margin);
    if track.h <= 0.0 || track.w <= 0.0 || content.w < width + 2.0 * margin {
        return None;
    }
    let total = (metrics.history + metrics.rows) as f32;
    let proportional = track.h * metrics.rows as f32 / total;
    let length = proportional.max(MIN_THUMB_PX * scale).min(track.h);
    let travel = track.h - length;
    let offset = metrics.offset.min(metrics.history);
    let fraction = 1.0 - offset as f32 / metrics.history as f32;
    let thumb = Rect::new(track.x, track.y + travel * fraction, track.w, length);
    let capture = (CAPTURE_PX * scale).min(content.w);
    let zone = Rect::new(content.right() - capture, content.y, capture, content.h);
    Some(Geometry { track, thumb, zone })
}

pub fn offset_for_thumb_top(geometry: &Geometry, top: f32, history: usize) -> usize {
    let travel = geometry.track.h - geometry.thumb.h;
    if travel <= 0.0 || !finite(top) {
        return 0;
    }
    let t = ((top - geometry.track.y) / travel).clamp(0.0, 1.0);
    (((1.0 - t) as f64 * history as f64).round() as usize).min(history)
}

pub fn drag_offset(geometry: &Geometry, pointer_y: f32, grab: f32, history: usize) -> usize {
    offset_for_thumb_top(geometry, pointer_y - grab, history)
}

pub fn grab_point(geometry: &Geometry, pointer_y: f32) -> f32 {
    (pointer_y - geometry.thumb.y).clamp(0.0, geometry.thumb.h)
}

pub fn page_target(metrics: ScrollMetrics, up: bool) -> usize {
    let step = metrics.rows.saturating_sub(1).max(1);
    let offset = metrics.offset.min(metrics.history);
    if up { offset.saturating_add(step).min(metrics.history) } else { offset.saturating_sub(step) }
}

pub fn mark_positions(geometry: &Geometry, lines: &[i64], metrics: ScrollMetrics) -> Vec<(f32, i64)> {
    let total = (metrics.history + metrics.rows) as f32;
    if total <= 0.0 {
        return Vec::new();
    }
    let mut sorted: Vec<i64> = lines.iter().copied().filter(|line| *line >= 0).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut out: Vec<(f32, i64)> = Vec::new();
    for line in sorted {
        let y = geometry.track.y + geometry.track.h * (line as f32 + 0.5) / total;
        if !finite(y) || y < geometry.track.y || y > geometry.track.bottom() {
            continue;
        }
        if out.last().is_some_and(|(last, _)| y - last < MARK_MERGE_PX) {
            continue;
        }
        out.push((y, line));
    }
    out
}

pub fn hit_test(geometry: &Geometry, marks: &[(f32, i64)], x: f32, y: f32, scale: f32) -> Option<Hit> {
    if !geometry.zone.contains(x, y) {
        return None;
    }
    if y >= geometry.thumb.y && y < geometry.thumb.bottom() {
        return Some(Hit::Thumb);
    }
    let reach = MARK_HIT_PX * if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let nearest = marks
        .iter()
        .filter(|(mark_y, _)| (mark_y - y).abs() <= reach)
        .min_by(|a, b| (a.0 - y).abs().total_cmp(&(b.0 - y).abs()));
    if let Some((_, line)) = nearest {
        return Some(Hit::Mark(*line));
    }
    Some(if y < geometry.thumb.y { Hit::TrackAbove } else { Hit::TrackBelow })
}

pub fn in_end_zone(geometry: &Geometry, y: f32, scale: f32) -> bool {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    y >= geometry.track.bottom() - END_ZONE_PX * scale && y <= geometry.zone.bottom()
}

pub fn mark_target_offset(line: i64, metrics: ScrollMetrics) -> usize {
    let history = metrics.history as i64;
    (history - line).clamp(0, history) as usize
}

pub fn alpha(
    mode: ScrollbarMode,
    metrics: ScrollMetrics,
    alt_screen: bool,
    hover: bool,
    dragging: bool,
    idle: Option<Duration>,
) -> f32 {
    if !drawable(mode, metrics, alt_screen) {
        return 0.0;
    }
    if mode == ScrollbarMode::Always || hover || dragging {
        return 1.0;
    }
    match idle {
        None => 0.0,
        Some(elapsed) if elapsed < HOLD => 1.0,
        Some(elapsed) if elapsed < HOLD + FADE => {
            1.0 - (elapsed - HOLD).as_secs_f32() / FADE.as_secs_f32()
        }
        Some(_) => 0.0,
    }
}

pub fn captures_mouse(mode: ScrollbarMode, metrics: ScrollMetrics, alt_screen: bool, in_zone: bool) -> bool {
    in_zone && drawable(mode, metrics, alt_screen)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub track: (Rgb, f32),
    pub thumb: (Rgb, f32),
    pub mark: (Rgb, f32),
}

pub fn thumb_alpha(hot: bool, dragging: bool) -> f32 {
    if dragging {
        0.80
    } else if hot {
        0.60
    } else {
        0.40
    }
}

pub fn paint(fg: Rgb, accent: Rgb, hot: bool, dragging: bool, fade: f32) -> Paint {
    let fade = fade.clamp(0.0, 1.0);
    let track = if hot || dragging { 0.12 } else { 0.07 };
    Paint {
        track: (fg, track * fade),
        thumb: (fg, thumb_alpha(hot, dragging) * fade),
        mark: (accent, 0.90 * fade),
    }
}

pub fn effective_thumb_color(bg: Rgb, fg: Rgb, hot: bool, dragging: bool) -> Rgb {
    blend(bg, fg, thumb_alpha(hot, dragging))
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Repeat {
    up: bool,
    pointer_y: f32,
    next_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signature {
    pub fade_step: u8,
    pub history: usize,
    pub offset: usize,
    pub rows: usize,
    pub hot: bool,
    pub dragging: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ScrollbarState {
    last_activity: Option<Instant>,
    last_offset: Option<usize>,
    hover: bool,
    grab: Option<f32>,
    repeat: Option<Repeat>,
    last_end_click: Option<Instant>,
    signature: Option<Signature>,
}

impl ScrollbarState {
    pub fn hover(&self) -> bool {
        self.hover
    }

    pub fn dragging(&self) -> bool {
        self.grab.is_some()
    }

    pub fn grab(&self) -> Option<f32> {
        self.grab
    }

    pub fn active_gesture(&self) -> bool {
        self.grab.is_some() || self.repeat.is_some()
    }

    pub fn idle(&self, now: Instant) -> Option<Duration> {
        self.last_activity.map(|at| now.saturating_duration_since(at))
    }

    pub fn touch(&mut self, now: Instant) {
        self.last_activity = Some(now);
    }

    pub fn observe_offset(&mut self, offset: usize, now: Instant) {
        if let Some(previous) = self.last_offset
            && previous != offset
        {
            self.last_activity = Some(now);
        }
        self.last_offset = Some(offset);
    }

    pub fn set_hover(&mut self, hover: bool, now: Instant) -> bool {
        if self.hover == hover {
            return false;
        }
        self.hover = hover;
        if !hover {
            self.last_activity = Some(now);
        }
        true
    }

    pub fn begin_drag(&mut self, grab: f32) {
        self.grab = Some(grab);
        self.repeat = None;
    }

    pub fn end_drag(&mut self, now: Instant) {
        if self.grab.take().is_some() {
            self.last_activity = Some(now);
        }
    }

    pub fn begin_repeat(&mut self, up: bool, pointer_y: f32, now: Instant) {
        self.repeat = Some(Repeat { up, pointer_y, next_at: now + REPEAT_DELAY });
    }

    pub fn move_repeat(&mut self, pointer_y: f32) {
        if let Some(repeat) = self.repeat.as_mut() {
            repeat.pointer_y = pointer_y;
        }
    }

    pub fn end_repeat(&mut self) {
        self.repeat = None;
    }

    pub fn repeating(&self) -> bool {
        self.repeat.is_some()
    }

    pub fn repeat_step(&mut self, now: Instant, geometry: &Geometry, metrics: ScrollMetrics) -> Option<usize> {
        let repeat = self.repeat?;
        if now < repeat.next_at {
            return None;
        }
        let reached = if repeat.up {
            repeat.pointer_y >= geometry.thumb.y
        } else {
            repeat.pointer_y < geometry.thumb.bottom()
        };
        let exhausted = if repeat.up { metrics.offset >= metrics.history } else { metrics.offset == 0 };
        if reached || exhausted {
            self.repeat = None;
            return None;
        }
        self.repeat = Some(Repeat { next_at: now + REPEAT_INTERVAL, ..repeat });
        self.last_activity = Some(now);
        Some(page_target(metrics, repeat.up))
    }

    pub fn register_end_click(&mut self, now: Instant) -> bool {
        let double = self
            .last_end_click
            .is_some_and(|previous| now.saturating_duration_since(previous) <= DOUBLE_CLICK);
        self.last_end_click = if double { None } else { Some(now) };
        double
    }

    pub fn changed(&mut self, signature: Signature) -> bool {
        if self.signature == Some(signature) {
            return false;
        }
        self.signature = Some(signature);
        true
    }

    pub fn signature(
        &self,
        mode: ScrollbarMode,
        metrics: ScrollMetrics,
        alt_screen: bool,
        now: Instant,
    ) -> Signature {
        let visible = alpha(mode, metrics, alt_screen, self.hover, self.dragging(), self.idle(now));
        Signature {
            fade_step: (visible * 20.0).round() as u8,
            history: if visible > 0.0 { metrics.history } else { 0 },
            offset: if visible > 0.0 { metrics.offset } else { 0 },
            rows: metrics.rows,
            hot: self.hover,
            dragging: self.dragging(),
        }
    }

    pub fn next_wake(
        &self,
        mode: ScrollbarMode,
        metrics: ScrollMetrics,
        alt_screen: bool,
        now: Instant,
    ) -> Option<Duration> {
        if let Some(repeat) = self.repeat {
            return Some(repeat.next_at.saturating_duration_since(now).min(REPEAT_INTERVAL));
        }
        if mode != ScrollbarMode::Auto || !drawable(mode, metrics, alt_screen) || self.hover || self.dragging() {
            return None;
        }
        let elapsed = self.idle(now)?;
        if elapsed < HOLD {
            Some(HOLD - elapsed)
        } else if elapsed < HOLD + FADE {
            Some(FADE_STEP)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScrollbarDraw {
    pub geometry: Geometry,
    pub marks: Vec<f32>,
    pub hot: bool,
    pub dragging: bool,
    pub fade: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::contrast_ratio;

    fn m(history: usize, offset: usize, rows: usize) -> ScrollMetrics {
        ScrollMetrics { history, offset, rows }
    }

    fn content() -> Rect {
        Rect::new(100.0, 50.0, 600.0, 400.0)
    }

    fn geo(metrics: ScrollMetrics) -> Geometry {
        geometry(content(), metrics, false, 1.0).unwrap()
    }

    #[test]
    fn no_history_or_no_rows_gives_no_geometry() {
        assert!(geometry(content(), m(0, 0, 24), false, 1.0).is_none());
        assert!(geometry(content(), m(100, 0, 0), false, 1.0).is_none());
    }

    #[test]
    fn degenerate_rectangles_never_panic() {
        assert!(geometry(Rect::new(0.0, 0.0, 0.0, 0.0), m(100, 5, 24), false, 1.0).is_none());
        assert!(geometry(Rect::new(0.0, 0.0, 5.0, 400.0), m(100, 5, 24), false, 1.0).is_none());
        assert!(geometry(Rect::new(0.0, 0.0, 600.0, 3.0), m(100, 5, 24), false, 1.0).is_none());
        assert!(geometry(Rect::new(f32::NAN, 0.0, 600.0, 400.0), m(100, 5, 24), false, 1.0).is_none());
        assert!(geometry(content(), m(100, 5, 24), false, f32::NAN).is_some());
        assert!(geometry(content(), m(100, 5, 24), false, -3.0).is_some());
    }

    #[test]
    fn track_is_an_inset_strip_on_the_right_edge() {
        let g = geo(m(100, 0, 24));
        assert_eq!(g.track.w, WIDTH_PX);
        assert_eq!(g.track.right(), 700.0 - EDGE_MARGIN_PX);
        assert_eq!(g.track.y, 50.0 + EDGE_MARGIN_PX);
        assert_eq!(g.track.h, 400.0 - 2.0 * EDGE_MARGIN_PX);
        assert_eq!(g.zone.w, CAPTURE_PX);
        assert_eq!(g.zone.right(), 700.0);
    }

    #[test]
    fn hot_width_grows_and_keeps_the_right_edge() {
        let cold = geo(m(100, 0, 24));
        let hot = geometry(content(), m(100, 0, 24), true, 1.0).unwrap();
        assert_eq!(hot.track.w, HOT_WIDTH_PX);
        assert_eq!(hot.track.right(), cold.track.right());
    }

    #[test]
    fn scale_multiplies_widths_and_minimum_thumb() {
        let g = geometry(content(), m(100_000, 0, 24), false, 2.0).unwrap();
        assert_eq!(g.track.w, WIDTH_PX * 2.0);
        assert_eq!(g.thumb.h, MIN_THUMB_PX * 2.0);
    }

    #[test]
    fn at_the_bottom_the_thumb_rests_on_the_track_end_and_at_the_top_on_its_start() {
        let bottom = geo(m(100, 0, 24));
        assert!((bottom.thumb.bottom() - bottom.track.bottom()).abs() < 0.01);
        let top = geo(m(100, 100, 24));
        assert!((top.thumb.y - top.track.y).abs() < 0.01);
    }

    #[test]
    fn thumb_length_is_proportional_to_the_visible_share() {
        let g = geo(m(76, 0, 24));
        assert!((g.thumb.h - g.track.h * 0.24).abs() < 0.01);
    }

    #[test]
    fn thumb_never_goes_below_the_minimum_even_with_a_huge_history() {
        let g = geo(m(100_000, 50_000, 24));
        assert_eq!(g.thumb.h, MIN_THUMB_PX);
        assert!(g.thumb.y >= g.track.y && g.thumb.bottom() <= g.track.bottom() + 0.01);
    }

    #[test]
    fn rows_larger_than_history_still_leave_travel() {
        let g = geo(m(2, 1, 200));
        assert!(g.thumb.h <= g.track.h);
        assert!(g.thumb.y >= g.track.y);
        assert!(g.thumb.bottom() <= g.track.bottom() + 0.01);
    }

    #[test]
    fn a_track_shorter_than_the_minimum_thumb_fills_it() {
        let small = Rect::new(0.0, 0.0, 200.0, 20.0);
        let g = geometry(small, m(100, 10, 24), false, 1.0).unwrap();
        assert_eq!(g.thumb.h, g.track.h);
        assert_eq!(offset_for_thumb_top(&g, g.track.y, 100), 0);
    }

    #[test]
    fn an_offset_past_the_history_is_clamped() {
        let g = geo(m(100, 9999, 24));
        assert!((g.thumb.y - g.track.y).abs() < 0.01);
    }

    #[test]
    fn mapping_round_trips_for_every_offset_of_a_small_history() {
        for history in [1usize, 2, 10, 99, 400] {
            for offset in 0..=history {
                let g = geo(m(history, offset, 24));
                let back = offset_for_thumb_top(&g, g.thumb.y, history);
                let tolerance = (history as f32 / (g.track.h - g.thumb.h).max(1.0)).ceil() as usize;
                assert!(back.abs_diff(offset) <= tolerance, "history {history} offset {offset} back {back}");
            }
        }
    }

    #[test]
    fn dragging_covers_the_whole_range_of_a_100k_history() {
        let metrics = m(100_000, 0, 40);
        let g = geo(metrics);
        assert_eq!(offset_for_thumb_top(&g, g.track.y, 100_000), 100_000);
        assert_eq!(offset_for_thumb_top(&g, g.track.bottom() - g.thumb.h, 100_000), 0);
        assert_eq!(offset_for_thumb_top(&g, g.track.y - 500.0, 100_000), 100_000);
        assert_eq!(offset_for_thumb_top(&g, g.track.bottom() + 500.0, 100_000), 0);
    }

    #[test]
    fn one_pixel_of_drag_moves_a_bounded_and_monotonic_amount() {
        let metrics = m(100_000, 0, 40);
        let g = geo(metrics);
        let travel = g.track.h - g.thumb.h;
        let per_pixel = 100_000.0 / f64::from(travel);
        let mut previous = offset_for_thumb_top(&g, g.track.y, 100_000);
        let mut y = g.track.y;
        while y < g.track.bottom() - g.thumb.h {
            y += 1.0;
            let next = offset_for_thumb_top(&g, y, 100_000);
            assert!(next <= previous, "offset must decrease as the thumb goes down");
            assert!((previous - next) as f64 <= per_pixel + 1.0, "step {} exceeds {per_pixel}", previous - next);
            previous = next;
        }
    }

    #[test]
    fn dragging_keeps_the_grab_point_under_the_pointer() {
        let metrics = m(1000, 500, 24);
        let g = geo(metrics);
        let pointer = g.thumb.y + 7.0;
        let grab = grab_point(&g, pointer);
        assert_eq!(grab, 7.0);
        assert_eq!(drag_offset(&g, pointer, grab, 1000), 500);
        let moved = drag_offset(&g, pointer + 20.0, grab, 1000);
        assert!(moved < 500);
        let expected = offset_for_thumb_top(&g, g.thumb.y + 20.0, 1000);
        assert_eq!(moved, expected);
    }

    #[test]
    fn grab_point_is_clamped_inside_the_thumb() {
        let g = geo(m(1000, 500, 24));
        assert_eq!(grab_point(&g, g.thumb.y - 50.0), 0.0);
        assert_eq!(grab_point(&g, g.thumb.bottom() + 50.0), g.thumb.h);
    }

    #[test]
    fn page_click_moves_one_page_minus_a_line_and_clamps() {
        assert_eq!(page_target(m(100, 10, 24), true), 33);
        assert_eq!(page_target(m(100, 30, 24), false), 7);
        assert_eq!(page_target(m(100, 90, 24), true), 100);
        assert_eq!(page_target(m(100, 5, 24), false), 0);
        assert_eq!(page_target(m(100, 0, 1), true), 1);
        assert_eq!(page_target(m(100, 0, 0), true), 1);
    }

    #[test]
    fn hit_test_classifies_thumb_and_track_regions() {
        let g = geo(m(100, 50, 24));
        let x = g.zone.x + 3.0;
        assert_eq!(hit_test(&g, &[], x, g.thumb.y + 1.0, 1.0), Some(Hit::Thumb));
        assert_eq!(hit_test(&g, &[], x, g.thumb.y - 1.0, 1.0), Some(Hit::TrackAbove));
        assert_eq!(hit_test(&g, &[], x, g.thumb.bottom() + 1.0, 1.0), Some(Hit::TrackBelow));
        assert_eq!(hit_test(&g, &[], g.zone.x - 1.0, g.thumb.y + 1.0, 1.0), None);
        assert_eq!(hit_test(&g, &[], x, g.zone.y - 1.0, 1.0), None);
    }

    #[test]
    fn the_capture_zone_is_wider_than_the_drawn_bar() {
        let g = geo(m(100, 50, 24));
        assert!(g.zone.w > g.track.w);
        assert!(g.zone.x < g.track.x);
        assert!(hit_test(&g, &[], g.zone.x + 0.5, g.thumb.y + 1.0, 1.0).is_some());
    }

    #[test]
    fn marks_sit_proportionally_dedupe_and_jump_to_their_prompt() {
        let metrics = m(1000, 500, 24);
        let g = geo(metrics);
        let marks = mark_positions(&g, &[0, 1, 500, 1023, -4, 5000], metrics);
        assert_eq!(marks.len(), 3);
        assert!(marks.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(marks.iter().all(|(y, _)| *y >= g.track.y && *y <= g.track.bottom()));
        let (mark_y, line) = marks[1];
        assert_eq!(line, 500);
        let x = g.zone.x + 2.0;
        assert_eq!(hit_test(&g, &marks, x, mark_y + 2.0, 1.0).map(|hit| matches!(hit, Hit::Mark(500) | Hit::Thumb)), Some(true));
        assert_eq!(mark_target_offset(500, metrics), 500);
        assert_eq!(mark_target_offset(0, metrics), 1000);
        assert_eq!(mark_target_offset(5000, metrics), 0);
    }

    #[test]
    fn a_mark_away_from_the_thumb_is_hit_before_the_plain_track() {
        let metrics = m(1000, 0, 24);
        let g = geo(metrics);
        let marks = mark_positions(&g, &[100], metrics);
        let (y, _) = marks[0];
        let x = g.zone.x + 2.0;
        assert_eq!(hit_test(&g, &marks, x, y + 1.0, 1.0), Some(Hit::Mark(100)));
        assert_eq!(hit_test(&g, &marks, x, y + 30.0, 1.0), Some(Hit::TrackAbove));
    }

    #[test]
    fn end_zone_is_the_bottom_of_the_track() {
        let g = geo(m(100, 50, 24));
        assert!(in_end_zone(&g, g.track.bottom() - 2.0, 1.0));
        assert!(!in_end_zone(&g, g.track.y + 10.0, 1.0));
    }

    #[test]
    fn visibility_by_mode() {
        let with = m(50, 0, 24);
        let none = m(0, 0, 24);
        let idle = Some(Duration::from_secs(60));
        assert_eq!(alpha(ScrollbarMode::Never, with, false, true, true, Some(Duration::ZERO)), 0.0);
        assert_eq!(alpha(ScrollbarMode::Always, with, false, false, false, None), 1.0);
        assert_eq!(alpha(ScrollbarMode::Always, none, false, false, false, None), 0.0);
        assert_eq!(alpha(ScrollbarMode::Always, with, true, false, false, None), 0.0);
        assert_eq!(alpha(ScrollbarMode::Auto, with, false, false, false, None), 0.0);
        assert_eq!(alpha(ScrollbarMode::Auto, with, false, false, false, idle), 0.0);
        assert_eq!(alpha(ScrollbarMode::Auto, with, false, true, false, idle), 1.0);
        assert_eq!(alpha(ScrollbarMode::Auto, with, false, false, true, idle), 1.0);
        assert_eq!(alpha(ScrollbarMode::Auto, none, false, true, true, idle), 0.0);
        assert_eq!(alpha(ScrollbarMode::Auto, with, true, true, true, idle), 0.0);
    }

    #[test]
    fn auto_holds_then_fades_then_hides() {
        let with = m(50, 5, 24);
        let at = |ms: u64| alpha(ScrollbarMode::Auto, with, false, false, false, Some(Duration::from_millis(ms)));
        assert_eq!(at(0), 1.0);
        assert_eq!(at(1199), 1.0);
        let mid = at(1350);
        assert!(mid > 0.0 && mid < 1.0);
        assert!(at(1400) < mid);
        assert_eq!(at(1500), 0.0);
        assert_eq!(at(10_000), 0.0);
    }

    #[test]
    fn mouse_is_captured_only_inside_the_zone_of_a_drawable_bar() {
        let with = m(50, 0, 24);
        assert!(captures_mouse(ScrollbarMode::Auto, with, false, true));
        assert!(captures_mouse(ScrollbarMode::Always, with, false, true));
        assert!(!captures_mouse(ScrollbarMode::Never, with, false, true));
        assert!(!captures_mouse(ScrollbarMode::Auto, with, true, true));
        assert!(!captures_mouse(ScrollbarMode::Auto, m(0, 0, 24), false, true));
        assert!(!captures_mouse(ScrollbarMode::Auto, with, false, false));
    }

    #[test]
    fn scrolling_touches_the_activity_timer_but_the_first_observation_does_not() {
        let now = Instant::now();
        let mut state = ScrollbarState::default();
        state.observe_offset(0, now);
        assert_eq!(state.idle(now), None);
        state.observe_offset(0, now);
        assert_eq!(state.idle(now), None);
        state.observe_offset(4, now);
        assert_eq!(state.idle(now + Duration::from_millis(100)), Some(Duration::from_millis(100)));
    }

    #[test]
    fn leaving_the_zone_restarts_the_fade_timer() {
        let now = Instant::now();
        let mut state = ScrollbarState::default();
        assert!(state.set_hover(true, now));
        assert!(!state.set_hover(true, now));
        assert!(state.set_hover(false, now));
        assert_eq!(state.idle(now), Some(Duration::ZERO));
    }

    #[test]
    fn dragging_blocks_the_repeat_and_end_drag_restarts_the_timer() {
        let now = Instant::now();
        let mut state = ScrollbarState::default();
        state.begin_repeat(true, 10.0, now);
        state.begin_drag(3.0);
        assert!(!state.repeating());
        assert_eq!(state.grab(), Some(3.0));
        assert!(state.dragging());
        state.end_drag(now);
        assert!(!state.dragging());
        assert_eq!(state.idle(now), Some(Duration::ZERO));
    }

    #[test]
    fn repeat_waits_for_the_delay_then_steps_at_the_interval_until_the_thumb_arrives() {
        let now = Instant::now();
        let metrics = m(1000, 0, 24);
        let g = geo(metrics);
        let mut state = ScrollbarState::default();
        state.begin_repeat(true, g.track.y + 5.0, now);
        assert_eq!(state.repeat_step(now + Duration::from_millis(100), &g, metrics), None);
        assert_eq!(state.repeat_step(now + REPEAT_DELAY, &g, metrics), Some(23));
        assert_eq!(state.repeat_step(now + REPEAT_DELAY + Duration::from_millis(10), &g, metrics), None);
        assert_eq!(state.repeat_step(now + REPEAT_DELAY + REPEAT_INTERVAL, &g, metrics), Some(23));
        let arrived = geo(m(1000, 990, 24));
        assert_eq!(state.repeat_step(now + REPEAT_DELAY + REPEAT_INTERVAL * 2, &arrived, m(1000, 990, 24)), None);
        assert!(!state.repeating());
    }

    #[test]
    fn repeat_stops_at_the_ends_of_the_history() {
        let now = Instant::now();
        let metrics = m(100, 100, 24);
        let g = geo(metrics);
        let mut state = ScrollbarState::default();
        state.begin_repeat(true, g.track.y - 1.0, now);
        assert_eq!(state.repeat_step(now + REPEAT_DELAY, &g, metrics), None);
        assert!(!state.repeating());
        let down = m(100, 0, 24);
        let gd = geo(down);
        state.begin_repeat(false, gd.track.bottom(), now);
        assert_eq!(state.repeat_step(now + REPEAT_DELAY, &gd, down), None);
    }

    #[test]
    fn repeat_toward_the_bottom_pages_down() {
        let now = Instant::now();
        let metrics = m(1000, 500, 24);
        let g = geo(metrics);
        let mut state = ScrollbarState::default();
        state.begin_repeat(false, g.track.bottom() - 1.0, now);
        assert_eq!(state.repeat_step(now + REPEAT_DELAY, &g, metrics), Some(477));
    }

    #[test]
    fn double_click_in_the_end_zone_is_detected_within_the_window_only() {
        let now = Instant::now();
        let mut state = ScrollbarState::default();
        assert!(!state.register_end_click(now));
        assert!(state.register_end_click(now + Duration::from_millis(200)));
        assert!(!state.register_end_click(now + Duration::from_millis(300)));
        assert!(!state.register_end_click(now + Duration::from_millis(900)));
    }

    #[test]
    fn signature_changes_only_when_something_visible_changes() {
        let now = Instant::now();
        let metrics = m(50, 5, 24);
        let mut state = ScrollbarState::default();
        let a = state.signature(ScrollbarMode::Auto, metrics, false, now);
        assert!(state.changed(a));
        assert!(!state.changed(state.signature(ScrollbarMode::Auto, metrics, false, now)));
        state.touch(now);
        assert!(state.changed(state.signature(ScrollbarMode::Auto, metrics, false, now)));
        assert!(!state.changed(state.signature(ScrollbarMode::Auto, metrics, false, now + Duration::from_millis(50))));
        assert!(state.changed(state.signature(ScrollbarMode::Auto, metrics, false, now + Duration::from_millis(1400))));
        assert!(state.changed(state.signature(ScrollbarMode::Auto, metrics, false, now + Duration::from_secs(5))));
        assert!(!state.changed(state.signature(ScrollbarMode::Auto, m(60, 7, 24), false, now + Duration::from_secs(6))));
    }

    #[test]
    fn next_wake_tracks_hold_fade_and_repeat() {
        let now = Instant::now();
        let metrics = m(50, 5, 24);
        let mut state = ScrollbarState::default();
        assert_eq!(state.next_wake(ScrollbarMode::Auto, metrics, false, now), None);
        state.touch(now);
        assert_eq!(state.next_wake(ScrollbarMode::Auto, metrics, false, now), Some(HOLD));
        assert_eq!(
            state.next_wake(ScrollbarMode::Auto, metrics, false, now + HOLD + Duration::from_millis(10)),
            Some(FADE_STEP)
        );
        assert_eq!(state.next_wake(ScrollbarMode::Auto, metrics, false, now + HOLD + FADE), None);
        assert_eq!(state.next_wake(ScrollbarMode::Always, metrics, false, now), None);
        assert_eq!(state.next_wake(ScrollbarMode::Never, metrics, false, now), None);
        state.begin_repeat(true, 0.0, now);
        assert!(state.next_wake(ScrollbarMode::Always, metrics, false, now).is_some());
    }

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    #[test]
    fn thumb_contrasts_with_dark_and_light_backgrounds_and_grows_with_interaction() {
        let themes = [
            (rgb(0, 0, 0), rgb(0xd3, 0xd7, 0xcf)),
            (rgb(0x1e, 0x1e, 0x2e), rgb(0xcd, 0xd6, 0xf4)),
            (rgb(0x28, 0x2c, 0x34), rgb(0xab, 0xb2, 0xbf)),
            (rgb(255, 255, 255), rgb(0x24, 0x29, 0x2e)),
            (rgb(0xfd, 0xf6, 0xe3), rgb(0x65, 0x7b, 0x83)),
        ];
        for (bg, fg) in themes {
            let tokens = crate::tokens::UiTokens::derive_from(&crate::tokens::ThemeInputs {
                background: bg,
                foreground: fg,
                focus: rgb(80, 140, 250),
                red: rgb(224, 108, 117),
                green: rgb(152, 195, 121),
                yellow: rgb(229, 192, 123),
                blue: rgb(97, 175, 239),
                accent_override: None,
            });
            let fg = tokens.text2;
            let idle = contrast_ratio(bg, effective_thumb_color(bg, fg, false, false));
            let hot = contrast_ratio(bg, effective_thumb_color(bg, fg, true, false));
            let drag = contrast_ratio(bg, effective_thumb_color(bg, fg, true, true));
            assert!(idle >= 1.7, "idle {idle} for {bg:?}");
            assert!(hot >= 2.3 && hot > idle, "hot {hot} for {bg:?}");
            assert!(drag >= 3.0 && drag > hot, "drag {drag} for {bg:?}");
        }
    }

    #[test]
    fn paint_alphas_scale_with_the_fade_and_the_track_stays_fainter_than_the_thumb() {
        let fg = rgb(200, 200, 200);
        let accent = rgb(80, 140, 250);
        let full = paint(fg, accent, false, false, 1.0);
        assert!(full.track.1 < full.thumb.1);
        let half = paint(fg, accent, false, false, 0.5);
        assert!((half.thumb.1 - full.thumb.1 / 2.0).abs() < 1e-6);
        let over = paint(fg, accent, true, true, 7.0);
        assert!(over.thumb.1 <= 1.0 && over.thumb.1 > full.thumb.1);
        assert_eq!(paint(fg, accent, true, false, -1.0).thumb.1, 0.0);
    }
}
