use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::fcntl::{Flock, FlockArg};
use nix::unistd::Uid;
use serde_json::{Value, json};

use crate::cli::LaunchRequest;
use crate::control_socket::{peer_is_same_user, runtime_base_dir};

const PROTOCOL_VERSION: u64 = 1;
const MAX_LINE_BYTES: u64 = 64 * 1024;
const SERVER_IO_TIMEOUT: Duration = Duration::from_secs(2);
const APP_REPLY_WAIT: Duration = Duration::from_secs(15);
const MAX_CONNECTIONS: usize = 16;

pub const CODE_REJECTED: i64 = 4;
pub const CODE_NEW_INSTANCE: i64 = 5;

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub reply: Duration,
    pub settle: Duration,
    pub poll: Duration,
}

impl Default for Timeouts {
    fn default() -> Timeouts {
        Timeouts { reply: Duration::from_secs(10), settle: Duration::from_secs(3), poll: Duration::from_millis(25) }
    }
}

pub struct OpenRequest {
    pub request: LaunchRequest,
    pub reply: Sender<Value>,
}

pub struct SingleInstance {
    pub requests: Receiver<OpenRequest>,
    _lock: Flock<File>,
    sock_path: PathBuf,
    inode: u64,
    stop: Arc<AtomicBool>,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.sock_path);
        let still_ours = std::fs::metadata(&self.sock_path).is_ok_and(|meta| meta.ino() == self.inode);
        if still_ours {
            let _ = std::fs::remove_file(&self.sock_path);
        }
    }
}

#[derive(Debug)]
pub enum ClaimError {
    Busy,
    Unavailable,
}

#[derive(Debug)]
pub enum Forward {
    Done(Value),
    NoPrimary,
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Busy,
    Silent,
    Unavailable,
}

pub enum Outcome {
    Forwarded(Value),
    Primary(SingleInstance),
    Independent(Reason),
}

pub struct Rendezvous {
    dir: PathBuf,
    timeouts: Timeouts,
}

pub fn default_dir() -> PathBuf {
    runtime_base_dir().join("monkeyshell")
}

pub fn success_reply(result: Value) -> Value {
    json!({"v": PROTOCOL_VERSION, "ok": true, "result": result})
}

pub fn error_reply(error: &str, code: i64) -> Value {
    json!({"v": PROTOCOL_VERSION, "ok": false, "error": error, "code": code})
}

impl Rendezvous {
    pub fn new(dir: PathBuf) -> Rendezvous {
        Rendezvous { dir, timeouts: Timeouts::default() }
    }

    #[cfg(test)]
    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Rendezvous {
        self.timeouts = timeouts;
        self
    }

    fn sock_path(&self) -> PathBuf {
        self.dir.join("main.sock")
    }

    fn lock_path(&self) -> PathBuf {
        self.dir.join("main.lock")
    }

    pub fn claim(&self) -> Result<SingleInstance, ClaimError> {
        self.claim_as(Uid::current())
    }

    fn claim_as(&self, serve_uid: Uid) -> Result<SingleInstance, ClaimError> {
        std::fs::create_dir_all(&self.dir).map_err(|_| ClaimError::Unavailable)?;
        let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(self.lock_path())
            .map_err(|_| ClaimError::Unavailable)?;
        let mut lock = match Flock::lock(lock_file, FlockArg::LockExclusiveNonblock) {
            Ok(lock) => lock,
            Err((_, Errno::EWOULDBLOCK)) => return Err(ClaimError::Busy),
            Err(_) => return Err(ClaimError::Unavailable),
        };
        let _ = lock.set_len(0);
        let _ = write!(&mut *lock, "{}", std::process::id());

        let pending = self.dir.join(format!("main.sock.{}", std::process::id()));
        let _ = std::fs::remove_file(&pending);
        let listener = UnixListener::bind(&pending).map_err(|_| ClaimError::Unavailable)?;
        let published = std::fs::set_permissions(&pending, std::fs::Permissions::from_mode(0o600))
            .and_then(|()| std::fs::rename(&pending, self.sock_path()));
        if published.is_err() {
            let _ = std::fs::remove_file(&pending);
            return Err(ClaimError::Unavailable);
        }
        let inode = std::fs::metadata(self.sock_path()).map_err(|_| ClaimError::Unavailable)?.ino();
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        std::thread::spawn(move || accept_loop(listener, tx, serve_uid, thread_stop));
        Ok(SingleInstance { requests: rx, _lock: lock, sock_path: self.sock_path(), inode, stop })
    }

