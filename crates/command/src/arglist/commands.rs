//! Ex commands that select, display and edit argument-list entries.
use super::edit::{ArglistAction, reovim_arglist_edit};
use super::{ArgList, Entry, Host, current_list, entry_name, retired, with_current_list};
use crate::allocation::{reovim_xfree, reovim_xstrdup};
use crate::command::{
    buffer_commands::reovim_cmd_check_changed, file_edit::reovim_do_ecmd, ranges::Exarg,
};
use crate::value::window::{
    reovim_buf_hide, reovim_check_can_set_curbuf_forceit, reovim_curbuf_reusable, reovim_maketitle,
    reovim_otherfile_buf, reovim_win_split,
};
use core::ptr;
use reovim_state::typed_refs::{LiveBuffer, LiveExarg, LiveWindow, buf, exarg, win};

const CMD_ARGS: i32 = 7;
const CMD_ARGDO: i32 = 10;
const CMD_ARGGLOBAL: i32 = 13;
const CMD_ARGLOCAL: i32 = 14;
const CMD_SNEXT: i32 = 414;

#[inline]
fn cur_arg_idx() -> i32 {
    crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::ARG_INDEX))
}

#[inline]
fn set_cur_arg_idx(idx: i32) {
    if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
        w.write(win::ARG_INDEX, idx);
    }
}

#[inline]
fn current_list_len() -> i32 {
    with_current_list(ArgList::len).unwrap_or(0)
}

#[inline]
fn reset_window_bind_flags() {
    if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
        w.write(win::SCROLLBIND, 0);
        w.write(win::CURSORBIND, 0);
    }
}

#[inline]
fn set_curwin_alist(list: *mut ArgList) {
    if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
        w.write(win::ALIST, list.cast());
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
    mlflags: i32,
    has_full_name: bool,
    reusable: bool,
) -> bool {
    cur_idx == 0 && (mlflags & 1 != 0) && (!has_full_name || reusable)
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
    if current_list_len() <= 0 {
        return;
    }
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_gotocmdline(true);
    let items: Vec<*mut u8> =
        with_current_list(|list| list.view().iter().map(entry_name).collect::<Vec<*mut u8>>())
            .unwrap_or_default();
    retired::list_in_columns(&items, cur_arg_idx());
}

pub(crate) fn reovim_arglist_argfile(e: *mut Exarg, arg: i32) {
    let h = retired::state_host();
    let saved = cur_arg_idx();
    let total = current_list_len();
    if let Some(err) = argfile_range_error(total, arg) {
        retired::command_error(err);
        return;
    }
    let entry_buf_num = with_current_list(|l| l.get(arg).map(Entry::buf_number))
        .flatten()
        .unwrap_or(0);
    let cur_buf = crate::value::window::host::curbuf_live();
    let cur_buf_num = cur_buf.map_or(0, |b| b.read(buf::NUMBER));
    let cur_buf_ptr = cur_buf.map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    let tab_mod = crate::value::window::host::tab_modifier_val();
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer and window/arglist globals are live.
    unsafe {
        let Some(ex) = LiveExarg::from_raw(e.cast()) else {
            return;
        };
        let split = ex.read_cstr_bytes(exarg::COMMAND_NAME).first() == Some(&b's');
        let forceit = ex.read(exarg::COMMAND_FORCE);
        let is_argdo = ex.read(exarg::COMMAND_ID) == CMD_ARGDO;
        if !split && entry_buf_num != cur_buf_num && !reovim_check_can_set_curbuf_forceit(forceit) {
            return;
        }
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        if split || tab_mod != 0 {
            if reovim_win_split(0, 0) == 0 {
                return;
            }
            reset_window_bind_flags();
        } else {
            let mut other = true;
            if reovim_buf_hide(cur_buf_ptr) {
                let raw_name = with_current_list(|l| l.get(arg).map(entry_name))
                    .flatten()
                    .unwrap_or(ptr::null_mut());
                let p = crate::paths::native::fix_name(raw_name);
                other = reovim_otherfile_buf(cur_buf_ptr, p, ptr::null_mut(), false);
                reovim_xfree(p.cast());
            }
            if (!reovim_buf_hide(cur_buf_ptr) || !other)
                && reovim_cmd_check_changed(
                    cur_buf_ptr,
                    argfile_check_changed_flags(other, forceit),
                )
            {
                return;
            }
        }
        set_cur_arg_idx(arg);
        if should_set_arg_had_last(arg, current_list_len(), current_list(h) == h.global) {
            reovim_base::editor_globals::set_arg_had_last(true);
        }
        let win = crate::value::window::host::curwin_live();
        let win_ptr = win.map_or(ptr::null_mut(), LiveWindow::as_ptr);
        let win_buf = win
            .and_then(LiveWindow::buffer)
            .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
        let name = with_current_list(|l| l.get(cur_arg_idx()).map(entry_name))
            .flatten()
            .unwrap_or(ptr::null_mut());
        let flags = argfile_ecmd_flags(reovim_buf_hide(win_buf), forceit);
        if reovim_do_ecmd(0, name, ptr::null_mut(), e, -1, flags, win_ptr) == 0 {
            set_cur_arg_idx(saved);
        } else if !is_argdo {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark(i32::from(b'\''));
        }
    }
}

