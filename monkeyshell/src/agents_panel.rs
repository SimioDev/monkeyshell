use std::time::Instant;

use monkeyshell_vt::AgentStatus;

use crate::agents::{
    AgentRow, PaneSnapshot, build_agent_rows, count_by_status, refresh_due, selected_index, status_label_for, step_selection,
};
use crate::app::App;
use crate::layout::PaneId;

fn status_color(status: AgentStatus) -> egui::Color32 {
    let rgb = monkeyshell_renderer::agent_status_color(status);
    egui::Color32::from_rgb(rgb.r, rgb.g, rgb.b)
}

impl App {
    pub(crate) fn agent_snapshots(&self) -> Vec<PaneSnapshot> {
        let mut snapshots = Vec::new();
        for (tab_index, tab) in self.tabs.iter().enumerate() {
            let tab_name = crate::tab_bar::tab_label(tab, &self.panes).to_string();
            for id in &tab.panes {
                let Some(pane) = self.panes.get(id) else {
                    continue;
                };
                snapshots.push(PaneSnapshot {
                    tab_index,
                    tab_name: tab_name.clone(),
                    pane: *id,
                    title: pane.custom_title.clone().unwrap_or_else(|| crate::pane_titles::pane_automatic_title(pane)),
                    status: pane.agent_status(),
                    status_heuristic: pane.agent_status_source() == Some(crate::agent_detect::AgentStatusSource::Heuristic),
                    cwd: pane.vt.cwd().map(str::to_string),
                    agent_label: pane.agent().map(|agent| agent.label.clone()),
                    agent_color: pane.agent().and_then(|agent| agent.color),
                });
            }
        }
        snapshots
    }

    pub(crate) fn agent_rows(&mut self) -> Vec<AgentRow> {
        let snapshots = self.agent_snapshots();
        let home = std::env::var("HOME").ok();
        let show_branch = self.config.features.pane_branch;
        let now = Instant::now();
        let cache = &mut self.branch_cache;
        build_agent_rows(&snapshots, home.as_deref(), |cwd| {
            if !show_branch {
                return None;
            }
            cache.lookup(std::path::Path::new(cwd), now).map(|branch| crate::branch_cache::branch_label(&branch))
        })
    }

    pub(crate) fn open_agents(&mut self) {
        if self.agents_open || self.palette_open || self.another_modal_is_open() {
            return;
        }
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.agents_open = true;
        self.agents_dirty = true;
        self.agents_selected = self.tabs.get(self.active_tab).map(|tab| tab.focused);
        self.agents_last_refresh = None;
    }

    pub(crate) fn close_agents(&mut self) {
        self.agents_open = false;
        self.agents_dirty = true;
        self.agents_selected = None;
        self.agents_last_refresh = None;
    }

    pub(crate) fn tick_agents(&mut self, now: Instant) -> bool {
        if !self.agents_open {
            return false;
        }
        if refresh_due(self.agents_last_refresh, now) {
            self.agents_last_refresh = Some(now);
            return true;
        }
        false
    }

    pub(crate) fn focus_pane_anywhere(&mut self, pane_id: PaneId) -> bool {
        let Some(tab_index) = self.tabs.iter().position(|tab| tab.panes.contains(&pane_id)) else {
            return false;
        };
        let tab = &mut self.tabs[tab_index];
        if tab.zoomed.is_some_and(|zoomed| zoomed != pane_id) {
            tab.zoomed = None;
        }
        tab.focused = pane_id;
        self.active_tab = tab_index;
        self.layout_dirty = true;
        self.scroll_dirty = true;
        true
    }

    pub(crate) fn update_agents_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.agents_open {
            return None;
        }
        let window = self.window?;
        let rows = self.agent_rows();
        let raw_input = self.renderer.as_mut()?.egui_take_input(window);
        let renderer = self.renderer.as_mut()?;
        let ctx = renderer.egui_context();

        let screen = ctx.content_rect().size();
        let size = egui::vec2((screen.x - 48.0).clamp(420.0, 1100.0), (screen.y - 72.0).clamp(260.0, 760.0));
        let counts = count_by_status(&rows);
        let mut selected = self.agents_selected;
        let mut close = false;
        let mut jump: Option<PaneId> = None;

