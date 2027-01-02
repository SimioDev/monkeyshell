use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use monkeyshell_config::{AgentsSettings, Config, ExitAction, TerminalSettings};
use monkeyshell_pty::{Pty, ShellCommandError, SpawnSpec, expand_working_directory, resolve_shell, shell_spec, try_shell_spec};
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

static NEXT_PANE_ID: AtomicU64 = AtomicU64::new(1);
static CLAIMED_PANE_IDS: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

pub fn reserve_pane_id() -> u64 {
    loop {
        let id = NEXT_PANE_ID.fetch_add(1, Ordering::Relaxed);
        let claimed = CLAIMED_PANE_IDS.lock().map(|ids| ids.contains(&id)).unwrap_or(false);
        if !claimed {
            return id;
        }
    }
}

pub fn claim_pane_id(wanted: Option<u64>) -> u64 {
    let Some(wanted) = wanted.filter(|id| *id > 0) else {
        return reserve_pane_id();
    };
    let Ok(mut claimed) = CLAIMED_PANE_IDS.lock() else {
        return reserve_pane_id();
    };
    if claimed.contains(&wanted) || wanted < NEXT_PANE_ID.load(Ordering::Relaxed) {
        drop(claimed);
        return reserve_pane_id();
    }
    claimed.push(wanted);
    wanted
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredHost {
    pub socket: PathBuf,
    pub pane_id: Option<u64>,
}

pub const ENV_PANE_ID: &str = "MONKEYSHELL_PANE_ID";
pub const ENV_CONTROL_SOCKET: &str = "MONKEYSHELL_CONTROL_SOCKET";

pub fn with_pane_env(spec: SpawnSpec, pane_id: u64) -> SpawnSpec {
    let mut env = spec.env.clone();
    env.retain(|(key, _)| key != ENV_PANE_ID && key != ENV_CONTROL_SOCKET);
    env.push((ENV_PANE_ID.into(), pane_id.to_string().into()));
    env.push((ENV_CONTROL_SOCKET.into(), crate::control_socket::default_socket_path().into_os_string()));
    spec.with_env(env)
}

pub struct Pane {
    pub id: u64,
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
    pub restore_hint: Option<String>,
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
    pub launch: Option<PaneLaunch>,
    pub scrollbar: monkeyshell_ui::scrollbar::ScrollbarState,
    pub host_socket: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaneLaunch {
    pub cwd: Option<PathBuf>,
    pub spec: Option<SpawnSpec>,
    pub exit_action: Option<ExitAction>,
}

pub struct LaunchPlan {
    pub launch: PaneLaunch,
    pub warnings: Vec<String>,
}

impl PaneLaunch {
    pub fn from_request(
        request: &crate::cli::LaunchRequest,
        config: &Config,
        default_cwd: Option<PathBuf>,
        env_shell: Option<&str>,
    ) -> Result<LaunchPlan, String> {
        let mut warnings = Vec::new();
        let cwd = match request.cwd.as_ref().map(PathBuf::from) {
            Some(path) if path.is_dir() => Some(path),
            Some(path) => {
                warnings.push(monkeyshell_ui::tr_args("cli.cwd_invalid", &[("path", &path.to_string_lossy())]));
                default_cwd
            }
            None => default_cwd,
        };
        let spec = if let Some(tokens) = request.command.as_ref() {
            let valid = tokens.first().is_some_and(|program| !program.is_empty())
                && tokens.iter().all(|token| !token.as_encoded_bytes().contains(&0));
            if !valid {
                return Err(monkeyshell_ui::tr("cli.invalid_command").to_string());
            }
            Some(SpawnSpec::new(tokens[0].clone(), tokens.clone()))
        } else if let Some(command) = request.shell_command.as_deref() {
            if command.trim().is_empty() || command.contains('\0') {
                return Err(monkeyshell_ui::tr("cli.invalid_command").to_string());
            }
            let shell = resolve_shell(&config.terminal.shell, env_shell);
            match try_shell_spec(&shell, false, command) {
                Ok(spec) => Some(spec),
                Err(ShellCommandError::CmdCannotQuote) => return Err(monkeyshell_ui::tr("cli.cmd_cannot_quote").to_string()),
                Err(_) => return Err(monkeyshell_ui::tr("cli.invalid_command").to_string()),
            }
        } else {
            None
        };
        let exit_action = spec.as_ref().map(|_| if request.hold { ExitAction::Hold } else { ExitAction::Close });
        let spec = spec.map(|spec| spec.with_cwd(cwd.clone()));
        Ok(LaunchPlan { launch: PaneLaunch { cwd, spec, exit_action }, warnings })
    }

    pub fn describe(&self) -> String {
        self.spec
            .as_ref()
            .map(|spec| spec.program.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

const PENDING_WRITE_CAP: usize = 64 * 1024 * 1024;

impl Pane {
    #[cfg(test)]
    pub fn spawn(rows: u16, cols: u16, config: &Config) -> io::Result<Pane> {
        let cwd = configured_working_directory(&config.terminal);
        Pane::spawn_in(rows, cols, config, cwd.as_deref())
    }

    pub fn spawn_in(rows: u16, cols: u16, config: &Config, cwd: Option<&Path>) -> io::Result<Pane> {
        let env_shell = monkeyshell_platform::shell::env_shell();
        Pane::spawn_in_with_env_shell(rows, cols, config, cwd, env_shell.as_deref())
    }

    pub fn spawn_with(rows: u16, cols: u16, config: &Config, launch: &PaneLaunch) -> io::Result<Pane> {
        let Some(spec) = launch.spec.as_ref() else {
            let mut pane = Pane::spawn_in(rows, cols, config, launch.cwd.as_deref())?;
            if launch.exit_action.is_some() {
                pane.launch = Some(launch.clone());
            }
            return Ok(pane);
        };
        let id = reserve_pane_id();
        let spec = with_pane_env(spec.clone(), id);
        if config.session.keep_running && config.session.restore != monkeyshell_config::RestoreMode::Off {
            if let Some((pty, socket)) = persistent_pty(rows, cols, &spec) {
                let mut pane = Pane::from_pty(id, rows, cols, config, pty, None);
                pane.host_socket = Some(socket);
                pane.launch = Some(launch.clone());
                return Ok(pane);
            }
        }
        let pty = Pty::spawn_spec(rows, cols, &spec)?;
        let mut pane = Pane::from_pty(id, rows, cols, config, pty, None);
        pane.launch = Some(launch.clone());
        Ok(pane)
    }

    fn spawn_in_with_env_shell(
        rows: u16,
        cols: u16,
        config: &Config,
        cwd: Option<&Path>,
        env_shell: Option<&str>,
    ) -> io::Result<Pane> {
        let id = reserve_pane_id();
        if config.session.keep_running && config.session.restore != monkeyshell_config::RestoreMode::Off {
            let spec = with_pane_env(launch_spec(&config.terminal, env_shell, cwd), id);
            if let Some((pty, socket)) = persistent_pty(rows, cols, &spec) {
                let mut pane = Pane::from_pty(id, rows, cols, config, pty, None);
                pane.host_socket = Some(socket);
                return Ok(pane);
            }
        }
        let (pty, notice) = spawn_pty(id, rows, cols, &config.terminal, cwd, env_shell)?;
        Ok(Pane::from_pty(id, rows, cols, config, pty, notice))
    }

    pub fn attach_host(rows: u16, cols: u16, config: &Config, host: &RestoredHost) -> io::Result<Pane> {
        let pty = attach_pty(&host.socket, rows, cols)?;
        let id = claim_pane_id(host.pane_id);
        let mut pane = Pane::from_pty(id, rows, cols, config, pty, None);
        pane.host_socket = Some(host.socket.clone());
        Ok(pane)
    }

    pub fn detach_from_host(&mut self) -> bool {
        if self.host_socket.is_none() {
            return false;
        }
        self.pty.detach();
        true
    }

    fn from_pty(id: u64, rows: u16, cols: u16, config: &Config, pty: Pty, notice: Option<String>) -> Pane {
        let mut vt = Vt::new(rows, cols, config.colors.foreground, config.colors.background);
        vt.set_scrollback_lines(config.terminal.scrollback_lines as usize);
        vt.set_word_chars(&config.terminal.word_chars);
        crate::appearance::apply_to_vt(&mut vt, &config.appearance);
        if let Some(notice) = notice {
            vt.feed(notice.as_bytes());
        }
        let cell_size = Renderer::measure_cell_size(&config.font_family, config.font_size);
        Pane {
            id,
            vt,
            pty,
            rows,
            cols,
            font_size: config.font_size,
            cell_size,
            font_zoom_accumulator: 0.0,
            scroll_accumulator: 0.0,
            autoscroll_accumulator: 0.0,
            scrollbar: monkeyshell_ui::scrollbar::ScrollbarState::default(),
            mouse_button_down: false,
            broadcast_group_member: false,
            custom_title: None,
            restore_hint: None,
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
            launch: None,
            host_socket: None,
        }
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
        let root_is_command = self.launch.as_ref().is_some_and(|launch| launch.spec.is_some()) && self.exit_code.is_none();
        let job = if self.pty.has_foreground_job() || root_is_command { self.pty.foreground_pgid() } else { None };
        if self.agent_tracker.poll(job, settings, monkeyshell_platform::process::proc_root()) {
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
        let exit_action = self.launch.as_ref().and_then(|launch| launch.exit_action).unwrap_or(config.terminal.exit_action);
        let exit_action = if code == 0
            && exit_action == ExitAction::Hold
            && self.launch.as_ref().is_some_and(crate::ssh_launch::is_ssh_launch)
        {
            ExitAction::Close
        } else {
            exit_action
        };
        let decision = self.restart_tracker.decide(exit_action, self.spawned_at.elapsed());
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
                let respawned = match self.launch.as_ref().and_then(|launch| launch.spec.as_ref()) {
                    Some(spec) => Pty::spawn_spec(self.rows, self.cols, &with_pane_env(spec.clone(), self.id)).map(|pty| (pty, None)),
                    None => {
                        let cwd = self.vt.cwd().map(PathBuf::from).or_else(|| configured_working_directory(&config.terminal));
                        spawn_pty(self.id, self.rows, self.cols, &config.terminal, cwd.as_deref(), monkeyshell_platform::shell::env_shell().as_deref())
                    }
                };
                match respawned {
                    Ok((pty, notice)) => {
                        self.vt.feed(TERMINAL_STATE_RESET.as_bytes());
                        self.vt.feed(restart_message(code).as_bytes());
                        if let Some(notice) = notice {
                            self.vt.feed(notice.as_bytes());
                        }
                        self.pty = pty;
                        self.host_socket = None;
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
        self.restore_hint = None;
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
    let home = monkeyshell_platform::dirs::home_dir();
    expand_working_directory(&terminal.working_directory, home.as_deref())
}

pub fn launch_spec(terminal: &TerminalSettings, env_shell: Option<&str>, cwd: Option<&Path>) -> SpawnSpec {
    let shell = resolve_shell(&terminal.shell, env_shell);
    shell_spec(&shell, terminal.login_shell, &terminal.command).with_cwd(cwd.map(Path::to_path_buf))
}

#[cfg(unix)]
fn persistent_pty(rows: u16, cols: u16, spec: &SpawnSpec) -> Option<(Pty, PathBuf)> {
    let exe = std::env::current_exe().ok()?;
    monkeyshell_host::launch_and_attach(&exe, rows, cols, spec).ok()
}

#[cfg(not(unix))]
fn persistent_pty(_rows: u16, _cols: u16, _spec: &SpawnSpec) -> Option<(Pty, PathBuf)> {
    None
}

#[cfg(unix)]
fn attach_pty(socket: &Path, rows: u16, cols: u16) -> io::Result<Pty> {
    Pty::attach(socket, rows, cols)
}

#[cfg(not(unix))]
fn attach_pty(_socket: &Path, _rows: u16, _cols: u16) -> io::Result<Pty> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "persistent sessions are not available on this system"))
}

fn spawn_pty(
    pane_id: u64,
    rows: u16,
    cols: u16,
    terminal: &TerminalSettings,
    cwd: Option<&Path>,
    env_shell: Option<&str>,
) -> io::Result<(Pty, Option<String>)> {
    let spec = with_pane_env(launch_spec(terminal, env_shell, cwd), pane_id);
    let login_notice = (terminal.login_shell && monkeyshell_platform::shell::login_shell_ignored_on_this_os())
        .then(|| format!("\x1b[33m{}\x1b[0m\r\n", monkeyshell_ui::tr("session.login_shell_ignored")));
    match Pty::spawn_spec(rows, cols, &spec) {
        Ok(pty) => Ok((pty, login_notice)),
        Err(err) => {
            let fallback_shell = resolve_shell("", env_shell);
            let fallback = with_pane_env(shell_spec(&fallback_shell, false, "").with_cwd(cwd.map(Path::to_path_buf)), pane_id);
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

    #[cfg(unix)]
    #[test]
    fn queue_write_keeps_the_remainder_queued_under_real_backpressure_and_drains_once_read() {
        let mut config = crate::test_support::test_config();
        config.terminal.command = "stty raw -echo; echo ready; exec cat >/dev/null".to_string();
        let mut pane = Pane::spawn(24, 80, &config).expect("spawning a real shell should succeed");
        let mut ready = Vec::new();
        let mut probe = [0u8; 4096];
        assert!(crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            if let Ok(n) = pane.pty.read(&mut probe) {
                ready.extend_from_slice(&probe[..n]);
            }
            String::from_utf8_lossy(&ready).contains("ready")
        }));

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

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn holding_a_pane_whose_shell_died_in_the_alternate_screen_resets_the_terminal_state() {
        let (mut pane, config) = pane_whose_shell_dies_in_the_alternate_screen(monkeyshell_config::ExitAction::Hold);
        assert_eq!(pane.handle_exit(3, &config), PaneExit::Held);
        assert!(!pane.vt.alt_screen_active());
        assert!(!pane.vt.mouse_reporting_active());
        assert!(pane.vt.cursor_visible());
        assert!(pane.vt.recent_text(Some(30)).contains("Process exited with code 3"));
    }

    #[cfg(unix)]
    #[test]
    fn restarting_a_pane_whose_shell_died_in_the_alternate_screen_resets_the_terminal_state() {
        let (mut pane, config) = pane_whose_shell_dies_in_the_alternate_screen(monkeyshell_config::ExitAction::Restart);
        let outcome = pane.handle_exit(3, &config);
        assert_eq!(outcome, PaneExit::Restarted);
        assert!(!pane.vt.alt_screen_active());
        assert!(!pane.vt.mouse_reporting_active());
        assert!(pane.vt.recent_text(Some(30)).contains("restarting"));
    }

    #[cfg(unix)]
    #[test]
    fn spawn_in_starts_the_pane_in_the_requested_directory() {
        let config = crate::test_support::test_config();
        let dir = monkeyshell_platform::dirs::short_temp_dir();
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn a_configured_shell_that_exists_but_cannot_be_executed_falls_back_with_a_message() {
        #[cfg(unix)]
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        let script = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-session-broken-shebang-{}", std::process::id()));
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
    fn sh_launch(script: &str, exit_action: Option<monkeyshell_config::ExitAction>) -> PaneLaunch {
        PaneLaunch {
            cwd: None,
            spec: Some(SpawnSpec::new(
                "/bin/sh",
                vec!["/bin/sh".into(), "-c".into(), script.into()],
            )),
            exit_action,
        }
    }

    fn wait_for_exit(pane: &mut Pane) -> Option<i32> {
        let mut code = None;
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            pane.drain_output();
            code = pane.pty.try_wait().map(crate::terminal_behavior::exit_code_of);
            code.is_some()
        });
        code
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_with_its_own_command_runs_it_without_the_configured_shell() {
        let mut config = crate::test_support::test_config();
        config.terminal.shell = "/definitely/not/a/shell".into();
        let launch = sh_launch("echo own-cmd-$((6+1)); exit 7", Some(monkeyshell_config::ExitAction::Close));
        let mut pane = Pane::spawn_with(24, 80, &config, &launch).expect("the command must start");
        assert_eq!(wait_for_exit(&mut pane), Some(7));
        assert!(pane.vt.recent_text(None).contains("own-cmd-7"));
        assert!(!pane.vt.recent_text(None).contains("could not start"));
    }

    #[test]
    fn a_missing_command_is_an_error_and_never_falls_back_to_the_shell() {
        let config = crate::test_support::test_config();
        let launch = PaneLaunch {
            cwd: None,
            spec: Some(SpawnSpec::new("/no/such/command-xyz", vec!["/no/such/command-xyz".into()])),
            exit_action: Some(monkeyshell_config::ExitAction::Close),
        };
        let error = Pane::spawn_with(24, 80, &config, &launch).err().expect("must fail");
        assert!(error.to_string().contains("command-xyz"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_command_pane_closes_on_exit_by_default_even_when_the_config_says_hold() {
        let mut config = crate::test_support::test_config();
        config.terminal.exit_action = monkeyshell_config::ExitAction::Hold;
        let launch = sh_launch("exit 0", Some(monkeyshell_config::ExitAction::Close));
        let mut pane = Pane::spawn_with(24, 80, &config, &launch).unwrap();
        assert_eq!(pane.handle_exit(0, &config), PaneExit::Close);
    }

    #[cfg(unix)]
    #[test]
    fn a_command_pane_with_hold_stays_open_with_its_exit_code() {
        let config = crate::test_support::test_config();
        let launch = sh_launch("exit 5", Some(monkeyshell_config::ExitAction::Hold));
        let mut pane = Pane::spawn_with(24, 80, &config, &launch).unwrap();
        assert_eq!(wait_for_exit(&mut pane), Some(5));
        assert_eq!(pane.handle_exit(5, &config), PaneExit::Held);
        assert!(pane.is_held());
        assert_eq!(pane.exit_code, Some(5));
    }

    #[cfg(unix)]
    #[test]
    fn restarting_a_command_pane_reruns_the_same_command() {
        let config = crate::test_support::test_config();
        let launch = sh_launch("echo again-$((2+3)); exit 1", Some(monkeyshell_config::ExitAction::Restart));
        let mut pane = Pane::spawn_with(24, 80, &config, &launch).unwrap();
        assert!(read_pane_until(&mut pane, "again-5"));
        assert_eq!(wait_for_exit(&mut pane), Some(1));
        assert_eq!(pane.handle_exit(1, &config), PaneExit::Restarted);
        let twice = crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            pane.drain_output();
            pane.vt.recent_text(None).matches("again-5").count() >= 2
        });
        assert!(twice, "{}", pane.vt.recent_text(None));
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_without_a_command_starts_the_configured_shell_in_the_given_directory() {
        let config = crate::test_support::test_config();
        let dir = std::fs::canonicalize(monkeyshell_platform::dirs::short_temp_dir()).unwrap();
        let launch = PaneLaunch { cwd: Some(dir.clone()), spec: None, exit_action: None };
        let mut pane = Pane::spawn_with(24, 80, &config, &launch).unwrap();
        pane.pty.write(b"echo launch-cwd-$(pwd)\n").unwrap();
        assert!(read_pane_until(&mut pane, &format!("launch-cwd-{}", dir.display())));
        assert!(pane.launch.is_none());
    }

    fn request(build: impl FnOnce(&mut crate::cli::LaunchRequest)) -> crate::cli::LaunchRequest {
        let mut request = crate::cli::LaunchRequest::default();
        build(&mut request);
        request
    }

    #[test]
    fn a_request_with_a_command_becomes_a_direct_spec_that_closes_on_exit() {
        let config = crate::test_support::test_config();
        let req = request(|r| r.command = Some(vec!["htop".into(), "-d".into(), "5".into()]));
        let plan = PaneLaunch::from_request(&req, &config, Some(PathBuf::from("/srv")), None).unwrap();
        let spec = plan.launch.spec.unwrap();
        assert_eq!(spec.program, std::ffi::OsString::from("htop"));
        assert_eq!(spec.argv, vec!["htop", "-d", "5"]);
        assert_eq!(spec.cwd, Some(PathBuf::from("/srv")));
        assert_eq!(plan.launch.exit_action, Some(monkeyshell_config::ExitAction::Close));
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn hold_keeps_a_command_pane_open_and_is_ignored_without_a_command() {
        let config = crate::test_support::test_config();
        let with = request(|r| {
            r.command = Some(vec!["ls".into()]);
            r.hold = true;
        });
        let plan = PaneLaunch::from_request(&with, &config, None, None).unwrap();
        assert_eq!(plan.launch.exit_action, Some(monkeyshell_config::ExitAction::Hold));
        let without = request(|r| r.hold = true);
        let plan = PaneLaunch::from_request(&without, &config, None, None).unwrap();
        assert_eq!(plan.launch.exit_action, None);
        assert!(plan.launch.spec.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_command_runs_with_dash_c_in_the_configured_shell() {
        let config = crate::test_support::test_config();
        let req = request(|r| r.shell_command = Some("echo a; echo b".into()));
        let plan = PaneLaunch::from_request(&req, &config, None, Some("/bin/bash")).unwrap();
        let spec = plan.launch.spec.unwrap();
        assert_eq!(spec.program, std::ffi::OsString::from("/bin/sh"));
        assert_eq!(spec.argv[1..], ["-c", "echo a; echo b"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_working_directory_that_is_not_a_directory_warns_and_uses_the_default() {
        let config = crate::test_support::test_config();
        let req = request(|r| r.cwd = Some("/definitely/not/here".into()));
        let plan = PaneLaunch::from_request(&req, &config, Some(PathBuf::from("/tmp")), None).unwrap();
        assert_eq!(plan.launch.cwd, Some(PathBuf::from("/tmp")));
        assert_eq!(plan.warnings.len(), 1);
        assert!(plan.warnings[0].contains("/definitely/not/here"));
    }

    #[test]
    fn an_empty_command_or_one_with_a_nul_byte_is_rejected_without_panicking() {
        let config = crate::test_support::test_config();
        for command in [vec![], vec!["".into()], vec!["a\0b".into()]] {
            let req = request(|r| r.command = Some(command.clone()));
            assert!(PaneLaunch::from_request(&req, &config, None, None).is_err());
        }
        let req = request(|r| r.shell_command = Some("  ".into()));
        assert!(PaneLaunch::from_request(&req, &config, None, None).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn a_command_pane_sees_its_own_pane_id_and_the_control_socket_in_the_environment() {
        let config = crate::test_support::test_config();
        let launch = sh_launch(
            "echo id-$MONKEYSHELL_PANE_ID-end; echo sock-$MONKEYSHELL_CONTROL_SOCKET-end",
            Some(monkeyshell_config::ExitAction::Close),
        );
        let mut pane = Pane::spawn_with(24, 80, &config, &launch).unwrap();
        assert_eq!(wait_for_exit(&mut pane), Some(0));
        let text = pane.vt.recent_text(None);
        assert!(text.contains(&format!("id-{}-end", pane.id)), "{text}");
        assert!(text.contains(&crate::control_socket::default_socket_path().display().to_string()), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn every_spawned_pane_gets_a_distinct_id() {
        let config = crate::test_support::test_config();
        let first = Pane::spawn(24, 80, &config).unwrap();
        let second = Pane::spawn(24, 80, &config).unwrap();
        assert_ne!(first.id, second.id);
    }
}
