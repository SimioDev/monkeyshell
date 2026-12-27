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

#[cfg(not(unix))]
pub struct FileLock;

#[cfg(not(unix))]
impl FileLock {
    pub fn try_exclusive(_file: File) -> Result<FileLock, LockError> {
        Err(LockError::Unsupported(PlatformError::Unsupported("single instance lock")))
    }

    pub fn record_owner(&mut self, _text: &str) {}
}

#[cfg(all(test, unix))]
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
