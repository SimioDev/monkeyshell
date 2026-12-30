use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use monkeyshell_pty::{Pty, SpawnSpec};

pub fn host_dir() -> PathBuf {
    monkeyshell_platform::dirs::runtime_base_dir().join("monkeyshell").join("hosts")
}

pub fn new_socket_path() -> PathBuf {
    let mut bytes = [0u8; 8];
    if monkeyshell_platform::random::fill(&mut bytes).is_err() {
        bytes = (std::process::id() as u64).to_le_bytes();
    }
    let mut id = String::new();
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    host_dir().join(format!("{id}.sock"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostInfo {
    pub socket: PathBuf,
}

pub fn list_hosts() -> Vec<HostInfo> {
    let Ok(entries) = std::fs::read_dir(host_dir()) else {
        return Vec::new();
    };
    let mut hosts: Vec<HostInfo> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sock"))
        .filter(|path| std::os::unix::net::UnixStream::connect(path).is_ok())
        .map(|socket| HostInfo { socket })
        .collect();
    hosts.sort_by(|a, b| a.socket.cmp(&b.socket));
    hosts
}

fn host_args(socket: &Path, rows: u16, cols: u16, spec: &SpawnSpec) -> Vec<std::ffi::OsString> {
    use std::ffi::OsString;
    let mut args: Vec<OsString> = vec![
        "host".into(),
        "--socket".into(),
        socket.as_os_str().to_owned(),
        "--rows".into(),
        rows.to_string().into(),
        "--cols".into(),
        cols.to_string().into(),
    ];
    if let Some(cwd) = spec.cwd.as_ref() {
        args.push("--cwd".into());
        args.push(cwd.as_os_str().to_owned());
    }
    for (key, value) in &spec.env {
        let mut pair = key.clone();
        pair.push("=");
        pair.push(value);
        args.push("--env".into());
        args.push(pair);
    }
    for arg in &spec.argv {
        args.push("--arg".into());
        args.push(arg.clone());
    }
    args
}

pub fn launch_and_attach(exe: &Path, rows: u16, cols: u16, spec: &SpawnSpec) -> io::Result<(Pty, PathBuf)> {
    let socket = new_socket_path();
    let mut command = Command::new(exe);
    command
        .args(host_args(&socket, rows, cols, spec))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if socket.exists() {
            match Pty::attach(&socket, rows, cols) {
                Ok(pty) => return Ok((pty, socket)),
                Err(err) if Instant::now() >= deadline => return Err(err),
                Err(_) => {}
            }
        }
        if let Some(status) = child.try_wait()? {
            return Err(io::Error::other(format!("the session host exited early ({status})")));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the session host did not start in time"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