        let full_output = ctx.run_pass(raw_input, |ctx| {
            let mut step: isize = 0;
            let mut enter = false;
            ctx.input(|input| {
                if input.key_pressed(egui::Key::Escape) {
                    close = true;
                }
                if input.key_pressed(egui::Key::ArrowDown) {
                    step += 1;
                }
                if input.key_pressed(egui::Key::ArrowUp) {
                    step -= 1;
                }
                if input.key_pressed(egui::Key::Enter) {
                    enter = true;
                }
            });
            if step != 0 {
                selected = step_selection(&rows, selected, step);
            }
            let current = selected_index(&rows, selected);
            if enter && let Some(index) = current {
                jump = Some(rows[index].pane);
            }

            egui::Window::new("monkeyshell-agents")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .fixed_size(size)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading("Agents");
                        ui.label(format!("{} panes", rows.len()));
                        for (status, count) in [
                            (AgentStatus::Blocked, counts.blocked),
                            (AgentStatus::Error, counts.error),
                            (AgentStatus::Working, counts.working),
                            (AgentStatus::Done, counts.done),
                            (AgentStatus::Idle, counts.idle),
                        ] {
                            if count > 0 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    monkeyshell_ui::widgets::status_dot(ui, monkeyshell_renderer::agent_status_color(status));
                                    ui.colored_label(status_color(status), format!("{count} {}", short_label(status)));
                                });
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.separator();
                    let body_height = (size.y - 80.0).max(120.0);
                    if rows.is_empty() {
                        ui.label("No panes.");
                    }
                    egui::ScrollArea::vertical().id_salt("agents-rows").max_height(body_height).auto_shrink([false, false]).show(
                        ui,
                        |ui| {
                            for (index, row) in rows.iter().enumerate() {
                                let is_selected = current == Some(index);
                                let response = draw_row(ui, row, is_selected);
                                if is_selected && step != 0 {
                                    response.scroll_to_me(None);
                                }
                                if response.clicked() {
                                    jump = Some(row.pane);
                                }
                            }
                        },
                    );
                    ui.separator();
                    ui.weak("Up/Down select, Enter or click to jump, Esc to close");
                });
        });

        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.agents_selected = selected;
        if let Some(pane) = jump {
            self.close_agents();
            self.focus_pane_anywhere(pane);
        } else if close {
            self.close_agents();
        } else {
            self.agents_dirty = true;
        }
        Some(full_output)
    }
}

fn short_label(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Blocked => "blocked",
        AgentStatus::Error => "error",
        AgentStatus::Working => "working",
        AgentStatus::Done => "done",
        AgentStatus::Idle => "idle",
    }
}

