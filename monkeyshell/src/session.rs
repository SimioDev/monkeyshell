use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use monkeyshell_config::{AgentsSettings, Config, TerminalSettings};
use monkeyshell_pty::{Pty, SpawnSpec, expand_working_directory, resolve_shell, shell_spec};
use monkeyshell_renderer::Renderer;
use monkeyshell_vt::{AgentStatus, Vt};

use crate::agent_detect::{AgentStatusSource, AgentTracker, DetectedAgent, effective_agent_status, heuristic_profile_for};
use crate::layout::{PaneId, SplitNode};
use crate::terminal_behavior::{
    ExitDecision, RestartTracker, TERMINAL_STATE_RESET, hold_message, restart_loop_message, restart_message,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneExit {
    Close,
    Held,
    Restarted,
}

pub struct Pane {
    pub vt: Vt,
    pub pty: Pty,
    pub rows: u16,
    pub cols: u16,
    pub font_size: f32,
    pub cell_size: (f32, f32),
    pub font_zoom_accumulator: f64,
    pub scroll_accumulator: f64,
    pub autoscroll_accumulator: f64,
    pub mouse_button_down: bool,
    pub broadcast_group_member: bool,
    pub custom_title: Option<String>,
    pub sync_update_was_held: bool,
    pub reporting_mouse_button: Option<u16>,
    pub last_reported_mouse_cell: Option<(u16, u16)>,
    pub last_click: Option<(Instant, f64, f64, u8)>,
    pub bell_flash_started: Option<Instant>,
    pub last_notified_agent_status: AgentStatus,
    pub agent_status_since: Instant,
    pub agent_tracker: AgentTracker,
    pub external_input_flash_started: Option<Instant>,
    pub pending_write: Vec<u8>,
    pub spawned_at: Instant,
    pub restart_tracker: RestartTracker,
    pub exit_code: Option<i32>,
}

const PENDING_WRITE_CAP: usize = 64 * 1024 * 1024;

impl Pane {
    pub fn spawn(rows: u16, cols: u16, config: &Config) -> io::Result<Pane> {
        let cwd = configured_working_directory(&config.terminal);
        Pane::spawn_in(rows, cols, config, cwd.as_deref())
    }

    pub fn spawn_in(rows: u16, cols: u16, config: &Config, cwd: Option<&Path>) -> io::Result<Pane> {
        let env_shell = std::env::var("SHELL").ok();
        Pane::spawn_in_with_env_shell(rows, cols, config, cwd, env_shell.as_deref())
    }

    fn spawn_in_with_env_shell(
        rows: u16,
        cols: u16,
        config: &Config,
        cwd: Option<&Path>,
        env_shell: Option<&str>,
    ) -> io::Result<Pane> {
        let (pty, notice) = spawn_pty(rows, cols, &config.terminal, cwd, env_shell)?;
        let mut vt = Vt::new(rows, cols, config.colors.foreground, config.colors.background);
        vt.set_scrollback_lines(config.terminal.scrollback_lines as usize);
        vt.set_word_chars(&config.terminal.word_chars);
        crate::appearance::apply_to_vt(&mut vt, &config.appearance);
        if let Some(notice) = notice {
            vt.feed(notice.as_bytes());
        }
        let cell_size = Renderer::measure_cell_size(&config.font_family, config.font_size);
        Ok(Pane {
            vt,
            pty,
            rows,
            cols,
            font_size: config.font_size,
            cell_size,
            font_zoom_accumulator: 0.0,
            scroll_accumulator: 0.0,
            autoscroll_accumulator: 0.0,
            mouse_button_down: false,
            broadcast_group_member: false,
            custom_title: None,
            sync_update_was_held: false,
            reporting_mouse_button: None,
            last_reported_mouse_cell: None,
            last_click: None,
            bell_flash_started: None,
            last_notified_agent_status: AgentStatus::default(),
            agent_status_since: Instant::now(),
            agent_tracker: AgentTracker::default(),
            external_input_flash_started: None,
            pending_write: Vec::new(),
            spawned_at: Instant::now(),
            restart_tracker: RestartTracker::default(),
            exit_code: None,
        })
    }

    /// Queues `bytes` for the pty, writing as much as the kernel currently
    /// accepts without blocking. A paste (or any other large write) that
    /// outruns the pty's buffer — the child isn't reading fast enough —
    /// keeps the remainder queued instead of silently dropping it;
    /// `flush_pending_write` (called every tick from `pump_pty`) drains it
    /// as the child catches up. Bounded so a child that never drains at all
    /// can't grow this without limit.
    pub fn refresh_agent(&mut self, settings: &AgentsSettings, now: Instant) {
        if !self.agent_tracker.poll_due(now) {
            return;
        }
        self.agent_tracker.mark_polled(now);
        let job = if self.pty.has_foreground_job() { self.pty.foreground_pgid() } else { None };
        if self.agent_tracker.poll(job, settings, Path::new("/proc")) {
            self.vt.drop_transient_agent_status();
        }
        self.vt.set_heuristic_profile(heuristic_profile_for(settings, self.agent_tracker.agent()));
    }

    pub fn agent(&self) -> Option<&DetectedAgent> {
        self.agent_tracker.agent()
    }

    pub fn agent_status(&self) -> AgentStatus {
        effective_agent_status(&self.vt).0
    }

    pub fn agent_status_source(&self) -> Option<AgentStatusSource> {
        effective_agent_status(&self.vt).1
    }

    pub fn is_held(&self) -> bool {
        self.exit_code.is_some()
    }

    pub fn drain_output(&mut self) {
        let mut buf = [0u8; 8192];
        for _ in 0..256 {
            match self.pty.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => self.vt.feed(&buf[..n]),
            }
        }
    }

    pub fn handle_exit(&mut self, code: i32, config: &Config) -> PaneExit {
        self.drain_output();
        let decision = self.restart_tracker.decide(config.terminal.exit_action, self.spawned_at.elapsed());
        match decision {
            ExitDecision::Close => PaneExit::Close,
            ExitDecision::Hold => {
                self.hold(code, &hold_message(code));
                PaneExit::Held
            }
            ExitDecision::HoldAfterRestartLoop => {
                self.hold(code, &restart_loop_message(code));
                PaneExit::Held
            }
            ExitDecision::Restart => {
                let cwd = self.vt.cwd().map(PathBuf::from).or_else(|| configured_working_directory(&config.terminal));
                match spawn_pty(self.rows, self.cols, &config.terminal, cwd.as_deref(), std::env::var("SHELL").ok().as_deref()) {
                    Ok((pty, notice)) => {
                        self.vt.feed(TERMINAL_STATE_RESET.as_bytes());
                        self.vt.feed(restart_message(code).as_bytes());
                        if let Some(notice) = notice {
                            self.vt.feed(notice.as_bytes());
                        }
                        self.pty = pty;
                        self.spawned_at = Instant::now();
                        self.pending_write.clear();
                        PaneExit::Restarted
                    }
                    Err(_) => {
                        self.hold(code, &hold_message(code));
                        PaneExit::Held
                    }
                }
            }
        }
    }

    fn hold(&mut self, code: i32, message: &str) {
        self.vt.feed(TERMINAL_STATE_RESET.as_bytes());
        self.vt.feed(message.as_bytes());
        self.exit_code = Some(code);
        self.pending_write.clear();
    }

    pub fn queue_write(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.vt.note_user_input();
        if self.pending_write.is_empty() {
            match self.pty.write(bytes) {
                Ok(n) if n < bytes.len() => self.queue_remainder(&bytes[n..]),
                Ok(_) => {}
                Err(_) => {}
            }
        } else {
            self.queue_remainder(bytes);
        }
    }

    fn queue_remainder(&mut self, bytes: &[u8]) {
        let room = PENDING_WRITE_CAP.saturating_sub(self.pending_write.len());
        let take = bytes.len().min(room);
        self.pending_write.extend_from_slice(&bytes[..take]);
    }

    pub fn flush_pending_write(&mut self) {
        if self.pending_write.is_empty() {
            return;
        }
        match self.pty.write(&self.pending_write) {
            Ok(n) => {
                self.pending_write.drain(..n);
            }
            Err(_) => {
                self.pending_write.clear();
            }
        }
    }
}

