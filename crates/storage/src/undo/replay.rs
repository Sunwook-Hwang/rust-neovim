//! Undo/redo traversal keeps branch selection and forgetting in Rust.
use super::{retired, *};

/// Computes the next `undo_undoes` direction flag for `u`/`<C-r>` given `'cpoptions'` `'u'` flag.
#[inline]
fn next_undo_direction(redo: bool, vi_compatible: bool, current_undoes: bool) -> bool {
    if redo {
        if vi_compatible { current_undoes } else { false }
    } else if vi_compatible {
        !current_undoes
    } else {
        true
    }
}

/// # Safety
/// Current buffer is loaded; apply/warning callbacks may change current buffer and undo links.
pub unsafe fn undo_do(count: i32, quiet: bool, event: bool) {
    // SAFETY: Caller guarantees current buffer and undo tree are live on the main editor thread.
    unsafe {
        if !reovim_undo_allowed(current()) {
            return;
        }
        retired::set_u_newcount(0);
        retired::set_u_oldcount(if (*state(current())).flags & 1 != 0 {
            -1
        } else {
            0
        });
        retired::msg_ext_set_kind(c"undo".as_ptr().cast());
        let mut left = count;
        while left != 0 {
            left = left.wrapping_sub(1);
            super::retired::change_warning(current(), 0);
            let b = current();
            let buf = BufferRef::from_raw_unchecked(b);
            if retired::get_undo_undoes() {
                let current_header = buf.read(buf::U_CURHEAD).cast::<Header>();
                if current_header.is_null() {
                    buf.write(buf::U_CURHEAD, buf.read(buf::U_NEWHEAD));
                } else if reovim_undo_level(b) > 0 {
                    buf.write(buf::U_CURHEAD, (*current_header).next.pointer.cast());
                }
                if buf.read(buf::U_NUMHEAD) == 0 || buf.read(buf::U_CURHEAD).is_null() {
                    buf.write(buf::U_CURHEAD, buf.read(buf::U_OLDHEAD));
                    crate::upcalls::reovim_upcall_l5i_buf_beep_flush();
                    if left == count - 1 {
                        let msg = b"Already at oldest change";
                        crate::upcalls::reovim_upcall_l3_smsg_bytes(msg.as_ptr(), msg.len());
                        return;
                    }
                    break;
                }
                super::apply::undo_apply(true, event);
            } else {
                if buf.read(buf::U_CURHEAD).is_null() || reovim_undo_level(b) <= 0 {
                    crate::upcalls::reovim_upcall_l5i_buf_beep_flush();
                    if left == count - 1 {
                        let msg = b"Already at newest change";
                        crate::upcalls::reovim_upcall_l3_smsg_bytes(msg.as_ptr(), msg.len());
                        return;
                    }
                    break;
                }
                super::apply::undo_apply(false, event);
                let buf = current_buf();
                let header = buf.read(buf::U_CURHEAD).cast::<Header>();
                if (*header).previous.pointer.is_null() {
                    buf.write(buf::U_NEWHEAD, header.cast());
                }
                buf.write(buf::U_CURHEAD, (*header).previous.pointer.cast());
            }
        }
        super::report::undo_end(retired::get_undo_undoes(), false, quiet);
    }
}

/// # Safety
/// Count is a valid undo/redo request; live cpoptions string controls vi undo toggling.
pub unsafe fn undo_command(mut count: i32, redo: bool) {
    // SAFETY: Caller guarantees current buffer and global `'cpoptions'` string are initialized.
    unsafe {
        if !redo && !current_buf().read(buf::UNDO_SYNCED) {
            reovim_undo_sync(true);
            count = 1;
        }
        let vi = CStr::from_ptr((*super::retired::global_ptr::<*mut u8>(7)).cast())
            .to_bytes()
            .contains(&b'u');
        retired::set_undo_undoes(next_undo_direction(redo, vi, retired::get_undo_undoes()));
        undo_do(count, false, true);
    }
}

/// # Safety
/// Current undo tree obeys ownership links; forgotten branch is freed with Native allocation.
pub unsafe fn undo_forget(mut count: i32, event: bool) -> bool {
    // SAFETY: Caller guarantees current buffer's undo tree satisfies link and ownership invariants.
    unsafe {
        if !current_buf().read(buf::UNDO_SYNCED) {
            reovim_undo_sync(true);
            count = 1;
        }
        retired::set_undo_undoes(true);
        undo_do(count, true, event);
        let b = current();
        let buf = BufferRef::from_raw_unchecked(b);
        let forget = buf.read(buf::U_CURHEAD).cast::<Header>();
        if forget.is_null() {
            return false;
        }
        buf.write(buf::U_NEWHEAD, (*forget).next.pointer.cast());
        buf.write(buf::U_CURHEAD, (*forget).alternate.pointer.cast());
        let current_header = buf.read(buf::U_CURHEAD).cast::<Header>();
        if !current_header.is_null() {
            (*forget).alternate.pointer = ptr::null_mut();
            (*current_header).alternate_previous.pointer = (*forget).alternate_previous.pointer;
            buf.write(
                buf::U_SEQ_CUR,
                if (*current_header).next.pointer.is_null() {
                    0
                } else {
                    (*(*current_header).next.pointer).sequence
                },
            );
        } else if !buf.read(buf::U_NEWHEAD).is_null() {
            buf.write(
                buf::U_SEQ_CUR,
                (*buf.read(buf::U_NEWHEAD).cast::<Header>()).sequence,
            );
        }
        if !(*forget).alternate_previous.pointer.is_null() {
            (*(*forget).alternate_previous.pointer).alternate.pointer = current_header;
        }
        if !buf.read(buf::U_NEWHEAD).is_null() {
            (*buf.read(buf::U_NEWHEAD).cast::<Header>())
                .previous
                .pointer = current_header;
        }
        if buf.read(buf::U_SEQ_LAST) == (*forget).sequence {
            *buf.field(buf::U_SEQ_LAST) -= 1;
        }
        reovim_undo_free_branch(b, forget, ptr::null_mut());
        true
    }
}

/// # Safety
/// Current buffer has initialized undo state; Native error reporting is allowed.
pub unsafe fn undo_join() {
    // SAFETY: Caller guarantees current buffer has initialized undo metadata.
    unsafe {
        let b = current();
        let buf = BufferRef::from_raw_unchecked(b);
        if buf.read(buf::U_NEWHEAD).is_null() {
            return;
        }
        if !buf.read(buf::U_CURHEAD).is_null() {
            let msg = b"E790: undojoin is not allowed after undo";
            reovim_base::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
            return;
        }
        if !buf.read(buf::UNDO_SYNCED) || reovim_undo_level(b) < 0 {
            return;
        }
        buf.write(buf::UNDO_SYNCED, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_undo_direction_vim_and_vi_modes() {
        assert!(!next_undo_direction(true, false, true));
        assert!(next_undo_direction(false, false, false));
        // Vi mode toggles on undo and preserves on redo
        assert!(!next_undo_direction(false, true, true));
        assert!(next_undo_direction(false, true, false));
        assert!(next_undo_direction(true, true, true));
        assert!(!next_undo_direction(true, true, false));
    }
}
