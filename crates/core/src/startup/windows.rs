//! Open startup tabs and windows, and load their arguments around autocommands.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{globals_retired, main_retired as host, params::StartupParams};
use crate::{
    allocation::{xfree, xstrdup},
    garray::GArray,
    upcalls_l2_storage::reovim_upcall_l2s_ml_recover as ml_recover,
    upcalls_l4_eval::reovim_upcall_l4e_do_ecmd as do_ecmd,
    upcalls_l5_input::{
        reovim_upcall_l5i_buf_vgetc as vgetc, reovim_upcall_l5i_os_breakcheck as os_breakcheck,
    },
    upcalls_l6_ui::reovim_upcall_l6u_c_error_exit as ui_call_error_exit,
    value::window::{
        control::{only_one_window, win_enter},
        frame::direct::{
            do_modelines, goto_tabpage, handle_swap_exists, make_tabpages, make_windows,
            open_buffer, set_buflisted, setfname, win_close, win_count, win_equal,
        },
    },
};
use core::ffi::{c_char, c_int};
use core::ptr;

use crate::ffi::libc_ext::snprintf;

use crate::upcalls_l4_eval::reovim_upcall_l4e_alist_name as alist_name;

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
            *globals_retired::curwin.get().cast::<*mut u8>() = *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut u8>();
        }
    }
}
unsafe fn interrupted() -> bool {
    unsafe {
        os_breakcheck();
        if *globals_retired::got_int.get().cast_const().cast::<bool>() {
            vgetc();
            true
        } else {
            false
        }
    }
}
unsafe fn quit_if_last() {
    unsafe {
        if *globals_retired::got_int.get().cast_const().cast::<bool>() || only_one_window() {
            *globals_retired::did_emsg.get().cast::<i32>() = 0;
            ui_call_error_exit(1);
            super::getout(1);
        }
    }
}

pub(super) unsafe fn create_windows(params: *mut StartupParams) {
    unsafe {
        let args = globals_retired::global_alist
            .get()
            .cast_const()
            .cast::<GArray>();
        let p = &mut *params;
        match p.window_count {
            -1 => p.window_count = 1,
            0 => p.window_count = (*args).len,
            _ => {}
        }
        if p.window_count > 1 {
            if p.window_layout == 0 {
                p.window_layout = 1;
            }
            if p.window_layout == 3 {
                p.window_count = make_tabpages(p.window_count);
                host::startup_time_msg(c"making tab pages".as_ptr());
            } else {
                let firstwin = *globals_retired::firstwin
                    .get()
                    .cast_const()
                    .cast::<*mut u8>();
                let next = *field::<*mut u8>(firstwin, host::WIN_W_NEXT);
                if next.is_null() || *field::<bool>(next, host::WIN_W_FLOATING) {
                    p.window_count = make_windows(p.window_count, p.window_layout == 2);
                    host::startup_time_msg(c"making windows".as_ptr());
                } else {
                    p.window_count = win_count();
                }
            }
        } else {
            p.window_count = 1;
        }
        if *globals_retired::recoverymode
            .get()
            .cast_const()
            .cast::<bool>()
        {
            *globals_retired::msg_scroll.get().cast::<c_int>() = 1;
            ml_recover(true);
            let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
            if (*field::<*mut u8>(curbuf, host::BUF_ML_MFP)).is_null() {
                super::getout(1);
            }
            do_modelines(0);
            return;
        }
        *globals_retired::autocmd_no_enter.get().cast::<i32>() += 1;
        *globals_retired::autocmd_no_leave.get().cast::<i32>() += 1;
        let tabs = p.window_layout == 3;
        let mut from_start = true;
        for _ in 0..1000 {
            if from_start {
                rewind(tabs);
            } else if tabs {
                let curtab = *globals_retired::curtab.get().cast_const().cast::<*mut u8>();
                if (*field::<*mut u8>(curtab, host::TAB_TP_NEXT)).is_null() {
                    break;
                }
                goto_tabpage(0);
            } else {
                let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
                let next = *field::<*mut u8>(curwin, host::WIN_W_NEXT);
                if next.is_null() {
                    break;
                }
                *globals_retired::curwin.get().cast::<*mut u8>() = next;
            }
            let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
            let curbuf: *mut u8 = *field(curwin, host::WIN_W_BUFFER);
            *globals_retired::curbuf.get().cast::<*mut u8>() = curbuf;
            from_start = (*field::<*mut u8>(curbuf, host::BUF_ML_MFP)).is_null();
            if from_start {
                let p_fdls = *globals_retired::p_fdls.get().cast_const().cast::<i64>();
                if p_fdls >= 0 {
                    *field::<i64>(curwin, host::WIN_W_P_FDL) = p_fdls;
                }
                *globals_retired::swap_exists_action.get().cast::<i32>() = 1;
                set_buflisted(1);
                open_buffer(false, ptr::null_mut(), 0);
                if *globals_retired::swap_exists_action
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    == 2
                {
                    quit_if_last();
                    let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
                    let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
                    setfname(curbuf.cast(), ptr::null_mut(), ptr::null_mut(), false);
                    *field::<i32>(curwin, host::WIN_W_ARG_IDX) = -1;
                    *globals_retired::swap_exists_action.get().cast::<i32>() = 0;
                } else {
                    handle_swap_exists(ptr::null_mut());
                }
            }
            if interrupted() {
                break;
            }
        }
        rewind(tabs);
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        *globals_retired::curbuf.get().cast::<*mut u8>() = *field(curwin, host::WIN_W_BUFFER);
        *globals_retired::autocmd_no_enter.get().cast::<i32>() -= 1;
        *globals_retired::autocmd_no_leave.get().cast::<i32>() -= 1;
    }
}

