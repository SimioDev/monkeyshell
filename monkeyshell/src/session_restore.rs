use super::*;
use crate::saved_layouts::{SavedChild, SavedNode, SavedTab};
use crate::session_state::{self, Decision, Reason, Session};
use monkeyshell_config::RestoreMode;
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args, tr_plural};

pub(crate) const TAG_RESTORE: &str = "session:restore";
pub(crate) const TAG_FRESH: &str = "session:fresh";

pub(crate) struct RestoreReport {
    pub(crate) tabs: usize,
    pub(crate) panes: usize,
    pub(crate) missing_dirs: usize,
}

fn resolve_tree(node: SavedNode, home: Option<&std::path::Path>, missing: &mut usize) -> SavedNode {
    match node {
        SavedNode::Leaf { cwd } => {
            let (resolved, gone) = session_state::resolve_cwd(cwd.as_deref(), home);
            if gone {
                *missing += 1;
            }
            SavedNode::Leaf { cwd: resolved.map(|path| path.to_string_lossy().into_owned()) }
        }
        SavedNode::Split { orientation, children } => SavedNode::Split {
            orientation,
            children: children
                .into_iter()
                .map(|child| SavedChild { ratio: child.ratio, node: resolve_tree(child.node, home, missing) })
                .collect(),
        },
    }
}

fn pane_session_cwd(pane: &Pane) -> Option<String> {
    pane.vt
        .cwd()
        .map(str::to_string)
        .or_else(|| monkeyshell_platform::process::cwd_of(pane.pty.pid() as i32).map(|path| path.to_string_lossy().into_owned()))
}

fn pane_session_hint(pane: &Pane) -> Option<String> {
    let last = pane.vt.blocks().last().map(|block| block.start_line);
    match last.and_then(|start| pane.vt.block_command(start)) {
        Some(command) => Some(command),
        None => pane.restore_hint.clone(),
    }
}

impl App {
    pub(crate) fn capture_session(&self) -> Session {
        session_state::capture_with_hosts(
            &self.tabs,
            self.active_tab,
            &|id| self.panes.get(&id).and_then(pane_session_cwd),
            &|id| self.panes.get(&id).and_then(pane_session_hint),
            &|id| self.panes.get(&id).is_some_and(|pane| pane.broadcast_group_member),
            &|id| {
                self.panes
                    .get(&id)
                    .and_then(|pane| pane.host_socket.as_ref())
                    .map(|socket| socket.to_string_lossy().into_owned())
            },
        )
    }

    fn session_saving_enabled(&self) -> bool {
        self.session_owner
            && self.session_path.is_some()
            && self.config.session.restore != RestoreMode::Off
            && self.pending_restore.is_none()
    }

    fn submit_session_snapshot(&mut self) {
        let Some(path) = self.session_path.clone() else {
            return;
        };
        let snapshot = self.capture_session();
        if snapshot.tabs.is_empty() || !self.session_gate.changed(&snapshot) {
            return;
        }
        let Ok(bytes) = session_state::encode(&snapshot) else {
            return;
        };
        self.session_writer.submit(path, bytes);
        self.session_gate.mark_saved(snapshot);
    }

    pub(crate) fn tick_session_save(&mut self, now: Instant) {
        if !self.session_saving_enabled() || !self.session_gate.due(now) {
            return;
        }
        self.submit_session_snapshot();
    }

    pub(crate) fn save_session_on_exit(&mut self) {
        if self.session_saving_enabled() {
            self.submit_session_snapshot();
            if self.config.session.keep_running {
                for pane in self.panes.values_mut() {
                    pane.detach_from_host();
                }
            }
        }
        self.session_writer.finish();
    }

