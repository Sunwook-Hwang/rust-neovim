//! The hash table of nvim (`hashtab_T`) as a collection that owns what is in it.
//!
//! Scripts see the order of the slots in `keys()`, `items()`, `string()`, `:let` and so on. So the hash,
//! the probes, the marks of removed items and the sizes are those of nvim.
use crate::hashtab::{compute_resize_target, next_probe};
use std::collections::HashMap;

const SMALL: usize = 16;

/// What a table holds: something with a name.
pub trait Named {
    fn name(&self) -> &[u8];
}

struct Slot<V> {
    /// The hash of the name of `item`. Without an item: 0 when the slot was never used, else
    /// [`REMOVED`].
    hash: usize,
    item: Option<V>,
}

/// Marks a slot that had an item: a search goes on behind it.
const REMOVED: usize = 1;

impl<V> Slot<V> {
    const EMPTY: Self = Self {
        hash: 0,
        item: None,
    };

    #[inline]
    const fn is_unused(&self) -> bool {
        self.item.is_none() && self.hash == 0
    }
}

/// The slot of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Taken(usize),
    /// Where an item with the name belongs.
    Free(usize),
}

/// The items that came to a locked table when it had one unused slot left. That one stays unused, as the
/// end of every search; nvim fills it, and then its next search never ends. The places of these items go
/// on behind the slots of the table.
struct Late<V> {
    slots: Vec<Slot<V>>,
    /// Where the items are in `slots`, by their names.
    index: HashMap<Box<[u8]>, usize>,
    /// The places in `slots` whose item is gone.
    free: Vec<usize>,
}

pub struct Table<V> {
    /// The slots while they are more than [`SMALL`]; their number is a power of two.
    large: Option<Box<[Slot<V>]>>,
    small: [Slot<V>; SMALL],
    used: usize,
    /// The items and the marks of removed ones.
    filled: usize,
    changed: i32,
    locked: i32,
    /// Only in a table that was locked while it got full, until the lock is gone.
    late: Option<Box<Late<V>>>,
}

impl<V> Default for Table<V> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<V> Table<V> {
    pub const EMPTY: Self = Self {
        large: None,
        small: [const { Slot::EMPTY }; SMALL],
        used: 0,
        filled: 0,
        changed: 0,
        locked: 0,
        late: None,
    };

    #[inline]
    fn slots(&self) -> &[Slot<V>] {
        match &self.large {
            None => &self.small,
            Some(slots) => slots,
        }
    }

    /// The slots behind those of the table.
    #[inline]
    fn late_slots(&self) -> &[Slot<V>] {
        self.late.as_ref().map_or(&[], |late| &late.slots)
    }

