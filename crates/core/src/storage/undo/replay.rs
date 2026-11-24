//! Undo/redo traversal keeps branch selection and forgetting in Rust.
use super::{retired, *};
/// # Safety
/// Current buffer is loaded; apply/warning callbacks may change current buffer and undo links.
pub unsafe fn undo_do(count: i32, quiet: bool, event: bool) {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let s = &*u.save;
        if !reovim_undo_allowed(current(u), u) {
            return;
        }
        retired::u_newcount = 0;
        retired::u_oldcount = if (*state(current(u), u)).flags & 1 != 0 {
            -1
        } else {
            0
        };
        retired::msg_ext_set_kind(c"undo".as_ptr().cast());
        let mut left = count;
        while left != 0 {
            left = left.wrapping_sub(1);
            (s.warning)(current(u), 0);
            let b = current(u);
            if *s.undo_undoes {
                let current_header = *field::<*mut Header>(b, u.current);
                if current_header.is_null() {
                    *field::<*mut Header>(b, u.current) = *field::<*mut Header>(b, u.newest);
                } else if reovim_undo_level(b, u) > 0 {
                    *field::<*mut Header>(b, u.current) = (*current_header).next.pointer;
                }
                if *field::<i32>(b, u.count) == 0 || (*field::<*mut Header>(b, u.current)).is_null()
                {
                    *field::<*mut Header>(b, u.current) = *field::<*mut Header>(b, u.oldest);
                    (u.beep)();
                    if left == count - 1 {
                        retired::reovim_undo_native_replay_message(0);
                        return;
                    }
                    break;
                }
                super::apply::undo_apply(true, event);
            } else {
                if (*field::<*mut Header>(b, u.current)).is_null() || reovim_undo_level(b, u) <= 0 {
                    (u.beep)();
                    if left == count - 1 {
                        retired::reovim_undo_native_replay_message(1);
                        return;
                    }
                    break;
                }
                super::apply::undo_apply(false, event);
                let b = current(u);
                let header = *field::<*mut Header>(b, u.current);
                if (*header).previous.pointer.is_null() {
                    *field::<*mut Header>(b, u.newest) = header;
                }
                *field::<*mut Header>(b, u.current) = (*header).previous.pointer;
            }
        }
        super::report::undo_end(*s.undo_undoes, false, quiet);
    }
}
/// # Safety
/// Count is a valid undo/redo request; live cpoptions string controls vi undo toggling.
pub unsafe fn undo_command(mut count: i32, redo: bool) {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let flag = (*u.save).undo_undoes;
        if !redo && !*field::<bool>(current(u), u.synced) {
            reovim_undo_sync(true, u);
            count = 1;
        }
        let vi = CStr::from_ptr(
            (*(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>()).cast(),
        )
        .to_bytes()
        .contains(&b'u');
        if redo {
            if !vi {
                *flag = false;
            }
        } else {
            *flag = if vi { !*flag } else { true };
        }
        undo_do(count, false, true);
    }
}
/// # Safety
/// Current undo tree obeys ownership links; forgotten branch is freed with Native allocation.
pub unsafe fn undo_forget(mut count: i32, event: bool) -> bool {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let s = &*u.save;
        if !*field::<bool>(current(u), u.synced) {
            reovim_undo_sync(true, u);
            count = 1;
        }
        *s.undo_undoes = true;
        undo_do(count, true, event);
        let b = current(u);
        let forget = *field::<*mut Header>(b, u.current);
        if forget.is_null() {
            return false;
        }
        *field::<*mut Header>(b, u.newest) = (*forget).next.pointer;
        *field::<*mut Header>(b, u.current) = (*forget).alternate.pointer;
        let current_header = *field::<*mut Header>(b, u.current);
        if !current_header.is_null() {
            (*forget).alternate.pointer = ptr::null_mut();
            (*current_header).alternate_previous.pointer = (*forget).alternate_previous.pointer;
            *field::<i32>(b, s.sequence_current) = if (*current_header).next.pointer.is_null() {
                0
            } else {
                (*(*current_header).next.pointer).sequence
            };
        } else if !(*field::<*mut Header>(b, u.newest)).is_null() {
            *field::<i32>(b, s.sequence_current) = (*(*field::<*mut Header>(b, u.newest))).sequence;
        }
        if !(*forget).alternate_previous.pointer.is_null() {
            (*(*forget).alternate_previous.pointer).alternate.pointer = current_header;
        }
        if !(*field::<*mut Header>(b, u.newest)).is_null() {
            (*(*field::<*mut Header>(b, u.newest))).previous.pointer = current_header;
        }
        if *field::<i32>(b, s.sequence_last) == (*forget).sequence {
            *field::<i32>(b, s.sequence_last) -= 1;
        }
        reovim_undo_free_branch(b, forget, ptr::null_mut(), u);
        true
    }
}
/// # Safety
/// Current buffer has initialized undo state; Native error reporting is allowed.
pub unsafe fn undo_join() {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let b = current(u);
        if (*field::<*mut Header>(b, u.newest)).is_null() {
            return;
        }
        if !(*field::<*mut Header>(b, u.current)).is_null() {
            retired::reovim_undo_native_replay_message(2);
            return;
        }
        if !*field::<bool>(b, u.synced) || reovim_undo_level(b, u) < 0 {
            return;
        }
        *field::<bool>(b, u.synced) = false;
    }
}
