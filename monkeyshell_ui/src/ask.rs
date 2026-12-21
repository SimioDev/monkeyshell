use egui::{
    Align, CornerRadius, Frame, Id, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::fonts;
use crate::i18n::{tr, tr_args};
use crate::icons::{self, Icon};
use crate::markdown::{self, Block};
use crate::metrics;
use crate::overlay::{self, Kind};
use crate::theme::{self, color};
use crate::tokens::UiTokens;
use crate::widgets::{self, ButtonKind, ChipKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Compose,
    Waiting,
    Streaming,
    Done,
    Failed,
}

pub fn phase_of(composing: bool, running: bool, failed: bool, has_text: bool) -> Phase {
    if composing {
        Phase::Compose
    } else if failed {
        Phase::Failed
    } else if running {
        if has_text { Phase::Streaming } else { Phase::Waiting }
    } else {
        Phase::Done
    }
}

pub fn status_chip(phase: Phase, elapsed: Option<&str>) -> Option<(ChipKind, String)> {
    match phase {
        Phase::Compose => None,
        Phase::Waiting | Phase::Streaming => Some((
            ChipKind::Accent,
            match elapsed {
                Some(time) => tr_args("ask.thinking_for", &[("time", time)]),
                None => tr("ask.thinking").to_string(),
            },
        )),
        Phase::Done => Some((ChipKind::Success, tr("ask.done").to_string())),
        Phase::Failed => Some((ChipKind::Danger, tr("ask.failed").to_string())),
    }
}

const CODE_PREFIX: &str = "@code:";

pub fn failure_detail(message: &str) -> String {
    let Some(code) = message.strip_prefix(CODE_PREFIX) else {
        return message.to_string();
    };
    let (name, arg) = code.split_once(':').unwrap_or((code, ""));
    match name {
        "claude_error" => tr("ask.err.claude_error").to_string(),
        "provider_unverified" => tr_args("ask.err.provider_unverified", &[("agent", arg)]),
        "provider_misconfigured" => tr("ask.err.provider_misconfigured").to_string(),
        "tool_access_required" => tr_args("ask.err.tool_access_required", &[("agent", arg)]),
        "claude_failed" => tr("ask.failed_claude").to_string(),
        "command_failed" => tr("ask.failed_plugin").to_string(),
        "start_failed" => {
            let (program, error) = arg.split_once('\u{1f}').unwrap_or((arg, ""));
            tr_args("ask.err.start_failed", &[("program", program), ("error", error)])
        }
        "timeout" => tr_args("ask.err.timeout", &[("seconds", arg)]),
        "output_cap" => tr_args("ask.err.output_cap", &[("bytes", arg)]),
        _ => tr("ask.err.unknown").to_string(),
    }
}

pub fn failure_copy(message: &str, not_found: &str, nothing: &str, plugin: Option<&str>) -> (String, String, bool) {
    if message == not_found {
        return (
            tr("ask.cli_missing.title").to_string(),
            tr("ask.cli_missing.body").to_string(),
            true,
        );
    }
    if message == nothing {
        return (
            tr("ask.nothing.title").to_string(),
            tr("ask.nothing.body").to_string(),
            false,
        );
    }
    let detail = failure_detail(message);
    match plugin {
        Some(name) => {
            let generic = tr("ask.plugin_failed");
            let body = if detail.trim().is_empty() { generic.to_string() } else { format!("{generic}\n\n{detail}") };
            (name.to_string(), body, false)
        }
        None => (tr("ask.error.title").to_string(), detail, false),
    }
}

pub fn first_command_line(block: &str) -> Option<String> {
    let line = block.lines().find(|line| !line.trim().is_empty())?.trim();
    let cleaned: String = line.chars().filter(|c| !c.is_control()).collect();
    let max = 72;
    if cleaned.chars().count() > max {
        let mut cut: String = cleaned.chars().take(max - 1).collect();
        cut.push('\u{2026}');
        Some(cut)
    } else {
        Some(cleaned)
    }
}

pub struct ComposeView<'a> {
    pub question: &'a mut String,
    pub include_last: &'a mut bool,
    pub block_text: &'a str,
    pub exit_code: Option<i32>,
    pub request_focus: bool,
    pub preview: &'a str,
    pub sent_chars: usize,
    pub can_send: bool,
    pub send_hint: &'a str,
    pub max_question_chars: usize,
    pub privacy: &'a str,
}

