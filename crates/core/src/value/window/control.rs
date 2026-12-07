//! Remaining window entry points compose the established Rust window controllers.
use super::*;
macro_rules! control {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
 /// # Safety
 /// Window/frame pointers, shared globals and callback order obey the pinned Native contract.
 pub unsafe fn $name($($arg:$ty),*)->$ret {
  unsafe {$body}
 }
 };
}
pub fn reovim_check_lnums(current: bool) {
    super::frame::reovim_check_lnums_both(current, false);
}
pub fn reovim_check_lnums_nested(current: bool) {
    super::frame::reovim_check_lnums_both(current, true);
}
control!(reovim_curwin_init,()->(),{super::frame::reovim_win_init_empty(*super::host::current_win())});
pub fn reovim_frames_locked() -> bool {
    frames_locked()
}

pub fn frames_locked() -> bool {
    super::host::frame_lock_val() != 0
}
pub fn reovim_get_last_winid() -> i32 {
    super::host::last_win_id_val()
}
control!(reovim_window_int_cmp,(a:*const i32,b:*const i32)->i32,{match (*a).cmp(&*b) {core::cmp::Ordering::Less=>-1,core::cmp::Ordering::Equal=>0,core::cmp::Ordering::Greater=>1}});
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
control!(reovim_min_rows,(tab:*mut c_void)->i32,{min_rows(tab)});
pub unsafe fn min_rows(tab: *mut c_void) -> i32 {
    unsafe {
        if (*super::host::first_win()).is_null() {
            return 2;
        }
        let mut total = reovim_base::typed_refs::LiveFrame::from_raw(load(
            tab,
            crate::value::window::TAB_FRAME,
        ))
        .map_or(0, |f| frame_minimum_live::<true>(f, None))
            + tabline_height()
            + global_stl_height();
        if (if tab == *super::host::current_tab() {
            *super::host::command_height()
        } else {
            load::<i64>(tab, super::TAB_CH_USED)
        }) > 0
        {
            total += 1;
        }
        total
    }
}
control!(reovim_only_one_window,()->bool,{
 if super::host::firsttab_live().and_then(|t| t.next()).is_some() { return false; }
 let curwin = super::host::curwin_live();
 let curbuf_is_help = eval_retired::reovim_window_help_buffer(*super::host::current_buf());
 let mut count = 0;
 for w_ref in super::host::windows_iter() {
  let w = w_ref.as_live();
  if let Some(b) = w.buffer() {
   let is_aux = (eval_retired::reovim_window_help_buffer(b.as_ptr()) && !curbuf_is_help)
    || w.is_floating()
    || load::<i32>(w.as_ptr(), crate::value::window::WIN_PREVIEW) != 0;
   if (!is_aux || Some(w) == curwin) && !crate::value::window::eval_retired::reovim_window_aucmd(w.as_ptr()) {
    count += 1;
   }
  }
 }
 count <= 1
});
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
control!(reovim_win_default_scroll,(window:*mut c_void)->i64,{reovim_base::typed_refs::LiveWindow::from_raw(window).map_or(1, default_scroll_live)});

/// Pure Safe Rust default `'scroll'` calculation (`max(view_height / 2, 1)`).
pub fn default_scroll_live(window: reovim_base::typed_refs::LiveWindow<'_>) -> i64 {
    i64::from((window.view_height() / 2).max(1))
}

/// Pure Safe Rust default `'scroll'` for the current window.
pub fn curwin_default_scroll() -> i64 {
    super::host::curwin_live().map_or(1, default_scroll_live)
}
control!(reovim_win_enter,(window:*mut c_void,sync:bool)->(),{super::frame::reovim_win_enter_ext(window,i32::from(sync)|8|16)});
control!(reovim_win_locked,(window:*mut c_void)->i32,{i32::from(load::<bool>(window,crate::value::window::WIN_LOCKED))});
control!(reovim_win_setheight,(height:i32)->(),{super::frame::reovim_win_setheight_win(height,*super::host::current_win())});
control!(reovim_win_setwidth,(width:i32)->(),{super::frame::reovim_win_setwidth_win(width,*super::host::current_win())});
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
pub unsafe extern "C" fn log_frame(frame: *mut c_void) {
    unsafe {
        // `log_frame` traced through `reovim_window_frame_trace` only in debug builds (the host
        // field was NULL otherwise).
        if !cfg!(debug_assertions) {
            return;
        }
        let w = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        retired::reovim_window_frame_trace(
            0,
            i32::from(load::<u8>(frame, crate::value::window::FRAME_LAYOUT)),
            load(frame, crate::value::window::FRAME_WIDTH),
            load(frame, crate::value::window::FRAME_HEIGHT),
            if w.is_null() {
                -1
            } else {
                load(w, crate::value::window::WIN_WIDTH)
            },
            if w.is_null() {
                -1
            } else {
                load(w, crate::value::window::WIN_HEIGHT)
            },
            if w.is_null() {
                -1
            } else {
                load(w, crate::value::window::WIN_HANDLE)
            },
        );
        let child = load::<*mut c_void>(frame, crate::value::window::FRAME_CHILD);
        let next = load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT);
        if !child.is_null() {
            retired::reovim_window_frame_trace(1, 0, 0, 0, 0, 0, 0);
            log_frame(child);
            if !next.is_null() {
                retired::reovim_window_frame_trace(2, 0, 0, 0, 0, 0, 0);
            }
        }
        if !next.is_null() {
            log_frame(next);
        }
    }
}
/// # Safety
/// The borrowed frame tree is live and trace is a non-mutating Native logging sink.
pub use log_frame as reovim_log_frame_layout;

pub use reovim_only_one_window as only_one_window;
pub(crate) use reovim_win_enter as win_enter;
pub use reovim_win_valid as win_valid;
