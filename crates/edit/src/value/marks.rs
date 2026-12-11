//! Mark lookup, jump-list maintenance, and cursor context share host-owned slots.
use super::*;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_char};
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveExarg, LiveTabpage,
    LiveWinInfoMut, LiveWindow, LiveWindowMut, WindowRef, WindowTag, buf, exarg, tab, win, wininfo,
};

#[inline]
fn is_prompt_buf(b: LiveBuffer<'_>) -> bool {
    crate::storage::buffer::buffer_type_live(b, crate::storage::buffer::BufferTypeKind::Prompt)
}
pub use crate::decoration::{ApiData, ApiDict, ApiObject, ApiPair, ApiString};
use crate::paths::native::is_pathsep_nocolon;
pub use crate::value::abi_types::{ExtendedMark, Mark, MarkView as View};

/// Safe RAII representation of a mark's display text or file name.
enum OwnedMarkName<'a> {
    Empty,
    OwnedBytes(Vec<u8>),
    OwnedRaw(*mut u8),
    Borrowed(&'a CStr),
}
impl OwnedMarkName<'_> {
    fn from_buf_nr(number: i32, full: bool) -> Self {
        let ptr = buflist_nr2name(number, full);
        if ptr.is_null() {
            Self::Empty
        } else {
            Self::OwnedRaw(ptr)
        }
    }
    fn from_raw_borrowed(ptr: *const u8) -> Self {
        cstr_from_raw(ptr).map_or(Self::Empty, Self::Borrowed)
    }
    fn as_cstr(&self) -> Option<&CStr> {
        match self {
            Self::Empty => None,
            Self::OwnedBytes(bytes) => CStr::from_bytes_until_nul(bytes).ok(),
            Self::OwnedRaw(ptr) => cstr_from_raw(*ptr),
            Self::Borrowed(s) => Some(s),
        }
    }
}
impl Drop for OwnedMarkName<'_> {
    fn drop(&mut self) {
        if let Self::OwnedRaw(ptr) = *self
            && !ptr.is_null()
        {
            xfree_ptr(ptr.cast());
        }
    }
}

const MARKHOST_BUF_VISUAL_START: usize = 1424;
const MARKHOST_BUF_VISUAL_END: usize = 1436;
const MARKHOST_BUF_VISUAL_MODE: usize = 1448;
const MARKHOST_TAG_FNUM: usize = 20;
const MARKHOST_TAG_SIZE: usize = 64;
const MARKHOST_TAG_POS: usize = 8;
const MAXCOL: i32 = 0x7fffffff;
const JUMPLIST_CAPACITY: usize = 100;
const CHANGELIST_CAPACITY: usize = 100;
const TAGSTACK_CAPACITY: usize = 20;
const GLOBAL_MARKS_COUNT: usize = 36;
const EVENT_MARKSET: i32 = 82;
const CMDMOD_KEEPJUMPS: i32 = 0x400;
const CMDMOD_LOCKMARKS: i32 = 0x800;
const JOP_STACK: u32 = 1;
const MARK_LINE_HL_ATTR: i32 = 4;
const MARK_GET_NO_RESOLVE: i32 = 2;
const FMOVE_FIRST_NONBLANK: i32 = 1;
const FMOVE_SET_PCMARK: i32 = 2;
const FMOVE_RESTORE_VIEW: i32 = 8;
const FMOVE_NO_PCMARK: i32 = 16;
const FMOVE_OK: i32 = 1;
const FMOVE_FAILED: i32 = 2;
const FMOVE_BUF_CHANGED: i32 = 4;
const FMOVE_COL_CHANGED: i32 = 8;
const FMOVE_LINE_CHANGED: i32 = 16;
const FMOVE_CURSOR_CHANGED: i32 = 32;

const BUF_LAST_CURSOR: FieldOffset<BufferTag, Mark> = FieldOffset::new(buf::LAST_CURSOR.offset());
const BUF_LAST_INSERT: FieldOffset<BufferTag, Mark> = FieldOffset::new(buf::LAST_INSERT.offset());
const BUF_LAST_CHANGE: FieldOffset<BufferTag, Mark> = FieldOffset::new(buf::LAST_CHANGE.offset());
const BUF_PROMPT_MARK: FieldOffset<BufferTag, Mark> = FieldOffset::new(buf::PROMPT_MARK.offset());
const BUF_LAST_CURSOR_POS: FieldOffset<BufferTag, Position> =
    FieldOffset::new(buf::LAST_CURSOR.offset());
const BUF_LAST_INSERT_POS: FieldOffset<BufferTag, Position> =
    FieldOffset::new(buf::LAST_INSERT.offset());
const BUF_LAST_CHANGE_POS: FieldOffset<BufferTag, Position> =
    FieldOffset::new(buf::LAST_CHANGE.offset());
const BUF_PROMPT_POS: FieldOffset<BufferTag, Position> =
    FieldOffset::new(buf::PROMPT_MARK.offset());
const BUF_VISUAL_START: FieldOffset<BufferTag, Position> =
    FieldOffset::new(MARKHOST_BUF_VISUAL_START);
const BUF_VISUAL_END: FieldOffset<BufferTag, Position> = FieldOffset::new(MARKHOST_BUF_VISUAL_END);
const BUF_VISUAL_MODE: FieldOffset<BufferTag, i32> = FieldOffset::new(MARKHOST_BUF_VISUAL_MODE);
const WININFO_MARK_POS: FieldOffset<reovim_state::typed_refs::WinInfoTag, Position> =
    FieldOffset::new(wininfo::MARK.offset());

const _: () = {
    assert!(core::mem::offset_of!(ExtendedMark, mark) == 0);
    assert!(core::mem::offset_of!(Mark, position) == 0);
};

#[inline]
fn buf_named_mark_offset(idx: usize) -> FieldOffset<BufferTag, Mark> {
    assert!(idx < 26);
    FieldOffset::new(buf::NAMED_MARKS.offset() + idx * size_of::<Mark>())
}

#[inline]
fn buf_named_mark_pos_offset(idx: usize) -> FieldOffset<BufferTag, Position> {
    assert!(idx < 26);
    FieldOffset::new(buf::NAMED_MARKS.offset() + idx * size_of::<Mark>())
}

#[inline]
fn buf_change_mark_offset(idx: usize) -> FieldOffset<BufferTag, Mark> {
    assert!(idx < CHANGELIST_CAPACITY);
    FieldOffset::new(buf::CHANGE_MARKS.offset() + idx * size_of::<Mark>())
}

#[inline]
fn buf_change_mark_pos_offset(idx: usize) -> FieldOffset<BufferTag, Position> {
    assert!(idx < CHANGELIST_CAPACITY);
    FieldOffset::new(buf::CHANGE_MARKS.offset() + idx * size_of::<Mark>())
}

#[inline]
fn win_jumplist_entry_offset(idx: usize) -> FieldOffset<WindowTag, ExtendedMark> {
    assert!(idx < JUMPLIST_CAPACITY);
    FieldOffset::new(win::JUMPLIST.offset() + idx * size_of::<ExtendedMark>())
}

#[inline]
fn win_tag_fnum_offset(idx: usize) -> FieldOffset<WindowTag, i32> {
    assert!(idx < TAGSTACK_CAPACITY);
    FieldOffset::new(win::TAGSTACK.offset() + idx * MARKHOST_TAG_SIZE + MARKHOST_TAG_FNUM)
}

#[inline]
fn win_tag_pos_offset(idx: usize) -> FieldOffset<WindowTag, Position> {
    assert!(idx < TAGSTACK_CAPACITY);
    FieldOffset::new(win::TAGSTACK.offset() + idx * MARKHOST_TAG_SIZE + MARKHOST_TAG_POS)
}

#[inline]
fn win_tag_entry_offset(idx: usize) -> FieldOffset<WindowTag, [u8; MARKHOST_TAG_SIZE]> {
    assert!(idx < TAGSTACK_CAPACITY);
    FieldOffset::new(win::TAGSTACK.offset() + idx * MARKHOST_TAG_SIZE)
}

#[inline]
fn os_time_now() -> u64 {
    reovim_base::upcalls::os_time_secs()
}

#[inline]
fn xfree_ptr(p: *mut c_void) {
    // SAFETY: Caller passes null or an `xmalloc`-owned pointer.
    unsafe {
        crate::allocation::xfree(p);
    }
}

#[inline]
fn command_flags() -> i32 {
    crate::value::window::host::command_flags_val()
}

#[inline]
fn jump_flags() -> u32 {
    crate::value::window::host::jump_options_val()
}

#[inline]
fn got_int() -> bool {
    reovim_base::editor_globals::got_int()
}

#[inline]
fn buflist_nr2name(number: i32, full: bool) -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; buffer list is initialized.
    unsafe { crate::value::window::reovim_buflist_nr2name(number, i32::from(full), 1) }
}

#[inline]
fn cstr_from_raw<'a>(ptr: *const u8) -> Option<&'a CStr> {
    if ptr.is_null() {
        None
    } else {
        // SAFETY: Non-null C string pointer provided by live editor state is NUL-terminated.
        Some(unsafe { CStr::from_ptr(ptr.cast()) })
    }
}

#[inline]
fn dup_cstr_ptr(ptr: *const u8) -> *mut u8 {
    cstr_from_raw(ptr).map_or(ptr::null_mut(), |s| duplicate_bytes(s.to_bytes()))
}

#[inline]
fn global_mark_rw(idx: usize, write: Option<ExtendedMark>) -> ExtendedMark {
    assert!(idx < GLOBAL_MARKS_COUNT);
    // SAFETY: `idx < 36` is bounds-checked and `namedfm` is a live static `[ExtendedMark; 36]`.
    unsafe {
        let slot = host::global_marks().add(idx);
        if let Some(m) = write {
            *slot = m;
        }
        *slot
    }
}

#[inline]
fn global_mark_read(idx: usize) -> ExtendedMark {
    global_mark_rw(idx, None)
}

#[inline]
fn global_mark_write(idx: usize, m: ExtendedMark) {
    let _ = global_mark_rw(idx, Some(m));
}

#[inline]
fn global_mark_ptr(idx: usize) -> *mut ExtendedMark {
    assert!(idx < GLOBAL_MARKS_COUNT);
    host::global_marks().wrapping_add(idx)
}

#[inline]
fn live_buf_mut_from_raw<'a>(raw: *mut c_void) -> Option<LiveBufferMut<'a>> {
    // SAFETY: `raw` is null or a live writable `buf_T*` on the main editor thread.
    unsafe { LiveBufferMut::from_raw(raw) }
}

#[inline]
fn find_buf_live_mut<'a>(num: i32) -> Option<LiveBufferMut<'a>> {
    live_buf_mut_from_raw(crate::value::window::reovim_buflist_findnr(num))
}

#[inline]
fn buf_live_mut<'a>(b: BufferRef) -> LiveBufferMut<'a> {
    live_buf_mut_from_raw(b.as_ptr()).expect("BufferRef is non-null")
}

#[inline]
fn win_live_mut<'a>(w: WindowRef) -> LiveWindowMut<'a> {
    // SAFETY: `w` is a non-null live `win_T` handle on the main editor thread.
    unsafe { w.as_live_mut() }
}

#[inline]
fn opt_exarg<'a>(eap: *mut c_void) -> Option<LiveExarg<'a>> {
    // SAFETY: `eap` is null or a live readable `exarg_T*` on the main editor thread.
    unsafe { LiveExarg::from_raw(eap) }
}

fn for_each_wininfo_mut(b: &LiveBufferMut<'_>, mut f: impl FnMut(LiveWinInfoMut<'_>)) {
    let infos_len = b.as_ref().read(buf::INFOS_SIZE);
    let infos_ptr = b.as_ref().read(buf::INFOS_ITEMS).cast::<*mut c_void>();
    if infos_len == 0 || infos_ptr.is_null() {
        return;
    }
    // SAFETY: `b_wininfo.items` holds `infos_len` initialized `wininfo_T*` entries.
    unsafe {
        let items = core::slice::from_raw_parts(infos_ptr, infos_len);
        for &raw_info in items {
            if let Some(info) = LiveWinInfoMut::from_raw(raw_info) {
                f(info);
            }
        }
    }
}