pub struct FailureView<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub offer_settings: bool,
}

pub enum Body<'a> {
    Compose(ComposeView<'a>),
    Answer { blocks: &'a [Block], footer: Option<&'a str>, tooltip: Option<&'a str> },
    Failed(FailureView<'a>),
}

pub struct AskView<'a> {
    pub title: &'a str,
    pub phase: Phase,
    pub chip_elapsed: Option<&'a str>,
    pub model: Option<&'a str>,
    pub badge: Option<&'a str>,
    pub body: Body<'a>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskOutput {
    pub close: bool,
    pub send: bool,
    pub copy_answer: bool,
    pub ask_again: bool,
    pub open_settings: bool,
    pub markdown: Vec<markdown::Action>,
}

const HEADER_HEIGHT: f32 = 44.0;
const FOOTER_HEIGHT: f32 = 52.0;
const SUGGESTIONS: [&str; 3] = ["ask.suggest.explain", "ask.suggest.next", "ask.suggest.summarize"];

fn caption(text: impl Into<String>, tokens: &UiTokens) -> RichText {
    RichText::new(text)
        .font(fonts::body_sized(metrics::TEXT_CAPTION))
        .color(color(tokens.text3))
}

fn draw_chip(ui: &mut Ui, kind: ChipKind, text: &str, pulse: bool, tokens: &UiTokens) {
    if pulse {
        let t = ui.input(|i| i.time);
        let alpha = 0.775 + 0.225 * ((t * std::f64::consts::TAU / 1.2).sin() as f32);
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 3.5, color(tokens.accent_text).gamma_multiply(alpha));
        ui.add_space(-2.0);
    }
    widgets::chip(ui, kind, text);
}

pub fn show(ctx: &egui::Context, view: AskView) -> AskOutput {
    let tokens = theme::tokens(ctx);
    let mut output = AskOutput::default();
    let window = ctx.content_rect();
    let compact = window.width() <= overlay::BOTTOM_SHEET_WIDTH;
    let total_max = if compact {
        window.height() * 0.6
    } else {
        window.height() - overlay::ASK_TOP - overlay::EDGE
    };
    let AskView { title, phase, chip_elapsed, model, badge, body } = view;
    let footer_reserved = match &body {
        Body::Compose(_) => 0.0,
        Body::Answer { .. } => FOOTER_HEIGHT,
        Body::Failed(_) => FOOTER_HEIGHT,
    };
    let body_max = (total_max - HEADER_HEIGHT - footer_reserved - 4.0).max(80.0);
    let out = overlay::show_with_margin(ctx, Id::unique("ms-ask"), Kind::Ask, Some(Margin::ZERO), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(vec2(width, HEADER_HEIGHT), Sense::hover());
        let mut head = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(header.shrink2(vec2(16.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        head.spacing_mut().item_spacing.x = metrics::SPACE_2;
        let (icon_rect, _) = head.allocate_exact_size(vec2(metrics::ICON, metrics::ICON), Sense::hover());
        icons::paint_in(head.painter(), icon_rect, Icon::Sparkle, color(tokens.accent_text));
        head.label(
            RichText::new(title)
                .font(fonts::semibold(metrics::TEXT_TITLE))
                .color(color(tokens.text1)),
        );
        if let Some((kind, text)) = status_chip(phase, chip_elapsed) {
            draw_chip(&mut head, kind, &text, matches!(phase, Phase::Waiting | Phase::Streaming), &tokens);
        }
        if let Some(badge) = badge {
            widgets::chip(&mut head, ChipKind::Warning, badge);
        }
        if let Some(model) = model {
            head.label(caption(model, &tokens));
        }
        head.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::X, tr("ask.close")).clicked() {
                output.close = true;
            }
        });
        let (line, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
        ui.painter().rect_filled(line, CornerRadius::ZERO, color(tokens.line));
        match body {
            Body::Compose(compose) => compose_body(ui, &tokens, compose, &mut output),
            Body::Answer { blocks, footer, tooltip } => {
                let waiting = phase == Phase::Waiting;
                answer_body(ui, &tokens, blocks, waiting, phase, body_max, &mut output);
                footer_row(ui, &tokens, phase, footer, tooltip, width, &mut output);
            }
            Body::Failed(failure) => failed_body(ui, &tokens, failure, width, &mut output),
        }
    });
    if out.dismissed {
        output.close = true;
    }
    output
}

