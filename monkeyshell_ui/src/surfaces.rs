use egui::{
    Align, Area, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Modifiers, Order, Rect,
    RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::fonts;
use crate::i18n::{tr, tr_args, tr_plural};
use crate::icons::{self, Icon};
use crate::metrics;
use crate::overlay::{self, Elevation, Kind};
use crate::theme::{self, color};
use crate::tokens::UiTokens;
use crate::widgets::{self, ButtonKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmOutcome {
    Pending,
    Confirm,
    Cancel,
}

pub struct ConfirmSpec<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub command: Option<&'a str>,
    pub confirm_label: &'a str,
}

pub fn confirm(ctx: &egui::Context, spec: &ConfirmSpec, dont_ask: &mut bool) -> ConfirmOutcome {
    let tokens = theme::tokens(ctx);
    let mut outcome = ConfirmOutcome::Pending;
    let out = overlay::show(ctx, Id::unique("ms-confirm"), Kind::Confirm, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.label(
            RichText::new(spec.title)
                .font(fonts::semibold(metrics::TEXT_TITLE))
                .color(color(tokens.text1)),
        );
        ui.add_space(metrics::SPACE_2);
        ui.label(
            RichText::new(spec.body)
                .font(fonts::body())
                .color(color(tokens.text2)),
        );
        if let Some(command) = spec.command {
            ui.add_space(metrics::SPACE_3);
            command_chip(ui, command, &tokens);
        }
        ui.add_space(metrics::SPACE_4);
        widgets::checkbox(ui, dont_ask, tr("confirm.dont_ask"));
        ui.add_space(metrics::SPACE_4);
        right_row(ui, metrics::BUTTON_HEIGHT_DIALOG, |ui| {
            ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
            let danger = widgets::button(ui, ButtonKind::Danger, spec.confirm_label);
            let cancel = widgets::button(ui, ButtonKind::Secondary, tr("common.cancel"));
            if !ui.memory(|m| m.focused().is_some()) {
                cancel.request_focus();
            }
            if danger.clicked() {
                outcome = ConfirmOutcome::Confirm;
            }
            if cancel.clicked() {
                outcome = ConfirmOutcome::Cancel;
            }
            ui.add_space(metrics::SPACE_2);
            widgets::keycap(ui, "Esc");
        });
    });
    if out.dismissed && outcome == ConfirmOutcome::Pending {
        outcome = ConfirmOutcome::Cancel;
    }
    outcome
}

pub enum McpPromptKind<'a> {
    Permission { allow_remember: bool },
    Choice { options: &'a [String], allow_text: bool },
}

pub struct McpPromptSpec<'a> {
    pub title: &'a str,
    pub agent: &'a str,
    pub body: &'a str,
    pub detail: Option<&'a str>,
    pub kind: McpPromptKind<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpPromptOutcome {
    Pending,
    AllowOnce,
    AllowSession,
    Deny,
    Option(usize),
    Text(String),
}

