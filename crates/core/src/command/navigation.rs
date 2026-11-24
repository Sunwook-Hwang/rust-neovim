//! Buffer, window and tab Ex controllers preserve live state across autocommands.
use super::{
    ranges::{Exarg, RangeHost, read, reovim_cmd_current_tab},
    services::reovim_ex_errmsg,
};
use crate::ffi::libc_ext::atol;
use crate::{
    message::{FormatArg, emsg, semsg_fmt, smsg_bytes},
    text::reovim_text_skipwhite,
    value::expression::text::{reovim_getdigits, reovim_getdigits_int},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct NavigationHost(pub u8);
impl NavigationHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const super::ex_docmd_retired::reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        super::ex_docmd_retired::reovim_ex_navigation_offsets.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        super::ex_docmd_retired::reovim_ex_navigation_ids.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn last_window(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::lastwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn last_tab(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::lastused_tabpage).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn topframe(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::topframe).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn command_window_type(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdwin_type).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn command_window_result(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::cmdwin_result).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn split(&self) -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>())
            .wrapping_add(4)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Columns).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Rows).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn preview_height(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_pvh).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn tag_preview(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::g_do_tagpreview).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) unsafe fn split_view(&self, e: *mut Exarg) {
        unsafe { super::ex_docmd_retired::ex_splitview(e) }
    }
}
unsafe fn nav_error(kind: i32, arg: *const u8) -> *mut u8 {
    unsafe {
        match kind {
            0 => c"E16: Invalid range".as_ptr().cast_mut().cast(),
            1 => reovim_ex_errmsg(
                c"E475: Invalid argument: %s".as_ptr().cast(),
                arg,
                crate::host_tables::ex_service(),
            ),
            2 => reovim_ex_errmsg(
                c"E475: Invalid value for argument %s".as_ptr().cast(),
                arg,
                crate::host_tables::ex_service(),
            ),
            3 => reovim_ex_errmsg(
                c"E488: Trailing characters: %s".as_ptr().cast(),
                arg,
                crate::host_tables::ex_service(),
            ),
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
unsafe fn id(h: &NavigationHost, i: usize) -> i32 {
    unsafe { *h.ids().add(i) }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &NavigationHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets().add(i)).cast() }
}
unsafe fn range(h: &NavigationHost) -> &RangeHost {
    unsafe { &*h.range() }
}
unsafe fn window_number(mut n: i32, h: &NavigationHost) -> *mut c_void {
    unsafe {
        let r = range(h);
        let mut p = *r.first_window();
        loop {
            n -= 1;
            if n <= 0 || read::<*mut c_void>(p, 5, r).is_null() {
                break;
            }
            p = read(p, 5, r);
        }
        p
    }
}
unsafe fn selected(e: *mut Exarg, h: &NavigationHost) -> *mut c_void {
    unsafe {
        let r = range(h);
        if (*e).addr_count == 0 {
            return *r.window();
        }
        let mut p = *r.first_window();
        let mut n = 0;
        while !p.is_null() {
            n += 1;
            if n == (*e).line2 {
                return p;
            }
            p = read(p, 5, r);
        }
        *h.last_window()
    }
}
unsafe fn last_tab(h: &NavigationHost) -> i32 {
    unsafe { reovim_cmd_current_tab(ptr::null(), h.range()) }
}
unsafe fn current_tab(h: &NavigationHost) -> i32 {
    unsafe { reovim_cmd_current_tab(*range(h).tab(), h.range()) }
}
/// # Safety
/// Exarg and buffer navigation callbacks preserve Native mutation/ownership contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_do_buffer(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let _h = &*host;
        if *(*e).arg != 0 {
            (*e).errmsg = nav_error(3, (*e).arg);
        } else {
            if (*e).addr_count == 0 {
                super::ex_docmd_retired::goto_buffer(e, 0, 1, 0);
            } else {
                super::ex_docmd_retired::goto_buffer(e, 1, 1, (*e).line2);
            }
            if !(*e).do_ecmd_cmd.is_null() {
                super::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
            }
        }
    }
}
unsafe fn buffer(e: *mut Exarg, start: i32, direction: i32, count: i32, _h: &NavigationHost) {
    unsafe {
        super::ex_docmd_retired::goto_buffer(e, start, direction, count);
        if !(*e).do_ecmd_cmd.is_null() {
            super::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
        }
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_blast(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        buffer(e, 2, -1, 0, &*host);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_bmodified(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        buffer(e, 3, 1, (*e).line2, &*host);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_bnext(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        buffer(e, 0, 1, (*e).line2, &*host);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_bprevious(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        buffer(e, 0, -1, (*e).line2, &*host);
    }
}
/// # Safety
/// Exarg remains live across buffer navigation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_brewind(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        buffer(e, 1, 1, 0, &*host);
    }
}
/// # Safety
/// Exarg and delete callback retain Native buffer-number/action contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_bunload(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        (*e).errmsg = super::ex_docmd_retired::do_bufdel(
            if (*e).cmdidx == id(h, 0) {
                3
            } else if (*e).cmdidx == id(h, 1) {
                4
            } else {
                2
            },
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
pub unsafe extern "C-unwind" fn reovim_ex_back_window(
    saved: *mut c_void,
    host: *const NavigationHost,
) {
    unsafe {
        let h = &*host;
        let r = range(h);
        if *r.window() != saved && super::ex_docmd_retired::win_valid(saved) {
            super::ex_docmd_retired::validate_cursor(*r.window());
            crate::screen::redraw_later(*r.window(), id(h, 17));
            super::ex_docmd_retired::win_enter(saved, true);
        }
        *h.tag_preview() = 0;
    }
}
/// # Safety
/// Preview state and Native service callback remain live.
pub unsafe extern "C-unwind" fn reovim_ex_prepare_preview(host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        *h.tag_preview() = *h.preview_height() as i32;
        super::ex_docmd_retired::prepare_tagpreview(true);
    }
}
/// # Safety
/// Exarg remains live across preview/buffer/autocommand services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_pbuffer(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let saved = *(*(*host).range()).window();
        reovim_ex_prepare_preview(host);
        reovim_ex_do_buffer(e, host);
        reovim_ex_back_window(saved, host);
    }
}
/// # Safety
/// Window list is borrowed only until the close callback; traversal stops after closing.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_pclose(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        let r = range(h);
        let mut p = *r.first_window();
        while !p.is_null() {
            if *field::<i32>(p, 0, h) != 0 {
                super::ex_docmd_retired::ex_win_close((*e).forceit, p, ptr::null_mut());
                break;
            }
            p = read(p, 5, r);
        }
    }
}
/// # Safety
/// Exarg, command-window state and Native lock/close services remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_close(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        if *h.command_window_type() != 0 {
            *h.command_window_result() = 3;
        } else if !super::ex_docmd_retired::text_locked()
            && !super::ex_docmd_retired::curbuf_locked()
        {
            let p = selected(e, h);
            super::ex_docmd_retired::ex_win_close((*e).forceit, p, ptr::null_mut());
        }
    }
}
/// # Safety
/// Window selection is reacquired after navigation callbacks; locks retain Native order.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_only(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        if super::ex_docmd_retired::window_layout_locked(id(h, 3)) {
            return;
        }
        if (*e).addr_count > 0 {
            let p = window_number((*e).line2, h);
            if p != *range(h).window() {
                super::ex_docmd_retired::win_goto(p);
            }
        }
        super::ex_docmd_retired::close_others(1, (*e).forceit);
    }
}
/// # Safety
/// Exarg and selected window storage satisfy Native resize contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_resize(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        let p = if (*e).addr_count > 0 {
            window_number((*e).line2, h)
        } else {
            *range(h).window()
        };
        let mut n = atol((*e).arg.cast()) as i32;
        if *h.split() & id(h, 15) != 0 {
            if matches!(*(*e).arg, b'-' | b'+') {
                n = n.wrapping_add(*field::<i32>(p, 2, h));
            } else if n == 0 && *(*e).arg == 0 {
                n = *h.columns();
            }
            super::ex_docmd_retired::win_setwidth_win(n, p);
        } else {
            if matches!(*(*e).arg, b'-' | b'+') {
                n = n.wrapping_add(*field::<i32>(p, 3, h));
            } else if n == 0 && *(*e).arg == 0 {
                n = *h.rows() - 1;
            }
            super::ex_docmd_retired::win_setheight_win(n, p);
        }
    }
}
/// # Safety
/// Exarg and screen resize callbacks retain Native numeric/error contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_winsize(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        let mut arg = (*e).arg;
        if !(*arg).is_ascii_digit() {
            nav_error(7, arg);
            return;
        }
        let w = reovim_getdigits_int(range(h).text(), &raw mut arg, false, 10);
        arg = reovim_text_skipwhite(arg);
        let p = arg;
        let height = reovim_getdigits_int(range(h).text(), &raw mut arg, false, 10);
        if *p != 0 && *arg == 0 {
            super::ex_docmd_retired::screen_resize(w, height);
        } else {
            nav_error(4, ptr::null());
        }
    }
}
/// # Safety
/// Exarg and selected window/lock services follow Native hide contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_hide(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        if (*e).skip != 0 {
            return;
        }
        let p = selected(e, h);
        if !*field::<bool>(p, 1, h) && super::ex_docmd_retired::window_layout_locked(id(h, 4)) {
            return;
        }
        crate::value::window::frame::direct::win_close(p, false, (*e).forceit != 0);
    }
}
/// # Safety
/// Argument/cmdline pointers follow Native tab command contracts; tab state is live.
pub unsafe extern "C-unwind" fn reovim_ex_tab_argument(
    e: *mut Exarg,
    host: *const NavigationHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let zero = (*e).cmdidx == id(h, 5);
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
            number = reovim_getdigits(range(h).text(), &raw mut p, false, i64::from(number)) as i32;
            if relative == 0 {
                if *p == b'$' && *p.add(1) == 0 {
                    number = last_tab(h);
                } else if *p == b'#' && *p.add(1) == 0 {
                    if super::ex_docmd_retired::valid_tabpage(*h.last_tab()) {
                        number = reovim_cmd_current_tab(*h.last_tab(), h.range());
                    } else {
                        (*e).errmsg = nav_error(2, (*e).arg);
                        return 0;
                    }
                } else if p == saved || *saved == b'-' || *p != 0 || number > last_tab(h) {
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
                number = number.wrapping_mul(relative).wrapping_add(current_tab(h));
                if zero && relative == -1 {
                    number -= 1;
                }
            }
            if number < minimum || number > last_tab(h) {
                (*e).errmsg = nav_error(1, (*e).arg);
            }
        } else if (*e).addr_count > 0 {
            if !zero && (*e).line2 == 0 {
                (*e).errmsg = nav_error(0, ptr::null());
                return 0;
            }
            number = (*e).line2;
            if zero {
                let mut p = (*e).cmd;
                loop {
                    p = p.sub(1);
                    if p <= *(*e).cmdlinep
                        || (!matches!(*p, b' ' | b'\t') && !(*p).is_ascii_digit())
                    {
                        break;
                    }
                }
                if *p == b'-' {
                    number -= 1;
                    if number < minimum {
                        (*e).errmsg = nav_error(0, ptr::null());
                    }
                }
            }
        } else if (*e).cmdidx == id(h, 6) {
            number = current_tab(h) + 1;
            if number > last_tab(h) {
                number = 1;
            }
        } else if zero {
            number = last_tab(h);
        } else {
            number = current_tab(h);
        }
        number
    }
}
/// # Safety
/// Exarg and tab move service remain live across callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_tabmove(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let n = reovim_ex_tab_argument(e, host);
        if (*e).errmsg.is_null() {
            super::ex_docmd_retired::tabpage_move(n);
        }
    }
}
/// # Safety
/// Exarg and current tabs retain Native numeric/reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_tabnext(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        if (*e).cmdidx == id(h, 7) || (*e).cmdidx == id(h, 8) {
            crate::value::window::frame::direct::goto_tabpage(1);
        } else if (*e).cmdidx == id(h, 9) {
            crate::value::window::frame::direct::goto_tabpage(9999);
        } else if (*e).cmdidx == id(h, 10) || (*e).cmdidx == id(h, 11) {
            let number = if !(*e).arg.is_null() && *(*e).arg != 0 {
                let mut p = (*e).arg;
                let saved = p;
                let n = reovim_getdigits(range(h).text(), &raw mut p, false, 0) as i32;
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
            let n = reovim_ex_tab_argument(e, host);
            if (*e).errmsg.is_null() {
                crate::value::window::frame::direct::goto_tabpage(n);
            }
        }
    }
}
/// # Safety
/// Tab pointers may be invalidated by close callbacks; validity is checked before reuse.
pub unsafe extern "C-unwind" fn reovim_ex_close_other_tab(
    tab: *mut c_void,
    force: i32,
    host: *const NavigationHost,
) {
    unsafe {
        let h = &*host;
        if super::ex_docmd_retired::window_layout_locked((*range(h).lookup()).count()) {
            return;
        }
        super::ex_docmd_retired::trigger_tabclosedpre(tab);
        *field::<bool>(tab, 6, h) = true;
        let mut done = 0;
        loop {
            done += 1;
            if done >= 1000 {
                break;
            }
            let p = *field::<*mut c_void>(tab, 5, h);
            super::ex_docmd_retired::ex_win_close(force, p, tab);
            if !super::ex_docmd_retired::valid_tabpage(tab) {
                break;
            }
            if *field::<*mut c_void>(tab, 5, h) == p {
                done = 1000;
                break;
            }
        }
        if done >= 1000 {
            *field::<bool>(tab, 6, h) = false;
        }
    }
}
/// # Safety
/// Live tab/window state is reacquired after autocommands; Native close ordering is retained.
pub unsafe extern "C-unwind" fn reovim_ex_close_tab(force: i32, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        let r = range(h);
        if super::ex_docmd_retired::window_layout_locked(id(h, 13)) {
            return;
        }
        super::ex_docmd_retired::trigger_tabclosedpre(*r.tab());
        *field::<bool>(*r.tab(), 6, h) = true;
        let saved = *r.tab();
        while *field::<bool>(*r.window(), 1, h) {
            super::ex_docmd_retired::ex_win_close(force, *r.window(), ptr::null_mut());
        }
        if *r.first_window() != *h.last_window() {
            super::ex_docmd_retired::close_others(1, force);
        }
        if *r.first_window() == *h.last_window() {
            super::ex_docmd_retired::ex_win_close(force, *r.window(), ptr::null_mut());
        }
        if *r.tab() == saved {
            *field::<bool>(*r.tab(), 6, h) = false;
        }
    }
}
/// # Safety
/// Exarg, tab validity and close callbacks retain Native lifecycle contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_tabclose(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        if *h.command_window_type() != 0 {
            *h.command_window_result() = id(h, 16);
            return;
        }
        if read::<*mut c_void>(*range(h).first_tab(), 10, range(h)).is_null() {
            nav_error(6, ptr::null());
            return;
        }
        if super::ex_docmd_retired::window_layout_locked(id(h, 13)) {
            return;
        }
        let n = reovim_ex_tab_argument(e, host);
        if !(*e).errmsg.is_null() {
            return;
        }
        let tab = super::ex_docmd_retired::find_tabpage(n);
        if tab.is_null() {
            super::ex_docmd_retired::beep_flush();
            return;
        }
        if tab != *range(h).tab() {
            reovim_ex_close_other_tab(tab, (*e).forceit, host);
        } else if !super::ex_docmd_retired::text_locked()
            && !super::ex_docmd_retired::curbuf_locked()
        {
            reovim_ex_close_tab((*e).forceit, host);
        }
    }
}
/// # Safety
/// Tab closure can invalidate list entries; restart from fresh globals after each callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_tabonly(e: *mut Exarg, host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        let r = range(h);
        if *h.command_window_type() != 0 {
            *h.command_window_result() = id(h, 16);
            return;
        }
        if read::<*mut c_void>(*r.first_tab(), 10, r).is_null() {
            nav_error(5, ptr::null());
            return;
        }
        if super::ex_docmd_retired::window_layout_locked(id(h, 12)) {
            return;
        }
        let n = reovim_ex_tab_argument(e, host);
        if !(*e).errmsg.is_null() {
            return;
        }
        crate::value::window::frame::direct::goto_tabpage(n);
        for _ in 0..1000 {
            let mut tab = *r.first_tab();
            let mut stop = false;
            while !tab.is_null() {
                if *field::<*mut c_void>(tab, 4, h) != *h.topframe() {
                    reovim_ex_close_other_tab(tab, (*e).forceit, host);
                    if super::ex_docmd_retired::valid_tabpage(tab) {
                        stop = true;
                    }
                    break;
                }
                tab = read(tab, 10, r);
            }
            assert!(!(*r.first_tab()).is_null());
            if read::<*mut c_void>(*r.first_tab(), 10, r).is_null() || stop {
                break;
            }
        }
    }
}
/// # Safety
/// Fresh exarg and split-view callback retain Native tab-new initialization.
pub unsafe extern "C-unwind" fn reovim_ex_new_tab(host: *const NavigationHost) {
    unsafe {
        let h = &*host;
        let mut e: Exarg = core::mem::zeroed();
        e.cmdidx = id(h, 18);
        e.cmd = c"tabn".as_ptr().cast_mut().cast();
        e.arg = c"".as_ptr().cast_mut().cast();
        h.split_view(&raw mut e);
    }
}
