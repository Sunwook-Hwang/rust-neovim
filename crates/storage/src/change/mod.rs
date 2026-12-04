//! Text mutation and file-format state share Rust line storage and header controllers.
use crate::{
    memline::{self, Host as MemlineHost, Lines},
    undo::UndoHost,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{
    Position,
    allocation::{self, AllocationHost},
    garray::string_len,
};

#[repr(C)]
pub struct BufferHost(pub u8);
#[repr(C)]
pub struct LifecycleHost(pub u8);
#[repr(C)]
pub struct WindowHost(pub u8);
#[repr(C)]
pub struct MbyteHost(pub u8);

impl LifecycleHost {
    #[inline(always)]
    pub fn silent(&self) -> *const i32 {
        // SAFETY: `global_ptr(8)` returns `&raw mut msg_silent`.
        unsafe { retired::global_ptr(8) }
    }
    #[inline(always)]
    pub fn need_wait(&self) -> *mut bool {
        // SAFETY: `global_ptr(20)` returns `&raw mut need_wait_return`.
        unsafe { retired::global_ptr(20) }
    }
    #[inline(always)]
    pub fn command_flags(&self) -> *const i32 {
        // SAFETY: `global_ptr(27)` returns `&raw mut cmdmod`.
        unsafe { retired::global_ptr(27) }
    }
}

impl WindowHost {
    #[inline(always)]
    pub fn current_win(&self) -> *mut *mut c_void {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_curwin_ptr() }
    }
    #[inline(always)]
    pub fn first_win(&self) -> *mut *mut c_void {
        // SAFETY: the host upcall returns the address of the process-lifetime firstwin global; no dereference happens here.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_firstwin_ptr() }
    }
    #[inline(always)]
    pub fn first_tab(&self) -> *mut *mut c_void {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(21) }
    }
    #[inline(always)]
    pub fn current_tab(&self) -> *mut *mut c_void {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(22) }
    }
    #[inline(always)]
    pub fn visual_active(&self) -> *mut bool {
        // SAFETY: index 12 of the undo global table is the host VIsual_active bool, a process-lifetime global; only its address is returned.
        unsafe { crate::upcalls::reovim_upcall_l2_undo_global_ptr(12).cast() }
    }
    #[inline(always)]
    pub const fn win_cursor(&self) -> usize {
        136
    }
}

pub(super) mod buffer {
    use super::BufferHost;
    use core::ffi::c_void;
    pub unsafe fn reovim_buffer_increment_tick(buf: *mut c_void, _h: *const BufferHost) {
        unsafe { crate::upcalls::reovim_upcall_l2_chg_buffer_increment_tick(buf) }
    }
    pub unsafe fn reovim_buffer_type(buf: *mut c_void, kind: i32, _h: *const BufferHost) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_buffer_type(buf, kind) }
    }
}

pub(super) mod lifecycle {
    use super::LifecycleHost;
    use core::ffi::c_void;
    pub const B_MAY_SWAP: usize = 11168;
    pub const B_P_RO: usize = 10616;
    pub const B_CHANGED: usize = 208;
    pub const B_FLAGS: usize = 140;
    pub const B_P_FENC: usize = 10400;
    pub unsafe fn reovim_storage_set_flags(buf: *mut c_void, _h: *const LifecycleHost) {
        unsafe { crate::upcalls::reovim_upcall_l2_chg_storage_set_flags(buf) }
    }
    pub unsafe fn reovim_storage_open_file(buf: *mut c_void, _h: *const LifecycleHost) {
        unsafe { crate::upcalls::reovim_upcall_l2_chg_storage_open_file(buf) }
    }
}

pub(super) mod mbyte {
    use super::MbyteHost;
    pub unsafe fn reovim_utf_head_off(base: *const u8, p: *const u8, _h: *const MbyteHost) -> i32 {
        unsafe { crate::upcalls::reovim_upcall_l2_chg_utf_head_off(base, p) }
    }
}

