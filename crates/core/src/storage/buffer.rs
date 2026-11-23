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
#[repr(C)]
pub struct Host {
    pub window: *const WindowHost,
    pub memline: *const MemlineHost,
    pub allocation: *const AllocationHost,
    pub top_number: *const i32,
    pub free_count: *const i32,
    pub changedtick: usize,
    pub channel: usize,
    pub force: i32,
    pub job_running: unsafe extern "C" fn(u64) -> bool,
    pub error: unsafe extern "C-unwind" fn(i32),
    pub icon: unsafe extern "C" fn(*const u8),
    pub title: unsafe extern "C" fn(*const u8),
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
/// # Safety
/// Buffer may be NULL; live Native option fields obey buftype's valid-value contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_type(b: *mut c_void, kind: i32, host: *const Host) -> bool {
    unsafe {
        if b.is_null() {
            return false;
        }
        let w = &*(*host).window;
        if kind == 0 {
            return *field::<bool>(b, w.buffer_help);
        }
        let text = *field::<*const u8>(b, w.cleanup_b_p_bt);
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
#[unsafe(no_mangle)]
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
            *field::<i32>(b, (*h.window).buf_number)
        };
        (*r).free_count = *h.free_count;
    }
}
/// # Safety
/// b owns an initialized changedtick value; watcher callbacks retain existing Rust changedtick behavior.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_increment_tick(b: *mut c_void, host: *const Host) {
    unsafe {
        let w = &*(*host).window;
        let tick = (*field::<Value>(b, w.buffer_tick_value)).data.number;
        reovim_buf_set_changedtick(b, tick.wrapping_add(1), w);
    }
}
/// # Safety
/// b owns its fixed changedtick dictionary item and b: dictionary; initialized number is read before replacement.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_buffer_init_tick(b: *mut c_void, host: *const Host) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        let tick = (*field::<Value>(b, w.buffer_tick_value)).data.number;
        let item = field::<Changedtick>(b, h.changedtick);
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
            w.values,
            *field::<*mut Dict>(b, w.buffer_vars),
            item.cast::<DictItem>(),
        );
    }
}
/// # Safety
/// Buffer and its memline are live; line access may invalidate an earlier cached line pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_buffer_empty(b: *mut c_void, host: *const Host) -> bool {
    unsafe {
        let h = &*host;
        let m = &*h.memline;
        let lines = field::<super::memline::Lines>(b, m.lines_offset);
        (*lines).count == 1 && *reovim_ml_get_impl(b, 1, false, m) == 0
    }
}

pub(crate) unsafe fn is_empty(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_empty(b, crate::diff::storage_buffer_host()) }
}
/// # Safety
/// Window and current buffer are live; their history uses the existing Rust setfpos implementation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_alt_position(win: *mut c_void, host: *const Host) {
    unsafe {
        let w = &*(*host).window;
        let p = field::<Position>(win, w.win_cursor);
        reovim_buflist_setfpos(*w.current_buf, win, (*p).line, (*p).col, true, w);
    }
}
/// # Safety
/// Buffer is live and its selected fmark points to initialized Native position storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_find_line(b: *mut c_void, host: *const Host) -> i32 {
    unsafe {
        let w = &*(*host).window;
        let mark = reovim_buflist_findfmark(b, w);
        (*field::<Position>(mark, w.fmark_position)).line
    }
}
/// # Safety
/// Arguments follow do_buffer_ext's original action/range contracts.
#[unsafe(no_mangle)]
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
            if force != 0 { h.force } else { 0 },
            h.window,
        )
    }
}
/// # Safety
/// Native title/icon allocations are owned; original pointers are deliberately retained after free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_free_titles(host: *const Host) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        reovim_xfree(
            *(w.last_title_value)(false).cast::<*mut c_void>(),
            h.allocation,
        );
        reovim_xfree(
            *(w.last_title_value)(true).cast::<*mut c_void>(),
            h.allocation,
        );
    }
}
/// # Safety
/// Native top file number is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_highest_number(host: *const Host) -> i32 {
    unsafe { *(*host).top_number - 1 }
}
/// # Safety
/// Buffer/terminal channel is live; the error primitive preserves the original message.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_buffer_no_write(
    b: *mut c_void,
    bang: bool,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        let running = !(*field::<*mut c_void>(b, w.buf_terminal)).is_null()
            && (h.job_running)(*field::<i64>(b, h.channel) as u64);
        (h.error)(i32::from(!running) + if bang { 0 } else { 2 });
    }
}
/// # Safety
/// Current live buffer and filename obey otherfile_buf's original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_otherfile(name: *mut u8, host: *const Host) -> bool {
    unsafe {
        let w = &*(*host).window;
        reovim_otherfile_buf(*w.current_buf, name, ptr::null_mut(), false, w)
    }
}
/// # Safety
/// Native title/icon strings are live; UI calls retain original icon-before-title ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_reset_title(host: *const Host) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        (h.icon)(*(w.last_title_value)(true));
        (h.title)(*(w.last_title_value)(false));
    }
}
/// # Safety
/// Native current buffer is live and follows no_write_message's error contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_buffer_current_no_write(host: *const Host) {
    unsafe { reovim_buffer_no_write(*(*(*host).window).current_buf, true, host) }
}
crate::foundations::layout!(
    reovim_storage_buffer_host_layout,
    Host {
        window,
        memline,
        allocation,
        top_number,
        free_count,
        changedtick,
        channel,
        force,
        job_running,
        error,
        icon,
        title
    }
);
crate::foundations::layout!(
    reovim_storage_buffer_reference_layout,
    Reference {
        buffer,
        number,
        free_count
    }
);
crate::foundations::layout!(
    reovim_storage_buffer_changedtick_layout,
    Changedtick { value, flags, key }
);

pub(crate) unsafe fn bt_quickfix(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_type(b, 2, crate::host_tables::storage_buffer()) }
}

pub(crate) unsafe fn bt_terminal(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_type(b, 3, crate::host_tables::storage_buffer()) }
}

pub(crate) unsafe fn buf_is_empty(b: *mut c_void) -> bool {
    unsafe { reovim_buffer_empty(b, crate::host_tables::storage_buffer()) }
}

pub(crate) unsafe fn do_buffer(
    action: i32,
    start: i32,
    direction: i32,
    count: i32,
    force: i32,
) -> i32 {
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