std::thread_local! {
    /// Thread-local scratch `Mark` returned by `pos_to_mark` and local-mark helpers.
    static SCRATCH_MARK: core::cell::Cell<Mark> = const {
        core::cell::Cell::new(Mark {
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: View {
                top_offset: MAXCOL,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        })
    };
}

#[inline]
fn with_scratch_mark(f: impl FnOnce(&mut Mark)) -> *mut Mark {
    SCRATCH_MARK.with(|cell| {
        let mut target = cell.get();
        f(&mut target);
        cell.set(target);
        cell.as_ptr()
    })
}

#[inline]
fn with_saved_cursor<R>(f: impl FnOnce(&mut Position) -> R) -> R {
    let mut saved = reovim_base::editor_globals::SAVED_CURSOR.get();
    let result = f(&mut saved);
    reovim_base::editor_globals::SAVED_CURSOR.set(saved);
    result
}

/// Safe abstraction over jumplist storage (either a slice/array in tests or a live `win_T`).
trait JumplistStorage {
    fn cap(&self) -> usize;
    fn get(&self, idx: usize) -> ExtendedMark;
    fn set(&mut self, idx: usize, mark: ExtendedMark);
    fn shift_left(&mut self, from: usize, end: usize, dst: usize) {
        for offset in 0..(end - from) {
            let val = self.get(from + offset);
            self.set(dst + offset, val);
        }
    }
}

impl JumplistStorage for [ExtendedMark] {
    fn cap(&self) -> usize {
        self.len()
    }
    fn get(&self, idx: usize) -> ExtendedMark {
        self[idx]
    }
    fn set(&mut self, idx: usize, mark: ExtendedMark) {
        self[idx] = mark;
    }
    fn shift_left(&mut self, from: usize, end: usize, dst: usize) {
        self.copy_within(from..end, dst);
    }
}

impl<const N: usize> JumplistStorage for [ExtendedMark; N] {
    fn cap(&self) -> usize {
        N
    }
    fn get(&self, idx: usize) -> ExtendedMark {
        self[idx]
    }
    fn set(&mut self, idx: usize, mark: ExtendedMark) {
        self[idx] = mark;
    }
    fn shift_left(&mut self, from: usize, end: usize, dst: usize) {
        self.copy_within(from..end, dst);
    }
}

struct WindowJumplist<'a, 'w> {
    win: &'a mut LiveWindowMut<'w>,
}

impl JumplistStorage for WindowJumplist<'_, '_> {
    fn cap(&self) -> usize {
        JUMPLIST_CAPACITY
    }
    fn get(&self, idx: usize) -> ExtendedMark {
        self.win.as_ref().read(win_jumplist_entry_offset(idx))
    }
    fn set(&mut self, idx: usize, mark: ExtendedMark) {
        self.win.write(win_jumplist_entry_offset(idx), mark);
    }
}

fn with_window_jumplist_mut<R>(
    w: &mut LiveWindowMut<'_>,
    f: impl FnOnce(&mut WindowJumplist<'_, '_>, &mut i32, &mut i32) -> R,
) -> R {
    let mut len = w.read(win::JUMPLIST_LEN);
    let mut idx = w.read(win::JUMPLIST_IDX);
    let res = {
        let mut store = WindowJumplist { win: w };
        f(&mut store, &mut len, &mut idx)
    };
    w.write(win::JUMPLIST_LEN, len);
    w.write(win::JUMPLIST_IDX, idx);
    res
}

/// Safe abstraction over fixed-size tagstack entry storage (byte slices in tests or `win_T`).
trait TagstackStorage {
    fn len_cap(&self) -> usize;
    fn copy_entry(&mut self, from: usize, to: usize);
}

#[cfg(test)]
struct ByteTagstack<'a> {
    buf: &'a mut [u8],
    entry_size: usize,
}

#[cfg(test)]
impl TagstackStorage for ByteTagstack<'_> {
    fn len_cap(&self) -> usize {
        self.buf.len().checked_div(self.entry_size).unwrap_or(0)
    }
    fn copy_entry(&mut self, from: usize, to: usize) {
        let es = self.entry_size;
        self.buf.copy_within(from * es..(from + 1) * es, to * es);
    }
}

impl TagstackStorage for LiveWindowMut<'_> {
    fn len_cap(&self) -> usize {
        TAGSTACK_CAPACITY
    }
    fn copy_entry(&mut self, from: usize, to: usize) {
        let entry = self.as_ref().read(win_tag_entry_offset(from));
        self.write(win_tag_entry_offset(to), entry);
    }
}

#[inline]
fn msg_ext_set_list_cmd() {
    crate::input::msg_ext_set_kind(c"list_cmd");
}

#[inline]
fn msg_puts_title_cstr(s: &CStr) {
    crate::input::msg_puts_title(s);
}

#[inline]
fn msg_puts_cstr(s: &CStr) {
    crate::input::msg_puts(s);
}

#[inline]
fn msg_putchar(c: i32) {
    crate::input::msg_putchar(c);
}

#[inline]
fn msg_outtrans(s: &CStr, attr: i32, file: bool) {
    crate::input::msg_outtrans(s, attr, file);
}

#[inline]
fn msg_filtered(s: Option<&CStr>) -> bool {
    crate::input::msg_filtered(s)
}

#[inline]
fn default_view() -> View {
    View {
        top_offset: MAXCOL,
        skipcol: 0,
    }
}

#[path = "marks_retired.rs"]
pub mod retired;
#[path = "edit_upcall_exports.rs"]
pub mod upcall_exports;