pub(super) mod window {
    use super::WindowHost;
    use core::ffi::c_void;
    pub const WIN_BUFFER: usize = 8;
    pub const WIN_NEXT: usize = 112;
    pub const WIN_TOPLINE: usize = 364;
    pub const WIN_SKIPCOL: usize = 388;
    pub const WIN_BOTLINE: usize = 608;
    pub const WIN_LINES_VALID: usize = 620;
    pub const WIN_LINES: usize = 624;
    pub const WIN_REDRAW_TYPE: usize = 684;
    pub const WIN_DIFF: usize = 824;
    pub const WIN_RELATIVENUMBER: usize = 956;
    pub const WIN_CURSORLINE: usize = 1044;
    pub const WIN_WRAP: usize = 1108;
    pub const TAB_NEXT: usize = 8;
    pub const TAB_FIRST: usize = 40;
    pub unsafe fn reovim_bt_dontwrite(buf: *mut c_void, _h: *const WindowHost) -> bool {
        unsafe { crate::upcalls::reovim_upcall_l2_undo_bt_dontwrite(buf) }
    }
}

pub(super) mod abi_types {
    pub use reovim_base::{Mark, MarkView};
    pub const B_P_AI: usize = 10108;
    pub const B_P_LISP: usize = 10544;
    pub const B_P_PI: usize = 10600;
    pub const B_P_TS: usize = 10696;
    pub const B_P_VTS_ARRAY: usize = 10784;
}

// `buf_T` / `win_T` field offsets and editing mode flags.
pub(super) const B_P_COM: usize = 10224;
const B_CHANGED_INVALID: usize = 212;
const B_P_FF: usize = 10408;
const B_P_EOF: usize = 10376;
const B_P_BOMB: usize = 10140;
const B_START_FF: usize = 11112;
const B_START_EOF: usize = 11104;
const B_START_EOL: usize = 11108;
const B_START_BOMB: usize = 11132;
const B_START_FENC: usize = 11120;
const VE_ONEMORE: u32 = 8;
const W_P_LIST: usize = 948;
pub(super) const MODE_REPLACE_FLAG: i32 = 256;
pub(super) const MODE_VREPLACE_FLAG: i32 = 512;
pub(super) const MODE_INSERT: i32 = 16;

#[repr(C)]
pub struct ChangeHost(pub u8);