pub fn configured_working_directory(terminal: &TerminalSettings) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    expand_working_directory(&terminal.working_directory, home.as_deref())
}

pub fn launch_spec(terminal: &TerminalSettings, env_shell: Option<&str>, cwd: Option<&Path>) -> SpawnSpec {
    let shell = resolve_shell(&terminal.shell, env_shell);
    shell_spec(&shell, terminal.login_shell, &terminal.command).with_cwd(cwd.map(Path::to_path_buf))
}

fn spawn_pty(
    rows: u16,
    cols: u16,
    terminal: &TerminalSettings,
    cwd: Option<&Path>,
    env_shell: Option<&str>,
) -> io::Result<(Pty, Option<String>)> {
    let spec = launch_spec(terminal, env_shell, cwd);
    match Pty::spawn_spec(rows, cols, &spec) {
        Ok(pty) => Ok((pty, None)),
        Err(err) => {
            let fallback_shell = resolve_shell("", env_shell);
            let fallback = shell_spec(&fallback_shell, false, "").with_cwd(cwd.map(Path::to_path_buf));
            let pty = Pty::spawn_spec(rows, cols, &fallback)?;
            let notice = format!(
                "\x1b[31m{}\x1b[0m\r\n{}\r\n",
                monkeyshell_ui::tr_args("session.shell_failed", &[("error", &err.to_string())]),
                monkeyshell_ui::tr_args("session.shell_fallback", &[("shell", &fallback_shell)])
            );
            Ok((pty, Some(notice)))
        }
    }
}