    pub(crate) fn restore_session(&mut self, session: &Session) -> Option<RestoreReport> {
        let home = monkeyshell_platform::dirs::home_dir();
        let mut missing_dirs = 0;
        let saved: Vec<SavedTab> = session
            .tabs
            .iter()
            .map(|entry| {
                let mut tab = entry.tab.clone();
                tab.root = resolve_tree(tab.root, home.as_deref(), &mut missing_dirs);
                tab
            })
            .collect();
        let hosts: Vec<Vec<Option<session::RestoredHost>>> = session
            .tabs
            .iter()
            .map(|entry| {
                entry
                    .leaves
                    .iter()
                    .map(|meta| {
                        meta.host.as_ref().map(|socket| session::RestoredHost {
                            socket: std::path::PathBuf::from(socket),
                            pane_id: meta.host_pane,
                        })
                    })
                    .collect()
            })
            .collect();
        let first = self.spawn_saved_tabs_with_hosts(&saved, &hosts)?;
        let spawned = self.tabs.len() - first;
        let mut panes = 0;
        for (offset, entry) in session.tabs.iter().enumerate().take(spawned) {
            let tab = &mut self.tabs[first + offset];
            let ids = tab.panes.clone();
            panes += ids.len();
            if let Some(id) = ids.get(entry.focused) {
                tab.focused = *id;
            }
            tab.zoomed = entry.zoomed.and_then(|index| ids.get(index).copied());
            for (index, id) in ids.iter().enumerate() {
                let (Some(meta), Some(pane)) = (entry.leaves.get(index), self.panes.get_mut(id)) else {
                    continue;
                };
                pane.broadcast_group_member = meta.group;
                pane.restore_hint = meta.hint.clone();
            }
        }
        for _ in 0..first {
            self.close_tab(0);
        }
        self.active_tab = session.active_tab.min(self.tabs.len().saturating_sub(1));
        let numbered = self.tabs.iter().filter_map(|tab| tab.name.parse::<usize>().ok()).max().unwrap_or(0);
        self.next_tab_number = self.next_tab_number.max(numbered as u64).max(self.tabs.len() as u64);
        self.layout_dirty = true;
        self.relayout_active_tab_to_window();
        Some(RestoreReport { tabs: spawned, panes, missing_dirs })
    }

    pub(crate) fn begin_session_restore(&mut self, request: &crate::cli::LaunchRequest, primary: bool) {
        self.session_owner = primary;
        if self.session_path.is_none() {
            self.session_path = session_state::session_path();
        }
        let decision = session_state::decide(self.config.session.restore, request.is_plain(), primary);
        let Some(path) = self.session_path.clone() else {
            return;
        };
        if decision == Decision::Skip {
            return;
        }
        match session_state::read(&path) {
            Err(Reason::Missing) => {}
            Err(reason) => {
                if reason != Reason::Unreadable {
                    session_state::quarantine(&path);
                }
                let body = tr(reason.key());
                self.push_toast(ToastKind::Warning, tr("session.ignored_title"), Some(body), None);
            }
            Ok(session) if decision == Decision::Restore => self.apply_session_restore(&session),
            Ok(session) => {
                if !self.config.ui.toasts {
                    return;
                }
                let (tabs, panes) = session.counts();
                let title = tr_args(
                    "session.ask_title",
                    &[("tabs", &tr_plural("session.tabs", tabs as u64)), ("panes", &tr_plural("session.panes", panes as u64))],
                );
                let now = self.toasts.seconds();
                let id = self.toasts.queue.push_with_actions(
                    now,
                    ToastKind::Info,
                    &title,
                    Some(tr("session.ask_body")),
                    &[(tr("session.restore_button"), TAG_RESTORE), (tr("session.fresh_button"), TAG_FRESH)],
                );
                self.toasts.queue.pin(id);
                self.pending_restore = Some(session);
            }
        }
    }

