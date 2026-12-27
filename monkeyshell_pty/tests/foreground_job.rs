#![cfg(target_os = "linux")]
mod common;

use common::{foreground_command_name, sh_pty, wait_until};

#[test]
fn an_idle_shell_has_no_foreground_job_but_a_running_command_does() {
    let mut pty = sh_pty(24, 80);
    let mut buf = [0u8; 4096];

    assert!(
        wait_until(|| {
            let _ = pty.read(&mut buf);
            pty.foreground_pgid() == Some(pty.pid() as i32)
        }),
        "an idle shell owns its own foreground group"
    );
    assert!(!pty.has_foreground_job());

    pty.write(b"sleep 30\n").unwrap();
    assert!(
        wait_until(|| {
            let _ = pty.read(&mut buf);
            foreground_command_name(&pty).as_deref() == Some("sleep")
        }),
        "a running `sleep` should own the foreground group"
    );
    assert!(pty.has_foreground_job());
    assert_ne!(pty.foreground_pgid(), Some(pty.pid() as i32));

    let pgid = pty.foreground_pgid().expect("a foreground group");
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    }
    assert!(
        wait_until(|| {
            let _ = pty.read(&mut buf);
            !pty.has_foreground_job()
        }),
        "after the job is killed the shell is back to idle"
    );
}
