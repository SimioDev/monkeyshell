use std::io;
use std::path::Path;
use std::process::ExitStatus;

use monkeyshell_platform::PlatformError;

use crate::SpawnSpec;

pub type WatchFd = i32;

fn unsupported() -> io::Error {
    PlatformError::Unsupported("pty").into()
}

pub struct Pty {
    _private: (),
}

impl Pty {
    pub fn spawn(_rows: u16, _cols: u16) -> io::Result<Pty> {
        Err(unsupported())
    }

    pub fn spawn_in_dir(_rows: u16, _cols: u16, _cwd: Option<&Path>) -> io::Result<Pty> {
        Err(unsupported())
    }

    pub fn spawn_spec(_rows: u16, _cols: u16, _spec: &SpawnSpec) -> io::Result<Pty> {
        Err(unsupported())
    }

    pub fn raw_fd(&self) -> WatchFd {
        -1
    }

    pub fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(unsupported())
    }

    pub fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
        Err(unsupported())
    }

    pub fn has_foreground_job(&self) -> bool {
        false
    }

    pub fn foreground_pgid(&self) -> Option<i32> {
        None
    }

    pub fn resize(&mut self, _rows: u16, _cols: u16) {}

    pub fn pid(&self) -> u32 {
        0
    }

    pub fn detach(&mut self) {}

    pub fn is_remote(&self) -> bool {
        false
    }

    pub fn try_wait(&mut self) -> Option<ExitStatus> {
        None
    }
}

pub struct PtyWatch {
    _private: (),
}

impl PtyWatch {
    pub fn spawn(_on_ready: impl Fn() + Send + 'static) -> io::Result<PtyWatch> {
        Err(unsupported())
    }

    pub fn set_fds(&self, _fds: Vec<WatchFd>) {}

    pub fn drained(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawning_reports_a_clear_unsupported_error() {
        let err = Pty::spawn(24, 80).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert!(err.to_string().contains("pty"));
    }

    #[test]
    fn the_watch_cannot_be_started() {
        assert!(PtyWatch::spawn(|| {}).is_err());
    }
}
