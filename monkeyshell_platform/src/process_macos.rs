use std::ffi::CStr;
use std::mem::{MaybeUninit, size_of};
use std::os::raw::{c_char, c_int, c_void};
use std::path::PathBuf;

const NAME_CAP: usize = 256;
const PGRP_PIDS: usize = 1024;

fn bsd_info(pid: i32) -> Option<libc::proc_bsdinfo> {
    if pid <= 0 {
        return None;
    }
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = size_of::<libc::proc_bsdinfo>() as c_int;
    let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast::<c_void>(), size) };
    (written == size).then(|| unsafe { info.assume_init() })
}

fn task_info(pid: i32) -> Option<libc::proc_taskinfo> {
    let mut info = MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = size_of::<libc::proc_taskinfo>() as c_int;
    let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, info.as_mut_ptr().cast::<c_void>(), size) };
    (written == size).then(|| unsafe { info.assume_init() })
}

pub(crate) fn command_name(pid: i32) -> Option<String> {
    if pid <= 0 {
        return None;
    }
    let mut buffer = [0u8; NAME_CAP];
    let written = unsafe { libc::proc_name(pid, buffer.as_mut_ptr().cast::<c_void>(), NAME_CAP as u32) };
    if written <= 0 {
        return None;
    }
    let name = String::from_utf8_lossy(&buffer[..written as usize]).trim().to_string();
    (!name.is_empty()).then_some(name)
}

pub(crate) fn cwd(pid: i32) -> Option<PathBuf> {
    if pid <= 0 {
        return None;
    }
    let mut info = MaybeUninit::<libc::proc_vnodepathinfo>::zeroed();
    let size = size_of::<libc::proc_vnodepathinfo>() as c_int;
    let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, info.as_mut_ptr().cast::<c_void>(), size) };
    if written != size {
        return None;
    }
    let info = unsafe { info.assume_init() };
    let raw = unsafe { CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr().cast::<c_char>()) };
    let path = PathBuf::from(raw.to_string_lossy().into_owned());
    (!path.as_os_str().is_empty()).then_some(path)
}

pub(crate) fn parent_pid(pid: i32) -> Option<i32> {
    bsd_info(pid).map(|info| info.pbi_ppid as i32)
}

pub(crate) fn is_alive(pid: i32) -> bool {
    bsd_info(pid).is_some_and(|info| info.pbi_status != libc::SZOMB)
}

pub(crate) fn lowest_group_member(pgid: i32) -> Option<i32> {
    if pgid <= 0 {
        return None;
    }
    let mut pids = vec![0 as c_int; PGRP_PIDS];
    let bytes = (pids.len() * size_of::<c_int>()) as c_int;
    unsafe { libc::proc_listpgrppids(pgid, pids.as_mut_ptr().cast::<c_void>(), bytes) };
    pids.into_iter()
        .filter(|pid| *pid > 0)
        .filter(|pid| bsd_info(*pid).is_some_and(|info| info.pbi_pgid as i32 == pgid))
        .min()
}

pub(crate) fn argv(pid: i32, cap: usize) -> Option<Vec<u8>> {
    if pid <= 0 {
        return None;
    }
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size: libc::size_t = 0;
    let probe = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) };
    if probe != 0 || size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size];
    let read = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buffer.as_mut_ptr().cast::<c_void>(), &mut size, std::ptr::null_mut(), 0) };
    if read != 0 {
        return None;
    }
    buffer.truncate(size);
    parse_procargs2(&buffer, cap)
}

pub(crate) fn parse_procargs2(raw: &[u8], cap: usize) -> Option<Vec<u8>> {
    let count = i32::from_ne_bytes(raw.get(..4)?.try_into().ok()?);
    if count <= 0 {
        return None;
    }
    let mut rest = &raw[4..];
    let exec_end = rest.iter().position(|byte| *byte == 0)?;
    rest = &rest[exec_end..];
    let start = rest.iter().position(|byte| *byte != 0)?;
    rest = &rest[start..];
    let mut out = Vec::new();
    for _ in 0..count {
        let end = rest.iter().position(|byte| *byte == 0).unwrap_or(rest.len());
        out.extend_from_slice(&rest[..end]);
        out.push(0);
        if out.len() >= cap {
            out.truncate(cap);
            return Some(out);
        }
        if end >= rest.len() {
            break;
        }
        rest = &rest[end + 1..];
    }
    Some(out)
}

pub(crate) fn self_resident_kib() -> Option<u64> {
    task_info(std::process::id() as i32).map(|info| info.pti_resident_size / 1024)
}

pub(crate) fn self_thread_count() -> Option<u64> {
    task_info(std::process::id() as i32).map(|info| info.pti_threadnum.max(0) as u64)
}

pub(crate) fn self_open_fds() -> Option<usize> {
    let pid = std::process::id() as i32;
    let entry = size_of::<libc::proc_fdinfo>();
    let needed = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return None;
    }
    let mut buffer = vec![0u8; needed as usize + 16 * entry];
    let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, buffer.as_mut_ptr().cast::<c_void>(), buffer.len() as c_int) };
    (written > 0).then(|| written as usize / entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procargs2_is_turned_into_nul_separated_argv() {
        let mut raw = 3i32.to_ne_bytes().to_vec();
        raw.extend_from_slice(b"/usr/bin/ssh\0\0\0ssh\0-p\x0022\0HOME=/x\0");
        assert_eq!(parse_procargs2(&raw, 1024), Some(b"ssh\0-p\x0022\0".to_vec()));
        assert_eq!(parse_procargs2(&raw, 5), Some(b"ssh\0-".to_vec()));
    }

    #[test]
    fn a_malformed_procargs2_buffer_is_rejected() {
        assert_eq!(parse_procargs2(&[], 16), None);
        assert_eq!(parse_procargs2(&0i32.to_ne_bytes(), 16), None);
        assert_eq!(parse_procargs2(&1i32.to_ne_bytes(), 16), None);
    }

    #[test]
    fn our_own_process_is_described_by_libproc() {
        let pid = std::process::id() as i32;
        assert!(is_alive(pid));
        assert!(command_name(pid).is_some_and(|name| !name.is_empty()));
        assert!(argv(pid, 4096).is_some_and(|bytes| !bytes.is_empty()));
        assert_eq!(cwd(pid).and_then(|path| path.canonicalize().ok()), std::env::current_dir().unwrap().canonicalize().ok());
        assert!(parent_pid(pid).is_some_and(|parent| parent > 0));
        assert!(self_resident_kib().is_some_and(|kib| kib > 0));
        assert!(self_thread_count().is_some_and(|count| count > 0));
        assert!(self_open_fds().is_some_and(|count| count > 0));
        assert!(!is_alive(i32::MAX));
    }

    #[test]
    fn a_process_group_member_is_found_for_our_own_group() {
        let group = unsafe { libc::getpgrp() };
        assert!(lowest_group_member(group).is_some());
        assert_eq!(lowest_group_member(i32::MAX), None);
    }
}
