use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(crate) const SUBPROCESS_TIMEOUT: Duration = Duration::from_millis(300);
pub(crate) const SUBPROCESS_MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProcError {
    Unavailable,
    TimedOut,
    Failed,
}

fn read_capped(mut pipe: impl Read, cap: usize) -> (Vec<u8>, bool) {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) | Err(_) => return (buffer, false),
            Ok(n) => {
                let room = cap.saturating_sub(buffer.len());
                if n > room {
                    buffer.extend_from_slice(&chunk[..room]);
                    return (buffer, true);
                }
                buffer.extend_from_slice(&chunk[..n]);
            }
        }
    }
}

pub(crate) fn run(
    argv: &[&str],
    cwd: &Path,
    envs: &[(&str, &str)],
    removed_envs: &[&str],
    timeout: Duration,
    max_bytes: usize,
) -> Result<Vec<u8>, ProcError> {
    let (program, args) = argv.split_first().ok_or(ProcError::Unavailable)?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for key in removed_envs {
        command.env_remove(key);
    }
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|_| ProcError::Unavailable)?;
    let stdout = child.stdout.take().ok_or(ProcError::Unavailable)?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(read_capped(stdout, max_bytes));
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProcError::Failed);
            }
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ProcError::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(3));
    };
    let remaining = timeout.saturating_sub(started.elapsed()).max(Duration::from_millis(20));
    let (bytes, truncated) = receiver.recv_timeout(remaining).map_err(|_| ProcError::TimedOut)?;
    if truncated || status.success() { Ok(bytes) } else { Err(ProcError::Failed) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> std::path::PathBuf {
        monkeyshell_platform::dirs::short_temp_dir()
    }

    #[cfg(unix)]
    #[test]
    fn captures_the_output_of_a_fixed_argv_without_a_shell() {
        let out = run(&["/bin/echo", "a;b $HOME"], &tmp(), &[], &[], Duration::from_secs(2), 1024).unwrap();
        assert_eq!(String::from_utf8_lossy(&out), "a;b $HOME\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_process_is_killed_at_the_deadline() {
        let started = Instant::now();
        let result = run(&["/bin/sleep", "5"], &tmp(), &[], &[], Duration::from_millis(100), 1024);
        assert_eq!(result, Err(ProcError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_program_and_a_failing_one_are_reported() {
        assert_eq!(
            run(&["/nonexistent/binary-x"], &tmp(), &[], &[], Duration::from_secs(1), 10),
            Err(ProcError::Unavailable)
        );
        assert_eq!(run(&["/usr/bin/false"], &tmp(), &[], &[], Duration::from_secs(1), 10), Err(ProcError::Failed));
        assert_eq!(run(&[], &tmp(), &[], &[], Duration::from_secs(1), 10), Err(ProcError::Unavailable));
    }

    #[cfg(unix)]
    #[test]
    fn output_is_capped() {
        let out = run(&["/usr/bin/yes"], &tmp(), &[], &[], Duration::from_secs(2), 4096);
        assert_eq!(out.map(|bytes| bytes.len()), Ok(4096));
    }

    #[cfg(unix)]
    #[test]
    fn env_is_applied_and_removed() {
        let out = run(&["/usr/bin/env"], &tmp(), &[("MS_COMPLETION_TEST", "1")], &["HOME"], Duration::from_secs(2), 65536)
            .unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.lines().any(|line| line == "MS_COMPLETION_TEST=1"));
        assert!(!text.lines().any(|line| line.starts_with("HOME=")));
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_working_directory_is_unavailable() {
        let result = run(&["/bin/echo", "x"], Path::new("/nonexistent/dir-x"), &[], &[], Duration::from_secs(1), 10);
        assert_eq!(result, Err(ProcError::Unavailable));
    }
}
