use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use monkeyshell_config::Config;

use crate::app::App;
use crate::layout::PaneId;

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const POLL_INTERVAL: Duration = Duration::from_millis(5);

pub(crate) fn test_config() -> Config {
    let mut config = Config::default();
    config.terminal.shell = "/bin/sh".to_string();
    config.terminal.command = String::new();
    config.features.control_socket = false;
    config.assistant.provider = "claude".to_string();
    config
}

pub(crate) fn test_timeout() -> Duration {
    let secs = std::env::var("MONKEYSHELL_TEST_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_TIMEOUT_SECS);
    Duration::from_secs(secs)
}

pub(crate) fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

pub(crate) struct TestDir {
    path: PathBuf,
}

impl TestDir {
    pub(crate) fn new(tag: &str) -> TestDir {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = monkeyshell_platform::dirs::short_temp_dir().join(format!(
            "monkeyshell-test-{tag}-{}-{nanos}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        TestDir { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn config_path(&self) -> PathBuf {
        self.path.join("monkeyshell.toml")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub(crate) struct TestApp {
    app: App,
    dir: TestDir,
}

impl TestApp {
    pub(crate) fn dir(&self) -> &TestDir {
        &self.dir
    }
}

impl Deref for TestApp {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl DerefMut for TestApp {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

pub(crate) fn test_app(tag: &str) -> TestApp {
    test_app_with(tag, test_config())
}

pub(crate) fn test_app_with(tag: &str, config: Config) -> TestApp {
    let dir = TestDir::new(tag);
    let app = App::new(config, dir.config_path());
    TestApp { app, dir }
}

pub(crate) fn read_until_contains(app: &mut App, pane_id: PaneId, needle: &str) -> bool {
    wait_until(test_timeout(), || {
        let pane = app.panes.get_mut(&pane_id).unwrap();
        pane.drain_output();
        pane.vt.recent_text(None).replace('\n', "").contains(needle)
    })
}

pub(crate) fn sentinel(app: &mut App, pane_id: PaneId) -> bool {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let marker = format!("sentinel-{}", COUNTER.fetch_add(1, Ordering::Relaxed));
    app.panes
        .get_mut(&pane_id)
        .unwrap()
        .queue_write(format!("echo {marker}-$((1+1))\n").as_bytes());
    read_until_contains(app, pane_id, &format!("{marker}-2"))
}

pub(crate) fn start_foreground_job(app: &mut App, tab_index: usize) {
    let pane_id = app.tabs[tab_index].focused;
    app.panes.get_mut(&pane_id).unwrap().queue_write(b"sleep 30\n");
    let started = wait_until(test_timeout(), || {
        let pane = app.panes.get_mut(&pane_id).unwrap();
        pane.drain_output();
        pane.flush_pending_write();
        let Some(group) = pane.pty.foreground_pgid() else {
            return false;
        };
        group != pane.pty.pid() as i32
            && monkeyshell_platform::process::command_name_of(group).is_some_and(|name| name == "sleep")
    });
    assert!(started, "the foreground sleep never started");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_until_returns_true_as_soon_as_the_condition_holds() {
        let mut calls = 0;
        assert!(wait_until(Duration::from_secs(5), || {
            calls += 1;
            calls == 3
        }));
        assert_eq!(calls, 3);
    }

    #[test]
    fn wait_until_returns_false_after_the_timeout() {
        let started = Instant::now();
        assert!(!wait_until(Duration::from_millis(40), || false));
        assert!(started.elapsed() >= Duration::from_millis(40));
    }

    #[test]
    fn wait_until_checks_the_condition_once_even_with_a_zero_timeout() {
        assert!(wait_until(Duration::ZERO, || true));
    }

    #[test]
    fn test_dirs_are_unique_and_removed_on_drop() {
        let first = TestDir::new("support");
        let second = TestDir::new("support");
        assert_ne!(first.path(), second.path());
        let path = first.path().to_path_buf();
        assert!(path.is_dir());
        drop(first);
        assert!(!path.exists());
    }

    #[test]
    fn test_config_uses_a_plain_shell_and_no_control_socket() {
        let config = test_config();
        assert_eq!(config.terminal.shell, "/bin/sh");
        assert!(config.terminal.command.is_empty());
        assert!(!config.features.control_socket);
    }

    #[test]
    fn a_test_app_keeps_its_config_inside_its_own_directory() {
        let app = test_app("support-app");
        assert!(app.dir().path().is_dir());
        assert_eq!(app.config_path, app.dir().config_path());
    }
}
