//! Time/sequence/file undo navigation walks and rewires the borrowed undo tree.
use super::{apply, retired, *};

/// Clamps a relative undo target against `[0, upper_bound - 1]` and returns `(target, closest)`.
#[inline]
fn clamp_target_and_closest(step: i32, target: i32, upper_bound: i32) -> (i32, i32) {
    if step < 0 {
        (target.max(0), -1)
    } else {
        let clamped = if target >= upper_bound {
            upper_bound.wrapping_sub(1)
        } else {
            target
        };
        (clamped, upper_bound)
    }
}

/// Evaluates whether a header with `(value, header_seq)` is a strictly better candidate than
/// `(closest, closest_seq)` for navigating toward `target` in the direction of `step`.
#[allow(clippy::too_many_arguments)]
#[inline]
fn is_better_candidate(
    step: i32,
    seconds: bool,
    target: i32,
    value: i32,
    header_seq: i32,
    current_seq: i32,
    closest: i32,
    closest_start: i32,
    closest_seq: i32,
) -> bool {
    let direction = if step < 0 {
        header_seq <= current_seq
    } else {
        header_seq > current_seq
    };
    if !direction {
        return false;
    }
    if seconds && value == closest {
        if step < 0 {
            header_seq < closest_seq
        } else {
            header_seq > closest_seq
        }
    } else {
        let closest_dist = if closest > target {
            closest.wrapping_sub(target)
        } else {
            target.wrapping_sub(closest)
        };
        let value_dist = if value > target {
            value.wrapping_sub(target)
        } else {
            target.wrapping_sub(value)
        };
        closest == closest_start || value_dist <= closest_dist
    }
}

fn unseen(header: Option<&Header>, mark: i32, no_mark: i32) -> bool {
    header.is_some_and(|h| h.walk != mark && h.walk != no_mark)
}

