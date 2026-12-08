//! Mark lookup, jump-list maintenance, and cursor context share host-owned slots.
use super::*;
use crate::value::mbyte::Position;
use core::ffi::c_char;
use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};
#[inline]
fn is_prompt_buf(b: BufferRef) -> bool {
    // SAFETY: `BufferRef` carries a live buffer pointer.
    unsafe { crate::storage::buffer::reovim_buffer_type(b.as_ptr(), 4) }
}
#[inline]
fn is_pathsep_nocolon(c: i32) -> bool {
    #[cfg(windows)]
    {
        c == b'/' as i32 || c == b'\\' as i32
    }
    #[cfg(not(windows))]
    {
        c == b'/' as i32
    }
}
pub use crate::decoration::{ApiData, ApiDict, ApiObject, ApiPair, ApiString};
pub use crate::value::abi_types::{ExtendedMark, Mark, MarkView as View};

/// RAII guard for a mark display/file name pointer that may be heap-allocated via `xmalloc`.
struct OwnedMarkName {
    ptr: *mut u8,
    owned: bool,
}
impl OwnedMarkName {
    const fn owned(ptr: *mut u8) -> Self {
        Self { ptr, owned: true }
    }
    const fn borrowed(ptr: *mut u8) -> Self {
        Self { ptr, owned: false }
    }
    const fn as_ptr(&self) -> *mut u8 {
        self.ptr
    }
}
impl Drop for OwnedMarkName {
    fn drop(&mut self) {
        if self.owned && !self.ptr.is_null() {
            // SAFETY: `self.ptr` was allocated with `xmalloc`/`duplicate` and is owned exclusively by this guard.
            unsafe {
                crate::allocation::xfree(self.ptr.cast());
            }
        }
    }
}
const MARKHOST_WIN_PCMARK: usize = 4160;
const MARKHOST_WIN_PREVMARK: usize = 4172;
const MARKHOST_WIN_TAG: usize = 9016;
const MARKHOST_WIN_TAG_LEN: usize = 10300;
const MARKHOST_WIN_TAG_IDX: usize = 10296;
const MARKHOST_BUF_NAMED: usize = 384;
const MARKHOST_BUF_LAST_CURSOR: usize = 1464;
const MARKHOST_BUF_LAST_INSERT: usize = 1504;
const MARKHOST_BUF_PROMPT: usize = 11224;
const MARKHOST_BUF_OP_START: usize = 7704;
const MARKHOST_BUF_OP_END: usize = 7728;
const MARKHOST_BUF_VISUAL_START: usize = 1424;
const MARKHOST_BUF_VISUAL_END: usize = 1436;
const MARKHOST_BUF_VISUAL_MODE: usize = 1448;
const MARKHOST_TAB_FIRSTWIN: usize = 40;
const MARKHOST_TAG_FNUM: usize = 20;
const MARKHOST_TAG_SIZE: usize = 64;
const MARKHOST_WIN_OLD_CURSOR: usize = 168;
const MARKHOST_WIN_OLD_VISUAL: usize = 180;
const MARKHOST_BUF_QF: usize = 10168;
const MARKHOST_BUF_WININFO_LEN: usize = 288;
const MARKHOST_BUF_WININFO_DATA: usize = 304;
const MARKHOST_INFO_MARK: usize = 8;
const MARKHOST_TAG_POS: usize = 8;
const MARKHOST_EX_ARG: usize = 0;
const MARKHOST_EX_FORCE: usize = 76;
const MAXCOL: i32 = 0x7fffffff;
#[path = "marks_retired.rs"]
pub mod retired;
#[path = "edit_upcall_exports.rs"]
pub mod upcall_exports;

use crate::cursor::field;
use crate::cursor::load;
fn less(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn same(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
fn empty_mark(timestamp: u64) -> Mark {
    Mark {
        position: Position {
            line: 0,
            col: 0,
            extra: 0,
        },
        number: 0,
        timestamp,
        view: View {
            top_offset: MAXCOL,
            skipcol: 0,
        },
        additional: ptr::null_mut(),
    }
}
pub fn reovim_free_fmark(m: Mark) {
    // SAFETY: `m.additional` is null or owned heap memory allocated by Neovim.
    unsafe {
        crate::allocation::xfree(m.additional);
    }
}
use reovim_free_fmark as free_mark;

pub fn reovim_free_xfmark(m: ExtendedMark) {
    // SAFETY: `m.name` is null or owned heap memory allocated by Neovim.
    unsafe {
        crate::allocation::xfree(m.name.cast());
    }
    free_mark(m.mark);
}
use reovim_free_xfmark as free_extended;

pub fn reovim_clear_fmark(m: &mut Mark, time: u64) {
    let old = core::mem::replace(m, empty_mark(time));
    free_mark(old);
}
use reovim_clear_fmark as clear_mark;

fn set_mark(m: &mut Mark, p: Position, num: i32, view: View) {
    // SAFETY: Single-threaded editor runtime; `reovim_os_time` is always valid.
    let timestamp = unsafe { crate::os_time::reovim_os_time() };
    *m = Mark {
        position: p,
        number: num,
        timestamp,
        view,
        additional: ptr::null_mut(),
    };
}
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_pos_to_mark(b: *mut c_void, m: *mut Mark, p: Position) -> *mut Mark {
    unsafe {
        let target = if m.is_null() { host::scratch_mark() } else { m };
        (*target).number = load(b, buf::NUMBER.offset());
        (*target).position = p;
        target
    }
}
use reovim_pos_to_mark as pos_to_mark;
fn api_string(s: &[u8]) -> ApiString {
    ApiString {
        data: s.as_ptr().cast_mut().cast(),
        size: s.len(),
    }
}
fn do_markset_autocmd(c: i8, pos: Position, b: BufferRef) {
    // SAFETY: `BufferRef` guarantees `b` is a live `buf_T` on the main editor thread.
    unsafe {
        if !crate::autocmd::dispatch::reovim_autocmd_has_event(82) {
            return;
        }
        let mut name = [c as u8, 0];
        let mut data = [
            ApiPair {
                key: api_string(b"name"),
                value: ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: ApiString {
                            data: name.as_mut_ptr().cast(),
                            size: 1,
                        },
                    },
                },
            },
            ApiPair {
                key: api_string(b"line"),
                value: ApiObject {
                    kind: 2,
                    data: ApiData {
                        integer: i64::from(pos.line),
                    },
                },
            },
            ApiPair {
                key: api_string(b"col"),
                value: ApiObject {
                    kind: 2,
                    data: ApiData {
                        integer: i64::from(pos.col),
                    },
                },
            },
        ];
        let mut obj = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: 3,
                    capacity: 3,
                    items: data.as_mut_ptr(),
                },
            },
        };
        crate::autocmd::context::reovim_autocmd_defer(
            82,
            name.as_mut_ptr(),
            ptr::null_mut(),
            -3,
            b.as_ptr(),
            ptr::null_mut(),
            (&raw mut obj).cast(),
        );
    }
}
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_setmark_pos(c: i32, p: *mut Position, num: i32, view: *mut View) -> i32 {
    unsafe {
        let view = if view.is_null() {
            View {
                top_offset: MAXCOL,
                skipcol: 0,
            }
        } else {
            *view
        };
        if c < 0 {
            return 0;
        }
        let w = *host::current_win();
        if c == i32::from(b'\'') || c == i32::from(b'`') {
            if p == field::<Position>(w, win::CURSOR.offset()) {
                setpcmark();
                *field::<Position>(w, MARKHOST_WIN_PREVMARK) = load(w, MARKHOST_WIN_PCMARK);
            } else {
                *field::<Position>(w, MARKHOST_WIN_PCMARK) = *p;
            }
            return 1;
        }
        let b = crate::value::window::reovim_buflist_findnr(num);
        if b.is_null() {
            return 0;
        }
        match c {
            34 => {
                let m = field::<Mark>(b, MARKHOST_BUF_LAST_CURSOR);
                free_mark(*m);
                set_mark(&mut *m, *p, load(b, buf::NUMBER.offset()), view);
            }
            91 => *field::<Position>(b, MARKHOST_BUF_OP_START) = *p,
            93 => *field::<Position>(b, MARKHOST_BUF_OP_END) = *p,
            60 | 62 => {
                *field::<Position>(
                    b,
                    if c == 60 {
                        MARKHOST_BUF_VISUAL_START
                    } else {
                        MARKHOST_BUF_VISUAL_END
                    },
                ) = *p;
                if load::<i32>(b, MARKHOST_BUF_VISUAL_MODE) == 0 {
                    *field::<i32>(b, MARKHOST_BUF_VISUAL_MODE) = i32::from(b'v');
                }
            }
            58 if is_prompt_buf(BufferRef::from_raw_unchecked(b)) => {
                let m = field::<Mark>(b, MARKHOST_BUF_PROMPT);
                free_mark(*m);
                set_mark(&mut *m, *p, load(b, buf::NUMBER.offset()), view);
                return 1;
            }
            97..=122 => {
                let m = field::<Mark>(b, MARKHOST_BUF_NAMED).add((c - 97) as usize);
                free_mark(*m);
                set_mark(&mut *m, *p, num, view);
            }
            65..=90 | 48..=57 => {
                let index = if c <= 57 { c - 48 + 26 } else { c - 65 };
                let m = host::global_marks().add(index as usize);
                free_extended(*m);
                (*m).name = ptr::null_mut();
                set_mark(&mut (*m).mark, *p, num, view);
            }
            _ => return 0,
        }
        do_markset_autocmd(c as i8, *p, BufferRef::from_raw_unchecked(b));
        1
    }
}
use reovim_setmark_pos as setmark_pos;
/// Removes all jumplist entries for buffer `num` in place, adjusting `len` and `idx`
/// and invoking `on_drop` on each removed entry.
fn jumplist_forget_file_slice(
    items: &mut [ExtendedMark],
    len: &mut i32,
    idx: &mut i32,
    num: i32,
    mut on_drop: impl FnMut(ExtendedMark),
) {
    let mut cur_len = (*len).max(0) as usize;
    for i in (0..cur_len).rev() {
        if items[i].mark.number == num {
            on_drop(items[i]);
            if *idx > i as i32 {
                *idx -= 1;
            }
            cur_len -= 1;
            items.copy_within(i + 1..cur_len + 1, i);
        }
    }
    *len = cur_len as i32;
}

/// Removes matching fixed-size tagstack entries from `buf` in place, adjusting `len` and `idx`.
fn tagstack_forget_file_bytes(
    buf: &mut [u8],
    entry_size: usize,
    len: &mut i32,
    idx: &mut i32,
    mut is_match: impl FnMut(&[u8]) -> bool,
    mut on_drop: impl FnMut(&mut [u8]),
) {
    let mut cur_len = (*len).max(0) as usize;
    for i in (0..cur_len).rev() {
        let start = i * entry_size;
        let end = start + entry_size;
        if is_match(&buf[start..end]) {
            on_drop(&mut buf[start..end]);
            if *idx > i as i32 {
                *idx -= 1;
            }
            cur_len -= 1;
            let tail_end = (cur_len + 1) * entry_size;
            buf.copy_within(end..tail_end, start);
        }
    }
    *len = cur_len as i32;
}

/// Reserves and returns the slot index for a new jumplist entry in the 100-slot ring,
/// truncating forward entries in stack mode (`jumpoptions=stack`) and evicting slot 0 when full.
fn jumplist_push_slot(
    items: &mut [ExtendedMark; 100],
    len: &mut i32,
    idx: &mut i32,
    stack_mode: bool,
    mut on_evict: impl FnMut(ExtendedMark),
) -> usize {
    if stack_mode && *idx < *len - 1 {
        *len = *idx + 1;
    }
    *len += 1;
    if *len > 100 {
        *len = 100;
        on_evict(items[0]);
        items.copy_within(1..100, 0);
    }
    *idx = *len;
    (*len - 1) as usize
}

/// Steps the changelist index by `count` within `0..len`, returning `None` if empty or
/// already clamped at the target boundary.
fn changelist_step(idx: i32, len: i32, count: i32) -> Option<i32> {
    if len <= 0 {
        return None;
    }
    let target = idx.wrapping_add(count);
    if target < 0 {
        if idx == 0 { None } else { Some(0) }
    } else if target >= len {
        if idx == len - 1 { None } else { Some(len - 1) }
    } else {
        Some(target)
    }
}

