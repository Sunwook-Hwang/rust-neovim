//! Complete the remaining buffer predicates, changedtick initialization and thin entry points.
use crate::value::{
    TypedPayload, Value,
    dict_item::DictItem,
    window::{buf_set_changedtick, buflist_setfpos, otherfile_buf, reovim_do_buffer_ext},
};
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, win};

fn no_write_error_code(running_terminal: bool, bang: bool) -> i32 {
    i32::from(!running_terminal) + if bang { 0 } else { 2 }
}

/// `DOBUF_FORCEIT`.
pub(crate) const FORCE: i32 = 1;

/// Reads `buf->changedtick` in pure Safe Rust via [`LiveBuffer`].
#[inline]
pub fn buf_changedtick_live(buf: LiveBuffer<'_>) -> i64 {
    buf.changedtick()
}

/// b owns an initialized changedtick value; watcher callbacks retain existing Rust changedtick behavior.
pub extern "C" fn reovim_buffer_increment_tick(b: *mut c_void) {
    if let Some(buf) = LiveBufferMut::find(b) {
        let tick = buf.as_ref().changedtick().wrapping_add(1);
        buf_set_changedtick(Some(buf), tick);
    }
}

/// `buf_init_changedtick()`: puts the count of changes in the variables of the buffer.
pub(crate) fn init_changedtick(buf: &LiveBufferMut<'_>) {
    let tick = buf.as_ref().changedtick();
    let value = Value::with_lock(TypedPayload::Number(tick), 2);
    let flags = DictItem::READ_ONLY | DictItem::FIXED;
    if let Some(mut variables) = crate::value::window::scope_vars::of_buffer(buf.as_ref()) {
        let _ = variables.add_item(b"changedtick", value, flags);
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
    LiveBuffer::find(b).is_some_and(buffer_empty_live)
}

pub use reovim_buffer_empty as is_empty;
pub(crate) use reovim_buffer_empty as buf_is_empty;

/// The alternate file of the window takes its last cursor position in that buffer.
pub extern "C" fn reovim_buffer_alt_position(w: *mut c_void) {
    let Some(live_win) = LiveWindow::find(w) else {
        return;
    };
    let cursor = live_win.read(win::CURSOR);
    buflist_setfpos(
        crate::value::window::host::curbuf_live_mut(),
        LiveWindowMut::find(w),
        cursor.line,
        cursor.col,
        true,
    );
}

/// # Safety
/// Buffer is live and its selected fmark points to initialized Native position storage.
pub unsafe extern "C" fn reovim_buffer_find_line(b: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `b` is null or a live `buf_T`.
    let buffer = LiveBuffer::find(b);
    crate::value::window::frame::buflist_findfmark(buffer)
        .position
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

/// Says that a buffer has changes that are not written, or that its terminal job runs.
pub extern "C-unwind" fn reovim_buffer_no_write(b: *mut c_void, bang: bool) {
    let buf = LiveBuffer::find(b);
    buffer_no_write_live(buf, bang);
}

/// `otherfile()`: whether `name` is not the file of the current buffer.
pub fn reovim_buffer_otherfile(name: Option<&core::ffi::CStr>) -> bool {
    otherfile_buf(crate::value::window::host::curbuf_live(), name, None, false)
}

/// Re-emits the retained icon and title strings (icon before title).
pub extern "C" fn reovim_buffer_reset_title() {
    use super::buffer_retired::{last_title, storage_icon, storage_title};
    storage_icon(last_title(true).as_deref());
    storage_title(last_title(false).as_deref());
}

pub extern "C-unwind" fn reovim_buffer_current_no_write() {
    buffer_no_write_live(crate::value::window::host::curbuf_live(), true);
}

#[cfg(test)]
mod tests {
    use super::no_write_error_code;

    #[test]
    fn no_write_error_code_matches_contract() {
        assert_eq!(no_write_error_code(true, true), 0);
        assert_eq!(no_write_error_code(false, true), 1);
        assert_eq!(no_write_error_code(true, false), 2);
        assert_eq!(no_write_error_code(false, false), 3);
    }
}
