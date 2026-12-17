#![allow(dead_code)]

use std::time::{Duration, Instant};

use monkeyshell_pty::{Pty, shell_spec};

pub fn sh_pty(rows: u16, cols: u16) -> Pty {
    Pty::spawn_spec(rows, cols, &shell_spec("/bin/sh", false, "")).unwrap()
}

pub fn sh_pty_in(rows: u16, cols: u16, cwd: Option<&std::path::Path>) -> Pty {
    let spec = shell_spec("/bin/sh", false, "").with_cwd(cwd.map(std::path::Path::to_path_buf));
    Pty::spawn_spec(rows, cols, &spec).unwrap()
}

pub fn read_until(pty: &mut Pty, marker: &str) -> String {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    wait_until(|| {
        if let Ok(n) = pty.read(&mut buf) {
            out.extend_from_slice(&buf[..n]);
        }
        String::from_utf8_lossy(&out).contains(marker)
    });
    String::from_utf8_lossy(&out).into_owned()
}

pub fn test_timeout() -> Duration {
    let secs = std::env::var("MONKEYSHELL_TEST_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(30);
    Duration::from_secs(secs)
}

pub fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + test_timeout();
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn foreground_command_name(pty: &Pty) -> Option<String> {
    let group = pty.foreground_pgid()?;
    std::fs::read_to_string(format!("/proc/{group}/comm")).ok().map(|name| name.trim().to_string())
}
