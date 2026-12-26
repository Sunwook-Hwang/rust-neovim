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
pub mod vimgrep;
pub mod window_state;
use crate::value::{self, Callback, Value};
use core::{
    ffi::{CStr, c_void},
    ops::{Deref, DerefMut},
    ptr,
    sync::atomic::Ordering,
};
use reovim_state::typed_refs::{FieldOffset, LiveWindowMut, WindowTag, win};
#[repr(C)]
pub struct Entry {
    pub next: *mut Entry,
    pub previous: *mut Entry,
    pub line: i32,
    pub end_line: i32,
    pub buffer: i32,
    pub column: i32,
    pub end_column: i32,
    pub number: i32,
    pub module: *mut u8,
    pub filename: *mut u8,
    pub pattern: *mut u8,
    pub text: *mut u8,
    pub visual: i8,
    pub cleared: i8,
    pub kind: i8,
    pub user: Value,
    pub valid: i8,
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
    pub first: *mut Entry,
    pub last: *mut Entry,
    pub current: *mut Entry,
    pub count: i32,
    pub index: i32,
    pub none_valid: bool,
    pub has_user: bool,
    pub title: *mut u8,
    pub context: *mut Value,
    pub callback: Callback,
    pub directories: Vec<std::ffi::CString>,
    pub files: Vec<std::ffi::CString>,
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
            first: ptr::null_mut(),
            last: ptr::null_mut(),
            current: ptr::null_mut(),
            count: 0,
            index: 0,
            none_valid: false,
            has_user: false,
            title: ptr::null_mut(),
            context: ptr::null_mut(),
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

/// A place for a list in a stack. Its address stays the same as long as the stack lives.
///
/// A command keeps the address of its list while autocommands and callbacks run. These can make a
/// new list, which moves the lists of a full stack one place down: the command goes on with the
/// list that is in its place now, as nvim does. They can also set `chistory`: the places move with
/// their lists then, and the place of a list that is dropped stays as an unused one.
#[derive(Default)]
pub struct Slot(Box<List>);

impl Deref for Slot {
    type Target = List;
    fn deref(&self) -> &List {
        &self.0
    }
}

impl DerefMut for Slot {
    fn deref_mut(&mut self) -> &mut List {
        &mut self.0
    }
}

/// The place of the list that a command works on, kept while autocommands and callbacks run.
///
/// They can change the list or put another one in its place, so there is no reference to it: the
/// handle only lends one to a closure that runs none of them. A command that runs autocommands
/// counts as busy, which keeps its stack.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ListHandle(ptr::NonNull<List>);

impl ListHandle {
    fn new(list: &mut List) -> Self {
        Self(ptr::NonNull::from(list))
    }

    const fn as_ptr(self) -> *mut List {
        self.0.as_ptr()
    }

    /// Lends the list for `f`, which must not run autocommands or other editor callbacks.
    fn with<R>(self, f: impl FnOnce(&mut List) -> R) -> R {
        // SAFETY: `new` got a place in a stack that lives for the whole command, and the borrow
        // ends with `f`, before a callback can reach the list through another pointer.
        f(unsafe { &mut *self.0.as_ptr() })
    }
}

/// An entry of a list, kept while autocommands and callbacks run: they can free it.
#[derive(Clone, Copy)]
struct EntryKey {
    list: ListHandle,
    id: u32,
    freed: u32,
    entry: *mut Entry,
}

impl EntryKey {
    /// The key of `entry`, which is null or an entry of `list`.
    fn new(list: &mut List, entry: *mut Entry) -> Self {
        Self {
            id: list.id,
            freed: list.freed,
            entry,
            list: ListHandle::new(list),
        }
    }

    /// Whether the entry is still there: its list was not freed, and no other is in its place.
    fn is_in(self, list: &List) -> bool {
        list.id == self.id && list.freed == self.freed
    }

