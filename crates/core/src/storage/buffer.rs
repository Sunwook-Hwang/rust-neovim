//! Complete the remaining buffer predicates, changedtick initialization and thin entry points.
use super::memline::reovim_ml_get_impl;
use crate::{
    allocation::reovim_xfree,
    value::mbyte::Position,
    value::{
        Dict, DictItem, Payload, Value, reovim_tv_dict_add,
        window::{
            reovim_buf_set_changedtick, reovim_buflist_findfmark, reovim_buflist_setfpos,
            reovim_do_buffer_ext, reovim_otherfile_buf,
        },
    },
};
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, buf, win};

#[repr(C)]
pub struct Reference {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}
#[repr(C)]
pub struct Changedtick {
    pub value: Value,
    pub flags: u8,
    pub key: [u8; 12],
}

/// Typed classification for `'buftype'` / help-buffer queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferTypeKind {
    Help,
    Normal,
    Quickfix,
    Terminal,
    Prompt,
    Nofile,
}

impl BufferTypeKind {
    pub const fn from_code(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Help),
            1 => Some(Self::Normal),
            2 => Some(Self::Quickfix),
            3 => Some(Self::Terminal),
            4 => Some(Self::Prompt),
            5 => Some(Self::Nofile),
            _ => None,
        }
    }
}

/// Pure Safe Rust predicate matching `'buftype'` bytes against `BufferTypeKind`.
pub fn matches_buftype_bytes(kind: BufferTypeKind, is_help: bool, buftype: &[u8]) -> bool {
    match kind {
        BufferTypeKind::Help => is_help,
        BufferTypeKind::Normal => buftype.is_empty(),
        BufferTypeKind::Quickfix => buftype.first() == Some(&b'q'),
        BufferTypeKind::Terminal => buftype.first() == Some(&b't'),
        BufferTypeKind::Prompt => buftype.first() == Some(&b'p'),
        BufferTypeKind::Nofile => buftype.first() == Some(&b'n') && buftype.get(2) == Some(&b'f'),
    }
}

fn no_write_error_code(running_terminal: bool, bang: bool) -> i32 {
    i32::from(!running_terminal) + if bang { 0 } else { 2 }
}

fn changedtick_entry(tick: i64) -> Changedtick {
    Changedtick {
        value: Value {
            kind: 1,
            lock: 2,
            data: Payload { number: tick },
        },
        flags: 1 | 4,
        key: *b"changedtick\0",
    }
}

/// `DOBUF_FORCEIT`.
pub(crate) const FORCE: i32 = 1;

#[inline(always)]
pub(crate) fn top_number() -> *const i32 {
    super::buffer_retired::top_number_ptr()
}
#[inline(always)]
pub(crate) fn free_count() -> *const i32 {
    super::buffer_retired::free_count_ptr()
}

/// Classifies `buf` against `kind` in Safe Rust via [`LiveBuffer`].
#[inline]
pub fn buffer_type_live(buf: LiveBuffer<'_>, kind: BufferTypeKind) -> bool {
    if kind == BufferTypeKind::Help {
        return buf.is_help();
    }
    let text = buf.buftype_ptr();
    let bytes = if text.is_null() {
        &[][..]
    } else {
        // SAFETY: `LiveBuffer` guarantees `b_p_bt` is a valid NUL-terminated option string.
        unsafe { core::ffi::CStr::from_ptr(text.cast()).to_bytes() }
    };
    matches_buftype_bytes(kind, false, bytes)
}

/// # Safety
/// Buffer may be NULL; live Native option fields obey buftype's valid-value contract.
pub unsafe extern "C" fn reovim_buffer_type(b: *mut c_void, kind: i32) -> bool {
    let Some(kind) = BufferTypeKind::from_code(kind) else {
        return false;
    };
    // SAFETY: When non-null, caller guarantees `b` points to a live `buf_T`.
    unsafe { LiveBuffer::from_raw(b) }.is_some_and(|buf| buffer_type_live(buf, kind))
}

/// # Safety
/// Buffer reference is writable; the optional buffer and Native generation counter are live.
pub unsafe extern "C" fn reovim_buffer_reference(r: *mut Reference, b: *mut c_void) {
    // SAFETY: Caller passes writable `r` and null or live `buf_T` on the main thread.
    unsafe {
        (*r).buffer = b;
        (*r).number = LiveBuffer::from_raw(b).map_or(0, LiveBuffer::number);
        (*r).free_count = *free_count();
    }
}