/// Compacts a jumplist slice in place by deduplicating `(number, line)` entries (respecting
/// `stack_mode`), remapping `idx`, and invoking `on_free` with the dropped entry's `name`.
fn compact_jumplist_slice(
    items: &mut [ExtendedMark],
    len: &mut i32,
    idx: &mut i32,
    stack_mode: bool,
    mut on_free: impl FnMut(*mut u8),
) {
    let cur_len = (*len).max(0) as usize;
    let mut to = 0usize;
    for from in 0..cur_len {
        if *idx == from as i32 {
            *idx = to as i32;
        }
        let num = items[from].mark.number;
        let line = items[from].mark.position.line;
        let dup_pos = if num != 0 {
            items[from + 1..cur_len]
                .iter()
                .position(|next| next.mark.number == num && next.mark.position.line == line)
                .map(|rel| from + 1 + rel)
        } else {
            None
        };
        let mustfree = dup_pos.is_some_and(|i| i == from + 1 || !stack_mode);
        if mustfree {
            on_free(items[from].name);
        } else {
            if to != from {
                items[to] = items[from];
            }
            to += 1;
        }
    }
    if *idx == cur_len as i32 {
        *idx = to as i32;
    }
    *len = to as i32;
}

/// Returns true when `cleanup_jumplist` should drop the trailing entry because it matches
/// the current buffer and cursor line while `idx == len`.
fn should_drop_trailing_jumplist_entry(
    items: &[ExtendedMark],
    len: i32,
    idx: i32,
    cur_buf_num: i32,
    cur_line: i32,
) -> bool {
    if len <= 0 || idx != len {
        return false;
    }
    let last = &items[(len - 1) as usize];
    last.mark.number == cur_buf_num && last.mark.position.line == cur_line
}

pub fn reovim_mark_jumplist_forget_file(w: WindowRef, num: i32) {
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let items_ptr = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST)
            .cast::<ExtendedMark>();
        let len = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN);
        let idx = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_IDX);
        let cur_len = (*len).max(0) as usize;
        if cur_len > 0 {
            let items = core::slice::from_raw_parts_mut(items_ptr, cur_len);
            jumplist_forget_file_slice(items, &mut *len, &mut *idx, num, free_extended);
        }
    }
}
use reovim_mark_jumplist_forget_file as mark_jumplist_forget_file;
pub fn reovim_mark_forget_file(w: WindowRef, num: i32) {
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        mark_jumplist_forget_file(WindowRef::from_raw_unchecked(w), num);
        let items_ptr = field::<u8>(w, MARKHOST_WIN_TAG);
        let len = field::<i32>(w, MARKHOST_WIN_TAG_LEN);
        let idx = field::<i32>(w, MARKHOST_WIN_TAG_IDX);
        let cur_len = (*len).max(0) as usize;
        if cur_len > 0 {
            let buf = core::slice::from_raw_parts_mut(items_ptr, cur_len * MARKHOST_TAG_SIZE);
            tagstack_forget_file_bytes(
                buf,
                MARKHOST_TAG_SIZE,
                &mut *len,
                &mut *idx,
                |entry| {
                    let fnum_bytes: [u8; 4] = entry[MARKHOST_TAG_FNUM..MARKHOST_TAG_FNUM + 4]
                        .try_into()
                        .unwrap();
                    i32::from_ne_bytes(fnum_bytes) == num
                },
                |entry| {
                    crate::upcalls_features::reovim_upcall_feat_tag_tagstack_clear_entry(
                        entry.as_mut_ptr().cast(),
                    );
                },
            );
        }
    }
}
use reovim_mark_forget_file as mark_forget_file;
pub fn reovim_setpcmark() {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        if reovim_base::editor_globals::global_busy() != 0
            || reovim_base::editor_globals::listcmd_busy()
            || *host::command_flags() & 0x400 != 0
        {
            return;
        }
        let w = *host::current_win();
        *field::<Position>(w, MARKHOST_WIN_PREVMARK) = load(w, MARKHOST_WIN_PCMARK);
        *field::<Position>(w, MARKHOST_WIN_PCMARK) = load(w, win::CURSOR.offset());
        let p = field::<Position>(w, MARKHOST_WIN_PCMARK);
        if (*p).line == 0 {
            (*p).line = 1;
        }
        let len = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN);
        let idx = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_IDX);
        let items = &mut *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST)
            .cast::<[ExtendedMark; 100]>();
        let slot = jumplist_push_slot(
            items,
            &mut *len,
            &mut *idx,
            *host::jump_flags() & 1 != 0,
            free_extended,
        );
        let view = View {
            top_offset: (*p).line - load::<i32>(w, win::TOPLINE.offset()),
            skipcol: load(w, win::SKIPCOL.offset()),
        };
        items[slot].name = ptr::null_mut();
        set_mark(
            &mut items[slot].mark,
            *p,
            load(*host::current_buf(), buf::NUMBER.offset()),
            view,
        );
    }
}
use reovim_setpcmark as setpcmark;
pub fn reovim_checkpcmark() {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        let w = *host::current_win();
        let prev = field::<Position>(w, MARKHOST_WIN_PREVMARK);
        let p = field::<Position>(w, MARKHOST_WIN_PCMARK);
        if (*prev).line != 0 && (same(*p, load(w, win::CURSOR.offset())) || (*p).line == 0) {
            *p = *prev;
        }
        (*prev).line = 0;
    }
}
use reovim_checkpcmark as checkpcmark;
pub fn reovim_get_changelist(b: BufferRef, w: WindowRef, count: i32) -> *mut Mark {
    let b = b.as_ptr();
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let len = load::<i32>(b, buf::CHANGE_COUNT.offset());
        let idx = field::<i32>(w, win::CHANGELIST_INDEX.offset());
        let Some(new) = changelist_step(*idx, len, count) else {
            return ptr::null_mut();
        };
        *idx = new;
        let m = field::<Mark>(b, buf::CHANGE_MARKS.offset()).add(new as usize);
        (*m).number = load(*host::current_buf(), buf::NUMBER.offset());
        m
    }
}
use reovim_get_changelist as get_changelist;
pub fn reovim_cleanup_jumplist(w: WindowRef, loadfiles: bool) {
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let items_ptr = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST)
            .cast::<ExtendedMark>();
        let len = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN);
        let idx = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_IDX);
        let cur_len = (*len).max(0) as usize;
        if cur_len == 0 {
            return;
        }
        if loadfiles {
            for i in 0..cur_len {
                let m = items_ptr.add(i);
                if (*m).mark.number == 0 && (*m).mark.position.line != 0 {
                    fname2fnum(&mut *m);
                }
            }
        }
        let items = core::slice::from_raw_parts_mut(items_ptr, cur_len);
        compact_jumplist_slice(
            items,
            &mut *len,
            &mut *idx,
            *host::jump_flags() & 1 != 0,
            |name| crate::allocation::xfree(name.cast()),
        );
        if loadfiles
            && should_drop_trailing_jumplist_entry(
                items,
                *len,
                *idx,
                load::<i32>(*host::current_buf(), buf::NUMBER.offset()),
                load::<Position>(w, win::CURSOR.offset()).line,
            )
        {
            crate::allocation::xfree(items[(*len - 1) as usize].name.cast());
            *len -= 1;
            *idx -= 1;
        }
    }
}
use reovim_cleanup_jumplist as cleanup_jumplist;
pub fn reovim_get_jumplist(w: WindowRef, mut count: i32) -> *mut Mark {
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        cleanup_jumplist(WindowRef::from_raw_unchecked(w), true);
        let len = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN);
        let idx = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_IDX);
        if *len == 0 {
            return ptr::null_mut();
        }
        loop {
            if (*idx).wrapping_add(count) < 0 || (*idx).wrapping_add(count) >= *len {
                return ptr::null_mut();
            }
            if *idx == *len {
                setpcmark();
                *idx -= 1;
                if (*idx).wrapping_add(count) < 0 {
                    return ptr::null_mut();
                }
            }
            *idx += count;
            let m = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::JUMPLIST)
                .cast::<ExtendedMark>()
                .add(*idx as usize);
            if (*m).mark.number == 0 {
                fname2fnum(&mut *m);
            }
            if (*m).mark.number != load::<i32>(*host::current_buf(), buf::NUMBER.offset())
                && crate::value::window::reovim_buflist_findnr((*m).mark.number).is_null()
            {
                count += if count < 0 { -1 } else { 1 };
                continue;
            }
            return &raw mut (*m).mark;
        }
    }
}
use reovim_get_jumplist as get_jumplist;
/// Pure Safe Rust selection of the `<` or `>` visual mark position, including linewise `'V'` col clamping.
fn select_visual_mark_position(
    start: Position,
    end: Position,
    visual_mode: i32,
    is_start_mark: bool,
) -> Position {
    let mut p = if (is_start_mark == less(start, end) || end.line == 0) && start.line != 0 {
        start
    } else {
        end
    };
    if visual_mode == i32::from(b'V') {
        p.col = if is_start_mark { 0 } else { MAXCOL };
        p.extra = 0;
    }
    p
}

pub fn reovim_mark_get_global(resolve: bool, name: i32) -> *mut ExtendedMark {
    // SAFETY: Single-threaded editor runtime; global marks table is initialized and index is clamped.
    unsafe {
        let index = u8::try_from(name)
            .ok()
            .and_then(global_mark_index)
            .unwrap_or(0);
        let m = host::global_marks().add(index);
        if resolve && (*m).mark.number == 0 {
            fname2fnum(&mut *m);
        }
        m
    }
}
use reovim_mark_get_global as mark_get_global;
pub fn reovim_mark_get_visual(b: BufferRef, name: i32) -> *mut Mark {
    let b = b.as_ptr();
    // SAFETY: Caller passes a valid buffer pointer.
    unsafe {
        if name != i32::from(b'<') && name != i32::from(b'>') {
            return ptr::null_mut();
        }
        let start = load::<Position>(b, MARKHOST_BUF_VISUAL_START);
        let end = load::<Position>(b, MARKHOST_BUF_VISUAL_END);
        let visual_mode = load::<i32>(b, MARKHOST_BUF_VISUAL_MODE);
        let p = select_visual_mark_position(start, end, visual_mode, name == i32::from(b'<'));
        pos_to_mark(b, ptr::null_mut(), p)
    }
}
use reovim_mark_get_visual as mark_get_visual;
pub fn reovim_mark_get_motion(b: BufferRef, w: WindowRef, name: i32) -> *mut Mark {
    let b = b.as_ptr();
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let current = *host::current_win();
        let saved = load::<Position>(current, win::CURSOR.offset());
        let busy = reovim_base::editor_globals::listcmd_busy();
        reovim_base::editor_globals::set_listcmd_busy(true);
        let found = match name {
            123 | 125 => {
                let mut inclusive = false;
                crate::value::textobject_retired::findpar(
                    &raw mut inclusive,
                    if name == 125 { 1 } else { -1 },
                    1,
                    0,
                    false,
                )
            }
            40 | 41 => {
                crate::value::textobject_retired::findsent(if name == 41 { 1 } else { -1 }, 1) != 0
            }
            _ => false,
        };
        let m = if found {
            pos_to_mark(b, ptr::null_mut(), load(w, win::CURSOR.offset()))
        } else {
            ptr::null_mut()
        };
        *field::<Position>(*host::current_win(), win::CURSOR.offset()) = saved;
        reovim_base::editor_globals::set_listcmd_busy(busy);
        m
    }
}
use reovim_mark_get_motion as mark_get_motion;
pub fn reovim_mark_get_local(b: BufferRef, w: WindowRef, name: i32) -> *mut Mark {
    let b = b.as_ptr();
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let m = match name {
            97..=122 => field::<Mark>(b, MARKHOST_BUF_NAMED).add((name - 97) as usize),
            91 | 93 => pos_to_mark(
                b,
                ptr::null_mut(),
                load(
                    b,
                    if name == 91 {
                        MARKHOST_BUF_OP_START
                    } else {
                        MARKHOST_BUF_OP_END
                    },
                ),
            ),
            60 | 62 => mark_get_visual(BufferRef::from_raw_unchecked(b), name),
            39 | 96 => pos_to_mark(
                *host::current_buf(),
                ptr::null_mut(),
                load(w, MARKHOST_WIN_PCMARK),
            ),
            34 => field(b, MARKHOST_BUF_LAST_CURSOR),
            94 => field(b, MARKHOST_BUF_LAST_INSERT),
            46 => field(b, buf::LAST_CHANGE.offset()),
            58 if is_prompt_buf(BufferRef::from_raw_unchecked(b)) => field(b, MARKHOST_BUF_PROMPT),
            _ => mark_get_motion(
                BufferRef::from_raw_unchecked(b),
                WindowRef::from_raw_unchecked(w),
                name,
            ),
        };
        if !m.is_null() {
            (*m).number = load(b, buf::NUMBER.offset());
        }
        m
    }
}
use reovim_mark_get_local as mark_get_local;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_get(
    b: *mut c_void,
    w: *mut c_void,
    out: *mut Mark,
    flags: i32,
    name: i32,
) -> *mut Mark {
    unsafe {
        let m = if (65..=90).contains(&name) || (48..=57).contains(&name) {
            let x = mark_get_global(flags != 2, name);
            if flags == 0 && (*x).mark.number != load::<i32>(b, buf::NUMBER.offset()) {
                return pos_to_mark(
                    b,
                    ptr::null_mut(),
                    Position {
                        line: 0,
                        col: 0,
                        extra: 0,
                    },
                );
            }
            &raw mut (*x).mark
        } else if name > 0 && name < 126 {
            mark_get_local(
                BufferRef::from_raw_unchecked(b),
                WindowRef::from_raw_unchecked(w),
                name,
            )
        } else {
            ptr::null_mut()
        };
        if !out.is_null() && !m.is_null() {
            ptr::copy(m, out, 1);
            out
        } else {
            m
        }
    }
}
use reovim_mark_get as mark_get;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkCheckError {
    Invalid,
    NotSet,
    PastEnd,
}

