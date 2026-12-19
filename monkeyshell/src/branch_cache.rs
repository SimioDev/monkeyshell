use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crate::git_changes::PaneBranch;

pub(crate) const BRANCH_TTL: Duration = Duration::from_secs(4);
const MAX_ENTRIES: usize = 64;
const MAX_IN_FLIGHT: usize = 4;

type Loader = fn(&Path) -> Option<PaneBranch>;

struct Entry {
    value: Option<PaneBranch>,
    fetched: Option<Instant>,
    pending: bool,
}

impl BranchCache {
    pub(crate) fn idle(&self) -> bool {
        self.in_flight == 0
    }
}

pub(crate) struct BranchCache {
    entries: HashMap<PathBuf, Entry>,
    tx: Sender<(PathBuf, Option<PaneBranch>)>,
    rx: Receiver<(PathBuf, Option<PaneBranch>)>,
    in_flight: usize,
    loader: Loader,
}

impl Default for BranchCache {
    fn default() -> Self {
        BranchCache::with_loader(crate::git_changes::read_pane_branch)
    }
}

impl BranchCache {
    pub(crate) fn with_loader(loader: Loader) -> BranchCache {
        let (tx, rx) = channel();
        BranchCache { entries: HashMap::new(), tx, rx, in_flight: 0, loader }
    }

    pub(crate) fn lookup(&mut self, dir: &Path, now: Instant) -> Option<PaneBranch> {
        let entry = self.entries.entry(dir.to_path_buf()).or_insert(Entry { value: None, fetched: None, pending: false });
        let stale = entry.fetched.is_none_or(|at| now.saturating_duration_since(at) >= BRANCH_TTL);
        if stale && !entry.pending && self.in_flight < MAX_IN_FLIGHT {
            let tx = self.tx.clone();
            let loader = self.loader;
            let path = dir.to_path_buf();
            let spawned = std::thread::Builder::new().name("branch-lookup".to_string()).spawn(move || {
                let result = loader(&path);
                let _ = tx.send((path, result));
            });
            if spawned.is_ok() {
                entry.pending = true;
                self.in_flight += 1;
            }
        }
        entry.value.clone()
    }

    pub(crate) fn poll(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while let Ok((path, result)) = self.rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            if let Some(entry) = self.entries.get_mut(&path) {
                entry.pending = false;
                entry.fetched = Some(now);
                if entry.value != result {
                    entry.value = result;
                    changed = true;
                }
            }
        }
        self.prune();
        changed
    }

    fn prune(&mut self) {
        while self.entries.len() > MAX_ENTRIES {
            let oldest = self
                .entries
                .iter()
                .filter(|(_, entry)| !entry.pending)
                .min_by_key(|(_, entry)| entry.fetched)
                .map(|(path, _)| path.clone());
            match oldest {
                Some(path) => {
                    self.entries.remove(&path);
                }
                None => break,
            }
        }
    }
}

pub(crate) fn branch_label(branch: &PaneBranch) -> String {
    if branch.agent_worktree {
        format!("{} (agent)", branch.name)
    } else {
        branch.name.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    fn counting_loader(path: &Path) -> Option<PaneBranch> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        if path.ends_with("none") {
            None
        } else {
            Some(PaneBranch { name: "main".to_string(), agent_worktree: false })
        }
    }

    fn settle(cache: &mut BranchCache, now: Instant) -> bool {
        let mut changed = false;
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            changed |= cache.poll(now);
            cache.in_flight == 0
        });
        changed
    }

    #[test]
    fn the_first_lookup_returns_nothing_and_loads_in_a_thread() {
        let mut cache = BranchCache::with_loader(|_| Some(PaneBranch { name: "dev".to_string(), agent_worktree: true }));
        let now = Instant::now();
        assert_eq!(cache.lookup(Path::new("/r"), now), None);
        assert!(settle(&mut cache, now));
        let branch = cache.lookup(Path::new("/r"), now).unwrap();
        assert_eq!(branch_label(&branch), "dev (agent)");
    }

    static TTL_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn ttl_counting_loader(_: &Path) -> Option<PaneBranch> {
        TTL_CALLS.fetch_add(1, Ordering::SeqCst);
        Some(PaneBranch { name: "main".to_string(), agent_worktree: false })
    }

    #[test]
    fn a_fresh_entry_is_not_reloaded_until_the_ttl_expires() {
        TTL_CALLS.store(0, Ordering::SeqCst);
        let mut cache = BranchCache::with_loader(ttl_counting_loader);
        let t0 = Instant::now();
        cache.lookup(Path::new("/ttl"), t0);
        settle(&mut cache, t0);
        for _ in 0..50 {
            cache.lookup(Path::new("/ttl"), t0 + Duration::from_secs(1));
        }
        settle(&mut cache, t0);
        assert_eq!(TTL_CALLS.load(Ordering::SeqCst), 1);
        cache.lookup(Path::new("/ttl"), t0 + BRANCH_TTL + Duration::from_secs(1));
        settle(&mut cache, t0 + BRANCH_TTL + Duration::from_secs(1));
        assert_eq!(TTL_CALLS.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_pending_lookup_is_not_duplicated() {
        fn slow(_: &Path) -> Option<PaneBranch> {
            std::thread::sleep(Duration::from_millis(100));
            None
        }
        let mut cache = BranchCache::with_loader(slow);
        let now = Instant::now();
        for _ in 0..20 {
            cache.lookup(Path::new("/slow"), now);
        }
        assert_eq!(cache.in_flight, 1);
        settle(&mut cache, now);
    }

    #[test]
    fn a_directory_that_is_not_a_repo_stays_empty_and_reports_no_change() {
        let mut cache = BranchCache::with_loader(counting_loader);
        let now = Instant::now();
        cache.lookup(Path::new("/x/none"), now);
        assert!(!settle(&mut cache, now));
        assert_eq!(cache.lookup(Path::new("/x/none"), now), None);
    }

    #[test]
    fn the_cache_stays_bounded() {
        let mut cache = BranchCache::with_loader(counting_loader);
        let now = Instant::now();
        for i in 0..(MAX_ENTRIES * 3) {
            cache.lookup(Path::new(&format!("/many/{i}")), now);
            settle(&mut cache, now);
        }
        assert!(cache.entries.len() <= MAX_ENTRIES + MAX_IN_FLIGHT);
    }

    #[test]
    fn labels_mark_agent_worktrees() {
        assert_eq!(branch_label(&PaneBranch { name: "main".into(), agent_worktree: false }), "main");
        assert_eq!(branch_label(&PaneBranch { name: "main".into(), agent_worktree: true }), "main (agent)");
    }
}