fn compose_body(ui: &mut Ui, tokens: &UiTokens, view: ComposeView, output: &mut AskOutput) {
    let ComposeView {
        question,
        include_last,
        block_text,
        exit_code,
        request_focus,
        preview,
        sent_chars,
        can_send,
        send_hint,
        max_question_chars,
        privacy,
    } = view;
    Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let has_block = !block_text.trim().is_empty();
        if let Some(command) = first_command_line(block_text) {
            Frame::new()
                .fill(color(tokens.s1))
                .stroke(Stroke::new(1.0, color(tokens.line)))
                .corner_radius(CornerRadius::same(metrics::RADIUS_CONTROL))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        icons::paint_in(ui.painter(), r, Icon::Terminal, color(tokens.text3));
                        ui.label(
                            RichText::new(command)
                                .font(egui::FontId::monospace(12.5))
                                .color(color(tokens.text1)),
                        );
                        if let Some(code) = exit_code {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                widgets::chip(
                                    ui,
                                    if code == 0 { ChipKind::Success } else { ChipKind::Danger },
                                    &tr_args("ask.exit_code", &[("code", &code.to_string())]),
                                );
                            });
                        }
                    });
                });
            ui.add_space(metrics::SPACE_3);
        }
        ui.add_enabled_ui(has_block, |ui| {
            widgets::checkbox(ui, include_last, tr("ask.include_last"));
        });
        ui.add_space(metrics::SPACE_2);
        preview_row(ui, tokens, preview, sent_chars);
        ui.add_space(metrics::SPACE_3);
        let input_frame = Frame::new()
            .fill(color(tokens.s1))
            .corner_radius(CornerRadius::same(metrics::RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(10, 8));
        let mut prepared = input_frame.begin(ui);
        let response = {
            let content = &mut prepared.content_ui;
            content.set_width(content.available_width());
            content.add(
                TextEdit::multiline(question)
                    .frame(Frame::NONE)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(max_question_chars)
                    .font(fonts::body_sized(13.5))
                    .hint_text(RichText::new(tr("ask.hint")).color(color(tokens.text3))),
            )
        };
        if request_focus {
            response.request_focus();
        }
        prepared.frame.stroke = if response.has_focus() {
            Stroke::new(2.0, color(tokens.accent))
        } else {
            Stroke::new(1.0, color(tokens.line2))
        };
        prepared.end(ui);
        ui.add_space(6.0);
        ui.label(caption(tr("ask.keys_hint"), tokens));
        ui.add_space(metrics::SPACE_3);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for key in SUGGESTIONS {
                let suggestion = tr(key);
                if suggestion_chip(ui, tokens, suggestion).clicked() {
                    *question = suggestion.to_string();
                    response.request_focus();
                }
            }
        });
        ui.add_space(metrics::SPACE_3);
        ui.label(caption(privacy, tokens));
        ui.add_space(metrics::SPACE_3);
        ui.horizontal(|ui| {
            if !can_send {
                ui.label(caption(send_hint, tokens));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                ui.add_enabled_ui(can_send, |ui| {
                    if widgets::button(ui, ButtonKind::Primary, tr("ask.send")).clicked() {
                        output.send = true;
                    }
                });
                if widgets::button(ui, ButtonKind::Ghost, tr("ask.cancel_esc")).clicked() {
                    output.close = true;
                }
            });
        });
    });
}

fn suggestion_chip(ui: &mut Ui, tokens: &UiTokens, text: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        fonts::body_sized(metrics::TEXT_CAPTION),
        color(tokens.text2),
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 20.0, 24.0), Sense::click());
    let hot = response.hovered();
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(12),
        if hot { color(tokens.s3) } else { color(tokens.s2) },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, color(tokens.line2)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color(if hot { tokens.text1 } else { tokens.text2 }),
    );
    response
}

