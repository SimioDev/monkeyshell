use std::collections::{BTreeSet, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub(crate) type ChannelId = u64;

const DRAIN_WAIT: Duration = Duration::from_millis(25);

#[derive(Default)]
struct HubState {
    ready: BTreeSet<ChannelId>,
    generation: u64,
}

#[derive(Default)]
pub(crate) struct ReadyHub {
    state: Mutex<HubState>,
    changed: Condvar,
    next_id: AtomicUsize,
}

impl ReadyHub {
    pub(crate) fn new() -> Arc<ReadyHub> {
        Arc::new(ReadyHub::default())
    }

    pub(crate) fn allocate_id(&self) -> ChannelId {
        self.next_id.fetch_add(1, Ordering::Relaxed) as ChannelId + 1
    }

    fn mark(&self, id: ChannelId) {
        if let Ok(mut state) = self.state.lock() {
            state.ready.insert(id);
            self.changed.notify_all();
        }
    }

    fn clear(&self, id: ChannelId) {
        if let Ok(mut state) = self.state.lock() {
            state.ready.remove(&id);
        }
    }

    fn bump(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = state.generation.wrapping_add(1);
            self.changed.notify_all();
        }
    }

    fn wait(&self, watched: &[ChannelId], seen_generation: u64) -> Option<(bool, u64)> {
        let state = self.state.lock().ok()?;
        let state = self
            .changed
            .wait_while(state, |state| {
                state.generation == seen_generation && !watched.iter().any(|id| state.ready.contains(id))
            })
            .ok()?;
        let ready = watched.iter().any(|id| state.ready.contains(id));
        Some((ready, state.generation))
    }

    #[cfg(test)]
    fn is_ready(&self, id: ChannelId) -> bool {
        self.state.lock().is_ok_and(|state| state.ready.contains(&id))
    }
}

#[cfg(windows)]
pub(crate) fn global_hub() -> &'static Arc<ReadyHub> {
    static HUB: std::sync::OnceLock<Arc<ReadyHub>> = std::sync::OnceLock::new();
    HUB.get_or_init(ReadyHub::new)
}

pub(crate) struct InboxSender {
    id: ChannelId,
    hub: Arc<ReadyHub>,
    pending: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
    tx: Sender<Vec<u8>>,
}

impl InboxSender {
    #[cfg(any(windows, test))]
    pub(crate) fn push_bounded(&self, chunk: Vec<u8>, cap: usize) -> bool {
        while self.pending.load(Ordering::SeqCst) >= cap {
            if self.closed.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.push(chunk)
    }

    pub(crate) fn push(&self, chunk: Vec<u8>) -> bool {
        if chunk.is_empty() {
            return true;
        }
        self.pending.fetch_add(chunk.len(), Ordering::SeqCst);
        let len = chunk.len();
        if self.tx.send(chunk).is_err() {
            self.pending.fetch_sub(len, Ordering::SeqCst);
            return false;
        }
        self.hub.mark(self.id);
        true
    }
}

pub(crate) struct Inbox {
    id: ChannelId,
    hub: Arc<ReadyHub>,
    pending: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
    rx: Receiver<Vec<u8>>,
    leftover: VecDeque<u8>,
}

pub(crate) fn inbox(hub: &Arc<ReadyHub>) -> (InboxSender, Inbox) {
    let id = hub.allocate_id();
    let pending = Arc::new(AtomicUsize::new(0));
    let closed = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    (
        InboxSender { id, hub: Arc::clone(hub), pending: Arc::clone(&pending), closed: Arc::clone(&closed), tx },
        Inbox { id, hub: Arc::clone(hub), pending, closed, rx, leftover: VecDeque::new() },
    )
}

impl Inbox {
    pub(crate) fn id(&self) -> ChannelId {
        self.id
    }

    pub(crate) fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.leftover.is_empty() {
            match self.rx.try_recv() {
                Ok(chunk) => self.leftover.extend(chunk),
                Err(TryRecvError::Empty) => {
                    self.settle();
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                Err(TryRecvError::Disconnected) => return Err(io::ErrorKind::BrokenPipe.into()),
            }
        }
        let count = buf.len().min(self.leftover.len());
        for slot in buf.iter_mut().take(count) {
            *slot = self.leftover.pop_front().unwrap_or(0);
        }
        self.pending.fetch_sub(count, Ordering::SeqCst);
        if self.leftover.is_empty() {
            self.settle();
        }
        Ok(count)
    }

    fn settle(&self) {
        if self.pending.load(Ordering::SeqCst) == 0 {
            self.hub.clear(self.id);
            if self.pending.load(Ordering::SeqCst) != 0 {
                self.hub.mark(self.id);
            }
        }
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        self.hub.clear(self.id);
        self.hub.bump();
    }
}

pub(crate) struct WriteGate {
    cap: usize,
    queued: AtomicUsize,
    broken: AtomicBool,
}

impl WriteGate {
    pub(crate) fn new(cap: usize) -> Arc<WriteGate> {
        Arc::new(WriteGate { cap, queued: AtomicUsize::new(0), broken: AtomicBool::new(false) })
    }

