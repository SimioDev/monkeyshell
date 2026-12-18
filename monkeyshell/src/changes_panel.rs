use std::path::PathBuf;

use crate::app::App;
use monkeyshell_ui::{tr, tr_plural};
use crate::git_changes::{ChangeKind, ChangesLoad, DiffLineKind, FileChange, classify_diff_line};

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

fn status_text(change: &FileChange, tokens: &monkeyshell_ui::UiTokens) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::monospace(13.0);
    let mut push = |text: String, color: egui::Color32| {
        job.append(&text, 0.0, egui::TextFormat { font_id: font.clone(), color, ..Default::default() });
    };
    if change.untracked {
        push("??".to_string(), monkeyshell_ui::theme::color(tokens.text3));
    } else if change.conflicted {
        push("UU".to_string(), monkeyshell_ui::theme::color(tokens.danger));
    } else {
        let letter = |kind: Option<ChangeKind>| kind.map_or(' ', ChangeKind::letter).to_string();
        push(letter(change.index), kind_color(change.index, true, tokens));
        push(letter(change.worktree), kind_color(change.worktree, false, tokens));
    }
    job
}

fn diff_color(kind: DiffLineKind, tokens: &monkeyshell_ui::UiTokens) -> egui::Color32 {
    let color = monkeyshell_ui::theme::color;
    match kind {
        DiffLineKind::Added => color(tokens.success),
        DiffLineKind::Removed => color(tokens.danger),
        DiffLineKind::Hunk => color(tokens.accent_text),
        DiffLineKind::Meta => color(tokens.text3),
        DiffLineKind::Context => color(tokens.text1),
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

        let screen = ctx.content_rect().size();
        let size = egui::vec2((screen.x - 48.0).clamp(480.0, 1400.0), (screen.y - 72.0).clamp(300.0, 900.0));
        let state = &self.changes;
        let mut close = false;
        let mut refresh = false;
        let mut clicked: Option<usize> = None;
        let mut step: isize = 0;

        let full_output = ctx.run_pass(raw_input, |ctx| {
            let tokens = monkeyshell_ui::theme::tokens(ctx);
            egui::Window::new("monkeyshell-changes")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .fixed_size(size)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(tr("changes.title"));
                        match &state.load {
                            ChangesLoad::Ready(snapshot) => {
                                ui.monospace(snapshot.branch.summary());
                                ui.label(tr_plural("changes.files", snapshot.files.len() as u64));
                                if snapshot.files_truncated {
                                    ui.colored_label(ui.visuals().warn_fg_color, tr("changes.truncated"));
                                }
                            }
                            ChangesLoad::Loading | ChangesLoad::Idle => {
                                ui.label(tr("changes.loading"));
                            }
                            ChangesLoad::Failed(_) => {}
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr("changes.close")).clicked() {
                                close = true;
                            }
                            if ui.button(tr("changes.refresh")).clicked() {
                                refresh = true;
                            }
                        });
                    });
                    ui.separator();
                    let body_height = (size.y - 70.0).max(100.0);
                    match &state.load {
                        ChangesLoad::Idle | ChangesLoad::Loading => {
                            ui.label(tr("changes.loading"));
                        }
                        ChangesLoad::Failed(error) => {
                            ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                        }
                        ChangesLoad::Ready(snapshot) if snapshot.files.is_empty() => {
                            ui.label(tr("changes.clean"));
                        }
                        ChangesLoad::Ready(snapshot) => {
                            let left_width = (size.x * 0.34).clamp(180.0, 420.0);
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(left_width, body_height),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_min_size(egui::vec2(left_width, body_height));
                                        egui::ScrollArea::vertical().id_salt("changes-files").max_height(body_height).show(
                                            ui,
                                            |ui| {
                                                for (index, change) in snapshot.files.iter().enumerate() {
                                                    let selected = index == state.selected;
                                                    let response = ui
                                                        .horizontal(|ui| {
                                                            ui.label(status_text(change, &tokens));
                                                            ui.selectable_label(
                                                                selected,
                                                                egui::RichText::new(change.path.as_str()).monospace(),
                                                            )
                                                        })
                                                        .inner;
                                                    if response.clicked() {
                                                        clicked = Some(index);
                                                    }
                                                    if selected && state.scroll_to_selected {
                                                        response.scroll_to_me(None);
                                                    }
                                                }
                                            },
                                        );
                                    },
                                );
                                ui.separator();
                                ui.vertical(|ui| {
                                    let Some(change) = snapshot.files.get(state.selected) else {
                                        return;
                                    };
                                    match state.diffs.get(&change.path) {
                                        None => {
                                            ui.label(tr("changes.loading"));
                                        }
                                        Some(Err(error)) => {
                                            ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                                        }
                                        Some(Ok(diff)) => {
                                            let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
                                            egui::ScrollArea::both()
                                                .id_salt(("changes-diff", change.path.as_str()))
                                                .max_height(body_height - 24.0)
                                                .auto_shrink([false, false])
                                                .show_rows(ui, row_height, diff.lines.len(), |ui, range| {
                                                    for line in &diff.lines[range] {
                                                        let color = diff_color(classify_diff_line(line), &tokens);
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(line.as_str()).monospace().color(color),
                                                            )
                                                            .extend(),
                                                        );
                                                    }
                                                });
                                            if diff.truncated {
                                                ui.colored_label(
                                                    ui.visuals().warn_fg_color,
                                                    tr("changes.output_truncated"),
                                                );
                                            }
                                        }
                                    }
                                });
                            });
                        }
                    }
                });
            ctx.input(|input| {
                if input.key_pressed(egui::Key::Escape) {
                    close = true;
                }
                if input.key_pressed(egui::Key::R) || input.key_pressed(egui::Key::F5) {
                    refresh = true;
                }
                if input.key_pressed(egui::Key::ArrowDown) {
                    step += 1;
                }
                if input.key_pressed(egui::Key::ArrowUp) {
                    step -= 1;
                }
            });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_changes::{BranchInfo, StatusSnapshot};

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

    #[test]
    fn it_does_not_open_over_another_modal_overlay() {
        for set in [
            (|a: &mut App| a.preferences_open = true) as fn(&mut App),
            |a| a.search_open = true,
            |a| a.tab_rename_open = true,
            |a| a.claude_open = true,
            |a| a.palette_open = true,
            |a| a.pending_close = Some(crate::app::CloseRequest::Window),
        ] {
            let mut fresh = app("modal");
            set(&mut fresh);
            fresh.open_changes();
            assert!(!fresh.changes_open);
        }
    }

    #[test]
    fn other_overlays_do_not_open_over_the_changes_view() {
        let mut app = app("blocks-palette");
        app.open_changes();
        app.open_palette();
        assert!(!app.palette_open);
    }

    #[test]
    fn the_palette_lists_the_changes_action() {
        let app = app("palette");
        let entries = app.build_palette_entries();
        let entry = entries.iter().find(|e| e.label == "Git changes").expect("palette entry");
        assert_eq!(entry.shortcut.as_deref(), Some("ctrl+shift+j"));
    }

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

    #[test]
    fn selection_on_an_empty_list_stays_at_zero() {
        let mut app = app("empty");
        with_files(&mut app, 0);
        app.changes.move_selection(1);
        app.changes.select(5);
        assert_eq!(app.changes.selected, 0);
        assert!(app.changes.selected_change().is_none());
    }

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

    #[test]
    fn the_show_changes_key_action_opens_the_overlay() {
        let mut app = app("action");
        app.perform_key_action_without_loop(monkeyshell_config::KeyAction::ShowChanges);
        assert!(app.changes_open);
    }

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