/// Reads `buf->changedtick` in pure Safe Rust via [`LiveBuffer`].
#[inline]
pub fn buf_changedtick_live(buf: LiveBuffer<'_>) -> i64 {
    buf.changedtick()
}

/// Reads `buf->changedtick` directly (`RS-141`).
/// # Safety
/// `b` is a live buffer pointer with an initialized `changedtick` field.
#[inline]
pub unsafe fn buf_changedtick(b: *mut c_void) -> i64 {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T`.
    unsafe { LiveBuffer::from_raw(b) }.map_or(0, buf_changedtick_live)
}

/// # Safety
/// b owns an initialized changedtick value; watcher callbacks retain existing Rust changedtick behavior.
pub unsafe extern "C" fn reovim_buffer_increment_tick(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` with initialized `changedtick`.
    unsafe {
        if let Some(buf) = LiveBuffer::from_raw(b) {
            reovim_buf_set_changedtick(buf.as_ptr(), buf.changedtick().wrapping_add(1));
        }
    }
}

/// # Safety
/// b owns its fixed changedtick dictionary item and b: dictionary; initialized number is read before replacement.
pub unsafe extern "C" fn reovim_storage_buffer_init_tick(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` with initialized `changedtick_di` and `b_vars`.
    unsafe {
        if let Some(buf) = LiveBufferMut::from_raw(b) {
            let tick = buf.as_ref().changedtick();
            let item = buf.field_ptr(buf::TICK_VALUE).cast::<Changedtick>();
            item.write(changedtick_entry(tick));
            reovim_tv_dict_add(buf.read(buf::VARS).cast::<Dict>(), item.cast::<DictItem>());
        }
    }
}

/// # Safety
/// Buffer and its memline are live; line access may invalidate an earlier cached line pointer.
pub unsafe extern "C-unwind" fn reovim_buffer_empty(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` with initialized memline.
    unsafe {
        LiveBuffer::from_raw(b).is_some_and(|buf| {
            buf.line_count() == 1 && *reovim_ml_get_impl(buf.as_ptr(), 1, false) == 0
        })
    }
}

pub use reovim_buffer_empty as is_empty;
pub(crate) use reovim_buffer_empty as buf_is_empty;

/// # Safety
/// Window and current buffer are live; their history uses the existing Rust setfpos implementation.
pub unsafe extern "C" fn reovim_buffer_alt_position(w: *mut c_void) {
    // SAFETY: Caller guarantees `w` is a live non-null `win_T` on the main thread.
    unsafe {
        let (Some(live_win), Some(cur_buf)) = (
            LiveWindow::from_raw(w),
            crate::value::window::host::curbuf_live(),
        ) else {
            return;
        };
        let cursor = live_win.read(win::CURSOR);
        reovim_buflist_setfpos(
            cur_buf.as_ptr(),
            live_win.as_ptr(),
            cursor.line,
            cursor.col,
            true,
        );
    }
}

/// # Safety
/// Buffer is live and its selected fmark points to initialized Native position storage.
pub unsafe extern "C" fn reovim_buffer_find_line(b: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T` and `reovim_buflist_findfmark` returns a valid fmark.
    unsafe {
        let mark = reovim_buflist_findfmark(b);
        (*mark
            .cast::<u8>()
            .add(crate::value::window::FMARK_POSITION)
            .cast::<Position>())
        .line
    }
}

/// # Safety
/// Arguments follow do_buffer_ext's original action/range contracts.
pub unsafe extern "C" fn reovim_buffer_dispatch(
    action: i32,
    start: i32,
    direction: i32,
    count: i32,
    force: i32,
) -> i32 {
    // SAFETY: Caller upholds `do_buffer_ext` action/range contract on the main thread.
    unsafe {
        reovim_do_buffer_ext(
            action,
            start,
            direction,
            count,
            if force != 0 { FORCE } else { 0 },
        )
    }
}

pub use reovim_buffer_dispatch as do_buffer;

/// # Safety
/// Native title/icon allocations are owned; original pointers are deliberately retained after free.
pub unsafe extern "C" fn reovim_buffer_free_titles() {
    // SAFETY: Main-thread teardown freeing owned title/icon C strings.
    unsafe {
        reovim_xfree(
            *crate::storage::buffer_retired::reovim_buffer_last_title_value(false)
                .cast::<*mut c_void>(),
        );
        reovim_xfree(
            *crate::storage::buffer_retired::reovim_buffer_last_title_value(true)
                .cast::<*mut c_void>(),
        );
    }
}

/// # Safety
/// Native top file number is initialized.
pub unsafe extern "C" fn reovim_buffer_highest_number() -> i32 {
    // SAFETY: `top_number()` points to initialized static buffer counter on the main thread.
    unsafe { *top_number() - 1 }
}

/// # Safety
/// Buffer/terminal channel is live; the error primitive preserves the original message.
pub unsafe extern "C-unwind" fn reovim_buffer_no_write(b: *mut c_void, bang: bool) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` with initialized terminal/channel fields.
    unsafe {
        let running = LiveBuffer::from_raw(b)
            .and_then(LiveBuffer::terminal_channel)
            .is_some_and(|ch| crate::event::channel::reovim_channel_job_running_native(ch));
        super::buffer_retired::storage_no_write_error(no_write_error_code(running, bang));
    }
}

