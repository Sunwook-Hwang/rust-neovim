//! Undo entries and alternate branches retain Native buffer ownership.
use crate::memline::{self, Lines};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{
    Mark, Position, Vector,
    allocation::{self},
    garray::string_len,
    typed_refs::{BufferRef, WindowIter, WindowRef, buf, win},
};

pub(super) const UPDATE_INVALID: i32 = 40;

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
    crate::startup::globals_retired::p_ul
        .get()
        .cast_const()
        .cast()
}
#[inline(always)]
pub const fn no_local() -> i64 {
    -123456
}
#[inline(always)]
pub fn sandbox() -> *const i32 {
    crate::startup::globals_retired::sandbox
        .get()
        .cast_const()
        .cast()
}
#[inline(always)]
pub fn textlock() -> *const i32 {
    crate::startup::globals_retired::textlock
        .get()
        .cast_const()
        .cast()
}

/// Resolves effective `'undolevels'` from buffer-local and global values.
#[inline]
const fn resolve_undo_level(local_level: i64, global_level: i64) -> i64 {
    if local_level == no_local() {
        global_level
    } else {
        local_level
    }
}

/// Evaluates undo permission checks in Native precedence order, returning the error ID if blocked.
#[inline]
const fn check_undo_allowed_reason(
    modifiable: i32,
    sandbox: i32,
    textlock: i32,
    expr_map_locked: bool,
) -> Option<i32> {
    if modifiable == 0 {
        Some(0)
    } else if sandbox != 0 {
        Some(1)
    } else if textlock != 0 || expr_map_locked {
        Some(2)
    } else {
        None
    }
}

/// Returns whether `reovim_undo_save_line` should snapshot `line` for the `U` command.
#[inline]
const fn should_save_line(line: i32, current_saved_lnum: i32, buf_line_count: i32) -> bool {
    line != current_saved_lnum && line >= 1 && line <= buf_line_count
}

/// Validates `[top, bottom)` save bounds against the current buffer line count.
#[inline]
const fn validate_save_bounds(top: i32, bottom: i32, buf_line_count: i32) -> bool {
    top < bottom && bottom <= buf_line_count + 1
}

/// Maps `(line, count, kind, total_lines)` to `(top, bottom, new_bottom)` for `reovim_undo_save_range`.
#[inline]
const fn compute_save_range(line: i32, count: i32, kind: i32, total_lines: i32) -> (i32, i32, i32) {
    match kind {
        0 => (line - 1, line + 1, line + 1),
        1 => (line - 1, line, line + 1),
        _ => (
            line - 1,
            line + count,
            if count == total_lines { 2 } else { line },
        ),
    }
}

/// Computes the trimmed `new_size` when an in-place `:s` aborts at `last_modified_line`.
#[inline]
const fn compute_trim_sub_tail(
    top: i32,
    bottom: i32,
    size: i32,
    last_modified_line: i32,
) -> Option<i32> {
    if size <= 0 {
        return None;
    }
    let saved_end = top + size;
    if bottom == saved_end + 1 && last_modified_line >= top && last_modified_line < saved_end {
        Some(last_modified_line - top)
    } else {
        None
    }
}

/// Computes the finalized `bottom` line for a pending undo entry, or `Err(top + 1)` if out of range.
#[inline]
const fn compute_undo_bottom(
    top: i32,
    size: i32,
    line_count: i32,
    buf_line_count: i32,
) -> Result<i32, i32> {
    let extra = buf_line_count - line_count;
    let bottom = top + size + 1 + extra;
    if bottom < 1 || bottom > buf_line_count {
        Err(top + 1)
    } else {
        Ok(bottom)
    }
}

unsafe fn current() -> *mut c_void {
    // SAFETY: Caller runs on the main editor thread with a live `curbuf` pointer.
    unsafe { *memline::current() }
}
unsafe fn current_buf() -> BufferRef {
    // SAFETY: `current()` returns the live current `buf_T*`.
    unsafe { BufferRef::from_raw_unchecked(current()) }
}
unsafe fn state(b: *mut c_void) -> *mut Lines {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with an initialized memline `Lines` field.
    unsafe { BufferRef::from_raw_unchecked(b).field(buf::LINES).cast() }
}
unsafe fn cursor() -> *mut Position {
    // SAFETY: Caller runs on the main editor thread with a live `curwin` window pointer.
    unsafe {
        WindowRef::from_raw_unchecked(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        )
        .field(win::CURSOR)
    }
}

