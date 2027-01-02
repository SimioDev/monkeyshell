use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use monkeyshell_config::ExitAction;
use monkeyshell_pty::SpawnSpec;
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args};

use crate::app::App;
use crate::session::PaneLaunch;
use crate::update_cmd::{SystemBackend, is_system_install};
use crate::update_notice::{self, CheckState, RELEASES_PAGE};

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
const RECHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
pub(crate) const TAG_INSTALL: &str = "update:install";
pub(crate) const TAG_SKIP: &str = "update:skip";

pub(crate) struct UpdateWatch {
    rx: Option<Receiver<(CheckState, bool, bool)>>,
    next_at: Instant,
    announced: Option<String>,
}

impl UpdateWatch {
    pub(crate) fn new(now: Instant) -> UpdateWatch {
        UpdateWatch { rx: None, next_at: now + FIRST_CHECK_DELAY, announced: None }
    }
}

pub(crate) fn can_update_in_place(exe: &std::path::Path) -> bool {
    cfg!(target_os = "linux") && !is_system_install(exe)
}

impl App {
    pub(crate) fn tick_update_check(&mut self, now: Instant) {
        self.poll_update_result();
        if self.update_watch.rx.is_some() || now < self.update_watch.next_at || !self.session_owner || !self.config.updates.check {
            return;
        }
        self.start_update_check(false, now);
    }

    pub(crate) fn check_for_updates_now(&mut self) {
        if self.update_watch.rx.is_some() {
            return;
        }
        self.push_toast(ToastKind::Info, tr("update.checking"), None, None);
        self.start_update_check(true, Instant::now());
    }

    fn start_update_check(&mut self, manual: bool, now: Instant) {
        let Some(path) = update_notice::state_path() else {
            if manual {
                self.push_toast(ToastKind::Warning, tr("update.failed"), None, None);
            }
            return;
        };
        self.update_watch.next_at = now + RECHECK_EVERY;
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("update-check".into()).spawn(move || {
            let (state, fresh) = update_notice::check(&SystemBackend, &path, update_notice::unix_now(), manual);
            let _ = tx.send((state, fresh, manual));
            crate::wake::wake();
        });
        if spawned.is_ok() {
            self.update_watch.rx = Some(rx);
        }
    }

