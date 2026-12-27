use std::path::PathBuf;

use crate::app::App;
use crate::git_changes::{ChangeGroup, ChangeKind, ChangesLoad, ChangesState, FileChange, group_runs};
use monkeyshell_ui::diff;
use monkeyshell_ui::icons::Icon;
use monkeyshell_ui::modal::{self, KeyCap};
use monkeyshell_ui::overlay::ModalKind;
use monkeyshell_ui::widgets::{self, ButtonKind, ChipKind};
use monkeyshell_ui::{fonts, metrics, tr, tr_args, tr_plural};

fn kind_color(kind: Option<ChangeKind>, staged: bool, tokens: &monkeyshell_ui::UiTokens) -> egui::Color32 {
    let color = monkeyshell_ui::theme::color;
    match kind {
        None => color(tokens.text3),
        Some(ChangeKind::Added) => color(tokens.success),
        Some(ChangeKind::Deleted) => color(tokens.danger),
        Some(ChangeKind::Renamed) | Some(ChangeKind::Copied) => color(tokens.info),
        Some(_) if staged => color(tokens.success),
        Some(_) => color(tokens.warning),
    }
}

impl App {
    pub(crate) fn changes_dir(&self) -> Option<PathBuf> {
        self.tabs
            .get(self.active_tab)
            .and_then(|tab| self.panes.get(&tab.focused))
            .and_then(|pane| pane.vt.cwd())
            .map(PathBuf::from)
    }

    pub(crate) fn open_changes(&mut self) {
        if self.changes_open || self.palette_open || self.another_modal_is_open() {
            return;
        }
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.changes_open = true;
        self.changes_dirty = true;
        self.refresh_changes();
    }

    pub(crate) fn close_changes(&mut self) {
        self.changes_open = false;
        self.changes_dirty = true;
        self.changes.reset();
    }

    pub(crate) fn refresh_changes(&mut self) {
        let dir = self.changes_dir();
        self.changes.refresh(dir);
        self.changes_dirty = true;
    }

    pub(crate) fn poll_changes(&mut self) -> bool {
        if !self.changes_open {
            return false;
        }
        self.changes.poll()
    }

    pub(crate) fn update_changes_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.changes_open {
            return None;
        }
        let window = self.window?;
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();

        self.changes.poll();
        self.changes.ensure_diff();
        self.changes.prepare_rows();

        let state = &self.changes;
        let mut close = false;
        let mut refresh = false;
        let mut clicked: Option<usize> = None;
        let mut step: isize = 0;

        let full_output = ctx.run_pass(raw_input, |ctx| {
            let tokens = monkeyshell_ui::theme::tokens(ctx);
            ctx.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    step += 1;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    step -= 1;
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::R)
                    || input.consume_key(egui::Modifiers::NONE, egui::Key::F5)
                {
                    refresh = true;
                }
            });
            let out = modal::show(ctx, egui::Id::NULL.with("ms-changes"), ModalKind::Changes, |ui, inner| {
                let width = inner.x;
                let closed = modal::header(
                    ui,
                    width,
                    Icon::File,
                    tr("changes.title"),
                    |ui| header_summary(ui, state, &tokens),
                    |ui| {
                        widgets::keycap(ui, "R");
                        if widgets::button_with_icon(ui, ButtonKind::Ghost, Some(Icon::Refresh), tr("changes.refresh")).clicked() {
                            refresh = true;
                        }
                    },
                );
                if closed {
                    close = true;
                }
                let body = modal::body_height(inner.y, true, true);
                body_view(ui, width, body, state, &tokens, &mut clicked);
                modal::footer(ui, width, |ui| {
                    modal::key_hint(ui, &[KeyCap::Icon(Icon::ArrowUp), KeyCap::Icon(Icon::ArrowDown)], tr("changes.hint_files"));
                    modal::key_hint(ui, &[KeyCap::Text("R")], tr("changes.hint_refresh"));
                    modal::key_hint(ui, &[KeyCap::Text("Esc")], tr("hint.close"));
                    if let ChangesLoad::Ready(snapshot) = &state.load
                        && snapshot.files_truncated
                    {
                        ui.add_space(metrics::SPACE_3);
                        widgets::chip(ui, ChipKind::Warning, tr("changes.truncated"));
                    }
                });
            });
            if out.dismissed {
                close = true;
            }
        });

        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.changes.scroll_to_selected = false;
        if let Some(index) = clicked {
            self.changes.select(index);
        }
        if step != 0 {
            self.changes.move_selection(step);
        }
        if close {
            self.close_changes();
        } else {
            if refresh {
                self.refresh_changes();
            }
            self.changes_dirty = true;
        }
        Some(full_output)
    }
}

