use super::*;
use monkeyshell_ui::scrollbar::{self, Geometry, Hit, Rect, ScrollbarDraw};
use monkeyshell_vt::ScrollMetrics;
use serde_json::{Value, json};

pub(crate) struct PaneBar {
    pub(crate) geometry: Geometry,
    pub(crate) metrics: ScrollMetrics,
    pub(crate) marks: Vec<(f32, i64)>,
}

fn rect_json(rect: Rect) -> Value {
    json!({ "x": rect.x, "y": rect.y, "width": rect.w, "height": rect.h })
}

impl App {
    fn scrollbar_blocked(&self) -> bool {
        self.palette_open || self.another_modal_is_open() || self.context_menu.is_some()
    }

    fn scrollbar_scale(&self) -> f32 {
        monkeyshell_renderer::ui_scale(self.chrome_cell_size.1)
    }

    fn scrollbar_window_size(&self) -> Option<(f32, f32)> {
        self.window.as_ref().map(|window| {
            let size = window.inner_size();
            (size.width as f32, size.height as f32)
        })
    }

    pub(crate) fn scrollbar_terminal_rect(&self, pane_id: PaneId, width: f32, height: f32) -> Option<Rect> {
        let rects = self.pane_rects_for_active_tab(width, height);
        let rect = rects.get(&pane_id)?;
        let terminal = pane_titles::terminal_rect_below_title(*rect, self.pane_title_height());
        Some(Rect::new(terminal.x, terminal.y, terminal.width, terminal.height))
    }

    pub(crate) fn pane_bar(&self, pane_id: PaneId, terminal: Rect, hot: bool) -> Option<PaneBar> {
        let pane = self.panes.get(&pane_id)?;
        let metrics = pane.vt.scroll_metrics();
        let mode = self.config.terminal.scrollbar;
        if !scrollbar::drawable(mode, metrics, pane.vt.alt_screen_active()) {
            return None;
        }
        let geometry = scrollbar::geometry(terminal, metrics, hot, self.scrollbar_scale())?;
        let marks = if pane.vt.has_prompt_marks() {
            scrollbar::mark_positions(&geometry, &pane.vt.prompt_lines(), metrics)
        } else {
            Vec::new()
        };
        Some(PaneBar { geometry, metrics, marks })
    }

    fn active_tab_panes(&self) -> Vec<PaneId> {
        self.tabs.get(self.active_tab).map(|tab| tab.panes.clone()).unwrap_or_default()
    }