    /// The entry, or null when it is gone.
    fn get(self) -> *mut Entry {
        if self.list.with(|list| self.is_in(list)) {
            self.entry
        } else {
            ptr::null_mut()
        }
    }

    /// Makes the entry, which has number `index`, the current one of its list.
    fn make_current(self, index: i32) {
        self.list.with(|list| {
            if self.is_in(list) {
                list.current = self.entry;
                list.index = index;
            }
        });
    }
}

pub struct Stack {
    pub refs: i32,
    pub count: i32,
    pub current: i32,
    pub capacity: i32,
    /// At least `capacity` places; those after them are unused.
    lists: Vec<Slot>,
    pub kind: i32,
    pub buffer: i32,
}

impl Stack {
    /// Const constructor for static global `ql_info_actual` initialization.
    pub(crate) const fn const_empty() -> Self {
        Self {
            refs: 0,
            count: 0,
            current: 0,
            capacity: 0,
            lists: Vec::new(),
            kind: 0,
            buffer: 0,
        }
    }

    fn with_capacity(kind: i32, n: i32) -> Self {
        let len = n.max(0) as usize;
        let mut lists = Vec::with_capacity(len);
        lists.resize_with(len, Slot::default);
        Self {
            refs: i32::from(kind != 0),
            count: 0,
            current: 0,
            capacity: n,
            lists,
            kind,
            buffer: 0,
        }
    }

    pub(super) fn new_scratch() -> Self {
        Self::with_capacity(StackKind::Scratch as i32, 1)
    }
}
/// A quickfix/location stack that a command works on.
///
/// Commands run autocommands (BufEnter, WinEnter, BufReadPost, ...) that may change the stack
/// through the global or window pointer (`:colder`, `:lolder`, `setqflist()`, ...). A `&mut Stack`
/// held across such a callback would let the compiler assume the stack is unchanged (`noalias`)
/// and hide those changes from the E925/E926 checks. The handle therefore only lends borrows
/// scoped to a closure that must not run editor callbacks; every check re-reads the stack.
#[derive(Clone, Copy)]
struct StackHandle(ptr::NonNull<Stack>);

impl StackHandle {
    fn new(s: *mut Stack) -> Option<Self> {
        ptr::NonNull::new(s).map(Self)
    }

    const fn as_ptr(self) -> *mut Stack {
        self.0.as_ptr()
    }

    /// Lends the stack for `f`, which must not run autocommands or other editor callbacks.
    fn with<R>(self, f: impl FnOnce(&mut Stack) -> R) -> R {
        // SAFETY: the stack is live on the editor main thread for the whole command, and the borrow
        // ends with `f`, before any callback can reach the stack through another pointer.
        f(unsafe { &mut *self.0.as_ptr() })
    }
}

impl ListContents {
    /// Returns `true` if the list contains no quickfix entries.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count <= 0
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

    /// Resets item-level list state after linked entries have been freed.
    #[inline]
    pub fn reset_items_state(&mut self) {
        self.first = ptr::null_mut();
        self.current = ptr::null_mut();
        self.index = 0;
        self.last = ptr::null_mut();
        self.none_valid = true;
        self.directories.clear();
        self.files.clear();
        self.multiline = false;
        self.ignore = false;
        self.scan = false;
    }

    /// Frees all linked entries owned by this quickfix list and resets item-level state.
    pub(crate) fn free_items(&mut self) {
        // SAFETY: `self` is a live `List` whose linked entries are owned by quickfix.
        unsafe {
            let mut stop = false;
            while self.count != 0 && !self.first.is_null() {
                let e = self.first;
                let next = (*e).next;
                if !stop {
                    for ptr in [(*e).filename, (*e).module, (*e).text, (*e).pattern] {
                        crate::allocation::xfree(ptr.cast());
                    }
                    value::clear_value(&raw mut (*e).user);
                    stop = e == next;
                    crate::allocation::xfree(e.cast());
                    if stop {
                        self.count = 1;
                    } else {
                        self.first = next;
                    }
                }
                self.count -= 1;
            }
        }
        self.freed = self.freed.wrapping_add(1);
        self.reset_items_state();
    }

