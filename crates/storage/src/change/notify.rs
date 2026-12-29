//! Readonly warning and modified-state transitions compose Rust swap and undo services.
use super::retired;
use super::*;

/// Buffer stays live during readonly autocommands and Native message services.
pub extern "C-unwind" fn reovim_change_warning(buffer: *mut c_void, column: i32) {
    if let Some(buffer) = LiveBuffer::find(buffer) {
        change_warning(buffer, column);
    }
}

/// Warns once when `buffer` is readonly and about to be changed.
pub fn change_warning(buffer: LiveBuffer<'_>, column: i32) {
    let mut buf_ref = buffer.to_mut();
    // Whether the buffer is changed already takes the most work to find out, so it comes last.
    if !buf_ref.read(buf::WARNED)
        && buf_ref.read(buf::READONLY) != 0
        && reovim_base::editor_globals::autocmd_busy() == 0
        && !crate::undo::reovim_undo_buffer_changed(reovim_base::live_state::current_buffer_ptr())
    {
        let number = reovim_base::buffer_store::BufferNumber::of(buf_ref.as_ref());
        buf_ref.update(buf::READ_LOCK, |locks| *locks += 1);
        retired::reovim_autocmd_fire(reovim_base::autocmd_event::AutoEvent::new(51, number));
        // The lock keeps the buffer, but the event is looked at as any other user code.
        if !number.is_live() {
            return;
        }
        buf_ref.update(buf::READ_LOCK, |locks| *locks -= 1);
        if buf_ref.read(buf::READONLY) == 0 {
            return;
        }
        retired::msg_start();
        if reovim_base::editor_globals::msg_row() == reovim_base::live_state::screen_rows() - 1 {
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
        buf_ref.write(buf::WARNED, true);
        reovim_base::editor_globals::set_redraw_cmdline(false);
        if reovim_base::editor_globals::msg_row() < reovim_base::live_state::screen_rows() - 1 {
            retired::showmode();
        }
    }
}

/// Buffer remains live during message and swap creation callbacks.
pub extern "C-unwind" fn reovim_change_modified(buffer: *mut c_void) {
    if let Some(buffer) = LiveBuffer::find(buffer) {
        change_modified(buffer);
    }
}

/// Counts a change of `buffer`, which is modified from now on.
pub fn change_modified(buf_ref: LiveBuffer<'_>) {
    if buf_ref.read(buf::CHANGED) == 0 {
        let number = reovim_base::buffer_store::BufferNumber::of(buf_ref);
        let scroll = reovim_base::editor_globals::msg_scroll();
        change_warning(buf_ref, 0);
        if buf_ref.read(buf::MAY_SWAP) && !retired::bt_dontwrite(buf_ref.as_ptr()) {
            let wait = reovim_base::editor_globals::need_wait_return();
            reovim_base::editor_globals::set_need_wait_return(false);
            retired::storage_open_file(&mut buf_ref.to_mut());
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
        }
        // The messages wait for a time or a key. Code that ran meanwhile can have wiped the buffer
        // out.
        if !number.is_live() {
            return;
        }
        change_internal(buf_ref);
    }
    retired::buffer_increment_tick(buf_ref);
    reovim_base::editor_globals::set_highlight_match(0);
}
