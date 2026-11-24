//! Pure-Rust port of Neovim's `src/gen/hashy.lua` ("HASHY McHASHFACE").
//!
//! Computes the exact length-bucketed, best-single-character-position lookup order
//! and range tables used by `gen_api_dispatch.lua` (`method_handlers`, keyset tables)
//! and `gen_eval.lua` (`functions[]`).

use std::collections::BTreeMap;

/// Per-length bucket: `(best_pos_0_based, byte -> strings)`.
pub type LenBucket = (usize, BTreeMap<u8, Vec<String>>);

/// Result of `build_pos_hash`:
/// - `buckets`: length -> `(best_pos_0_based, byte -> strings in input order)`
/// - `maxlen`: maximum string length (0 if empty)
/// - `worst_buck_size`: largest collision bucket size across all lengths
pub struct PosHash {
    pub buckets: BTreeMap<usize, LenBucket>,
    pub maxlen: usize,
}

/// Exact port of `hashy.build_pos_hash(strings)`.
///
/// Note: `best_pos` is stored as 0-based (Lua uses 1-based `pos` and subtracts 1
/// when emitting `str[pos - 1]` / `positions[len]`).
pub fn build_pos_hash(strings: &[String]) -> PosHash {
    let mut len_buckets: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut maxlen = 0usize;
    for s in strings {
        maxlen = maxlen.max(s.len());
        len_buckets.entry(s.len()).or_default().push(s.clone());
    }

    let mut buckets: BTreeMap<usize, LenBucket> = BTreeMap::new();

    for len in 1..=maxlen {
        let Some(strs) = len_buckets.get(&len) else {
            continue;
        };
        let mut best_pos = 0usize;
        let mut min_size = strs.len() * 2;
        let mut best_bucket: BTreeMap<u8, Vec<String>> = BTreeMap::new();

        for pos in 0..len {
            let mut try_bucket: BTreeMap<u8, Vec<String>> = BTreeMap::new();
            for s in strs {
                let ch = s.as_bytes()[pos];
                try_bucket.entry(ch).or_default().push(s.clone());
            }
            let max_size = try_bucket.values().map(Vec::len).max().unwrap_or(1).max(1);
            if max_size < min_size {
                best_pos = pos;
                min_size = max_size;
                best_bucket = try_bucket;
            }
        }
        buckets.insert(len, (best_pos, best_bucket));
    }

    PosHash { buckets, maxlen }
}

/// Exact port of `hashy.hashy_hash` ordering (`neworder`).
///
/// Iterates lengths `1..=maxlen`, then sorted byte keys (`BTreeMap<u8, _>` matches
/// Lua's `table.sort(keys)` on 1-byte strings), extending `neworder` with each bucket.
pub fn hashy_order(strings: &[String]) -> (Vec<String>, PosHash) {
    let ph = build_pos_hash(strings);
    let mut neworder = Vec::with_capacity(strings.len());
    for len in 1..=ph.maxlen {
        if let Some((_, posbuck)) = ph.buckets.get(&len) {
            for buck in posbuck.values() {
                neworder.extend(buck.iter().cloned());
            }
        }
    }
    (neworder, ph)
}
