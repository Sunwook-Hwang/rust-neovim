//! Undo saves keep branching and duplicate-line coalescing inside Rust.
use super::*;
#[repr(C)]
pub struct SaveHost {
    pub undo: *const UndoHost,
    pub new_change: usize,
    pub marks: usize,
    pub visual: usize,
    pub sequence_last: usize,
    pub sequence_current: usize,
    pub time_current: usize,
    pub undo_undoes: *mut bool,
    pub warning: unsafe extern "C-unwind" fn(*mut c_void, i32),
    pub clock: unsafe extern "C" fn(*mut i64) -> i64,
    pub breakcheck: unsafe extern "C" fn(),
    pub check: unsafe extern "C-unwind" fn(bool),
}
/// # Safety
/// Buffer and bounds follow the Native undo save contract; callbacks may reload its text.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_save_common(
    b: *mut c_void,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    reload: bool,
    host: *const SaveHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        if !reload {
            if !reovim_undo_allowed(b, u) {
                return 0;
            }
            if b == current(u) {
                (h.warning)(b, 0);
            }
            if bottom > (*state(b, u)).count + 1 {
                (u.error)(5);
                return 0;
            }
        }
        (h.check)(false);
        let size = bottom - top - 1;
        if *field::<bool>(b, u.synced) {
            *field::<bool>(b, h.new_change) = true;
            let header = if reovim_undo_level(b, u) >= 0 {
                let p =
                    allocation::reovim_xmalloc(size_of::<Header>(), u.allocation).cast::<Header>();
                ptr::write(
                    &raw mut (*p).extmarks,
                    Vector {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    },
                );
                if u.header_magic != usize::MAX {
                    *field::<i32>(p.cast(), u.header_magic) = 0x18dade;
                }
                p
            } else {
                ptr::null_mut()
            };
            let mut old = *field::<*mut Header>(b, u.current);
            if !old.is_null() {
                *field::<*mut Header>(b, u.newest) = (*old).next.pointer;
                *field::<*mut Header>(b, u.current) = ptr::null_mut();
            }
            while i64::from(*field::<i32>(b, u.count)) > reovim_undo_level(b, u)
                && !(*field::<*mut Header>(b, u.oldest)).is_null()
            {
                let mut remove = *field::<*mut Header>(b, u.oldest);
                if remove == old {
                    reovim_undo_free_branch(b, remove, &raw mut old, u);
                } else if (*remove).alternate.pointer.is_null() {
                    reovim_undo_free_header(b, remove, &raw mut old, u);
                } else {
                    while !(*remove).alternate.pointer.is_null() {
                        remove = (*remove).alternate.pointer;
                    }
                    reovim_undo_free_branch(b, remove, &raw mut old, u);
                }
                (h.check)(true);
            }
            if header.is_null() {
                if !old.is_null() {
                    reovim_undo_free_branch(b, old, ptr::null_mut(), u);
                }
                *field::<bool>(b, u.synced) = false;
                return 1;
            }
            (*header).previous.pointer = ptr::null_mut();
            (*header).next.pointer = *field::<*mut Header>(b, u.newest);
            (*header).alternate.pointer = old;
            if !old.is_null() {
                (*header).alternate_previous.pointer = (*old).alternate_previous.pointer;
                if !(*header).alternate_previous.pointer.is_null() {
                    (*(*header).alternate_previous.pointer).alternate.pointer = header;
                }
                (*old).alternate_previous.pointer = header;
                if *field::<*mut Header>(b, u.oldest) == old {
                    *field::<*mut Header>(b, u.oldest) = header;
                }
            } else {
                (*header).alternate_previous.pointer = ptr::null_mut();
            }
            let newest = *field::<*mut Header>(b, u.newest);
            if !newest.is_null() {
                (*newest).previous.pointer = header;
            }
            *field::<i32>(b, h.sequence_last) += 1;
            (*header).sequence = *field::<i32>(b, h.sequence_last);
            *field::<i32>(b, h.sequence_current) = (*header).sequence;
            (*header).time = (h.clock)(ptr::null_mut());
            (*header).save_number = 0;
            *field::<i64>(b, h.time_current) = (*header).time + 1;
            (*header).walk = 0;
            (*header).entry = ptr::null_mut();
            (*header).bottom_entry = ptr::null_mut();
            (*header).cursor = *cursor(u);
            (*header).cursor_column = if ((*u.window).virtual_active)(*(*u.window).current_win)
                && (*cursor(u)).extra > 0
            {
                ((*u.change).visual_column)()
            } else {
                -1
            };
            (*header).flags = i32::from(*field::<i32>(b, (*u.window).buffer_changed_flag) != 0)
                + if (*state(b, u)).flags & 1 != 0 { 2 } else { 0 };
            let marks = field::<Mark>(b, h.marks);
            reovim_undo_clear_mark_data(marks, u);
            ptr::copy(marks, ptr::addr_of_mut!((*header).marks).cast(), 26);
            (*header).visual = *field::<Visual>(b, h.visual);
            *field::<*mut Header>(b, u.newest) = header;
            if (*field::<*mut Header>(b, u.oldest)).is_null() {
                *field::<*mut Header>(b, u.oldest) = header;
            }
            *field::<i32>(b, u.count) += 1;
        } else {
            if reovim_undo_level(b, u) < 0 {
                return 1;
            }
            if size == 1 {
                let mut e = reovim_undo_head_entry(b, u);
                let mut previous: *mut Entry = ptr::null_mut();
                for i in 0..10 {
                    if e.is_null() {
                        break;
                    }
                    let newest = *field::<*mut Header>(b, u.newest);
                    let count = (*state(b, u)).count;
                    if (if (*newest).bottom_entry != e {
                        (*e).top + (*e).size + 1
                            != if (*e).bottom == 0 {
                                count + 1
                            } else {
                                (*e).bottom
                            }
                    } else {
                        (*e).line_count != count
                    }) || ((*e).size > 1
                        && top >= (*e).top
                        && top + 2 <= (*e).top + (*e).size + 1)
                    {
                        break;
                    }
                    if (*e).size == 1 && (*e).top == top {
                        if i > 0 {
                            reovim_undo_bottom(b, u);
                            *field::<bool>(b, u.synced) = false;
                            (*previous).next = (*e).next;
                            (*e).next = (*(*field::<*mut Header>(b, u.newest))).entry;
                            (*(*field::<*mut Header>(b, u.newest))).entry = e;
                        }
                        set_bottom(b, e, bottom, new_bottom, u);
                        return 1;
                    }
                    previous = e;
                    e = (*e).next;
                }
            }
            reovim_undo_bottom(b, u);
        }
        let e = allocation::reovim_xcalloc(1, size_of::<Entry>(), u.allocation).cast::<Entry>();
        if u.entry_magic != usize::MAX {
            *field::<i32>(e.cast(), u.entry_magic) = 0xabc123;
        }
        (*e).size = size;
        (*e).top = top;
        set_bottom(b, e, bottom, new_bottom, u);
        if size > 0 {
            (*e).lines =
                allocation::reovim_xmalloc(size_of::<*mut u8>() * size as usize, u.allocation)
                    .cast();
            for i in 0..size {
                let m = &*(*u.memline).memfile;
                (h.breakcheck)();
                if *m.interrupt {
                    reovim_undo_free_entry(e, i, u);
                    return 0;
                }
                *(*e).lines.add(i as usize) = reovim_undo_copy_line(b, top + 1 + i, u);
            }
        }
        let newest = *field::<*mut Header>(b, u.newest);
        (*e).next = (*newest).entry;
        (*newest).entry = e;
        if reload {
            (*newest).flags |= 4;
        }
        *field::<bool>(b, u.synced) = false;
        *h.undo_undoes = false;
        (h.check)(false);
        1
    }
}
unsafe fn set_bottom(b: *mut c_void, e: *mut Entry, bottom: i32, new_bottom: i32, u: &UndoHost) {
    unsafe {
        if new_bottom != 0 {
            (*e).bottom = new_bottom;
        } else if bottom > (*state(b, u)).count {
            (*e).bottom = 0;
        } else {
            (*e).line_count = (*state(b, u)).count;
            (*(*field::<*mut Header>(b, u.newest))).bottom_entry = e;
        }
    }
}
