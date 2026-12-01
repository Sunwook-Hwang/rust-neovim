//! Undo summaries and leaf listing share Native localized output services.
use super::{retired, *};
use crate::garray::{self, ArrayHost, GArray};
/// # Safety
/// Output has capacity bytes, capacity is nonzero; Native time/localization providers are live.
pub unsafe fn format_time(out: *mut u8, capacity: usize, stamp: i64) {
    unsafe {
        let clock = crate::ffi::libc_ext::time;
        if (clock)(ptr::null_mut()) - stamp >= 100 {
            let format = if (clock)(ptr::null_mut()) - stamp < 43200 {
                c"%H:%M:%S"
            } else {
                c"%Y/%m/%d %H:%M:%S"
            };
            if retired::reovim_undo_native_calendar(out, capacity, stamp, format.as_ptr().cast())
                == 0
            {
                *out = 0;
            }
        } else {
            retired::reovim_undo_native_seconds(out, capacity, (clock)(ptr::null_mut()) - stamp);
        }
    }
}
/// # Safety
/// Undo counters/current tree and window links satisfy the Native completion contract.
pub unsafe fn undo_end(mut did_undo: bool, absolute: bool, quiet: bool) {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let w = &*u.window();
        if *(&raw const crate::startup::globals_retired::fdo_flags).cast::<u32>()
            & retired::FDO_FLAG_UNDO
            != 0
            && *(&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
        {
            retired::foldOpenCursor();
        }
        if quiet
            || *(&raw const crate::startup::globals_retired::global_busy).cast::<i32>() != 0
            || !retired::messaging()
        {
            return;
        }
        if (*state(current(u), u)).flags & 1 != 0 {
            retired::u_newcount -= 1;
        }
        retired::u_oldcount -= retired::u_newcount;
        let kind = match retired::u_oldcount {
            -1 => 0,
            n if n < 0 => 1,
            1 => 2,
            n if n > 1 => 3,
            _ => {
                retired::u_oldcount = retired::u_newcount;
                if retired::u_newcount == 1 { 4 } else { 5 }
            }
        };
        let cur = *field::<*mut Header>(current(u), B_U_CURHEAD);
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
            *field::<*mut Header>(current(u), B_U_NEWHEAD)
        };
        let mut text = [0u8; 80];
        if !header.is_null() {
            format_time(text.as_mut_ptr(), text.len(), (*header).time);
        }
        let mut win = *w.first_win();
        while !win.is_null() {
            if *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == current(u)
                && *field::<i64>(win, crate::value::window::WIN_CONCEAL) > 0
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                    win,
                    crate::value::window::UPDATE_INVALID,
                );
            }
            win = *field(win, crate::value::window::WIN_NEXT);
        }
        if *w.visual_active() {
            retired::check_pos(current(u), w.visual());
        }
        retired::reovim_undo_native_summary(
            kind,
            i64::from(retired::u_oldcount).abs(),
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
pub unsafe fn undo_list() {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let array: *const ArrayHost = crate::garray::array_host();
        let io_buffer: *mut u8 = (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>();
        let io_capacity = retired::IOSIZE;
        let mut changes = 1;
        retired::lastmark = retired::lastmark.wrapping_add(1);
        let mark = retired::lastmark;
        retired::lastmark = retired::lastmark.wrapping_add(1);
        let no_mark = retired::lastmark;
        let mut storage = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(array, storage.as_mut_ptr(), size_of::<*mut u8>() as i32, 20);
        let mut storage = storage.assume_init();
        let mut header = *field::<*mut Header>(current(u), B_U_OLDHEAD);
        while !header.is_null() {
            if (*header).previous.pointer.is_null()
                && (*header).walk != mark
                && (*header).walk != no_mark
            {
                retired::reovim_undo_native_leaf_prefix(
                    io_buffer,
                    io_capacity,
                    (*header).sequence,
                    changes,
                );
                let len = string_len(io_buffer);
                format_time(io_buffer.add(len), io_capacity - len, (*header).time);
                if (*header).save_number > 0 {
                    while string_len(io_buffer) < 33 {
                        let len = string_len(io_buffer);
                        if len + 1 < io_capacity {
                            *io_buffer.add(len) = b' ';
                            *io_buffer.add(len + 1) = 0;
                        } else {
                            break;
                        }
                    }
                    retired::reovim_undo_native_leaf_saved(
                        io_buffer,
                        io_capacity,
                        (*header).save_number,
                    );
                }
                garray::reovim_ga_grow(array, &raw mut storage, 1);
                *storage.data.cast::<*mut u8>().add(storage.len as usize) =
                    allocation::reovim_xstrdup(io_buffer, u.allocation());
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
        retired::msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        if storage.len == 0 {
            retired::reovim_undo_native_list_message(false);
        } else {
            (*array).sort(storage.data.cast(), storage.len);
            retired::msg_start();
            retired::reovim_undo_native_list_message(true);
            let mut i = 0;
            while i < storage.len && !*(*(*u.memline()).memfile()).interrupt() {
                retired::msg_putchar(10);
                if *(*(*u.memline()).memfile()).interrupt() {
                    break;
                }
                retired::msg_puts(*storage.data.cast::<*mut u8>().add(i as usize));
                i += 1;
            }
            retired::msg_end();
            garray::reovim_ga_clear_strings(array, &raw mut storage);
        }
    }
}