    pub(crate) fn reserve(&self, wanted: usize) -> io::Result<usize> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let mut queued = self.queued.load(Ordering::SeqCst);
        loop {
            let granted = wanted.min(self.cap.saturating_sub(queued));
            match self.queued.compare_exchange(queued, queued + granted, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return Ok(granted),
                Err(current) => queued = current,
            }
        }
    }

    pub(crate) fn release(&self, count: usize) {
        let mut queued = self.queued.load(Ordering::SeqCst);
        loop {
            match self.queued.compare_exchange(queued, queued.saturating_sub(count), Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return,
                Err(current) => queued = current,
            }
        }
    }

    pub(crate) fn mark_broken(&self) {
        self.broken.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn queued(&self) -> usize {
        self.queued.load(Ordering::SeqCst)
    }
}

struct WatchShared {
    ids: Mutex<Vec<ChannelId>>,
    pending: Mutex<bool>,
    drained: Condvar,
    stop: AtomicBool,
}

pub(crate) struct ChannelWatch {
    shared: Arc<WatchShared>,
    hub: Arc<ReadyHub>,
}

fn run(shared: Arc<WatchShared>, hub: Arc<ReadyHub>, on_ready: impl Fn()) {
    let mut seen_generation = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        let ids = shared.ids.lock().map(|guard| guard.clone()).unwrap_or_default();
        let Some((ready, generation)) = hub.wait(&ids, seen_generation) else {
            return;
        };
        seen_generation = generation;
        if shared.stop.load(Ordering::Relaxed) {
            return;
        }
        if !ready {
            continue;
        }
        let Ok(mut pending) = shared.pending.lock() else {
            return;
        };
        if !*pending {
            *pending = true;
            on_ready();
        }
        if shared.drained.wait_timeout_while(pending, DRAIN_WAIT, |still| *still).is_err() {
            return;
        }
    }
}

impl ChannelWatch {
    pub(crate) fn spawn(hub: Arc<ReadyHub>, on_ready: impl Fn() + Send + 'static) -> io::Result<ChannelWatch> {
        let shared = Arc::new(WatchShared {
            ids: Mutex::new(Vec::new()),
            pending: Mutex::new(false),
            drained: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        let thread_hub = Arc::clone(&hub);
        std::thread::Builder::new()
            .name("pty-watch".to_string())
            .spawn(move || run(thread_shared, thread_hub, on_ready))?;
        Ok(ChannelWatch { shared, hub })
    }

    pub(crate) fn set_ids(&self, ids: Vec<ChannelId>) {
        if let Ok(mut guard) = self.shared.ids.lock() {
            *guard = ids;
        }
        self.hub.bump();
    }

    pub(crate) fn drained(&self) {
        if let Ok(mut pending) = self.shared.pending.lock() {
            *pending = false;
        }
        self.shared.drained.notify_all();
    }
}

impl Drop for ChannelWatch {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.hub.bump();
        self.shared.drained.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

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

    fn counter() -> (Arc<AtomicUsize>, impl Fn() + Send + 'static) {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        (count, move || {
            seen.fetch_add(1, Ordering::SeqCst);
        })
    }

