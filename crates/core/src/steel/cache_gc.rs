//! Keeps `$XDG_CACHE_HOME/rvim/steel` bounded without a user setting: each startup image kind
//! keeps its most recently used slots, and `mods/` drops idle entries and stays under a size cap.
//! Recency is the file's access time, which a hit bumps explicitly (mount options such as
//! `noatime` do not apply to an explicit set), so the modification time keeps meaning
//! "written at" for the images' own staleness checks.

use std::fs::{self, File, FileTimes, Metadata};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Startup images of one kind (`init`, `prelude`) kept per cache dir: two builds or two
/// configs used in turn each keep their own.
const IMAGE_SLOTS: usize = 4;
/// `mods/` is cut back to `MODS_TARGET_BYTES` once it passes `MODS_MAX_BYTES`, so a prune
/// does not run again on every cold start. A config's module set is a few MiB.
const MODS_MAX_BYTES: u64 = 64 << 20;
const MODS_TARGET_BYTES: u64 = 48 << 20;
/// Entries nothing used for this long go, whatever the total size.
const MAX_IDLE: Duration = Duration::from_secs(30 * 86400);
/// A hit bumps the access time only when it is older than this, so warm starts rarely write.
const TOUCH_AFTER: Duration = Duration::from_secs(3600);
/// Leftover `*.tmp-<pid>-<seq>` files from a writer that died.
const TMP_MAX_AGE: Duration = Duration::from_secs(3600);

pub(super) fn slot_path(dir: &Path, kind: &str, key: [u8; 16]) -> PathBuf {
    dir.join(format!("{kind}-{:032x}.image", u128::from_le_bytes(key)))
}

fn last_used(meta: &Metadata) -> SystemTime {
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    meta.accessed()
        .map_or(modified, |accessed| accessed.max(modified))
}

/// Records a cache hit on `file` for the LRU order.
pub(super) fn mark_used(file: &File, meta: &Metadata) {
    let now = SystemTime::now();
    if now
        .duration_since(last_used(meta))
        .is_ok_and(|idle| idle > TOUCH_AFTER)
    {
        let _ = file.set_times(FileTimes::new().set_accessed(now));
    }
}

struct Entry {
    path: PathBuf,
    len: u64,
    used: SystemTime,
}

fn entries(dir: &Path, keep: &dyn Fn(&str) -> bool) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .filter(|e| e.file_name().to_str().is_some_and(keep))
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(Metadata::is_file)?;
            Some(Entry {
                path: e.path(),
                len: meta.len(),
                used: last_used(&meta),
            })
        })
        .collect()
}

fn is_tmp(name: &str) -> bool {
    name.contains(".tmp-")
}

fn remove_stale_tmp(dir: &Path, now: SystemTime) {
    for e in entries(dir, &is_tmp) {
        if now
            .duration_since(e.used)
            .is_ok_and(|age| age > TMP_MAX_AGE)
        {
            let _ = fs::remove_file(e.path);
        }
    }
}

/// Removes the least recently used of `live` while `over(count, bytes)` holds for what is left.
/// A linear scan per removal instead of a sort keeps this out of the binary's size budget; the
/// lists are a handful of slots or a few hundred modules.
fn drop_least_recent(mut live: Vec<Entry>, over: &dyn Fn(usize, u64) -> bool) {
    let mut total: u64 = live.iter().map(|e| e.len).sum();
    while over(live.len(), total) {
        let Some(oldest) = (0..live.len()).min_by_key(|&i| live[i].used) else {
            break;
        };
        let e = live.swap_remove(oldest);
        total -= e.len;
        let _ = fs::remove_file(e.path);
    }
}

/// Keeps the `IMAGE_SLOTS` most recently used `<kind>*.image` files in `dir` (the legacy
/// single-slot `<kind>.image` counts as one of them).
pub(super) fn evict_slots(dir: &Path, kind: &str) {
    let slots = entries(dir, &|name| {
        name.starts_with(kind) && name.ends_with(".image")
    });
    drop_least_recent(slots, &|count, _| count > IMAGE_SLOTS);
    remove_stale_tmp(dir, SystemTime::now());
}

