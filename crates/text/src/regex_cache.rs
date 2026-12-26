//! Shared refcounted LRU cache for compiled Vim regex programs (`RS-166`).
//!
//! Covers `hlsearch` (`RS-068`), `searchit`/`searchpair`/`matchparen` (`RS-069`),
//! Vimscript regex builtins (`RS-156`), and `'formatlistpat'` (`RS-198`) through
//! a single cache at the `vim_regcomp` / `reovim_regex_free_program` boundary.

use crate::regex_engine::Program;
use core::hash::{BuildHasher, Hasher};
use reovim_base::globals_retired::RegexCompileKey;
use std::{cell::RefCell, collections::HashMap};

const MAX_ENTRIES: usize = 128;
const MAX_PATTERN_LEN: usize = 4096;
const HEADER_LEN: usize = 6;
const STACK_KEY_CAP: usize = HEADER_LEN + 256;

#[derive(Default)]
struct FnvHasher(u64);

impl Hasher for FnvHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325
        } else {
            self.0
        };
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

#[derive(Default, Clone, Copy)]
struct FnvBuildHasher;

impl BuildHasher for FnvBuildHasher {
    type Hasher = FnvHasher;
    #[inline]
    fn build_hasher(&self) -> FnvHasher {
        FnvHasher(0xcbf2_9ce4_8422_2325)
    }
}

struct Entry {
    key: Box<[u8]>,
    prog: Program,
    had_eol: i32,
    last_used: u64,
}

struct ProgCache {
    entries: Vec<Option<Entry>>,
    by_key: HashMap<Box<[u8]>, usize, FnvBuildHasher>,
    clock: u64,
    compiles: u64,
    hits: u64,
}

impl ProgCache {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
            by_key: HashMap::with_hasher(FnvBuildHasher),
            clock: 0,
            compiles: 0,
            hits: 0,
        }
    }

    fn lookup(&mut self, key: &[u8]) -> Option<(Program, i32)> {
        let &slot = self.by_key.get(key)?;
        let entry = self.entries[slot].as_mut()?;
        // Never hand out a program currently executing on the call stack (e.g.
        // recursive `substitute()` invoking another regex on the same pattern).
        if entry.prog.compiled().in_use.get() {
            return None;
        }
        self.clock = self.clock.wrapping_add(1);
        entry.last_used = self.clock;
        self.hits = self.hits.wrapping_add(1);
        Some((entry.prog.clone(), entry.had_eol))
    }

    /// Inserts a freshly compiled program with `refs = 1`.
    /// Returns any evicted unreferenced program that the caller must free.
    fn insert(&mut self, key: Box<[u8]>, prog: Program, had_eol: i32) {
        self.compiles = self.compiles.wrapping_add(1);
        if self.by_key.contains_key(key.as_ref()) {
            // An entry for this key already exists (e.g. it was `in_use` during a
            // recursive compile); this fresh program stays uncached.
            return;
        }
        let slot = if self.entries.len() < MAX_ENTRIES {
            let idx = self.entries.len();
            self.entries.push(None);
            idx
        } else if let Some(idx) = self.entries.iter().position(Option::is_none) {
            idx
        } else {
            // Evict the least-recently-used program that nobody else has.
            let Some(victim) = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let e = e.as_ref()?;
                    e.prog.is_last().then_some((i, e.last_used))
                })
                .min_by_key(|&(_, ts)| ts)
                .map(|(i, _)| i)
            else {
                return;
            };
            if let Some(old) = self.entries[victim].take() {
                self.by_key.remove(old.key.as_ref());
            }
            victim
        };

        self.clock = self.clock.wrapping_add(1);
        self.by_key.insert(key.clone(), slot);
        self.entries[slot] = Some(Entry {
            key,
            prog,
            had_eol,
            last_used: self.clock,
        });
    }

    /// Releases a reference to `prog`. Returns `true` if `prog` is owned by the
    /// cache (caller must NOT free it), or `false` if uncached (caller frees it).
    fn drain_unreferenced(&mut self) {
        for slot in &mut self.entries {
            if let Some(old) = slot.take_if(|entry| entry.prog.is_last()) {
                self.by_key.remove(old.key.as_ref());
            }
        }
    }
}

thread_local! {
    static PROG_CACHE: RefCell<ProgCache> = const { RefCell::new(ProgCache::new()) };
}

#[inline]
fn header(flags: i32, options: RegexCompileKey) -> [u8; HEADER_LEN] {
    let [a, b, c, d] = flags.to_le_bytes();
    let bits = u8::from(options.cpo_literal) | u8::from(options.arabic) << 1;
    [a, b, c, d, options.engine as u8, bits]
}

/// Returns whether `(pattern, flags)` is eligible for caching.
///
/// Patterns starting with invalid `\%#=X` (X not in '0'..'2') are skipped so
/// `vim_regcomp` still emits `E864`.
#[inline]
pub fn is_cacheable(pattern: &[u8]) -> bool {
    if pattern.len() > MAX_PATTERN_LEN {
        return false;
    }
    if pattern.len() >= 5 && &pattern[..4] == b"\\%#=" && !matches!(pattern[4], b'0' | b'1' | b'2')
    {
        return false;
    }
    true
}

