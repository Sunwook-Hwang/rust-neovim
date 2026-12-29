//! What the modifiers of the running Ex command tell the rest of the editor (`cmdmod`).
//!
//! Every command sets them twice and most have none, so they are plain numbers here. What only some
//! modifiers need, and what has to be undone, belongs to `NativeModifiers` in the command crate.
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

/// The modifiers of an Ex command that others look at while it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub flags: i32,
    pub split: i32,
    pub tab: i32,
    pub verbose: i32,
    pub filter_force: bool,
}

static FLAGS: AtomicI32 = AtomicI32::new(0);
static SPLIT: AtomicI32 = AtomicI32::new(0);
static TAB: AtomicI32 = AtomicI32::new(0);
static VERBOSE: AtomicI32 = AtomicI32::new(0);
static FILTER_FORCE: AtomicBool = AtomicBool::new(false);

#[inline]
pub fn flags() -> i32 {
    FLAGS.load(Relaxed)
}

#[inline]
pub fn set_flags(value: i32) {
    FLAGS.store(value, Relaxed);
}

#[inline]
pub fn split() -> i32 {
    SPLIT.load(Relaxed)
}

#[inline]
pub fn set_split(value: i32) {
    SPLIT.store(value, Relaxed);
}

#[inline]
pub fn tab() -> i32 {
    TAB.load(Relaxed)
}

#[inline]
pub fn set_tab(value: i32) {
    TAB.store(value, Relaxed);
}

#[inline]
pub fn verbose() -> i32 {
    VERBOSE.load(Relaxed)
}

#[inline]
pub fn filter_force() -> bool {
    FILTER_FORCE.load(Relaxed)
}

/// Sets the modifiers of the running command and gives the ones before.
#[inline]
pub fn replace(new: Modifiers) -> Modifiers {
    let old = Modifiers {
        flags: flags(),
        split: split(),
        tab: tab(),
        verbose: verbose(),
        filter_force: filter_force(),
    };
    set_flags(new.flags);
    set_split(new.split);
    set_tab(new.tab);
    VERBOSE.store(new.verbose, Relaxed);
    FILTER_FORCE.store(new.filter_force, Relaxed);
    old
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_gives_the_modifiers_before() {
        let new = Modifiers {
            flags: 0x10,
            split: 2,
            tab: 3,
            verbose: 5,
            filter_force: true,
        };
        let before = replace(new);
        assert_eq!((flags(), split(), tab(), verbose()), (0x10, 2, 3, 5));
        assert!(filter_force());
        assert_eq!(replace(before), new);
        assert_eq!(flags(), before.flags);
    }
}