    #[inline]
    fn slots_mut(&mut self) -> &mut [Slot<V>] {
        match &mut self.large {
            None => &mut self.small,
            Some(slots) => slots,
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.used
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.used == 0
    }

    /// How many slots there are: every place is below this.
    #[inline]
    pub fn size(&self) -> usize {
        self.slots().len() + self.late_slots().len()
    }

    /// A number that is another one after every change of the slots.
    #[inline]
    pub const fn changes(&self) -> i32 {
        self.changed
    }

    #[inline]
    pub fn get(&self, at: usize) -> Option<&V> {
        let slots = self.slots();
        match slots.get(at) {
            Some(slot) => slot.item.as_ref(),
            None => self.late_slots().get(at - slots.len())?.item.as_ref(),
        }
    }

    #[inline]
    pub fn get_mut(&mut self, at: usize) -> Option<&mut V> {
        let size = self.slots().len();
        if at < size {
            return self.slots_mut()[at].item.as_mut();
        }
        let late = self.late.as_mut()?;
        late.slots.get_mut(at - size)?.item.as_mut()
    }

    /// The items from the slot at `from` on, with their places and hashes.
    #[inline]
    pub fn entries_from(&self, from: usize) -> impl Iterator<Item = (usize, &V, usize)> {
        let slots = self.slots();
        let late = from.saturating_sub(slots.len());
        let late = self.late_slots().get(late..).unwrap_or_default();
        let slots = slots.get(from..).unwrap_or_default().iter();
        slots
            .chain(late)
            .enumerate()
            .filter_map(move |(at, slot)| Some((from + at, slot.item.as_ref()?, slot.hash)))
    }

    /// The items with the hashes of their names.
    #[inline]
    pub fn entries(&self) -> impl Iterator<Item = (&V, usize)> {
        let slots = self.slots().iter().chain(self.late_slots());
        slots
            .filter_map(|slot| Some((slot.item.as_ref()?, slot.hash)))
            .take(self.used)
    }

    /// The same table with a copy of each item, in the same slots and as often locked.
    pub fn copied(&self, mut copy: impl FnMut(&V) -> V) -> Self {
        let mut slot = |slot: &Slot<V>| Slot {
            hash: slot.hash,
            item: slot.item.as_ref().map(&mut copy),
        };
        Self {
            small: core::array::from_fn(|at| slot(&self.small[at])),
            large: self
                .large
                .as_ref()
                .map(|slots| slots.iter().map(&mut slot).collect()),
            late: self.late.as_ref().map(|late| {
                Box::new(Late {
                    slots: late.slots.iter().map(&mut slot).collect(),
                    index: late.index.clone(),
                    free: late.free.clone(),
                })
            }),
            ..*self
        }
    }

    /// Keeps the slots as they are until [`Self::unlock`], whatever comes and goes.
    #[inline]
    pub const fn lock(&mut self) {
        self.locked = self.locked.wrapping_add(1);
    }

    #[inline]
    const fn finish_resize(&mut self) {
        self.filled = self.used;
        self.changed = self.changed.wrapping_add(1);
    }
}

impl<V: Named> Table<V> {
    /// The slot of `name`, whose hash is `hash`.
    #[inline(always)]
    pub fn place(&self, name: &[u8], hash: usize) -> Place {
        let slots = self.slots();
        let mask = slots.len() - 1;
        let (mut index, mut perturb) = (hash & mask, hash);
        let mut free = None;
        loop {
            let slot = &slots[index & mask];
            match &slot.item {
                Some(item) if slot.hash == hash && item.name() == name => {
                    return Place::Taken(index & mask);
                }
                None if slot.hash == 0 => {
                    return match self.late_place(name) {
                        Some(at) => Place::Taken(at),
                        None => Place::Free(free.unwrap_or(index & mask)),
                    };
                }
                None if free.is_none() => free = Some(index & mask),
                _ => {}
            }
            (index, perturb) = next_probe(index, perturb);
        }
    }

    /// The place of `name` behind the slots of the table.
    #[inline(always)]
    fn late_place(&self, name: &[u8]) -> Option<usize> {
        let late = self.late.as_ref()?;
        Some(self.slots().len() + late.index.get(name)?)
    }

    /// Where a name with this hash lies when no other one was there before it.
    #[inline]
    pub fn first_place(&self, hash: usize) -> usize {
        hash & (self.slots().len() - 1)
    }

    /// The item with this name, whose hash is `hash`.
    #[inline(always)]
    pub fn find(&self, name: &[u8], hash: usize) -> Option<&V> {
        let slots = self.slots();
        let mask = slots.len() - 1;
        let (mut index, mut perturb) = (hash & mask, hash);
        loop {
            let slot = &slots[index & mask];
            match &slot.item {
                Some(item) if slot.hash == hash && item.name() == name => return Some(item),
                None if slot.hash == 0 => return self.get(self.late_place(name)?),
                _ => {}
            }
            (index, perturb) = next_probe(index, perturb);
        }
    }

    /// Puts `item`, whose name has the hash `hash`, into the free slot at `at` that
    /// [`Self::place`] gave.
    #[inline]
    pub fn put(&mut self, at: usize, hash: usize, item: V) -> &mut V {
        let at = self.put_in(at, hash, item);
        self.get_mut(at).expect("the slot of the new item")
    }

    /// [`Self::put`] that gives the place where the item is then.
    #[inline]
    pub fn put_in(&mut self, at: usize, hash: usize, item: V) -> usize {
        let filled = self.filled;
        let slots = self.slots_mut();
        let is_full = filled + 1 == slots.len();
        let slot = &mut slots[at];
        let first_use = slot.is_unused();
        if first_use && is_full {
            return self.put_late(hash, item);
        }
        slot.hash = hash;
        slot.item = Some(item);
        self.used += 1;
        self.filled += usize::from(first_use);
        self.changed = self.changed.wrapping_add(1);
        self.may_resize(at)
    }

