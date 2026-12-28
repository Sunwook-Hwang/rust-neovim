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

pub fn undo_do(count: i32, quiet: bool, event: bool) {
    if !undo_allowed(current_live_mut().as_ref()) {
        return;
    }
    retired::set_u_newcount(0);
    retired::set_u_oldcount(if current_live_mut().as_ref().has_no_lines() {
        -1
    } else {
        0
    });
    retired::msg_ext_set_kind(reovim_base::message_kind::MessageKind::Undo);
    let mut left = count;
    while left != 0 {
        left = left.wrapping_sub(1);
        super::retired::change_warning(current(), 0);
        let mut buf = current_live_mut();
        let undoes = retired::get_undo_undoes();
        if undoes {
            if buf.read(buf::U_CURHEAD).is_none() || undo_level(buf.as_ref()) > 0 {
                let step = with_steps(|steps| steps.to_undo(buf.as_ref()));
                buf.write(buf::U_CURHEAD, step);
            }
            if buf.read(buf::U_NUMHEAD) == 0 || buf.read(buf::U_CURHEAD).is_none() {
                let oldest = buf.read(buf::U_OLDHEAD);
                buf.write(buf::U_CURHEAD, oldest);
                if nothing_left(left == count - 1, b"Already at oldest change") {
                    return;
                }
                break;
            }
            super::apply::undo_apply(true, event);
        } else {
            if buf.read(buf::U_CURHEAD).is_none() || undo_level(buf.as_ref()) <= 0 {
                if nothing_left(left == count - 1, b"Already at newest change") {
                    return;
                }
                break;
            }
            super::apply::undo_apply(false, event);
            step_was_redone(&mut current_live_mut());
        }
    }
    super::report::undo_end(retired::get_undo_undoes(), false, quiet);
}

/// There is no other step; the user hears that when it is so for the first one that was asked for.
fn nothing_left(is_first: bool, message: &[u8]) -> bool {
    crate::upcalls::reovim_upcall_l5i_buf_beep_flush();
    if is_first {
        crate::upcalls::reovim_upcall_l3_smsg(message);
    }
    is_first
}

/// The current step of `buf` was redone: the one after it is the next to redo.
pub(super) fn step_was_redone(buf: &mut LiveBufferMut<'_>) {
    let step = buf.read(buf::U_CURHEAD);
    let after = with_steps(|steps| steps.get(step).and_then(|header| header.previous));
    if after.is_none() {
        buf.write(buf::U_NEWHEAD, step);
    }
    buf.write(buf::U_CURHEAD, after);
}

pub fn undo_command(mut count: i32, redo: bool) {
    if !redo && !current_live_mut().as_ref().read(buf::UNDO_SYNCED) {
        undo_sync(true);
        count = 1;
    }
    let vi = reovim_base::option_values::CPOPTIONS.has_flag(b'u');
    retired::set_undo_undoes(next_undo_direction(redo, vi, retired::get_undo_undoes()));
    undo_do(count, false, true);
}

/// Undoes `count` steps and forgets them, as if they had never been made. False when nothing was undone.
pub fn undo_forget(mut count: i32, event: bool) -> bool {
    if !current_live_mut().read(buf::UNDO_SYNCED) {
        undo_sync(true);
        count = 1;
    }
    retired::set_undo_undoes(true);
    undo_do(count, true, event);
    let mut buf = current_live_mut();
    let Some(forget) = buf.read(buf::U_CURHEAD) else {
        return false;
    };
    steps::with_steps_mut(|steps| forget_step(steps, &mut buf, forget));
    true
}

/// Drops the step `forget`, which was just undone, with all that come after it. Another step from the
/// same text takes its place, if there is one.
fn forget_step(steps: &mut Steps, buf: &mut LiveBufferMut<'_>, forget: UndoStepId) {
    let Some(header) = steps.get_mut(Some(forget)) else {
        return;
    };
    let (newest, sequence) = (header.next, header.sequence);
    let alternate_previous = header.alternate_previous;
    let current = header.alternate.take();
    buf.write(buf::U_NEWHEAD, newest);
    buf.write(buf::U_CURHEAD, current);
    if let Some(header) = steps.get_mut(current) {
        header.alternate_previous = alternate_previous;
        let before = header.next;
        let sequence = steps.get(before).map_or(0, |header| header.sequence);
        buf.write(buf::U_SEQ_CUR, sequence);
    } else if let Some(header) = steps.get(newest) {
        buf.write(buf::U_SEQ_CUR, header.sequence);
    }
    if let Some(header) = steps.get_mut(alternate_previous) {
        header.alternate = current;
    }
    if let Some(header) = steps.get_mut(newest) {
        header.previous = current;
    }
    let last = buf.read(buf::U_SEQ_LAST);
    if last == sequence {
        buf.write(buf::U_SEQ_LAST, last.wrapping_sub(1));
    }
    steps.free_branch(buf, forget);
}

/// `:undojoin`: the next change belongs to the last undo step.
pub fn undo_join() {
    let mut buf = current_live_mut();
    if buf.read(buf::U_NEWHEAD).is_none() {
        return;
    }
    if buf.read(buf::U_CURHEAD).is_some() {
        const MSG: &[u8] = b"E790: undojoin is not allowed after undo";
        reovim_base::upcalls::semsg(MSG);
        return;
    }
    if !buf.as_ref().read(buf::UNDO_SYNCED) || undo_level(buf.as_ref()) < 0 {
        return;
    }
    buf.write(buf::UNDO_SYNCED, false);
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
