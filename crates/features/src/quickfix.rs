//! Quickfix list and history ownership. Native window and buffer services retain their owners.
pub mod adjacent;
pub mod buffer;
pub mod command;
pub mod control;
pub mod display;
pub mod dummy;
pub mod flow;
pub mod help;
pub mod input;
pub mod intake;
pub mod jump;
pub mod lifecycle;
pub mod make;
pub mod navigation;
pub mod open;
pub mod parser;
pub mod properties;
pub mod render;
pub mod retired;
pub mod setters;
mod stacks;
pub mod vimgrep;
pub mod window_state;
use crate::value::{self, Callback, Value};
use core::{
    ffi::{CStr, c_void},
    ops::{Deref, DerefMut},
    ptr,
    sync::atomic::Ordering,
};
use reovim_state::typed_refs::{LiveWindowMut, win};
use stacks::{EntryKey, EntryMark, ListHandle, Stack, StackKind};
use std::ffi::CString;
use std::rc::Rc;
/// A value that is cleared when its owner goes.
#[derive(Default)]
pub struct HeldValue(Value);

impl HeldValue {
    /// A copy of `value`. One that is no value at all gives an error message, as in nvim.
    pub(super) fn copy_of(value: &Value) -> Self {
        Self(value.duplicate())
    }
}

impl Drop for HeldValue {
    fn drop(&mut self) {
        self.0.clear();
    }
}

impl Deref for HeldValue {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.0
    }
}

impl DerefMut for HeldValue {
    fn deref_mut(&mut self) -> &mut Value {
        &mut self.0
    }
}

#[derive(Default)]
pub struct Entry {
    pub line: i32,
    pub end_line: i32,
    pub buffer: i32,
    pub column: i32,
    pub end_column: i32,
    pub number: i32,
    pub module: Option<CString>,
    /// The name, when it is not the one of the buffer.
    pub filename: Option<CString>,
    pub pattern: Option<CString>,
    pub text: CString,
    pub user: HeldValue,
    pub visual: i8,
    pub kind: i8,
    /// Its line was deleted.
    pub cleared: bool,
    pub valid: bool,
}
/// A list of a stack, or an empty one. It is only the handle of its contents: a new list on a full
/// stack gives the handles, not the lists, to the places before.
#[derive(Default)]
pub struct List {
    contents: Box<ListContents>,
}

#[cfg(test)]
impl From<ListContents> for List {
    fn from(contents: ListContents) -> Self {
        Self {
            contents: Box::new(contents),
        }
    }
}

impl Deref for List {
    type Target = ListContents;
    fn deref(&self) -> &ListContents {
        &self.contents
    }
}

impl DerefMut for List {
    fn deref_mut(&mut self) -> &mut ListContents {
        &mut self.contents
    }
}

pub struct ListContents {
    pub id: u32,
    pub kind: i32,
    entries: Vec<Entry>,
    /// The place of the current entry in `entries`.
    pub current: usize,
    /// The number of the current entry, 0 while no valid one was added.
    pub index: i32,
    pub none_valid: bool,
    pub has_user: bool,
    title: Option<CString>,
    pub context: Option<HeldValue>,
    pub callback: Callback,
    pub directories: Vec<CString>,
    pub files: Vec<CString>,
    pub multiline: bool,
    pub ignore: bool,
    pub scan: bool,
    pub changed: i32,
    /// How often the entries of this list were freed.
    freed: u32,
}

impl Default for ListContents {
    fn default() -> Self {
        Self {
            id: 0,
            kind: 0,
            entries: Vec::new(),
            current: 0,
            index: 0,
            none_valid: false,
            has_user: false,
            title: None,
            context: None,
            callback: Callback::None,
            directories: Vec::new(),
            files: Vec::new(),
            multiline: false,
            ignore: false,
            scan: false,
            changed: 0,
            freed: 0,
        }
    }
}

impl ListContents {
    /// Returns `true` if the list contains no quickfix entries.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many entries it has.
    #[inline]
    pub fn count(&self) -> i32 {
        self.entries.len() as i32
    }

    /// Its entries, in their order.
    #[inline]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Makes the first entry the current one.
    fn select_first(&mut self) {
        self.current = 0;
        self.index = 1;
    }

    /// Adds `entry` at the end. The first valid one becomes the current one.
    fn push(&mut self, entry: Entry) {
        if self.entries.is_empty() {
            self.current = 0;
            self.index = 0;
        }
        let valid = entry.valid;
        self.entries.push(entry);
        if self.index == 0 && valid {
            self.current = self.entries.len() - 1;
            self.index = self.count();
        }
    }

    /// Returns `true` if the list has at least one valid quickfix entry.
    #[inline]
    pub fn is_valid(&self) -> bool {
        !self.is_empty() && !self.none_valid
    }

    /// Bumps the quickfix list change counter (`changedtick`).
    #[inline]
    pub fn bump_changed(&mut self) {
        self.changed = self.changed.wrapping_add(1);
    }

    /// Resets item-level list state after the entries have been freed.
    #[inline]
    pub fn reset_items_state(&mut self) {
        self.current = 0;
        self.index = 0;
        self.none_valid = true;
        self.directories.clear();
        self.files.clear();
        self.multiline = false;
        self.ignore = false;
        self.scan = false;
    }

