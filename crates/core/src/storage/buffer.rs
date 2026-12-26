//! Complete the remaining buffer predicates, changedtick initialization and thin entry points.
use crate::value::{
    Dict, DictItem, TypedPayload, Value, reovim_tv_dict_add,
    window::{
        reovim_buf_set_changedtick, reovim_buflist_setfpos, reovim_do_buffer_ext,
        reovim_otherfile_buf,
    },
};
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, buf, fmark, win};

#[repr(C)]
pub struct Changedtick {
    pub value: Value,
    pub flags: u8,
    pub key: [u8; 12],
}

// `buf::TICK_VALUE` is the changedtick dict item's typval header and `buf::CHANGEDTICK` its
// number payload; readers of the number must use `CHANGEDTICK` (`changedtick()`), never the header.
const _: () = assert!(
    buf::TICK_VALUE.offset() + core::mem::offset_of!(Value, data) == buf::CHANGEDTICK.offset()
);

fn no_write_error_code(running_terminal: bool, bang: bool) -> i32 {
    i32::from(!running_terminal) + if bang { 0 } else { 2 }
}

fn changedtick_entry(tick: i64) -> Changedtick {
    Changedtick {
        value: Value::with_lock(TypedPayload::Number(tick), 2),
        flags: 1 | 4,
        key: *b"changedtick\0",
    }
}

/// `DOBUF_FORCEIT`.
pub(crate) const FORCE: i32 = 1;

/// Reads `buf->changedtick` in pure Safe Rust via [`LiveBuffer`].
#[inline]
pub fn buf_changedtick_live(buf: LiveBuffer<'_>) -> i64 {
    buf.changedtick()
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
    buf.line_count() == 1 && super::memline::with_buf_line(buf, 1, |line| line.is_empty())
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
    // SAFETY: Caller guarantees `b` is null or a live `buf_T`.
    let buffer = unsafe { LiveBuffer::from_raw(b) };
    crate::value::window::frame::buflist_findfmark_live(buffer)
        .read(fmark::POSITION)
        .line
}

/// Dispatches buffer switching/wiping/unloading per `do_buffer_ext`.
pub extern "C" fn reovim_buffer_dispatch(
    action: i32,
    start: i32,
    direction: i32,
    count: i32,
    force: i32,
) -> i32 {
    reovim_do_buffer_ext(
        action,
        start,
        direction,
        count,
        if force != 0 { FORCE } else { 0 },
    )
}

pub use reovim_buffer_dispatch as do_buffer;

pub extern "C" fn reovim_buffer_highest_number() -> i32 {
    super::buffer_retired::top_number_load() - 1
}

fn buffer_no_write_live(buf: Option<LiveBuffer<'_>>, bang: bool) {
    let running = buf
        .and_then(LiveBuffer::terminal_channel)
        .is_some_and(|ch| crate::event::channel::reovim_channel_job_running_native(ch));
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

/// Re-emits the retained icon and title strings (icon before title).
pub extern "C" fn reovim_buffer_reset_title() {
    // SAFETY: Main-thread read of retained title/icon C strings in static slots; each non-null pointer is NUL-terminated.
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

pub extern "C-unwind" fn reovim_buffer_current_no_write() {
    buffer_no_write_live(crate::value::window::host::curbuf_live(), true);
}

#[cfg(test)]
mod tests {
    use super::{changedtick_entry, no_write_error_code};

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
