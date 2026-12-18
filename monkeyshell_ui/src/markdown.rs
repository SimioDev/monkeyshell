#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    Bold(String),
    Code(String),
    Link { text: String, url: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Span>),
    Heading(Vec<Span>),
    Code { lang: String, text: String },
    List { ordered: bool, items: Vec<Vec<Span>> },
}

fn fence_of(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("```")?;
    Some(rest.trim())
}

fn heading_of(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    rest.strip_prefix(' ').map(str::trim)
}

fn list_marker_of(line: &str) -> Option<(bool, &str)> {
    let trimmed = line.trim_start();
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Some((false, rest.trim()));
        }
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits <= 9 {
        let rest = &trimmed[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((true, rest.trim()));
        }
    }
    None
}

fn find_from(chars: &[char], from: usize, pattern: &[char]) -> Option<usize> {
    if pattern.is_empty() || chars.len() < pattern.len() {
        return None;
    }
    (from..=chars.len() - pattern.len()).find(|&i| chars[i..i + pattern.len()] == *pattern)
}

fn is_url_char(c: char) -> bool {
    !c.is_whitespace() && !matches!(c, '<' | '>' | '"' | '`')
}

fn trim_url(url: &str) -> &str {
    url.trim_end_matches(['.', ',', ';', ':', ')', ']', '!', '?', '\'', '*'])
}

pub fn parse_inline(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans = Vec::new();
    let mut plain = String::new();
    let flush = |plain: &mut String, spans: &mut Vec<Span>| {
        if !plain.is_empty() {
            spans.push(Span::Text(std::mem::take(plain)));
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            let ticks = chars[i..].iter().take_while(|x| **x == '`').count();
            let pattern: Vec<char> = vec!['`'; ticks];
            if let Some(end) = find_from(&chars, i + ticks, &pattern)
                && end > i + ticks
            {
                flush(&mut plain, &mut spans);
                let body: String = chars[i + ticks..end].iter().collect();
                spans.push(Span::Code(body.trim().to_string()));
                i = end + ticks;
                continue;
            }
            plain.extend(std::iter::repeat_n('`', ticks));
            i += ticks;
            continue;
        }
        if (c == '*' || c == '_') && chars.get(i + 1) == Some(&c) {
            let pattern = [c, c];
            if let Some(end) = find_from(&chars, i + 2, &pattern)
                && end > i + 2
            {
                flush(&mut plain, &mut spans);
                let body: String = chars[i + 2..end].iter().collect();
                spans.push(Span::Bold(body));
                i = end + 2;
                continue;
            }
        }
        if c == '['
            && let Some(close) = find_from(&chars, i + 1, &[']'])
            && chars.get(close + 1) == Some(&'(')
            && let Some(paren) = find_from(&chars, close + 2, &[')'])
        {
            let label: String = chars[i + 1..close].iter().collect();
            let url: String = chars[close + 2..paren].iter().collect();
            if !label.is_empty() && !url.trim().is_empty() {
                flush(&mut plain, &mut spans);
                spans.push(Span::Link { text: label, url: url.trim().to_string() });
                i = paren + 1;
                continue;
            }
        }
        let at_word_start = i == 0 || !chars[i - 1].is_alphanumeric();
        if at_word_start && (starts_with_at(&chars, i, "https://") || starts_with_at(&chars, i, "http://")) {
            let end = (i..chars.len()).find(|&k| !is_url_char(chars[k])).unwrap_or(chars.len());
            let raw: String = chars[i..end].iter().collect();
            let url = trim_url(&raw).to_string();
            if url.chars().count() > "https://".len() {
                flush(&mut plain, &mut spans);
                let consumed = url.chars().count();
                spans.push(Span::Link { text: url.clone(), url });
                i += consumed;
                continue;
            }
        }
        plain.push(c);
        i += 1;
    }
    flush(&mut plain, &mut spans);
    spans
}

fn starts_with_at(chars: &[char], at: usize, pattern: &str) -> bool {
    pattern
        .chars()
        .enumerate()
        .all(|(offset, p)| chars.get(at + offset) == Some(&p))
}

