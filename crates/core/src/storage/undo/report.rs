//! Undo summaries and leaf listing share Native localized output services.
use super::{time::TimeHost, *};
use crate::garray::{self, ArrayHost, GArray};
#[repr(C)]
pub struct ReportHost {
    pub time: *const TimeHost,
    pub array: *const ArrayHost,
    pub fold_flags: *const u32,
    pub undo_fold_flag: u32,
    pub typed: *const bool,
    pub busy: *const i32,
    pub io_buffer: *mut u8,
    pub io_capacity: usize,
    pub messaging: unsafe extern "C" fn() -> bool,
    pub open_fold: unsafe extern "C-unwind" fn(),
    pub check_position: unsafe extern "C" fn(*mut c_void, *mut Position),
    pub calendar: unsafe extern "C" fn(*mut u8, usize, i64, *const u8) -> usize,
    pub seconds: unsafe extern "C" fn(*mut u8, usize, i64),
    pub summary: unsafe extern "C-unwind" fn(i32, i64, bool, i32, *const u8),
    pub leaf_prefix: unsafe extern "C" fn(*mut u8, usize, i32, i32),
    pub leaf_saved: unsafe extern "C" fn(*mut u8, usize, i32),
    pub start: unsafe extern "C" fn(),
    pub put: unsafe extern "C-unwind" fn(*const u8),
    pub character: unsafe extern "C-unwind" fn(i32),
    pub end: unsafe extern "C" fn() -> bool,
    pub list_message: unsafe extern "C-unwind" fn(bool),
}
unsafe fn undo_host(h: &ReportHost) -> &UndoHost {
    unsafe { &*(*(*h.time).replay).undo }
}
/// # Safety
/// Output has capacity bytes, capacity is nonzero; Native time/localization providers are live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_format_time(
    out: *mut u8,
    capacity: usize,
    stamp: i64,
    host: *const ReportHost,
) {
    unsafe {
        let h = &*host;
        let u = undo_host(h);
        let clock = (*u.save).clock;
        if (clock)(ptr::null_mut()) - stamp >= 100 {
            let format = if (clock)(ptr::null_mut()) - stamp < 43200 {
                c"%H:%M:%S"
            } else {
                c"%Y/%m/%d %H:%M:%S"
            };
            if (h.calendar)(out, capacity, stamp, format.as_ptr().cast()) == 0 {
                *out = 0;
            }
        } else {
            (h.seconds)(out, capacity, (clock)(ptr::null_mut()) - stamp);
        }
    }
}
/// # Safety
/// Undo counters/current tree and window links satisfy the Native completion contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_end(
    mut did_undo: bool,
    absolute: bool,
    quiet: bool,
    host: *const ReportHost,
) {
    unsafe {
        let h = &*host;
        let r = &*(*h.time).replay;
        let u = &*r.undo;
        let w = &*u.window;
        if *h.fold_flags & h.undo_fold_flag != 0 && *h.typed {
            (h.open_fold)();
        }
        if quiet || *h.busy != 0 || !(h.messaging)() {
            return;
        }
        if (*state(current(u), u)).flags & 1 != 0 {
            *r.new_count -= 1;
        }
        *r.old_count -= *r.new_count;
        let kind = match *r.old_count {
            -1 => 0,
            n if n < 0 => 1,
            1 => 2,
            n if n > 1 => 3,
            _ => {
                *r.old_count = *r.new_count;
                if *r.new_count == 1 { 4 } else { 5 }
            }
        };
        let cur = *field::<*mut Header>(current(u), u.current);
        let header = if !cur.is_null() {
            if absolute && !(*cur).next.pointer.is_null() {
                did_undo = false;
                (*cur).next.pointer
            } else if did_undo {
                cur
            } else {
                (*cur).next.pointer
            }
        } else {
            *field::<*mut Header>(current(u), u.newest)
        };
        let mut text = [0u8; 80];
        if !header.is_null() {
            reovim_undo_format_time(text.as_mut_ptr(), text.len(), (*header).time, h);
        }
        let mut win = *field::<*mut c_void>(*w.current_tab, w.tab_first);
        while !win.is_null() {
            if *field::<*mut c_void>(win, w.win_buffer) == current(u)
                && *field::<i64>(win, w.win_conceal) > 0
            {
                ((*(*u.change).views).redraw)(win, w.update_invalid);
            }
            win = *field(win, w.win_next);
        }
        if *w.visual_active {
            (h.check_position)(current(u), w.visual);
        }
        (h.summary)(
            kind,
            i64::from(*r.old_count).abs(),
            did_undo,
            if header.is_null() {
                0
            } else {
                (*header).sequence
            },
            text.as_ptr(),
        );
    }
}
/// # Safety
/// Undo tree is well formed; IO buffer and array allocator remain live during list rendering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_list(host: *const ReportHost) {
    unsafe {
        let h = &*host;
        let t = &*h.time;
        let r = &*t.replay;
        let u = &*r.undo;
        let mut changes = 1;
        *t.last_mark = (*t.last_mark).wrapping_add(1);
        let mark = *t.last_mark;
        *t.last_mark = (*t.last_mark).wrapping_add(1);
        let no_mark = *t.last_mark;
        let mut storage = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(
            h.array,
            storage.as_mut_ptr(),
            size_of::<*mut u8>() as i32,
            20,
        );
        let mut storage = storage.assume_init();
        let mut header = *field::<*mut Header>(current(u), u.oldest);
        while !header.is_null() {
            if (*header).previous.pointer.is_null()
                && (*header).walk != mark
                && (*header).walk != no_mark
            {
                (h.leaf_prefix)(h.io_buffer, h.io_capacity, (*header).sequence, changes);
                let len = string_len(h.io_buffer);
                reovim_undo_format_time(
                    h.io_buffer.add(len),
                    h.io_capacity - len,
                    (*header).time,
                    h,
                );
                if (*header).save_number > 0 {
                    while string_len(h.io_buffer) < 33 {
                        let len = string_len(h.io_buffer);
                        if len + 1 < h.io_capacity {
                            *h.io_buffer.add(len) = b' ';
                            *h.io_buffer.add(len + 1) = 0;
                        } else {
                            break;
                        }
                    }
                    (h.leaf_saved)(h.io_buffer, h.io_capacity, (*header).save_number);
                }
                garray::reovim_ga_grow(h.array, &raw mut storage, 1);
                *storage.data.cast::<*mut u8>().add(storage.len as usize) =
                    allocation::reovim_xstrdup(h.io_buffer, u.allocation);
                storage.len += 1;
            }
            (*header).walk = mark;
            let unseen = |p: *mut Header| !p.is_null() && (*p).walk != no_mark && (*p).walk != mark;
            if unseen((*header).previous.pointer) {
                header = (*header).previous.pointer;
                changes += 1;
            } else if unseen((*header).alternate.pointer) {
                header = (*header).alternate.pointer;
            } else if (*header).alternate_previous.pointer.is_null()
                && unseen((*header).next.pointer)
            {
                header = (*header).next.pointer;
                changes -= 1;
            } else {
                (*header).walk = no_mark;
                if !(*header).alternate_previous.pointer.is_null() {
                    header = (*header).alternate_previous.pointer;
                } else {
                    header = (*header).next.pointer;
                    changes -= 1;
                }
            }
        }
        (r.kind)(c"list_cmd".as_ptr().cast());
        if storage.len == 0 {
            (h.list_message)(false);
        } else {
            ((*h.array).sort)(storage.data.cast(), storage.len);
            (h.start)();
            (h.list_message)(true);
            let mut i = 0;
            while i < storage.len && !*(*(*u.memline).memfile).interrupt {
                (h.character)(10);
                if *(*(*u.memline).memfile).interrupt {
                    break;
                }
                (h.put)(*storage.data.cast::<*mut u8>().add(i as usize));
                i += 1;
            }
            (h.end)();
            garray::reovim_ga_clear_strings(h.array, &raw mut storage);
        }
    }
}
