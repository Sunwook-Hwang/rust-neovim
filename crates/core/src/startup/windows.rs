//! Open startup tabs and windows, and load their arguments around autocommands.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    globals_retired, main_retired as host,
    params::{StartupParams, global_alist},
};
use crate::{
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
use core::ffi::{CStr, c_char};
use core::ptr;

use crate::upcalls_l4_eval::reovim_upcall_l4e_alist_name as alist_name;

/// Pure Safe Rust formatter for prepending `'F'` to `'shortmess'` into a fixed NUL-terminated buffer.
pub(super) fn format_shortmess_with_f(current: &[u8]) -> [u8; 100] {
    let mut out = [0u8; 100];
    out[0] = b'F';
    let copy_len = current.len().min(out.len() - 2);
    out[1..1 + copy_len].copy_from_slice(&current[..copy_len]);
    out[1 + copy_len] = 0;
    out
}

unsafe fn rewind(tabs: bool) {
    // SAFETY: Runs on the editor main thread during startup window initialization.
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
    // SAFETY: Polls `got_int` and consumes pending interrupt key on the main thread.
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
    // SAFETY: Checks `got_int`/`only_one_window` and exits editor on the main thread if fatal.
    unsafe {
        if *globals_retired::got_int.get().cast_const().cast::<bool>() || only_one_window() {
            *globals_retired::did_emsg.get().cast::<i32>() = 0;
            ui_call_error_exit(1);
            super::getout(1);
        }
    }
}

pub(super) unsafe fn create_windows(params: *mut StartupParams) {
    // SAFETY: Called on the editor main thread during startup with valid `StartupParams`.
    unsafe {
        let p = &mut *params;
        match p.window_count {
            -1 => p.window_count = 1,
            0 => p.window_count = global_alist().entries.len,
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
                use reovim_base::typed_refs::{LiveWindow, win as wf};
                let firstwin = *globals_retired::firstwin
                    .get()
                    .cast_const()
                    .cast::<*mut core::ffi::c_void>();
                let next = LiveWindow::from_raw(firstwin).and_then(LiveWindow::next);
                if next.is_none_or(|w| w.read(wf::FLOATING_WIN)) {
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
            use reovim_base::typed_refs::{LiveBuffer, buf as bf};
            reovim_base::editor_globals::set_msg_scroll(1);
            ml_recover(true);
            let curbuf = *globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>();
            if LiveBuffer::from_raw(curbuf).is_none_or(|b| b.read(bf::MEMFILE).is_null()) {
                super::getout(1);
            }
            do_modelines(0);
            return;
        }
        use reovim_base::typed_refs::{
            LiveBuffer, LiveTabpage, LiveWindow, LiveWindowMut, buf as bf, tab as tb, win as wf,
        };
        reovim_base::editor_globals::add_autocmd_no_enter(1);
        reovim_base::editor_globals::add_autocmd_no_leave(1);
        let tabs = p.window_layout == 3;
        let mut from_start = true;
        for _ in 0..1000 {
            if from_start {
                rewind(tabs);
            } else if tabs {
                let curtab = *globals_retired::curtab
                    .get()
                    .cast_const()
                    .cast::<*mut core::ffi::c_void>();
                if LiveTabpage::from_raw(curtab).is_none_or(|t| t.read(tb::NEXT).is_null()) {
                    break;
                }
                goto_tabpage(0);
            } else {
                let curwin = *globals_retired::curwin
                    .get()
                    .cast_const()
                    .cast::<*mut core::ffi::c_void>();
                let next =
                    LiveWindow::from_raw(curwin).map_or(ptr::null_mut(), |w| w.read(wf::NEXT));
                if next.is_null() {
                    break;
                }
                *globals_retired::curwin
                    .get()
                    .cast::<*mut core::ffi::c_void>() = next;
            }
            let curwin = *globals_retired::curwin
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>();
            let curbuf =
                LiveWindow::from_raw(curwin).map_or(ptr::null_mut(), |w| w.read(wf::BUFFER));
            *globals_retired::curbuf
                .get()
                .cast::<*mut core::ffi::c_void>() = curbuf;
            from_start = LiveBuffer::from_raw(curbuf).is_none_or(|b| b.read(bf::MEMFILE).is_null());
            if from_start {
                let p_fdls = *globals_retired::p_fdls.get().cast_const().cast::<i64>();
                if p_fdls >= 0
                    && let Some(mut live_w) = LiveWindowMut::from_raw(curwin)
                {
                    live_w.write(wf::FOLDLEVEL, p_fdls);
                }
                reovim_base::editor_globals::set_swap_exists_action(1);
                set_buflisted(1);
                open_buffer(false, ptr::null_mut(), 0);
                if reovim_base::editor_globals::swap_exists_action() == 2 {
                    quit_if_last();
                    let curbuf = *globals_retired::curbuf
                        .get()
                        .cast_const()
                        .cast::<*mut core::ffi::c_void>();
                    let curwin = *globals_retired::curwin
                        .get()
                        .cast_const()
                        .cast::<*mut core::ffi::c_void>();
                    setfname(curbuf, ptr::null_mut(), ptr::null_mut(), false);
                    if let Some(mut live_w) = LiveWindowMut::from_raw(curwin) {
                        live_w.write(wf::ARG_INDEX, -1);
                    }
                    reovim_base::editor_globals::set_swap_exists_action(0);
                } else {
                    handle_swap_exists(ptr::null_mut());
                }
            }
            if interrupted() {
                break;
            }
        }
        rewind(tabs);
        let curwin = *globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut core::ffi::c_void>();
        if let Some(live_w) = LiveWindow::from_raw(curwin) {
            *globals_retired::curbuf
                .get()
                .cast::<*mut core::ffi::c_void>() = live_w.read(wf::BUFFER);
        }
        reovim_base::editor_globals::add_autocmd_no_enter(-1);
        reovim_base::editor_globals::add_autocmd_no_leave(-1);
    }
}

pub(super) unsafe fn edit_buffers(params: *const StartupParams) {
    use reovim_base::typed_refs::{
        LiveBuffer, LiveTabpage, LiveWindow, LiveWindowMut, buf as bf, tab as tb, win as wf,
    };
    // SAFETY: Called on the editor main thread during startup with valid `StartupParams`.
    unsafe {
        let p = &*params;
        let tabs = p.window_layout == 3;
        let mut advance = true;
        let mut saved_shortmess: Option<Vec<u8>> = None;
        reovim_base::editor_globals::add_autocmd_no_enter(1);
        reovim_base::editor_globals::add_autocmd_no_leave(1);
        let curwin = *globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut core::ffi::c_void>();
        if LiveWindow::from_raw(curwin).is_some_and(|w| w.read(wf::ARG_INDEX) == -1) {
            win_close(curwin, true, false);
            advance = false;
        }
        let mut arg = 1;
        for i in 1..p.window_count {
            let curwin = *globals_retired::curwin
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>();
            if LiveWindow::from_raw(curwin).is_some_and(|w| w.read(wf::ARG_INDEX) == -1) {
                arg += 1;
                win_close(curwin, true, false);
                advance = false;
                continue;
            }
            if advance {
                if tabs {
                    let curtab = *globals_retired::curtab
                        .get()
                        .cast_const()
                        .cast::<*mut core::ffi::c_void>();
                    if LiveTabpage::from_raw(curtab).is_none_or(|t| t.read(tb::NEXT).is_null()) {
                        break;
                    }
                    goto_tabpage(0);
                    if i == 1 {
                        let p_shm = *globals_retired::p_shm
                            .get()
                            .cast_const()
                            .cast::<*const c_char>();
                        let shm_bytes = if p_shm.is_null() {
                            &[][..]
                        } else {
                            CStr::from_ptr(p_shm).to_bytes()
                        };
                        let mut owned = Vec::with_capacity(shm_bytes.len() + 1);
                        owned.extend_from_slice(shm_bytes);
                        owned.push(0);
                        saved_shortmess = Some(owned);
                        let mut shortmess = format_shortmess_with_f(shm_bytes);
                        host::startup_set_shortmess(shortmess.as_mut_ptr().cast());
                    }
                } else {
                    let next =
                        LiveWindow::from_raw(curwin).map_or(ptr::null_mut(), |w| w.read(wf::NEXT));
                    if next.is_null() {
                        break;
                    }
                    win_enter(next, false);
                }
            }
            advance = true;
            let curbuf = *globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>();
            let firstwin = *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>();
            let first_buf =
                LiveWindow::from_raw(firstwin).map_or(ptr::null_mut(), |w| w.read(wf::BUFFER));
            if curbuf == first_buf
                || LiveBuffer::from_raw(curbuf).is_none_or(|b| b.read(bf::FULL_NAME).is_null())
            {
                let curwin = *globals_retired::curwin
                    .get()
                    .cast_const()
                    .cast::<*mut core::ffi::c_void>();
                if let Some(mut live_w) = LiveWindowMut::from_raw(curwin) {
                    live_w.write(wf::ARG_INDEX, arg);
                }
                reovim_base::editor_globals::set_swap_exists_did_quit(false);
                let entries = global_alist().entries();
                let name = usize::try_from(arg)
                    .ok()
                    .and_then(|idx| entries.get(idx))
                    .map_or(ptr::null_mut(), |entry| {
                        alist_name(ptr::from_ref(entry).cast_mut().cast()).cast::<c_char>()
                    });
                do_ecmd(
                    0,
                    name.cast(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                    1,
                    curwin,
                );
                if reovim_base::editor_globals::swap_exists_did_quit() {
                    quit_if_last();
                    let curwin = *globals_retired::curwin
                        .get()
                        .cast_const()
                        .cast::<*mut core::ffi::c_void>();
                    win_close(curwin, true, false);
                    advance = false;
                }
                if arg == global_alist().entries.len - 1 {
                    reovim_base::editor_globals::set_arg_had_last(true);
                }
                arg += 1;
            }
            if interrupted() {
                break;
            }
        }
        if let Some(mut saved) = saved_shortmess {
            host::startup_set_shortmess(saved.as_mut_ptr().cast());
        }
        if tabs {
            goto_tabpage(1);
        }
        reovim_base::editor_globals::add_autocmd_no_enter(-1);
        let firstwin = *globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut core::ffi::c_void>();
        let mut win = firstwin;
        while let Some(live_w) = LiveWindow::from_raw(win) {
            if live_w.read(wf::PREVIEW) == 0 {
                break;
            }
            win = live_w.read(wf::NEXT);
            if win.is_null() {
                win = firstwin;
                break;
            }
        }
        win_enter(win, false);
        reovim_base::editor_globals::add_autocmd_no_leave(-1);
        host::startup_time_msg(c"editing files in windows".as_ptr());
        if p.window_count > 1 && !tabs {
            let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
            win_equal(curwin.cast(), false, i32::from(b'b'));
        }
    }
}