pub fn parse(source: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut list: Option<(bool, Vec<String>)> = None;
    let mut code: Option<(String, Vec<String>)> = None;

    fn flush_paragraph(paragraph: &mut Vec<String>, blocks: &mut Vec<Block>) {
        if !paragraph.is_empty() {
            let text = paragraph.join(" ");
            blocks.push(Block::Paragraph(parse_inline(&text)));
            paragraph.clear();
        }
    }
    fn flush_list(list: &mut Option<(bool, Vec<String>)>, blocks: &mut Vec<Block>) {
        if let Some((ordered, items)) = list.take() {
            blocks.push(Block::List {
                ordered,
                items: items.iter().map(|item| parse_inline(item)).collect(),
            });
        }
    }

    for raw in source.replace("\r\n", "\n").lines() {
        if let Some((lang, lines)) = code.as_mut() {
            if fence_of(raw).is_some_and(str::is_empty) {
                let text = lines.join("\n");
                blocks.push(Block::Code { lang: std::mem::take(lang), text });
                code = None;
            } else {
                lines.push(raw.to_string());
            }
            continue;
        }
        if let Some(lang) = fence_of(raw) {
            flush_paragraph(&mut paragraph, &mut blocks);
            flush_list(&mut list, &mut blocks);
            code = Some((lang.split_whitespace().next().unwrap_or("").to_string(), Vec::new()));
            continue;
        }
        if raw.trim().is_empty() {
            flush_paragraph(&mut paragraph, &mut blocks);
            flush_list(&mut list, &mut blocks);
            continue;
        }
        if let Some(title) = heading_of(raw) {
            flush_paragraph(&mut paragraph, &mut blocks);
            flush_list(&mut list, &mut blocks);
            blocks.push(Block::Heading(parse_inline(title)));
            continue;
        }
        if let Some((ordered, item)) = list_marker_of(raw) {
            flush_paragraph(&mut paragraph, &mut blocks);
            match list.as_mut() {
                Some((current, items)) if *current == ordered => items.push(item.to_string()),
                _ => {
                    flush_list(&mut list, &mut blocks);
                    list = Some((ordered, vec![item.to_string()]));
                }
            }
            continue;
        }
        let indented = raw.starts_with(' ') || raw.starts_with('\t');
        if indented
            && let Some((_, items)) = list.as_mut()
            && let Some(last) = items.last_mut()
        {
            last.push(' ');
            last.push_str(raw.trim());
            continue;
        }
        flush_list(&mut list, &mut blocks);
        paragraph.push(raw.trim().to_string());
    }
    flush_paragraph(&mut paragraph, &mut blocks);
    flush_list(&mut list, &mut blocks);
    if let Some((lang, lines)) = code {
        blocks.push(Block::Code { lang, text: lines.join("\n") });
    }
    blocks
}

pub fn is_openable_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Copy(String),
    Insert(String),
    OpenUrl(String),
}

use crate::i18n::tr;
use egui::{Align, Color32, CornerRadius, Layout, Sense, Stroke, Ui, text::LayoutJob, vec2};

use crate::fonts;
use crate::icons::{self, Icon};
use crate::metrics;
use crate::theme::{self, color};
use crate::tokens::UiTokens;

fn push_span(job: &mut LayoutJob, span: &Span, tokens: &UiTokens, size: f32) {
    use egui::{FontId, TextFormat};
    let base = TextFormat {
        font_id: fonts::body_sized(size),
        color: color(tokens.text1),
        line_height: Some(size * 1.55),
        ..Default::default()
    };
    match span {
        Span::Text(text) => job.append(text, 0.0, base),
        Span::Bold(text) => job.append(
            text,
            0.0,
            TextFormat { font_id: fonts::semibold(size), ..base },
        ),
        Span::Code(text) => job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::monospace(size - 1.0),
                color: color(tokens.text1),
                background: color(tokens.s3),
                ..base
            },
        ),
        Span::Link { text, .. } => job.append(
            text,
            0.0,
            TextFormat {
                color: color(tokens.accent_text),
                underline: Stroke::new(1.0, color(tokens.accent_text)),
                ..base
            },
        ),
    }
}

pub fn spans_job(spans: &[Span], tokens: &UiTokens, size: f32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    for span in spans {
        push_span(&mut job, span, tokens, size);
    }
    job
}

fn spans_text(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| match span {
            Span::Text(t) | Span::Bold(t) | Span::Code(t) => t.as_str(),
            Span::Link { text, .. } => text.as_str(),
        })
        .collect()
}

fn show_spans(ui: &mut Ui, spans: &[Span], tokens: &UiTokens, size: f32, actions: &mut Vec<Action>) {
    let width = ui.available_width();
    let job = spans_job(spans, tokens, size, width);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    ui.painter().galley(rect.min, galley.clone(), Color32::WHITE);
    let links: Vec<&str> = spans
        .iter()
        .filter_map(|span| match span {
            Span::Link { url, .. } if is_openable_url(url) => Some(url.as_str()),
            _ => None,
        })
        .collect();
    if let Some(url) = links.first() {
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            actions.push(Action::OpenUrl((*url).to_string()));
        }
        response.on_hover_text(*url);
    }
}

