use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use monkeyshell_pty::{Pty, SpawnSpec, shell_spec};

fn read_until(pty: &mut Pty, marker: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline && !String::from_utf8_lossy(&out).contains(marker) {
        if let Ok(n) = pty.read(&mut buf) {
            out.extend_from_slice(&buf[..n]);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn wait_exit(pty: &mut Pty) -> Option<i32> {
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        let _ = pty.read(&mut buf);
        if let Some(status) = pty.try_wait() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

#[test]
fn a_custom_shell_is_launched_instead_of_the_environment_shell() {
    let spec = shell_spec("/bin/sh", false, "");
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    pty.write(b"echo custom-shell-$0-$((20+1))\n").unwrap();
    let out = read_until(&mut pty, "custom-shell-/bin/sh-21");
    assert!(out.contains("custom-shell-/bin/sh-21"), "{out}");
}

#[test]
fn a_login_shell_sees_a_dash_prefixed_argv0() {
    let spec = shell_spec("/bin/sh", true, "");
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    pty.write(b"echo login-argv0-$0-end\n").unwrap();
    let out = read_until(&mut pty, "login-argv0--sh-end");
    assert!(out.contains("login-argv0--sh-end"), "{out}");
}

#[test]
fn a_command_runs_through_the_shell_prints_and_exits_with_its_status() {
    let spec = shell_spec("/bin/sh", false, "echo cmd-output-$((6*7)); exit 3");
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let out = read_until(&mut pty, "cmd-output-42");
    assert!(out.contains("cmd-output-42"), "{out}");
    assert_eq!(wait_exit(&mut pty), Some(3));
}

#[test]
fn a_command_is_never_interpolated_by_the_terminal() {
    let spec = shell_spec("/bin/sh", false, "printf '%s' '$HOME;$(x)'; echo");
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let out = read_until(&mut pty, "$HOME;$(x)");
    assert!(out.contains("$HOME;$(x)"), "{out}");
}

#[test]
fn a_missing_working_directory_falls_back_without_failing() {
    let spec = shell_spec("/bin/sh", false, "echo cwd-fallback-ok").with_cwd(Some(PathBuf::from("/no/such/dir/monkeyshell")));
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let out = read_until(&mut pty, "cwd-fallback-ok");
    assert!(out.contains("cwd-fallback-ok"), "{out}");
}

#[test]
fn a_missing_shell_fails_in_a_controlled_way() {
    let spec = shell_spec("/definitely/not/a/shell", false, "");
    let err = Pty::spawn_spec(24, 80, &spec).err().expect("must fail");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(err.to_string().contains("/definitely/not/a/shell"));
}

#[test]
fn a_non_executable_file_is_rejected_before_forking() {
    let spec = SpawnSpec::new("/etc/passwd", vec![OsString::from("passwd")]);
    assert!(Pty::spawn_spec(24, 80, &spec).is_err());
}

#[test]
fn extra_environment_reaches_the_child_but_term_stays_sanitised() {
    let spec = shell_spec("/bin/sh", false, "echo env-$MONKEY_X-$TERM")
        .with_env(vec![
            (OsString::from("MONKEY_X"), OsString::from("banana")),
            (OsString::from("TERM"), OsString::from("dumb")),
        ]);
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let out = read_until(&mut pty, "env-banana-xterm-256color");
    assert!(out.contains("env-banana-xterm-256color"), "{out}");
}

#[test]
fn an_empty_command_with_a_nonexistent_shell_name_on_path_is_not_found() {
    let spec = SpawnSpec::new("no-such-binary-monkeyshell", vec![OsString::from("x")]);
    assert_eq!(Pty::spawn_spec(24, 80, &spec).err().unwrap().kind(), std::io::ErrorKind::NotFound);
}
