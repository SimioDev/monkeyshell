use std::time::Instant;

use monkeyshell_ui::icons::Icon;
use monkeyshell_ui::modal::{self, KeyCap};
use monkeyshell_ui::overlay::ModalKind;
use monkeyshell_ui::since::format_since;
use monkeyshell_ui::widgets::{self, ButtonKind, ChipKind, WidgetState};
use monkeyshell_ui::{fonts, metrics, tr, tr_plural};
use monkeyshell_vt::AgentStatus;

use crate::agents::{
    AgentGroup, AgentRow, PaneSnapshot, build_agent_rows, count_by_status, group_of, has_activity, refresh_due,
    selected_index, status_label_for, step_selection,
};
use crate::agent_attention::{PendingSend, SendKind, kind_label};
use crate::app::App;
use crate::layout::PaneId;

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
                    since_secs: (pane.agent_status() != AgentStatus::Idle || pane.agent().is_some())
                        .then(|| pane.agent_status_since.elapsed().as_secs()),
                    kind: crate::agent_attention::blocked_kind(pane),
                    agent_id: crate::agent_attention::agent_id_of(pane),
                    remote: pane.agent_tracker.remote().map(|remote| remote.label()),
                });
            }
        }
        snapshots
    }

    pub(crate) fn agent_rows(&mut self) -> Vec<AgentRow> {
        let snapshots = self.agent_snapshots();
        let home = monkeyshell_platform::dirs::home_dir().and_then(|home| home.into_os_string().into_string().ok());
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

    fn agent_row_extras(&mut self, rows: &[AgentRow]) -> Vec<RowExtras> {
        if let Some(pending) = self.agent_send_pending
            && self.agent_key_offer(pending.pane, pending.kind).is_none()
        {
            self.agent_send_pending = None;
        }
        rows.iter()
            .map(|row| {
                let confirm = self
                    .agent_send_pending
                    .filter(|pending| pending.pane == row.pane)
                    .and_then(|pending| self.agent_confirm_text(pending.pane, pending.kind));
                RowExtras {
                    approve: self.agent_key_offer(row.pane, SendKind::Approve).is_some(),
                    deny: self.agent_key_offer(row.pane, SendKind::Deny).is_some(),
                    confirm,
                }
            })
            .collect()
    }

    fn apply_row_action(&mut self, pane: PaneId, action: RowAction) {
        match action {
            RowAction::Approve => {
                self.request_agent_send(pane, SendKind::Approve, true);
            }
            RowAction::Deny => {
                self.request_agent_send(pane, SendKind::Deny, true);
            }
            RowAction::Send | RowAction::SendAlways => {
                if let Some(PendingSend { pane: pending, kind }) = self.agent_send_pending
                    && pending == pane
                {
                    self.resolve_agent_send(pane, kind, action == RowAction::SendAlways);
                }
            }
            RowAction::Cancel => self.cancel_agent_send(),
        }
    }

    pub(crate) fn update_agents_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.agents_open {
            return None;
        }
        let window = self.window?;
        let rows = self.agent_rows();
        let extras = self.agent_row_extras(&rows);
        let pending_pane = self.agent_send_pending.map(|pending| pending.pane);
        let raw_input = self.renderer.as_mut()?.egui_take_input(window);
        let renderer = self.renderer.as_mut()?;
        let ctx = renderer.egui_context();

        let counts = count_by_status(&rows);
        let activity = has_activity(&rows);
        let mut selected = self.agents_selected;
        let mut close = false;
        let mut new_worktree = false;
        let mut jump: Option<PaneId> = None;
        let mut row_action: Option<(PaneId, RowAction)> = None;
        let any_approve = extras.iter().any(|extra| extra.approve);
        let any_deny = extras.iter().any(|extra| extra.deny);

        let full_output = ctx.run_pass(raw_input, |ctx| {
            let mut step: isize = 0;
            let mut enter = false;
            let mut key_new = false;
            let mut key_approve = false;
            let mut key_deny = false;
            let mut key_confirm = false;
            let mut key_cancel = false;
            ctx.input_mut(|input| {
                if pending_pane.is_some() {
                    if input.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                        key_confirm = true;
                    }
                    if input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                        key_cancel = true;
                    }
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    step += 1;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    step -= 1;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    enter = true;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::N) {
                    key_new = true;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::A) {
                    key_approve = true;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::D) {
                    key_deny = true;
                }
            });
            if step != 0 {
                selected = step_selection(&rows, selected, step);
            }
            let current = selected_index(&rows, selected);
            if let Some(pane) = pending_pane {
                if key_confirm {
                    row_action = Some((pane, RowAction::Send));
                } else if key_cancel {
                    row_action = Some((pane, RowAction::Cancel));
                }
            } else if enter && let Some(index) = current {
                jump = Some(rows[index].pane);
            } else if let Some(index) = current {
                if key_approve && extras[index].approve {
                    row_action = Some((rows[index].pane, RowAction::Approve));
                } else if key_deny && extras[index].deny {
                    row_action = Some((rows[index].pane, RowAction::Deny));
                }
            }
            if key_new {
                new_worktree = true;
            }
            let tokens = monkeyshell_ui::theme::tokens(ctx);
            let status_width = status_chip_width(ctx);
            let out = modal::show(ctx, egui::Id::NULL.with("ms-agents"), ModalKind::Agents, |ui, inner| {
                let width = inner.x;
                let closed = modal::header(
                    ui,
                    width,
                    Icon::Pulse,
                    tr("agents.title"),
                    |ui| {
                        ui.add_space(metrics::SPACE_1);
                        for (key, kind, count) in [
                            ("agents.chip.attention", ChipKind::Warning, counts.blocked + counts.error),
                            ("agents.chip.working", ChipKind::Info, counts.working),
                            ("agents.chip.done", ChipKind::Success, counts.done),
                            ("agents.chip.idle", ChipKind::Neutral, counts.idle),
                        ] {
                            if count > 0 {
                                widgets::chip(ui, kind, &tr_plural(key, count as u64));
                            }
                        }
                    },
                    |ui| {
                        if widgets::button_with_icon(ui, ButtonKind::Secondary, Some(Icon::Worktree), tr("agents.new_worktree"))
                            .clicked()
                        {
                            new_worktree = true;
                        }
                    },
                );
                if closed {
                    close = true;
                }
                let body = modal::body_height(inner.y, true, true);
                egui::ScrollArea::vertical()
                    .id_salt("ms-agents-rows")
                    .max_height(body)
                    .min_scrolled_height(body)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        if !activity {
                            empty_state(ui, width, &tokens);
                        }
                        let mut last: Option<AgentGroup> = None;
                        for (index, row) in rows.iter().enumerate() {
                            let group = group_of(row.status);
                            if last != Some(group) {
                                last = Some(group);
                                group_label(ui, width, group, rows.iter().filter(|r| group_of(r.status) == group).count(), &tokens);
                            }
                            let is_selected = current == Some(index);
                            let drawn = draw_row(ui, row, &extras[index], is_selected, width, status_width, &tokens);
                            if is_selected && step != 0 {
                                drawn.response.scroll_to_me(None);
                            }
                            if let Some(action) = drawn.action {
                                row_action = Some((row.pane, action));
                                selected = Some(row.pane);
                            } else if drawn.response.clicked() && pending_pane != Some(row.pane) {
                                jump = Some(row.pane);
                            }
                        }
                        ui.add_space(metrics::SPACE_2);
                    });
                modal::footer(ui, width, |ui| {
                    modal::key_hint(ui, &[KeyCap::Icon(Icon::ArrowUp), KeyCap::Icon(Icon::ArrowDown)], tr("agents.hint_select"));
                    modal::key_hint(ui, &[KeyCap::Icon(Icon::Return)], tr("agents.hint_jump"));
                    modal::key_hint(ui, &[KeyCap::Text("N")], tr("agents.hint_new"));
                    if any_approve {
                        modal::key_hint(ui, &[KeyCap::Text("A")], tr("agents.hint_approve"));
                    }
                    if any_deny {
                        modal::key_hint(ui, &[KeyCap::Text("D")], tr("agents.hint_deny"));
                    }
                    modal::key_hint(ui, &[KeyCap::Text("Esc")], tr("hint.close"));
                });
            });
            if out.dismissed {
                close = true;
            }
        });

        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.agents_selected = selected;
        if let Some((pane, action)) = row_action {
            self.apply_row_action(pane, action);
        }
        if new_worktree {
            self.close_agents();
            self.open_agent_worktrees();
        } else if let Some(pane) = jump {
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

const ROW_HEIGHT: f32 = 52.0;
const TIME_WIDTH: f32 = 72.0;
const KEY_SLOT: f32 = 28.0;

fn status_chip_kind(status: AgentStatus) -> ChipKind {
    match status {
        AgentStatus::Blocked => ChipKind::Warning,
        AgentStatus::Error => ChipKind::Danger,
        AgentStatus::Working => ChipKind::Info,
        AgentStatus::Done => ChipKind::Success,
        AgentStatus::Idle => ChipKind::Neutral,
    }
}

fn status_chip_width(ctx: &egui::Context) -> f32 {
    let widest = [
        status_label_for(AgentStatus::Blocked, false),
        status_label_for(AgentStatus::Error, false),
        status_label_for(AgentStatus::Working, false),
        status_label_for(AgentStatus::Done, true),
        status_label_for(AgentStatus::Done, false),
        status_label_for(AgentStatus::Idle, false),
    ]
    .iter()
    .map(|label| text_width(ctx, label, fonts::medium(11.5)))
    .fold(0.0_f32, f32::max);
    widest + 16.0
}

fn text_width(ctx: &egui::Context, text: &str, font: egui::FontId) -> f32 {
    ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x)
}

