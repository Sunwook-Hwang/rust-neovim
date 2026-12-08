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
use core::{ffi::c_void, mem::size_of, ptr, sync::atomic::Ordering};
#[repr(C)]
pub struct Directory {
    pub next: *mut Directory,
    pub name: *mut u8,
}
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
#[repr(C)]
pub struct List {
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
    pub directories: *mut Directory,
    pub directory: *mut u8,
    pub files: *mut Directory,
    pub filename: *mut u8,
    pub multiline: bool,
    pub ignore: bool,
    pub scan: bool,
    pub changed: i32,
}
#[repr(C)]
pub struct Stack {
    pub refs: i32,
    pub count: i32,
    pub current: i32,
    pub capacity: i32,
    pub lists: *mut List,
    pub kind: i32,
    pub buffer: i32,
}
impl List {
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
}

impl Stack {
    /// Returns `true` if the quickfix/location stack holds no lists.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count <= 0
    }

    /// Returns a slice of all allocated list slots in the stack (`0..capacity`).
    ///
    /// Neovim allocates `capacity` zero-initialized `List` slots (`xcalloc`), so slot `0`
    /// remains valid storage even when `self.count == 0` (matching C `&qi->qf_lists[i]`).
    #[inline]
    pub fn slots(&self) -> &[List] {
        if self.lists.is_null() || self.capacity <= 0 {
            &[]
        } else {
            // SAFETY: `self.lists` points to `self.capacity` zero-initialized `List` slots.
            unsafe { core::slice::from_raw_parts(self.lists, self.capacity as usize) }
        }
    }

    /// Returns a mutable slice of all allocated list slots in the stack (`0..capacity`).
    #[inline]
    pub fn slots_mut(&mut self) -> &mut [List] {
        if self.lists.is_null() || self.capacity <= 0 {
            &mut []
        } else {
            // SAFETY: `self.lists` points to `self.capacity` zero-initialized `List` slots.
            unsafe { core::slice::from_raw_parts_mut(self.lists, self.capacity as usize) }
        }
    }

    /// Returns a slice of the active lists in the stack (`0..count`).
    #[inline]
    pub fn lists(&self) -> &[List] {
        let slots = self.slots();
        let active = (self.count.max(0) as usize).min(slots.len());
        &slots[..active]
    }

    /// Returns a mutable slice of the active lists in the stack (`0..count`).
    #[inline]
    pub fn lists_mut(&mut self) -> &mut [List] {
        let active = self.count.max(0) as usize;
        let slots = self.slots_mut();
        let len = active.min(slots.len());
        &mut slots[..len]
    }

    /// Returns the allocated list slot at `index` (`0..capacity`), if in bounds.
    #[inline]
    pub fn slot(&self, index: usize) -> Option<&List> {
        self.slots().get(index)
    }

    /// Returns the mutable allocated list slot at `index` (`0..capacity`), if in bounds.
    #[inline]
    pub fn slot_mut(&mut self, index: usize) -> Option<&mut List> {
        self.slots_mut().get_mut(index)
    }

    /// Returns the active list at `index` (`0..count`), if in bounds.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&List> {
        self.lists().get(index)
    }

    /// Returns the mutable active list at `index` (`0..count`), if in bounds.
    #[inline]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut List> {
        self.lists_mut().get_mut(index)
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
}