/// # Safety
/// Current live buffer and filename obey otherfile_buf's original contract.
pub unsafe extern "C" fn reovim_buffer_otherfile(name: *mut u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated filename on the main thread.
    unsafe {
        reovim_otherfile_buf(
            *crate::value::window::host::current_buf(),
            name,
            ptr::null_mut(),
            false,
        )
    }
}

/// # Safety
/// Native title/icon strings are live; UI calls retain original icon-before-title ordering.
pub unsafe extern "C" fn reovim_buffer_reset_title() {
    // SAFETY: Main-thread access to retained title/icon C strings.
    unsafe {
        super::buffer_retired::storage_icon(
            *crate::storage::buffer_retired::reovim_buffer_last_title_value(true),
        );
        super::buffer_retired::storage_title(
            *crate::storage::buffer_retired::reovim_buffer_last_title_value(false),
        );
    }
}

/// # Safety
/// Native current buffer is live and follows no_write_message's error contract.
pub unsafe extern "C-unwind" fn reovim_buffer_current_no_write() {
    // SAFETY: `current_buf()` points to a live `buf_T` on the main thread.
    unsafe { reovim_buffer_no_write(*crate::value::window::host::current_buf(), true) }
}

pub unsafe fn bt_quickfix(b: *mut c_void) -> bool {
    // SAFETY: Caller passes null or a live `buf_T`.
    unsafe { reovim_buffer_type(b, 2) }
}

pub unsafe fn bt_terminal(b: *mut c_void) -> bool {
    // SAFETY: Caller passes null or a live `buf_T`.
    unsafe { reovim_buffer_type(b, 3) }
}

#[cfg(test)]
mod tests {
    use super::{BufferTypeKind, changedtick_entry, matches_buftype_bytes, no_write_error_code};

    #[test]
    fn buffer_type_classification_handles_all_kinds_and_short_slices() {
        assert_eq!(BufferTypeKind::from_code(0), Some(BufferTypeKind::Help));
        assert_eq!(BufferTypeKind::from_code(5), Some(BufferTypeKind::Nofile));
        assert_eq!(BufferTypeKind::from_code(6), None);

        assert!(matches_buftype_bytes(BufferTypeKind::Help, true, b""));
        assert!(!matches_buftype_bytes(BufferTypeKind::Help, false, b"help"));
        assert!(matches_buftype_bytes(BufferTypeKind::Normal, false, b""));
        assert!(!matches_buftype_bytes(
            BufferTypeKind::Normal,
            false,
            b"nofile"
        ));
        assert!(matches_buftype_bytes(
            BufferTypeKind::Quickfix,
            false,
            b"quickfix"
        ));
        assert!(matches_buftype_bytes(
            BufferTypeKind::Terminal,
            false,
            b"terminal"
        ));
        assert!(matches_buftype_bytes(
            BufferTypeKind::Prompt,
            false,
            b"prompt"
        ));
        assert!(matches_buftype_bytes(
            BufferTypeKind::Nofile,
            false,
            b"nofile"
        ));
        // Short 1-byte `"n"` must not OOB read byte index 2
        assert!(!matches_buftype_bytes(BufferTypeKind::Nofile, false, b"n"));
        assert!(!matches_buftype_bytes(
            BufferTypeKind::Nofile,
            false,
            b"nowrite"
        ));
    }

    #[test]
    fn no_write_error_code_and_changedtick_entry_match_contract() {
        assert_eq!(no_write_error_code(true, true), 0);
        assert_eq!(no_write_error_code(false, true), 1);
        assert_eq!(no_write_error_code(true, false), 2);
        assert_eq!(no_write_error_code(false, false), 3);

        let entry = changedtick_entry(42);
        assert_eq!(entry.value.kind, 1);
        assert_eq!(entry.value.lock, 2);
        assert_eq!(entry.flags, 5);
        assert_eq!(&entry.key, b"changedtick\0");
    }
}