// The sub-hosts are stateless 1-byte `repr(C)` markers like this one, so each accessor
// hands out this host's own address instead of a singleton static per sub-host.
impl ChangeHost {
    #[inline(always)]
    pub fn views(&self) -> *const views::ViewHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn options(&self) -> *const c_void {
        core::ptr::null()
    }
    #[inline(always)]
    pub fn memline(&self) -> *const MemlineHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub(crate) fn lifecycle(&self) -> *const LifecycleHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn buffer(&self) -> *const BufferHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub(crate) fn window(&self) -> *const WindowHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub fn mbyte(&self) -> *const MbyteHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const AllocationHost {
        &raw const reovim_base::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn redraw_tab(&self) -> *mut bool {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(0) }
    }
    #[inline(always)]
    pub(crate) fn title(&self) -> *mut bool {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(1) }
    }
    #[inline(always)]
    pub(crate) fn splice_pending(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(2) }
    }
    #[inline(always)]
    pub fn delcombine(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(3) }
    }
    #[inline(always)]
    pub(crate) fn restart(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(4) }
    }
    #[inline(always)]
    pub fn undo(&self) -> *const UndoHost {
        (&raw const *self).cast()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(5) }
    }
    #[inline(always)]
    pub(crate) fn showmatch(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(6) }
    }
    #[inline(always)]
    pub(crate) fn rightleft(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(7) }
    }
    #[inline(always)]
    pub(crate) fn silent(&self) -> *const i32 {
        // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
        unsafe { retired::global_ptr(8) }
    }
    #[inline(always)]
    pub(crate) fn cpo(&self) -> *const *const u8 {
        // SAFETY: index 9 is the host p_cpo global, a *const u8 that lives for the whole process; only its address is returned.
        unsafe { retired::global_ptr(9) }
    }
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
unsafe fn current(h: &ChangeHost) -> *mut c_void {
    unsafe { *(*h.memline()).current() }
}
unsafe fn cursor(h: &ChangeHost) -> *mut Position {
    unsafe {
        let w = &*h.window();
        field(*w.current_win(), w.win_cursor())
    }
}
unsafe fn lines(b: *mut c_void, _h: &ChangeHost) -> *mut Lines {
    unsafe { field(b, memline::LINES_OFFSET) }
}
unsafe fn differing(a: *const u8, b: *const u8) -> bool {
    unsafe { CStr::from_ptr(a.cast()) != CStr::from_ptr(b.cast()) }
}
unsafe fn visual(h: &ChangeHost) {
    unsafe {
        if crate::upcalls::reovim_upcall_l2_undo_virtual_active(*(*h.window()).current_win())
            && (*cursor(h)).extra > 0
        {
            retired::coladvance_force(retired::getviscol());
        }
    }
}
/// # Safety
/// Buffer and saved/current options are initialized; owned saved encoding is replaced only when different.
pub unsafe extern "C" fn reovim_change_save_format(b: *mut c_void, host: *const ChangeHost) {
    unsafe {
        let h = &*host;
        *field::<i32>(b, B_START_FF) = i32::from(**field::<*const u8>(b, B_P_FF));
        *field::<i32>(b, B_START_EOF) = *field::<i32>(b, B_P_EOF);
        *field::<i32>(b, B_START_EOL) = *field::<i32>(b, memline::B_P_EOL);
        *field::<i32>(b, B_START_BOMB) = *field::<i32>(b, B_P_BOMB);
        let old = field::<*mut u8>(b, B_START_FENC);
        let encoding = *field::<*const u8>(b, lifecycle::B_P_FENC);
        if (*old).is_null() || differing(*old, encoding) {
            allocation::reovim_xfree((*old).cast(), h.allocation());
            *old = allocation::reovim_xstrdup(encoding, h.allocation());
        }
    }
}
/// # Safety
/// Never-loaded flags are checked before options; empty-buffer access may flush its cached line.
pub unsafe extern "C-unwind" fn reovim_change_format_differs(
    b: *mut c_void,
    ignore_empty: bool,
    host: *const ChangeHost,
) -> bool {
    unsafe {
        let h = &*host;
        let flags = *field::<i32>(b, lifecycle::B_FLAGS);
        if flags & 4 != 0 {
            return false;
        }
        if ignore_empty
            && flags & 16 != 0
            && (*lines(b, h)).count == 1
            && *memline::reovim_ml_get_impl(b, 1, false, h.memline()) == 0
        {
            return false;
        }
        if *field::<i32>(b, B_START_FF) != i32::from(**field::<*const u8>(b, B_P_FF)) {
            return true;
        }
        let binary = *field::<i32>(b, memline::B_P_BIN) != 0;
        if (binary || *field::<i32>(b, memline::B_P_FIXEOL) == 0)
            && (*field::<i32>(b, B_START_EOF) != *field::<i32>(b, B_P_EOF)
                || *field::<i32>(b, B_START_EOL) != *field::<i32>(b, memline::B_P_EOL))
        {
            return true;
        }
        if !binary && *field::<i32>(b, B_START_BOMB) != *field::<i32>(b, B_P_BOMB) {
            return true;
        }
        let old = *field::<*const u8>(b, B_START_FENC);
        let encoding = *field::<*const u8>(b, lifecycle::B_P_FENC);
        if old.is_null() {
            *encoding != 0
        } else {
            differing(old, encoding)
        }
    }
}
/// # Safety
/// Buffer modification/UI scheduling fields are live; header flags retain Rust swap synchronization ordering.
pub unsafe extern "C-unwind" fn reovim_change_internal(b: *mut c_void, host: *const ChangeHost) {
    unsafe {
        let h = &*host;
        *field::<i32>(b, lifecycle::B_CHANGED) = 1;
        *field::<bool>(b, B_CHANGED_INVALID) = true;
        lifecycle::reovim_storage_set_flags(b, h.lifecycle());
        self::retired::redraw_buf_status_later(b);
        *h.redraw_tab() = true;
        *h.title() = true;
    }
}
/// # Safety
/// Buffer and format snapshots are live; changedtick callback runs after state/header/UI updates.
pub unsafe extern "C-unwind" fn reovim_change_unchanged(
    b: *mut c_void,
    format: bool,
    always: bool,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        if *field::<i32>(b, lifecycle::B_CHANGED) != 0
            || (format && reovim_change_format_differs(b, false, h))
        {
            *field::<i32>(b, lifecycle::B_CHANGED) = 0;
            *field::<bool>(b, B_CHANGED_INVALID) = true;
            lifecycle::reovim_storage_set_flags(b, h.lifecycle());
            if format {
                reovim_change_save_format(b, h);
            }
            self::retired::redraw_buf_status_later(b);
            *h.redraw_tab() = true;
            *h.title() = true;
            buffer::reovim_buffer_increment_tick(b, h.buffer());
        } else if always {
            buffer::reovim_buffer_increment_tick(b, h.buffer());
        }
    }
}
/// # Safety
/// Current buffer and extmark notification state survive the Native change callback.
pub unsafe extern "C-unwind" fn reovim_change_inserted(
    line: i32,
    col: i32,
    old: i32,
    new: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        if *h.splice_pending() == 0 {
            retired::extmark_splice_cols(current(h), line - 1, col, old, new, 1);
        }
        views::reovim_change_bytes(line, col, h.views());
    }
}
/// # Safety
/// Buffer line ranges satisfy Native changed_lines arithmetic and ownership contracts.
pub unsafe extern "C-unwind" fn reovim_change_appended(
    b: *mut c_void,
    line: i32,
    count: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        views::reovim_change_lines(b, line + 1, 0, line + 1, count, true, h.views());
    }
}
/// # Safety
/// Buffer line ranges satisfy Native changed_lines arithmetic and ownership contracts.
pub unsafe extern "C-unwind" fn reovim_change_deleted(
    b: *mut c_void,
    line: i32,
    count: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        views::reovim_change_lines(b, line, 0, line + count, -count, true, h.views());
    }
}
/// # Safety
/// Current buffer is live through mark/extmark and line notification callbacks.
pub unsafe extern "C-unwind" fn reovim_change_line_marks(
    line: i32,
    count: i32,
    delete: bool,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        if delete {
            let empty = count > 0 && (*lines(current(h), h)).flags & 1 != 0;
            retired::mark_adjust(line, line + count - 1, i32::MAX, -count, 0);
            retired::extmark_adjust(
                current(h),
                line,
                line + count - 1,
                i32::MAX,
                -count + i32::from(empty),
                1,
            );
            reovim_change_deleted(current(h), line, count, h);
        } else {
            retired::mark_adjust(line + 1, i32::MAX, count, 0, 1);
            reovim_change_appended(current(h), line, count, h);
        }
    }
}
/// # Safety
/// Input includes length readable bytes; insertion callbacks may throw but do not retain the stack state.
pub unsafe extern "C-unwind" fn reovim_change_insert_bytes(
    text: *mut u8,
    len: usize,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let mut i = 0;
        while i < len {
            let n = crate::grapheme::reovim_utfc_ptr2len_len(
                text.add(i),
                (len - i) as i32,
                retired::utf_composinglike,
            ) as usize;
            reovim_change_insert_character_bytes(text.add(i), n, h);
            i += n;
        }
    }
}
/// Length `string_len` reports for a freshly spliced line `head ++ text ++ tail`.
/// `head` and `tail` come from a cached memline line, which holds no NUL before its
/// terminator (NUL is stored as NL), so only the inserted `text` needs scanning.
/// This replaces a full-line `string_len` in the per-key insert paths.
fn spliced_len(head: usize, text: &[u8], tail: usize) -> usize {
    match text.iter().position(|&c| c == 0) {
        Some(k) => head + k,
        None => head + text.len() + tail,
    }
}
/// # Safety
/// Input is a terminated string valid across the ordered character insertion callbacks.
pub unsafe extern "C-unwind" fn reovim_change_insert_string_bytes(
    text: *mut u8,
    host: *const ChangeHost,
) {
    unsafe {
        reovim_change_insert_bytes(text, string_len(text), host);
    }
}
/// # Safety
/// Character follows Native UTF encoding rules; insertion consumes the local encoded byte array synchronously.
pub unsafe extern "C-unwind" fn reovim_change_insert_character(
    character: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let mut text = [0u8; 7];
        let len = crate::unicode::reovim_utf_char2bytes(character, text.as_mut_ptr()) as usize;
        if text[0] == 0 {
            text[0] = b'\n';
        }
        reovim_change_insert_character_bytes(text.as_mut_ptr(), len, host);
    }
}
/// # Safety
/// Input span survives allocation/virtual-column expansion and the current buffer owns inserted text thereafter.
pub unsafe extern "C-unwind" fn reovim_change_insert_string(
    text: *mut u8,
    len: usize,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        visual(h);
        let col = (*cursor(h)).col;
        let (old, old_len) = memline::ml_get_with_length(current(h), line, h.memline());
        let new =
            allocation::reovim_xmalloc(old_len as usize + len + 1, h.allocation()).cast::<u8>();
        if col > 0 {
            ptr::copy_nonoverlapping(old, new, col as usize);
        }
        ptr::copy(text, new.add(col as usize), len);
        let bytes = old_len - col + 1;
        assert!(bytes >= 0);
        ptr::copy(
            old.add(col as usize),
            new.add(col as usize + len),
            bytes as usize,
        );
        // SAFETY: `text` was just copied from for `len` bytes above, so it is valid for
        // reads of `len` bytes, and nothing writes to it while the slice lives.
        let inserted = core::slice::from_raw_parts(text, len);
        let new_len = spliced_len(col as usize, inserted, (bytes as usize).saturating_sub(1));
        debug_assert_eq!(new_len, string_len(new));
        memline::reovim_ml_replace_current_len(line, new, new_len, false, h.memline());
        reovim_change_inserted(line, col, 0, len as i32, h);
        (*cursor(h)).col += len as i32;
    }
}
/// # Safety
/// Current cached line and byte count satisfy Native deletion bounds; callback reentry sees completed replacement.
pub unsafe extern "C-unwind" fn reovim_change_delete_bytes(
    mut count: i32,
    fix: bool,
    combine: bool,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        let mut col = (*cursor(h)).col;
        let mut fix = fix;
        let old = memline::reovim_ml_get_impl(current(h), line, false, h.memline());
        let old_len = memline::reovim_ml_get_length(current(h), line, h.memline());
        if col >= old_len {
            return 0;
        }
        if count == 0 {
            return 1;
        }
        if count < 1 {
            retired::invalid_count(count);
            return 0;
        }
        if *h.delcombine() != 0
            && combine
            && crate::grapheme::reovim_utfc_ptr2len(
                old.add(col as usize),
                retired::utf_composinglike,
            ) >= count
        {
            let first = old.add(col as usize);
            let mut state = 0;
            if retired::utf_composinglike(
                first,
                first.add(crate::utf8::reovim_utf_ptr2len(first) as usize),
                &mut state,
            ) {
                let mut n = col;
                loop {
                    col = n;
                    count = crate::utf8::reovim_utf_ptr2len(old.add(n as usize));
                    n += count;
                    if !retired::utf_composinglike(
                        old.add(col as usize),
                        old.add(n as usize),
                        &mut state,
                    ) {
                        break;
                    }
                }
                fix = false;
            }
        }
        let mut moved = old_len - col - count + 1;
        if moved <= 1 {
            if col > 0
                && fix
                && *h.restart() == 0
                && retired::get_ve_flags(*(*h.window()).current_win()) & VE_ONEMORE == 0
            {
                (*cursor(h)).col -= 1;
                (*cursor(h)).extra = 0;
                (*cursor(h)).col -=
                    mbyte::reovim_utf_head_off(old, old.add((*cursor(h)).col as usize), h.mbyte());
            }
            count = old_len - col;
            moved = 1;
        }
        let new_len = old_len - count;
        let allocate = memline::reovim_ml_allocated(h.memline()) == 0;
        let new;
        if !allocate {
            memline::reovim_ml_current_deleted(
                (*lines(current(h), h)).text,
                old_len as isize,
                h.memline(),
            );
            new = old;
        } else {
            new = allocation::reovim_xmallocz(new_len as usize, h.allocation()).cast::<u8>();
            ptr::copy_nonoverlapping(old, new, col as usize);
        }
        ptr::copy(
            old.add((col + count) as usize),
            new.add(col as usize),
            moved as usize,
        );
        if allocate {
            memline::reovim_ml_replace_current(line, new, false, h.memline());
        } else {
            (*lines(current(h), h)).text_length = new_len + 1;
        }
        reovim_change_inserted(line, col, count, 0, h);
        1
    }
}
/// # Safety
/// Current cursor points to a valid cluster or terminated end of line.
pub unsafe extern "C-unwind" fn reovim_change_delete_characters(
    count: i32,
    fix: i32,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut bytes = 0;
        let mut text = memline::reovim_ml_position(cursor(h), h.memline());
        let mut i = 0;
        while i < count && *text != 0 {
            let len = crate::grapheme::reovim_utfc_ptr2len(text, retired::utf_composinglike);
            bytes += len;
            text = text.add(len as usize);
            i += 1;
        }
        reovim_change_delete_bytes(bytes, fix != 0, true, h)
    }
}
/// # Safety
/// Native multibyte adjustment and current cursor state are live.
pub unsafe extern "C-unwind" fn reovim_change_delete_character(
    fix: bool,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        self::retired::mb_adjust_cursor();
        if *memline::reovim_ml_position(cursor(h), h.memline()) == 0 {
            0
        } else {
            reovim_change_delete_characters(1, i32::from(fix), h)
        }
    }
}
/// # Safety
/// Current cursor column is valid; replacement transfers the newly allocated line to memline ownership.
pub unsafe extern "C-unwind" fn reovim_change_truncate(fix: i32, host: *const ChangeHost) {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        let col = (*cursor(h)).col;
        let old = memline::reovim_ml_get_impl(current(h), line, false, h.memline());
        let new = if col == 0 {
            allocation::reovim_xstrdup(c"".as_ptr().cast(), h.allocation())
        } else {
            allocation::reovim_xstrnsave(old, col as usize, h.allocation())
        };
        let deleted = memline::reovim_ml_get_length(current(h), line, h.memline()) - col;
        memline::reovim_ml_replace_current(line, new, false, h.memline());
        reovim_change_inserted(line, (*cursor(h)).col, deleted, 0, h);
        if fix != 0 && (*cursor(h)).col > 0 {
            (*cursor(h)).col -= 1;
        }
    }
}
/// # Safety
/// Undo/save and deletion callbacks retain Native buffer lifetime; cursor is corrected before marks notify Lua.
pub unsafe extern "C-unwind" fn reovim_change_delete_lines(
    count: i32,
    undo: bool,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let first = (*cursor(h)).line;
        if count <= 0 {
            return;
        }
        if undo && crate::undo::reovim_undo_save_range(first, count, 2, h.undo()) == 0 {
            return;
        }
        let n = memline::reovim_ml_delete_range(current(h), first, count, 1, h.memline());
        (*cursor(h)).col = 0;
        self::retired::check_cursor_lnum(*(*h.window()).current_win());
        reovim_change_line_marks(first, n, true, h);
    }
}