pub(crate) const OFF_WIN_LL: usize = 10928;
pub(crate) const OFF_WIN_LL_REF: usize = 10936;
#[inline(always)]
pub(crate) fn actual() -> *mut Stack {
    retired::ql_info_actual.get().cast()
}
#[inline(always)]
pub(crate) fn global() -> *mut *mut Stack {
    retired::ql_info.get()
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
fn delete_queue() -> *mut Vec<*mut Stack> {
    retired::qf_delq.get()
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
pub(super) unsafe fn try_shorten_fname(path: *mut u8) -> *mut u8 {
    // SAFETY: `path` is a NUL-terminated path pointer and `dir` is a 4096-byte scratch buffer.
    unsafe {
        let mut dir = [0u8; 4096];
        let mut result = path;
        if crate::paths::native::cwd(dir.as_mut_ptr(), dir.len()) != 0 {
            let suffix = crate::paths::native::shorten(path, dir.as_mut_ptr());
            if !suffix.is_null() && *suffix != 0 {
                result = suffix;
            }
        }
        result
    }
}
unsafe fn clear_directory(slot: *mut *mut Directory) {
    // SAFETY: `*slot` is a singly-linked list of `xmalloc`-allocated `Directory` nodes.
    unsafe {
        while !(*slot).is_null() {
            let d = *slot;
            *slot = (*d).next;
            crate::allocation::xfree((*d).name.cast());
            crate::allocation::xfree(d.cast());
        }
    }
}

/// # Safety
/// `list` is a valid mutable `List` whose entry and directory pointers follow the quickfix contract.
pub unsafe extern "C" fn reovim_qf_free_items(list: *mut List) {
    // SAFETY: `list` is a live `List` whose linked entries and directory stacks are owned by quickfix.
    unsafe {
        let mut stop = false;
        while (*list).count != 0 && !(*list).first.is_null() {
            let e = (*list).first;
            let next = (*e).next;
            if !stop {
                crate::allocation::xfree((*e).filename.cast());
                crate::allocation::xfree((*e).module.cast());
                crate::allocation::xfree((*e).text.cast());
                crate::allocation::xfree((*e).pattern.cast());
                value::clear_value(&raw mut (*e).user);
                stop = e == next;
                crate::allocation::xfree(e.cast());
                if stop {
                    (*list).count = 1;
                } else {
                    (*list).first = next;
                }
            }
            (*list).count -= 1;
        }
        (*list).first = ptr::null_mut();
        (*list).current = ptr::null_mut();
        (*list).index = 0;
        (*list).last = ptr::null_mut();
        (*list).none_valid = true;
        clear_directory(&raw mut (*list).directories);
        (*list).directory = ptr::null_mut();
        clear_directory(&raw mut (*list).files);
        (*list).filename = ptr::null_mut();
        (*list).multiline = false;
        (*list).ignore = false;
        (*list).scan = false;
    }
}

/// # Safety
/// `list` is a valid mutable `List` whose owned title, context, callback, and items may be freed.
pub unsafe extern "C" fn reovim_qf_free_list(list: *mut List) {
    // SAFETY: `list` is a live `List` whose owned fields follow the quickfix lifetime contract.
    unsafe {
        reovim_qf_free_items(list);
        crate::allocation::xfree((*list).title.cast());
        (*list).title = ptr::null_mut();
        value::reovim_tv_free((*list).context);
        (*list).context = ptr::null_mut();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&raw mut (*list).callback);
        (*list).id = 0;
        (*list).changed = 0;
    }
}
unsafe fn free_stack_items(stack: *mut Stack) {
    // SAFETY: `stack` is a valid mutable `Stack` whose active lists are initialized.
    unsafe {
        for list in (*stack).lists_mut() {
            reovim_qf_free_list(list);
        }
    }
}

/// # Safety
/// `stack` is a heap-allocated `Stack` whose `lists` array and items may be freed.
pub unsafe extern "C" fn reovim_qf_free_stack(stack: *mut Stack) {
    // SAFETY: `stack` and `(*stack).lists` were allocated via `reovim_qf_alloc_stack`.
    unsafe {
        free_stack_items(stack);
        crate::allocation::xfree((*stack).lists.cast());
        crate::allocation::xfree(stack.cast());
    }
}

/// # Safety
/// `list` is a valid `List` and `text` is either null or a NUL-terminated string.
pub unsafe extern "C" fn reovim_qf_title(list: *mut List, text: *const u8) {
    // SAFETY: `list` is a valid `List`; when `text` is non-null it is NUL-terminated.
    unsafe {
        crate::allocation::xfree((*list).title.cast());
        (*list).title = ptr::null_mut();
        if text.is_null() {
            return;
        }
        let len = crate::text::length(text) + 1;
        let p = crate::allocation::xmalloc(len + 1).cast::<u8>();
        *p.add(len) = 0;
        (*list).title = p;
        // The length includes the source terminator; keep the extra allocated NUL.
        ptr::copy_nonoverlapping(text, p, len);
    }
}
unsafe fn pop(stack: *mut Stack, adjust: bool) {
    // SAFETY: `stack` has `count >= 1` valid `List` slots in `(*stack).lists`.
    unsafe {
        reovim_qf_free_list((*stack).lists);
        ptr::copy(
            (*stack).lists.add(1),
            (*stack).lists,
            ((*stack).count - 1) as usize,
        );
        ptr::write_bytes((*stack).list_ptr_mut((*stack).count - 1), 0, 1);
        if adjust {
            (*stack).count -= 1;
            (*stack).current = adjusted_current_after_pop((*stack).current, (*stack).count);
        }
    }
}

/// # Safety
/// `stack` is an initialized `Stack` and `text` is either null or a NUL-terminated title.
pub unsafe extern "C" fn reovim_qf_new_list(stack: *mut Stack, text: *const u8) {
    // SAFETY: `stack` is a live `Stack` with `capacity >= 1` allocated `List` slots.
    unsafe {
        while (*stack).count > (*stack).current + 1 {
            let last_idx = (*stack).count - 1;
            let list_ptr = (*stack).list_ptr_mut(last_idx);
            (*stack).count = last_idx;
            reovim_qf_free_list(list_ptr);
        }
        if (*stack).count == (*stack).capacity {
            pop(stack, false);
            (*stack).current = (*stack).count - 1;
        } else {
            (*stack).current = (*stack).count;
            (*stack).count += 1;
        }
        let list = (*stack).current_list_ptr();
        ptr::write_bytes(list, 0, 1);
        reovim_qf_title(list, text);
        (*list).kind = (*stack).kind;
        (*list).id = next_list_id();
        (*list).has_user = false;
    }
}

/// # Safety
/// `n` is a positive `'chistory'` / `'lhistory'` capacity.
pub unsafe extern "C" fn reovim_qf_alloc_stack(kind: i32, n: i32) -> *mut Stack {
    // SAFETY: Allocates zero-initialized `Stack` (when `kind != 0`) and `n` `List` slots via `xcalloc`.
    unsafe {
        let stack = if kind == 0 {
            actual()
        } else {
            let p = crate::allocation::xcalloc(1, size_of::<Stack>()).cast::<Stack>();
            (*p).refs += 1;
            p
        };
        (*stack).kind = kind;
        (*stack).buffer = 0;
        (*stack).lists = crate::allocation::xcalloc(n as usize, size_of::<List>()).cast();
        (*stack).capacity = n;
        stack
    }
}

/// # Safety
/// `stack` is an initialized `Stack` and `n` is a validated positive capacity.
pub unsafe extern "C" fn reovim_qf_resize(stack: *mut Stack, n: i32) {
    // SAFETY: `stack` is a valid `Stack` whose `lists` array is `xcalloc`/`xrealloc` owned.
    unsafe {
        if n == (*stack).capacity {
            return;
        }
        if n < (*stack).capacity && n < (*stack).count {
            let remove = (*stack).count - n;
            for _ in 0..remove {
                pop(stack, true);
            }
        }
        let p = crate::allocation::xrealloc((*stack).lists.cast(), size_of::<List>() * n as usize)
            .cast::<List>();
        if n > (*stack).capacity {
            ptr::write_bytes(
                p.add((*stack).capacity as usize),
                0,
                (n - (*stack).capacity) as usize,
            );
        }
        (*stack).lists = p;
        (*stack).capacity = n;
        buffer::reovim_qf_buffer_update_native(stack, ptr::null_mut());
    }
}

/// # Safety
/// `slot` points to a window's location-list `Stack` pointer slot.
pub unsafe extern "C" fn reovim_qf_free_location(slot: *mut *mut Stack) {
    // SAFETY: `slot` is a valid pointer to a nullable `*mut Stack` owned by a window or delete queue.
    unsafe {
        let stack = *slot;
        if stack.is_null() {
            return;
        }
        *slot = ptr::null_mut();
        if busy_count() > 0 {
            (*delete_queue()).push(stack);
            return;
        }
        (*stack).refs -= 1;
        if (*stack).refs < 1 {
            dummy::reovim_qf_dummy_wipe_stack_native(stack);
            reovim_qf_free_stack(stack);
        }
    }
}

/// # Safety
/// Called paired with `reovim_qf_increment_busy` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_decrement_busy() {
    let remaining = decrement_busy_count();
    if remaining == 0 {
        loop {
            // SAFETY: `delete_queue()` is a main-thread `SyncCell<Vec<*mut Stack>>`; popping
            // one pointer per iteration avoids holding a `&mut Vec` across `reovim_qf_free_location`.
            let next = unsafe { (*delete_queue()).pop() };
            let Some(mut stack) = next else {
                break;
            };
            // SAFETY: `stack` was queued by `reovim_qf_free_location` while `quickfix_busy > 0`.
            unsafe { reovim_qf_free_location(&mut stack) };
        }
    }
    if abort_on_internal() && remaining < 0 {
        // SAFETY: Static NUL-terminated error message on the editor main thread.
        unsafe {
            crate::message::emsg(c"quickfix_busy has become negative".as_ptr().cast());
        }
        std::process::abort();
    }
}

