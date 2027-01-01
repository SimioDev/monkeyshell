use std::fs::OpenOptions;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use monkeyshell_platform::instance::{FileLock, LockError};
use monkeyshell_platform::pipe::{PipeListener, PipeStream, pipe_name};
use serde_json::Value;

use crate::cli::LaunchRequest;
pub use crate::single_instance_common::*;
use crate::single_instance_common::{exchange, serve};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);

pub struct SingleInstance {
    pub requests: Receiver<OpenRequest>,
    _lock: FileLock,
    pipe: String,
    stop: Arc<AtomicBool>,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for _ in 0..2 {
            let _ = PipeStream::connect(&self.pipe, CONNECT_TIMEOUT);
        }
    }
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

impl Rendezvous {
    pub fn new(dir: PathBuf) -> Rendezvous {
        Rendezvous { dir, timeouts: Timeouts::default() }
    }

    #[cfg(test)]
    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Rendezvous {
        self.timeouts = timeouts;
        self
    }

    fn lock_path(&self) -> PathBuf {
        self.dir.join("main.lock")
    }

    fn pipe(&self) -> std::io::Result<String> {
        pipe_name("monkeyshell", &self.dir.to_string_lossy().to_lowercase())
    }

    pub fn claim(&self) -> Result<SingleInstance, ClaimError> {
        std::fs::create_dir_all(&self.dir).map_err(|_| ClaimError::Unavailable)?;
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.lock_path())
            .map_err(|_| ClaimError::Unavailable)?;
        let mut lock = match FileLock::try_exclusive(lock_file) {
            Ok(lock) => lock,
            Err(LockError::Busy) => return Err(ClaimError::Busy),
            Err(_) => return Err(ClaimError::Unavailable),
        };
        lock.record_owner(&std::process::id().to_string());

        let pipe = self.pipe().map_err(|_| ClaimError::Unavailable)?;
        let listener = PipeListener::bind(&pipe).map_err(|_| ClaimError::Unavailable)?;
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        std::thread::spawn(move || accept_loop(listener, tx, thread_stop));
        Ok(SingleInstance { requests: rx, _lock: lock, pipe, stop })
    }

    pub fn try_forward(&self, request: &LaunchRequest) -> Forward {
        let Ok(pipe) = self.pipe() else {
            return Forward::NoPrimary;
        };
        let mut stream = match PipeStream::connect(&pipe, self.timeouts.reply) {
            Ok(stream) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => return Forward::Silent,
            Err(_) => return Forward::NoPrimary,
        };
        if !stream.server_is_current_user() {
            return Forward::Silent;
        }
        stream.set_write_timeout(Some(self.timeouts.reply));
        stream.set_read_timeout(Some(self.timeouts.reply));
        let Ok(reader) = stream.try_clone() else {
            return Forward::Silent;
        };
        exchange(request, stream, reader)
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

fn accept_loop(mut listener: PipeListener, requests: Sender<OpenRequest>, stop: Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    loop {
        let accepted = listener.accept();
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = accepted else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if !stream.client_is_current_user() {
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

fn handle_connection(mut stream: PipeStream, requests: Sender<OpenRequest>) {
    stream.set_read_timeout(Some(SERVER_IO_TIMEOUT));
    stream.set_write_timeout(Some(SERVER_IO_TIMEOUT));
    let Ok(reader) = stream.try_clone() else {
        return;
    };
    serve(reader, stream, &requests);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestDir, test_timeout};
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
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
    fn claiming_records_the_owner_pid_in_the_lock_file() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        let pid = std::fs::read_to_string(rv.lock_path()).unwrap();
        assert_eq!(pid.trim(), std::process::id().to_string());
        drop(instance);
    }

    #[test]
    fn a_request_reaches_the_primary_and_its_reply_comes_back() {
        let dir = TestDir::new("siw");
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
        let dir = TestDir::new("siw");
        assert!(matches!(rendezvous(&dir).try_forward(&request()), Forward::NoPrimary));
    }

    #[test]
    fn a_second_claim_while_the_lock_is_held_is_busy() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir);
        let _first = rv.claim().unwrap();
        assert!(matches!(rv.claim(), Err(ClaimError::Busy)));
    }

    #[test]
    fn exactly_one_of_many_simultaneous_claims_wins() {
        let dir = TestDir::new("siw");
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
        let dir = TestDir::new("siw");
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
    fn a_held_lock_without_a_pipe_ends_in_an_independent_start_after_the_settle_time() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir).with_timeouts(quick());
        std::fs::create_dir_all(&rv.dir).unwrap();
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(rv.lock_path()).unwrap();
        let _held = FileLock::try_exclusive(file).unwrap();
        let started = Instant::now();
        assert!(matches!(rv.join(&request()), Outcome::Independent(Reason::Busy)));
        assert!(started.elapsed() >= Duration::from_millis(300));
    }

    #[test]
    fn joining_without_a_primary_becomes_the_primary_and_dropping_releases_the_name() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir);
        let Outcome::Primary(instance) = rv.join(&request()) else {
            panic!("expected to become the primary");
        };
        assert!(matches!(rv.claim(), Err(ClaimError::Busy)));
        drop(instance);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(rv.try_forward(&request()), Forward::NoPrimary) {
            assert!(Instant::now() < deadline, "the pipe outlived the primary");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(rv.claim().is_ok());
    }

    #[test]
    fn a_primary_that_never_answers_ends_in_an_independent_start() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir).with_timeouts(quick());
        let instance = rv.claim().unwrap();
        assert!(matches!(rv.join(&request()), Outcome::Independent(Reason::Silent)));
        drop(instance);
    }

    #[test]
    fn an_oversized_line_is_rejected_and_never_reaches_the_app() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        let mut stream = PipeStream::connect(&rv.pipe().unwrap(), Duration::from_secs(5)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5)));
        stream.set_write_timeout(Some(Duration::from_secs(5)));
        let blob = vec![b'a'; 100 * 1024];
        let _ = stream.write_all(&blob);
        let _ = stream.write_all(b"\n");
        let mut reply = String::new();
        let _ = BufReader::new(&mut stream).read_line(&mut reply);
        if !reply.is_empty() {
            assert!(reply.contains("\"ok\":false"), "{reply}");
        }
        assert!(instance.requests.recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn malformed_or_wrong_version_requests_are_rejected() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir);
        let instance = rv.claim().unwrap();
        for text in ["not json", "{\"v\":2,\"op\":\"open\",\"request\":{}}", "{\"v\":1,\"op\":\"nope\"}", "{\"v\":1,\"op\":\"open\"}"] {
            let mut stream = PipeStream::connect(&rv.pipe().unwrap(), Duration::from_secs(5)).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5)));
            stream.write_all(format!("{text}\n").as_bytes()).unwrap();
            let mut reply = String::new();
            BufReader::new(&mut stream).read_line(&mut reply).unwrap();
            let value: Value = serde_json::from_str(&reply).unwrap();
            assert_eq!(value["ok"], false, "{text}");
            assert_eq!(value["code"], CODE_REJECTED);
        }
        assert!(instance.requests.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_dead_primarys_lock_is_released_so_the_next_start_takes_over() {
        let dir = TestDir::new("siw");
        let rv = rendezvous(&dir);
        drop(rv.claim().unwrap());
        assert!(rv.lock_path().exists());
        let start = std::time::Instant::now();
        let mut claimed = false;
        while start.elapsed() < Duration::from_secs(3) {
            if rv.claim().is_ok() {
                claimed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(claimed, "the next start could not take over within three seconds");
    }
}
