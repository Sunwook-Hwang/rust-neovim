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
    typed_refs::{BufferRef, LiveBuffer, LiveBufferMut, LiveWindowMut, WindowIter, buf, win},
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
impl Entry {
    /// Returns the initialized line-pointer slice for this undo entry.
    pub(crate) fn lines_slice(&self) -> &[*mut u8] {
        let count = self.size.max(0) as usize;
        if count == 0 || self.lines.is_null() {
            &[]
        } else {
            // SAFETY: A live `Entry` owns `size` initialized line pointers in `lines`.
            unsafe { core::slice::from_raw_parts(self.lines, count) }
        }
    }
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

fn current() -> *mut c_void {
    memline::current_live_mut().map_or(ptr::null_mut(), |buf| buf.as_ptr())
}
fn current_buf() -> BufferRef {
    BufferRef::from_raw(current()).expect("curbuf must be live")
}
fn current_window_mut<'a>() -> Option<LiveWindowMut<'a>> {
    // SAFETY: Global index 19 yields the address of live `curwin` on the main editor thread.
    unsafe {
        let raw = *retired::global_ptr::<*mut c_void>(19);
        LiveWindowMut::from_raw(raw)
    }
}
fn state(b: *mut c_void) -> *mut Lines {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with an initialized memline `Lines` field.
    unsafe { LiveBuffer::from_raw(b) }
        .expect("buf must be live")
        .field_ptr(buf::LINES)
        .cast()
}
fn cursor() -> *mut Position {
    current_window_mut()
        .expect("curwin must be live")
        .field_ptr(win::CURSOR)
}

/// Effective `'undolevels'` for `b`: the buffer-local value, else the global one.
pub(crate) fn undo_level(b: LiveBuffer<'_>) -> i64 {
    // SAFETY: `p_ul` is the always-initialized global `'undolevels'` option.
    let global = unsafe { *global_level() };
    resolve_undo_level(b.read(buf::UNDOLEVELS), global)
}

/// # Safety
/// Native permission globals and buffer options are live; errors retain original precedence.
pub unsafe extern "C-unwind" fn reovim_undo_allowed(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and editor lock globals are initialized.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return false;
        };
        let failure = check_undo_allowed_reason(
            buf.modifiable(),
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

pub(crate) fn reovim_undo_free_entry(entry: *mut Entry, n: i32) {
    if entry.is_null() {
        return;
    }
    // SAFETY: Caller transfers ownership of `entry` with `n` initialized line pointers in `entry.lines`.
    unsafe {
        if n > 0 && !(*entry).lines.is_null() {
            let lines = core::slice::from_raw_parts((*entry).lines, n as usize);
            for &line in lines.iter().rev() {
                allocation::reovim_xfree(line.cast());
            }
        }
        allocation::reovim_xfree((*entry).lines.cast());
        allocation::reovim_xfree(entry.cast());
    }
}

fn free_header_storage(header: *mut Header, free_extmarks: bool) {
    if header.is_null() {
        return;
    }
    // SAFETY: Caller transfers exclusive ownership of `header`, its entry chain, and optional extmarks.
    unsafe {
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_undo_free_entry(entry, (*entry).size);
            entry = next;
        }
        if free_extmarks {
            allocation::reovim_xfree((*header).extmarks.items.cast());
            (*header).extmarks = Vector {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
        }
        allocation::reovim_xfree(header.cast());
    }
}

pub(crate) fn reovim_undo_free_header_data(header: *mut Header) {
    free_header_storage(header, false);
}

pub(crate) fn reovim_undo_free_entries(
    buf: &mut LiveBufferMut<'_>,
    header: *mut Header,
    reference: Option<&mut *mut Header>,
) {
    if header.is_null() {
        return;
    }
    if buf.as_ref().read(buf::U_CURHEAD).cast::<Header>() == header {
        buf.write(buf::U_CURHEAD, ptr::null_mut());
    }
    if buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>() == header {
        buf.write(buf::U_NEWHEAD, ptr::null_mut());
    }
    if let Some(reference) = reference
        && *reference == header
    {
        *reference = ptr::null_mut();
    }
    free_header_storage(header, true);
    let numhead = buf.as_ref().read(buf::U_NUMHEAD);
    buf.write(buf::U_NUMHEAD, numhead - 1);
}

pub(crate) fn reovim_undo_free_header(
    buf: &mut LiveBufferMut<'_>,
    header: *mut Header,
    mut reference: Option<&mut *mut Header>,
) {
    if header.is_null() {
        return;
    }
    // SAFETY: `header` and its links satisfy Native undo-tree invariants on `buf`.
    unsafe {
        if !(*header).alternate.pointer.is_null() {
            reovim_undo_free_branch(buf, (*header).alternate.pointer, reference.as_deref_mut());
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
    }
    reovim_undo_free_entries(buf, header, reference);
}

pub(crate) fn reovim_undo_free_branch(
    buf: &mut LiveBufferMut<'_>,
    header: *mut Header,
    mut reference: Option<&mut *mut Header>,
) {
    if header.is_null() {
        return;
    }
    if header == buf.as_ref().read(buf::U_OLDHEAD).cast::<Header>() {
        while !buf.as_ref().read(buf::U_OLDHEAD).is_null() {
            let oldest = buf.as_ref().read(buf::U_OLDHEAD).cast();
            reovim_undo_free_header(buf, oldest, reference.as_deref_mut());
        }
        return;
    }
    // SAFETY: `header` heads an owned alternate branch whose links satisfy Native undo invariants.
    unsafe {
        if !(*header).alternate_previous.pointer.is_null() {
            (*(*header).alternate_previous.pointer).alternate.pointer = ptr::null_mut();
        }
        let mut next = header;
        while !next.is_null() {
            let old = next;
            if !(*old).alternate.pointer.is_null() {
                reovim_undo_free_branch(buf, (*old).alternate.pointer, reference.as_deref_mut());
            }
            next = (*old).previous.pointer;
            reovim_undo_free_entries(buf, old, reference.as_deref_mut());
        }
    }
}

fn undo_clear(buf: &mut LiveBufferMut<'_>) {
    buf.write(buf::U_NEWHEAD, ptr::null_mut());
    buf.write(buf::U_OLDHEAD, ptr::null_mut());
    buf.write(buf::U_CURHEAD, ptr::null_mut());
    buf.write(buf::UNDO_SYNCED, true);
    buf.write(buf::U_NUMHEAD, 0);
    buf.write(buf::U_LINE_PTR, ptr::null_mut());
    buf.write(buf::U_LINE_LNUM, 0);
}

/// # Safety
/// Buffer fields are writable; owned blocks have already been freed if the tree was populated.
pub unsafe extern "C" fn reovim_undo_clear(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` whose undo allocations are already freed.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    undo_clear(&mut buf);
}

fn undo_block_free(buf: &mut LiveBufferMut<'_>) {
    while !buf.as_ref().read(buf::U_OLDHEAD).is_null() {
        let previous = buf.as_ref().read(buf::U_OLDHEAD).cast::<Header>();
        reovim_undo_free_header(buf, previous, None);
        debug_assert!(buf.as_ref().read(buf::U_OLDHEAD).cast::<Header>() != previous);
    }
    undo_clear_line(buf);
}

/// # Safety
/// Buffer exclusively owns its tree and saved U-command line; main oldest link advances after each free.
pub unsafe extern "C" fn reovim_undo_block_free(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` exclusively owning its undo tree and U-line.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    undo_block_free(&mut buf);
}

/// # Safety
/// Buffer exclusively owns all undo allocations; block freeing precedes field reset.
pub unsafe extern "C" fn reovim_undo_clear_and_free(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` exclusively owns all undo allocations.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    undo_block_free(&mut buf);
    undo_clear(&mut buf);
}

fn undo_clear_line(buf: &mut LiveBufferMut<'_>) {
    let line_ptr = buf.as_ref().read(buf::U_LINE_PTR);
    if line_ptr.is_null() {
        return;
    }
    // SAFETY: Buffer exclusively owns `U_LINE_PTR`.
    unsafe { allocation::reovim_xfree(line_ptr.cast()) };
    buf.write(buf::U_LINE_PTR, ptr::null_mut());
    buf.write(buf::U_LINE_LNUM, 0);
}

/// # Safety
/// Saved line pointer is NULL or an owned allocation; no live borrow survives freeing.
pub unsafe extern "C" fn reovim_undo_clear_line(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` whose `U_LINE_PTR` is null or owned.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    undo_clear_line(&mut buf);
}

/// # Safety
/// Buffer has a live cached line controller; returned text is newly allocated Native-owned storage.
pub unsafe extern "C-unwind" fn reovim_undo_copy_line(b: *mut c_void, line: i32) -> *mut u8 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return ptr::null_mut();
    };
    memline::ml_dup_line(&mut buf, line)
}

fn undo_save_line(buf: &mut LiveBufferMut<'_>, line: i32) {
    if !should_save_line(
        line,
        buf.as_ref().read(buf::U_LINE_LNUM),
        buf.as_ref().line_count(),
    ) {
        return;
    }
    undo_clear_line(buf);
    buf.write(buf::U_LINE_LNUM, line);
    let col = current_window_mut().map_or(0, |win| {
        if win.as_ref().read(win::BUFFER) == buf.as_ptr() {
            let cur = win.as_ref().read(win::CURSOR);
            if cur.line == line { cur.col } else { 0 }
        } else {
            0
        }
    });
    buf.write(buf::U_LINE_COLNR, col);
    let dup = memline::ml_dup_line(buf, line);
    buf.write(buf::U_LINE_PTR, dup);
}

/// # Safety
/// Buffer owns its saved U line and current window's cursor is readable.
pub unsafe extern "C-unwind" fn reovim_undo_save_line(b: *mut c_void, line: i32) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and `curwin` is initialized.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    undo_save_line(&mut buf, line);
}

