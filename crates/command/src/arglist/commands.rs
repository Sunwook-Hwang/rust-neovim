//! Ex commands that select, display and edit argument-list entries.
use super::edit::{ArglistAction, reovim_arglist_edit};
use super::{current_args, may_change, retired};
use crate::command::{buffer_commands::reovim_cmd_check_changed, file_edit::reovim_do_ecmd};
use crate::value::window::{
    frame::buf_hide, host, reovim_check_can_set_curbuf_forceit, reovim_otherfile_buf,
    reovim_win_split,
};
use core::ffi::CStr;
use core::ptr;
use reovim_base::arglist::{Args, Argument};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, buf, win};

const CMD_ARGS: i32 = 7;
const CMD_ARGDO: i32 = 10;
const CMD_ARGGLOBAL: i32 = 13;
const CMD_ARGLOCAL: i32 = 14;
const CMD_SNEXT: i32 = 414;

#[inline]
fn cur_arg_idx() -> i32 {
    host::curwin_live().map_or(0, |w| w.read(win::ARG_INDEX))
}

#[inline]
fn set_cur_arg_idx(idx: i32) {
    if let Some(mut w) = host::curwin_live_mut() {
        w.write(win::ARG_INDEX, idx);
    }
}

#[inline]
fn current_list_len() -> i32 {
    host::curwin_live().map_or(0, LiveWindow::arg_count)
}

#[inline]
fn reset_window_bind_flags() {
    if let Some(mut w) = host::curwin_live_mut() {
        w.write(win::SCROLLBIND, 0);
        w.write(win::CURSORBIND, 0);
    }
}

/// Pure Safe Rust error-code classifier when an arglist index is out of range.
#[inline]
pub(super) fn argfile_range_error(count: i32, arg: i32) -> Option<i32> {
    if (0..count).contains(&arg) {
        None
    } else if count <= 1 {
        Some(0)
    } else if arg < 0 {
        Some(1)
    } else {
        Some(2)
    }
}

/// Pure Safe Rust arglist index update after deleting 1-based range `line1..=line2`.
#[inline]
pub(super) fn adjust_index_after_delete(
    cur_idx: i32,
    line1: i32,
    line2: i32,
    new_count: i32,
) -> i32 {
    let n = line2 - line1 + 1;
    let next = if cur_idx >= line2 {
        cur_idx - n
    } else if cur_idx > line1 {
        line1
    } else {
        cur_idx
    };
    if new_count == 0 {
        0
    } else if next >= new_count {
        new_count - 1
    } else {
        next
    }
}

#[inline]
const fn previous_target(cur_idx: i32, line2: i32, count: i32) -> i32 {
    let target = cur_idx - line2;
    if target >= count { count - 1 } else { target }
}

#[inline]
const fn argument_target(addr_count: i32, line2: i32, cur_idx: i32) -> i32 {
    if addr_count > 0 { line2 - 1 } else { cur_idx }
}

#[inline]
const fn next_check_flags(forceit: i32) -> i32 {
    1 | 16 | if forceit != 0 { 4 } else { 0 }
}

#[inline]
const fn argfile_check_changed_flags(other: bool, forceit: i32) -> i32 {
    1 | 16 | if other { 0 } else { 2 } | if forceit != 0 { 4 } else { 0 }
}

#[inline]
const fn argfile_ecmd_flags(buf_hide: bool, forceit: i32) -> i32 {
    (if buf_hide { 1 } else { 0 }) | if forceit != 0 { 8 } else { 0 }
}

#[inline]
const fn should_set_arg_had_last(arg: i32, count: i32, is_global: bool) -> bool {
    arg == count - 1 && is_global
}