pub(super) unsafe fn edit_buffers(params: *const StartupParams) {
    unsafe {
        let args = globals_retired::global_alist
            .get()
            .cast_const()
            .cast::<GArray>();
        let p = &*params;
        let tabs = p.window_layout == 3;
        let mut advance = true;
        let mut saved: *mut c_char = ptr::null_mut();
        *globals_retired::autocmd_no_enter.get().cast::<i32>() += 1;
        *globals_retired::autocmd_no_leave.get().cast::<i32>() += 1;
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        if *field::<i32>(curwin, host::WIN_W_ARG_IDX) == -1 {
            win_close(curwin.cast(), true, false);
            advance = false;
        }
        let mut arg = 1;
        for i in 1..p.window_count {
            let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
            if *field::<i32>(curwin, host::WIN_W_ARG_IDX) == -1 {
                arg += 1;
                win_close(curwin.cast(), true, false);
                advance = false;
                continue;
            }
            if advance {
                if tabs {
                    let curtab = *globals_retired::curtab.get().cast_const().cast::<*mut u8>();
                    if (*field::<*mut u8>(curtab, host::TAB_TP_NEXT)).is_null() {
                        break;
                    }
                    goto_tabpage(0);
                    if i == 1 {
                        let p_shm = *globals_retired::p_shm
                            .get()
                            .cast_const()
                            .cast::<*mut c_char>();
                        saved = xstrdup(p_shm.cast()).cast();
                        let mut shortmess = [0u8; 100];
                        snprintf(
                            shortmess.as_mut_ptr(),
                            shortmess.len(),
                            c"F%s".as_ptr().cast(),
                            p_shm,
                        );
                        host::startup_set_shortmess(shortmess.as_mut_ptr().cast());
                    }
                } else {
                    let next = *field::<*mut u8>(curwin, host::WIN_W_NEXT);
                    if next.is_null() {
                        break;
                    }
                    win_enter(next.cast(), false);
                }
            }
            advance = true;
            let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
            let firstwin = *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut u8>();
            if curbuf == *field::<*mut u8>(firstwin, host::WIN_W_BUFFER)
                || (*field::<*mut u8>(curbuf, host::BUF_B_FFNAME)).is_null()
            {
                let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
                *field::<i32>(curwin, host::WIN_W_ARG_IDX) = arg;
                *globals_retired::swap_exists_did_quit.get().cast::<bool>() = false;
                let name = if arg < (*args).len {
                    alist_name((*args).data.add(arg as usize * host::AENTRY_SIZE).cast())
                        .cast::<c_char>()
                } else {
                    ptr::null_mut()
                };
                do_ecmd(
                    0,
                    name.cast(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                    1,
                    curwin.cast(),
                );
                if *globals_retired::swap_exists_did_quit
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
                    quit_if_last();
                    let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
                    win_close(curwin.cast(), true, false);
                    advance = false;
                }
                if arg == (*args).len - 1 {
                    *globals_retired::arg_had_last.get().cast::<bool>() = true;
                }
                arg += 1;
            }
            if interrupted() {
                break;
            }
        }
        if !saved.is_null() {
            host::startup_set_shortmess(saved);
            xfree(saved.cast());
        }
        if tabs {
            goto_tabpage(1);
        }
        *globals_retired::autocmd_no_enter.get().cast::<i32>() -= 1;
        let firstwin = *globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let mut win = firstwin;
        while *field::<i32>(win, host::WIN_W_P_PVW) != 0 {
            win = *field(win, host::WIN_W_NEXT);
            if win.is_null() {
                win = firstwin;
                break;
            }
        }
        win_enter(win.cast(), false);
        *globals_retired::autocmd_no_leave.get().cast::<i32>() -= 1;
        host::startup_time_msg(c"editing files in windows".as_ptr());
        if p.window_count > 1 && !tabs {
            let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
            win_equal(curwin.cast(), false, i32::from(b'b'));
        }
    }
}
