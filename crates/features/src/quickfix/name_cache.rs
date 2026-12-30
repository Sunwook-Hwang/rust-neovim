#![forbid(unsafe_code)]
//! Batch-scoped, generation-invalidated last-name cache for quickfix entry path resolution.
//!
//! Eliminates repeated `fix_name_text` (`realpath`/`getcwd`) and `try_shorten_fname` (`getcwd`)
//! syscalls in `reovim_qf_add_entry` while preserving 100% Neovim 0.12.6 parity:
//! - Keeps only the last resolved name strictly inside an active quickfix batch (`depth > 0`),
//!   dropping it on outermost batch exit.
//! - Any change in `(autocmd_gen, cwd_gen, file_ignore_case)` drops the cached entry immediately,
//!   so `:cd`/`:lcd`/`:tcd`/`vim.uv.chdir` or any autocommand (which can rename/delete files,
//!   retarget symlinks, change directories, or alter options) invalidates it at once.
//! - `known` (`buf::FULL_NAME`) is always passed fresh from the live buffer and compared via
//!   `same_name` so explicit `bufnr`, alternate-buffer fallback, `%D` directories, and buffer
//!   renames always match Neovim 0.12.6.

use core::ffi::CStr;
use std::ffi::CString;

/// Environment stamps governing `fix_name_text` and `try_shorten_fname`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CacheStamp {
    pub autocmd_gen: u64,
    pub cwd_gen: u64,
    pub file_ignore_case: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedName {
    raw: Vec<u8>,
    full: CString,
    /// Lazily populated `try_shorten_fname(&full)` only when `!same_name(&full, known)`.
    short: Option<CString>,
}

/// Single-slot per-batch cache of the last resolved quickfix entry filename.
pub(super) struct NameCache {
    depth: u32,
    stamp: Option<CacheStamp>,
    last: Option<CachedName>,
}

impl NameCache {
    pub(super) const fn new() -> Self {
        Self {
            depth: 0,
            stamp: None,
            last: None,
        }
    }

    /// Enters a quickfix batch. Outermost entry starts from a clean slate.
    pub(super) fn enter(&mut self) {
        if self.depth == 0 {
            self.clear();
        }
        self.depth = self.depth.saturating_add(1);
    }