impl MarkCheckError {
    const fn as_cstr(self) -> &'static core::ffi::CStr {
        match self {
            Self::Invalid => c"E78: Unknown mark",
            Self::NotSet => c"E20: Mark not set",
            Self::PastEnd => c"E19: Mark has invalid line number",
        }
    }

    const fn as_ptr(self) -> *const u8 {
        self.as_cstr().as_ptr().cast()
    }
}

fn validate_mark_position(
    mark: Option<(i32, i32)>,
    cur_fnum: i32,
    cur_line_count: Option<i32>,
) -> Result<(), Option<MarkCheckError>> {
    let Some((line, fnum)) = mark else {
        return Err(Some(MarkCheckError::Invalid));
    };
    if line <= 0 {
        return Err((line == 0).then_some(MarkCheckError::NotSet));
    }
    if fnum == cur_fnum && cur_line_count.is_some_and(|max| line > max) {
        return Err(Some(MarkCheckError::PastEnd));
    }
    Ok(())
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_check_line_bounds(
    b: *mut c_void,
    m: *mut Mark,
    error: *mut *const u8,
) -> bool {
    // SAFETY: Caller upholds the `reovim_mark_check_line_bounds` C-ABI contract.
    unsafe {
        if !b.is_null() && (*m).position.line > BufferRef::from_raw_unchecked(b).read(buf::LINES) {
            *error = MarkCheckError::PastEnd.as_ptr();
            return false;
        }
        true
    }
}
use reovim_mark_check_line_bounds as check_bounds;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_check(m: *mut Mark, error: *mut *const u8) -> bool {
    // SAFETY: Caller upholds the `reovim_mark_check` C-ABI contract and `curbuf` is initialized.
    unsafe {
        let curbuf = *host::current_buf();
        let cur_fnum = load::<i32>(curbuf, buf::NUMBER.offset());
        let cur_lines =
            (!curbuf.is_null()).then(|| BufferRef::from_raw_unchecked(curbuf).read(buf::LINES));
        let mark = (!m.is_null()).then(|| ((*m).position.line, (*m).number));
        match validate_mark_position(mark, cur_fnum, cur_lines) {
            Ok(()) => true,
            Err(Some(code)) => {
                *error = code.as_ptr();
                false
            }
            Err(None) => false,
        }
    }
}
use reovim_mark_check as mark_check;
fn switch_to_mark_buf(m: &Mark, pcmark: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and buffer list are live.
    unsafe {
        if m.number != load::<i32>(*host::current_buf(), buf::NUMBER.offset()) {
            if crate::value::window::reovim_buflist_getfile(
                m.number,
                m.position.line,
                i32::from(pcmark),
                0,
            ) == 1
            {
                4
            } else {
                2
            }
        } else {
            0
        }
    }
}
pub fn reovim_mark_view_restore(m: Option<&Mark>) {
    let m: *const Mark = m.map_or(ptr::null(), core::ptr::from_ref);
    // SAFETY: `m` is null or a valid `&Mark`; current window globals are live.
    unsafe {
        if !m.is_null() && (*m).view.top_offset >= 0 {
            let top = (*m).position.line - (*m).view.top_offset;
            if top >= 1 {
                host::topline(*host::current_win(), top);
                let skip = if (*m).view.skipcol > 0
                    && !crate::fold::reovim_fold_has(
                        *host::current_win(),
                        top,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    )
                    && (*m).view.skipcol < host::tabsize(*host::current_win(), top)
                {
                    (*m).view.skipcol
                } else {
                    0
                };
                *field::<i32>(*host::current_win(), win::SKIPCOL.offset()) = skip;
            }
        }
    }
}
use reovim_mark_view_restore as mark_view_restore;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_move_to(mut m: *mut Mark, flags: i32) -> i32 {
    unsafe {
        let mut error = ptr::null();
        if !mark_check(m, &mut error) {
            if !error.is_null() {
                (crate::value::typval_retired::reovim_value_message)(error);
            }
            return 2;
        }
        let mut result = 1;
        let mut moved_copy: Mark;
        if (*m).number != load::<i32>(*host::current_buf(), buf::NUMBER.offset()) {
            moved_copy = *m;
            m = &raw mut moved_copy;
            result |= switch_to_mark_buf(&*m, flags & 16 == 0);
            if result & 2 != 0 {
                return result;
            }
            if !check_bounds(*host::current_buf(), m, &mut error) {
                if !error.is_null() {
                    (crate::value::typval_retired::reovim_value_message)(error);
                }
                return result | 2;
            }
        } else if flags & 2 != 0 {
            setpcmark();
        }
        let prev = load::<Position>(*host::current_win(), win::CURSOR.offset());
        let pos = (*m).position;
        *field::<Position>(*host::current_win(), win::CURSOR.offset()) = pos;
        if flags & 1 != 0 {
            crate::input::edit::motion::reovim_beginline(5);
        }
        if prev.line != pos.line {
            result |= 16 | 32;
        }
        if prev.col != pos.col {
            result |= 8 | 32;
        }
        if flags & 8 != 0 {
            mark_view_restore(m.as_ref());
        }
        if result & (4 | 32) != 0 {
            crate::cursor::reovim_check_cursor_lnum(*host::current_win());
            crate::cursor::reovim_check_cursor_col(*host::current_win());
        }
        result
    }
}
use reovim_mark_move_to as mark_move_to;
/// Pure Safe Rust search over named buffer marks (`a..=z`) for the closest mark after (`dir == 1`)
/// or before (`dir != 1`) `start`.
fn find_next_mark(marks: &[Mark], start: Position, dir: i32, begin: bool) -> Option<usize> {
    let mut pos = start;
    if begin {
        pos.col = match dir {
            -1 => 0,
            1 => MAXCOL,
            _ => pos.col,
        };
    }
    let mut best: Option<(usize, Position)> = None;
    for (idx, m) in marks.iter().enumerate() {
        if m.position.line <= 0 {
            continue;
        }
        let take = if dir == 1 {
            best.is_none_or(|(_, best_pos)| less(m.position, best_pos)) && less(pos, m.position)
        } else {
            best.is_none_or(|(_, best_pos)| less(best_pos, m.position)) && less(m.position, pos)
        };
        if take {
            best = Some((idx, m.position));
        }
    }
    best.map(|(idx, _)| idx)
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_getnextmark(start: *mut Position, dir: i32, begin: i32) -> *mut Mark {
    // SAFETY: Caller passes a valid `start` pointer and `curbuf` has 26 named marks.
    unsafe {
        let marks_ptr = field::<Mark>(*host::current_buf(), MARKHOST_BUF_NAMED);
        let marks = core::slice::from_raw_parts(marks_ptr, 26);
        match find_next_mark(marks, *start, dir, begin != 0) {
            Some(idx) => marks_ptr.add(idx),
            None => ptr::null_mut(),
        }
    }
}
use reovim_getnextmark as getnextmark;
fn fmarks_check_one(m: &mut ExtendedMark, name: &core::ffi::CStr, b: BufferRef) {
    // SAFETY: `BufferRef` guarantees `b` is a live `buf_T`, and `name` is NUL-terminated.
    unsafe {
        if m.mark.number == 0
            && !m.name.is_null()
            && crate::paths::retired::entry_path_fnamecmp(name.as_ptr().cast(), m.name) == 0
        {
            m.mark.number = load(b.as_ptr(), buf::NUMBER.offset());
            crate::allocation::xfree(m.name.cast());
            m.name = ptr::null_mut();
        }
    }
}
pub fn reovim_fmarks_check_names(b: BufferRef) {
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let name = load::<*mut u8>(b.as_ptr(), buf::FULL_NAME.offset());
        if name.is_null() {
            return;
        }
        let name_cstr = core::ffi::CStr::from_ptr(name.cast());
        for i in 0..36 {
            fmarks_check_one(&mut *host::global_marks().add(i), name_cstr, b);
        }
        let mut w = *host::first_win();
        while !w.is_null() {
            let items = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::JUMPLIST)
                .cast::<ExtendedMark>();
            for i in 0..reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
            {
                fmarks_check_one(&mut *items.add(i as usize), name_cstr, b);
            }
            w = load(w, win::NEXT.offset());
        }
    }
}
use reovim_fmarks_check_names as fmarks_check_names;
pub fn reovim_clrallmarks(b: BufferRef, time: u64) {
    let b = b.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        for i in 0..26 {
            clear_mark(&mut *field::<Mark>(b, MARKHOST_BUF_NAMED).add(i), time);
        }
        clear_mark(&mut *field(b, MARKHOST_BUF_LAST_CURSOR), time);
        (*field::<Mark>(b, MARKHOST_BUF_LAST_CURSOR)).position.line = 1;
        clear_mark(&mut *field(b, MARKHOST_BUF_LAST_INSERT), time);
        clear_mark(&mut *field(b, buf::LAST_CHANGE.offset()), time);
        (*field::<Position>(b, MARKHOST_BUF_OP_START)).line = 0;
        (*field::<Position>(b, MARKHOST_BUF_OP_END)).line = 0;
        for i in 0..load::<i32>(b, buf::CHANGE_COUNT.offset()) {
            clear_mark(
                &mut *field::<Mark>(b, buf::CHANGE_MARKS.offset()).add(i as usize),
                time,
            );
        }
        *field::<i32>(b, buf::CHANGE_COUNT.offset()) = 0;
    }
}
use reovim_clrallmarks as clrallmarks;
pub fn reovim_copy_jumplist(from: WindowRef, to: WindowRef) {
    let from = from.as_ptr();
    let to = to.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let source = reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
            .field(reovim_state::typed_refs::win::JUMPLIST)
            .cast::<ExtendedMark>();
        let target = reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .field(reovim_state::typed_refs::win::JUMPLIST)
            .cast::<ExtendedMark>();
        for i in 0..reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
            .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
        {
            let src = source.add(i as usize);
            let dest = target.add(i as usize);
            ptr::copy_nonoverlapping(src, dest, 1);
            if !(*src).name.is_null() {
                (*dest).name = duplicate((*src).name, garray::string_len((*src).name));
            }
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
                .read(reovim_state::typed_refs::win::JUMPLIST_LEN);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)
            .field(reovim_state::typed_refs::win::JUMPLIST_IDX) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(from)
                .read(reovim_state::typed_refs::win::JUMPLIST_IDX);
    }
}
use reovim_copy_jumplist as copy_jumplist;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_jumplist_iter(
    iter: *const c_void,
    w: *mut c_void,
    out: *mut ExtendedMark,
) -> *const c_void {
    unsafe {
        let len = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::JUMPLIST_LEN);
        if iter.is_null() && len == 0 {
            *out = ExtendedMark {
                mark: empty_mark(0),
                name: ptr::null_mut(),
            };
            return ptr::null();
        }
        let items = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST)
            .cast::<ExtendedMark>();
        let m = if iter.is_null() {
            items.cast_const()
        } else {
            iter.cast::<ExtendedMark>()
        };
        ptr::copy_nonoverlapping(m, out, 1);
        if m == items.add((len - 1) as usize) {
            ptr::null()
        } else {
            m.add(1).cast()
        }
    }
}
use reovim_mark_jumplist_iter as mark_jumplist_iter;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_global_iter(
    iter: *const c_void,
    name: *mut c_char,
    out: *mut ExtendedMark,
) -> *const c_void {
    unsafe {
        *name = 0;
        let mut index = if iter.is_null() {
            0
        } else {
            iter.cast::<ExtendedMark>()
                .offset_from(host::global_marks()) as usize
        };
        while index < 36 && (*host::global_marks().add(index)).mark.position.line == 0 {
            index += 1;
        }
        if index == 36 {
            return ptr::null();
        }
        *name = if index < 26 {
            (b'A' + index as u8) as c_char
        } else {
            (b'0' + (index - 26) as u8) as c_char
        };
        ptr::copy_nonoverlapping(host::global_marks().add(index), out, 1);
        index += 1;
        while index < 36 {
            if (*host::global_marks().add(index)).mark.position.line != 0 {
                return host::global_marks().add(index).cast();
            }
            index += 1;
        }
        ptr::null()
    }
}
use reovim_mark_global_iter as mark_global_iter;
fn next_buffer_mark(b: BufferRef, name: &mut c_char) -> *const Mark {
    let b = b.as_ptr();
    // SAFETY: `b` is a live `BufferRef`; mark table offsets are pinned `buf_T` fields.
    unsafe {
        let offset = match *name as u8 {
            0 => {
                *name = b'"' as c_char;
                MARKHOST_BUF_LAST_CURSOR
            }
            b'"' => {
                *name = b'^' as c_char;
                MARKHOST_BUF_LAST_INSERT
            }
            b'^' => {
                *name = b'.' as c_char;
                buf::LAST_CHANGE.offset()
            }
            b'.' => {
                *name = b'a' as c_char;
                return field::<Mark>(b, MARKHOST_BUF_NAMED);
            }
            b'z' => return ptr::null(),
            _ => {
                *name += 1;
                return field::<Mark>(b, MARKHOST_BUF_NAMED).add((*name as u8 - b'a') as usize);
            }
        };
        field(b, offset)
    }
}
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_buffer_iter(
    iter: *const c_void,
    b: *mut c_void,
    name: *mut c_char,
    out: *mut Mark,
) -> *const c_void {
    unsafe {
        *name = 0;
        let mut current = if iter.is_null() {
            0
        } else if iter
            == field::<Mark>(b, MARKHOST_BUF_LAST_CURSOR)
                .cast_const()
                .cast()
        {
            b'"' as c_char
        } else if iter
            == field::<Mark>(b, MARKHOST_BUF_LAST_INSERT)
                .cast_const()
                .cast()
        {
            b'^' as c_char
        } else if iter
            == field::<Mark>(b, buf::LAST_CHANGE.offset())
                .cast_const()
                .cast()
        {
            b'.' as c_char
        } else {
            (i32::from(b'a')
                + iter
                    .cast::<Mark>()
                    .offset_from(field::<Mark>(b, MARKHOST_BUF_NAMED)) as i32) as c_char
        };
        let buf_ref = BufferRef::from_raw_unchecked(b);
        let mut m = next_buffer_mark(buf_ref, &mut current);
        while !m.is_null() && (*m).position.line == 0 {
            m = next_buffer_mark(buf_ref, &mut current);
        }
        if m.is_null() {
            return ptr::null();
        }
        *name = current;
        ptr::copy_nonoverlapping(m, out, 1);
        m.cast()
    }
}
use reovim_mark_buffer_iter as mark_buffer_iter;
pub fn reovim_mark_set_global(name: c_char, m: ExtendedMark, update: bool) -> bool {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        let index = match name as u8 {
            b'A'..=b'Z' => name as u8 - b'A',
            b'0'..=b'9' => name as u8 - b'0' + 26,
            _ => return false,
        };
        let target = host::global_marks().add(index as usize);
        if update && m.mark.timestamp <= (*target).mark.timestamp {
            return false;
        }
        if (*target).mark.position.line != 0 {
            free_extended(*target);
        }
        *target = m;
        true
    }
}
use reovim_mark_set_global as mark_set_global;
pub fn reovim_mark_set_local(name: c_char, b: BufferRef, m: Mark, update: bool) -> bool {
    let b = b.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let target = match name as u8 {
            b'a'..=b'z' => field::<Mark>(b, MARKHOST_BUF_NAMED).add((name as u8 - b'a') as usize),
            b'"' => field(b, MARKHOST_BUF_LAST_CURSOR),
            b'^' => field(b, MARKHOST_BUF_LAST_INSERT),
            b':' => field(b, MARKHOST_BUF_PROMPT),
            b'.' => field(b, buf::LAST_CHANGE.offset()),
            _ => return false,
        };
        if update && m.timestamp <= (*target).timestamp {
            return false;
        }
        if (*target).position.line != 0 {
            free_mark(*target);
        }
        *target = m;
        true
    }
}
use reovim_mark_set_local as mark_set_local;
pub fn reovim_free_all_marks() {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        for i in 0..36 {
            let m = host::global_marks().add(i);
            if (*m).mark.position.line != 0 {
                free_extended(*m);
            }
        }
        ptr::write_bytes(host::global_marks(), 0, 36);
    }
}
use reovim_free_all_marks as free_all_marks;
pub unsafe fn mark_mb_adjustpos(b: *mut c_void, p: *mut Position) {
    unsafe {
        if (*p).col > 0 || (*p).extra > 1 {
            let s = crate::storage::memline::reovim_ml_get_buf(b, (*p).line);
            if *s == 0 || crate::storage::memline::reovim_ml_get_length(b, (*p).line) < (*p).col {
                (*p).col = 0;
            } else {
                (*p).col -= crate::value::mbyte::reovim_utf_head_off(s, s.add((*p).col as usize));
            }
            let text = s.add((*p).col as usize);
            if (*p).extra == 1
                && *text != b'\t'
                && crate::value::mbyte::isprintc_direct(crate::utf8::reovim_utf_ptr2char(text))
                && crate::value::mbyte::ptr2cells_direct(text) > 1
            {
                (*p).extra = 0;
            }
        }
    }
}
/// # Safety
/// Borrowed editor objects and arguments satisfy the corresponding pinned C contract.
pub use mark_mb_adjustpos as reovim_mark_mb_adjustpos;
fn add_mark(
    l: &mut List,
    name: &core::ffi::CStr,
    p: &Position,
    num: i32,
    fname: Option<&core::ffi::CStr>,
) -> i32 {
    if p.line <= 0 {
        return 1;
    }
    // SAFETY: `l` is a live `List`, `name`/`fname` are NUL-terminated `CStr`s, and dict/list APIs are live.
    unsafe {
        let d = dict_alloc();
        list_append_dict(l, d);
        let pos = list_alloc(-3);
        for n in [
            i64::from(num),
            i64::from(p.line),
            i64::from(if p.col < MAXCOL { p.col + 1 } else { MAXCOL }),
            i64::from(p.extra),
        ] {
            list_append_number(pos, n);
        }
        if dict_add_str_len(d, b"mark".as_ptr(), 4, name.as_ptr().cast(), -1) == 0
            || dict_add_list(d, b"pos".as_ptr(), 3, pos) == 0
            || fname.is_some_and(|f| {
                dict_add_str_len(d, b"file".as_ptr(), 4, f.as_ptr().cast(), -1) == 0
            })
        {
            return 0;
        }
        1
    }
}
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_get_buf_local_marks(b: *mut c_void, l: *mut List) {
    // SAFETY: Caller passes valid `buf_T` and `List` pointers.
    unsafe {
        let l = &mut *l;
        let num = load::<i32>(b, buf::NUMBER.offset());
        let mut name = [b'\'', b' ', 0];
        for i in 0..26 {
            name[1] = b'a' + i as u8;
            add_mark(
                l,
                core::ffi::CStr::from_bytes_with_nul_unchecked(&name),
                &(*field::<Mark>(b, MARKHOST_BUF_NAMED).add(i)).position,
                num,
                None,
            );
        }
        add_mark(
            l,
            c"''",
            &*field::<Position>(*host::current_win(), MARKHOST_WIN_PCMARK),
            load(*host::current_buf(), buf::NUMBER.offset()),
            None,
        );
        for (key, offset) in [
            (b'"', MARKHOST_BUF_LAST_CURSOR),
            (b'[', MARKHOST_BUF_OP_START),
            (b']', MARKHOST_BUF_OP_END),
            (b'^', MARKHOST_BUF_LAST_INSERT),
            (b'.', buf::LAST_CHANGE.offset()),
            (b'<', MARKHOST_BUF_VISUAL_START),
            (b'>', MARKHOST_BUF_VISUAL_END),
        ] {
            name[1] = key;
            add_mark(
                l,
                core::ffi::CStr::from_bytes_with_nul_unchecked(&name),
                &*field::<Position>(b, offset),
                num,
                None,
            );
        }
    }
}
use reovim_get_buf_local_marks as get_buf_local_marks;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_get_global_marks(l: *mut List) {
    // SAFETY: Caller passes a valid list pointer and global marks table is initialized.
    unsafe {
        let l = &mut *l;
        let mut name = [b'\'', b' ', 0];
        for i in 0..36 {
            let m = host::global_marks().add(i);
            let fname = if (*m).mark.number != 0 {
                OwnedMarkName::owned(crate::value::window::reovim_buflist_nr2name(
                    (*m).mark.number,
                    1,
                    1,
                ))
            } else {
                OwnedMarkName::borrowed((*m).name)
            };
            if !fname.as_ptr().is_null() {
                name[1] = global_mark_char(i).unwrap_or(0);
                add_mark(
                    l,
                    core::ffi::CStr::from_bytes_with_nul_unchecked(&name),
                    &(*m).mark.position,
                    (*m).mark.number,
                    Some(core::ffi::CStr::from_ptr(fname.as_ptr().cast())),
                );
            }
        }
    }
}
use reovim_get_global_marks as get_global_marks;
fn bounded_copy_slice(dest: &mut [u8], source: &[u8]) {
    if dest.is_empty() {
        return;
    }
    let len = source.len().min(dest.len() - 1);
    dest[..len].copy_from_slice(&source[..len]);
    dest[len] = 0;
}

