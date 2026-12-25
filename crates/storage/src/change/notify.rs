//! Readonly warning and modified-state transitions compose Rust swap and undo services.
use super::retired;
use super::*;

/// # Safety
/// Buffer stays live during readonly autocommands and Native message services.
pub unsafe extern "C-unwind" fn reovim_change_warning(buffer: *mut c_void, column: i32) {
    // SAFETY: Caller guarantees `buffer` is a live `buf_T` on the main editor thread.
    unsafe {
        let raw_buf = BufferRef::from_raw_unchecked(buffer);
        let buf_ref = raw_buf.as_live();
        if !buf_ref.read(buf::WARNED)
            && !crate::undo::reovim_undo_buffer_changed(
                reovim_base::live_state::current_buffer_ptr(),
            )
            && reovim_base::editor_globals::autocmd_busy() == 0
            && buf_ref.read(buf::READONLY) != 0
        {
            *buf_ref.field_ptr(buf::READ_LOCK) += 1;
            retired::apply_autocmds(
                51,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                false,
                buffer,
            );
            *buf_ref.field_ptr(buf::READ_LOCK) -= 1;
            if buf_ref.read(buf::READONLY) == 0 {
                return;
            }
            retired::msg_start();
            if reovim_base::editor_globals::msg_row() == reovim_base::live_state::screen_rows() - 1
            {
                reovim_base::editor_globals::set_msg_col(column);
            }
            retired::readonly_warning();
            retired::msg_clr_eos();
            retired::msg_end();
            if reovim_base::editor_globals::msg_silent() == 0
                && !reovim_base::editor_globals::silent_mode()
                && retired::active() != 0
            {
                retired::msg_delay(1002, true);
            }
            raw_buf.write(buf::WARNED, true);
            reovim_base::editor_globals::set_redraw_cmdline(false);
            if reovim_base::editor_globals::msg_row() < reovim_base::live_state::screen_rows() - 1 {
                retired::showmode();
            }
        }
    }
}

/// # Safety
/// Buffer remains live during message and swap creation callbacks.
pub unsafe extern "C-unwind" fn reovim_change_modified(buffer: *mut c_void) {
    // SAFETY: Caller guarantees `buffer` is a live `buf_T` on the main editor thread.
    unsafe {
        let buf_ref = BufferRef::from_raw_unchecked(buffer).as_live();
        if buf_ref.read(buf::CHANGED) == 0 {
            let number = reovim_base::buffer_store::BufferNumber::of(buf_ref);
            let scroll = reovim_base::editor_globals::msg_scroll();
            reovim_change_warning(buffer, 0);
            if buf_ref.read(buf::MAY_SWAP) && !retired::bt_dontwrite(buffer) {
                let wait = reovim_base::editor_globals::need_wait_return();
                reovim_base::editor_globals::set_need_wait_return(false);
                retired::storage_open_file(&mut buf_ref.raw().as_live_mut());
                if reovim_base::editor_globals::need_wait_return()
                    && reovim_base::editor_globals::emsg_silent() == 0
                    && !reovim_base::editor_globals::in_assert_fails()
                    && !retired::ui_has(4)
                // K_UI_MESSAGES
                {
                    retired::msg_delay(2002, true);
                    retired::wait_return(1);
                    reovim_base::editor_globals::set_msg_scroll(scroll);
                } else {
                    reovim_base::editor_globals::set_need_wait_return(wait);
                }
                // The message about another swap file waits for a key. Code that ran meanwhile can
                // have wiped the buffer out.
                if !number.is_live() {
                    return;
                }
            }
            reovim_change_internal(buffer);
        }
        retired::buffer_increment_tick(buffer);
        reovim_base::editor_globals::set_highlight_match(0);
    }
}
