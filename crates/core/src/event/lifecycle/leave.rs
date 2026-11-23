//! Buffer and editor leave events may delete buffers, windows or entire tabs.
use core::{
    ffi::{CStr, c_char, c_void},
    sync::atomic::{AtomicBool, Ordering},
};

type Handle = *mut c_void;

unsafe extern "C" {
    static mut exmode_active: bool;
    static mut ex_exitval: i32;
    static mut v_dying: i32;
    static mut first_tabpage: Handle;
    static mut firstbuf: Handle;
    static mut did_emsg: i32;
    static mut no_wait_return: i32;
    static mut garbage_collect_at_exit: bool;
    static mut p_title: i32;
    static mut p_titleold: *const c_char;

    fn time_finish();
    fn reovim_exit_set_status(value: i32);
    fn reovim_exit_reason_empty() -> bool;
    fn reovim_exit_set_quit_reason();
    fn invoke_all_defer();
    fn hash_debug_results();
    fn reovim_exit_next_tab(tab: Handle) -> Handle;
    fn reovim_exit_first_window(tab: Handle) -> Handle;
    fn reovim_exit_next_window(window: Handle) -> Handle;
    fn reovim_exit_window_buffer(window: Handle) -> Handle;
    fn reovim_exit_next_buffer(buffer: Handle) -> Handle;
    fn reovim_exit_buffer_loaded(buffer: Handle) -> bool;
    fn reovim_exit_buffer_has_swap(buffer: Handle) -> bool;
    fn reovim_exit_buffer_event(buffer: Handle, unload: bool) -> bool;
    fn reovim_exit_changedtick(buffer: Handle) -> i64;
    fn buf_set_changedtick(buffer: Handle, tick: i64);
    fn buf_valid(buffer: Handle) -> bool;
    fn is_autocmd_blocked() -> bool;
    fn reovim_exit_vimleave(pre: bool);
    fn reovim_exit_shada_enabled() -> bool;
    fn shada_write_file(path: *const c_char, nomerge: bool) -> i32;
    fn profile_dump();
    fn wait_return(redraw: i32);
    fn reovim_exit_restore_title();
    fn garbage_collect(testing: bool) -> bool;

    fn signal_reject_deadly();
    fn ml_close_notmod();
    fn ml_sync_all(check_file: i32, check_char: i32, do_fsync: bool);
    fn reovim_exit_stderr(message: *const c_char);
    fn os_exit(status: i32) -> !;
    fn exit(status: i32) -> !;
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
        let mut tab = first_tabpage;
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
                    next = first_tabpage;
                    break;
                }
                win = reovim_exit_next_window(win);
            }
            tab = next;
        }
        let mut buf = firstbuf;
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_getout(mut status: i32) -> i32 {
    unsafe {
        super::exiting = true;
        time_finish();
        if exmode_active {
            status = status.wrapping_add(ex_exitval);
        }
        reovim_exit_set_status(status);
        if reovim_exit_reason_empty() {
            reovim_exit_set_quit_reason();
        }
        invoke_all_defer();
        hash_debug_results();
        if v_dying <= 1 {
            leave_buffers();
            vim_leave(true);
        }
        if reovim_exit_shada_enabled() {
            shada_write_file(core::ptr::null(), false);
        }
        if v_dying <= 1 {
            vim_leave(false);
        }
        profile_dump();
        if did_emsg != 0 {
            no_wait_return = 0;
            wait_return(0);
        }
        if p_title != 0 && *p_titleold != 0 {
            reovim_exit_restore_title();
        }
        if garbage_collect_at_exit {
            garbage_collect(false);
        }
        status
    }
}

static PRESERVING: AtomicBool = AtomicBool::new(false);

/// # Safety
/// The optional message is NUL-terminated. This is the editor's fatal-exit path.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_preserve_exit(message: *const c_char) -> ! {
    unsafe {
        if PRESERVING.swap(true, Ordering::Relaxed) {
            if super::used_stdin {
                super::stream_set_blocking(0, true);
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
        ml_close_notmod();
        let mut buf = firstbuf;
        while !buf.is_null() {
            if reovim_exit_buffer_has_swap(buf) {
                if !message.is_null() {
                    reovim_exit_stderr(c"Nvim: preserving files...\n".as_ptr());
                }
                ml_sync_all(0, 0, true);
                break;
            }
            buf = reovim_exit_next_buffer(buf);
        }
        super::ml_close_all(false);
        if !message.is_null() {
            reovim_exit_stderr(c"Nvim: Finished.\n".as_ptr());
        }
        getout(1)
    }
}
