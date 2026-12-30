use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::channel::{ChannelWatch, Inbox, WriteGate, global_hub, inbox};
use crate::child_env::child_env_map;
use crate::job::Job;
use crate::{SpawnSpec, find_executable, resolve_shell, shell_spec};

pub type WatchFd = u64;

const READ_CHUNK: usize = 16 * 1024;
const INBOX_CAP: usize = 4 * 1024 * 1024;
const WRITE_CAP: usize = 256 * 1024;

pub struct Pty {
    master: Option<Box<dyn MasterPty + Send>>,
    child: Box<dyn Child + Send + Sync>,
    job: Option<Job>,
    inbox: Inbox,
    writer: Option<Sender<Vec<u8>>>,
    gate: Arc<WriteGate>,
    pid: u32,
    exited: bool,
}

fn to_io(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

fn size_of(rows: u16, cols: u16) -> PtySize {
    PtySize { rows: rows.max(1), cols: cols.max(1), pixel_width: 0, pixel_height: 0 }
}

fn resolve_spawn_cwd(cwd: Option<&Path>) -> Option<PathBuf> {
    let requested = cwd?;
    if requested.is_dir() {
        return Some(requested.to_path_buf());
    }
    monkeyshell_platform::dirs::home_dir().filter(|home| home.is_dir())
}

impl Pty {
    pub fn spawn(rows: u16, cols: u16) -> io::Result<Pty> {
        Pty::spawn_in_dir(rows, cols, None)
    }

    pub fn spawn_in_dir(rows: u16, cols: u16, cwd: Option<&Path>) -> io::Result<Pty> {
        let shell = resolve_shell("", monkeyshell_platform::shell::env_shell().as_deref());
        let spec = shell_spec(&shell, false, "").with_cwd(cwd.map(Path::to_path_buf));
        Pty::spawn_spec(rows, cols, &spec)
    }

    pub fn spawn_spec(rows: u16, cols: u16, spec: &SpawnSpec) -> io::Result<Pty> {
        let path_var = std::env::var_os("PATH");
        let resolved = find_executable(&spec.program, path_var.as_ref()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} was not found or is not executable", spec.program.to_string_lossy()),
            )
        })?;
        if spec.argv.iter().any(|arg| arg.to_string_lossy().contains('\0')) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "argument contains a NUL byte"));
        }
        let pair = native_pty_system().openpty(size_of(rows, cols)).map_err(to_io)?;
        let mut command = CommandBuilder::new(&resolved);
        for arg in spec.argv.iter().skip(1) {
            command.arg(arg);
        }
        command.env_clear();
        for (key, value) in child_env_map(std::env::vars_os(), &spec.env, true) {
            command.env(key, value);
        }
        if let Some(dir) = resolve_spawn_cwd(spec.cwd.as_deref()) {
            command.cwd(dir);
        }
        let child = pair.slave.spawn_command(command).map_err(to_io)?;
        drop(pair.slave);
        let master = pair.master;

        let job = Job::kill_on_close().ok().and_then(|job| {
            let handle = child.as_raw_handle()?;
            job.assign(handle).ok().map(|()| job)
        });

        let mut reader = master.try_clone_reader().map_err(to_io)?;
        let (sender, inbox) = inbox(global_hub());
        std::thread::Builder::new().name("conpty-reader".to_string()).spawn(move || {
            let mut buf = vec![0u8; READ_CHUNK];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if !sender.push_bounded(buf[..n].to_vec(), INBOX_CAP) {
                            break;
                        }
                    }
                }
            }
        })?;

        let mut writer = master.take_writer().map_err(to_io)?;
        let gate = WriteGate::new(WRITE_CAP);
        let (writer_tx, writer_rx) = channel::<Vec<u8>>();
        let writer_gate = Arc::clone(&gate);
        std::thread::Builder::new().name("conpty-writer".to_string()).spawn(move || {
            for chunk in writer_rx {
                let result = writer.write_all(&chunk).and_then(|()| writer.flush());
                writer_gate.release(chunk.len());
                if result.is_err() {
                    writer_gate.mark_broken();
                    break;
                }
            }
        })?;

        let pid = child.process_id().unwrap_or(0);
        Ok(Pty { master: Some(master), child, job, inbox, writer: Some(writer_tx), gate, pid, exited: false })
    }

    pub fn raw_fd(&self) -> WatchFd {
        self.inbox.id()
    }

    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inbox.read(buf)
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let granted = self.gate.reserve(bytes.len())?;
        if granted == 0 {
            return Ok(0);
        }
        let sent = self.writer.as_ref().is_some_and(|writer| writer.send(bytes[..granted].to_vec()).is_ok());
        if sent {
            Ok(granted)
        } else {
            self.gate.release(granted);
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    pub fn has_foreground_job(&self) -> bool {
        false
    }

    pub fn foreground_pgid(&self) -> Option<i32> {
        None
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if let Some(master) = self.master.as_ref() {
            let _ = master.resize(size_of(rows, cols));
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn detach(&mut self) {}

    pub fn is_remote(&self) -> bool {
        false
    }

    pub fn try_wait(&mut self) -> Option<ExitStatus> {
        use std::os::windows::process::ExitStatusExt;
        if self.exited {
            return None;
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                self.exited = true;
                Some(ExitStatus::from_raw(status.exit_code()))
            }
            _ => None,
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        if !self.exited {
            let _ = self.child.kill();
        }
        self.job.take();
        self.writer.take();
        if let Some(master) = self.master.take() {
            let _ = std::thread::Builder::new().name("conpty-close".to_string()).spawn(move || drop(master));
        }
    }
}

pub struct PtyWatch {
    inner: ChannelWatch,
}

impl PtyWatch {
    pub fn spawn(on_ready: impl Fn() + Send + 'static) -> io::Result<PtyWatch> {
        Ok(PtyWatch { inner: ChannelWatch::spawn(Arc::clone(global_hub()), on_ready)? })
    }

    pub fn set_fds(&self, fds: Vec<WatchFd>) {
        self.inner.set_ids(fds);
    }

    pub fn drained(&self) {
        self.inner.drained();
    }
}
