use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use monkeyshell_config::CompletionMode;
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::tr;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::app::App;
use crate::completion::{self, Cache, Candidate, Outcome, Request, bytes_to_send};
use crate::key_input::KeyInput;
use crate::layout::PaneId;
use crate::session::Pane;

pub(crate) const AUTO_IDLE: Duration = Duration::from_millis(250);
pub(crate) const REFRESH_DELAY: Duration = Duration::from_millis(60);
pub(crate) const AUTO_MIN_CHARS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Manual,
    Auto,
    Refresh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gate {
    Ready(String),
    NotAtPrompt,
    NoPromptMarks,
}

pub(crate) fn gate(pane: &Pane) -> Gate {
    if pane.is_held() || pane.pty.has_foreground_job() || pane.agent().is_some() || pane.vt.alt_screen_active() {
        return Gate::NotAtPrompt;
    }
    if !pane.vt.has_prompt_marks() {
        return Gate::NoPromptMarks;
    }
    match pane.vt.editing_line() {
        Some(line) => Gate::Ready(line),
        None => Gate::NotAtPrompt,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PopupKey {
    Up,
    Down,
    Accept,
    Close,
}

pub(crate) fn popup_key(key: &Key, modifiers: ModifiersState) -> Option<PopupKey> {
    if modifiers.control_key() || modifiers.alt_key() || modifiers.super_key() {
        return None;
    }
    let Key::Named(named) = key else { return None };
    match named {
        NamedKey::ArrowUp if !modifiers.shift_key() => Some(PopupKey::Up),
        NamedKey::ArrowDown if !modifiers.shift_key() => Some(PopupKey::Down),
        NamedKey::Enter | NamedKey::Tab if !modifiers.shift_key() => Some(PopupKey::Accept),
        NamedKey::Escape => Some(PopupKey::Close),
        _ => None,
    }
}

struct Job {
    id: u64,
    request: Request,
}

struct Worker {
    jobs: Sender<Job>,
    replies: Receiver<(u64, Outcome)>,
}

fn spawn_worker() -> Worker {
    let (jobs, job_rx) = channel::<Job>();
    let (reply_tx, replies) = channel::<(u64, Outcome)>();
    let spawned = std::thread::Builder::new().name("completion".into()).spawn(move || {
        let mut cache = Cache::default();
        while let Ok(mut job) = job_rx.recv() {
            while let Ok(newer) = job_rx.try_recv() {
                job = newer;
            }
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                completion::complete(&job.request, &mut cache, Instant::now())
            }))
            .unwrap_or_default();
            if reply_tx.send((job.id, outcome)).is_err() {
                break;
            }
            crate::wake::wake();
        }
    });
    drop(spawned);
    Worker { jobs, replies }
}

#[derive(Debug, Clone)]
struct Pending {
    id: u64,
    pane_id: PaneId,
    line: String,
    origin: Origin,
}

#[derive(Debug, Clone)]
struct Timer {
    pane_id: PaneId,
    due: Instant,
    origin: Origin,
}

#[derive(Debug, Clone)]
pub(crate) struct Popup {
    pub(crate) pane_id: PaneId,
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) selected: usize,
    pub(crate) line: String,
    pub(crate) typed: String,
}

#[derive(Default)]
pub(crate) struct CompletionState {
    worker: Option<Worker>,
    next_id: u64,
    pending: Option<Pending>,
    timer: Option<Timer>,
    pub(crate) popup: Option<Popup>,
    warned: HashSet<PaneId>,
}

impl CompletionState {
    pub(crate) fn busy(&self) -> bool {
        self.popup.is_some() || self.pending.is_some() || self.timer.is_some()
    }
}

fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

fn environment_snapshot() -> Arc<HashMap<String, String>> {
    Arc::new(std::env::vars().collect())
}

fn printable(event: &KeyInput) -> bool {
    event.text.as_ref().is_some_and(|text| !text.is_empty() && text.chars().all(|c| !c.is_control()))
}

impl App {
    pub(crate) fn completion_active(&self) -> bool {
        self.completion.busy()
    }

    pub(crate) fn completion_popup_open(&self) -> bool {
        self.completion.popup.is_some()
    }

    pub(crate) fn close_completion(&mut self) {
        self.completion.popup = None;
        self.completion.pending = None;
        self.completion.timer = None;
    }

