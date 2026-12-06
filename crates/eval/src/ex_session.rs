//! Session window selection, frame traversal and output on Native FILE storage.
use core::ffi::c_void;
pub(crate) const SESSION_OFFSETS: [usize; 18] = [
    148, 596, 112, 420, 448, 432, 444, 10417, 8, 0, 48, 32, 56, 12, 176, 12480, 11170, 10152,
];
use crate::ffi::libc_ext::fprintf;
use crate::ffi::libc_ext::putc;
pub(crate) unsafe fn field<T: Copy>(object: *const c_void, index: usize) -> T {
    unsafe {
        object
            .cast::<u8>()
            .add(SESSION_OFFSETS[index])
            .cast::<T>()
            .read()
    }
}
/// # Safety
/// File is a live writable Native FILE stream.
pub unsafe extern "C" fn reovim_put_eol(file: *mut c_void) -> i32 {
    unsafe { i32::from(putc(10, file) >= 0) }
}
/// # Safety
/// File is a live writable Native FILE stream; text is NUL terminated.
pub unsafe extern "C" fn reovim_put_line(file: *mut c_void, text: *const u8) -> i32 {
    unsafe { i32::from(fprintf(file, c"%s\n".as_ptr().cast(), text) >= 0) }
}
/// # Safety
/// Native window fields and host offsets are valid; spaces is NUL terminated.
pub unsafe extern "C" fn reovim_put_view_curpos(
    file: *mut c_void,
    window: *const c_void,
    spaces: *const u8,
) -> i32 {
    unsafe {
        let result = if field::<i32>(window, 0) == i32::MAX {
            fprintf(file, c"%snormal! $\n".as_ptr().cast(), spaces)
        } else {
            fprintf(
                file,
                c"%snormal! 0%d|\n".as_ptr().cast(),
                spaces,
                field::<i32>(window, 1) + 1,
            )
        };
        i32::from(result >= 0)
    }
}
/// # Safety
/// Window and buffer are live Native objects with valid Native buftype strings.
pub unsafe extern "C" fn reovim_ses_do_win(window: *const c_void) -> i32 {
    // SAFETY: Caller guarantees window and buffer pointers and buftype strings are valid.
    unsafe {
        if field::<bool>(window, 7) {
            return 0;
        }
        let buffer = field::<*const c_void>(window, 8);
        if field::<*const u8>(buffer, 14).is_null()
            || (field::<*const c_void>(buffer, 15).is_null() && {
                let kind = field::<*const u8>(buffer, 17);
                (*kind == b'n' && *kind.add(2) == b'f') || *kind == b'a' || *kind == b'p'
            })
        {
            return (*retired::ssop_flags_ptr() & 128) as i32;
        }
        if field::<bool>(buffer, 16) {
            return (*retired::ssop_flags_ptr() & 64) as i32;
        }
        if *field::<*const u8>(buffer, 17) == b't' {
            return (*retired::ssop_flags_ptr() & 65536) as i32;
        }
        1
    }
}
/// # Safety
/// Frame graph is a valid acyclic Native tree with live windows.
pub unsafe extern "C" fn reovim_ses_do_frame(frame: *const c_void) -> bool {
    unsafe {
        if field::<u8>(frame, 9) == 0 {
            return reovim_ses_do_win(field(frame, 12)) != 0;
        }
        let mut child = field::<*const c_void>(frame, 10);
        while !child.is_null() {
            if reovim_ses_do_frame(child) {
                return true;
            }
            child = field(child, 11);
        }
        false
    }
}
/// # Safety
/// Frame siblings and Native session host follow ses_skipframe's contract.
pub unsafe extern "C" fn reovim_ses_skipframe(mut frame: *const c_void) -> *const c_void {
    unsafe {
        while !frame.is_null() {
            if reovim_ses_do_frame(frame) {
                break;
            }
            frame = field(frame, 11);
        }
        frame
    }
}
/// # Safety
/// Linked windows, topframe and dimensions obey Native ses_winsizes's contract.
pub unsafe extern "C" fn reovim_ses_winsizes(
    file: *mut c_void,
    restore: bool,
    mut window: *const c_void,
) -> i32 {
    // SAFETY: Caller guarantees linked windows, topframe, and dimensions are valid.
    unsafe {
        if restore && *retired::ssop_flags_ptr() & 8 != 0 {
            let mut index = 0;
            while !window.is_null() {
                if reovim_ses_do_win(window) != 0 {
                    index += 1;
                    let rows = *retired::rows_ptr();
                    if field::<i32>(window, 3) + field::<i32>(window, 4) + field::<i32>(window, 5)
                        < field::<i32>(*retired::topframe_ptr(), 13)
                        && fprintf(
                            file,
                            c"exe '%dresize ' . ((&lines * %lld + %lld) / %lld)\n"
                                .as_ptr()
                                .cast(),
                            index,
                            i64::from(field::<i32>(window, 3)),
                            i64::from(rows) / 2,
                            i64::from(rows),
                        ) < 0
                    {
                        return 0;
                    }
                    let columns = *retired::columns_ptr();
                    if field::<i32>(window, 6) < columns
                        && fprintf(
                            file,
                            c"exe 'vert %dresize ' . ((&columns * %lld + %lld) / %lld)\n"
                                .as_ptr()
                                .cast(),
                            index,
                            i64::from(field::<i32>(window, 6)),
                            i64::from(columns) / 2,
                            i64::from(columns),
                        ) < 0
                    {
                        return 0;
                    }
                }
                window = field(window, 2);
            }
        } else if reovim_put_line(file, c"wincmd =".as_ptr().cast()) == 0 {
            return 0;
        }
        1
    }
}
/// # Safety
/// File/frame/window graph and session services follow ses_win_rec's contract.
pub unsafe extern "C" fn reovim_ses_win_rec(file: *mut c_void, frame: *const c_void) -> i32 {
    unsafe {
        if field::<u8>(frame, 9) == 0 {
            return 1;
        }
        let mut count = 0;
        let mut child = reovim_ses_skipframe(field(frame, 10));
        if !child.is_null() {
            loop {
                child = reovim_ses_skipframe(field(child, 11));
                if child.is_null() {
                    break;
                }
                let split = if field::<u8>(frame, 9) == 2 {
                    c"split\n"
                } else {
                    c"vsplit\n"
                };
                if fprintf(
                    file,
                    c"%s%s".as_ptr().cast(),
                    c"wincmd _ | wincmd |\n".as_ptr(),
                    split.as_ptr(),
                ) < 0
                {
                    return 0;
                }
                count += 1;
            }
        }
        if count > 0 {
            let format = if field::<u8>(frame, 9) == 2 {
                c"%dwincmd k\n"
            } else {
                c"%dwincmd h\n"
            };
            if fprintf(file, format.as_ptr().cast(), count) < 0 {
                return 0;
            }
        }
        child = reovim_ses_skipframe(field(frame, 10));
        while !child.is_null() {
            // Native deliberately ignores the recursive return value.
            reovim_ses_win_rec(file, child);
            child = reovim_ses_skipframe(field(child, 11));
            if !child.is_null() && reovim_put_line(file, c"wincmd w".as_ptr().cast()) == 0 {
                return 0;
            }
        }
        1
    }
}
pub mod path;

pub mod globals;

pub mod view;

pub mod opens;

pub mod write;

pub mod retired;
