use std::path::Path;
use std::process::{Command, ExitStatus};

use crate::PlatformError;

#[cfg(target_os = "linux")]
pub fn proc_root() -> &'static Path {
    Path::new("/proc")
}

#[cfg(not(target_os = "linux"))]
pub fn proc_root() -> &'static Path {
    Path::new("/.monkeyshell-no-procfs")
}

pub fn self_status_kib(field: &str) -> Option<u64> {
    let status = std::fs::read_to_string(proc_root().join("self/status")).ok()?;
    status.lines().find_map(|line| {
        let rest = line.strip_prefix(field)?.strip_prefix(':')?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

pub fn self_open_fd_count() -> Option<usize> {
    Some(std::fs::read_dir(proc_root().join("self/fd")).ok()?.count())
}

pub fn command_line_of(pid: i32) -> Option<String> {
    let base = proc_root().join(pid.to_string());
    std::fs::read_to_string(base.join("cmdline"))
        .ok()
        .or_else(|| std::fs::read_to_string(base.join("comm")).ok())
}

pub fn command_name_of(pid: i32) -> Option<String> {
    let name = std::fs::read_to_string(proc_root().join(pid.to_string()).join("comm")).ok()?;
    Some(name.trim().to_string())
}

pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    std::fs::read_link(proc_root().join(pid.to_string()).join("cwd")).ok()
}

pub fn is_alive(pid: i32) -> bool {
    match std::fs::read_to_string(proc_root().join(pid.to_string()).join("stat")) {
        Ok(stat) => stat.rsplit(')').next().and_then(|rest| rest.trim().chars().next()).is_some_and(|state| state != 'Z'),
        Err(_) => false,
    }
}

#[cfg(unix)]
pub fn exit_code_of(status: ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status.code().or_else(|| status.signal().map(|signal| 128 + signal)).unwrap_or(-1)
}

#[cfg(not(unix))]
pub fn exit_code_of(status: ExitStatus) -> i32 {
    status.code().unwrap_or(-1)
}

#[cfg(unix)]
pub fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
pub fn configure_process_group(_command: &mut Command) {}

#[cfg(unix)]
pub fn kill_process_group(group: u32) -> Result<(), PlatformError> {
    let result = unsafe { libc::killpg(group as libc::pid_t, libc::SIGKILL) };
    if result == 0 { Ok(()) } else { Err(PlatformError::Io(std::io::Error::last_os_error())) }
}

#[cfg(not(unix))]
pub fn kill_process_group(_group: u32) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("process groups"))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn our_own_process_is_alive_and_has_a_name() {
        let pid = std::process::id() as i32;
        assert!(is_alive(pid));
        assert!(command_name_of(pid).is_some_and(|name| !name.is_empty()));
        assert!(command_line_of(pid).is_some());
    }

    #[test]
    fn our_own_working_directory_is_readable_and_a_missing_process_has_none() {
        let ours = cwd_of(std::process::id() as i32).expect("cwd");
        assert_eq!(ours.canonicalize().unwrap(), std::env::current_dir().unwrap().canonicalize().unwrap());
        assert!(cwd_of(i32::MAX).is_none());
    }

    #[test]
    fn a_missing_process_is_not_alive_and_has_no_name() {
        assert!(!is_alive(i32::MAX));
        assert!(command_name_of(i32::MAX).is_none());
        assert!(command_line_of(i32::MAX).is_none());
    }

    #[test]
    fn self_metrics_are_readable_on_linux() {
        assert!(self_status_kib("VmRSS").is_some_and(|kib| kib > 0));
        assert!(self_open_fd_count().is_some_and(|count| count > 0));
    }
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn process_inspection_degrades_to_none_without_procfs() {
        assert!(self_status_kib("VmRSS").is_none());
        assert!(self_open_fd_count().is_none());
        assert!(command_line_of(1).is_none());
        assert!(!is_alive(1));
        assert!(cwd_of(1).is_none());
    }
}

#[cfg(all(test, unix))]
mod exit_tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn exit_code_reports_status_codes_and_signals() {
        assert_eq!(exit_code_of(ExitStatus::from_raw(3 << 8)), 3);
        assert_eq!(exit_code_of(ExitStatus::from_raw(9)), 137);
    }
}