fn paint_chip(
    ui: &egui::Ui,
    rect: egui::Rect,
    kind: ChipKind,
    text: &str,
    tokens: &monkeyshell_ui::UiTokens,
) {
    let colors = widgets::chip_colors(kind, tokens);
    let radius = egui::CornerRadius::same(metrics::RADIUS_CHIP);
    if let Some(fill) = colors.fill {
        ui.painter().rect_filled(rect, radius, monkeyshell_ui::theme::color(fill));
    }
    if let Some(stroke) = colors.stroke {
        ui.painter().rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, monkeyshell_ui::theme::color(stroke)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        fonts::medium(11.5),
        monkeyshell_ui::theme::color(colors.text),
    );
}

fn group_label(ui: &mut egui::Ui, width: f32, group: AgentGroup, count: usize, tokens: &monkeyshell_ui::UiTokens) {
    let key = match group {
        AgentGroup::Attention => tr("agents.group.attention"),
        AgentGroup::Working => tr("agents.group.working"),
        AgentGroup::Done => tr("agents.group.done"),
        AgentGroup::Idle => tr("agents.group.idle"),
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::hover());
    let text = format!("{}   {count}", key.to_uppercase());
    ui.painter().text(
        rect.left_center() + egui::vec2(20.0, 4.0),
        egui::Align2::LEFT_CENTER,
        text,
        fonts::medium(11.5),
        monkeyshell_ui::theme::color(tokens.text3),
    );
}

