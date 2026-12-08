//! Insert redraw dispatch preserves autocommand state changes and viewport-owner services.
use super::{buffer, cursor};
use crate::value::expression::evaluator::AutoCommandSave;
use core::{ffi::c_void, ptr};

/// Pure Safe Rust zero-initialized `AutoCommandSave` constructor.
const fn empty_autocmd_save() -> AutoCommandSave {
    AutoCommandSave {
        window_index: 0,
        window_handle: 0,
        new_window: 0,
        previous_window: 0,
        buffer: crate::value::abi_types::BufferReference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        },
        tab_dir: ptr::null_mut(),
        global_dir: ptr::null_mut(),
        visual: false,
        prompt: 0,
    }
}
/// Every former `RedrawHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&RedrawHost` pointers.
/// `offsetof(buf_T,b_changed_invalid)`.
pub(crate) const INVALID: usize = 212;
pub(crate) const TICKS: [usize; 2] = [256, 264];
pub(crate) const EVENTS: [i32; 4] = [41, 125, 126, 8];
/// Execute `f` inside a `reovim_autocmd_prepare` / `reovim_autocmd_restore` scope.
fn with_autocmd_save(buf: reovim_state::typed_refs::BufferRef, f: impl FnOnce()) {
    struct Guard<'a>(&'a mut AutoCommandSave);
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            // SAFETY: Paired with `reovim_autocmd_prepare` on the same pinned `AutoCommandSave`.
            unsafe {
                crate::autocmd::context::reovim_autocmd_restore(core::ptr::from_mut(self.0).cast());
            }
        }
    }
    let mut saved = empty_autocmd_save();
    // SAFETY: `buf` is a live `BufferRef`; `saved` stays pinned on this stack frame.
    unsafe {
        crate::autocmd::context::reovim_autocmd_prepare((&raw mut saved).cast(), buf.as_ptr());
    }
    let _guard = Guard(&mut saved);
    f();
}
pub(crate) use crate::value::window::reovim_may_trigger_win_scrolled_resized as scrolled_resized;

pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_check_clear as clear_popup;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines as status;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later as cursor_info;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as screen;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_syn_present as syntax;

/// Redraw and fire insert-mode cursor/text-changed autocommands.
pub fn reovim_ins_redraw(ready: bool) {
    // SAFETY: Single-threaded editor runtime; insert buffers, event state, and current window are live.
    unsafe {
        if crate::input::buffer::reovim_char_avail() {
            return;
        }
        let position = *cursor();
        let last = *crate::startup::globals_retired::last_cursormoved
            .get()
            .cast::<crate::value::mbyte::Position>();
        if ready
            && crate::input::edit::text::has_event(EVENTS[0])
            && (*crate::startup::globals_retired::last_cursormoved_win
                .get()
                .cast::<*mut core::ffi::c_void>()
                != *crate::input::buffer::buffer_hf::current_window()
                || last.line != position.line
                || last.col != position.col
                || last.extra != position.extra)
            && !crate::input::complete::host::popup_visible()
        {
            if syntax(*crate::input::buffer::buffer_hf::current_window())
                && reovim_base::editor_globals::must_redraw() != 0
            {
                screen();
            }
            cursor_want();
            super::controller::reovim_ins_apply_autocmds(EVENTS[0]);
            *crate::startup::globals_retired::last_cursormoved_win
                .get()
                .cast::<*mut core::ffi::c_void>() =
                *crate::input::buffer::buffer_hf::current_window();
            *crate::startup::globals_retired::last_cursormoved
                .get()
                .cast::<crate::value::mbyte::Position>() = *cursor();
        }
        for index in 0..2 {
            if ready
                && crate::input::edit::text::has_event(EVENTS[index + 1])
                && *buffer().add(TICKS[index]).cast::<i64>()
                    != *buffer()
                        .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                        .cast::<i64>()
                && crate::input::complete::host::popup_visible() == (index == 1)
            {
                let tick = *buffer()
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>();
                with_autocmd_save(
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer().cast()),
                    || {
                        crate::input::edit::controller::autocommands(
                            EVENTS[index + 1],
                            ptr::null_mut(),
                            ptr::null_mut(),
                            false,
                            buffer().cast(),
                        );
                    },
                );
                *buffer().add(TICKS[index]).cast::<i64>() = *buffer()
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>();
                if tick
                    != *buffer()
                        .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                        .cast::<i64>()
                {
                    let line = (*cursor()).line;
                    crate::storage::undo::reovim_undo_save_current(line, line + 1);
                }
            }
        }
        if ready {
            scrolled_resized();
        }
        if ready
            && crate::input::edit::text::has_event(EVENTS[3])
            && *buffer().add(INVALID).cast::<bool>()
            && !crate::input::complete::host::popup_visible()
        {
            crate::input::edit::controller::autocommands(
                EVENTS[3],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer().cast(),
            );
            *buffer().add(INVALID).cast::<bool>() = false;
        }
        crate::input::state::reovim_may_trigger_safestate(
            ready
                && !crate::input::complete::tail::reovim_ins_compl_active()
                && !crate::input::complete::host::popup_visible(),
        );
        clear_popup();
        cursor_info(false);
        if reovim_base::editor_globals::must_redraw() != 0 {
            screen();
        } else {
            status();
            if reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_cmdline()
                || reovim_base::editor_globals::redraw_mode()
            {
                crate::input::edit::controller::show_mode();
            }
        }
        crate::input::edit::controller::set_cursor();
        reovim_base::editor_globals::set_emsg_on_display(false);
    }
}

pub(crate) use crate::cursor::viewport::reovim_update_curswant as cursor_want;

#[cfg(test)]
mod tests {
    use super::empty_autocmd_save;

    #[test]
    fn empty_autocmd_save_is_zeroed() {
        let s = empty_autocmd_save();
        assert_eq!(s.window_index, 0);
        assert_eq!(s.window_handle, 0);
        assert_eq!(s.new_window, 0);
        assert_eq!(s.previous_window, 0);
        assert!(s.buffer.buffer.is_null());
        assert_eq!(s.buffer.number, 0);
        assert_eq!(s.buffer.free_count, 0);
        assert!(s.tab_dir.is_null());
        assert!(s.global_dir.is_null());
        assert!(!s.visual);
        assert_eq!(s.prompt, 0);
    }
}
