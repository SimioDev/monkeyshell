use std::sync::OnceLock;

use winit::event_loop::EventLoopProxy;

#[derive(Debug, Clone, Copy)]
pub(crate) enum AppEvent {
    Wake,
}

static PROXY: OnceLock<EventLoopProxy<AppEvent>> = OnceLock::new();

pub(crate) fn install(proxy: EventLoopProxy<AppEvent>) {
    let _ = PROXY.set(proxy);
}

pub(crate) fn wake() {
    if let Some(proxy) = PROXY.get() {
        let _ = proxy.send_event(AppEvent::Wake);
    }
}

pub(crate) const BUSY_WAIT_MS: u64 = crate::WAIT_MS;
pub(crate) const IDLE_WAIT_MS: u64 = 40;
pub(crate) const IDLE_GRACE_MS: u64 = 300;

pub(crate) fn poll_interval(relaxed_allowed: bool, quiet_for: std::time::Duration) -> std::time::Duration {
    if relaxed_allowed && quiet_for >= std::time::Duration::from_millis(IDLE_GRACE_MS) {
        std::time::Duration::from_millis(IDLE_WAIT_MS)
    } else {
        std::time::Duration::from_millis(BUSY_WAIT_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_loop_polls_fast_unless_it_has_been_quiet_and_relaxing_is_allowed() {
        let busy = Duration::from_millis(BUSY_WAIT_MS);
        let idle = Duration::from_millis(IDLE_WAIT_MS);
        assert_eq!(poll_interval(true, Duration::from_secs(5)), idle);
        assert_eq!(poll_interval(true, Duration::from_millis(IDLE_GRACE_MS)), idle);
        assert_eq!(poll_interval(true, Duration::from_millis(IDLE_GRACE_MS - 1)), busy);
        assert_eq!(poll_interval(true, Duration::ZERO), busy);
        assert_eq!(poll_interval(false, Duration::from_secs(60)), busy);
    }

    #[test]
    fn waking_without_an_installed_proxy_does_nothing() {
        wake();
    }

    #[cfg(unix)]
    #[test]
    fn relaxed_waiting_needs_the_watcher_and_no_pending_work() {
        let mut app = crate::test_support::test_app("relaxed_wait");
        assert!(!app.relaxed_wait_allowed());
        app.start_pty_watch();
        assert!(app.pty_watch.is_some());
        assert!(app.relaxed_wait_allowed());
        app.palette_open = true;
        assert!(!app.relaxed_wait_allowed());
        app.palette_open = false;
        assert!(app.relaxed_wait_allowed());
        app.touch_pressed = true;
        assert!(!app.relaxed_wait_allowed());
        app.touch_pressed = false;
        let (reply, _rx) = std::sync::mpsc::channel();
        app.ui_waiters.push(crate::ui_control::UiWaiter::for_test(reply));
        assert!(!app.relaxed_wait_allowed());
    }

    #[cfg(unix)]
    #[test]
    fn the_watcher_follows_the_set_of_panes() {
        let mut app = crate::test_support::test_app("watch_follows_panes");
        app.start_pty_watch();
        let expected: Vec<monkeyshell_pty::WatchFd> = {
            let mut fds: Vec<_> = app.panes.values().map(|pane| pane.pty.raw_fd()).collect();
            fds.sort_unstable();
            fds
        };
        assert!(!expected.is_empty());
        assert_eq!(app.watched_fds, expected);
    }
}
