//! Remaining window entry points compose the established Rust window controllers.
use super::*;
use reovim_base::arena::TabpageId;
macro_rules! control {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
 /// # Safety
 /// Window/frame pointers, shared globals and callback order obey the pinned Native contract.
 pub unsafe fn $name($($arg:$ty),*)->$ret {
$body
 }
 };
}

#[inline]
fn find_live_window<'a>(target: WindowRef) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    let others = TabpageId::all()
        .filter(|tab| tab.unless_current().is_some())
        .flat_map(TabpageId::windows);
    reovim_base::live_state::windows()
        .chain(others)
        .find(|w| w.raw() == target)
}
pub fn reovim_check_lnums(current: bool) {
    super::frame::reovim_check_lnums_both(current, false);
}
pub fn reovim_check_lnums_nested(current: bool) {
    super::frame::reovim_check_lnums_both(current, true);
}
pub fn reovim_curwin_init() {
    super::frame::win_init_empty(super::host::curwin_live_mut());
}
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
    }) && reovim_base::tabpage_store::first()
        .and_then(TabpageId::next)
        .is_none()
}
/// Pure Safe Rust minimum row count required to display `tab`.
pub fn min_rows(tab: TabpageId) -> i32 {
    if !tab.is_listed() || super::host::firstwin_live().is_none() {
        return 2;
    }
    let mut total = tab.frame().map_or(0, |f| {
        frame_minimum_live::<true>(f, super::NextWindow::Unknown)
    }) + tabline_height()
        + global_stl_height();
    let ch = if reovim_base::live_state::current_tab() == Some(tab) {
        super::host::command_height_val()
    } else {
        tab.ch_used()
    };
    if ch > 0 {
        total += 1;
    }
    total
}
/// [`min_rows`] of the current tab page.
pub fn current_min_rows() -> i32 {
    reovim_base::live_state::current_tab().map_or(2, min_rows)
}
pub fn reovim_only_one_window() -> bool {
    if reovim_base::tabpage_store::first()
        .and_then(TabpageId::next)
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
/// Goes to the window `window` (`win_enter()`), after the changes so far are one undo step.
pub fn enter(window: reovim_base::typed_refs::LiveWindow<'_>) {
    super::frame::win_enter_ext(Some(window), 1 | 8 | 16);
}
/// Goes to the window `window`, and the changes so far do not become one undo step.
pub fn enter_unsynced(window: Option<reovim_base::typed_refs::LiveWindow<'_>>) {
    super::frame::win_enter_ext(window, 8 | 16);
}
control!(reovim_win_enter,(window:*mut c_void,sync:bool)->(),{super::frame::win_enter_ext(reovim_base::typed_refs::LiveWindow::find(window),i32::from(sync)|8|16)});
pub fn reovim_win_locked(window: *mut c_void) -> i32 {
    WindowRef::from_raw(window)
        .and_then(find_live_window)
        .map_or(0, |w| {
            i32::from(w.read(reovim_base::typed_refs::win::LOCKED))
        })
}
pub extern "C" fn reovim_win_setheight(height: i32) {
    super::frame::win_setheight_win(height, super::host::curwin_live_mut());
}
pub extern "C" fn reovim_win_setwidth(width: i32) {
    super::frame::win_setwidth_win(width, super::host::curwin_live_mut());
}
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
pub use reovim_only_one_window as only_one_window;
pub(crate) use reovim_win_enter as win_enter;
pub use reovim_win_valid as win_valid;