/// Pure Safe Rust builder for expanding a global mark's stored file path into `out`.
fn build_mark_path_into(
    out: &mut [u8],
    name_bytes: &[u8],
    expand_tilde: impl FnOnce(&mut [u8]) -> usize,
) {
    if name_bytes.first() == Some(&b'~')
        && name_bytes
            .get(1)
            .copied()
            .is_some_and(|b| is_pathsep_nocolon(i32::from(b)))
    {
        let prefix_len = expand_tilde(out).min(out.len());
        bounded_copy_slice(&mut out[prefix_len..], &name_bytes[2..]);
    } else {
        bounded_copy_slice(out, name_bytes);
    }
}

fn fname2fnum(m: &mut ExtendedMark) {
    let m: *mut ExtendedMark = core::ptr::from_mut(m);
    // SAFETY: `m` is a valid `&mut ExtendedMark` and buffer list globals are live.
    // SAFETY: Caller upholds the `reovim_fname2fnum` C-ABI contract.
    unsafe {
        let name = (*m).name;
        if name.is_null() {
            return;
        }
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let mut path_buf = [0u8; crate::value::marks::retired::MAXPATHL];
        build_mark_path_into(&mut path_buf, name_bytes, |dst| {
            crate::environment::reovim_expand_env(
                c"~/".as_ptr().cast(),
                dst.as_mut_ptr(),
                dst.len() as i32,
            )
        });
        let mut dir_buf = [0u8; crate::value::mbyte::retired::IOSIZE];
        let _ =
            crate::filesystem::operations::reovim_os_dirname(dir_buf.as_mut_ptr(), dir_buf.len());
        let short = crate::paths::retired::entry_path_shorten_fname(
            path_buf.as_mut_ptr(),
            dir_buf.as_mut_ptr(),
        );
        let _ = crate::value::window::reovim_buflist_new(path_buf.as_mut_ptr(), short, 1, 0);
    }
}
/// Pure Safe Rust core of `mark_line`: trims leading spaces/tabs, caps to `columns * 5` bytes,
/// and returns the longest prefix whose display width stays strictly below `columns - lead`.
fn mark_line_preview_slice(
    line: &[u8],
    columns: i32,
    lead: i32,
    char_cells: impl Fn(&[u8]) -> i32,
    char_len: impl Fn(&[u8]) -> usize,
) -> &[u8] {
    let start = line
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(line.len());
    let cap = usize::try_from(columns).unwrap_or(0).saturating_mul(5);
    let trimmed = &line[start..];
    let capped = &trimmed[..trimmed.len().min(cap)];
    let limit = columns.saturating_sub(lead);
    let mut i = 0usize;
    let mut width = 0i32;
    while i < capped.len() {
        width = width.saturating_add(char_cells(&capped[i..]));
        if width >= limit {
            break;
        }
        let step = char_len(&capped[i..]).max(1);
        i = (i + step).min(capped.len());
    }
    &capped[..i]
}