    /// The title.
    pub(crate) fn title(&self) -> Option<&CStr> {
        // SAFETY: the title is null or a NUL-terminated text that the list owns.
        (!self.title.is_null()).then(|| unsafe { CStr::from_ptr(self.title.cast()) })
    }

    /// Replaces this list's owned title with a copy of `text` (or clears it when `None`).
    pub(crate) fn set_title(&mut self, text: Option<&CStr>) {
        // SAFETY: `self.title` is null or an `xmalloc`-owned C string; when `text` is `Some`,
        // `xmalloc` returns `len + 1` writable bytes preserving the extra trailing NUL.
        unsafe {
            crate::allocation::xfree(self.title.cast());
            self.title = ptr::null_mut();
            let Some(text) = text else {
                return;
            };
            let bytes = text.to_bytes();
            let len = bytes.len() + 1;
            let p = crate::allocation::xmalloc(len + 1).cast::<u8>();
            // The length includes the source terminator; keep the extra allocated NUL.
            let buf = core::slice::from_raw_parts_mut(p, len + 1);
            buf[..bytes.len()].copy_from_slice(bytes);
            buf[bytes.len()] = 0;
            buf[len] = 0;
            self.title = p;
        }
    }

    /// Frees all items, title, context, and callback owned by this quickfix list.
    pub(crate) fn clear(&mut self) {
        self.free_items();
        // SAFETY: `self` is a live `List` whose owned title and context follow the quickfix lifetime contract.
        unsafe {
            crate::allocation::xfree(self.title.cast());
            value::reovim_tv_free(self.context);
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut self.callback);
        self.title = ptr::null_mut();
        self.context = ptr::null_mut();
        self.id = 0;
        self.changed = 0;
    }

    /// Returns a NUL-terminated pointer to the current top directory on the `%D`/`%X` stack, or null.
    #[inline]
    pub fn current_directory_ptr(&self) -> *mut u8 {
        self.directories
            .last()
            .map_or(ptr::null_mut(), |v| v.as_ptr().cast_mut().cast())
    }
}

impl Stack {
    /// Returns `true` if the quickfix/location stack holds no lists.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count <= 0
    }

    /// Returns a slice of all allocated list slots in the stack (`0..capacity`).
    ///
    /// Neovim allocates `capacity` default-initialized `List` slots, so slot `0`
    /// remains valid storage even when `self.count == 0` (matching C `&qi->qf_lists[i]`).
    #[inline]
    pub fn slots(&self) -> &[Slot] {
        &self.lists[..self.capacity.max(0) as usize]
    }

    /// Returns a mutable slice of all allocated list slots in the stack (`0..capacity`).
    #[inline]
    pub fn slots_mut(&mut self) -> &mut [Slot] {
        &mut self.lists[..self.capacity.max(0) as usize]
    }

    /// Returns a slice of the active lists in the stack (`0..count`).
    #[inline]
    pub fn lists(&self) -> &[Slot] {
        let slots = self.slots();
        let active = (self.count.max(0) as usize).min(slots.len());
        &slots[..active]
    }

    /// Returns a mutable slice of the active lists in the stack (`0..count`).
    #[inline]
    pub fn lists_mut(&mut self) -> &mut [Slot] {
        let active = self.count.max(0) as usize;
        let slots = self.slots_mut();
        let len = active.min(slots.len());
        &mut slots[..len]
    }

    /// Returns the allocated list slot at `index` (`0..capacity`), if in bounds.
    #[inline]
    pub fn slot(&self, index: usize) -> Option<&List> {
        self.slots().get(index).map(Deref::deref)
    }

