//! Buffer and editor leave events may delete buffers, windows or entire tabs.
use crate::{
    autocmd::dispatch::is_blocked as is_autocmd_blocked,
    event::stream,
    hashtab::debug_results as hash_debug_results,
    message::reovim_wait_return,
    os_signal::reovim_signal_reject_deadly as signal_reject_deadly,
    upcalls_l2::reovim_upcall_l2_shada_write_file as shada_write_file,
    upcalls_l2_storage::{
        reovim_upcall_l2s_ml_close_all, reovim_upcall_l2s_ml_close_notmod,
        reovim_upcall_l2s_ml_sync_all,
    },
    upcalls_l4_eval::{
        reovim_upcall_l4e_e_gc_collect as garbage_collect,
        reovim_upcall_l4e_e_invoke_all_defer as invoke_all_defer,
        reovim_upcall_l4e_time_finish as time_finish,
    },
    value::window::{
        buf_set_changedtick_native as buf_set_changedtick, buf_valid_native as buf_valid,
    },
};
use core::{
    ffi::{CStr, c_char, c_void},
    sync::atomic::{AtomicBool, Ordering},
};

type Handle = *mut c_void;

use crate::startup::main_retired::{
    os_exit, reovim_exit_buffer_event, reovim_exit_buffer_has_swap, reovim_exit_buffer_loaded,
    reovim_exit_changedtick, reovim_exit_first_window, reovim_exit_next_buffer,
    reovim_exit_next_tab, reovim_exit_next_window, reovim_exit_reason_empty,
    reovim_exit_restore_title, reovim_exit_set_quit_reason, reovim_exit_set_status,
    reovim_exit_shada_enabled, reovim_exit_stderr, reovim_exit_vimleave, reovim_exit_window_buffer,
};

use crate::ffi::libc_ext::exit;

use crate::upcalls_l4_eval::reovim_upcall_l4e_profile_dump as profile_dump;

unsafe fn wait_return(redraw: i32) {
    unsafe { reovim_wait_return(redraw) }
}

pub unsafe fn getout(exitval: i32) -> ! {
    unsafe {
        debug_assert!(super::ui_client_channel_id() == 0);
        let exitval = reovim_getout(exitval);
        #[cfg(windows)]
        {
            crate::os_win_console::reovim_os_icon_reset();
            crate::os_win_console::reovim_os_title_reset();
        }
        os_exit(exitval)
    }
}

unsafe fn leave_buffers() {
    unsafe {
        let mut tab = *crate::startup::globals_retired::first_tabpage
            .get()
            .cast::<Handle>();
        while !tab.is_null() {
            let mut next = reovim_exit_next_tab(tab);
            let mut win = reovim_exit_first_window(tab);
            while !win.is_null() {
                let buf = reovim_exit_window_buffer(win);
                if !buf.is_null() && buf_valid(buf) && reovim_exit_changedtick(buf) != -1 {
                    if reovim_exit_buffer_event(buf, false) {
                        buf_set_changedtick(buf, -1);
                    }
                    // Any window or tab can disappear inside BufWinLeave.
                    next = *crate::startup::globals_retired::first_tabpage
                        .get()
                        .cast::<Handle>();
                    break;
                }
                win = reovim_exit_next_window(win);
            }
            tab = next;
        }
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Handle>();
        while !buf.is_null() {
            if reovim_exit_buffer_loaded(buf) && !reovim_exit_buffer_event(buf, true) {
                break;
            }
            buf = reovim_exit_next_buffer(buf);
        }
    }
}

unsafe fn vim_leave(pre: bool) {
    unsafe {
        let blocked = is_autocmd_blocked();
        if blocked {
            crate::autocmd::unblock_autocmds();
        }
        reovim_exit_vimleave(pre);
        if blocked {
            crate::autocmd::block_autocmds();
        }
    }
}

/// # Safety
/// The editor owns the process, option strings and all native callbacks throughout exit.
pub unsafe extern "C" fn reovim_getout(mut status: i32) -> i32 {
    unsafe {
        super::set_exiting(true);
        time_finish();
        if *crate::startup::globals_retired::exmode_active
            .get()
            .cast::<bool>()
        {
            status = status.wrapping_add(
                *crate::startup::globals_retired::ex_exitval
                    .get()
                    .cast::<i32>(),
            );
        }
        reovim_exit_set_status(status);
        if reovim_exit_reason_empty() {
            reovim_exit_set_quit_reason();
        }
        invoke_all_defer();
        hash_debug_results();
        if *crate::startup::globals_retired::v_dying.get().cast::<i32>() <= 1 {
            leave_buffers();
            vim_leave(true);
        }
        if reovim_exit_shada_enabled() {
            shada_write_file(core::ptr::null(), false);
        }
        if *crate::startup::globals_retired::v_dying.get().cast::<i32>() <= 1 {
            vim_leave(false);
        }
        profile_dump();
        if *crate::startup::globals_retired::did_emsg
            .get()
            .cast::<i32>()
            != 0
        {
            *crate::startup::globals_retired::no_wait_return
                .get()
                .cast::<i32>() = 0;
            wait_return(0);
        }
        if *crate::startup::globals_retired::p_title.get().cast::<i32>() != 0
            && **crate::startup::globals_retired::p_titleold
                .get()
                .cast::<*const c_char>()
                != 0
        {
            reovim_exit_restore_title();
        }
        if *crate::startup::globals_retired::garbage_collect_at_exit
            .get()
            .cast::<bool>()
        {
            garbage_collect(false);
        }
        status
    }
}

static PRESERVING: AtomicBool = AtomicBool::new(false);

/// # Safety
/// The optional message is NUL-terminated. This is the editor's fatal-exit path.
pub unsafe extern "C" fn reovim_preserve_exit(message: *const c_char) -> ! {
    unsafe {
        if PRESERVING.swap(true, Ordering::Relaxed) {
            if super::used_stdin() {
                stream::set_blocking(0, true);
            }
            exit(2);
        }
        signal_reject_deadly();
        if super::ui_client_channel_id() != 0 {
            super::ui_client_stop();
        }
        if !message.is_null() {
            let bytes = CStr::from_ptr(message).to_bytes();
            if !bytes.is_empty() {
                reovim_exit_stderr(message);
                if bytes.last() != Some(&b'\n') {
                    reovim_exit_stderr(c"\n".as_ptr());
                }
            }
        }
        if super::ui_client_channel_id() != 0 {
            os_exit(1);
        }
        reovim_upcall_l2s_ml_close_notmod();
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Handle>();
        while !buf.is_null() {
            if reovim_exit_buffer_has_swap(buf) {
                if !message.is_null() {
                    reovim_exit_stderr(c"Nvim: preserving files...\n".as_ptr());
                }
                reovim_upcall_l2s_ml_sync_all(0, 0, true);
                break;
            }
            buf = reovim_exit_next_buffer(buf);
        }
        reovim_upcall_l2s_ml_close_all(false);
        if !message.is_null() {
            reovim_exit_stderr(c"Nvim: Finished.\n".as_ptr());
        }
        getout(1)
    }
}