pub(super) fn reovim_arglist_previous(e: *mut Exarg) {
    let cur_idx = cur_arg_idx();
    let len = current_list_len();
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer for `:previous`.
    let Some(line2) = unsafe { LiveExarg::from_raw(e.cast()) }.map(|ex| ex.read(exarg::LAST_LINE))
    else {
        return;
    };
    let target = previous_target(cur_idx, line2, len);
    reovim_arglist_argfile(e, target);
}

pub(super) fn reovim_arglist_rewind(e: *mut Exarg) {
    reovim_arglist_argfile(e, 0);
}

pub(super) fn reovim_arglist_last(e: *mut Exarg) {
    let last = current_list_len() - 1;
    reovim_arglist_argfile(e, last);
}

pub(super) fn reovim_arglist_argument(e: *mut Exarg) {
    let cur_idx = cur_arg_idx();
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer for `:argument`.
    let Some((addr_count, line2)) = unsafe { LiveExarg::from_raw(e.cast()) }
        .map(|ex| (ex.read(exarg::ADDRESS_COUNT), ex.read(exarg::LAST_LINE)))
    else {
        return;
    };
    let target = argument_target(addr_count, line2, cur_idx);
    reovim_arglist_argfile(e, target);
}

pub(super) fn reovim_arglist_next(e: *mut Exarg) {
    let h = retired::state_host();
    let cur_idx = cur_arg_idx();
    let cur_buf =
        crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer and `cur_buf` is null or live.
    let Some((line2, arg_ptr, has_arg)) = (unsafe {
        LiveExarg::from_raw(e.cast()).and_then(|ex| {
            let flags = next_check_flags(ex.read(exarg::COMMAND_FORCE));
            if !reovim_buf_hide(cur_buf)
                && ex.read(exarg::COMMAND_ID) != CMD_SNEXT
                && reovim_cmd_check_changed(cur_buf, flags)
            {
                return None;
            }
            Some((
                ex.read(exarg::LAST_LINE),
                ex.read(exarg::ARGUMENT),
                !ex.read_cstr_bytes(exarg::ARGUMENT).is_empty(),
            ))
        })
    }) else {
        return;
    };
    let target = if has_arg {
        if reovim_arglist_edit(arg_ptr, ArglistAction::Set, 0, true, h) == 0 {
            return;
        }
        0
    } else {
        cur_idx + line2
    };
    reovim_arglist_argfile(e, target);
}

