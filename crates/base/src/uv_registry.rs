//! Main-loop handle slots. A released slot can never resurrect a stale ID.

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct HandleId(usize);

/// An id is as wide as the pointer that libuv keeps for a handle: the slot is its lower half.
const HALF: u32 = usize::BITS / 2;
/// The highest slot and the highest generation.
const LAST: usize = (1 << HALF) - 1;

impl HandleId {
    fn new(index: usize, generation: usize) -> Self {
        Self((generation << HALF) | index)
    }

    fn index(self) -> usize {
        self.0 & LAST
    }

    fn generation(self) -> usize {
        self.0 >> HALF
    }

    pub fn token(self) -> usize {
        self.0
    }

    pub fn from_token(token: usize) -> Option<Self> {
        (token != 0).then_some(Self(token))
    }
}

struct Slot<T> {
    generation: usize,
    entry: Option<T>,
    next_free: Option<usize>,
}

pub struct UvRegistry<T> {
    slots: Vec<Slot<T>>,
    free: Option<usize>,
}

impl<T> UvRegistry<T> {
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: None,
        }
    }

    pub fn insert(&mut self, entry: T) -> Option<HandleId> {
        if let Some(index) = self.free {
            let slot = &mut self.slots[index];
            self.free = slot.next_free.take();
            slot.entry = Some(entry);
            return Some(HandleId::new(index, slot.generation));
        }
        let index = Some(self.slots.len()).filter(|&index| index <= LAST)?;
        self.slots.push(Slot {
            generation: 1,
            entry: Some(entry),
            next_free: None,
        });
        Some(HandleId::new(index, 1))
    }

    pub fn get(&self, id: HandleId) -> Option<&T> {
        let slot = self.slots.get(id.index())?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.entry.as_ref()
    }

    pub fn get_mut(&mut self, id: HandleId) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index())?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.entry.as_mut()
    }

    pub fn remove(&mut self, id: HandleId) -> Option<T> {
        let slot = self.slots.get_mut(id.index())?;
        if slot.generation != id.generation() {
            return None;
        }
        let entry = slot.entry.take()?;
        // Retire an exhausted slot instead of wrapping its generation.
        if slot.generation < LAST {
            slot.generation += 1;
            slot.next_free = self.free.replace(id.index());
        }
        Some(entry)
    }

    pub fn entries_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.slots.iter_mut().filter_map(|slot| slot.entry.as_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_ids_cannot_reach_reused_slots() {
        let mut registry = UvRegistry::new();
        let old = registry.insert("old").unwrap();
        assert_eq!(registry.remove(old), Some("old"));
        let new = registry.insert("new").unwrap();
        assert_ne!(old, new);
        assert_eq!(old.index(), new.index());
        assert_eq!(registry.get_mut(old), None);
        assert_eq!(registry.remove(old), None);
        assert_eq!(registry.remove(new), Some("new"));
    }

    #[test]
    fn more_than_65536_handles_are_open_at_once() {
        let mut registry = UvRegistry::new();
        let ids: Vec<_> = (0..70_000)
            .map(|entry| registry.insert(entry).unwrap())
            .collect();
        for (entry, &id) in ids.iter().enumerate() {
            assert_eq!(HandleId::from_token(id.token()), Some(id));
            assert_eq!(registry.get(id), Some(&entry));
        }
        assert_eq!(registry.remove(ids[69_999]), Some(69_999));
        assert_eq!(registry.get(ids[69_999]), None);
        assert_eq!(registry.get(ids[69_999 - 65_536]), Some(&4_463));
    }

    #[test]
    fn exhausted_generation_retires_slot() {
        let mut registry = UvRegistry::new();
        let first = registry.insert(1).unwrap();
        registry.slots[first.index()].generation = LAST;
        let exhausted = HandleId::new(0, LAST);
        assert_eq!(registry.remove(exhausted), Some(1));
        let next = registry.insert(2).unwrap();
        assert_ne!(next.index(), exhausted.index());
        assert_eq!(registry.get_mut(first), None);
        assert_eq!(registry.get_mut(exhausted), None);
    }
}