/// # Safety
/// Insert/replace text and current window/buffer stay live; ownership transfers to memline before notifications.
pub unsafe extern "C-unwind" fn reovim_change_insert_character_bytes(
    text: *mut u8,
    char_len: usize,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window();
        visual(h);
        let col = (*cursor(h)).col as usize;
        let line = (*cursor(h)).line;
        let (old, line_len) = memline::ml_get_with_length(current(h), line, h.memline());
        let line_len = line_len as usize + 1;
        let mut old_len = 0usize;
        let mut new_len = char_len;
        if *h.state() & MODE_REPLACE_FLAG != 0 {
            if *h.state() & MODE_VREPLACE_FLAG != 0 {
                let old_list = *field::<i32>(*w.current_win(), W_P_LIST);
                if old_list != 0 && !CStr::from_ptr((*h.cpo()).cast()).to_bytes().contains(&b'L') {
                    *field::<i32>(*w.current_win(), W_P_LIST) = 0;
                }
                let mut column = 0;
                retired::getvcol(
                    *w.current_win(),
                    cursor(h),
                    ptr::null_mut(),
                    &mut column,
                    ptr::null_mut(),
                );
                let target =
                    column + self::retired::win_chartabsize(*w.current_win(), text, column);
                while *old.add(col + old_len) != 0 && column < target {
                    column += self::retired::win_chartabsize(
                        *w.current_win(),
                        old.add(col + old_len),
                        column,
                    );
                    if column > target && *old.add(col + old_len) == b'\t' {
                        break;
                    }
                    old_len += crate::grapheme::reovim_utfc_ptr2len(
                        old.add(col + old_len),
                        retired::utf_composinglike,
                    ) as usize;
                    if column > target {
                        new_len += (column - target) as usize;
                    }
                }
                *field::<i32>(*w.current_win(), W_P_LIST) = old_list;
            } else if *old.add(col) != 0 {
                old_len =
                    crate::grapheme::reovim_utfc_ptr2len(old.add(col), retired::utf_composinglike)
                        as usize;
            }
            retired::replace_push_nul();
            retired::replace_push(old.add(col), old_len);
        }
        let new =
            allocation::reovim_xmalloc(line_len + new_len - old_len, h.allocation()).cast::<u8>();
        if col > 0 {
            ptr::copy_nonoverlapping(old, new, col);
        }
        let p = new.add(col);
        if line_len > col + old_len {
            ptr::copy(
                old.add(col + old_len),
                p.add(new_len),
                line_len - col - old_len,
            );
        }
        ptr::copy(text, p, char_len);
        for i in char_len..new_len {
            *p.add(i) = b' ';
        }
        // Spaces padding the character are part of the NUL-free tail.
        let tail = new_len - char_len + line_len.saturating_sub(col + old_len + 1);
        // SAFETY: `text` was just copied from for `char_len` bytes above, so it is valid
        // for reads of `char_len` bytes, and nothing writes to it while the slice lives.
        let spliced = spliced_len(col, core::slice::from_raw_parts(text, char_len), tail);
        debug_assert_eq!(spliced, string_len(new));
        memline::reovim_ml_replace_current_len(line, new, spliced, false, h.memline());
        reovim_change_inserted(line, col as i32, old_len as i32, new_len as i32, h);
        if *h.showmatch() != 0
            && *h.state() & MODE_INSERT != 0
            && *h.silent() == 0
            && !self::retired::ins_compl_active()
        {
            retired::showmatch(crate::utf8::reovim_utf_ptr2char(text));
        }
        if *h.rightleft() == 0 || *h.state() & MODE_REPLACE_FLAG != 0 {
            (*cursor(h)).col += char_len as i32;
        }
    }
}

