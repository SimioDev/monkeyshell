use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use monkeyshell_pty::hostproto::{ClientFrame, FrameBuffer, HostFrame, PROTOCOL_VERSION};
use monkeyshell_pty::{Pty, SpawnSpec};
use monkeyshell_vt::{Rgb, Vt};

const POLL_INTERVAL_MS: i32 = 250;
const CLIENT_BACKLOG_LIMIT: usize = 8 * 1024 * 1024;
const OUTPUT_CHUNK: usize = 32 * 1024;
const EXITED_GRACE: Duration = Duration::from_secs(600);

#[derive(Debug, Clone)]
pub struct HostSpec {
    pub socket: PathBuf,
    pub rows: u16,
    pub cols: u16,
    pub spawn: SpawnSpec,
    pub abandoned_after: Duration,
}

pub const DEFAULT_ABANDONED_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);

struct Client {
    stream: UnixStream,
    frames: FrameBuffer,
    backlog: Vec<u8>,
    greeted: bool,
}

impl Client {
    fn queue(&mut self, frame: &HostFrame) {
        self.backlog.extend_from_slice(&frame.encode());
    }

    fn flush(&mut self) -> bool {
        while !self.backlog.is_empty() {
            match self.stream.write(&self.backlog) {
                Ok(0) => return false,
                Ok(n) => {
                    self.backlog.drain(..n);
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => return true,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    }
}

fn default_vt(rows: u16, cols: u16) -> Vt {
    Vt::new(rows, cols, Rgb { r: 0xd3, g: 0xd7, b: 0xcf }, Rgb { r: 0, g: 0, b: 0 })
}

fn bind_socket(path: &PathBuf) -> io::Result<UnixListener> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        monkeyshell_platform::fs_private::set_mode(parent, 0o700)?;
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    monkeyshell_platform::fs_private::set_mode(path, 0o600)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

pub fn run(spec: HostSpec) -> io::Result<()> {
    let listener = bind_socket(&spec.socket)?;
    let mut pty = match Pty::spawn_spec(spec.rows, spec.cols, &spec.spawn) {
        Ok(pty) => pty,
        Err(err) => {
            let _ = std::fs::remove_file(&spec.socket);
            return Err(err);
        }
    };
    let result = serve(&spec, &listener, &mut pty);
    let _ = std::fs::remove_file(&spec.socket);
    result
}

fn serve(spec: &HostSpec, listener: &UnixListener, pty: &mut Pty) -> io::Result<()> {
    let mut vt = default_vt(spec.rows, spec.cols);
    let mut rows = spec.rows;
    let mut cols = spec.cols;
    let mut client: Option<Client> = None;
    let mut input_backlog: Vec<u8> = Vec::new();
    let mut last_status: Option<Option<i32>> = None;
    let mut raw_status: Option<i32> = None;
    let mut exited_at: Option<Instant> = None;
    let mut delivered_at: Option<Instant> = None;
    let mut unattended_since = Instant::now();
    let mut buf = vec![0u8; 64 * 1024];

    loop {
        let mut fds = vec![
            libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: pty.raw_fd(), events: libc::POLLIN, revents: 0 },
        ];
        if let Some(active) = client.as_ref() {
            let mut events = libc::POLLIN;
            if !active.backlog.is_empty() {
                events |= libc::POLLOUT;
            }
            fds.push(libc::pollfd { fd: active.stream.as_raw_fd(), events, revents: 0 });
        }
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, POLL_INTERVAL_MS) };
        if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Err(io::Error::last_os_error());
        }

        while let Ok((stream, _)) = listener.accept() {
            if !monkeyshell_platform::ipc::peer_is_same_user(&stream, monkeyshell_platform::ipc::current_uid()) {
                continue;
            }
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            client = Some(Client { stream, frames: FrameBuffer::default(), backlog: Vec::new(), greeted: false });
        }

