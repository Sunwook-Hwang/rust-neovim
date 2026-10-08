//! Time/sequence/file undo navigation walks and rewires the borrowed undo tree.
use super::{apply, replay::ReplayHost, *};
#[repr(C)]
pub struct TimeHost {
    pub replay: *const ReplayHost,
    pub last_mark: *mut i32,
    pub locked: unsafe extern "C" fn() -> bool,
    pub locked_message: unsafe extern "C-unwind" fn(),
    pub timestamp: unsafe extern "C" fn() -> u64,
    pub error: unsafe extern "C-unwind" fn(i32, bool),
}
unsafe fn unseen(p: *mut Header, mark: i32, no_mark: i32) -> bool {
    unsafe { !p.is_null() && (*p).walk != mark && (*p).walk != no_mark }
}
/// # Safety
/// The current buffer's undo tree is well formed; warning/apply callbacks retain Native reentry semantics.
#[unsafe(no_mangle)]
// Native callbacks can set the interrupt flag while traversing the tree.
#[allow(clippy::while_immutable_condition)]
pub unsafe extern "C-unwind" fn reovim_undo_time(
    step: i32,
    mut seconds: bool,
    mut file: bool,
    absolute: bool,
    host: *const TimeHost,
) {
    unsafe {
        let h = &*host;
        let r = &*h.replay;
        let u = &*r.undo;
        let s = &*u.save;
        if (h.locked)() {
            (h.locked_message)();
            return;
        }
        if !*field::<bool>(current(u), u.synced) {
            reovim_undo_sync(true, u);
        }
        *r.new_count = 0;
        *r.old_count = if (*state(current(u), u)).flags & 1 != 0 {
            -1
        } else {
            0
        };
        let mut header: *mut Header = ptr::null_mut();
        let mut above = false;
        let mut did_undo = true;
        let mut target;
        let mut closest;
        if absolute {
            target = step;
            closest = -1;
        } else {
            let b = current(u);
            if seconds {
                target = (*field::<i64>(b, s.time_current) as i32).wrapping_add(step);
            } else if file {
                if step < 0 {
                    header = *field::<*mut Header>(b, u.current);
                    header = if header.is_null() {
                        *field::<*mut Header>(b, u.newest)
                    } else {
                        (*header).next.pointer
                    };
                    target = (*field::<i32>(b, u.save_current)).wrapping_add(step);
                    if header.is_null() || (*header).save_number == 0 {
                        target = target.wrapping_add(1);
                    }
                    if target <= 0 {
                        file = false;
                    }
                } else {
                    target = (*field::<i32>(b, u.save_current)).wrapping_add(step);
                    if target > *field::<i32>(b, u.save_last) {
                        target = (*field::<i32>(b, s.sequence_last)).wrapping_add(1);
                        file = false;
                    }
                }
            } else {
                target = (*field::<i32>(b, s.sequence_current)).wrapping_add(step);
            }
            if step < 0 {
                target = target.max(0);
                closest = -1;
            } else {
                closest = if seconds {
                    (h.timestamp)().wrapping_add(1) as i32
                } else if file {
                    (*field::<i32>(b, u.save_last)).wrapping_add(2)
                } else {
                    (*field::<i32>(b, s.sequence_last)).wrapping_add(2)
                };
                if target >= closest {
                    target = closest.wrapping_sub(1);
                }
            }
        }
        let closest_start = closest;
        let mut closest_sequence = *field::<i32>(current(u), s.sequence_current);
        let mut mark = *h.last_mark;
        let mut no_mark = 0;
        if target != 0 {
            for round in 1..=2 {
                *h.last_mark = (*h.last_mark).wrapping_add(1);
                mark = *h.last_mark;
                *h.last_mark = (*h.last_mark).wrapping_add(1);
                no_mark = *h.last_mark;
                header = *field::<*mut Header>(current(u), u.current);
                if header.is_null() {
                    header = *field::<*mut Header>(current(u), u.newest);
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
                        let current_sequence = *field::<i32>(current(u), s.sequence_current);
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
                        if header == *field::<*mut Header>(current(u), u.current) {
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
                    (h.error)(step, false);
                    return;
                }
                if closest == closest_start {
                    (r.message)(i32::from(step >= 0));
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
            while !*(*(*u.memline).memfile).interrupt {
                (s.warning)(current(u), 0);
                header = *field::<*mut Header>(current(u), u.current);
                header = if header.is_null() {
                    *field::<*mut Header>(current(u), u.newest)
                } else {
                    (*header).next.pointer
                };
                if header.is_null()
                    || (target > 0 && (*header).walk != mark)
                    || ((*header).sequence == target && !above)
                {
                    break;
                }
                *field::<*mut Header>(current(u), u.current) = header;
                apply::reovim_undo_apply(true, true, r.apply);
                if target > 0 {
                    (*header).walk = no_mark;
                }
            }
            if target > 0 {
                while !*(*(*u.memline).memfile).interrupt {
                    (s.warning)(current(u), 0);
                    header = *field::<*mut Header>(current(u), u.current);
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
                        if *field::<*mut Header>(current(u), u.oldest) == header {
                            *field::<*mut Header>(current(u), u.oldest) = last;
                        }
                        header = last;
                        if !(*header).next.pointer.is_null() {
                            (*(*header).next.pointer).previous.pointer = header;
                        }
                    }
                    *field::<*mut Header>(current(u), u.current) = header;
                    if (*header).walk != mark {
                        break;
                    }
                    if (*header).sequence == target && above {
                        *field::<i32>(current(u), s.sequence_current) = target - 1;
                        break;
                    }
                    apply::reovim_undo_apply(false, true, r.apply);
                    if (*header).previous.pointer.is_null() {
                        *field::<*mut Header>(current(u), u.newest) = header;
                    }
                    *field::<*mut Header>(current(u), u.current) = (*header).previous.pointer;
                    did_undo = false;
                    if (*header).sequence == target {
                        break;
                    }
                    header = (*header).previous.pointer;
                    if header.is_null() || (*header).walk != mark {
                        (h.error)(0, true);
                        break;
                    }
                }
            }
        }
        super::report::reovim_undo_end(did_undo, absolute, false, r.report);
    }
}