pub(super) fn reovim_arglist_args(e: *mut Exarg) {
    let h = retired::state_host();
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer for `:args`/`:arglocal`/`:argglobal`.
    let Some((cmdidx, has_arg)) = unsafe { LiveExarg::from_raw(e.cast()) }.map(|ex| {
        (
            ex.read(exarg::COMMAND_ID),
            !ex.read_cstr_bytes(exarg::ARGUMENT).is_empty(),
        )
    }) else {
        return;
    };
    if cmdidx != CMD_ARGS {
        if super::reovim_arglist_check_locked(h) == 0 {
            return;
        }
        retired::alist_unlink(current_list(h));
        if cmdidx == CMD_ARGGLOBAL {
            set_curwin_alist(h.global);
        } else {
            super::reovim_arglist_new(h);
        }
    }
    if has_arg {
        if super::reovim_arglist_check_locked(h) != 0 {
            reovim_arglist_next(e);
        }
        return;
    }
    if cmdidx == CMD_ARGS {
        display_current_args();
    } else if cmdidx == CMD_ARGLOCAL {
        let dest = current_list(h);
        if dest.is_null() || h.global.is_null() {
            return;
        }
        // SAFETY: `dest` and `h.global` are live, distinct `ArgList` pointers on the main thread.
        unsafe {
            let src = &*h.global;
            let dst = &mut *dest;
            crate::garray::grow(&raw mut dst.entries, src.len());
            for item in src.view() {
                if !item.name_ptr().is_null() {
                    let dup = reovim_xstrdup(item.name_ptr());
                    dst.view_mut().push_slot(Entry::new(dup, item.buf_number()));
                }
            }
        }
    }
}

fn after(ex: LiveExarg<'_>) -> i32 {
    if ex.read(exarg::ADDRESS_COUNT) > 0 {
        ex.read(exarg::LAST_LINE)
    } else {
        cur_arg_idx() + 1
    }
}

pub(super) fn reovim_arglist_argedit(e: *mut Exarg) {
    let h = retired::state_host();
    let cur_idx = cur_arg_idx();
    let (mlflags, has_full_name) = crate::value::window::host::curbuf_live()
        .map_or((0, false), |b| {
            (b.read(buf::MLFLAGS), !b.read(buf::FULL_NAME).is_null())
        });
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer for `:argedit`.
    let Some((mut target, reusable)) = (unsafe {
        LiveExarg::from_raw(e.cast()).and_then(|ex| {
            let target = after(ex);
            let reusable = reovim_curbuf_reusable();
            if reovim_arglist_edit(
                ex.read(exarg::ARGUMENT),
                ArglistAction::Add,
                target,
                true,
                h,
            ) == 0
            {
                return None;
            }
            reovim_maketitle();
            Some((target, reusable))
        })
    }) else {
        return;
    };
    if argedit_reuse_slot(cur_idx, mlflags, has_full_name, reusable) {
        target = 0;
    }
    if target < current_list_len() {
        reovim_arglist_argfile(e, target);
    }
}

pub(super) fn reovim_arglist_argadd(e: *mut Exarg) {
    let h = retired::state_host();
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer for `:argadd`.
    unsafe {
        let Some(ex) = LiveExarg::from_raw(e.cast()) else {
            return;
        };
        reovim_arglist_edit(
            ex.read(exarg::ARGUMENT),
            ArglistAction::Add,
            after(ex),
            false,
            h,
        );
        reovim_maketitle();
    }
}

pub(super) fn reovim_arglist_argdelete(e: *mut Exarg) {
    let h = retired::state_host();
    if super::reovim_arglist_check_locked(h) == 0 {
        return;
    }
    // SAFETY: `e` is null or a valid main-thread `Exarg` pointer for `:argdelete`.
    let Some((addr_count, line1, line2, arg_ptr, arg_empty)) = (unsafe {
        LiveExarg::from_raw(e.cast()).map(|ex| {
            (
                ex.read(exarg::ADDRESS_COUNT),
                (*e).line1,
                ex.read(exarg::LAST_LINE),
                ex.read(exarg::ARGUMENT),
                ex.read_cstr_bytes(exarg::ARGUMENT).is_empty(),
            )
        })
    }) else {
        return;
    };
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
                super::index::delete_range(first, end, h);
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
        reovim_arglist_edit(arg_ptr, ArglistAction::Delete, 0, false, h);
    }
    // SAFETY: Main-thread window/buffer state is initialized for title update.
    unsafe { reovim_maketitle() };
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
        assert!(argedit_reuse_slot(0, 1, false, false));
        assert!(argedit_reuse_slot(0, 1, true, true));
        assert!(!argedit_reuse_slot(1, 1, false, true));
        assert!(!argedit_reuse_slot(0, 0, false, true));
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