    /// Returns the mutable allocated list slot at `index` (`0..capacity`), if in bounds.
    #[inline]
    pub fn slot_mut(&mut self, index: usize) -> Option<&mut List> {
        self.slots_mut().get_mut(index).map(DerefMut::deref_mut)
    }

    /// Returns the active list at `index` (`0..count`), if in bounds.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&List> {
        self.lists().get(index).map(Deref::deref)
    }

    /// Returns the mutable active list at `index` (`0..count`), if in bounds.
    #[inline]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut List> {
        self.lists_mut().get_mut(index).map(DerefMut::deref_mut)
    }

    /// Returns a mutable raw pointer to the allocated list slot at `index` (`0..capacity`),
    /// matching C `&qi->qf_lists[index]`, or null if `index` is out of capacity bounds.
    #[inline]
    pub(super) fn list_ptr_mut(&mut self, index: i32) -> *mut List {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.slot_mut(i))
            .map_or(ptr::null_mut(), ptr::from_mut)
    }

    /// Returns the allocated slot at `self.current` (`0..capacity`), including zeroed slot 0
    /// on an empty stack (matching C `qf_get_curlist(qi)`).
    #[inline]
    pub fn current_slot(&self) -> Option<&List> {
        usize::try_from(self.current)
            .ok()
            .and_then(|i| self.slot(i))
    }

    /// Returns the mutable allocated slot at `self.current` (`0..capacity`).
    #[inline]
    pub fn current_slot_mut(&mut self) -> Option<&mut List> {
        usize::try_from(self.current)
            .ok()
            .and_then(|i| self.slot_mut(i))
    }

    /// Returns the active current list (`0..count`), or `None` if the stack is empty.
    #[inline]
    pub fn current_list(&self) -> Option<&List> {
        usize::try_from(self.current).ok().and_then(|i| self.get(i))
    }

    /// Returns the mutable active current list (`0..count`), or `None` if the stack is empty.
    #[inline]
    pub fn current_list_mut(&mut self) -> Option<&mut List> {
        usize::try_from(self.current)
            .ok()
            .and_then(|i| self.get_mut(i))
    }

    /// Returns a mutable raw pointer to the allocated current list slot (`0..capacity`),
    /// matching C `qf_get_curlist(qi)`, or null if `self.lists` is unallocated.
    #[inline]
    pub(super) fn current_list_ptr(&mut self) -> *mut List {
        self.list_ptr_mut(self.current)
    }

    /// The index of the place `list` now: a changed `chistory` can move it.
    fn index_of(&self, list: ListHandle) -> Option<i32> {
        let list = list.as_ptr().cast_const();
        let at = self.lists.iter().position(|slot| ptr::eq(&**slot, list))?;
        i32::try_from(at).ok()
    }

    /// Finds the 0-based index of the list with `id` in this stack.
    #[inline]
    pub fn id_index(&self, id: u32) -> Option<usize> {
        self.lists().iter().position(|list| list.id == id)
    }

    /// Restores `self.current` to the list matching `id`. Returns `true` if found.
    #[inline]
    pub fn restore(&mut self, id: u32) -> bool {
        if self.current_slot().is_some_and(|list| list.id == id) {
            return true;
        }
        let Some(index) = self.id_index(id) else {
            return false;
        };
        self.current = index as i32;
        true
    }

    /// Frees all lists in this stack, also what a command left in a place that is unused now.
    pub(crate) fn clear_lists(&mut self) {
        for list in &mut self.lists {
            list.clear();
        }
    }

    /// Drops the oldest list; the other lists move to the place before theirs.
    fn move_lists_down(&mut self) {
        let mut slots = self.slots_mut().iter_mut();
        let Some(mut place) = slots.next() else {
            return;
        };
        place.clear();
        for next in slots {
            core::mem::swap(&mut **place, &mut **next);
            place = next;
        }
    }

    /// Drops the oldest list together with its place, so the other lists keep their addresses.
    fn drop_oldest_slot(&mut self) {
        self.lists[0].clear();
        self.lists.rotate_left(1);
        self.count -= 1;
        self.current = adjusted_current_after_pop(self.current, self.count);
    }

    /// Truncates trailing lists after `current`, evicts the oldest slot if full,
    /// and prepares the next `List` slot for population.
    fn prepare_new_list(&mut self) -> Option<&mut List> {
        while self.count > self.current + 1 {
            let last_idx = self.count - 1;
            self.count = last_idx;
            if let Some(list) = usize::try_from(last_idx)
                .ok()
                .and_then(|i| self.slot_mut(i))
            {
                list.clear();
            }
        }
        if self.count == self.capacity {
            self.move_lists_down();
            self.current = self.count - 1;
        } else {
            self.current = self.count;
            self.count += 1;
        }
        let kind = self.kind;
        let list = self.current_slot_mut()?;
        list.clear();
        **list = ListContents::default();
        list.kind = kind;
        list.id = next_list_id();
        list.has_user = false;
        Some(list)
    }

    /// Resizes the history capacity to `n`, popping excess oldest lists if shrinking below `count`.
    /// Returns `true` if the capacity changed.
    pub(crate) fn resize(&mut self, n: i32) -> bool {
        if n == self.capacity {
            return false;
        }
        if n < self.capacity && n < self.count {
            let remove = self.count - n;
            for _ in 0..remove {
                self.drop_oldest_slot();
            }
        }
        let places = self.lists.len().max(n.max(0) as usize);
        self.lists.resize_with(places, Slot::default);
        self.capacity = n;
        true
    }
}

