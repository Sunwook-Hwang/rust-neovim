//! Buffer, window and tab Ex controllers preserve live state across autocommands.
use super::{
    ranges::{Exarg, read, reovim_cmd_current_tab},
    services::reovim_ex_errmsg,
};
use crate::{
    message::{FormatArg, emsg, semsg_fmt, smsg_bytes},
    text::reovim_text_skipwhite,
    value::expression::text::{reovim_getdigits, reovim_getdigits_int},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

fn bufdel_action_for_cmdidx(cmdidx: i32, bdelete_id: i32, bwipeout_id: i32) -> i32 {
    if cmdidx == bdelete_id {
        3
    } else if cmdidx == bwipeout_id {
        4
    } else {
        2
    }
}

fn compute_resize_target(arg: &[u8], current_dim: i32, max_dim: i32) -> i32 {
    let mut n = super::printing::parse_c_i64(arg) as i32;
    if matches!(arg.first(), Some(b'-' | b'+')) {
        n = n.wrapping_add(current_dim);
    } else if n == 0 && arg.is_empty() {
        n = max_dim;
    }
    n
}

fn resolve_tab_target_relative(relative: i32, delta: i32, current: i32, zero_based: bool) -> i32 {
    let mut number = delta.wrapping_mul(relative).wrapping_add(current);
    if zero_based && relative == -1 {
        number -= 1;
    }
    number
}

fn has_preceding_minus_before_cmd(cmdline_prefix: &[u8]) -> bool {
    if cmdline_prefix.is_empty() {
        return false;
    }
    let mut idx = cmdline_prefix.len() - 1;
    while idx > 0
        && (matches!(cmdline_prefix[idx], b' ' | b'\t') || cmdline_prefix[idx].is_ascii_digit())
    {
        idx -= 1;
    }
    cmdline_prefix[idx] == b'-'
}

#[inline(always)]
pub(crate) fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_ex_navigation_offsets.as_ptr()
}
#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_navigation_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn last_window() -> *mut *mut c_void {
    crate::startup::globals_retired::lastwin
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn last_tab_ptr() -> *mut *mut c_void {
    crate::startup::globals_retired::lastused_tabpage
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn topframe() -> *mut *mut c_void {
    crate::startup::globals_retired::topframe
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn split() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .wrapping_add(4)
    .cast()
}
#[inline(always)]
pub(crate) fn columns() -> *const i32 {
    crate::startup::globals_retired::Columns
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn rows() -> *const i32 {
    crate::startup::globals_retired::Rows
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn preview_height() -> *const i64 {
    crate::startup::globals_retired::p_pvh
        .get()
        .cast_const()
        .cast::<i64>()
}
pub(crate) use super::ex_docmd_retired::ex_splitview as split_view;
unsafe fn nav_error(kind: i32, arg: *const u8) -> *mut u8 {
    // SAFETY: Error strings are static NUL-terminated; `arg` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => c"E16: Invalid range".as_ptr().cast_mut().cast(),
            1 => reovim_ex_errmsg(c"E475: Invalid argument: %s".as_ptr().cast(), arg),
            2 => reovim_ex_errmsg(c"E475: Invalid value for argument %s".as_ptr().cast(), arg),
            3 => reovim_ex_errmsg(c"E488: Trailing characters: %s".as_ptr().cast(), arg),
            4 => {
                emsg(
                    c"E465: :winsize requires two number arguments"
                        .as_ptr()
                        .cast(),
                );
                ptr::null_mut()
            }
            5 => {
                smsg_bytes(0, b"Already only one tab page");
                ptr::null_mut()
            }
            6 => {
                emsg(c"E784: Cannot close last tab page".as_ptr().cast());
                ptr::null_mut()
            }
            _ => {
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str(arg)],
                );
                ptr::null_mut()
            }
        }
    }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_navigation_ids[i]
}
fn window_number(mut n: i32) -> *mut c_void {
    // SAFETY: Main-thread window list is initialized.
    unsafe {
        let mut p = *super::ranges::first_window();
        loop {
            n -= 1;
            let next_w = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::NEXT);
            if n <= 0 || next_w.is_null() {
                break;
            }
            p = next_w;
        }
        p
    }
}
fn selected(e: &Exarg) -> *mut c_void {
    // SAFETY: Main-thread `curwin`/`firstwin`/`lastwin` globals are initialized.
    unsafe {
        if e.addr_count == 0 {
            return *super::ranges::window();
        }
        let mut p = *super::ranges::first_window();
        let mut n = 0;
        while !p.is_null() {
            n += 1;
            if n == e.line2 {
                return p;
            }
            p = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::NEXT);
        }
        *self::last_window()
    }
}
fn last_tab() -> i32 {
    // SAFETY: Null tab pointer counts all tabpages on the editor main thread.
    unsafe { reovim_cmd_current_tab(ptr::null()) }
}
fn current_tab() -> i32 {
    // SAFETY: Main-thread `curtab` global is initialized.
    unsafe { reovim_cmd_current_tab(*super::ranges::tab()) }
}
/// # Safety
/// Exarg and buffer navigation callbacks preserve Native mutation/ownership contracts.
pub unsafe extern "C-unwind" fn reovim_ex_do_buffer(e: *mut Exarg) {
    unsafe {
        if *(*e).arg != 0 {
            (*e).errmsg = nav_error(3, (*e).arg);
        } else {
            if (*e).addr_count == 0 {
                super::ex_docmd_retired::goto_buffer(e.cast(), 0, 1, 0);
            } else {
                super::ex_docmd_retired::goto_buffer(e.cast(), 1, 1, (*e).line2);
            }
            if !(*e).do_ecmd_cmd.is_null() {
                super::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
            }
        }
    }
}
unsafe fn buffer(e: *mut Exarg, start: i32, direction: i32, count: i32) {
    // SAFETY: Caller supplies a live `Exarg*` on the editor main thread.
    unsafe {
        super::ex_docmd_retired::goto_buffer(e.cast(), start, direction, count);
        if !(*e).do_ecmd_cmd.is_null() {
            super::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
        }
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_blast(e: *mut Exarg) {
    unsafe {
        buffer(e, 2, -1, 0);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_bmodified(e: *mut Exarg) {
    unsafe {
        buffer(e, 3, 1, (*e).line2);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_bnext(e: *mut Exarg) {
    unsafe {
        buffer(e, 0, 1, (*e).line2);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_bprevious(e: *mut Exarg) {
    unsafe {
        buffer(e, 0, -1, (*e).line2);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_brewind(e: *mut Exarg) {
    unsafe {
        buffer(e, 1, 1, 0);
    }
}
/// # Safety
/// Exarg and delete callback retain Native buffer-number/action contracts.
pub unsafe extern "C-unwind" fn reovim_ex_bunload(e: *mut Exarg) {
    // SAFETY: `e` is a valid Exarg; `do_bufdel` handles live buffer deletion and returns a static or null errmsg.
    unsafe {
        (*e).errmsg = super::ex_docmd_retired::do_bufdel(
            bufdel_action_for_cmdidx((*e).cmdidx, id(0), id(1)),
            (*e).arg,
            (*e).addr_count,
            (*e).line1,
            (*e).line2,
            (*e).forceit,
        );
    }
}
/// # Safety
/// Saved window is checked for validity before use after autocommands.
pub unsafe extern "C-unwind" fn reovim_ex_back_window(saved: *mut c_void) {
    unsafe {
        if *super::ranges::window() != saved && super::ex_docmd_retired::win_valid(saved) {
            super::ex_docmd_retired::validate_cursor(*super::ranges::window());
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                *super::ranges::window(),
                id(17),
            );
            super::ex_docmd_retired::win_enter(saved, true);
        }
        reovim_base::editor_globals::set_g_do_tagpreview(0);
    }
}
/// # Safety
/// Preview state and Native service callback remain live.
pub fn reovim_ex_prepare_preview() {
    // SAFETY: Main-thread preview height global is initialized.
    unsafe {
        reovim_base::editor_globals::set_g_do_tagpreview(*self::preview_height() as i32);
        super::ex_docmd_retired::prepare_tagpreview(true);
    }
}
/// # Safety
/// Exarg remains live across preview/buffer/autocommand services.
pub unsafe extern "C-unwind" fn reovim_ex_pbuffer(e: *mut Exarg) {
    unsafe {
        let saved = *super::ranges::window();
        reovim_ex_prepare_preview();
        reovim_ex_do_buffer(e);
        reovim_ex_back_window(saved);
    }
}
/// # Safety
/// Window list is borrowed only until the close callback; traversal stops after closing.
pub unsafe extern "C-unwind" fn reovim_ex_pclose(e: *mut Exarg) {
    unsafe {
        let mut p = *super::ranges::first_window();
        while !p.is_null() {
            if *super::slot_at::<i32>(p, self::offsets(), 0) != 0 {
                super::ex_docmd_retired::ex_win_close((*e).forceit, p, ptr::null_mut());
                break;
            }
            p = read(p, 5);
        }
    }
}
/// # Safety
/// Exarg, command-window state and Native lock/close services remain valid.
pub unsafe extern "C-unwind" fn reovim_ex_close(e: *mut Exarg) {
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(3);
        } else if !super::ex_docmd_retired::text_locked()
            && !super::ex_docmd_retired::curbuf_locked()
        {
            let p = selected(&*e);
            super::ex_docmd_retired::ex_win_close((*e).forceit, p, ptr::null_mut());
        }
    }
}
/// # Safety
/// Window selection is reacquired after navigation callbacks; locks retain Native order.
pub unsafe extern "C-unwind" fn reovim_ex_only(e: *mut Exarg) {
    unsafe {
        if super::ex_docmd_retired::window_layout_locked(id(3)) {
            return;
        }
        if (*e).addr_count > 0 {
            let p = window_number((*e).line2);
            if p != *super::ranges::window() {
                super::ex_docmd_retired::win_goto(p);
            }
        }
        super::ex_docmd_retired::close_others(1, (*e).forceit);
    }
}
/// # Safety
/// Exarg and selected window storage satisfy Native resize contracts.
pub unsafe extern "C-unwind" fn reovim_ex_resize(e: *mut Exarg) {
    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; target window pointer is valid.
    unsafe {
        let p = if (*e).addr_count > 0 {
            window_number((*e).line2)
        } else {
            *super::ranges::window()
        };
        let arg_bytes = CStr::from_ptr((*e).arg.cast()).to_bytes();
        if *self::split() & id(15) != 0 {
            let n = compute_resize_target(
                arg_bytes,
                *super::slot_at::<i32>(p, self::offsets(), 2),
                *self::columns(),
            );
            super::ex_docmd_retired::win_setwidth_win(n, p);
        } else {
            let n = compute_resize_target(
                arg_bytes,
                *super::slot_at::<i32>(p, self::offsets(), 3),
                *self::rows() - 1,
            );
            super::ex_docmd_retired::win_setheight_win(n, p);
        }
    }
}
/// # Safety
/// Exarg and screen resize callbacks retain Native numeric/error contracts.
pub unsafe extern "C-unwind" fn reovim_ex_winsize(e: *mut Exarg) {
    unsafe {
        let mut arg = (*e).arg;
        if !(*arg).is_ascii_digit() {
            nav_error(7, arg);
            return;
        }
        let w = reovim_getdigits_int(&raw mut arg, false, 10);
        arg = reovim_text_skipwhite(arg);
        let p = arg;
        let height = reovim_getdigits_int(&raw mut arg, false, 10);
        if *p != 0 && *arg == 0 {
            super::ex_docmd_retired::screen_resize(w, height);
        } else {
            nav_error(4, ptr::null());
        }
    }
}
/// # Safety
/// Exarg and selected window/lock services follow Native hide contracts.
pub unsafe extern "C-unwind" fn reovim_ex_hide(e: *mut Exarg) {
    unsafe {
        if (*e).skip != 0 {
            return;
        }
        let p = selected(&*e);
        if !*super::slot_at::<bool>(p, self::offsets(), 1)
            && super::ex_docmd_retired::window_layout_locked(id(4))
        {
            return;
        }
        crate::value::window::frame::direct::win_close(p, false, (*e).forceit != 0);
    }
}
/// # Safety
/// Argument/cmdline pointers follow Native tab command contracts; tab state is live.
pub unsafe extern "C-unwind" fn reovim_ex_tab_argument(e: *mut Exarg) -> i32 {
    // SAFETY: `e`, `(*e).arg`, `(*e).cmd`, and `*(*e).cmdlinep` follow Native Exarg command-line contracts.
    unsafe {
        let zero = (*e).cmdidx == id(5);
        let minimum = i32::from(!zero);
        let mut number = 0;
        if !(*e).arg.is_null() && *(*e).arg != 0 {
            let mut p = (*e).arg;
            let relative = if *p == b'-' {
                p = p.add(1);
                -1
            } else if *p == b'+' {
                p = p.add(1);
                1
            } else {
                0
            };
            let saved = p;
            number = reovim_getdigits(&raw mut p, false, i64::from(number)) as i32;
            if relative == 0 {
                if *p == b'$' && *p.add(1) == 0 {
                    number = last_tab();
                } else if *p == b'#' && *p.add(1) == 0 {
                    if super::ex_docmd_retired::valid_tabpage(*self::last_tab_ptr()) {
                        number = reovim_cmd_current_tab(*self::last_tab_ptr());
                    } else {
                        (*e).errmsg = nav_error(2, (*e).arg);
                        return 0;
                    }
                } else if p == saved || *saved == b'-' || *p != 0 || number > last_tab() {
                    (*e).errmsg = nav_error(1, (*e).arg);
                    return number;
                }
            } else {
                if *saved == 0 {
                    number = 1;
                } else if p == saved || *saved == b'-' || *p != 0 || number == 0 {
                    (*e).errmsg = nav_error(1, (*e).arg);
                    return number;
                }
                number = resolve_tab_target_relative(relative, number, current_tab(), zero);
            }
            if number < minimum || number > last_tab() {
                (*e).errmsg = nav_error(1, (*e).arg);
            }
        } else if (*e).addr_count > 0 {
            if !zero && (*e).line2 == 0 {
                (*e).errmsg = nav_error(0, ptr::null());
                return 0;
            }
            number = (*e).line2;
            if zero && (*e).cmd > *(*e).cmdlinep {
                let prefix_len = (*e).cmd.offset_from(*(*e).cmdlinep) as usize;
                let prefix = core::slice::from_raw_parts(*(*e).cmdlinep, prefix_len);
                if has_preceding_minus_before_cmd(prefix) {
                    number -= 1;
                    if number < minimum {
                        (*e).errmsg = nav_error(0, ptr::null());
                    }
                }
            }
        } else if (*e).cmdidx == id(6) {
            number = current_tab() + 1;
            if number > last_tab() {
                number = 1;
            }
        } else if zero {
            number = last_tab();
        } else {
            number = current_tab();
        }
        number
    }
}
/// # Safety
/// Exarg and tab move service remain live across callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_tabmove(e: *mut Exarg) {
    unsafe {
        let n = reovim_ex_tab_argument(e);
        if (*e).errmsg.is_null() {
            super::ex_docmd_retired::tabpage_move(n);
        }
    }
}
/// # Safety
/// Exarg and current tabs retain Native numeric/reentry contracts.
pub unsafe extern "C-unwind" fn reovim_ex_tabnext(e: *mut Exarg) {
    unsafe {
        if (*e).cmdidx == id(7) || (*e).cmdidx == id(8) {
            crate::value::window::frame::direct::goto_tabpage(1);
        } else if (*e).cmdidx == id(9) {
            crate::value::window::frame::direct::goto_tabpage(9999);
        } else if (*e).cmdidx == id(10) || (*e).cmdidx == id(11) {
            let number = if !(*e).arg.is_null() && *(*e).arg != 0 {
                let mut p = (*e).arg;
                let saved = p;
                let n = reovim_getdigits(&raw mut p, false, 0) as i32;
                if p == saved || matches!(*saved, b'-' | b'+') || *p != 0 || n == 0 {
                    (*e).errmsg = nav_error(1, (*e).arg);
                    return;
                }
                n
            } else if (*e).addr_count == 0 {
                1
            } else {
                let n = (*e).line2;
                if n < 1 {
                    (*e).errmsg = nav_error(0, ptr::null());
                    return;
                }
                n
            };
            crate::value::window::frame::direct::goto_tabpage(number.wrapping_neg());
        } else {
            let n = reovim_ex_tab_argument(e);
            if (*e).errmsg.is_null() {
                crate::value::window::frame::direct::goto_tabpage(n);
            }
        }
    }
}
/// # Safety
/// Tab pointers may be invalidated by close callbacks; validity is checked before reuse.
pub unsafe extern "C-unwind" fn reovim_ex_close_other_tab(tab: *mut c_void, force: i32) {
    unsafe {
        if super::ex_docmd_retired::window_layout_locked(super::lookup::count()) {
            return;
        }
        super::ex_docmd_retired::trigger_tabclosedpre(tab);
        *super::slot_at::<bool>(tab, self::offsets(), 6) = true;
        let mut done = 0;
        loop {
            done += 1;
            if done >= 1000 {
                break;
            }
            let p = *super::slot_at::<*mut c_void>(tab, self::offsets(), 5);
            super::ex_docmd_retired::ex_win_close(force, p, tab);
            if !super::ex_docmd_retired::valid_tabpage(tab) {
                break;
            }
            if *super::slot_at::<*mut c_void>(tab, self::offsets(), 5) == p {
                done = 1000;
                break;
            }
        }
        if done >= 1000 {
            *super::slot_at::<bool>(tab, self::offsets(), 6) = false;
        }
    }
}
/// # Safety
/// Live tab/window state is reacquired after autocommands; Native close ordering is retained.
pub extern "C-unwind" fn reovim_ex_close_tab(force: i32) {
    unsafe {
        if super::ex_docmd_retired::window_layout_locked(id(13)) {
            return;
        }
        super::ex_docmd_retired::trigger_tabclosedpre(*super::ranges::tab());
        *super::slot_at::<bool>(*super::ranges::tab(), self::offsets(), 6) = true;
        let saved = *super::ranges::tab();
        while *super::slot_at::<bool>(*super::ranges::window(), self::offsets(), 1) {
            super::ex_docmd_retired::ex_win_close(force, *super::ranges::window(), ptr::null_mut());
        }
        if *super::ranges::first_window() != *self::last_window() {
            super::ex_docmd_retired::close_others(1, force);
        }
        if *super::ranges::first_window() == *self::last_window() {
            super::ex_docmd_retired::ex_win_close(force, *super::ranges::window(), ptr::null_mut());
        }
        if *super::ranges::tab() == saved {
            *super::slot_at::<bool>(*super::ranges::tab(), self::offsets(), 6) = false;
        }
    }
}
/// # Safety
/// Exarg, tab validity and close callbacks retain Native lifecycle contracts.
pub unsafe extern "C-unwind" fn reovim_ex_tabclose(e: *mut Exarg) {
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(id(16));
            return;
        }
        if read::<*mut c_void>(*super::ranges::first_tab(), 10).is_null() {
            nav_error(6, ptr::null());
            return;
        }
        if super::ex_docmd_retired::window_layout_locked(id(13)) {
            return;
        }
        let n = reovim_ex_tab_argument(e);
        if !(*e).errmsg.is_null() {
            return;
        }
        let tab = super::ex_docmd_retired::find_tabpage(n);
        if tab.is_null() {
            super::ex_docmd_retired::beep_flush();
            return;
        }
        if tab != *super::ranges::tab() {
            reovim_ex_close_other_tab(tab, (*e).forceit);
        } else if !super::ex_docmd_retired::text_locked()
            && !super::ex_docmd_retired::curbuf_locked()
        {
            reovim_ex_close_tab((*e).forceit);
        }
    }
}
/// # Safety
/// Tab closure can invalidate list entries; restart from fresh globals after each callback.
pub unsafe extern "C-unwind" fn reovim_ex_tabonly(e: *mut Exarg) {
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(id(16));
            return;
        }
        if read::<*mut c_void>(*super::ranges::first_tab(), 10).is_null() {
            nav_error(5, ptr::null());
            return;
        }
        if super::ex_docmd_retired::window_layout_locked(id(12)) {
            return;
        }
        let n = reovim_ex_tab_argument(e);
        if !(*e).errmsg.is_null() {
            return;
        }
        crate::value::window::frame::direct::goto_tabpage(n);
        for _ in 0..1000 {
            let mut tab = *super::ranges::first_tab();
            let mut stop = false;
            while !tab.is_null() {
                if *super::slot_at::<*mut c_void>(tab, self::offsets(), 4) != *self::topframe() {
                    reovim_ex_close_other_tab(tab, (*e).forceit);
                    if super::ex_docmd_retired::valid_tabpage(tab) {
                        stop = true;
                    }
                    break;
                }
                tab = read(tab, 10);
            }
            assert!(!(*super::ranges::first_tab()).is_null());
            if read::<*mut c_void>(*super::ranges::first_tab(), 10).is_null() || stop {
                break;
            }
        }
    }
}
/// # Safety
/// Fresh exarg and split-view callback retain Native tab-new initialization.
pub extern "C-unwind" fn reovim_ex_new_tab() {
    unsafe {
        let mut e = super::ex_docmd_retired::empty_exarg();
        e.cmdidx = id(18);
        e.cmd = c"tabn".as_ptr().cast_mut().cast();
        e.arg = c"".as_ptr().cast_mut().cast();
        self::split_view(&raw mut e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bufdel_action_for_cmdidx_selects_delete_wipeout_or_unload() {
        assert_eq!(bufdel_action_for_cmdidx(10, 10, 20), 3);
        assert_eq!(bufdel_action_for_cmdidx(20, 10, 20), 4);
        assert_eq!(bufdel_action_for_cmdidx(30, 10, 20), 2);
    }

    #[test]
    fn compute_resize_target_handles_relative_absolute_and_empty_default() {
        assert_eq!(compute_resize_target(b"+5", 20, 80), 25);
        assert_eq!(compute_resize_target(b"-3", 20, 80), 17);
        assert_eq!(compute_resize_target(b"40", 20, 80), 40);
        assert_eq!(compute_resize_target(b"0", 20, 80), 0);
        assert_eq!(compute_resize_target(b"", 20, 80), 80);
    }

    #[test]
    fn resolve_tab_target_relative_applies_zero_based_negative_adjustment() {
        assert_eq!(resolve_tab_target_relative(1, 2, 3, false), 5);
        assert_eq!(resolve_tab_target_relative(-1, 2, 5, false), 3);
        assert_eq!(resolve_tab_target_relative(-1, 2, 5, true), 2);
        assert_eq!(resolve_tab_target_relative(1, 1, 2, true), 3);
    }

    #[test]
    fn has_preceding_minus_before_cmd_scans_digits_and_whitespace() {
        assert!(has_preceding_minus_before_cmd(b"-2 "));
        assert!(has_preceding_minus_before_cmd(b"  -\t12\t"));
        assert!(has_preceding_minus_before_cmd(b"-"));
        assert!(!has_preceding_minus_before_cmd(b"+2 "));
        assert!(!has_preceding_minus_before_cmd(b"2 "));
        assert!(!has_preceding_minus_before_cmd(b""));
    }
}