fn header_summary(ui: &mut egui::Ui, state: &ChangesState, tokens: &monkeyshell_ui::UiTokens) {
    let color = monkeyshell_ui::theme::color;
    match &state.load {
        ChangesLoad::Ready(snapshot) => {
            let summary = modal::truncate_to_width(ui, &snapshot.branch.summary(), fonts::medium(11.5), 240.0);
            branch_chip(ui, &summary, tokens);
            ui.label(
                egui::RichText::new(tr_plural("changes.files", snapshot.files.len() as u64))
                    .font(fonts::body_sized(metrics::TEXT_SMALL))
                    .color(color(tokens.text2)),
            );
        }
        ChangesLoad::Loading | ChangesLoad::Idle => {
            ui.label(
                egui::RichText::new(tr("changes.loading"))
                    .font(fonts::body_sized(metrics::TEXT_SMALL))
                    .color(color(tokens.text3)),
            );
        }
        ChangesLoad::Failed(_) => {}
    }
}

fn branch_chip(ui: &mut egui::Ui, text: &str, tokens: &monkeyshell_ui::UiTokens) {
    let color = monkeyshell_ui::theme::color;
    let galley = ui.painter().layout_no_wrap(text.to_string(), fonts::medium(11.5), color(tokens.text2));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(galley.size().x + 28.0, metrics::CHIP_HEIGHT + 2.0), egui::Sense::hover());
    let radius = egui::CornerRadius::same(metrics::RADIUS_CHIP);
    ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, color(tokens.line2)), egui::StrokeKind::Inside);
    monkeyshell_ui::icons::paint_in(
        ui.painter(),
        egui::Rect::from_center_size(egui::pos2(rect.left() + 11.0, rect.center().y), egui::vec2(12.0, 12.0)),
        Icon::Branch,
        color(tokens.text2),
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color(tokens.text2),
    );
}

fn centered_message(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    icon: Icon,
    icon_color: egui::Color32,
    title: &str,
    detail: Option<&str>,
    tokens: &monkeyshell_ui::UiTokens,
) {
    let color = monkeyshell_ui::theme::color;
    let width = size.x;
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let center = egui::pos2(rect.center().x, rect.center().y - 24.0);
    ui.painter().circle_filled(center, 20.0, color(tokens.s3));
    monkeyshell_ui::icons::paint_in(
        ui.painter(),
        egui::Rect::from_center_size(center, egui::vec2(18.0, 18.0)),
        icon,
        icon_color,
    );
    let max = (width - 64.0).max(80.0);
    let title = modal::truncate_to_width(ui, title, fonts::medium(metrics::TEXT_TITLE), max);
    ui.painter().text(
        egui::pos2(rect.center().x, center.y + 36.0),
        egui::Align2::CENTER_CENTER,
        title,
        fonts::medium(metrics::TEXT_TITLE),
        color(tokens.text1),
    );
    if let Some(detail) = detail {
        let detail = modal::truncate_to_width(ui, detail, fonts::body_sized(metrics::TEXT_SMALL), max);
        ui.painter().text(
            egui::pos2(rect.center().x, center.y + 58.0),
            egui::Align2::CENTER_CENTER,
            detail,
            fonts::body_sized(metrics::TEXT_SMALL),
            color(tokens.text2),
        );
    }
}