    /// Puts `item` back into the slot at `at`, which it was taken out of. False, with the item gone, when that
    /// is not free any more.
    #[inline]
    pub fn put_back(&mut self, at: usize, hash: usize, item: V) -> bool {
        match self.slots_mut().get_mut(at) {
            Some(slot) if slot.hash == REMOVED && slot.item.is_none() => {
                slot.hash = hash;
                slot.item = Some(item);
                self.used += 1;
                self.changed = self.changed.wrapping_add(1);
                true
            }
            _ => false,
        }
    }

    /// Puts an item that no slot of the locked table is left for behind them.
    #[cold]
    #[inline(never)]
    fn put_late(&mut self, hash: usize, item: V) -> usize {
        self.used += 1;
        self.changed = self.changed.wrapping_add(1);
        let late = self.late.get_or_insert_with(|| {
            Box::new(Late {
                slots: Vec::new(),
                index: HashMap::new(),
                free: Vec::new(),
            })
        });
        let at = late.free.pop().unwrap_or(late.slots.len());
        if at == late.slots.len() {
            late.slots.push(Slot::EMPTY);
        }
        late.index.insert(item.name().into(), at);
        let slot = &mut late.slots[at];
        slot.hash = hash;
        slot.item = Some(item);
        self.slots().len() + at
    }

    #[cold]
    #[inline(never)]
    fn remove_late(&mut self, at: usize) -> Option<V> {
        let at = at - self.slots().len();
        let late = self.late.as_mut()?;
        let item = late.slots.get_mut(at)?.item.take()?;
        late.index.remove(item.name());
        late.free.push(at);
        self.used -= 1;
        self.changed = self.changed.wrapping_add(1);
        Some(item)
    }

    /// Takes the item at `at` out.
    #[inline]
    pub fn remove(&mut self, at: usize) -> Option<V> {
        let Some(slot) = self.slots_mut().get_mut(at) else {
            return self.remove_late(at);
        };
        let item = slot.item.take()?;
        slot.hash = REMOVED;
        self.used -= 1;
        self.changed = self.changed.wrapping_add(1);
        self.may_resize(at);
        Some(item)
    }

    /// Gives back a [`Self::lock`]. The table gets the size that it needs.
    #[inline]
    pub fn unlock(&mut self) {
        self.locked -= 1;
        self.may_resize(0);
    }

    /// Gives back a [`Self::lock`] of a table that has not changed since.
    #[inline]
    pub const fn unlock_unchanged(&mut self) {
        self.locked -= 1;
    }

    /// Takes all items out but those at `places`, which came first of all. The table is then as if the
    /// others had never come. False, and nothing changes, for a table that has grown since or that lost
    /// an item: those that are left may have moved.
    #[inline]
    pub fn keep_first(&mut self, places: &[usize], mut gone: impl FnMut(V)) -> bool {
        if self.large.is_some() || self.late.is_some() || self.filled != self.used {
            return false;
        }
        for (at, slot) in self.small.iter_mut().enumerate() {
            if self.used == places.len() {
                break;
            }
            if !places.contains(&at)
                && let Some(item) = slot.item.take()
            {
                slot.hash = 0;
                self.used -= 1;
                self.changed = self.changed.wrapping_add(1);
                gone(item);
            }
        }
        self.filled = self.used;
        true
    }

    /// Empties the slots from `at` on until one has an item, which it gives; `at` is behind it then.
    /// The table is as new after the call that gives `None`.
    #[inline]
    pub fn drain_next(&mut self, at: &mut usize) -> Option<V> {
        while let Some(late) = &mut self.late {
            let Some(slot) = late.slots.pop() else {
                self.late = None;
                break;
            };
            if let Some(item) = slot.item {
                late.index.remove(item.name());
                self.used -= 1;
                return Some(item);
            }
        }
        while self.filled > 0 {
            let Some(slot) = self.slots_mut().get_mut(*at) else {
                // An item came to a slot that was empty already.
                *at = 0;
                continue;
            };
            *at += 1;
            let unused = slot.is_unused();
            let item = slot.item.take();
            slot.hash = 0;
            if !unused {
                self.filled -= 1;
            }
            if item.is_some() {
                self.used -= 1;
                return item;
            }
        }
        if *at > 0 {
            self.large = None;
            self.changed = self.changed.wrapping_add(1);
        }
        None
    }

