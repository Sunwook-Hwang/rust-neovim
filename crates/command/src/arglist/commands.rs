//! Ex commands that select, display and edit argument-list entries.
use super::edit::{ArglistAction, reovim_arglist_edit};
use super::{Host, current_list, entry, list_of, retired};
use crate::allocation::{reovim_xfree, reovim_xstrdup};
use crate::command::{
    buffer_commands::reovim_cmd_check_changed, file_edit::reovim_do_ecmd, ranges::Exarg,
};
use crate::options::{field, load};
use crate::value::window::{
    reovim_buf_hide, reovim_check_can_set_curbuf_forceit, reovim_curbuf_reusable, reovim_maketitle,
    reovim_otherfile_buf, reovim_win_split,
};
use core::ptr;

const CMD_ARGS: i32 = 7;
const CMD_ARGDO: i32 = 10;
const CMD_ARGGLOBAL: i32 = 13;
const CMD_ARGLOCAL: i32 = 14;
const CMD_SNEXT: i32 = 414;
const MEMLINE_FLAGS: usize = 40;

fn index(_h: &Host) -> *mut i32 {
    // SAFETY: Editor main thread has a valid `curwin`.
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::ARG_INDEX)
    }
}
fn count(h: &Host) -> i32 {
    // SAFETY: Editor main thread has a valid current argument list.
    unsafe { (*current_list(h)).entries.len }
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

pub unsafe extern "C-unwind" fn reovim_arglist_argfile(e: *mut Exarg, arg: i32) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer and window/arglist globals are live.
    unsafe {
        let h = super::retired::state_host();
        let split = *(*e).cmd == b's';
        let saved = *index(h);
        if let Some(err) = argfile_range_error(count(h), arg) {
            super::retired::command_error(err);
            return;
        }
        if !split
            && (*entry(current_list(h), arg)).number
                != reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .read(reovim_state::typed_refs::buf::NUMBER)
            && !reovim_check_can_set_curbuf_forceit((*e).forceit)
        {
            return;
        }
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        if split || *crate::value::window::host::tab_modifier() != 0 {
            if reovim_win_split(0, 0) == 0 {
                return;
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::SCROLLBIND) = 0;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::CURSORBIND) = 0;
        } else {
            let mut other = true;
            if reovim_buf_hide(*crate::value::window::host::current_buf()) {
                let p = crate::paths::native::fix_name(retired::alist_name(entry(
                    current_list(h),
                    arg,
                )));
                other = reovim_otherfile_buf(
                    *crate::value::window::host::current_buf(),
                    p,
                    ptr::null_mut(),
                    false,
                );
                reovim_xfree(p.cast());
            }
            if (!reovim_buf_hide(*crate::value::window::host::current_buf()) || !other)
                && reovim_cmd_check_changed(
                    *crate::value::window::host::current_buf(),
                    1 | 16 | if other { 0 } else { 2 } | if (*e).forceit != 0 { 4 } else { 0 },
                )
            {
                return;
            }
        }
        *index(h) = arg;
        if arg == count(h) - 1 && current_list(h) == h.global {
            reovim_base::editor_globals::set_arg_had_last(true);
        }
        let win = *crate::value::window::host::current_win();
        let name = retired::alist_name(entry(current_list(h), *index(h)));
        let flags = i32::from(reovim_buf_hide(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast(),
        )) | if (*e).forceit != 0 { 8 } else { 0 };
        if reovim_do_ecmd(0, name, ptr::null_mut(), e, -1, flags, win) == 0 {
            *index(h) = saved;
        } else if (*e).cmdidx != CMD_ARGDO {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark(i32::from(b'\''));
        }
    }
}