fn undo_save_common(
    buf: &mut LiveBufferMut<'_>,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    force_header: bool,
) -> i32 {
    // SAFETY: `LiveBufferMut` guarantees `buf.as_ptr()` is a live `buf_T*`.
    unsafe { save::reovim_undo_save_common(buf.as_ptr(), top, bottom, new_bottom, force_header) }
}

fn undo_save(buf: &mut LiveBufferMut<'_>, top: i32, bottom: i32) -> i32 {
    if !validate_save_bounds(top, bottom, buf.as_ref().line_count()) {
        return 0;
    }
    if top + 2 == bottom {
        undo_save_line(buf, top + 1);
    }
    undo_save_common(buf, top, bottom, 0, false)
}

/// # Safety
/// Buffer ranges obey Native save bounds; common save may trigger autocommands.
pub unsafe extern "C-unwind" fn reovim_undo_save(b: *mut c_void, top: i32, bottom: i32) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and ranges obey the Native save contract.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    undo_save(&mut buf, top, bottom)
}

/// # Safety
/// Current buffer is live for the requested line range and save callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_save_current(top: i32, bottom: i32) -> i32 {
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    undo_save(&mut buf, top, bottom)
}

/// # Safety
/// Current cursor is readable and ranges obey the current buffer's save contract.
pub unsafe extern "C-unwind" fn reovim_undo_save_cursor() -> i32 {
    let line = current_window_mut()
        .map(|w| w.as_ref().read(win::CURSOR).line)
        .unwrap_or(0);
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    undo_save(&mut buf, if line > 0 { line - 1 } else { 0 }, line + 1)
}

