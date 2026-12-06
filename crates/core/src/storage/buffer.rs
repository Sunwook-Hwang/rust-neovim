//! Complete the remaining buffer predicates, changedtick initialization and thin entry points.
use super::memline::{Host as MemlineHost, reovim_ml_get_impl};
use crate::{
    allocation::{AllocationHost, reovim_xfree},
    value::mbyte::Position,
    value::{
        Dict, DictItem, Payload, Value, reovim_tv_dict_add,
        window::{
            WindowHost, reovim_buf_set_changedtick, reovim_buflist_findfmark,
            reovim_buflist_setfpos, reovim_do_buffer_ext, reovim_otherfile_buf,
        },
    },
};
use core::{ffi::c_void, ptr};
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
/// `offsetof(buf_T, changedtick_di)`.
pub(crate) const CHANGEDTICK: usize = 216;
/// `offsetof(buf_T, b_p_channel)`.
pub(crate) const CHANNEL: usize = 10176;
/// `DOBUF_FORCEIT`.
pub(crate) const FORCE: i32 = 1;

#[repr(C)]
pub struct Host(pub u8);

impl Host {
    #[inline(always)]
    pub(crate) fn window(&self) -> *const WindowHost {
        &raw const crate::value::window::reovim_window_host
    }
    #[inline(always)]
    pub fn memline(&self) -> *const MemlineHost {
        &raw const super::memline::native::REOVIM_MEMLINE_HOST.0
    }
    #[inline(always)]
    pub fn allocation(&self) -> *const AllocationHost {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn top_number(&self) -> *const i32 {
        super::buffer_retired::top_number_ptr()
    }
    #[inline(always)]
    pub(crate) fn free_count(&self) -> *const i32 {
        super::buffer_retired::free_count_ptr()
    }
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
/// # Safety
/// Buffer may be NULL; live Native option fields obey buftype's valid-value contract.
pub unsafe extern "C" fn reovim_buffer_type(b: *mut c_void, kind: i32, _host: *const Host) -> bool {
    unsafe {
        if b.is_null() {
            return false;
        }
        if kind == 0 {
            return *field::<bool>(b, crate::value::window::BUFFER_HELP);
        }
        let text = *field::<*const u8>(b, crate::value::window::CLEANUP_B_P_BT);
        match kind {
            1 => *text == 0,
            2 => *text == b'q',
            3 => *text == b't',
            4 => *text == b'p',
            5 => *text == b'n' && *text.add(2) == b'f',
            _ => false,
        }
    }
}
/// # Safety
/// Buffer reference is writable; the optional buffer and Native generation counter are live.
pub unsafe extern "C" fn reovim_buffer_reference(
    r: *mut Reference,
    b: *mut c_void,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        (*r).buffer = b;
        (*r).number = if b.is_null() {
            0
        } else {
            *field::<i32>(b, crate::value::window::BUF_NUMBER)
        };
        (*r).free_count = *h.free_count();
    }
}
/// Reads `buf->changedtick` directly (`RS-141`).
/// # Safety
/// `b` is a live buffer pointer with an initialized `changedtick` field.
#[inline]
pub unsafe fn buf_changedtick(b: *mut c_void) -> i64 {
    // SAFETY: Caller guarantees `b` is a live `buf_T`.
    unsafe {
        (*field::<Value>(b, crate::value::window::BUFFER_TICK_VALUE))
            .data
            .number
    }
}

/// # Safety
/// b owns an initialized changedtick value; watcher callbacks retain existing Rust changedtick behavior.
pub unsafe extern "C" fn reovim_buffer_increment_tick(b: *mut c_void, host: *const Host) {
    unsafe {
        let w = &*(*host).window();
        let tick = (*field::<Value>(b, crate::value::window::BUFFER_TICK_VALUE))
            .data
            .number;
        reovim_buf_set_changedtick(b, tick.wrapping_add(1), w);
    }
}
/// # Safety
/// b owns its fixed changedtick dictionary item and b: dictionary; initialized number is read before replacement.
pub unsafe extern "C" fn reovim_storage_buffer_init_tick(b: *mut c_void, host: *const Host) {
    unsafe {
        let h = &*host;
        let w = &*h.window();
        let tick = (*field::<Value>(b, crate::value::window::BUFFER_TICK_VALUE))
            .data
            .number;
        let item = field::<Changedtick>(b, CHANGEDTICK);
        item.write(Changedtick {
            value: Value {
                kind: 1,
                lock: 2,
                data: Payload { number: tick },
            },
            flags: 1 | 4,
            key: *b"changedtick\0",
        });
        reovim_tv_dict_add(
            w.values(),
            *field::<*mut Dict>(b, crate::value::window::BUFFER_VARS),
            item.cast::<DictItem>(),
        );
    }
}
/// # Safety
/// Buffer and its memline are live; line access may invalidate an earlier cached line pointer.
pub unsafe extern "C-unwind" fn reovim_buffer_empty(b: *mut c_void, host: *const Host) -> bool {
    unsafe {
        let h = &*host;
        let m = &*h.memline();
        let lines = field::<super::memline::Lines>(b, super::memline::LINES_OFFSET);
        (*lines).count == 1 && *reovim_ml_get_impl(b, 1, false, m) == 0
    }
}

pub unsafe fn is_empty(b: *mut c_void) -> bool {
    unsafe {
        reovim_buffer_empty(
            b,
            (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host).cast(),
        )
    }
}
/// # Safety
/// Window and current buffer are live; their history uses the existing Rust setfpos implementation.
pub unsafe extern "C" fn reovim_buffer_alt_position(win: *mut c_void, host: *const Host) {
    unsafe {
        let w = &*(*host).window();
        let p = field::<Position>(win, w.win_cursor());
        reovim_buflist_setfpos(*w.current_buf(), win, (*p).line, (*p).col, true, w);
    }
}
/// # Safety
/// Buffer is live and its selected fmark points to initialized Native position storage.
pub unsafe extern "C" fn reovim_buffer_find_line(b: *mut c_void, host: *const Host) -> i32 {
    unsafe {
        let w = &*(*host).window();
        let mark = reovim_buflist_findfmark(b, w);
        (*field::<Position>(mark, crate::value::window::FMARK_POSITION)).line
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
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        reovim_do_buffer_ext(
            action,
            start,
            direction,
            count,
            if force != 0 { FORCE } else { 0 },
            h.window(),
        )
    }
}
/// # Safety
/// Native title/icon allocations are owned; original pointers are deliberately retained after free.
pub unsafe extern "C" fn reovim_buffer_free_titles(host: *const Host) {
    unsafe {
        let h = &*host;
        reovim_xfree(
            *crate::storage::buffer_retired::reovim_buffer_last_title_value(false)
                .cast::<*mut c_void>(),
            h.allocation(),
        );
        reovim_xfree(
            *crate::storage::buffer_retired::reovim_buffer_last_title_value(true)
                .cast::<*mut c_void>(),
            h.allocation(),
        );
    }
}
/// # Safety
/// Native top file number is initialized.
pub unsafe extern "C" fn reovim_buffer_highest_number(host: *const Host) -> i32 {
    unsafe { *(*host).top_number() - 1 }
}
/// # Safety
/// Buffer/terminal channel is live; the error primitive preserves the original message.
pub unsafe extern "C-unwind" fn reovim_buffer_no_write(
    b: *mut c_void,
    bang: bool,
    _host: *const Host,
) {
    unsafe {
        let running = !(*field::<*mut c_void>(b, crate::value::window::BUF_TERMINAL)).is_null()
            && crate::event::channel::reovim_channel_job_running_native(
                *field::<i64>(b, CHANNEL) as u64
            );
        super::buffer_retired::storage_no_write_error(
            i32::from(!running) + if bang { 0 } else { 2 },
        );
    }
}
/// # Safety
/// Current live buffer and filename obey otherfile_buf's original contract.
pub unsafe extern "C" fn reovim_buffer_otherfile(name: *mut u8, host: *const Host) -> bool {
    unsafe {
        let w = &*(*host).window();
        reovim_otherfile_buf(*w.current_buf(), name, ptr::null_mut(), false, w)
    }
}
/// # Safety
/// Native title/icon strings are live; UI calls retain original icon-before-title ordering.
pub unsafe extern "C" fn reovim_buffer_reset_title(_host: *const Host) {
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
pub unsafe extern "C-unwind" fn reovim_buffer_current_no_write(host: *const Host) {
    unsafe { reovim_buffer_no_write(*(*(*host).window()).current_buf(), true, host) }
}

pub unsafe fn bt_quickfix(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_type(b, 2, crate::host_tables::storage_buffer()) }
}

pub unsafe fn bt_terminal(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_type(b, 3, crate::host_tables::storage_buffer()) }
}

pub(crate) unsafe fn buf_is_empty(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_empty(b, crate::host_tables::storage_buffer()) }
}

pub unsafe fn do_buffer(action: i32, start: i32, direction: i32, count: i32, force: i32) -> i32 {
    unsafe {
        reovim_buffer_dispatch(
            action,
            start,
            direction,
            count,
            force,
            crate::host_tables::storage_buffer(),
        )
    }
}
