//! Time/sequence/file undo navigation walks and rewires the borrowed undo tree.
use super::{apply, retired, *};
unsafe fn unseen(p: *mut Header, mark: i32, no_mark: i32) -> bool {
    unsafe { !p.is_null() && (*p).walk != mark && (*p).walk != no_mark }
}
/// # Safety
/// The current buffer's undo tree is well formed; warning/apply callbacks retain Native reentry semantics.
// Native callbacks can set the interrupt flag while traversing the tree.
#[allow(clippy::while_immutable_condition)]
pub unsafe fn undo_time(step: i32, mut seconds: bool, mut file: bool, absolute: bool) {
    unsafe {
        if retired::text_locked() {
            retired::text_locked_msg();
            return;
        }
        if !current_buf().read(buf::UNDO_SYNCED) {
            reovim_undo_sync(true);
        }
        retired::set_u_newcount(0);
        retired::set_u_oldcount(if (*state(current())).flags & 1 != 0 {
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
            let buf = current_buf();
            if seconds {
                target = (buf.read(buf::U_TIME_CUR) as i32).wrapping_add(step);
            } else if file {
                if step < 0 {
                    header = buf.read(buf::U_CURHEAD).cast::<Header>();
                    header = if header.is_null() {
                        buf.read(buf::U_NEWHEAD).cast::<Header>()
                    } else {
                        (*header).next.pointer
                    };
                    target = buf.read(buf::U_SAVE_NR_CUR).wrapping_add(step);
                    if header.is_null() || (*header).save_number == 0 {
                        target = target.wrapping_add(1);
                    }
                    if target <= 0 {
                        file = false;
                    }
                } else {
                    target = buf.read(buf::U_SAVE_NR_CUR).wrapping_add(step);
                    if target > buf.read(buf::U_SAVE_NR_LAST) {
                        target = buf.read(buf::U_SEQ_LAST).wrapping_add(1);
                        file = false;
                    }
                }
            } else {
                target = buf.read(buf::U_SEQ_CUR).wrapping_add(step);
            }
            if step < 0 {
                target = target.max(0);
                closest = -1;
            } else {
                closest = if seconds {
                    retired::os_time().wrapping_add(1) as i32
                } else if file {
                    buf.read(buf::U_SAVE_NR_LAST).wrapping_add(2)
                } else {
                    buf.read(buf::U_SEQ_LAST).wrapping_add(2)
                };
                if target >= closest {
                    target = closest.wrapping_sub(1);
                }
            }
        }
        let closest_start = closest;
        let mut closest_sequence = current_buf().read(buf::U_SEQ_CUR);
        let mut mark = retired::get_lastmark();
        let mut no_mark = 0;
        if target != 0 {
            for round in 1..=2 {
                mark = retired::next_lastmark();
                no_mark = retired::next_lastmark();
                header = current_buf().read(buf::U_CURHEAD).cast::<Header>();
                if header.is_null() {
                    header = current_buf().read(buf::U_NEWHEAD).cast::<Header>();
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
                    if round == 1 && !(file && value == 0) {
                        let current_sequence = current_buf().read(buf::U_SEQ_CUR);
                        let direction = if step < 0 {
                            (*header).sequence <= current_sequence
                        } else {
                            (*header).sequence > current_sequence
                        };
                        let nearer = if seconds && value == closest {
                            if step < 0 {
                                (*header).sequence < closest_sequence
                            } else {
                                (*header).sequence > closest_sequence
                            }
                        } else {
                            closest == closest_start
                                || if value > target {
                                    value.wrapping_sub(target)
                                        <= if closest > target {
                                            closest.wrapping_sub(target)
                                        } else {
                                            target.wrapping_sub(closest)
                                        }
                                } else {
                                    target.wrapping_sub(value)
                                        <= if closest > target {
                                            closest.wrapping_sub(target)
                                        } else {
                                            target.wrapping_sub(closest)
                                        }
                                }
                        };
                        if direction && nearer {
                            closest = value;
                            closest_sequence = (*header).sequence;
                        }
                    }
                    if target == value && !seconds {
                        target = (*header).sequence;
                        break;
                    }
                    if unseen((*header).previous.pointer, mark, no_mark) {
                        header = (*header).previous.pointer;
                    } else if unseen((*header).alternate.pointer, mark, no_mark) {
                        header = (*header).alternate.pointer;
                    } else if (*header).alternate_previous.pointer.is_null()
                        && unseen((*header).next.pointer, mark, no_mark)
                    {
                        if header == current_buf().read(buf::U_CURHEAD).cast::<Header>() {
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
                    retired::reovim_undo_native_time_error(step, false);
                    return;
                }
                if closest == closest_start {
                    retired::reovim_undo_native_replay_message(i32::from(step >= 0));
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
            while !*crate::memfile::interrupt() {
                super::retired::change_warning(current(), 0);
                header = current_buf().read(buf::U_CURHEAD).cast::<Header>();
                header = if header.is_null() {
                    current_buf().read(buf::U_NEWHEAD).cast::<Header>()
                } else {
                    (*header).next.pointer
                };
                if header.is_null()
                    || (target > 0 && (*header).walk != mark)
                    || ((*header).sequence == target && !above)
                {
                    break;
                }
                current_buf().write(buf::U_CURHEAD, header.cast());
                apply::undo_apply(true, true);
                if target > 0 {
                    (*header).walk = no_mark;
                }
            }
            if target > 0 {
                while !*crate::memfile::interrupt() {
                    super::retired::change_warning(current(), 0);
                    header = current_buf().read(buf::U_CURHEAD).cast::<Header>();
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
                        if current_buf().read(buf::U_OLDHEAD).cast::<Header>() == header {
                            current_buf().write(buf::U_OLDHEAD, last.cast());
                        }
                        header = last;
                        if !(*header).next.pointer.is_null() {
                            (*(*header).next.pointer).previous.pointer = header;
                        }
                    }
                    current_buf().write(buf::U_CURHEAD, header.cast());
                    if (*header).walk != mark {
                        break;
                    }
                    if (*header).sequence == target && above {
                        current_buf().write(buf::U_SEQ_CUR, target - 1);
                        break;
                    }
                    apply::undo_apply(false, true);
                    if (*header).previous.pointer.is_null() {
                        current_buf().write(buf::U_NEWHEAD, header.cast());
                    }
                    current_buf().write(buf::U_CURHEAD, (*header).previous.pointer.cast());
                    did_undo = false;
                    if (*header).sequence == target {
                        break;
                    }
                    header = (*header).previous.pointer;
                    if header.is_null() || (*header).walk != mark {
                        retired::reovim_undo_native_time_error(0, true);
                        break;
                    }
                }
            }
        }
        super::report::undo_end(did_undo, absolute, false);
    }
}
