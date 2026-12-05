//! Undo entries and alternate branches retain Native buffer ownership.
use crate::memline::{self, Host as MemlineHost, Lines};
use reovim_base::{
    Mark, Position, Vector,
    allocation::{self, AllocationHost},
    garray::string_len,
};

#[repr(C)]
pub struct BufferHost(pub u8);
#[repr(C)]
pub struct ChangeHost(pub u8);
#[repr(C)]
pub struct WindowHost(pub u8);

impl WindowHost {
    #[inline(always)]
    pub fn current_win(&self) -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_curwin_ptr`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_curwin_ptr() }
    }
    #[inline(always)]
    pub fn first_win(&self) -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_firstwin_ptr`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_firstwin_ptr() }
    }
    #[inline(always)]
    pub fn first_buffer(&self) -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_firstbuf_ptr`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_firstbuf_ptr() }
    }
    #[inline(always)]
    pub const fn win_cursor(&self) -> usize {
        136
    }
    #[inline(always)]
    pub unsafe fn check_cursor_col(&self, wp: *mut c_void) {
        unsafe { crate::upcalls::reovim_upcall_l5c_check_cursor_col(wp) }
    }
    #[inline(always)]
    pub fn visual_active(&self) -> *mut bool {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_global_ptr(12)`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_global_ptr(12).cast() }
    }
    #[inline(always)]
    pub fn visual(&self) -> *mut Position {
        // SAFETY: Delegates to `reovim_upcall_l2_undo_global_ptr(13)`.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_global_ptr(13).cast() }
    }
}

impl ChangeHost {
    #[inline(always)]
    pub fn views(&self) -> *const c_void {
        core::ptr::null()
    }
}

mod buffer {
    use super::BufferHost;
    use core::ffi::c_void;
    pub unsafe fn reovim_buffer_empty(buf: *mut c_void, _h: *const BufferHost) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_buffer_empty(buf) }
    }
    pub unsafe fn reovim_buffer_type(buf: *mut c_void, kind: i32, _h: *const BufferHost) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_buffer_type(buf, kind) }
    }
}

mod change {
    use super::ChangeHost;
    use core::ffi::c_void;
    pub unsafe fn reovim_change_format_differs(
        buf: *mut c_void,
        check_empty: bool,
        _h: *const ChangeHost,
    ) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_change_format_differs(buf, check_empty) }
    }
    pub unsafe fn reovim_change_unchanged(
        buf: *mut c_void,
        ff: bool,
        empty: bool,
        _h: *const ChangeHost,
    ) {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_change_unchanged(buf, ff, empty) }
    }
    pub mod views {
        use core::ffi::c_void;
        pub unsafe fn reovim_change_bytes(lnum: i32, col: i32, _v: *const c_void) {
            unsafe { crate::upcalls::reovim_upcall_l2_undo_change_bytes(lnum, col) }
        }
        pub unsafe fn reovim_change_lines(
            buf: *mut c_void,
            l1: i32,
            col: i32,
            l2: i32,
            xtra: i32,
            ext: bool,
            _v: *const c_void,
        ) {
            // SAFETY: the undo engine passes a live buffer and line range; the upcall applies the host change-lines contract to them unchanged.
            unsafe {
                crate::upcalls::reovim_upcall_l2_undo_change_lines(buf, l1, col, l2, xtra, ext)
            }
        }
    }
}

mod window {
    use super::WindowHost;
    use core::ffi::c_void;
    pub const WIN_BUFFER: usize = 8;
    pub const WIN_NEXT: usize = 112;
    pub const BUFFER_NEXT: usize = 120;
    pub const BUFFER_CHANGED_FLAG: usize = 208;
    pub const WIN_CONCEAL: usize = 1128;
    pub const UPDATE_INVALID: i32 = 40;
    pub unsafe fn reovim_bt_dontwrite(buf: *mut c_void, _h: *const WindowHost) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_bt_dontwrite(buf) }
    }
}

