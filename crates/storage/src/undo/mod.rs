//! Undo entries and alternate branches retain Native buffer ownership.
use crate::memline::{self, Lines};
use reovim_base::{
    Mark, Position, Vector,
    allocation::{self},
    garray::string_len,
    typed_refs::{BufferRef, WindowIter, WindowRef, buf, win},
};

mod buffer {
    use core::ffi::c_void;
    pub unsafe fn reovim_buffer_empty(buf: *mut c_void) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_buffer_empty(buf) }
    }
    pub unsafe fn reovim_buffer_type(buf: *mut c_void, kind: i32) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_buffer_type(buf, kind) }
    }
}

mod change {
    use core::ffi::c_void;
    pub unsafe fn reovim_change_format_differs(buf: *mut c_void, check_empty: bool) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_change_format_differs(buf, check_empty) }
    }
    pub unsafe fn reovim_change_unchanged(buf: *mut c_void, ff: bool, empty: bool) {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_change_unchanged(buf, ff, empty) }
    }
    pub mod views {
        use core::ffi::c_void;
        pub unsafe fn reovim_change_bytes(lnum: i32, col: i32) {
            unsafe { crate::upcalls::reovim_upcall_l2_undo_change_bytes(lnum, col) }
        }
        pub unsafe fn reovim_change_lines(
            buf: *mut c_void,
            l1: i32,
            col: i32,
            l2: i32,
            xtra: i32,
            ext: bool,
        ) {
            // SAFETY: the undo engine passes a live buffer and line range; the upcall applies the host change-lines contract to them unchanged.
            unsafe {
                crate::upcalls::reovim_upcall_l2_undo_change_lines(buf, l1, col, l2, xtra, ext)
            }
        }
    }
}

