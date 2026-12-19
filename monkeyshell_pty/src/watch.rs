use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const DRAIN_WAIT: Duration = Duration::from_millis(25);

struct Shared {
    fds: Mutex<Vec<RawFd>>,
    pending: Mutex<bool>,
    drained: Condvar,
    stop: AtomicBool,
}

pub struct PtyWatch {
    shared: Arc<Shared>,
    interrupt: UnixStream,
}

fn ready_flags(revents: i16) -> (bool, bool) {
    let readable = revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0;
    let invalid = revents & libc::POLLNVAL != 0;
    (readable, invalid)
}

fn run(shared: Arc<Shared>, mut wake: UnixStream, on_ready: impl Fn()) {
    let mut scratch = [0u8; 64];
    while !shared.stop.load(Ordering::Relaxed) {
        let fds = shared.fds.lock().map(|guard| guard.clone()).unwrap_or_default();
        let mut polled: Vec<libc::pollfd> =
            fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
        polled.push(libc::pollfd { fd: wake.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        let count = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, -1) };
        if count < 0 {
            if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                std::thread::sleep(Duration::from_millis(10));
            }
            continue;
        }
        let interrupted = polled.last().is_some_and(|entry| entry.revents & libc::POLLIN != 0);
        if interrupted {
            while matches!(wake.read(&mut scratch), Ok(n) if n > 0) {}
            continue;
        }
        let mut ready = false;
        let mut invalid = false;
        for entry in &polled[..fds.len()] {
            let (readable, bad) = ready_flags(entry.revents);
            ready |= readable;
            invalid |= bad;
        }
        if ready {
            let mut pending = match shared.pending.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if !*pending {
                *pending = true;
                on_ready();
            }
            let waited = shared.drained.wait_timeout_while(pending, DRAIN_WAIT, |still| *still);
            if waited.is_err() {
                return;
            }
        } else if invalid {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl PtyWatch {
    pub fn spawn(on_ready: impl Fn() + Send + 'static) -> std::io::Result<PtyWatch> {
        let (interrupt, wake) = UnixStream::pair()?;
        interrupt.set_nonblocking(true)?;
        wake.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            fds: Mutex::new(Vec::new()),
            pending: Mutex::new(false),
            drained: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        std::thread::Builder::new().name("pty-watch".to_string()).spawn(move || run(thread_shared, wake, on_ready))?;
        Ok(PtyWatch { shared, interrupt })
    }

    pub fn set_fds(&self, fds: Vec<RawFd>) {
        if let Ok(mut guard) = self.shared.fds.lock() {
            *guard = fds;
        }
        let _ = (&self.interrupt).write(&[1]);
    }

    pub fn drained(&self) {
        if let Ok(mut pending) = self.shared.pending.lock() {
            *pending = false;
        }
        self.shared.drained.notify_all();
    }
}

impl Drop for PtyWatch {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let _ = (&self.interrupt).write(&[1]);
        self.shared.drained.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    fn counter() -> (Arc<AtomicUsize>, impl Fn() + Send + 'static) {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        (count, move || {
            seen.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn wait_for(limit: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        condition()
    }

    #[test]
    fn readiness_flags_treat_hangup_and_error_as_readable_and_nval_as_invalid() {
        assert_eq!(ready_flags(libc::POLLIN), (true, false));
        assert_eq!(ready_flags(libc::POLLHUP), (true, false));
        assert_eq!(ready_flags(libc::POLLERR), (true, false));
        assert_eq!(ready_flags(libc::POLLNVAL), (false, true));
        assert_eq!(ready_flags(0), (false, false));
    }

    #[test]
    fn data_on_a_watched_fd_fires_the_callback_once_until_drained() {
        let (count, on_ready) = counter();
        let watch = PtyWatch::spawn(on_ready).unwrap();
        let (mut writer, reader) = UnixStream::pair().unwrap();
        watch.set_fds(vec![reader.as_raw_fd()]);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        writer.write_all(b"x").unwrap();
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) == 1));
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        watch.drained();
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) >= 2));
    }

    #[test]
    fn a_fd_added_while_the_thread_is_blocked_is_picked_up() {
        let (count, on_ready) = counter();
        let watch = PtyWatch::spawn(on_ready).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        let (mut writer, reader) = UnixStream::pair().unwrap();
        watch.set_fds(vec![reader.as_raw_fd()]);
        writer.write_all(b"x").unwrap();
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) == 1));
    }

    #[test]
    fn a_closed_fd_does_not_spin_the_thread() {
        let (count, on_ready) = counter();
        let watch = PtyWatch::spawn(on_ready).unwrap();
        let (_writer, reader) = UnixStream::pair().unwrap();
        let fd = reader.as_raw_fd();
        drop(reader);
        watch.set_fds(vec![fd]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn dropping_the_watch_stops_the_thread() {
        let (count, on_ready) = counter();
        let watch = PtyWatch::spawn(on_ready).unwrap();
        let (mut writer, reader) = UnixStream::pair().unwrap();
        watch.set_fds(vec![reader.as_raw_fd()]);
        drop(watch);
        std::thread::sleep(Duration::from_millis(50));
        let _ = writer.write_all(b"x");
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }
}