fn draw_row(ui: &mut egui::Ui, row: &AgentRow, selected: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
    } else if response.hovered() {
        painter.rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let color = status_color(row.status);
    let center_y = rect.center().y;
    painter.circle_filled(egui::pos2(rect.left() + 12.0, center_y), 5.0, color);
    let text_color = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let body = egui::FontId::proportional(14.0);
    let mono = egui::FontId::monospace(13.0);
    let status_w = 150.0_f32.min(width * 0.25);
    let agent_w = 110.0_f32.min(width * 0.15);
    let tab_w = 130.0_f32.min(width * 0.2);
    let rest = (width - 24.0 - status_w - agent_w - tab_w).max(60.0);
    let title_w = rest * 0.4;
    let folder_w = rest * 0.35;
    let branch_w =
        (rect.right() - (rect.left() + 24.0 + status_w + agent_w + tab_w + title_w + folder_w)).max(20.0);
    let mut x = rect.left() + 24.0;
    let mut cell = |text: &str, w: f32, font: &egui::FontId, color: egui::Color32| {
        let clip = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w - 6.0, rect.height()));
        painter.with_clip_rect(clip.intersect(rect)).text(
            egui::pos2(x, center_y),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            color,
        );
        x += w;
    };
    cell(status_label_for(row.status, row.status_heuristic), status_w, &body, color);
    let agent_color = row.agent_color.map_or(weak, |rgb| egui::Color32::from_rgb(rgb.r, rgb.g, rgb.b));
    cell(row.agent_label.as_deref().unwrap_or(""), agent_w, &body, agent_color);
    cell(&row.tab_name, tab_w, &body, weak);
    cell(&row.title, title_w, &body, text_color);
    cell(row.folder.as_deref().unwrap_or(""), folder_w, &mono, weak);
    let branch_x = rect.left() + 24.0 + status_w + agent_w + tab_w + title_w + folder_w;
    if let Some(branch) = row.branch.as_deref() {
        let icon_rect = egui::Rect::from_min_size(egui::pos2(branch_x, center_y - 7.0), egui::vec2(14.0, 14.0));
        monkeyshell_ui::icons::paint_in(&painter.with_clip_rect(rect), icon_rect, monkeyshell_ui::icons::Icon::Branch, weak);
        let clip = egui::Rect::from_min_size(
            egui::pos2(branch_x + 18.0, rect.top()),
            egui::vec2((branch_w - 24.0).max(10.0), rect.height()),
        );
        painter.with_clip_rect(clip.intersect(rect)).text(
            egui::pos2(branch_x + 18.0, center_y),
            egui::Align2::LEFT_CENTER,
            branch,
            mono.clone(),
            weak,
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Orientation;

    fn app(tag: &str) -> crate::test_support::TestApp {
        crate::test_support::test_app(tag)
    }

    #[test]
    fn open_and_close_toggle_the_overlay_and_select_the_focused_pane() {
        let mut app = app("toggle");
        let focused = app.tabs[0].focused;
        app.open_agents();
        assert!(app.agents_open);
        assert!(app.agents_dirty);
        assert_eq!(app.agents_selected, Some(focused));
        app.close_agents();
        assert!(!app.agents_open);
        assert_eq!(app.agents_selected, None);
    }

    #[test]
    fn it_does_not_open_over_another_modal_overlay() {
        for set in [
            (|a: &mut App| a.preferences_open = true) as fn(&mut App),
            |a| a.search_open = true,
            |a| a.tab_rename_open = true,
            |a| a.claude_open = true,
            |a| a.palette_open = true,
            |a| a.changes_open = true,
            |a| a.pending_close = Some(crate::app::CloseRequest::Window),
        ] {
            let mut fresh = app("modal");
            set(&mut fresh);
            fresh.open_agents();
            assert!(!fresh.agents_open);
        }
    }

    #[test]
    fn other_overlays_do_not_open_over_the_agents_view() {
        let mut app = app("blocks-others");
        app.open_agents();
        app.open_palette();
        app.open_changes();
        assert!(!app.palette_open);
        assert!(!app.changes_open);
    }

    #[test]
    fn the_palette_lists_the_action_with_its_shortcut() {
        let app = app("palette");
        let entries = app.build_palette_entries();
        let matching: Vec<_> = entries.iter().filter(|e| e.label == "Agents overview").collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].shortcut.as_deref(), Some("ctrl+shift+d"));
    }

    #[test]
    fn the_show_agents_key_action_opens_the_overlay() {
        let mut app = app("action");
        app.perform_key_action_without_loop(monkeyshell_config::KeyAction::ShowAgents);
        assert!(app.agents_open);
    }

    #[test]
    fn rows_cover_every_pane_of_every_tab() {
        let mut app = app("rows");
        app.split_focused(Orientation::Vertical);
        app.new_tab();
        let rows = app.agent_rows();
        assert_eq!(rows.len(), app.panes.len());
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|row| row.tab_index == 1));
    }

    #[test]
    fn rows_put_a_blocked_pane_first_with_its_state() {
        let mut app = app("blocked-first");
        app.new_tab();
        let blocked = app.tabs[1].focused;
        app.panes.get_mut(&blocked).unwrap().vt.feed(b"\x1b]7501;state=blocked\x07");
        let rows = app.agent_rows();
        assert_eq!(rows[0].pane, blocked);
        assert_eq!(rows[0].status, AgentStatus::Blocked);
    }

    #[test]
    fn jumping_activates_the_tab_focuses_the_pane_and_drops_a_foreign_zoom() {
        let mut app = app("jump");
        app.split_focused(Orientation::Vertical);
        let first_tab_panes = app.tabs[0].panes.clone();
        let (a, b) = (first_tab_panes[0], first_tab_panes[1]);
        app.tabs[0].zoomed = Some(a);
        app.tabs[0].focused = a;
        app.new_tab();
        assert_eq!(app.active_tab, 1);
        assert!(app.focus_pane_anywhere(b));
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tabs[0].focused, b);
        assert_eq!(app.tabs[0].zoomed, None);
        assert!(app.focus_pane_anywhere(b));
    }

    #[test]
    fn jumping_keeps_the_zoom_when_the_target_is_the_zoomed_pane() {
        let mut app = app("jump-zoomed");
        app.split_focused(Orientation::Vertical);
        let a = app.tabs[0].panes[0];
        app.tabs[0].zoomed = Some(a);
        assert!(app.focus_pane_anywhere(a));
        assert_eq!(app.tabs[0].zoomed, Some(a));
    }

    #[test]
    fn jumping_to_a_pane_that_no_longer_exists_does_nothing() {
        let mut app = app("jump-missing");
        let before = app.active_tab;
        assert!(!app.focus_pane_anywhere(PaneId::new(424242)));
        assert_eq!(app.active_tab, before);
    }

    #[test]
    fn the_overlay_only_requests_a_refresh_while_open_and_throttled() {
        let mut app = app("tick");
        let now = Instant::now();
        assert!(!app.tick_agents(now));
        app.open_agents();
        assert!(app.tick_agents(now));
        assert!(!app.tick_agents(now + std::time::Duration::from_millis(50)));
        assert!(app.tick_agents(now + crate::agents::AGENTS_REFRESH));
    }
}