fn empty_state(ui: &mut egui::Ui, width: f32, tokens: &monkeyshell_ui::UiTokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 92.0), egui::Sense::hover());
    let center = egui::pos2(rect.center().x, rect.top() + 26.0);
    ui.painter().circle_filled(center, 16.0, monkeyshell_ui::theme::color(tokens.s3));
    monkeyshell_ui::icons::paint_in(
        ui.painter(),
        egui::Rect::from_center_size(center, egui::vec2(16.0, 16.0)),
        Icon::Pulse,
        monkeyshell_ui::theme::color(tokens.text2),
    );
    ui.painter().text(
        egui::pos2(rect.center().x, rect.top() + 56.0),
        egui::Align2::CENTER_CENTER,
        tr("agents.empty_title"),
        fonts::medium(metrics::TEXT_HEADING),
        monkeyshell_ui::theme::color(tokens.text1),
    );
    let hint = modal::truncate_to_width(ui, tr("agents.empty_hint"), fonts::body_sized(metrics::TEXT_SMALL), width - 48.0);
    ui.painter().text(
        egui::pos2(rect.center().x, rect.top() + 76.0),
        egui::Align2::CENTER_CENTER,
        hint,
        fonts::body_sized(metrics::TEXT_SMALL),
        monkeyshell_ui::theme::color(tokens.text2),
    );
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RowExtras {
    approve: bool,
    deny: bool,
    confirm: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowAction {
    Approve,
    Deny,
    Send,
    SendAlways,
    Cancel,
}

struct DrawnRow {
    response: egui::Response,
    action: Option<RowAction>,
}

const BUTTON_HEIGHT: f32 = 24.0;
const BUTTON_GAP: f32 = 6.0;

fn row_button(
    ui: &mut egui::Ui,
    right: &mut f32,
    center_y: f32,
    id: egui::Id,
    label: &str,
    kind: ButtonKind,
    tokens: &monkeyshell_ui::UiTokens,
) -> bool {
    let font = fonts::medium(11.5);
    let width = text_width(ui.ctx(), label, font.clone()) + 20.0;
    let rect = egui::Rect::from_min_size(egui::pos2(*right - width, center_y - BUTTON_HEIGHT / 2.0), egui::vec2(width, BUTTON_HEIGHT));
    *right -= width + BUTTON_GAP;
    let response = ui.interact(rect, id, egui::Sense::click());
    let state = if response.is_pointer_button_down_on() {
        WidgetState::Active
    } else if response.hovered() {
        WidgetState::Hover
    } else {
        WidgetState::Rest
    };
    let colors = widgets::button_colors(kind, state, tokens);
    let radius = egui::CornerRadius::same(metrics::RADIUS_CONTROL);
    if let Some(fill) = colors.fill {
        ui.painter().rect_filled(rect, radius, monkeyshell_ui::theme::color(fill));
    }
    if let Some(stroke) = colors.stroke {
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, monkeyshell_ui::theme::color(stroke)), egui::StrokeKind::Inside);
    }
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, monkeyshell_ui::theme::color(colors.text));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn draw_row(
    ui: &mut egui::Ui,
    row: &AgentRow,
    extras: &RowExtras,
    selected: bool,
    width: f32,
    status_width: f32,
    tokens: &monkeyshell_ui::UiTokens,
) -> DrawnRow {
    let mut action: Option<RowAction> = None;
    let (outer, response) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), egui::Sense::click());
    let rect = outer.shrink2(egui::vec2(8.0, 2.0));
    let color = monkeyshell_ui::theme::color;
    let radius = egui::CornerRadius::same(metrics::RADIUS_CONTROL);
    if selected {
        ui.painter().rect_filled(rect, radius, color(tokens.accent_soft));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, color(tokens.s3));
    }
    let center_y = rect.center().y;
    let dot = monkeyshell_renderer::agent_status_color(row.status);
    ui.painter().circle_filled(egui::pos2(rect.left() + 18.0, center_y), 5.0, egui::Color32::from_rgb(dot.r, dot.g, dot.b));

    let mut right = rect.right() - 10.0;
    if selected {
        let cap = egui::Rect::from_center_size(egui::pos2(right - KEY_SLOT / 2.0, center_y), egui::vec2(22.0, 20.0));
        ui.painter().rect_filled(cap, egui::CornerRadius::same(metrics::RADIUS_CHIP), color(tokens.s3));
        ui.painter().rect_stroke(
            cap,
            egui::CornerRadius::same(metrics::RADIUS_CHIP),
            egui::Stroke::new(1.0, color(tokens.line2)),
            egui::StrokeKind::Inside,
        );
        monkeyshell_ui::icons::paint_in(
            ui.painter(),
            egui::Rect::from_center_size(cap.center(), egui::vec2(12.0, 12.0)),
            Icon::Return,
            color(tokens.text2),
        );
    }
    right -= KEY_SLOT + 6.0;
    let since = row.since_secs.map(format_since).unwrap_or_default();
    ui.painter().text(
        egui::pos2(right, center_y),
        egui::Align2::RIGHT_CENTER,
        &since,
        fonts::body_sized(metrics::TEXT_CAPTION),
        color(tokens.text3),
    );
    right -= TIME_WIDTH + 6.0;
    let status_rect = egui::Rect::from_center_size(
        egui::pos2(right - status_width / 2.0, center_y),
        egui::vec2(status_width, metrics::CHIP_HEIGHT + 2.0),
    );
    paint_chip(ui, status_rect, status_chip_kind(row.status), status_label_for(row.status, row.status_heuristic), tokens);
    right -= status_width + 8.0;

    let row_id = egui::Id::NULL.with(("ms-agent-row", row.pane.raw()));
    if extras.confirm.is_some() {
        if row_button(ui, &mut right, center_y, row_id.with("cancel"), tr("agents.action.cancel"), ButtonKind::Ghost, tokens) {
            action = Some(RowAction::Cancel);
        }
        if row_button(ui, &mut right, center_y, row_id.with("always"), tr("agents.action.send_always"), ButtonKind::Secondary, tokens) {
            action = Some(RowAction::SendAlways);
        }
        if row_button(ui, &mut right, center_y, row_id.with("send"), tr("agents.action.send"), ButtonKind::Primary, tokens) {
            action = Some(RowAction::Send);
        }
    } else {
        if extras.deny && row_button(ui, &mut right, center_y, row_id.with("deny"), tr("agents.action.deny"), ButtonKind::Secondary, tokens) {
            action = Some(RowAction::Deny);
        }
        if extras.approve
            && row_button(ui, &mut right, center_y, row_id.with("approve"), tr("agents.action.approve"), ButtonKind::Primary, tokens)
        {
            action = Some(RowAction::Approve);
        }
    }
    right -= 2.0;

    let left = rect.left() + 38.0;
    let avail_all = (right - left - 8.0).max(60.0);
    let branch_text = row.branch.as_deref().filter(|_| avail_all > 280.0).map(|branch| {
        modal::truncate_to_width(ui, branch, fonts::medium(11.5), 120.0)
    });
    let mut avail = avail_all;
    if let Some(branch) = &branch_text {
        let galley = ui.painter().layout_no_wrap(branch.clone(), fonts::medium(11.5), color(tokens.text2));
        let chip_w = galley.size().x + 28.0;
        let chip = egui::Rect::from_center_size(egui::pos2(right - chip_w / 2.0, center_y), egui::vec2(chip_w, metrics::CHIP_HEIGHT + 2.0));
        ui.painter().rect_filled(chip, egui::CornerRadius::same(metrics::RADIUS_CHIP), color(tokens.s3));
        monkeyshell_ui::icons::paint_in(
            ui.painter(),
            egui::Rect::from_center_size(egui::pos2(chip.left() + 11.0, center_y), egui::vec2(12.0, 12.0)),
            Icon::Branch,
            color(tokens.text2),
        );
        ui.painter().galley(egui::pos2(chip.left() + 20.0, center_y - galley.size().y / 2.0), galley, color(tokens.text2));
        avail = (right - chip_w - 12.0 - left).max(60.0);
    }

    let title_font = fonts::medium(metrics::TEXT_HEADING);
    let chip_label = row.agent_label.as_deref().or(row.remote.as_deref());
    let agent_w = chip_label.map(|label| text_width(ui.ctx(), label, fonts::medium(11.0)) + 14.0);
    let title_max = avail - agent_w.map_or(0.0, |w| w + 8.0);
    let title = modal::truncate_to_width(ui, &row.title, title_font.clone(), title_max.max(40.0));
    let title_w = text_width(ui.ctx(), &title, title_font.clone());
    ui.painter().text(
        egui::pos2(left, rect.top() + 15.0),
        egui::Align2::LEFT_CENTER,
        &title,
        title_font,
        color(tokens.text1),
    );
    if let (Some(label), Some(w)) = (chip_label, agent_w) {
        let chip = egui::Rect::from_min_size(egui::pos2(left + title_w + 8.0, rect.top() + 15.0 - 9.0), egui::vec2(w, 18.0));
        let tint = row.agent_color.unwrap_or(tokens.text2);
        ui.painter().rect_stroke(
            chip,
            egui::CornerRadius::same(metrics::RADIUS_CHIP),
            egui::Stroke::new(1.0, color(tokens.line2)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            chip.center(),
            egui::Align2::CENTER_CENTER,
            label,
            fonts::medium(11.0),
            color(tint),
        );
    }
    let mut detail = String::new();
    if let Some(kind) = row.kind {
        detail.push_str(kind_label(kind));
    }
    if let Some(folder) = &row.folder {
        if !detail.is_empty() {
            detail.push_str("  \u{b7}  ");
        }
        detail.push_str(folder);
    }
    if !row.tab_name.is_empty() && row.tab_name != row.title {
        if !detail.is_empty() {
            detail.push_str("  \u{b7}  ");
        }
        detail.push_str(&row.tab_name);
    }
    let (detail, detail_color, detail_font) = match &extras.confirm {
        Some(question) => (question.clone(), tokens.warning, fonts::body_sized(metrics::TEXT_SMALL)),
        None => (detail, tokens.text3, egui::FontId::monospace(12.0)),
    };
    let detail = modal::truncate_to_width(ui, &detail, detail_font.clone(), avail);
    ui.painter().text(
        egui::pos2(left, rect.top() + 34.0),
        egui::Align2::LEFT_CENTER,
        detail,
        detail_font,
        color(detail_color),
    );
    DrawnRow { response, action }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Orientation;

    #[cfg(unix)]
    fn app(tag: &str) -> crate::test_support::TestApp {
        crate::test_support::test_app(tag)
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn it_does_not_open_over_another_modal_overlay() {
        for set in [
            (|a: &mut App| a.preferences_open = true) as fn(&mut App),
            |a| a.search_open = true,
            |a| a.tab_rename_open = true,
            |a| a.assistant_open = true,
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

    #[cfg(unix)]
    #[test]
    fn other_overlays_do_not_open_over_the_agents_view() {
        let mut app = app("blocks-others");
        app.open_agents();
        app.open_palette();
        app.open_changes();
        assert!(!app.palette_open);
        assert!(!app.changes_open);
    }

    #[cfg(unix)]
    #[test]
    fn the_palette_lists_the_action_with_its_shortcut() {
        let app = app("palette");
        let entries = app.build_palette_entries();
        let matching: Vec<_> = entries.iter().filter(|e| e.label == "Agents overview").collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].shortcut.as_deref(), Some("ctrl+shift+d"));
    }

    #[cfg(unix)]
    #[test]
    fn the_show_agents_key_action_opens_the_overlay() {
        let mut app = app("action");
        app.perform_key_action_without_loop(monkeyshell_config::KeyAction::ShowAgents);
        assert!(app.agents_open);
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    fn blocked_with(app: &mut crate::test_support::TestApp, pane: PaneId, app_id: &str) {
        let report = format!("\x1b]7501;state=blocked:kind=permission:app={app_id}\x07");
        app.panes.get_mut(&pane).unwrap().vt.feed(report.as_bytes());
    }

    #[cfg(unix)]
    #[test]
    fn rows_show_no_buttons_for_a_profile_without_keys() {
        let mut app = app("extras-none");
        app.split_focused(Orientation::Vertical);
        let panes = app.tabs[0].panes.clone();
        blocked_with(&mut app, panes[0], "claude");
        let rows = app.agent_rows();
        let extras = app.agent_row_extras(&rows);
        assert!(extras.iter().all(|extra| !extra.approve && !extra.deny && extra.confirm.is_none()));
    }

    #[cfg(unix)]
    #[test]
    fn rows_show_only_the_buttons_whose_keys_exist_and_only_while_blocked() {
        let mut app = app("extras-some");
        app.split_focused(Orientation::Vertical);
        let panes = app.tabs[0].panes.clone();
        app.config.agents.known[0].approve_keys = "y".to_string();
        blocked_with(&mut app, panes[0], "claude");
        app.panes.get_mut(&panes[1]).unwrap().vt.feed(b"\x1b]7501;state=working:app=claude\x07");
        let rows = app.agent_rows();
        let extras = app.agent_row_extras(&rows);
        for (row, extra) in rows.iter().zip(&extras) {
            let expect = row.pane == panes[0];
            assert_eq!((extra.approve, extra.deny), (expect, false), "{:?}", row.pane);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_pending_confirmation_shows_the_question_on_that_row_only_and_vanishes_when_the_pane_unblocks() {
        let mut app = app("extras-confirm");
        app.split_focused(Orientation::Vertical);
        let panes = app.tabs[0].panes.clone();
        app.config.agents.known[0].approve_keys = "y".to_string();
        for pane in &panes {
            blocked_with(&mut app, *pane, "claude");
        }
        app.request_agent_send(panes[1], SendKind::Approve, true);
        let rows = app.agent_rows();
        let extras = app.agent_row_extras(&rows);
        for (row, extra) in rows.iter().zip(&extras) {
            assert_eq!(extra.confirm.is_some(), row.pane == panes[1]);
        }
        let question = extras.iter().find_map(|extra| extra.confirm.clone()).unwrap();
        assert!(question.starts_with("Send 'y' to Claude Code in "), "{question}");
        app.panes.get_mut(&panes[1]).unwrap().vt.feed(b"\x1b]7501;state=done:app=claude\x07");
        let rows = app.agent_rows();
        let extras = app.agent_row_extras(&rows);
        assert!(extras.iter().all(|extra| extra.confirm.is_none()));
        assert_eq!(app.agent_send_pending, None);
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn jumping_keeps_the_zoom_when_the_target_is_the_zoomed_pane() {
        let mut app = app("jump-zoomed");
        app.split_focused(Orientation::Vertical);
        let a = app.tabs[0].panes[0];
        app.tabs[0].zoomed = Some(a);
        assert!(app.focus_pane_anywhere(a));
        assert_eq!(app.tabs[0].zoomed, Some(a));
    }

    #[cfg(unix)]
    #[test]
    fn jumping_to_a_pane_that_no_longer_exists_does_nothing() {
        let mut app = app("jump-missing");
        let before = app.active_tab;
        assert!(!app.focus_pane_anywhere(PaneId::new(424242)));
        assert_eq!(app.active_tab, before);
    }

    #[cfg(unix)]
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
