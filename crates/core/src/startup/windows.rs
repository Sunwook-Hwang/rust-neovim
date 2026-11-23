//! Open startup tabs and windows, and load their arguments around autocommands.
use super::params::StartupParams;
use crate::garray::GArray;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;

unsafe extern "C" {
    static mut firstwin: *mut u8;
    static mut curwin: *mut u8;
    static mut curbuf: *mut u8;
    static mut curtab: *mut u8;
    static mut autocmd_no_enter: i32;
    static mut autocmd_no_leave: i32;
    static mut got_int: bool;
    static mut did_emsg: i32;
    static mut swap_exists_did_quit: bool;
    static mut swap_exists_action: i32;
    static mut recoverymode: bool;
    static mut msg_scroll: c_int;
    static mut p_fdls: i64;
    static mut p_shm: *mut c_char;
    static mut arg_had_last: bool;
    fn win_count() -> i32;
    fn make_tabpages(count: i32) -> i32;
    fn make_windows(count: i32, vertical: bool) -> i32;
    fn win_equal(win: *mut u8, current: bool, direction: i32);
    fn win_close(win: *mut u8, free_buf: bool, force: bool) -> i32;
    fn win_enter(win: *mut u8, undo_sync: bool);
    fn goto_tabpage(n: i32);
    fn only_one_window() -> bool;
    fn os_breakcheck();
    fn vgetc() -> i32;
    fn ml_recover(check_ext: bool);
    fn do_modelines(flags: i32);
    fn set_buflisted(on: c_int);
    fn open_buffer(stdin: bool, cmd: *mut c_void, flags: c_int) -> c_int;
    fn getout(status: c_int) -> !;
    fn ui_call_error_exit(status: i64);
    fn setfname(buf: *mut u8, full: *mut c_char, short: *mut c_char, message: bool) -> i32;
    fn handle_swap_exists(old: *mut c_void);
    fn do_ecmd(
        fnum: i32,
        full: *mut c_char,
        short: *mut c_char,
        cmd: *mut c_void,
        line: i32,
        flags: i32,
        oldwin: *mut u8,
    ) -> i32;
    fn alist_name(entry: *mut u8) -> *mut c_char;
    fn xstrdup(s: *const c_char) -> *mut c_char;
    fn xfree(p: *mut c_void);
    fn snprintf(out: *mut u8, len: usize, fmt: *const u8, ...) -> i32;
}

#[repr(C)]
struct Windows {
    args: *const GArray,
    arg_stride: usize,
    next_win: usize,
    win_buffer: usize,
    floating: usize,
    fold_level: usize,
    arg_index: usize,
    preview: usize,
    memfile: usize,
    full_name: usize,
    next_tab: usize,
    timing: unsafe extern "C" fn(*const c_char),
    set_shortmess: unsafe extern "C" fn(*mut c_char),
}