    /// Frees all entries and resets item-level state.
    pub(crate) fn free_items(&mut self) {
        self.entries = Vec::new();
        self.freed = self.freed.wrapping_add(1);
        self.reset_items_state();
    }

    /// The title.
    pub(crate) fn title(&self) -> Option<&CStr> {
        self.title.as_deref()
    }

    /// Replaces this list's title with a copy of `text` (or clears it when `None`).
    pub(crate) fn set_title(&mut self, text: Option<&CStr>) {
        self.title = text.map(CStr::to_owned);
    }

    /// Frees all items, title, context, and callback owned by this quickfix list.
    pub(crate) fn clear(&mut self) {
        self.free_items();
        self.title = None;
        self.context = None;
        if !matches!(self.callback, Callback::None) {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut self.callback);
        }
        self.id = 0;
        self.changed = 0;
    }

    /// The directory that the last `%D` line entered.
    #[inline]
    pub fn current_directory(&self) -> Option<&CStr> {
        self.directories.last().map(CString::as_c_str)
    }
}

#[inline(always)]
pub(crate) fn next_list_id() -> u32 {
    retired::last_qf_id
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1)
}

#[inline]
fn adjusted_current_after_pop(current: i32, new_count: i32) -> i32 {
    if current == 0 {
        new_count - 1
    } else {
        current - 1
    }
}
/// The part of `path` after the working directory, or all of it.
pub(super) fn try_shorten_fname(path: &CStr) -> &CStr {
    let mut dir = [0u8; 4096];
    crate::runtime_rs::uv::os::current_dir(&mut dir)
        .ok()
        .and_then(|dir| crate::paths::native::text_in_directory(path, dir))
        .filter(|suffix| !suffix.is_empty())
        .unwrap_or(path)
}

/// Changes how many lists a stack can hold, and shows the change in its window.
pub(crate) fn reovim_qf_resize(stack: &Stack, n: i32) {
    if stack.resize(n) {
        buffer::reovim_qf_buffer_update(stack, None);
    }
}

/// The window lets go of its location stacks.
fn free_window(window: &mut LiveWindowMut<'_>) {
    stacks::let_go(window, stacks::WIN_LLIST);
    stacks::let_go(window, win::LLIST_REF);
}

/// Frees the location stacks of `window`, or without one the lists of the global stack.
pub(crate) fn reovim_qf_free_all(window: *mut c_void) {
    // SAFETY: the caller gives null or a window that is not freed yet.
    if let Some(mut window) = unsafe { LiveWindowMut::from_raw(window) } {
        free_window(&mut window);
    } else if let Some(stack) = stacks::global_if_made() {
        stack.clear_lists();
    }
}

pub extern "C" fn reovim_qf_init_stack(n: i32) {
    stacks::make_global(n);
}

pub extern "C" fn reovim_qf_stack_buffer() -> i32 {
    stacks::global().buffer.get()
}

pub extern "C" fn reovim_qf_resize_global(n: i32) {
    reovim_qf_resize(&stacks::global(), n);
}

#[cfg(test)]
mod tests {
    use super::{Entry, List, ListContents};

    fn make_list(id: u32, count: usize, none_valid: bool) -> List {
        List::from(ListContents {
            id,
            entries: (0..count).map(|_| Entry::default()).collect(),
            none_valid,
            ..ListContents::default()
        })
    }

    #[test]
    fn list_state_and_changedtick_helpers() {
        let mut empty = make_list(1, 0, false);
        assert!(empty.is_empty());
        assert!(!empty.is_valid());
        assert!(empty.current_directory().is_none());

        let invalid = make_list(2, 3, true);
        assert!(!invalid.is_empty());
        assert!(!invalid.is_valid());

        let mut valid = make_list(3, 2, false);
        assert!(!valid.is_empty());
        assert!(valid.is_valid());

        valid.changed = i32::MAX;
        valid.bump_changed();
        assert_eq!(valid.changed, i32::MIN);
        empty.bump_changed();
        assert_eq!(empty.changed, 1);
    }

    #[test]
    fn adjusted_current_after_pop_clamps_and_wraps() {
        assert_eq!(super::adjusted_current_after_pop(0, 3), 2);
        assert_eq!(super::adjusted_current_after_pop(1, 3), 0);
        assert_eq!(super::adjusted_current_after_pop(2, 3), 1);
    }

    #[test]
    fn a_reset_list_has_no_state_of_the_parser() {
        let mut list = List::from(ListContents {
            id: 7,
            index: 3,
            none_valid: false,
            directories: vec![c"dir".to_owned()],
            files: vec![c"file".to_owned()],
            multiline: true,
            ignore: true,
            scan: true,
            ..ListContents::default()
        });
        list.reset_items_state();
        assert_eq!(list.index, 0);
        assert!(list.none_valid);
        assert!(list.directories.is_empty());
        assert!(list.files.is_empty());
        assert!(!list.multiline);
        assert!(!list.ignore);
        assert!(!list.scan);
    }
}