fn preview_row(ui: &mut Ui, tokens: &UiTokens, preview: &str, sent_chars: usize) {
    let id = ui.make_persistent_id("ask-preview-open");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if response.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let ink = if response.hovered() { tokens.text1 } else { tokens.text2 };
    icons::paint_in(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(14.0, 14.0)),
        if open { Icon::ChevronDown } else { Icon::ChevronRight },
        color(ink),
    );
    ui.painter().text(
        pos2(rect.left() + 22.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        tr("ask.preview"),
        fonts::body_sized(metrics::TEXT_SMALL),
        color(ink),
    );
    ui.painter().text(
        pos2(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        tr_args("ask.characters", &[("count", &sent_chars.to_string())]),
        fonts::body_sized(metrics::TEXT_CAPTION),
        color(tokens.text3),
    );
    if open {
        ui.add_space(4.0);
        Frame::new()
            .fill(color(tokens.s1))
            .stroke(Stroke::new(1.0, color(tokens.line)))
            .corner_radius(CornerRadius::same(metrics::RADIUS_CONTROL))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("ask-preview-scroll")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(preview)
                                    .font(egui::FontId::monospace(11.5))
                                    .color(color(tokens.text2)),
                            )
                            .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    });
            });
    }
}

fn answer_body(
    ui: &mut Ui,
    tokens: &UiTokens,
    blocks: &[Block],
    waiting: bool,
    phase: Phase,
    body_max: f32,
    output: &mut AskOutput,
) {
    Frame::new().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if waiting {
            skeleton(ui, tokens);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("ask-answer-scroll")
            .max_height(body_max - 28.0)
            .auto_shrink([false, true])
            .stick_to_bottom(phase == Phase::Streaming)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                output.markdown.extend(markdown::show(ui, blocks));
            });
    });
}

fn skeleton(ui: &mut Ui, tokens: &UiTokens) {
    let t = ui.input(|i| i.time);
    let alpha = 0.775 + 0.225 * ((t * std::f64::consts::TAU / 1.2).sin() as f32);
    for (index, fraction) in [0.92_f32, 0.78, 0.55].iter().enumerate() {
        if index > 0 {
            ui.add_space(10.0);
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() * fraction, 12.0), Sense::hover());
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            color(tokens.s3).gamma_multiply(alpha),
        );
    }
    ui.add_space(6.0);
}

fn footer_row(
    ui: &mut Ui,
    tokens: &UiTokens,
    phase: Phase,
    footer: Option<&str>,
    tooltip: Option<&str>,
    width: f32,
    output: &mut AskOutput,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, FOOTER_HEIGHT), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, color(tokens.line)));
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(16.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    if let Some(text) = footer {
        let response = row.label(caption(text, tokens));
        if let Some(tip) = tooltip {
            response.on_hover_text(tip);
        }
    }
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
        match phase {
            Phase::Done => {
                if widgets::button(ui, ButtonKind::Ghost, tr("ask.ask_again")).clicked() {
                    output.ask_again = true;
                }
                if widgets::button_with_icon(ui, ButtonKind::Secondary, Some(Icon::Copy), tr("ask.copy_answer")).clicked() {
                    output.copy_answer = true;
                }
            }
            _ => {
                if widgets::button(ui, ButtonKind::Secondary, tr("ask.cancel")).clicked() {
                    output.close = true;
                }
            }
        }
    });
}

