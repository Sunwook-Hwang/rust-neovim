//! Startup report timing, buffer ownership and cleanup remain on the editor thread.
use super::*;
#[repr(C)]
pub struct StartupHost {
    clock: Clock,
    file: *mut *mut c_void,
    start: *mut u64,
    previous: *mut u64,
    buffer: *mut *mut u8,
    allocate: unsafe extern "C" fn(usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    stderr: unsafe extern "C" fn() -> *mut c_void,
    translate: unsafe extern "C" fn(*const u8) -> *const u8,
    not_open: *const u8,
    buffered_mode: i32,
}
unsafe extern "C" {
    fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn fclose(file: *mut c_void) -> i32;
    fn setvbuf(file: *mut c_void, buffer: *mut u8, mode: i32, size: usize) -> i32;
    fn uv_err_name(error: i32) -> *const u8;
}
/// # Safety
/// Relative/start outputs and Native global previous timer are live and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_push(
    relative: *mut u64,
    start: *mut u64,
    host: *const StartupHost,
) {
    unsafe {
        let h = &*host;
        let now = (h.clock)();
        *relative = now.wrapping_sub(*h.previous);
        *start = now;
        *h.previous = now;
    }
}
/// # Safety
/// Previous timer is the Native editor-thread startup counter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_pop(time: u64, previous: *mut u64) {
    unsafe {
        *previous = (*previous).wrapping_sub(time);
    }
}
/// # Safety
/// File is the open Native startup stream.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_difference(then: u64, now: u64, file: *mut c_void) {
    unsafe {
        fprintf(
            file,
            c"%07.3lf".as_ptr().cast(),
            now.wrapping_sub(then) as f64 / 1.0e6,
        );
    }
}
/// # Safety
/// Message and optional start timer are readable Native storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_message(
    message: *const u8,
    start: *const u64,
    host: *const StartupHost,
) {
    unsafe {
        let h = &*host;
        if (*h.file).is_null() {
            return;
        }
        let now = (h.clock)();
        reovim_startup_difference(*h.start, now, *h.file);
        if !start.is_null() {
            fprintf(*h.file, c"  ".as_ptr().cast());
            reovim_startup_difference(*start, now, *h.file);
        }
        fprintf(*h.file, c"  ".as_ptr().cast());
        reovim_startup_difference(*h.previous, now, *h.file);
        *h.previous = now;
        fprintf(*h.file, c": %s\n".as_ptr().cast(), message);
    }
}
/// # Safety
/// Native startup stream, timer pointers and message follow the report contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_start(message: *const u8, host: *const StartupHost) {
    unsafe {
        let h = &*host;
        if (*h.file).is_null() {
            return;
        }
        let now = (h.clock)();
        *h.start = now;
        *h.previous = now;
        fprintf(*h.file, c"\ntimes in msec\n".as_ptr().cast());
        fprintf(
            *h.file,
            c" clock   self+sourced   self:  sourced script\n"
                .as_ptr()
                .cast(),
        );
        fprintf(
            *h.file,
            c" clock   elapsed:              other lines\n\n"
                .as_ptr()
                .cast(),
        );
        reovim_startup_message(message, core::ptr::null(), h);
    }
}
/// # Safety
/// Path/process are borrowed C strings and the Native allocation services are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_init(
    path: *const u8,
    process: *const u8,
    host: *const StartupHost,
) {
    unsafe {
        let h = &*host;
        *h.file = fopen(path, c"a".as_ptr().cast());
        if (*h.file).is_null() {
            fprintf((h.stderr)(), (h.translate)(h.not_open), path);
            return;
        }
        *h.buffer = (h.allocate)(8193).cast();
        let result = setvbuf(*h.file, *h.buffer, h.buffered_mode, 8193);
        if result != 0 {
            (h.free)((*h.buffer).cast());
            *h.buffer = core::ptr::null_mut();
            fclose(*h.file);
            *h.file = core::ptr::null_mut();
            fprintf(
                (h.stderr)(),
                c"time_init: setvbuf failed: %d %s".as_ptr().cast(),
                result,
                uv_err_name(result),
            );
            return;
        }
        fprintf(
            *h.file,
            c"--- Startup times for process: %s ---\n".as_ptr().cast(),
            process,
        );
    }
}
/// # Safety
/// Stream and buffered allocation are the ones installed by Native startup_init.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_startup_finish(host: *const StartupHost) {
    unsafe {
        let h = &*host;
        if (*h.file).is_null() {
            return;
        }
        debug_assert!(!(*h.buffer).is_null());
        reovim_startup_message(
            c"--- NVIM STARTED ---\n".as_ptr().cast(),
            core::ptr::null(),
            h,
        );
        fclose(*h.file);
        *h.file = core::ptr::null_mut();
        (h.free)((*h.buffer).cast());
        *h.buffer = core::ptr::null_mut();
    }
}

crate::foundations::layout!(
    reovim_final_layout_9,
    StartupHost {
        clock,
        file,
        start,
        previous,
        buffer,
        allocate,
        free,
        stderr,
        translate,
        not_open,
        buffered_mode
    }
);

pub(crate) unsafe fn time_push(relative: *mut u64, start: *mut u64) {
    unsafe { reovim_startup_push(relative, start, crate::host_tables::startup_profile()) }
}