/// Discriminant for quickfix, window-local location, and temporary scratch stacks.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StackKind {
    Global = 0,
    Location = 1,
    Scratch = 2,
}

impl StackKind {
    /// Converts a raw integer stack kind discriminant into [`StackKind`].
    #[inline]
    pub(crate) const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Global),
            1 => Some(Self::Location),
            2 => Some(Self::Scratch),
            _ => None,
        }
    }
}

enum FreeTarget<'a> {
    Global(&'a mut Stack),
    Window(LiveWindowMut<'a>),
}

pub(crate) const WIN_LLIST: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(OFF_WIN_LL);

pub(crate) const OFF_WIN_LL: usize = 10928;
pub(crate) const OFF_WIN_LL_REF: usize = 10936;
#[inline(always)]
pub(crate) fn actual() -> *mut Stack {
    retired::ql_info_actual_ptr()
}
#[inline(always)]
pub(crate) fn global() -> *mut *mut Stack {
    retired::ql_info_ptr()
}
#[inline(always)]
pub(crate) fn next_list_id() -> u32 {
    retired::last_qf_id
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1)
}
#[inline(always)]
pub(crate) fn busy_count() -> i32 {
    retired::quickfix_busy.load(Ordering::Relaxed)
}
#[inline(always)]
fn increment_busy() {
    retired::quickfix_busy.fetch_add(1, Ordering::Relaxed);
}
#[inline(always)]
fn decrement_busy_count() -> i32 {
    retired::quickfix_busy
        .fetch_sub(1, Ordering::Relaxed)
        .wrapping_sub(1)
}
#[inline(always)]
pub(crate) const fn abort_on_internal() -> bool {
    false
}
#[inline]
fn adjusted_current_after_pop(current: i32, new_count: i32) -> i32 {
    if current == 0 {
        new_count - 1
    } else {
        current - 1
    }
}
pub(super) fn try_shorten_fname(path: *mut u8) -> *mut u8 {
    if path.is_null() {
        return path;
    }
    let mut dir = [0u8; 4096];
    // SAFETY: `path` is a NUL-terminated path pointer and `dir` is a 4096-byte scratch buffer.
    unsafe {
        if let Ok(dir) = crate::runtime_rs::uv::os::current_dir(&mut dir) {
            let suffix = crate::paths::native::shorten(path, dir.as_ptr().cast_mut().cast());
            if !suffix.is_null() && !CStr::from_ptr(suffix.cast()).is_empty() {
                return suffix;
            }
        }
    }
    path
}
/// # Safety
/// `list` is a valid mutable `List` whose owned title, context, callback, and items may be freed.
pub unsafe extern "C" fn reovim_qf_free_list(list: *mut List) {
    // SAFETY: `list` is null or a live `List` whose owned fields follow the quickfix lifetime contract.
    if let Some(list) = unsafe { list.as_mut() } {
        list.clear();
    }
}

