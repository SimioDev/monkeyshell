#![cfg(unix)]
use std::ffi::OsString;
use std::time::{Duration, Instant};

use monkeyshell_pty::{Pty, SpawnSpec};

fn process_exists(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

fn wait_until_gone(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !process_exists(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    !process_exists(pid)
}

#[test]
fn dropping_a_pty_reaps_its_child_instead_of_leaving_a_zombie() {
    let spec = SpawnSpec::new("/bin/sleep", vec![OsString::from("sleep"), OsString::from("60")]);
    let pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let pid = pty.pid();
    assert!(process_exists(pid));
    drop(pty);
    assert!(
        wait_until_gone(pid, Duration::from_secs(30)),
        "child {pid} is still present after the Pty was dropped (zombie leak)"
    );
}

#[test]
fn dropping_a_pty_whose_child_already_exited_does_not_hang_or_double_reap() {
    let spec = SpawnSpec::new("/bin/true", vec![OsString::from("true")]);
    let mut pty = Pty::spawn_spec(24, 80, &spec).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while pty.try_wait().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let pid = pty.pid();
    drop(pty);
    assert!(wait_until_gone(pid, Duration::from_secs(30)));
}
