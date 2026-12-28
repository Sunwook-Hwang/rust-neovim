//! Typed state of the running Ex command's modifiers (`cmdmod`), replacing untyped `Align8<80>`.
use crate::allocation::HeapText;
use core::cell::Cell;

/// Owned modifier state of one Ex command (excluding the regex `Match` stored in `reovim-state`).
#[derive(Default)]
pub struct CmdMod {
    pub flags: i32,
    pub split: i32,
    pub tab: i32,
    pub filter_pattern: Option<HeapText>,
    pub filter_force: bool,
    pub verbose: i32,
    pub saved_eventignore: Option<HeapText>,
    pub sandbox: i32,
    pub saved_verbose: i64,
    pub saved_silent: i32,
    pub saved_scroll: i32,
    pub error_silent: i32,
}

struct CurrentCmdMod {
    flags: Cell<i32>,
    split: Cell<i32>,
    tab: Cell<i32>,
    filter_pattern: Cell<Option<HeapText>>,
    filter_force: Cell<bool>,
    verbose: Cell<i32>,
    saved_eventignore: Cell<Option<HeapText>>,
    sandbox: Cell<i32>,
    saved_verbose: Cell<i64>,
    saved_silent: Cell<i32>,
    saved_scroll: Cell<i32>,
    error_silent: Cell<i32>,
}

impl CurrentCmdMod {
    const fn new() -> Self {
        Self {
            flags: Cell::new(0),
            split: Cell::new(0),
            tab: Cell::new(0),
            filter_pattern: Cell::new(None),
            filter_force: Cell::new(false),
            verbose: Cell::new(0),
            saved_eventignore: Cell::new(None),
            sandbox: Cell::new(0),
            saved_verbose: Cell::new(0),
            saved_silent: Cell::new(0),
            saved_scroll: Cell::new(0),
            error_silent: Cell::new(0),
        }
    }

    #[inline]
    fn replace(&self, value: CmdMod) -> CmdMod {
        CmdMod {
            flags: self.flags.replace(value.flags),
            split: self.split.replace(value.split),
            tab: self.tab.replace(value.tab),
            filter_pattern: self.filter_pattern.replace(value.filter_pattern),
            filter_force: self.filter_force.replace(value.filter_force),
            verbose: self.verbose.replace(value.verbose),
            saved_eventignore: self.saved_eventignore.replace(value.saved_eventignore),
            sandbox: self.sandbox.replace(value.sandbox),
            saved_verbose: self.saved_verbose.replace(value.saved_verbose),
            saved_silent: self.saved_silent.replace(value.saved_silent),
            saved_scroll: self.saved_scroll.replace(value.saved_scroll),
            error_silent: self.error_silent.replace(value.error_silent),
        }
    }

    #[inline]
    fn restore(&self, saved: CmdMod) -> Option<CmdMod> {
        let saved_eventignore = self.saved_eventignore.replace(saved.saved_eventignore);
        let filter_pattern = self.filter_pattern.replace(saved.filter_pattern);
        let nothing = self.saved_verbose.get() == 0
            && self.sandbox.get() == 0
            && self.saved_silent.get() == 0
            && saved_eventignore.is_none()
            && filter_pattern.is_none();
        if nothing {
            self.flags.set(saved.flags);
            self.split.set(saved.split);
            self.tab.set(saved.tab);
            self.filter_force.set(saved.filter_force);
            self.verbose.set(saved.verbose);
            self.sandbox.set(saved.sandbox);
            self.saved_verbose.set(saved.saved_verbose);
            self.saved_silent.set(saved.saved_silent);
            self.saved_scroll.set(saved.saved_scroll);
            self.error_silent.set(saved.error_silent);
            return None;
        }
        Some(CmdMod {
            flags: self.flags.replace(saved.flags),
            split: self.split.replace(saved.split),
            tab: self.tab.replace(saved.tab),
            filter_pattern,
            filter_force: self.filter_force.replace(saved.filter_force),
            verbose: self.verbose.replace(saved.verbose),
            saved_eventignore,
            sandbox: self.sandbox.replace(saved.sandbox),
            saved_verbose: self.saved_verbose.replace(saved.saved_verbose),
            saved_silent: self.saved_silent.replace(saved.saved_silent),
            saved_scroll: self.saved_scroll.replace(saved.saved_scroll),
            error_silent: self.error_silent.replace(saved.error_silent),
        })
    }
}

thread_local! {
    static CURRENT: CurrentCmdMod = const { CurrentCmdMod::new() };
}

#[inline(always)]
pub fn flags() -> i32 {
    CURRENT.with(|c| c.flags.get())
}

#[inline(always)]
pub fn set_flags(value: i32) {
    CURRENT.with(|c| c.flags.set(value));
}

#[inline(always)]
pub fn split() -> i32 {
    CURRENT.with(|c| c.split.get())
}

#[inline(always)]
pub fn set_split(value: i32) {
    CURRENT.with(|c| c.split.set(value));
}

#[inline(always)]
pub fn tab() -> i32 {
    CURRENT.with(|c| c.tab.get())
}

#[inline(always)]
pub fn set_tab(value: i32) {
    CURRENT.with(|c| c.tab.set(value));
}

#[inline(always)]
pub fn verbose() -> i32 {
    CURRENT.with(|c| c.verbose.get())
}

#[inline(always)]
pub fn filter_force() -> bool {
    CURRENT.with(|c| c.filter_force.get())
}

#[inline(always)]
pub fn take_error_silent() -> i32 {
    CURRENT.with(|c| c.error_silent.replace(0))
}

#[inline]
pub fn replace(value: CmdMod) -> CmdMod {
    CURRENT.with(|c| c.replace(value))
}

#[inline]
pub fn restore(saved: CmdMod) -> Option<CmdMod> {
    CURRENT.try_with(|c| c.restore(saved)).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_and_restore_round_trip_with_fast_and_undo_paths() {
        let saved = replace(CmdMod {
            flags: 0x10,
            split: 2,
            tab: 3,
            filter_force: true,
            verbose: 5,
            error_silent: 2,
            ..CmdMod::default()
        });
        assert_eq!((flags(), split(), tab(), verbose()), (0x10, 2, 3, 5));
        assert!(filter_force());
        assert_eq!(take_error_silent(), 2);
        assert_eq!(take_error_silent(), 0);
        assert!(restore(saved).is_none());

        let saved = replace(CmdMod {
            sandbox: 1,
            saved_silent: 3,
            ..CmdMod::default()
        });
        let undone = restore(saved).expect("non-empty undo state must be returned");
        assert_eq!((undone.sandbox, undone.saved_silent), (1, 3));
    }
}