    pub fn try_forward(&self, request: &LaunchRequest) -> Forward {
        let Ok(stream) = UnixStream::connect(self.sock_path()) else {
            return Forward::NoPrimary;
        };
        let wire = json!({"v": PROTOCOL_VERSION, "op": "open", "request": request});
        let Ok(mut text) = serde_json::to_string(&wire) else {
            return Forward::Silent;
        };
        text.push('\n');
        let _ = stream.set_write_timeout(Some(self.timeouts.reply));
        let _ = stream.set_read_timeout(Some(self.timeouts.reply));
        let mut writer = &stream;
        if writer.write_all(text.as_bytes()).and_then(|()| writer.flush()).is_err() {
            return Forward::Silent;
        }
        let mut line = String::new();
        let mut reader = BufReader::new((&stream).take(MAX_LINE_BYTES));
        match reader.read_line(&mut line) {
            Ok(n) if n > 0 => match serde_json::from_str::<Value>(&line) {
                Ok(value) if value.get("ok").is_some() => Forward::Done(value),
                _ => Forward::Silent,
            },
            _ => Forward::Silent,
        }
    }

    pub fn join(&self, request: &LaunchRequest) -> Outcome {
        match self.try_forward(request) {
            Forward::Done(value) => return Outcome::Forwarded(value),
            Forward::Silent => return Outcome::Independent(Reason::Silent),
            Forward::NoPrimary => {}
        }
        let deadline = Instant::now() + self.timeouts.settle;
        loop {
            match self.claim() {
                Ok(instance) => return Outcome::Primary(instance),
                Err(ClaimError::Unavailable) => return Outcome::Independent(Reason::Unavailable),
                Err(ClaimError::Busy) => {}
            }
            std::thread::sleep(self.timeouts.poll);
            match self.try_forward(request) {
                Forward::Done(value) => return Outcome::Forwarded(value),
                Forward::Silent => return Outcome::Independent(Reason::Silent),
                Forward::NoPrimary if Instant::now() >= deadline => return Outcome::Independent(Reason::Busy),
                Forward::NoPrimary => {}
            }
        }
    }
}