fn mark_line(p: &Position, lead: i32) -> *mut u8 {
    let p: *const Position = core::ptr::from_ref(p);
    // SAFETY: `p` is a valid `&Position` and current buffer globals are live.
    // SAFETY: `p` is a valid Position pointer and `current_buf`/`columns` are initialized.
    unsafe {
        if (*p).line == 0
            || (*p).line > BufferRef::from_raw_unchecked(*host::current_buf()).read(buf::LINES)
        {
            return duplicate(c"-invalid-".as_ptr().cast(), 9);
        }
        let text = crate::storage::memline::reovim_ml_get_buf(*host::current_buf(), (*p).line);
        let line = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let preview = mark_line_preview_slice(
            line,
            *host::columns(),
            lead,
            |rest| crate::value::mbyte::ptr2cells_direct(rest.as_ptr()),
            |rest| {
                crate::grapheme::reovim_utfc_ptr2len(
                    rest.as_ptr(),
                    crate::value::mbyte::retired::utf_composinglike,
                ) as usize
            },
        );
        duplicate(preview.as_ptr(), preview.len())
    }
}
std::thread_local! {
    /// Tracks whether `:marks` has already printed its header row during the current listing.
    static MARK_DID_TITLE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Pure Safe Rust transition for `:marks` title header tracking.
fn mark_title_take() -> bool {
    MARK_DID_TITLE.with(|c| c.replace(false))
}

fn mark_title_ensure_printed() -> bool {
    MARK_DID_TITLE.with(|c| !c.replace(true))
}

fn contains_byte(bytes: &[u8], c: i32) -> bool {
    u8::try_from(c).is_ok_and(|b| bytes.contains(&b))
}
fn show_one_mark(
    c: i32,
    arg: Option<&core::ffi::CStr>,
    p: Option<&Position>,
    name_arg: Option<&core::ffi::CStr>,
    current: bool,
) {
    if c == -1 {
        if !mark_title_take() {
            let err = match arg {
                None => self::retired::MarkUiError::NoMarksSet,
                Some(a) => self::retired::MarkUiError::NoMarksMatching(a),
            };
            self::retired::emit_mark_ui_error(err);
        }
        return;
    }
    let Some(p) = p else {
        return;
    };
    // SAFETY: Single-threaded editor runtime; `got_int`, message output, and `p` are live.
    unsafe {
        if *crate::value::host::got_int()
            || arg.is_some_and(|a| !contains_byte(a.to_bytes(), c))
            || p.line == 0
        {
            return;
        }
        let name = if name_arg.is_none() && current {
            OwnedMarkName::owned(mark_line(p, 15))
        } else {
            OwnedMarkName::borrowed(
                name_arg.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast()),
            )
        };
        if !crate::message::reovim_message_filtered(name.as_ptr()) {
            if mark_title_ensure_printed() {
                crate::message::reovim_msg_puts_title(
                    c"\nmark line  col file/text".as_ptr().cast(),
                );
            }
            crate::message::reovim_msg_putchar(10);
            if !*crate::value::host::got_int() {
                self::retired::emit_mark_row(self::retired::MarkRowKind::Mark, c as u8, 0, *p);
                if !name.as_ptr().is_null() {
                    crate::message::reovim_msg_outtrans(
                        name.as_ptr(),
                        if current { 4 } else { 0 },
                        false,
                    );
                }
            }
        }
    }
}
/// Map an uppercase letter `'A'..='Z'` (`0..26`) or digit `'0'..='9'` (`26..36`)
/// to its global mark table slot index.
fn global_mark_index(key: u8) -> Option<usize> {
    if key.is_ascii_uppercase() {
        Some(usize::from(key - b'A'))
    } else if key.is_ascii_digit() {
        Some(usize::from(key - b'0') + 26)
    } else {
        None
    }
}