/// # Safety
/// `window` is either null (to free the global quickfix stack items) or a valid `win_T` pointer.
pub unsafe extern "C" fn reovim_qf_free_all(window: *mut c_void) {
    // SAFETY: `window` is null or a live `win_T` with `w_llist`/`w_llist_ref` at known offsets.
    unsafe {
        let stack = *global();
        if window.is_null() {
            if !stack.is_null() {
                free_stack_items(stack);
            }
        } else {
            reovim_qf_free_location(window.cast::<u8>().add(OFF_WIN_LL).cast());
            reovim_qf_free_location(window.cast::<u8>().add(OFF_WIN_LL_REF).cast());
        }
    }
}

/// # Safety
/// The editor owns the busy counter on its single thread.
pub unsafe extern "C" fn reovim_qf_increment_busy() {
    increment_busy();
}
/// # Safety
/// Initialization is called once using the validated 'chistory' capacity.
pub unsafe extern "C" fn reovim_qf_init_stack(n: i32) {
    // SAFETY: Called once during startup on the editor main thread.
    unsafe { *global() = reovim_qf_alloc_stack(0, n) }
}
/// # Safety
/// The global quickfix stack has already been initialized.
pub unsafe extern "C" fn reovim_qf_stack_buffer() -> i32 {
    // SAFETY: The global quickfix stack is initialized before buffer queries.
    unsafe {
        let stack = *global();
        assert!(!stack.is_null());
        (*stack).buffer
    }
}
/// # Safety
/// The initialized stack and validated capacity follow the Native resize contract.
pub unsafe extern "C" fn reovim_qf_resize_global(n: i32) {
    // SAFETY: The global quickfix stack is initialized and `n` is a validated capacity.
    unsafe {
        let stack = *global();
        assert!(!stack.is_null());
        reovim_qf_resize(stack, n)
    }
}

