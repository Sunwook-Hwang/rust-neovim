//! Scroll-bound windows track their relative vertical position across Normal commands.
use super::*;
use crate::cursor::{plines, viewport::scroll};
use core::{cell::Cell, ffi::CStr};
use reovim_state::typed_refs::{WindowRef, win};

/// The window and buffer are identified by handle and number, which are never reused:
/// a freed window or buffer's address can be (#503).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PreviousView {
    window: i32,
    buffer: i32,
    top: i32,
    left: i32,
}

impl PreviousView {
    const fn empty() -> Self {
        Self {
            window: 0,
            buffer: 0,
            top: 0,
            left: 0,
        }
    }
}

/// `curwin`'s handle and its buffer's number (0 when missing).
fn current_view_ids() -> (i32, i32) {
    crate::value::window::host::curwin_live().map_or((0, 0), |w| {
        (w.handle(), w.buffer().map_or(0, |b| b.number()))
    })
}

// Normal and Insert commands run on the editor thread. Like the original function
// statics, these values persist between the pre-command and post-command checks.
std::thread_local! {
    static PREVIOUS: Cell<PreviousView> = const { Cell::new(PreviousView::empty()) };
}

/// Pure Safe Rust computation of whether vertical and horizontal scrollbind should sync.
fn scrollbind_sync_flags(opts: &[u8], diff: bool, vertical: i32, horizontal: i32) -> (bool, bool) {
    let sync_v = diff || (vertical != 0 && opts.contains(&b'v'));
    let sync_h = (vertical != 0 || horizontal != 0) && opts.contains(&b'h');
    (sync_v, sync_h)
}

/// Pure Safe Rust scrollbind target delta clamped to `[1, max]`.
fn clamp_scrollbind_delta(bind_pos: i32, current: i32, max: i32) -> i32 {
    bind_pos.min(max).max(1) - current
}

/// Unwind-safe RAII guard that temporarily disables Visual/Select flags and restores
/// `curwin`, `curbuf`, `VIsual_active`, and `VIsual_select` when `check_scrollbind` exits.
struct ScrollbindStateGuard {
    original_win: *mut c_void,
    original_buf: *mut c_void,
    visual_select: bool,
    visual_active: bool,
}

impl ScrollbindStateGuard {
    fn enter() -> Self {
        // SAFETY: Single-threaded editor runtime; `curwin`, `curbuf`, and Visual globals are live.
        unsafe {
            let original_win = *crate::value::normal_mode::host::current_win();
            let original_buf = *crate::value::normal_mode::host::current_buf();
            let visual_select = reovim_base::editor_globals::visual_select();
            reovim_base::editor_globals::set_visual_select(false);
            let visual_active = reovim_base::editor_globals::visual_active();
            reovim_base::editor_globals::set_visual_active(false);
            Self {
                original_win,
                original_buf,
                visual_select,
                visual_active,
            }
        }
    }
}

impl Drop for ScrollbindStateGuard {
    fn drop(&mut self) {
        // SAFETY: Paired with `ScrollbindStateGuard::enter`; restores saved editor globals.
        unsafe {
            reovim_base::editor_globals::set_visual_select(self.visual_select);
            reovim_base::editor_globals::set_visual_active(self.visual_active);
            *crate::value::normal_mode::host::current_win() = self.original_win;
            *crate::value::normal_mode::host::current_buf() = self.original_buf;
        }
    }
}

pub fn reovim_get_vtopline(w: WindowRef) -> i32 {
    // SAFETY: `w` is a valid `WindowRef`; `TOPLINE` and `TOPFILL` are live `win_T` fields.
    unsafe {
        plines::reovim_plines_m_win_fill(w.as_ptr(), 1, w.read(win::TOPLINE)) - w.read(win::TOPFILL)
    }
}
use reovim_get_vtopline as get_vtopline;

