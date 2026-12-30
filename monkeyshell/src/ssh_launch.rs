use std::ffi::OsString;
use std::path::{Path, PathBuf};

use monkeyshell_config::{ExitAction, SshIssue};
use monkeyshell_pty::SpawnSpec;
use monkeyshell_ui::{tr, tr_args};

use crate::app::App;
use crate::layout::PaneId;
use crate::palette::{PaletteCommand, PaletteEntry};
use crate::remote_session::{display_line, ssh_line_of_group};
use crate::session::PaneLaunch;
use crate::ssh_hosts::{SshEntry, SshLaunch, launch_for, quick_connect, ssh_dir};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReconnectPlan {
    NewTab(Vec<String>),
    TypeLine(Vec<String>),
}

pub(crate) fn run_cli(list: bool, target: Option<&str>, config: &monkeyshell_config::Config) -> Result<Option<SshLaunch>, i32> {
    let entries = crate::ssh_hosts::load_entries(ssh_dir().as_deref(), &config.ssh.hosts);
    if list {
        let text = crate::ssh_hosts::list_text(&entries);
        if !text.is_empty() {
            println!("{text}");
        }
        return Ok(None);
    }
    let Some(target) = target else {
        return Err(2);
    };
    match crate::ssh_hosts::resolve_target(target, &entries) {
        Ok(launch) => Ok(Some(launch)),
        Err(issue) => {
            eprintln!("monkeyshell: {}", tr_args("cli.ssh_invalid", &[("target", target), ("reason", &issue_text(issue))]));
            Err(2)
        }
    }
}

pub(crate) fn apply_to_request(request: &mut crate::cli::LaunchRequest, launch: SshLaunch) {
    request.command = Some(launch.argv.iter().map(OsString::from).collect());
    request.shell_command = None;
    if request.title.is_none() {
        request.title = Some(launch.title);
    }
    request.hold = true;
}

pub(crate) fn issue_text(issue: SshIssue) -> String {
    monkeyshell_ui::i18n::tr_dyn(issue.key(), issue.key())
}

pub(crate) fn ssh_pane_launch(argv: &[String], cwd: Option<PathBuf>) -> PaneLaunch {
    let args: Vec<OsString> = argv.iter().map(OsString::from).collect();
    let program = argv.first().cloned().unwrap_or_else(|| "ssh".to_string());
    PaneLaunch { cwd: cwd.clone(), spec: Some(SpawnSpec::new(program, args).with_cwd(cwd)), exit_action: Some(ExitAction::Hold) }
}

pub(crate) fn is_ssh_launch(launch: &PaneLaunch) -> bool {
    launch
        .spec
        .as_ref()
        .is_some_and(|spec| Path::new(&spec.program).file_name().is_some_and(|name| name == "ssh"))
}

fn entry_label(entry: &SshEntry) -> String {
    let destination = entry.destination();
    if destination == entry.name {
        tr_args("palette.ssh_entry", &[("name", &entry.name)])
    } else {
        tr_args("palette.ssh_entry_detail", &[("name", &entry.name), ("destination", &destination)])
    }
}

impl App {
    pub(crate) fn ssh_entries(&self) -> Vec<SshEntry> {
        crate::ssh_hosts::load_entries(ssh_dir().as_deref(), &self.config.ssh.hosts)
    }

    pub(crate) fn ssh_palette_entries(&self) -> Vec<PaletteEntry> {
        self.ssh_entries()
            .iter()
            .filter_map(|entry| {
                let launch = launch_for(entry).ok()?;
                Some(PaletteEntry { label: entry_label(entry), shortcut: None, command: PaletteCommand::Ssh(launch) })
            })
            .collect()
    }

    pub(crate) fn quick_connect_entry(&self, query: &str) -> Option<PaletteEntry> {
        let query = query.trim();
        if !query.contains(['@', ':']) {
            return None;
        }
        let launch = quick_connect(query).ok()?;
        Some(PaletteEntry {
            label: tr_args("palette.ssh_quick", &[("target", query)]),
            shortcut: None,
            command: PaletteCommand::SshQuick(launch),
        })
    }

