//! Ex command depth accounting and uncredited thin service entry points.
use super::{files::FileHost, lines::Getter, ranges::Exarg};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct ServiceHost {
    pub files: *const FileHost,
    pub depth: *mut i32,
    pub maximum_depth: *const i64,
    pub start: unsafe extern "C" fn(),
    pub end: unsafe extern "C" fn(),
    pub command: unsafe extern "C-unwind" fn(*mut u8, Option<Getter>, *mut c_void, i32) -> i32,
    pub command_flags: i32,
    pub goto_byte: unsafe extern "C" fn(i32),
    pub redo: unsafe extern "C-unwind" fn(i32),
    pub float_remove: unsafe extern "C-unwind" fn(bool, i32),
    pub popup: unsafe extern "C-unwind" fn(*const u8, i32),
    pub preserve: unsafe extern "C-unwind" fn(*mut c_void, bool, bool),
    pub error_buffer: *mut u8,
    pub error_capacity: usize,
    pub format: unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8),
}
/// # Safety
/// Depth and maximum-depth globals retain Native command nesting contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_do_cmdline_start(host: *const ServiceHost) -> i32 {
    unsafe {
        let h = &*host;
        assert!(*h.depth >= 0);
        if *h.depth >= 200 && i64::from(*h.depth) >= *h.maximum_depth {
            return 0;
        }
        *h.depth += 1;
        (h.start)();
        1
    }
}
/// # Safety
/// Matching command start has incremented the depth counter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_do_cmdline_end(host: *const ServiceHost) {
    unsafe {
        let h = &*host;
        *h.depth -= 1;
        assert!(*h.depth >= 0);
        (h.end)();
    }
}
/// # Safety
/// Command is borrowed and the Native command-line service owns any returned parser state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_cmdline_cmd(
    command: *const u8,
    host: *const ServiceHost,
) -> i32 {
    unsafe {
        let h = &*host;
        (h.command)(command.cast_mut(), None, ptr::null_mut(), h.command_flags)
    }
}
/// # Safety
/// Message/argument are terminated; the returned error buffer is shared Native storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_errmsg(
    message: *const u8,
    arg: *const u8,
    host: *const ServiceHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        (h.format)(h.error_buffer, h.error_capacity, message, arg);
        h.error_buffer
    }
}
/// # Safety
/// Exarg follows Native byte-navigation contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_goto(e: *mut Exarg, host: *const ServiceHost) {
    unsafe {
        ((*host).goto_byte)((*e).line2);
    }
}
/// # Safety
/// Native redo service owns undo state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_redo(_e: *mut Exarg, host: *const ServiceHost) {
    unsafe {
        ((*host).redo)(1);
    }
}
/// # Safety
/// Exarg remains borrowed across the Native bang service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_bang(e: *mut Exarg, host: *const ServiceHost) {
    unsafe {
        ((*(*host).files).bang)((*e).addr_count, e, (*e).forceit != 0, true, true);
    }
}
/// # Safety
/// Exarg follows Native floating-window removal contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_fclose(e: *mut Exarg, host: *const ServiceHost) {
    unsafe {
        ((*host).float_remove)((*e).forceit != 0, (*e).line1);
    }
}
/// # Safety
/// Popup pathname remains borrowed through the Native service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_popup(e: *mut Exarg, host: *const ServiceHost) {
    unsafe {
        ((*host).popup)((*e).arg, (*e).forceit);
    }
}
/// # Safety
/// Current buffer and preserve service remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_preserve(_e: *mut Exarg, host: *const ServiceHost) {
    unsafe {
        let h = &*host;
        (h.preserve)(*(*(*h.files).range).buffer, true, true);
    }
}

crate::foundations::layout!(
    reovim_ex_services_host_layout,
    ServiceHost {
        files,
        depth,
        maximum_depth,
        start,
        end,
        command,
        command_flags,
        goto_byte,
        redo,
        float_remove,
        popup,
        preserve,
        error_buffer,
        error_capacity,
        format
    }
);

pub(crate) unsafe fn do_cmdline_cmd(command: *const u8) -> i32 {
    unsafe { reovim_do_cmdline_cmd(command, crate::host_tables::ex_service()) }
}
