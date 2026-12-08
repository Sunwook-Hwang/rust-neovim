//! Scroll-bound windows track their relative vertical position across Normal commands.
use super::*;
use crate::cursor::{plines, viewport::scroll};
use core::{cell::Cell, ffi::CStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PreviousView {
    window: *mut c_void,
    buffer: *mut c_void,
    top: i32,
    left: i32,
}

impl PreviousView {
    const fn empty() -> Self {
        Self {
            window: ptr::null_mut(),
            buffer: ptr::null_mut(),
            top: 0,
            left: 0,
        }
    }
}

// Normal and Insert commands run on the editor thread. Like the original function
// statics, these values persist between the pre-command and post-command checks.
std::thread_local! {
    static PREVIOUS: Cell<PreviousView> = const { Cell::new(PreviousView::empty()) };
}

unsafe fn get_vtopline(win: *mut c_void) -> i32 {
    unsafe {
        plines::reovim_plines_m_win_fill(
            win,
            1,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::TOPLINE),
        ) - reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::TOPFILL)
    }
}
export!(reovim_get_vtopline,get_vtopline,(win:*mut c_void) -> i32);

pub(super) unsafe fn check_scrollbind(vertical: i32, horizontal: i32) {
    unsafe {
        let bind_pos = crate::options::WINDOW_SCROLLBIND_POS;
        let original = *crate::value::normal_mode::host::current_win();
        let original_buf = *crate::value::normal_mode::host::current_buf();
        let left = reovim_state::typed_refs::WindowRef::from_raw_unchecked(original)
            .read(reovim_state::typed_refs::win::LEFTCOL);
        let diff = reovim_state::typed_refs::WindowRef::from_raw_unchecked(original)
            .read(reovim_state::typed_refs::win::DIFF)
            != 0;
        let opts = CStr::from_ptr(*crate::value::normal_mode::host::scroll_options()).to_bytes();
        let sync_v = diff || (vertical != 0 && opts.contains(&b'v'));
        let sync_h = (vertical != 0 || horizontal != 0) && opts.contains(&b'h');
        let select = crate::value::normal_mode::host::visual_select().replace(false);
        let active = crate::value::normal_mode::host::visual_active().replace(false);

        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            *crate::value::normal_mode::host::current_win() = win;
            *crate::value::normal_mode::host::current_buf() =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast();
            if win != original
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::SCROLLBIND)
                    != 0
            {
                if sync_v {
                    if diff
                        && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::DIFF)
                            != 0
                    {
                        crate::value::normal_mode::retired::diff_set_topline(original, win);
                    } else {
                        *field::<i32>(win, bind_pos) += vertical;
                        let current = get_vtopline(win);
                        let max = current
                            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::TOPFILL)
                            + plines::reovim_plines_m_win_fill(
                                win,
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                    .read(reovim_state::typed_refs::win::TOPLINE)
                                    + 1,
                                line_count(),
                            );
                        let delta = load::<i32>(win, bind_pos).min(max).max(1) - current;
                        if delta > 0 {
                            scroll::reovim_scrollup(win, delta, false);
                        } else {
                            scroll::reovim_scrolldown(win, -delta, 0);
                        }
                    }
                    // diff_set_topline may update diffs and run editor callbacks.
                    let current = *crate::value::normal_mode::host::current_win();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(current, 10);
                    scroll::reovim_cursor_correct(current);
                    *field::<bool>(*crate::value::normal_mode::host::current_win(), 700_usize) =
                        true;
                }
                if sync_h {
                    let mut context = core::mem::MaybeUninit::<
                        crate::input::edit::text::CharacterSizeContext,
                    >::uninit();
                    crate::cursor::reovim_set_leftcol(left, context.as_mut_ptr().cast());
                }
            }
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        *crate::value::normal_mode::host::visual_select() = select;
        *crate::value::normal_mode::host::visual_active() = active;
        *crate::value::normal_mode::host::current_win() = original;
        *crate::value::normal_mode::host::current_buf() = original_buf;
    }
}
export!(reovim_check_scrollbind,check_scrollbind,(vertical:i32,horizontal:i32) -> ());

pub(super) unsafe fn do_check_scrollbind(check: bool) {
    unsafe {
        let bind_pos = crate::options::WINDOW_SCROLLBIND_POS;
        let win = *crate::value::normal_mode::host::current_win();
        let top = get_vtopline(win);
        if check
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::SCROLLBIND)
                != 0
        {
            let previous = PREVIOUS.with(Cell::get);
            if reovim_base::editor_globals::did_syncbind() {
                reovim_base::editor_globals::set_did_syncbind(false);
            } else if win == previous.window {
                let left = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
                if (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    == previous.buffer
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::DIFF)
                        != 0)
                    && (top != previous.top || left != previous.left)
                {
                    check_scrollbind(top - previous.top, left - previous.left);
                }
            } else if CStr::from_ptr(*crate::value::normal_mode::host::scroll_options())
                .to_bytes()
                .contains(&b'j')
            {
                check_scrollbind(top - load::<i32>(win, bind_pos), 0);
            }
            *field::<i32>(*crate::value::normal_mode::host::current_win(), bind_pos) = top;
        }
        let win = *crate::value::normal_mode::host::current_win();
        PREVIOUS.with(|cell| {
            cell.set(PreviousView {
                window: win,
                buffer: reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                top,
                left: reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::LEFTCOL),
            });
        });
    }
}
export!(reovim_do_check_scrollbind,do_check_scrollbind,(check:bool) -> ());

pub(crate) mod direct {
    pub(crate) use super::reovim_check_scrollbind as check_scrollbind;
}