/// # Safety
/// Buffer option fields and the Native global undolevel are initialized.
pub unsafe extern "C" fn reovim_undo_level(b: *mut c_void) -> i64 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and global `'undolevels'` is initialized.
    let (local, global) = unsafe {
        (
            BufferRef::from_raw_unchecked(b).read(buf::UNDOLEVELS),
            *global_level(),
        )
    };
    resolve_undo_level(local, global)
}

/// # Safety
/// Native permission globals and buffer options are live; errors retain original precedence.
pub unsafe extern "C-unwind" fn reovim_undo_allowed(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and editor lock globals are initialized.
    unsafe {
        let failure = check_undo_allowed_reason(
            BufferRef::from_raw_unchecked(b).read(buf::MODIFIABLE),
            *sandbox(),
            *textlock(),
            crate::upcalls::reovim_upcall_l4e_expr_map_locked(),
        );
        if let Some(id) = failure {
            if let Some((msg, internal)) = retired::undo_error_msg(id) {
                if internal {
                    reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
                } else {
                    reovim_base::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
                }
            }
            false
        } else {
            true
        }
    }
}

/// # Safety
/// Entry owns n initialized line pointers and the array; freeing follows Native reverse order.
pub unsafe extern "C" fn reovim_undo_free_entry(entry: *mut Entry, n: i32) {
    // SAFETY: Caller guarantees `entry` is a Native-allocated `Entry` owning `n` initialized line
    // pointers in `(*entry).lines` (when `n > 0`).
    unsafe {
        if n > 0 {
            let lines = core::slice::from_raw_parts((*entry).lines, n as usize);
            for &line in lines.iter().rev() {
                allocation::reovim_xfree(line.cast());
            }
        }
        allocation::reovim_xfree((*entry).lines.cast());
        allocation::reovim_xfree(entry.cast());
    }
}

/// # Safety
/// Header owns its serialized entry chain; this deserialization cleanup deliberately does not free its extmark vector.
pub unsafe extern "C" fn reovim_undo_free_header_data(header: *mut Header) {
    // SAFETY: Caller transfers exclusive ownership of `header` and its linked entry chain.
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*`, `header` is exclusively owned, and
    // `reference` is null or writable.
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
    // SAFETY: Caller guarantees `b` and `header` satisfy Native undo-tree link invariants.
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
    // SAFETY: Caller guarantees `b` and `header` satisfy Native undo-branch ownership invariants.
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*` whose undo allocations are already freed.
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*` exclusively owning its undo tree and U-line.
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
    // SAFETY: Caller guarantees `b` exclusively owns all undo allocations.
    unsafe {
        reovim_undo_block_free(b);
        reovim_undo_clear(b);
    }
}

/// # Safety
/// Saved line pointer is NULL or an owned allocation; no live borrow survives freeing.
pub unsafe extern "C" fn reovim_undo_clear_line(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` whose `U_LINE_PTR` is null or owned.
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and `line` is a valid 1-based line number.
    unsafe { allocation::reovim_xstrdup(memline::reovim_ml_get_impl(b, line, false)) }
}