pub fn reovim_check_scrollbind(vertical: i32, horizontal: i32) {
    let bind_pos = crate::options::WINDOW_SCROLLBIND_POS;
    let guard = ScrollbindStateGuard::enter();
    let original = guard.original_win;
    // SAFETY: Single-threaded editor runtime; `original`, `firstwin`, and `'scrollopt'` are live.
    unsafe {
        let orig_ref = WindowRef::from_raw_unchecked(original);
        let left = orig_ref.read(win::LEFTCOL);
        let diff = orig_ref.read(win::DIFF) != 0;
        let opts = CStr::from_ptr(*crate::value::normal_mode::host::scroll_options()).to_bytes();
        let (sync_v, sync_h) = scrollbind_sync_flags(opts, diff, vertical, horizontal);

        let mut win_ptr = *crate::value::window::host::first_win();
        while !win_ptr.is_null() {
            let win_ref = WindowRef::from_raw_unchecked(win_ptr);
            *crate::value::normal_mode::host::current_win() = win_ptr;
            *crate::value::normal_mode::host::current_buf() = win_ref.read(win::BUFFER).cast();
            if win_ptr != original && win_ref.read(win::SCROLLBIND) != 0 {
                if sync_v {
                    if diff && win_ref.read(win::DIFF) != 0 {
                        crate::value::normal_mode::retired::diff_set_topline(original, win_ptr);
                    } else {
                        *field::<i32>(win_ptr, bind_pos) += vertical;
                        let current = get_vtopline(win_ref);
                        let max = current
                            + win_ref.read(win::TOPFILL)
                            + plines::reovim_plines_m_win_fill(
                                win_ptr,
                                win_ref.read(win::TOPLINE) + 1,
                                line_count(),
                            );
                        let delta =
                            clamp_scrollbind_delta(load::<i32>(win_ptr, bind_pos), current, max);
                        if delta > 0 {
                            scroll::reovim_scrollup(win_ptr, delta, false);
                        } else {
                            scroll::reovim_scrolldown(win_ptr, -delta, 0);
                        }
                    }
                    // diff_set_topline may update diffs and run editor callbacks.
                    let current = *crate::value::normal_mode::host::current_win();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(current, 10);
                    scroll::reovim_cursor_correct(current);
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::normal_mode::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
                }
                if sync_h {
                    crate::cursor::reovim_set_leftcol(left);
                }
            }
            win_ptr = win_ref.read(win::NEXT).cast();
        }
    }
}
pub(super) use reovim_check_scrollbind as check_scrollbind;

pub fn reovim_do_check_scrollbind(check: bool) {
    let bind_pos = crate::options::WINDOW_SCROLLBIND_POS;
    // SAFETY: Single-threaded editor runtime; `curwin` and `'scrollopt'` are live.
    unsafe {
        let win_ptr = *crate::value::normal_mode::host::current_win();
        let win_ref = WindowRef::from_raw_unchecked(win_ptr);
        let top = get_vtopline(win_ref);
        if check && win_ref.read(win::SCROLLBIND) != 0 {
            let previous = PREVIOUS.with(Cell::get);
            if reovim_base::editor_globals::did_syncbind() {
                reovim_base::editor_globals::set_did_syncbind(false);
            } else if current_view_ids().0 == previous.window {
                let left = win_ref.read(win::LEFTCOL);
                if (current_view_ids().1 == previous.buffer || win_ref.read(win::DIFF) != 0)
                    && (top != previous.top || left != previous.left)
                {
                    check_scrollbind(top - previous.top, left - previous.left);
                }
            } else if CStr::from_ptr(*crate::value::normal_mode::host::scroll_options())
                .to_bytes()
                .contains(&b'j')
            {
                check_scrollbind(top - load::<i32>(win_ptr, bind_pos), 0);
            }
            *field::<i32>(*crate::value::normal_mode::host::current_win(), bind_pos) = top;
        }
        let win_ptr = *crate::value::normal_mode::host::current_win();
        let win_ref = WindowRef::from_raw_unchecked(win_ptr);
        let (window, buffer) = current_view_ids();
        PREVIOUS.with(|cell| {
            cell.set(PreviousView {
                window,
                buffer,
                top,
                left: win_ref.read(win::LEFTCOL),
            });
        });
    }
}
pub(super) use reovim_do_check_scrollbind as do_check_scrollbind;

pub(crate) mod direct {
    pub(crate) use super::reovim_check_scrollbind as check_scrollbind;
}

#[cfg(test)]
mod scrollbind_safe_tests {
    use super::{clamp_scrollbind_delta, scrollbind_sync_flags};

    #[test]
    fn computes_scrollbind_sync_flags_and_clamped_delta() {
        assert_eq!(
            scrollbind_sync_flags(b"ver,jump", false, 3, 0),
            (true, false)
        );
        assert_eq!(scrollbind_sync_flags(b"hor", false, 0, 5), (false, true));
        assert_eq!(scrollbind_sync_flags(b"ver,hor", false, 2, 0), (true, true));
        assert_eq!(scrollbind_sync_flags(b"", true, 0, 0), (true, false));
        assert_eq!(
            scrollbind_sync_flags(b"ver,hor", false, 0, 0),
            (false, false)
        );

        assert_eq!(clamp_scrollbind_delta(15, 10, 50), 5);
        assert_eq!(clamp_scrollbind_delta(80, 10, 50), 40);
        assert_eq!(clamp_scrollbind_delta(-5, 10, 50), -9);
    }
}