/// # Safety
/// `stack` is an initialized `Stack` and `text` is either null or a NUL-terminated title.
pub unsafe extern "C" fn reovim_qf_new_list(stack: *mut Stack, text: *const u8) {
    // SAFETY: `stack` is a live `Stack` with `capacity >= 1` allocated `List` slots,
    // and `text` is null or a NUL-terminated title string.
    unsafe {
        let Some(stack) = stack.as_mut() else {
            return;
        };
        let title = (!text.is_null()).then(|| CStr::from_ptr(text.cast()));
        if let Some(list) = stack.prepare_new_list() {
            list.set_title(title);
        }
    }
}

/// # Safety
/// `n` is a positive `'chistory'` / `'lhistory'` capacity.
pub fn reovim_qf_alloc_stack(kind: i32, n: i32) -> *mut Stack {
    if StackKind::from_raw(kind) == Some(StackKind::Global) {
        // SAFETY: `actual()` is the main-thread global `ql_info_actual` `Stack`.
        unsafe {
            let stack = actual();
            *stack = Stack::with_capacity(0, n);
            stack
        }
    } else {
        Box::into_raw(Box::new(Stack::with_capacity(kind, n)))
    }
}

pub(crate) fn reovim_qf_resize(stack: *mut Stack, n: i32) {
    // SAFETY: `stack` is null or a live `Stack` on the editor main thread.
    let Some(stack_ref) = (unsafe { stack.as_mut() }) else {
        return;
    };
    if stack_ref.resize(n) {
        buffer::reovim_qf_buffer_update_native(stack, None);
    }
}

pub(crate) fn reovim_qf_free_location(slot: *mut *mut Stack) {
    if slot.is_null() {
        return;
    }
    // SAFETY: `slot` is a valid pointer to a nullable `*mut Stack` owned by a window or delete queue.
    unsafe {
        let stack = core::mem::replace(&mut *slot, ptr::null_mut());
        if stack.is_null() {
            return;
        }
        if busy_count() > 0 {
            retired::push_delete_queue(stack);
            return;
        }
        (*stack).refs -= 1;
        if (*stack).refs < 1 {
            dummy::reovim_qf_dummy_wipe_stack_native(stack);
            let mut stack = Box::from_raw(stack);
            stack.clear_lists();
        }
    }
}

/// Decrements the quickfix busy counter and drains any deferred location-list frees.
pub extern "C" fn reovim_qf_decrement_busy() {
    let remaining = decrement_busy_count();
    if remaining == 0 {
        while let Some(mut stack) = retired::pop_delete_queue() {
            reovim_qf_free_location(&mut stack);
        }
    }
    if abort_on_internal() && remaining < 0 {
        crate::message::emsg_cstr(c"quickfix_busy has become negative");
        std::process::abort();
    }
}

/// # Safety
/// `window` is either null (to free the global quickfix stack items) or a valid `win_T` pointer.
pub(crate) fn reovim_qf_free_all(window: *mut c_void) {
    // SAFETY: `window` is null (targeting the live global stack) or a live writable `win_T`.
    let target = unsafe {
        if let Some(win) = LiveWindowMut::from_raw(window) {
            Some(FreeTarget::Window(win))
        } else {
            retired::global_stack_ptr().as_mut().map(FreeTarget::Global)
        }
    };
    match target {
        Some(FreeTarget::Window(win)) => {
            reovim_qf_free_location(win.field_ptr(WIN_LLIST).cast());
            reovim_qf_free_location(win.field_ptr(win::LLIST_REF).cast());
        }
        Some(FreeTarget::Global(stack)) => stack.clear_lists(),
        None => {}
    }
}

