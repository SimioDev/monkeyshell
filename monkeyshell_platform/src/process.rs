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

#[cfg(target_os = "macos")]
fn native(proc_root: &Path) -> bool {
    proc_root == self::proc_root()
}

fn read_capped(path: &Path, cap: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(cap as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

pub fn stat_process_group(stat: &str) -> Option<i32> {
    let after_comm = &stat[stat.rfind(')')? + 1..];
    after_comm.split_whitespace().nth(2)?.parse().ok()
}

pub fn stat_parent_pid(stat: &str) -> Option<i32> {
    let after_comm = &stat[stat.rfind(')')? + 1..];
    after_comm.split_whitespace().nth(1)?.parse().ok()
}

pub fn self_status_kib(field: &str) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        match field {
            "VmRSS" => crate::process_macos::self_resident_kib(),
            "Threads" => crate::process_macos::self_thread_count(),
            _ => None,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let status = std::fs::read_to_string(proc_root().join("self/status")).ok()?;
        status.lines().find_map(|line| {
            let rest = line.strip_prefix(field)?.strip_prefix(':')?;
            rest.split_whitespace().next()?.parse().ok()
        })
    }
}

pub fn self_open_fd_count() -> Option<usize> {
    #[cfg(target_os = "macos")]
    {
        crate::process_macos::self_open_fds()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(std::fs::read_dir(proc_root().join("self/fd")).ok()?.count())
    }
}

pub fn command_name_in(proc_root: &Path, pid: i32) -> Option<String> {
    #[cfg(target_os = "macos")]
    if native(proc_root) {
        return crate::process_macos::command_name(pid);
    }
    let bytes = read_capped(&proc_root.join(pid.to_string()).join("comm"), 64)?;
    Some(String::from_utf8_lossy(&bytes).trim().to_string())
}

pub fn argv_bytes_in(proc_root: &Path, pid: i32, cap: usize) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    if native(proc_root) {
        return crate::process_macos::argv(pid, cap);
    }
    read_capped(&proc_root.join(pid.to_string()).join("cmdline"), cap)
}

pub fn cwd_in(proc_root: &Path, pid: i32) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    if native(proc_root) {
        return crate::process_macos::cwd(pid);
    }
    std::fs::read_link(proc_root.join(pid.to_string()).join("cwd")).ok()
}

pub fn parent_pid_in(proc_root: &Path, pid: i32) -> Option<i32> {
    #[cfg(target_os = "macos")]
    if native(proc_root) {
        return crate::process_macos::parent_pid(pid);
    }
    let stat = read_capped(&proc_root.join(pid.to_string()).join("stat"), 1024)?;
    stat_parent_pid(&String::from_utf8_lossy(&stat))
}

pub fn lowest_group_member_in(proc_root: &Path, pgid: i32) -> Option<i32> {
    #[cfg(target_os = "macos")]
    if native(proc_root) {
        return crate::process_macos::lowest_group_member(pgid);
    }
    let mut best: Option<i32> = None;
    for entry in std::fs::read_dir(proc_root).ok()?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i32>().ok()) else {
            continue;
        };
        let Some(stat) = read_capped(&entry.path().join("stat"), 1024) else {
            continue;
        };
        if stat_process_group(&String::from_utf8_lossy(&stat)) == Some(pgid) && best.is_none_or(|current| pid < current) {
            best = Some(pid);
        }
    }
    best
}

pub fn command_line_of(pid: i32) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let bytes = crate::process_macos::argv(pid, 4096)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let base = proc_root().join(pid.to_string());
        std::fs::read_to_string(base.join("cmdline"))
            .ok()
            .or_else(|| std::fs::read_to_string(base.join("comm")).ok())
    }
}

pub fn command_name_of(pid: i32) -> Option<String> {
    command_name_in(proc_root(), pid)
}

pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    cwd_in(proc_root(), pid)
}

pub fn is_alive(pid: i32) -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::process_macos::is_alive(pid)
    }
    #[cfg(not(target_os = "macos"))]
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

#[cfg(all(test, not(any(target_os = "linux", target_os = "macos"))))]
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

#[cfg(test)]
mod stat_tests {
    use super::*;

    #[test]
    fn group_and_parent_are_read_from_a_stat_line_even_with_odd_names() {
        assert_eq!(stat_process_group("12 (we (ird) name) S 1 77 77 0"), Some(77));
        assert_eq!(stat_parent_pid("12 (we (ird) name) S 1 77 77 0"), Some(1));
        assert_eq!(stat_process_group("garbage"), None);
        assert_eq!(stat_process_group("1 (x) S"), None);
        assert_eq!(stat_parent_pid("1 (x) S"), None);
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
