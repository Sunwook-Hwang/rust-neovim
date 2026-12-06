#![allow(unused_parens)]
//! Startup report timing, buffer ownership and cleanup remain on the editor thread.
use super::*;
use crate::profile_retired::{
    IOFBF, g_prev_time, g_start_time, os_hrtime, reovim_profile_stderr, reovim_text_gettext,
    startuptime_buf, xfree, xmalloc,
};

use crate::ffi::libc_ext::{fclose, fopen, fprintf, setvbuf};
use crate::runtime_rs::uv::error::UvError;
/// # Safety
/// Relative/start outputs and Native global previous timer are live and writable.
pub unsafe extern "C" fn reovim_startup_push(relative: *mut u64, start: *mut u64) {
    unsafe {
        let now = os_hrtime();
        *relative = now.wrapping_sub(*g_prev_time.get());
        *start = now;
        *g_prev_time.get() = now;
    }
}
/// # Safety
/// Previous timer is the Native editor-thread startup counter.
pub unsafe extern "C" fn reovim_startup_pop(time: u64, previous: *mut u64) {
    unsafe {
        *previous = (*previous).wrapping_sub(time);
    }
}
/// # Safety
/// File is the open Native startup stream.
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
pub unsafe extern "C" fn reovim_startup_message(message: *const u8, start: *const u64) {
    unsafe {
        if (*crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut core::ffi::c_void>())
        .is_null()
        {
            return;
        }
        let now = os_hrtime();
        reovim_startup_difference(
            *g_start_time.get(),
            now,
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
        );
        if !start.is_null() {
            fprintf(
                (*crate::startup::globals_retired::time_fd
                    .get()
                    .cast::<*mut core::ffi::c_void>()),
                c"  ".as_ptr().cast(),
            );
            reovim_startup_difference(
                *start,
                now,
                (*crate::startup::globals_retired::time_fd
                    .get()
                    .cast::<*mut core::ffi::c_void>()),
            );
        }
        fprintf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            c"  ".as_ptr().cast(),
        );
        reovim_startup_difference(
            *g_prev_time.get(),
            now,
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
        );
        *g_prev_time.get() = now;
        fprintf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            c": %s\n".as_ptr().cast(),
            message,
        );
    }
}
/// # Safety
/// Native startup stream, timer pointers and message follow the report contract.
pub unsafe extern "C" fn reovim_startup_start(message: *const u8) {
    unsafe {
        if (*crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut core::ffi::c_void>())
        .is_null()
        {
            return;
        }
        let now = os_hrtime();
        *g_start_time.get() = now;
        *g_prev_time.get() = now;
        fprintf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            c"\ntimes in msec\n".as_ptr().cast(),
        );
        fprintf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            c" clock   self+sourced   self:  sourced script\n"
                .as_ptr()
                .cast(),
        );
        fprintf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            c" clock   elapsed:              other lines\n\n"
                .as_ptr()
                .cast(),
        );
        reovim_startup_message(message, core::ptr::null());
    }
}
/// # Safety
/// Path/process are borrowed C strings and the Native allocation services are valid.
pub unsafe extern "C" fn reovim_startup_init(path: *const u8, process: *const u8) {
    unsafe {
        *crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut core::ffi::c_void>() = fopen(path, c"a".as_ptr().cast());
        if (*crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut core::ffi::c_void>())
        .is_null()
        {
            fprintf(
                reovim_profile_stderr(),
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_notopen).cast::<u8>(),
                ),
                path,
            );
            return;
        }
        *startuptime_buf.get() = xmalloc(8193).cast();
        let result = setvbuf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            *startuptime_buf.get(),
            IOFBF,
            8193,
        );
        if result != 0 {
            xfree((*startuptime_buf.get()).cast());
            *startuptime_buf.get() = core::ptr::null_mut();
            fclose(
                (*crate::startup::globals_retired::time_fd
                    .get()
                    .cast::<*mut core::ffi::c_void>()),
            );
            (*crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>()) = core::ptr::null_mut();
            fprintf(
                reovim_profile_stderr(),
                c"time_init: setvbuf failed: %d %s".as_ptr().cast(),
                result,
                UvError(result).name_ptr(),
            );
            return;
        }
        fprintf(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
            c"--- Startup times for process: %s ---\n".as_ptr().cast(),
            process,
        );
    }
}
/// # Safety
/// Stream and buffered allocation are the ones installed by Native startup_init.
pub unsafe extern "C" fn reovim_startup_finish() {
    unsafe {
        if (*crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut core::ffi::c_void>())
        .is_null()
        {
            return;
        }
        debug_assert!(!(*startuptime_buf.get()).is_null());
        reovim_startup_message(c"--- NVIM STARTED ---\n".as_ptr().cast(), core::ptr::null());
        fclose(
            *crate::startup::globals_retired::time_fd
                .get()
                .cast::<*mut core::ffi::c_void>(),
        );
        *crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut core::ffi::c_void>() = core::ptr::null_mut();
        xfree((*startuptime_buf.get()).cast());
        *startuptime_buf.get() = core::ptr::null_mut();
    }
}

pub unsafe fn time_push(relative: *mut u64, start: *mut u64) {
    unsafe { reovim_startup_push(relative, start) }
}