/// # Safety
/// Buffer owns its saved U line and current window's cursor is readable.
pub unsafe extern "C-unwind" fn reovim_undo_save_line(b: *mut c_void, line: i32) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and `curwin` is initialized.
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if !should_save_line(line, buf.read(buf::U_LINE_LNUM), (*state(b)).count) {
            return;
        }
        reovim_undo_clear_line(b);
        buf.write(buf::U_LINE_LNUM, line);
        let curwin = WindowRef::from_raw_unchecked(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        );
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and ranges obey the Native save contract.
    unsafe {
        if !validate_save_bounds(top, bottom, (*state(b)).count) {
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
    // SAFETY: Caller guarantees `curbuf` is live for the requested range.
    unsafe { reovim_undo_save(current(), top, bottom) }
}

/// # Safety
/// Current cursor is readable and ranges obey the current buffer's save contract.
pub unsafe extern "C-unwind" fn reovim_undo_save_cursor() -> i32 {
    // SAFETY: Caller guarantees `curwin` cursor and `curbuf` are live.
    unsafe {
        let line = (*cursor()).line;
        reovim_undo_save_current(if line > 0 { line - 1 } else { 0 }, line + 1)
    }
}

/// # Safety
/// Current buffer and kind-specific insertion/deletion save ranges follow Native semantics.
pub unsafe extern "C-unwind" fn reovim_undo_save_range(line: i32, count: i32, kind: i32) -> i32 {
    // SAFETY: Caller guarantees `curbuf` is live and `(line, count, kind)` follows Native semantics.
    unsafe {
        let b = current();
        let (top, bottom, new_bottom) = compute_save_range(line, count, kind, (*state(b)).count);
        save::reovim_undo_save_common(b, top, bottom, new_bottom, false)
    }
}

/// Saves `count` lines starting at `line` for an in-place substitution that preserves line count
/// (`new_bottom = line + count`).
///
/// # Safety
/// Current buffer and range obey the Native undo save contract.
pub unsafe fn reovim_undo_save_sub_range(line: i32, count: i32) -> i32 {
    // SAFETY: Caller guarantees current buffer is live and range is valid.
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
    // SAFETY: Caller guarantees current buffer and its undo tree are live on the main editor thread.
    unsafe {
        let newest = current_buf().read(buf::U_NEWHEAD).cast::<Header>();
        if newest.is_null() {
            return;
        }
        let e = (*newest).entry;
        if e.is_null() {
            return;
        }
        if let Some(new_size) =
            compute_trim_sub_tail((*e).top, (*e).bottom, (*e).size, last_modified_line)
        {
            if !(*e).lines.is_null() {
                let lines = core::slice::from_raw_parts((*e).lines, (*e).size as usize);
                for &line in &lines[new_size as usize..] {
                    allocation::reovim_xfree(line.cast());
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    unsafe {
        let newest = BufferRef::from_raw_unchecked(b)
            .read(buf::U_NEWHEAD)
            .cast::<Header>();
        if newest.is_null() || (*newest).entry.is_null() {
            let msg = b"E439: Undo list corrupt";
            reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
            ptr::null_mut()
        } else {
            (*newest).entry
        }
    }
}

/// # Safety
/// Newest header's pending bottom entry and buffer line count obey save/sync ownership.
pub unsafe extern "C-unwind" fn reovim_undo_bottom(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with valid `U_NEWHEAD` and `bottom_entry`.
    unsafe {
        if reovim_undo_head_entry(b).is_null() {
            return;
        }
        let buf = BufferRef::from_raw_unchecked(b);
        let newest = buf.read(buf::U_NEWHEAD).cast::<Header>();
        let e = (*newest).bottom_entry;
        if !e.is_null() {
            match compute_undo_bottom((*e).top, (*e).size, (*e).line_count, (*state(b)).count) {
                Ok(bottom) => (*e).bottom = bottom,
                Err(fallback) => {
                    let msg = b"E440: Undo line missing";
                    reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
                    (*e).bottom = fallback;
                }
            }
            (*buf.read(buf::U_NEWHEAD).cast::<Header>()).bottom_entry = ptr::null_mut();
        }
        buf.write(buf::UNDO_SYNCED, true);
    }
}

/// # Safety
/// Current buffer and undo sync globals are live; pending entry is finalized before curhead reset.
pub unsafe extern "C-unwind" fn reovim_undo_sync(force: bool) {
    // SAFETY: Caller guarantees `curbuf` and `no_u_sync` global are live.
    unsafe {
        if current_buf().read(buf::UNDO_SYNCED)
            || (!force && reovim_base::editor_globals::no_u_sync() > 0)
        {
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with valid undo header links.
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
    // SAFETY: Caller guarantees `header` is null or the root of a valid acyclic undo branch.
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
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with a valid undo tree.
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        reovim_undo_unchanged_branch(buf.read(buf::U_OLDHEAD).cast());
        buf.write(buf::WARNED, false);
    }
}

/// # Safety
/// Fmarks own their optional additional-data allocations and remain writable through clearing.
pub unsafe extern "C" fn reovim_undo_clear_mark_data(marks: *mut Mark) {
    // SAFETY: Caller guarantees `marks` points to a writable array of 26 `Mark` entries.
    unsafe {
        let marks = &mut *marks.cast::<[Mark; 26]>();
        for mark in marks.iter_mut() {
            allocation::reovim_xfree(mark.additional.cast());
            mark.additional = ptr::null_mut();
        }
    }
}

/// # Safety
/// Buffer is loaded and its options/explicit prompt modification state are valid.
pub unsafe extern "C-unwind" fn reovim_undo_buffer_changed(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live loaded `buf_T*`.
    unsafe {
        let buf = BufferRef::from_raw_unchecked(b);
        if retired::buffer_type(b, 4) {
            buf.read(buf::MODIFIED_WAS_SET)
        } else {
            !retired::bt_dontwrite(b)
                && (buf.read(buf::CHANGED) != 0 || retired::change_format_differs(b, true))
        }
    }
}

/// # Safety
/// Buffer chain is live through option/line-state checks; links are reread after callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_any_changed() -> bool {
    // SAFETY: Caller guarantees the global buffer list is live on the main editor thread.
    unsafe {
        let mut b =
            BufferRef::from_raw(*crate::upcalls::reovim_upcall_l2_undo_global_ptr(22).cast());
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
    // SAFETY: Caller guarantees `curbuf` is live.
    unsafe { reovim_undo_buffer_changed(current()) }
}

/// # Safety
/// Newest whole-buffer undo entry owns initialized line strings; cursor reset preserves first-difference semantics.
pub unsafe extern "C-unwind" fn reovim_undo_first_changed() {
    // SAFETY: Caller guarantees `curbuf` and its newest whole-buffer undo entry are live.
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
        let saved_lines = if (*e).size > 0 {
            core::slice::from_raw_parts((*e).lines, (*e).size as usize)
        } else {
            &[]
        };
        let mut line = 1;
        while line < (*state(current())).count && line <= (*e).size {
            let text = memline::reovim_ml_get_impl(current(), line, false);
            if CStr::from_ptr(text.cast())
                != CStr::from_ptr(saved_lines[(line - 1) as usize].cast())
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
    // SAFETY: Caller guarantees `curbuf`, `curwin`, and saved U-line allocation are live.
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
        crate::upcalls::reovim_upcall_l4d_em_splice_cols(
            current(),
            current_buf().read(buf::U_LINE_LNUM) - 1,
            0,
            string_len(old) as i32,
            string_len(current_buf().read(buf::U_LINE_PTR).cast_const()) as i32,
            1,
        );
        retired::change_bytes(current_buf().read(buf::U_LINE_LNUM), 0);
        allocation::reovim_xfree(current_buf().read(buf::U_LINE_PTR).cast());
        current_buf().write(buf::U_LINE_PTR, old);
        let col = current_buf().read(buf::U_LINE_COLNR);
        if (*cursor()).line == current_buf().read(buf::U_LINE_LNUM) {
            current_buf().write(buf::U_LINE_COLNR, (*cursor()).col);
        }
        (*cursor()).col = col;
        (*cursor()).line = current_buf().read(buf::U_LINE_LNUM);
        retired::check_cursor_col(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        );
    }
}

/// # Safety
/// Buffer save controller may create its first header; failure with positive levels retains Native abort behavior.
pub unsafe extern "C-unwind" fn reovim_undo_force_header(b: *mut c_void) -> *mut Header {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_undo_level_and_permissions() {
        assert_eq!(resolve_undo_level(no_local(), 1000), 1000);
        assert_eq!(resolve_undo_level(50, 1000), 50);
        assert_eq!(check_undo_allowed_reason(0, 1, 1, true), Some(0));
        assert_eq!(check_undo_allowed_reason(1, 1, 1, true), Some(1));
        assert_eq!(check_undo_allowed_reason(1, 0, 1, false), Some(2));
        assert_eq!(check_undo_allowed_reason(1, 0, 0, true), Some(2));
        assert_eq!(check_undo_allowed_reason(1, 0, 0, false), None);
    }

    #[test]
    fn save_bounds_and_ranges() {
        assert!(should_save_line(3, 1, 5));
        assert!(!should_save_line(3, 3, 5));
        assert!(!should_save_line(0, 1, 5));
        assert!(!should_save_line(6, 1, 5));

        assert!(validate_save_bounds(0, 2, 1));
        assert!(!validate_save_bounds(2, 2, 5));
        assert!(!validate_save_bounds(0, 7, 5));

        assert_eq!(compute_save_range(5, 0, 0, 10), (4, 6, 6));
        assert_eq!(compute_save_range(5, 0, 1, 10), (4, 5, 6));
        assert_eq!(compute_save_range(1, 10, 2, 10), (0, 11, 2));
        assert_eq!(compute_save_range(3, 2, 2, 10), (2, 5, 3));
    }

    #[test]
    fn trim_sub_tail_and_bottom() {
        assert_eq!(compute_trim_sub_tail(10, 21, 10, 15), Some(5));
        assert_eq!(compute_trim_sub_tail(10, 21, 10, 10), Some(0));
        assert_eq!(compute_trim_sub_tail(10, 21, 10, 20), None);
        assert_eq!(compute_trim_sub_tail(10, 22, 10, 15), None);

        assert_eq!(compute_undo_bottom(2, 3, 10, 12), Ok(8));
        assert_eq!(compute_undo_bottom(2, 3, 10, 5), Err(3));
    }
}
