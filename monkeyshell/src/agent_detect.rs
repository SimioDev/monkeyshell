use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use monkeyshell_config::{AgentProfile, AgentsSettings};
use monkeyshell_vt::{AgentStatus, HeuristicProfile, Rgb, Vt};

use crate::remote_session::{RemoteKind, RemoteSession, detect_remote, ssh_line_of_group};

const CMDLINE_MAX_BYTES: usize = 4096;
const CMDLINE_MAX_ARGS: usize = 16;
const ENDED_AFTER_MISSED_POLLS: u8 = 2;
pub(crate) const DETECT_INTERVAL: Duration = Duration::from_millis(250);

const WRAPPERS: &[&str] = &[
    "node", "nodejs", "bun", "deno", "python", "python3", "npx", "bunx", "uv", "uvx", "pipx", "env", "sh", "bash",
    "zsh", "dash", "fish",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForegroundProc {
    pub(crate) comm: String,
    pub(crate) argv: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetectedAgent {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) color: Option<Rgb>,
    pub(crate) pgid: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentStatusSource {
    Osc7501,
    Heuristic,
}

impl AgentStatusSource {
    pub(crate) fn label(self) -> &'static str {
        match self {
            AgentStatusSource::Osc7501 => "osc7501",
            AgentStatusSource::Heuristic => "heuristic",
        }
    }
}

fn read_limited(path: &Path, cap: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path).ok()?.take(cap as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn read_proc(proc_root: &Path, pid: i32) -> Option<ForegroundProc> {
    let dir = proc_root.join(pid.to_string());
    let comm_bytes = read_limited(&dir.join("comm"), 64)?;
    let comm = String::from_utf8_lossy(&comm_bytes).trim().to_string();
    let argv = read_limited(&dir.join("cmdline"), CMDLINE_MAX_BYTES)
        .map(|bytes| {
            bytes
                .split(|byte| *byte == 0)
                .filter(|part| !part.is_empty())
                .take(CMDLINE_MAX_ARGS)
                .map(|part| String::from_utf8_lossy(part).into_owned())
                .collect()
        })
        .unwrap_or_default();
    Some(ForegroundProc { comm, argv })
}

fn stat_process_group(stat: &str) -> Option<i32> {
    let after_comm = &stat[stat.rfind(')')? + 1..];
    after_comm.split_whitespace().nth(2)?.parse().ok()
}

pub(crate) fn find_group_member(proc_root: &Path, pgid: i32) -> Option<i32> {
    let mut best: Option<i32> = None;
    for entry in fs::read_dir(proc_root).ok()?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i32>().ok()) else {
            continue;
        };
        let Some(stat) = read_limited(&entry.path().join("stat"), 1024) else {
            continue;
        };
        if stat_process_group(&String::from_utf8_lossy(&stat)) == Some(pgid) && best.is_none_or(|current| pid < current) {
            best = Some(pid);
        }
    }
    best
}

pub(crate) fn read_foreground(proc_root: &Path, pgid: i32) -> Option<ForegroundProc> {
    if pgid <= 0 {
        return None;
    }
    read_proc(proc_root, pgid).or_else(|| read_proc(proc_root, find_group_member(proc_root, pgid)?))
}

fn basename_lower(value: &str) -> String {
    let first = value.split_whitespace().next().unwrap_or("");
    first.rsplit('/').next().unwrap_or("").to_ascii_lowercase()
}

fn is_wrapper(name: &str) -> bool {
    WRAPPERS.contains(&name) || name.starts_with("python3.")
}

pub(crate) fn match_agent<'a>(known: &'a [AgentProfile], proc: &ForegroundProc) -> Option<&'a AgentProfile> {
    let comm = proc.comm.to_ascii_lowercase();
    let argv0 = proc.argv.first().map(|arg| basename_lower(arg)).unwrap_or_default();
    let wrapped = is_wrapper(&comm) || is_wrapper(&argv0);
    let candidates: Vec<String> = if wrapped {
        proc.argv.iter().take(3).map(|arg| basename_lower(arg)).collect()
    } else {
        proc.argv.first().map(|arg| basename_lower(arg)).into_iter().collect()
    };
    let joined = proc.argv.join(" ").to_ascii_lowercase();
    known.iter().filter(|profile| profile.enabled).find(|profile| {
        let process_hit = profile.processes.iter().any(|name| {
            let name = name.to_ascii_lowercase();
            comm == name || candidates.contains(&name)
        });
        let cmdline_hit = wrapped
            && profile
                .cmdline_contains
                .iter()
                .any(|needle| !needle.is_empty() && joined.contains(&needle.to_ascii_lowercase()));
        process_hit || cmdline_hit
    })
}

