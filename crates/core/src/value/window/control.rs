//! Remaining window entry points compose the established Rust window controllers.
use super::*;
macro_rules! control {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
 /// # Safety
 /// Window/frame pointers, shared globals and callback order obey the pinned Native contract.
 pub unsafe fn $name($($arg:$ty),*)->$ret {
  // SAFETY: Caller guarantees borrowed pointers satisfy the frame controller's live-object contract.
  unsafe {$body}
 }
 };
}

#[inline]
fn curwin_ptr() -> *mut c_void {
    super::host::curwin_live().map_or(ptr::null_mut(), reovim_base::typed_refs::LiveWindow::as_ptr)
}

#[inline]
fn find_live_window<'a>(target: WindowRef) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    let cur_tab = super::host::curtab_live();
    if let Some(found) = super::host::windows_live_iter().find(|w| w.raw() == target) {
        return Some(found);
    }
    super::host::tabpages_live_iter()
        .filter(|tp| Some(*tp) != cur_tab)
        .flat_map(|tp| core::iter::successors(tp.first_win(), |w| w.next()))
        .find(|w| w.raw() == target)
}
pub fn reovim_check_lnums(current: bool) {
    super::frame::reovim_check_lnums_both(current, false);
}
pub fn reovim_check_lnums_nested(current: bool) {
    super::frame::reovim_check_lnums_both(current, true);
}
control!(reovim_curwin_init,()->(),{super::frame::reovim_win_init_empty(curwin_ptr())});
pub fn reovim_frames_locked() -> bool {
    frames_locked()
}

pub fn frames_locked() -> bool {
    super::host::frame_lock_val() != 0
}
pub fn reovim_get_last_winid() -> i32 {
    super::host::last_win_id_val()
}
pub fn reovim_last_window(window: *mut c_void) -> bool {
    last_window(window)
}
pub fn last_window(window: *mut c_void) -> bool {
    let Some(target) = WindowRef::from_raw(window) else {
        return false;
    };
    super::host::firstwin_live().is_some_and(|w| {
        w.raw() == target
            && w.next()
                .is_none_or(reovim_base::typed_refs::LiveWindow::is_floating)
    }) && super::host::firsttab_live()
        .and_then(reovim_base::typed_refs::LiveTabpage::next)
        .is_none()
}
pub use min_rows as reovim_min_rows;
/// Pure Safe Rust minimum row count required to display `tab`.
pub fn min_rows_live(tab: reovim_base::typed_refs::LiveTabpage<'_>) -> i32 {
    if super::host::firstwin_live().is_none() {
        return 2;
    }
    let mut total = tab
        .frame()
        .map_or(0, |f| frame_minimum_live::<true>(f, None))
        + tabline_height()
        + global_stl_height();
    let ch = if super::host::curtab_live().is_some_and(|cur| cur.raw() == tab.raw()) {
        super::host::command_height_val()
    } else {
        tab.read(reovim_base::typed_refs::tab::CH_USED)
    };
    if ch > 0 {
        total += 1;
    }
    total
}
pub fn min_rows(tab: *mut c_void) -> i32 {
    let Some(target) = TabpageRef::from_raw(tab) else {
        return 2;
    };
    super::host::tabpages_live_iter()
        .find(|t| t.raw() == target)
        .map_or(2, min_rows_live)
}
pub fn reovim_only_one_window() -> bool {
    if super::host::firsttab_live()
        .and_then(reovim_base::typed_refs::LiveTabpage::next)
        .is_some()
    {
        return false;
    }
    let curwin = super::host::curwin_live();
    let curbuf_is_help = super::host::curbuf_live().is_some_and(super::host::is_buffer_help);
    let mut count = 0;
    for w in super::host::windows_live_iter() {
        if let Some(b) = w.buffer() {
            let is_aux = (super::host::is_buffer_help(b) && !curbuf_is_help)
                || w.is_floating()
                || w.read(reovim_base::typed_refs::win::PREVIEW) != 0;
            if (!is_aux || Some(w) == curwin) && !super::host::is_window_aucmd(w) {
                count += 1;
            }
        }
    }
    count <= 1
}
pub extern "C" fn reovim_prevwin_curwin() -> *mut c_void {
    if reovim_base::editor_globals::cmdwin_type() != 0
        && let Some(prev) = super::host::prevwin_live()
    {
        prev.as_ptr()
    } else {
        super::host::curwin_live()
            .map_or(ptr::null_mut(), reovim_base::typed_refs::LiveWindow::as_ptr)
    }
}
pub fn reovim_win_default_scroll(window: *mut c_void) -> i64 {
    WindowRef::from_raw(window)
        .and_then(find_live_window)
        .map_or(1, default_scroll_live)
}

