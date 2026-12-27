use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::Item;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SourceKey {
    Git,
    Npm,
    Make,
    Just,
    Cargo,
    Ssh,
    Kube,
}

const MAX_ENTRIES: usize = 64;

struct Entry {
    at: Instant,
    items: Arc<Vec<Item>>,
}

#[derive(Default)]
pub(crate) struct Cache {
    entries: HashMap<(SourceKey, PathBuf), Entry>,
}

impl Cache {
    pub(crate) fn get_or_load(
        &mut self,
        source: SourceKey,
        dir: PathBuf,
        ttl: Duration,
        now: Instant,
        load: impl FnOnce() -> Vec<Item>,
    ) -> Arc<Vec<Item>> {
        let key = (source, dir);
        if let Some(entry) = self.entries.get(&key)
            && now.saturating_duration_since(entry.at) < ttl
        {
            return entry.items.clone();
        }
        let items = Arc::new(load());
        if self.entries.len() >= MAX_ENTRIES
            && !self.entries.contains_key(&key)
            && let Some(oldest) = self.entries.iter().min_by_key(|(_, entry)| entry.at).map(|(key, _)| key.clone())
        {
            self.entries.remove(&oldest);
        }
        self.entries.insert(key, Entry { at: now, items: items.clone() });
        items
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::Kind;

    fn items(label: &str) -> Vec<Item> {
        vec![Item::new(label, Kind::Branch, "")]
    }

    #[test]
    fn a_fresh_entry_is_reused_and_an_expired_one_reloaded() {
        let mut cache = Cache::default();
        let t0 = Instant::now();
        let dir = PathBuf::from("/x");
        let mut loads = 0;
        let ttl = Duration::from_secs(2);
        let first = cache.get_or_load(SourceKey::Git, dir.clone(), ttl, t0, || {
            loads += 1;
            items("a")
        });
        assert_eq!(first[0].value, "a");
        let second = cache.get_or_load(SourceKey::Git, dir.clone(), ttl, t0 + Duration::from_secs(1), || {
            loads += 1;
            items("b")
        });
        assert_eq!(second[0].value, "a");
        let third = cache.get_or_load(SourceKey::Git, dir.clone(), ttl, t0 + Duration::from_secs(3), || {
            loads += 1;
            items("c")
        });
        assert_eq!(third[0].value, "c");
        assert_eq!(loads, 2);
    }

    #[test]
    fn entries_are_keyed_by_source_and_directory() {
        let mut cache = Cache::default();
        let now = Instant::now();
        let ttl = Duration::from_secs(60);
        cache.get_or_load(SourceKey::Git, "/a".into(), ttl, now, || items("a"));
        let other_dir = cache.get_or_load(SourceKey::Git, "/b".into(), ttl, now, || items("b"));
        let other_source = cache.get_or_load(SourceKey::Npm, "/a".into(), ttl, now, || items("n"));
        assert_eq!(other_dir[0].value, "b");
        assert_eq!(other_source[0].value, "n");
        assert_eq!(cache.len(), 3);
    }

    #[test]
    fn the_cache_is_bounded() {
        let mut cache = Cache::default();
        let now = Instant::now();
        for index in 0..200 {
            cache.get_or_load(SourceKey::Git, format!("/d{index}").into(), Duration::from_secs(60), now, Vec::new);
        }
        assert!(cache.len() <= MAX_ENTRIES);
    }
}
