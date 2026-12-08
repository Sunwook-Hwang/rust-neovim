//! Buffer, window and tab Ex controllers preserve live state across autocommands.
use super::{
    ranges::{Exarg, reovim_cmd_current_tab},
    services::reovim_ex_errmsg,
};
use crate::message::{emsg_cstr, msg_cstr};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_features::upcall_exports::{
    reovim_upcall_feat_cmp_curbuf_locked as curbuf_locked,
    reovim_upcall_feat_cmp_text_locked as text_locked,
};
use reovim_state::typed_refs::{
    FrameRef, LiveFrame, LiveTabpage, LiveTabpageMut, LiveWindow, TabpageRef, WindowRef, tab, win,
};

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufDelAction {
    Unload = 2,
    Delete = 3,
    Wipe = 4,
}

fn bufdel_action_for_cmdidx(cmdidx: i32, bdelete_id: i32, bwipeout_id: i32) -> BufDelAction {
    if cmdidx == bdelete_id {
        BufDelAction::Delete
    } else if cmdidx == bwipeout_id {
        BufDelAction::Wipe
    } else {
        BufDelAction::Unload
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
    cmdline_prefix
        .iter()
        .rev()
        .find(|&&b| !matches!(b, b' ' | b'\t') && !b.is_ascii_digit())
        .is_some_and(|&b| b == b'-')
}

fn parse_decimal_i64_with_c_ws(bytes: &[u8], default: i64) -> (i64, usize) {
    let ws = bytes
        .iter()
        .position(|&b| !b.is_ascii_whitespace() && b != 0x0b)
        .unwrap_or(bytes.len());
    match reovim_base::text::parse_decimal_i64(&bytes[ws..]) {
        Some((val, consumed, overflow)) => (if overflow { default } else { val }, ws + consumed),
        None => (default, 0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WinsizeOutcome {
    Resize(i32, i32),
    InvalidArg,
    RequiresTwoNumbers,
}

fn parse_winsize_args(arg: &[u8]) -> WinsizeOutcome {
    if !arg.first().is_some_and(u8::is_ascii_digit) {
        return WinsizeOutcome::InvalidArg;
    }
    let (w64, consumed_w) = parse_decimal_i64_with_c_ws(arg, 10);
    let w = i32::try_from(w64).unwrap_or(10);
    let after_w = &arg[consumed_w..];
    let ws = after_w
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(after_w.len());
    let rest = &after_w[ws..];
    if rest.is_empty() {
        return WinsizeOutcome::RequiresTwoNumbers;
    }
    let (h64, consumed_h) = parse_decimal_i64_with_c_ws(rest, 10);
    let height = i32::try_from(h64).unwrap_or(10);
    if consumed_h == rest.len() {
        WinsizeOutcome::Resize(w, height)
    } else {
        WinsizeOutcome::RequiresTwoNumbers
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavErrMsg {
    InvalidRange,
    InvalidArg,
    InvalidValue,
    TrailingChars,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabArgOutcome {
    Ok(i32),
    Err { kind: NavErrMsg, number: i32 },
}

#[derive(Clone, Copy)]
struct TabArgContext<'a> {
    zero: bool,
    is_tabnext_wrap: bool,
    addr_count: i32,
    line2: i32,
    cmdline_prefix: Option<&'a [u8]>,
    last_tab: i32,
    cur_tab: i32,
}

fn resolve_tab_argument(
    arg: &[u8],
    ctx: TabArgContext<'_>,
    resolve_last_used: impl FnOnce() -> Option<i32>,
) -> TabArgOutcome {
    let TabArgContext {
        zero,
        is_tabnext_wrap,
        addr_count,
        line2,
        cmdline_prefix,
        last_tab,
        cur_tab,
    } = ctx;
    let minimum = i32::from(!zero);
    if !arg.is_empty() {
        let (relative, after_sign) = match arg.first() {
            Some(b'-') => (-1, &arg[1..]),
            Some(b'+') => (1, &arg[1..]),
            _ => (0, arg),
        };
        let (num64, consumed) = parse_decimal_i64_with_c_ws(after_sign, 0);
        let mut number = num64 as i32;
        let rest = &after_sign[consumed..];
        if relative == 0 {
            if rest == b"$" {
                number = last_tab;
            } else if rest == b"#" {
                if let Some(target) = resolve_last_used() {
                    number = target;
                } else {
                    return TabArgOutcome::Err {
                        kind: NavErrMsg::InvalidValue,
                        number: 0,
                    };
                }
            } else if consumed == 0
                || after_sign.first() == Some(&b'-')
                || !rest.is_empty()
                || number > last_tab
            {
                return TabArgOutcome::Err {
                    kind: NavErrMsg::InvalidArg,
                    number,
                };
            }
        } else {
            if after_sign.is_empty() {
                number = 1;
            } else if consumed == 0
                || after_sign.first() == Some(&b'-')
                || !rest.is_empty()
                || number == 0
            {
                return TabArgOutcome::Err {
                    kind: NavErrMsg::InvalidArg,
                    number,
                };
            }
            number = resolve_tab_target_relative(relative, number, cur_tab, zero);
        }
        if number < minimum || number > last_tab {
            return TabArgOutcome::Err {
                kind: NavErrMsg::InvalidArg,
                number,
            };
        }
        TabArgOutcome::Ok(number)
    } else if addr_count > 0 {
        if !zero && line2 == 0 {
            return TabArgOutcome::Err {
                kind: NavErrMsg::InvalidRange,
                number: 0,
            };
        }
        let mut number = line2;
        if zero && cmdline_prefix.is_some_and(has_preceding_minus_before_cmd) {
            number -= 1;
            if number < minimum {
                return TabArgOutcome::Err {
                    kind: NavErrMsg::InvalidRange,
                    number,
                };
            }
        }
        TabArgOutcome::Ok(number)
    } else if is_tabnext_wrap {
        let mut number = cur_tab + 1;
        if number > last_tab {
            number = 1;
        }
        TabArgOutcome::Ok(number)
    } else if zero {
        TabArgOutcome::Ok(last_tab)
    } else {
        TabArgOutcome::Ok(cur_tab)
    }
}

fn parse_tab_prev_arg(arg: &[u8]) -> Option<i32> {
    let (n64, consumed) = parse_decimal_i64_with_c_ws(arg, 0);
    let n = n64 as i32;
    if consumed == 0 || matches!(arg.first(), Some(b'-' | b'+')) || consumed != arg.len() || n == 0
    {
        None
    } else {
        Some(n)
    }
}

#[derive(Clone, Copy)]
struct TabNextCmdIds {
    tabfirst: i32,
    tabrewind: i32,
    tablast: i32,
    tabprevious: i32,
    tabnext_prev: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabNextAction {
    Goto(i32),
    ResolveTabArg,
    Err(NavErrMsg),
}

fn plan_tabnext_action(
    cmdidx: i32,
    ids: TabNextCmdIds,
    arg: Option<&[u8]>,
    addr_count: i32,
    line2: i32,
) -> TabNextAction {
    if cmdidx == ids.tabfirst || cmdidx == ids.tabrewind {
        TabNextAction::Goto(1)
    } else if cmdidx == ids.tablast {
        TabNextAction::Goto(9999)
    } else if cmdidx == ids.tabprevious || cmdidx == ids.tabnext_prev {
        if let Some(arg_bytes) = arg.filter(|b| !b.is_empty()) {
            match parse_tab_prev_arg(arg_bytes) {
                Some(n) => TabNextAction::Goto(n.wrapping_neg()),
                None => TabNextAction::Err(NavErrMsg::InvalidArg),
            }
        } else if addr_count == 0 {
            TabNextAction::Goto(-1)
        } else if line2 < 1 {
            TabNextAction::Err(NavErrMsg::InvalidRange)
        } else {
            TabNextAction::Goto(line2.wrapping_neg())
        }
    } else {
        TabNextAction::ResolveTabArg
    }
}

fn find_live_tab<'a>(tab: TabpageRef) -> Option<LiveTabpage<'a>> {
    crate::value::window::host::tabpages_live_iter().find(|t| t.raw() == tab)
}

fn format_invalid_arg_msg(arg: &[u8]) -> Option<std::ffi::CString> {
    let mut msg = Vec::with_capacity(24 + arg.len());
    msg.extend_from_slice(b"E475: Invalid argument: ");
    msg.extend_from_slice(arg);
    std::ffi::CString::new(msg).ok()
}

fn is_single_tabpage() -> bool {
    crate::value::window::host::firsttab_live().is_none_or(|t| t.next().is_none())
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
    .wrapping_add(core::mem::offset_of!(
        super::dispatch::NativeModifiers,
        split
    ))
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
fn nav_errmsg(kind: NavErrMsg, arg: *const u8) -> *mut u8 {
    let fmt = match kind {
        NavErrMsg::InvalidRange => return c"E16: Invalid range".as_ptr().cast_mut().cast(),
        NavErrMsg::InvalidArg => c"E475: Invalid argument: %s",
        NavErrMsg::InvalidValue => c"E475: Invalid value for argument %s",
        NavErrMsg::TrailingChars => c"E488: Trailing characters: %s",
    };
    // SAFETY: `fmt` is a static NUL-terminated format string and `arg` is a valid NUL-terminated Exarg argument.
    unsafe { reovim_ex_errmsg(fmt.as_ptr().cast(), arg) }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_navigation_ids[i]
}
fn window_number<'a>(n: i32) -> Option<LiveWindow<'a>> {
    let skip = usize::try_from(n.saturating_sub(1)).unwrap_or(0);
    let mut last = None;
    for (idx, win_ref) in crate::value::window::host::windows_live_iter().enumerate() {
        if idx == skip {
            return Some(win_ref);
        }
        last = Some(win_ref);
    }
    last
}
fn selected<'a>(addr_count: i32, line2: i32) -> Option<LiveWindow<'a>> {
    use crate::value::window::host;
    if addr_count == 0 {
        return host::curwin_live();
    }
    line2
        .checked_sub(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|idx| host::windows_live_iter().nth(idx))
        .or_else(host::lastwin_live)
}
fn last_tab() -> i32 {
    reovim_cmd_current_tab(ptr::null())
}
fn current_tab() -> i32 {
    reovim_cmd_current_tab(
        crate::value::window::host::curtab_live().map_or(ptr::null(), |t| t.as_ptr().cast_const()),
    )
}
pub(crate) extern "C-unwind" fn reovim_ex_do_buffer(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if !(*e).arg.is_null() && *(*e).arg != 0 {
            (*e).errmsg = nav_errmsg(NavErrMsg::TrailingChars, (*e).arg);
        } else if (*e).addr_count == 0 {
            buffer(e, 0, 1, false);
        } else {
            buffer(e, 1, 1, true);
        }
    }
}
fn buffer(e: *mut Exarg, start: i32, direction: i32, use_line2: bool) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let count = if use_line2 { (*e).line2 } else { 0 };
        super::ex_docmd_retired::goto_buffer(e.cast(), start, direction, count);
        if !(*e).do_ecmd_cmd.is_null() {
            super::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_blast(e: *mut Exarg) {
    buffer(e, 2, -1, false);
}
pub(crate) extern "C-unwind" fn reovim_ex_bmodified(e: *mut Exarg) {
    buffer(e, 3, 1, true);
}
pub(crate) extern "C-unwind" fn reovim_ex_bnext(e: *mut Exarg) {
    buffer(e, 0, 1, true);
}
pub(crate) extern "C-unwind" fn reovim_ex_bprevious(e: *mut Exarg) {
    buffer(e, 0, -1, true);
}
pub(crate) extern "C-unwind" fn reovim_ex_brewind(e: *mut Exarg) {
    buffer(e, 1, 1, false);
}
pub(crate) extern "C-unwind" fn reovim_ex_bunload(e: *mut Exarg) {
    // SAFETY: `e` is a valid Exarg; `do_bufdel` handles live buffer deletion and returns a static or null errmsg.
    unsafe {
        (*e).errmsg = super::ex_docmd_retired::do_bufdel(
            bufdel_action_for_cmdidx((*e).cmdidx, id(0), id(1)) as i32,
            (*e).arg,
            (*e).addr_count,
            (*e).line1,
            (*e).line2,
            (*e).forceit,
        );
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_back_window(saved: *mut c_void) {
    if let Some(saved_ref) = WindowRef::from_raw(saved)
        && let Some(cur) = crate::value::window::host::curwin_live()
        && cur.raw() != saved_ref
        && super::ex_docmd_retired::win_valid(saved_ref.as_ptr())
    {
        // SAFETY: `cur` is live `curwin` and `saved_ref` passed `win_valid` on the editor main thread.
        unsafe {
            super::ex_docmd_retired::validate_cursor(cur.as_ptr());
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(cur.as_ptr(), id(17));
            super::ex_docmd_retired::win_enter(saved_ref.as_ptr(), true);
        }
    }
    reovim_base::editor_globals::set_g_do_tagpreview(0);
}
/// # Safety
/// Preview state and Native service callback remain live.
pub fn reovim_ex_prepare_preview() {
    // SAFETY: Main-thread preview height global is initialized.
    let pvh = unsafe { *self::preview_height() as i32 };
    reovim_base::editor_globals::set_g_do_tagpreview(pvh);
    super::ex_docmd_retired::prepare_tagpreview(true);
}
pub(crate) extern "C-unwind" fn reovim_ex_pbuffer(e: *mut Exarg) {
    let saved = super::ranges::cur_window();
    reovim_ex_prepare_preview();
    reovim_ex_do_buffer(e);
    reovim_ex_back_window(saved);
}
pub(crate) extern "C-unwind" fn reovim_ex_pclose(e: *mut Exarg) {
    let Some(win) =
        crate::value::window::host::windows_live_iter().find(|w| w.read(win::PREVIEW) != 0)
    else {
        return;
    };
    // SAFETY: `e` is a live `Exarg*` and `win` is a live preview `win_T*` on the editor main thread.
    unsafe { super::ex_docmd_retired::ex_win_close((*e).forceit, win.as_ptr(), ptr::null_mut()) };
}
pub(crate) extern "C-unwind" fn reovim_ex_close(e: *mut Exarg) {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::editor_globals::set_cmdwin_result(3);
        return;
    }
    if text_locked() || curbuf_locked() {
        return;
    }
    // SAFETY: Ex command dispatch passes a live `Exarg*` and `selected` returns a live `win_T*`.
    unsafe {
        if let Some(p) = selected((*e).addr_count, (*e).line2) {
            super::ex_docmd_retired::ex_win_close((*e).forceit, p.as_ptr(), ptr::null_mut());
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_only(e: *mut Exarg) {
    if super::ex_docmd_retired::window_layout_locked(id(3)) {
        return;
    }
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if (*e).addr_count > 0
            && let Some(p) = window_number((*e).line2)
            && Some(p) != crate::value::window::host::curwin_live()
        {
            super::ex_docmd_retired::win_goto(p.as_ptr());
        }
        super::ex_docmd_retired::close_others(1, (*e).forceit);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_resize(e: *mut Exarg) {
    use crate::value::window::host;
    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; `split` global is initialized.
    unsafe {
        let e = &*e;
        let Some(win_ref) = (if e.addr_count > 0 {
            window_number(e.line2)
        } else {
            host::curwin_live()
        }) else {
            return;
        };
        let arg_bytes = if e.arg.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(e.arg.cast()).to_bytes()
        };
        if *self::split() & id(15) != 0 {
            let n = compute_resize_target(arg_bytes, win_ref.width(), host::columns_val());
            super::ex_docmd_retired::win_setwidth_win(n, win_ref.as_ptr());
        } else {
            let n = compute_resize_target(arg_bytes, win_ref.height(), host::rows_val() - 1);
            super::ex_docmd_retired::win_setheight_win(n, win_ref.as_ptr());
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_winsize(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` and NUL-terminated `(*e).arg`.
    unsafe {
        let arg = (*e).arg;
        let arg_bytes = (!arg.is_null()).then(|| CStr::from_ptr(arg.cast()).to_bytes());
        match parse_winsize_args(arg_bytes.unwrap_or(&[][..])) {
            WinsizeOutcome::Resize(w, height) => {
                super::ex_docmd_retired::screen_resize(w, height);
            }
            WinsizeOutcome::InvalidArg => {
                if let Some(msg) = format_invalid_arg_msg(arg_bytes.unwrap_or(b"(null)")) {
                    emsg_cstr(&msg);
                }
            }
            WinsizeOutcome::RequiresTwoNumbers => {
                emsg_cstr(c"E465: :winsize requires two number arguments");
            }
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_hide(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if (*e).skip != 0 {
            return;
        }
        let Some(p) = selected((*e).addr_count, (*e).line2) else {
            return;
        };
        if !p.is_floating() && super::ex_docmd_retired::window_layout_locked(id(4)) {
            return;
        }
        crate::value::window::frame::direct::win_close(p.as_ptr(), false, (*e).forceit != 0);
    }
}
/// # Safety
/// Argument/cmdline pointers follow Native tab command contracts; tab state is live.
pub unsafe extern "C-unwind" fn reovim_ex_tab_argument(e: *mut Exarg) -> i32 {
    // SAFETY: `e`, `(*e).arg`, `(*e).cmd`, and `*(*e).cmdlinep` follow Native Exarg command-line contracts.
    unsafe {
        let zero = (*e).cmdidx == id(5);
        let is_tabnext_wrap = (*e).cmdidx == id(6);
        let arg = if (*e).arg.is_null() {
            &[][..]
        } else {
            CStr::from_ptr((*e).arg.cast()).to_bytes()
        };
        let cmdline_prefix = if zero && !(*e).cmdlinep.is_null() {
            let cmdline = *(*e).cmdlinep;
            if !cmdline.is_null() && !(*e).cmd.is_null() && (*e).cmd > cmdline {
                let prefix_len = usize::try_from((*e).cmd.offset_from(cmdline)).unwrap_or(0);
                Some(core::slice::from_raw_parts(cmdline, prefix_len))
            } else {
                None
            }
        } else {
            None
        };
        match resolve_tab_argument(
            arg,
            TabArgContext {
                zero,
                is_tabnext_wrap,
                addr_count: (*e).addr_count,
                line2: (*e).line2,
                cmdline_prefix,
                last_tab: last_tab(),
                cur_tab: current_tab(),
            },
            || {
                crate::value::window::host::lastused_tab_live()
                    .and_then(|t| find_live_tab(t.raw()))
                    .map(|t| reovim_cmd_current_tab(t.as_ptr().cast_const()))
            },
        ) {
            TabArgOutcome::Ok(number) => number,
            TabArgOutcome::Err { kind, number } => {
                (*e).errmsg = nav_errmsg(kind, (*e).arg);
                number
            }
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_tabmove(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let n = reovim_ex_tab_argument(e);
        if (*e).errmsg.is_null() {
            super::ex_docmd_retired::tabpage_move(n);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_tabnext(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let arg = (!(*e).arg.is_null()).then(|| CStr::from_ptr((*e).arg.cast()).to_bytes());
        let ids = TabNextCmdIds {
            tabfirst: id(7),
            tabrewind: id(8),
            tablast: id(9),
            tabprevious: id(10),
            tabnext_prev: id(11),
        };
        match plan_tabnext_action((*e).cmdidx, ids, arg, (*e).addr_count, (*e).line2) {
            TabNextAction::Goto(n) => crate::value::window::frame::direct::goto_tabpage(n),
            TabNextAction::ResolveTabArg => {
                let n = reovim_ex_tab_argument(e);
                if (*e).errmsg.is_null() {
                    crate::value::window::frame::direct::goto_tabpage(n);
                }
            }
            TabNextAction::Err(kind) => {
                let err_arg = match kind {
                    NavErrMsg::InvalidRange => ptr::null(),
                    _ => (*e).arg,
                };
                (*e).errmsg = nav_errmsg(kind, err_arg);
            }
        }
    }
}
/// # Safety
/// Tab pointers may be invalidated by close callbacks; validity is checked before reuse.
pub unsafe extern "C-unwind" fn reovim_ex_close_other_tab(tab: *mut c_void, force: i32) {
    if super::ex_docmd_retired::window_layout_locked(super::lookup::count()) {
        return;
    }
    let Some(tab_ref) = TabpageRef::from_raw(tab) else {
        return;
    };
    // SAFETY: `tab_ref` is a live `tabpage_T*` on the editor main thread and revalidated after each close.
    unsafe {
        super::ex_docmd_retired::trigger_tabclosedpre(tab_ref.as_ptr());
        if let Some(mut tp_mut) = LiveTabpageMut::from_raw(tab_ref.as_ptr()) {
            tp_mut.write(tab::CLOSED_PRE, true);
        }
        let mut exhausted = true;
        for _ in 0..999 {
            let Some(tp_ref) = find_live_tab(tab_ref) else {
                exhausted = false;
                break;
            };
            let last_win = tp_ref.last_win().map(LiveWindow::raw);
            super::ex_docmd_retired::ex_win_close(
                force,
                last_win.map_or(ptr::null_mut(), WindowRef::as_ptr),
                tab_ref.as_ptr(),
            );
            let Some(tp_after) = find_live_tab(tab_ref) else {
                exhausted = false;
                break;
            };
            if tp_after.last_win().map(LiveWindow::raw) == last_win {
                break;
            }
        }
        if exhausted && let Some(mut tp_mut) = LiveTabpageMut::from_raw(tab_ref.as_ptr()) {
            tp_mut.write(tab::CLOSED_PRE, false);
        }
    }
}
/// # Safety
/// Live tab/window state is reacquired after autocommands; Native close ordering is retained.
pub extern "C-unwind" fn reovim_ex_close_tab(force: i32) {
    use crate::value::window::host;
    if super::ex_docmd_retired::window_layout_locked(id(13)) {
        return;
    }
    let Some(cur_tab) = host::curtab_live() else {
        return;
    };
    // SAFETY: `cur_tab` and main-thread window/tab globals remain live or are reacquired after autocommands.
    unsafe {
        super::ex_docmd_retired::trigger_tabclosedpre(cur_tab.as_ptr());
        let Some(mut cur_tab_mut) = host::curtab_live_mut() else {
            return;
        };
        cur_tab_mut.write(tab::CLOSED_PRE, true);
        let saved = cur_tab_mut.raw();
        while let Some(w) = host::curwin_live().filter(|w| w.is_floating()) {
            super::ex_docmd_retired::ex_win_close(force, w.as_ptr(), ptr::null_mut());
        }
        if host::firstwin_live() != host::lastwin_live() {
            super::ex_docmd_retired::close_others(1, force);
        }
        if host::firstwin_live() == host::lastwin_live()
            && let Some(w) = host::curwin_live()
        {
            super::ex_docmd_retired::ex_win_close(force, w.as_ptr(), ptr::null_mut());
        }
        if host::curtab_live().map(LiveTabpage::raw) == Some(saved)
            && let Some(mut tp_mut) = host::curtab_live_mut()
        {
            tp_mut.write(tab::CLOSED_PRE, false);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_tabclose(e: *mut Exarg) {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::editor_globals::set_cmdwin_result(id(16));
        return;
    }
    if is_single_tabpage() {
        emsg_cstr(c"E784: Cannot close last tab page");
        return;
    }
    if super::ex_docmd_retired::window_layout_locked(id(13)) {
        return;
    }
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let n = reovim_ex_tab_argument(e);
        if !(*e).errmsg.is_null() {
            return;
        }
        let Some(tab) = TabpageRef::from_raw(super::ex_docmd_retired::find_tabpage(n)) else {
            super::ex_docmd_retired::beep_flush();
            return;
        };
        if Some(tab) != crate::value::window::host::curtab_live().map(LiveTabpage::raw) {
            reovim_ex_close_other_tab(tab.as_ptr(), (*e).forceit);
        } else if !text_locked() && !curbuf_locked() {
            reovim_ex_close_tab((*e).forceit);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_tabonly(e: *mut Exarg) {
    use crate::value::window::host;
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::editor_globals::set_cmdwin_result(id(16));
        return;
    }
    if is_single_tabpage() {
        msg_cstr(c"Already only one tab page", 0);
        return;
    }
    if super::ex_docmd_retired::window_layout_locked(id(12)) {
        return;
    }
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let n = reovim_ex_tab_argument(e);
        if !(*e).errmsg.is_null() {
            return;
        }
        crate::value::window::frame::direct::goto_tabpage(n);
        let top_frame: Option<FrameRef> = host::topframe_live().map(LiveFrame::raw);
        for _ in 0..1000 {
            let mut stop = false;
            if let Some(tab) =
                host::tabpages_live_iter().find(|t| t.frame().map(LiveFrame::raw) != top_frame)
            {
                let tab_ref = tab.raw();
                reovim_ex_close_other_tab(tab_ref.as_ptr(), (*e).forceit);
                if find_live_tab(tab_ref).is_some() {
                    stop = true;
                }
            }
            assert!(host::firsttab_live().is_some());
            if is_single_tabpage() || stop {
                break;
            }
        }
    }
}
pub extern "C-unwind" fn reovim_ex_new_tab() {
    let mut e = super::ex_docmd_retired::empty_exarg();
    e.cmdidx = id(18);
    e.cmd = c"tabn".as_ptr().cast_mut().cast();
    e.arg = c"".as_ptr().cast_mut().cast();
    self::split_view(&raw mut e);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bufdel_action_for_cmdidx_selects_delete_wipeout_or_unload() {
        assert_eq!(bufdel_action_for_cmdidx(10, 10, 20), BufDelAction::Delete);
        assert_eq!(bufdel_action_for_cmdidx(20, 10, 20), BufDelAction::Wipe);
        assert_eq!(bufdel_action_for_cmdidx(30, 10, 20), BufDelAction::Unload);
        assert_eq!(BufDelAction::Unload as i32, 2);
        assert_eq!(BufDelAction::Delete as i32, 3);
        assert_eq!(BufDelAction::Wipe as i32, 4);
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

    #[test]
    fn parse_winsize_args_validates_two_numbers_and_rejects_malformed() {
        assert_eq!(parse_winsize_args(b"80 24"), WinsizeOutcome::Resize(80, 24));
        assert_eq!(
            parse_winsize_args(b"100\t 40"),
            WinsizeOutcome::Resize(100, 40)
        );
        assert_eq!(parse_winsize_args(b"80 -5"), WinsizeOutcome::Resize(80, -5));
        assert_eq!(
            parse_winsize_args(b"80"),
            WinsizeOutcome::RequiresTwoNumbers
        );
        assert_eq!(
            parse_winsize_args(b"80   "),
            WinsizeOutcome::RequiresTwoNumbers
        );
        assert_eq!(
            parse_winsize_args(b"80 24 extra"),
            WinsizeOutcome::RequiresTwoNumbers
        );
        assert_eq!(parse_winsize_args(b"abc"), WinsizeOutcome::InvalidArg);
        assert_eq!(parse_winsize_args(b""), WinsizeOutcome::InvalidArg);
    }

    #[test]
    fn resolve_tab_argument_handles_absolute_relative_special_and_ranges() {
        let base = TabArgContext {
            zero: false,
            is_tabnext_wrap: false,
            addr_count: 0,
            line2: 0,
            cmdline_prefix: None,
            last_tab: 5,
            cur_tab: 2,
        };
        assert_eq!(
            resolve_tab_argument(b"$", base, || None),
            TabArgOutcome::Ok(5)
        );
        assert_eq!(
            resolve_tab_argument(b"#", base, || Some(4)),
            TabArgOutcome::Ok(4)
        );
        assert_eq!(
            resolve_tab_argument(b"#", base, || None),
            TabArgOutcome::Err {
                kind: NavErrMsg::InvalidValue,
                number: 0,
            }
        );
        let zero_ctx = TabArgContext { zero: true, ..base };
        assert_eq!(
            resolve_tab_argument(b"+", zero_ctx, || None),
            TabArgOutcome::Ok(3)
        );
        assert_eq!(
            resolve_tab_argument(b"-", zero_ctx, || None),
            TabArgOutcome::Ok(1)
        );
        assert_eq!(
            resolve_tab_argument(b"-2", zero_ctx, || None),
            TabArgOutcome::Err {
                kind: NavErrMsg::InvalidArg,
                number: -1,
            }
        );
        assert_eq!(
            resolve_tab_argument(
                b"",
                TabArgContext {
                    addr_count: 1,
                    ..base
                },
                || None
            ),
            TabArgOutcome::Err {
                kind: NavErrMsg::InvalidRange,
                number: 0,
            }
        );
        assert_eq!(
            resolve_tab_argument(
                b"",
                TabArgContext {
                    addr_count: 1,
                    line2: 2,
                    cmdline_prefix: Some(b"-"),
                    ..zero_ctx
                },
                || None,
            ),
            TabArgOutcome::Ok(1)
        );
        assert_eq!(
            resolve_tab_argument(
                b"",
                TabArgContext {
                    is_tabnext_wrap: true,
                    last_tab: 3,
                    cur_tab: 3,
                    ..base
                },
                || None,
            ),
            TabArgOutcome::Ok(1)
        );
    }

    #[test]
    fn format_invalid_arg_msg_formats_and_rejects_interior_nul() {
        assert_eq!(
            format_invalid_arg_msg(b"abc").as_deref(),
            Some(c"E475: Invalid argument: abc")
        );
        assert_eq!(
            format_invalid_arg_msg(b"").as_deref(),
            Some(c"E475: Invalid argument: ")
        );
        assert!(format_invalid_arg_msg(b"a\0b").is_none());
    }

    #[test]
    fn parse_tab_prev_arg_requires_positive_unsigned_decimal() {
        assert_eq!(parse_tab_prev_arg(b"3"), Some(3));
        assert_eq!(parse_tab_prev_arg(b"0"), None);
        assert_eq!(parse_tab_prev_arg(b"+2"), None);
        assert_eq!(parse_tab_prev_arg(b"-2"), None);
        assert_eq!(parse_tab_prev_arg(b"2x"), None);
        assert_eq!(parse_tab_prev_arg(b""), None);
    }

    #[test]
    fn plan_tabnext_action_dispatches_first_last_prev_and_generic() {
        let ids = TabNextCmdIds {
            tabfirst: 7,
            tabrewind: 8,
            tablast: 9,
            tabprevious: 10,
            tabnext_prev: 11,
        };
        assert_eq!(
            plan_tabnext_action(7, ids, None, 0, 0),
            TabNextAction::Goto(1)
        );
        assert_eq!(
            plan_tabnext_action(8, ids, Some(b"ignored"), 0, 0),
            TabNextAction::Goto(1)
        );
        assert_eq!(
            plan_tabnext_action(9, ids, None, 0, 0),
            TabNextAction::Goto(9999)
        );
        assert_eq!(
            plan_tabnext_action(10, ids, Some(b"3"), 0, 0),
            TabNextAction::Goto(-3)
        );
        assert_eq!(
            plan_tabnext_action(10, ids, Some(b"bad"), 0, 0),
            TabNextAction::Err(NavErrMsg::InvalidArg)
        );
        assert_eq!(
            plan_tabnext_action(11, ids, Some(b""), 0, 0),
            TabNextAction::Goto(-1)
        );
        assert_eq!(
            plan_tabnext_action(11, ids, None, 1, 0),
            TabNextAction::Err(NavErrMsg::InvalidRange)
        );
        assert_eq!(
            plan_tabnext_action(11, ids, None, 1, 4),
            TabNextAction::Goto(-4)
        );
        assert_eq!(
            plan_tabnext_action(99, ids, Some(b"2"), 0, 0),
            TabNextAction::ResolveTabArg
        );
    }
}