#[derive(Debug, Default)]
pub(crate) struct AgentTracker {
    agent: Option<DetectedAgent>,
    remote: Option<RemoteSession>,
    last_ssh: Option<Vec<String>>,
    checked_pgid: Option<i32>,
    missed_polls: u8,
    last_poll: Option<Instant>,
}

impl AgentTracker {
    pub(crate) fn agent(&self) -> Option<&DetectedAgent> {
        self.agent.as_ref()
    }

    pub(crate) fn remote(&self) -> Option<&RemoteSession> {
        self.remote.as_ref()
    }

    pub(crate) fn last_ssh(&self) -> Option<&[String]> {
        self.last_ssh.as_deref()
    }

    pub(crate) fn poll_due(&self, now: Instant) -> bool {
        self.last_poll.is_none_or(|last| now.saturating_duration_since(last) >= DETECT_INTERVAL)
    }

    pub(crate) fn mark_polled(&mut self, now: Instant) {
        self.last_poll = Some(now);
    }

    pub(crate) fn poll(&mut self, job_pgid: Option<i32>, settings: &AgentsSettings, proc_root: &Path) -> bool {
        let Some(pgid) = job_pgid else {
            if self.checked_pgid.is_none() {
                self.agent = None;
                self.remote = None;
                return false;
            }
            self.missed_polls = self.missed_polls.saturating_add(1);
            if self.missed_polls < ENDED_AFTER_MISSED_POLLS {
                return false;
            }
            self.agent = None;
            self.remote = None;
            self.checked_pgid = None;
            self.missed_polls = 0;
            return true;
        };
        self.missed_polls = 0;
        self.checked_pgid = Some(pgid);
        if self.agent.as_ref().is_some_and(|agent| agent.pgid == pgid) {
            return false;
        }
        self.agent = None;
        self.remote = None;
        if !settings.detect {
            return false;
        }
        let Some(proc) = read_foreground(proc_root, pgid) else {
            return false;
        };
        self.remote = detect_remote(&proc);
        if self.remote.as_ref().is_some_and(|remote| remote.kind == RemoteKind::Ssh)
            && let Some(line) = ssh_line_of_group(proc_root, pgid)
        {
            self.last_ssh = Some(line);
        }
        self.agent = match_agent(&settings.known, &proc).map(|profile| DetectedAgent {
            id: profile.id.clone(),
            label: profile.label.clone(),
            color: profile.color,
            pgid,
        });
        false
    }
}

pub(crate) fn heuristic_profile_for(settings: &AgentsSettings, agent: Option<&DetectedAgent>) -> Option<HeuristicProfile> {
    if !settings.heuristics {
        return None;
    }
    let agent = agent?;
    let profile = settings.known.iter().find(|profile| profile.enabled && profile.id == agent.id)?;
    Some(HeuristicProfile {
        title_working: profile.title_working.clone(),
        title_idle: profile.title_idle.clone(),
        title_blocked: profile.title_blocked.clone(),
        output: settings.heuristics_output,
    })
}

pub(crate) fn effective_agent_status_at(vt: &Vt, now: Instant) -> (AgentStatus, Option<AgentStatusSource>) {
    if vt.agent_report_received() {
        return (vt.agent_status(), Some(AgentStatusSource::Osc7501));
    }
    match vt.heuristic_status_at(now) {
        Some(status) if status != AgentStatus::Idle => (status, Some(AgentStatusSource::Heuristic)),
        _ => (AgentStatus::Idle, None),
    }
}