    /// Leaves a quickfix batch. Outermost exit drops the cached resolution immediately.
    pub(super) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        if self.depth == 0 {
            self.clear();
        }
    }

    pub(super) fn clear(&mut self) {
        self.stamp = None;
        self.last = None;
    }

    /// Resolves the optional `Entry::filename` for `(name, known)` under `stamp`.
    ///
    /// Returns `None` when `fix_name_text(name)` matches `known` under `same_name`, or
    /// `Some(try_shorten_fname(&full))` otherwise. Outside an active batch (`depth == 0`), never
    /// caches across calls.
    pub(super) fn resolve_entry_filename(
        &mut self,
        stamp: CacheStamp,
        name: &CStr,
        known: &CStr,
        resolve_full: impl FnOnce(&CStr) -> CString,
        same_name: impl FnOnce(&CStr, &CStr) -> bool,
        shorten: impl FnOnce(&CStr) -> CString,
    ) -> Option<CString> {
        if self.depth == 0 {
            let full = resolve_full(name);
            return (!same_name(&full, known)).then(|| shorten(&full));
        }

        let raw = name.to_bytes();
        let hit = self.stamp == Some(stamp)
            && self
                .last
                .as_ref()
                .is_some_and(|cached| cached.raw.as_slice() == raw);

        if !hit {
            self.stamp = Some(stamp);
            self.last = Some(CachedName {
                raw: raw.to_vec(),
                full: resolve_full(name),
                short: None,
            });
        }

        let cached = self.last.as_mut().expect("populated above");
        if same_name(&cached.full, known) {
            return None;
        }
        Some(
            cached
                .short
                .get_or_insert_with(|| shorten(&cached.full))
                .clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    fn stamp(autocmd_gen: u64, cwd_gen: u64, file_ignore_case: bool) -> CacheStamp {
        CacheStamp {
            autocmd_gen,
            cwd_gen,
            file_ignore_case,
        }
    }

    fn exact_same(a: &CStr, b: &CStr) -> bool {
        a == b
    }

    #[test]
    fn outside_batch_never_caches() {
        let mut cache = NameCache::new();
        let resolves = Cell::new(0usize);
        let s = stamp(1, 1, false);
        for _ in 0..3 {
            let out = cache.resolve_entry_filename(
                s,
                c"a.rs",
                c"/work/a.rs",
                |_| {
                    resolves.set(resolves.get() + 1);
                    c"/work/a.rs".to_owned()
                },
                exact_same,
                |f| f.to_owned(),
            );
            assert_eq!(out, None);
        }
        assert_eq!(resolves.get(), 3);
    }

    #[test]
    fn consecutive_same_file_resolves_once_and_skips_shorten_on_match() {
        let mut cache = NameCache::new();
        cache.enter();
        let resolves = Cell::new(0usize);
        let shortens = Cell::new(0usize);
        let s = stamp(10, 5, false);

        for _ in 0..200 {
            let out = cache.resolve_entry_filename(
                s,
                c"crates/c1/src/m0/file_1.rs",
                c"/repo/crates/c1/src/m0/file_1.rs",
                |_| {
                    resolves.set(resolves.get() + 1);
                    c"/repo/crates/c1/src/m0/file_1.rs".to_owned()
                },
                exact_same,
                |_| {
                    shortens.set(shortens.get() + 1);
                    c"crates/c1/src/m0/file_1.rs".to_owned()
                },
            );
            assert_eq!(out, None);
        }
        assert_eq!(resolves.get(), 1);
        assert_eq!(shortens.get(), 0);
        cache.leave();
    }

    #[test]
    fn mismatched_known_caches_shorten_lazily_and_handles_different_known_buffers() {
        let mut cache = NameCache::new();
        cache.enter();
        let resolves = Cell::new(0usize);
        let shortens = Cell::new(0usize);
        let s = stamp(1, 1, false);

        // Entry 1: known matches -> resolve runs once, shorten does not run.
        let r1 = cache.resolve_entry_filename(
            s,
            c"link.rs",
            c"/work/link.rs",
            |_| {
                resolves.set(resolves.get() + 1);
                c"/work/link.rs".to_owned()
            },
            exact_same,
            |_| {
                shortens.set(shortens.get() + 1);
                c"link.rs".to_owned()
            },
        );
        assert_eq!(r1, None);
        assert_eq!((resolves.get(), shortens.get()), (1, 0));

        // Entries 2..6: same `name`, different `known` (e.g. symlink target buffer or explicit bufnr)
        // -> reuses cached `full`, computes `shorten` lazily once and reuses it.
        for _ in 0..5 {
            let r = cache.resolve_entry_filename(
                s,
                c"link.rs",
                c"/work/real.rs",
                |_| {
                    resolves.set(resolves.get() + 1);
                    c"/work/link.rs".to_owned()
                },
                exact_same,
                |_| {
                    shortens.set(shortens.get() + 1);
                    c"link.rs".to_owned()
                },
            );
            assert_eq!(r.as_deref(), Some(c"link.rs"));
        }
        assert_eq!((resolves.get(), shortens.get()), (1, 1));
        cache.leave();
    }

    #[test]
    fn changing_name_replaces_last_slot() {
        let mut cache = NameCache::new();
        cache.enter();
        let resolves = Cell::new(0usize);
        let s = stamp(2, 3, false);

        let mut call = |name: &CStr, full: &CStr| {
            cache.resolve_entry_filename(
                s,
                name,
                full,
                |_| {
                    resolves.set(resolves.get() + 1);
                    full.to_owned()
                },
                exact_same,
                |f| f.to_owned(),
            )
        };

        assert_eq!(call(c"a.rs", c"/w/a.rs"), None);
        assert_eq!(call(c"a.rs", c"/w/a.rs"), None);
        assert_eq!(resolves.get(), 1);

        assert_eq!(call(c"b.rs", c"/w/b.rs"), None);
        assert_eq!(call(c"b.rs", c"/w/b.rs"), None);
        assert_eq!(resolves.get(), 2);

        // Switching back to a.rs misses the single last-name slot and resolves fresh.
        assert_eq!(call(c"a.rs", c"/w/a.rs"), None);
        assert_eq!(resolves.get(), 3);
        cache.leave();
    }

    #[test]
    fn autocmd_cwd_fileignorecase_and_batch_exit_all_invalidate_cache() {
        let mut cache = NameCache::new();
        cache.enter();
        let resolves = Cell::new(0usize);
        let run = |cache: &mut NameCache, st: CacheStamp, target: &CStr| {
            cache.resolve_entry_filename(
                st,
                c"a.rs",
                c"/d1/a.rs",
                |_| {
                    resolves.set(resolves.get() + 1);
                    target.to_owned()
                },
                exact_same,
                |f| f.to_owned(),
            )
        };

        assert_eq!(run(&mut cache, stamp(1, 1, false), c"/d1/a.rs"), None);
        assert_eq!(run(&mut cache, stamp(1, 1, false), c"/d1/a.rs"), None);
        assert_eq!(resolves.get(), 1);

        // Autocmd ran (e.g. BufAdd retargeted a symlink or renamed a file): must recompute.
        assert_eq!(
            run(&mut cache, stamp(2, 1, false), c"/d2/a.rs").as_deref(),
            Some(c"/d2/a.rs")
        );
        assert_eq!(resolves.get(), 2);

        // :cd / :lcd / :tcd / vim.uv.chdir bumped cwd_gen: must recompute.
        assert_eq!(
            run(&mut cache, stamp(2, 2, false), c"/d3/a.rs").as_deref(),
            Some(c"/d3/a.rs")
        );
        assert_eq!(resolves.get(), 3);

        // 'fileignorecase' changed: must recompute.
        assert_eq!(
            run(&mut cache, stamp(2, 2, true), c"/d3/a.rs").as_deref(),
            Some(c"/d3/a.rs")
        );
        assert_eq!(resolves.get(), 4);

        // Nested enter/leave keeps cache alive until outermost leave.
        cache.enter();
        assert_eq!(
            run(&mut cache, stamp(2, 2, true), c"/d3/a.rs").as_deref(),
            Some(c"/d3/a.rs")
        );
        assert_eq!(resolves.get(), 4);
        cache.leave();
        assert_eq!(
            run(&mut cache, stamp(2, 2, true), c"/d3/a.rs").as_deref(),
            Some(c"/d3/a.rs")
        );
        assert_eq!(resolves.get(), 4);

        // Outermost leave drops cache completely; next batch starts empty.
        cache.leave();
        cache.enter();
        assert_eq!(run(&mut cache, stamp(2, 2, true), c"/d1/a.rs"), None);
        assert_eq!(resolves.get(), 5);
        cache.leave();
    }
}
