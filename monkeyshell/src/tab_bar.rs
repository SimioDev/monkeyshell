use std::collections::HashMap;

use monkeyshell_renderer::{
    TabHover, distribute_tab_widths, new_tab_button_width_for, tab_bar_lead, tab_close_hit_width,
    tab_max_width, tab_min_width, tab_status_dot_extent, toolbar_rects, toolbar_width, ui_scale,
};
use monkeyshell_vt::AgentStatus;

use crate::layout::PaneId;
use crate::session::{Pane, Tab};

pub(crate) fn tab_bar_height(cell_height: f32) -> f32 {
    monkeyshell_renderer::tab_bar_height(cell_height)
}

pub(crate) fn close_button_width(cell_height: f32) -> f32 {
    tab_close_hit_width(cell_height)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarAction {
    Agents,
    Changes,
    AskAssistant,
    Preferences,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ToolbarButton {
    pub(crate) action: ToolbarAction,
    pub(crate) x: f32,
    pub(crate) width: f32,
}

fn tab_label_width(cell_width: f32, cell_height: f32, label: &str) -> f32 {
    let s = ui_scale(cell_height);
    label.chars().count() as f32 * cell_width + 44.0 * s
}

fn tab_width_with_status(cell_width: f32, cell_height: f32, label: &str, status: Option<AgentStatus>) -> f32 {
    tab_label_width(cell_width, cell_height, label)
        + status.map_or(0.0, |_| tab_status_dot_extent(cell_width, cell_height))
}

pub(crate) fn tab_agent_status(tab: &Tab, panes: &HashMap<PaneId, Pane>) -> Option<AgentStatus> {
    crate::agents::aggregate_status(
        tab.panes.iter().filter_map(|id| panes.get(id)).map(|pane| pane.agent_status()),
    )
}

pub(crate) struct TabBar {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) lead: f32,
    pub(crate) new_tab_button_width: f32,
    pub(crate) close_width: f32,
    pub(crate) labels: Vec<String>,
    pub(crate) widths: Vec<f32>,
    pub(crate) statuses: Vec<Option<AgentStatus>>,
    pub(crate) toolbar: Vec<ToolbarButton>,
}

impl TabBar {
    pub(crate) fn tabs_end(&self) -> f32 {
        self.x + self.lead + self.widths.iter().sum::<f32>()
    }
}

pub(crate) fn tab_label<'a>(tab: &'a Tab, panes: &'a HashMap<PaneId, Pane>) -> &'a str {
    if tab.custom_name {
        return tab.name.as_str();
    }
    panes
        .get(&tab.focused)
        .and_then(|pane| pane.vt.title())
        .unwrap_or(tab.name.as_str())
}

#[cfg(test)]
pub(crate) fn build_tab_bar(
    tabs: &[Tab],
    panes: &HashMap<PaneId, Pane>,
    window_width: f32,
    cell_width: f32,
    cell_height: f32,
) -> TabBar {
    build_tab_bar_with_status(tabs, panes, window_width, cell_width, cell_height, false, &[])
}

pub(crate) fn build_tab_bar_with_status(
    tabs: &[Tab],
    panes: &HashMap<PaneId, Pane>,
    window_width: f32,
    cell_width: f32,
    cell_height: f32,
    indicator: bool,
    toolbar_actions: &[ToolbarAction],
) -> TabBar {
    let statuses: Vec<Option<AgentStatus>> =
        tabs.iter().map(|tab| if indicator { tab_agent_status(tab, panes) } else { None }).collect();
    let labels: Vec<String> = tabs.iter().map(|tab| tab_label(tab, panes).to_string()).collect();
    let lead = tab_bar_lead(cell_height);
    let plus_width = new_tab_button_width_for(cell_height);
    let toolbar_w = toolbar_width(toolbar_actions.len(), cell_height);
    let available_width = (window_width - lead - plus_width - toolbar_w).max(0.0);
    let natural_widths: Vec<f32> = labels
        .iter()
        .zip(&statuses)
        .map(|(label, status)| tab_width_with_status(cell_width, cell_height, label, *status))
        .collect();
    let max_width = tab_max_width(cell_height);
    let widths: Vec<f32> = distribute_tab_widths(available_width, &natural_widths, tab_min_width(cell_height))
        .into_iter()
        .map(|width| width.min(max_width))
        .collect();
    let toolbar = toolbar_rects(window_width, toolbar_actions.len(), cell_height)
        .into_iter()
        .zip(toolbar_actions)
        .map(|((x, width), action)| ToolbarButton { action: *action, x, width })
        .collect();
    TabBar {
        x: 0.0,
        y: 0.0,
        width: window_width,
        height: tab_bar_height(cell_height),
        lead,
        new_tab_button_width: plus_width,
        close_width: close_button_width(cell_height),
        labels,
        widths,
        statuses,
        toolbar,
    }
}

fn finite_point(mouse_x: f64, mouse_y: f64) -> Option<(f32, f32)> {
    let mx = mouse_x as f32;
    let my = mouse_y as f32;
    (mx.is_finite() && my.is_finite()).then_some((mx, my))
}

pub(crate) fn tab_bar_new_tab_button_hit_test(bar: &TabBar, mouse_x: f64, mouse_y: f64) -> bool {
    let Some((mx, my)) = finite_point(mouse_x, mouse_y) else {
        return false;
    };
    let left = bar.tabs_end();
    mx >= left && mx < left + bar.new_tab_button_width && my >= bar.y && my < bar.y + bar.height
}

pub(crate) fn tab_bar_toolbar_hit_test(bar: &TabBar, mouse_x: f64, mouse_y: f64) -> Option<usize> {
    let (mx, my) = finite_point(mouse_x, mouse_y)?;
    if my < bar.y || my >= bar.y + bar.height {
        return None;
    }
    bar.toolbar.iter().position(|button| mx >= button.x && mx < button.x + button.width)
}

pub(crate) fn tab_bar_tab_hit_test(bar: &TabBar, mouse_x: f64, mouse_y: f64) -> Option<usize> {
    let (mx, my) = finite_point(mouse_x, mouse_y)?;
    if my < bar.y || my >= bar.y + bar.height {
        return None;
    }
    let mut cursor = bar.x + bar.lead;
    for (index, width) in bar.widths.iter().enumerate() {
        if mx >= cursor && mx < cursor + width {
            return Some(index);
        }
        cursor += width;
    }
    None
}

pub(crate) fn tab_rect(bar: &TabBar, index: usize) -> Option<crate::layout::PixelRect> {
    let width = *bar.widths.get(index)?;
    let left = bar.x + bar.lead + bar.widths[..index].iter().sum::<f32>();
    Some(crate::layout::PixelRect { x: left, y: bar.y, width, height: bar.height })
}

pub(crate) fn tab_bar_close_button_hit_test(bar: &TabBar, mouse_x: f64, mouse_y: f64) -> Option<usize> {
    let index = tab_bar_tab_hit_test(bar, mouse_x, mouse_y)?;
    let tab_width = bar.widths[index];
    let btn_width = bar.close_width.min(tab_width);
    let rect = tab_rect(bar, index)?;
    let btn_x = rect.x + tab_width - btn_width;
    (mouse_x as f32 >= btn_x).then_some(index)
}

pub(crate) fn tab_bar_hover(bar: &TabBar, mouse_x: f64, mouse_y: f64) -> TabHover {
    if let Some(index) = tab_bar_toolbar_hit_test(bar, mouse_x, mouse_y) {
        return TabHover::Toolbar(index);
    }
    if tab_bar_new_tab_button_hit_test(bar, mouse_x, mouse_y) {
        return TabHover::NewTab;
    }
    if let Some(index) = tab_bar_close_button_hit_test(bar, mouse_x, mouse_y) {
        return TabHover::TabClose(index);
    }
    match tab_bar_tab_hit_test(bar, mouse_x, mouse_y) {
        Some(index) => TabHover::Tab(index),
        None => TabHover::None,
    }
}

#[cfg(test)]
mod tab_bar_tests {
    use super::*;

    fn sample_tab_bar() -> TabBar {
        TabBar {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 36.0,
            lead: 8.0,
            new_tab_button_width: 30.0,
            close_width: 28.0,
            labels: vec!["1".to_string(), "2".to_string()],
            widths: vec![150.0, 150.0],
            statuses: Vec::new(),
            toolbar: vec![
                ToolbarButton { action: ToolbarAction::Agents, x: 340.0, width: 28.0 },
                ToolbarButton { action: ToolbarAction::Preferences, x: 370.0, width: 28.0 },
            ],
        }
    }

    #[test]
    fn tab_rect_follows_the_hit_test_geometry() {
        let bar = sample_tab_bar();
        let first = tab_rect(&bar, 0).unwrap();
        assert_eq!((first.x, first.width, first.height), (8.0, 150.0, 36.0));
        let second = tab_rect(&bar, 1).unwrap();
        assert_eq!(second.x, 158.0);
        assert!(tab_rect(&bar, 2).is_none());
        let mid = second.x + second.width / 2.0;
        assert_eq!(tab_bar_tab_hit_test(&bar, mid as f64, 5.0), Some(1));
    }

    #[test]
    fn build_tab_bar_derives_geometry_from_cell_size_and_tab_names() {
        let pane_id = PaneId::new(0);
        let tabs = vec![Tab::single_pane("1", pane_id), Tab::single_pane("2", pane_id)];
        let panes = HashMap::new();
        let bar = build_tab_bar(&tabs, &panes, 400.0, 10.0, 10.0);
        assert_eq!(bar.width, 400.0);
        assert_eq!(bar.height, tab_bar_height(10.0));
        assert_eq!(bar.height, 36.0);
        assert_eq!(bar.new_tab_button_width, new_tab_button_width_for(10.0));
        assert_eq!(bar.labels, vec!["1".to_string(), "2".to_string()]);
        assert_eq!(bar.widths.len(), bar.labels.len());
        assert!(bar.widths.iter().sum::<f32>() + bar.lead + bar.new_tab_button_width <= bar.width + 0.01);
    }

    #[test]
    fn build_tab_bar_splits_the_available_width_evenly_between_two_comfortable_tabs() {
        let pane_id = PaneId::new(0);
        let long_label = "c".repeat(25);
        let tabs =
            vec![Tab::single_pane(long_label.as_str(), pane_id), Tab::single_pane(long_label.as_str(), pane_id)];
        let panes = HashMap::new();
        let bar = build_tab_bar(&tabs, &panes, 400.0, 10.0, 10.0);
        assert_eq!(bar.widths.len(), 2);
        assert_eq!(bar.widths[0], bar.widths[1]);
        assert_eq!(bar.widths[0], (bar.width - bar.lead - bar.new_tab_button_width) / 2.0);
    }

    #[test]
    fn tabs_are_capped_at_220_px_and_the_plus_button_follows_the_last_tab() {
        let pane_id = PaneId::new(0);
        let tabs = vec![Tab::single_pane("a", pane_id), Tab::single_pane("b", pane_id)];
        let bar = build_tab_bar(&tabs, &HashMap::new(), 4000.0, 10.0, 16.0);
        assert_eq!(bar.widths, vec![220.0, 220.0]);
        assert_eq!(bar.tabs_end(), 8.0 + 440.0);
        assert!(tab_bar_new_tab_button_hit_test(&bar, bar.tabs_end() as f64 + 1.0, 5.0));
        assert!(!tab_bar_new_tab_button_hit_test(&bar, bar.tabs_end() as f64 - 1.0, 5.0));
    }

    #[test]
    fn eight_tabs_fit_in_an_800_px_window_with_the_toolbar_without_covering_the_icons() {
        let pane_id = PaneId::new(0);
        let tabs: Vec<Tab> = (0..8).map(|i| Tab::single_pane(format!("a-long-tab-title-{i}").as_str(), pane_id)).collect();
        let actions = [ToolbarAction::Agents, ToolbarAction::Changes, ToolbarAction::AskAssistant, ToolbarAction::Preferences];
        let bar = build_tab_bar_with_status(&tabs, &HashMap::new(), 800.0, 10.0, 16.0, false, &actions);
        assert!(bar.widths.iter().all(|w| *w >= 72.0 - 0.01), "{:?}", bar.widths);
        assert!(bar.tabs_end() + bar.new_tab_button_width <= bar.toolbar[0].x + 0.01);
        assert_eq!(bar.toolbar.len(), 4);
    }

    #[test]
    fn without_toolbar_actions_the_whole_width_is_for_the_tabs() {
        let pane_id = PaneId::new(0);
        let tabs: Vec<Tab> = (0..8).map(|i| Tab::single_pane(format!("a-long-tab-title-{i}").as_str(), pane_id)).collect();
        let none = build_tab_bar_with_status(&tabs, &HashMap::new(), 800.0, 10.0, 16.0, false, &[]);
        let with = build_tab_bar_with_status(
            &tabs,
            &HashMap::new(),
            800.0,
            10.0,
            16.0,
            false,
            &[ToolbarAction::Agents, ToolbarAction::Changes, ToolbarAction::AskAssistant, ToolbarAction::Preferences],
        );
        assert!(none.widths[0] > with.widths[0]);
        assert!(none.toolbar.is_empty());
    }

    #[test]
    fn toolbar_hit_test_finds_the_icon_under_the_pointer_and_nothing_between_or_below() {
        let bar = sample_tab_bar();
        assert_eq!(tab_bar_toolbar_hit_test(&bar, 350.0, 10.0), Some(0));
        assert_eq!(tab_bar_toolbar_hit_test(&bar, 380.0, 10.0), Some(1));
        assert_eq!(tab_bar_toolbar_hit_test(&bar, 369.0, 10.0), None);
        assert_eq!(tab_bar_toolbar_hit_test(&bar, 350.0, 40.0), None);
        assert_eq!(tab_bar_toolbar_hit_test(&bar, f64::NAN, 10.0), None);
    }

    #[test]
    fn hover_distinguishes_tab_close_plus_and_toolbar() {
        let bar = sample_tab_bar();
        assert_eq!(tab_bar_hover(&bar, 20.0, 10.0), TabHover::Tab(0));
        assert_eq!(tab_bar_hover(&bar, 8.0 + 150.0 - 5.0, 10.0), TabHover::TabClose(0));
        assert_eq!(tab_bar_hover(&bar, 8.0 + 300.0 + 1.0, 10.0), TabHover::NewTab);
        assert_eq!(tab_bar_hover(&bar, 345.0, 10.0), TabHover::Toolbar(0));
        assert_eq!(tab_bar_hover(&bar, 20.0, 50.0), TabHover::None);
        assert_eq!(tab_bar_hover(&bar, 339.0, 10.0), TabHover::None);
    }

    #[test]
    fn new_tab_button_hit_test_finds_clicks_inside_its_rect_only() {
        let bar = sample_tab_bar();
        let left = bar.tabs_end() as f64;
        assert!(tab_bar_new_tab_button_hit_test(&bar, left + 5.0, 5.0));
        assert!(!tab_bar_new_tab_button_hit_test(&bar, left + 35.0, 5.0));
        assert!(!tab_bar_new_tab_button_hit_test(&bar, left + 5.0, 45.0));
    }

    #[test]
    fn new_tab_button_hit_test_never_panics_on_non_finite_input() {
        let bar = sample_tab_bar();
        assert!(!tab_bar_new_tab_button_hit_test(&bar, f64::NAN, f64::NAN));
    }

    #[test]
    fn tab_bar_tab_hit_test_finds_the_tab_after_the_leading_inset() {
        let bar = sample_tab_bar();
        let first_tab_width = bar.widths[0] as f64;
        assert_eq!(tab_bar_tab_hit_test(&bar, bar.lead as f64 + 1.0, 5.0), Some(0));
        assert_eq!(
            tab_bar_tab_hit_test(&bar, bar.lead as f64 + first_tab_width + 1.0, 5.0),
            Some(1)
        );
    }

    #[test]
    fn tab_bar_tab_hit_test_returns_none_outside_the_bar_or_past_the_last_tab() {
        let bar = sample_tab_bar();
        assert_eq!(tab_bar_tab_hit_test(&bar, 15.0, 100.0), None);
        assert_eq!(tab_bar_tab_hit_test(&bar, 390.0, 5.0), None);
        assert_eq!(tab_bar_tab_hit_test(&bar, 3.0, 5.0), None);
    }

    #[test]
    fn close_button_hit_test_finds_the_right_edge_of_the_tab_it_belongs_to() {
        let bar = sample_tab_bar();
        let btn_width = close_button_width(16.0);
        let first_tab_right = bar.lead as f64 + bar.widths[0] as f64;
        assert_eq!(tab_bar_close_button_hit_test(&bar, first_tab_right - btn_width as f64 + 1.0, 5.0), Some(0));
        assert_eq!(tab_bar_close_button_hit_test(&bar, first_tab_right - 1.0, 5.0), Some(0));
    }

    #[test]
    fn close_button_hit_test_returns_none_outside_the_close_button_region() {
        let bar = sample_tab_bar();
        assert_eq!(tab_bar_close_button_hit_test(&bar, bar.lead as f64 + 1.0, 5.0), None);
        assert_eq!(tab_bar_close_button_hit_test(&bar, 15.0, 100.0), None);
    }

    #[cfg(unix)]
    fn app_with_two_tabs(tag: &str) -> crate::test_support::TestApp {
        let mut app = crate::test_support::test_app(tag);
        app.new_tab();
        app
    }

    fn set_status(app: &mut crate::App, tab: usize, status: &[u8]) {
        let pane = app.tabs[tab].focused;
        app.panes.get_mut(&pane).unwrap().vt.feed(status);
    }

    #[cfg(unix)]
    #[test]
    fn a_tab_reports_the_most_urgent_status_among_its_panes() {
        let mut app = app_with_two_tabs("aggregate");
        assert_eq!(tab_agent_status(&app.tabs[0], &app.panes), None);
        set_status(&mut app, 0, b"\x1b]7501;state=working\x07");
        assert_eq!(tab_agent_status(&app.tabs[0], &app.panes), Some(AgentStatus::Working));
        assert_eq!(tab_agent_status(&app.tabs[1], &app.panes), None);
        set_status(&mut app, 1, b"\x1b]7501;state=blocked\x07");
        assert_eq!(tab_agent_status(&app.tabs[1], &app.panes), Some(AgentStatus::Blocked));
    }

    #[test]
    fn a_tab_with_no_known_panes_has_no_status() {
        let tab = Tab::single_pane("x", PaneId::new(999));
        assert_eq!(tab_agent_status(&tab, &HashMap::new()), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_status_dot_reserves_width_only_for_tabs_that_show_one() {
        let mut app = app_with_two_tabs("width");
        set_status(&mut app, 0, b"\x1b]7501;state=working\x07");
        let off = build_tab_bar_with_status(&app.tabs, &app.panes, 300.0, 10.0, 20.0, false, &[]);
        let on = build_tab_bar_with_status(&app.tabs, &app.panes, 300.0, 10.0, 20.0, true, &[]);
        assert_eq!(off.statuses, vec![None, None]);
        assert_eq!(on.statuses, vec![Some(AgentStatus::Working), None]);
        assert!(on.widths[0] > off.widths[0] - 0.01);
        let wide_off = build_tab_bar_with_status(&app.tabs, &app.panes, 4000.0, 10.0, 20.0, false, &[]);
        let wide_on = build_tab_bar_with_status(&app.tabs, &app.panes, 4000.0, 10.0, 20.0, true, &[]);
        let natural_off = tab_label_width(10.0, 20.0, &wide_off.labels[0]);
        let natural_on = tab_width_with_status(10.0, 20.0, &wide_on.labels[0], Some(AgentStatus::Working));
        assert!(natural_on > natural_off);
        assert!((wide_on.widths.iter().sum::<f32>() - wide_off.widths.iter().sum::<f32>()).abs() < 0.01);
    }
}
