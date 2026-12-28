//! Main-loop handle slots. A released slot can never resurrect a stale ID.

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct HandleId(u32);

impl HandleId {
    fn new(index: u16, generation: u16) -> Self {
        Self((u32::from(generation) << 16) | u32::from(index))
    }

    fn index(self) -> usize {
        self.0 as u16 as usize
    }

    fn generation(self) -> u16 {
        (self.0 >> 16) as u16
    }

    pub fn token(self) -> usize {
        self.0 as usize
    }

    pub fn from_token(token: usize) -> Option<Self> {
        u32::try_from(token)
            .ok()
            .filter(|&token| token != 0)
            .map(Self)
    }
}

struct Slot<T> {
    generation: u16,
    entry: Option<T>,
    next_free: Option<u16>,
}

pub struct UvRegistry<T> {
    slots: Vec<Slot<T>>,
    free: Option<u16>,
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
            let slot = &mut self.slots[usize::from(index)];
            self.free = slot.next_free.take();
            slot.entry = Some(entry);
            return Some(HandleId::new(index, slot.generation));
        }
        let index = u16::try_from(self.slots.len()).ok()?;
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
        if let Some(generation) = slot.generation.checked_add(1) {
            slot.generation = generation;
            let index = id.0 as u16;
            slot.next_free = self.free.replace(index);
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
    fn exhausted_generation_retires_slot() {
        let mut registry = UvRegistry::new();
        let first = registry.insert(1).unwrap();
        registry.slots[first.index()].generation = u16::MAX;
        let exhausted = HandleId::new(0, u16::MAX);
        assert_eq!(registry.remove(exhausted), Some(1));
        let next = registry.insert(2).unwrap();
        assert_ne!(next.index(), exhausted.index());
        assert_eq!(registry.get_mut(first), None);
        assert_eq!(registry.get_mut(exhausted), None);
    }
}
