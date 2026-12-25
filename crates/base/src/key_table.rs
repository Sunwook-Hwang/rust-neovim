//! A map from byte strings that goes through its entries in the order of nvim's `hashtab_T`.
use crate::hash::hash_bytes;
use crate::hashtab::{compute_resize_target, next_probe};

const INITIAL_SIZE: usize = 16;

struct Entry<V> {
    hash: usize,
    key: Vec<u8>,
    value: V,
}

/// Entries can be added, not removed. The order of [`KeyTable::keys`] and [`KeyTable::values`] depends
/// on the keys and on the order they were added in, and on nothing else: nvim writes files in it.
pub struct KeyTable<V> {
    /// A power of two long.
    slots: Vec<Option<Entry<V>>>,
    used: usize,
}

impl<V> Default for KeyTable<V> {
    fn default() -> Self {
        Self {
            slots: empty_slots(INITIAL_SIZE),
            used: 0,
        }
    }
}

fn empty_slots<V>(size: usize) -> Vec<Option<Entry<V>>> {
    core::iter::repeat_with(|| None).take(size).collect()
}

/// The slot that has `key`, or the free one where it belongs.
fn slot_of<V>(slots: &[Option<Entry<V>>], hash: usize, key: &[u8]) -> usize {
    let mask = slots.len() - 1;
    let (mut index, mut perturb) = (hash & mask, hash);
    while let Some(entry) = &slots[index & mask]
        && (entry.hash != hash || entry.key != key)
    {
        (index, perturb) = next_probe(index, perturb);
    }
    index & mask
}

impl<V> KeyTable<V> {
    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    pub fn get(&self, key: &[u8]) -> Option<&V> {
        let slot = slot_of(&self.slots, hash_bytes(key), key);
        self.slots[slot].as_ref().map(|entry| &entry.value)
    }

    pub fn get_mut(&mut self, key: &[u8]) -> Option<&mut V> {
        let slot = slot_of(&self.slots, hash_bytes(key), key);
        self.slots[slot].as_mut().map(|entry| &mut entry.value)
    }

    /// Adds `key`, or replaces the value it has.
    pub fn insert(&mut self, key: Vec<u8>, value: V) {
        let hash = hash_bytes(&key);
        let slot = slot_of(&self.slots, hash, &key);
        if let Some(entry) = &mut self.slots[slot] {
            entry.value = value;
            return;
        }
        self.slots[slot] = Some(Entry { hash, key, value });
        self.used += 1;
        let size = self.slots.len();
        let grown = compute_resize_target(size, self.used, self.used, size == INITIAL_SIZE, 0);
        if let Some(size) = grown {
            let old = core::mem::replace(&mut self.slots, empty_slots(size));
            for entry in old.into_iter().flatten() {
                let slot = slot_of(&self.slots, entry.hash, &entry.key);
                self.slots[slot] = Some(entry);
            }
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &[u8]> {
        self.slots
            .iter()
            .flatten()
            .map(|entry| entry.key.as_slice())
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.slots.iter().flatten().map(|entry| &entry.value)
    }
}

#[cfg(test)]
mod tests {
    use super::KeyTable;

    #[test]
    fn keys_come_in_the_order_of_nvim() {
        let mut table = KeyTable::default();
        for word in ["the", "a", "an", "of", "it", "to", "we", "be", "the"] {
            table.insert(word.as_bytes().to_vec(), word.len());
        }
        let keys: Vec<&[u8]> = table.keys().collect();
        // nvim 0.12.6: `COMMON the a an of it to we be` in an affix file.
        assert_eq!(keys.join(&b' '), b"the an of to a we it be");
        assert_eq!(table.get(b"an"), Some(&2));
        assert_eq!(table.get(b"no"), None);
    }

    #[test]
    fn many_keys_stay_found() {
        let mut table = KeyTable::default();
        for number in 0..3000 {
            table.insert(format!("k{number}").into_bytes(), number);
        }
        assert_eq!(table.keys().count(), 3000);
        assert!((0..3000).all(|n| table.get(format!("k{n}").as_bytes()) == Some(&n)));
    }
}