    /// Gives the table the size that it needs, as nvim does. Where the item that is at `at` is then.
    #[inline]
    fn may_resize(&mut self, at: usize) -> usize {
        if self.locked > 0 || self.filled < SMALL - 1 && self.large.is_none() {
            return at;
        }
        let (old_size, is_small) = (self.slots().len(), self.large.is_none());
        match compute_resize_target(old_size, self.used, self.filled, is_small, 0) {
            Some(size) => self.resize(size, at),
            None => at,
        }
    }

    #[inline(never)]
    fn resize(&mut self, size: usize, at: usize) -> usize {
        let small = core::mem::replace(&mut self.small, [const { Slot::EMPTY }; SMALL]);
        let large = self.large.take();
        let late = self.late.take();
        if size > SMALL {
            let slots = core::iter::repeat_with(|| Slot::EMPTY).take(size);
            self.large = Some(slots.collect());
        }
        let slots = self.slots_mut();
        let at = match large {
            Some(old) => move_items(old.into_vec(), slots, at),
            None => move_items(small, slots, at),
        };
        if let Some(late) = late {
            move_items(late.slots, slots, usize::MAX);
        }
        self.finish_resize();
        at
    }
}

/// Moves the items of `old` to the empty `slots`, in the order of the old ones. The new place of the
/// item that was at `at`.
fn move_items<V>(
    old: impl IntoIterator<Item = Slot<V>>,
    slots: &mut [Slot<V>],
    at: usize,
) -> usize {
    let mask = slots.len() - 1;
    let mut moved = 0;
    for (from, slot) in old.into_iter().enumerate() {
        if slot.item.is_none() {
            continue;
        }
        let (mut index, mut perturb) = (slot.hash & mask, slot.hash);
        while slots[index & mask].item.is_some() {
            (index, perturb) = next_probe(index, perturb);
        }
        slots[index & mask] = slot;
        if from == at {
            moved = index & mask;
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::{Named, Place, SMALL, Table};
    use crate::hash::hash_bytes;

    impl Named for String {
        fn name(&self) -> &[u8] {
            self.as_bytes()
        }
    }

    fn add(table: &mut Table<String>, name: &str) {
        let hash = hash_bytes(name.as_bytes());
        match table.place(name.as_bytes(), hash) {
            Place::Free(at) => assert_eq!(table.put(at, hash, name.to_owned()), name),
            Place::Taken(_) => panic!("{name} is there"),
        }
    }

    fn remove(table: &mut Table<String>, name: &str) {
        let hash = hash_bytes(name.as_bytes());
        match table.place(name.as_bytes(), hash) {
            Place::Taken(at) => assert_eq!(table.remove(at).as_deref(), Some(name)),
            Place::Free(_) => panic!("{name} is not there"),
        }
    }

    fn names(table: &Table<String>) -> Vec<&str> {
        table.entries().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn the_sizes_are_those_of_nvim() {
        let mut table = Table::EMPTY;
        let mut sizes = Vec::new();
        for number in 0..400 {
            add(&mut table, &format!("k{number}"));
            if sizes.last().is_none_or(|&(_, size)| size != table.size()) {
                sizes.push((table.len(), table.size()));
            }
        }
        assert_eq!(sizes, [(1, 16), (15, 64), (43, 256), (171, 1024)]);
        for number in 0..400 {
            remove(&mut table, &format!("k{number}"));
        }
        assert_eq!((table.len(), table.size()), (0, 16));
    }

    #[test]
    fn a_locked_table_keeps_its_slots() {
        let mut table = Table::EMPTY;
        table.lock();
        for name in ["a", "b", "c"] {
            add(&mut table, name);
        }
        let place = table.place(b"b", hash_bytes(b"b"));
        remove(&mut table, "a");
        add(&mut table, "a");
        assert_eq!(table.place(b"b", hash_bytes(b"b")), place);
        assert_eq!(names(&table), ["a", "b", "c"]);
        table.unlock();
        assert_eq!(names(&table), ["a", "b", "c"]);
    }

    #[test]
    fn a_locked_table_takes_more_than_its_slots() {
        let mut table = Table::EMPTY;
        for name in ["a", "b", "c"] {
            add(&mut table, name);
        }
        table.lock();
        let hash = |name: &str| hash_bytes(name.as_bytes());
        let first = ["a", "b", "c"].map(|name| table.place(name.as_bytes(), hash(name)));
        (0..100).for_each(|n| add(&mut table, &format!("k{n}")));
        assert_eq!((table.len(), table.filled), (103, SMALL - 1));
        assert!(table.find(b"no", hash("no")).is_none());
        for name in ["b", "k3", "k50", "k99"] {
            remove(&mut table, name);
            assert!(table.find(name.as_bytes(), hash(name)).is_none());
            add(&mut table, name);
            assert_eq!(
                table.find(name.as_bytes(), hash(name)).map(String::as_str),
                Some(name)
            );
        }
        assert_eq!(first[0], table.place(b"a", hash("a")));
        assert_eq!(first[2], table.place(b"c", hash("c")));
        let places: Vec<usize> = table.entries_from(0).map(|(at, ..)| at).collect();
        assert_eq!(places.len(), 103);
        for at in places {
            let name = table.get(at).expect("an item").clone();
            assert_eq!(table.place(name.as_bytes(), hash(&name)), Place::Taken(at));
            assert_eq!(table.get_mut(at), Some(&mut name.clone()));
            let next = table.entries_from(at).next();
            assert_eq!(next.map(|(at, ..)| at), Some(at));
        }
        assert_eq!(names(&table).len(), 103);
        table.unlock();
        assert!(table.late.is_none());
        assert_eq!((table.len(), table.size()), (103, 512));
        let found = |n| table.find(format!("k{n}").as_bytes(), hash(&format!("k{n}")));
        assert!((0..100).all(|n| found(n).is_some()));
    }

    #[test]
    fn a_full_locked_table_is_drained_to_the_end() {
        let mut table = Table::EMPTY;
        table.lock();
        (0..40).for_each(|n| add(&mut table, &format!("k{n}")));
        let (mut at, mut count) = (0, 0);
        while table.drain_next(&mut at).is_some() {
            count += 1;
        }
        assert_eq!((count, table.len(), table.size()), (40, 0, SMALL));
    }

    #[test]
    fn a_table_that_keeps_its_first_items_is_as_if_no_other_came() {
        let first = ["0", "000", "firstline", "lastline"];
        for count in 0..30 {
            let mut table = Table::EMPTY;
            first.iter().for_each(|name| add(&mut table, name));
            let place = |name: &str| table.place(name.as_bytes(), hash_bytes(name.as_bytes()));
            let places = first.map(|name| match place(name) {
                Place::Taken(at) => at,
                Place::Free(_) => panic!("{name} is not there"),
            });
            let before: Vec<String> = names(&table).iter().map(ToString::to_string).collect();
            (0..count).for_each(|n| add(&mut table, &format!("arg{n}")));
            let is_small = table.large.is_none();
            let mut gone = 0;
            assert_eq!(table.keep_first(&places, |_| gone += 1), is_small);
            if is_small {
                assert_eq!((gone, table.len(), table.filled), (count, 4, 4));
                assert_eq!(names(&table), before);
                let unused = table.small.iter().filter(|slot| slot.is_unused());
                assert_eq!(unused.count(), SMALL - 4);
            }
        }
    }

    #[test]
    fn what_comes_while_a_table_is_drained_goes_too() {
        let mut table = Table::EMPTY;
        for n in 0..12 {
            add(&mut table, &format!("k{n}"));
        }
        let (mut at, mut taken) = (0, 0);
        while table.drain_next(&mut at).is_some() {
            taken += 1;
            if taken <= 8 {
                add(&mut table, &format!("new{taken}"));
            }
        }
        assert_eq!((taken, table.len(), table.filled), (20, 0, 0));
    }

    #[test]
    fn a_drained_table_is_as_new() {
        let mut table = Table::EMPTY;
        for number in 0..40 {
            add(&mut table, &format!("k{number}"));
        }
        remove(&mut table, "k7");
        let (mut at, mut count) = (0, 0);
        while table.drain_next(&mut at).is_some() {
            count += 1;
        }
        assert_eq!((count, table.len(), table.size()), (39, 0, 16));
        add(&mut table, "k7");
        assert_eq!(names(&table), ["k7"]);
        assert!(table.find(b"k8", hash_bytes(b"k8")).is_none());
    }

    #[test]
    fn a_name_with_the_hash_of_another_is_another() {
        let mut table = Table::EMPTY;
        for name in ["x", "y", "z"] {
            let Place::Free(at) = table.place(name.as_bytes(), 0) else {
                panic!("{name} is there");
            };
            table.put(at, 0, name.to_owned());
        }
        assert_eq!(table.find(b"z", 0).map(String::as_str), Some("z"));
        assert!(table.find(b"w", 0).is_none());
    }
}