pub fn mcp_prompt(ctx: &egui::Context, spec: &McpPromptSpec, text: &mut String) -> McpPromptOutcome {
    let tokens = theme::tokens(ctx);
    let mut outcome = McpPromptOutcome::Pending;
    let out = overlay::show(ctx, Id::unique("ms-mcp-prompt"), Kind::Confirm, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.label(
            RichText::new(spec.title)
                .font(fonts::semibold(metrics::TEXT_TITLE))
                .color(color(tokens.text1)),
        );
        ui.add_space(metrics::SPACE_2);
        ui.label(RichText::new(spec.agent).font(fonts::body()).color(color(tokens.text3)));
        ui.add_space(metrics::SPACE_2);
        ui.label(RichText::new(spec.body).font(fonts::body()).color(color(tokens.text2)));
        if let Some(detail) = spec.detail {
            ui.add_space(metrics::SPACE_3);
            Frame::new()
                .fill(color(tokens.s3))
                .corner_radius(CornerRadius::same(metrics::RADIUS_CHIP))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(detail).font(egui::FontId::monospace(12.5)).color(color(tokens.text1)),
                            )
                            .wrap(),
                        );
                    });
                });
        }
        ui.add_space(metrics::SPACE_4);
        match &spec.kind {
            McpPromptKind::Permission { allow_remember } => {
                right_row(ui, metrics::BUTTON_HEIGHT_DIALOG, |ui| {
                    ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                    let once = widgets::button(ui, ButtonKind::Primary, tr("mcp.prompt.allow_once"));
                    let session = allow_remember
                        .then(|| widgets::button(ui, ButtonKind::Secondary, tr("mcp.prompt.allow_session")));
                    let deny = widgets::button(ui, ButtonKind::Secondary, tr("mcp.prompt.deny"));
                    if !ui.memory(|m| m.focused().is_some()) {
                        deny.request_focus();
                    }
                    if once.clicked() {
                        outcome = McpPromptOutcome::AllowOnce;
                    }
                    if session.is_some_and(|response| response.clicked()) {
                        outcome = McpPromptOutcome::AllowSession;
                    }
                    if deny.clicked() {
                        outcome = McpPromptOutcome::Deny;
                    }
                    ui.add_space(metrics::SPACE_2);
                    widgets::keycap(ui, "Esc");
                });
            }
            McpPromptKind::Choice { options, allow_text } => {
                if !options.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(metrics::SPACE_2, metrics::SPACE_2);
                        for (index, option) in options.iter().enumerate() {
                            if widgets::button(ui, ButtonKind::Secondary, option).clicked() {
                                outcome = McpPromptOutcome::Option(index);
                            }
                        }
                    });
                    ui.add_space(metrics::SPACE_3);
                }
                if *allow_text {
                    let field = ui.add(
                        TextEdit::singleline(text)
                            .id(Id::unique("ms-mcp-prompt-text"))
                            .desired_width(f32::INFINITY)
                            .hint_text(tr("mcp.prompt.type_answer")),
                    );
                    if options.is_empty() && !field.has_focus() && !ui.memory(|m| m.focused().is_some()) {
                        field.request_focus();
                    }
                    let submitted = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                    ui.add_space(metrics::SPACE_3);
                    right_row(ui, metrics::BUTTON_HEIGHT_DIALOG, |ui| {
                        ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                        let send = widgets::button(ui, ButtonKind::Primary, tr("mcp.prompt.send"));
                        let cancel = widgets::button(ui, ButtonKind::Secondary, tr("common.cancel"));
                        if (send.clicked() || submitted) && !text.trim().is_empty() {
                            outcome = McpPromptOutcome::Text(text.trim().to_string());
                        }
                        if cancel.clicked() {
                            outcome = McpPromptOutcome::Deny;
                        }
                        ui.add_space(metrics::SPACE_2);
                        widgets::keycap(ui, "Esc");
                    });
                } else {
                    right_row(ui, metrics::BUTTON_HEIGHT_DIALOG, |ui| {
                        ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                        let cancel = widgets::button(ui, ButtonKind::Secondary, tr("common.cancel"));
                        if cancel.clicked() {
                            outcome = McpPromptOutcome::Deny;
                        }
                        ui.add_space(metrics::SPACE_2);
                        widgets::keycap(ui, "Esc");
                    });
                }
            }
        }
    });
    if out.dismissed && outcome == McpPromptOutcome::Pending {
        outcome = McpPromptOutcome::Deny;
    }
    outcome
}

fn right_row(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), height),
        Layout::right_to_left(Align::Center),
        add,
    );
}

pub fn icon_keycap(ui: &mut Ui, icon: Icon) {
    let tokens = theme::tokens(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(
        vec2(metrics::KEYCAP_HEIGHT.max(22.0), metrics::KEYCAP_HEIGHT),
        Sense::hover(),
    );
    let radius = CornerRadius::same(metrics::RADIUS_CHIP);
    ui.painter().rect_filled(rect, radius, color(tokens.s3));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, color(tokens.line2)),
        StrokeKind::Inside,
    );
    icons::paint_in(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(12.0, 12.0)),
        icon,
        color(tokens.text2),
    );
}

fn command_chip(ui: &mut Ui, command: &str, tokens: &UiTokens) {
    let galley = ui.painter().layout_no_wrap(
        command.to_string(),
        egui::FontId::monospace(12.5),
        color(tokens.text1),
    );
    let size = vec2(galley.size().x + 16.0, 24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(metrics::RADIUS_CHIP),
        color(tokens.s3),
    );
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color(tokens.text1),
    );
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchOutput {
    pub close: bool,
    pub next: bool,
    pub prev: bool,
}

