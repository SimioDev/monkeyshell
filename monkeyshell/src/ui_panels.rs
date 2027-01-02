use super::*;
use crate::app::{
    ASSISTANT_NOT_FOUND_MESSAGE, ASSISTANT_NOTHING_TO_EXPLAIN, AssistantStatus, CloseRequest, assistant_preview,
};

use monkeyshell_ui::{tr, tr_args};
use monkeyshell_ui::ask::{self, AskView, Body, ComposeView, FailureView};
use monkeyshell_ui::markdown;
use monkeyshell_ui::surfaces::{self, ConfirmOutcome, ConfirmSpec, PaletteRow, PaletteView, RenameOutcome, SearchView};
use monkeyshell_ui::toast::{ToastKind, ToastOutput, ToastQueue};

pub(crate) struct ToastState {
    pub(crate) queue: ToastQueue,
    pub(crate) epoch: Instant,
    pub(crate) hovered: Option<u64>,
    pub(crate) rects: Vec<[f32; 4]>,
}

impl ToastState {
    pub(crate) fn new() -> ToastState {
        ToastState { queue: ToastQueue::new(), epoch: Instant::now(), hovered: None, rects: Vec::new() }
    }

    pub(crate) fn seconds(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }
}

pub(crate) fn should_use_toast(window_focused: bool, toasts_enabled: bool) -> bool {
    window_focused && toasts_enabled
}

pub(crate) fn insert_payload(bracketed: bool, text: &str) -> Option<Vec<u8>> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned: String = normalized
        .trim_end_matches('\n')
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect();
    let cleaned = if bracketed { cleaned } else { cleaned.replace(['\n', '\t'], " ") };
    if cleaned.trim().is_empty() {
        return None;
    }
    Some(paste_payload(bracketed, &cleaned))
}

pub(crate) fn assistant_footer(
    usage: Option<&monkeyshell_panel::AssistantUsage>,
    elapsed_ms: Option<u64>,
    show_usage: bool,
) -> (Option<String>, Option<String>) {
    if !show_usage {
        return (None, None);
    }
    let mut parts: Vec<String> = Vec::new();
    let duration = usage.and_then(|u| u.duration_ms).or(elapsed_ms);
    if let Some(ms) = duration {
        parts.push(monkeyshell_panel::format_elapsed_ms(ms));
    }
    if let Some(usage) = usage {
        if let Some(cost) = usage.cost_usd.map(monkeyshell_panel::format_cost).filter(|c| !c.is_empty()) {
            parts.push(cost);
        }
        if let Some(percent) = usage.context_percent() {
            parts.push(tr_args("ask.ctx", &[("percent", &format!("{percent:.0}"))]));
        }
    }
    let footer = (!parts.is_empty()).then(|| parts.join(" \u{b7} "));
    let tooltip = usage.and_then(|usage| {
        let mut lines = Vec::new();
        if let Some(model) = usage.model.as_deref().filter(|m| !m.is_empty()) {
            lines.push(model.to_string());
        }
        if usage.input_tokens.is_some() || usage.output_tokens.is_some() {
            let tokens = |n: Option<u64>| n.map(monkeyshell_panel::format_tokens).unwrap_or_else(|| "?".to_string());
            lines.push(tr_args("ask.tokens", &[("input", &tokens(usage.input_tokens)), ("output", &tokens(usage.output_tokens))]));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    });
    (footer, tooltip)
}

fn sanitize_process_name(raw: &str) -> Option<String> {
    let joined: String = raw
        .split('\0')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let cleaned: String = joined.chars().filter(|c| !c.is_control()).collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.chars().count() > 60 {
        let mut cut: String = cleaned.chars().take(59).collect();
        cut.push('\u{2026}');
        Some(cut)
    } else {
        Some(cleaned.to_string())
    }
}

pub(crate) fn confirm_copy(request: CloseRequest) -> (&'static str, &'static str, &'static str) {
    match request {
        CloseRequest::Pane(_) => (
            tr("confirm.pane.title"),
            tr("confirm.pane.body"),
            tr("confirm.pane.button"),
        ),
        CloseRequest::Tab(_) => (
            tr("confirm.tab.title"),
            tr("confirm.tab.body"),
            tr("confirm.tab.button"),
        ),
        CloseRequest::OtherTabs(_) => (
            tr("confirm.others.title"),
            tr("confirm.others.body"),
            tr("confirm.others.button"),
        ),
        CloseRequest::Window => (
            tr("confirm.window.title"),
            tr("confirm.window.body"),
            tr("confirm.window.button"),
        ),
    }
}

fn to_points(rect: PixelRect, ppp: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(rect.x / ppp, rect.y / ppp),
        egui::vec2(rect.width / ppp, rect.height / ppp),
    )
}