pub mod leader;

pub mod views;

pub mod notify;

pub mod common;

pub mod open;

mod retired;

pub unsafe fn appended_lines_buf(b: *mut c_void, line: i32, count: i32) {
    unsafe {
        reovim_change_appended(
            b,
            line,
            count,
            &raw const retired::reovim_storage_change_host,
        )
    }
}

pub unsafe fn deleted_lines_buf(b: *mut c_void, line: i32, count: i32) {
    unsafe {
        reovim_change_deleted(
            b,
            line,
            count,
            &raw const retired::reovim_storage_change_host,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::spliced_len;
    use core::ffi::CStr;

    /// Builds `head ++ text ++ tail ++ NUL` the way the insert paths do and checks that
    /// `spliced_len` equals the `string_len` it replaces. `string_len` is
    /// `CStr::from_ptr(..).count_bytes()`; the safe `from_bytes_until_nul` gives the same
    /// count on this owned, NUL-terminated buffer.
    fn check(head: &[u8], text: &[u8], tail: &[u8]) {
        let mut line = Vec::new();
        line.extend_from_slice(head);
        line.extend_from_slice(text);
        line.extend_from_slice(tail);
        line.push(0);
        let got = spliced_len(head.len(), text, tail.len());
        let want = CStr::from_bytes_until_nul(&line).unwrap().count_bytes();
        assert_eq!(got, want, "head={head:?} text={text:?} tail={tail:?}");
    }

    #[test]
    fn spliced_len_matches_string_len() {
        let long_1k = vec![b'a'; 1_000];
        let long_10k = "日本語x".repeat(2_500).into_bytes();
        let heads: [&[u8]; 4] = [b"", b"ab", &long_1k, &long_10k];
        let texts: [&[u8]; 8] = [
            b"",
            b"x",
            "é".as_bytes(),
            "😀".as_bytes(),
            b"\t",
            b"\0",
            b"ab\0cd",
            b"abc\0",
        ];
        let tails: [&[u8]; 4] = [b"", b"  ", b"tail", &long_1k];
        for head in heads {
            for text in texts {
                for tail in tails {
                    check(head, text, tail);
                }
            }
        }
    }
}