/// Goes back or forward in the undo states of the current buffer by `step` changes, seconds or file
/// writes, or to the state number `step` when `absolute`.
// Native callbacks can set the interrupt flag while traversing the tree.
#[allow(clippy::while_immutable_condition)]
pub fn undo_time(step: i32, mut seconds: bool, mut file: bool, absolute: bool) {
    // SAFETY: the undo tree of the current buffer is only changed by this module, which keeps it
    // well formed. Its headers are looked up in the buffer again after each step.
    unsafe {
        if retired::text_locked() {
            retired::text_locked_msg();
            return;
        }
        if !current_live_mut().as_ref().read(buf::UNDO_SYNCED) {
            undo_sync(true);
        }
        retired::set_u_newcount(0);
        retired::set_u_oldcount(if current_live_mut().as_ref().has_no_lines() {
            -1
        } else {
            0
        });
        let mut header: *mut Header = ptr::null_mut();
        let mut above = false;
        let mut did_undo = true;
        let mut target;
        let mut closest;
        if absolute {
            target = step;
            closest = -1;
        } else {
            let buf = current_live_mut();
            let raw_target = if seconds {
                (buf.as_ref().read(buf::U_TIME_CUR) as i32).wrapping_add(step)
            } else if file {
                if step < 0 {
                    header = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
                    header = if header.is_null() {
                        buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()
                    } else {
                        (*header).next.pointer
                    };
                    let mut t = buf.as_ref().read(buf::U_SAVE_NR_CUR).wrapping_add(step);
                    if header.is_null() || (*header).save_number == 0 {
                        t = t.wrapping_add(1);
                    }
                    if t <= 0 {
                        file = false;
                    }
                    t
                } else {
                    let mut t = buf.as_ref().read(buf::U_SAVE_NR_CUR).wrapping_add(step);
                    if t > buf.as_ref().read(buf::U_SAVE_NR_LAST) {
                        t = buf.as_ref().read(buf::U_SEQ_LAST).wrapping_add(1);
                        file = false;
                    }
                    t
                }
            } else {
                buf.as_ref().read(buf::U_SEQ_CUR).wrapping_add(step)
            };
            let upper_bound = if step < 0 {
                0
            } else if seconds {
                retired::os_time().wrapping_add(1) as i32
            } else if file {
                buf.as_ref().read(buf::U_SAVE_NR_LAST).wrapping_add(2)
            } else {
                buf.as_ref().read(buf::U_SEQ_LAST).wrapping_add(2)
            };
            (target, closest) = clamp_target_and_closest(step, raw_target, upper_bound);
        }
        let closest_start = closest;
        let mut closest_sequence = current_live_mut().as_ref().read(buf::U_SEQ_CUR);
        let mut mark = retired::get_lastmark();
        let mut no_mark = 0;
        if target != 0 {
            for round in 1..=2 {
                mark = retired::next_lastmark();
                no_mark = retired::next_lastmark();
                header = current_live_mut()
                    .as_ref()
                    .read(buf::U_CURHEAD)
                    .cast::<Header>();
                if header.is_null() {
                    header = current_live_mut()
                        .as_ref()
                        .read(buf::U_NEWHEAD)
                        .cast::<Header>();
                }
                while !header.is_null() {
                    (*header).walk = mark;
                    let value = if seconds {
                        (*header).time as i32
                    } else if file {
                        (*header).save_number
                    } else {
                        (*header).sequence
                    };
                    if round == 1
                        && !(file && value == 0)
                        && is_better_candidate(
                            step,
                            seconds,
                            target,
                            value,
                            (*header).sequence,
                            current_live_mut().as_ref().read(buf::U_SEQ_CUR),
                            closest,
                            closest_start,
                            closest_sequence,
                        )
                    {
                        closest = value;
                        closest_sequence = (*header).sequence;
                    }
                    if target == value && !seconds {
                        target = (*header).sequence;
                        break;
                    }
                    if unseen((*header).previous.pointer.as_ref(), mark, no_mark) {
                        header = (*header).previous.pointer;
                    } else if unseen((*header).alternate.pointer.as_ref(), mark, no_mark) {
                        header = (*header).alternate.pointer;
                    } else if (*header).alternate_previous.pointer.is_null()
                        && unseen((*header).next.pointer.as_ref(), mark, no_mark)
                    {
                        if header
                            == current_live_mut()
                                .as_ref()
                                .read(buf::U_CURHEAD)
                                .cast::<Header>()
                        {
                            (*header).walk = no_mark;
                        }
                        header = (*header).next.pointer;
                    } else {
                        (*header).walk = no_mark;
                        header = if (*header).alternate_previous.pointer.is_null() {
                            (*header).next.pointer
                        } else {
                            (*header).alternate_previous.pointer
                        };
                    }
                }
                if !header.is_null() {
                    break;
                }
                if absolute {
                    let msg = format!("E830: Undo number {step} not found");
                    reovim_base::upcalls::semsg(msg.as_bytes());
                    return;
                }
                if closest == closest_start {
                    let msg: &[u8] = if step >= 0 {
                        b"Already at newest change"
                    } else {
                        b"Already at oldest change"
                    };
                    crate::upcalls::reovim_upcall_l3_smsg(msg);
                    return;
                }
                target = closest_sequence;
                seconds = false;
                file = false;
                if step < 0 {
                    above = true;
                }
            }
        }
        if !header.is_null() || target == 0 {
            while !reovim_base::editor_globals::got_int() {
                super::retired::change_warning(current(), 0);
                let mut buf = current_live_mut();
                header = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
                header = if header.is_null() {
                    buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()
                } else {
                    (*header).next.pointer
                };
                if header.is_null()
                    || (target > 0 && (*header).walk != mark)
                    || ((*header).sequence == target && !above)
                {
                    break;
                }
                buf.write(buf::U_CURHEAD, header.cast());
                apply::undo_apply(true, true);
                if target > 0 {
                    (*header).walk = no_mark;
                }
            }
            if target > 0 {
                while !reovim_base::editor_globals::got_int() {
                    super::retired::change_warning(current(), 0);
                    header = current_live_mut()
                        .as_ref()
                        .read(buf::U_CURHEAD)
                        .cast::<Header>();
                    if header.is_null() {
                        break;
                    }
                    while !(*header).alternate_previous.pointer.is_null()
                        && (*(*header).alternate_previous.pointer).walk == mark
                    {
                        header = (*header).alternate_previous.pointer;
                    }
                    let mut last = header;
                    while !(*last).alternate.pointer.is_null()
                        && (*(*last).alternate.pointer).walk == mark
                    {
                        last = (*last).alternate.pointer;
                    }
                    if last != header {
                        while !(*header).alternate_previous.pointer.is_null() {
                            header = (*header).alternate_previous.pointer;
                        }
                        if !(*last).alternate.pointer.is_null() {
                            (*(*last).alternate.pointer).alternate_previous.pointer =
                                (*last).alternate_previous.pointer;
                        }
                        (*(*last).alternate_previous.pointer).alternate.pointer =
                            (*last).alternate.pointer;
                        (*last).alternate_previous.pointer = ptr::null_mut();
                        (*last).alternate.pointer = header;
                        (*header).alternate_previous.pointer = last;
                        let mut buf = current_live_mut();
                        if buf.as_ref().read(buf::U_OLDHEAD).cast::<Header>() == header {
                            buf.write(buf::U_OLDHEAD, last.cast());
                        }
                        header = last;
                        if !(*header).next.pointer.is_null() {
                            (*(*header).next.pointer).previous.pointer = header;
                        }
                    }
                    let mut buf = current_live_mut();
                    buf.write(buf::U_CURHEAD, header.cast());
                    if (*header).walk != mark {
                        break;
                    }
                    if (*header).sequence == target && above {
                        buf.write(buf::U_SEQ_CUR, target.wrapping_sub(1));
                        break;
                    }
                    apply::undo_apply(false, true);
                    let mut buf = current_live_mut();
                    if (*header).previous.pointer.is_null() {
                        buf.write(buf::U_NEWHEAD, header.cast());
                    }
                    buf.write(buf::U_CURHEAD, (*header).previous.pointer.cast());
                    did_undo = false;
                    if (*header).sequence == target {
                        break;
                    }
                    header = (*header).previous.pointer;
                    if header.is_null() || (*header).walk != mark {
                        const MSG: &[u8] = b"E685: Internal error: undo_time()";
                        reovim_base::upcalls::siemsg(MSG);
                        break;
                    }
                }
            }
        }
        super::report::undo_end(did_undo, absolute, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_target_and_closest_bounds() {
        assert_eq!(clamp_target_and_closest(-1, -5, 0), (0, -1));
        assert_eq!(clamp_target_and_closest(-1, 3, 0), (3, -1));
        assert_eq!(clamp_target_and_closest(1, 10, 10), (9, 10));
        assert_eq!(clamp_target_and_closest(1, 5, 10), (5, 10));
    }

    #[test]
    fn is_better_candidate_direction_and_tiebreak() {
        // Backward step requires header_seq <= current_seq
        assert!(!is_better_candidate(-1, false, 5, 5, 11, 10, -1, -1, 10));
        assert!(is_better_candidate(-1, false, 5, 6, 8, 10, -1, -1, 10));
        // Closer distance wins
        assert!(is_better_candidate(-1, false, 5, 6, 6, 10, 8, -1, 8));
        assert!(!is_better_candidate(-1, false, 5, 9, 9, 10, 6, -1, 6));
        // Equal timestamp tiebreak in seconds mode
        assert!(is_better_candidate(-1, true, 100, 100, 4, 10, 100, -1, 5));
        assert!(!is_better_candidate(-1, true, 100, 100, 6, 10, 100, -1, 5));
        assert!(is_better_candidate(1, true, 100, 100, 12, 10, 100, 200, 11));
    }
}
