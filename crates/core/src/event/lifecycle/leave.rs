//! Buffer and editor leave events may delete buffers, windows or entire tabs.
use crate::{
    autocmd::dispatch::is_blocked as is_autocmd_blocked,
    event::stream,
    hashtab::debug_results as hash_debug_results,
    message::reovim_wait_return,
    os_shell::message_host,
    os_signal::reovim_signal_reject_deadly as signal_reject_deadly,
    profile::time_finish,
    shada::write_file as shada_write_file,
    storage::memline::lifecycle as memline_lifecycle,
    value::{
        expression::evaluator::{
            gc::collect as garbage_collect, userfunc::invoke_all_defer_native as invoke_all_defer,
        },
        window::{
            buf_set_changedtick_native as buf_set_changedtick, buf_valid_native as buf_valid,
        },
    },
};
use core::{
    ffi::{CStr, c_char, c_void},
    sync::atomic::{AtomicBool, Ordering},
};

type Handle = *mut c_void;

unsafe extern "C" {
    fn reovim_exit_set_status(value: i32);
    fn reovim_exit_reason_empty() -> bool;
    fn reovim_exit_set_quit_reason();
    fn reovim_exit_next_tab(tab: Handle) -> Handle;
    fn reovim_exit_first_window(tab: Handle) -> Handle;
    fn reovim_exit_next_window(window: Handle) -> Handle;
    fn reovim_exit_window_buffer(window: Handle) -> Handle;
    fn reovim_exit_next_buffer(buffer: Handle) -> Handle;
    fn reovim_exit_buffer_loaded(buffer: Handle) -> bool;
    fn reovim_exit_buffer_has_swap(buffer: Handle) -> bool;
    fn reovim_exit_buffer_event(buffer: Handle, unload: bool) -> bool;
    fn reovim_exit_changedtick(buffer: Handle) -> i64;
    fn reovim_exit_vimleave(pre: bool);
    fn reovim_exit_shada_enabled() -> bool;
    fn profile_dump();
    fn reovim_exit_restore_title();
    fn reovim_exit_stderr(message: *const c_char);
    fn os_exit(status: i32) -> !;
    fn exit(status: i32) -> !;
}

unsafe fn wait_return(redraw: i32) {
    unsafe { reovim_wait_return(redraw, message_host()) }
}

pub(crate) unsafe fn getout(exitval: i32) -> ! {
    unsafe {
        debug_assert!(super::ui_client_channel_id == 0);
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
        let mut tab = *(&raw mut crate::startup::globals_retired::first_tabpage).cast::<Handle>();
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
                    next =
                        *(&raw mut crate::startup::globals_retired::first_tabpage).cast::<Handle>();
                    break;
                }
                win = reovim_exit_next_window(win);
            }
            tab = next;
        }
        let mut buf = *(&raw mut crate::startup::globals_retired::firstbuf).cast::<Handle>();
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
        super::exiting = true;
        time_finish();
        if *(&raw mut crate::startup::globals_retired::exmode_active).cast::<bool>() {
            status = status.wrapping_add(
                *(&raw mut crate::startup::globals_retired::ex_exitval).cast::<i32>(),
            );
        }
        reovim_exit_set_status(status);
        if reovim_exit_reason_empty() {
            reovim_exit_set_quit_reason();
        }
        invoke_all_defer();
        hash_debug_results();
        if *(&raw mut crate::startup::globals_retired::v_dying).cast::<i32>() <= 1 {
            leave_buffers();
            vim_leave(true);
        }
        if reovim_exit_shada_enabled() {
            shada_write_file(core::ptr::null(), false);
        }
        if *(&raw mut crate::startup::globals_retired::v_dying).cast::<i32>() <= 1 {
            vim_leave(false);
        }
        profile_dump();
        if *(&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>() != 0 {
            *(&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>() = 0;
            wait_return(0);
        }
        if *(&raw mut crate::startup::globals_retired::p_title).cast::<i32>() != 0
            && **(&raw mut crate::startup::globals_retired::p_titleold).cast::<*const c_char>() != 0
        {
            reovim_exit_restore_title();
        }
        if *(&raw mut crate::startup::globals_retired::garbage_collect_at_exit).cast::<bool>() {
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
            if super::used_stdin {
                stream::set_blocking(0, true);
            }
            exit(2);
        }
        signal_reject_deadly();
        if super::ui_client_channel_id != 0 {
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
        if super::ui_client_channel_id != 0 {
            os_exit(1);
        }
        memline_lifecycle::close_notmod();
        let mut buf = *(&raw mut crate::startup::globals_retired::firstbuf).cast::<Handle>();
        while !buf.is_null() {
            if reovim_exit_buffer_has_swap(buf) {
                if !message.is_null() {
                    reovim_exit_stderr(c"Nvim: preserving files...\n".as_ptr());
                }
                memline_lifecycle::sync_all(0, 0, true);
                break;
            }
            buf = reovim_exit_next_buffer(buf);
        }
        memline_lifecycle::close_all(false);
        if !message.is_null() {
            reovim_exit_stderr(c"Nvim: Finished.\n".as_ptr());
        }
        getout(1)
    }
}