mod window {
    use core::ffi::c_void;
    use reovim_base::Position;
    pub const UPDATE_INVALID: i32 = 40;
    #[inline(always)]
    pub fn current_win() -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_curwin_ptr`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_curwin_ptr() }
    }
    #[inline(always)]
    pub fn first_win() -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_firstwin_ptr`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_firstwin_ptr() }
    }
    #[inline(always)]
    pub fn first_buffer() -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_firstbuf_ptr`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_firstbuf_ptr() }
    }
    #[inline(always)]
    pub unsafe fn check_cursor_col(wp: *mut c_void) {
        unsafe { crate::upcalls::reovim_upcall_l5c_check_cursor_col(wp) }
    }
    #[inline(always)]
    pub fn visual_active() -> *mut bool {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_global_ptr(12)`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_global_ptr(12).cast() }
    }
    #[inline(always)]
    pub fn visual() -> *mut Position {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_global_ptr(13)`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_global_ptr(13).cast() }
    }
    pub unsafe fn reovim_bt_dontwrite(buf: *mut c_void) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_bt_dontwrite(buf) }
    }
}

mod updates {
    use core::ffi::c_void;
    pub unsafe fn reovim_update_tick(buf: *mut c_void) {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_update_tick(buf) }
    }
    pub unsafe fn reovim_update_unload(buf: *mut c_void, reload: bool) {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_update_unload(buf, reload) }
    }
}
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Visual {
    pub start: Position,
    pub end: Position,
    pub mode: i32,
    pub column: i32,
}
#[repr(C)]
pub struct Entry {
    pub next: *mut Entry,
    pub top: i32,
    pub bottom: i32,
    pub line_count: i32,
    pub lines: *mut *mut u8,
    pub size: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union Link {
    pub pointer: *mut Header,
    pub sequence: i32,
}
#[repr(C)]
pub struct Header {
    pub next: Link,
    pub previous: Link,
    pub alternate: Link,
    pub alternate_previous: Link,
    pub sequence: i32,
    pub walk: i32,
    pub entry: *mut Entry,
    pub bottom_entry: *mut Entry,
    pub cursor: Position,
    pub cursor_column: i32,
    pub flags: i32,
    pub marks: [Mark; 26],
    pub extmarks: Vector<c_void>,
    pub visual: Visual,
    pub time: i64,
    pub save_number: i32,
}
// `buf_T` field offsets (buffer_defs.h) retained for external crate callers.
pub const B_U_OLDHEAD: usize = 7752;
pub const B_U_NEWHEAD: usize = 7760;
pub const B_U_CURHEAD: usize = 7768;
pub const B_U_SYNCED: usize = 7780;
pub const B_U_SAVE_NR_LAST: usize = 7788;
pub const B_U_SAVE_NR_CUR: usize = 7808;
pub const B_DID_WARN: usize = 11169;
#[inline(always)]
pub fn global_level() -> *const i64 {
    (&raw const crate::startup::globals_retired::p_ul).cast()
}
#[inline(always)]
pub const fn no_local() -> i64 {
    -123456
}
#[inline(always)]
pub fn no_sync() -> *const i32 {
    (&raw const crate::startup::globals_retired::no_u_sync).cast()
}
#[inline(always)]
pub fn sandbox() -> *const i32 {
    (&raw const crate::startup::globals_retired::sandbox).cast()
}
#[inline(always)]
pub fn textlock() -> *const i32 {
    (&raw const crate::startup::globals_retired::textlock).cast()
}
unsafe fn current() -> *mut c_void {
    unsafe { *memline::current() }
}
unsafe fn current_buf() -> BufferRef {
    unsafe { BufferRef::from_raw_unchecked(current()) }
}
unsafe fn state(b: *mut c_void) -> *mut Lines {
    unsafe { BufferRef::from_raw_unchecked(b).field(buf::LINES).cast() }
}
unsafe fn cursor() -> *mut Position {
    unsafe { WindowRef::from_raw_unchecked(*window::current_win()).field(win::CURSOR) }
}
/// # Safety
/// Buffer option fields and the Native global undolevel are initialized.
pub unsafe extern "C" fn reovim_undo_level(b: *mut c_void) -> i64 {
    unsafe {
        let level = BufferRef::from_raw_unchecked(b).read(buf::UNDOLEVELS);
        if level == no_local() {
            *global_level()
        } else {
            level
        }
    }
}
/// # Safety
/// Native permission globals and buffer options are live; errors retain original precedence.
pub unsafe extern "C-unwind" fn reovim_undo_allowed(b: *mut c_void) -> bool {
    unsafe {
        let failure = if BufferRef::from_raw_unchecked(b).read(buf::MODIFIABLE) == 0 {
            Some(0)
        } else if *sandbox() != 0 {
            Some(1)
        } else if *textlock() != 0 || crate::upcalls::reovim_upcall_l4e_expr_map_locked() {
            Some(2)
        } else {
            None
        };
        if let Some(id) = failure {
            retired::reovim_undo_native_error(id);
            false
        } else {
            true
        }
    }
}
/// # Safety
/// Entry owns n initialized line pointers and the array; freeing follows Native reverse order.
pub unsafe extern "C" fn reovim_undo_free_entry(entry: *mut Entry, mut n: i32) {
    unsafe {
        while n > 0 {
            n -= 1;
            allocation::reovim_xfree((*(*entry).lines.add(n as usize)).cast());
        }
        allocation::reovim_xfree((*entry).lines.cast());
        allocation::reovim_xfree(entry.cast());
    }
}
/// # Safety
/// Header owns its serialized entry chain; this deserialization cleanup deliberately does not free its extmark vector.
pub unsafe extern "C" fn reovim_undo_free_header_data(header: *mut Header) {
    unsafe {
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_undo_free_entry(entry, (*entry).size);
            entry = next;
        }
        allocation::reovim_xfree(header.cast());
    }
}
/// # Safety
/// Header and optional reference belong to buffer's undo tree; entries/extmarks are exclusively owned.
pub unsafe extern "C" fn reovim_undo_free_entries(
    b: *mut c_void,
    header: *mut Header,
    reference: *mut *mut Header,
) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if buf.read(buf::U_CURHEAD).cast::<Header>() == header {
            buf.write(buf::U_CURHEAD, ptr::null_mut());
        }
        if buf.read(buf::U_NEWHEAD).cast::<Header>() == header {
            buf.write(buf::U_NEWHEAD, ptr::null_mut());
        }
        if !reference.is_null() && *reference == header {
            *reference = ptr::null_mut();
        }
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_undo_free_entry(entry, (*entry).size);
            entry = next;
        }
        allocation::reovim_xfree((*header).extmarks.items.cast());
        (*header).extmarks = Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        allocation::reovim_xfree(header.cast());
        *buf.field(buf::U_NUMHEAD) -= 1;
    }
}
/// # Safety
/// Header links form a valid Native undo branch; recursive alternate branches are disjoint owned chains.
pub unsafe extern "C" fn reovim_undo_free_header(
    b: *mut c_void,
    header: *mut Header,
    reference: *mut *mut Header,
) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if !(*header).alternate.pointer.is_null() {
            reovim_undo_free_branch(b, (*header).alternate.pointer, reference);
        }
        if !(*header).alternate_previous.pointer.is_null() {
            (*(*header).alternate_previous.pointer).alternate.pointer = ptr::null_mut();
        }
        if (*header).next.pointer.is_null() {
            buf.write(buf::U_OLDHEAD, (*header).previous.pointer.cast());
        } else {
            (*(*header).next.pointer).previous.pointer = (*header).previous.pointer;
        }
        if (*header).previous.pointer.is_null() {
            buf.write(buf::U_NEWHEAD, (*header).next.pointer.cast());
        } else {
            let mut alternate = (*header).previous.pointer;
            while !alternate.is_null() {
                (*alternate).next.pointer = (*header).next.pointer;
                alternate = (*alternate).alternate.pointer;
            }
        }
        reovim_undo_free_entries(b, header, reference);
    }
}
/// # Safety
/// Alternate branch and buffer's main branch satisfy Native link/ownership invariants.
pub unsafe extern "C" fn reovim_undo_free_branch(
    b: *mut c_void,
    header: *mut Header,
    reference: *mut *mut Header,
) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if header == buf.read(buf::U_OLDHEAD).cast::<Header>() {
            while !buf.read(buf::U_OLDHEAD).is_null() {
                reovim_undo_free_header(b, buf.read(buf::U_OLDHEAD).cast(), reference);
            }
            return;
        }
        if !(*header).alternate_previous.pointer.is_null() {
            (*(*header).alternate_previous.pointer).alternate.pointer = ptr::null_mut();
        }
        let mut next = header;
        while !next.is_null() {
            let old = next;
            if !(*old).alternate.pointer.is_null() {
                reovim_undo_free_branch(b, (*old).alternate.pointer, reference);
            }
            next = (*old).previous.pointer;
            reovim_undo_free_entries(b, old, reference);
        }
    }
}
/// # Safety
/// Buffer fields are writable; owned blocks have already been freed if the tree was populated.
pub unsafe extern "C" fn reovim_undo_clear(b: *mut c_void) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        buf.write(buf::U_NEWHEAD, ptr::null_mut());
        buf.write(buf::U_OLDHEAD, ptr::null_mut());
        buf.write(buf::U_CURHEAD, ptr::null_mut());
        buf.write(buf::UNDO_SYNCED, true);
        buf.write(buf::U_NUMHEAD, 0);
        buf.write(buf::U_LINE_PTR, ptr::null_mut());
        buf.write(buf::U_LINE_LNUM, 0);
    }
}
/// # Safety
/// Buffer exclusively owns its tree and saved U-command line; main oldest link advances after each free.
pub unsafe extern "C" fn reovim_undo_block_free(b: *mut c_void) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        while !buf.read(buf::U_OLDHEAD).is_null() {
            let previous = buf.read(buf::U_OLDHEAD).cast::<Header>();
            reovim_undo_free_header(b, previous, ptr::null_mut());
            debug_assert!(buf.read(buf::U_OLDHEAD).cast::<Header>() != previous);
        }
        allocation::reovim_xfree(buf.read(buf::U_LINE_PTR).cast());
    }
}
/// # Safety
/// Buffer exclusively owns all undo allocations; block freeing precedes field reset.
pub unsafe extern "C" fn reovim_undo_clear_and_free(b: *mut c_void) {
    unsafe {
        reovim_undo_block_free(b);
        reovim_undo_clear(b);
    }
}
/// # Safety
/// Saved line pointer is NULL or an owned allocation; no live borrow survives freeing.
pub unsafe extern "C" fn reovim_undo_clear_line(b: *mut c_void) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        let p = buf.field(buf::U_LINE_PTR);
        if (*p).is_null() {
            return;
        }
        allocation::reovim_xfree((*p).cast());
        *p = ptr::null_mut();
        buf.write(buf::U_LINE_LNUM, 0);
    }
}
/// # Safety
/// Buffer has a live cached line controller; returned text is newly allocated Native-owned storage.
pub unsafe extern "C-unwind" fn reovim_undo_copy_line(b: *mut c_void, line: i32) -> *mut u8 {
    unsafe { allocation::reovim_xstrdup(memline::reovim_ml_get_impl(b, line, false)) }
}
/// # Safety
/// Buffer owns its saved U line and current window's cursor is readable.
pub unsafe extern "C-unwind" fn reovim_undo_save_line(b: *mut c_void, line: i32) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if line == buf.read(buf::U_LINE_LNUM) || line < 1 || line > (*state(b)).count {
            return;
        }
        reovim_undo_clear_line(b);
        buf.write(buf::U_LINE_LNUM, line);
        let curwin = WindowRef::from_raw_unchecked(*window::current_win());
        buf.write(
            buf::U_LINE_COLNR,
            if curwin.read(win::BUFFER) == b && (*cursor()).line == line {
                (*cursor()).col
            } else {
                0
            },
        );
        buf.write(buf::U_LINE_PTR, reovim_undo_copy_line(b, line));
    }
}
/// # Safety
/// Buffer ranges obey Native save bounds; common save may trigger autocommands.
pub unsafe extern "C-unwind" fn reovim_undo_save(b: *mut c_void, top: i32, bottom: i32) -> i32 {
    unsafe {
        if top >= bottom || bottom > (*state(b)).count + 1 {
            return 0;
        }
        if top + 2 == bottom {
            reovim_undo_save_line(b, top + 1);
        }
        save::reovim_undo_save_common(b, top, bottom, 0, false)
    }
}
/// # Safety
/// Current buffer is live for the requested line range and save callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_save_current(top: i32, bottom: i32) -> i32 {
    unsafe { reovim_undo_save(current(), top, bottom) }
}
/// # Safety
/// Current cursor is readable and ranges obey the current buffer's save contract.
pub unsafe extern "C-unwind" fn reovim_undo_save_cursor() -> i32 {
    unsafe {
        let line = (*cursor()).line;
        reovim_undo_save_current(if line > 0 { line - 1 } else { 0 }, line + 1)
    }
}
/// # Safety
/// Current buffer and kind-specific insertion/deletion save ranges follow Native semantics.
pub unsafe extern "C-unwind" fn reovim_undo_save_range(line: i32, count: i32, kind: i32) -> i32 {
    unsafe {
        let b = current();
        match kind {
            0 => save::reovim_undo_save_common(b, line - 1, line + 1, line + 1, false),
            1 => save::reovim_undo_save_common(b, line - 1, line, line + 1, false),
            _ => save::reovim_undo_save_common(
                b,
                line - 1,
                line + count,
                if count == (*state(b)).count { 2 } else { line },
                false,
            ),
        }
    }
}
/// Saves `count` lines starting at `line` for an in-place substitution that preserves line count
/// (`new_bottom = line + count`).
///
/// # Safety
/// Current buffer and range obey the Native undo save contract.
pub unsafe fn reovim_undo_save_sub_range(line: i32, count: i32) -> i32 {
    // SAFETY: Caller guarantees `host` and current buffer are live and range is valid.
    unsafe {
        let b = current();
        save::reovim_undo_save_common(b, line - 1, line + count, line + count, false)
    }
}
/// Trims unused trailing lines from the newest in-place substitution undo entry when `:s`
/// aborts early (e.g. `<C-c>` or timeout) after pre-saving a chunk via `reovim_undo_save_sub_range`.
///
/// # Safety
/// Current buffer and undo host must be live on the main editor thread.
pub unsafe fn reovim_undo_trim_sub_tail(last_modified_line: i32) {
    // SAFETY: Caller guarantees `host` and current buffer are live on the main editor thread.
    unsafe {
        let newest = current_buf().read(buf::U_NEWHEAD).cast::<Header>();
        if newest.is_null() {
            return;
        }
        let e = (*newest).entry;
        if e.is_null() || (*e).size <= 0 {
            return;
        }
        let saved_end = (*e).top + (*e).size;
        if (*e).bottom == saved_end + 1
            && last_modified_line >= (*e).top
            && last_modified_line < saved_end
        {
            let new_size = last_modified_line - (*e).top;
            if !(*e).lines.is_null() {
                for i in new_size..(*e).size {
                    allocation::reovim_xfree((*(*e).lines.add(i as usize)).cast());
                }
                if new_size == 0 {
                    allocation::reovim_xfree((*e).lines.cast());
                    (*e).lines = ptr::null_mut();
                }
            }
            (*e).size = new_size;
            (*e).bottom = (*e).top + new_size + 1;
        }
    }
}
/// # Safety
/// Buffer tree points to a live newest header, or Native corruption reporting is allowed.
pub unsafe extern "C-unwind" fn reovim_undo_head_entry(b: *mut c_void) -> *mut Entry {
    unsafe {
        let newest = BufferRef::from_raw_unchecked(b)
            .read(buf::U_NEWHEAD)
            .cast::<Header>();
        if newest.is_null() || (*newest).entry.is_null() {
            retired::reovim_undo_native_error(3);
            ptr::null_mut()
        } else {
            (*newest).entry
        }
    }
}
/// # Safety
/// Newest header's pending bottom entry and buffer line count obey save/sync ownership.
pub unsafe extern "C-unwind" fn reovim_undo_bottom(b: *mut c_void) {
    unsafe {
        if reovim_undo_head_entry(b).is_null() {
            return;
        }
        let buf = BufferRef::from_raw_unchecked(b);
        let newest = buf.read(buf::U_NEWHEAD).cast::<Header>();
        let e = (*newest).bottom_entry;
        if !e.is_null() {
            let extra = (*state(b)).count - (*e).line_count;
            (*e).bottom = (*e).top + (*e).size + 1 + extra;
            if (*e).bottom < 1 || (*e).bottom > (*state(b)).count {
                retired::reovim_undo_native_error(4);
                (*e).bottom = (*e).top + 1;
            }
            (*buf.read(buf::U_NEWHEAD).cast::<Header>()).bottom_entry = ptr::null_mut();
        }
        buf.write(buf::UNDO_SYNCED, true);
    }
}
/// # Safety
/// Current buffer and undo sync globals are live; pending entry is finalized before curhead reset.
pub unsafe extern "C-unwind" fn reovim_undo_sync(force: bool) {
    unsafe {
        if current_buf().read(buf::UNDO_SYNCED) || (!force && *no_sync() > 0) {
            return;
        }
        if reovim_undo_level(current()) < 0 {
            current_buf().write(buf::UNDO_SYNCED, true);
        } else {
            reovim_undo_bottom(current());
            current_buf().write(buf::U_CURHEAD, ptr::null_mut());
        }
    }
}
/// # Safety
/// Buffer/header save-number counters are initialized Native ints.
pub unsafe extern "C" fn reovim_undo_save_number(b: *mut c_void) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        let last = buf.read(buf::U_SAVE_NR_LAST) + 1;
        buf.write(buf::U_SAVE_NR_LAST, last);
        buf.write(buf::U_SAVE_NR_CUR, last);
        let mut header = buf.read(buf::U_CURHEAD).cast::<Header>();
        header = if !header.is_null() {
            (*header).next.pointer
        } else {
            buf.read(buf::U_NEWHEAD).cast()
        };
        if !header.is_null() {
            (*header).save_number = buf.read(buf::U_SAVE_NR_LAST);
        }
    }
}
/// # Safety
/// Alternate links form a valid acyclic Native undo tree.
pub unsafe extern "C" fn reovim_undo_unchanged_branch(mut header: *mut Header) {
    unsafe {
        while !header.is_null() {
            (*header).flags |= 1;
            if !(*header).alternate.pointer.is_null() {
                reovim_undo_unchanged_branch((*header).alternate.pointer);
            }
            header = (*header).previous.pointer;
        }
    }
}
/// # Safety
/// Buffer undo tree and warning flag are initialized.
pub unsafe extern "C" fn reovim_undo_unchanged(b: *mut c_void) {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        reovim_undo_unchanged_branch(buf.read(buf::U_OLDHEAD).cast());
        buf.write(buf::WARNED, false);
    }
}
/// # Safety
/// Fmarks own their optional additional-data allocations and remain writable through clearing.
pub unsafe extern "C" fn reovim_undo_clear_mark_data(marks: *mut Mark) {
    unsafe {
        for i in 0..26 {
            let p = &raw mut (*marks.add(i)).additional;
            allocation::reovim_xfree((*p).cast());
            *p = ptr::null_mut();
        }
    }
}
/// # Safety
/// Buffer is loaded and its options/explicit prompt modification state are valid.
pub unsafe extern "C-unwind" fn reovim_undo_buffer_changed(b: *mut c_void) -> bool {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if buffer::reovim_buffer_type(b, 4) {
            buf.read(buf::MODIFIED_WAS_SET)
        } else {
            !window::reovim_bt_dontwrite(b)
                && (buf.read(buf::CHANGED) != 0 || change::reovim_change_format_differs(b, true))
        }
    }
}
/// # Safety
/// Buffer chain is live through option/line-state checks; links are reread after callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_any_changed() -> bool {
    unsafe {
        let mut b = BufferRef::from_raw(*window::first_buffer());
        while let Some(buf) = b {
            if reovim_undo_buffer_changed(buf.as_ptr()) {
                return true;
            }
            b = buf.next();
        }
        false
    }
}
/// # Safety
/// Current buffer obeys the buffer-changed contract.
pub unsafe extern "C-unwind" fn reovim_undo_current_changed() -> bool {
    unsafe { reovim_undo_buffer_changed(current()) }
}
/// # Safety
/// Newest whole-buffer undo entry owns initialized line strings; cursor reset preserves first-difference semantics.
pub unsafe extern "C-unwind" fn reovim_undo_first_changed() {
    unsafe {
        let buf = current_buf();
        let header = buf.read(buf::U_NEWHEAD).cast::<Header>();
        if !buf.read(buf::U_CURHEAD).is_null() || header.is_null() {
            return;
        }
        let e = (*header).entry;
        if (*e).top != 0 || (*e).bottom != 0 {
            return;
        }
        let mut line = 1;
        while line < (*state(current())).count && line <= (*e).size {
            let text = memline::reovim_ml_get_impl(current(), line, false);
            if CStr::from_ptr(text.cast())
                != CStr::from_ptr((*(*e).lines.add((line - 1) as usize)).cast())
            {
                (*header).cursor = Position {
                    line,
                    col: 0,
                    extra: 0,
                };
                return;
            }
            line += 1;
        }
        if (*state(current())).count != (*e).size {
            (*header).cursor = Position {
                line,
                col: 0,
                extra: 0,
            };
        }
    }
}
/// # Safety
/// Current saved U line is owned; Native callbacks retain the current-buffer reentry contract.
pub unsafe extern "C-unwind" fn reovim_undo_line() {
    unsafe {
        if current_buf().read(buf::U_LINE_PTR).is_null()
            || current_buf().read(buf::U_LINE_LNUM) > (*state(current())).count
        {
            crate::upcalls::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        let line = current_buf().read(buf::U_LINE_LNUM);
        if save::reovim_undo_save_common(current(), line - 1, line + 1, 0, false) == 0 {
            return;
        }
        let old = reovim_undo_copy_line(current(), current_buf().read(buf::U_LINE_LNUM));
        memline::reovim_ml_replace_current(
            current_buf().read(buf::U_LINE_LNUM),
            current_buf().read(buf::U_LINE_PTR),
            true,
        );
        crate::upcalls::reovim_upcall_l2_undo_extmark_splice_cols(
            current(),
            current_buf().read(buf::U_LINE_LNUM) - 1,
            0,
            string_len(old) as i32,
            string_len(current_buf().read(buf::U_LINE_PTR).cast_const()) as i32,
            1,
        );
        change::views::reovim_change_bytes(current_buf().read(buf::U_LINE_LNUM), 0);
        allocation::reovim_xfree(current_buf().read(buf::U_LINE_PTR).cast());
        current_buf().write(buf::U_LINE_PTR, old);
        let col = current_buf().read(buf::U_LINE_COLNR);
        if (*cursor()).line == current_buf().read(buf::U_LINE_LNUM) {
            current_buf().write(buf::U_LINE_COLNR, (*cursor()).col);
        }
        (*cursor()).col = col;
        (*cursor()).line = current_buf().read(buf::U_LINE_LNUM);
        window::check_cursor_col(*window::current_win());
    }
}
/// # Safety
/// Buffer save controller may create its first header; failure with positive levels retains Native abort behavior.
pub unsafe extern "C-unwind" fn reovim_undo_force_header(b: *mut c_void) -> *mut Header {
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        let mut header = buf.read(buf::U_CURHEAD).cast::<Header>();
        if header.is_null() {
            header = buf.read(buf::U_NEWHEAD).cast();
        }
        if header.is_null() {
            save::reovim_undo_save_common(b, 0, 1, 1, true);
            header = buf.read(buf::U_CURHEAD).cast();
            if header.is_null() {
                header = buf.read(buf::U_NEWHEAD).cast();
                if reovim_undo_level(b) > 0 && header.is_null() {
                    std::process::abort();
                }
            }
        }
        header
    }
}
pub mod apply;
pub mod codec;
pub mod io;
pub mod replay;
pub mod report;
pub mod save;
pub mod time;

pub mod metadata;

pub mod debug;

pub mod file;

pub mod retired;
