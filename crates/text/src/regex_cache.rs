//! Shared refcounted LRU cache for compiled Vim regex programs (`RS-166`).
//!
//! Covers `hlsearch` (`RS-068`), `searchit`/`searchpair`/`matchparen` (`RS-069`),
//! Vimscript regex builtins (`RS-156`), and `'formatlistpat'` (`RS-198`) through
//! a single cache at the `vim_regcomp` / `reovim_regex_free_program` boundary.

use crate::regex_engine::{Program, program::Code};
use reovim_base::globals_retired::RegexCompileKey;
use std::cell::RefCell;

const MAX_ENTRIES: usize = 128;
const MAX_PATTERN_LEN: usize = 4096;
/// What all kept programs may hold. `\v(a{300}){60}` alone has half a megabyte of states.
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// More than the entries, so that most chains have one entry.
const BUCKETS: usize = 256;
/// The index of no entry.
const NONE: u16 = u16::MAX;

/// What a program is compiled from.
#[derive(Clone, Copy)]
struct Key<'a> {
    pattern: &'a [u8],
    flags: i32,
    options: RegexCompileKey,
}

impl Key<'_> {
    fn hash(self) -> u64 {
        let mix = |hash: u64, word: u64| {
            (hash ^ word)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .rotate_left(29)
        };
        let options = u64::from(self.options.engine as u32) << 3
            | u64::from(self.options.verbose) << 2
            | u64::from(self.options.arabic) << 1
            | u64::from(self.options.cpo_literal);
        let hash = mix(self.pattern.len() as u64, options);
        let hash = mix(hash, u64::from(self.flags as u32));
        let (words, rest) = self.pattern.as_chunks::<8>();
        let hash = words
            .iter()
            .fold(hash, |hash, &word| mix(hash, u64::from_le_bytes(word)));
        let last = rest
            .iter()
            .fold(0, |word, &byte| word << 8 | u64::from(byte));
        mix(hash, last)
    }
}

struct Entry {
    hash: u64,
    pattern: Box<[u8]>,
    flags: i32,
    options: RegexCompileKey,
    prog: Program,
    bytes: usize,
    had_eol: i32,
    /// The next entry of the same bucket.
    chained: u16,
    /// The entries that were used right after and right before this one.
    newer: u16,
    older: u16,
}

/// The programs by what they are compiled from and, as a list through the entries, in the order
/// they were used in.
struct ProgCache {
    entries: Vec<Entry>,
    /// The sum of what the entries hold.
    bytes: usize,
    buckets: [u16; BUCKETS],
    newest: u16,
    oldest: u16,
    compiles: u64,
    hits: u64,
}