/// Increments the quickfix busy counter.
pub extern "C" fn reovim_qf_increment_busy() {
    increment_busy();
}
/// Initializes the global quickfix stack with the validated `'chistory'` capacity.
pub extern "C" fn reovim_qf_init_stack(n: i32) {
    // SAFETY: Called once during startup on the editor main thread.
    unsafe { *global() = reovim_qf_alloc_stack(0, n) }
}
/// Returns the buffer number of the global quickfix stack.
pub extern "C" fn reovim_qf_stack_buffer() -> i32 {
    let stack = retired::stack_ref(retired::global_stack_ptr());
    assert!(stack.is_some());
    stack.map_or(0, |s| s.buffer)
}
/// Resizes the global quickfix stack to `n` entries.
pub extern "C" fn reovim_qf_resize_global(n: i32) {
    let stack = retired::global_stack_ptr();
    assert!(!stack.is_null());
    reovim_qf_resize(stack, n)
}

#[cfg(test)]
mod tests {
    use super::{EntryKey, List, ListContents, ListHandle, Slot, Stack, StackKind};
    use core::ptr;

    fn make_list(id: u32, count: i32, none_valid: bool) -> List {
        List::from(ListContents {
            id,
            count,
            none_valid,
            ..ListContents::default()
        })
    }

    fn slot(list: List) -> Slot {
        Slot(Box::new(list))
    }