pub struct SearchView<'a> {
    pub query: &'a mut String,
    pub request_focus: bool,
    pub match_count: usize,
    pub active: Option<usize>,
    pub pane: Rect,
}

pub fn search_count_text(match_count: usize, active: Option<usize>, has_query: bool) -> String {
    if match_count == 0 {
        if has_query { tr("search.none").to_string() } else { String::new() }
    } else {
        tr_args("search.count", &[("current", &active.map_or(1, |index| index + 1).to_string()), ("total", &match_count.to_string())])
    }
}

pub fn search_pill(ctx: &egui::Context, view: SearchView) -> SearchOutput {
    let tokens = theme::tokens(ctx);
    let mut output = SearchOutput::default();
    let SearchView {
        query,
        request_focus,
        match_count,
        active,
        pane,
    } = view;
    let has_query = !query.is_empty();
    let no_match = has_query && match_count == 0;
    let count = search_count_text(match_count, active, has_query);
    let out = overlay::show_with_margin(
        ctx,
        Id::unique("ms-search"),
        Kind::Search { pane },
        Some(Margin::symmetric(12, 0)),
        |ui| {
            ui.set_height(overlay::SEARCH_HEIGHT - 2.0);
            ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
            let mut focused = false;
            ui.horizontal_centered(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(metrics::ICON, metrics::ICON), Sense::hover());
                icons::paint_in(ui.painter(), icon_rect, Icon::Search, color(tokens.text3));
                let reserved = 4.0 * metrics::SPACE_2 + 3.0 * metrics::ICON_BUTTON + 64.0;
                let field = ui.add(
                    TextEdit::singleline(query)
                        .frame(Frame::NONE)
                        .font(fonts::body_sized(14.0))
                        .min_size(vec2(0.0, 24.0))
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(RichText::new(tr("search.placeholder")).color(color(tokens.text3)))
                        .desired_width((ui.available_width() - reserved).max(40.0)),
                );
                if request_focus {
                    field.request_focus();
                }
                focused = field.has_focus();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if widgets::icon_button(ui, Icon::X, tr("search.close")).clicked() {
                        output.close = true;
                    }
                    if widgets::icon_button(ui, Icon::ChevronDown, tr("search.next")).clicked() {
                        output.next = true;
                    }
                    if widgets::icon_button(ui, Icon::ChevronUp, tr("search.prev")).clicked() {
                        output.prev = true;
                    }
                    ui.add_space(metrics::SPACE_1);
                    let ink = if no_match { tokens.danger } else { tokens.text2 };
                    ui.label(
                        RichText::new(count.as_str())
                            .font(fonts::body_sized(metrics::TEXT_CAPTION))
                            .color(color(ink)),
                    );
                });
            });
            focused
        },
    );
    if out.dismissed {
        output.close = true;
    }
    let ring = if no_match {
        Some(tokens.danger)
    } else if out.inner {
        Some(tokens.accent)
    } else {
        None
    };
    if let Some(ring) = ring {
        ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("ms-search-ring")))
            .rect_stroke(
                out.rect.shrink(1.0),
                CornerRadius::same(metrics::RADIUS_POPOVER),
                Stroke::new(1.5, color(ring)),
                StrokeKind::Inside,
            );
    }
    ctx.input_mut(|input| {
        if input.consume_key(Modifiers::SHIFT, Key::Enter) {
            output.prev = true;
        }
        if input.consume_key(Modifiers::NONE, Key::Enter) || input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            output.next = true;
        }
        if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            output.prev = true;
        }
    });
    output
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameOutcome {
    Pending,
    Commit,
    Cancel,
}

