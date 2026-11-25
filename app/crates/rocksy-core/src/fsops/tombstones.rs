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

    /// Records several paths that have just left their place, each one newer
    /// than the one before: when the set is full, the first paths of the
    /// batch leave before the last ones. A caller puts the paths it must
    /// keep longest (open documents) at the end.
    pub fn add_batch<'a>(&self, paths: impl IntoIterator<Item = &'a str>) {
        self.add_batch_at(paths, Instant::now());
    }

    /// [`Tombstones::add_batch`] with an explicit clock.
    pub fn add_batch_at<'a>(&self, paths: impl IntoIterator<Item = &'a str>, now: Instant) {
        let ttl = self.ttl;
        let mut map = self.lock();
        map.retain(|_, at| now.saturating_duration_since(*at) < ttl);
        // One nanosecond apart: the order of the batch is the order of age.
        for (i, path) in paths.into_iter().enumerate() {
            map.insert(path_key_for(path, self.windows), now + Duration::from_nanos(i as u64));
        }
        if map.len() > self.capacity {
            let mut by_age: Vec<(Instant, String)> = map.iter().map(|(k, at)| (*at, k.clone())).collect();
            by_age.sort();
            for (_, key) in by_age.into_iter().take(map.len() - self.capacity) {
                map.remove(&key);
            }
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

    /// What `save_file` asks before writing (`docs/specs/link-update.md`,
    /// G): a tombstoned path that does not exist on disk is refused, forced
    /// save or not, so that a late autosave never recreates a file the app
    /// has just moved away or trashed. A path that exists again is saved
    /// normally.
    ///
    /// Errors: `conflict` (`gone`).
    pub fn check_save(&self, path: &str) -> crate::error::Result<()> {
        if self.contains(path) && std::fs::symlink_metadata(path).is_err() {
            return Err(crate::error::ApiError::conflict(format!("{path} was moved away or trashed by Rocksy"))
                .with_code(crate::error::ErrorCode::Gone));
        }
        Ok(())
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
    fn a_batch_keeps_its_last_paths_when_it_overflows() {
        let t = Tombstones::with_limits(TOMBSTONE_TTL, 4);
        let start = Instant::now();
        t.add_at("/v/older.md", start);
        // Six paths into four places, the open document last.
        let batch = ["/v/a.md", "/v/b.md", "/v/c.md", "/v/d.md", "/v/e.md", "/v/open.md"];
        t.add_batch_at(batch, start + Duration::from_secs(1));
        assert_eq!(t.len(), 4);
        let now = start + Duration::from_secs(2);
        for kept in ["/v/c.md", "/v/d.md", "/v/e.md", "/v/open.md"] {
            assert!(t.contains_at(kept, now), "{kept}");
        }
        for gone in ["/v/older.md", "/v/a.md", "/v/b.md"] {
            assert!(!t.contains_at(gone, now), "{gone}");
        }
        // The full capacity, 4096 paths before one open document: it stays.
        let t = Tombstones::new();
        let many: Vec<String> = (0..TOMBSTONE_CAPACITY + 500).map(|i| format!("/v/{i}.md")).collect();
        t.add_batch(many.iter().map(String::as_str).chain(["/v/open.md"]));
        assert_eq!(t.len(), TOMBSTONE_CAPACITY);
        assert!(t.contains("/v/open.md"));
        assert!(!t.contains("/v/0.md"));
    }

    #[test]
    fn a_save_to_a_tombstoned_path_that_is_gone_is_refused() {
        let dir = std::env::temp_dir().join(format!("rocksy-tomb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gone = dir.join("gone.md").to_string_lossy().into_owned();
        let back = dir.join("back.md").to_string_lossy().into_owned();
        let other = dir.join("other.md").to_string_lossy().into_owned();
        let t = Tombstones::new();
        t.add(&gone);
        t.add(&back);
        let err = t.check_save(&gone).unwrap_err();
        assert_eq!(err.code, Some(crate::error::ErrorCode::Gone));
        assert_eq!(err.kind, crate::error::ErrorKind::Conflict);
        // A file created there since is saved normally; a path never removed too.
        std::fs::write(&back, "x").unwrap();
        assert!(t.check_save(&back).is_ok());
        assert!(t.check_save(&other).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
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