    #[test]
    fn list_state_and_changedtick_helpers() {
        let mut empty = make_list(1, 0, false);
        assert!(empty.is_empty());
        assert!(!empty.is_valid());
        assert!(empty.current_directory_ptr().is_null());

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
    fn stack_slice_lookup_and_restore_helpers() {
        let mut empty_stack = Stack::const_empty();
        assert!(empty_stack.is_empty());
        assert!(empty_stack.lists().is_empty());
        assert!(empty_stack.current_list().is_none());
        assert_eq!(empty_stack.id_index(10), None);
        assert!(!empty_stack.restore(10));

        let mut stack = Stack {
            refs: 1,
            count: 3,
            current: 1,
            capacity: 3,
            lists: vec![
                slot(make_list(10, 1, false)),
                slot(make_list(20, 0, true)),
                slot(make_list(30, 5, false)),
            ],
            kind: 0,
            buffer: 0,
        };
        assert!(!stack.is_empty());
        assert_eq!(stack.lists().len(), 3);
        assert_eq!(stack.current_list().map(|l| l.id), Some(20));
        assert_eq!(stack.id_index(10), Some(0));
        assert_eq!(stack.id_index(30), Some(2));
        assert_eq!(stack.id_index(99), None);

        assert!(stack.restore(20));
        assert_eq!(stack.current, 1);
        assert!(stack.restore(30));
        assert_eq!(stack.current, 2);
        assert_eq!(stack.current_list().map(|l| l.id), Some(30));
        assert!(!stack.restore(99));
        assert_eq!(stack.current, 2);

        if let Some(cur) = stack.current_list_mut() {
            cur.bump_changed();
        }
        assert_eq!(stack.get(2).map(|l| l.changed), Some(1));
        assert!(stack.get(3).is_none());

        // Allocated empty stack (count == 0, capacity > 0, current == 0) must still expose
        // default slot 0 for current_slot / current_list_ptr / restore(0) (Bug #47).
        let mut allocated_empty = Stack::with_capacity(0, 2);
        assert!(allocated_empty.is_empty());
        assert!(allocated_empty.lists().is_empty());
        assert_eq!(allocated_empty.slots().len(), 2);
        assert!(allocated_empty.current_list().is_none());
        assert!(allocated_empty.current_slot().is_some());
        assert!(!allocated_empty.current_list_ptr().is_null());
        assert!(!allocated_empty.list_ptr_mut(0).is_null());
        assert!(!allocated_empty.list_ptr_mut(1).is_null());
        assert!(allocated_empty.list_ptr_mut(-1).is_null());
        assert!(allocated_empty.list_ptr_mut(2).is_null());
        assert!(allocated_empty.restore(0));
        assert!(!allocated_empty.restore(42));
    }

    #[test]
    fn adjusted_current_after_pop_clamps_and_wraps() {
        assert_eq!(super::adjusted_current_after_pop(0, 3), 2);
        assert_eq!(super::adjusted_current_after_pop(1, 3), 0);
        assert_eq!(super::adjusted_current_after_pop(2, 3), 1);
    }

    #[test]
    fn stack_kind_list_reset_and_slot_rotation_are_safe() {
        assert_eq!(StackKind::from_raw(0), Some(StackKind::Global));
        assert_eq!(StackKind::from_raw(1), Some(StackKind::Location));
        assert_eq!(StackKind::from_raw(2), Some(StackKind::Scratch));
        assert_eq!(StackKind::from_raw(99), None);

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

        let mut stack = Stack {
            refs: 1,
            count: 3,
            current: 0,
            capacity: 3,
            lists: vec![
                slot(make_list(10, 1, false)),
                slot(make_list(20, 1, false)),
                slot(make_list(30, 1, false)),
            ],
            kind: 0,
            buffer: 0,
        };
        stack.drop_oldest_slot();
        assert_eq!(stack.count, 2);
        assert_eq!(stack.current, 1);
        assert_eq!(
            stack.lists().iter().map(|l| l.id).collect::<Vec<_>>(),
            [20, 30]
        );
        assert_eq!(stack.slots().get(2).map(|l| l.id), Some(0));
    }
    fn stack_of(ids: core::ops::Range<u32>, capacity: i32) -> Stack {
        let mut stack = Stack::with_capacity(0, capacity);
        for id in ids {
            stack.prepare_new_list().expect("a list").id = id;
        }
        stack
    }

    #[test]
    fn a_new_list_on_a_full_stack_takes_the_place_of_the_last_one() {
        let mut stack = stack_of(1..4, 3);
        let place = stack.current_list_ptr();
        let key = EntryKey::new(
            stack.current_slot_mut().expect("a list"),
            ptr::dangling_mut(),
        );
        assert!(!key.get().is_null());
        stack.prepare_new_list().expect("a list").id = 4;
        assert_eq!(
            stack.lists().iter().map(|l| l.id).collect::<Vec<_>>(),
            [2, 3, 4]
        );
        assert_eq!(stack.current_list_ptr(), place);
        assert!(key.get().is_null());
    }

    #[test]
    fn a_smaller_stack_keeps_the_addresses_of_its_lists() {
        let mut stack = stack_of(1..5, 4);
        let mut place = |at| ListHandle::new(stack.slot_mut(at).expect("a place"));
        let (first, last) = (place(0), place(3));
        let key = EntryKey::new(stack.slot_mut(3).expect("a list"), ptr::dangling_mut());
        assert!(stack.resize(2));
        assert_eq!(
            stack.lists().iter().map(|l| l.id).collect::<Vec<_>>(),
            [3, 4]
        );
        assert_eq!(stack.slots().len(), 2);
        assert_eq!(stack.current_list_ptr(), last.as_ptr());
        assert_eq!(stack.index_of(last), Some(1));
        assert!(!key.get().is_null());
        assert!(stack.index_of(first).is_some_and(|at| at >= stack.count));
        stack.slot_mut(1).expect("a list").free_items();
        assert!(key.get().is_null());
        assert!(stack.resize(9));
        assert_eq!(stack.slots().len(), 9);
        assert_eq!(stack.lists().len(), 2);
    }
}
