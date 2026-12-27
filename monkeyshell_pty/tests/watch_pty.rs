#![cfg(unix)]
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{sh_pty, wait_until};
use monkeyshell_pty::PtyWatch;

#[test]
fn output_from_a_real_shell_wakes_the_watcher() {
    let mut pty = sh_pty(24, 80);
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let watch = PtyWatch::spawn(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    watch.set_fds(vec![pty.raw_fd()]);
    let mut buf = [0u8; 4096];
    while pty.read(&mut buf).is_ok_and(|n| n > 0) {}
    watch.drained();
    let before = count.load(Ordering::SeqCst);
    pty.write(b"echo watch-ok-$((1+1))\n").unwrap();
    assert!(wait_until(|| count.load(Ordering::SeqCst) > before), "the watcher never fired");
    std::thread::sleep(Duration::from_millis(20));
    watch.drained();
}

#[test]
fn a_child_that_exits_wakes_the_watcher() {
    let mut pty = sh_pty(24, 80);
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let watch = PtyWatch::spawn(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    watch.set_fds(vec![pty.raw_fd()]);
    pty.write(b"exit 0\n").unwrap();
    assert!(wait_until(|| count.load(Ordering::SeqCst) > 0));
}
