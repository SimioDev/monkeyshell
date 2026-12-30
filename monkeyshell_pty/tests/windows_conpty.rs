#![cfg(windows)]

use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use monkeyshell_pty::{Pty, PtyWatch, SpawnSpec, resolve_shell, shell_spec};

const DEADLINE: Duration = Duration::from_secs(60);

fn argv(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn spec(program: &str, args: &[&str]) -> SpawnSpec {
    let mut all = vec![program];
    all.extend_from_slice(args);
    SpawnSpec::new(program, argv(&all))
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + DEADLINE;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    condition()
}

const CURSOR_QUERY: &[u8] = b"\x1b[6n";
const CURSOR_REPLY: &[u8] = b"\x1b[1;1R";

fn pump(pty: &mut Pty, out: &mut Vec<u8>) {
    let mut buf = [0u8; 4096];
    if let Ok(n) = pty.read(&mut buf)
        && n > 0
    {
        let before = out.len();
        out.extend_from_slice(&buf[..n]);
        let from = before.saturating_sub(CURSOR_QUERY.len() - 1);
        let queries = out[from..].windows(CURSOR_QUERY.len()).filter(|w| *w == CURSOR_QUERY).count();
        for _ in 0..queries {
            let _ = pty.write(CURSOR_REPLY);
        }
    }
}

fn read_until(pty: &mut Pty, marker: &str) -> (bool, String) {
    let mut out = Vec::new();
    let seen = wait_until(|| {
        pump(pty, &mut out);
        String::from_utf8_lossy(&out).contains(marker)
    });
    (seen, String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn cmd_runs_a_command_through_conpty() {
    let mut pty = Pty::spawn_spec(24, 80, &spec("cmd.exe", &["/d", "/c", "echo monkeyshell-ok"])).unwrap();
    let (seen, out) = read_until(&mut pty, "monkeyshell-ok");
    assert!(seen, "output was: {out:?}");
}

#[test]
fn powershell_runs_a_command_through_conpty() {
    let mut pty = Pty::spawn_spec(
        24,
        80,
        &spec("powershell.exe", &["-NoProfile", "-Command", "Write-Output monkeyshell-ps-ok"]),
    )
    .unwrap();
    let (seen, out) = read_until(&mut pty, "monkeyshell-ps-ok");
    assert!(seen, "output was: {out:?}");
}

#[test]
fn an_interactive_cmd_accepts_input_and_reports_its_exit_code() {
    let mut pty = Pty::spawn_spec(24, 80, &spec("cmd.exe", &["/d", "/q"])).unwrap();
    let mut pending: &[u8] = b"echo monkeyshell-typed\r\n";
    let mut out = Vec::new();
    assert!(wait_until(|| {
        if !pending.is_empty() {
            let n = pty.write(pending).unwrap();
            pending = &pending[n..];
        }
        pump(&mut pty, &mut out);
        String::from_utf8_lossy(&out).contains("monkeyshell-typed")
    }));
    pty.write(b"exit 3\r\n").unwrap();
    let mut status = None;
    let mut sink = Vec::new();
    assert!(wait_until(|| {
        pump(&mut pty, &mut sink);
        status = pty.try_wait();
        status.is_some()
    }));
    assert_eq!(status.unwrap().code(), Some(3));
}

#[test]
fn resizing_reaches_the_console_of_the_child() {
    let script = "Start-Sleep -Seconds 3; Write-Output ('size=' + $Host.UI.RawUI.WindowSize.Width + 'x' + $Host.UI.RawUI.WindowSize.Height)";
    let mut pty = Pty::spawn_spec(24, 80, &spec("powershell.exe", &["-NoProfile", "-Command", script])).unwrap();
    pty.resize(30, 100);
    let (seen, out) = read_until(&mut pty, "size=100x30");
    assert!(seen, "output was: {out:?}");
}

#[test]
fn dropping_the_pty_terminates_the_whole_process_tree() {
    let script = "$p = Start-Process -PassThru -WindowStyle Hidden ping -ArgumentList '-n','120','127.0.0.1'; \
                  Write-Output ('child=' + $p.Id + '=end'); Start-Sleep -Seconds 120";
    let mut pty = Pty::spawn_spec(24, 80, &spec("powershell.exe", &["-NoProfile", "-Command", script])).unwrap();
    let (seen, out) = read_until(&mut pty, "=end");
    assert!(seen, "output was: {out:?}");
    let pid: u32 = out
        .split("child=")
        .nth(1)
        .and_then(|rest| rest.split('=').next())
        .and_then(|digits| digits.trim().parse().ok())
        .unwrap_or_else(|| panic!("no child pid in {out:?}"));
    assert!(process_alive(pid), "the grandchild should be running before the drop");
    drop(pty);
    assert!(wait_until(|| !process_alive(pid)), "the grandchild {pid} survived the drop");
}

fn process_alive(pid: u32) -> bool {
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&pid.to_string())
}

#[test]
fn the_default_shell_starts_with_the_integration_marks() {
    let shell = resolve_shell("", std::env::var("COMSPEC").ok().as_deref());
    let mut pty = Pty::spawn_spec(24, 80, &shell_spec(&shell, false, "")).unwrap();
    let lower = shell.to_ascii_lowercase();
    let mut markers = vec!["]133;A"];
    if lower.contains("powershell") || lower.contains("pwsh") {
        markers.push("]7;file:///");
    }
    let mut out = Vec::new();
    let seen = wait_until(|| {
        pump(&mut pty, &mut out);
        let text = String::from_utf8_lossy(&out);
        markers.iter().all(|marker| text.contains(marker))
    });
    assert!(seen, "shell {shell}: expected {markers:?} in {:?}", String::from_utf8_lossy(&out));
}

#[test]
fn output_from_a_child_wakes_the_watcher() {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let watch = PtyWatch::spawn(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    let mut pty = Pty::spawn_spec(24, 80, &spec("cmd.exe", &["/d", "/c", "echo watch-ok"])).unwrap();
    watch.set_fds(vec![pty.raw_fd()]);
    assert!(wait_until(|| count.load(Ordering::SeqCst) > 0), "the watcher never fired");
    let mut sink = Vec::new();
    for _ in 0..50 {
        pump(&mut pty, &mut sink);
    }
    watch.drained();
}

#[test]
fn a_missing_program_is_reported_as_not_found() {
    let err = Pty::spawn_spec(24, 80, &spec("definitely-not-a-real-program-xyz", &[])).err().unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn a_nonexistent_working_directory_falls_back_instead_of_failing() {
    let spec = spec("cmd.exe", &["/d", "/c", "echo cwd-fallback-ok"]).with_cwd(Some("Z:\\definitely\\missing".into()));
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let (seen, out) = read_until(&mut pty, "cwd-fallback-ok");
    assert!(seen, "output was: {out:?}");
}