    fn poll_update_result(&mut self) {
        let Some(rx) = self.update_watch.rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok((state, fresh, manual)) => {
                self.update_watch.rx = None;
                self.announce_update(&state, fresh, manual);
            }
            Err(TryRecvError::Disconnected) => self.update_watch.rx = None,
            Err(TryRecvError::Empty) => {}
        }
    }

    pub(crate) fn pending_update(&self) -> Option<String> {
        if !self.session_owner || !self.config.updates.check {
            return None;
        }
        let path = update_notice::state_path()?;
        let state = update_notice::load(&path);
        state.pending(env!("CARGO_PKG_VERSION")).map(str::to_string)
    }

    pub(crate) fn announce_update(&mut self, state: &CheckState, fresh: bool, manual: bool) {
        let current = env!("CARGO_PKG_VERSION");
        let offered = if manual { state.newer(current) } else { state.pending(current) };
        match offered {
            Some(tag) => {
                if manual || self.update_watch.announced.as_deref() != Some(tag) {
                    let title = tr_args("update.available_title", &[("version", tag.trim_start_matches('v'))]);
                    let body = tr_args("update.available_body", &[("current", current)]);
                    let actions = [(tr("update.action_update"), TAG_INSTALL), (tr("update.action_skip"), TAG_SKIP)];
                    self.push_toast_actions(ToastKind::Warning, &title, Some(&body), &actions);
                    self.update_watch.announced = Some(tag.to_string());
                }
            }
            None if manual => {
                let (kind, title) = if fresh {
                    (ToastKind::Success, tr_args("update.up_to_date", &[("version", current)]))
                } else {
                    (ToastKind::Warning, tr("update.failed").to_string())
                };
                self.push_toast(kind, &title, None, None);
            }
            None => {}
        }
    }

    pub(crate) fn handle_update_toast_action(&mut self, tag: &str) -> bool {
        match tag {
            TAG_INSTALL => {
                self.install_update();
                true
            }
            TAG_SKIP => {
                if let Some(path) = update_notice::state_path() {
                    update_notice::remember_dismissal(&path);
                }
                true
            }
            _ => false,
        }
    }

    pub(crate) fn install_update(&mut self) {
        let exe = std::env::current_exe().ok().filter(|exe| can_update_in_place(exe));
        let Some(exe) = exe else {
            let _ = monkeyshell_platform::open::open_url(RELEASES_PAGE);
            return;
        };
        let spec = SpawnSpec::new(exe.to_string_lossy().into_owned(), vec!["update".into(), "-y".into()]);
        let launch = PaneLaunch { cwd: None, spec: Some(spec), exit_action: Some(ExitAction::Hold) };
        if self.new_tab_with(&launch, Some(tr("update.tab_title"))).is_err() {
            let _ = monkeyshell_platform::open::open_url(RELEASES_PAGE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_install_is_never_updated_in_place() {
        assert!(!can_update_in_place(std::path::Path::new("/usr/bin/monkeyshell")));
        assert!(!can_update_in_place(std::path::Path::new("/opt/monkeyshell/monkeyshell")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_user_install_on_linux_is_updated_in_place() {
        assert!(can_update_in_place(std::path::Path::new("/home/someone/.local/bin/monkeyshell")));
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn other_systems_open_the_release_page_instead() {
        assert!(!can_update_in_place(std::path::Path::new("/Users/someone/bin/monkeyshell")));
    }

    #[test]
    fn the_first_check_waits_and_nothing_is_announced_yet() {
        let now = Instant::now();
        let watch = UpdateWatch::new(now);
        assert!(watch.next_at > now && watch.rx.is_none() && watch.announced.is_none());
    }

    fn state_with(tag: &str) -> CheckState {
        CheckState { latest_tag: Some(tag.into()), ..CheckState::default() }
    }

    #[test]
    fn a_newer_version_is_announced_once_with_update_and_skip() {
        let mut app = crate::test_support::test_app("update_announce_once");
        app.announce_update(&state_with("v99.0.0"), true, false);
        let toasts = app.toasts.queue.toasts();
        assert_eq!(toasts.len(), 1);
        assert!(toasts[0].title.contains("99.0.0"));
        let tags: Vec<&str> = toasts[0].actions.iter().map(|(_, tag)| tag.as_str()).collect();
        assert_eq!(tags, [TAG_INSTALL, TAG_SKIP]);
        app.announce_update(&state_with("v99.0.0"), true, false);
        assert_eq!(app.toasts.queue.toasts().len(), 1);
    }

    #[test]
    fn the_same_or_an_older_version_stays_silent() {
        let mut app = crate::test_support::test_app("update_announce_silent");
        app.announce_update(&state_with(concat!("v", env!("CARGO_PKG_VERSION"))), true, false);
        app.announce_update(&state_with("v0.0.1"), true, false);
        app.announce_update(&CheckState::default(), true, false);
        assert!(app.toasts.queue.toasts().is_empty());
    }

    #[test]
    fn a_skipped_version_is_silent_in_the_background_but_shown_on_a_manual_check() {
        let mut app = crate::test_support::test_app("update_announce_skipped");
        let mut state = state_with("v99.0.0");
        state.dismiss_latest();
        app.announce_update(&state, true, false);
        assert!(app.toasts.queue.toasts().is_empty());
        app.announce_update(&state, true, true);
        assert_eq!(app.toasts.queue.toasts().len(), 1);
    }

    #[test]
    fn a_manual_check_says_when_it_is_up_to_date_or_could_not_check() {
        let mut app = crate::test_support::test_app("update_announce_manual");
        app.announce_update(&CheckState::default(), true, true);
        assert!(app.toasts.queue.toasts()[0].title.contains(env!("CARGO_PKG_VERSION")));
        assert!(app.toasts.queue.toasts()[0].actions.is_empty());
        app.announce_update(&CheckState::default(), false, true);
        assert_eq!(app.toasts.queue.toasts().len(), 2);
    }

    #[test]
    fn an_unrelated_toast_action_is_not_handled_here() {
        let mut app = crate::test_support::test_app("update_unrelated_tag");
        assert!(!app.handle_update_toast_action("jump:1"));
        assert!(!app.handle_update_toast_action("update:other"));
    }
}