pub struct Tab {
    pub name: String,
    pub custom_name: bool,
    pub root: SplitNode,
    pub panes: Vec<PaneId>,
    pub focused: PaneId,
    pub zoomed: Option<PaneId>,
}

impl Tab {
    pub fn single_pane(name: impl Into<String>, pane_id: PaneId) -> Tab {
        Tab {
            name: name.into(),
            custom_name: false,
            root: SplitNode::Leaf(pane_id),
            panes: vec![pane_id],
            focused: pane_id,
            zoomed: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_pane_until(pane: &mut Pane, needle: &str) -> bool {
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            pane.drain_output();
            pane.vt.recent_text(None).contains(needle)
        })
    }

    #[test]
    fn spawn_creates_a_pane_with_a_live_pty_and_matching_grid_size() {
        let config = crate::test_support::test_config();
        let mut pane = Pane::spawn(24, 80, &config).expect("spawning a real shell should succeed");
        assert_eq!(pane.rows, 24);
        assert_eq!(pane.cols, 80);
        assert!(!pane.mouse_button_down);
        assert_eq!(pane.last_click, None);
        assert_eq!(pane.bell_flash_started, None);
        assert_eq!(pane.last_notified_agent_status, AgentStatus::Idle);
        assert_eq!(pane.external_input_flash_started, None);

        pane.pty.write(b"echo monkeyshell_session_test\n").expect("pty should accept input");
        let mut buf = [0u8; 4096];
        let _ = pane.pty.read(&mut buf);
    }

    #[test]
    fn queue_write_writes_immediately_when_the_pty_is_not_backed_up() {
        let config = crate::test_support::test_config();
        let mut pane = Pane::spawn(24, 80, &config).expect("spawning a real shell should succeed");

        pane.queue_write(b"echo monkeyshell_queue_write_test\n");

        assert!(pane.pending_write.is_empty(), "a small write should never need queuing");
    }

