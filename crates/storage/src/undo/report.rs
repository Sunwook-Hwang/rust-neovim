//! Undo summaries and leaf listing share Native localized output services.
use super::{retired, *};
use reovim_base::garray::{self, GArray};

/// Formatting strategy for an undo timestamp relative to the current wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimeFormat {
    SecondsAgo(i64),
    TimeOfDay,
    FullDateTime,
}

#[inline]
fn classify_time_delta(now: i64, stamp: i64) -> TimeFormat {
    let delta = now - stamp;
    if delta < 100 {
        TimeFormat::SecondsAgo(delta)
    } else if delta < 43200 {
        TimeFormat::TimeOfDay
    } else {
        TimeFormat::FullDateTime
    }
}

/// Computes the `(summary_kind, updated_oldcount)` pair for `undo_end`.
#[inline]
fn classify_undo_summary(oldcount: i32, newcount: i32) -> (i32, i32) {
    let diff = oldcount - newcount;
    match diff {
        -1 => (0, diff),
        n if n < 0 => (1, diff),
        1 => (2, diff),
        n if n > 1 => (3, diff),
        _ => (if newcount == 1 { 4 } else { 5 }, newcount),
    }
}

/// Pads a NUL-terminated string inside `buf` with ASCII spaces up to `target_len`, preserving the
/// NUL terminator and never exceeding `buf.len() - 1`.
fn pad_cstr_with_spaces(buf: &mut [u8], target_len: usize) {
    if buf.is_empty() {
        return;
    }
    let cur_len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len() - 1);
    let max_len = target_len.min(buf.len() - 1);
    if cur_len < max_len {
        buf[cur_len..max_len].fill(b' ');
        buf[max_len] = 0;
    }
}

/// # Safety
/// Output has capacity bytes, capacity is nonzero; Native time/localization providers are live.
pub unsafe fn format_time(out: *mut u8, capacity: usize, stamp: i64) {
    // SAFETY: Caller guarantees `out` points to `capacity > 0` writable bytes and Native time
    // providers are initialized.
    unsafe {
        let now = reovim_base::libc_ext::time(ptr::null_mut());
        match classify_time_delta(now, stamp) {
            TimeFormat::SecondsAgo(delta) => {
                retired::reovim_undo_native_seconds(out, capacity, delta);
            }
            TimeFormat::TimeOfDay => {
                if retired::reovim_undo_native_calendar(
                    out,
                    capacity,
                    stamp,
                    c"%H:%M:%S".as_ptr().cast(),
                ) == 0
                {
                    *out = 0;
                }
            }
            TimeFormat::FullDateTime => {
                if retired::reovim_undo_native_calendar(
                    out,
                    capacity,
                    stamp,
                    c"%Y/%m/%d %H:%M:%S".as_ptr().cast(),
                ) == 0
                {
                    *out = 0;
                }
            }
        }
    }
}

