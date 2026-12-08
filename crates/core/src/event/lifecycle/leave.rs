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
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use reovim_base::typed_refs::{LiveBuffer, LiveTabpage, LiveWindow, buf, tab, win};

type Handle = *mut c_void;

use crate::startup::main_retired::{
    exit_buffer_event, exit_buffer_has_swap, exit_reason_empty, exit_restore_title,
    exit_set_quit_reason, exit_set_status, exit_shada_enabled, exit_stderr, exit_vimleave, os_exit,
};

use crate::ffi::libc_ext::exit;

use crate::upcalls_l4_eval::reovim_upcall_l4e_profile_dump as profile_dump;

use reovim_wait_return as wait_return;

fn tab_first_window(tp: LiveTabpage<'_>) -> Handle {
    if crate::value::window::host::curtab_live() == Some(tp) {
        crate::value::window::host::firstwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
    } else {
        tp.read(tab::FIRST)
    }
}

pub unsafe fn getout(exitval: i32) -> ! {
    // SAFETY: Runs main-thread `reovim_getout` sequence and terminates via `os_exit`.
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

fn leave_buffers() {
    // SAFETY: Walks live tabpage/window/buffer lists on the main thread during editor exit,
    // re-sampling `first_tabpage` whenever a `BufWinLeave` autocmd may have mutated layout.
    unsafe {
        let mut tab_ptr = *crate::startup::globals_retired::first_tabpage
            .get()
            .cast::<Handle>();
        while let Some(tp) = LiveTabpage::from_raw(tab_ptr) {
            let mut next = tp.read(tab::NEXT);
            let mut win_ptr = tab_first_window(tp);
            while let Some(win_ref) = LiveWindow::from_raw(win_ptr) {
                if let Some(buf_ref) = LiveBuffer::from_raw(win_ref.read(win::BUFFER))
                    && buf_valid(buf_ref.as_ptr())
                    && buf_ref.changedtick() != -1
                {
                    if exit_buffer_event(buf_ref, false) {
                        buf_set_changedtick(buf_ref.as_ptr(), -1);
                    }
                    // Any window or tab can disappear inside BufWinLeave.
                    next = *crate::startup::globals_retired::first_tabpage
                        .get()
                        .cast::<Handle>();
                    break;
                }
                win_ptr = win_ref.read(win::NEXT);
            }
            tab_ptr = next;
        }
        let mut buf_ptr = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Handle>();
        while let Some(buf_ref) = LiveBuffer::from_raw(buf_ptr) {
            if buf_ref.is_loaded() && !exit_buffer_event(buf_ref, true) {
                break;
            }
            buf_ptr = buf_ref.read(buf::NEXT);
        }
    }
}

fn vim_leave(pre: bool) {
    // SAFETY: Queries and temporarily unblocks autocmds on the main thread so `VimLeave[Pre]` can run.
    let blocked = unsafe {
        let blocked = is_autocmd_blocked();
        if blocked {
            crate::autocmd::unblock_autocmds();
        }
        blocked
    };
    exit_vimleave(pre);
    if blocked {
        // SAFETY: Restores previous autocmd-blocked state on the main thread.
        unsafe { crate::autocmd::block_autocmds() };
    }
}

/// # Safety
/// The editor owns the process, option strings and all native callbacks throughout exit.
pub unsafe extern "C" fn reovim_getout(mut status: i32) -> i32 {
    // SAFETY: Main-thread process exit sequence with exclusive editor global ownership.
    unsafe {
        super::set_exiting(true);
        time_finish();
        if reovim_base::editor_globals::exmode_active() {
            status = status.wrapping_add(reovim_base::editor_globals::ex_exitval());
        }
        exit_set_status(status);
        if exit_reason_empty() {
            exit_set_quit_reason();
        }
        invoke_all_defer();
        hash_debug_results();
        if reovim_base::editor_globals::v_dying() <= 1 {
            leave_buffers();
            vim_leave(true);
        }
        if exit_shada_enabled() {
            shada_write_file(core::ptr::null(), false);
        }
        if reovim_base::editor_globals::v_dying() <= 1 {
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
            exit_restore_title();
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
    // SAFETY: Fatal-exit path on the main thread; `message` is NULL or a valid NUL-terminated C string.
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
            let msg_cstr = CStr::from_ptr(message);
            let bytes = msg_cstr.to_bytes();
            if !bytes.is_empty() {
                exit_stderr(msg_cstr);
                if bytes.last() != Some(&b'\n') {
                    exit_stderr(c"\n");
                }
            }
        }
        if super::ui_client_channel_id() != 0 {
            os_exit(1);
        }
        reovim_upcall_l2s_ml_close_notmod();
        let mut buf_ptr = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Handle>();
        while let Some(buf_ref) = LiveBuffer::from_raw(buf_ptr) {
            if exit_buffer_has_swap(buf_ref) {
                if !message.is_null() {
                    exit_stderr(c"Nvim: preserving files...\n");
                }
                reovim_upcall_l2s_ml_sync_all(0, 0, true);
                break;
            }
            buf_ptr = buf_ref.read(buf::NEXT);
        }
        reovim_upcall_l2s_ml_close_all(false);
        if !message.is_null() {
            exit_stderr(c"Nvim: Finished.\n");
        }
        getout(1)
    }
}
