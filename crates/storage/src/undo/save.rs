//! Undo saves keep branching and duplicate-line coalescing inside Rust.
use super::*;
// `buf_T` field offsets (buffer_defs.h).
pub const B_NEW_CHANGE: usize = 5588;
pub const B_NAMEDM: usize = 384;
pub const B_VISUAL: usize = 1424;
pub const B_U_SEQ_LAST: usize = 7784;
pub const B_U_SEQ_CUR: usize = 7792;
pub const B_U_TIME_CUR: usize = 7800;

#[repr(C)]
pub struct SaveHost(pub u8);

impl SaveHost {
    #[inline(always)]
    pub fn undo(&self) -> *const UndoHost {
        &super::retired::reovim_storage_undo_host
    }
    #[inline(always)]
    pub fn undo_undoes(&self) -> bool {
        super::retired::get_undo_undoes()
    }
    #[inline(always)]
    pub fn set_undo_undoes(&self, v: bool) {
        super::retired::set_undo_undoes(v);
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
    host: *const SaveHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let u = &*h.undo();
        if !reload {
            if !reovim_undo_allowed(b, u) {
                return 0;
            }
            if b == current(u) {
                super::retired::change_warning(b, 0);
            }
            if bottom > (*state(b, u)).count + 1 {
                super::retired::reovim_undo_native_error(5);
                return 0;
            }
        }
        super::retired::reovim_undo_native_check(false);
        let size = bottom - top - 1;
        if *field::<bool>(b, B_U_SYNCED) {
            *field::<bool>(b, B_NEW_CHANGE) = true;
            let header = if reovim_undo_level(b, u) >= 0 {
                let p = allocation::reovim_xmalloc(size_of::<Header>(), u.allocation())
                    .cast::<Header>();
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
            let mut old = *field::<*mut Header>(b, B_U_CURHEAD);
            if !old.is_null() {
                *field::<*mut Header>(b, B_U_NEWHEAD) = (*old).next.pointer;
                *field::<*mut Header>(b, B_U_CURHEAD) = ptr::null_mut();
            }
            while i64::from(*field::<i32>(b, B_U_NUMHEAD)) > reovim_undo_level(b, u)
                && !(*field::<*mut Header>(b, B_U_OLDHEAD)).is_null()
            {
                let mut remove = *field::<*mut Header>(b, B_U_OLDHEAD);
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
                super::retired::reovim_undo_native_check(true);
            }
            if header.is_null() {
                if !old.is_null() {
                    reovim_undo_free_branch(b, old, ptr::null_mut(), u);
                }
                *field::<bool>(b, B_U_SYNCED) = false;
                return 1;
            }
            (*header).previous.pointer = ptr::null_mut();
            (*header).next.pointer = *field::<*mut Header>(b, B_U_NEWHEAD);
            (*header).alternate.pointer = old;
            if !old.is_null() {
                (*header).alternate_previous.pointer = (*old).alternate_previous.pointer;
                if !(*header).alternate_previous.pointer.is_null() {
                    (*(*header).alternate_previous.pointer).alternate.pointer = header;
                }
                (*old).alternate_previous.pointer = header;
                if *field::<*mut Header>(b, B_U_OLDHEAD) == old {
                    *field::<*mut Header>(b, B_U_OLDHEAD) = header;
                }
            } else {
                (*header).alternate_previous.pointer = ptr::null_mut();
            }
            let newest = *field::<*mut Header>(b, B_U_NEWHEAD);
            if !newest.is_null() {
                (*newest).previous.pointer = header;
            }
            *field::<i32>(b, B_U_SEQ_LAST) += 1;
            (*header).sequence = *field::<i32>(b, B_U_SEQ_LAST);
            *field::<i32>(b, B_U_SEQ_CUR) = (*header).sequence;
            (*header).time = reovim_base::libc_ext::time(ptr::null_mut());
            (*header).save_number = 0;
            *field::<i64>(b, B_U_TIME_CUR) = (*header).time + 1;
            (*header).walk = 0;
            (*header).entry = ptr::null_mut();
            (*header).bottom_entry = ptr::null_mut();
            (*header).cursor = *cursor(u);
            (*header).cursor_column = if crate::upcalls::reovim_upcall_l2_undo_virtual_active(
                *(*u.window()).current_win(),
            ) && (*cursor(u)).extra > 0
            {
                crate::upcalls::reovim_upcall_l5c_getviscol()
            } else {
                -1
            };
            (*header).flags = i32::from(*field::<i32>(b, super::window::BUFFER_CHANGED_FLAG) != 0)
                + if (*state(b, u)).flags & 1 != 0 { 2 } else { 0 };
            let marks = field::<Mark>(b, B_NAMEDM);
            reovim_undo_clear_mark_data(marks, u);
            ptr::copy(marks, ptr::addr_of_mut!((*header).marks).cast(), 26);
            (*header).visual = *field::<Visual>(b, B_VISUAL);
            *field::<*mut Header>(b, B_U_NEWHEAD) = header;
            if (*field::<*mut Header>(b, B_U_OLDHEAD)).is_null() {
                *field::<*mut Header>(b, B_U_OLDHEAD) = header;
            }
            *field::<i32>(b, B_U_NUMHEAD) += 1;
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
                    let newest = *field::<*mut Header>(b, B_U_NEWHEAD);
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
                            *field::<bool>(b, B_U_SYNCED) = false;
                            (*previous).next = (*e).next;
                            (*e).next = (*(*field::<*mut Header>(b, B_U_NEWHEAD))).entry;
                            (*(*field::<*mut Header>(b, B_U_NEWHEAD))).entry = e;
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
        let e = allocation::reovim_xcalloc(1, size_of::<Entry>(), u.allocation()).cast::<Entry>();
        (*e).size = size;
        (*e).top = top;
        if size > 0 {
            (*e).lines =
                allocation::reovim_xmalloc(size_of::<*mut u8>() * size as usize, u.allocation())
                    .cast();
            for i in 0..size {
                let m = &*(*u.memline()).memfile();
                super::retired::fast_breakcheck();
                if *m.interrupt() {
                    reovim_undo_free_entry(e, i, u);
                    return 0;
                }
                *(*e).lines.add(i as usize) = reovim_undo_copy_line(b, top + 1 + i, u);
            }
        }
        set_bottom(b, e, bottom, new_bottom, u);
        let newest = *field::<*mut Header>(b, B_U_NEWHEAD);
        (*e).next = (*newest).entry;
        (*newest).entry = e;
        if reload {
            (*newest).flags |= 4;
        }
        *field::<bool>(b, B_U_SYNCED) = false;
        h.set_undo_undoes(false);
        super::retired::reovim_undo_native_check(false);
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
            (*(*field::<*mut Header>(b, B_U_NEWHEAD))).bottom_entry = e;
        }
    }
}

// SAFETY: `SaveHost` is a stateless marker descriptor.
unsafe impl Sync for SaveHost {}