impl ProgCache {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
            bytes: 0,
            buckets: [NONE; BUCKETS],
            newest: NONE,
            oldest: NONE,
            compiles: 0,
            hits: 0,
        }
    }

    const fn bucket(hash: u64) -> usize {
        (hash >> 32) as usize % BUCKETS
    }

    fn find(&self, key: Key<'_>, hash: u64) -> Option<u16> {
        let mut at = self.buckets[Self::bucket(hash)];
        while let Some(entry) = self.entries.get(usize::from(at)) {
            if entry.hash == hash
                && entry.flags == key.flags
                && entry.options == key.options
                && *entry.pattern == *key.pattern
            {
                return Some(at);
            }
            at = entry.chained;
        }
        None
    }

    /// Takes the entry at `at` out of the order of use.
    fn unlink(&mut self, at: u16) {
        let Entry { newer, older, .. } = self.entries[usize::from(at)];
        match self.entries.get_mut(usize::from(newer)) {
            Some(entry) => entry.older = older,
            None => self.newest = older,
        }
        match self.entries.get_mut(usize::from(older)) {
            Some(entry) => entry.newer = newer,
            None => self.oldest = newer,
        }
    }

    /// Makes the entry at `at`, which is not in the order of use, the newest one.
    fn link(&mut self, at: u16) {
        let older = core::mem::replace(&mut self.newest, at);
        match self.entries.get_mut(usize::from(older)) {
            Some(entry) => entry.newer = at,
            None => self.oldest = at,
        }
        let entry = &mut self.entries[usize::from(at)];
        (entry.newer, entry.older) = (NONE, older);
    }

    /// Puts the entry at `at` into the chain of its bucket.
    fn chain(&mut self, at: u16) {
        let entry = &mut self.entries[usize::from(at)];
        let first = &mut self.buckets[Self::bucket(entry.hash)];
        entry.chained = core::mem::replace(first, at);
    }

    /// Takes the entry at `at` out of the chain of its bucket.
    fn unchain(&mut self, at: u16) {
        let Entry { hash, chained, .. } = self.entries[usize::from(at)];
        let bucket = Self::bucket(hash);
        let mut before = self.buckets[bucket];
        if before == at {
            self.buckets[bucket] = chained;
            return;
        }
        while let Some(entry) = self.entries.get_mut(usize::from(before)) {
            if entry.chained == at {
                entry.chained = chained;
                return;
            }
            before = entry.chained;
        }
    }

    fn lookup(&mut self, key: Key<'_>) -> Option<(Program, i32)> {
        let at = self.find(key, key.hash())?;
        let entry = &self.entries[usize::from(at)];
        // Never hand out a program currently executing on the call stack (e.g.
        // recursive `substitute()` invoking another regex on the same pattern).
        if entry.prog.compiled().in_use.get() {
            return None;
        }
        let found = (entry.prog.clone(), entry.had_eol);
        if self.newest != at {
            self.unlink(at);
            self.link(at);
        }
        self.hits = self.hits.wrapping_add(1);
        Some(found)
    }

    /// Removes the entry that was used the longest time ago and whose program nobody else has.
    /// Whether there was one.
    fn evict(&mut self) -> bool {
        let mut at = self.oldest;
        loop {
            match self.entries.get(usize::from(at)) {
                None => return false,
                Some(entry) if entry.prog.is_last() => break,
                Some(entry) => at = entry.newer,
            }
        }
        self.unlink(at);
        self.unchain(at);
        // The last entry comes to the place that gets free.
        let last = (self.entries.len() - 1) as u16;
        if last != at {
            self.unchain(last);
        }
        self.bytes -= self.entries.swap_remove(usize::from(at)).bytes;
        if last != at {
            self.chain(at);
            let Entry { newer, older, .. } = self.entries[usize::from(at)];
            match self.entries.get_mut(usize::from(newer)) {
                Some(entry) => entry.older = at,
                None => self.newest = at,
            }
            match self.entries.get_mut(usize::from(older)) {
                Some(entry) => entry.newer = at,
                None => self.oldest = at,
            }
        }
        true
    }

    /// Makes `entry` the newest one.
    fn push(&mut self, entry: Entry) {
        self.bytes += entry.bytes;
        self.entries.push(entry);
        let at = (self.entries.len() - 1) as u16;
        self.chain(at);
        self.link(at);
    }

    /// Keeps a program that was just compiled, in the place of old ones when there are many or they
    /// are large.
    fn insert(&mut self, key: Key<'_>, prog: Program, had_eol: i32) {
        self.compiles = self.compiles.wrapping_add(1);
        let hash = key.hash();
        let bytes = prog.compiled().bytes();
        if bytes > MAX_BYTES || self.find(key, hash).is_some() {
            // An entry for this key already exists (e.g. it was `in_use` during a
            // recursive compile); this fresh program stays uncached.
            return;
        }
        while self.entries.len() >= MAX_ENTRIES || self.bytes + bytes > MAX_BYTES {
            if !self.evict() {
                return;
            }
        }
        self.push(Entry {
            hash,
            pattern: key.pattern.into(),
            flags: key.flags,
            options: key.options,
            prog,
            bytes,
            had_eol,
            chained: NONE,
            newer: NONE,
            older: NONE,
        });
    }

    /// Frees the programs that nobody else has.
    fn drain_unreferenced(&mut self) {
        let mut at = self.oldest;
        let mut order = Vec::with_capacity(self.entries.len());
        while let Some(entry) = self.entries.get(usize::from(at)) {
            order.push(at);
            at = entry.newer;
        }
        let mut old: Vec<_> = core::mem::take(&mut self.entries)
            .into_iter()
            .map(Some)
            .collect();
        self.buckets = [NONE; BUCKETS];
        (self.newest, self.oldest, self.bytes) = (NONE, NONE, 0);
        for at in order {
            let kept = old[usize::from(at)].take_if(|entry| !entry.prog.is_last());
            if let Some(entry) = kept {
                self.push(entry);
            }
        }
    }
}

