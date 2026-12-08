//! Undo saves keep branching and duplicate-line coalescing inside Rust.
use super::*;
// `buf_T` field offset (buffer_defs.h) retained for external module callers.
pub const B_NEW_CHANGE: usize = 5588;

/// Outcome of inspecting an existing undo entry during single-line save coalescing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CoalesceAction {
    Break,
    Match,
    Continue,
}

#[inline]
fn classify_coalesce_entry(
    is_bottom_entry: bool,
    top: i32,
    bottom: i32,
    size: i32,
    line_count: i32,
    buf_count: i32,
    save_top: i32,
) -> CoalesceAction {
    let line_count_changed = if !is_bottom_entry {
        let effective_bottom = if bottom == 0 { buf_count + 1 } else { bottom };
        top + size + 1 != effective_bottom
    } else {
        line_count != buf_count
    };
    let overlaps_multi_line = size > 1 && save_top >= top && save_top + 2 <= top + size + 1;
    if line_count_changed || overlaps_multi_line {
        CoalesceAction::Break
    } else if size == 1 && top == save_top {
        CoalesceAction::Match
    } else {
        CoalesceAction::Continue
    }
}

/// # Safety
/// Buffer and bounds follow the Native undo save contract; callbacks may reload its text.
pub unsafe extern "C-unwind" fn reovim_undo_save_common(
    b: *mut c_void,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    reload: bool,
) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    save_common(&mut buf, top, bottom, new_bottom, reload)
}

pub(crate) fn save_common(
    buf: &mut LiveBufferMut<'_>,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    reload: bool,
) -> i32 {
    // SAFETY: `buf` is a live `buf_T*` and `top`/`bottom`/`new_bottom` obey the Native undo save contract.
    unsafe {
        if !reload {
            if !reovim_undo_allowed(buf.as_ptr()) {
                return 0;
            }
            if buf.as_ptr() == current() {
                super::retired::change_warning(buf.as_ptr(), 0);
            }
            if bottom > buf.as_ref().line_count() + 1 {
                let msg = b"E881: Line count changed unexpectedly";
                reovim_base::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
                return 0;
            }
        }
        let size = bottom - top - 1;
        if buf.as_ref().read(buf::UNDO_SYNCED) {
            buf.write(buf::NEW_CHANGE, true);
            let header = if undo_level(buf.as_ref()) >= 0 {
                let p = allocation::reovim_xmalloc(size_of::<Header>()).cast::<Header>();
                ptr::write(
                    &raw mut (*p).extmarks,
                    Vector {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    },
                );
                p
            } else {
                ptr::null_mut()
            };
            let mut old = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
            if !old.is_null() {
                buf.write(buf::U_NEWHEAD, (*old).next.pointer.cast());
                buf.write(buf::U_CURHEAD, ptr::null_mut());
            }
            while i64::from(buf.as_ref().read(buf::U_NUMHEAD)) > undo_level(buf.as_ref())
                && !buf.as_ref().read(buf::U_OLDHEAD).is_null()
            {
                let mut remove = buf.as_ref().read(buf::U_OLDHEAD).cast::<Header>();
                if remove == old {
                    reovim_undo_free_branch(buf, remove, Some(&mut old));
                } else if (*remove).alternate.pointer.is_null() {
                    reovim_undo_free_header(buf, remove, Some(&mut old));
                } else {
                    while !(*remove).alternate.pointer.is_null() {
                        remove = (*remove).alternate.pointer;
                    }
                    reovim_undo_free_branch(buf, remove, Some(&mut old));
                }
            }
            if header.is_null() {
                if !old.is_null() {
                    reovim_undo_free_branch(buf, old, None);
                }
                buf.write(buf::UNDO_SYNCED, false);
                return 1;
            }
            (*header).previous.pointer = ptr::null_mut();
            (*header).next.pointer = buf.as_ref().read(buf::U_NEWHEAD).cast();
            (*header).alternate.pointer = old;
            if !old.is_null() {
                (*header).alternate_previous.pointer = (*old).alternate_previous.pointer;
                if !(*header).alternate_previous.pointer.is_null() {
                    (*(*header).alternate_previous.pointer).alternate.pointer = header;
                }
                (*old).alternate_previous.pointer = header;
                if buf.as_ref().read(buf::U_OLDHEAD).cast::<Header>() == old {
                    buf.write(buf::U_OLDHEAD, header.cast());
                }
            } else {
                (*header).alternate_previous.pointer = ptr::null_mut();
            }
            let newest = buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>();
            if !newest.is_null() {
                (*newest).previous.pointer = header;
            }
            let seq_last = buf.as_ref().read(buf::U_SEQ_LAST) + 1;
            buf.write(buf::U_SEQ_LAST, seq_last);
            (*header).sequence = seq_last;
            buf.write(buf::U_SEQ_CUR, (*header).sequence);
            (*header).time = reovim_base::libc_ext::time(ptr::null_mut());
            (*header).save_number = 0;
            buf.write(buf::U_TIME_CUR, (*header).time + 1);
            (*header).walk = 0;
            (*header).entry = ptr::null_mut();
            (*header).bottom_entry = ptr::null_mut();
            (*header).cursor = *cursor();
            let curwin = current_window_mut().map_or(ptr::null_mut(), |w| w.as_ptr());
            (*header).cursor_column =
                if crate::upcalls::reovim_upcall_l5i_st_virtual_active(curwin)
                    && (*cursor()).extra > 0
                {
                    crate::upcalls::reovim_upcall_l5c_getviscol()
                } else {
                    -1
                };
            (*header).flags = i32::from(buf.as_ref().read(buf::CHANGED) != 0)
                + if buf.as_ref().read(buf::MLFLAGS) & 1 != 0 {
                    2
                } else {
                    0
                };
            let marks = buf.field_ptr(buf::NAMED_MARKS).cast::<Mark>();
            clear_mark_data(&mut *marks.cast::<[Mark; 26]>());
            ptr::copy(marks, ptr::addr_of_mut!((*header).marks).cast(), 26);
            (*header).visual = *buf.field_ptr(buf::VISUAL).cast::<Visual>();
            buf.write(buf::U_NEWHEAD, header.cast());
            if buf.as_ref().read(buf::U_OLDHEAD).is_null() {
                buf.write(buf::U_OLDHEAD, header.cast());
            }
            let numhead = buf.as_ref().read(buf::U_NUMHEAD);
            buf.write(buf::U_NUMHEAD, numhead + 1);
        } else {
            if undo_level(buf.as_ref()) < 0 {
                return 1;
            }
            if size == 1 {
                let mut e = undo_head_entry(buf.as_ref());
                let mut previous: *mut Entry = ptr::null_mut();
                for i in 0..10 {
                    if e.is_null() {
                        break;
                    }
                    let newest = buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>();
                    let count = buf.as_ref().line_count();
                    match classify_coalesce_entry(
                        (*newest).bottom_entry == e,
                        (*e).top,
                        (*e).bottom,
                        (*e).size,
                        (*e).line_count,
                        count,
                        top,
                    ) {
                        CoalesceAction::Break => break,
                        CoalesceAction::Match => {
                            if i > 0 {
                                undo_bottom(buf);
                                buf.write(buf::UNDO_SYNCED, false);
                                (*previous).next = (*e).next;
                                (*e).next =
                                    (*buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()).entry;
                                (*buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()).entry = e;
                            }
                            if set_bottom(&mut *e, buf.as_ref().line_count(), bottom, new_bottom) {
                                (*buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()).bottom_entry =
                                    e;
                            }
                            return 1;
                        }
                        CoalesceAction::Continue => {}
                    }
                    previous = e;
                    e = (*e).next;
                }
            }
            undo_bottom(buf);
        }
        let e = allocation::reovim_xcalloc(1, size_of::<Entry>()).cast::<Entry>();
        (*e).size = size;
        (*e).top = top;
        if size > 0 {
            (*e).lines = allocation::reovim_xmalloc(size_of::<*mut u8>() * size as usize).cast();
            let lines = core::slice::from_raw_parts_mut((*e).lines, size as usize);
            for (i, slot) in lines.iter_mut().enumerate() {
                super::retired::fast_breakcheck();
                if *crate::memfile::interrupt() {
                    reovim_undo_free_entry(e, i as i32);
                    return 0;
                }
                *slot = memline::ml_dup_line(buf, top + 1 + i as i32);
            }
        }
        if set_bottom(&mut *e, buf.as_ref().line_count(), bottom, new_bottom) {
            (*buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()).bottom_entry = e;
        }
        let newest = buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>();
        (*e).next = (*newest).entry;
        (*newest).entry = e;
        if reload {
            (*newest).flags |= 4;
        }
        buf.write(buf::UNDO_SYNCED, false);
        super::retired::set_undo_undoes(false);
        1
    }
}

