#![cfg(unix)]

use std::io;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use monkeyshell_host::{HostSpec, run};
use monkeyshell_pty::{Pty, SpawnSpec};
use monkeyshell_vt::{Rgb, Vt};

const DEADLINE: Duration = Duration::from_secs(8);

fn start_host(dir: &Path, script: &str) -> (std::path::PathBuf, JoinHandle<io::Result<()>>) {
    let socket = dir.join("host.sock");
    let spawn = SpawnSpec::new(
        "sh",
        vec!["sh".into(), "-c".into(), script.into()],
    );
    let spec = HostSpec {
        socket: socket.clone(),
        rows: 10,
        cols: 40,
        spawn,
        abandoned_after: monkeyshell_host::DEFAULT_ABANDONED_AFTER,
    };
    let handle = std::thread::spawn(move || run(spec));
    let start = Instant::now();
    while !socket.exists() && start.elapsed() < DEADLINE {
        std::thread::sleep(Duration::from_millis(10));
    }
    (socket, handle)
}

fn new_vt() -> Vt {
    Vt::new(10, 40, Rgb { r: 0xd3, g: 0xd7, b: 0xcf }, Rgb { r: 0, g: 0, b: 0 })
}

fn pump_until(pty: &mut Pty, vt: &mut Vt, needle: &str) -> bool {
    let start = Instant::now();
    let mut buf = [0u8; 8192];
    while start.elapsed() < DEADLINE {
        match pty.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => vt.feed(&buf[..n]),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return vt.recent_text(Some(200)).contains(needle),
        }
        if vt.recent_text(Some(200)).contains(needle) {
            return true;
        }
    }
    false
}

fn write_all(pty: &mut Pty, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let n = pty.write(bytes).unwrap();
        bytes = &bytes[n..];
        if n == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn input_and_output_flow_through_the_host() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, handle) = start_host(dir.path(), "echo ready; exec cat");
    let mut pty = Pty::attach(&socket, 10, 40).unwrap();
    assert!(pty.is_remote());
    let mut vt = new_vt();
    assert!(pump_until(&mut pty, &mut vt, "ready"));
    write_all(&mut pty, b"hello host\n");
    assert!(pump_until(&mut pty, &mut vt, "hello host"));
    drop(pty);
    handle.join().unwrap().unwrap();
}

#[test]
fn a_detached_session_keeps_running_and_replays_its_screen() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, handle) = start_host(dir.path(), "echo first; exec cat");
    let mut first = Pty::attach(&socket, 10, 40).unwrap();
    let mut vt = new_vt();
    assert!(pump_until(&mut first, &mut vt, "first"));
    write_all(&mut first, b"remember me\n");
    assert!(pump_until(&mut first, &mut vt, "remember me"));
    first.detach();
    drop(first);

    let mut second = Pty::attach(&socket, 10, 40).unwrap();
    let mut replay = new_vt();
    assert!(pump_until(&mut second, &mut replay, "remember me"));
    assert!(replay.recent_text(Some(50)).contains("first"));
    write_all(&mut second, b"still alive\n");
    assert!(pump_until(&mut second, &mut replay, "still alive"));
    drop(second);
    handle.join().unwrap().unwrap();
}

#[test]
fn the_exit_status_reaches_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, handle) = start_host(dir.path(), "echo bye; exit 3");
    let mut pty = Pty::attach(&socket, 10, 40).unwrap();
    let mut vt = new_vt();
    let start = Instant::now();
    let mut buf = [0u8; 4096];
    let mut status = None;
    while start.elapsed() < DEADLINE && status.is_none() {
        match pty.read(&mut buf) {
            Ok(n) if n > 0 => vt.feed(&buf[..n]),
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => {}
        }
        status = pty.try_wait();
    }
    assert!(vt.recent_text(Some(50)).contains("bye"));
    assert_eq!(status.and_then(|s| s.code()), Some(3));
    drop(pty);
    handle.join().unwrap().unwrap();
}

#[test]
fn closing_a_pane_without_detaching_stops_the_host() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, handle) = start_host(dir.path(), "exec cat");
    let pty = Pty::attach(&socket, 10, 40).unwrap();
    drop(pty);
    handle.join().unwrap().unwrap();
    assert!(!socket.exists());
}

#[test]
fn the_foreground_job_is_reported_to_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, handle) = start_host(dir.path(), "sleep 30");
    let mut pty = Pty::attach(&socket, 10, 40).unwrap();
    let start = Instant::now();
    let mut buf = [0u8; 256];
    while start.elapsed() < DEADLINE && pty.foreground_pgid().is_none() {
        let _ = pty.read(&mut buf);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(pty.foreground_pgid().is_some());
    drop(pty);
    handle.join().unwrap().unwrap();
}

#[test]
fn resizing_the_client_resizes_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, handle) = start_host(dir.path(), "trap 'echo size=$(stty size)' WINCH; echo up; while true; do sleep 0.1; done");
    let mut pty = Pty::attach(&socket, 10, 40).unwrap();
    let mut vt = new_vt();
    assert!(pump_until(&mut pty, &mut vt, "up"));
    pty.resize(20, 60);
    assert!(pump_until(&mut pty, &mut vt, "size=20 60"));
    drop(pty);
    handle.join().unwrap().unwrap();
}

#[test]
fn a_host_nobody_returns_to_ends_itself_and_its_shell() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("abandoned.sock");
    let spawn = SpawnSpec::new("sh", vec!["sh".into(), "-c".into(), "exec cat".into()]);
    let spec = HostSpec { socket: socket.clone(), rows: 10, cols: 40, spawn, abandoned_after: Duration::from_millis(600) };
    let handle = std::thread::spawn(move || run(spec));
    let start = Instant::now();
    while !handle.is_finished() && start.elapsed() < DEADLINE {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(handle.is_finished());
    handle.join().unwrap().unwrap();
    assert!(!socket.exists());
}

#[test]
fn a_host_with_a_returning_client_is_not_considered_abandoned() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("kept.sock");
    let spawn = SpawnSpec::new("sh", vec!["sh".into(), "-c".into(), "exec cat".into()]);
    let spec = HostSpec { socket: socket.clone(), rows: 10, cols: 40, spawn, abandoned_after: Duration::from_millis(900) };
    let handle = std::thread::spawn(move || run(spec));
    let start = Instant::now();
    while !socket.exists() && start.elapsed() < DEADLINE {
        std::thread::sleep(Duration::from_millis(10));
    }
    let pty = Pty::attach(&socket, 10, 40).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!handle.is_finished());
    drop(pty);
    handle.join().unwrap().unwrap();
}

#[test]
fn attaching_to_a_missing_host_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Pty::attach(&dir.path().join("nope.sock"), 10, 40).is_err());
}