// Native offsets describe the active C build. Read fields again after calls
// that may have run an autocommand or switched the active tab/window/buffer.
unsafe fn field<T>(object: *mut u8, offset: usize) -> *mut T {
    unsafe { object.add(offset).cast() }
}
unsafe fn rewind(tabs: bool) {
    unsafe {
        if tabs {
            goto_tabpage(1);
        } else {
            curwin = firstwin;
        }
    }
}
unsafe fn interrupted() -> bool {
    unsafe {
        os_breakcheck();
        if got_int {
            vgetc();
            true
        } else {
            false
        }
    }
}
unsafe fn quit_if_last() {
    unsafe {
        if got_int || only_one_window() {
            did_emsg = 0;
            ui_call_error_exit(1);
            getout(1);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_create_windows(params: *mut StartupParams, host: *const Windows) {
    unsafe {
        let h = &*host;
        let p = &mut *params;
        match p.window_count {
            -1 => p.window_count = 1,
            0 => p.window_count = (*h.args).len,
            _ => {}
        }
        if p.window_count > 1 {
            if p.window_layout == 0 {
                p.window_layout = 1;
            }
            if p.window_layout == 3 {
                p.window_count = make_tabpages(p.window_count);
                (h.timing)(c"making tab pages".as_ptr());
            } else {
                let next = *field::<*mut u8>(firstwin, h.next_win);
                if next.is_null() || *field::<bool>(next, h.floating) {
                    p.window_count = make_windows(p.window_count, p.window_layout == 2);
                    (h.timing)(c"making windows".as_ptr());
                } else {
                    p.window_count = win_count();
                }
            }
        } else {
            p.window_count = 1;
        }
        if recoverymode {
            msg_scroll = 1;
            ml_recover(true);
            if (*field::<*mut u8>(curbuf, h.memfile)).is_null() {
                getout(1);
            }
            do_modelines(0);
            return;
        }
        autocmd_no_enter += 1;
        autocmd_no_leave += 1;
        let tabs = p.window_layout == 3;
        let mut from_start = true;
        for _ in 0..1000 {
            if from_start {
                rewind(tabs);
            } else if tabs {
                if (*field::<*mut u8>(curtab, h.next_tab)).is_null() {
                    break;
                }
                goto_tabpage(0);
            } else {
                let next = *field::<*mut u8>(curwin, h.next_win);
                if next.is_null() {
                    break;
                }
                curwin = next;
            }
            curbuf = *field(curwin, h.win_buffer);
            from_start = (*field::<*mut u8>(curbuf, h.memfile)).is_null();
            if from_start {
                if p_fdls >= 0 {
                    *field::<i64>(curwin, h.fold_level) = p_fdls;
                }
                swap_exists_action = 1;
                set_buflisted(1);
                open_buffer(false, ptr::null_mut(), 0);
                if swap_exists_action == 2 {
                    quit_if_last();
                    setfname(curbuf, ptr::null_mut(), ptr::null_mut(), false);
                    *field::<i32>(curwin, h.arg_index) = -1;
                    swap_exists_action = 0;
                } else {
                    handle_swap_exists(ptr::null_mut());
                }
            }
            if interrupted() {
                break;
            }
        }
        rewind(tabs);
        curbuf = *field(curwin, h.win_buffer);
        autocmd_no_enter -= 1;
        autocmd_no_leave -= 1;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_edit_buffers(params: *const StartupParams, host: *const Windows) {
    unsafe {
        let p = &*params;
        let h = &*host;
        let tabs = p.window_layout == 3;
        let mut advance = true;
        let mut saved = ptr::null_mut();
        autocmd_no_enter += 1;
        autocmd_no_leave += 1;
        if *field::<i32>(curwin, h.arg_index) == -1 {
            win_close(curwin, true, false);
            advance = false;
        }
        let mut arg = 1;
        for i in 1..p.window_count {
            if *field::<i32>(curwin, h.arg_index) == -1 {
                arg += 1;
                win_close(curwin, true, false);
                advance = false;
                continue;
            }
            if advance {
                if tabs {
                    if (*field::<*mut u8>(curtab, h.next_tab)).is_null() {
                        break;
                    }
                    goto_tabpage(0);
                    if i == 1 {
                        saved = xstrdup(p_shm);
                        let mut shortmess = [0u8; 100];
                        snprintf(
                            shortmess.as_mut_ptr(),
                            shortmess.len(),
                            c"F%s".as_ptr().cast(),
                            p_shm,
                        );
                        (h.set_shortmess)(shortmess.as_mut_ptr().cast());
                    }
                } else {
                    let next = *field::<*mut u8>(curwin, h.next_win);
                    if next.is_null() {
                        break;
                    }
                    win_enter(next, false);
                }
            }
            advance = true;
            if curbuf == *field::<*mut u8>(firstwin, h.win_buffer)
                || (*field::<*mut u8>(curbuf, h.full_name)).is_null()
            {
                *field::<i32>(curwin, h.arg_index) = arg;
                swap_exists_did_quit = false;
                let name = if arg < (*h.args).len {
                    alist_name((*h.args).data.add(arg as usize * h.arg_stride))
                } else {
                    ptr::null_mut()
                };
                do_ecmd(0, name, ptr::null_mut(), ptr::null_mut(), 0, 1, curwin);
                if swap_exists_did_quit {
                    quit_if_last();
                    win_close(curwin, true, false);
                    advance = false;
                }
                if arg == (*h.args).len - 1 {
                    arg_had_last = true;
                }
                arg += 1;
            }
            if interrupted() {
                break;
            }
        }
        if !saved.is_null() {
            (h.set_shortmess)(saved);
            xfree(saved.cast());
        }
        if tabs {
            goto_tabpage(1);
        }
        autocmd_no_enter -= 1;
        let mut win = firstwin;
        while *field::<i32>(win, h.preview) != 0 {
            win = *field(win, h.next_win);
            if win.is_null() {
                win = firstwin;
                break;
            }
        }
        win_enter(win, false);
        autocmd_no_leave -= 1;
        (h.timing)(c"editing files in windows".as_ptr());
        if p.window_count > 1 && !tabs {
            win_equal(curwin, false, i32::from(b'b'));
        }
    }
}
