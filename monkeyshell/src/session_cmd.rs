use std::io::Write;
use std::path::Path;

use monkeyshell_ui::{tr, tr_args};

use crate::cli::SessionCommand;
use crate::session_state;

pub(crate) fn run(command: SessionCommand, path: Option<&Path>) -> i32 {
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    execute(command, path, &mut stdout.lock(), &mut stderr.lock())
}

pub(crate) fn execute(command: SessionCommand, path: Option<&Path>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match command {
        SessionCommand::Hosts => return hosts(out),
        SessionCommand::StopHosts => return stop_hosts(out),
        _ => {}
    }
    let Some(path) = path else {
        let _ = writeln!(err, "monkeyshell: {}", tr("session.no_state_dir"));
        return 1;
    };
    match command {
        SessionCommand::Show { json } => show(path, json, out, err),
        SessionCommand::Clear => clear(path, out, err),
        SessionCommand::Hosts | SessionCommand::StopHosts => 0,
    }
}

#[cfg(unix)]
fn hosts(out: &mut dyn Write) -> i32 {
    let found = monkeyshell_host::list_hosts();
    if found.is_empty() {
        let _ = writeln!(out, "{}", tr("session.hosts_none"));
        return 0;
    }
    let _ = writeln!(out, "{}", tr_args("session.hosts_count", &[("count", &found.len().to_string())]));
    for host in found {
        let _ = writeln!(out, "  {}", host.socket.display());
    }
    0
}

#[cfg(unix)]
fn stop_hosts(out: &mut dyn Write) -> i32 {
    let mut stopped = 0usize;
    for host in monkeyshell_host::list_hosts() {
        if let Ok(pty) = monkeyshell_pty::Pty::attach(&host.socket, 24, 80) {
            drop(pty);
            stopped += 1;
        }
    }
    let _ = writeln!(out, "{}", tr_args("session.hosts_stopped", &[("count", &stopped.to_string())]));
    0
}

#[cfg(not(unix))]
fn hosts(out: &mut dyn Write) -> i32 {
    let _ = writeln!(out, "{}", tr("session.hosts_none"));
    0
}

#[cfg(not(unix))]
fn stop_hosts(out: &mut dyn Write) -> i32 {
    let _ = writeln!(out, "{}", tr_args("session.hosts_stopped", &[("count", "0")]));
    0
}

fn show(path: &Path, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match session_state::read(path) {
        Ok(session) if json => match session_state::encode(&session) {
            Ok(bytes) => {
                let _ = out.write_all(&bytes);
                let _ = writeln!(out);
                0
            }
            Err(reason) => {
                let _ = writeln!(err, "monkeyshell: {}", tr(reason.key()));
                1
            }
        },
        Ok(session) => {
            let _ = writeln!(out, "{}", tr_args("session.show_path", &[("path", &path.display().to_string())]));
            for line in session_state::describe(&session) {
                let _ = writeln!(out, "{line}");
            }
            0
        }
        Err(session_state::Reason::Missing) => {
            let _ = writeln!(out, "{}", tr("session.show_none"));
            1
        }
        Err(reason) => {
            let _ = writeln!(err, "monkeyshell: {}", tr(reason.key()));
            1
        }
    }
}

fn clear(path: &Path, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match session_state::clear(path) {
        Ok(true) => {
            let _ = writeln!(out, "{}", tr("session.cleared"));
            0
        }
        Ok(false) => {
            let _ = writeln!(out, "{}", tr("session.clear_none"));
            0
        }
        Err(error) => {
            let _ = writeln!(err, "monkeyshell: {}", tr_args("session.clear_failed", &[("error", &error.to_string())]));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::PaneId;
    use crate::session::Tab;

    fn run_capture(command: SessionCommand, path: Option<&Path>) -> (i32, String, String) {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = execute(command, path, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn write_sample(path: &Path) {
        let tabs = vec![Tab::single_pane("1", PaneId::new(0))];
        let session = session_state::capture(&tabs, 0, &|_| Some("/work".to_string()), &|_| None, &|_| false);
        session_state::write(path, &session).unwrap();
    }

    #[test]
    fn show_lists_the_tabs_and_directories_and_clear_removes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let (code, out, _) = run_capture(SessionCommand::Show { json: false }, Some(&path));
        assert_eq!(code, 1);
        assert!(out.contains(&tr("session.show_none").to_string()));

        write_sample(&path);
        let (code, out, _) = run_capture(SessionCommand::Show { json: false }, Some(&path));
        assert_eq!(code, 0);
        assert!(out.contains("/work") && out.contains(path.to_str().unwrap()));

        let (code, out, _) = run_capture(SessionCommand::Show { json: true }, Some(&path));
        assert_eq!(code, 0);
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["version"], 1);

        let (code, out, _) = run_capture(SessionCommand::Clear, Some(&path));
        assert_eq!((code, out.trim()), (0, tr("session.cleared")));
        assert!(!path.exists());
        let (code, out, _) = run_capture(SessionCommand::Clear, Some(&path));
        assert_eq!((code, out.trim()), (0, tr("session.clear_none")));
    }

    #[test]
    fn show_reports_a_damaged_file_on_stderr_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        std::fs::write(&path, b"{ broken").unwrap();
        let (code, out, err) = run_capture(SessionCommand::Show { json: false }, Some(&path));
        assert_eq!(code, 1);
        assert!(out.is_empty());
        assert!(err.contains(tr("session.problem.corrupt")));
        assert!(path.exists());
    }

    #[test]
    fn without_a_state_directory_both_commands_fail_cleanly() {
        for command in [SessionCommand::Show { json: false }, SessionCommand::Clear] {
            let (code, _, err) = run_capture(command, None);
            assert_eq!(code, 1);
            assert!(err.contains(tr("session.no_state_dir")));
        }
    }
}