/// Pure Safe Rust default `'scroll'` calculation (`max(view_height / 2, 1)`).
pub fn default_scroll_live(window: reovim_base::typed_refs::LiveWindow<'_>) -> i64 {
    i64::from((window.view_height() / 2).max(1))
}

/// Pure Safe Rust default `'scroll'` for the current window.
pub fn curwin_default_scroll() -> i64 {
    super::host::curwin_live().map_or(1, default_scroll_live)
}
control!(reovim_win_enter,(window:*mut c_void,sync:bool)->(),{super::frame::reovim_win_enter_ext(window,i32::from(sync)|8|16)});
pub fn reovim_win_locked(window: *mut c_void) -> i32 {
    WindowRef::from_raw(window)
        .and_then(find_live_window)
        .map_or(0, |w| {
            i32::from(w.read(reovim_base::typed_refs::win::LOCKED))
        })
}
control!(reovim_win_setheight,(height:i32)->(),{super::frame::reovim_win_setheight_win(height,curwin_ptr())});
control!(reovim_win_setwidth,(width:i32)->(),{super::frame::reovim_win_setwidth_win(width,curwin_ptr())});
pub fn reovim_win_valid(window: *mut c_void) -> bool {
    valid_window(window)
}
pub fn valid_window(window: *mut c_void) -> bool {
    let Some(target) = WindowRef::from_raw(window) else {
        return false;
    };
    super::host::windows_iter().any(|w| w == target)
}
pub fn reovim_window_layout_lock() {
    super::host::split_lock_inc(1);
    super::host::close_lock_inc(1);
}
pub fn reovim_window_layout_unlock() {
    super::host::split_lock_inc(-1);
    super::host::close_lock_inc(-1);
}
fn log_frame_live(frame: reovim_base::typed_refs::LiveFrame<'_>) {
    let (win_w, win_h, win_id) = frame
        .win()
        .map_or((-1, -1, -1), |w| (w.width(), w.height(), w.handle()));
    retired::reovim_window_frame_trace(
        0,
        i32::from(frame.layout_raw()),
        frame.width(),
        frame.height(),
        win_w,
        win_h,
        win_id,
    );
    let child = frame.child();
    let next = frame.next();
    if let Some(child_frame) = child {
        retired::reovim_window_frame_trace(1, 0, 0, 0, 0, 0, 0);
        log_frame_live(child_frame);
        if next.is_some() {
            retired::reovim_window_frame_trace(2, 0, 0, 0, 0, 0, 0);
        }
    }
    if let Some(next_frame) = next {
        log_frame_live(next_frame);
    }
}

fn log_frame_opt(frame: Option<reovim_base::typed_refs::LiveFrame<'_>>) {
    // `log_frame` traced through `reovim_window_frame_trace` only in debug builds (the host
    // field was NULL otherwise).
    if !cfg!(debug_assertions) {
        return;
    }
    if let Some(live_frame) = frame {
        log_frame_live(live_frame);
    }
}
export!(live_frame log_frame, log_frame_opt, () -> ());
/// # Safety
/// The borrowed frame tree is live and trace is a non-mutating Native logging sink.
pub use log_frame as reovim_log_frame_layout;

pub use reovim_only_one_window as only_one_window;
pub(crate) use reovim_win_enter as win_enter;
pub use reovim_win_valid as win_valid;
