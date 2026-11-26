//! Owner A (3면): `SteelRefTable` rooting values behind `i32` handles.
//!
//! The table is the only owner of Steel values the editor keeps (callbacks in
//! autocmds, keymaps, user commands, buffer listeners, `ScriptFn`). Storage takes a
//! `RootedSteelVal`, so a value cannot be kept without a GC root.

use core::cell::RefCell;
use std::mem::ManuallyDrop;

use steel::{RootedSteelVal, SteelVal};

#[derive(Default)]
struct Table {
    slots: Vec<Option<RootedSteelVal>>,
    free: Vec<usize>,
}

thread_local! {
    // See runtime.rs: roots must not be dropped by thread-local teardown.
    static TABLE: ManuallyDrop<RefCell<Table>> = ManuallyDrop::new(RefCell::default());
}

/// Ids are `>= 1` so they never collide with the `LUA_NOREF`/`LUA_REFNIL` sentinels.
fn index(id: i32) -> Option<usize> {
    usize::try_from(id).ok()?.checked_sub(1)
}

pub(crate) fn insert(value: RootedSteelVal) -> i32 {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        let index = match t.free.pop() {
            Some(index) => {
                t.slots[index] = Some(value);
                index
            }
            None => {
                t.slots.push(Some(value));
                t.slots.len() - 1
            }
        };
        i32::try_from(index + 1).expect("Steel ref table overflow")
    })
}

pub(crate) fn get(id: i32) -> Option<SteelVal> {
    TABLE.with(|t| {
        let t = t.borrow();
        t.slots.get(index(id)?)?.as_ref().map(|r| r.value().clone())
    })
}

pub(crate) fn remove(id: i32) {
    // Drop the root outside the borrow: unrooting never calls back, but keep it simple.
    let old = TABLE.with(|t| {
        let mut t = t.borrow_mut();
        let i = index(id)?;
        let old = t.slots.get_mut(i)?.take()?;
        t.free.push(i);
        Some(old)
    });
    drop(old);
}

pub(crate) fn live_count() -> usize {
    TABLE.with(|t| t.borrow().slots.iter().filter(|s| s.is_some()).count())
}

pub(crate) fn clear() {
    let old = TABLE.with(|t| core::mem::take(&mut *t.borrow_mut()));
    drop(old);
}