/// Looks up a cached compiled program without allocating for patterns <= 256 bytes.
pub fn lookup(pattern: &[u8], flags: i32, options: RegexCompileKey) -> Option<(Program, i32)> {
    if !is_cacheable(pattern) {
        return None;
    }
    if pattern.len() <= 256 {
        let mut stack = [0u8; STACK_KEY_CAP];
        stack[..HEADER_LEN].copy_from_slice(&header(flags, options));
        stack[HEADER_LEN..HEADER_LEN + pattern.len()].copy_from_slice(pattern);
        let key = &stack[..HEADER_LEN + pattern.len()];
        PROG_CACHE.with_borrow_mut(|c| c.lookup(key))
    } else {
        let mut key = Vec::with_capacity(HEADER_LEN + pattern.len());
        key.extend_from_slice(&header(flags, options));
        key.extend_from_slice(pattern);
        PROG_CACHE.with_borrow_mut(|c| c.lookup(&key))
    }
}

/// Inserts a newly compiled program into the shared cache.
/// Any evicted unreferenced program is freed immediately via `free_prog_raw`.
pub(crate) fn insert(
    pattern: &[u8],
    flags: i32,
    options: RegexCompileKey,
    prog: Program,
    had_eol: i32,
) {
    if !is_cacheable(pattern) {
        return;
    }
    let mut key = Vec::with_capacity(HEADER_LEN + pattern.len());
    key.extend_from_slice(&header(flags, options));
    key.extend_from_slice(pattern);
    PROG_CACHE.with_borrow_mut(|c| c.insert(key.into_boxed_slice(), prog, had_eol));
}

/// Releases `prog` back to the cache if cached, or frees it immediately if uncached.
///
/// An owner in thread-local storage can drop its program at exit, after the cache is gone. Whether
/// the cache held the program is then unknown, so it stays allocated.
pub fn drain_unreferenced() {
    PROG_CACHE.with_borrow_mut(ProgCache::drain_unreferenced);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::regex_engine::program::{BtProgram, Code, Compiled};
    use core::cell::Cell;

    pub(crate) fn program() -> Program {
        Program::new(Compiled {
            flags: 0,
            engine_number: 0,
            re_flags: 0,
            in_use: Cell::new(false),
            code: Code::Bt(BtProgram {
                code: Box::default(),
                start: 0,
                anchored: false,
                must: None,
                must_length: Cell::new(0),
                zgroups: false,
            }),
        })
    }

    fn same(a: &Program, b: &Program) -> bool {
        core::ptr::eq(a.compiled(), b.compiled())
    }

    fn key(cpo_lit: u8, pattern: &str) -> Box<[u8]> {
        [&[1, 0, 0, 0, 0, cpo_lit], pattern.as_bytes()]
            .concat()
            .into()
    }

    #[test]
    fn rs166_cache_hits_and_key_isolation() {
        let mut cache = ProgCache::new();
        let (p1, p2) = (program(), program());
        assert!(cache.lookup(&key(0, "foobar")).is_none());
        cache.insert(key(0, "foobar"), p1.clone(), 1);

        // Repeated lookups hit without recompiling and restore `had_eol`.
        for _ in 0..50 {
            let (got, had_eol) = cache.lookup(&key(0, "foobar")).expect("expected cache hit");
            assert!(same(&got, &p1));
            assert_eq!(had_eol, 1);
        }
        assert_eq!((cache.compiles, cache.hits), (1, 50));

        // Different cpo_lit misses and caches separately.
        assert!(cache.lookup(&key(1, "foobar")).is_none());
        cache.insert(key(1, "foobar"), p2.clone(), 0);
        let (got, had_eol) = cache.lookup(&key(1, "foobar")).expect("expected cache hit");
        assert!(same(&got, &p2));
        assert_eq!(had_eol, 0);
    }

    #[test]
    fn rs166_in_use_reentrancy_bypasses_cached_prog() {
        let mut cache = ProgCache::new();
        let p1 = program();
        cache.insert(key(0, "foo"), p1.clone(), 0);
        p1.compiled().in_use.set(true);
        // Reentrant lookup on active program must miss so caller compiles an uncached copy.
        assert!(cache.lookup(&key(0, "foo")).is_none());
        p1.compiled().in_use.set(false);
        assert!(
            cache
                .lookup(&key(0, "foo"))
                .is_some_and(|(got, _)| same(&got, &p1))
        );
    }

    #[test]
    fn rs166_lru_evicts_unreferenced_only() {
        let mut cache = ProgCache::new();
        // Another owner keeps the program of slot 0.
        let pinned = program();
        cache.insert(key(0, "pat_0"), pinned.clone(), 0);
        for i in 1..MAX_ENTRIES {
            cache.insert(key(0, &format!("pat_{i}")), program(), 0);
        }
        cache.insert(key(0, "pat_extra"), program(), 0);
        assert!(cache.lookup(&key(0, "pat_0")).is_some());
        assert!(
            cache.lookup(&key(0, "pat_1")).is_none(),
            "the oldest without another owner"
        );
        assert!(cache.lookup(&key(0, "pat_2")).is_some());
        assert!(cache.lookup(&key(0, "pat_extra")).is_some());

        cache.drain_unreferenced();
        assert!(cache.lookup(&key(0, "pat_0")).is_some());
        assert!(cache.lookup(&key(0, "pat_2")).is_none());
    }
}