    #[test]
    fn an_inbox_returns_would_block_until_bytes_arrive() {
        let hub = ReadyHub::new();
        let (tx, mut rx) = inbox(&hub);
        let mut buf = [0u8; 8];
        assert_eq!(rx.read(&mut buf).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert!(tx.push(b"abc".to_vec()));
        assert!(hub.is_ready(rx.id()));
        assert_eq!(rx.read(&mut buf).unwrap(), 3);
        assert_eq!(&buf[..3], b"abc");
        assert!(!hub.is_ready(rx.id()));
    }

    #[test]
    fn a_chunk_larger_than_the_buffer_is_delivered_in_order_across_reads() {
        let hub = ReadyHub::new();
        let (tx, mut rx) = inbox(&hub);
        tx.push(b"abcdefg".to_vec());
        tx.push(b"hi".to_vec());
        let mut buf = [0u8; 3];
        let mut out = Vec::new();
        for _ in 0..3 {
            let n = rx.read(&mut buf).unwrap();
            out.extend_from_slice(&buf[..n]);
            if n == 3 {
                assert!(hub.is_ready(rx.id()));
            }
        }
        let n = rx.read(&mut buf).unwrap();
        out.extend_from_slice(&buf[..n]);
        assert_eq!(out, b"abcdefghi");
        assert!(!hub.is_ready(rx.id()));
    }

    #[test]
    fn empty_chunks_are_ignored_and_a_dropped_sender_reports_a_broken_pipe_once_drained() {
        let hub = ReadyHub::new();
        let (tx, mut rx) = inbox(&hub);
        assert!(tx.push(Vec::new()));
        assert!(!hub.is_ready(rx.id()));
        tx.push(b"z".to_vec());
        drop(tx);
        let mut buf = [0u8; 4];
        assert_eq!(rx.read(&mut buf).unwrap(), 1);
        assert_eq!(rx.read(&mut buf).unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(rx.read(&mut []).unwrap(), 0);
    }

    #[test]
    fn pushing_to_a_dropped_inbox_fails() {
        let hub = ReadyHub::new();
        let (tx, rx) = inbox(&hub);
        let id = rx.id();
        drop(rx);
        assert!(!tx.push(b"x".to_vec()));
        assert!(!hub.is_ready(id));
    }

    #[test]
    fn a_bounded_push_waits_for_the_reader_to_make_room() {
        let hub = ReadyHub::new();
        let (tx, mut rx) = inbox(&hub);
        assert!(tx.push_bounded(vec![0; 8], 8));
        let pusher = std::thread::spawn(move || tx.push_bounded(vec![1; 4], 8));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!pusher.is_finished());
        let mut buf = [0u8; 16];
        assert_eq!(rx.read(&mut buf).unwrap(), 8);
        assert!(pusher.join().unwrap());
        assert_eq!(rx.read(&mut buf).unwrap(), 4);
    }

    #[test]
    fn a_bounded_push_gives_up_when_the_inbox_is_dropped() {
        let hub = ReadyHub::new();
        let (tx, rx) = inbox(&hub);
        assert!(tx.push_bounded(vec![0; 8], 8));
        let pusher = std::thread::spawn(move || tx.push_bounded(vec![1; 4], 8));
        std::thread::sleep(Duration::from_millis(30));
        drop(rx);
        assert!(!pusher.join().unwrap());
    }

    #[test]
    fn the_write_gate_grants_up_to_its_cap_and_frees_on_release() {
        let gate = WriteGate::new(10);
        assert_eq!(gate.reserve(4).unwrap(), 4);
        assert_eq!(gate.reserve(100).unwrap(), 6);
        assert_eq!(gate.reserve(1).unwrap(), 0);
        gate.release(5);
        assert_eq!(gate.queued(), 5);
        assert_eq!(gate.reserve(100).unwrap(), 5);
        gate.release(1000);
        assert_eq!(gate.queued(), 0);
    }

    #[test]
    fn a_broken_write_gate_rejects_reservations() {
        let gate = WriteGate::new(10);
        gate.mark_broken();
        assert_eq!(gate.reserve(1).unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn data_on_a_watched_channel_fires_once_until_drained() {
        let hub = ReadyHub::new();
        let (count, on_ready) = counter();
        let watch = ChannelWatch::spawn(Arc::clone(&hub), on_ready).unwrap();
        let (tx, rx) = inbox(&hub);
        watch.set_ids(vec![rx.id()]);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        tx.push(b"x".to_vec());
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) == 1));
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        watch.drained();
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) >= 2));
    }

    #[test]
    fn data_that_arrived_before_the_channel_was_watched_fires_on_set_ids() {
        let hub = ReadyHub::new();
        let (count, on_ready) = counter();
        let watch = ChannelWatch::spawn(Arc::clone(&hub), on_ready).unwrap();
        let (tx, rx) = inbox(&hub);
        tx.push(b"x".to_vec());
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        watch.set_ids(vec![rx.id()]);
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) == 1));
    }

    #[test]
    fn channels_that_are_not_watched_do_not_fire() {
        let hub = ReadyHub::new();
        let (count, on_ready) = counter();
        let watch = ChannelWatch::spawn(Arc::clone(&hub), on_ready).unwrap();
        let (watched_tx, watched_rx) = inbox(&hub);
        let (other_tx, _other_rx) = inbox(&hub);
        watch.set_ids(vec![watched_rx.id()]);
        other_tx.push(b"x".to_vec());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        watched_tx.push(b"y".to_vec());
        assert!(wait_for(Duration::from_secs(2), || count.load(Ordering::SeqCst) == 1));
    }

    #[test]
    fn dropping_the_watch_stops_the_thread() {
        let hub = ReadyHub::new();
        let (count, on_ready) = counter();
        let watch = ChannelWatch::spawn(Arc::clone(&hub), on_ready).unwrap();
        let (tx, rx) = inbox(&hub);
        watch.set_ids(vec![rx.id()]);
        drop(watch);
        std::thread::sleep(Duration::from_millis(50));
        tx.push(b"x".to_vec());
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn reading_everything_before_the_watch_looks_leaves_nothing_to_fire() {
        let hub = ReadyHub::new();
        let (count, on_ready) = counter();
        let watch = ChannelWatch::spawn(Arc::clone(&hub), on_ready).unwrap();
        let (tx, mut rx) = inbox(&hub);
        tx.push(b"x".to_vec());
        let mut buf = [0u8; 4];
        rx.read(&mut buf).unwrap();
        watch.set_ids(vec![rx.id()]);
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }
}