fn accept_loop(listener: UnixListener, requests: Sender<OpenRequest>, our_uid: Uid, stop: Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        if !peer_is_same_user(&stream, our_uid) {
            continue;
        }
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let requests = requests.clone();
        let active = Arc::clone(&active);
        std::thread::spawn(move || {
            handle_connection(stream, requests);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn parse_open(line: &str) -> Result<LaunchRequest, String> {
    let value: Value = serde_json::from_str(line).map_err(|_| "malformed request".to_string())?;
    if value.get("v").and_then(Value::as_u64) != Some(PROTOCOL_VERSION) {
        return Err("unsupported protocol version".to_string());
    }
    if value.get("op").and_then(Value::as_str) != Some("open") {
        return Err("unknown operation".to_string());
    }
    let request = value.get("request").cloned().ok_or_else(|| "missing request".to_string())?;
    serde_json::from_value(request).map_err(|_| "malformed request".to_string())
}

fn write_reply(stream: &mut UnixStream, reply: &Value) {
    if let Ok(mut text) = serde_json::to_string(reply) {
        text.push('\n');
        let _ = stream.write_all(text.as_bytes());
        let _ = stream.flush();
    }
}

fn handle_connection(mut stream: UnixStream, requests: Sender<OpenRequest>) {
    let _ = stream.set_read_timeout(Some(SERVER_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SERVER_IO_TIMEOUT));
    let mut line = String::new();
    let read = {
        let mut reader = BufReader::new((&stream).take(MAX_LINE_BYTES));
        reader.read_line(&mut line)
    };
    if read.is_err() || !line.ends_with('\n') {
        write_reply(&mut stream, &error_reply("invalid or oversized request", CODE_REJECTED));
        return;
    }
    let request = match parse_open(&line) {
        Ok(request) => request,
        Err(message) => {
            write_reply(&mut stream, &error_reply(&message, CODE_REJECTED));
            return;
        }
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if requests.send(OpenRequest { request, reply: reply_tx }).is_err() {
        return;
    }
    crate::wake::wake();
    let reply = reply_rx
        .recv_timeout(APP_REPLY_WAIT)
        .unwrap_or_else(|_| error_reply("the instance did not answer", CODE_REJECTED));
    write_reply(&mut stream, &reply);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestDir, test_timeout};
    use std::sync::Barrier;

    fn request() -> LaunchRequest {
        LaunchRequest { title: Some("t".into()), ..LaunchRequest::default() }
    }

    fn quick() -> Timeouts {
        Timeouts { reply: Duration::from_millis(300), settle: Duration::from_millis(300), poll: Duration::from_millis(10) }
    }

    fn rendezvous(dir: &TestDir) -> Rendezvous {
        Rendezvous::new(dir.path().join("r"))
    }

    fn serve_one(instance: SingleInstance, answer: Value) -> std::thread::JoinHandle<(SingleInstance, Option<LaunchRequest>)> {
        std::thread::spawn(move || {
            let got = instance.requests.recv_timeout(test_timeout()).ok();
            let request = got.as_ref().map(|open| open.request.clone());
            if let Some(open) = got {
                let _ = open.reply.send(answer);
            }
            (instance, request)
        })
    }

    #[test]
    fn claiming_creates_a_private_socket_and_directory() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        let sock = std::fs::metadata(rv.sock_path()).unwrap();
        assert_eq!(sock.permissions().mode() & 0o777, 0o600);
        let parent = std::fs::metadata(&rv.dir).unwrap();
        assert_eq!(parent.permissions().mode() & 0o777, 0o700);
        let pid = std::fs::read_to_string(rv.lock_path()).unwrap();
        assert_eq!(pid.trim(), std::process::id().to_string());
        drop(instance);
    }

    #[test]
    fn a_request_reaches_the_primary_and_its_reply_comes_back() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let primary = serve_one(rv.claim().unwrap(), success_reply(json!({"tab_id": 3})));
        match rv.try_forward(&request()) {
            Forward::Done(value) => {
                assert_eq!(value["ok"], true);
                assert_eq!(value["result"]["tab_id"], 3);
            }
            other => panic!("{other:?}"),
        }
        let (_instance, seen) = primary.join().unwrap();
        assert_eq!(seen, Some(request()));
    }

    #[test]
    fn without_a_primary_there_is_nothing_to_forward_to() {
        let dir = TestDir::new("si");
        assert!(matches!(rendezvous(&dir).try_forward(&request()), Forward::NoPrimary));
    }

    #[test]
    fn an_orphan_socket_is_overwritten_by_the_next_claim() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        std::fs::create_dir_all(&rv.dir).unwrap();
        drop(UnixListener::bind(rv.sock_path()).unwrap());
        assert!(rv.sock_path().exists());
        assert!(matches!(rv.try_forward(&request()), Forward::NoPrimary));
        let primary = serve_one(rv.claim().unwrap(), success_reply(json!({})));
        assert!(matches!(rv.try_forward(&request()), Forward::Done(_)));
        primary.join().unwrap();
    }

    #[test]
    fn a_second_claim_while_the_lock_is_held_is_busy() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let _first = rv.claim().unwrap();
        assert!(matches!(rv.claim(), Err(ClaimError::Busy)));
    }

    #[test]
    fn exactly_one_of_many_simultaneous_claims_wins() {
        let dir = TestDir::new("si");
        let path = dir.path().join("r");
        let barrier = Arc::new(Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let path = path.clone();
                std::thread::spawn(move || {
                    let rv = Rendezvous::new(path);
                    barrier.wait();
                    rv.claim()
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|handle| handle.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(results.iter().filter_map(|result| result.as_ref().err()).all(|err| matches!(err, ClaimError::Busy)));
    }

    #[test]
    fn two_simultaneous_starts_give_one_primary_and_one_forwarded_request() {
        let dir = TestDir::new("si");
        let path = dir.path().join("r");
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let path = path.clone();
                std::thread::spawn(move || {
                    let rv = Rendezvous::new(path);
                    barrier.wait();
                    match rv.join(&request()) {
                        Outcome::Primary(instance) => {
                            let open = instance.requests.recv_timeout(test_timeout()).expect("the other start must be forwarded");
                            let _ = open.reply.send(success_reply(json!({})));
                            "primary"
                        }
                        Outcome::Forwarded(value) => {
                            assert_eq!(value["ok"], true);
                            "forwarded"
                        }
                        Outcome::Independent(reason) => panic!("{reason:?}"),
                    }
                })
            })
            .collect();
        let mut kinds: Vec<_> = handles.into_iter().map(|handle| handle.join().unwrap()).collect();
        kinds.sort();
        assert_eq!(kinds, ["forwarded", "primary"]);
    }

    #[test]
    fn a_held_lock_without_a_socket_ends_in_an_independent_start_after_the_settle_time() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir).with_timeouts(quick());
        std::fs::create_dir_all(&rv.dir).unwrap();
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(rv.lock_path()).unwrap();
        let _held = Flock::lock(file, FlockArg::LockExclusiveNonblock).unwrap();
        let started = Instant::now();
        assert!(matches!(rv.join(&request()), Outcome::Independent(Reason::Busy)));
        assert!(started.elapsed() >= Duration::from_millis(300));
    }

    #[test]
    fn a_primary_that_never_answers_ends_in_an_independent_start() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir).with_timeouts(quick());
        std::fs::create_dir_all(&rv.dir).unwrap();
        let listener = UnixListener::bind(rv.sock_path()).unwrap();
        let silent = std::thread::spawn(move || {
            let held = listener.accept().map(|(stream, _)| stream);
            std::thread::sleep(Duration::from_millis(700));
            drop(held);
        });
        assert!(matches!(rv.join(&request()), Outcome::Independent(Reason::Silent)));
        silent.join().unwrap();
    }

    #[test]
    fn joining_without_a_primary_becomes_the_primary_and_dropping_removes_the_socket() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let Outcome::Primary(instance) = rv.join(&request()) else {
            panic!("expected to become the primary");
        };
        assert!(rv.sock_path().exists());
        drop(instance);
        assert!(!rv.sock_path().exists());
        assert!(matches!(rv.try_forward(&request()), Forward::NoPrimary));
    }

    #[test]
    fn dropping_a_primary_whose_socket_was_replaced_leaves_the_new_socket_alone() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        std::fs::remove_file(rv.sock_path()).unwrap();
        let _replacement = UnixListener::bind(rv.sock_path()).unwrap();
        drop(instance);
        assert!(rv.sock_path().exists());
    }

    #[test]
    fn an_oversized_line_is_rejected_and_never_reaches_the_app() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        let mut stream = UnixStream::connect(rv.sock_path()).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let blob = vec![b'a'; 100 * 1024];
        let _ = stream.write_all(&blob);
        let _ = stream.write_all(b"\n");
        let mut reply = String::new();
        let _ = BufReader::new(&stream).read_line(&mut reply);
        if !reply.is_empty() {
            assert!(reply.contains("\"ok\":false"), "{reply}");
        }
        assert!(instance.requests.recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn malformed_or_wrong_version_requests_are_rejected() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        for text in ["not json", "{\"v\":2,\"op\":\"open\",\"request\":{}}", "{\"v\":1,\"op\":\"nope\"}", "{\"v\":1,\"op\":\"open\"}"] {
            let mut stream = UnixStream::connect(rv.sock_path()).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            stream.write_all(format!("{text}\n").as_bytes()).unwrap();
            let mut reply = String::new();
            BufReader::new(&stream).read_line(&mut reply).unwrap();
            let value: Value = serde_json::from_str(&reply).unwrap();
            assert_eq!(value["ok"], false, "{text}");
            assert_eq!(value["code"], CODE_REJECTED);
        }
        assert!(instance.requests.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_peer_with_another_uid_is_dropped_without_an_answer() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir).with_timeouts(quick());
        let instance = rv.claim_as(Uid::from_raw(Uid::current().as_raw().wrapping_add(1))).unwrap();
        assert!(matches!(rv.try_forward(&request()), Forward::Silent));
        assert!(instance.requests.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_dead_primarys_lock_is_released_so_the_next_start_takes_over() {
        let dir = TestDir::new("si");
        let rv = rendezvous(&dir);
        drop(rv.claim().unwrap());
        assert!(rv.lock_path().exists());
        let again = rv.claim();
        assert!(again.is_ok());
    }
}
