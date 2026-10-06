//! Session window selection, frame traversal and output on Native FILE storage.
use core::ffi::c_void;
#[repr(C)]
pub struct SessionHost {
    pub flags: *const u32,
    pub topframe: *const *const c_void,
    pub rows: *const i32,
    pub columns: *const i32,
    pub offsets: *const usize,
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn putc(character: i32, file: *mut c_void) -> i32;
}
unsafe fn field<T: Copy>(object: *const c_void, index: usize, host: &SessionHost) -> T {
    unsafe {
        object
            .cast::<u8>()
            .add(*host.offsets.add(index))
            .cast::<T>()
            .read()
    }
}
/// # Safety
/// File is a live writable Native FILE stream.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_put_eol(file: *mut c_void) -> i32 {
    unsafe { i32::from(putc(10, file) >= 0) }
}
/// # Safety
/// File is a live Native FILE stream; text is NUL terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_put_line(file: *mut c_void, text: *const u8) -> i32 {
    unsafe { i32::from(fprintf(file, c"%s\n".as_ptr().cast(), text) >= 0) }
}
/// # Safety
/// Native window fields and host offsets are valid; spaces is NUL terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_put_view_curpos(
    file: *mut c_void,
    window: *const c_void,
    spaces: *const u8,
    host: *const SessionHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let result = if field::<i32>(window, 0, h) == i32::MAX {
            fprintf(file, c"%snormal! $\n".as_ptr().cast(), spaces)
        } else {
            fprintf(
                file,
                c"%snormal! 0%d|\n".as_ptr().cast(),
                spaces,
                field::<i32>(window, 1, h) + 1,
            )
        };
        i32::from(result >= 0)
    }
}
/// # Safety
/// Window and buffer are live Native objects with valid Native buftype strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ses_do_win(window: *const c_void, host: *const SessionHost) -> i32 {
    unsafe {
        let h = &*host;
        if field::<bool>(window, 7, h) {
            return 0;
        }
        let buffer = field::<*const c_void>(window, 8, h);
        if field::<*const u8>(buffer, 14, h).is_null()
            || (field::<*const c_void>(buffer, 15, h).is_null() && {
                let kind = field::<*const u8>(buffer, 17, h);
                (*kind == b'n' && *kind.add(2) == b'f') || *kind == b'a' || *kind == b'p'
            })
        {
            return (*h.flags & 128) as i32;
        }
        if field::<bool>(buffer, 16, h) {
            return (*h.flags & 64) as i32;
        }
        if *field::<*const u8>(buffer, 17, h) == b't' {
            return (*h.flags & 65536) as i32;
        }
        1
    }
}
/// # Safety
/// Frame graph is a valid acyclic Native tree with live windows.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ses_do_frame(
    frame: *const c_void,
    host: *const SessionHost,
) -> bool {
    unsafe {
        let h = &*host;
        if field::<u8>(frame, 9, h) == 0 {
            return reovim_ses_do_win(field(frame, 12, h), host) != 0;
        }
        let mut child = field::<*const c_void>(frame, 10, h);
        while !child.is_null() {
            if reovim_ses_do_frame(child, host) {
                return true;
            }
            child = field(child, 11, h);
        }
        false
    }
}
/// # Safety
/// Frame siblings and Native session host follow ses_skipframe's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ses_skipframe(
    mut frame: *const c_void,
    host: *const SessionHost,
) -> *const c_void {
    unsafe {
        while !frame.is_null() {
            if reovim_ses_do_frame(frame, host) {
                break;
            }
            frame = field(frame, 11, &*host);
        }
        frame
    }
}
/// # Safety
/// Linked windows, topframe and dimensions obey Native ses_winsizes's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ses_winsizes(
    file: *mut c_void,
    restore: bool,
    mut window: *const c_void,
    host: *const SessionHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if restore && *h.flags & 8 != 0 {
            let mut index = 0;
            while !window.is_null() {
                if reovim_ses_do_win(window, host) != 0 {
                    index += 1;
                    if field::<i32>(window, 3, h)
                        + field::<i32>(window, 4, h)
                        + field::<i32>(window, 5, h)
                        < field::<i32>(*h.topframe, 13, h)
                        && fprintf(
                            file,
                            c"exe '%dresize ' . ((&lines * %lld + %lld) / %lld)\n"
                                .as_ptr()
                                .cast(),
                            index,
                            i64::from(field::<i32>(window, 3, h)),
                            i64::from(*h.rows) / 2,
                            i64::from(*h.rows),
                        ) < 0
                    {
                        return 0;
                    }
                    if field::<i32>(window, 6, h) < *h.columns
                        && fprintf(
                            file,
                            c"exe 'vert %dresize ' . ((&columns * %lld + %lld) / %lld)\n"
                                .as_ptr()
                                .cast(),
                            index,
                            i64::from(field::<i32>(window, 6, h)),
                            i64::from(*h.columns) / 2,
                            i64::from(*h.columns),
                        ) < 0
                    {
                        return 0;
                    }
                }
                window = field(window, 2, h);
            }
        } else if reovim_put_line(file, c"wincmd =".as_ptr().cast()) == 0 {
            return 0;
        }
        1
    }
}
/// # Safety
/// File/frame/window graph and session services follow ses_win_rec's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ses_win_rec(
    file: *mut c_void,
    frame: *const c_void,
    host: *const SessionHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if field::<u8>(frame, 9, h) == 0 {
            return 1;
        }
        let mut count = 0;
        let mut child = reovim_ses_skipframe(field(frame, 10, h), host);
        if !child.is_null() {
            loop {
                child = reovim_ses_skipframe(field(child, 11, h), host);
                if child.is_null() {
                    break;
                }
                let split = if field::<u8>(frame, 9, h) == 2 {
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
            let format = if field::<u8>(frame, 9, h) == 2 {
                c"%dwincmd k\n"
            } else {
                c"%dwincmd h\n"
            };
            if fprintf(file, format.as_ptr().cast(), count) < 0 {
                return 0;
            }
        }
        child = reovim_ses_skipframe(field(frame, 10, h), host);
        while !child.is_null() {
            // Native deliberately ignores the recursive return value.
            reovim_ses_win_rec(file, child, host);
            child = reovim_ses_skipframe(field(child, 11, h), host);
            if !child.is_null() && reovim_put_line(file, c"wincmd w".as_ptr().cast()) == 0 {
                return 0;
            }
        }
        1
    }
}
crate::foundations::layout!(
    reovim_session_host_layout,
    SessionHost {
        flags,
        topframe,
        rows,
        columns,
        offsets
    }
);

pub mod path;

pub mod globals;

pub mod view;

pub mod opens;

pub mod write;