    fn warn_no_prompt_marks(&mut self, pane_id: PaneId) {
        if self.completion.warned.insert(pane_id) {
            self.push_toast(
                ToastKind::Warning,
                tr("completion.no_osc133_title"),
                Some(tr("completion.no_osc133_body")),
                None,
            );
        }
    }

    pub(crate) fn complete_env_action(&mut self, pane_id: PaneId) {
        if self.config.completion.mode == CompletionMode::Off {
            self.push_toast(ToastKind::Info, tr("completion.off_title"), Some(tr("completion.off_body")), None);
            return;
        }
        self.completion.timer = None;
        self.request_completion(pane_id, Origin::Manual);
    }

    fn request_completion(&mut self, pane_id: PaneId, origin: Origin) {
        let Some(pane) = self.panes.get(&pane_id) else { return };
        let line = match gate(pane) {
            Gate::Ready(line) => line,
            Gate::NoPromptMarks => {
                if self.completion.popup.is_some() {
                    self.close_completion();
                }
                self.warn_no_prompt_marks(pane_id);
                return;
            }
            Gate::NotAtPrompt => {
                self.close_completion();
                return;
            }
        };
        if origin == Origin::Auto && completion::typed_chars(&line) < AUTO_MIN_CHARS {
            return;
        }
        if origin == Origin::Refresh && completion::typed_chars(&line) == 0 {
            self.close_completion();
            return;
        }
        let Some(cwd) = crate::completion::pane_cwd(pane.vt.cwd(), pane.pty.pid(), monkeyshell_platform::process::proc_root()) else {
            return;
        };
        let request = Request {
            line: line.clone(),
            cwd,
            home: home_directory(),
            env: environment_snapshot(),
            settings: self.config.completion,
        };
        self.completion.next_id += 1;
        let id = self.completion.next_id;
        let worker = self.completion.worker.get_or_insert_with(spawn_worker);
        if worker.jobs.send(Job { id, request }).is_err() {
            self.completion.worker = None;
            return;
        }
        self.completion.pending = Some(Pending { id, pane_id, line, origin });
    }

    pub(crate) fn completion_handle_key(&mut self, pane_id: PaneId, event: &KeyInput) -> bool {
        let Some(popup) = self.completion.popup.as_ref() else { return false };
        if popup.pane_id != pane_id {
            self.close_completion();
            return false;
        }
        match popup_key(&event.logical_key, self.modifiers) {
            Some(PopupKey::Up) => {
                if let Some(popup) = self.completion.popup.as_mut() {
                    popup.selected = popup.selected.saturating_sub(1);
                }
                true
            }
            Some(PopupKey::Down) => {
                if let Some(popup) = self.completion.popup.as_mut() {
                    popup.selected = (popup.selected + 1).min(popup.candidates.len().saturating_sub(1));
                }
                true
            }
            Some(PopupKey::Close) => {
                self.close_completion();
                true
            }
            Some(PopupKey::Accept) => self.accept_completion(pane_id),
            None => false,
        }
    }

    fn accept_completion(&mut self, pane_id: PaneId) -> bool {
        let Some(popup) = self.completion.popup.take() else { return false };
        self.completion.pending = None;
        self.completion.timer = None;
        let Some(pane) = self.panes.get_mut(&pane_id) else { return false };
        match gate(pane) {
            Gate::Ready(line) if line == popup.line => {}
            _ => return false,
        }
        let Some(candidate) = popup.candidates.get(popup.selected) else { return true };
        let bytes = bytes_to_send(&candidate.edit);
        if pane.vt.has_selection() {
            pane.vt.clear_selection();
            self.selection_dirty = true;
        }
        pane.queue_write(&bytes);
        true
    }