/// Fills in `e`'s bottom line for a save that ended at `bottom` (or `new_bottom`, if known).
/// Returns `true` when the bottom is still unknown: `e` then has to become the newest header's
/// `bottom_entry`, so `u_getbot` can compute it from the line count recorded here.
fn set_bottom(e: &mut Entry, line_count: i32, bottom: i32, new_bottom: i32) -> bool {
    if new_bottom != 0 {
        e.bottom = new_bottom;
    } else if bottom > line_count {
        e.bottom = 0;
    } else {
        e.line_count = line_count;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_coalesce_entry_rules() {
        // Exact single-line match
        assert_eq!(
            classify_coalesce_entry(false, 5, 7, 1, 10, 10, 5),
            CoalesceAction::Match
        );
        // Different single line continues scanning
        assert_eq!(
            classify_coalesce_entry(false, 5, 7, 1, 10, 10, 8),
            CoalesceAction::Continue
        );
        // Overlapping multi-line entry breaks scan
        assert_eq!(
            classify_coalesce_entry(false, 4, 8, 3, 10, 10, 5),
            CoalesceAction::Break
        );
        // Changed line count breaks scan
        assert_eq!(
            classify_coalesce_entry(true, 5, 0, 1, 10, 11, 5),
            CoalesceAction::Break
        );
    }

    #[test]
    fn set_bottom_known_past_end_and_pending() {
        let entry = || Entry {
            next: core::ptr::null_mut(),
            top: 2,
            bottom: -1,
            line_count: -1,
            lines: core::ptr::null_mut(),
            size: 0,
        };
        let mut e = entry();
        assert!(!set_bottom(&mut e, 10, 4, 7));
        assert_eq!((e.bottom, e.line_count), (7, -1));
        let mut e = entry();
        assert!(!set_bottom(&mut e, 10, 11, 0));
        assert_eq!((e.bottom, e.line_count), (0, -1));
        let mut e = entry();
        assert!(set_bottom(&mut e, 10, 4, 0));
        assert_eq!((e.bottom, e.line_count), (-1, 10));
    }
}
