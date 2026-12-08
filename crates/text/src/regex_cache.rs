//! Shared refcounted LRU cache for compiled Vim regex programs (`RS-166`).
//!
//! Covers `hlsearch` (`RS-068`), `searchit`/`searchpair`/`matchparen` (`RS-069`),
//! Vimscript regex builtins (`RS-156`), and `'formatlistpat'` (`RS-198`) through
//! a single cache at the `vim_regcomp` / `reovim_regex_free_program` boundary.

use crate::regex_types::Prog;
use core::hash::{BuildHasher, Hasher};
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
    prog: *mut Prog,
    had_eol: i32,
    refs: u32,
    last_used: u64,
}

struct ProgCache {
    entries: Vec<Option<Entry>>,
    by_key: HashMap<Box<[u8]>, usize, FnvBuildHasher>,
    by_ptr: HashMap<usize, usize, FnvBuildHasher>,
    clock: u64,
    compiles: u64,
    hits: u64,
}

impl ProgCache {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
            by_key: HashMap::with_hasher(FnvBuildHasher),
            by_ptr: HashMap::with_hasher(FnvBuildHasher),
            clock: 0,
            compiles: 0,
            hits: 0,
        }
    }

    fn lookup(&mut self, key: &[u8]) -> Option<(*mut Prog, i32)> {
        let &slot = self.by_key.get(key)?;
        let entry = self.entries[slot].as_mut()?;
        // Never hand out a program currently executing on the call stack (e.g.
        // recursive `substitute()` invoking another regex on the same pattern).
        // SAFETY: cached `entry.prog` stays live until evicted with `refs == 0`.
        if unsafe { (*entry.prog).in_use } {
            return None;
        }
        self.clock = self.clock.wrapping_add(1);
        entry.last_used = self.clock;
        entry.refs = entry.refs.saturating_add(1);
        self.hits = self.hits.wrapping_add(1);
        Some((entry.prog, entry.had_eol))
    }

    /// Inserts a freshly compiled program with `refs = 1`.
    /// Returns any evicted unreferenced program that the caller must free.
    fn insert(&mut self, key: Box<[u8]>, prog: *mut Prog, had_eol: i32) -> Option<*mut Prog> {
        self.compiles = self.compiles.wrapping_add(1);
        if self.by_key.contains_key(key.as_ref()) {
            // An entry for this key already exists (e.g. it was `in_use` during a
            // recursive compile); leave this fresh program uncached so `release` frees it.
            return None;
        }
        let mut evicted_prog = None;
        let slot = if self.entries.len() < MAX_ENTRIES {
            let idx = self.entries.len();
            self.entries.push(None);
            idx
        } else if let Some(idx) = self.entries.iter().position(Option::is_none) {
            idx
        } else {
            // Evict the least-recently-used entry with `refs == 0`.
            let victim = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let e = e.as_ref()?;
                    (e.refs == 0).then_some((i, e.last_used))
                })
                .min_by_key(|&(_, ts)| ts)
                .map(|(i, _)| i)?;
            if let Some(old) = self.entries[victim].take() {
                self.by_key.remove(old.key.as_ref());
                self.by_ptr.remove(&(old.prog as usize));
                evicted_prog = Some(old.prog);
            }
            victim
        };

        self.clock = self.clock.wrapping_add(1);
        self.by_key.insert(key.clone(), slot);
        self.by_ptr.insert(prog as usize, slot);
        self.entries[slot] = Some(Entry {
            key,
            prog,
            had_eol,
            refs: 1,
            last_used: self.clock,
        });
        evicted_prog
    }

    /// Releases a reference to `prog`. Returns `true` if `prog` is owned by the
    /// cache (caller must NOT free it), or `false` if uncached (caller frees it).
    fn release(&mut self, prog: *mut Prog) -> bool {
        let Some(&slot) = self.by_ptr.get(&(prog as usize)) else {
            return false;
        };
        if let Some(entry) = self.entries[slot].as_mut() {
            entry.refs = entry.refs.saturating_sub(1);
        }
        true
    }

    /// Drains all unreferenced cached programs (called on editor shutdown).
    fn drain_unreferenced(&mut self) -> Vec<*mut Prog> {
        let mut to_free = Vec::new();
        for slot in &mut self.entries {
            if slot.as_ref().is_some_and(|e| e.refs == 0)
                && let Some(old) = slot.take()
            {
                self.by_key.remove(old.key.as_ref());
                self.by_ptr.remove(&(old.prog as usize));
                to_free.push(old.prog);
            }
        }
        to_free
    }
}