#[cfg(test)]
mod tests {
    use super::{List, Stack};
    use crate::value::{Callback, CallbackPayload};
    use core::ptr;

    fn make_list(id: u32, count: i32, none_valid: bool) -> List {
        List {
            id,
            kind: 0,
            first: ptr::null_mut(),
            last: ptr::null_mut(),
            current: ptr::null_mut(),
            count,
            index: 0,
            none_valid,
            has_user: false,
            title: ptr::null_mut(),
            context: ptr::null_mut(),
            callback: Callback {
                data: CallbackPayload {
                    pointer: ptr::null_mut(),
                },
                kind: 0,
            },
            directories: ptr::null_mut(),
            directory: ptr::null_mut(),
            files: ptr::null_mut(),
            filename: ptr::null_mut(),
            multiline: false,
            ignore: false,
            scan: false,
            changed: 0,
        }
    }

    #[test]
    fn list_state_and_changedtick_helpers() {
        let mut empty = make_list(1, 0, false);
        assert!(empty.is_empty());
        assert!(!empty.is_valid());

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
        let mut empty_stack = Stack {
            refs: 1,
            count: 0,
            current: 0,
            capacity: 0,
            lists: ptr::null_mut(),
            kind: 0,
            buffer: 0,
        };
        assert!(empty_stack.is_empty());
        assert!(empty_stack.lists().is_empty());
        assert!(empty_stack.current_list().is_none());
        assert_eq!(empty_stack.id_index(10), None);
        assert!(!empty_stack.restore(10));

        let mut storage = [
            make_list(10, 1, false),
            make_list(20, 0, true),
            make_list(30, 5, false),
        ];
        let mut stack = Stack {
            refs: 1,
            count: 3,
            current: 1,
            capacity: 3,
            lists: storage.as_mut_ptr(),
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
        // zeroed slot 0 for current_slot / current_list_ptr / restore(0) (Bug #47).
        let mut zeroed_slots = [make_list(0, 0, false), make_list(0, 0, false)];
        let mut allocated_empty = Stack {
            refs: 1,
            count: 0,
            current: 0,
            capacity: 2,
            lists: zeroed_slots.as_mut_ptr(),
            kind: 0,
            buffer: 0,
        };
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
}
