//! Paths the app has just moved away or sent to the trash, so that a late save
//! does not recreate them.

use crate::paths::path_key_for;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a path stays tombstoned.
pub const TOMBSTONE_TTL: Duration = Duration::from_secs(60);

/// Most paths kept; the oldest are dropped first.
pub const TOMBSTONE_CAPACITY: usize = 4096;

/// Thread-safe set of recently removed paths. Windows paths are compared
/// without case, with either separator. Only the exact path is remembered,
/// not what lies below it. Whether the path exists again on disk is for the
/// caller to check.
pub struct Tombstones {
    paths: Mutex<HashMap<String, Instant>>,
    ttl: Duration,
    capacity: usize,
    windows: bool,
}

impl Default for Tombstones {
    fn default() -> Self {
        Self::new()
    }
}

impl Tombstones {
    pub fn new() -> Self {
        Self::with_limits(TOMBSTONE_TTL, TOMBSTONE_CAPACITY)
    }

    /// Set with its own expiry delay and size (at least one path).
    pub fn with_limits(ttl: Duration, capacity: usize) -> Self {
        Self::with_style(ttl, capacity, cfg!(windows))
    }

    fn with_style(ttl: Duration, capacity: usize, windows: bool) -> Self {
        Self { paths: Mutex::new(HashMap::new()), ttl, capacity: capacity.max(1), windows }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Instant>> {
        self.paths.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records a path that has just left its place.
    pub fn add(&self, path: &str) {
        self.add_at(path, Instant::now());
    }

    /// [`Tombstones::add`] with an explicit clock.
    pub fn add_at(&self, path: &str, now: Instant) {
        let key = path_key_for(path, self.windows);
        let ttl = self.ttl;
        let mut paths = self.lock();
        paths.retain(|_, at| now.saturating_duration_since(*at) < ttl);
        paths.insert(key, now);
        while paths.len() > self.capacity {
            let Some(oldest) = paths.iter().min_by_key(|(_, at)| **at).map(|(k, _)| k.clone()) else {
                break;
            };
            paths.remove(&oldest);
        }
    }

    /// Was `path` removed by the app less than the expiry delay ago?
    pub fn contains(&self, path: &str) -> bool {
        self.contains_at(path, Instant::now())
    }

    /// [`Tombstones::contains`] with an explicit clock.
    pub fn contains_at(&self, path: &str, now: Instant) -> bool {
        let key = path_key_for(path, self.windows);
        self.lock().get(&key).is_some_and(|at| now.saturating_duration_since(*at) < self.ttl)
    }

    /// Number of paths, expired ones included until the next `add`.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expire_after_sixty_seconds() {
        let t = Tombstones::new();
        let start = Instant::now();
        t.add_at("/v/a.md", start);
        assert!(t.contains("/v/a.md"));
        assert!(t.contains_at("/v/a.md", start + Duration::from_millis(59_999)));
        assert!(!t.contains_at("/v/a.md", start + Duration::from_secs(60)));
        assert!(!t.contains_at("/v/other.md", start));
        // The next record sweeps the expired ones.
        t.add_at("/v/b.md", start + Duration::from_secs(61));
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn windows_keys_ignore_case_separator_and_prefix() {
        let t = Tombstones::with_style(TOMBSTONE_TTL, TOMBSTONE_CAPACITY, true);
        t.add(r"G:\Mon Drive\MonVault\01__WORK\Daily-Notes.md");
        for same in [
            r"g:\mon drive\monvault\01__work\daily-notes.md",
            "G:/Mon Drive/MonVault/01__WORK/daily-notes.md",
            r"\\?\G:\Mon Drive\MonVault\01__WORK\Daily-Notes.md",
        ] {
            assert!(t.contains(same), "{same}");
        }
        assert!(!t.contains(r"G:\Mon Drive\MonVault\01__WORK"));
        let unix = Tombstones::with_style(TOMBSTONE_TTL, TOMBSTONE_CAPACITY, false);
        unix.add("/v/A.md");
        assert!(!unix.contains("/v/a.md"));
    }

    #[test]
    fn bounded_and_the_oldest_leave_first() {
        let t = Tombstones::new();
        let start = Instant::now();
        for i in 0..TOMBSTONE_CAPACITY + 10 {
            t.add_at(&format!("/v/{i}.md"), start + Duration::from_micros(i as u64));
        }
        assert_eq!(t.len(), TOMBSTONE_CAPACITY);
        let now = start + Duration::from_secs(1);
        assert!(!t.contains_at("/v/9.md", now));
        assert!(t.contains_at("/v/10.md", now));
        assert!(t.contains_at(&format!("/v/{}.md", TOMBSTONE_CAPACITY + 9), now));
    }
}