fn show_code(ui: &mut Ui, lang: &str, text: &str, tokens: &UiTokens, actions: &mut Vec<Action>) {
    let frame = egui::Frame::new()
        .fill(color(tokens.s1))
        .stroke(Stroke::new(1.0, color(tokens.line2)))
        .corner_radius(CornerRadius::same(metrics::RADIUS_CONTROL));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let header_height = 26.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), header_height), Sense::hover());
        ui.painter().text(
            rect.left_center() + vec2(metrics::SPACE_3, 0.0),
            egui::Align2::LEFT_CENTER,
            if lang.is_empty() { tr("code.label") } else { lang },
            fonts::body_sized(metrics::TEXT_CAPTION),
            color(tokens.text3),
        );
        let mut x = rect.right() - metrics::SPACE_2;
        let buttons = [(tr("code.insert"), Icon::Return, true), (tr("code.copy"), Icon::Copy, false)];
        for (label, icon, is_insert) in buttons {
            let galley = ui.painter().layout_no_wrap(
                label.to_string(),
                fonts::body_sized(metrics::TEXT_CAPTION),
                color(tokens.text2),
            );
            let width = galley.size().x + 14.0 + 12.0 + 6.0;
            let button_rect = egui::Rect::from_min_size(
                egui::pos2(x - width, rect.center().y - 10.0),
                vec2(width, 20.0),
            );
            let response = ui.interact(
                button_rect,
                ui.scope_id().with(("code-action", label, text.len(), rect.min.y as i32)),
                Sense::click(),
            );
            let hot = response.hovered();
            if hot {
                ui.painter().rect_filled(
                    button_rect,
                    CornerRadius::same(metrics::RADIUS_CHIP),
                    color(tokens.s3),
                );
            }
            let ink = if hot { color(tokens.text1) } else { color(tokens.text2) };
            icons::paint_in(
                ui.painter(),
                egui::Rect::from_min_size(
                    egui::pos2(button_rect.left() + 6.0, button_rect.center().y - 7.0),
                    vec2(14.0, 14.0),
                ),
                icon,
                ink,
            );
            ui.painter().galley(
                egui::pos2(
                    button_rect.left() + 6.0 + 14.0 + 4.0,
                    button_rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                ink,
            );
            if response.clicked() {
                actions.push(if is_insert {
                    Action::Insert(text.to_string())
                } else {
                    Action::Copy(text.to_string())
                });
            }
            response.on_hover_text(if is_insert {
                tr("code.insert_tip")
            } else {
                tr("code.copy_tip")
            });
            x -= width + 2.0;
        }
        let line = rect.bottom() - 0.5;
        ui.painter().hline(
            rect.x_range(),
            line,
            Stroke::new(1.0, color(tokens.line)),
        );
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::horizontal().id_salt(("code-scroll", text.len())).show(ui, |ui| {
                    let mut job = LayoutJob::default();
                    job.append(
                        text,
                        0.0,
                        egui::TextFormat {
                            font_id: egui::FontId::monospace(12.5),
                            color: color(tokens.text1),
                            line_height: Some(19.0),
                            ..Default::default()
                        },
                    );
                    ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend).selectable(true));
                });
            });
    });
}

fn show_list(ui: &mut Ui, ordered: bool, items: &[Vec<Span>], tokens: &UiTokens, size: f32, actions: &mut Vec<Action>) {
    for (index, item) in items.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let marker = if ordered { format!("{}.", index + 1) } else { "\u{2022}".to_string() };
            ui.allocate_ui_with_layout(vec2(18.0, size * 1.55), Layout::right_to_left(Align::Min), |ui| {
                ui.label(
                    egui::RichText::new(marker)
                        .font(fonts::body_sized(size))
                        .color(color(tokens.text3)),
                );
            });
            ui.vertical(|ui| show_spans(ui, item, tokens, size, actions));
        });
        ui.add_space(2.0);
    }
}