    pub(crate) fn sync_quick_connect_entry(&mut self) {
        self.palette_entries.retain(|entry| !matches!(entry.command, PaletteCommand::SshQuick(_)));
        if let Some(entry) = self.quick_connect_entry(&self.palette_query) {
            self.palette_entries.push(entry);
        }
    }

    pub(crate) fn open_ssh(&mut self, launch: &SshLaunch) -> Result<usize, String> {
        let plan = ssh_pane_launch(&launch.argv, self.spawn_cwd());
        self.new_tab_with(&plan, Some(&launch.title)).map_err(|err| {
            tr_args("cli.command_failed", &[("command", "ssh"), ("error", &err.to_string())])
        })
    }

    pub(crate) fn run_ssh_palette_launch(&mut self, launch: &SshLaunch) {
        if let Err(message) = self.open_ssh(launch) {
            self.push_toast(monkeyshell_ui::toast::ToastKind::Error, tr("toast.ssh_failed"), Some(&message), None);
        }
    }

    pub(crate) fn duplicate_ssh_line(&self, pane: PaneId, proc_root: &Path) -> Option<Vec<String>> {
        let pane = self.panes.get(&pane)?;
        ssh_line_of_group(proc_root, pane.pty.foreground_pgid()?)
    }

    pub(crate) fn duplicate_ssh_session_with(&mut self, pane: PaneId, proc_root: &Path) -> Result<usize, String> {
        let line = self.duplicate_ssh_line(pane, proc_root).ok_or_else(|| tr("toast.ssh_not_running").to_string())?;
        let title = crate::remote_session::detect_remote(&crate::agent_detect::ForegroundProc {
            comm: "ssh".into(),
            argv: line.clone(),
        })
        .map(|session| session.target)
        .filter(|target| !target.is_empty())
        .unwrap_or_else(|| "ssh".to_string());
        let cwd = self.panes.get(&pane).and_then(|pane| pane.vt.cwd()).map(PathBuf::from).or_else(|| self.spawn_cwd());
        let plan = ssh_pane_launch(&line, cwd);
        self.new_tab_with(&plan, Some(&title)).map_err(|err| err.to_string())
    }

    pub(crate) fn duplicate_ssh_session(&mut self, pane: PaneId) {
        if let Err(message) = self.duplicate_ssh_session_with(pane, monkeyshell_platform::process::proc_root()) {
            self.push_toast(monkeyshell_ui::toast::ToastKind::Error, tr("toast.ssh_failed"), Some(&message), None);
        }
    }

    pub(crate) fn reconnect_plan(&self, pane: PaneId) -> Option<ReconnectPlan> {
        let pane = self.panes.get(&pane)?;
        if let (Some(code), Some(launch)) = (pane.exit_code, pane.launch.as_ref())
            && code != 0
            && is_ssh_launch(launch)
        {
            let spec = launch.spec.as_ref()?;
            let argv: Vec<String> = spec.argv.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
            return Some(ReconnectPlan::NewTab(argv));
        }
        let line = pane.agent_tracker.last_ssh()?;
        if pane.agent_tracker.remote().is_some() {
            return None;
        }
        let failed = pane.vt.blocks().iter().rev().find(|block| !block.in_progress).and_then(|block| block.exit_code);
        (failed.is_some_and(|code| code != 0)).then(|| ReconnectPlan::TypeLine(line.to_vec()))
    }

    pub(crate) fn reconnect_ssh(&mut self, pane: PaneId) {
        match self.reconnect_plan(pane) {
            Some(ReconnectPlan::NewTab(argv)) => {
                let title = argv.last().cloned().unwrap_or_else(|| "ssh".to_string());
                let plan = ssh_pane_launch(&argv, self.spawn_cwd());
                if let Err(err) = self.new_tab_with(&plan, Some(&title)) {
                    self.push_toast(
                        monkeyshell_ui::toast::ToastKind::Error,
                        tr("toast.ssh_failed"),
                        Some(&err.to_string()),
                        None,
                    );
                }
            }
            Some(ReconnectPlan::TypeLine(argv)) => {
                let line = display_line(&argv);
                if let Some(pane) = self.panes.get_mut(&pane) {
                    pane.queue_write(line.as_bytes());
                }
            }
            None => {}
        }
    }