fn body_view(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    state: &ChangesState,
    tokens: &monkeyshell_ui::UiTokens,
    clicked: &mut Option<usize>,
) {
    let color = monkeyshell_ui::theme::color;
    match &state.load {
        ChangesLoad::Idle | ChangesLoad::Loading => {
            centered_message(ui, egui::vec2(width, height), Icon::Refresh, color(tokens.text2), tr("changes.loading"), None, tokens);
        }
        ChangesLoad::Failed(error) => {
            centered_message(ui, egui::vec2(width, height), Icon::Warn, color(tokens.warning), tr("changes.error_title"), Some(&error.to_string()), tokens);
        }
        ChangesLoad::Ready(snapshot) if snapshot.files.is_empty() => {
            centered_message(
                ui,
                egui::vec2(width, height),
                Icon::Check,
                color(tokens.success),
                tr("changes.clean_title"),
                Some(&tr_args("changes.clean_detail", &[("branch", &snapshot.branch.summary())])),
                tokens,
            );
        }
        ChangesLoad::Ready(snapshot) => {
            let list_width = (width * 0.34).clamp(200.0, 300.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                modal::left_panel(ui, list_width, height, |ui| file_list(ui, list_width - 1.0, height, snapshot, state, tokens, clicked));
                ui.allocate_ui_with_layout(egui::vec2(width - list_width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    diff_view(ui, width - list_width, height, snapshot, state, tokens);
                });
            });
        }
    }
}

fn group_title(group: ChangeGroup) -> &'static str {
    match group {
        ChangeGroup::Conflicted => tr("changes.group.conflicted"),
        ChangeGroup::Staged => tr("changes.group.staged"),
        ChangeGroup::Unstaged => tr("changes.group.unstaged"),
        ChangeGroup::Untracked => tr("changes.group.untracked"),
    }
}

fn file_list(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    snapshot: &crate::git_changes::StatusSnapshot,
    state: &ChangesState,
    tokens: &monkeyshell_ui::UiTokens,
    clicked: &mut Option<usize>,
) {
    let color = monkeyshell_ui::theme::color;
    egui::ScrollArea::vertical()
        .id_salt("ms-changes-files")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let mut index = 0usize;
            for (group, count) in group_runs(&snapshot.files) {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::hover());
                ui.painter().text(
                    rect.left_center() + egui::vec2(16.0, 4.0),
                    egui::Align2::LEFT_CENTER,
                    format!("{}   {count}", group_title(group).to_uppercase()),
                    fonts::medium(11.5),
                    color(tokens.text3),
                );
                for _ in 0..count {
                    let change = &snapshot.files[index];
                    let selected = index == state.selected;
                    let response = file_row(ui, change, selected, width, tokens);
                    if selected && state.scroll_to_selected {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        *clicked = Some(index);
                    }
                    index += 1;
                }
            }
            ui.add_space(metrics::SPACE_2);
        });
}

fn file_row(ui: &mut egui::Ui, change: &FileChange, selected: bool, width: f32, tokens: &monkeyshell_ui::UiTokens) -> egui::Response {
    let color = monkeyshell_ui::theme::color;
    let (outer, response) = ui.allocate_exact_size(egui::vec2(width, metrics::LIST_ROW), egui::Sense::click());
    let rect = outer.shrink2(egui::vec2(6.0, 0.0));
    let radius = egui::CornerRadius::same(metrics::RADIUS_CONTROL);
    if selected {
        ui.painter().rect_filled(rect, radius, color(tokens.accent_soft));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, color(tokens.s3));
    }
    let (letter, tint) = if change.untracked {
        ('?', color(tokens.text3))
    } else if change.conflicted {
        ('U', color(tokens.danger))
    } else {
        let kind = change.worktree.or(change.index);
        (kind.map_or('M', ChangeKind::letter), kind_color(kind, !change.is_unstaged(), tokens))
    };
    let badge = egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), egui::vec2(20.0, 20.0));
    ui.painter().rect_filled(badge, egui::CornerRadius::same(metrics::RADIUS_CHIP), color(tokens.s3));
    ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, letter.to_string(), fonts::medium(11.0), tint);
    let (dir, name) = match change.path.trim_end_matches('/').rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", change.path.trim_end_matches('/')),
    };
    let name = if change.path.ends_with('/') { format!("{name}/") } else { name.to_string() };
    let left = rect.left() + 38.0;
    let avail = (rect.right() - left - 8.0).max(40.0);
    let name_font = fonts::medium(metrics::TEXT_HEADING);
    let name = modal::truncate_to_width(ui, &name, name_font.clone(), avail);
    let name_w = ui.painter().layout_no_wrap(name.clone(), name_font.clone(), egui::Color32::WHITE).size().x;
    ui.painter().text(egui::pos2(left, rect.center().y), egui::Align2::LEFT_CENTER, &name, name_font, color(tokens.text1));
    if !dir.is_empty() {
        let room = avail - name_w - 8.0;
        if room > 36.0 {
            let dir = modal::truncate_to_width(ui, dir, fonts::body_sized(metrics::TEXT_CAPTION), room);
            ui.painter().text(
                egui::pos2(left + name_w + 8.0, rect.center().y + 1.0),
                egui::Align2::LEFT_CENTER,
                dir,
                fonts::body_sized(metrics::TEXT_CAPTION),
                color(tokens.text3),
            );
        }
    }
    response
}