pub fn show(ui: &mut Ui, blocks: &[Block]) -> Vec<Action> {
    let tokens = theme::tokens(ui.ctx());
    let mut actions = Vec::new();
    let size = 13.5;
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            ui.add_space(metrics::SPACE_2 + 2.0);
        }
        match block {
            Block::Paragraph(spans) => show_spans(ui, spans, &tokens, size, &mut actions),
            Block::Heading(spans) => {
                let bold = vec![Span::Bold(spans_text(spans))];
                show_spans(ui, &bold, &tokens, size + 1.0, &mut actions);
            }
            Block::Code { lang, text } => show_code(ui, lang, text, &tokens, &mut actions),
            Block::List { ordered, items } => show_list(ui, *ordered, items, &tokens, size, &mut actions),
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Span {
        Span::Text(t.to_string())
    }

    #[test]
    fn plain_paragraphs_split_on_blank_lines_and_join_soft_breaks() {
        let blocks = parse("one\ntwo\n\nthree");
        assert_eq!(
            blocks,
            vec![
                Block::Paragraph(vec![text("one two")]),
                Block::Paragraph(vec![text("three")]),
            ]
        );
    }

    #[test]
    fn inline_bold_code_and_links_are_recognized() {
        let spans = parse_inline("a **b** `c` [d](https://x.io) e");
        assert_eq!(
            spans,
            vec![
                text("a "),
                Span::Bold("b".into()),
                text(" "),
                Span::Code("c".into()),
                text(" "),
                Span::Link { text: "d".into(), url: "https://x.io".into() },
                text(" e"),
            ]
        );
    }

    #[test]
    fn unterminated_inline_markers_stay_literal() {
        assert_eq!(parse_inline("**open and `tick"), vec![text("**open and `tick")]);
        assert_eq!(parse_inline("a [b](c"), vec![text("a [b](c")]);
        assert_eq!(parse_inline("``"), vec![text("``")]);
    }

    #[test]
    fn bare_urls_become_links_without_trailing_punctuation() {
        let spans = parse_inline("see https://example.com/a, ok");
        assert_eq!(
            spans,
            vec![
                text("see "),
                Span::Link { text: "https://example.com/a".into(), url: "https://example.com/a".into() },
                text(", ok"),
            ]
        );
    }

    #[test]
    fn fenced_code_keeps_language_and_inner_lines_verbatim() {
        let blocks = parse("before\n```bash\ncargo build\n\n  indented\n```\nafter");
        assert_eq!(
            blocks,
            vec![
                Block::Paragraph(vec![text("before")]),
                Block::Code { lang: "bash".into(), text: "cargo build\n\n  indented".into() },
                Block::Paragraph(vec![text("after")]),
            ]
        );
    }

    #[test]
    fn an_unclosed_fence_while_streaming_is_still_a_code_block() {
        let blocks = parse("go:\n```rust\nfn main() {");
        assert_eq!(
            blocks,
            vec![
                Block::Paragraph(vec![text("go:")]),
                Block::Code { lang: "rust".into(), text: "fn main() {".into() },
            ]
        );
    }

    #[test]
    fn markdown_inside_a_fence_is_not_interpreted() {
        let blocks = parse("```\n**x** # y - z\n```");
        assert_eq!(blocks, vec![Block::Code { lang: String::new(), text: "**x** # y - z".into() }]);
    }

    #[test]
    fn bullet_and_numbered_lists_group_consecutive_items() {
        let blocks = parse("- a\n- b\n  more\n\n1. x\n2. y");
        assert_eq!(
            blocks,
            vec![
                Block::List { ordered: false, items: vec![vec![text("a")], vec![text("b more")]] },
                Block::List { ordered: true, items: vec![vec![text("x")], vec![text("y")]] },
            ]
        );
    }

    #[test]
    fn headings_are_recognized_only_with_a_space_after_the_hashes() {
        let blocks = parse("## Title\n#nospace\n####### seven");
        assert_eq!(
            blocks,
            vec![
                Block::Heading(vec![text("Title")]),
                Block::Paragraph(vec![text("#nospace ####### seven")]),
            ]
        );
    }

    #[test]
    fn crlf_input_and_empty_input_do_not_panic() {
        assert!(parse("").is_empty());
        assert_eq!(parse("a\r\nb"), vec![Block::Paragraph(vec![text("a b")])]);
        for hostile in ["\u{0}**", "[", "](", "`", "```", "1.", "- ", "\u{1F600}`\u{1F600}", "[a]()"] {
            let _ = parse(hostile);
        }
    }

    #[test]
    fn only_http_urls_are_openable() {
        assert!(is_openable_url("https://a.b"));
        assert!(is_openable_url("http://a.b"));
        assert!(!is_openable_url("file:///etc/passwd"));
        assert!(!is_openable_url("javascript:alert(1)"));
    }
}