    fn apply_session_restore(&mut self, session: &Session) {
        let Some(report) = self.restore_session(session) else {
            return;
        };
        let restored = self.capture_session();
        if restored.tabs.len() == session.tabs.len() {
            self.session_gate.mark_saved(restored);
        }
        if report.missing_dirs > 0 {
            let title = tr_args(
                "session.restored_title",
                &[
                    ("tabs", &tr_plural("session.tabs", report.tabs as u64)),
                    ("panes", &tr_plural("session.panes", report.panes as u64)),
                ],
            );
            let body = tr_plural("session.cwd_missing", report.missing_dirs as u64);
            self.push_toast(ToastKind::Warning, &title, Some(&body), None);
        }
    }

    pub(crate) fn handle_session_toast_action(&mut self, tag: &str) -> bool {
        match tag {
            TAG_RESTORE => {
                if let Some(session) = self.pending_restore.take() {
                    self.apply_session_restore(&session);
                }
                true
            }
            TAG_FRESH => {
                self.pending_restore = None;
                if let Some(path) = self.session_path.as_deref() {
                    let _ = session_state::clear(path);
                }
                self.session_gate.forget();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn forget_saved_session(&mut self) {
        self.pending_restore = None;
        self.session_gate.forget();
        let Some(path) = self.session_path.clone().or_else(session_state::session_path) else {
            return;
        };
        let _ = session_state::clear(&path);
        self.push_toast(ToastKind::Success, tr("session.forgotten_title"), None, None);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::cli::LaunchRequest;
    use crate::test_support::{TestDir, test_app, test_app_with, test_config, wait_until, test_timeout};

    fn with_session_dir(app: &mut App, dir: &TestDir) -> std::path::PathBuf {
        let path = dir.path().join("state").join("session.json");
        app.session_path = Some(path.clone());
        path
    }

    fn on_config() -> monkeyshell_config::Config {
        let mut config = test_config();
        config.session.restore = RestoreMode::On;
        config
    }

    fn build_layout(app: &mut App, work: &std::path::Path) {
        let first = app.tabs[0].focused;
        app.panes.get_mut(&first).unwrap().vt.feed(format!("\x1b]7;file://localhost{}\x07", work.display()).as_bytes());
        app.split_focused(layout::Orientation::Vertical);
        app.new_tab();
        app.tabs[1].name = "logs".to_string();
        app.tabs[1].custom_name = true;
        app.active_tab = 1;
    }

    #[test]
    fn capture_and_restore_rebuild_the_tabs_splits_names_focus_and_directories() {
        let work = tempfile::Builder::new().tempdir_in(monkeyshell_platform::dirs::short_temp_dir()).unwrap();
        let mut source = test_app_with("session-src", on_config());
        build_layout(&mut source, work.path());
        let session = source.capture_session();
        assert_eq!(session.counts(), (2, 3));

        let mut target = test_app_with("session-dst", on_config());
        let report = target.restore_session(&session).expect("restored");
        assert_eq!((report.tabs, report.panes, report.missing_dirs), (2, 3, 0));
        assert_eq!(target.tabs.len(), 2);
        assert_eq!(target.tabs[0].panes.len(), 2);
        assert_eq!(target.tabs[1].name, "logs");
        assert!(target.tabs[1].custom_name);
        assert_eq!(target.active_tab, 1);
        assert_eq!(target.panes.len(), 3);
        let first = target.tabs[0].panes[0];
        let expected = work.path().canonicalize().unwrap();
        assert!(wait_until(test_timeout(), || {
            monkeyshell_platform::process::cwd_of(target.panes[&first].pty.pid() as i32)
                .and_then(|path| path.canonicalize().ok())
                == Some(expected.clone())
        }));
        assert_eq!(target.capture_session().tabs[0].tab.root, session.tabs[0].tab.root);
    }

    #[test]
    fn restoring_replaces_the_initial_tab_and_keeps_numbering_going() {
        let mut source = test_app_with("session-num-src", on_config());
        source.new_tab();
        source.new_tab();
        let session = source.capture_session();
        let mut target = test_app_with("session-num-dst", on_config());
        target.restore_session(&session).unwrap();
        assert_eq!(target.tabs.len(), 3);
        assert_eq!(target.panes.len(), 3);
        let before = target.next_tab_number;
        let label = target.next_tab_label();
        assert!(label.parse::<u64>().unwrap() > before);
        assert!(target.tabs.iter().all(|tab| tab.name != label));
    }

    #[test]
    fn missing_directories_fall_back_to_home_and_are_counted() {
        let mut session = {
            let source = test_app_with("session-miss-src", on_config());
            source.capture_session()
        };
        if let crate::saved_layouts::SavedNode::Leaf { cwd } = &mut session.tabs[0].tab.root {
            *cwd = Some("/no/such/dir/monkeyshell-session".to_string());
        }
        let mut target = test_app_with("session-miss-dst", on_config());
        let report = target.restore_session(&session).expect("restored");
        assert_eq!(report.missing_dirs, 1);
        let home = monkeyshell_platform::dirs::home_dir().and_then(|home| home.canonicalize().ok());
        let pane = target.tabs[0].panes[0];
        assert!(wait_until(test_timeout(), || {
            monkeyshell_platform::process::cwd_of(target.panes[&pane].pty.pid() as i32)
                .and_then(|path| path.canonicalize().ok())
                == home
        }));
    }

    #[test]
    fn focus_zoom_group_and_hints_survive_a_restore_but_nothing_is_run() {
        let mut source = test_app_with("session-meta-src", on_config());
        source.split_focused(layout::Orientation::Horizontal);
        let ids = source.tabs[0].panes.clone();
        source.tabs[0].focused = ids[0];
        source.tabs[0].zoomed = Some(ids[1]);
        source.panes.get_mut(&ids[1]).unwrap().broadcast_group_member = true;
        source.panes.get_mut(&ids[1]).unwrap().restore_hint = Some("make deploy".to_string());
        let session = source.capture_session();
        let mut target = test_app_with("session-meta-dst", on_config());
        target.restore_session(&session).unwrap();
        let new_ids = target.tabs[0].panes.clone();
        assert_eq!(target.tabs[0].focused, new_ids[0]);
        assert_eq!(target.tabs[0].zoomed, Some(new_ids[1]));
        assert!(target.panes[&new_ids[1]].broadcast_group_member);
        assert!(!target.panes[&new_ids[0]].broadcast_group_member);
        assert_eq!(target.panes[&new_ids[1]].restore_hint.as_deref(), Some("make deploy"));
        assert!(target.panes[&new_ids[0]].restore_hint.is_none());
        let pane = target.panes.get_mut(&new_ids[1]).unwrap();
        pane.drain_output();
        assert!(!pane.vt.recent_text(None).contains("make deploy"));
    }

    #[test]
    fn begin_restore_is_a_no_op_when_off_and_restores_silently_when_on() {
        let mut source = test_app_with("session-begin-src", on_config());
        source.new_tab();
        let session = source.capture_session();

        let dir = TestDir::new("session-begin");
        let path = dir.path().join("session.json");
        session_state::write(&path, &session).unwrap();

        let mut off = test_app("session-begin-off");
        off.session_path = Some(path.clone());
        off.begin_session_restore(&LaunchRequest::default(), true);
        assert_eq!(off.tabs.len(), 1);
        assert!(off.pending_restore.is_none());

        let mut on = test_app_with("session-begin-on", on_config());
        on.session_path = Some(path.clone());
        on.begin_session_restore(&LaunchRequest::default(), true);
        assert_eq!(on.tabs.len(), 2);
        assert!(on.session_owner);
        assert!(path.exists());
    }

    #[test]
    fn a_second_instance_or_a_launch_with_arguments_never_restores() {
        let mut source = test_app_with("session-skip-src", on_config());
        source.new_tab();
        let session = source.capture_session();
        let dir = TestDir::new("session-skip");
        let path = dir.path().join("session.json");
        session_state::write(&path, &session).unwrap();

        let mut not_primary = test_app_with("session-skip-a", on_config());
        not_primary.session_path = Some(path.clone());
        not_primary.begin_session_restore(&LaunchRequest::default(), false);
        assert_eq!(not_primary.tabs.len(), 1);
        assert!(!not_primary.session_owner);

        for request in [
            LaunchRequest { command: Some(vec!["htop".into()]), ..LaunchRequest::default() },
            LaunchRequest { shell_command: Some("ls".into()), ..LaunchRequest::default() },
            LaunchRequest { cwd: Some("/tmp".into()), ..LaunchRequest::default() },
            LaunchRequest { layout: Some("dev".into()), ..LaunchRequest::default() },
            LaunchRequest { title: Some("x".into()), ..LaunchRequest::default() },
        ] {
            let mut app = test_app_with("session-skip-b", on_config());
            app.session_path = Some(path.clone());
            app.begin_session_restore(&request, true);
            assert_eq!(app.tabs.len(), 1);
            assert!(app.pending_restore.is_none());
        }
    }

    #[test]
    fn ask_mode_waits_for_the_answer_and_never_overwrites_the_saved_file_meanwhile() {
        let mut config = on_config();
        config.session.restore = RestoreMode::Ask;
        let mut source = test_app_with("session-ask-src", on_config());
        source.new_tab();
        let session = source.capture_session();
        let dir = TestDir::new("session-ask");
        let path = dir.path().join("session.json");
        session_state::write(&path, &session).unwrap();

        let mut app = test_app_with("session-ask", config);
        app.session_path = Some(path.clone());
        app.begin_session_restore(&LaunchRequest::default(), true);
        assert_eq!(app.tabs.len(), 1);
        assert!(app.pending_restore.is_some());
        let toast = app.toasts.queue.toasts().last().unwrap().clone();
        assert!(toast.title.contains("2 tabs") && toast.title.contains("2 panes"), "{}", toast.title);
        assert_eq!(toast.actions.len(), 2);
        assert_eq!(toast.remaining(), None);

        app.session_gate = session_state::SaveGate::new(Duration::ZERO, Instant::now());
        app.tick_session_save(Instant::now() + Duration::from_secs(1));
        app.save_session_on_exit();
        assert_eq!(session_state::read(&path).unwrap(), session);

        assert!(app.handle_session_toast_action(TAG_RESTORE));
        assert!(app.pending_restore.is_none());
        assert_eq!(app.tabs.len(), 2);
    }

    #[test]
    fn choosing_to_start_clean_deletes_the_saved_session_and_resumes_saving() {
        let mut config = on_config();
        config.session.restore = RestoreMode::Ask;
        let mut source = test_app_with("session-fresh-src", on_config());
        source.new_tab();
        let dir = TestDir::new("session-fresh");
        let path = dir.path().join("session.json");
        session_state::write(&path, &source.capture_session()).unwrap();
        let mut app = test_app_with("session-fresh", config);
        app.session_path = Some(path.clone());
        app.begin_session_restore(&LaunchRequest::default(), true);
        assert!(app.handle_session_toast_action(TAG_FRESH));
        assert!(app.pending_restore.is_none());
        assert!(!path.exists());
        assert!(!app.handle_session_toast_action("something-else"));
        app.save_session_on_exit();
        assert_eq!(session_state::read(&path).unwrap().counts(), (1, 1));
    }

    #[test]
    fn a_corrupt_file_degrades_to_a_clean_session_with_a_warning_and_a_kept_copy() {
        let dir = TestDir::new("session-corrupt");
        let path = dir.path().join("session.json");
        std::fs::write(&path, b"{ definitely not json").unwrap();
        let mut app = test_app_with("session-corrupt", on_config());
        app.session_path = Some(path.clone());
        app.begin_session_restore(&LaunchRequest::default(), true);
        assert_eq!(app.tabs.len(), 1);
        assert!(app.pending_restore.is_none());
        assert!(dir.path().join("session.json.broken").exists());
        let toast = app.toasts.queue.toasts().last().expect("warning toast");
        assert_eq!(toast.kind, ToastKind::Warning);
    }

    #[test]
    fn a_future_version_file_is_kept_aside_and_ignored() {
        let dir = TestDir::new("session-future");
        let path = dir.path().join("session.json");
        std::fs::write(&path, br#"{"version":9,"tabs":[]}"#).unwrap();
        let mut app = test_app_with("session-future", on_config());
        app.session_path = Some(path.clone());
        app.begin_session_restore(&LaunchRequest::default(), true);
        assert_eq!(app.tabs.len(), 1);
        assert!(dir.path().join("session.json.broken").exists());
    }

    #[test]
    fn nothing_is_saved_unless_this_instance_owns_the_session_and_the_mode_is_on() {
        let dir = TestDir::new("session-save");
        let mut app = test_app_with("session-save", on_config());
        let path = with_session_dir(&mut app, &dir);
        app.session_gate = session_state::SaveGate::new(Duration::ZERO, Instant::now());
        app.tick_session_save(Instant::now() + Duration::from_secs(1));
        app.save_session_on_exit();
        assert!(!path.exists());

        app.session_owner = true;
        app.config.session.restore = RestoreMode::Off;
        app.save_session_on_exit();
        assert!(!path.exists());

        app.config.session.restore = RestoreMode::On;
        app.session_gate = session_state::SaveGate::new(Duration::from_secs(10), Instant::now());
        let now = Instant::now();
        app.tick_session_save(now + Duration::from_secs(1));
        app.session_writer.finish();
        assert!(!path.exists());
        app.tick_session_save(now + Duration::from_secs(11));
        app.session_writer.finish();
        assert_eq!(session_state::read(&path).unwrap().counts(), (1, 1));
    }

    #[test]
    fn an_unchanged_layout_is_not_rewritten_and_a_change_is() {
        let dir = TestDir::new("session-change");
        let mut app = test_app_with("session-change", on_config());
        let path = with_session_dir(&mut app, &dir);
        app.session_owner = true;
        let start = Instant::now();
        app.session_gate = session_state::SaveGate::new(Duration::from_secs(10), start);
        app.tick_session_save(start + Duration::from_secs(10));
        app.session_writer.finish();
        std::fs::remove_file(&path).unwrap();
        app.tick_session_save(start + Duration::from_secs(20));
        app.session_writer.finish();
        assert!(!path.exists(), "an unchanged session must not be rewritten");
        app.new_tab();
        app.tick_session_save(start + Duration::from_secs(30));
        app.session_writer.finish();
        assert_eq!(session_state::read(&path).unwrap().counts(), (2, 2));
    }

    #[test]
    fn forgetting_the_saved_session_removes_the_file_and_the_pending_offer() {
        let dir = TestDir::new("session-forget");
        let mut app = test_app_with("session-forget", on_config());
        let path = with_session_dir(&mut app, &dir);
        session_state::write(&path, &app.capture_session()).unwrap();
        app.pending_restore = Some(app.capture_session());
        app.forget_saved_session();
        assert!(!path.exists());
        assert!(app.pending_restore.is_none());
    }

    #[test]
    fn the_palette_offers_forget_saved_session() {
        let mut app = test_app("session-palette");
        let entries = app.build_palette_entries();
        let index = entries
            .iter()
            .position(|entry| entry.command == crate::palette::PaletteCommand::ForgetSession)
            .expect("forget entry");
        app.palette_entries = entries;
        let dir = TestDir::new("session-palette");
        let path = with_session_dir(&mut app, &dir);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"x").unwrap();
        app.execute_palette_entry(index);
        assert!(!path.exists());
    }
}
