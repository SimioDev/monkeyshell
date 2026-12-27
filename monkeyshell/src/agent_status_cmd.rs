use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

const STATES: &[&str] = &["idle", "working", "done", "blocked", "error", "clear"];
const KINDS: &[&str] = &["permission", "question", "auth"];
const MSG_MAX_BYTES: usize = 512;
const APP_MAX_BYTES: usize = 128;
const ANCESTOR_MAX_DEPTH: usize = 32;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct AgentStatusPlan {
    pub(crate) sequence: Vec<u8>,
    pub(crate) stdout: String,
    pub(crate) tty: Option<PathBuf>,
}

fn clean_app(app: &str) -> String {
    app.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        .take(APP_MAX_BYTES)
        .collect()
}

fn clean_msg(msg: &str) -> String {
    let mut out = String::new();
    for c in msg.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > MSG_MAX_BYTES {
            break;
        }
        out.push(c);
    }
    out
}

pub(crate) fn build_sequence(state: &str, kind: Option<&str>, app: Option<&str>, msg: Option<&str>) -> Vec<u8> {
    let state = state.to_ascii_lowercase();
    if !STATES.contains(&state.as_str()) {
        return Vec::new();
    }
    let mut payload = format!("state={state}");
    if state == "blocked"
        && let Some(kind) = kind.map(str::to_ascii_lowercase).filter(|kind| KINDS.contains(&kind.as_str()))
    {
        payload.push_str(&format!(":kind={kind}"));
    }
    if let Some(app) = app.map(clean_app).filter(|app| !app.is_empty()) {
        payload.push_str(&format!(":app={app}"));
    }
    if let Some(msg) = msg.map(clean_msg).filter(|msg| !msg.is_empty()) {
        payload.push_str(&format!(":msg={}", BASE64.encode(msg)));
    }
    let mut sequence = b"\x1b]7501;".to_vec();
    sequence.extend_from_slice(payload.as_bytes());
    sequence.push(0x07);
    sequence
}

pub(crate) fn wrap_tmux(sequence: &[u8]) -> Vec<u8> {
    let mut wrapped = b"\x1bPtmux;".to_vec();
    for &byte in sequence {
        if byte == 0x1b {
            wrapped.push(0x1b);
        }
        wrapped.push(byte);
    }
    wrapped.extend_from_slice(b"\x1b\\");
    wrapped
}

fn parent_pid(proc_root: &Path, pid: i32) -> Option<i32> {
    let stat = fs::read_to_string(proc_root.join(pid.to_string()).join("stat")).ok()?;
    let after_comm = &stat[stat.rfind(')')? + 1..];
    after_comm.split_whitespace().nth(1)?.parse().ok()
}

pub(crate) fn find_ancestor_tty(proc_root: &Path, start_pid: i32) -> Option<PathBuf> {
    let mut pid = start_pid;
    for _ in 0..ANCESTOR_MAX_DEPTH {
        if pid <= 0 {
            return None;
        }
        for fd in 0..=2 {
            let link = proc_root.join(pid.to_string()).join("fd").join(fd.to_string());
            if let Ok(target) = fs::read_link(&link)
                && target.starts_with("/dev/pts/")
            {
                return Some(target);
            }
        }
        pid = parent_pid(proc_root, pid).filter(|parent| *parent != pid)?;
    }
    None
}

pub(crate) fn plan_agent_status(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> AgentStatusPlan {
    let mut state: Option<&str> = None;
    let mut kind = None;
    let mut app = None;
    let mut msg = None;
    let mut tty = None;
    let mut json_ok = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let value = |iter: &mut std::slice::Iter<String>| inline.clone().or_else(|| iter.next().cloned());
        match flag {
            "--json-ok" => json_ok = true,
            "--kind" => kind = value(&mut iter),
            "--app" => app = value(&mut iter),
            "--msg" => msg = value(&mut iter),
            "--tty" => tty = value(&mut iter).map(PathBuf::from),
            other if !other.starts_with("--") && state.is_none() => state = Some(other),
            _ => {}
        }
    }
    let stdout = if json_ok { "{}".to_string() } else { String::new() };
    if env("MONKEYSHELL_ASK").is_some_and(|value| value == "1") {
        return AgentStatusPlan { stdout, ..AgentStatusPlan::default() };
    }
    let mut sequence = state
        .map(|state| build_sequence(state, kind.as_deref(), app.as_deref(), msg.as_deref()))
        .unwrap_or_default();
    if !sequence.is_empty() && env("TMUX").is_some_and(|value| !value.is_empty()) {
        sequence = wrap_tmux(&sequence);
    }
    AgentStatusPlan { sequence, stdout, tty }
}

