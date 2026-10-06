//! Native U_DEBUG tree validation uses explicit counters and field offsets.
use super::*;
#[repr(C)]
pub struct DebugHost {
    pub undo: *const UndoHost,
    pub header_count: *mut i32,
    pub seen_newest: *mut i32,
    pub seen_current: *mut i32,
    pub header_magic: i32,
    pub entry_magic: i32,
    pub message: unsafe extern "C-unwind" fn(i32, *const c_void, *const c_void, i64, i64),
}
/// # Safety
/// Debug host and Native tree are live, with magic offsets enabled.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_check_tree(
    header: *mut Header,
    next: *mut Header,
    alternate_previous: *mut Header,
    host: *const DebugHost,
) {
    unsafe {
        if header.is_null() {
            return;
        }
        let h = &*host;
        let u = &*h.undo;
        *h.header_count += 1;
        let b = current(u);
        if header == *field::<*mut Header>(b, u.current) {
            *h.seen_current += 1;
            if *h.seen_current > 1 {
                (h.message)(0, ptr::null(), ptr::null(), 0, 0);
                return;
            }
        }
        if header == *field::<*mut Header>(b, u.newest) {
            *h.seen_newest += 1;
            if *h.seen_newest > 1 {
                (h.message)(1, ptr::null(), ptr::null(), 0, 0);
                return;
            }
        }
        if *field::<i32>(header.cast(), u.header_magic) != h.header_magic {
            (h.message)(2, ptr::null(), ptr::null(), 0, 0);
        } else {
            if (*header).next.pointer != next {
                (h.message)(3, next.cast(), (*header).next.pointer.cast(), 0, 0);
            }
            if (*header).alternate_previous.pointer != alternate_previous {
                (h.message)(
                    4,
                    alternate_previous.cast(),
                    (*header).alternate_previous.pointer.cast(),
                    0,
                    0,
                );
            }
            let mut entry = (*header).entry;
            while !entry.is_null() {
                if *field::<i32>(entry.cast(), u.entry_magic) != h.entry_magic {
                    (h.message)(5, ptr::null(), ptr::null(), 0, 0);
                    break;
                }
                entry = (*entry).next;
            }
            reovim_undo_check_tree(
                (*header).alternate.pointer,
                (*header).next.pointer,
                header,
                host,
            );
            reovim_undo_check_tree((*header).previous.pointer, header, ptr::null_mut(), host);
        }
    }
}
/// # Safety
/// Native U_DEBUG offsets and counter pointers are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_check(may_be_null: bool, host: *const DebugHost) {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        *h.seen_newest = 0;
        *h.seen_current = 0;
        *h.header_count = 0;
        reovim_undo_check_tree(
            *field::<*mut Header>(current(u), u.oldest),
            ptr::null_mut(),
            ptr::null_mut(),
            host,
        );
        let b = current(u);
        if *h.seen_newest == 0
            && !(*field::<*mut Header>(b, u.oldest)).is_null()
            && !(may_be_null && (*field::<*mut Header>(b, u.newest)).is_null())
        {
            (h.message)(
                6,
                (*field::<*mut Header>(b, u.newest)).cast(),
                ptr::null(),
                0,
                0,
            );
        }
        if !(*field::<*mut Header>(b, u.current)).is_null() && *h.seen_current == 0 {
            (h.message)(
                7,
                (*field::<*mut Header>(b, u.current)).cast(),
                ptr::null(),
                0,
                0,
            );
        }
        let expected = *field::<i32>(b, u.count);
        if *h.header_count != expected {
            (h.message)(
                8,
                ptr::null(),
                ptr::null(),
                i64::from(*h.header_count),
                i64::from(expected),
            );
        }
    }
}
