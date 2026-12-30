//! `:syntax keyword` table that lists its keywords in Neovim's `hashtab_T` order.
//!
//! Lookups go through a `HashMap`. Next to it a slot array follows Neovim's open
//! addressing (same `hash_hash()`, probe sequence, tombstones and resize rule), so walking
//! the slots yields the keywords in the order `:syntax list` shows them in nvim.

use reovim_base::hash::hash_bytes;
use reovim_base::hashtab::{compute_resize_target, next_probe};
use std::collections::HashMap;

const INIT_SIZE: usize = 16;

#[derive(Clone)]
enum Slot {
    Empty,
    Removed,
    Live { hash: usize, key: Vec<u8> },
}

/// Keyword -> chain of entries (oldest first), iterable in Neovim's hashtab order.
pub(super) struct KeywordTable<V> {
    chains: HashMap<Vec<u8>, Vec<V>>,
    slots: Vec<Slot>,
    used: usize,
    filled: usize,
}

impl<V> Default for KeywordTable<V> {
    fn default() -> Self {
        Self {
            chains: HashMap::new(),
            slots: vec![Slot::Empty; INIT_SIZE],
            used: 0,
            filled: 0,
        }
    }
}

impl<V> KeywordTable<V> {
    pub(super) fn is_empty(&self) -> bool {
        self.chains.is_empty()
    }

    pub(super) fn get(&self, key: &[u8]) -> Option<&[V]> {
        self.chains.get(key).map(Vec::as_slice)
    }

    /// Appends `value` to the chain of `key`; a new key is added like `hash_add()`.
    pub(super) fn push(&mut self, key: Vec<u8>, value: V) {
        if let Some(chain) = self.chains.get_mut(&key) {
            chain.push(value);
            return;
        }
        let hash = hash_bytes(&key);
        let index = self.insert_index(hash);
        if matches!(self.slots[index], Slot::Empty) {
            self.filled += 1;
        }
        self.used += 1;
        self.slots[index] = Slot::Live {
            hash,
            key: key.clone(),
        };
        self.chains.insert(key, vec![value]);
        self.may_resize();
    }

    /// Moves the values `keep` rejects into `removed`, in chain order. Keys left without
    /// values are removed like `hash_remove()` under `hash_lock()`, then the table may
    /// shrink. Returns the number of values left.
    pub(super) fn retain(
        &mut self,
        mut keep: impl FnMut(&V) -> bool,
        removed: &mut Vec<V>,
    ) -> usize {
        let mut remaining = 0;
        for slot in &mut self.slots {
            let Slot::Live { key, .. } = slot else {
                continue;
            };
            let chain = self
                .chains
                .get_mut(key.as_slice())
                .expect("live slot has a chain");
            if !chain.iter().all(&mut keep) {
                for value in std::mem::take(chain) {
                    if keep(&value) {
                        chain.push(value);
                    } else {
                        removed.push(value);
                    }
                }
            }
            remaining += chain.len();
            if chain.is_empty()
                && let Slot::Live { key, .. } = std::mem::replace(slot, Slot::Removed)
            {
                self.chains.remove(&key);
                self.used -= 1;
            }
        }
        self.may_resize();
        remaining
    }

    /// The chains in Neovim's hashtab order.
    pub(super) fn chains(&self) -> impl Iterator<Item = &[V]> {
        self.slots.iter().filter_map(|slot| match slot {
            Slot::Live { key, .. } => self.chains.get(key.as_slice()).map(Vec::as_slice),
            Slot::Empty | Slot::Removed => None,
        })
    }

    pub(super) fn into_values(self) -> impl Iterator<Item = V> {
        self.chains.into_values().flatten()
    }

    /// Slot for a key that is not in the table: the first tombstone on its probe path, or
    /// the empty slot that ends it (`hash_lookup()`).
    fn insert_index(&self, hash: usize) -> usize {
        let mask = self.slots.len() - 1;
        let mut index = hash & mask;
        let mut perturb = hash;
        let mut tombstone = None;
        loop {
            match self.slots[index & mask] {
                Slot::Empty => return tombstone.unwrap_or(index & mask),
                Slot::Removed => {
                    tombstone.get_or_insert(index & mask);
                }
                Slot::Live { .. } => {}
            }
            (index, perturb) = next_probe(index, perturb);
        }
    }

    /// `hash_may_resize(ht, 0)`: grow or shrink and drop tombstones when Neovim would.
    fn may_resize(&mut self) {
        let size = self.slots.len();
        let Some(new_size) =
            compute_resize_target(size, self.used, self.filled, size == INIT_SIZE, 0)
        else {
            return;
        };
        let old = std::mem::replace(&mut self.slots, vec![Slot::Empty; new_size]);
        for slot in old {
            if let Slot::Live { hash, .. } = slot {
                let index = self.insert_index(hash);
                self.slots[index] = slot;
            }
        }
        self.filled = self.used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(table: &KeywordTable<u32>) -> Vec<u32> {
        table.chains().map(|chain| chain[0]).collect()
    }

    #[test]
    fn lists_in_hash_slot_order() {
        let mut table = KeywordTable::default();
        // hash("a") = 97 -> slot 1, hash("b") = 98 -> slot 2, hash("p") = 112 -> slot 0.
        table.push(b"b".to_vec(), 2);
        table.push(b"a".to_vec(), 1);
        table.push(b"p".to_vec(), 0);
        assert_eq!(keys(&table), [0, 1, 2]);
        assert_eq!(table.get(b"a"), Some(&[1][..]));
    }

    #[test]
    fn collision_probes_like_neovim() {
        let mut table = KeywordTable::default();
        // "a" (97) and "q" (113) share slot 1; "q" probes to (5 * 1 + 113 + 1) & 15 = 7.
        table.push(b"a".to_vec(), 1);
        table.push(b"q".to_vec(), 7);
        let slots: Vec<usize> = (0..16)
            .filter(|&i| matches!(table.slots[i], Slot::Live { .. }))
            .collect();
        assert_eq!(slots, [1, 7]);
    }

    #[test]
    fn retain_tombstones_then_reuses_slot() {
        let mut table = KeywordTable::default();
        table.push(b"a".to_vec(), 1);
        table.push(b"a".to_vec(), 2);
        table.push(b"q".to_vec(), 3);
        let mut removed = Vec::new();
        assert_eq!(table.retain(|&v| v != 1 && v != 2, &mut removed), 1);
        assert_eq!(removed, [1, 2]);
        assert!(matches!(table.slots[1], Slot::Removed));
        table.push(b"q2".to_vec(), 4);
        table.push(b"a".to_vec(), 5);
        assert!(matches!(table.slots[1], Slot::Live { .. }));
        assert_eq!(table.get(b"a"), Some(&[5][..]));
    }

    #[test]
    fn grows_past_two_thirds_and_keeps_every_key() {
        let mut table = KeywordTable::default();
        for i in 0..40u32 {
            table.push(format!("kw{i}").into_bytes(), i);
        }
        assert!(table.slots.len() > INIT_SIZE);
        let mut listed = keys(&table);
        listed.sort_unstable();
        assert_eq!(listed, (0..40).collect::<Vec<_>>());
        let mut removed = Vec::new();
        assert_eq!(table.retain(|&v| v < 2, &mut removed), 2);
        assert_eq!(table.slots.len(), INIT_SIZE);
        assert_eq!(keys(&table).len(), 2);
    }
}