pub fn rename_tab_inline(
    ctx: &egui::Context,
    tab: Rect,
    text: &mut String,
    request_focus: bool,
) -> RenameOutcome {
    let tokens = theme::tokens(ctx);
    let window = ctx.content_rect();
    let mut outcome = RenameOutcome::Pending;
    let field_rect = Rect::from_center_size(
        tab.center(),
        vec2((tab.width() - 8.0).max(120.0), 22.0),
    );
    Area::new(Id::unique("ms-rename-tab"))
        .order(Order::Foreground)
        .fixed_pos(field_rect.min)
        .constrain_to(window)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(field_rect.size(), Sense::hover());
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(metrics::RADIUS_CHIP),
                color(tokens.bg),
            );
            let mut inner_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(6.0, 0.0)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            let mut edit = TextEdit::singleline(text)
                .frame(Frame::NONE)
                .font(fonts::medium(metrics::TEXT_BODY))
                .desired_width(rect.width() - 12.0)
                .align(egui::Align2::LEFT_CENTER);
            edit = edit.margin(Margin::ZERO);
            let output = edit.show(&mut inner_ui);
            if request_focus {
                output.response.request_focus();
                let end = text.chars().count();
                let mut state = output.state.clone();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(end),
                )));
                state.store(ui.ctx(), output.response.id);
            }
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(metrics::RADIUS_CHIP),
                Stroke::new(2.0, color(tokens.accent)),
                StrokeKind::Inside,
            );
        });
    let hint_rect = Rect::from_min_size(
        pos2(field_rect.left(), tab.bottom() + metrics::SPACE_1),
        vec2(240.0, overlay::HINT_HEIGHT),
    );
    Area::new(Id::unique("ms-rename-tab-hint"))
        .order(Order::Foreground)
        .fixed_pos(hint_rect.min)
        .constrain_to(window)
        .show(ctx, |ui| {
            overlay::frame_with_margin(&tokens, Elevation::Popover, Margin::symmetric(10, 4)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr("rename_tab.title"))
                            .font(fonts::body())
                            .color(color(tokens.text2)),
                    );
                    icon_keycap(ui, Icon::Return);
                    ui.label(
                        RichText::new(tr("rename.save"))
                            .font(fonts::body())
                            .color(color(tokens.text3)),
                    );
                    widgets::keycap(ui, "Esc");
                    ui.label(
                        RichText::new(tr("rename.cancel"))
                            .font(fonts::body())
                            .color(color(tokens.text3)),
                    );
                });
            });
        });
    ctx.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::Enter) {
            outcome = RenameOutcome::Commit;
        } else if input.consume_key(Modifiers::NONE, Key::Escape) {
            outcome = RenameOutcome::Cancel;
        }
    });
    outcome
}

pub fn rename_pane_popover(
    ctx: &egui::Context,
    title: Rect,
    text: &mut String,
    request_focus: bool,
) -> RenameOutcome {
    let tokens = theme::tokens(ctx);
    let mut outcome = RenameOutcome::Pending;
    let out = overlay::show(ctx, Id::unique("ms-rename-pane"), Kind::RenamePane { title }, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.label(
            RichText::new(tr("rename_pane.title"))
                .font(fonts::semibold(metrics::TEXT_BODY))
                .color(color(tokens.text1)),
        );
        ui.add_space(metrics::SPACE_2);
        let field = widgets::text_input(ui, text, tr("rename_pane.placeholder"));
        if request_focus {
            field.request_focus();
            let end = text.chars().count();
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), field.id) {
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(end),
                )));
                state.store(ui.ctx(), field.id);
            }
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(tr("rename_pane.note"))
                .font(fonts::body_sized(metrics::TEXT_CAPTION))
                .color(color(tokens.text3)),
        );
        ui.add_space(metrics::SPACE_3);
        right_row(ui, metrics::BUTTON_HEIGHT_DIALOG, |ui| {
            ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
            if widgets::button(ui, ButtonKind::Primary, tr("rename_pane.confirm")).clicked() {
                outcome = RenameOutcome::Commit;
            }
            if widgets::button(ui, ButtonKind::Ghost, tr("common.cancel")).clicked() {
                outcome = RenameOutcome::Cancel;
            }
        });
    });
    if out.dismissed && outcome == RenameOutcome::Pending {
        outcome = RenameOutcome::Cancel;
    }
    if outcome == RenameOutcome::Pending
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
    {
        outcome = RenameOutcome::Commit;
    }
    outcome
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteRow {
    pub id: usize,
    pub label: String,
    pub icon: Icon,
    pub group: String,
    pub shortcut: Option<String>,
    pub positions: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaletteOutput {
    pub chosen: Option<usize>,
    pub close: bool,
}

pub fn shortcut_keys(shortcut: &str) -> Vec<String> {
    shortcut
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) if part.chars().count() > 1 => {
                    first.to_uppercase().chain(chars).collect::<String>()
                }
                Some(first) => first.to_uppercase().collect::<String>(),
                None => String::new(),
            }
        })
        .collect()
}

