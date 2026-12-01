//! Scroll-bound windows track their relative vertical position across Normal commands.
use super::*;
use crate::cursor::{plines, viewport::scroll};
use core::ffi::CStr;

#[derive(Clone, Copy)]
struct PreviousView {
    window: *mut c_void,
    buffer: *mut c_void,
    top: i32,
    left: i32,
}

// Normal and Insert commands run on the editor thread. Like the original function
// statics, these values persist between the pre-command and post-command checks.
static mut PREVIOUS: PreviousView = PreviousView {
    window: ptr::null_mut(),
    buffer: ptr::null_mut(),
    top: 0,
    left: 0,
};

unsafe fn get_vtopline(_h: &NormalHost, win: *mut c_void) -> i32 {
    unsafe {
        let _viewport = &crate::cursor::viewport::retired::reovim_viewport_host;
        plines::reovim_plines_m_win_fill(
            win,
            1,
            load(win, crate::value::window::WIN_TOPLINE),
            crate::cursor::hosts::plines(),
        ) - load::<i32>(win, crate::value::window::WIN_TOPFILL)
    }
}
export!(reovim_get_vtopline,get_vtopline,(win:*mut c_void) -> i32);

pub(super) unsafe fn check_scrollbind(h: &NormalHost, vertical: i32, horizontal: i32) {
    unsafe {
        let windows = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        let _view = &crate::cursor::viewport::retired::reovim_viewport_host;
        let bind_pos = crate::options::WINDOW_SCROLLBIND_POS;
        let original = *h.current_win();
        let original_buf = *h.current_buf();
        let left = load(original, crate::value::window::WIN_LEFTCOL);
        let diff = load::<i32>(original, crate::value::window::WIN_DIFF) != 0;
        let opts = CStr::from_ptr(*h.scroll_options()).to_bytes();
        let sync_v = diff || (vertical != 0 && opts.contains(&b'v'));
        let sync_h = (vertical != 0 || horizontal != 0) && opts.contains(&b'h');
        let select = h.visual_select().replace(false);
        let active = h.visual_active().replace(false);

        let mut win = *windows.first_win();
        while !win.is_null() {
            *h.current_win() = win;
            *h.current_buf() = load(win, crate::value::window::WIN_BUFFER);
            if win != original && load::<i32>(win, crate::value::window::WIN_SCROLLBIND) != 0 {
                if sync_v {
                    if diff && load::<i32>(win, crate::value::window::WIN_DIFF) != 0 {
                        crate::value::normal_mode::retired::diff_set_topline(original, win);
                    } else {
                        *field::<i32>(win, bind_pos) += vertical;
                        let current = get_vtopline(h, win);
                        let max = current
                            + load::<i32>(win, crate::value::window::WIN_TOPFILL)
                            + plines::reovim_plines_m_win_fill(
                                win,
                                load::<i32>(win, crate::value::window::WIN_TOPLINE) + 1,
                                line_count(h),
                                crate::cursor::hosts::plines(),
                            );
                        let delta = load::<i32>(win, bind_pos).min(max).max(1) - current;
                        if delta > 0 {
                            scroll::reovim_scrollup(
                                win,
                                delta,
                                false,
                                crate::cursor::hosts::scroll(),
                            );
                        } else {
                            scroll::reovim_scrolldown(
                                win,
                                -delta,
                                0,
                                crate::cursor::hosts::scroll(),
                            );
                        }
                    }
                    // diff_set_topline may update diffs and run editor callbacks.
                    let current = *h.current_win();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(current, 10);
                    scroll::reovim_cursor_correct(current, crate::cursor::hosts::scroll());
                    *field::<bool>(*h.current_win(), 700_usize) = true;
                }
                if sync_h {
                    let mut context = core::mem::MaybeUninit::<
                        crate::input::edit::text::CharacterSizeContext,
                    >::uninit();
                    crate::cursor::reovim_set_leftcol(
                        left,
                        context.as_mut_ptr().cast(),
                        crate::cursor::hosts::cursor(),
                    );
                }
            }
            win = load(win, crate::value::window::WIN_NEXT);
        }
        *h.visual_select() = select;
        *h.visual_active() = active;
        *h.current_win() = original;
        *h.current_buf() = original_buf;
    }
}
export!(reovim_check_scrollbind,check_scrollbind,(vertical:i32,horizontal:i32) -> ());

pub(super) unsafe fn do_check_scrollbind(h: &NormalHost, check: bool) {
    unsafe {
        let bind_pos = crate::options::WINDOW_SCROLLBIND_POS;
        let win = *h.current_win();
        let top = get_vtopline(h, win);
        if check && load::<i32>(win, crate::value::window::WIN_SCROLLBIND) != 0 {
            let previous = PREVIOUS;
            if *h.did_syncbind() {
                *h.did_syncbind() = false;
            } else if win == previous.window {
                let left = load::<i32>(win, crate::value::window::WIN_LEFTCOL);
                if (load::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == previous.buffer
                    || load::<i32>(win, crate::value::window::WIN_DIFF) != 0)
                    && (top != previous.top || left != previous.left)
                {
                    check_scrollbind(h, top - previous.top, left - previous.left);
                }
            } else if CStr::from_ptr(*h.scroll_options())
                .to_bytes()
                .contains(&b'j')
            {
                check_scrollbind(h, top - load::<i32>(win, bind_pos), 0);
            }
            *field::<i32>(*h.current_win(), bind_pos) = top;
        }
        let win = *h.current_win();
        PREVIOUS = PreviousView {
            window: win,
            buffer: load(win, crate::value::window::WIN_BUFFER),
            top,
            left: load(win, crate::value::window::WIN_LEFTCOL),
        };
    }
}
export!(reovim_do_check_scrollbind,do_check_scrollbind,(check:bool) -> ());

pub(crate) mod direct {
    use super::reovim_check_scrollbind;

    pub(crate) unsafe fn check_scrollbind(vertical: i32, horizontal: i32) {
        unsafe { reovim_check_scrollbind(vertical, horizontal, crate::input::hosts::normal_mode()) }
    }
}