    pub(crate) fn scrollbar_press(&mut self, x: f64, y: f64) -> bool {
        if self.scrollbar_blocked() || self.config.terminal.scrollbar == monkeyshell_config::ScrollbarMode::Never {
            return false;
        }
        let Some((width, height)) = self.scrollbar_window_size() else {
            return false;
        };
        let rects = self.pane_rects_for_active_tab(width, height);
        let Some(pane_id) = layout::hit_test_pane(&rects, x as f32, y as f32) else {
            return false;
        };
        let Some(terminal) = self.scrollbar_terminal_rect(pane_id, width, height) else {
            return false;
        };
        let Some(bar) = self.pane_bar(pane_id, terminal, true) else {
            return false;
        };
        let scale = self.scrollbar_scale();
        let (px, py) = (x as f32, y as f32);
        let Some(hit) = scrollbar::hit_test(&bar.geometry, &bar.marks, px, py, scale) else {
            return false;
        };
        self.focus_pane_at_with_size(x, y, width, height);
        let now = Instant::now();
        let history = bar.metrics.history;
        let in_end = scrollbar::in_end_zone(&bar.geometry, py, scale);
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return false;
        };
        let state = &mut pane.scrollbar;
        let target = match hit {
            Hit::Thumb => {
                if in_end && state.register_end_click(now) {
                    Some(0)
                } else {
                    state.begin_drag(scrollbar::grab_point(&bar.geometry, py));
                    None
                }
            }
            Hit::TrackAbove | Hit::TrackBelow => {
                let up = hit == Hit::TrackAbove;
                if in_end && state.register_end_click(now) {
                    state.end_repeat();
                    Some(0)
                } else {
                    state.begin_repeat(up, py, now);
                    Some(scrollbar::page_target(bar.metrics, up))
                }
            }
            Hit::Mark(line) => Some(scrollbar::mark_target_offset(line, bar.metrics)),
        };
        if let Some(offset) = target {
            pane.vt.set_scroll_offset(offset.min(history));
        }
        state.touch(now);
        self.scroll_dirty = true;
        true
    }

    pub(crate) fn scrollbar_release(&mut self) -> bool {
        let now = Instant::now();
        let mut consumed = false;
        for pane_id in self.active_tab_panes() {
            if let Some(pane) = self.panes.get_mut(&pane_id)
                && pane.scrollbar.active_gesture()
            {
                pane.scrollbar.end_drag(now);
                pane.scrollbar.end_repeat();
                consumed = true;
            }
        }
        if consumed {
            self.scroll_dirty = true;
        }
        consumed
    }

    pub(crate) fn scrollbar_motion(&mut self, x: f64, y: f64) -> bool {
        let Some((width, height)) = self.scrollbar_window_size() else {
            return false;
        };
        let now = Instant::now();
        let mut gesture = false;
        for pane_id in self.active_tab_panes() {
            let Some(pane) = self.panes.get(&pane_id) else {
                continue;
            };
            if !pane.scrollbar.active_gesture() {
                continue;
            }
            gesture = true;
            let grab = pane.scrollbar.grab();
            let Some(terminal) = self.scrollbar_terminal_rect(pane_id, width, height) else {
                continue;
            };
            let bar = self.pane_bar(pane_id, terminal, true);
            let Some(pane) = self.panes.get_mut(&pane_id) else {
                continue;
            };
            pane.scrollbar.move_repeat(y as f32);
            if let (Some(grab), Some(bar)) = (grab, bar) {
                let offset = scrollbar::drag_offset(&bar.geometry, y as f32, grab, bar.metrics.history);
                if offset != bar.metrics.offset {
                    pane.vt.set_scroll_offset(offset);
                    pane.scrollbar.touch(now);
                    self.scroll_dirty = true;
                }
            }
        }
        if gesture {
            return true;
        }
        self.scrollbar_update_hover(x, y, width, height, now);
        false
    }

    fn scrollbar_update_hover(&mut self, x: f64, y: f64, width: f32, height: f32, now: Instant) {
        let blocked = self.scrollbar_blocked()
            || self.divider_drag.is_some()
            || self.title_drag.is_some()
            || self.panes.values().any(|pane| pane.mouse_button_down);
        let rects = self.pane_rects_for_active_tab(width, height);
        let under = if blocked { None } else { layout::hit_test_pane(&rects, x as f32, y as f32) };
        let mut changed = false;
        for pane_id in self.active_tab_panes() {
            let inside = under == Some(pane_id)
                && self
                    .scrollbar_terminal_rect(pane_id, width, height)
                    .and_then(|terminal| self.pane_bar(pane_id, terminal, true))
                    .is_some_and(|bar| bar.geometry.zone.contains(x as f32, y as f32));
            if let Some(pane) = self.panes.get_mut(&pane_id) {
                changed |= pane.scrollbar.set_hover(inside, now);
            }
        }
        if changed {
            self.scroll_dirty = true;
        }
    }

    pub(crate) fn scrollbar_clear_hover(&mut self) {
        let now = Instant::now();
        let mut changed = false;
        for pane in self.panes.values_mut() {
            changed |= pane.scrollbar.set_hover(false, now);
        }
        if changed {
            self.scroll_dirty = true;
        }
    }

    pub(crate) fn tick_scrollbars(&mut self, now: Instant) -> (bool, Option<Duration>) {
        let mode = self.config.terminal.scrollbar;
        let size = self.scrollbar_window_size();
        let mut dirty = false;
        let mut wake: Option<Duration> = None;
        for pane_id in self.active_tab_panes() {
            let step = {
                let Some(pane) = self.panes.get(&pane_id) else {
                    continue;
                };
                if pane.scrollbar.repeating() {
                    let terminal = size.and_then(|(w, h)| self.scrollbar_terminal_rect(pane_id, w, h));
                    terminal.and_then(|terminal| self.pane_bar(pane_id, terminal, true))
                } else {
                    None
                }
            };
            let Some(pane) = self.panes.get_mut(&pane_id) else {
                continue;
            };
            let metrics = pane.vt.scroll_metrics();
            let alt = pane.vt.alt_screen_active();
            if let Some(bar) = step {
                if let Some(offset) = pane.scrollbar.repeat_step(now, &bar.geometry, metrics) {
                    pane.vt.set_scroll_offset(offset);
                }
            } else if pane.scrollbar.repeating() {
                pane.scrollbar.end_repeat();
            }
            let metrics = pane.vt.scroll_metrics();
            pane.scrollbar.observe_offset(metrics.offset, now);
            let signature = pane.scrollbar.signature(mode, metrics, alt, now);
            dirty |= pane.scrollbar.changed(signature);
            if let Some(next) = pane.scrollbar.next_wake(mode, metrics, alt, now) {
                wake = Some(wake.map_or(next, |current| current.min(next)));
            }
        }
        (dirty, wake)
    }

    pub(crate) fn scrollbar_draws(&self, now: Instant) -> Vec<ScrollbarDraw> {
        if self.scrollbar_blocked() {
            return Vec::new();
        }
        let Some((width, height)) = self.scrollbar_window_size() else {
            return Vec::new();
        };
        let mode = self.config.terminal.scrollbar;
        let mut draws = Vec::new();
        for pane_id in self.active_tab_panes() {
            let Some(pane) = self.panes.get(&pane_id) else {
                continue;
            };
            let state = &pane.scrollbar;
            let metrics = pane.vt.scroll_metrics();
            let fade = scrollbar::alpha(
                mode,
                metrics,
                pane.vt.alt_screen_active(),
                state.hover(),
                state.dragging(),
                state.idle(now),
            );
            if fade <= 0.0 {
                continue;
            }
            let hot = state.hover() || state.dragging();
            let Some(terminal) = self.scrollbar_terminal_rect(pane_id, width, height) else {
                continue;
            };
            let Some(bar) = self.pane_bar(pane_id, terminal, hot) else {
                continue;
            };
            draws.push(ScrollbarDraw {
                geometry: bar.geometry,
                marks: bar.marks.iter().map(|(y, _)| *y).collect(),
                hot,
                dragging: state.dragging(),
                fade,
            });
        }
        draws
    }

    pub(crate) fn scrollbar_json(&self, pane_id: PaneId, terminal: Rect, now: Instant) -> Value {
        let Some(pane) = self.panes.get(&pane_id) else {
            return Value::Null;
        };
        let state = &pane.scrollbar;
        let metrics = pane.vt.scroll_metrics();
        let mode = self.config.terminal.scrollbar;
        let alt = pane.vt.alt_screen_active();
        let fade =
            scrollbar::alpha(mode, metrics, alt, state.hover(), state.dragging(), state.idle(now));
        let hot = state.hover() || state.dragging();
        let bar = self.pane_bar(pane_id, terminal, hot);
        json!({
            "mode": match mode {
                monkeyshell_config::ScrollbarMode::Auto => "auto",
                monkeyshell_config::ScrollbarMode::Always => "always",
                monkeyshell_config::ScrollbarMode::Never => "never",
            },
            "history": metrics.history,
            "offset": metrics.offset,
            "visible": fade > 0.0 && !self.scrollbar_blocked() && bar.is_some(),
            "alpha": fade,
            "hover": state.hover(),
            "dragging": state.dragging(),
            "track": bar.as_ref().map(|b| rect_json(b.geometry.track)),
            "thumb": bar.as_ref().map(|b| rect_json(b.geometry.thumb)),
            "zone": bar.as_ref().map(|b| rect_json(b.geometry.zone)),
            "marks": bar.as_ref().map_or(0, |b| b.marks.len()),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::test_support::{test_app, wait_until, test_timeout};
    use monkeyshell_config::ScrollbarMode;
    use monkeyshell_vt::Scroll;
    use std::time::{Duration, Instant};

    fn first_pane_id(app: &crate::app::App) -> crate::layout::PaneId {
        *app.panes.keys().next().unwrap()
    }

    fn fill_history(app: &mut crate::app::App) {
        let id = first_pane_id(app);
        let pane = app.panes.get_mut(&id).unwrap();
        for i in 0..200 {
            pane.vt.feed(format!("line{i}\r\n").as_bytes());
        }
    }

    #[test]
    fn scrolling_makes_the_bar_dirty_then_schedules_the_fade_and_finally_goes_quiet() {
        let mut app = test_app("scrollbar_tick");
        assert!(wait_until(test_timeout(), || !app.panes.is_empty()));
        fill_history(&mut app);
        let id = first_pane_id(&app);
        let now = Instant::now();
        let (_first, _) = app.tick_scrollbars(now);
        app.panes.get_mut(&id).unwrap().vt.scroll(Scroll::Delta(10));
        let (dirty, wake) = app.tick_scrollbars(now);
        assert!(dirty);
        assert_eq!(wake, Some(monkeyshell_ui::scrollbar::HOLD));
        let (dirty, _) = app.tick_scrollbars(now);
        assert!(!dirty);
        let later = now + monkeyshell_ui::scrollbar::HOLD + Duration::from_millis(20);
        let (dirty, wake) = app.tick_scrollbars(later);
        assert!(dirty);
        assert_eq!(wake, Some(monkeyshell_ui::scrollbar::FADE_STEP));
        let gone = now + Duration::from_secs(10);
        let (dirty, wake) = app.tick_scrollbars(gone);
        assert!(dirty);
        assert_eq!(wake, None);
        let (dirty, wake) = app.tick_scrollbars(gone + Duration::from_secs(1));
        assert!(!dirty);
        assert_eq!(wake, None);
    }

    #[test]
    fn never_mode_neither_draws_nor_schedules_anything() {
        let mut app = test_app("scrollbar_never");
        assert!(wait_until(test_timeout(), || !app.panes.is_empty()));
        app.config.terminal.scrollbar = ScrollbarMode::Never;
        fill_history(&mut app);
        let id = first_pane_id(&app);
        let now = Instant::now();
        app.tick_scrollbars(now);
        app.panes.get_mut(&id).unwrap().vt.scroll(Scroll::Delta(10));
        let (_, wake) = app.tick_scrollbars(now);
        assert_eq!(wake, None);
        assert!(app.scrollbar_draws(now).is_empty());
    }

    #[test]
    fn a_press_without_a_window_is_never_captured() {
        let mut app = test_app("scrollbar_press");
        assert!(!app.scrollbar_press(100.0, 100.0));
        assert!(!app.scrollbar_release());
    }
}
