//! Swap information and attention decisions use localized Native output primitives.
use super::{native, *};
use core::mem::MaybeUninit;

unsafe fn append(msg: *mut c_void, kind: i32, text: *const u8) {
    unsafe {
        native::report_append(msg, kind, text, 0);
    }
}
/// # Safety
/// Filename is terminated and message is a live Native StringBuilder.
pub unsafe fn swap_info(name: *mut u8, msg: *mut c_void) -> i64 {
    unsafe {
        assert!(!name.is_null());
        let mut time = 0i64;
        let mut stamp = 0i64;
        let mut uid = 0u64;
        if native::report_stat(name, &mut stamp, &mut uid) {
            let mut user = [0u8; 40];
            if cfg!(unix) && native::report_username(uid, user.as_mut_ptr(), 40) == 1 {
                append(msg, 0, user.as_ptr());
                append(msg, 1, ptr::null());
            } else {
                append(msg, 2, ptr::null());
            }
            time = stamp;
            let mut date = [0u8; 100];
            append(
                msg,
                3,
                native::os_ctime_r(&time, date.as_mut_ptr(), 100, true),
            );
        }
        let fd = native::os_open(name, 0i32, 0);
        if fd >= 0 {
            let mut block = MaybeUninit::<ZeroBlock>::uninit();
            if native::read_eintr(fd, block.as_mut_ptr().cast(), mem::size_of::<ZeroBlock>())
                == mem::size_of::<ZeroBlock>() as isize
            {
                let z = block.as_ptr();
                if (&(*z).version)[..7] == *b"VIM 3.0" {
                    append(msg, 4, ptr::null());
                } else if !reovim_ml_check_id(z) {
                    append(msg, 5, ptr::null());
                } else if !reovim_ml_check_strings(z) {
                    append(msg, 6, ptr::null());
                } else {
                    append(msg, 7, ptr::null());
                    if (*z).filename[0] == 0 {
                        append(msg, 8, ptr::null());
                    } else {
                        append(msg, 3, (*z).filename.as_ptr());
                    }
                    append(msg, 9, ptr::null());
                    append(
                        msg,
                        if (*z).filename[899] != 0 { 10 } else { 11 },
                        ptr::null(),
                    );
                    if (*z).user[0] != 0 {
                        append(msg, 12, ptr::null());
                        append(msg, 3, (*z).user.as_ptr());
                    }
                    if (*z).hostname[0] != 0 {
                        append(msg, if (*z).user[0] != 0 { 13 } else { 14 }, ptr::null());
                        append(msg, 3, (*z).hostname.as_ptr());
                    }
                    let pid = reovim_ml_bytes_to_long((*z).pid.as_ptr());
                    if pid != 0 {
                        append(msg, 15, ptr::null());
                        native::report_append(msg, 16, ptr::null(), pid as i32);
                        native::PROC_RUNNING = lifecycle::reovim_storage_process_running(
                            z,
                            name,
                            &raw const native::REOVIM_STORAGE_LIFECYCLE_HOST.0,
                        );
                        if native::PROC_RUNNING != 0 {
                            append(msg, 17, ptr::null());
                        }
                    }
                    if reovim_ml_magic_wrong(z) != 0 {
                        append(msg, 18, ptr::null());
                    }
                }
            } else {
                append(msg, 19, ptr::null());
            }
            native::close(fd);
        } else {
            append(msg, 20, ptr::null());
        }
        append(msg, 21, ptr::null());
        time
    }
}
/// # Safety
/// Buffer stays live and message is a Native StringBuilder; names are terminated.
pub unsafe fn attention(buffer: *mut c_void, name: *mut u8, display: *mut u8, msg: *mut c_void) {
    unsafe {
        assert!(!(*field::<*mut u8>(buffer, native::BUF_FNAME)).is_null());
        native::attention_error();
        append(msg, 22, ptr::null());
        append(msg, 23, display);
        let swap_time = swap_info(name, msg);
        append(msg, 24, ptr::null());
        append(msg, 23, *field::<*mut u8>(buffer, native::BUF_FNAME));
        let mut time = 0i64;
        let mut uid = 0u64;
        if !native::report_stat(
            *field::<*mut u8>(buffer, native::BUF_FNAME),
            &mut time,
            &mut uid,
        ) {
            append(msg, 25, ptr::null());
        } else {
            append(msg, 2, ptr::null());
            let mut date = [0u8; 50];
            append(
                msg,
                3,
                native::os_ctime_r(&time, date.as_mut_ptr(), 50, true),
            );
            if swap_time != 0 && time > swap_time {
                append(msg, 26, ptr::null());
            }
        }
        for kind in [27, 28, 29] {
            append(msg, kind, ptr::null());
        }
        append(msg, 3, *field::<*mut u8>(buffer, native::BUF_FNAME));
        append(msg, 30, ptr::null());
        append(msg, 31, ptr::null());
        append(msg, 3, name);
        append(msg, 32, ptr::null());
    }
}