    pub(crate) fn pane_ssh_menu_actions(&self, pane: PaneId) -> Vec<crate::context_menu::MenuAction> {
        use crate::context_menu::MenuAction;
        let mut actions = Vec::new();
        let Some(live) = self.panes.get(&pane) else {
            return actions;
        };
        if live.agent_tracker.remote().is_some_and(|remote| remote.kind == crate::remote_session::RemoteKind::Ssh) {
            actions.push(MenuAction::DuplicateSshSession);
        }
        if self.reconnect_plan(pane).is_some() {
            actions.push(MenuAction::ReconnectSsh);
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestDir, start_foreground_job, test_app, wait_until, test_timeout};

    fn fake_proc_for(app: &mut crate::test_support::TestApp, argv: &[&str]) -> (TestDir, PaneId) {
        start_foreground_job(app, 0);
        let pane_id = app.tabs[0].focused;
        let pgid = app.panes[&pane_id].pty.foreground_pgid().unwrap();
        let root = TestDir::new("sshproc");
        let entry = root.path().join(pgid.to_string());
        std::fs::create_dir_all(&entry).unwrap();
        let mut cmdline = Vec::new();
        for arg in argv {
            cmdline.extend_from_slice(arg.as_bytes());
            cmdline.push(0);
        }
        std::fs::write(entry.join("cmdline"), cmdline).unwrap();
        (root, pane_id)
    }

    #[test]
    fn the_launch_plan_runs_ssh_without_a_shell_and_holds_on_failure() {
        let plan = ssh_pane_launch(&["ssh".into(), "-p".into(), "22".into(), "--".into(), "h;reboot".into()], None);
        let spec = plan.spec.unwrap();
        assert_eq!(spec.program, "ssh");
        assert_eq!(spec.argv.last().unwrap(), "h;reboot");
        assert_eq!(plan.exit_action, Some(ExitAction::Hold));
    }

    #[cfg(unix)]
    #[test]
    fn a_duplicated_session_opens_a_new_tab_with_the_same_sanitised_line() {
        let mut app = test_app("sshdup");
        let (root, pane) = fake_proc_for(&mut app, &["ssh", "-p", "2222", "root@web.example"]);
        let before = app.tabs.len();
        let index = app.duplicate_ssh_session_with(pane, root.path()).unwrap();
        assert_eq!(app.tabs.len(), before + 1);
        assert_eq!(app.tabs[index].name, "root@web.example");
        let new_pane = app.tabs[index].focused;
        let launch = app.panes[&new_pane].launch.clone().unwrap();
        let spec = launch.spec.unwrap();
        let argv: Vec<String> = spec.argv.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(argv, ["ssh", "-p", "2222", "root@web.example"]);
        assert_eq!(spec.program, "ssh");
    }

    #[cfg(unix)]
    #[test]
    fn duplicating_refuses_when_the_foreground_process_is_not_ssh() {
        let mut app = test_app("sshdupno");
        let (root, pane) = fake_proc_for(&mut app, &["vim", "x"]);
        let before = app.tabs.len();
        assert!(app.duplicate_ssh_session_with(pane, root.path()).is_err());
        assert_eq!(app.tabs.len(), before);
    }

    fn with_ssh_config(text: &str) -> TestDir {
        let dir = TestDir::new("sshcfg");
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(ssh.join("config"), text).unwrap();
        crate::ssh_hosts::TEST_SSH_DIR.with(|slot| *slot.borrow_mut() = Some(ssh));
        dir
    }

    #[cfg(unix)]
    #[test]
    fn the_palette_lists_config_and_saved_hosts_searchable_by_name_host_and_user() {
        let _dir = with_ssh_config("Host prod\n  HostName 10.0.0.5\n  User deploy\nHost *\n  User nobody\n");
        let mut app = test_app("sshpalette");
        app.config.ssh.hosts.push(monkeyshell_config::SshHost::new("staging box", "stage.example"));
        app.open_palette();
        let labels: Vec<String> = app.palette_entries.iter().filter(|entry| matches!(entry.command, PaletteCommand::Ssh(_))).map(|entry| entry.label.clone()).collect();
        assert_eq!(labels.len(), 2, "{labels:?}");
        assert!(labels.iter().any(|label| label.contains("SSH: prod")));
        for query in ["prod", "10.0.0.5", "deploy", "stage.example", "staging"] {
            app.set_palette_query(query);
            let matches = app.palette_matches();
            assert!(
                matches.iter().any(|index| matches!(app.palette_entries[*index].command, PaletteCommand::Ssh(_))),
                "{query}"
            );
        }
        let entries = app.palette_entries.clone();
        let prod = entries.iter().find(|entry| entry.label.contains("SSH: prod")).unwrap();
        let PaletteCommand::Ssh(launch) = &prod.command else { panic!() };
        assert_eq!(launch.argv, ["ssh", "--", "prod"]);
        crate::ssh_hosts::TEST_SSH_DIR.with(|slot| *slot.borrow_mut() = None);
    }

    #[cfg(unix)]
    #[test]
    fn typing_a_destination_adds_a_quick_connect_entry_and_clearing_it_removes_it() {
        let mut app = test_app("sshquickpal");
        app.open_palette();
        app.set_palette_query("deploy@web.example:2222");
        let quick: Vec<&PaletteEntry> = app.palette_entries.iter().filter(|entry| matches!(entry.command, PaletteCommand::SshQuick(_))).collect();
        assert_eq!(quick.len(), 1);
        let PaletteCommand::SshQuick(launch) = &quick[0].command else { panic!() };
        assert_eq!(launch.argv, ["ssh", "-p", "2222", "--", "deploy@web.example"]);
        assert!(app.palette_matches().iter().any(|index| matches!(app.palette_entries[*index].command, PaletteCommand::SshQuick(_))));
        app.set_palette_query("deploy@web.example:2222;reboot");
        assert!(!app.palette_entries.iter().any(|entry| matches!(entry.command, PaletteCommand::SshQuick(_))));
        app.set_palette_query("deploy@");
        app.set_palette_query("");
        assert!(!app.palette_entries.iter().any(|entry| matches!(entry.command, PaletteCommand::SshQuick(_))));
    }

    #[cfg(unix)]
    #[test]
    fn a_hostile_saved_host_is_not_offered_in_the_palette() {
        let mut app = test_app("sshhostile");
        let mut bad = monkeyshell_config::SshHost::new("bad", "ok.example");
        bad.host = "a;b".into();
        app.config.ssh.hosts.push(bad);
        assert!(app.ssh_palette_entries().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_whose_root_process_is_ssh_is_detected_as_a_remote_session() {
        let mut app = test_app("sshroot");
        let spec = SpawnSpec::new("/bin/sleep", vec![OsString::from("ssh"), OsString::from("30")]);
        let launch = PaneLaunch { cwd: None, spec: Some(spec), exit_action: Some(ExitAction::Hold) };
        let index = app.new_tab_with(&launch, Some("root-ssh")).unwrap();
        let pane_id = app.tabs[index].focused;
        let settings = app.config.agents.clone();
        let found = wait_until(test_timeout(), || {
            let pane = app.panes.get_mut(&pane_id).unwrap();
            pane.agent_tracker = Default::default();
            pane.refresh_agent(&settings, std::time::Instant::now());
            pane.agent_tracker.remote().is_some()
        });
        assert!(found);
        let label = app.panes[&pane_id].agent_tracker.remote().unwrap().label();
        assert_eq!(label, "ssh \u{b7} 30");
        let snapshots = app.agent_snapshots();
        assert!(snapshots.iter().any(|snapshot| snapshot.remote.as_deref() == Some("ssh \u{b7} 30")));
    }

    #[cfg(unix)]
    #[test]
    fn a_held_ssh_pane_that_failed_offers_a_reconnect_in_a_new_tab_and_a_clean_one_does_not() {
        let mut app = test_app("sshreconnect");
        let launch = ssh_pane_launch(&["ssh".into(), "-p".into(), "22".into(), "--".into(), "h.example".into()], None);
        let launch = PaneLaunch { spec: launch.spec.map(|spec| SpawnSpec { program: "/usr/bin/true".into(), ..spec }), ..launch };
        let index = app.new_tab_with(&launch, Some("h.example")).unwrap();
        let pane_id = app.tabs[index].focused;
        app.panes.get_mut(&pane_id).unwrap().launch = Some(ssh_pane_launch(&["ssh".into(), "-p".into(), "22".into(), "--".into(), "h.example".into()], None));
        assert_eq!(app.reconnect_plan(pane_id), None);
        app.panes.get_mut(&pane_id).unwrap().exit_code = Some(0);
        assert_eq!(app.reconnect_plan(pane_id), None);
        app.panes.get_mut(&pane_id).unwrap().exit_code = Some(255);
        assert_eq!(
            app.reconnect_plan(pane_id),
            Some(ReconnectPlan::NewTab(vec!["ssh".into(), "-p".into(), "22".into(), "--".into(), "h.example".into()]))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_pane_offers_to_type_the_last_ssh_line_only_after_a_failed_command() {
        let app = test_app("sshreconnect2");
        let pane_id = app.tabs[0].focused;
        assert_eq!(app.reconnect_plan(pane_id), None);
        assert!(app.pane_ssh_menu_actions(pane_id).is_empty());
    }

    #[test]
    fn the_cli_request_carries_the_argv_the_title_and_hold() {
        let mut request = crate::cli::LaunchRequest { shell_command: Some("x".into()), ..Default::default() };
        let launch = quick_connect("me@h.example:2200").unwrap();
        apply_to_request(&mut request, launch);
        let command: Vec<String> = request.command.unwrap().iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(command, ["ssh", "-p", "2200", "--", "me@h.example"]);
        assert_eq!(request.title.as_deref(), Some("me@h.example"));
        assert!(request.hold);
        assert!(request.shell_command.is_none());
    }

    #[test]
    fn a_user_title_wins_over_the_host_name_in_the_cli_request() {
        let mut request = crate::cli::LaunchRequest { title: Some("mine".into()), ..Default::default() };
        apply_to_request(&mut request, quick_connect("h.example").unwrap());
        assert_eq!(request.title.as_deref(), Some("mine"));
    }

    #[test]
    fn the_cli_rejects_a_hostile_target_with_exit_code_2() {
        let config = monkeyshell_config::Config::default();
        assert_eq!(run_cli(false, Some("-oProxyCommand=x@h"), &config).unwrap_err(), 2);
        assert_eq!(run_cli(false, None, &config).unwrap_err(), 2);
        assert!(run_cli(false, Some("u@h.example:22"), &config).unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_quick_connect_entry_only_appears_for_a_user_or_port_form_and_validates() {
        let app = test_app("sshquick");
        assert!(app.quick_connect_entry("deploy@web.example:2222").is_some());
        assert!(app.quick_connect_entry("web.example:22").is_some());
        assert!(app.quick_connect_entry("plainword").is_none());
        assert!(app.quick_connect_entry("a;b@host").is_none());
        assert!(app.quick_connect_entry("-oProxyCommand=x@h").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn open_ssh_target_runs_the_resolved_argv_in_a_titled_tab() {
        let mut app = test_app("sshopen");
        let dir = TestDir::new("sshbin");
        let log = dir.path().join("argv.txt");
        let script = dir.path().join("ssh");
        std::fs::write(&script, format!("#!/bin/sh\nfor a in \"$@\"; do echo \"[$a]\" >> {}; done\nsleep 30\n", log.display())).unwrap();
        #[cfg(unix)]
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let launch = SshLaunch { argv: vec![script.display().to_string(), "-p".into(), "2200".into(), "--".into(), "h".into()], title: "box".into() };
        let index = app.open_ssh(&launch).unwrap();
        assert_eq!(app.tabs[index].name, "box");
        assert!(wait_until(test_timeout(), || std::fs::read_to_string(&log).is_ok_and(|text| text.contains("[h]"))));
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text, "[-p]\n[2200]\n[--]\n[h]\n");
    }
}
