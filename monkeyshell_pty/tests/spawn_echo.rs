#![cfg(unix)]
mod common;

use common::{sh_pty, wait_until};

#[test]
fn spawn_shell_and_run_command() {
    let mut pty = sh_pty(24, 80);
    pty.write(b"echo monkeyshell-ok-$((1+1))\n").unwrap();
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let seen = wait_until(|| {
        if let Ok(n) = pty.read(&mut buf) {
            out.extend_from_slice(&buf[..n]);
        }
        String::from_utf8_lossy(&out).contains("monkeyshell-ok-2")
    });
    assert!(seen, "output was: {}", String::from_utf8_lossy(&out));
}

#[test]
fn try_wait_after_exit_reports_the_status() {
    let mut pty = sh_pty(24, 80);
    pty.write(b"exit 3\n").unwrap();
    let mut status = None;
    let mut buf = [0u8; 4096];
    assert!(wait_until(|| {
        let _ = pty.read(&mut buf);
        status = pty.try_wait();
        status.is_some()
    }));
    assert_eq!(status.unwrap().code(), Some(3));
}