/// # Safety
/// Current buffer and kind-specific insertion/deletion save ranges follow Native semantics.
pub unsafe extern "C-unwind" fn reovim_undo_save_range(line: i32, count: i32, kind: i32) -> i32 {
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    let (top, bottom, new_bottom) =
        compute_save_range(line, count, kind, buf.as_ref().line_count());
    undo_save_common(&mut buf, top, bottom, new_bottom, false)
}

/// Saves `count` lines starting at `line` for an in-place substitution that preserves line count
/// (`new_bottom = line + count`).
///
/// # Safety
/// Current buffer and range obey the Native undo save contract.
pub unsafe fn reovim_undo_save_sub_range(line: i32, count: i32) -> i32 {
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    undo_save_common(&mut buf, line - 1, line + count, line + count, false)
}

/// Trims unused trailing lines from the newest in-place substitution undo entry when `:s`
/// aborts early (e.g. `<C-c>` or timeout) after pre-saving a chunk via `reovim_undo_save_sub_range`.
///
/// # Safety
/// Current buffer and undo host must be live on the main editor thread.
pub unsafe fn reovim_undo_trim_sub_tail(last_modified_line: i32) {
    let Some(buf) = memline::current_live_mut() else {
        return;
    };
    let newest = buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>();
    if newest.is_null() {
        return;
    }
    // SAFETY: `newest` points to a live undo `Header` whose `entry` and line pointers are owned.
    unsafe {
        let e = (*newest).entry;
        if e.is_null() {
            return;
        }
        if let Some(new_size) =
            compute_trim_sub_tail((*e).top, (*e).bottom, (*e).size, last_modified_line)
        {
            if !(*e).lines.is_null() {
                for &line in &(*e).lines_slice()[new_size as usize..] {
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
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return ptr::null_mut();
        };
        let newest = buf.read(buf::U_NEWHEAD).cast::<Header>();
        if newest.is_null() || (*newest).entry.is_null() {
            let msg = b"E439: Undo list corrupt";
            reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
            ptr::null_mut()
        } else {
            (*newest).entry
        }
    }
}

fn undo_bottom(buf: &mut LiveBufferMut<'_>) {
    let newest = buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>();
    let line_count = buf.as_ref().line_count();
    // SAFETY: `buf` is live and owns `U_NEWHEAD` and its pending `bottom_entry`.
    unsafe {
        if reovim_undo_head_entry(buf.as_ptr()).is_null() {
            return;
        }
        let e = (*newest).bottom_entry;
        if !e.is_null() {
            match compute_undo_bottom((*e).top, (*e).size, (*e).line_count, line_count) {
                Ok(bottom) => (*e).bottom = bottom,
                Err(fallback) => {
                    let msg = b"E440: Undo line missing";
                    reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
                    (*e).bottom = fallback;
                }
            }
            (*newest).bottom_entry = ptr::null_mut();
        }
    }
    buf.write(buf::UNDO_SYNCED, true);
}

/// # Safety
/// Newest header's pending bottom entry and buffer line count obey save/sync ownership.
pub unsafe extern "C-unwind" fn reovim_undo_bottom(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with valid `U_NEWHEAD` and `bottom_entry`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    undo_bottom(&mut buf);
}

/// # Safety
/// Current buffer and undo sync globals are live; pending entry is finalized before curhead reset.
pub unsafe extern "C-unwind" fn reovim_undo_sync(force: bool) {
    let Some(mut buf) = memline::current_live_mut() else {
        return;
    };
    if buf.as_ref().read(buf::UNDO_SYNCED)
        || (!force && reovim_base::editor_globals::no_u_sync() > 0)
    {
        return;
    }
    if undo_level(buf.as_ref()) < 0 {
        buf.write(buf::UNDO_SYNCED, true);
    } else {
        undo_bottom(&mut buf);
        buf.write(buf::U_CURHEAD, ptr::null_mut());
    }
}

/// # Safety
/// Buffer/header save-number counters are initialized Native ints.
pub unsafe extern "C" fn reovim_undo_save_number(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` with valid undo header links.
    unsafe {
        let Some(mut buf) = LiveBufferMut::from_raw(b) else {
            return;
        };
        let last = buf.as_ref().read(buf::U_SAVE_NR_LAST) + 1;
        buf.write(buf::U_SAVE_NR_LAST, last);
        buf.write(buf::U_SAVE_NR_CUR, last);
        let mut header = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
        header = if !header.is_null() {
            (*header).next.pointer
        } else {
            buf.as_ref().read(buf::U_NEWHEAD).cast()
        };
        if !header.is_null() {
            (*header).save_number = last;
        }
    }
}

pub(crate) fn reovim_undo_unchanged_branch(mut header: *mut Header) {
    // SAFETY: Caller passes null or the root of a valid acyclic Native undo branch.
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
    // SAFETY: Caller passes a live `buf_T*` with an initialized undo tree.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    reovim_undo_unchanged_branch(buf.as_ref().read(buf::U_OLDHEAD).cast());
    buf.write(buf::WARNED, false);
}

/// Frees and clears each named mark's owned `additional` allocation.
pub(crate) fn clear_mark_data(marks: &mut [Mark; 26]) {
    for mark in marks.iter_mut() {
        // SAFETY: `additional` is null or an owned `xmalloc` allocation, nulled right after.
        unsafe { allocation::reovim_xfree(mark.additional.cast()) };
        mark.additional = ptr::null_mut();
    }
}

fn undo_buffer_changed(buf: LiveBuffer<'_>) -> bool {
    // SAFETY: `buf` is a live loaded `buf_T*`.
    unsafe {
        if retired::buffer_type(buf.as_ptr(), 4) {
            buf.read(buf::MODIFIED_WAS_SET)
        } else {
            !retired::bt_dontwrite(buf.as_ptr())
                && (buf.read(buf::CHANGED) != 0
                    || retired::change_format_differs(buf.as_ptr(), true))
        }
    }
}

/// # Safety
/// Buffer is loaded and its options/explicit prompt modification state are valid.
pub unsafe extern "C-unwind" fn reovim_undo_buffer_changed(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live loaded `buf_T*`.
    let Some(buf) = (unsafe { LiveBuffer::from_raw(b) }) else {
        return false;
    };
    undo_buffer_changed(buf)
}

/// # Safety
/// Buffer chain is live through option/line-state checks; links are reread after callbacks.
pub unsafe extern "C-unwind" fn reovim_undo_any_changed() -> bool {
    // SAFETY: Caller guarantees the global buffer list is live on the main editor thread.
    unsafe {
        let mut b = BufferRef::from_raw(*retired::global_ptr::<*mut c_void>(22));
        while let Some(buf) = b {
            if undo_buffer_changed(buf.as_live()) {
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
    let Some(buf) = memline::current_live_mut() else {
        return false;
    };
    undo_buffer_changed(buf.as_ref())
}

/// # Safety
/// Newest whole-buffer undo entry owns initialized line strings; cursor reset preserves first-difference semantics.
pub unsafe extern "C-unwind" fn reovim_undo_first_changed() {
    let Some(mut buf) = memline::current_live_mut() else {
        return;
    };
    let header = buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>();
    if !buf.as_ref().read(buf::U_CURHEAD).is_null() || header.is_null() {
        return;
    }
    let count = buf.as_ref().line_count();
    // SAFETY: `header` points to a live newest whole-buffer undo `Header` with owned line strings.
    unsafe {
        let e = (*header).entry;
        if (*e).top != 0 || (*e).bottom != 0 {
            return;
        }
        let saved_lines = (*e).lines_slice();
        let mut line = 1;
        while line < count && line <= (*e).size {
            let current_line = memline::ml_get_line_bytes(&mut buf, line);
            let saved_line = CStr::from_ptr(saved_lines[(line - 1) as usize].cast()).to_bytes();
            if current_line != saved_line {
                (*header).cursor = Position {
                    line,
                    col: 0,
                    extra: 0,
                };
                return;
            }
            line += 1;
        }
        if count != (*e).size {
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
    let Some(mut buf) = memline::current_live_mut() else {
        return;
    };
    let line = buf.as_ref().read(buf::U_LINE_LNUM);
    if buf.as_ref().read(buf::U_LINE_PTR).is_null() || line > buf.as_ref().line_count() {
        // SAFETY: Host beep-flush runs on the main editor thread without raw pointers.
        unsafe { crate::upcalls::reovim_upcall_l5i_buf_beep_flush() };
        return;
    }
    if undo_save_common(&mut buf, line - 1, line + 1, 0, false) == 0 {
        return;
    }
    let line = buf.as_ref().read(buf::U_LINE_LNUM);
    let saved_ptr = buf.as_ref().read(buf::U_LINE_PTR);
    let old = memline::ml_dup_line(&mut buf, line);
    // SAFETY: `curbuf`, `curwin`, and saved U-line allocation are live across host reentry.
    unsafe {
        memline::reovim_ml_replace_current(line, saved_ptr, true);
        crate::upcalls::reovim_upcall_l4d_em_splice_cols(
            buf.as_ptr(),
            line - 1,
            0,
            string_len(old) as i32,
            string_len(saved_ptr.cast_const()) as i32,
            1,
        );
        retired::change_bytes(line, 0);
        allocation::reovim_xfree(saved_ptr.cast());
    }
    buf.write(buf::U_LINE_PTR, old);
    let col = buf.as_ref().read(buf::U_LINE_COLNR);
    if let Some(mut win) = current_window_mut() {
        let mut cur = win.as_ref().read(win::CURSOR);
        if cur.line == line {
            buf.write(buf::U_LINE_COLNR, cur.col);
        }
        cur.col = col;
        cur.line = line;
        win.write(win::CURSOR, cur);
        // SAFETY: `win.as_ptr()` is live `curwin` after updating `win::CURSOR`.
        unsafe { retired::check_cursor_col(win.as_ptr()) };
    }
}

fn undo_force_header(buf: &mut LiveBufferMut<'_>) -> *mut Header {
    let mut header = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
    if header.is_null() {
        header = buf.as_ref().read(buf::U_NEWHEAD).cast();
    }
    if header.is_null() {
        undo_save_common(buf, 0, 1, 1, true);
        header = buf.as_ref().read(buf::U_CURHEAD).cast();
        if header.is_null() {
            header = buf.as_ref().read(buf::U_NEWHEAD).cast();
            if undo_level(buf.as_ref()) > 0 && header.is_null() {
                std::process::abort();
            }
        }
    }
    header
}

/// # Safety
/// Buffer save controller may create its first header; failure with positive levels retains Native abort behavior.
pub unsafe extern "C-unwind" fn reovim_undo_force_header(b: *mut c_void) -> *mut Header {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return ptr::null_mut();
    };
    undo_force_header(&mut buf)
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
        assert_eq!(compute_undo_bottom(2, 3, 10, 5), Ok(1));
        assert_eq!(compute_undo_bottom(2, 3, 10, 4), Err(3));
        assert_eq!(compute_undo_bottom(2, 3, 5, 5), Err(3));
    }
}