thread_local! {
    static PROG_CACHE: RefCell<ProgCache> = const { RefCell::new(ProgCache::new()) };
}

#[inline]
fn write_header(buf: &mut [u8], flags: i32, engine: i32, cpo_lit: bool) {
    buf[0..4].copy_from_slice(&flags.to_le_bytes());
    buf[4] = engine as u8;
    buf[5] = u8::from(cpo_lit);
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
pub fn lookup(pattern: &[u8], flags: i32, engine: i32, cpo_lit: bool) -> Option<(*mut Prog, i32)> {
    if !is_cacheable(pattern) {
        return None;
    }
    if pattern.len() <= 256 {
        let mut stack = [0u8; STACK_KEY_CAP];
        write_header(&mut stack, flags, engine, cpo_lit);
        stack[HEADER_LEN..HEADER_LEN + pattern.len()].copy_from_slice(pattern);
        let key = &stack[..HEADER_LEN + pattern.len()];
        PROG_CACHE.with_borrow_mut(|c| c.lookup(key))
    } else {
        let mut key = Vec::with_capacity(HEADER_LEN + pattern.len());
        key.extend_from_slice(&flags.to_le_bytes());
        key.push(engine as u8);
        key.push(u8::from(cpo_lit));
        key.extend_from_slice(pattern);
        PROG_CACHE.with_borrow_mut(|c| c.lookup(&key))
    }
}

/// Inserts a newly compiled program into the shared cache.
/// Any evicted unreferenced program is freed immediately via `free_prog_raw`.
pub unsafe fn insert(
    pattern: &[u8],
    flags: i32,
    engine: i32,
    cpo_lit: bool,
    prog: *mut Prog,
    had_eol: i32,
) {
    if prog.is_null() || !is_cacheable(pattern) {
        return;
    }
    let mut key = Vec::with_capacity(HEADER_LEN + pattern.len());
    key.extend_from_slice(&flags.to_le_bytes());
    key.push(engine as u8);
    key.push(u8::from(cpo_lit));
    key.extend_from_slice(pattern);
    let evicted = PROG_CACHE.with_borrow_mut(|c| c.insert(key.into_boxed_slice(), prog, had_eol));
    if let Some(old) = evicted {
        // SAFETY: `old` was evicted with `refs == 0` and has a valid engine vtable.
        unsafe { free_prog_raw(old) };
    }
}

/// Releases `prog` back to the cache if cached, or frees it immediately if uncached.
pub unsafe fn release_or_free(prog: *mut Prog) {
    if prog.is_null() {
        return;
    }
    let cached = PROG_CACHE.with_borrow_mut(|c| c.release(prog));
    if !cached {
        // SAFETY: `prog` is uncached and caller transfers ownership.
        unsafe { free_prog_raw(prog) };
    }
}

/// Frees all unreferenced cached programs (invoked on shutdown scratch cleanup).
pub fn drain_unreferenced() {
    let progs = PROG_CACHE.with_borrow_mut(ProgCache::drain_unreferenced);
    for prog in progs {
        // SAFETY: only `insert` (an `unsafe fn` taking ownership) adds programs, and each
        // drained one had `refs == 0`, so no holder remains and the cache owns it.
        unsafe { free_prog_raw(prog) };
    }
}

/// Calls the engine's `regfree` vtable entry directly.
#[inline]
pub unsafe fn free_prog_raw(prog: *mut Prog) {
    if !prog.is_null() {
        // SAFETY: `(*prog).engine` points to the static engine vtable whose second slot is `regfree`.
        unsafe {
            let service = *((*prog)
                .engine
                .cast::<u8>()
                .add(8)
                .cast::<unsafe extern "C" fn(*mut Prog)>());
            service(prog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr;

    fn fake_prog() -> Box<Prog> {
        Box::new(Prog {
            engine: ptr::null_mut(),
            flags: 0,
            engine_number: 0,
            re_flags: 0,
            in_use: false,
        })
    }

    #[test]
    fn rs166_cache_hits_and_key_isolation() {
        let mut cache = ProgCache::new();
        let mut p1 = fake_prog();
        let mut p2 = fake_prog();
        let p1_ptr: *mut Prog = &mut *p1;
        let p2_ptr: *mut Prog = &mut *p2;

        let mut k1 = Vec::new();
        k1.extend_from_slice(&1i32.to_le_bytes());
        k1.extend_from_slice(&[0, 0]);
        k1.extend_from_slice(b"foobar");

        let mut k2 = Vec::new();
        k2.extend_from_slice(&1i32.to_le_bytes());
        k2.extend_from_slice(&[0, 1]); // cpo_lit = true
        k2.extend_from_slice(b"foobar");

        assert!(cache.lookup(&k1).is_none());
        assert!(
            cache
                .insert(k1.clone().into_boxed_slice(), p1_ptr, 1)
                .is_none()
        );
        assert!(cache.release(p1_ptr));

        // Repeated lookups hit without recompiling and restore `had_eol`.
        for _ in 0..50 {
            let (got, had_eol) = cache.lookup(&k1).expect("expected cache hit");
            assert_eq!(got, p1_ptr);
            assert_eq!(had_eol, 1);
            assert!(cache.release(got));
        }
        assert_eq!(cache.compiles, 1);
        assert_eq!(cache.hits, 50);

        // Different cpo_lit misses and caches separately.
        assert!(cache.lookup(&k2).is_none());
        assert!(
            cache
                .insert(k2.clone().into_boxed_slice(), p2_ptr, 0)
                .is_none()
        );
        assert!(cache.release(p2_ptr));
        assert_eq!(cache.lookup(&k2), Some((p2_ptr, 0)));
        assert!(cache.release(p2_ptr));
    }

    #[test]
    fn rs166_in_use_reentrancy_bypasses_cached_prog() {
        let mut cache = ProgCache::new();
        let mut p1 = fake_prog();
        let p1_ptr: *mut Prog = &mut *p1;

        let mut k = Vec::new();
        k.extend_from_slice(&1i32.to_le_bytes());
        k.extend_from_slice(&[0, 0]);
        k.extend_from_slice(b"foo");

        cache.insert(k.clone().into_boxed_slice(), p1_ptr, 0);
        p1.in_use = true;
        // Reentrant lookup on active program must miss so caller compiles an uncached copy.
        assert!(cache.lookup(&k).is_none());
        p1.in_use = false;
        assert_eq!(cache.lookup(&k), Some((p1_ptr, 0)));
    }

    #[test]
    fn rs166_lru_evicts_unreferenced_only() {
        let mut cache = ProgCache::new();
        let mut progs: Vec<Box<Prog>> = (0..=MAX_ENTRIES).map(|_| fake_prog()).collect();
        for (i, p) in progs.iter_mut().take(MAX_ENTRIES).enumerate() {
            let ptr: *mut Prog = &mut **p;
            let mut k = vec![1, 0, 0, 0, 0, 0];
            k.extend_from_slice(format!("pat_{i}").as_bytes());
            assert!(cache.insert(k.into_boxed_slice(), ptr, 0).is_none());
            // Keep slot 0 pinned (`refs == 1`); release all others (`refs == 0`).
            if i != 0 {
                assert!(cache.release(ptr));
            }
        }
        // Inserting entry MAX_ENTRIES must evict slot 1 (oldest unreferenced), NOT pinned slot 0!
        let extra_ptr: *mut Prog = &mut *progs[MAX_ENTRIES];
        let mut k_extra = vec![1, 0, 0, 0, 0, 0];
        k_extra.extend_from_slice(b"pat_extra");
        let evicted = cache.insert(k_extra.into_boxed_slice(), extra_ptr, 0);
        assert_eq!(evicted, Some(&mut *progs[1] as *mut Prog));
    }
}