/// # Safety
/// Undo counters/current tree and window links satisfy the Native completion contract.
pub unsafe fn undo_end(mut did_undo: bool, absolute: bool, quiet: bool) {
    // SAFETY: Caller guarantees current buffer, undo tree, window list, and editor globals are live.
    unsafe {
        if *super::retired::global_ptr::<u32>(11) & retired::FDO_FLAG_UNDO != 0
            && *super::retired::global_ptr::<bool>(8)
        {
            retired::foldOpenCursor();
        }
        if quiet || reovim_base::editor_globals::global_busy() != 0 || !retired::messaging() {
            return;
        }
        if (*state(current())).flags & 1 != 0 {
            retired::add_u_newcount(-1);
        }
        let newcount = retired::get_u_newcount();
        let (kind, oldcount) = classify_undo_summary(retired::get_u_oldcount(), newcount);
        retired::set_u_oldcount(oldcount);
        let cur = current_buf().read(buf::U_CURHEAD).cast::<Header>();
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
            current_buf().read(buf::U_NEWHEAD).cast::<Header>()
        };
        let mut text = [0u8; 80];
        if !header.is_null() {
            format_time(text.as_mut_ptr(), text.len(), (*header).time);
        }
        for win in
            WindowIter::from_raw(*crate::upcalls::reovim_upcall_l2_undo_global_ptr(23).cast())
        {
            if win.read(win::BUFFER) == current() && win.read(win::CONCEAL) > 0 {
                crate::upcalls::reovim_upcall_l6s_redraw_later(win.as_ptr(), UPDATE_INVALID);
            }
        }
        if *retired::global_ptr::<bool>(12) {
            retired::check_pos(current(), retired::global_ptr::<Position>(13));
        }
        retired::reovim_undo_native_summary(
            kind,
            i64::from(oldcount).abs(),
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
    // SAFETY: Caller guarantees current buffer's undo tree is well formed and `IObuff` has
    // `IOSIZE` writable bytes.
    unsafe {
        let io_buffer: *mut u8 = super::retired::global_ptr::<u8>(9);
        let io_capacity = retired::IOSIZE;
        let mut changes = 1;
        let mark = retired::next_lastmark();
        let no_mark = retired::next_lastmark();
        let mut storage = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(storage.as_mut_ptr(), size_of::<*mut u8>() as i32, 20);
        let mut storage = storage.assume_init();
        let mut header = current_buf().read(buf::U_OLDHEAD).cast::<Header>();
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
                    let io_slice = core::slice::from_raw_parts_mut(io_buffer, io_capacity);
                    pad_cstr_with_spaces(io_slice, 33);
                    retired::reovim_undo_native_leaf_saved(
                        io_buffer,
                        io_capacity,
                        (*header).save_number,
                    );
                }
                garray::reovim_ga_grow(&raw mut storage, 1);
                *storage.data.cast::<*mut u8>().add(storage.len as usize) =
                    allocation::reovim_xstrdup(io_buffer);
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
            reovim_base::array_host::sort(storage.data.cast(), storage.len);
            retired::msg_start();
            retired::reovim_undo_native_list_message(true);
            let items =
                core::slice::from_raw_parts(storage.data.cast::<*mut u8>(), storage.len as usize);
            for &item in items {
                if *crate::memfile::interrupt() {
                    break;
                }
                retired::msg_putchar(10);
                if *crate::memfile::interrupt() {
                    break;
                }
                retired::msg_puts(item);
            }
            retired::msg_end();
            garray::reovim_ga_clear_strings(&raw mut storage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_time_delta_thresholds() {
        assert_eq!(classify_time_delta(1000, 950), TimeFormat::SecondsAgo(50));
        assert_eq!(classify_time_delta(1000, 901), TimeFormat::SecondsAgo(99));
        assert_eq!(classify_time_delta(1000, 900), TimeFormat::TimeOfDay);
        assert_eq!(
            classify_time_delta(50000, 50000 - 43199),
            TimeFormat::TimeOfDay
        );
        assert_eq!(
            classify_time_delta(50000, 50000 - 43200),
            TimeFormat::FullDateTime
        );
    }

    #[test]
    fn classify_undo_summary_cases() {
        assert_eq!(classify_undo_summary(0, 1), (0, -1));
        assert_eq!(classify_undo_summary(0, 3), (1, -3));
        assert_eq!(classify_undo_summary(2, 1), (2, 1));
        assert_eq!(classify_undo_summary(5, 2), (3, 3));
        assert_eq!(classify_undo_summary(1, 1), (4, 1));
        assert_eq!(classify_undo_summary(2, 2), (5, 2));
    }

    #[test]
    fn pad_cstr_with_spaces_pads_safely() {
        let mut buf = [0u8; 10];
        buf[..3].copy_from_slice(b"abc");
        pad_cstr_with_spaces(&mut buf, 6);
        assert_eq!(&buf[..7], b"abc   \0");

        // Never overflows buffer capacity
        let mut small = [0u8; 5];
        small[..2].copy_from_slice(b"hi");
        pad_cstr_with_spaces(&mut small, 33);
        assert_eq!(&small, b"hi  \0");
    }
}