mod updates {
    use core::ffi::c_void;
    pub unsafe fn reovim_update_tick(buf: *mut c_void, _h: *const c_void) {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_update_tick(buf) }
    }
    pub unsafe fn reovim_update_unload(buf: *mut c_void, reload: bool, _h: *const c_void) {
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
// `buf_T` field offsets (buffer_defs.h).
const B_MODIFIED_WAS_SET: usize = 7741;
pub const B_U_OLDHEAD: usize = 7752;
pub const B_U_NEWHEAD: usize = 7760;
pub const B_U_CURHEAD: usize = 7768;
pub const B_U_NUMHEAD: usize = 7776;
pub const B_U_SYNCED: usize = 7780;
pub const B_U_SAVE_NR_LAST: usize = 7788;
pub const B_U_SAVE_NR_CUR: usize = 7808;
pub const B_U_LINE_PTR: usize = 7816;
pub const B_U_LINE_LNUM: usize = 7824;
pub const B_U_LINE_COLNR: usize = 7828;
const B_P_MA: usize = 10584;
const B_P_UL: usize = 10928;
pub const B_DID_WARN: usize = 11169;

#[repr(C)]
pub struct UndoHost(pub u8);

// The sub-hosts are stateless 1-byte `repr(C)` markers like this one, so each accessor
// hands out this host's own address instead of a singleton static per sub-host.
impl UndoHost {
    #[inline(always)]
    pub fn memline(&self) -> *const MemlineHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn buffer(&self) -> *const BufferHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn change(&self) -> *const ChangeHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn window(&self) -> *const WindowHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn allocation(&self) -> *const AllocationHost {
        (&raw const reovim_base::memory_retired::reovim_allocation_host).cast()
    }
    #[inline(always)]
    pub fn global_level(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_ul).cast()
    }
    #[inline(always)]
    pub const fn no_local(&self) -> i64 {
        -123456
    }
    #[inline(always)]
    pub fn no_sync(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::no_u_sync).cast()
    }
    #[inline(always)]
    pub fn sandbox(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::sandbox).cast()
    }
    #[inline(always)]
    pub fn textlock(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::textlock).cast()
    }
    #[inline(always)]
    pub fn save(&self) -> *const save::SaveHost {
        &retired::reovim_storage_undo_save_host
    }
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
unsafe fn current(h: &UndoHost) -> *mut c_void {
    unsafe { *(*h.memline()).current() }
}
unsafe fn state(b: *mut c_void, _h: &UndoHost) -> *mut Lines {
    unsafe { field(b, crate::memline::LINES_OFFSET) }
}
unsafe fn cursor(h: &UndoHost) -> *mut Position {
    unsafe { field(*(*h.window()).current_win(), (*h.window()).win_cursor()) }
}
/// # Safety
/// Buffer option fields and the Native global undolevel are initialized.
pub unsafe extern "C" fn reovim_undo_level(b: *mut c_void, host: *const UndoHost) -> i64 {
    unsafe {
        let h = &*host;
        let level = *field::<i64>(b, B_P_UL);
        if level == h.no_local() {
            *h.global_level()
        } else {
            level
        }
    }
}
/// # Safety
/// Native permission globals and buffer options are live; errors retain original precedence.
pub unsafe extern "C-unwind" fn reovim_undo_allowed(b: *mut c_void, host: *const UndoHost) -> bool {
    unsafe {
        let h = &*host;
        let failure = if *field::<i32>(b, B_P_MA) == 0 {
            Some(0)
        } else if *h.sandbox() != 0 {
            Some(1)
        } else if *h.textlock() != 0 || crate::upcalls::reovim_upcall_l4e_expr_map_locked() {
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
pub unsafe extern "C" fn reovim_undo_free_entry(
    entry: *mut Entry,
    mut n: i32,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        while n > 0 {
            n -= 1;
            allocation::reovim_xfree((*(*entry).lines.add(n as usize)).cast(), h.allocation());
        }
        allocation::reovim_xfree((*entry).lines.cast(), h.allocation());
        allocation::reovim_xfree(entry.cast(), h.allocation());
    }
}
/// # Safety
/// Header owns its serialized entry chain; this deserialization cleanup deliberately does not free its extmark vector.
pub unsafe extern "C" fn reovim_undo_free_header_data(header: *mut Header, host: *const UndoHost) {
    unsafe {
        let h = &*host;
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_undo_free_entry(entry, (*entry).size, h);
            entry = next;
        }
        allocation::reovim_xfree(header.cast(), h.allocation());
    }
}
/// # Safety
/// Header and optional reference belong to buffer's undo tree; entries/extmarks are exclusively owned.
pub unsafe extern "C" fn reovim_undo_free_entries(
    b: *mut c_void,
    header: *mut Header,
    reference: *mut *mut Header,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        if *field::<*mut Header>(b, B_U_CURHEAD) == header {
            *field::<*mut Header>(b, B_U_CURHEAD) = ptr::null_mut();
        }
        if *field::<*mut Header>(b, B_U_NEWHEAD) == header {
            *field::<*mut Header>(b, B_U_NEWHEAD) = ptr::null_mut();
        }
        if !reference.is_null() && *reference == header {
            *reference = ptr::null_mut();
        }
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_undo_free_entry(entry, (*entry).size, h);
            entry = next;
        }
        allocation::reovim_xfree((*header).extmarks.items.cast(), h.allocation());
        (*header).extmarks = Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        allocation::reovim_xfree(header.cast(), h.allocation());
        *field::<i32>(b, B_U_NUMHEAD) -= 1;
    }
}
/// # Safety
/// Header links form a valid Native undo branch; recursive alternate branches are disjoint owned chains.
pub unsafe extern "C" fn reovim_undo_free_header(
    b: *mut c_void,
    header: *mut Header,
    reference: *mut *mut Header,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        if !(*header).alternate.pointer.is_null() {
            reovim_undo_free_branch(b, (*header).alternate.pointer, reference, h);
        }
        if !(*header).alternate_previous.pointer.is_null() {
            (*(*header).alternate_previous.pointer).alternate.pointer = ptr::null_mut();
        }
        if (*header).next.pointer.is_null() {
            *field::<*mut Header>(b, B_U_OLDHEAD) = (*header).previous.pointer;
        } else {
            (*(*header).next.pointer).previous.pointer = (*header).previous.pointer;
        }
        if (*header).previous.pointer.is_null() {
            *field::<*mut Header>(b, B_U_NEWHEAD) = (*header).next.pointer;
        } else {
            let mut alternate = (*header).previous.pointer;
            while !alternate.is_null() {
                (*alternate).next.pointer = (*header).next.pointer;
                alternate = (*alternate).alternate.pointer;
            }
        }
        reovim_undo_free_entries(b, header, reference, h);
    }
}
/// # Safety
/// Alternate branch and buffer's main branch satisfy Native link/ownership invariants.
pub unsafe extern "C" fn reovim_undo_free_branch(
    b: *mut c_void,
    header: *mut Header,
    reference: *mut *mut Header,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        if header == *field::<*mut Header>(b, B_U_OLDHEAD) {
            while !(*field::<*mut Header>(b, B_U_OLDHEAD)).is_null() {
                reovim_undo_free_header(b, *field(b, B_U_OLDHEAD), reference, h);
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
                reovim_undo_free_branch(b, (*old).alternate.pointer, reference, h);
            }
            next = (*old).previous.pointer;
            reovim_undo_free_entries(b, old, reference, h);
        }
    }
}
/// # Safety
/// Buffer fields are writable; owned blocks have already been freed if the tree was populated.
pub unsafe extern "C" fn reovim_undo_clear(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        let _h = &*host;
        *field::<*mut Header>(b, B_U_NEWHEAD) = ptr::null_mut();
        *field::<*mut Header>(b, B_U_OLDHEAD) = ptr::null_mut();
        *field::<*mut Header>(b, B_U_CURHEAD) = ptr::null_mut();
        *field::<bool>(b, B_U_SYNCED) = true;
        *field::<i32>(b, B_U_NUMHEAD) = 0;
        *field::<*mut u8>(b, B_U_LINE_PTR) = ptr::null_mut();
        *field::<i32>(b, B_U_LINE_LNUM) = 0;
    }
}
/// # Safety
/// Buffer exclusively owns its tree and saved U-command line; main oldest link advances after each free.
pub unsafe extern "C" fn reovim_undo_block_free(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        let h = &*host;
        while !(*field::<*mut Header>(b, B_U_OLDHEAD)).is_null() {
            let previous = *field::<*mut Header>(b, B_U_OLDHEAD);
            reovim_undo_free_header(b, previous, ptr::null_mut(), h);
            debug_assert!(*field::<*mut Header>(b, B_U_OLDHEAD) != previous);
        }
        allocation::reovim_xfree((*field::<*mut u8>(b, B_U_LINE_PTR)).cast(), h.allocation());
    }
}
/// # Safety
/// Buffer exclusively owns all undo allocations; block freeing precedes field reset.
pub unsafe extern "C" fn reovim_undo_clear_and_free(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        reovim_undo_block_free(b, host);
        reovim_undo_clear(b, host);
    }
}
/// # Safety
/// Saved line pointer is NULL or an owned allocation; no live borrow survives freeing.
pub unsafe extern "C" fn reovim_undo_clear_line(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        let h = &*host;
        let p = field::<*mut u8>(b, B_U_LINE_PTR);
        if (*p).is_null() {
            return;
        }
        allocation::reovim_xfree((*p).cast(), h.allocation());
        *p = ptr::null_mut();
        *field::<i32>(b, B_U_LINE_LNUM) = 0;
    }
}
/// # Safety
/// Buffer has a live cached line controller; returned text is newly allocated Native-owned storage.
pub unsafe extern "C-unwind" fn reovim_undo_copy_line(
    b: *mut c_void,
    line: i32,
    host: *const UndoHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        allocation::reovim_xstrdup(
            memline::reovim_ml_get_impl(b, line, false, h.memline()),
            h.allocation(),
        )
    }
}
/// # Safety
/// Buffer owns its saved U line and current window's cursor is readable.
pub unsafe extern "C-unwind" fn reovim_undo_save_line(
    b: *mut c_void,
    line: i32,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        if line == *field::<i32>(b, B_U_LINE_LNUM) || line < 1 || line > (*state(b, h)).count {
            return;
        }
        reovim_undo_clear_line(b, h);
        *field::<i32>(b, B_U_LINE_LNUM) = line;
        *field::<i32>(b, B_U_LINE_COLNR) =
            if *field::<*mut c_void>(*(*h.window()).current_win(), window::WIN_BUFFER) == b
                && (*cursor(h)).line == line
            {
                (*cursor(h)).col
            } else {
                0
            };
        *field::<*mut u8>(b, B_U_LINE_PTR) = reovim_undo_copy_line(b, line, h);
    }
}
/// # Safety
/// Buffer ranges obey Native save bounds; common save may trigger autocommands.
pub unsafe extern "C-unwind" fn reovim_undo_save(
    b: *mut c_void,
    top: i32,
    bottom: i32,
    host: *const UndoHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if top >= bottom || bottom > (*state(b, h)).count + 1 {
            return 0;
        }
        if top + 2 == bottom {
            reovim_undo_save_line(b, top + 1, h);
        }
        save::reovim_undo_save_common(b, top, bottom, 0, false, h.save())
    }
}
/// # Safety
/// Current buffer is live for the requested line range and save callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_save_current(
    top: i32,
    bottom: i32,
    host: *const UndoHost,
) -> i32 {
    unsafe { reovim_undo_save(current(&*host), top, bottom, host) }
}
/// # Safety
/// Current cursor is readable and ranges obey the current buffer's save contract.
pub unsafe extern "C-unwind" fn reovim_undo_save_cursor(host: *const UndoHost) -> i32 {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        reovim_undo_save_current(if line > 0 { line - 1 } else { 0 }, line + 1, h)
    }
}
/// # Safety
/// Current buffer and kind-specific insertion/deletion save ranges follow Native semantics.
pub unsafe extern "C-unwind" fn reovim_undo_save_range(
    line: i32,
    count: i32,
    kind: i32,
    host: *const UndoHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let b = current(h);
        match kind {
            0 => save::reovim_undo_save_common(b, line - 1, line + 1, line + 1, false, h.save()),
            1 => save::reovim_undo_save_common(b, line - 1, line, line + 1, false, h.save()),
            _ => save::reovim_undo_save_common(
                b,
                line - 1,
                line + count,
                if count == (*state(b, h)).count {
                    2
                } else {
                    line
                },
                false,
                h.save(),
            ),
        }
    }
}
/// Saves `count` lines starting at `line` for an in-place substitution that preserves line count
/// (`new_bottom = line + count`).
///
/// # Safety
/// Current buffer and range obey the Native undo save contract.
pub unsafe fn reovim_undo_save_sub_range(line: i32, count: i32, host: *const UndoHost) -> i32 {
    // SAFETY: Caller guarantees `host` and current buffer are live and range is valid.
    unsafe {
        let h = &*host;
        let b = current(h);
        save::reovim_undo_save_common(b, line - 1, line + count, line + count, false, h.save())
    }
}
/// Trims unused trailing lines from the newest in-place substitution undo entry when `:s`
/// aborts early (e.g. `<C-c>` or timeout) after pre-saving a chunk via `reovim_undo_save_sub_range`.
///
/// # Safety
/// Current buffer and undo host must be live on the main editor thread.
pub unsafe fn reovim_undo_trim_sub_tail(last_modified_line: i32, host: *const UndoHost) {
    // SAFETY: Caller guarantees `host` and current buffer are live on the main editor thread.
    unsafe {
        let h = &*host;
        let b = current(h);
        let newest = *field::<*mut Header>(b, B_U_NEWHEAD);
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
                    allocation::reovim_xfree((*(*e).lines.add(i as usize)).cast(), h.allocation());
                }
                if new_size == 0 {
                    allocation::reovim_xfree((*e).lines.cast(), h.allocation());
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
pub unsafe extern "C-unwind" fn reovim_undo_head_entry(
    b: *mut c_void,
    _host: *const UndoHost,
) -> *mut Entry {
    unsafe {
        let newest = *field::<*mut Header>(b, B_U_NEWHEAD);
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
pub unsafe extern "C-unwind" fn reovim_undo_bottom(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        let h = &*host;
        if reovim_undo_head_entry(b, h).is_null() {
            return;
        }
        let newest = *field::<*mut Header>(b, B_U_NEWHEAD);
        let e = (*newest).bottom_entry;
        if !e.is_null() {
            let extra = (*state(b, h)).count - (*e).line_count;
            (*e).bottom = (*e).top + (*e).size + 1 + extra;
            if (*e).bottom < 1 || (*e).bottom > (*state(b, h)).count {
                retired::reovim_undo_native_error(4);
                (*e).bottom = (*e).top + 1;
            }
            (*(*field::<*mut Header>(b, B_U_NEWHEAD))).bottom_entry = ptr::null_mut();
        }
        *field::<bool>(b, B_U_SYNCED) = true;
    }
}
/// # Safety
/// Current buffer and undo sync globals are live; pending entry is finalized before curhead reset.
pub unsafe extern "C-unwind" fn reovim_undo_sync(force: bool, host: *const UndoHost) {
    unsafe {
        let h = &*host;
        if *field::<bool>(current(h), B_U_SYNCED) || (!force && *h.no_sync() > 0) {
            return;
        }
        if reovim_undo_level(current(h), h) < 0 {
            *field::<bool>(current(h), B_U_SYNCED) = true;
        } else {
            reovim_undo_bottom(current(h), h);
            *field::<*mut Header>(current(h), B_U_CURHEAD) = ptr::null_mut();
        }
    }
}
/// # Safety
/// Buffer/header save-number counters are initialized Native ints.
pub unsafe extern "C" fn reovim_undo_save_number(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        let _h = &*host;
        *field::<i32>(b, B_U_SAVE_NR_LAST) += 1;
        *field::<i32>(b, B_U_SAVE_NR_CUR) = *field::<i32>(b, B_U_SAVE_NR_LAST);
        let mut header = *field::<*mut Header>(b, B_U_CURHEAD);
        header = if !header.is_null() {
            (*header).next.pointer
        } else {
            *field(b, B_U_NEWHEAD)
        };
        if !header.is_null() {
            (*header).save_number = *field::<i32>(b, B_U_SAVE_NR_LAST);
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
pub unsafe extern "C" fn reovim_undo_unchanged(b: *mut c_void, host: *const UndoHost) {
    unsafe {
        let _h = &*host;
        reovim_undo_unchanged_branch(*field(b, B_U_OLDHEAD));
        *field::<bool>(b, B_DID_WARN) = false;
    }
}
/// # Safety
/// Fmarks own their optional additional-data allocations and remain writable through clearing.
pub unsafe extern "C" fn reovim_undo_clear_mark_data(marks: *mut Mark, host: *const UndoHost) {
    unsafe {
        let h = &*host;
        for i in 0..26 {
            let p = &raw mut (*marks.add(i)).additional;
            allocation::reovim_xfree((*p).cast(), h.allocation());
            *p = ptr::null_mut();
        }
    }
}
/// # Safety
/// Buffer is loaded and its options/explicit prompt modification state are valid.
pub unsafe extern "C-unwind" fn reovim_undo_buffer_changed(
    b: *mut c_void,
    host: *const UndoHost,
) -> bool {
    unsafe {
        let h = &*host;
        if buffer::reovim_buffer_type(b, 4, h.buffer()) {
            *field::<bool>(b, B_MODIFIED_WAS_SET)
        } else {
            !window::reovim_bt_dontwrite(b, h.window())
                && (*field::<i32>(b, window::BUFFER_CHANGED_FLAG) != 0
                    || change::reovim_change_format_differs(b, true, h.change()))
        }
    }
}
/// # Safety
/// Buffer chain is live through option/line-state checks; links are reread after callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_any_changed(host: *const UndoHost) -> bool {
    unsafe {
        let h = &*host;
        let mut b = *(*h.window()).first_buffer();
        while !b.is_null() {
            if reovim_undo_buffer_changed(b, h) {
                return true;
            }
            b = *field(b, window::BUFFER_NEXT);
        }
        false
    }
}
/// # Safety
/// Current buffer obeys the buffer-changed contract.
pub unsafe extern "C-unwind" fn reovim_undo_current_changed(host: *const UndoHost) -> bool {
    unsafe { reovim_undo_buffer_changed(current(&*host), host) }
}
/// # Safety
/// Newest whole-buffer undo entry owns initialized line strings; cursor reset preserves first-difference semantics.
pub unsafe extern "C-unwind" fn reovim_undo_first_changed(host: *const UndoHost) {
    unsafe {
        let h = &*host;
        let header = *field::<*mut Header>(current(h), B_U_NEWHEAD);
        if !(*field::<*mut Header>(current(h), B_U_CURHEAD)).is_null() || header.is_null() {
            return;
        }
        let e = (*header).entry;
        if (*e).top != 0 || (*e).bottom != 0 {
            return;
        }
        let mut line = 1;
        while line < (*state(current(h), h)).count && line <= (*e).size {
            let text = memline::reovim_ml_get_impl(current(h), line, false, h.memline());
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
        if (*state(current(h), h)).count != (*e).size {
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
pub unsafe extern "C-unwind" fn reovim_undo_line(host: *const UndoHost) {
    unsafe {
        let h = &*host;
        if (*field::<*mut u8>(current(h), B_U_LINE_PTR)).is_null()
            || *field::<i32>(current(h), B_U_LINE_LNUM) > (*state(current(h), h)).count
        {
            crate::upcalls::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        let line = *field::<i32>(current(h), B_U_LINE_LNUM);
        if save::reovim_undo_save_common(current(h), line - 1, line + 1, 0, false, h.save()) == 0 {
            return;
        }
        let old = reovim_undo_copy_line(current(h), *field(current(h), B_U_LINE_LNUM), h);
        memline::reovim_ml_replace_current(
            *field(current(h), B_U_LINE_LNUM),
            *field(current(h), B_U_LINE_PTR),
            true,
            h.memline(),
        );
        let c = &*h.change();
        crate::upcalls::reovim_upcall_l2_undo_extmark_splice_cols(
            current(h),
            *field::<i32>(current(h), B_U_LINE_LNUM) - 1,
            0,
            string_len(old) as i32,
            string_len(*field::<*mut u8>(current(h), B_U_LINE_PTR)) as i32,
            1,
        );
        change::views::reovim_change_bytes(*field(current(h), B_U_LINE_LNUM), 0, c.views());
        allocation::reovim_xfree(
            (*field::<*mut u8>(current(h), B_U_LINE_PTR)).cast(),
            h.allocation(),
        );
        *field::<*mut u8>(current(h), B_U_LINE_PTR) = old;
        let col = *field::<i32>(current(h), B_U_LINE_COLNR);
        if (*cursor(h)).line == *field::<i32>(current(h), B_U_LINE_LNUM) {
            *field::<i32>(current(h), B_U_LINE_COLNR) = (*cursor(h)).col;
        }
        (*cursor(h)).col = col;
        (*cursor(h)).line = *field(current(h), B_U_LINE_LNUM);
        (*h.window()).check_cursor_col(*(*h.window()).current_win());
    }
}
/// # Safety
/// Buffer save controller may create its first header; failure with positive levels retains Native abort behavior.
pub unsafe extern "C-unwind" fn reovim_undo_force_header(
    b: *mut c_void,
    host: *const UndoHost,
) -> *mut Header {
    unsafe {
        let h = &*host;
        let mut header = *field::<*mut Header>(b, B_U_CURHEAD);
        if header.is_null() {
            header = *field(b, B_U_NEWHEAD);
        }
        if header.is_null() {
            save::reovim_undo_save_common(b, 0, 1, 1, true, h.save());
            header = *field(b, B_U_CURHEAD);
            if header.is_null() {
                header = *field(b, B_U_NEWHEAD);
                if reovim_undo_level(b, h) > 0 && header.is_null() {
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
