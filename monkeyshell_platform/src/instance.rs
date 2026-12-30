use std::fs::File;

use crate::PlatformError;

#[derive(Debug)]
pub enum LockError {
    Busy,
    Unavailable,
    Unsupported(PlatformError),
}

#[cfg(unix)]
pub struct FileLock {
    inner: nix::fcntl::Flock<File>,
}

#[cfg(unix)]
impl FileLock {
    pub fn try_exclusive(file: File) -> Result<FileLock, LockError> {
        use nix::errno::Errno;
        use nix::fcntl::{Flock, FlockArg};
        match Flock::lock(file, FlockArg::LockExclusiveNonblock) {
            Ok(inner) => Ok(FileLock { inner }),
            Err((_, Errno::EWOULDBLOCK)) => Err(LockError::Busy),
            Err(_) => Err(LockError::Unavailable),
        }
    }

    pub fn record_owner(&mut self, text: &str) {
        use std::io::Write;
        let _ = self.inner.set_len(0);
        let _ = write!(&mut *self.inner, "{text}");
    }
}

#[cfg(windows)]
pub struct FileLock {
    file: File,
}

#[cfg(windows)]
impl FileLock {
    pub fn try_exclusive(file: File) -> Result<FileLock, LockError> {
        use std::mem;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, GetLastError, HANDLE};
        use windows_sys::Win32::Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx};
        use windows_sys::Win32::System::IO::OVERLAPPED;

        let mut region: OVERLAPPED = unsafe { mem::zeroed() };
        region.Anonymous.Anonymous.Offset = 0;
        region.Anonymous.Anonymous.OffsetHigh = 0x7fff_ffff;
        let locked = unsafe {
            LockFileEx(
                file.as_raw_handle() as HANDLE,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                1,
                0,
                &mut region,
            )
        };
        if locked != 0 {
            return Ok(FileLock { file });
        }
        if unsafe { GetLastError() } == ERROR_LOCK_VIOLATION { Err(LockError::Busy) } else { Err(LockError::Unavailable) }
    }

    pub fn record_owner(&mut self, text: &str) {
        use std::io::{Seek, SeekFrom, Write};
        let _ = self.file.set_len(0);
        let _ = self.file.seek(SeekFrom::Start(0));
        let _ = write!(self.file, "{text}");
    }
}

#[cfg(not(any(unix, windows)))]
pub struct FileLock;

#[cfg(not(any(unix, windows)))]
impl FileLock {
    pub fn try_exclusive(_file: File) -> Result<FileLock, LockError> {
        Err(LockError::Unsupported(PlatformError::Unsupported("single instance lock")))
    }

    pub fn record_owner(&mut self, _text: &str) {}
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;

    fn open(path: &std::path::Path) -> File {
        std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path).unwrap()
    }

    #[test]
    fn a_second_exclusive_lock_on_the_same_file_is_busy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("main.lock");
        let mut first = FileLock::try_exclusive(open(&path)).unwrap();
        first.record_owner("4242");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "4242");
        assert!(matches!(FileLock::try_exclusive(open(&path)), Err(LockError::Busy)));
        drop(first);
        assert!(FileLock::try_exclusive(open(&path)).is_ok());
    }
}