fn failed_body(ui: &mut Ui, tokens: &UiTokens, failure: FailureView, width: f32, output: &mut AskOutput) {
    Frame::new().inner_margin(Margin::symmetric(16, 18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = metrics::SPACE_3;
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            icons::paint_in(ui.painter(), r, Icon::Warn, color(tokens.danger));
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(failure.title)
                        .font(fonts::semibold(metrics::TEXT_TITLE))
                        .color(color(tokens.text1)),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(failure.body)
                        .font(fonts::body_sized(13.5))
                        .color(color(tokens.text2)),
                );
            });
        });
    });
    let (rect, _) = ui.allocate_exact_size(vec2(width, FOOTER_HEIGHT), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, color(tokens.line)));
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(16.0, 0.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = metrics::SPACE_2;
    if widgets::button(&mut row, ButtonKind::Primary, tr("ask.retry")).clicked() {
        output.ask_again = true;
    }
    if failure.offer_settings
        && widgets::button(&mut row, ButtonKind::Secondary, tr("ask.open_features")).clicked()
    {
        output.open_settings = true;
    }
    if widgets::button(&mut row, ButtonKind::Ghost, tr("ask.close_button")).clicked() {
        output.close = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOT_FOUND: &str = "No supported AI agent CLI found. Install one, or turn off Ask AI in Preferences.";
    const NOTHING: &str = "Nothing to explain yet: run a command first.";

    #[test]
    fn the_phase_follows_the_state_with_failure_and_compose_taking_priority() {
        assert_eq!(phase_of(true, false, false, false), Phase::Compose);
        assert_eq!(phase_of(false, true, false, false), Phase::Waiting);
        assert_eq!(phase_of(false, true, false, true), Phase::Streaming);
        assert_eq!(phase_of(false, false, false, true), Phase::Done);
        assert_eq!(phase_of(false, false, true, true), Phase::Failed);
        assert_eq!(phase_of(false, true, true, true), Phase::Failed);
    }

    #[test]
    fn the_status_chip_names_the_state_and_shows_the_elapsed_time_only_while_thinking() {
        assert_eq!(status_chip(Phase::Compose, None), None);
        assert_eq!(
            status_chip(Phase::Waiting, Some("2.1s")),
            Some((ChipKind::Accent, "Thinking 2.1s".to_string()))
        );
        assert_eq!(
            status_chip(Phase::Streaming, None),
            Some((ChipKind::Accent, "Thinking".to_string()))
        );
        assert_eq!(status_chip(Phase::Done, Some("2s")), Some((ChipKind::Success, "Done".to_string())));
        assert_eq!(status_chip(Phase::Failed, None), Some((ChipKind::Danger, "Failed".to_string())));
    }

    #[test]
    fn failures_get_a_short_title_and_an_actionable_body() {
        let (title, body, settings) = failure_copy(NOT_FOUND, NOT_FOUND, NOTHING, None);
        assert_eq!(title, "AI agent CLI not found");
        assert!(body.contains("Preferences > Features"));
        assert!(settings);
        let (title, _, settings) = failure_copy(NOTHING, NOT_FOUND, NOTHING, None);
        assert_eq!(title, "Nothing to explain yet");
        assert!(!settings);
        let (title, body, _) = failure_copy("boom", NOT_FOUND, NOTHING, None);
        assert_eq!(title, "The assistant could not answer");
        assert_eq!(body, "boom");
    }

    #[test]
    fn a_plugin_failure_is_titled_with_the_plugin_and_never_says_claude() {
        let (title, body, settings) = failure_copy("@code:timeout:30", NOT_FOUND, NOTHING, Some("Shout"));
        assert_eq!(title, "Shout");
        assert!(body.starts_with("This plugin could not complete the task."), "{body}");
        assert!(body.ends_with("Stopped: it ran longer than 30 s"), "{body}");
        assert!(!settings);
        assert!(!body.contains("Claude"));
        let (_, body, _) = failure_copy("raw stderr", NOT_FOUND, NOTHING, Some("Shout"));
        assert!(body.ends_with("raw stderr"));
    }

    #[test]
    fn failure_codes_are_translated_and_unknown_ones_degrade_to_a_generic_text() {
        assert_eq!(failure_detail("@code:claude_error"), "The agent reported an error.");
        assert!(failure_detail("@code:provider_unverified:Codex").starts_with("Codex support is not verified"));
        assert!(failure_detail("@code:tool_access_required:Codex").contains("Allow tool access"));
        assert!(failure_detail("@code:provider_misconfigured").contains("[assistant.custom]"));
        assert_eq!(failure_detail("@code:output_cap:1000"), "Stopped: the output went over 1000 bytes");
        assert_eq!(failure_detail("@code:command_failed"), "The command exited with an error.");
        assert_eq!(failure_detail("@code:from_the_future"), "Something went wrong.");
        assert_eq!(failure_detail("plain stderr"), "plain stderr");
        assert_eq!(
            failure_detail("@code:start_failed:claude\u{1f}No such file or directory"),
            "Could not start `claude`: No such file or directory"
        );
        assert_eq!(failure_detail("@code:"), "Something went wrong.");
    }

    #[test]
    fn the_context_row_shows_the_first_non_empty_line_truncated() {
        assert_eq!(first_command_line("\n\n$ cargo build\nerror"), Some("$ cargo build".to_string()));
        assert_eq!(first_command_line("   \n"), None);
        let long = "x".repeat(200);
        let shown = first_command_line(&long).unwrap();
        assert_eq!(shown.chars().count(), 72);
        assert!(shown.ends_with('\u{2026}'));
        assert_eq!(first_command_line("a\u{1b}[31mb"), Some("a[31mb".to_string()));
    }
}
