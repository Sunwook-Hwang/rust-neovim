//! Undo/redo traversal keeps branch selection and forgetting in Rust.
use super::*;
#[repr(C)]
pub struct ReplayHost {
    pub undo: *const UndoHost,
    pub cpo: *const *mut u8,
    pub new_count: *mut i32,
    pub old_count: *mut i32,
    pub kind: unsafe extern "C" fn(*const u8),
    pub message: unsafe extern "C-unwind" fn(i32),
    pub apply: *const super::apply::ApplyHost,
    pub report: *const super::report::ReportHost,
}
/// # Safety
/// Current buffer is loaded; apply/warning callbacks may change current buffer and undo links.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_do(
    count: i32,
    quiet: bool,
    event: bool,
    host: *const ReplayHost,
) {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        let s = &*u.save;
        if !reovim_undo_allowed(current(u), u) {
            return;
        }
        *h.new_count = 0;
        *h.old_count = if (*state(current(u), u)).flags & 1 != 0 {
            -1
        } else {
            0
        };
        (h.kind)(c"undo".as_ptr().cast());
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
                        (h.message)(0);
                        return;
                    }
                    break;
                }
                super::apply::reovim_undo_apply(true, event, h.apply);
            } else {
                if (*field::<*mut Header>(b, u.current)).is_null() || reovim_undo_level(b, u) <= 0 {
                    (u.beep)();
                    if left == count - 1 {
                        (h.message)(1);
                        return;
                    }
                    break;
                }
                super::apply::reovim_undo_apply(false, event, h.apply);
                let b = current(u);
                let header = *field::<*mut Header>(b, u.current);
                if (*header).previous.pointer.is_null() {
                    *field::<*mut Header>(b, u.newest) = header;
                }
                *field::<*mut Header>(b, u.current) = (*header).previous.pointer;
            }
        }
        super::report::reovim_undo_end(*s.undo_undoes, false, quiet, h.report);
    }
}
/// # Safety
/// Count is a valid undo/redo request; live cpoptions string controls vi undo toggling.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_command(
    mut count: i32,
    redo: bool,
    host: *const ReplayHost,
) {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        let flag = (*u.save).undo_undoes;
        if !redo && !*field::<bool>(current(u), u.synced) {
            reovim_undo_sync(true, u);
            count = 1;
        }
        let vi = CStr::from_ptr((*h.cpo).cast()).to_bytes().contains(&b'u');
        if redo {
            if !vi {
                *flag = false;
            }
        } else {
            *flag = if vi { !*flag } else { true };
        }
        reovim_undo_do(count, false, true, h);
    }
}
/// # Safety
/// Current undo tree obeys ownership links; forgotten branch is freed with Native allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_forget(
    mut count: i32,
    event: bool,
    host: *const ReplayHost,
) -> bool {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        let s = &*u.save;
        if !*field::<bool>(current(u), u.synced) {
            reovim_undo_sync(true, u);
            count = 1;
        }
        *s.undo_undoes = true;
        reovim_undo_do(count, true, event, h);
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_join(host: *const ReplayHost) {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        let b = current(u);
        if (*field::<*mut Header>(b, u.newest)).is_null() {
            return;
        }
        if !(*field::<*mut Header>(b, u.current)).is_null() {
            (h.message)(2);
            return;
        }
        if !*field::<bool>(b, u.synced) || reovim_undo_level(b, u) < 0 {
            return;
        }
        *field::<bool>(b, u.synced) = false;
    }
}
