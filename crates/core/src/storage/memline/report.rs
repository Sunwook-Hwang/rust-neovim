//! Swap information and attention decisions use localized Native output primitives.
use super::{discovery::DiscoveryHost, *};
use core::mem::MaybeUninit;
#[repr(C)]
pub struct ReportHost {
    pub discovery: *const DiscoveryHost,
    pub unix: bool,
    pub process_running: *mut i32,
    pub stat: unsafe extern "C" fn(*const u8, *mut i64, *mut u64) -> bool,
    pub username: unsafe extern "C" fn(u64, *mut u8, usize) -> i32,
    pub date: unsafe extern "C" fn(*const i64, *mut u8, usize, bool) -> *mut u8,
    pub append: unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8, i32),
    pub attention: unsafe extern "C-unwind" fn(),
}
unsafe fn append(h: &ReportHost, msg: *mut c_void, kind: i32, text: *const u8) {
    unsafe {
        (h.append)(msg, kind, text, 0);
    }
}
/// # Safety
/// Filename is terminated and message is a live Native StringBuilder.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_swap_info(
    name: *mut u8,
    msg: *mut c_void,
    host: *const ReportHost,
) -> i64 {
    unsafe {
        assert!(!name.is_null());
        let h = &*host;
        let d = &*h.discovery;
        let mut time = 0i64;
        let mut stamp = 0i64;
        let mut uid = 0u64;
        if (h.stat)(name, &mut stamp, &mut uid) {
            let mut user = [0u8; 40];
            if h.unix && (h.username)(uid, user.as_mut_ptr(), 40) == 1 {
                append(h, msg, 0, user.as_ptr());
                append(h, msg, 1, ptr::null());
            } else {
                append(h, msg, 2, ptr::null());
            }
            time = stamp;
            let mut date = [0u8; 100];
            append(h, msg, 3, (h.date)(&time, date.as_mut_ptr(), 100, true));
        }
        let fd = (d.open)(name, d.read_flags, 0);
        if fd >= 0 {
            let mut block = MaybeUninit::<ZeroBlock>::uninit();
            if (d.read)(fd, block.as_mut_ptr().cast(), mem::size_of::<ZeroBlock>())
                == mem::size_of::<ZeroBlock>() as isize
            {
                let z = block.as_ptr();
                if (&(*z).version)[..7] == *b"VIM 3.0" {
                    append(h, msg, 4, ptr::null());
                } else if !reovim_ml_check_id(z) {
                    append(h, msg, 5, ptr::null());
                } else if !reovim_ml_check_strings(z) {
                    append(h, msg, 6, ptr::null());
                } else {
                    append(h, msg, 7, ptr::null());
                    if (*z).filename[0] == 0 {
                        append(h, msg, 8, ptr::null());
                    } else {
                        append(h, msg, 3, (*z).filename.as_ptr());
                    }
                    append(h, msg, 9, ptr::null());
                    append(
                        h,
                        msg,
                        if (*z).filename[899] != 0 { 10 } else { 11 },
                        ptr::null(),
                    );
                    if (*z).user[0] != 0 {
                        append(h, msg, 12, ptr::null());
                        append(h, msg, 3, (*z).user.as_ptr());
                    }
                    if (*z).hostname[0] != 0 {
                        append(h, msg, if (*z).user[0] != 0 { 13 } else { 14 }, ptr::null());
                        append(h, msg, 3, (*z).hostname.as_ptr());
                    }
                    let pid = reovim_ml_bytes_to_long((*z).pid.as_ptr());
                    if pid != 0 {
                        append(h, msg, 15, ptr::null());
                        (h.append)(msg, 16, ptr::null(), pid as i32);
                        *h.process_running =
                            lifecycle::reovim_storage_process_running(z, name, d.lifecycle);
                        if *h.process_running != 0 {
                            append(h, msg, 17, ptr::null());
                        }
                    }
                    if reovim_ml_magic_wrong(z) != 0 {
                        append(h, msg, 18, ptr::null());
                    }
                }
            } else {
                append(h, msg, 19, ptr::null());
            }
            (d.close)(fd);
        } else {
            append(h, msg, 20, ptr::null());
        }
        append(h, msg, 21, ptr::null());
        time
    }
}
/// # Safety
/// Buffer stays live and message is a Native StringBuilder; names are terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_attention(
    buffer: *mut c_void,
    name: *mut u8,
    display: *mut u8,
    msg: *mut c_void,
    host: *const ReportHost,
) {
    unsafe {
        let h = &*host;
        let d = &*h.discovery;
        assert!(!(*field::<*mut u8>(buffer, d.buffer_name)).is_null());
        (h.attention)();
        append(h, msg, 22, ptr::null());
        append(h, msg, 23, display);
        let swap_time = reovim_storage_swap_info(name, msg, host);
        append(h, msg, 24, ptr::null());
        append(h, msg, 23, *field::<*mut u8>(buffer, d.buffer_name));
        let mut time = 0i64;
        let mut uid = 0u64;
        if !(h.stat)(
            *field::<*mut u8>(buffer, d.buffer_name),
            &mut time,
            &mut uid,
        ) {
            append(h, msg, 25, ptr::null());
        } else {
            append(h, msg, 2, ptr::null());
            let mut date = [0u8; 50];
            append(h, msg, 3, (h.date)(&time, date.as_mut_ptr(), 50, true));
            if swap_time != 0 && time > swap_time {
                append(h, msg, 26, ptr::null());
            }
        }
        for kind in [27, 28, 29] {
            append(h, msg, kind, ptr::null());
        }
        append(h, msg, 3, *field::<*mut u8>(buffer, d.buffer_name));
        append(h, msg, 30, ptr::null());
        append(h, msg, 31, ptr::null());
        append(h, msg, 3, name);
        append(h, msg, 32, ptr::null());
    }
}