pub(crate) fn effective_agent_status(vt: &Vt) -> (AgentStatus, Option<AgentStatusSource>) {
    effective_agent_status_at(vt, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_config::default_known_agents;
    use std::path::PathBuf;

    struct FakeProc(PathBuf);

    impl FakeProc {
        fn new(tag: &str) -> FakeProc {
            let dir = std::env::temp_dir().join(format!("monkeyshell_agent_detect_{tag}_{}", std::process::id()));
            fs::remove_dir_all(&dir).ok();
            fs::create_dir_all(&dir).unwrap();
            FakeProc(dir)
        }

        fn add(&self, pid: i32, comm: &str, argv: &[&str], pgrp: i32) {
            let dir = self.0.join(pid.to_string());
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
            let mut cmdline = Vec::new();
            for arg in argv {
                cmdline.extend_from_slice(arg.as_bytes());
                cmdline.push(0);
            }
            fs::write(dir.join("cmdline"), cmdline).unwrap();
            fs::write(dir.join("stat"), format!("{pid} ({comm}) S 1 {pgrp} {pgrp} 0 -1 4194304")).unwrap();
        }

        fn add_member_only(&self, pid: i32, comm: &str, pgrp: i32) {
            self.add(pid, comm, &[comm], pgrp);
        }

        fn remove(&self, pid: i32) {
            fs::remove_dir_all(self.0.join(pid.to_string())).unwrap();
        }
    }

    impl Drop for FakeProc {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn proc(comm: &str, argv: &[&str]) -> ForegroundProc {
        ForegroundProc { comm: comm.to_string(), argv: argv.iter().map(|arg| arg.to_string()).collect() }
    }

    fn matched(comm: &str, argv: &[&str]) -> Option<String> {
        let known = default_known_agents();
        match_agent(&known, &proc(comm, argv)).map(|profile| profile.id.clone())
    }

    #[test]
    fn a_native_binary_matches_by_comm_or_argv0() {
        assert_eq!(matched("claude", &["claude"]), Some("claude".to_string()));
        assert_eq!(matched("claude", &["/home/u/.local/bin/claude", "--resume"]), Some("claude".to_string()));
        assert_eq!(matched("Codex", &["codex"]), Some("codex".to_string()));
        assert_eq!(matched("agy", &["agy"]), Some("antigravity".to_string()));
        assert_eq!(matched("cursor-agent", &["cursor-agent"]), Some("cursor".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn opencode_and_its_native_binary_both_match() {
        assert_eq!(matched("opencode", &["opencode"]), Some("opencode".to_string()));
        assert_eq!(matched("opencode-native", &["/usr/bin/opencode-native"]), Some("opencode".to_string()));
    }

    #[test]
    fn node_shows_as_node_and_matches_through_the_package_path() {
        assert_eq!(
            matched("node", &["node", "/usr/lib/node_modules/@openai/codex/bin/codex.js"]),
            Some("codex".to_string())
        );
        assert_eq!(
            matched("node", &["node", "/home/u/.npm/lib/node_modules/@google/gemini-cli/dist/index.js"]),
            Some("gemini".to_string())
        );
        assert_eq!(matched("bun", &["bun", "/x/node_modules/opencode-ai/bin/opencode"]), Some("opencode".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn wrappers_are_looked_through_up_to_argv_two() {
        assert_eq!(matched("bash", &["bash", "-c", "codex --foo"]), Some("codex".to_string()));
        assert_eq!(matched("uv", &["uv", "run", "aider"]), Some("aider".to_string()));
        assert_eq!(matched("python3", &["python3", "-m", "aider"]), Some("aider".to_string()));
        assert_eq!(matched("python3", &["/usr/bin/python3", "/home/u/.local/bin/aider"]), Some("aider".to_string()));
        assert_eq!(matched("npx", &["npx", "agy"]), Some("antigravity".to_string()));
    }

    #[test]
    fn ordinary_programs_that_merely_mention_an_agent_do_not_match() {
        assert_eq!(matched("vim", &["vim", "claude"]), None);
        assert_eq!(matched("cat", &["cat", "codex"]), None);
        assert_eq!(matched("vim", &["vim", "aider.md"]), None);
        assert_eq!(matched("make", &["make"]), None);
        assert_eq!(matched("node", &["node", "server.js"]), None);
    }

    #[test]
    fn disabled_profiles_never_match() {
        let mut known = default_known_agents();
        known.iter_mut().find(|profile| profile.id == "goose").unwrap().enabled = false;
        assert!(match_agent(&known, &proc("goose", &["goose"])).is_none());
    }

    #[test]
    fn read_foreground_splits_the_cmdline_on_nul_and_caps_arguments() {
        let fake = FakeProc::new("cmdline");
        let many: Vec<String> = (0..40).map(|index| format!("a{index}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        fake.add(100, "node", &refs, 100);
        let found = read_foreground(&fake.0, 100).unwrap();
        assert_eq!(found.comm, "node");
        assert_eq!(found.argv.len(), CMDLINE_MAX_ARGS);
        assert_eq!(found.argv[0], "a0");
    }

    #[test]
    fn read_foreground_caps_a_huge_cmdline() {
        let fake = FakeProc::new("huge");
        let huge = "x".repeat(100_000);
        fake.add(100, "node", &["node", &huge], 100);
        let found = read_foreground(&fake.0, 100).unwrap();
        assert!(found.argv.iter().map(String::len).sum::<usize>() <= CMDLINE_MAX_BYTES);
    }

    #[cfg(unix)]
    #[test]
    fn read_foreground_falls_back_to_another_member_of_the_group() {
        let fake = FakeProc::new("leader_gone");
        fake.add_member_only(205, "claude", 200);
        fake.add_member_only(300, "zsh", 300);
        let found = read_foreground(&fake.0, 200).unwrap();
        assert_eq!(found.comm, "claude");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn read_foreground_returns_none_when_nothing_is_there() {
        let fake = FakeProc::new("nothing");
        assert!(read_foreground(&fake.0, 4242).is_none());
        assert!(read_foreground(&fake.0, 0).is_none());
        assert!(read_foreground(&fake.0, -3).is_none());
        assert!(read_foreground(Path::new("/nonexistent/proc"), 5).is_none());
    }

    #[test]
    fn a_stat_line_with_parentheses_in_the_name_still_yields_the_group() {
        assert_eq!(stat_process_group("12 (we (ird) name) S 1 77 77 0"), Some(77));
        assert_eq!(stat_process_group("garbage"), None);
        assert_eq!(stat_process_group("1 (x) S"), None);
    }

    #[test]
    fn the_tracker_detects_an_agent_and_keeps_it_while_the_group_is_unchanged() {
        let fake = FakeProc::new("tracker");
        fake.add(500, "claude", &["claude"], 500);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        assert!(!tracker.poll(Some(500), &settings, &fake.0));
        let agent = tracker.agent().unwrap();
        assert_eq!(agent.id, "claude");
        assert_eq!(agent.label, "Claude Code");
        assert_eq!(agent.pgid, 500);
        fake.remove(500);
        assert!(!tracker.poll(Some(500), &settings, &fake.0));
        assert_eq!(tracker.agent().unwrap().id, "claude");
    }

    #[cfg(unix)]
    #[test]
    fn an_unmatched_group_is_reread_until_the_exec_lands() {
        let fake = FakeProc::new("exec");
        fake.add(600, "zsh", &["zsh"], 600);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(600), &settings, &fake.0);
        assert!(tracker.agent().is_none());
        fake.add(600, "codex", &["codex"], 600);
        tracker.poll(Some(600), &settings, &fake.0);
        assert_eq!(tracker.agent().unwrap().id, "codex");
    }

    #[test]
    fn the_job_ends_after_two_consecutive_polls_without_one() {
        let fake = FakeProc::new("ended");
        fake.add(700, "claude", &["claude"], 700);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(700), &settings, &fake.0);
        assert!(!tracker.poll(None, &settings, &fake.0));
        assert!(tracker.agent().is_some());
        assert!(tracker.poll(None, &settings, &fake.0));
        assert!(tracker.agent().is_none());
        assert!(!tracker.poll(None, &settings, &fake.0));
    }

    #[test]
    fn a_single_missed_poll_does_not_end_the_job() {
        let fake = FakeProc::new("flicker");
        fake.add(800, "claude", &["claude"], 800);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(800), &settings, &fake.0);
        assert!(!tracker.poll(None, &settings, &fake.0));
        assert!(!tracker.poll(Some(800), &settings, &fake.0));
        assert!(!tracker.poll(None, &settings, &fake.0));
        assert!(tracker.agent().is_some());
    }

    #[test]
    fn a_job_that_is_not_an_agent_still_reports_its_end() {
        let fake = FakeProc::new("plain_job");
        fake.add(900, "make", &["make"], 900);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(900), &settings, &fake.0);
        assert!(tracker.agent().is_none());
        assert!(!tracker.poll(None, &settings, &fake.0));
        assert!(tracker.poll(None, &settings, &fake.0));
    }

    #[test]
    fn detect_false_turns_detection_off_but_still_tracks_the_job() {
        let fake = FakeProc::new("detect_off");
        fake.add(950, "claude", &["claude"], 950);
        let settings = AgentsSettings { detect: false, ..AgentsSettings::default() };
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(950), &settings, &fake.0);
        assert!(tracker.agent().is_none());
        tracker.poll(None, &settings, &fake.0);
        assert!(tracker.poll(None, &settings, &fake.0));
    }

    #[test]
    fn a_new_group_replaces_the_previous_agent() {
        let fake = FakeProc::new("switch");
        fake.add(1000, "claude", &["claude"], 1000);
        fake.add(1001, "vim", &["vim"], 1001);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(1000), &settings, &fake.0);
        tracker.poll(Some(1001), &settings, &fake.0);
        assert!(tracker.agent().is_none());
    }

    #[test]
    fn polling_is_rate_limited() {
        let mut tracker = AgentTracker::default();
        let now = Instant::now();
        assert!(tracker.poll_due(now));
        tracker.mark_polled(now);
        assert!(!tracker.poll_due(now + Duration::from_millis(100)));
        assert!(tracker.poll_due(now + DETECT_INTERVAL));
    }

    #[test]
    fn the_effective_status_comes_from_osc_7501_and_names_the_source() {
        let mut vt = Vt::new(5, 10, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        assert_eq!(effective_agent_status(&vt), (AgentStatus::Idle, None));
        vt.feed(b"\x1b]7501;state=working\x07");
        assert_eq!(effective_agent_status(&vt), (AgentStatus::Working, Some(AgentStatusSource::Osc7501)));
        assert_eq!(AgentStatusSource::Osc7501.label(), "osc7501");
    }

    fn agents_settings_with_titles() -> AgentsSettings {
        let mut settings = AgentsSettings::default();
        let profile = settings.known.iter_mut().find(|profile| profile.id == "claude").unwrap();
        profile.title_working = "W".to_string();
        settings
    }

    fn detected(id: &str) -> DetectedAgent {
        DetectedAgent { id: id.to_string(), label: id.to_string(), color: None, pgid: 1 }
    }

    #[test]
    fn the_heuristic_profile_needs_a_detected_enabled_agent_and_the_setting() {
        let settings = agents_settings_with_titles();
        assert_eq!(heuristic_profile_for(&settings, None), None);
        assert_eq!(heuristic_profile_for(&settings, Some(&detected("nope"))), None);
        let profile = heuristic_profile_for(&settings, Some(&detected("claude"))).unwrap();
        assert_eq!(profile.title_working, "W");
        assert!(profile.output);
        let mut off = settings.clone();
        off.heuristics = false;
        assert_eq!(heuristic_profile_for(&off, Some(&detected("claude"))), None);
        let mut no_output = settings.clone();
        no_output.heuristics_output = false;
        assert!(!heuristic_profile_for(&no_output, Some(&detected("claude"))).unwrap().output);
        let mut disabled = settings;
        disabled.known.iter_mut().find(|profile| profile.id == "claude").unwrap().enabled = false;
        assert_eq!(heuristic_profile_for(&disabled, Some(&detected("claude"))), None);
    }

    #[test]
    fn default_profiles_ship_no_title_glyphs_until_they_are_captured() {
        for profile in &AgentsSettings::default().known {
            assert!(profile.title_working.is_empty() && profile.title_idle.is_empty() && profile.title_blocked.is_empty());
        }
    }

    #[test]
    fn heuristics_are_the_fallback_and_osc_7501_overrides_them() {
        let origin = Instant::now();
        let settings = agents_settings_with_titles();
        let mut vt = Vt::new(5, 10, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed_at(b"\x1b]9;4;1\x07", origin);
        assert_eq!(effective_agent_status_at(&vt, origin), (AgentStatus::Idle, None));
        vt.set_heuristic_profile(heuristic_profile_for(&settings, Some(&detected("claude"))));
        vt.feed_at(b"\x1b]9;4;1\x07", origin);
        assert_eq!(effective_agent_status_at(&vt, origin), (AgentStatus::Working, Some(AgentStatusSource::Heuristic)));
        vt.feed_at(b"\x1b]7501;state=blocked\x07", origin);
        assert_eq!(effective_agent_status_at(&vt, origin), (AgentStatus::Blocked, Some(AgentStatusSource::Osc7501)));
        assert_eq!(AgentStatusSource::Heuristic.label(), "heuristic");
    }

    #[test]
    fn a_heuristic_without_a_detected_agent_stays_idle() {
        let origin = Instant::now();
        let mut vt = Vt::new(5, 10, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.set_heuristic_profile(heuristic_profile_for(&AgentsSettings::default(), None));
        vt.feed_at(&[b'x'; 2000], origin);
        assert_eq!(effective_agent_status_at(&vt, origin), (AgentStatus::Idle, None));
    }

    #[cfg(unix)]
    #[test]
    fn a_real_foreground_agent_is_detected_listed_and_cleared_when_it_ends() {
        use crate::test_support::{test_app, test_timeout, wait_until};
        let mut app = test_app("agent_detect_live");
        let bin_dir = app.dir().path().to_path_buf();
        let fake_claude = bin_dir.join("claude");
        std::os::unix::fs::symlink("/bin/bash", &fake_claude).unwrap();
        let pane_id = app.tabs[0].focused;
        let settings = app.config.agents.clone();
        app.panes
            .get_mut(&pane_id)
            .unwrap()
            .queue_write(format!("{} -c 'sleep 30; true'\n", fake_claude.display()).as_bytes());
        let mut tick = 0u32;
        let origin = Instant::now();
        let detected = wait_until(test_timeout(), || {
            tick += 1;
            let pane = app.panes.get_mut(&pane_id).unwrap();
            pane.drain_output();
            pane.flush_pending_write();
            pane.refresh_agent(&settings, origin + DETECT_INTERVAL * tick);
            pane.agent().is_some()
        });
        assert!(detected, "the fake claude was never detected");
        assert_eq!(app.panes[&pane_id].agent().unwrap().id, "claude");
        app.panes.get_mut(&pane_id).unwrap().vt.feed(b"\x1b]7501;state=working\x07");
        let listed = app.control_list_panes(0);
        assert_eq!(listed["result"]["panes"][0]["agent"], "claude");
        assert_eq!(listed["result"]["panes"][0]["agent_status"], "working");
        assert_eq!(listed["result"]["panes"][0]["agent_status_source"], "osc7501");
        let snapshots = app.agent_snapshots();
        assert_eq!(snapshots[0].agent_label.as_deref(), Some("Claude Code"));
        let pgid = app.panes[&pane_id].pty.foreground_pgid().expect("a foreground group");
        let _ = monkeyshell_platform::process::kill_process_group(pgid as u32);
        let cleared = wait_until(test_timeout(), || {
            tick += 1;
            let pane = app.panes.get_mut(&pane_id).unwrap();
            pane.drain_output();
            pane.flush_pending_write();
            pane.refresh_agent(&settings, origin + DETECT_INTERVAL * tick);
            pane.agent().is_none()
        });
        assert!(cleared, "the agent was never cleared after the job ended");
        assert_eq!(app.panes[&pane_id].agent_status(), AgentStatus::Idle);
    }

    #[cfg(unix)]
    #[test]
    fn list_panes_reports_no_agent_for_a_plain_shell() {
        let app = crate::test_support::test_app("agent_detect_plain");
        let listed = app.control_list_panes(0);
        assert!(listed["result"]["panes"][0]["agent"].is_null());
        assert!(listed["result"]["panes"][0]["agent_status_source"].is_null());
    }

    #[test]
    fn an_ssh_foreground_job_is_tracked_as_a_remote_session_and_remembered_after_it_ends() {
        let fake = FakeProc::new("remote");
        fake.add(300, "ssh", &["ssh", "-p", "2222", "root@web"], 300);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(300), &settings, &fake.0);
        assert_eq!(tracker.remote().map(|remote| remote.label()), Some("ssh \u{b7} root@web".to_string()));
        assert!(tracker.agent().is_none());
        assert_eq!(tracker.last_ssh(), Some(&["ssh".to_string(), "-p".into(), "2222".into(), "root@web".into()][..]));
        tracker.poll(None, &settings, &fake.0);
        tracker.poll(None, &settings, &fake.0);
        assert!(tracker.remote().is_none());
        assert!(tracker.last_ssh().is_some());
    }

    #[test]
    fn a_docker_exec_session_is_remote_but_a_local_agent_is_not() {
        let fake = FakeProc::new("remote2");
        fake.add(310, "docker", &["docker", "exec", "-it", "web", "bash"], 310);
        fake.add(311, "claude", &["claude"], 311);
        let settings = AgentsSettings::default();
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(310), &settings, &fake.0);
        assert_eq!(tracker.remote().map(|remote| remote.label()), Some("docker \u{b7} web".to_string()));
        tracker.poll(Some(311), &settings, &fake.0);
        assert!(tracker.remote().is_none());
        assert!(tracker.agent().is_some());
    }

    #[test]
    fn detection_off_never_reads_the_remote_session() {
        let fake = FakeProc::new("remote3");
        fake.add(320, "ssh", &["ssh", "h"], 320);
        let settings = AgentsSettings { detect: false, ..AgentsSettings::default() };
        let mut tracker = AgentTracker::default();
        tracker.poll(Some(320), &settings, &fake.0);
        assert!(tracker.remote().is_none());
    }
}