pub(super) fn reovim_arglist_previous(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:previous`.
    unsafe {
        let h = super::retired::state_host();
        let target = *index(h) - (*e).line2;
        reovim_arglist_argfile(
            e,
            if target >= count(h) {
                count(h) - 1
            } else {
                target
            },
        );
    }
}
pub(super) fn reovim_arglist_rewind(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:rewind`.
    unsafe {
        reovim_arglist_argfile(e, 0);
    }
}
pub(super) fn reovim_arglist_last(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:last`.
    unsafe {
        reovim_arglist_argfile(e, count(super::retired::state_host()) - 1);
    }
}
pub(super) fn reovim_arglist_argument(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:argument`.
    unsafe {
        let target = if (*e).addr_count > 0 {
            (*e).line2 - 1
        } else {
            *index(super::retired::state_host())
        };
        reovim_arglist_argfile(e, target);
    }
}
pub(super) fn reovim_arglist_next(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:next`.
    unsafe {
        let h = super::retired::state_host();
        let flags = 1 | 16 | if (*e).forceit != 0 { 4 } else { 0 };
        if !reovim_buf_hide(*crate::value::window::host::current_buf())
            && (*e).cmdidx != CMD_SNEXT
            && reovim_cmd_check_changed(*crate::value::window::host::current_buf(), flags)
        {
            return;
        }
        let target = if *(*e).arg != 0 {
            if reovim_arglist_edit((*e).arg, ArglistAction::Set, 0, true, h) == 0 {
                return;
            }
            0
        } else {
            *index(h) + (*e).line2
        };
        reovim_arglist_argfile(e, target);
    }
}

pub(super) fn reovim_arglist_args(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:args`/`:arglocal`/`:argglobal`.
    unsafe {
        let h = super::retired::state_host();
        if (*e).cmdidx != CMD_ARGS {
            if super::reovim_arglist_check_locked(h) == 0 {
                return;
            }
            retired::alist_unlink(current_list(h));
            if (*e).cmdidx == CMD_ARGGLOBAL {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::ALIST)
                .cast() = h.global;
            } else {
                super::reovim_arglist_new(h);
            }
        }
        if *(*e).arg != 0 {
            if super::reovim_arglist_check_locked(h) != 0 {
                reovim_arglist_next(e);
            }
            return;
        }
        if (*e).cmdidx == CMD_ARGS {
            let len = count(h);
            if len <= 0 {
                return;
            }
            crate::completion::reovim_gotocmdline(true);
            let mut items: Vec<*mut u8> = (*current_list(h))
                .entries()
                .iter()
                .map(|item| retired::alist_name(item))
                .collect();
            super::retired::list_in_columns(items.as_mut_ptr(), items.len() as i32, *index(h));
        } else if (*e).cmdidx == CMD_ARGLOCAL {
            let dest = list_of(*crate::value::window::host::current_win(), h);
            crate::garray::grow(&raw mut (*dest).entries, (*h.global).entries.len);
            for i in 0..(*h.global).entries.len {
                let item = entry(h.global, i);
                if !(*item).name.is_null() {
                    let copy = entry(current_list(h), (*dest).entries.len);
                    (*copy).name = reovim_xstrdup((*item).name);
                    (*copy).number = (*item).number;
                    (*dest).entries.len += 1;
                }
            }
        }
    }
}

fn after(e: &Exarg, h: &Host) -> i32 {
    if e.addr_count > 0 {
        e.line2
    } else {
        // SAFETY: Editor main thread has a valid `curwin` arg index.
        unsafe { *index(h) + 1 }
    }
}
pub(super) fn reovim_arglist_argedit(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:argedit`.
    unsafe {
        let h = super::retired::state_host();
        let mut target = after(&*e, h);
        let reusable = reovim_curbuf_reusable();
        if reovim_arglist_edit((*e).arg, ArglistAction::Add, target, true, h) == 0 {
            return;
        }
        reovim_maketitle();
        if *index(h) == 0
            && load::<i32>(*crate::value::window::host::current_buf(), MEMLINE_FLAGS) & 1 != 0
            && (reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::FULL_NAME)
            .is_null()
                || reusable)
        {
            target = 0;
        }
        if target < count(h) {
            reovim_arglist_argfile(e, target);
        }
    }
}
pub(super) fn reovim_arglist_argadd(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:argadd`.
    unsafe {
        let h = super::retired::state_host();
        reovim_arglist_edit((*e).arg, ArglistAction::Add, after(&*e, h), false, h);
        reovim_maketitle();
    }
}
pub(super) fn reovim_arglist_argdelete(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:argdelete`.
    unsafe {
        let h = super::retired::state_host();
        if super::reovim_arglist_check_locked(h) == 0 {
            return;
        }
        if (*e).addr_count > 0 || *(*e).arg == 0 {
            if (*e).addr_count == 0 {
                if *index(h) >= count(h) {
                    super::retired::command_error(3);
                    return;
                }
                (*e).line1 = *index(h) + 1;
                (*e).line2 = (*e).line1;
            } else if (*e).line2 > count(h) {
                (*e).line2 = count(h);
            }
            let n = (*e).line2 - (*e).line1 + 1;
            if *(*e).arg != 0 {
                super::retired::command_error(4);
            } else if n <= 0 {
                if (*e).line1 != 1 || (*e).line2 != 0 {
                    super::retired::command_error(5);
                }
            } else {
                super::index::delete_range((*e).line1 - 1, (*e).line2, h);
                let i = index(h);
                *i = adjust_index_after_delete(*i, (*e).line1, (*e).line2, count(h));
            }
        } else {
            reovim_arglist_edit((*e).arg, ArglistAction::Delete, 0, false, h);
        }
        reovim_maketitle();
    }
}