fn diff_view(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    snapshot: &crate::git_changes::StatusSnapshot,
    state: &ChangesState,
    tokens: &monkeyshell_ui::UiTokens,
) {
    let color = monkeyshell_ui::theme::color;
    let Some(change) = snapshot.files.get(state.selected) else {
        return;
    };
    let bar_height = 44.0;
    let (bar, _) = ui.allocate_exact_size(egui::vec2(width, bar_height), egui::Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(egui::vec2(16.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = metrics::SPACE_2;
    let rows = state.rows.as_ref().filter(|(path, _)| *path == change.path).map(|(_, rows)| rows);
    let stats = rows.map(|rows| diff::stats(rows));
    let chips_w = if stats.is_some() { 120.0 } else { 0.0 };
    let path = modal::truncate_to_width(&child, &change.path, egui::FontId::monospace(12.5), (width - 32.0 - chips_w).max(60.0));
    child.label(egui::RichText::new(path).font(egui::FontId::monospace(12.5)).color(color(tokens.text1)));
    if let Some(stats) = stats {
        widgets::chip(&mut child, ChipKind::Success, &format!("+{}", stats.added));
        widgets::chip(&mut child, ChipKind::Danger, &format!("\u{2212}{}", stats.removed));
    }
    modal::hairline(ui, width);
    let content_height = height - bar_height - 1.0;
    let message = |ui: &mut egui::Ui, icon: Icon, tint: egui::Color32, text: &str| {
        centered_message(ui, egui::vec2(width, content_height), icon, tint, text, None, tokens);
    };
    match state.diffs.get(&change.path) {
        None => message(ui, Icon::Refresh, color(tokens.text2), tr("changes.loading")),
        Some(Err(error)) => message(ui, Icon::Warn, color(tokens.warning), &error.to_string()),
        Some(Ok(diff)) => match rows {
            None => message(ui, Icon::Refresh, color(tokens.text2), tr("changes.loading")),
            Some(rows) => diff_rows(ui, width, content_height, rows, diff.truncated, change, tokens),
        },
    }
}

fn section_title(kind: diff::SectionKind) -> &'static str {
    match kind {
        diff::SectionKind::Staged => tr("changes.section.staged"),
        diff::SectionKind::Unstaged => tr("changes.section.unstaged"),
        diff::SectionKind::UntrackedFile => tr("changes.section.untracked_file"),
        diff::SectionKind::UntrackedDirectory => tr("changes.section.untracked_directory"),
    }
}

fn diff_rows(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    rows: &[diff::DiffRow],
    truncated: bool,
    change: &FileChange,
    tokens: &monkeyshell_ui::UiTokens,
) {
    use diff::RowKind;
    let color = monkeyshell_ui::theme::color;
    let mono = egui::FontId::monospace(12.5);
    let char_w = ui.painter().layout_no_wrap("M".to_string(), mono.clone(), egui::Color32::WHITE).size().x;
    let row_h = 20.0;
    let digits = diff::gutter_digits(rows);
    let gutter_w = digits as f32 * char_w + 16.0;
    let text_x = 2.0 * gutter_w + 22.0;
    let max_chars = rows.iter().map(|row| row.text.chars().count()).max().unwrap_or(0);
    let content_w = (text_x + max_chars as f32 * char_w + 24.0).max(width);
    let foot = if truncated { 28.0 } else { 0.0 };
    let tint = |status: monkeyshell_vt::Rgb, amount: f32| color(monkeyshell_ui::tokens::tinted_fill(tokens.s2, status, amount, tokens.text1));
    let add_fill = tint(tokens.success, 0.13);
    let del_fill = tint(tokens.danger, 0.13);
    let add_word = tint(tokens.success, 0.34);
    let del_word = tint(tokens.danger, 0.34);
    egui::ScrollArea::both()
        .id_salt(("ms-changes-diff", change.path.as_str()))
        .max_height(height - foot)
        .min_scrolled_height(height - foot)
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            for row in &rows[range] {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(content_w, row_h), egui::Sense::hover());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let painter = ui.painter();
                let center_y = rect.center().y;
                match row.kind {
                    RowKind::Added => {
                        painter.rect_filled(rect, 0.0, add_fill);
                    }
                    RowKind::Removed => {
                        painter.rect_filled(rect, 0.0, del_fill);
                    }
                    RowKind::Hunk | RowKind::Section(_) => {
                        painter.rect_filled(rect, 0.0, color(tokens.s1));
                    }
                    _ => {}
                }
                match row.kind {
                    RowKind::Hunk => {
                        painter.text(
                            egui::pos2(rect.left() + 16.0, center_y),
                            egui::Align2::LEFT_CENTER,
                            &row.text,
                            fonts::body_sized(metrics::TEXT_CAPTION),
                            color(tokens.accent_text),
                        );
                        continue;
                    }
                    RowKind::Section(kind) => {
                        painter.text(
                            egui::pos2(rect.left() + 16.0, center_y),
                            egui::Align2::LEFT_CENTER,
                            section_title(kind).to_uppercase(),
                            fonts::medium(11.0),
                            color(tokens.text2),
                        );
                        continue;
                    }
                    RowKind::Note => {
                        painter.text(
                            egui::pos2(rect.left() + 16.0, center_y),
                            egui::Align2::LEFT_CENTER,
                            &row.text,
                            fonts::body_sized(metrics::TEXT_SMALL),
                            color(tokens.text2),
                        );
                        continue;
                    }
                    _ => {}
                }
                let number = |value: Option<u32>| value.map_or(String::new(), |n| n.to_string());
                for (slot, value) in [row.old, row.new].into_iter().enumerate() {
                    painter.text(
                        egui::pos2(rect.left() + gutter_w * (slot as f32 + 1.0) - 8.0, center_y),
                        egui::Align2::RIGHT_CENTER,
                        number(value),
                        mono.clone(),
                        color(tokens.text3),
                    );
                }
                let sign = match row.kind {
                    RowKind::Added => Some(("+", tokens.success)),
                    RowKind::Removed => Some(("\u{2212}", tokens.danger)),
                    _ => None,
                };
                if let Some((sign, tint)) = sign {
                    painter.text(
                        egui::pos2(rect.left() + 2.0 * gutter_w + 6.0, center_y),
                        egui::Align2::LEFT_CENTER,
                        sign,
                        mono.clone(),
                        color(tint),
                    );
                }
                let x = rect.left() + text_x;
                if let Some((start, end)) = row.emphasis.filter(|_| !row.text.contains('\t')) {
                    let word = if row.kind == RowKind::Added { add_word } else { del_word };
                    let span = egui::Rect::from_min_max(
                        egui::pos2(x + start as f32 * char_w, rect.top() + 1.0),
                        egui::pos2(x + end as f32 * char_w, rect.bottom() - 1.0),
                    );
                    painter.rect_filled(span, 2.0, word);
                }
                let text = row.text.replace('\t', "    ");
                painter.text(egui::pos2(x, center_y), egui::Align2::LEFT_CENTER, text, mono.clone(), color(tokens.text1));
            }
        });
    if truncated {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, foot), egui::Sense::hover());
        ui.painter().text(
            rect.left_center() + egui::vec2(16.0, 0.0),
            egui::Align2::LEFT_CENTER,
            tr("changes.output_truncated"),
            fonts::body_sized(metrics::TEXT_CAPTION),
            color(tokens.warning),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_changes::{BranchInfo, StatusSnapshot};

    #[cfg(unix)]
    fn app(tag: &str) -> crate::test_support::TestApp {
        crate::test_support::test_app(tag)
    }

    fn file(path: &str) -> FileChange {
        FileChange {
            path: path.to_string(),
            orig_path: None,
            index: None,
            worktree: Some(ChangeKind::Modified),
            conflicted: false,
            untracked: false,
        }
    }

    fn with_files(app: &mut App, count: usize) {
        let files = (0..count).map(|i| file(&format!("f{i}.txt"))).collect();
        app.changes.load = ChangesLoad::Ready(StatusSnapshot {
            root: PathBuf::from("/nonexistent"),
            branch: BranchInfo::default(),
            files,
            files_truncated: false,
        });
    }

    #[cfg(unix)]
    #[test]
    fn open_and_close_toggle_the_overlay_and_reset_its_state() {
        let mut app = app("toggle");
        app.open_changes();
        assert!(app.changes_open);
        assert!(app.changes_dirty);
        assert!(matches!(app.changes.load, ChangesLoad::Loading));
        app.close_changes();
        assert!(!app.changes_open);
        assert!(matches!(app.changes.load, ChangesLoad::Idle));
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
            |a| a.pending_close = Some(crate::app::CloseRequest::Window),
        ] {
            let mut fresh = app("modal");
            set(&mut fresh);
            fresh.open_changes();
            assert!(!fresh.changes_open);
        }
    }

    #[cfg(unix)]
    #[test]
    fn other_overlays_do_not_open_over_the_changes_view() {
        let mut app = app("blocks-palette");
        app.open_changes();
        app.open_palette();
        assert!(!app.palette_open);
    }

    #[cfg(unix)]
    #[test]
    fn the_palette_lists_the_changes_action() {
        let app = app("palette");
        let entries = app.build_palette_entries();
        let entry = entries.iter().find(|e| e.label == "Git changes").expect("palette entry");
        assert_eq!(entry.shortcut.as_deref(), Some("ctrl+shift+j"));
    }

    #[cfg(unix)]
    #[test]
    fn selection_moves_within_range_and_never_goes_out_of_bounds() {
        let mut app = app("selection");
        with_files(&mut app, 3);
        app.changes.move_selection(-1);
        assert_eq!(app.changes.selected, 0);
        app.changes.move_selection(1);
        app.changes.move_selection(1);
        app.changes.move_selection(1);
        assert_eq!(app.changes.selected, 2);
        app.changes.select(99);
        assert_eq!(app.changes.selected, 2);
        app.changes.select(1);
        assert_eq!(app.changes.selected_change().unwrap().path, "f1.txt");
    }

    #[cfg(unix)]
    #[test]
    fn selection_on_an_empty_list_stays_at_zero() {
        let mut app = app("empty");
        with_files(&mut app, 0);
        app.changes.move_selection(1);
        app.changes.select(5);
        assert_eq!(app.changes.selected, 0);
        assert!(app.changes.selected_change().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_without_a_known_directory_shows_the_clear_message() {
        let mut app = app("nodir");
        let pane_id = app.tabs[0].focused;
        let cwd = app.panes.get(&pane_id).unwrap().vt.cwd().map(str::to_string);
        if cwd.is_some() {
            return;
        }
        app.open_changes();
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            app.poll_changes();
            !app.changes.is_busy()
        });
        if let ChangesLoad::Failed(error) = &app.changes.load {
            assert!(error.to_string().contains("no known working directory"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_show_changes_key_action_opens_the_overlay() {
        let mut app = app("action");
        app.perform_key_action_without_loop(monkeyshell_config::KeyAction::ShowChanges);
        assert!(app.changes_open);
    }

    #[cfg(unix)]
    #[test]
    fn refresh_without_a_directory_fails_clearly_and_resets_the_selection() {
        let mut app = app("restore");
        with_files(&mut app, 4);
        app.changes.select(2);
        app.changes.refresh(None);
        assert!(matches!(app.changes.load, ChangesLoad::Loading));
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            app.changes.poll();
            !app.changes.is_busy()
        });
        assert!(matches!(app.changes.load, ChangesLoad::Failed(_)));
        assert_eq!(app.changes.selected, 0);
    }
}