        let mut drop_client = false;
        if let Some(active) = client.as_mut() {
            loop {
                match active.stream.read(&mut buf) {
                    Ok(0) => {
                        drop_client = true;
                        break;
                    }
                    Ok(n) => active.frames.push(&buf[..n]),
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => {
                        drop_client = true;
                        break;
                    }
                }
            }
            loop {
                match active.frames.next_client() {
                    Ok(Some(ClientFrame::Hello { version, rows: r, cols: c })) => {
                        if version != PROTOCOL_VERSION {
                            drop_client = true;
                            break;
                        }
                        if r > 0 && c > 0 && (r, c) != (rows, cols) {
                            rows = r;
                            cols = c;
                            pty.resize(rows, cols);
                            vt.resize(rows, cols);
                        }
                        active.queue(&HostFrame::Hello { version: PROTOCOL_VERSION, pid: pty.pid(), rows, cols });
                        for chunk in vt.snapshot().chunks(OUTPUT_CHUNK) {
                            active.queue(&HostFrame::Output(chunk.to_vec()));
                        }
                        if let Some(raw) = raw_status {
                            active.queue(&HostFrame::Exited { raw_status: raw });
                        }
                        active.greeted = true;
                        last_status = None;
                    }
                    Ok(Some(ClientFrame::Input(bytes))) if active.greeted => input_backlog.extend_from_slice(&bytes),
                    Ok(Some(ClientFrame::Resize { rows: r, cols: c })) if active.greeted && r > 0 && c > 0 => {
                        rows = r;
                        cols = c;
                        pty.resize(rows, cols);
                        vt.resize(rows, cols);
                    }
                    Ok(Some(ClientFrame::Kill)) if active.greeted => return Ok(()),
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => {
                        drop_client = true;
                        break;
                    }
                }
            }
        }

        if raw_status.is_none() {
            loop {
                match pty.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        vt.feed(&buf[..n]);
                        let replies = vt.take_pending_writes();
                        if client.as_ref().is_none_or(|active| !active.greeted) && !replies.is_empty() {
                            input_backlog.extend_from_slice(&replies);
                        }
                        if let Some(active) = client.as_mut().filter(|active| active.greeted) {
                            for chunk in buf[..n].chunks(OUTPUT_CHUNK) {
                                active.queue(&HostFrame::Output(chunk.to_vec()));
                            }
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }

        while !input_backlog.is_empty() && raw_status.is_none() {
            match pty.write(&input_backlog) {
                Ok(0) => break,
                Ok(n) => {
                    input_backlog.drain(..n);
                }
                Err(_) => {
                    input_backlog.clear();
                    break;
                }
            }
        }

        if raw_status.is_none()
            && let Some(status) = pty.try_wait()
        {
            use std::os::unix::process::ExitStatusExt;
            let raw = status.into_raw();
            raw_status = Some(raw);
            exited_at = Some(Instant::now());
            if let Some(active) = client.as_mut().filter(|active| active.greeted) {
                active.queue(&HostFrame::Exited { raw_status: raw });
            }
        }

        if let Some(active) = client.as_mut().filter(|active| active.greeted) {
            let fg = pty.foreground_pgid();
            if last_status != Some(fg) {
                last_status = Some(fg);
                active.queue(&HostFrame::Status { fg_pgid: fg });
            }
        }

        if let Some(active) = client.as_mut()
            && (!active.flush() || active.backlog.len() > CLIENT_BACKLOG_LIMIT)
        {
            drop_client = true;
        }
        if drop_client {
            client = None;
            last_status = None;
        }
        if client.is_some() {
            unattended_since = Instant::now();
        } else if unattended_since.elapsed() > spec.abandoned_after {
            return Ok(());
        }

        if raw_status.is_some()
            && delivered_at.is_none()
            && client.as_ref().is_some_and(|active| active.greeted && active.backlog.is_empty())
        {
            delivered_at = Some(Instant::now());
        }
        if client.is_none() && delivered_at.is_some() {
            return Ok(());
        }
        if delivered_at.is_some_and(|at| at.elapsed() > Duration::from_secs(2)) {
            return Ok(());
        }
        if exited_at.is_some_and(|at| at.elapsed() > EXITED_GRACE) {
            return Ok(());
        }
    }
}