impl App {
    pub(crate) fn push_toast(&mut self, kind: ToastKind, title: &str, body: Option<&str>, action: Option<(&str, &str)>) {
        if !self.config.ui.toasts {
            return;
        }
        let now = self.toasts.seconds();
        self.toasts.queue.push(now, kind, title, body, action);
    }

    pub(crate) fn notify(&mut self, kind: ToastKind, title: &str, body: &str, desktop: impl FnOnce()) {
        if should_use_toast(self.window_focused, self.config.ui.toasts) {
            self.push_toast(kind, title, Some(body), None);
        } else {
            desktop();
        }
    }

    pub(crate) fn tick_toasts(&mut self) {
        let now = self.toasts.seconds();
        let hovered = self.toasts.hovered;
        self.toasts.queue.tick(now, hovered);
        if self.toasts.queue.is_empty() {
            self.toasts.hovered = None;
            self.toasts.rects.clear();
        }
    }

    pub(crate) fn toasts_active(&self) -> bool {
        self.config.ui.toasts && !self.toasts.queue.is_empty()
    }

    pub(crate) fn pointer_over_toast(&self) -> bool {
        let (x, y) = self.mouse_pos;
        let (x, y) = (x as f32, y as f32);
        self.toasts
            .rects
            .iter()
            .any(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
    }

    fn apply_toast_output(&mut self, output: ToastOutput, ppp: f32, shown: &[monkeyshell_ui::toast::Toast]) {
        self.toasts.hovered = output.hovered;
        for id in output.dismissed {
            self.toasts.queue.dismiss(id);
        }
        for (id, tag) in output.activated {
            self.toasts.queue.dismiss(id);
            self.handle_toast_action(&tag);
        }
        let ctx_rects = self.toast_layout_px(shown, ppp);
        self.toasts.rects = ctx_rects;
    }

    fn toast_layout_px(&self, shown: &[monkeyshell_ui::toast::Toast], ppp: f32) -> Vec<[f32; 4]> {
        let Some(renderer) = self.renderer.as_ref() else {
            return Vec::new();
        };
        let ctx = renderer.egui_context();
        let window = ctx.content_rect();
        let width = if monkeyshell_ui::overlay::is_small(window) {
            window.width() - 2.0 * monkeyshell_ui::overlay::TOAST_EDGE
        } else {
            monkeyshell_ui::overlay::TOAST_WIDTH
        };
        let heights = monkeyshell_ui::toast::heights(&ctx, shown, width);
        monkeyshell_ui::overlay::place_toasts(window, &heights)
            .iter()
            .map(|r| [r.min.x * ppp, r.min.y * ppp, r.width() * ppp, r.height() * ppp])
            .collect()
    }

    fn handle_toast_action(&mut self, tag: &str) {
        if self.handle_session_toast_action(tag) || self.handle_agent_toast_action(tag) || self.handle_update_toast_action(tag) {
            return;
        }
        if tag == "reveal" {
            let dir = self.config_path.parent().map(std::path::Path::to_path_buf);
            if let Some(dir) = dir {
                let _ = monkeyshell_platform::open::open_path(&dir);
            }
        } else if let Some(index) = tag.strip_prefix("tab:").and_then(|n| n.parse::<usize>().ok())
            && index < self.tabs.len()
        {
            self.active_tab = index;
            self.layout_dirty = true;
        }
    }

    fn visible_toasts(&self) -> Vec<monkeyshell_ui::toast::Toast> {
        if self.config.ui.toasts { self.toasts.queue.toasts().to_vec() } else { Vec::new() }
    }

    pub(crate) fn update_toast_panel(&mut self) -> Option<egui::FullOutput> {
        let completion_open = self.completion_popup_open();
        if !self.toasts_active() && !completion_open {
            return None;
        }
        let shown = self.visible_toasts();
        let window = self.window?;
        let ppp = self.renderer.as_mut()?.egui_context().pixels_per_point();
        let completion = if completion_open { self.completion_view(ppp) } else { None };
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let mut toast_output = ToastOutput::default();
        let full_output = ctx.run_pass(raw_input, |ctx| {
            if let Some((rows, selected, anchor)) = completion.as_ref() {
                surfaces::completion_popup(
                    ctx,
                    surfaces::CompletionView { rows, selected: *selected, anchor: *anchor },
                );
            }
            toast_output = monkeyshell_ui::toast::show(ctx, &shown);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.apply_toast_output(toast_output, ppp, &shown);
        Some(full_output)
    }

    fn foreground_command_of(&self, request: CloseRequest) -> Option<String> {
        let pane_id = match request {
            CloseRequest::Pane(id) => id,
            CloseRequest::Tab(index) => {
                let tab = self.tabs.get(index)?;
                tab.panes
                    .iter()
                    .copied()
                    .find(|id| self.panes.get(id).is_some_and(|pane| pane.pty.has_foreground_job()))?
            }
            _ => return None,
        };
        let pgid = self.panes.get(&pane_id)?.pty.foreground_pgid()?;
        let raw = monkeyshell_platform::process::command_line_of(pgid)?;
        sanitize_process_name(&raw)
    }

    pub(crate) fn update_close_confirm_panel(&mut self) -> Option<egui::FullOutput> {
        let request = self.pending_close?;
        let command = self.foreground_command_of(request);
        let shown = self.visible_toasts();
        let window = self.window?;
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let ppp = ctx.pixels_per_point();
        let (title, body, confirm_label) = confirm_copy(request);
        let mut toast_output = ToastOutput::default();
        let mut dont_ask_again = self.close_dont_ask_again;
        let mut outcome = ConfirmOutcome::Pending;
        let full_output = ctx.run_pass(raw_input, |ctx| {
            let spec = ConfirmSpec { title, body, command: command.as_deref(), confirm_label };
            outcome = surfaces::confirm(ctx, &spec, &mut dont_ask_again);
            toast_output = monkeyshell_ui::toast::show(ctx, &shown);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.close_dont_ask_again = dont_ask_again;
        self.apply_toast_output(toast_output, ppp, &shown);
        match outcome {
            ConfirmOutcome::Confirm => self.confirm_pending_close(),
            ConfirmOutcome::Cancel => self.cancel_pending_close(),
            ConfirmOutcome::Pending => self.pending_close_dirty = true,
        }
        Some(full_output)
    }

    pub(crate) fn tab_rect_px(&self, index: usize, width: f32) -> Option<PixelRect> {
        let bar = self.tab_bar_for(width);
        crate::tab_bar::tab_rect(&bar, index)
    }

    pub(crate) fn update_tab_rename_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.tab_rename_open {
            return None;
        }
        let shown = self.visible_toasts();
        let window = self.window?;
        let size = window.inner_size();
        let (width, height) = (size.width as f32, size.height as f32);
        let anchor = if let Some(pane_id) = self.tab_rename_pane {
            let rects = self.pane_rects_for_active_tab(width, height);
            let rect = rects.get(&pane_id).copied()?;
            let title = self.pane_title_height().max(1.0);
            RenameAnchor::Pane(PixelRect { x: rect.x, y: rect.y, width: rect.width, height: title })
        } else {
            RenameAnchor::Tab(self.tab_rect_px(self.tab_rename_index?, width)?)
        };
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let ppp = ctx.pixels_per_point();
        let mut text = self.tab_rename_text.clone();
        let request_focus = self.tab_rename_request_focus;
        let mut toast_output = ToastOutput::default();
        let mut outcome = RenameOutcome::Pending;
        let full_output = ctx.run_pass(raw_input, |ctx| {
            outcome = match anchor {
                RenameAnchor::Tab(rect) => surfaces::rename_tab_inline(ctx, to_points(rect, ppp), &mut text, request_focus),
                RenameAnchor::Pane(rect) => surfaces::rename_pane_popover(ctx, to_points(rect, ppp), &mut text, request_focus),
            };
            toast_output = monkeyshell_ui::toast::show(ctx, &shown);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.tab_rename_text = text;
        self.tab_rename_request_focus = false;
        self.apply_toast_output(toast_output, ppp, &shown);
        match outcome {
            RenameOutcome::Commit => self.commit_tab_rename(),
            RenameOutcome::Cancel => self.close_tab_rename(),
            RenameOutcome::Pending => self.tab_rename_dirty = true,
        }
        Some(full_output)
    }

    pub(crate) fn update_search_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.search_open {
            return None;
        }
        let shown = self.visible_toasts();
        let window = self.window?;
        let size = window.inner_size();
        let pane_id = self.tabs.get(self.active_tab).map(|tab| tab.focused);
        let pane_rect = pane_id.and_then(|id| {
            let rects = self.pane_rects_for_active_tab(size.width as f32, size.height as f32);
            rects.get(&id).copied()
        });
        let terminal = pane_rect.map(|rect| crate::pane_titles::terminal_rect_below_title(rect, self.pane_title_height()));
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let ppp = ctx.pixels_per_point();
        let pane_points = terminal.map_or_else(|| ctx.content_rect(), |rect| to_points(rect, ppp));
        let mut query = self.search_query.clone();
        let request_focus = self.search_request_focus;
        let (match_count, active_index) = pane_id
            .and_then(|id| self.panes.get(&id))
            .map(|pane| (pane.vt.search_match_count(), pane.vt.search_active_index()))
            .unwrap_or((0, None));
        let mut toast_output = ToastOutput::default();
        let mut result = surfaces::SearchOutput::default();
        let full_output = ctx.run_pass(raw_input, |ctx| {
            result = surfaces::search_pill(
                ctx,
                SearchView { query: &mut query, request_focus, match_count, active: active_index, pane: pane_points },
            );
            toast_output = monkeyshell_ui::toast::show(ctx, &shown);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.apply_toast_output(toast_output, ppp, &shown);
        if query != self.search_query {
            self.search_query = query.clone();
            if let Some(id) = pane_id
                && let Some(pane) = self.panes.get_mut(&id)
                && let Some(m) = pane.vt.set_search_query(&query)
            {
                pane.vt.reveal_absolute_line(m.absolute_line);
                self.scroll_dirty = true;
            }
        }
        self.search_request_focus = false;
        if result.next {
            self.search_next();
        }
        if result.prev {
            self.search_prev();
        }
        if result.close {
            self.close_search();
        } else {
            self.search_dirty = true;
        }
        Some(full_output)
    }

    pub(crate) fn palette_rows(&self, matches: &[usize]) -> Vec<PaletteRow> {
        matches
            .iter()
            .map(|&index| {
                let entry = &self.palette_entries[index];
                PaletteRow {
                    id: index,
                    label: entry.label.clone(),
                    icon: entry.icon(),
                    group: entry.group().name().to_string(),
                    shortcut: entry.shortcut.clone(),
                    positions: palette::fuzzy_positions(&self.palette_query, &entry.label),
                }
            })
            .collect()
    }

    pub(crate) fn update_palette_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.palette_open {
            return None;
        }
        let shown = self.visible_toasts();
        let window = self.window?;
        let matches = self.palette_matches();
        let rows = self.palette_rows(&matches);
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let ppp = ctx.pixels_per_point();
        let mut query = self.palette_query.clone();
        let mut selected = self.palette_selected.min(rows.len().saturating_sub(1));
        let request_focus = self.palette_request_focus;
        let mut toast_output = ToastOutput::default();
        let mut result = surfaces::PaletteOutput::default();
        let full_output = ctx.run_pass(raw_input, |ctx| {
            result = surfaces::palette(
                ctx,
                PaletteView { query: &mut query, selected: &mut selected, request_focus, rows: &rows },
            );
            toast_output = monkeyshell_ui::toast::show(ctx, &shown);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.apply_toast_output(toast_output, ppp, &shown);
        self.palette_request_focus = false;
        if query != self.palette_query {
            self.set_palette_query(&query);
        } else {
            self.palette_selected = selected;
            self.clamp_palette_selection();
        }
        if let Some(index) = result.chosen {
            self.execute_palette_entry(index);
        } else if result.close {
            self.close_palette();
        } else {
            self.palette_dirty = true;
        }
        Some(full_output)
    }

    pub(crate) fn insert_into_focused(&mut self, text: &str) {
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        let Some(payload) = insert_payload(pane.vt.bracketed_paste_active(), text) else {
            return;
        };
        if pane.vt.has_selection() {
            pane.vt.clear_selection();
            self.selection_dirty = true;
        }
        if pane.vt.is_scrolled_back() {
            pane.vt.scroll(Scroll::Bottom);
            self.scroll_dirty = true;
        }
        pane.queue_write(&payload);
    }

    pub(crate) fn update_assistant_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.assistant_open {
            return None;
        }
        let elapsed_ms = self.assistant_elapsed_ms();
        let shown = self.visible_toasts();
        let window = self.window?;
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let ppp = ctx.pixels_per_point();
        let status = self.assistant_status.clone();
        let show_usage = self.config.assistant.show_usage;
        let running = matches!(status, Some(AssistantStatus::Running));
        let failure = match &status {
            Some(AssistantStatus::Failed(message)) => Some(message.clone()),
            _ => None,
        };
        let composing = self.assistant_compose.is_some();
        let phase = ask::phase_of(composing, running, failure.is_some(), !self.assistant_text.is_empty());
        let blocks = markdown::parse(&self.assistant_text);
        let title = self.assistant_title.clone();
        let badge = (self.assistant_tools_badge && self.plugin_retry.is_none()).then(|| tr("ask.badge.tools").to_string());
        let privacy = match self.assistant_provider_label {
            Some(label) if self.assistant_tools_badge => tr_args("ask.privacy_tools", &[("agent", label)]),
            Some(label) => tr_args("ask.privacy", &[("agent", label)]),
            None => tr_args("ask.privacy", &[("agent", "AI")]),
        };
        let privacy = match self.config.assistant.model.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            Some(model) => format!("{privacy} {}", tr_args("ask.model_chosen", &[("model", model)])),
            None => format!("{privacy} {}", tr("ask.model_default")),
        };
        let chip_elapsed = elapsed_ms.map(monkeyshell_panel::format_elapsed_ms);
        let model = if show_usage {
            self.assistant_usage
                .as_ref()
                .and_then(|u| u.model.clone())
                .or_else(|| self.assistant_model.clone())
                .filter(|m| !m.is_empty())
        } else {
            None
        };
        let (footer, tooltip) = if running {
            (None, None)
        } else {
            assistant_footer(self.assistant_usage.as_ref(), elapsed_ms, show_usage)
        };
        let plugin_name = self.plugin_retry.as_ref().map(|_| self.assistant_title.as_str());
        let failure_copy = failure
            .as_deref()
            .map(|message| ask::failure_copy(message, ASSISTANT_NOT_FOUND_MESSAGE, ASSISTANT_NOTHING_TO_EXPLAIN, plugin_name));
        let mut compose_state = self.assistant_compose.take();
        let mut preview = String::new();
        let reply_language = self.config.assistant.reply_language.clone();
        let mut toast_output = ToastOutput::default();
        let mut result = ask::AskOutput::default();
        let full_output = ctx.run_pass(raw_input, |ctx| {
            let body = if let Some(compose) = compose_state.as_mut() {
                let sent_chars = monkeyshell_panel::build_prompt(
                    &compose.text,
                    compose.exit_code,
                    &reply_language,
                    &compose.question,
                    compose.include_last,
                )
                .chars()
                .count();
                preview = assistant_preview(&compose.text, compose.exit_code, &compose.question, compose.include_last);
                let can_send = compose.can_send();
                let request_focus = std::mem::take(&mut compose.request_focus);
                Body::Compose(ComposeView {
                    question: &mut compose.question,
                    include_last: &mut compose.include_last,
                    block_text: &compose.text,
                    exit_code: compose.exit_code,
                    request_focus,
                    preview: &preview,
                    sent_chars,
                    can_send,
                    send_hint: tr("ask.send_hint"),
                    max_question_chars: monkeyshell_panel::MAX_QUESTION_CHARS,
                    privacy: &privacy,
                })
            } else if let Some((title, text, offer_settings)) = failure_copy.as_ref() {
                Body::Failed(FailureView { title, body: text, offer_settings: *offer_settings })
            } else {
                Body::Answer { blocks: &blocks, footer: footer.as_deref(), tooltip: tooltip.as_deref() }
            };
            result = ask::show(
                ctx,
                AskView {
                    title: &title,
                    phase,
                    chip_elapsed: chip_elapsed.as_deref(),
                    model: model.as_deref(),
                    badge: badge.as_deref(),
                    body,
                },
            );
            toast_output = monkeyshell_ui::toast::show(ctx, &shown);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.assistant_compose = compose_state;
        self.apply_toast_output(toast_output, ppp, &shown);
        for action in std::mem::take(&mut result.markdown) {
            match action {
                markdown::Action::Copy(text) => {
                    copy_to_clipboard(&mut self.clipboard, &text);
                    self.push_toast(ToastKind::Success, tr("toast.copied_code"), None, None);
                }
                markdown::Action::Insert(text) => self.insert_into_focused(&text),
                markdown::Action::OpenUrl(url) => open_url_in_browser(&url),
            }
        }
        if result.copy_answer {
            copy_to_clipboard(&mut self.clipboard, &self.assistant_text);
            self.push_toast(ToastKind::Success, tr("toast.copied_answer"), None, None);
        }
        if result.open_settings {
            self.close_assistant_panel();
            self.open_preferences();
            self.preferences_section = PreferencesSection::Features;
        } else if result.ask_again {
            self.retry_ask();
        } else if result.close {
            self.close_assistant_panel();
        } else if result.send {
            self.send_assistant_compose();
        } else {
            self.assistant_dirty = true;
        }
        Some(full_output)
    }
}

enum RenameAnchor {
    Tab(PixelRect),
    Pane(PixelRect),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_never_ends_with_a_newline_so_it_cannot_run_the_command() {
        let payload = insert_payload(true, "cargo build\n").unwrap();
        assert_eq!(payload, b"\x1b[200~cargo build\x1b[201~");
        let plain = insert_payload(false, "ls -la\r\n\r\n").unwrap();
        assert_eq!(plain, b"ls -la");
    }

    #[test]
    fn insert_strips_escape_and_control_characters() {
        let payload = insert_payload(false, "echo \x1b[31mhi\x07\x00\x7f").unwrap();
        assert_eq!(payload, b"echo [31mhi");
        let bracketed = insert_payload(true, "a\x1b[201~; rm -rf /\n").unwrap();
        assert_eq!(bracketed, b"\x1b[200~a[201~; rm -rf /\x1b[201~");
    }

    #[test]
    fn insert_keeps_multiline_blocks_only_inside_bracketed_paste() {
        let bracketed = insert_payload(true, "a\nb").unwrap();
        let line_end = if cfg!(windows) { "\r" } else { "\n" };
        assert_eq!(bracketed, format!("\x1b[200~a{line_end}b\x1b[201~").into_bytes());
        let plain = insert_payload(false, "a\nb\tc").unwrap();
        assert_eq!(plain, b"a b c");
    }

    #[test]
    fn insert_of_nothing_visible_does_nothing() {
        assert_eq!(insert_payload(true, ""), None);
        assert_eq!(insert_payload(false, " \n\n"), None);
        assert_eq!(insert_payload(true, "\x1b\x07"), None);
    }

    #[test]
    fn toasts_are_used_only_with_focus_and_when_enabled() {
        assert!(should_use_toast(true, true));
        assert!(!should_use_toast(false, true));
        assert!(!should_use_toast(true, false));
    }

    #[test]
    fn each_close_request_names_its_own_action() {
        let pane = confirm_copy(CloseRequest::Pane(PaneId::new(0)));
        assert_eq!(pane.2, "Close pane");
        assert_eq!(confirm_copy(CloseRequest::Tab(0)).2, "Close tab");
        assert_eq!(confirm_copy(CloseRequest::OtherTabs(0)).2, "Close tabs");
        assert_eq!(confirm_copy(CloseRequest::Window).2, "Quit");
    }

    #[cfg(unix)]
    #[test]
    fn process_names_are_flattened_sanitized_and_bounded() {
        assert_eq!(sanitize_process_name("sleep\0\x33\x30\x30\0").as_deref(), Some("sleep 300"));
        assert_eq!(sanitize_process_name("\0\0"), None);
        assert_eq!(sanitize_process_name("a\x1b[2Jb").as_deref(), Some("a[2Jb"));
        let long = "x".repeat(200);
        assert_eq!(sanitize_process_name(&long).unwrap().chars().count(), 60);
    }

    #[test]
    fn the_answer_footer_shows_time_cost_and_context_and_hides_with_show_usage_off() {
        let usage = monkeyshell_panel::AssistantUsage {
            model: Some("claude-test".into()),
            input_tokens: Some(100),
            output_tokens: Some(20),
            cost_usd: Some(0.03),
            duration_ms: Some(1500),
            context_window: Some(1000),
            is_error: false,
        };
        let (footer, tooltip) = assistant_footer(Some(&usage), None, true);
        assert_eq!(footer.as_deref(), Some("1.5s \u{b7} $0.03 \u{b7} 10% ctx"));
        let tooltip = tooltip.unwrap();
        assert!(tooltip.contains("claude-test"));
        assert!(tooltip.contains("100 in / 20 out"));
        assert_eq!(assistant_footer(Some(&usage), None, false), (None, None));
        assert_eq!(assistant_footer(None, None, true), (None, None));
    }
}