fn write_to(path: &Path, bytes: &[u8]) -> bool {
    fs::OpenOptions::new().write(true).open(path).and_then(|mut file| file.write_all(bytes)).is_ok()
}

pub(crate) fn deliver(plan: &AgentStatusPlan, proc_root: &Path, start_pid: i32) -> bool {
    if plan.sequence.is_empty() {
        return false;
    }
    if let Some(tty) = &plan.tty {
        return write_to(tty, &plan.sequence);
    }
    if write_to(Path::new("/dev/tty"), &plan.sequence) {
        return true;
    }
    find_ancestor_tty(proc_root, start_pid).is_some_and(|tty| write_to(&tty, &plan.sequence))
}

fn own_parent_pid() -> i32 {
    parent_pid(monkeyshell_platform::process::proc_root(), std::process::id() as i32).unwrap_or(0)
}

pub(crate) fn run(args: &[String]) {
    let plan = plan_agent_status(args, &|key| std::env::var(key).ok());
    deliver(&plan, monkeyshell_platform::process::proc_root(), own_parent_pid());
    if !plan.stdout.is_empty() {
        println!("{}", plan.stdout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_vt::{AgentKind, AgentStatus, Rgb, Vt};
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn vt() -> Vt {
        Vt::new(5, 20, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 })
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("monkeyshell_agent_status_{tag}_{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_sequence_is_exact_for_every_state() {
        assert_eq!(build_sequence("working", None, None, None), b"\x1b]7501;state=working\x07");
        assert_eq!(build_sequence("DONE", None, None, None), b"\x1b]7501;state=done\x07");
        assert_eq!(build_sequence("clear", None, None, None), b"\x1b]7501;state=clear\x07");
        assert_eq!(
            build_sequence("blocked", Some("permission"), Some("codex"), None),
            b"\x1b]7501;state=blocked:kind=permission:app=codex\x07"
        );
    }

    #[test]
    fn kind_only_rides_with_blocked_and_must_be_known() {
        assert_eq!(build_sequence("done", Some("permission"), None, None), b"\x1b]7501;state=done\x07");
        assert_eq!(build_sequence("blocked", Some("nonsense"), None, None), b"\x1b]7501;state=blocked\x07");
    }

    #[cfg(unix)]
    #[test]
    fn an_invalid_state_builds_nothing() {
        assert!(build_sequence("sleeping", None, None, None).is_empty());
        assert!(build_sequence("", None, None, None).is_empty());
    }

    #[test]
    fn msg_is_sanitised_capped_and_base64_encoded() {
        let sequence = build_sequence("done", None, None, Some("hi\x1b]0;x\x07\nthere"));
        assert_eq!(sequence, format!("\x1b]7501;state=done:msg={}\x07", BASE64.encode("hi]0;xthere")).into_bytes());
        let long = "é".repeat(600);
        let sequence = String::from_utf8(build_sequence("done", None, None, Some(&long))).unwrap();
        let encoded = sequence.split("msg=").nth(1).unwrap().trim_end_matches('\x07');
        let decoded = BASE64.decode(encoded).unwrap();
        assert!(decoded.len() <= MSG_MAX_BYTES);
        assert!(String::from_utf8(decoded).is_ok());
        assert_eq!(build_sequence("done", None, None, Some("\x07\x1b")), b"\x1b]7501;state=done\x07");
    }

    #[test]
    fn app_drops_separators_and_controls() {
        assert_eq!(
            build_sequence("done", None, Some("a:b=c\x07 d"), None),
            b"\x1b]7501;state=done:app=abcd\x07"
        );
        assert_eq!(build_sequence("done", None, Some(":="), None), b"\x1b]7501;state=done\x07");
    }

    #[test]
    fn tmux_wrapping_doubles_every_escape() {
        assert_eq!(wrap_tmux(b"\x1b]7501;state=done\x07"), b"\x1bPtmux;\x1b\x1b]7501;state=done\x07\x1b\\");
    }

    #[cfg(unix)]
    #[test]
    fn the_plan_wraps_for_tmux_only_when_tmux_is_set() {
        let tmux = |key: &str| (key == "TMUX").then(|| "/tmp/tmux-1000/default,1,0".to_string());
        let plan = plan_agent_status(&args(&["done"]), &tmux);
        assert!(plan.sequence.starts_with(b"\x1bPtmux;"));
        let plan = plan_agent_status(&args(&["done"]), &no_env);
        assert_eq!(plan.sequence, b"\x1b]7501;state=done\x07");
    }

    #[test]
    fn monkeyshell_ask_silences_the_sequence_but_keeps_the_json_contract() {
        let ask = |key: &str| (key == "MONKEYSHELL_ASK").then(|| "1".to_string());
        let plan = plan_agent_status(&args(&["working"]), &ask);
        assert!(plan.sequence.is_empty());
        assert_eq!(plan.stdout, "");
        let plan = plan_agent_status(&args(&["working", "--json-ok"]), &ask);
        assert!(plan.sequence.is_empty());
        assert_eq!(plan.stdout, "{}");
        let other = |key: &str| (key == "MONKEYSHELL_ASK").then(|| "0".to_string());
        assert!(!plan_agent_status(&args(&["working"]), &other).sequence.is_empty());
    }

    #[test]
    fn flags_parse_in_any_order_and_forms() {
        let plan = plan_agent_status(
            &args(&["--app", "codex", "blocked", "--kind=question", "--json-ok", "--tty", "/dev/null", "{\"type\":\"x\"}"]),
            &no_env,
        );
        assert_eq!(plan.sequence, b"\x1b]7501;state=blocked:kind=question:app=codex\x07");
        assert_eq!(plan.stdout, "{}");
        assert_eq!(plan.tty, Some(PathBuf::from("/dev/null")));
    }

    #[test]
    fn missing_or_invalid_input_never_panics_and_plans_nothing() {
        for list in [&[][..], &["--kind"][..], &["bogus"][..], &["--msg"][..], &["--tty"][..], &["\u{0}"][..]] {
            let plan = plan_agent_status(&args(list), &no_env);
            assert!(plan.sequence.is_empty());
        }
    }

    #[test]
    fn delivery_to_an_explicit_tty_writes_the_sequence() {
        let dir = scratch("deliver");
        let target = dir.join("tty");
        fs::write(&target, b"").unwrap();
        let plan = plan_agent_status(&args(&["done", "--tty", target.to_str().unwrap()]), &no_env);
        assert!(deliver(&plan, &dir, 1));
        assert_eq!(fs::read(&target).unwrap(), b"\x1b]7501;state=done\x07");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn delivery_to_an_unwritable_destination_is_silent() {
        let plan = plan_agent_status(&args(&["done", "--tty", "/nonexistent/dir/tty"]), &no_env);
        assert!(!deliver(&plan, Path::new("/nonexistent"), 1));
        let empty = plan_agent_status(&args(&["bogus"]), &no_env);
        assert!(!deliver(&empty, Path::new("/nonexistent"), 1));
    }

    #[cfg(unix)]
    #[test]
    fn the_ancestor_tty_is_found_by_walking_parents() {
        let dir = scratch("ancestor");
        let add = |pid: i32, ppid: i32, fds: &[(i32, &str)]| {
            let base = dir.join(pid.to_string());
            fs::create_dir_all(base.join("fd")).unwrap();
            fs::write(base.join("stat"), format!("{pid} (x y) S {ppid} {pid} {pid} 0 -1")).unwrap();
            for (fd, target) in fds {
                symlink(target, base.join("fd").join(fd.to_string())).unwrap();
            }
        };
        add(100, 90, &[(0, "pipe:[1]"), (1, "pipe:[2]"), (2, "/dev/null")]);
        add(90, 80, &[(0, "socket:[3]")]);
        add(80, 1, &[(1, "/dev/pts/7")]);
        assert_eq!(find_ancestor_tty(&dir, 100), Some(PathBuf::from("/dev/pts/7")));
        assert_eq!(find_ancestor_tty(&dir, 80), Some(PathBuf::from("/dev/pts/7")));
        add(50, 51, &[]);
        add(51, 50, &[]);
        assert_eq!(find_ancestor_tty(&dir, 50), None);
        assert_eq!(find_ancestor_tty(&dir, 999), None);
        assert_eq!(find_ancestor_tty(&dir, 0), None);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn every_generated_state_round_trips_through_the_vt() {
        for (state, expected) in [
            ("idle", AgentStatus::Idle),
            ("working", AgentStatus::Working),
            ("done", AgentStatus::Done),
            ("blocked", AgentStatus::Blocked),
            ("error", AgentStatus::Error),
        ] {
            let mut vt = vt();
            vt.feed(&build_sequence(state, None, Some("codex"), Some("hello")));
            assert_eq!(vt.agent_status(), expected, "{state}");
            assert!(vt.agent_report_received());
        }
        let mut vt = vt();
        vt.feed(&build_sequence("blocked", Some("permission"), Some("codex"), Some("msg")));
        let report = vt.agent_report();
        assert_eq!(report.kind, Some(AgentKind::Permission));
        assert_eq!(report.app.as_deref(), Some("codex"));
        vt.feed(&build_sequence("clear", None, None, None));
        assert!(!vt.agent_report_received());
    }
}