    pub(crate) fn completion_after_key(&mut self, pane_id: PaneId, event: &KeyInput) {
        let typed = printable(event) || matches!(event.logical_key, Key::Named(NamedKey::Backspace | NamedKey::Delete | NamedKey::Space));
        let moved = matches!(
            event.logical_key,
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End)
        );
        let now = Instant::now();
        if self.completion.popup.is_some() {
            if typed || moved {
                self.completion.timer = Some(Timer { pane_id, due: now + REFRESH_DELAY, origin: Origin::Refresh });
            } else {
                self.close_completion();
            }
            return;
        }
        if self.config.completion.mode == CompletionMode::Auto && typed {
            self.completion.timer = Some(Timer { pane_id, due: now + AUTO_IDLE, origin: Origin::Auto });
        } else {
            self.completion.timer = None;
        }
    }

    pub(crate) fn completion_tick(&mut self, now: Instant) -> bool {
        let mut dirty = false;
        if self.another_modal_is_open() || self.palette_open {
            if self.completion.busy() {
                self.close_completion();
                dirty = true;
            }
            return dirty;
        }
        let focused = self.tabs.get(self.active_tab).map(|tab| tab.focused);
        if let Some(popup) = self.completion.popup.as_ref()
            && Some(popup.pane_id) != focused
        {
            self.close_completion();
            dirty = true;
        }
        if let Some(timer) = self.completion.timer.clone()
            && now >= timer.due
        {
            self.completion.timer = None;
            if Some(timer.pane_id) == focused && self.config.completion.mode != CompletionMode::Off {
                self.request_completion(timer.pane_id, timer.origin);
                dirty = true;
            }
        }
        let reply = self.completion.worker.as_ref().and_then(|worker| {
            let mut last = None;
            while let Ok(reply) = worker.replies.try_recv() {
                last = Some(reply);
            }
            last
        });
        if let Some((id, outcome)) = reply {
            dirty |= self.apply_completion_reply(id, outcome);
        }
        dirty
    }

    pub(crate) fn apply_completion_reply(&mut self, id: u64, outcome: Outcome) -> bool {
        let Some(pending) = self.completion.pending.clone() else { return false };
        if pending.id != id {
            return false;
        }
        self.completion.pending = None;
        let Some(pane) = self.panes.get(&pending.pane_id) else { return false };
        match gate(pane) {
            Gate::Ready(line) if line == pending.line => {}
            Gate::Ready(_) => {
                if self.completion.popup.is_some() {
                    self.completion.timer = Some(Timer {
                        pane_id: pending.pane_id,
                        due: Instant::now() + REFRESH_DELAY,
                        origin: Origin::Refresh,
                    });
                }
                return false;
            }
            _ => {
                self.close_completion();
                return true;
            }
        }
        if outcome.candidates.is_empty() {
            let had_popup = self.completion.popup.take().is_some();
            if pending.origin == Origin::Manual {
                self.push_toast(ToastKind::Info, tr("completion.none_title"), Some(tr("completion.none_body")), None);
            }
            return had_popup;
        }
        self.completion.popup = Some(Popup {
            pane_id: pending.pane_id,
            candidates: outcome.candidates,
            selected: 0,
            line: pending.line,
            typed: outcome.typed,
        });
        true
    }

    pub(crate) fn completion_view(&self, ppp: f32) -> Option<(Vec<monkeyshell_ui::surfaces::CompletionRow>, usize, egui::Rect)> {
        let popup = self.completion.popup.as_ref()?;
        let pane = self.panes.get(&popup.pane_id)?;
        let size = self.window.as_ref()?.inner_size();
        let (ox, oy) = self.pane_content_origin(popup.pane_id, size.width as f32, size.height as f32)?;
        let (row, col) = pane.vt.cursor_position()?;
        let (cw, ch) = pane.cell_size;
        let min = egui::pos2((ox as f32 + col as f32 * cw) / ppp, (oy as f32 + row as f32 * ch) / ppp);
        let anchor = egui::Rect::from_min_size(min, egui::vec2(cw / ppp, ch / ppp));
        let rows = popup
            .candidates
            .iter()
            .map(|candidate| monkeyshell_ui::surfaces::CompletionRow {
                label: candidate.label.clone(),
                detail: candidate.detail.clone(),
                kind: tr(candidate.kind.tag_key()).to_string(),
                positions: candidate.positions.clone(),
            })
            .collect();
        Some((rows, popup.selected, anchor))
    }

    pub(crate) fn completion_state_json(&self) -> serde_json::Value {
        let mode = self.config.completion.mode.as_str();
        match self.completion.popup.as_ref() {
            Some(popup) => serde_json::json!({
                "mode": mode,
                "open": true,
                "pane_id": popup.pane_id.raw(),
                "selected": popup.selected,
                "typed": popup.typed,
                "candidates": popup.candidates.iter().map(|c| serde_json::json!({
                    "label": c.label,
                    "kind": c.kind.tag_key(),
                    "detail": c.detail,
                    "delete": c.edit.delete,
                    "insert": c.edit.text,
                })).collect::<Vec<_>>(),
            }),
            None => serde_json::json!({ "mode": mode, "open": false }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use crate::completion::Kind;
    use crate::test_support::{TestDir, start_foreground_job, test_app, test_app_with, test_config, test_timeout, wait_until};
    use winit::event::ElementState;

    fn key(name: &str, text: Option<&str>) -> KeyInput {
        crate::key_input::synthetic_key_input(name, text, ModifiersState::empty(), ElementState::Pressed).unwrap()
    }

    fn repo_with_branches(tag: &str) -> TestDir {
        crate::completion::fixtures::temp_repo(tag)
    }

    fn prime(app: &mut App, pane_id: PaneId, cwd: &Path, line: &str) {
        let pane = app.panes.get_mut(&pane_id).unwrap();
        pane.vt.feed(format!("\x1b]7;file://{}\x07", cwd.display()).as_bytes());
        pane.vt.feed(format!("\x1b]133;A\x07$ \x1b]133;B\x07{line}").as_bytes());
    }

    fn settle(app: &mut App) -> bool {
        wait_until(test_timeout(), || {
            app.completion_tick(Instant::now() + Duration::from_secs(1));
            app.completion.pending.is_none()
        })
    }

    fn focused(app: &App) -> PaneId {
        app.tabs[0].focused
    }

    #[test]
    fn only_a_few_keys_are_captured_by_the_popup() {
        let none = ModifiersState::empty();
        assert_eq!(popup_key(&Key::Named(NamedKey::ArrowUp), none), Some(PopupKey::Up));
        assert_eq!(popup_key(&Key::Named(NamedKey::ArrowDown), none), Some(PopupKey::Down));
        assert_eq!(popup_key(&Key::Named(NamedKey::Enter), none), Some(PopupKey::Accept));
        assert_eq!(popup_key(&Key::Named(NamedKey::Tab), none), Some(PopupKey::Accept));
        assert_eq!(popup_key(&Key::Named(NamedKey::Escape), none), Some(PopupKey::Close));
        for other in [NamedKey::Backspace, NamedKey::ArrowLeft, NamedKey::ArrowRight, NamedKey::Space, NamedKey::Home, NamedKey::F1] {
            assert_eq!(popup_key(&Key::Named(other), none), None);
        }
        assert_eq!(popup_key(&Key::Character("a".into()), none), None);
        assert_eq!(popup_key(&Key::Named(NamedKey::Enter), ModifiersState::CONTROL), None);
        assert_eq!(popup_key(&Key::Named(NamedKey::Enter), ModifiersState::SHIFT), None);
        assert_eq!(popup_key(&Key::Named(NamedKey::Tab), ModifiersState::ALT), None);
        assert_eq!(popup_key(&Key::Named(NamedKey::ArrowUp), ModifiersState::CONTROL), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_without_prompt_marks_is_not_ready_and_with_marks_it_exposes_the_line() {
        let mut app = test_app("completion-gate");
        let pane_id = focused(&app);
        assert_eq!(gate(&app.panes[&pane_id]), Gate::NoPromptMarks);
        let cwd = monkeyshell_platform::dirs::short_temp_dir();
        prime(&mut app, pane_id, &cwd, "git checkout fe");
        assert_eq!(gate(&app.panes[&pane_id]), Gate::Ready("git checkout fe".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn a_foreground_job_or_an_alternate_screen_disables_the_engine() {
        let mut app = test_app("completion-gate-busy");
        let pane_id = focused(&app);
        let cwd = monkeyshell_platform::dirs::short_temp_dir();
        prime(&mut app, pane_id, &cwd, "x");
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"\x1b[?1049h");
        assert_eq!(gate(&app.panes[&pane_id]), Gate::NotAtPrompt);
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"\x1b[?1049l");
        assert!(matches!(gate(&app.panes[&pane_id]), Gate::Ready(_)));
        start_foreground_job(&mut app, 0);
        assert_eq!(gate(&app.panes[&pane_id]), Gate::NotAtPrompt);
        app.complete_env_action(pane_id);
        assert!(app.completion.pending.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_action_opens_the_popup_and_enter_sends_only_the_suffix_without_running_it() {
        let repo = repo_with_branches("completion-flow");
        let mut app = test_app("completion-flow-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout fe");
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        let popup = app.completion.popup.clone().expect("popup");
        assert_eq!(popup.candidates[0].label, "feature/login");
        assert_eq!(popup.candidates[0].kind, Kind::Branch);
        assert_eq!(popup.typed, "fe");
        let json = app.completion_state_json();
        assert_eq!(json["open"], true);
        assert_eq!(json["candidates"][0]["insert"], "ature/login");

        assert!(app.completion_handle_key(pane_id, &key("enter", None)));
        assert!(app.completion.popup.is_none());
        assert!(crate::test_support::read_until_contains(&mut app, pane_id, "ature/login"));
        std::thread::sleep(Duration::from_millis(150));
        let pane = app.panes.get_mut(&pane_id).unwrap();
        pane.drain_output();
        let text = pane.vt.recent_text(None);
        assert!(!text.contains("not found"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn arrows_move_the_selection_and_escape_closes_without_touching_the_shell() {
        let repo = repo_with_branches("completion-arrows");
        let mut app = test_app("completion-arrows-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout ");
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        let count = app.completion.popup.as_ref().unwrap().candidates.len();
        assert!(count >= 3);
        assert!(app.completion_handle_key(pane_id, &key("down", None)));
        assert!(app.completion_handle_key(pane_id, &key("down", None)));
        assert_eq!(app.completion.popup.as_ref().unwrap().selected, 2);
        assert!(app.completion_handle_key(pane_id, &key("up", None)));
        assert_eq!(app.completion.popup.as_ref().unwrap().selected, 1);
        for _ in 0..count + 3 {
            app.completion_handle_key(pane_id, &key("down", None));
        }
        assert_eq!(app.completion.popup.as_ref().unwrap().selected, count - 1);
        assert!(app.completion_handle_key(pane_id, &key("escape", None)));
        assert!(app.completion.popup.is_none());
        assert!(!app.completion_handle_key(pane_id, &key("escape", None)));
        assert!(!app.completion_handle_key(pane_id, &key("enter", None)));
    }

    #[cfg(unix)]
    #[test]
    fn with_the_popup_closed_every_key_reaches_the_shell() {
        let mut app = test_app("completion-closed-keys");
        let pane_id = focused(&app);
        for name in ["enter", "tab", "escape", "up", "down"] {
            assert!(!app.completion_handle_key(pane_id, &key(name, None)), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn other_keys_pass_through_and_schedule_a_refilter_while_the_popup_is_open() {
        let repo = repo_with_branches("completion-refilter");
        let mut app = test_app("completion-refilter-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout f");
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        let typed = key("a", Some("a"));
        assert!(!app.completion_handle_key(pane_id, &typed));
        app.completion_after_key(pane_id, &typed);
        assert!(app.completion.timer.is_some());
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"i");
        let _ = settle_timer(&mut app);
        assert!(settle(&mut app));
        let popup = app.completion.popup.as_ref().expect("still open after refilter");
        assert_eq!(popup.line, "git checkout fi");
        assert_eq!(popup.candidates[0].label, "fix-typo");
    }

    fn settle_timer(app: &mut App) -> bool {
        app.completion_tick(Instant::now() + Duration::from_secs(1))
    }

    #[cfg(unix)]
    #[test]
    fn a_line_that_changed_since_the_popup_was_computed_is_not_accepted_and_the_key_goes_to_the_shell() {
        let repo = repo_with_branches("completion-stale");
        let mut app = test_app("completion-stale-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout fe");
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"a");
        assert!(!app.completion_handle_key(pane_id, &key("tab", None)));
        assert!(app.completion.popup.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn clearing_the_token_closes_the_popup_on_refresh() {
        let repo = repo_with_branches("completion-empty");
        let mut app = test_app("completion-empty-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout fe");
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"\x08\x08  \x08\x08");
        app.request_completion(pane_id, Origin::Refresh);
        assert!(app.completion.popup.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_without_osc_133_is_reported_once_and_never_guessed() {
        let mut app = test_app("completion-nomarks");
        let pane_id = focused(&app);
        let before = app.toasts.queue.toasts().len();
        app.complete_env_action(pane_id);
        assert_eq!(app.toasts.queue.toasts().len(), before + 1);
        app.complete_env_action(pane_id);
        assert_eq!(app.toasts.queue.toasts().len(), before + 1);
        assert!(app.completion.popup.is_none());
        assert!(app.completion.pending.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn off_mode_disables_the_action_and_says_so() {
        let mut config = test_config();
        config.completion.mode = CompletionMode::Off;
        let mut app = test_app_with("completion-off", config);
        let pane_id = focused(&app);
        let cwd = monkeyshell_platform::dirs::short_temp_dir();
        prime(&mut app, pane_id, &cwd, "cat ");
        let before = app.toasts.queue.toasts().len();
        app.complete_env_action(pane_id);
        assert_eq!(app.toasts.queue.toasts().len(), before + 1);
        assert!(app.completion.pending.is_none());
        let typed = key("a", Some("a"));
        app.completion_after_key(pane_id, &typed);
        assert!(app.completion.timer.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn on_demand_mode_never_schedules_an_automatic_popup() {
        let mut app = test_app("completion-ondemand");
        let pane_id = focused(&app);
        let typed = key("a", Some("a"));
        app.completion_after_key(pane_id, &typed);
        assert!(app.completion.timer.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn auto_mode_waits_for_two_characters_and_idle_time_and_only_opens_with_candidates() {
        let repo = repo_with_branches("completion-auto");
        let mut config = test_config();
        config.completion.mode = CompletionMode::Auto;
        let mut app = test_app_with("completion-auto-app", config);
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout f");
        let typed = key("f", Some("f"));
        app.completion_after_key(pane_id, &typed);
        let timer = app.completion.timer.clone().expect("auto timer");
        assert_eq!(timer.origin, Origin::Auto);
        assert!(timer.due >= Instant::now() + AUTO_IDLE - Duration::from_millis(50));
        assert!(!app.completion_tick(Instant::now()));
        assert!(app.completion.pending.is_none());
        app.completion_tick(Instant::now() + Duration::from_secs(1));
        assert!(app.completion.pending.is_none(), "one character is not enough");

        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"e");
        app.completion_after_key(pane_id, &key("e", Some("e")));
        app.completion_tick(Instant::now() + Duration::from_secs(1));
        assert!(app.completion.pending.is_some());
        assert!(settle(&mut app));
        assert_eq!(app.completion.popup.as_ref().unwrap().candidates[0].label, "feature/login");

        app.close_completion();
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"zzzq");
        app.completion_after_key(pane_id, &key("q", Some("q")));
        app.completion_tick(Instant::now() + Duration::from_secs(1));
        assert!(settle(&mut app));
        assert!(app.completion.popup.is_none());
        assert_eq!(app.toasts.queue.toasts().len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn opening_a_modal_or_losing_focus_of_the_pane_closes_the_popup() {
        let repo = repo_with_branches("completion-modal");
        let mut app = test_app("completion-modal-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, repo.path(), "git checkout fe");
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        assert!(app.completion_popup_open());
        app.palette_open = true;
        assert!(app.completion_tick(Instant::now()));
        assert!(!app.completion_popup_open());
        app.palette_open = false;
    }

    #[cfg(unix)]
    #[test]
    fn manual_requests_with_no_match_say_so() {
        let dir = TestDir::new("completion-nomatch");
        let mut app = test_app("completion-nomatch-app");
        let pane_id = focused(&app);
        prime(&mut app, pane_id, dir.path(), "cat zzzzqq");
        let before = app.toasts.queue.toasts().len();
        app.complete_env_action(pane_id);
        assert!(settle(&mut app));
        assert_eq!(app.toasts.queue.toasts().len(), before + 1);
        assert!(app.completion.popup.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_reply_for_an_older_request_is_ignored() {
        let mut app = test_app("completion-stale-reply");
        let pane_id = focused(&app);
        let cwd = monkeyshell_platform::dirs::short_temp_dir();
        prime(&mut app, pane_id, &cwd, "cat ");
        app.request_completion(pane_id, Origin::Manual);
        let id = app.completion.pending.as_ref().unwrap().id;
        assert!(!app.apply_completion_reply(id + 99, Outcome::default()));
        assert!(app.completion.pending.is_some());
    }
}