    #[test]
    fn queue_write_keeps_the_remainder_queued_under_real_backpressure_and_drains_once_read() {
        let config = crate::test_support::test_config();
        let mut pane = Pane::spawn(24, 80, &config).expect("spawning a real shell should succeed");

        let chunk = vec![b'a'; 1024 * 1024];
        let fill_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while pane.pending_write.is_empty() && std::time::Instant::now() < fill_deadline {
            pane.queue_write(&chunk);
        }
        assert!(
            !pane.pending_write.is_empty(),
            "expected the real pty's buffer to back up and queue a remainder within the deadline"
        );

        let mut buf = [0u8; 65536];
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            let _ = pane.pty.read(&mut buf);
            pane.flush_pending_write();
            pane.pending_write.is_empty()
        });
        assert!(
            pane.pending_write.is_empty(),
            "expected the queued remainder to fully drain once the real pty keeps getting read, \
             instead of staying stuck forever"
        );
    }

    fn pane_whose_shell_dies_in_the_alternate_screen(exit_action: monkeyshell_config::ExitAction) -> (Pane, Config) {
        let mut config = crate::test_support::test_config();
        config.terminal.shell = "/bin/sh".to_string();
        config.terminal.command = "printf '\\033[?1049h\\033[?1000h\\033[?1006h\\033[?25l'; exit 3".to_string();
        config.terminal.exit_action = exit_action;
        let mut pane = Pane::spawn_in(24, 80, &config, None).expect("spawning /bin/sh should succeed");
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            pane.drain_output();
            pane.vt.alt_screen_active() && pane.vt.mouse_reporting_active() && pane.pty.try_wait().is_some()
        });
        assert!(pane.vt.alt_screen_active() && pane.vt.mouse_reporting_active());
        (pane, config)
    }

    #[test]
    fn holding_a_pane_whose_shell_died_in_the_alternate_screen_resets_the_terminal_state() {
        let (mut pane, config) = pane_whose_shell_dies_in_the_alternate_screen(monkeyshell_config::ExitAction::Hold);
        assert_eq!(pane.handle_exit(3, &config), PaneExit::Held);
        assert!(!pane.vt.alt_screen_active());
        assert!(!pane.vt.mouse_reporting_active());
        assert!(pane.vt.cursor_visible());
        assert!(pane.vt.recent_text(Some(30)).contains("Process exited with code 3"));
    }

    #[test]
    fn restarting_a_pane_whose_shell_died_in_the_alternate_screen_resets_the_terminal_state() {
        let (mut pane, config) = pane_whose_shell_dies_in_the_alternate_screen(monkeyshell_config::ExitAction::Restart);
        let outcome = pane.handle_exit(3, &config);
        assert_eq!(outcome, PaneExit::Restarted);
        assert!(!pane.vt.alt_screen_active());
        assert!(!pane.vt.mouse_reporting_active());
        assert!(pane.vt.recent_text(Some(30)).contains("restarting"));
    }

    #[test]
    fn spawn_in_starts_the_pane_in_the_requested_directory() {
        let config = crate::test_support::test_config();
        let dir = std::env::temp_dir();
        let canonical = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        let marker = format!("monkeyshell-pane-cwd-{}", canonical.display());
        let mut pane = Pane::spawn_in(24, 80, &config, Some(dir.as_path()))
            .expect("spawning a real shell should succeed");

        pane.pty.write(b"echo monkeyshell-pane-cwd-$(pwd)\n").expect("pty should accept input");
        assert!(read_pane_until(&mut pane, &marker), "expected pane cwd to be {canonical:?}");
    }

    #[test]
    fn single_pane_builds_a_tab_whose_root_is_a_leaf_focused_on_that_pane() {
        let pane_id = PaneId::new(7);
        let tab = Tab::single_pane("1", pane_id);
        assert_eq!(tab.name, "1");
        assert_eq!(tab.root, SplitNode::Leaf(pane_id));
        assert_eq!(tab.panes, vec![pane_id]);
        assert_eq!(tab.focused, pane_id);
        assert_eq!(tab.zoomed, None);
    }

    #[test]
    fn launch_spec_applies_shell_login_command_and_cwd() {
        let mut terminal = TerminalSettings::default();
        let plain = launch_spec(&terminal, Some("/bin/bash"), None);
        assert_eq!(plain.program, std::ffi::OsString::from("/bin/bash"));
        terminal.shell = "/bin/zsh".into();
        terminal.login_shell = true;
        terminal.command = "htop".into();
        let spec = launch_spec(&terminal, Some("/bin/bash"), Some(Path::new("/tmp")));
        assert_eq!(spec.program, std::ffi::OsString::from("/bin/zsh"));
        assert_eq!(spec.argv[0], std::ffi::OsString::from("-zsh"));
        assert_eq!(spec.argv[1..], [std::ffi::OsString::from("-c"), std::ffi::OsString::from("htop")]);
        assert_eq!(spec.cwd, Some(PathBuf::from("/tmp")));
    }

    #[test]
    fn a_missing_configured_shell_falls_back_and_shows_a_message_in_the_pane() {
        let mut config = crate::test_support::test_config();
        config.terminal.shell = "/definitely/not/a/shell".into();
        let mut pane = Pane::spawn_in_with_env_shell(24, 80, &config, None, Some("/bin/sh"))
            .expect("the fallback shell must start");
        let text: String = (0..80).map(|c| pane.vt.cell(0, c).c).collect();
        assert!(text.contains("could not start"), "{text}");
        pane.pty.write(b"echo fallback-pane-$((1+1))\n").unwrap();
        assert!(read_pane_until(&mut pane, "fallback-pane-2"));
    }

    #[test]
    fn a_configured_shell_that_exists_but_cannot_be_executed_falls_back_with_a_message() {
        use std::os::unix::fs::PermissionsExt;
        let script = std::env::temp_dir().join(format!("monkeyshell-session-broken-shebang-{}", std::process::id()));
        std::fs::write(&script, "#!/nonexistent/interpreter\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut config = crate::test_support::test_config();
        config.terminal.shell = script.to_string_lossy().into_owned();
        let pane = Pane::spawn(24, 80, &config);
        let _ = std::fs::remove_file(&script);
        let pane = pane.expect("the fallback shell must start");
        let text: String = (0..3).flat_map(|r| (0..80).map(move |c| (r, c))).map(|(r, c)| pane.vt.cell(r, c).c).collect();
        assert!(text.contains("could not start"), "{text}");
    }

    #[test]
    fn a_configured_command_runs_in_the_pane_and_the_shell_exits() {
        let mut config = crate::test_support::test_config();
        config.terminal.shell = "/bin/sh".into();
        config.terminal.command = "echo pane-cmd-$((5+5)); exit 7".into();
        let mut pane = Pane::spawn(24, 80, &config).unwrap();
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        let mut status = None;
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            if let Ok(n) = pane.pty.read(&mut buf) {
                out.extend_from_slice(&buf[..n]);
            }
            if status.is_none() {
                status = pane.pty.try_wait();
            }
            status.is_some() && String::from_utf8_lossy(&out).contains("pane-cmd-10")
        });
        assert!(String::from_utf8_lossy(&out).contains("pane-cmd-10"));
        assert_eq!(status.and_then(|s| s.code()), Some(7));
    }

    fn exited_pane(config: &Config) -> Pane {
        Pane::spawn(24, 80, config).expect("spawn")
    }

    fn row_text(pane: &Pane, row: u16) -> String {
        (0..80).map(|c| pane.vt.cell(row, c).c).collect()
    }

    fn screen_text(pane: &Pane) -> String {
        (0..24).map(|r| row_text(pane, r)).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn close_action_tells_the_caller_to_close_the_pane() {
        let config = crate::test_support::test_config();
        let mut pane = exited_pane(&config);
        assert_eq!(pane.handle_exit(0, &config), PaneExit::Close);
        assert!(!pane.is_held());
    }

    #[test]
    fn hold_keeps_the_pane_and_shows_the_exit_code_message() {
        let mut config = crate::test_support::test_config();
        config.terminal.exit_action = monkeyshell_config::ExitAction::Hold;
        let mut pane = exited_pane(&config);
        assert_eq!(pane.handle_exit(42, &config), PaneExit::Held);
        assert!(pane.is_held());
        assert_eq!(pane.exit_code, Some(42));
        assert!(screen_text(&pane).contains("Process exited with code 42, press Enter to close"));
    }

    #[test]
    fn restart_relaunches_the_shell_in_the_same_pane() {
        let mut config = crate::test_support::test_config();
        config.terminal.exit_action = monkeyshell_config::ExitAction::Restart;
        config.terminal.shell = "/bin/sh".into();
        let mut pane = exited_pane(&config);
        assert_eq!(pane.handle_exit(1, &config), PaneExit::Restarted);
        assert!(!pane.is_held());
        assert!(screen_text(&pane).contains("code 1, restarting"));
        pane.pty.write(b"echo restarted-$((3+4))\n").unwrap();
        assert!(read_pane_until(&mut pane, "restarted-7"));
    }

    #[test]
    fn restart_gives_up_and_holds_after_three_fast_exits() {
        let mut config = crate::test_support::test_config();
        config.terminal.exit_action = monkeyshell_config::ExitAction::Restart;
        config.terminal.shell = "/bin/sh".into();
        let mut pane = exited_pane(&config);
        assert_eq!(pane.handle_exit(1, &config), PaneExit::Restarted);
        assert_eq!(pane.handle_exit(1, &config), PaneExit::Restarted);
        assert_eq!(pane.handle_exit(1, &config), PaneExit::Held);
        assert!(pane.is_held());
        assert!(screen_text(&pane).contains("not restarting"));
    }

    #[test]
    fn restart_with_an_unusable_shell_degrades_to_hold_or_fallback_never_panics() {
        let mut config = crate::test_support::test_config();
        config.terminal.exit_action = monkeyshell_config::ExitAction::Restart;
        let mut pane = exited_pane(&config);
        config.terminal.shell = "/no/such/shell".into();
        let outcome = pane.handle_exit(5, &config);
        assert!(matches!(outcome, PaneExit::Restarted | PaneExit::Held));
    }

    fn double_click_word(word_chars: &str, text: &str, col: u16) -> Option<String> {
        let mut config = crate::test_support::test_config();
        config.terminal.shell = "/bin/sh".into();
        config.terminal.word_chars = word_chars.into();
        let mut pane = Pane::spawn(24, 80, &config).unwrap();
        pane.vt.feed(b"\x1b[2J\x1b[H");
        pane.vt.feed(text.as_bytes());
        pane.vt.start_selection(monkeyshell_vt::SelectionKind::Semantic, 0, col, monkeyshell_vt::CellEdge::Left);
        pane.vt.selected_text()
    }

    #[test]
    fn configured_word_chars_decide_what_a_double_click_selects_in_a_real_pane() {
        assert_eq!(
            double_click_word(monkeyshell_config::DEFAULT_WORD_CHARS, "open /var/log/syslog-1 now", 8).as_deref(),
            Some("/var/log/syslog-1")
        );
        assert_eq!(double_click_word("", "open /var/log/syslog-1 now", 11).as_deref(), Some("log"));
        assert_eq!(
            double_click_word(monkeyshell_config::DEFAULT_WORD_CHARS, "go https://a.io/x?y=1 ok", 8).as_deref(),
            Some("https://a.io/x?y=1")
        );
    }
}