/// Drops `mods/` entries idle for `MAX_IDLE`, then the least recently used ones while the
/// total passes `MODS_MAX_BYTES`.
pub(super) fn prune_mods(mods_dir: &Path) {
    prune_mods_at(mods_dir, SystemTime::now());
}

fn prune_mods_at(mods_dir: &Path, now: SystemTime) {
    remove_stale_tmp(mods_dir, now);
    let mut live = Vec::new();
    for e in entries(mods_dir, &|name| !is_tmp(name)) {
        if now.duration_since(e.used).is_ok_and(|idle| idle > MAX_IDLE) {
            let _ = fs::remove_file(&e.path);
        } else {
            live.push(e);
        }
    }
    if live.iter().map(|e| e.len).sum::<u64>() > MODS_MAX_BYTES {
        drop_least_recent(live, &|_, bytes| bytes > MODS_TARGET_BYTES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(dir: &Path, name: &str, len: u64, age_secs: u64, now: SystemTime) -> PathBuf {
        let path = dir.join(name);
        let f = File::create(&path).unwrap();
        f.set_len(len).unwrap();
        let t = now - Duration::from_secs(age_secs);
        f.set_times(FileTimes::new().set_accessed(t).set_modified(t))
            .unwrap();
        path
    }

    fn tempdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rvi-cache-gc-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn evict_slots_keeps_most_recent_four_of_a_kind() {
        let dir = tempdir("slots");
        let now = SystemTime::now();
        let inits: Vec<_> = (0..6)
            .map(|i| file(&dir, &format!("init-{i}.image"), 10, 100 * (i + 1), now))
            .collect();
        let legacy = file(&dir, "prelude.image", 10, 10, now);
        evict_slots(&dir, "init");
        let kept: Vec<_> = inits.iter().map(|p| p.exists()).collect();
        assert_eq!(kept, [true, true, true, true, false, false]);
        assert!(legacy.exists(), "another kind is untouched");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn mark_used_moves_a_slot_to_the_front() {
        let dir = tempdir("touch");
        let now = SystemTime::now();
        let old = file(&dir, "init-old.image", 10, 9000, now);
        for i in 0..4 {
            file(&dir, &format!("init-{i}.image"), 10, 100, now);
        }
        let f = File::open(&old).unwrap();
        mark_used(&f, &f.metadata().unwrap());
        evict_slots(&dir, "init");
        assert!(old.exists(), "a hit keeps the slot");
        assert_eq!(entries(&dir, &|_| true).len(), 4);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prune_mods_drops_idle_then_least_recent_over_cap() {
        let dir = tempdir("mods");
        let now = SystemTime::now();
        let idle = file(&dir, "idle.mod", 1 << 20, 31 * 86400, now);
        let tmp = file(&dir, "x.tmp-1-0", 10, 7200, now);
        let mib = 1 << 20;
        let olds: Vec<_> = (0..40)
            .map(|i| file(&dir, &format!("old{i}.mod"), mib, 3600 + i, now))
            .collect();
        let news: Vec<_> = (0..40)
            .map(|i| file(&dir, &format!("new{i}.mod"), mib, i, now))
            .collect();
        prune_mods_at(&dir, now);
        assert!(!idle.exists() && !tmp.exists());
        let total: u64 = entries(&dir, &|_| true).iter().map(|e| e.len).sum();
        assert!(total <= MODS_TARGET_BYTES, "total {total}");
        assert!(news.iter().all(|p| p.exists()), "most recent entries stay");
        assert!(
            olds.iter().any(|p| p.exists()),
            "prunes only down to the target"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prune_mods_leaves_a_small_dir_alone() {
        let dir = tempdir("small");
        let now = SystemTime::now();
        let kept: Vec<_> = (0..10)
            .map(|i| file(&dir, &format!("m{i}.mod"), 1 << 20, 86400 * i, now))
            .collect();
        prune_mods_at(&dir, now);
        assert!(kept.iter().all(|p| p.exists()));
        fs::remove_dir_all(dir).unwrap();
    }
}