#[inline]
const fn argedit_reuse_slot(
    cur_idx: i32,
    no_lines: bool,
    has_full_name: bool,
    reusable: bool,
) -> bool {
    cur_idx == 0 && no_lines && (!has_full_name || reusable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeletePlan {
    Range {
        first: i32,
        end: i32,
        line1: i32,
        line2: i32,
    },
    Error(i32),
    Noop,
}

fn resolve_delete_plan(
    addr_count: i32,
    cur_idx: i32,
    count: i32,
    mut line1: i32,
    mut line2: i32,
    arg_empty: bool,
) -> DeletePlan {
    if addr_count == 0 {
        if cur_idx >= count {
            return DeletePlan::Error(3);
        }
        line1 = cur_idx + 1;
        line2 = line1;
    } else if line2 > count {
        line2 = count;
    }
    let n = line2 - line1 + 1;
    if !arg_empty {
        DeletePlan::Error(4)
    } else if n <= 0 {
        if line1 != 1 || line2 != 0 {
            DeletePlan::Error(5)
        } else {
            DeletePlan::Noop
        }
    } else {
        DeletePlan::Range {
            first: line1 - 1,
            end: line2,
            line1,
            line2,
        }
    }
}

fn display_current_args() {
    let Some(args) = current_args().filter(|args| !args.is_empty()) else {
        return;
    };
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_gotocmdline(true);
    let arguments = args.arguments();
    let names: Vec<&CStr> = arguments.iter().map(Argument::shown_name).collect();
    crate::upcalls_l4_eval::reovim_upcall_l4e_list_in_columns(&names, cur_arg_idx());
}

/// Whether `buffer` shows another file than the argument at `arg`.
fn is_other_file(buffer: LiveBuffer<'_>, arg: i32) -> bool {
    let name = current_args()
        .and_then(|args| args.at(arg, |argument| argument.shown_name().to_owned()))
        .unwrap_or_default();
    let name = crate::paths::native::fix_name_text(&name);
    // SAFETY: the buffer is live, and the name ends with a NUL and is only read.
    unsafe {
        reovim_otherfile_buf(
            buffer.as_ptr(),
            name.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            false,
        )
    }
}

pub(crate) fn reovim_arglist_argfile(e: &mut ExCommand<'_>, arg: i32) {
    let saved = cur_arg_idx();
    if let Some(err) = argfile_range_error(current_list_len(), arg) {
        retired::command_error(err);
        return;
    }
    let Some(buffer) = host::curbuf_live() else {
        return;
    };
    let split = e.cmd().first() == Some(&b's');
    let forceit = e.forceit;
    let number = current_args().and_then(|args| args.at(arg, Argument::number));
    if !split && number != Some(buffer.number()) && !reovim_check_can_set_curbuf_forceit(forceit) {
        return;
    }
    crate::upcalls_edit::reovim_upcall_l5e_m_setpcmark();
    if split || host::tab_modifier_val() != 0 {
        if reovim_win_split(0, 0) == 0 {
            return;
        }
        reset_window_bind_flags();
    } else {
        let hide = buf_hide(Some(buffer));
        let other = !hide || is_other_file(buffer, arg);
        // SAFETY: the current buffer is live.
        if (!hide || !other)
            && unsafe {
                reovim_cmd_check_changed(
                    buffer.as_ptr(),
                    argfile_check_changed_flags(other, forceit),
                )
            }
        {
            return;
        }
    }
    set_cur_arg_idx(arg);
    let args = current_args();
    let is_global = args.as_ref().is_some_and(Args::is_global);
    if should_set_arg_had_last(arg, current_list_len(), is_global) {
        reovim_base::editor_globals::set_arg_had_last(true);
    }
    let window = host::curwin_live();
    let flags = argfile_ecmd_flags(buf_hide(window.and_then(LiveWindow::buffer)), forceit);
    let name = args.and_then(|args| args.shown_name(cur_arg_idx()));
    // SAFETY: the name is this function's own, and the command record and the window are live.
    let edited = unsafe {
        reovim_do_ecmd(
            0,
            name.as_deref()
                .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast()),
            ptr::null_mut(),
            e.as_mut_ptr(),
            -1,
            flags,
            window.map_or(ptr::null_mut(), LiveWindow::as_ptr),
        )
    };
    if edited == 0 {
        set_cur_arg_idx(saved);
    } else if e.cmdidx != CMD_ARGDO {
        crate::upcalls_edit::reovim_upcall_l5e_m_setmark(i32::from(b'\''));
    }
}

pub(crate) fn reovim_arglist_previous(e: &mut ExCommand<'_>) {
    let cur_idx = cur_arg_idx();
    let len = current_list_len();
    let target = previous_target(cur_idx, e.line2, len);
    reovim_arglist_argfile(e, target);
}

pub(crate) fn reovim_arglist_rewind(e: &mut ExCommand<'_>) {
    reovim_arglist_argfile(e, 0);
}

pub(crate) fn reovim_arglist_last(e: &mut ExCommand<'_>) {
    let last = current_list_len() - 1;
    reovim_arglist_argfile(e, last);
}

pub(crate) fn reovim_arglist_argument(e: &mut ExCommand<'_>) {
    let cur_idx = cur_arg_idx();
    let target = argument_target(e.addr_count, e.line2, cur_idx);
    reovim_arglist_argfile(e, target);
}

pub(crate) fn reovim_arglist_next(e: &mut ExCommand<'_>) {
    let cur_idx = cur_arg_idx();
    let buffer = host::curbuf_live();
    // SAFETY: the current buffer is live.
    let blocked = !buf_hide(buffer)
        && e.cmdidx != CMD_SNEXT
        && buffer.is_some_and(|buffer| unsafe {
            reovim_cmd_check_changed(buffer.as_ptr(), next_check_flags(e.forceit))
        });
    if blocked {
        return;
    }
    let target = if !e.arg().is_empty() {
        if !reovim_arglist_edit(e.arg_cstr(), ArglistAction::Set, 0, true) {
            return;
        }
        0
    } else {
        cur_idx + e.line2
    };
    reovim_arglist_argfile(e, target);
}

/// Gives the current window the global list or a new one of its own.
fn switch_list(to_global: bool) {
    let Some(mut window) = host::curwin_live_mut() else {
        return;
    };
    if let Some(args) = window.as_ref().args() {
        retired::unlink(&args);
    }
    let args = if to_global {
        Args::global()
    } else {
        Args::new_local()
    };
    window.set_args(&args);
}

pub(crate) fn reovim_arglist_args(e: &mut ExCommand<'_>) {
    let cmdidx = e.cmdidx;
    let has_arg = !e.arg().is_empty();
    if cmdidx != CMD_ARGS {
        if !may_change() {
            return;
        }
        switch_list(cmdidx == CMD_ARGGLOBAL);
    }
    if has_arg {
        if may_change() {
            reovim_arglist_next(e);
        }
    } else if cmdidx == CMD_ARGS {
        display_current_args();
    } else if cmdidx == CMD_ARGLOCAL
        && let Some(args) = current_args()
    {
        for argument in Args::global().arguments().iter() {
            args.push(argument.clone());
        }
    }
}

fn after(ex: &ExCommand<'_>) -> i32 {
    if ex.addr_count > 0 {
        ex.line2
    } else {
        cur_arg_idx() + 1
    }
}

pub(crate) fn reovim_arglist_argedit(e: &mut ExCommand<'_>) {
    let cur_idx = cur_arg_idx();
    let (no_lines, has_full_name) = host::curbuf_live().map_or((false, false), |b| {
        (b.has_no_lines(), !b.read(buf::FULL_NAME).is_null())
    });
    let mut target = after(e);
    let reusable = crate::value::window::frame::curbuf_reusable();
    if !reovim_arglist_edit(e.arg_cstr(), ArglistAction::Add, target, true) {
        return;
    }
    update_title();
    if argedit_reuse_slot(cur_idx, no_lines, has_full_name, reusable) {
        target = 0;
    }
    if target < current_list_len() {
        reovim_arglist_argfile(e, target);
    }
}

pub(crate) fn reovim_arglist_argadd(e: &mut ExCommand<'_>) {
    reovim_arglist_edit(e.arg_cstr(), ArglistAction::Add, after(e), false);
    update_title();
}

fn update_title() {
    crate::value::window::frame::maketitle();
}

pub(crate) fn reovim_arglist_argdelete(e: &mut ExCommand<'_>) {
    if !may_change() {
        return;
    }
    let (addr_count, line1, line2) = (e.addr_count, e.line1, e.line2);
    let arg_empty = e.arg().is_empty();
    if addr_count > 0 || arg_empty {
        match resolve_delete_plan(
            addr_count,
            cur_arg_idx(),
            current_list_len(),
            line1,
            line2,
            arg_empty,
        ) {
            DeletePlan::Error(code) => {
                retired::command_error(code);
                return;
            }
            DeletePlan::Noop => {}
            DeletePlan::Range {
                first,
                end,
                line1: new_line1,
                line2: new_line2,
            } => {
                if let Some(args) = current_args() {
                    args.remove(first as usize..end as usize);
                }
                let next_idx = adjust_index_after_delete(
                    cur_arg_idx(),
                    new_line1,
                    new_line2,
                    current_list_len(),
                );
                set_cur_arg_idx(next_idx);
            }
        }
    } else {
        reovim_arglist_edit(e.arg_cstr(), ArglistAction::Delete, 0, false);
    }
    update_title();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argfile_range_error_classifies_bounds() {
        assert_eq!(argfile_range_error(3, 0), None);
        assert_eq!(argfile_range_error(3, 2), None);
        assert_eq!(argfile_range_error(0, 0), Some(0));
        assert_eq!(argfile_range_error(1, -1), Some(0));
        assert_eq!(argfile_range_error(1, 1), Some(0));
        assert_eq!(argfile_range_error(2, -1), Some(1));
        assert_eq!(argfile_range_error(2, 2), Some(2));
    }

    #[test]
    fn adjust_index_after_delete_updates_and_clamps() {
        assert_eq!(adjust_index_after_delete(0, 2, 3, 2), 0);
        assert_eq!(adjust_index_after_delete(2, 1, 3, 2), 1);
        assert_eq!(adjust_index_after_delete(4, 2, 3, 3), 2);
        assert_eq!(adjust_index_after_delete(2, 1, 2, 1), 0);
        assert_eq!(adjust_index_after_delete(1, 1, 3, 0), 0);
    }

    #[test]
    fn navigation_and_flag_helpers() {
        assert_eq!(previous_target(2, 1, 5), 1);
        assert_eq!(previous_target(5, 0, 5), 4);
        assert_eq!(argument_target(0, 99, 3), 3);
        assert_eq!(argument_target(1, 4, 3), 3);
        assert_eq!(next_check_flags(0), 17);
        assert_eq!(next_check_flags(1), 21);
        assert_eq!(argfile_check_changed_flags(true, 0), 17);
        assert_eq!(argfile_check_changed_flags(false, 1), 23);
        assert_eq!(argfile_ecmd_flags(false, 0), 0);
        assert_eq!(argfile_ecmd_flags(true, 1), 9);
        assert!(should_set_arg_had_last(2, 3, true));
        assert!(!should_set_arg_had_last(2, 3, false));
        assert!(!should_set_arg_had_last(1, 3, true));
        assert!(argedit_reuse_slot(0, true, false, false));
        assert!(argedit_reuse_slot(0, true, true, true));
        assert!(!argedit_reuse_slot(1, true, false, true));
        assert!(!argedit_reuse_slot(0, false, false, true));
    }

    #[test]
    fn resolve_delete_plan_handles_ranges_and_errors() {
        assert_eq!(
            resolve_delete_plan(0, 3, 3, 0, 0, true),
            DeletePlan::Error(3)
        );
        assert_eq!(
            resolve_delete_plan(0, 1, 3, 0, 0, true),
            DeletePlan::Range {
                first: 1,
                end: 2,
                line1: 2,
                line2: 2,
            }
        );
        assert_eq!(
            resolve_delete_plan(2, 0, 3, 2, 10, true),
            DeletePlan::Range {
                first: 1,
                end: 3,
                line1: 2,
                line2: 3,
            }
        );
        assert_eq!(
            resolve_delete_plan(1, 0, 3, 1, 1, false),
            DeletePlan::Error(4)
        );
        assert_eq!(resolve_delete_plan(1, 0, 3, 1, 0, true), DeletePlan::Noop);
        assert_eq!(
            resolve_delete_plan(1, 0, 3, 3, 1, true),
            DeletePlan::Error(5)
        );
    }
}
