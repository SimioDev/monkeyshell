use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LayoutSignature {
    active_tab: usize,
    pane_count: usize,
    zoomed: bool,
    width: u32,
    height: u32,
    title_height_bits: u32,
}

impl App {
    fn layout_signature(&self, width: f32, height: f32) -> LayoutSignature {
        let (pane_count, zoomed) = self
            .tabs
            .get(self.active_tab)
            .map_or((0, false), |tab| (tab.panes.len(), tab.zoomed.is_some()));
        LayoutSignature {
            active_tab: self.active_tab,
            pane_count,
            zoomed,
            width: width as u32,
            height: height as u32,
            title_height_bits: self.pane_title_height().to_bits(),
        }
    }

    pub(crate) fn ensure_layout_current_with_size(&mut self, width: f32, height: f32) {
        let signature = self.layout_signature(width, height);
        if self.layout_signature == Some(signature) {
            return;
        }
        self.layout_signature = Some(signature);
        self.layout_dirty = true;
        self.relayout_active_tab(width, height);
    }

    pub(crate) fn ensure_layout_current(&mut self) {
        if let Some(window) = self.window.as_ref() {
            let size = window.inner_size();
            self.ensure_layout_current_with_size(size.width as f32, size.height as f32);
        }
    }

    pub(crate) fn cancel_pointer_drags(&mut self) -> bool {
        let had_drag = self.divider_drag.take().is_some() | self.title_drag.take().is_some();
        if had_drag && let Some(window) = self.window.as_ref() {
            window.set_cursor(winit::window::CursorIcon::Default);
        }
        had_drag
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use layout::Orientation;

    const W: f32 = 800.0;
    const H: f32 = 600.0;

    #[cfg(unix)]
    fn new_app(tag: &str) -> crate::test_support::TestApp {
        crate::test_support::test_app(tag)
    }

    fn rows_of(app: &App, pane: PaneId) -> u16 {
        app.panes[&pane].rows
    }

    #[cfg(unix)]
    #[test]
    fn closing_a_split_pane_gives_its_space_back_to_the_survivor_on_the_next_sync() {
        let mut app = new_app("reap");
        let first = app.tabs[0].focused;
        app.ensure_layout_current_with_size(W, H);
        let single = rows_of(&app, first);

        app.split_focused(Orientation::Horizontal);
        app.ensure_layout_current_with_size(W, H);
        assert!(rows_of(&app, first) < single);

        let second = app.tabs[0].root.panes()[1];
        app.close_pane(second);
        app.ensure_layout_current_with_size(W, H);
        assert_eq!(rows_of(&app, first), single, "the survivor must fill the window again");
    }

    #[cfg(unix)]
    #[test]
    fn toggling_the_title_bar_option_resizes_every_split_pane() {
        let mut app = new_app("toggle");
        app.split_focused(Orientation::Horizontal);
        app.ensure_layout_current_with_size(W, H);
        let first = app.tabs[0].root.panes()[0];
        let with_title = rows_of(&app, first);

        app.config.features.pane_titlebar = false;
        app.ensure_layout_current_with_size(W, H);

        assert!(rows_of(&app, first) > with_title);
    }

    #[cfg(unix)]
    #[test]
    fn a_background_tab_is_resized_when_it_becomes_active() {
        let mut app = new_app("tabs");
        app.new_tab();
        app.active_tab = 1;
        app.ensure_layout_current_with_size(W, H);
        let second_tab_pane = app.tabs[1].focused;
        app.active_tab = 0;
        app.ensure_layout_current_with_size(W, H);
        let rows_small = rows_of(&app, second_tab_pane);

        app.ensure_layout_current_with_size(W, H + 200.0);
        app.active_tab = 1;
        app.ensure_layout_current_with_size(W, H + 200.0);

        assert!(rows_of(&app, second_tab_pane) > rows_small, "{} vs {rows_small}", rows_of(&app, second_tab_pane));
    }

    #[cfg(unix)]
    #[test]
    fn syncing_twice_with_nothing_changed_does_not_relayout_again() {
        let mut app = new_app("idempotent");
        app.ensure_layout_current_with_size(W, H);
        app.layout_dirty = false;
        app.ensure_layout_current_with_size(W, H);
        assert!(!app.layout_dirty);
    }

    #[cfg(unix)]
    #[test]
    fn pointer_drags_are_cancelled_together_and_reported() {
        let mut app = new_app("drags");
        app.split_focused(Orientation::Vertical);
        let pane = app.tabs[0].root.panes()[0];
        app.title_drag = Some(pane);
        assert!(app.begin_divider_drag_with_size((W / 2.0) as f64, 300.0, W, H));
        assert!(app.divider_drag.is_some());

        assert!(app.cancel_pointer_drags());
        assert!(app.divider_drag.is_none() && app.title_drag.is_none());
        assert!(!app.cancel_pointer_drags());
    }

    #[cfg(unix)]
    #[test]
    fn splitting_while_a_pane_is_zoomed_unzooms_so_the_new_pane_is_visible_and_focused() {
        let mut app = new_app("zoomsplit");
        let first = app.tabs[0].focused;
        app.tabs[0].zoomed = Some(first);
        app.split_focused(Orientation::Vertical);
        assert_eq!(app.tabs[0].zoomed, None);
        let rects = app.pane_rects_for_active_tab(W, H);
        assert!(rects.contains_key(&app.tabs[0].focused));
    }

    #[cfg(unix)]
    #[test]
    fn closing_the_focused_pane_moves_focus_to_its_previous_neighbour() {
        let mut app = new_app("focusclose");
        app.split_focused(Orientation::Vertical);
        app.split_focused(Orientation::Vertical);
        let order = app.tabs[0].root.panes();
        assert_eq!(order.len(), 3);
        app.tabs[0].focused = order[1];
        app.close_pane(order[1]);
        assert_eq!(app.tabs[0].focused, order[0]);

        let mut app = new_app("focusclose-first");
        app.split_focused(Orientation::Vertical);
        let order = app.tabs[0].root.panes();
        app.tabs[0].focused = order[0];
        app.close_pane(order[0]);
        assert_eq!(app.tabs[0].focused, order[1]);
    }

    #[cfg(unix)]
    #[test]
    fn the_claude_timer_stops_counting_once_the_run_ends() {
        let mut app = new_app("timer");
        app.assistant_started = Some(Instant::now() - std::time::Duration::from_secs(5));
        assert!(app.assistant_elapsed_ms().unwrap() >= 5000);

        app.freeze_assistant_timer();
        let frozen = app.assistant_elapsed_ms().unwrap();
        let frozen_at = Instant::now();
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            frozen_at.elapsed() >= std::time::Duration::from_millis(5)
        });
        assert_eq!(app.assistant_elapsed_ms(), Some(frozen), "a finished answer must not keep ticking");

        app.reset_assistant_stats();
        assert_eq!(app.assistant_elapsed_ms(), None);
    }
}