thread_local! {
    static PROG_CACHE: RefCell<ProgCache> = const { RefCell::new(ProgCache::new()) };
}

/// Whether a program of `pattern` may be kept. The compiler itself keeps none that it gave a message
/// for.
#[inline]
fn is_cacheable(pattern: &[u8]) -> bool {
    pattern.len() <= MAX_PATTERN_LEN
}

/// Looks up a cached compiled program.
pub fn lookup(pattern: &[u8], flags: i32, options: RegexCompileKey) -> Option<(Program, i32)> {
    if !is_cacheable(pattern) {
        return None;
    }
    let key = Key {
        pattern,
        flags,
        options,
    };
    let found = PROG_CACHE.with_borrow_mut(|c| c.lookup(key))?;
    if let Code::Bt(program) = &found.0.compiled().code {
        program.forget_runs();
    }
    Some(found)
}

/// Inserts a newly compiled program into the shared cache.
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
    let key = Key {
        pattern,
        flags,
        options,
    };
    PROG_CACHE.with_borrow_mut(|c| c.insert(key, prog, had_eol));
}

/// Frees the programs of the cache that nobody else has.
pub fn drain_unreferenced() {
    PROG_CACHE.with_borrow_mut(ProgCache::drain_unreferenced);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::regex_engine::program::{BtProgram, Compiled};
    use core::cell::Cell;

    pub(crate) fn program() -> Program {
        program_of(0)
    }

    fn program_of(bytes: usize) -> Program {
        Program::new(Compiled {
            flags: 0,
            engine_number: 0,
            re_flags: 0,
            in_use: Cell::new(false),
            code: Code::Bt(BtProgram {
                code: vec![0; bytes].into(),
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

    fn key(cpo_lit: u8, pattern: &str) -> Key<'_> {
        Key {
            pattern: pattern.as_bytes(),
            flags: 1,
            options: RegexCompileKey {
                cpo_literal: cpo_lit != 0,
                ..RegexCompileKey::default()
            },
        }
    }

    /// Every entry is once in the order of use and once in the chain of its bucket.
    fn check(cache: &ProgCache) {
        let (mut at, mut newer, mut count) = (cache.newest, NONE, 0);
        while let Some(entry) = cache.entries.get(usize::from(at)) {
            assert_eq!(entry.newer, newer);
            assert_eq!(
                cache
                    .buckets
                    .iter()
                    .map(|&first| {
                        core::iter::successors(cache.entries.get(usize::from(first)), |entry| {
                            cache.entries.get(usize::from(entry.chained))
                        })
                        .filter(|other| core::ptr::eq(*other, entry))
                        .count()
                    })
                    .sum::<usize>(),
                1
            );
            (newer, at) = (at, entry.older);
            count += 1;
        }
        assert_eq!((count, cache.oldest), (cache.entries.len(), newer));
        let bytes = cache.entries.iter().map(|entry| entry.bytes).sum::<usize>();
        assert_eq!(cache.bytes, bytes);
        assert!(bytes <= MAX_BYTES);
    }

    #[test]
    fn rs166_cache_hits_and_key_isolation() {
        let mut cache = ProgCache::new();
        let (p1, p2) = (program(), program());
        assert!(cache.lookup(key(0, "foobar")).is_none());
        cache.insert(key(0, "foobar"), p1.clone(), 1);

        // Repeated lookups hit without recompiling and restore `had_eol`.
        for _ in 0..50 {
            let (got, had_eol) = cache.lookup(key(0, "foobar")).expect("expected cache hit");
            assert!(same(&got, &p1));
            assert_eq!(had_eol, 1);
        }
        assert_eq!((cache.compiles, cache.hits), (1, 50));

        // Different cpo_lit misses and caches separately.
        assert!(cache.lookup(key(1, "foobar")).is_none());
        cache.insert(key(1, "foobar"), p2.clone(), 0);
        let (got, had_eol) = cache.lookup(key(1, "foobar")).expect("expected cache hit");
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
        assert!(cache.lookup(key(0, "foo")).is_none());
        p1.compiled().in_use.set(false);
        assert!(
            cache
                .lookup(key(0, "foo"))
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
        assert!(cache.lookup(key(0, "pat_0")).is_some());
        assert!(
            cache.lookup(key(0, "pat_1")).is_none(),
            "the oldest without another owner"
        );
        assert!(cache.lookup(key(0, "pat_2")).is_some());
        assert!(cache.lookup(key(0, "pat_extra")).is_some());

        check(&cache);

        cache.drain_unreferenced();
        check(&cache);
        assert!(cache.lookup(key(0, "pat_0")).is_some());
        assert!(cache.lookup(key(0, "pat_2")).is_none());
    }
    #[test]
    fn eviction_follows_the_last_use_over_many_programs() {
        let mut cache = ProgCache::new();
        for i in 0..10 * MAX_ENTRIES {
            cache.insert(key(0, &format!("pat_{i}")), program(), 0);
            // One pattern is used all the time and stays.
            assert!(cache.lookup(key(0, "pat_0")).is_some());
        }
        check(&cache);
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        let last = 10 * MAX_ENTRIES - 1;
        assert!(cache.lookup(key(0, &format!("pat_{last}"))).is_some());
        let oldest_kept = last + 2 - MAX_ENTRIES;
        assert!(
            cache
                .lookup(key(0, &format!("pat_{oldest_kept}")))
                .is_some()
        );
        assert!(
            cache
                .lookup(key(0, &format!("pat_{}", oldest_kept - 1)))
                .is_none()
        );
    }

    #[test]
    fn a_cache_full_of_used_programs_takes_no_more() {
        let mut cache = ProgCache::new();
        let used: Vec<_> = (0..MAX_ENTRIES).map(|_| program()).collect();
        for (i, prog) in used.iter().enumerate() {
            cache.insert(key(0, &format!("pat_{i}")), prog.clone(), 0);
        }
        cache.insert(key(0, "more"), program(), 0);
        assert!(cache.lookup(key(0, "more")).is_none());
        check(&cache);
        drop(used);
        cache.insert(key(0, "more"), program(), 0);
        assert!(cache.lookup(key(0, "more")).is_some());
        check(&cache);
        cache.drain_unreferenced();
        assert!(cache.entries.is_empty());
        check(&cache);
    }

    #[test]
    fn large_programs_are_kept_up_to_a_sum() {
        let mut cache = ProgCache::new();
        for i in 0..40 {
            cache.insert(key(0, &format!("small_{i}")), program(), 0);
            cache.insert(key(0, &format!("large_{i}")), program_of(MAX_BYTES / 4), 0);
            check(&cache);
        }
        assert!(cache.lookup(key(0, "large_39")).is_some());
        assert!(cache.lookup(key(0, "large_30")).is_none());
        // One that is larger than the sum puts no other one out.
        let kept = cache.entries.len();
        cache.insert(key(0, "huge"), program_of(MAX_BYTES + 1), 0);
        assert!(cache.lookup(key(0, "huge")).is_none());
        assert_eq!(cache.entries.len(), kept);
        check(&cache);
    }
}