pub fn highlight_segments(label: &str, positions: &[usize]) -> Vec<(String, bool)> {
    let mut segments: Vec<(String, bool)> = Vec::new();
    for (index, ch) in label.chars().enumerate() {
        let hit = positions.contains(&index);
        match segments.last_mut() {
            Some((text, flag)) if *flag == hit => text.push(ch),
            _ => segments.push((ch.to_string(), hit)),
        }
    }
    segments
}

pub fn palette_height(rows: usize, groups: usize) -> f32 {
    let list = rows.min(8) as f32 * metrics::LIST_ROW + groups as f32 * 28.0;
    52.0 + 1.0 + list.max(96.0) + 8.0 + 34.0
}

pub struct PaletteView<'a> {
    pub query: &'a mut String,
    pub selected: &'a mut usize,
    pub request_focus: bool,
    pub rows: &'a [PaletteRow],
}

pub fn palette(ctx: &egui::Context, view: PaletteView) -> PaletteOutput {
    let tokens = theme::tokens(ctx);
    let PaletteView {
        query,
        selected,
        request_focus,
        rows,
    } = view;
    let mut output = PaletteOutput::default();
    let mut moved = false;
    ctx.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::ArrowDown) && !rows.is_empty() {
            *selected = (*selected + 1).min(rows.len() - 1);
            moved = true;
        }
        if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            *selected = selected.saturating_sub(1);
            moved = true;
        }
        if input.consume_key(Modifiers::NONE, Key::Enter) {
            output.chosen = rows.get(*selected).map(|row| row.id);
        }
    });
    let scrim = Area::new(Id::unique("ms-palette-scrim"))
        .order(Order::Middle)
        .fixed_pos(ctx.content_rect().min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(ctx.content_rect().size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_black_alpha(tokens.scrim_alpha / 2),
            );
            response
        });
    if scrim.inner.clicked() {
        output.close = true;
    }
    let out = overlay::show_with_margin(
        ctx,
        Id::unique("ms-palette"),
        Kind::Palette,
        Some(Margin::ZERO),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(vec2(width, 52.0), Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(metrics::SPACE_4);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                icons::paint_in(ui.painter(), icon_rect, Icon::Search, color(tokens.text2));
                ui.add_space(metrics::SPACE_3);
                let field = ui.add(
                    TextEdit::singleline(query)
                        .frame(Frame::NONE)
                        .font(fonts::body_sized(15.0))
                        .min_size(vec2(0.0, 28.0))
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(RichText::new(tr("palette.placeholder")).color(color(tokens.text3)))
                        .desired_width(width - 16.0 - 18.0 - 12.0 - 52.0 - 16.0),
                );
                if request_focus {
                    field.request_focus();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(metrics::SPACE_4);
                    widgets::keycap(ui, "Esc");
                });
            });
            let (line, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
            ui.painter().rect_filled(line, CornerRadius::ZERO, color(tokens.line));
            ui.add_space(4.0);
            if rows.is_empty() {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 96.0), Sense::hover());
                let shown: String = query.trim().chars().take(40).collect();
                ui.painter().text(
                    rect.center() - vec2(0.0, 9.0),
                    egui::Align2::CENTER_CENTER,
                    tr_args("palette.no_match", &[("query", &shown)]),
                    fonts::body_sized(metrics::TEXT_HEADING),
                    color(tokens.text2),
                );
                ui.painter().text(
                    rect.center() + vec2(0.0, 12.0),
                    egui::Align2::CENTER_CENTER,
                    tr("palette.no_match_hint"),
                    fonts::body_sized(metrics::TEXT_CAPTION),
                    color(tokens.text3),
                );
            } else {
                let visible_height = (ctx.content_rect().height() * 0.55).clamp(120.0, 8.0 * metrics::LIST_ROW + 84.0);
                egui::ScrollArea::vertical()
                    .id_salt("ms-palette-rows")
                    .max_height(visible_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut last_group: Option<&str> = None;
                        for (index, row) in rows.iter().enumerate() {
                            if last_group != Some(row.group.as_str()) {
                                last_group = Some(row.group.as_str());
                                let (rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
                                ui.painter().text(
                                    rect.left_center() + vec2(16.0, 4.0),
                                    egui::Align2::LEFT_CENTER,
                                    row.group.to_uppercase(),
                                    fonts::medium(11.5),
                                    color(tokens.text3),
                                );
                            }
                            palette_row(ui, &tokens, row, index == *selected, width, moved, &mut output, index, selected);
                        }
                    });
            }
            ui.add_space(4.0);
            let (footer, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
            let radius = metrics::RADIUS_POPOVER.saturating_sub(1);
            ui.painter().rect_filled(
                footer,
                CornerRadius { nw: 0, ne: 0, sw: radius, se: radius },
                color(tokens.s1),
            );
            ui.painter().hline(footer.x_range(), footer.top(), Stroke::new(1.0, color(tokens.line)));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer.shrink2(vec2(12.0, 0.0)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            child.spacing_mut().item_spacing.x = metrics::SPACE_1;
            icon_keycap(&mut child, Icon::ArrowUp);
            icon_keycap(&mut child, Icon::ArrowDown);
            child.label(
                RichText::new(tr("palette.navigate"))
                    .font(fonts::body_sized(metrics::TEXT_CAPTION))
                    .color(color(tokens.text2)),
            );
            child.add_space(metrics::SPACE_2);
            icon_keycap(&mut child, Icon::Return);
            child.label(
                RichText::new(tr("palette.run"))
                    .font(fonts::body_sized(metrics::TEXT_CAPTION))
                    .color(color(tokens.text2)),
            );
            child.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(tr_plural("palette.results", rows.len() as u64))
                        .font(fonts::body_sized(metrics::TEXT_CAPTION))
                        .color(color(tokens.text3)),
                );
            });
        },
    );
    if out.dismissed {
        output.close = true;
    }
    output
}