/// Map a global mark table slot index (`0..36`) back to its mark character (`'A'..='Z'`, `'0'..='9'`).
fn global_mark_char(idx: usize) -> Option<u8> {
    if idx < 26 {
        Some(b'A' + idx as u8)
    } else if idx < 36 {
        Some(b'0' + (idx - 26) as u8)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DelmarkAction {
    LowerRange(u8, u8),
    GlobalRange(u8, u8),
    Special { key: u8, offset: usize, full: bool },
    Skip,
}

/// Parse the next token from `:delmarks` argument bytes, returning `(action, bytes_consumed)`
/// or `Err(())` when the current position starts an invalid mark or range.
fn parse_delmark_token(input: &[u8]) -> Result<(DelmarkAction, usize), ()> {
    let Some(&c) = input.first() else {
        return Err(());
    };
    let lower = c.is_ascii_lowercase();
    let digit = c.is_ascii_digit();
    if lower || digit || c.is_ascii_uppercase() {
        let (to, consumed) = if input.get(1) == Some(&b'-') {
            let Some(&end) = input.get(2) else {
                return Err(());
            };
            let same_class = if lower {
                end.is_ascii_lowercase()
            } else if digit {
                end.is_ascii_digit()
            } else {
                end.is_ascii_uppercase()
            };
            if !same_class || end < c {
                return Err(());
            }
            (end, 3)
        } else {
            (c, 1)
        };
        let action = if lower {
            DelmarkAction::LowerRange(c, to)
        } else {
            DelmarkAction::GlobalRange(c, to)
        };
        return Ok((action, consumed));
    }
    let (offset, full) = match c {
        b'"' => (MARKHOST_BUF_LAST_CURSOR, true),
        b'^' => (MARKHOST_BUF_LAST_INSERT, true),
        b'.' => (buf::LAST_CHANGE.offset(), true),
        b'[' => (MARKHOST_BUF_OP_START, false),
        b']' => (MARKHOST_BUF_OP_END, false),
        b'<' => (MARKHOST_BUF_VISUAL_START, false),
        b'>' => (MARKHOST_BUF_VISUAL_END, false),
        b':' | b' ' => return Ok((DelmarkAction::Skip, 1)),
        _ => return Err(()),
    };
    Ok((
        DelmarkAction::Special {
            key: c,
            offset,
            full,
        },
        1,
    ))
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_ex_marks(eap: *mut c_void) {
    unsafe {
        let raw_arg = load::<*mut u8>(eap, MARKHOST_EX_ARG);
        let arg = (!raw_arg.is_null() && *raw_arg != 0)
            .then(|| core::ffi::CStr::from_ptr(raw_arg.cast()));
        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        show_one_mark(
            39,
            arg,
            Some(&*field::<Position>(
                *host::current_win(),
                MARKHOST_WIN_PCMARK,
            )),
            None,
            true,
        );
        for i in 0..26 {
            show_one_mark(
                i as i32 + 97,
                arg,
                Some(&(*field::<Mark>(*host::current_buf(), MARKHOST_BUF_NAMED).add(i)).position),
                None,
                true,
            );
        }
        for i in 0..36 {
            let m = host::global_marks().add(i);
            let name = if (*m).mark.number != 0 {
                OwnedMarkName::owned(fm_getname(&(*m).mark, 15))
            } else {
                OwnedMarkName::borrowed((*m).name)
            };
            if !name.as_ptr().is_null() {
                show_one_mark(
                    i32::from(global_mark_char(i).unwrap_or(0)),
                    arg,
                    Some(&(*m).mark.position),
                    Some(core::ffi::CStr::from_ptr(name.as_ptr().cast())),
                    (*m).mark.number == load::<i32>(*host::current_buf(), buf::NUMBER.offset()),
                );
            }
        }
        for (key, off) in [
            (34, MARKHOST_BUF_LAST_CURSOR),
            (91, MARKHOST_BUF_OP_START),
            (93, MARKHOST_BUF_OP_END),
            (94, MARKHOST_BUF_LAST_INSERT),
            (46, buf::LAST_CHANGE.offset()),
        ] {
            show_one_mark(
                key,
                arg,
                Some(&*field::<Position>(*host::current_buf(), off)),
                None,
                true,
            );
        }
        if is_prompt_buf(BufferRef::from_raw_unchecked(*host::current_buf())) {
            show_one_mark(
                58,
                arg,
                Some(&*field::<Position>(
                    *host::current_buf(),
                    MARKHOST_BUF_PROMPT,
                )),
                None,
                true,
            );
        }
        let start = field::<Position>(*host::current_buf(), MARKHOST_BUF_VISUAL_START);
        let end = field::<Position>(*host::current_buf(), MARKHOST_BUF_VISUAL_END);
        let pos = if (less(*start, *end) || (*end).line == 0) && (*start).line != 0 {
            start
        } else {
            end
        };
        show_one_mark(60, arg, Some(&*pos), None, true);
        show_one_mark(
            62,
            arg,
            Some(&*(if pos == start { end } else { start })),
            None,
            true,
        );
        show_one_mark(-1, arg, None, None, false);
    }
}
use reovim_ex_marks as ex_marks;
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_ex_delmarks(eap: *mut c_void) {
    unsafe {
        let arg = load::<*mut u8>(eap, MARKHOST_EX_ARG);
        let force = load::<i32>(eap, MARKHOST_EX_FORCE) != 0;
        let pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        if *arg == 0 && force {
            for i in 0..26 {
                if (*field::<Mark>(*host::current_buf(), MARKHOST_BUF_NAMED).add(i))
                    .position
                    .line
                    != 0
                {
                    do_markset_autocmd(
                        (i as u8 + b'a') as i8,
                        pos,
                        BufferRef::from_raw_unchecked(*host::current_buf()),
                    );
                }
            }
            for (key, off) in [
                (b'"', MARKHOST_BUF_LAST_CURSOR),
                (b'^', MARKHOST_BUF_LAST_INSERT),
                (b'.', buf::LAST_CHANGE.offset()),
                (b'[', MARKHOST_BUF_OP_START),
                (b']', MARKHOST_BUF_OP_END),
            ] {
                if (*field::<Position>(*host::current_buf(), off)).line != 0 {
                    do_markset_autocmd(
                        key as i8,
                        pos,
                        BufferRef::from_raw_unchecked(*host::current_buf()),
                    );
                }
            }
            clrallmarks(
                BufferRef::from_raw_unchecked(*host::current_buf()),
                crate::os_time::reovim_os_time(),
            );
            return;
        }
        if force {
            self::retired::emit_mark_ui_error(self::retired::MarkUiError::InvalidArgument);
            return;
        }
        if *arg == 0 {
            self::retired::emit_mark_ui_error(self::retired::MarkUiError::ArgumentRequired);
            return;
        }
        let time = crate::os_time::reovim_os_time();
        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let mut offset = 0usize;
        while offset < arg_bytes.len() {
            let Ok((action, consumed)) = parse_delmark_token(&arg_bytes[offset..]) else {
                self::retired::emit_mark_ui_error(
                    self::retired::MarkUiError::InvalidArgumentDetail(core::ffi::CStr::from_ptr(
                        arg.add(offset).cast(),
                    )),
                );
                return;
            };
            match action {
                DelmarkAction::LowerRange(from, to) => {
                    for key in from..=to {
                        let m = field::<Mark>(*host::current_buf(), MARKHOST_BUF_NAMED)
                            .add((key - b'a') as usize);
                        if (*m).position.line != 0 {
                            do_markset_autocmd(
                                key as i8,
                                pos,
                                BufferRef::from_raw_unchecked(*host::current_buf()),
                            );
                        }
                        (*m).position.line = 0;
                        (*m).timestamp = time;
                    }
                }
                DelmarkAction::GlobalRange(from, to) => {
                    for key in from..=to {
                        let Some(index) = global_mark_index(key) else {
                            continue;
                        };
                        let m = host::global_marks().add(index);
                        if (*m).mark.position.line != 0 {
                            let b = crate::value::window::reovim_buflist_findnr((*m).mark.number);
                            do_markset_autocmd(
                                key as i8,
                                pos,
                                BufferRef::from_raw_unchecked(if b.is_null() {
                                    *host::current_buf()
                                } else {
                                    b
                                }),
                            );
                        }
                        (*m).mark.position.line = 0;
                        (*m).mark.number = 0;
                        (*m).mark.timestamp = time;
                        crate::allocation::xfree((*m).name.cast());
                        (*m).name = ptr::null_mut();
                    }
                }
                DelmarkAction::Special {
                    key,
                    offset: field_off,
                    full,
                } => {
                    let target = field::<Position>(*host::current_buf(), field_off);
                    if (*target).line != 0 {
                        do_markset_autocmd(
                            key as i8,
                            pos,
                            BufferRef::from_raw_unchecked(*host::current_buf()),
                        );
                    }
                    if full {
                        clear_mark(&mut *target.cast(), time);
                    } else {
                        (*target).line = 0;
                    }
                }
                DelmarkAction::Skip => {}
            }
            offset += consumed;
        }
    }
}
use reovim_ex_delmarks as ex_delmarks;
pub fn reovim_ex_jumps() {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        cleanup_jumplist(WindowRef::from_raw_unchecked(*host::current_win()), true);
        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        crate::message::reovim_msg_puts_title(c"\n jump line  col file/text".as_ptr().cast());
        let mut i = 0;
        while i < reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
            && !*crate::value::host::got_int()
        {
            let m = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
                .field(reovim_state::typed_refs::win::JUMPLIST)
                .cast::<ExtendedMark>()
                .add(i as usize);
            if (*m).mark.position.line != 0 {
                let mut raw_name = fm_getname(&(*m).mark, 16);
                if raw_name.is_null()
                    && i == reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *host::current_win(),
                    )
                    .read(reovim_state::typed_refs::win::JUMPLIST_IDX)
                {
                    raw_name = duplicate(c"-invalid-".as_ptr().cast(), 9);
                }
                let name = OwnedMarkName::owned(raw_name);
                if name.as_ptr().is_null() || crate::message::reovim_message_filtered(name.as_ptr())
                {
                    i += 1;
                    continue;
                }
                crate::message::reovim_msg_putchar(10);
                if *crate::value::host::got_int() {
                    break;
                }
                let idx =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
                        .read(reovim_state::typed_refs::win::JUMPLIST_IDX);
                self::retired::emit_mark_row(
                    self::retired::MarkRowKind::Jump,
                    if i == idx { b'>' } else { b' ' },
                    (i - idx).abs(),
                    (*m).mark.position,
                );
                crate::message::reovim_msg_outtrans(
                    name.as_ptr(),
                    if (*m).mark.number == load::<i32>(*host::current_buf(), buf::NUMBER.offset()) {
                        4
                    } else {
                        0
                    },
                    false,
                );
                crate::input::os::reovim_os_breakcheck();
            }
            i += 1;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .read(reovim_state::typed_refs::win::JUMPLIST_IDX)
            == reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
                .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
        {
            crate::message::reovim_msg_puts(c"\n>".as_ptr().cast());
        }
    }
}
use reovim_ex_jumps as ex_jumps;
pub fn reovim_ex_changes() {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        crate::message::reovim_msg_puts_title(c"\nchange line  col text".as_ptr().cast());
        let mut i = 0;
        while i < load::<i32>(*host::current_buf(), buf::CHANGE_COUNT.offset())
            && !*crate::value::host::got_int()
        {
            let p = &raw mut (*field::<Mark>(*host::current_buf(), buf::CHANGE_MARKS.offset())
                .add(i as usize))
            .position;
            if (*p).line != 0 {
                crate::message::reovim_msg_putchar(10);
                if *crate::value::host::got_int() {
                    break;
                }
                let idx = load::<i32>(*host::current_win(), win::CHANGELIST_INDEX.offset());
                self::retired::emit_mark_row(
                    self::retired::MarkRowKind::Change,
                    if i == idx { b'>' } else { b' ' },
                    (i - idx).abs(),
                    *p,
                );
                let name = OwnedMarkName::owned(mark_line(&*p, 17));
                crate::message::reovim_msg_outtrans(name.as_ptr(), 4, false);
                crate::input::os::reovim_os_breakcheck();
            }
            i += 1;
        }
        if load::<i32>(*host::current_win(), win::CHANGELIST_INDEX.offset())
            == load::<i32>(*host::current_buf(), buf::CHANGE_COUNT.offset())
        {
            crate::message::reovim_msg_puts(c"\n>".as_ptr().cast());
        }
    }
}
use reovim_ex_changes as ex_changes;
#[derive(Clone, Copy)]
struct LineShift {
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
}
impl LineShift {
    fn line<const NODEL: bool>(self, p: &mut i32) {
        if *p >= self.first && *p <= self.last {
            *p = if self.amount == MAXCOL {
                if NODEL { self.first } else { 0 }
            } else {
                (*p).wrapping_add(self.amount)
            };
        } else if self.after != 0 && *p > self.last {
            *p = (*p).wrapping_add(self.after);
        }
    }
    fn cursor(self, p: &mut Position) {
        if p.line >= self.first && p.line <= self.last {
            if self.amount == MAXCOL {
                p.line = (self.first - 1).max(1);
                p.col = 0;
            } else {
                p.line = p.line.wrapping_add(self.amount);
            }
        } else if self.after != 0 && p.line > self.last {
            p.line = p.line.wrapping_add(self.after);
        }
    }
}
fn all_windows(mut visit: impl FnMut(*mut c_void)) {
    // SAFETY: Single-threaded editor runtime; tabpage and window lists are live.
    unsafe {
        let mut tab = *host::first_tab();
        while !tab.is_null() {
            let mut win = if tab == *host::current_tab() {
                *host::first_win()
            } else {
                load::<*mut c_void>(tab, MARKHOST_TAB_FIRSTWIN)
            };
            while !win.is_null() {
                visit(win);
                win = load(win, win::NEXT.offset());
            }
            tab = TabpageRef::from_raw_unchecked(tab).read(tab::NEXT);
        }
    }
}
#[allow(clippy::too_many_arguments)]
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_adjust_buf(
    b: *mut c_void,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
    adjust_folds: bool,
    mode: i32,
    op: i32,
) {
    unsafe {
        let num = load::<i32>(b, buf::NUMBER.offset());
        if last < first && after == 0 {
            return;
        }
        let shift = LineShift {
            first,
            last,
            amount,
            after,
        };
        let api = mode == 1;
        let term = mode == 2;
        if *host::command_flags() & 0x800 == 0 {
            for i in 0..26 {
                shift.line::<false>(
                    &mut (*field::<Mark>(b, MARKHOST_BUF_NAMED).add(i)).position.line,
                );
                let m = host::global_marks().add(i);
                if (*m).mark.number == num {
                    shift.line::<true>(&mut (*m).mark.position.line);
                }
            }
            for i in 26..36 {
                let m = host::global_marks().add(i);
                if (*m).mark.number == num {
                    shift.line::<true>(&mut (*m).mark.position.line);
                }
            }
            shift.line::<false>(&mut (*field::<Mark>(b, MARKHOST_BUF_LAST_INSERT)).position.line);
            shift.line::<false>(&mut (*field::<Mark>(b, buf::LAST_CHANGE.offset())).position.line);
            let p = &raw mut (*field::<Mark>(b, MARKHOST_BUF_LAST_CURSOR)).position;
            if !same(
                *p,
                Position {
                    line: 1,
                    col: 0,
                    extra: 0,
                },
            ) && (!term || (*p).line < BufferRef::from_raw_unchecked(b).read(buf::LINES))
            {
                shift.line::<false>(&mut (*p).line);
            }
            if is_prompt_buf(BufferRef::from_raw_unchecked(b)) {
                shift.line::<true>(&mut (*field::<Mark>(b, MARKHOST_BUF_PROMPT)).position.line);
            }
            for i in 0..load::<i32>(b, buf::CHANGE_COUNT.offset()) {
                shift.line::<true>(
                    &mut (*field::<Mark>(b, buf::CHANGE_MARKS.offset()).add(i as usize))
                        .position
                        .line,
                );
            }
            for off in [MARKHOST_BUF_VISUAL_START, MARKHOST_BUF_VISUAL_END] {
                shift.line::<true>(&mut (*field::<Position>(b, off)).line);
            }
            if !self::retired::reovim_mark_qf(b, ptr::null_mut(), first, last, amount, after) {
                *field::<i32>(b, MARKHOST_BUF_QF) &= !1;
            }
            let mut found = false;
            all_windows(|w| {
                found |= self::retired::reovim_mark_qf(b, w, first, last, amount, after);
            });
            if !found {
                *field::<i32>(b, MARKHOST_BUF_QF) &= !2;
            }
        }
        if op != 0 {
            crate::upcalls_l4_display::reovim_upcall_l4d_em_adjust(
                b, first, last, amount, after, op,
            );
        }
        if WindowRef::from_raw_unchecked(*host::current_win()).read(win::BUFFER) == b {
            for off in [MARKHOST_WIN_PCMARK, MARKHOST_WIN_PREVMARK] {
                shift.line::<false>(&mut (*field::<Position>(*host::current_win(), off)).line);
            }
            if (*host::saved_cursor()).line != 0 {
                shift.line::<true>(&mut (*host::saved_cursor()).line);
            }
        }
        all_windows(|w| {
            if *host::command_flags() & 0x800 == 0 {
                for i in 0..reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
                {
                    let m = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::JUMPLIST)
                        .cast::<ExtendedMark>()
                        .add(i as usize);
                    if (*m).mark.number == num {
                        shift.line::<true>(&mut (*m).mark.position.line);
                    }
                }
            }
            if WindowRef::from_raw_unchecked(w).read(win::BUFFER) == b {
                if *host::command_flags() & 0x800 == 0 {
                    let tags = field::<u8>(w, MARKHOST_WIN_TAG);
                    for i in 0..load::<i32>(w, MARKHOST_WIN_TAG_LEN) {
                        let t = tags.add(i as usize * MARKHOST_TAG_SIZE).cast();
                        if load::<i32>(t, MARKHOST_TAG_FNUM) == num {
                            shift.line::<true>(&mut (*field::<Position>(t, MARKHOST_TAG_POS)).line);
                        }
                    }
                }
                if load::<i32>(w, MARKHOST_WIN_OLD_CURSOR) != 0 {
                    shift.line::<true>(&mut *field(w, MARKHOST_WIN_OLD_CURSOR));
                    shift.line::<true>(&mut *field(w, MARKHOST_WIN_OLD_VISUAL));
                }
                let cursor = field::<Position>(w, win::CURSOR.offset());
                if api
                    || (if term {
                        (*cursor).line < BufferRef::from_raw_unchecked(b).read(buf::LINES)
                    } else {
                        w != *host::current_win()
                    })
                {
                    let top = field::<i32>(w, win::TOPLINE.offset());
                    if *top >= first && *top <= last {
                        if amount == MAXCOL {
                            if !(api && after > first - last - 1) {
                                *top = (first - 1).max(1);
                            }
                        } else if *top > first {
                            *top = (*top).wrapping_add(amount);
                        }
                        *field::<i32>(w, win::TOPFILL.offset()) = 0;
                    } else if after != 0 && *top > last + i32::from(api && last < first) {
                        *top = (*top).wrapping_add(after);
                        *field::<i32>(w, win::TOPFILL.offset()) = 0;
                    }
                }
                if !api
                    && (if term {
                        (*cursor).line < BufferRef::from_raw_unchecked(b).read(buf::LINES)
                    } else {
                        w != *host::current_win()
                    })
                {
                    shift.cursor(&mut *cursor);
                }
                if adjust_folds {
                    crate::fold::reovim_fold_adjust(w, first, last, amount, after);
                }
            }
        });
        reovim_display::diff::reovim_diff_mark_adjust(b, first, last, amount, after);
        let items = load::<*mut *mut c_void>(b, MARKHOST_BUF_WININFO_DATA);
        for i in 0..load::<usize>(b, MARKHOST_BUF_WININFO_LEN) {
            let p = field::<Position>(*items.add(i), MARKHOST_INFO_MARK);
            if !term || (*p).line < BufferRef::from_raw_unchecked(b).read(buf::LINES) {
                shift.cursor(&mut *p);
            }
        }
    }
}
use reovim_mark_adjust_buf as mark_adjust_buf;
#[derive(Clone, Copy)]
struct ColumnShift {
    line: i32,
    mincol: i32,
    line_amount: i32,
    col_amount: i32,
    spaces: i32,
}
impl ColumnShift {
    fn adjust(self, p: &mut Position) {
        if p.line == self.line && p.col >= self.mincol {
            p.line = p.line.wrapping_add(self.line_amount);
            p.col = if self.col_amount < 0 && p.col <= -self.col_amount {
                0
            } else if p.col < self.spaces {
                self.col_amount + self.spaces
            } else {
                p.col.wrapping_add(self.col_amount)
            };
        }
    }
}
pub fn reovim_mark_col_adjust(
    line: i32,
    mincol: i32,
    line_amount: i32,
    col_amount: i32,
    spaces: i32,
) {
    // SAFETY: Caller upholds the `reovim_mark_col_adjust` C-ABI contract.
    unsafe {
        if col_amount == 0 && line_amount == 0 || *host::command_flags() & 0x800 != 0 {
            return;
        }
        let shift = ColumnShift {
            line,
            mincol,
            line_amount,
            col_amount,
            spaces,
        };
        for_each_col_mark(|p| shift.adjust(&mut *p));
    }
}
use reovim_mark_col_adjust as mark_col_adjust;
/// One join of `shifts.len()` lines starting at `first`: moves the marks of line `first + k`
/// to `first` with `shifts[k] = (col_amount, spaces_removed)`, in one walk of the mark tables.
/// Same result as `mark_col_adjust(first + k, 0, -k, ..)` for every k, because each mark is
/// matched on its original line only.
///
/// # Safety
/// The current buffer and window list are live, as for `mark_col_adjust`.
pub(crate) fn mark_join_adjust(first: i32, shifts: &[(i32, i32)]) {
    // SAFETY: the caller guarantees live editor state; `p` comes from `for_each_col_mark`.
    unsafe {
        if *host::command_flags() & 0x800 != 0 {
            return;
        }
        for_each_col_mark(|p| {
            let k = (*p).line.wrapping_sub(first);
            if k < 0 || k as usize >= shifts.len() {
                return;
            }
            let (col_amount, spaces) = shifts[k as usize];
            if col_amount == 0 && k == 0 {
                return;
            }
            ColumnShift {
                line: (*p).line,
                mincol: 0,
                line_amount: -k,
                col_amount,
                spaces,
            }
            .adjust(&mut *p);
        });
    }
}
/// Every column-sensitive mark position of the current buffer, in `mark_col_adjust` order.
///
fn for_each_col_mark(mut f: impl FnMut(*mut Position)) {
    // SAFETY: field offsets are the pinned buffer/window layouts used by `mark_col_adjust`.
    unsafe {
        let b = *host::current_buf();
        let num = load::<i32>(b, buf::NUMBER.offset());
        for i in 0..26 {
            f(&raw mut (*field::<Mark>(b, MARKHOST_BUF_NAMED).add(i)).position);
            let m = host::global_marks().add(i);
            if (*m).mark.number == num {
                f(&raw mut (*m).mark.position);
            }
        }
        for i in 26..36 {
            let m = host::global_marks().add(i);
            if (*m).mark.number == num {
                f(&raw mut (*m).mark.position);
            }
        }
        for off in [MARKHOST_BUF_LAST_INSERT, buf::LAST_CHANGE.offset()] {
            f(&raw mut (*field::<Mark>(b, off)).position);
        }
        if is_prompt_buf(BufferRef::from_raw_unchecked(b)) {
            f(&raw mut (*field::<Mark>(b, MARKHOST_BUF_PROMPT)).position);
        }
        for i in 0..load::<i32>(b, buf::CHANGE_COUNT.offset()) {
            f(&raw mut (*field::<Mark>(b, buf::CHANGE_MARKS.offset()).add(i as usize)).position);
        }
        for off in [MARKHOST_BUF_VISUAL_START, MARKHOST_BUF_VISUAL_END] {
            f(field(b, off));
        }
        for off in [MARKHOST_WIN_PCMARK, MARKHOST_WIN_PREVMARK] {
            f(field(*host::current_win(), off));
        }
        f(host::saved_cursor());
        let mut w = *host::first_win();
        while !w.is_null() {
            for i in 0..reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
            {
                let m = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::JUMPLIST)
                    .cast::<ExtendedMark>()
                    .add(i as usize);
                if (*m).mark.number == num {
                    f(&raw mut (*m).mark.position);
                }
            }
            if WindowRef::from_raw_unchecked(w).read(win::BUFFER) == *host::current_buf() {
                let tags = field::<u8>(w, MARKHOST_WIN_TAG);
                for i in 0..load::<i32>(w, MARKHOST_WIN_TAG_LEN) {
                    let t = tags.add(i as usize * MARKHOST_TAG_SIZE).cast();
                    if load::<i32>(t, MARKHOST_TAG_FNUM) == num {
                        f(field(t, MARKHOST_TAG_POS));
                    }
                }
                if w != *host::current_win() {
                    f(field(w, win::CURSOR.offset()));
                }
            }
            w = load(w, win::NEXT.offset());
        }
    }
}
pub fn reovim_mark_view_make(w: WindowRef, p: Position) -> View {
    let w = w.as_ptr().cast_const();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let w = w.cast_mut();
        View {
            top_offset: p.line.wrapping_sub(load::<i32>(w, win::TOPLINE.offset())),
            skipcol: load(w, win::SKIPCOL.offset()),
        }
    }
}
use reovim_mark_view_make as mark_view_make;
pub fn reovim_setmark(c: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin`, `curbuf`, and cursor are live.
    unsafe {
        let w = *host::current_win();
        let cursor = field::<Position>(w, win::CURSOR.offset());
        let mut view = mark_view_make(WindowRef::from_raw_unchecked(w), *cursor);
        setmark_pos(
            c,
            cursor,
            load(*host::current_buf(), buf::NUMBER.offset()),
            &raw mut view,
        )
    }
}
use reovim_setmark as setmark;
/// Name of the file a mark is in: the line text for the current buffer,
/// otherwise the host's buffer-list name.
pub fn reovim_fm_getname(m: &Mark, lead: i32) -> *mut u8 {
    let m: *const Mark = core::ptr::from_ref(m);
    // SAFETY: `m` is a valid `&Mark` and buffer list globals are live.
    unsafe {
        if (*m).number == load::<i32>(*host::current_buf(), buf::NUMBER.offset()) {
            return mark_line(&(*m).position, lead);
        }
        crate::value::window::reovim_buflist_nr2name((*m).number, 0, 1)
    }
}
use reovim_fm_getname as fm_getname;
pub fn reovim_free_jumplist(w: WindowRef) {
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        for i in 0..reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::JUMPLIST_LEN)
        {
            free_extended(ptr::read(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::JUMPLIST)
                    .cast::<ExtendedMark>()
                    .add(i as usize),
            ));
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN) = 0;
    }
}
use reovim_free_jumplist as free_jumplist;
pub fn reovim_ex_clearjumps() {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        let w = *host::current_win();
        free_jumplist(WindowRef::from_raw_unchecked(w));
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_LEN) = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::JUMPLIST_IDX) = 0;
    }
}
use reovim_ex_clearjumps as ex_clearjumps;
pub fn reovim_mark_adjust(first: i32, last: i32, amount: i32, after: i32, op: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live.
    unsafe {
        mark_adjust_buf(
            *host::current_buf(),
            first,
            last,
            amount,
            after,
            true,
            0,
            op,
        )
    }
}
use reovim_mark_adjust as mark_adjust;
pub fn reovim_mark_adjust_nofold(first: i32, last: i32, amount: i32, after: i32, op: i32) {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe {
        mark_adjust_buf(
            *host::current_buf(),
            first,
            last,
            amount,
            after,
            false,
            0,
            op,
        )
    }
}
use reovim_mark_adjust_nofold as mark_adjust_nofold;
pub fn reovim_set_last_cursor(w: WindowRef) {
    let w = w.as_ptr();
    // SAFETY: Typed ref arguments and editor globals are live for this call.
    unsafe {
        let b = WindowRef::from_raw_unchecked(w).read(win::BUFFER);
        if !b.is_null() {
            let m = field::<Mark>(b, MARKHOST_BUF_LAST_CURSOR);
            free_mark(ptr::read(m));
            set_mark(
                &mut *m,
                load(w, win::CURSOR.offset()),
                0,
                View {
                    top_offset: MAXCOL,
                    skipcol: 0,
                },
            );
        }
    }
}
use reovim_set_last_cursor as set_last_cursor;
pub fn reovim_get_raw_global_mark(name: c_char) -> ExtendedMark {
    // SAFETY: Single-threaded editor runtime; mark/buffer/window globals are live.
    unsafe { ptr::read(mark_get_global(false, i32::from(name))) }
}
use reovim_get_raw_global_mark as get_raw_global_mark;

pub mod direct {
    use super::*;

    pub(crate) use super::reovim_cleanup_jumplist as cleanup_jumplist;
    pub(crate) use super::reovim_free_fmark as free_fmark;
    pub use super::reovim_free_xfmark as free_xfmark;
    pub use super::reovim_mark_adjust_buf as mark_adjust_buf;
    pub use super::reovim_mark_buffer_iter as mark_buffer_iter;
    pub(crate) use super::reovim_mark_get as mark_get;
    pub(crate) use super::reovim_mark_global_iter as mark_global_iter;
    pub use super::reovim_mark_jumplist_iter as mark_jumplist_iter;
    pub(crate) use super::reovim_set_last_cursor as set_last_cursor;
    pub(crate) use super::reovim_setpcmark as setpcmark;

    pub fn mark_set_global(name: i8, m: ExtendedMark, update: bool) -> bool {
        reovim_mark_set_global(name as c_char, m, update)
    }

    pub unsafe fn mark_set_local(name: i8, b: *mut c_void, m: Mark, update: bool) -> bool {
        // SAFETY: Caller obeys the `reovim_mark_set_local` C-ABI contract.
        unsafe {
            reovim_mark_set_local(name as c_char, BufferRef::from_raw_unchecked(b), m, update)
        }
    }
}

pub mod host {
    pub use super::retired::host_retired::*;
    pub use crate::cursor::plines::reovim_linetabsize_eol as tabsize;
    pub use crate::cursor::viewport::reovim_set_topline as topline;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_mark_index_and_char_roundtrip() {
        for idx in 0..26 {
            let ch = b'A' + idx as u8;
            assert_eq!(global_mark_index(ch), Some(idx));
            assert_eq!(global_mark_char(idx), Some(ch));
        }
        for idx in 26..36 {
            let ch = b'0' + (idx - 26) as u8;
            assert_eq!(global_mark_index(ch), Some(idx));
            assert_eq!(global_mark_char(idx), Some(ch));
        }
        assert_eq!(global_mark_index(b'a'), None);
        assert_eq!(global_mark_index(b'!'), None);
        assert_eq!(global_mark_char(36), None);
    }

    #[test]
    fn parse_delmark_token_ranges_specials_and_errors() {
        assert_eq!(
            parse_delmark_token(b"a-z"),
            Ok((DelmarkAction::LowerRange(b'a', b'z'), 3))
        );
        assert_eq!(
            parse_delmark_token(b"A-Z"),
            Ok((DelmarkAction::GlobalRange(b'A', b'Z'), 3))
        );
        assert_eq!(
            parse_delmark_token(b"0-9"),
            Ok((DelmarkAction::GlobalRange(b'0', b'9'), 3))
        );
        assert_eq!(
            parse_delmark_token(b"ab"),
            Ok((DelmarkAction::LowerRange(b'a', b'a'), 1))
        );
        assert_eq!(
            parse_delmark_token(b"\"x"),
            Ok((
                DelmarkAction::Special {
                    key: b'"',
                    offset: MARKHOST_BUF_LAST_CURSOR,
                    full: true,
                },
                1,
            ))
        );
        assert_eq!(
            parse_delmark_token(b"["),
            Ok((
                DelmarkAction::Special {
                    key: b'[',
                    offset: MARKHOST_BUF_OP_START,
                    full: false,
                },
                1,
            ))
        );
        assert_eq!(parse_delmark_token(b" "), Ok((DelmarkAction::Skip, 1)));
        assert_eq!(parse_delmark_token(b":"), Ok((DelmarkAction::Skip, 1)));
        // Invalid ranges and trailing dash
        assert_eq!(parse_delmark_token(b"z-a"), Err(()));
        assert_eq!(parse_delmark_token(b"a-Z"), Err(()));
        assert_eq!(parse_delmark_token(b"0-a"), Err(()));
        assert_eq!(parse_delmark_token(b"a-"), Err(()));
        assert_eq!(parse_delmark_token(b"!"), Err(()));
        assert_eq!(parse_delmark_token(b""), Err(()));
    }

    #[test]
    fn line_shift_and_column_shift_update_positions() {
        let shift = LineShift {
            first: 5,
            last: 10,
            amount: 3,
            after: 2,
        };
        let mut l = 7;
        shift.line::<false>(&mut l);
        assert_eq!(l, 10);

        let mut after_l = 12;
        shift.line::<false>(&mut after_l);
        assert_eq!(after_l, 14);

        let del_shift = LineShift {
            first: 5,
            last: 10,
            amount: MAXCOL,
            after: -6,
        };
        let mut del_l = 6;
        del_shift.line::<false>(&mut del_l);
        assert_eq!(del_l, 0);

        let mut nodel_l = 6;
        del_shift.line::<true>(&mut nodel_l);
        assert_eq!(nodel_l, 5);

        let mut cur = Position {
            line: 7,
            col: 12,
            extra: 0,
        };
        del_shift.cursor(&mut cur);
        assert_eq!((cur.line, cur.col), (4, 0));

        let col_shift = ColumnShift {
            line: 4,
            mincol: 5,
            line_amount: 1,
            col_amount: -3,
            spaces: 0,
        };
        let mut pos = Position {
            line: 4,
            col: 10,
            extra: 0,
        };
        col_shift.adjust(&mut pos);
        assert_eq!((pos.line, pos.col), (5, 7));

        let mut clamp_pos = Position {
            line: 4,
            col: 6,
            extra: 0,
        };
        ColumnShift {
            line: 4,
            mincol: 0,
            line_amount: 0,
            col_amount: -10,
            spaces: 0,
        }
        .adjust(&mut clamp_pos);
        assert_eq!(clamp_pos.col, 0);
    }

    #[test]
    fn bounded_copy_contains_and_validate_mark_position() {
        let mut dst = [0xAAu8; 5];
        bounded_copy_slice(&mut dst, b"abcdef");
        assert_eq!(&dst, b"abcd\0");

        let mut dst_short = [0xAAu8; 5];
        bounded_copy_slice(&mut dst_short, b"hi");
        assert_eq!(&dst_short[..3], b"hi\0");

        assert!(contains_byte(b"abc", i32::from(b'b')));
        assert!(!contains_byte(b"abc", i32::from(b'z')));
        assert!(!contains_byte(b"abc", -1));

        assert_eq!(
            validate_mark_position(None, 1, Some(10)),
            Err(Some(MarkCheckError::Invalid))
        );
        assert_eq!(
            validate_mark_position(Some((0, 1)), 1, Some(10)),
            Err(Some(MarkCheckError::NotSet))
        );
        assert_eq!(
            validate_mark_position(Some((-1, 1)), 1, Some(10)),
            Err(None)
        );
        assert_eq!(
            validate_mark_position(Some((11, 1)), 1, Some(10)),
            Err(Some(MarkCheckError::PastEnd))
        );
        assert_eq!(validate_mark_position(Some((11, 2)), 1, Some(10)), Ok(()));
        assert_eq!(validate_mark_position(Some((5, 1)), 1, Some(10)), Ok(()));
    }

    #[test]
    fn mark_line_preview_slice_trims_caps_and_truncates_by_display_width() {
        assert_eq!(
            mark_line_preview_slice(b" \t  hello world", 20, 15, |_| 1, |_| 1),
            b"hell"
        );
        assert_eq!(
            mark_line_preview_slice(b"  short", 80, 15, |_| 1, |_| 1),
            b"short"
        );
        assert_eq!(mark_line_preview_slice(b"   \t", 80, 15, |_| 1, |_| 1), b"");
        // Wide 2-cell / 3-byte characters stop before exceeding columns - lead (5).
        let wide = "가나다".as_bytes();
        assert_eq!(
            mark_line_preview_slice(wide, 20, 15, |_| 2, |_| 3),
            "가나".as_bytes()
        );
        assert_eq!(mark_line_preview_slice(b"abc", 10, 15, |_| 1, |_| 1), b"");
    }

    #[test]
    fn mark_title_state_transitions_and_resets() {
        let _ = mark_title_take();
        assert!(!mark_title_take());
        assert!(mark_title_ensure_printed());
        assert!(!mark_title_ensure_printed());
        assert!(mark_title_take());
        assert!(!mark_title_take());
    }

    #[test]
    fn jumplist_tagstack_and_changelist_slice_operations() {
        let mk = |num: i32, line: i32, tag: usize| ExtendedMark {
            mark: Mark {
                position: Position {
                    line,
                    col: 0,
                    extra: 0,
                },
                number: num,
                timestamp: 0,
                view: View {
                    top_offset: 0,
                    skipcol: 0,
                },
                additional: core::ptr::null_mut(),
            },
            name: core::ptr::without_provenance_mut(tag),
        };

        // Forget buffer 2 and adjust idx.
        let mut jl = [mk(1, 10, 1), mk(2, 20, 2), mk(3, 30, 3), mk(2, 40, 4)];
        let (mut len, mut idx) = (4, 3);
        let mut dropped = Vec::new();
        jumplist_forget_file_slice(&mut jl, &mut len, &mut idx, 2, |m| {
            dropped.push(m.mark.position.line)
        });
        assert_eq!((len, idx), (2, 2));
        assert_eq!(dropped, vec![40, 20]);
        assert_eq!(jl[0].mark.number, 1);
        assert_eq!(jl[1].mark.number, 3);

        // Compact duplicates: non-stack removes earlier non-adjacent dup; stack keeps non-adjacent.
        let mut jl2 = [mk(1, 10, 1), mk(2, 20, 2), mk(1, 10, 3), mk(1, 10, 4)];
        let (mut len2, mut idx2) = (4, 4);
        let mut freed = Vec::new();
        compact_jumplist_slice(&mut jl2, &mut len2, &mut idx2, false, |p| {
            freed.push(p as usize)
        });
        assert_eq!((len2, idx2), (2, 2));
        assert_eq!(freed, vec![1, 3]);
        assert!(should_drop_trailing_jumplist_entry(&jl2, len2, idx2, 1, 10));
        assert!(!should_drop_trailing_jumplist_entry(
            &jl2, len2, idx2, 1, 11
        ));

        // Stack mode keeps non-adjacent duplicate (index 0) and only drops adjacent duplicate (index 2).
        let mut jl3 = [mk(1, 10, 1), mk(2, 20, 2), mk(1, 10, 3), mk(1, 10, 4)];
        let (mut len3, mut idx3) = (4, 2);
        freed.clear();
        compact_jumplist_slice(&mut jl3, &mut len3, &mut idx3, true, |p| {
            freed.push(p as usize)
        });
        assert_eq!((len3, idx3), (3, 2));
        assert_eq!(freed, vec![3]);

        // Push slot evicts oldest at 100 and truncates forward entries in stack mode.
        let mut ring = [mk(0, 0, 0); 100];
        ring[0] = mk(99, 1, 99);
        let (mut rlen, mut ridx) = (100, 100);
        let mut evicted = Vec::new();
        let slot = jumplist_push_slot(&mut ring, &mut rlen, &mut ridx, false, |m| {
            evicted.push(m.mark.number)
        });
        assert_eq!((slot, rlen, ridx), (99, 100, 100));
        assert_eq!(evicted, vec![99]);

        let (mut slen, mut sidx) = (5, 2);
        let slot2 = jumplist_push_slot(&mut ring, &mut slen, &mut sidx, true, |_| {});
        assert_eq!((slot2, slen, sidx), (3, 4, 4));

        // Changelist stepping clamps cleanly and returns None at boundaries.
        assert_eq!(changelist_step(0, 0, 1), None);
        assert_eq!(changelist_step(0, 5, -1), None);
        assert_eq!(changelist_step(4, 5, 1), None);
        assert_eq!(changelist_step(2, 5, -10), Some(0));
        assert_eq!(changelist_step(2, 5, 10), Some(4));
        assert_eq!(changelist_step(2, 5, 1), Some(3));

        // Tagstack byte compaction removes matching 4-byte entries and shifts tail.
        let mut tags = [1u8, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0];
        let (mut tlen, mut tidx) = (3, 2);
        let mut tdrop = Vec::new();
        tagstack_forget_file_bytes(
            &mut tags,
            4,
            &mut tlen,
            &mut tidx,
            |e| e[0] == 2,
            |e| tdrop.push(e[0]),
        );
        assert_eq!((tlen, tidx), (2, 1));
        assert_eq!(tdrop, vec![2]);
        assert_eq!(&tags[..8], &[1, 0, 0, 0, 3, 0, 0, 0]);
    }

    #[test]
    fn mark_check_error_visual_next_and_path_builder_safe_helpers() {
        // Exhaustive MarkCheckError CStr messages match Neovim error codes.
        assert_eq!(MarkCheckError::Invalid.as_cstr(), c"E78: Unknown mark");
        assert_eq!(MarkCheckError::NotSet.as_cstr(), c"E20: Mark not set");
        assert_eq!(
            MarkCheckError::PastEnd.as_cstr(),
            c"E19: Mark has invalid line number"
        );

        // Visual mark selection handles reversed bounds and linewise 'V' column clamping.
        let p1 = Position {
            line: 5,
            col: 3,
            extra: 1,
        };
        let p2 = Position {
            line: 2,
            col: 9,
            extra: 0,
        };
        let start_char = select_visual_mark_position(p1, p2, i32::from(b'v'), true);
        let end_char = select_visual_mark_position(p1, p2, i32::from(b'v'), false);
        assert_eq!((start_char.line, start_char.col), (2, 9));
        assert_eq!((end_char.line, end_char.col), (5, 3));

        let start_line = select_visual_mark_position(p1, p2, i32::from(b'V'), true);
        let end_line = select_visual_mark_position(p1, p2, i32::from(b'V'), false);
        assert_eq!(
            (start_line.line, start_line.col, start_line.extra),
            (2, 0, 0)
        );
        assert_eq!(
            (end_line.line, end_line.col, end_line.extra),
            (5, MAXCOL, 0)
        );

        // find_next_mark locates nearest forward/backward named mark with begin-of-line handling.
        let mut marks = [empty_mark(0); 26];
        marks[0].position = Position {
            line: 3,
            col: 2,
            extra: 0,
        };
        marks[1].position = Position {
            line: 5,
            col: 1,
            extra: 0,
        };
        marks[2].position = Position {
            line: 5,
            col: 8,
            extra: 0,
        };
        let cursor = Position {
            line: 5,
            col: 4,
            extra: 0,
        };
        assert_eq!(find_next_mark(&marks, cursor, 1, false), Some(2));
        assert_eq!(find_next_mark(&marks, cursor, 1, true), None);
        assert_eq!(find_next_mark(&marks, cursor, -1, false), Some(1));
        assert_eq!(find_next_mark(&marks, cursor, -1, true), Some(0));

        // build_mark_path_into expands leading ~/ without touching global NameBuff.
        let mut out = [0xAAu8; 32];
        build_mark_path_into(&mut out, b"~/notes.txt", |dst| {
            let home = b"/home/u/";
            dst[..home.len()].copy_from_slice(home);
            home.len()
        });
        let nul = out.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&out[..nul], b"/home/u/notes.txt");

        build_mark_path_into(&mut out, b"/tmp/plain.rs", |_| unreachable!());
        let nul2 = out.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&out[..nul2], b"/tmp/plain.rs");
    }
}
