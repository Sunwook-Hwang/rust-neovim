//! Complete the remaining buffer predicates, changedtick initialization and thin entry points.
use crate::{
    allocation::reovim_xfree,
    value::{
        Dict, DictItem, Payload, Value, reovim_tv_dict_add,
        window::{
            reovim_buf_set_changedtick, reovim_buflist_findfmark, reovim_buflist_setfpos,
            reovim_do_buffer_ext, reovim_otherfile_buf,
        },
    },
};
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveFMark, LiveWindow, buf, fmark, win};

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

/// Classifies `buf` against `kind` in Safe Rust via [`LiveBuffer`].
#[inline]
pub fn buffer_type_live(buf: LiveBuffer<'_>, kind: BufferTypeKind) -> bool {
    if kind == BufferTypeKind::Help {
        return buf.is_help();
    }
    matches_buftype_bytes(kind, false, buf.read_cstr_bytes(buf::BUFTYPE))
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

fn write_buffer_reference(reference: &mut Reference, buf: Option<LiveBuffer<'_>>, free_count: i32) {
    reference.buffer = buf.map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    reference.number = buf.map_or(0, LiveBuffer::number);
    reference.free_count = free_count;
}

/// # Safety
/// Buffer reference is writable; the optional buffer and Native generation counter are live.
pub unsafe extern "C" fn reovim_buffer_reference(r: *mut Reference, b: *mut c_void) {
    // SAFETY: Caller passes writable `r` and null or live `buf_T` on the main thread.
    let (reference, buf) = unsafe { (&mut *r, LiveBuffer::from_raw(b)) };
    write_buffer_reference(reference, buf, super::buffer_retired::free_count_load());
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

/// Returns `true` when `buf` contains a single empty line.
#[inline]
pub fn buffer_empty_live(buf: LiveBuffer<'_>) -> bool {
    buf.line_count() == 1 && super::memline::native::with_buf_line(buf, 1, |line| line.is_empty())
}

/// # Safety
/// Buffer and its memline are live; line access may invalidate an earlier cached line pointer.
pub unsafe extern "C-unwind" fn reovim_buffer_empty(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` with initialized memline.
    unsafe { LiveBuffer::from_raw(b) }.is_some_and(buffer_empty_live)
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
    let fmark = unsafe {
        let mark = reovim_buflist_findfmark(b);
        LiveFMark::from_raw(mark)
    };
    fmark.map_or(0, |mark| mark.read(fmark::POSITION).line)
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
            (*crate::storage::buffer_retired::reovim_buffer_last_title_value(false))
                .cast::<c_void>(),
        );
        reovim_xfree(
            (*crate::storage::buffer_retired::reovim_buffer_last_title_value(true))
                .cast::<c_void>(),
        );
    }
}

pub extern "C" fn reovim_buffer_highest_number() -> i32 {
    super::buffer_retired::top_number_load() - 1
}

fn buffer_no_write_live(buf: Option<LiveBuffer<'_>>, bang: bool) {
    let running = buf
        .and_then(LiveBuffer::terminal_channel)
        .is_some_and(|ch| {
            // SAFETY: `ch` is a live channel ID owned by `buf`'s terminal on the main thread.
            unsafe { crate::event::channel::reovim_channel_job_running_native(ch) }
        });
    super::buffer_retired::storage_no_write_error(no_write_error_code(running, bang));
}

/// # Safety
/// Buffer/terminal channel is live; the error primitive preserves the original message.
pub unsafe extern "C-unwind" fn reovim_buffer_no_write(b: *mut c_void, bang: bool) {
    // SAFETY: Caller guarantees `b` is null or a live `buf_T` with initialized terminal/channel fields.
    let buf = unsafe { LiveBuffer::from_raw(b) };
    buffer_no_write_live(buf, bang);
}

/// # Safety
/// Current live buffer and filename obey otherfile_buf's original contract.
pub unsafe extern "C" fn reovim_buffer_otherfile(name: *mut u8) -> bool {
    let curbuf = crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr());
    // SAFETY: Caller passes a valid NUL-terminated filename on the main thread.
    unsafe { reovim_otherfile_buf(curbuf, name, ptr::null_mut(), false) }
}

/// # Safety
/// Native title/icon strings are live; UI calls retain original icon-before-title ordering.
pub unsafe extern "C" fn reovim_buffer_reset_title() {
    // SAFETY: Main-thread access to retained title/icon C strings.
    unsafe {
        let icon = *crate::storage::buffer_retired::reovim_buffer_last_title_value(true);
        let title = *crate::storage::buffer_retired::reovim_buffer_last_title_value(false);
        super::buffer_retired::storage_icon(
            (!icon.is_null()).then(|| core::ffi::CStr::from_ptr(icon.cast())),
        );
        super::buffer_retired::storage_title(
            (!title.is_null()).then(|| core::ffi::CStr::from_ptr(title.cast())),
        );
    }
}

/// # Safety
/// Native current buffer is live and follows no_write_message's error contract.
pub unsafe extern "C-unwind" fn reovim_buffer_current_no_write() {
    buffer_no_write_live(crate::value::window::host::curbuf_live(), true);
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
    use super::{
        BufferTypeKind, Reference, changedtick_entry, matches_buftype_bytes, no_write_error_code,
        write_buffer_reference,
    };
    use core::ptr;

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

    #[test]
    fn write_buffer_reference_clears_when_buffer_is_none() {
        let mut reference = Reference {
            buffer: ptr::NonNull::<u8>::dangling().as_ptr().cast(),
            number: 99,
            free_count: 1,
        };
        write_buffer_reference(&mut reference, None, 7);
        assert!(reference.buffer.is_null());
        assert_eq!(reference.number, 0);
        assert_eq!(reference.free_count, 7);
    }
}