fn less(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn same(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
#[inline]
const fn zero_pos() -> Position {
    Position {
        line: 0,
        col: 0,
        extra: 0,
    }
}

fn empty_mark(timestamp: u64) -> Mark {
    Mark {
        position: zero_pos(),
        number: 0,
        timestamp,
        view: default_view(),
        additional: ptr::null_mut(),
    }
}

fn empty_extended_mark() -> ExtendedMark {
    ExtendedMark {
        mark: empty_mark(0),
        name: ptr::null_mut(),
    }
}
pub fn reovim_free_fmark(m: Mark) {
    xfree_ptr(m.additional);
}
use reovim_free_fmark as free_mark;

pub fn reovim_free_xfmark(m: ExtendedMark) {
    xfree_ptr(m.name.cast());
    free_mark(m.mark);
}
use reovim_free_xfmark as free_extended;

pub fn reovim_clear_fmark(m: &mut Mark, time: u64) {
    let old = core::mem::replace(m, empty_mark(time));
    free_mark(old);
}
use reovim_clear_fmark as clear_mark;

fn set_mark(m: &mut Mark, p: Position, num: i32, view: View) {
    let timestamp = os_time_now();
    *m = Mark {
        position: p,
        number: num,
        timestamp,
        view,
        additional: ptr::null_mut(),
    };
}
fn make_mark(p: Position, num: i32, view: View) -> Mark {
    let mut m = empty_mark(0);
    set_mark(&mut m, p, num, view);
    m
}
fn pos_to_scratch_mark(num: i32, p: Position) -> *mut Mark {
    with_scratch_mark(|target| {
        target.number = num;
        target.position = p;
    })
}
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_pos_to_mark(b: *mut c_void, m: *mut Mark, p: Position) -> *mut Mark {
    // SAFETY: Caller supplies null or a live `buf_T*` `b` and null or valid writable `*mut Mark` `m`.
    let (num, target) = unsafe {
        (
            BufferRef::from_raw(b).map_or(0, |br| br.as_live().number()),
            m.as_mut(),
        )
    };
    if let Some(mark) = target {
        mark.number = num;
        mark.position = p;
        mark
    } else {
        pos_to_scratch_mark(num, p)
    }
}
fn api_string(s: &[u8]) -> ApiString {
    ApiString {
        data: if s.is_empty() {
            ptr::null_mut()
        } else {
            s.as_ptr().cast_mut().cast()
        },
        size: s.len(),
    }
}
fn do_markset_autocmd(c: i8, pos: Position, b: BufferRef) {
    // SAFETY: Single-threaded editor runtime; autocmd registry is initialized.
    if !unsafe { crate::autocmd::dispatch::reovim_autocmd_has_event(EVENT_MARKSET) } {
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
    // SAFETY: `name` and `obj` live for the synchronous `reovim_autocmd_defer` call and `b` is a live buffer.
    unsafe {
        crate::autocmd::context::reovim_autocmd_defer(
            EVENT_MARKSET,
            name.as_mut_ptr(),
            ptr::null_mut(),
            -3,
            b.as_ptr(),
            ptr::null_mut(),
            ptr::from_mut(&mut obj).cast(),
        );
    }
}
fn update_buf_mark(
    b: &mut LiveBufferMut<'_>,
    offset: FieldOffset<BufferTag, Mark>,
    p: Position,
    num: i32,
    view: View,
) {
    free_mark(b.read(offset));
    b.write(offset, make_mark(p, num, view));
}
fn setmark_pos_live(c: i32, pos: Position, p_is_curwin_cursor: bool, num: i32, view: View) -> i32 {
    let Ok(key) = u8::try_from(c) else {
        return 0;
    };
    if matches!(key, b'\'' | b'`') {
        if p_is_curwin_cursor {
            setpcmark();
            if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
                let pcmark = w.read(win::PCMARK);
                w.write(win::PREV_PCMARK, pcmark);
            }
        } else if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
            w.write(win::PCMARK, pos);
        }
        return 1;
    }
    let Some(mut b) = find_buf_live_mut(num) else {
        return 0;
    };
    let b_raw = b.raw();
    let buf_num = b.as_ref().number();
    match key {
        b'"' => update_buf_mark(&mut b, BUF_LAST_CURSOR, pos, buf_num, view),
        b'[' => b.write(buf::OP_START, pos),
        b']' => b.write(buf::OP_END, pos),
        b'<' | b'>' => {
            b.write(
                if key == b'<' {
                    BUF_VISUAL_START
                } else {
                    BUF_VISUAL_END
                },
                pos,
            );
            if b.read(BUF_VISUAL_MODE) == 0 {
                b.write(BUF_VISUAL_MODE, i32::from(b'v'));
            }
        }
        b':' if is_prompt_buf(b.as_ref()) => {
            update_buf_mark(&mut b, BUF_PROMPT_MARK, pos, buf_num, view);
            return 1;
        }
        b'a'..=b'z' => {
            update_buf_mark(
                &mut b,
                buf_named_mark_offset(usize::from(key - b'a')),
                pos,
                num,
                view,
            );
        }
        b'A'..=b'Z' | b'0'..=b'9' => {
            let Some(index) = global_mark_index(key) else {
                return 0;
            };
            let prev = global_mark_read(index);
            free_extended(prev);
            global_mark_write(
                index,
                ExtendedMark {
                    mark: make_mark(pos, num, view),
                    name: ptr::null_mut(),
                },
            );
        }
        _ => return 0,
    }
    do_markset_autocmd(key as i8, pos, b_raw);
    1
}
/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_setmark_pos(c: i32, p: *mut Position, num: i32, view: *mut View) -> i32 {
    if c < 0 {
        return 0;
    }
    // SAFETY: Caller passes null or readable `Position` pointer `p` and null or valid `View` pointer `view`.
    let (pos_opt, view_val) = unsafe {
        (
            p.as_ref().copied(),
            view.as_ref().copied().unwrap_or_else(default_view),
        )
    };
    let Some(pos) = pos_opt else {
        return 0;
    };
    let p_is_curwin_cursor =
        crate::value::window::host::curwin_live().is_some_and(|w| p == w.field_ptr(win::CURSOR));
    setmark_pos_live(c, pos, p_is_curwin_cursor, num, view_val)
}
/// Removes all jumplist entries for buffer `num` in place, adjusting `len` and `idx`
/// and invoking `on_drop` on each removed entry.
fn jumplist_forget_file_slice<S: JumplistStorage + ?Sized>(
    items: &mut S,
    len: &mut i32,
    idx: &mut i32,
    num: i32,
    mut on_drop: impl FnMut(ExtendedMark),
) {
    let mut cur_len = ((*len).max(0) as usize).min(items.cap());
    for i in (0..cur_len).rev() {
        let entry = items.get(i);
        if entry.mark.number == num {
            on_drop(entry);
            if *idx > i as i32 {
                *idx -= 1;
            }
            cur_len -= 1;
            items.shift_left(i + 1, cur_len + 1, i);
        }
    }
    *len = cur_len as i32;
}

/// Removes matching fixed-size tagstack entries from `store` in place, adjusting `len` and `idx`.
fn tagstack_forget_entries<S: TagstackStorage>(
    store: &mut S,
    len: &mut i32,
    idx: &mut i32,
    mut is_match: impl FnMut(&S, usize) -> bool,
    mut on_drop: impl FnMut(&mut S, usize),
) {
    let mut cur_len = ((*len).max(0) as usize).min(store.len_cap());
    for i in (0..cur_len).rev() {
        if is_match(store, i) {
            on_drop(store, i);
            if *idx > i as i32 {
                *idx -= 1;
            }
            cur_len -= 1;
            for j in i..cur_len {
                store.copy_entry(j + 1, j);
            }
        }
    }
    *len = cur_len as i32;
}

/// Removes matching fixed-size tagstack entries from `buf` in place, adjusting `len` and `idx`.
#[cfg(test)]
fn tagstack_forget_file_bytes(
    buf: &mut [u8],
    entry_size: usize,
    len: &mut i32,
    idx: &mut i32,
    mut is_match: impl FnMut(&[u8]) -> bool,
    mut on_drop: impl FnMut(&mut [u8]),
) {
    let mut store = ByteTagstack { buf, entry_size };
    tagstack_forget_entries(
        &mut store,
        len,
        idx,
        |s, i| {
            let start = i * s.entry_size;
            is_match(&s.buf[start..start + s.entry_size])
        },
        |s, i| {
            let start = i * s.entry_size;
            on_drop(&mut s.buf[start..start + s.entry_size]);
        },
    );
}

/// Reserves and returns the slot index for a new jumplist entry in the 100-slot ring,
/// truncating forward entries in stack mode (`jumpoptions=stack`) and evicting slot 0 when full.
fn jumplist_push_slot<S: JumplistStorage + ?Sized>(
    items: &mut S,
    len: &mut i32,
    idx: &mut i32,
    stack_mode: bool,
    mut on_evict: impl FnMut(ExtendedMark),
) -> usize {
    let cap = items.cap();
    if stack_mode && *idx < *len - 1 {
        *len = *idx + 1;
    }
    *len += 1;
    if *len > cap as i32 {
        *len = cap as i32;
        on_evict(items.get(0));
        items.shift_left(1, cap, 0);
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

/// Compacts a jumplist in place by deduplicating `(number, line)` entries (respecting
/// `stack_mode`), remapping `idx`, and invoking `on_free` with the dropped entry's `name`.
fn compact_jumplist_slice<S: JumplistStorage + ?Sized>(
    items: &mut S,
    len: &mut i32,
    idx: &mut i32,
    stack_mode: bool,
    mut on_free: impl FnMut(*mut u8),
) {
    let cur_len = ((*len).max(0) as usize).min(items.cap());
    let mut to = 0usize;
    for from in 0..cur_len {
        if *idx == from as i32 {
            *idx = to as i32;
        }
        let cur = items.get(from);
        let num = cur.mark.number;
        let line = cur.mark.position.line;
        let dup_pos = if num != 0 {
            (from + 1..cur_len).find(|&next| {
                let entry = items.get(next);
                entry.mark.number == num && entry.mark.position.line == line
            })
        } else {
            None
        };
        let mustfree = dup_pos.is_some_and(|i| i == from + 1 || !stack_mode);
        if mustfree {
            on_free(cur.name);
        } else {
            if to != from {
                items.set(to, cur);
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
fn should_drop_trailing_jumplist_entry<S: JumplistStorage + ?Sized>(
    items: &S,
    len: i32,
    idx: i32,
    cur_buf_num: i32,
    cur_line: i32,
) -> bool {
    if len <= 0 || idx != len {
        return false;
    }
    let pos = (len - 1) as usize;
    if pos >= items.cap() {
        return false;
    }
    let last = items.get(pos);
    last.mark.number == cur_buf_num && last.mark.position.line == cur_line
}

fn mark_jumplist_forget_file_live(w: &mut LiveWindowMut<'_>, num: i32) {
    if w.read(win::JUMPLIST_LEN) <= 0 {
        return;
    }
    with_window_jumplist_mut(w, |items, len, idx| {
        jumplist_forget_file_slice(items, len, idx, num, free_extended);
    });
}

pub fn reovim_mark_jumplist_forget_file(w: WindowRef, num: i32) {
    let mut live_w = win_live_mut(w);
    mark_jumplist_forget_file_live(&mut live_w, num);
}
use reovim_mark_jumplist_forget_file as mark_jumplist_forget_file;

fn tagstack_clear_entry_live(w: &mut LiveWindowMut<'_>, idx: usize) {
    let ptr = w.field_ptr(win_tag_entry_offset(idx)).cast();
    // SAFETY: `ptr` points to live `taggy_T` slot `idx < TAGSTACK_CAPACITY` inside `win_T.w_tagstack`.
    unsafe {
        crate::upcalls_features::reovim_upcall_feat_tag_tagstack_clear_entry(ptr);
    }
}

pub fn reovim_mark_forget_file(w: WindowRef, num: i32) {
    let mut live_w = win_live_mut(w);
    mark_jumplist_forget_file_live(&mut live_w, num);
    let mut len = live_w.as_ref().read(win::TAGSTACK_LEN);
    if len <= 0 {
        return;
    }
    let mut idx = live_w.as_ref().read(win::TAGSTACK_INDEX);
    tagstack_forget_entries(
        &mut live_w,
        &mut len,
        &mut idx,
        |win, i| win.as_ref().read(win_tag_fnum_offset(i)) == num,
        tagstack_clear_entry_live,
    );
    live_w.write(win::TAGSTACK_LEN, len);
    live_w.write(win::TAGSTACK_INDEX, idx);
}
use reovim_mark_forget_file as mark_forget_file;

pub fn reovim_setpcmark() {
    if reovim_base::editor_globals::global_busy() != 0
        || reovim_base::editor_globals::listcmd_busy()
        || command_flags() & CMDMOD_KEEPJUMPS != 0
    {
        return;
    }
    let Some(mut w) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let prev_pc = w.read(win::PCMARK);
    w.write(win::PREV_PCMARK, prev_pc);
    let mut p = w.read(win::CURSOR);
    if p.line == 0 {
        p.line = 1;
    }
    w.write(win::PCMARK, p);
    let stack_mode = jump_flags() & JOP_STACK != 0;
    let slot = with_window_jumplist_mut(&mut w, |items, len, idx| {
        jumplist_push_slot(items, len, idx, stack_mode, free_extended)
    });
    let view = View {
        top_offset: p.line - w.read(win::TOPLINE),
        skipcol: w.read(win::SKIPCOL),
    };
    let buf_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    w.write(
        win_jumplist_entry_offset(slot),
        ExtendedMark {
            mark: make_mark(p, buf_num, view),
            name: ptr::null_mut(),
        },
    );
}
use reovim_setpcmark as setpcmark;

pub fn reovim_checkpcmark() {
    let Some(mut w) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let prev = w.read(win::PREV_PCMARK);
    let p = w.read(win::PCMARK);
    if prev.line != 0 && (same(p, w.read(win::CURSOR)) || p.line == 0) {
        w.write(win::PCMARK, prev);
    }
    w.write(win::PREV_PCMARK, Position { line: 0, ..prev });
}
use reovim_checkpcmark as checkpcmark;

pub fn reovim_get_changelist(b: BufferRef, w: WindowRef, count: i32) -> *mut Mark {
    let (mut live_b, mut live_w) = (buf_live_mut(b), win_live_mut(w));
    let len = live_b.as_ref().read(buf::CHANGE_COUNT);
    let idx = live_w.as_ref().read(win::CHANGELIST_INDEX);
    let Some(new) = changelist_step(idx, len, count) else {
        return ptr::null_mut();
    };
    live_w.write(win::CHANGELIST_INDEX, new);
    let offset = buf_change_mark_offset(new as usize);
    let mut m = live_b.as_ref().read(offset);
    m.number = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    live_b.write(offset, m);
    live_b.field_ptr(offset)
}
use reovim_get_changelist as get_changelist;

fn cleanup_jumplist_live(w: &mut LiveWindowMut<'_>, loadfiles: bool) {
    let cur_len = w.as_ref().read(win::JUMPLIST_LEN).max(0) as usize;
    if cur_len == 0 {
        return;
    }
    if loadfiles {
        for i in 0..cur_len.min(JUMPLIST_CAPACITY) {
            let m = w.as_ref().read(win_jumplist_entry_offset(i));
            if m.mark.number == 0 && m.mark.position.line != 0 {
                fname2fnum_ptr(m.name);
            }
        }
    }
    let stack_mode = jump_flags() & JOP_STACK != 0;
    let cur_buf_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    let cur_line = w.as_ref().read(win::CURSOR).line;
    with_window_jumplist_mut(w, |items, len, idx| {
        compact_jumplist_slice(items, len, idx, stack_mode, |name| xfree_ptr(name.cast()));
        if loadfiles
            && should_drop_trailing_jumplist_entry(items, *len, *idx, cur_buf_num, cur_line)
        {
            xfree_ptr(items.get((*len - 1) as usize).name.cast());
            *len -= 1;
            *idx -= 1;
        }
    });
}

pub fn reovim_cleanup_jumplist(w: WindowRef, loadfiles: bool) {
    let mut live_w = win_live_mut(w);
    cleanup_jumplist_live(&mut live_w, loadfiles);
}
use reovim_cleanup_jumplist as cleanup_jumplist;

pub fn reovim_get_jumplist(w: WindowRef, mut count: i32) -> *mut Mark {
    let mut live_w = win_live_mut(w);
    cleanup_jumplist_live(&mut live_w, true);
    if live_w.as_ref().read(win::JUMPLIST_LEN) == 0 {
        return ptr::null_mut();
    }
    // setpcmark() appends to (and may dedupe or truncate) this jumplist, so the
    // length and index are read from the window each time, never kept across it.
    loop {
        let len = live_w.as_ref().read(win::JUMPLIST_LEN);
        let mut idx = live_w.as_ref().read(win::JUMPLIST_IDX);
        if idx.wrapping_add(count) < 0 || idx.wrapping_add(count) >= len {
            return ptr::null_mut();
        }
        if idx == len {
            // First CTRL-O/CTRL-I after a jump: add the cursor position, then
            // skip the new entry.
            setpcmark();
            idx = live_w.as_ref().read(win::JUMPLIST_IDX) - 1;
            live_w.write(win::JUMPLIST_IDX, idx);
            if idx.wrapping_add(count) < 0 {
                return ptr::null_mut();
            }
        }
        idx += count;
        live_w.write(win::JUMPLIST_IDX, idx);
        let offset = win_jumplist_entry_offset(idx as usize);
        let m = live_w.as_ref().read(offset);
        if m.mark.number == 0 {
            fname2fnum_ptr(m.name);
        }
        let resolved = live_w.as_ref().read(offset);
        let cur_buf_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
        if resolved.mark.number != cur_buf_num
            && crate::value::window::reovim_buflist_findnr(resolved.mark.number).is_null()
        {
            count += if count < 0 { -1 } else { 1 };
            continue;
        }
        return live_w.field_ptr(offset).cast();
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
    let index = u8::try_from(name)
        .ok()
        .and_then(global_mark_index)
        .unwrap_or(0);
    if resolve {
        let cur = global_mark_read(index);
        if cur.mark.number == 0 {
            fname2fnum_ptr(cur.name);
        }
    }
    global_mark_ptr(index)
}
use reovim_mark_get_global as mark_get_global;

pub fn reovim_mark_get_visual(b: BufferRef, name: i32) -> *mut Mark {
    if name != i32::from(b'<') && name != i32::from(b'>') {
        return ptr::null_mut();
    }
    let live_b = buf_live_mut(b);
    let start = live_b.as_ref().read(BUF_VISUAL_START);
    let end = live_b.as_ref().read(BUF_VISUAL_END);
    let visual_mode = live_b.as_ref().read(BUF_VISUAL_MODE);
    let p = select_visual_mark_position(start, end, visual_mode, name == i32::from(b'<'));
    pos_to_scratch_mark(live_b.as_ref().number(), p)
}
use reovim_mark_get_visual as mark_get_visual;

fn find_motion_mark(name: i32) -> bool {
    let Ok(key) = u8::try_from(name) else {
        return false;
    };
    match key {
        b'{' | b'}' => {
            let mut inclusive = false;
            crate::value::textobject::find_paragraph(
                &mut inclusive,
                if key == b'}' { 1 } else { -1 },
                1,
                0,
                false,
            )
        }
        b'(' | b')' => {
            crate::value::textobject_retired::findsent(if key == b')' { 1 } else { -1 }, 1) != 0
        }
        _ => false,
    }
}

pub fn reovim_mark_get_motion(b: BufferRef, w: WindowRef, name: i32) -> *mut Mark {
    let Some(curwin) = crate::value::window::host::curwin_live_mut() else {
        return ptr::null_mut();
    };
    let saved = curwin.read(win::CURSOR);
    let busy = reovim_base::editor_globals::listcmd_busy();
    reovim_base::editor_globals::set_listcmd_busy(true);
    let found = find_motion_mark(name);
    let m = if found {
        let (live_b, live_w) = (buf_live_mut(b), win_live_mut(w));
        pos_to_scratch_mark(live_b.as_ref().number(), live_w.as_ref().read(win::CURSOR))
    } else {
        ptr::null_mut()
    };
    if let Some(mut curwin_after) = crate::value::window::host::curwin_live_mut() {
        curwin_after.write(win::CURSOR, saved);
    }
    reovim_base::editor_globals::set_listcmd_busy(busy);
    m
}
use reovim_mark_get_motion as mark_get_motion;

pub fn reovim_mark_get_local(b: BufferRef, w: WindowRef, name: i32) -> *mut Mark {
    let Ok(key) = u8::try_from(name) else {
        return ptr::null_mut();
    };
    let (mut live_b, live_w) = (buf_live_mut(b), win_live_mut(w));
    let buf_num = live_b.as_ref().number();
    let set_buf_mark_number = |lb: &mut LiveBufferMut<'_>, off: FieldOffset<BufferTag, Mark>| {
        let mut mk = lb.read(off);
        mk.number = buf_num;
        lb.write(off, mk);
        lb.field_ptr(off)
    };
    match key {
        b'a'..=b'z' => {
            set_buf_mark_number(&mut live_b, buf_named_mark_offset(usize::from(key - b'a')))
        }
        b'[' | b']' => {
            let pos = live_b.as_ref().read(if key == b'[' {
                buf::OP_START
            } else {
                buf::OP_END
            });
            pos_to_scratch_mark(buf_num, pos)
        }
        b'<' | b'>' => reovim_mark_get_visual(b, name),
        b'\'' | b'`' => pos_to_scratch_mark(buf_num, live_w.as_ref().read(win::PCMARK)),
        b'"' => set_buf_mark_number(&mut live_b, BUF_LAST_CURSOR),
        b'^' => set_buf_mark_number(&mut live_b, BUF_LAST_INSERT),
        b'.' => set_buf_mark_number(&mut live_b, BUF_LAST_CHANGE),
        b':' if is_prompt_buf(live_b.as_ref()) => set_buf_mark_number(&mut live_b, BUF_PROMPT_MARK),
        _ => reovim_mark_get_motion(b, w, name),
    }
}
use reovim_mark_get_local as mark_get_local;

fn mark_get_live(b: BufferRef, w: Option<WindowRef>, flags: i32, name: i32) -> *mut Mark {
    let Ok(key) = u8::try_from(name) else {
        return ptr::null_mut();
    };
    let buf_num = buf_live_mut(b).as_ref().number();
    if let Some(index) = global_mark_index(key) {
        let ptr = mark_get_global(flags != MARK_GET_NO_RESOLVE, name);
        if flags == 0 && global_mark_read(index).mark.number != buf_num {
            return pos_to_scratch_mark(buf_num, zero_pos());
        }
        return ptr.cast::<Mark>();
    }
    if (1..126).contains(&name)
        && let Some(win) = w
    {
        mark_get_local(b, win, name)
    } else {
        ptr::null_mut()
    }
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_get(
    b: *mut c_void,
    w: *mut c_void,
    out: *mut Mark,
    flags: i32,
    name: i32,
) -> *mut Mark {
    let Some(b_ref) = BufferRef::from_raw(b) else {
        return ptr::null_mut();
    };
    let m = mark_get_live(b_ref, WindowRef::from_raw(w), flags, name);
    if !out.is_null() && !m.is_null() {
        // SAFETY: `m` and `out` are non-null valid `Mark` pointers on the main editor thread.
        unsafe {
            ptr::copy(m, out, 1);
        }
        out
    } else {
        m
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
    const fn as_cstr(self) -> &'static CStr {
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

fn validate_buf_line_bounds(line: i32, buf_lines: Option<i32>) -> Result<(), MarkCheckError> {
    if buf_lines.is_some_and(|max| line > max) {
        Err(MarkCheckError::PastEnd)
    } else {
        Ok(())
    }
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_check_line_bounds(
    b: *mut c_void,
    m: *mut Mark,
    error: *mut *const u8,
) -> bool {
    // SAFETY: Caller passes null or live `buf_T*` `b`, null or readable `*const Mark` `m`, and null or writable `error`.
    let (buf_lines, mark_opt, error_out) = unsafe {
        (
            LiveBuffer::from_raw(b).map(LiveBuffer::line_count),
            m.as_ref(),
            error.as_mut(),
        )
    };
    let Some(mark) = mark_opt else {
        return false;
    };
    if let Err(err) = validate_buf_line_bounds(mark.position.line, buf_lines) {
        if let Some(err_out) = error_out {
            *err_out = err.as_ptr();
        }
        return false;
    }
    true
}
use reovim_mark_check_line_bounds as check_bounds;

fn mark_check_opt(mark: Option<(i32, i32)>) -> Result<(), Option<MarkCheckError>> {
    let cur = crate::value::window::host::curbuf_live();
    let cur_fnum = cur.map_or(0, LiveBuffer::number);
    let cur_lines = cur.map(LiveBuffer::line_count);
    validate_mark_position(mark, cur_fnum, cur_lines)
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_check(m: *mut Mark, error: *mut *const u8) -> bool {
    // SAFETY: Caller passes null or readable `*const Mark` `m` and null or writable `error`.
    let (mark, error_out) = unsafe {
        (
            m.as_ref().map(|r| (r.position.line, r.number)),
            error.as_mut(),
        )
    };
    match mark_check_opt(mark) {
        Ok(()) => true,
        Err(Some(code)) => {
            if let Some(err_out) = error_out {
                *err_out = code.as_ptr();
            }
            false
        }
        Err(None) => false,
    }
}
use reovim_mark_check as mark_check;

fn switch_to_mark_buf(m: &Mark, pcmark: bool) -> i32 {
    let cur_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    if m.number != cur_num {
        // SAFETY: Single-threaded editor runtime; `buflist_getfile` validates `m.number`.
        if unsafe {
            crate::value::window::reovim_buflist_getfile(
                m.number,
                m.position.line,
                i32::from(pcmark),
                0,
            )
        } == 1
        {
            4
        } else {
            2
        }
    } else {
        0
    }
}

fn emit_mark_check_error(err: MarkCheckError) {
    // SAFETY: `err.as_ptr()` points to a static NUL-terminated error message.
    unsafe {
        (crate::value::typval_retired::reovim_value_message)(err.as_ptr());
    }
}

pub fn reovim_mark_view_restore(m: Option<&Mark>) {
    let Some(m) = m else {
        return;
    };
    if m.view.top_offset < 0 {
        return;
    }
    let top = m.position.line - m.view.top_offset;
    if top < 1 {
        return;
    }
    let Some(mut curwin) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let curwin_raw = curwin.raw();
    let w_ptr = curwin.as_ptr();
    // SAFETY: `w_ptr` is the live `curwin` pointer and `top >= 1`.
    let has_fold = unsafe {
        host::topline(w_ptr, top);
        m.view.skipcol > 0
            && crate::fold::reovim_fold_has(w_ptr, top, ptr::null_mut(), ptr::null_mut())
    };
    let skip = if m.view.skipcol > 0
        && !has_fold
        && m.view.skipcol < crate::cursor::plines::linetabsize_eol(curwin_raw, top)
    {
        m.view.skipcol
    } else {
        0
    };
    curwin.write(win::SKIPCOL, skip);
}
use reovim_mark_view_restore as mark_view_restore;

pub(crate) fn mark_move_to_opt(mark: Option<Mark>, flags: i32) -> i32 {
    if let Err(maybe_err) = mark_check_opt(mark.map(|m| (m.position.line, m.number))) {
        if let Some(err) = maybe_err {
            emit_mark_check_error(err);
        }
        return FMOVE_FAILED;
    }
    let moved_copy = mark.expect("validated non-None mark");
    let mut result = FMOVE_OK;
    let cur_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    if moved_copy.number != cur_num {
        result |= switch_to_mark_buf(&moved_copy, flags & FMOVE_NO_PCMARK == 0);
        if result & FMOVE_FAILED != 0 {
            return result;
        }
        if crate::value::window::host::curbuf_live()
            .is_some_and(|b| moved_copy.position.line > b.line_count())
        {
            emit_mark_check_error(MarkCheckError::PastEnd);
            return result | FMOVE_FAILED;
        }
    } else if flags & FMOVE_SET_PCMARK != 0 {
        setpcmark();
    }
    let Some(mut curwin) = crate::value::window::host::curwin_live_mut() else {
        return result;
    };
    let prev = curwin.read(win::CURSOR);
    let pos = moved_copy.position;
    curwin.write(win::CURSOR, pos);
    if flags & FMOVE_FIRST_NONBLANK != 0 {
        crate::input::edit::motion::reovim_beginline(5);
    }
    if prev.line != pos.line {
        result |= FMOVE_LINE_CHANGED | FMOVE_CURSOR_CHANGED;
    }
    if prev.col != pos.col {
        result |= FMOVE_COL_CHANGED | FMOVE_CURSOR_CHANGED;
    }
    if flags & FMOVE_RESTORE_VIEW != 0 {
        mark_view_restore(Some(&moved_copy));
    }
    if result & (FMOVE_BUF_CHANGED | FMOVE_CURSOR_CHANGED) != 0
        && let Some(cw) = crate::value::window::host::curwin_live()
    {
        crate::cursor::check_cursor_lnum(cw.raw());
        crate::cursor::check_cursor_col(cw.raw());
    }
    result
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_move_to(m: *mut Mark, flags: i32) -> i32 {
    // SAFETY: Caller passes null or a valid readable `*const Mark`.
    let mark = unsafe { m.as_ref().copied() };
    mark_move_to_opt(mark, flags)
}
use reovim_mark_move_to as mark_move_to;

/// Pure Safe Rust search over mark positions for the closest mark after (`dir == 1`)
/// or before (`dir != 1`) `start`.
fn find_next_mark_positions(
    positions: impl Iterator<Item = Position>,
    start: Position,
    dir: i32,
    begin: bool,
) -> Option<usize> {
    let mut pos = start;
    if begin {
        pos.col = match dir {
            -1 => 0,
            1 => MAXCOL,
            _ => pos.col,
        };
    }
    let mut best: Option<(usize, Position)> = None;
    for (idx, m_pos) in positions.enumerate() {
        if m_pos.line <= 0 {
            continue;
        }
        let take = if dir == 1 {
            best.is_none_or(|(_, best_pos)| less(m_pos, best_pos)) && less(pos, m_pos)
        } else {
            best.is_none_or(|(_, best_pos)| less(best_pos, m_pos)) && less(m_pos, pos)
        };
        if take {
            best = Some((idx, m_pos));
        }
    }
    best.map(|(idx, _)| idx)
}

#[cfg(test)]
fn find_next_mark(marks: &[Mark], start: Position, dir: i32, begin: bool) -> Option<usize> {
    find_next_mark_positions(marks.iter().map(|m| m.position), start, dir, begin)
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_getnextmark(start: *mut Position, dir: i32, begin: i32) -> *mut Mark {
    // SAFETY: Caller passes null or a valid readable `start` pointer.
    let Some(&start_pos) = (unsafe { start.as_ref() }) else {
        return ptr::null_mut();
    };
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return ptr::null_mut();
    };
    let idx = find_next_mark_positions(
        (0..26).map(|i| curbuf.read(buf_named_mark_pos_offset(i))),
        start_pos,
        dir,
        begin != 0,
    );
    idx.map_or(ptr::null_mut(), |i| {
        curbuf.field_ptr(buf_named_mark_offset(i))
    })
}
use reovim_getnextmark as getnextmark;
fn fmarks_check_one(m: &mut ExtendedMark, name: &CStr, buf_num: i32) -> bool {
    if m.mark.number != 0 || m.name.is_null() {
        return false;
    }
    // SAFETY: `name` is NUL-terminated and `m.name` is a valid NUL-terminated path pointer.
    let same_name =
        unsafe { crate::paths::retired::entry_path_fnamecmp(name.as_ptr().cast(), m.name) == 0 };
    if same_name {
        m.mark.number = buf_num;
        xfree_ptr(m.name.cast());
        m.name = ptr::null_mut();
        true
    } else {
        false
    }
}

pub fn reovim_fmarks_check_names(b: BufferRef) {
    let live_b = buf_live_mut(b);
    let name_ptr = live_b.as_ref().read(buf::FULL_NAME);
    let Some(name_cstr) = cstr_from_raw(name_ptr) else {
        return;
    };
    let buf_num = live_b.as_ref().number();
    for i in 0..GLOBAL_MARKS_COUNT {
        let mut m = global_mark_read(i);
        if fmarks_check_one(&mut m, name_cstr, buf_num) {
            global_mark_write(i, m);
        }
    }
    let mut w_opt = crate::value::window::host::firstwin_live_mut();
    while let Some(mut w) = w_opt {
        let len = (w.as_ref().read(win::JUMPLIST_LEN).max(0) as usize).min(JUMPLIST_CAPACITY);
        for i in 0..len {
            let off = win_jumplist_entry_offset(i);
            let mut m = w.as_ref().read(off);
            if fmarks_check_one(&mut m, name_cstr, buf_num) {
                w.write(off, m);
            }
        }
        w_opt = w.into_next();
    }
}
use reovim_fmarks_check_names as fmarks_check_names;

fn clear_buf_mark_slot(b: &mut LiveBufferMut<'_>, off: FieldOffset<BufferTag, Mark>, time: u64) {
    let mut m = b.as_ref().read(off);
    clear_mark(&mut m, time);
    b.write(off, m);
}

pub fn reovim_clrallmarks(b: BufferRef, time: u64) {
    let mut live_b = buf_live_mut(b);
    for i in 0..26 {
        clear_buf_mark_slot(&mut live_b, buf_named_mark_offset(i), time);
    }
    clear_buf_mark_slot(&mut live_b, BUF_LAST_CURSOR, time);
    let mut last_cur = live_b.as_ref().read(BUF_LAST_CURSOR);
    last_cur.position.line = 1;
    live_b.write(BUF_LAST_CURSOR, last_cur);
    clear_buf_mark_slot(&mut live_b, BUF_LAST_INSERT, time);
    clear_buf_mark_slot(&mut live_b, BUF_LAST_CHANGE, time);
    let mut op_start = live_b.as_ref().read(buf::OP_START);
    op_start.line = 0;
    live_b.write(buf::OP_START, op_start);
    let mut op_end = live_b.as_ref().read(buf::OP_END);
    op_end.line = 0;
    live_b.write(buf::OP_END, op_end);
    let change_count =
        (live_b.as_ref().read(buf::CHANGE_COUNT).max(0) as usize).min(CHANGELIST_CAPACITY);
    for i in 0..change_count {
        clear_buf_mark_slot(&mut live_b, buf_change_mark_offset(i), time);
    }
    live_b.write(buf::CHANGE_COUNT, 0);
}
use reovim_clrallmarks as clrallmarks;

pub fn reovim_copy_jumplist(from: WindowRef, to: WindowRef) {
    let (live_from, mut live_to) = (win_live_mut(from), win_live_mut(to));
    let len = live_from.as_ref().read(win::JUMPLIST_LEN);
    let count = (len.max(0) as usize).min(JUMPLIST_CAPACITY);
    for i in 0..count {
        let off = win_jumplist_entry_offset(i);
        let mut entry = live_from.as_ref().read(off);
        if !entry.name.is_null() {
            entry.name = dup_cstr_ptr(entry.name);
        }
        live_to.write(off, entry);
    }
    live_to.write(win::JUMPLIST_LEN, len);
    live_to.write(
        win::JUMPLIST_IDX,
        live_from.as_ref().read(win::JUMPLIST_IDX),
    );
}
use reovim_copy_jumplist as copy_jumplist;

fn next_jumplist_entry(
    w: LiveWindow<'_>,
    cur_iter: *const c_void,
) -> (ExtendedMark, *const c_void) {
    let len = (w.read(win::JUMPLIST_LEN).max(0) as usize).min(JUMPLIST_CAPACITY);
    let idx = if cur_iter.is_null() {
        Some(0)
    } else {
        (0..len).find(|&i| {
            w.field_ptr(win_jumplist_entry_offset(i))
                .cast_const()
                .cast()
                == cur_iter
        })
    };
    let Some(idx) = idx.filter(|&i| i < len) else {
        return (empty_extended_mark(), ptr::null());
    };
    let entry = w.read(win_jumplist_entry_offset(idx));
    let next = if idx + 1 < len {
        w.field_ptr(win_jumplist_entry_offset(idx + 1))
            .cast_const()
            .cast()
    } else {
        ptr::null()
    };
    (entry, next)
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_jumplist_iter(
    iter: *const c_void,
    w: *mut c_void,
    out: *mut ExtendedMark,
) -> *const c_void {
    let Some(w_ref) = WindowRef::from_raw(w) else {
        return ptr::null();
    };
    // SAFETY: `w_ref` is a live `win_T` and `out` is null or writable on the main editor thread.
    let (live_w, out_opt) = unsafe { (w_ref.as_live(), out.as_mut()) };
    let Some(out_ref) = out_opt else {
        return ptr::null();
    };
    let (entry, next) = next_jumplist_entry(live_w, iter);
    *out_ref = entry;
    next
}
use reovim_mark_jumplist_iter as mark_jumplist_iter;

fn find_next_set_global_index(start: usize, is_set: impl Fn(usize) -> bool) -> Option<usize> {
    (start..GLOBAL_MARKS_COUNT).find(|&idx| is_set(idx))
}

fn next_global_mark_entry(cur_iter: *const c_void) -> Option<(u8, ExtendedMark, *const c_void)> {
    let start_index = if cur_iter.is_null() {
        0
    } else {
        (0..GLOBAL_MARKS_COUNT).find(|&i| global_mark_ptr(i).cast_const().cast() == cur_iter)?
    };
    let index =
        find_next_set_global_index(start_index, |i| global_mark_read(i).mark.position.line != 0)?;
    let ch = global_mark_char(index).unwrap_or(0);
    let mark = global_mark_read(index);
    let next =
        find_next_set_global_index(index + 1, |i| global_mark_read(i).mark.position.line != 0)
            .map_or(ptr::null(), |next_idx| {
                global_mark_ptr(next_idx).cast_const().cast()
            });
    Some((ch, mark, next))
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_global_iter(
    iter: *const c_void,
    name: *mut c_char,
    out: *mut ExtendedMark,
) -> *const c_void {
    // SAFETY: Caller passes null or writable `name` and `out` pointers.
    let (name_opt, out_opt) = unsafe { (name.as_mut(), out.as_mut()) };
    let (Some(name_ref), Some(out_ref)) = (name_opt, out_opt) else {
        return ptr::null();
    };
    *name_ref = 0;
    let Some((ch, mark, next)) = next_global_mark_entry(iter) else {
        return ptr::null();
    };
    *name_ref = ch as c_char;
    *out_ref = mark;
    next
}
use reovim_mark_global_iter as mark_global_iter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufMarkSlot {
    LastCursor,
    LastInsert,
    LastChange,
    Named(u8),
}

impl BufMarkSlot {
    const ALL: [Self; 29] = [
        Self::LastCursor,
        Self::LastInsert,
        Self::LastChange,
        Self::Named(0),
        Self::Named(1),
        Self::Named(2),
        Self::Named(3),
        Self::Named(4),
        Self::Named(5),
        Self::Named(6),
        Self::Named(7),
        Self::Named(8),
        Self::Named(9),
        Self::Named(10),
        Self::Named(11),
        Self::Named(12),
        Self::Named(13),
        Self::Named(14),
        Self::Named(15),
        Self::Named(16),
        Self::Named(17),
        Self::Named(18),
        Self::Named(19),
        Self::Named(20),
        Self::Named(21),
        Self::Named(22),
        Self::Named(23),
        Self::Named(24),
        Self::Named(25),
    ];

    const fn name_char(self) -> u8 {
        match self {
            Self::LastCursor => b'"',
            Self::LastInsert => b'^',
            Self::LastChange => b'.',
            Self::Named(i) => b'a' + i,
        }
    }

    fn offset(self) -> FieldOffset<BufferTag, Mark> {
        match self {
            Self::LastCursor => BUF_LAST_CURSOR,
            Self::LastInsert => BUF_LAST_INSERT,
            Self::LastChange => BUF_LAST_CHANGE,
            Self::Named(i) => buf_named_mark_offset(usize::from(i)),
        }
    }
}

fn next_buffer_mark_slot(
    b: LiveBuffer<'_>,
    cur_iter: *const c_void,
) -> Option<(u8, Mark, *const c_void)> {
    let start_idx = if cur_iter.is_null() {
        0
    } else {
        BufMarkSlot::ALL
            .iter()
            .position(|slot| b.field_ptr(slot.offset()).cast_const().cast() == cur_iter)?
            + 1
    };
    for &slot in &BufMarkSlot::ALL[start_idx..] {
        let m = b.read(slot.offset());
        if m.position.line != 0 {
            return Some((
                slot.name_char(),
                m,
                b.field_ptr(slot.offset()).cast_const().cast(),
            ));
        }
    }
    None
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_mark_buffer_iter(
    iter: *const c_void,
    b: *mut c_void,
    name: *mut c_char,
    out: *mut Mark,
) -> *const c_void {
    let Some(b_ref) = BufferRef::from_raw(b) else {
        return ptr::null();
    };
    // SAFETY: `b_ref` is a live `buf_T` and `name`/`out` are null or writable on the main editor thread.
    let (live_b, name_opt, out_opt) = unsafe { (b_ref.as_live(), name.as_mut(), out.as_mut()) };
    let (Some(name_ref), Some(out_ref)) = (name_opt, out_opt) else {
        return ptr::null();
    };
    *name_ref = 0;
    let Some((ch, mark, next_iter)) = next_buffer_mark_slot(live_b, iter) else {
        return ptr::null();
    };
    *name_ref = ch as c_char;
    *out_ref = mark;
    next_iter
}
use reovim_mark_buffer_iter as mark_buffer_iter;

pub fn reovim_mark_set_global(name: c_char, m: ExtendedMark, update: bool) -> bool {
    let Some(index) = global_mark_index(name as u8) else {
        return false;
    };
    let target = global_mark_read(index);
    if update && m.mark.timestamp <= target.mark.timestamp {
        return false;
    }
    if target.mark.position.line != 0 {
        free_extended(target);
    }
    global_mark_write(index, m);
    true
}
use reovim_mark_set_global as mark_set_global;

pub fn reovim_mark_set_local(name: c_char, b: BufferRef, m: Mark, update: bool) -> bool {
    let mut live_b = buf_live_mut(b);
    let offset = match name as u8 {
        b'a'..=b'z' => buf_named_mark_offset((name as u8 - b'a') as usize),
        b'"' => BUF_LAST_CURSOR,
        b'^' => BUF_LAST_INSERT,
        b':' => BUF_PROMPT_MARK,
        b'.' => BUF_LAST_CHANGE,
        _ => return false,
    };
    let target = live_b.as_ref().read(offset);
    if update && m.timestamp <= target.timestamp {
        return false;
    }
    if target.position.line != 0 {
        free_mark(target);
    }
    live_b.write(offset, m);
    true
}
use reovim_mark_set_local as mark_set_local;

pub fn reovim_free_all_marks() {
    let zeroed = ExtendedMark {
        mark: Mark {
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: View {
                top_offset: 0,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        },
        name: ptr::null_mut(),
    };
    for i in 0..GLOBAL_MARKS_COUNT {
        let m = global_mark_read(i);
        if m.mark.position.line != 0 {
            free_extended(m);
        }
        global_mark_write(i, zeroed);
    }
}
use reovim_free_all_marks as free_all_marks;

/// Pure Safe Rust multibyte column/extra adjustment on a line byte slice.
fn adjust_mb_pos_bytes(
    line: &[u8],
    p: &mut Position,
    is_printable: impl Fn(i32) -> bool,
    ptr_cells: impl Fn(&[u8]) -> i32,
) {
    let col_idx = usize::try_from(p.col).unwrap_or(usize::MAX);
    if line.is_empty() || line.len() < col_idx {
        p.col = 0;
    } else {
        let off = crate::value::mbyte::utf_head_off_slice(line, col_idx);
        p.col -= off as i32;
    }
    let adjusted_idx = usize::try_from(p.col).unwrap_or(0);
    let rest = line.get(adjusted_idx..).unwrap_or(&[]);
    if p.extra == 1 && rest.first().copied().unwrap_or(0) != b'\t' {
        let (_, ch) = crate::utf8::decode_with_length_slice(rest);
        if is_printable(ch) && ptr_cells(rest) > 1 {
            p.extra = 0;
        }
    }
}

pub(crate) fn adjust_mb_pos(b: BufferRef, p: &mut Position) {
    if p.col > 0 || p.extra > 1 {
        crate::cursor::with_buf_line(b, p.line, |line| {
            adjust_mb_pos_bytes(
                line,
                p,
                crate::value::mbyte::isprintc_direct,
                crate::cursor::ptr2cells_slice,
            );
        });
    }
}

pub unsafe fn mark_mb_adjustpos(b: *mut c_void, p: *mut Position) {
    let Some(buf) = BufferRef::from_raw(b) else {
        return;
    };
    // SAFETY: `buf` is a live `buf_T` and `p` is null or a writable `Position` pointer.
    let Some(pos) = (unsafe { p.as_mut() }) else {
        return;
    };
    adjust_mb_pos(buf, pos);
}
/// # Safety
/// Borrowed editor objects and arguments satisfy the corresponding pinned C contract.
pub use mark_mb_adjustpos as reovim_mark_mb_adjustpos;

fn add_mark(l: &mut ListMut<'_>, name: &CStr, p: &Position, num: i32, fname: Option<&CStr>) -> i32 {
    if p.line <= 0 {
        return 1;
    }
    let Some(mut d) = DictMut::alloc() else {
        return 0;
    };
    let d_ptr = d.as_ptr();
    let ok_pos = d.add_new_list(b"pos", -3, |pos| {
        for n in [
            i64::from(num),
            i64::from(p.line),
            i64::from(if p.col < MAXCOL { p.col + 1 } else { MAXCOL }),
            i64::from(p.extra),
        ] {
            pos.append_number(n);
        }
    }) != 0;
    l.append_dict(d);
    // SAFETY: `d_ptr` is a live `Dict` just attached to `l`, and `name`/`fname` are NUL-terminated `CStr`s.
    let ok_strs = unsafe {
        dict_add_str_len(d_ptr, b"mark".as_ptr(), 4, name.as_ptr().cast(), -1) != 0
            && fname.is_none_or(|f| {
                dict_add_str_len(d_ptr, b"file".as_ptr(), 4, f.as_ptr().cast(), -1) != 0
            })
    };
    i32::from(ok_pos && ok_strs)
}

fn get_buf_local_marks_live(live_b: LiveBuffer<'_>, list: &mut ListMut<'_>) {
    let num = live_b.number();
    let mut name = [b'\'', b' ', 0];
    for i in 0..26 {
        name[1] = b'a' + i as u8;
        let label = CStr::from_bytes_with_nul(&name).unwrap_or(c"");
        let pos = live_b.read(buf_named_mark_pos_offset(i));
        add_mark(list, label, &pos, num, None);
    }
    if let (Some(cw), Some(cb)) = (
        crate::value::window::host::curwin_live(),
        crate::value::window::host::curbuf_live(),
    ) {
        let pcmark = cw.read(win::PCMARK);
        add_mark(list, c"''", &pcmark, cb.number(), None);
    }
    for (key, off) in [
        (b'"', BUF_LAST_CURSOR_POS),
        (b'[', buf::OP_START),
        (b']', buf::OP_END),
        (b'^', BUF_LAST_INSERT_POS),
        (b'.', BUF_LAST_CHANGE_POS),
        (b'<', BUF_VISUAL_START),
        (b'>', BUF_VISUAL_END),
    ] {
        name[1] = key;
        let label = CStr::from_bytes_with_nul(&name).unwrap_or(c"");
        let pos = live_b.read(off);
        add_mark(list, label, &pos, num, None);
    }
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_get_buf_local_marks(b: *mut c_void, l: *mut List) {
    let Some(b_ref) = BufferRef::from_raw(b) else {
        return;
    };
    let live_b = buf_live_mut(b_ref);
    // SAFETY: Caller passes a valid writable `List*` `l`.
    let Some(mut list) = (unsafe { ListMut::from_raw(l) }) else {
        return;
    };
    get_buf_local_marks_live(live_b.as_ref(), &mut list);
}
use reovim_get_buf_local_marks as get_buf_local_marks;

fn get_global_marks_live(list: &mut ListMut<'_>) {
    let mut name = [b'\'', b' ', 0];
    for i in 0..GLOBAL_MARKS_COUNT {
        let m = global_mark_read(i);
        let fname = if m.mark.number != 0 {
            OwnedMarkName::from_buf_nr(m.mark.number, true)
        } else {
            OwnedMarkName::from_raw_borrowed(m.name)
        };
        if let Some(fname_cstr) = fname.as_cstr() {
            name[1] = global_mark_char(i).unwrap_or(0);
            let label = CStr::from_bytes_with_nul(&name).unwrap_or(c"");
            add_mark(
                list,
                label,
                &m.mark.position,
                m.mark.number,
                Some(fname_cstr),
            );
        }
    }
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_get_global_marks(l: *mut List) {
    // SAFETY: Caller passes a valid writable `List*` `l`.
    let Some(mut list) = (unsafe { ListMut::from_raw(l) }) else {
        return;
    };
    get_global_marks_live(&mut list);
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

fn fname2fnum_ptr(name: *const u8) {
    let Some(name_cstr) = cstr_from_raw(name) else {
        return;
    };
    let name_bytes = name_cstr.to_bytes();
    let mut path_buf = [0u8; crate::value::marks::retired::MAXPATHL];
    let mut dir_buf = [0u8; crate::value::mbyte::retired::IOSIZE];
    // SAFETY: `path_buf` and `dir_buf` are valid stack buffers and env/buffer list globals are live.
    unsafe {
        build_mark_path_into(&mut path_buf, name_bytes, |dst| {
            crate::environment::reovim_expand_env(
                c"~/".as_ptr().cast(),
                dst.as_mut_ptr(),
                dst.len() as i32,
            )
        });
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

fn mark_line_bytes(p: &Position, lead: i32) -> Vec<u8> {
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return b"-invalid-\0".to_vec();
    };
    if p.line <= 0 || p.line > curbuf.line_count() {
        return b"-invalid-\0".to_vec();
    }
    let cols = crate::value::window::host::columns_val();
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::cursor::with_buf_line(curbuf.raw(), p.line, |line| {
        let preview =
            mark_line_preview_slice(line, cols, lead, crate::cursor::ptr2cells_slice, |rest| {
                crate::grapheme::cluster_len_slice::<true>(rest, arabic, |c1, c2, state| {
                    crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state))
                })
            });
        let mut out = Vec::with_capacity(preview.len() + 1);
        out.extend_from_slice(preview);
        out.push(0);
        out
    })
}

fn mark_line(p: &Position, lead: i32) -> *mut u8 {
    let bytes = mark_line_bytes(p, lead);
    let len_no_nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    duplicate_bytes(&bytes[..len_no_nul])
}

fn mark_display_name(m: &Mark, lead: i32) -> OwnedMarkName<'static> {
    let cur_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    if m.number == cur_num {
        OwnedMarkName::OwnedBytes(mark_line_bytes(&m.position, lead))
    } else {
        OwnedMarkName::from_buf_nr(m.number, false)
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
    arg: Option<&CStr>,
    p: Option<&Position>,
    name_arg: Option<&CStr>,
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
    if got_int() || arg.is_some_and(|a| !contains_byte(a.to_bytes(), c)) || p.line == 0 {
        return;
    }
    let name = if name_arg.is_none() && current {
        OwnedMarkName::OwnedBytes(mark_line_bytes(p, 15))
    } else {
        name_arg.map_or(OwnedMarkName::Empty, OwnedMarkName::Borrowed)
    };
    let name_cstr = name.as_cstr();
    if !msg_filtered(name_cstr) {
        if mark_title_ensure_printed() {
            msg_puts_title_cstr(c"\nmark line  col file/text");
        }
        msg_putchar(i32::from(b'\n'));
        if !got_int() {
            self::retired::emit_mark_row(self::retired::MarkRowKind::Mark, c as u8, 0, *p);
            if let Some(s) = name_cstr {
                msg_outtrans(s, if current { MARK_LINE_HL_ATTR } else { 0 }, false);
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
enum SpecialMark {
    LastCursor,
    LastInsert,
    LastChange,
    OpStart,
    OpEnd,
    VisualStart,
    VisualEnd,
}

impl SpecialMark {
    const fn from_byte(c: u8) -> Option<Self> {
        match c {
            b'"' => Some(Self::LastCursor),
            b'^' => Some(Self::LastInsert),
            b'.' => Some(Self::LastChange),
            b'[' => Some(Self::OpStart),
            b']' => Some(Self::OpEnd),
            b'<' => Some(Self::VisualStart),
            b'>' => Some(Self::VisualEnd),
            _ => None,
        }
    }

    const fn key(self) -> u8 {
        match self {
            Self::LastCursor => b'"',
            Self::LastInsert => b'^',
            Self::LastChange => b'.',
            Self::OpStart => b'[',
            Self::OpEnd => b']',
            Self::VisualStart => b'<',
            Self::VisualEnd => b'>',
        }
    }

    fn clear_in_buf(self, b: &mut LiveBufferMut<'_>, time: u64) -> bool {
        let full_off = match self {
            Self::LastCursor => Some(BUF_LAST_CURSOR),
            Self::LastInsert => Some(BUF_LAST_INSERT),
            Self::LastChange => Some(BUF_LAST_CHANGE),
            _ => None,
        };
        if let Some(off) = full_off {
            let mut m = b.as_ref().read(off);
            let was_set = m.position.line != 0;
            clear_mark(&mut m, time);
            b.write(off, m);
            return was_set;
        }
        let pos_off = match self {
            Self::OpStart => buf::OP_START,
            Self::OpEnd => buf::OP_END,
            Self::VisualStart => BUF_VISUAL_START,
            Self::VisualEnd => BUF_VISUAL_END,
            _ => unreachable!("full mark offsets handled above"),
        };
        let mut p = b.as_ref().read(pos_off);
        let was_set = p.line != 0;
        p.line = 0;
        b.write(pos_off, p);
        was_set
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DelmarkAction {
    LowerRange(u8, u8),
    GlobalRange(u8, u8),
    Special(SpecialMark),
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
    if matches!(c, b':' | b' ') {
        return Ok((DelmarkAction::Skip, 1));
    }
    SpecialMark::from_byte(c)
        .map(|mark| (DelmarkAction::Special(mark), 1))
        .ok_or(())
}

fn ex_marks_live(arg: Option<&CStr>) {
    msg_ext_set_list_cmd();
    if let Some(cw) = crate::value::window::host::curwin_live() {
        let pcmark = cw.read(win::PCMARK);
        show_one_mark(i32::from(b'\''), arg, Some(&pcmark), None, true);
    }
    let Some(cb) = crate::value::window::host::curbuf_live() else {
        show_one_mark(-1, arg, None, None, false);
        return;
    };
    let cur_num = cb.number();
    for i in 0..26 {
        let pos = cb.read(buf_named_mark_pos_offset(i));
        show_one_mark(i as i32 + i32::from(b'a'), arg, Some(&pos), None, true);
    }
    for i in 0..GLOBAL_MARKS_COUNT {
        let m = global_mark_read(i);
        let name = if m.mark.number != 0 {
            mark_display_name(&m.mark, 15)
        } else {
            OwnedMarkName::from_raw_borrowed(m.name)
        };
        if let Some(name_cstr) = name.as_cstr() {
            show_one_mark(
                i32::from(global_mark_char(i).unwrap_or(0)),
                arg,
                Some(&m.mark.position),
                Some(name_cstr),
                m.mark.number == cur_num,
            );
        }
    }
    for (key, off) in [
        (b'"', BUF_LAST_CURSOR_POS),
        (b'[', buf::OP_START),
        (b']', buf::OP_END),
        (b'^', BUF_LAST_INSERT_POS),
        (b'.', BUF_LAST_CHANGE_POS),
    ] {
        let pos = cb.read(off);
        show_one_mark(i32::from(key), arg, Some(&pos), None, true);
    }
    if is_prompt_buf(cb) {
        let pos = cb.read(BUF_PROMPT_POS);
        show_one_mark(i32::from(b':'), arg, Some(&pos), None, true);
    }
    let start = cb.read(BUF_VISUAL_START);
    let end = cb.read(BUF_VISUAL_END);
    let (first_pos, second_pos) = if (less(start, end) || end.line == 0) && start.line != 0 {
        (start, end)
    } else {
        (end, start)
    };
    show_one_mark(i32::from(b'<'), arg, Some(&first_pos), None, true);
    show_one_mark(i32::from(b'>'), arg, Some(&second_pos), None, true);
    show_one_mark(-1, arg, None, None, false);
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_ex_marks(eap: *mut c_void) {
    let raw_arg = opt_exarg(eap).map_or(ptr::null_mut(), |e| e.read(exarg::ARGUMENT));
    let arg = cstr_from_raw(raw_arg).filter(|s| !s.to_bytes().is_empty());
    ex_marks_live(arg);
}
use reovim_ex_marks as ex_marks;

fn ex_delmarks_live(arg_cstr: &CStr, force: bool) {
    let Some(mut cb) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    let cb_raw = cb.raw();
    let pos = zero_pos();
    let arg_bytes = arg_cstr.to_bytes();
    if arg_bytes.is_empty() && force {
        for i in 0..26 {
            if cb.as_ref().read(buf_named_mark_pos_offset(i)).line != 0 {
                do_markset_autocmd((i as u8 + b'a') as i8, pos, cb_raw);
            }
        }
        for (key, off) in [
            (b'"', BUF_LAST_CURSOR_POS),
            (b'^', BUF_LAST_INSERT_POS),
            (b'.', BUF_LAST_CHANGE_POS),
            (b'[', buf::OP_START),
            (b']', buf::OP_END),
        ] {
            if cb.as_ref().read(off).line != 0 {
                do_markset_autocmd(key as i8, pos, cb_raw);
            }
        }
        clrallmarks(cb_raw, os_time_now());
        return;
    }
    if force {
        self::retired::emit_mark_ui_error(self::retired::MarkUiError::InvalidArgument);
        return;
    }
    if arg_bytes.is_empty() {
        self::retired::emit_mark_ui_error(self::retired::MarkUiError::ArgumentRequired);
        return;
    }
    let time = os_time_now();
    let arg_with_nul = arg_cstr.to_bytes_with_nul();
    let mut offset = 0usize;
    while offset < arg_bytes.len() {
        let Ok((action, consumed)) = parse_delmark_token(&arg_bytes[offset..]) else {
            let detail = CStr::from_bytes_with_nul(&arg_with_nul[offset..]).unwrap_or(c"");
            self::retired::emit_mark_ui_error(self::retired::MarkUiError::InvalidArgumentDetail(
                detail,
            ));
            return;
        };
        match action {
            DelmarkAction::LowerRange(from, to) => {
                for key in from..=to {
                    let off = buf_named_mark_offset(usize::from(key - b'a'));
                    let mut m = cb.as_ref().read(off);
                    if m.position.line != 0 {
                        do_markset_autocmd(key as i8, pos, cb_raw);
                    }
                    m.position.line = 0;
                    m.timestamp = time;
                    cb.write(off, m);
                }
            }
            DelmarkAction::GlobalRange(from, to) => {
                for key in from..=to {
                    let Some(index) = global_mark_index(key) else {
                        continue;
                    };
                    let mut m = global_mark_read(index);
                    if m.mark.position.line != 0 {
                        let target_buf =
                            find_buf_live_mut(m.mark.number).map_or(cb_raw, |lb| lb.raw());
                        do_markset_autocmd(key as i8, pos, target_buf);
                    }
                    m.mark.position.line = 0;
                    m.mark.number = 0;
                    m.mark.timestamp = time;
                    xfree_ptr(m.name.cast());
                    m.name = ptr::null_mut();
                    global_mark_write(index, m);
                }
            }
            DelmarkAction::Special(special) => {
                if special.clear_in_buf(&mut cb, time) {
                    do_markset_autocmd(special.key() as i8, pos, cb_raw);
                }
            }
            DelmarkAction::Skip => {}
        }
        offset += consumed;
    }
}

/// # Safety
/// Borrowed editor objects and raw pointers satisfy the pinned C mark contract.
pub unsafe fn reovim_ex_delmarks(eap: *mut c_void) {
    let Some(ex) = opt_exarg(eap) else {
        return;
    };
    let arg_cstr = cstr_from_raw(ex.read(exarg::ARGUMENT).cast_const()).unwrap_or(c"");
    let force = ex.read(exarg::COMMAND_FORCE) != 0;
    ex_delmarks_live(arg_cstr, force);
}
use reovim_ex_delmarks as ex_delmarks;
pub fn reovim_ex_jumps() {
    let Some(cw) = crate::value::window::host::curwin_live() else {
        return;
    };
    cleanup_jumplist(cw.raw(), true);
    msg_ext_set_list_cmd();
    msg_puts_title_cstr(c"\n jump line  col file/text");
    let cur_buf_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    let len = cw
        .read(win::JUMPLIST_LEN)
        .clamp(0, JUMPLIST_CAPACITY as i32);
    for i in 0..len {
        if got_int() {
            break;
        }
        let m = cw.read(win_jumplist_entry_offset(i as usize));
        if m.mark.position.line != 0 {
            let idx = cw.read(win::JUMPLIST_IDX);
            let mut name = mark_display_name(&m.mark, 16);
            if name.as_cstr().is_none() && i == idx {
                name = OwnedMarkName::Borrowed(c"-invalid-");
            }
            let Some(name_cstr) = name.as_cstr() else {
                continue;
            };
            if msg_filtered(Some(name_cstr)) {
                continue;
            }
            msg_putchar(i32::from(b'\n'));
            if got_int() {
                break;
            }
            let idx = cw.read(win::JUMPLIST_IDX);
            self::retired::emit_mark_row(
                self::retired::MarkRowKind::Jump,
                if i == idx { b'>' } else { b' ' },
                (i - idx).abs(),
                m.mark.position,
            );
            msg_outtrans(
                name_cstr,
                if m.mark.number == cur_buf_num {
                    MARK_LINE_HL_ATTR
                } else {
                    0
                },
                false,
            );
            crate::input::os::reovim_os_breakcheck();
        }
    }
    if cw.read(win::JUMPLIST_IDX) == cw.read(win::JUMPLIST_LEN) {
        msg_puts_cstr(c"\n>");
    }
}
use reovim_ex_jumps as ex_jumps;

pub fn reovim_ex_changes() {
    let (Some(cb), Some(cw)) = (
        crate::value::window::host::curbuf_live(),
        crate::value::window::host::curwin_live(),
    ) else {
        return;
    };
    msg_ext_set_list_cmd();
    msg_puts_title_cstr(c"\nchange line  col text");
    let count = cb
        .read(buf::CHANGE_COUNT)
        .clamp(0, CHANGELIST_CAPACITY as i32);
    for i in 0..count {
        if got_int() {
            break;
        }
        let p = cb.read(buf_change_mark_pos_offset(i as usize));
        if p.line != 0 {
            msg_putchar(i32::from(b'\n'));
            if got_int() {
                break;
            }
            let idx = cw.read(win::CHANGELIST_INDEX);
            self::retired::emit_mark_row(
                self::retired::MarkRowKind::Change,
                if i == idx { b'>' } else { b' ' },
                (i - idx).abs(),
                p,
            );
            let name = OwnedMarkName::OwnedBytes(mark_line_bytes(&p, 17));
            if let Some(name_cstr) = name.as_cstr() {
                msg_outtrans(name_cstr, MARK_LINE_HL_ATTR, false);
            }
            crate::input::os::reovim_os_breakcheck();
        }
    }
    if cw.read(win::CHANGELIST_INDEX) == cb.read(buf::CHANGE_COUNT) {
        msg_puts_cstr(c"\n>");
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

fn adjust_window_topline(
    top: &mut i32,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
    api: bool,
) -> bool {
    if *top >= first && *top <= last {
        if amount == MAXCOL {
            if !(api && after > first - last - 1) {
                *top = (first - 1).max(1);
            }
        } else if *top > first {
            *top = (*top).wrapping_add(amount);
        }
        true
    } else if after != 0 && *top > last + i32::from(api && last < first) {
        *top = (*top).wrapping_add(after);
        true
    } else {
        false
    }
}

fn all_windows_live(mut visit: impl FnMut(&mut LiveWindowMut<'_>)) {
    let curtab_raw = crate::value::window::host::curtab_live().map(LiveTabpage::raw);
    let mut tab_opt = crate::value::window::host::firsttab_live_mut();
    while let Some(mut tab) = tab_opt {
        let is_curtab = curtab_raw == Some(tab.raw());
        let mut win_opt = if is_curtab {
            crate::value::window::host::firstwin_live_mut()
        } else {
            tab.first_win_mut()
        };
        while let Some(mut win) = win_opt {
            visit(&mut win);
            win_opt = win.into_next();
        }
        tab_opt = tab.into_next();
    }
}

fn shift_buf_pos<const NODEL: bool>(
    b: &mut LiveBufferMut<'_>,
    off: FieldOffset<BufferTag, Position>,
    shift: LineShift,
) {
    let mut pos = b.as_ref().read(off);
    shift.line::<NODEL>(&mut pos.line);
    b.write(off, pos);
}

fn shift_win_pos<const NODEL: bool>(
    w: &mut LiveWindowMut<'_>,
    off: FieldOffset<WindowTag, Position>,
    shift: LineShift,
) {
    let mut pos = w.as_ref().read(off);
    shift.line::<NODEL>(&mut pos.line);
    w.write(off, pos);
}

fn qf_mark_adjust(
    b: BufferRef,
    w: Option<WindowRef>,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
) -> bool {
    // SAFETY: `b` and optional `w` are live `buf_T`/`win_T` pointers on the main editor thread.
    unsafe {
        self::retired::reovim_mark_qf(
            b.as_ptr(),
            w.map_or(ptr::null_mut(), WindowRef::as_ptr),
            first,
            last,
            amount,
            after,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkAdjustMode {
    Normal,
    Api,
    Terminal,
}

impl MarkAdjustMode {
    const fn from_raw(mode: i32) -> Self {
        match mode {
            1 => Self::Api,
            2 => Self::Terminal,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Copy)]
struct MarkAdjustParams {
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
    adjust_folds: bool,
    mode: MarkAdjustMode,
    op: i32,
}

fn visit_matching_global_marks(
    num: i32,
    range: core::ops::Range<usize>,
    mut f: impl FnMut(&mut Position),
) {
    for i in range {
        let mut m = global_mark_read(i);
        if m.mark.number == num {
            f(&mut m.mark.position);
            global_mark_write(i, m);
        }
    }
}

fn mark_adjust_live_buf(mut live_b: LiveBufferMut<'_>, params: MarkAdjustParams) {
    let MarkAdjustParams {
        first,
        last,
        amount,
        after,
        adjust_folds,
        mode,
        op,
    } = params;
    let b_raw = live_b.raw();
    let b_ptr = live_b.as_ptr();
    let num = live_b.as_ref().number();
    if last < first && after == 0 {
        return;
    }
    let shift = LineShift {
        first,
        last,
        amount,
        after,
    };
    let api = mode == MarkAdjustMode::Api;
    let term = mode == MarkAdjustMode::Terminal;
    let lockmarks = command_flags() & CMDMOD_LOCKMARKS != 0;
    if !lockmarks {
        for i in 0..26 {
            shift_buf_pos::<false>(&mut live_b, buf_named_mark_pos_offset(i), shift);
        }
        visit_matching_global_marks(num, 0..GLOBAL_MARKS_COUNT, |pos| {
            shift.line::<true>(&mut pos.line);
        });
        shift_buf_pos::<false>(&mut live_b, BUF_LAST_INSERT_POS, shift);
        shift_buf_pos::<false>(&mut live_b, BUF_LAST_CHANGE_POS, shift);
        let mut last_cur = live_b.as_ref().read(BUF_LAST_CURSOR_POS);
        if !same(
            last_cur,
            Position {
                line: 1,
                col: 0,
                extra: 0,
            },
        ) && (!term || last_cur.line < live_b.as_ref().line_count())
        {
            shift.line::<false>(&mut last_cur.line);
            live_b.write(BUF_LAST_CURSOR_POS, last_cur);
        }
        if is_prompt_buf(live_b.as_ref()) {
            shift_buf_pos::<true>(&mut live_b, BUF_PROMPT_POS, shift);
        }
        let change_count =
            (live_b.as_ref().read(buf::CHANGE_COUNT).max(0) as usize).min(CHANGELIST_CAPACITY);
        for i in 0..change_count {
            shift_buf_pos::<true>(&mut live_b, buf_change_mark_pos_offset(i), shift);
        }
        for off in [BUF_VISUAL_START, BUF_VISUAL_END] {
            shift_buf_pos::<true>(&mut live_b, off, shift);
        }
        if !qf_mark_adjust(b_raw, None, first, last, amount, after) {
            let qf = live_b.as_ref().read(buf::HAS_QF_ENTRY) & !1;
            live_b.write(buf::HAS_QF_ENTRY, qf);
        }
        let mut found = false;
        all_windows_live(|w| {
            found |= qf_mark_adjust(b_raw, Some(w.raw()), first, last, amount, after);
        });
        if !found {
            let qf = live_b.as_ref().read(buf::HAS_QF_ENTRY) & !2;
            live_b.write(buf::HAS_QF_ENTRY, qf);
        }
    }
    if op != 0 {
        // SAFETY: `b_ptr` is a live `buf_T*` on the main editor thread.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_em_adjust(
                b_ptr, first, last, amount, after, op,
            );
        }
    }
    if let Some(mut cw) = crate::value::window::host::curwin_live_mut()
        && cw.as_ref().read(win::BUFFER) == b_ptr
    {
        for off in [win::PCMARK, win::PREV_PCMARK] {
            shift_win_pos::<false>(&mut cw, off, shift);
        }
        with_saved_cursor(|saved| {
            if saved.line != 0 {
                shift.line::<true>(&mut saved.line);
            }
        });
    }
    let curwin_raw = crate::value::window::host::curwin_live().map(LiveWindow::raw);
    let buf_lines = live_b.as_ref().line_count();
    all_windows_live(|w| {
        if !lockmarks {
            let jl_len =
                (w.as_ref().read(win::JUMPLIST_LEN).max(0) as usize).min(JUMPLIST_CAPACITY);
            for i in 0..jl_len {
                let off = win_jumplist_entry_offset(i);
                let mut m = w.as_ref().read(off);
                if m.mark.number == num {
                    shift.line::<true>(&mut m.mark.position.line);
                    w.write(off, m);
                }
            }
        }
        if w.as_ref().read(win::BUFFER) == b_ptr {
            if !lockmarks {
                let tag_len =
                    (w.as_ref().read(win::TAGSTACK_LEN).max(0) as usize).min(TAGSTACK_CAPACITY);
                for i in 0..tag_len {
                    if w.as_ref().read(win_tag_fnum_offset(i)) == num {
                        shift_win_pos::<true>(w, win_tag_pos_offset(i), shift);
                    }
                }
            }
            let mut old_cur = w.as_ref().read(win::OLD_CURSOR_LNUM);
            if old_cur != 0 {
                shift.line::<true>(&mut old_cur);
                w.write(win::OLD_CURSOR_LNUM, old_cur);
                let mut old_vis = w.as_ref().read(win::OLD_VISUAL_LNUM);
                shift.line::<true>(&mut old_vis);
                w.write(win::OLD_VISUAL_LNUM, old_vis);
            }
            let mut cursor = w.as_ref().read(win::CURSOR);
            let adjust_other = if term {
                cursor.line < buf_lines
            } else {
                Some(w.raw()) != curwin_raw
            };
            if api || adjust_other {
                let mut top = w.as_ref().read(win::TOPLINE);
                if adjust_window_topline(&mut top, first, last, amount, after, api) {
                    w.write(win::TOPLINE, top);
                    w.write(win::TOPFILL, 0);
                }
            }
            if !api && adjust_other {
                shift.cursor(&mut cursor);
                w.write(win::CURSOR, cursor);
            }
            if adjust_folds {
                // SAFETY: `w` is a live `win_T*` on the main editor thread.
                unsafe {
                    crate::fold::reovim_fold_adjust(w.as_ptr(), first, last, amount, after);
                }
            }
        }
    });
    // SAFETY: `b_ptr` is a live `buf_T*` on the main editor thread.
    unsafe {
        reovim_display::diff::reovim_diff_mark_adjust(b_ptr, first, last, amount, after);
    }
    for_each_wininfo_mut(&live_b, |mut info| {
        let mut pos = info.read(WININFO_MARK_POS);
        if !term || pos.line < buf_lines {
            shift.cursor(&mut pos);
            info.write(WININFO_MARK_POS, pos);
        }
    });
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
    let Some(live_b) = live_buf_mut_from_raw(b) else {
        return;
    };
    mark_adjust_live_buf(
        live_b,
        MarkAdjustParams {
            first,
            last,
            amount,
            after,
            adjust_folds,
            mode: MarkAdjustMode::from_raw(mode),
            op,
        },
    );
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
    if (col_amount == 0 && line_amount == 0) || command_flags() & CMDMOD_LOCKMARKS != 0 {
        return;
    }
    let shift = ColumnShift {
        line,
        mincol,
        line_amount,
        col_amount,
        spaces,
    };
    for_each_col_mark(|p| shift.adjust(p));
}
use reovim_mark_col_adjust as mark_col_adjust;

/// One join of `shifts.len()` lines starting at `first`: moves the marks of line `first + k`
/// to `first` with `shifts[k] = (col_amount, spaces_removed)`, in one walk of the mark tables.
/// Same result as `mark_col_adjust(first + k, 0, -k, ..)` for every k, because each mark is
/// matched on its original line only.
pub(crate) fn mark_join_adjust(first: i32, shifts: &[(i32, i32)]) {
    if command_flags() & CMDMOD_LOCKMARKS != 0 {
        return;
    }
    for_each_col_mark(|p| {
        let k = p.line.wrapping_sub(first);
        if k < 0 || k as usize >= shifts.len() {
            return;
        }
        let (col_amount, spaces) = shifts[k as usize];
        if col_amount == 0 && k == 0 {
            return;
        }
        ColumnShift {
            line: p.line,
            mincol: 0,
            line_amount: -k,
            col_amount,
            spaces,
        }
        .adjust(p);
    });
}

fn visit_buf_pos(
    b: &mut LiveBufferMut<'_>,
    off: FieldOffset<BufferTag, Position>,
    f: &mut impl FnMut(&mut Position),
) {
    let mut pos = b.as_ref().read(off);
    f(&mut pos);
    b.write(off, pos);
}

fn visit_win_pos(
    w: &mut LiveWindowMut<'_>,
    off: FieldOffset<WindowTag, Position>,
    f: &mut impl FnMut(&mut Position),
) {
    let mut pos = w.as_ref().read(off);
    f(&mut pos);
    w.write(off, pos);
}

/// Every column-sensitive mark position of the current buffer, in `mark_col_adjust` order.
fn for_each_col_mark(mut f: impl FnMut(&mut Position)) {
    let Some(mut b) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    let b_ptr = b.as_ptr();
    let num = b.as_ref().number();
    for i in 0..26 {
        visit_buf_pos(&mut b, buf_named_mark_pos_offset(i), &mut f);
    }
    visit_matching_global_marks(num, 0..GLOBAL_MARKS_COUNT, &mut f);
    for off in [BUF_LAST_INSERT_POS, BUF_LAST_CHANGE_POS] {
        visit_buf_pos(&mut b, off, &mut f);
    }
    if is_prompt_buf(b.as_ref()) {
        visit_buf_pos(&mut b, BUF_PROMPT_POS, &mut f);
    }
    let change_count =
        (b.as_ref().read(buf::CHANGE_COUNT).max(0) as usize).min(CHANGELIST_CAPACITY);
    for i in 0..change_count {
        visit_buf_pos(&mut b, buf_change_mark_pos_offset(i), &mut f);
    }
    for off in [BUF_VISUAL_START, BUF_VISUAL_END] {
        visit_buf_pos(&mut b, off, &mut f);
    }
    if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
        for off in [win::PCMARK, win::PREV_PCMARK] {
            visit_win_pos(&mut cw, off, &mut f);
        }
    }
    with_saved_cursor(&mut f);
    let curwin_raw = crate::value::window::host::curwin_live().map(LiveWindow::raw);
    let mut w_opt = crate::value::window::host::firstwin_live_mut();
    while let Some(mut w) = w_opt {
        let jl_len = (w.as_ref().read(win::JUMPLIST_LEN).max(0) as usize).min(JUMPLIST_CAPACITY);
        for i in 0..jl_len {
            let off = win_jumplist_entry_offset(i);
            let mut m = w.as_ref().read(off);
            if m.mark.number == num {
                f(&mut m.mark.position);
                w.write(off, m);
            }
        }
        if w.as_ref().read(win::BUFFER) == b_ptr {
            let tag_len =
                (w.as_ref().read(win::TAGSTACK_LEN).max(0) as usize).min(TAGSTACK_CAPACITY);
            for i in 0..tag_len {
                if w.as_ref().read(win_tag_fnum_offset(i)) == num {
                    visit_win_pos(&mut w, win_tag_pos_offset(i), &mut f);
                }
            }
            if Some(w.raw()) != curwin_raw {
                visit_win_pos(&mut w, win::CURSOR, &mut f);
            }
        }
        w_opt = w.into_next();
    }
}

fn mark_view_make_live(w: LiveWindow<'_>, p: Position) -> View {
    View {
        top_offset: p.line.wrapping_sub(w.read(win::TOPLINE)),
        skipcol: w.read(win::SKIPCOL),
    }
}

pub fn reovim_mark_view_make(w: WindowRef, p: Position) -> View {
    let live_w = win_live_mut(w);
    mark_view_make_live(live_w.as_ref(), p)
}
use reovim_mark_view_make as mark_view_make;

pub fn reovim_setmark(c: i32) -> i32 {
    let (Some(w), Some(b)) = (
        crate::value::window::host::curwin_live(),
        crate::value::window::host::curbuf_live(),
    ) else {
        return 0;
    };
    let cursor = w.read(win::CURSOR);
    let view = mark_view_make_live(w, cursor);
    setmark_pos_live(c, cursor, true, b.number(), view)
}
use reovim_setmark as setmark;

/// Name of the file a mark is in: the line text for the current buffer,
/// otherwise the host's buffer-list name.
pub fn reovim_fm_getname(m: &Mark, lead: i32) -> *mut u8 {
    let cur_num = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::number);
    if m.number == cur_num {
        return mark_line(&m.position, lead);
    }
    buflist_nr2name(m.number, false)
}
use reovim_fm_getname as fm_getname;

fn free_jumplist_live(w: &mut LiveWindowMut<'_>) {
    let len = (w.as_ref().read(win::JUMPLIST_LEN).max(0) as usize).min(JUMPLIST_CAPACITY);
    for i in 0..len {
        free_extended(w.as_ref().read(win_jumplist_entry_offset(i)));
    }
    w.write(win::JUMPLIST_LEN, 0);
}

pub fn reovim_free_jumplist(w: WindowRef) {
    let mut live_w = win_live_mut(w);
    free_jumplist_live(&mut live_w);
}
use reovim_free_jumplist as free_jumplist;

pub fn reovim_ex_clearjumps() {
    let Some(mut w) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    free_jumplist_live(&mut w);
    w.write(win::JUMPLIST_IDX, 0);
}
use reovim_ex_clearjumps as ex_clearjumps;

pub fn reovim_mark_adjust(first: i32, last: i32, amount: i32, after: i32, op: i32) {
    let Some(live_b) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    mark_adjust_live_buf(
        live_b,
        MarkAdjustParams {
            first,
            last,
            amount,
            after,
            adjust_folds: true,
            mode: MarkAdjustMode::Normal,
            op,
        },
    );
}
use reovim_mark_adjust as mark_adjust;

pub fn reovim_mark_adjust_nofold(first: i32, last: i32, amount: i32, after: i32, op: i32) {
    let Some(live_b) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    mark_adjust_live_buf(
        live_b,
        MarkAdjustParams {
            first,
            last,
            amount,
            after,
            adjust_folds: false,
            mode: MarkAdjustMode::Normal,
            op,
        },
    );
}
use reovim_mark_adjust_nofold as mark_adjust_nofold;

pub fn reovim_set_last_cursor(w: WindowRef) {
    let mut live_w = win_live_mut(w);
    let cursor = live_w.as_ref().read(win::CURSOR);
    if let Some(mut live_b) = live_w.linked_mut::<BufferTag>(win::BUFFER) {
        update_buf_mark(&mut live_b, BUF_LAST_CURSOR, cursor, 0, default_view());
    }
}
use reovim_set_last_cursor as set_last_cursor;

pub fn reovim_get_raw_global_mark(name: c_char) -> ExtendedMark {
    let index = u8::try_from(i32::from(name))
        .ok()
        .and_then(global_mark_index)
        .unwrap_or(0);
    global_mark_read(index)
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

    /// # Safety
    /// Caller guarantees `b` is null or a valid live `buf_T*` on the main editor thread.
    pub unsafe fn mark_set_local(name: i8, b: *mut c_void, m: Mark, update: bool) -> bool {
        let Some(buf) = BufferRef::from_raw(b) else {
            return false;
        };
        reovim_mark_set_local(name as c_char, buf, m, update)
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
            Ok((DelmarkAction::Special(SpecialMark::LastCursor), 1))
        );
        assert_eq!(
            parse_delmark_token(b"["),
            Ok((DelmarkAction::Special(SpecialMark::OpStart), 1))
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

        for (byte, expected) in [
            (b'"', SpecialMark::LastCursor),
            (b'^', SpecialMark::LastInsert),
            (b'.', SpecialMark::LastChange),
            (b'[', SpecialMark::OpStart),
            (b']', SpecialMark::OpEnd),
            (b'<', SpecialMark::VisualStart),
            (b'>', SpecialMark::VisualEnd),
        ] {
            assert_eq!(SpecialMark::from_byte(byte), Some(expected));
            assert_eq!(expected.key(), byte);
        }
        assert_eq!(SpecialMark::from_byte(b'a'), None);
        assert_eq!(validate_buf_line_bounds(5, Some(10)), Ok(()));
        assert_eq!(
            validate_buf_line_bounds(11, Some(10)),
            Err(MarkCheckError::PastEnd)
        );
        assert_eq!(validate_buf_line_bounds(11, None), Ok(()));
        let empty = empty_extended_mark();
        assert_eq!(empty.mark.position.line, 0);
        assert!(empty.name.is_null());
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

        // adjust_window_topline updates topline inside/after edited line range.
        let mut top = 8;
        assert!(adjust_window_topline(&mut top, 5, 10, 3, 2, false));
        assert_eq!(top, 11);
        let mut top_after = 12;
        assert!(adjust_window_topline(&mut top_after, 5, 10, 3, 2, false));
        assert_eq!(top_after, 14);
        let mut top_del = 7;
        assert!(adjust_window_topline(
            &mut top_del,
            5,
            10,
            MAXCOL,
            -6,
            false
        ));
        assert_eq!(top_del, 4);
        let mut top_before = 3;
        assert!(!adjust_window_topline(&mut top_before, 5, 10, 3, 2, false));
        assert_eq!(top_before, 3);

        // find_next_set_global_index locates next occupied slot >= start.
        let occupied = |idx: usize| idx == 2 || idx == 30;
        assert_eq!(find_next_set_global_index(0, occupied), Some(2));
        assert_eq!(find_next_set_global_index(3, occupied), Some(30));
        assert_eq!(find_next_set_global_index(31, occupied), None);
    }

    #[test]
    fn adjust_mb_pos_bytes_clamps_col_aligns_utf8_head_and_resets_extra() {
        // Out-of-bounds or empty line resets col to 0.
        let mut p = Position {
            line: 1,
            col: 5,
            extra: 0,
        };
        adjust_mb_pos_bytes(b"", &mut p, |_| true, |_| 1);
        assert_eq!(p.col, 0);

        p.col = 10;
        adjust_mb_pos_bytes(b"abc", &mut p, |_| true, |_| 1);
        assert_eq!(p.col, 0);

        // Mid-UTF-8 byte snaps back to character head and clears extra == 1 on wide printable char.
        let line = "a가b".as_bytes();
        let mut mid = Position {
            line: 1,
            col: 3, // inside '가' (bytes 1..4)
            extra: 1,
        };
        adjust_mb_pos_bytes(
            line,
            &mut mid,
            |_| true,
            |rest| if rest[0] >= 0x80 { 2 } else { 1 },
        );
        assert_eq!((mid.col, mid.extra), (1, 0));

        // Tab preserves extra == 1 even if multi-cell.
        let mut tab_pos = Position {
            line: 1,
            col: 0,
            extra: 1,
        };
        adjust_mb_pos_bytes(b"\trest", &mut tab_pos, |_| true, |_| 4);
        assert_eq!((tab_pos.col, tab_pos.extra), (0, 1));
    }

    #[test]
    fn buf_mark_slot_table_and_owned_mark_name_enum() {
        assert_eq!(BufMarkSlot::ALL.len(), 29);
        assert_eq!(BufMarkSlot::ALL[0].name_char(), b'"');
        assert_eq!(BufMarkSlot::ALL[1].name_char(), b'^');
        assert_eq!(BufMarkSlot::ALL[2].name_char(), b'.');
        assert_eq!(BufMarkSlot::ALL[3].name_char(), b'a');
        assert_eq!(BufMarkSlot::ALL[28].name_char(), b'z');

        let mut offsets: Vec<usize> = BufMarkSlot::ALL
            .iter()
            .map(|slot| slot.offset().offset())
            .collect();
        offsets.sort_unstable();
        offsets.dedup();
        assert_eq!(offsets.len(), 29);

        assert!(OwnedMarkName::Empty.as_cstr().is_none());
        assert!(
            OwnedMarkName::from_raw_borrowed(ptr::null())
                .as_cstr()
                .is_none()
        );
        assert_eq!(
            OwnedMarkName::Borrowed(c"path.rs").as_cstr(),
            Some(c"path.rs")
        );
        assert_eq!(
            OwnedMarkName::OwnedBytes(b"hello\0".to_vec()).as_cstr(),
            Some(c"hello")
        );
        // Interior NUL truncates safely without erroring.
        assert_eq!(
            OwnedMarkName::OwnedBytes(b"hi\0tail\0".to_vec()).as_cstr(),
            Some(c"hi")
        );

        assert_eq!(MarkAdjustMode::from_raw(0), MarkAdjustMode::Normal);
        assert_eq!(MarkAdjustMode::from_raw(1), MarkAdjustMode::Api);
        assert_eq!(MarkAdjustMode::from_raw(2), MarkAdjustMode::Terminal);
        assert_eq!(MarkAdjustMode::from_raw(99), MarkAdjustMode::Normal);
    }
}