#[allow(clippy::too_many_arguments)]
fn palette_row(
    ui: &mut Ui,
    tokens: &UiTokens,
    row: &PaletteRow,
    is_selected: bool,
    width: f32,
    moved: bool,
    output: &mut PaletteOutput,
    index: usize,
    selected: &mut usize,
) {
    let (outer, response) = ui.allocate_exact_size(vec2(width, metrics::LIST_ROW), Sense::click());
    let rect = outer.shrink2(vec2(6.0, 0.0));
    if is_selected {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(metrics::RADIUS_CONTROL),
            color(tokens.accent_soft),
        );
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(metrics::RADIUS_CONTROL),
            color(tokens.s3),
        );
    }
    let icon_color = if is_selected { color(tokens.accent_text) } else { color(tokens.text2) };
    icons::paint_in(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(metrics::ICON, metrics::ICON)),
        row.icon,
        icon_color,
    );
    let mut job = egui::text::LayoutJob::default();
    for (text, hit) in highlight_segments(&row.label, &row.positions) {
        job.append(
            &text,
            0.0,
            egui::TextFormat {
                font_id: if hit { fonts::semibold(metrics::TEXT_HEADING) } else { fonts::body_sized(metrics::TEXT_HEADING) },
                color: if hit { color(tokens.accent_text) } else { color(tokens.text1) },
                ..Default::default()
            },
        );
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(
        pos2(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color(tokens.text1),
    );
    if let Some(shortcut) = &row.shortcut {
        let mut x = rect.right() - 10.0;
        for key in shortcut_keys(shortcut).iter().rev() {
            let galley = ui.painter().layout_no_wrap(
                key.clone(),
                fonts::medium(metrics::TEXT_MICRO),
                color(tokens.text2),
            );
            let w = (galley.size().x + 12.0).max(metrics::KEYCAP_HEIGHT);
            let cap = Rect::from_min_size(
                pos2(x - w, rect.center().y - metrics::KEYCAP_HEIGHT / 2.0),
                vec2(w, metrics::KEYCAP_HEIGHT),
            );
            ui.painter().rect_filled(cap, CornerRadius::same(metrics::RADIUS_CHIP), color(tokens.s3));
            ui.painter().rect_stroke(
                cap,
                CornerRadius::same(metrics::RADIUS_CHIP),
                Stroke::new(1.0, color(tokens.line2)),
                StrokeKind::Inside,
            );
            ui.painter().galley(
                pos2(cap.center().x - galley.size().x / 2.0, cap.center().y - galley.size().y / 2.0),
                galley,
                color(tokens.text2),
            );
            x -= w + 4.0;
        }
    }
    if is_selected && moved {
        response.scroll_to_me(None);
    }
    if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
        *selected = index;
    }
    if response.clicked() {
        output.chosen = Some(row.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt_pass(ctx: &egui::Context, time: f64, keys: &[Key], spec: &McpPromptSpec) -> McpPromptOutcome {
        let events = keys
            .iter()
            .flat_map(|key| {
                [true, false].map(|pressed| egui::Event::Key {
                    key: *key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
            })
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut outcome = McpPromptOutcome::Pending;
        let mut text = String::new();
        let mut output = ctx.run_pass(input, |ctx| outcome = mcp_prompt(ctx, spec, &mut text));
        output.textures_delta.clear();
        outcome
    }

    fn outcome_after_tabs(tabs: usize) -> McpPromptOutcome {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let spec = McpPromptSpec {
            title: "Run",
            agent: "agent",
            body: "body",
            detail: Some("ls"),
            kind: McpPromptKind::Permission { allow_remember: true },
        };
        let mut time = 0.0;
        let mut step = |keys: &[Key]| {
            time += 0.1;
            prompt_pass(&ctx, time, keys, &spec)
        };
        step(&[]);
        step(&[]);
        for _ in 0..tabs {
            step(&[Key::Tab]);
            step(&[]);
        }
        step(&[Key::Enter])
    }

    #[test]
    fn tab_moves_between_the_permission_buttons_starting_on_deny() {
        assert_eq!(outcome_after_tabs(0), McpPromptOutcome::Deny);
        let one = outcome_after_tabs(1);
        let two = outcome_after_tabs(2);
        let mut seen = [one, two];
        seen.sort_by_key(|outcome| format!("{outcome:?}"));
        assert_eq!(seen, [McpPromptOutcome::AllowOnce, McpPromptOutcome::AllowSession]);
        assert_eq!(outcome_after_tabs(3), McpPromptOutcome::Deny);
    }

    #[test]
    fn shortcuts_split_into_capitalized_keycaps() {
        assert_eq!(shortcut_keys("ctrl+shift+e"), vec!["Ctrl", "Shift", "E"]);
        assert_eq!(shortcut_keys("alt+PageUp"), vec!["Alt", "PageUp"]);
        assert_eq!(shortcut_keys(""), Vec::<String>::new());
        assert_eq!(shortcut_keys("ctrl++"), vec!["Ctrl"]);
    }

    #[test]
    fn highlight_segments_group_consecutive_matches() {
        assert_eq!(
            highlight_segments("Split down", &[0, 1]),
            vec![("Sp".to_string(), true), ("lit down".to_string(), false)]
        );
        assert_eq!(
            highlight_segments("abc", &[0, 2]),
            vec![("a".to_string(), true), ("b".to_string(), false), ("c".to_string(), true)]
        );
        assert_eq!(highlight_segments("", &[1]), Vec::<(String, bool)>::new());
        assert_eq!(highlight_segments("añb", &[1]).len(), 3);
    }

    #[test]
    fn the_search_count_reads_naturally_and_marks_misses() {
        assert_eq!(search_count_text(3, Some(1), true), "2 of 3");
        assert_eq!(search_count_text(3, None, true), "1 of 3");
        assert_eq!(search_count_text(0, None, true), "No matches");
        assert_eq!(search_count_text(0, None, false), "");
    }

    #[test]
    fn the_palette_height_is_bounded_by_eight_rows() {
        let tall = palette_height(40, 4);
        let eight = palette_height(8, 4);
        assert_eq!(tall, eight);
        assert!(palette_height(0, 0) >= 52.0 + 96.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRow {
    pub label: String,
    pub detail: String,
    pub kind: String,
    pub positions: Vec<usize>,
}

pub struct CompletionView<'a> {
    pub rows: &'a [CompletionRow],
    pub selected: usize,
    pub anchor: Rect,
}

pub const COMPLETION_MAX_VISIBLE: usize = 10;

pub fn completion_window(total: usize, selected: usize) -> std::ops::Range<usize> {
    let visible = total.min(COMPLETION_MAX_VISIBLE);
    let selected = selected.min(total.saturating_sub(1));
    let start = selected.saturating_sub(visible.saturating_sub(1)).min(total - visible);
    start..start + visible
}

pub fn completion_popup(ctx: &egui::Context, view: CompletionView) -> Rect {
    let tokens = theme::tokens(ctx);
    let CompletionView { rows, selected, anchor } = view;
    let range = completion_window(rows.len(), selected);
    let out = overlay::show_with_margin(
        ctx,
        Id::unique("ms-completion"),
        Kind::Completion { anchor },
        Some(Margin::ZERO),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            ui.add_space(4.0);
            for index in range.clone() {
                completion_row(ui, &tokens, &rows[index], index == selected, width);
            }
            ui.add_space(4.0);
            let (footer, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
            let radius = metrics::RADIUS_POPOVER.saturating_sub(1);
            ui.painter().rect_filled(footer, CornerRadius { nw: 0, ne: 0, sw: radius, se: radius }, color(tokens.s1));
            ui.painter().hline(footer.x_range(), footer.top(), Stroke::new(1.0, color(tokens.line)));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer.shrink2(vec2(12.0, 0.0)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            child.spacing_mut().item_spacing.x = metrics::SPACE_1;
            let caption = |text: &str| {
                RichText::new(text.to_string()).font(fonts::body_sized(metrics::TEXT_CAPTION)).color(color(tokens.text2))
            };
            icon_keycap(&mut child, Icon::ArrowUp);
            icon_keycap(&mut child, Icon::ArrowDown);
            child.label(caption(tr("completion.hint_navigate")));
            child.add_space(metrics::SPACE_2);
            widgets::keycap(&mut child, "Tab");
            child.label(caption(tr("completion.hint_accept")));
            child.add_space(metrics::SPACE_2);
            widgets::keycap(&mut child, "Esc");
            child.label(caption(tr("completion.hint_close")));
        },
    );
    out.rect
}

fn completion_row(ui: &mut Ui, tokens: &UiTokens, row: &CompletionRow, is_selected: bool, width: f32) {
    let (outer, _) = ui.allocate_exact_size(vec2(width, metrics::MENU_ROW), Sense::hover());
    let rect = outer.shrink2(vec2(6.0, 0.0));
    if is_selected {
        ui.painter().rect_filled(rect, CornerRadius::same(metrics::RADIUS_CONTROL), color(tokens.accent_soft));
    }
    ui.painter().text(
        pos2(rect.left() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &row.kind,
        fonts::medium(metrics::TEXT_MICRO),
        if is_selected { color(tokens.accent_text) } else { color(tokens.text3) },
    );
    let mut job = egui::text::LayoutJob::default();
    for (text, hit) in highlight_segments(&row.label, &row.positions) {
        job.append(
            &text,
            0.0,
            egui::TextFormat {
                font_id: if hit { fonts::semibold(metrics::TEXT_BODY) } else { fonts::body_sized(metrics::TEXT_BODY) },
                color: if hit { color(tokens.accent_text) } else { color(tokens.text1) },
                ..Default::default()
            },
        );
    }
    job.wrap.max_width = (rect.width() - 76.0 - 90.0).max(40.0);
    job.wrap.max_rows = 1;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(pos2(rect.left() + 68.0, rect.center().y - galley.size().y / 2.0), galley, color(tokens.text1));
    if !row.detail.is_empty() {
        let detail: String = row.detail.chars().take(28).collect();
        ui.painter().text(
            pos2(rect.right() - 8.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            detail,
            fonts::body_sized(metrics::TEXT_CAPTION),
            color(tokens.text3),
        );
    }
}

#[cfg(test)]
mod completion_tests {
    use super::*;

    #[test]
    fn the_window_keeps_the_selection_visible_and_never_exceeds_the_cap() {
        assert_eq!(completion_window(3, 0), 0..3);
        assert_eq!(completion_window(3, 2), 0..3);
        assert_eq!(completion_window(25, 0), 0..10);
        assert_eq!(completion_window(25, 9), 0..10);
        assert_eq!(completion_window(25, 10), 1..11);
        assert_eq!(completion_window(25, 24), 15..25);
        assert_eq!(completion_window(25, 999), 15..25);
        assert_eq!(completion_window(0, 0), 0..0);
    }
}
