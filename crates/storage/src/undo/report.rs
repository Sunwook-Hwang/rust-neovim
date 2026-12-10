//! Undo summaries and leaf listing share Native localized output services.
use super::{retired, *};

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

fn format_time_slice(dst: &mut [u8], stamp: i64) {
    if dst.is_empty() {
        return;
    }
    // SAFETY: `time(null)` is thread-safe; `reovim_undo_native_calendar` writes a NUL-terminated string within `dst.len()`.
    unsafe {
        let now = reovim_base::libc_ext::time(ptr::null_mut());
        match classify_time_delta(now, stamp) {
            TimeFormat::SecondsAgo(delta) => {
                retired::format_seconds(dst, delta);
            }
            TimeFormat::TimeOfDay => {
                if retired::reovim_undo_native_calendar(
                    dst.as_mut_ptr(),
                    dst.len(),
                    stamp,
                    c"%H:%M:%S".as_ptr().cast(),
                ) == 0
                {
                    dst[0] = 0;
                }
            }
            TimeFormat::FullDateTime => {
                if retired::reovim_undo_native_calendar(
                    dst.as_mut_ptr(),
                    dst.len(),
                    stamp,
                    c"%Y/%m/%d %H:%M:%S".as_ptr().cast(),
                ) == 0
                {
                    dst[0] = 0;
                }
            }
        }
    }
}

/// # Safety
/// Output has capacity bytes, capacity is nonzero; Native time/localization providers are live.
pub unsafe fn format_time(out: *mut u8, capacity: usize, stamp: i64) {
    if capacity == 0 {
        return;
    }
    // SAFETY: Caller guarantees `out` points to `capacity > 0` writable bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    format_time_slice(dst, stamp);
}

pub fn undo_end(mut did_undo: bool, absolute: bool, quiet: bool) {
    // SAFETY: Current buffer, undo tree, window list, and editor globals are live on the main thread.
    unsafe {
        if *super::retired::global_ptr::<u32>(11) & retired::FDO_FLAG_UNDO != 0
            && reovim_base::editor_globals::key_typed()
        {
            retired::foldOpenCursor();
        }
        if quiet || reovim_base::editor_globals::global_busy() != 0 || !retired::messaging() {
            return;
        }
        let cur_buf = current_live_mut();
        if cur_buf.as_ref().read(buf::MLFLAGS) & 1 != 0 {
            retired::add_u_newcount(-1);
        }
        let newcount = retired::get_u_newcount();
        let (kind, oldcount) = classify_undo_summary(retired::get_u_oldcount(), newcount);
        retired::set_u_oldcount(oldcount);
        let cur = cur_buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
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
            cur_buf.as_ref().read(buf::U_NEWHEAD).cast::<Header>()
        };
        let mut text = [0u8; 80];
        if !header.is_null() {
            format_time_slice(&mut text, (*header).time);
        }
        for win in
            WindowIter::from_raw(*crate::upcalls::reovim_upcall_l2_undo_global_ptr(23).cast())
        {
            if win.read(win::BUFFER) == current() && win.read(win::CONCEAL) > 0 {
                crate::upcalls::reovim_upcall_l6s_redraw_later(win.as_ptr(), UPDATE_INVALID);
            }
        }
        if reovim_base::editor_globals::visual_active() {
            let mut visual = reovim_base::editor_globals::VISUAL.get();
            retired::check_pos(current(), &mut visual);
            reovim_base::editor_globals::VISUAL.set(visual);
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
/// Undo tree is well formed and Native messaging services are live during list rendering.
pub unsafe fn undo_list() {
    // SAFETY: Caller guarantees current buffer's undo tree is well formed on the main thread.
    unsafe {
        let mut line_buf = [0u8; 256];
        let mut changes = 1;
        let mark = retired::next_lastmark();
        let no_mark = retired::next_lastmark();
        let mut entries: Vec<Vec<u8>> = Vec::with_capacity(20);
        let mut header = current_live_mut()
            .as_ref()
            .read(buf::U_OLDHEAD)
            .cast::<Header>();
        while !header.is_null() {
            if (*header).previous.pointer.is_null()
                && (*header).walk != mark
                && (*header).walk != no_mark
            {
                retired::format_leaf_prefix(&mut line_buf, (*header).sequence, changes);
                let len = line_buf
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(line_buf.len() - 1);
                format_time_slice(&mut line_buf[len..], (*header).time);
                if (*header).save_number > 0 {
                    pad_cstr_with_spaces(&mut line_buf, 33);
                    retired::format_leaf_saved(&mut line_buf, (*header).save_number);
                }
                let final_len = line_buf
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(line_buf.len() - 1);
                let mut line = Vec::with_capacity(final_len + 1);
                line.extend_from_slice(&line_buf[..final_len]);
                line.push(0);
                entries.push(line);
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
        if entries.is_empty() {
            retired::reovim_undo_native_list_message(false);
        } else {
            entries.sort_unstable();
            retired::msg_start();
            retired::reovim_undo_native_list_message(true);
            for item in &entries {
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                retired::msg_putchar(10);
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                retired::msg_puts(item.as_ptr());
            }
            retired::msg_end();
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

    #[test]
    fn safe_undo_formatters_render_seconds_prefix_and_saved() {
        let mut buf = [0u8; 64];
        retired::format_seconds(&mut buf, 1);
        assert_eq!(&buf[..13], b"1 second ago\0");
        retired::format_seconds(&mut buf, 42);
        assert_eq!(&buf[..15], b"42 seconds ago\0");

        retired::format_leaf_prefix(&mut buf, 3, 12);
        assert_eq!(&buf[..17], b"     3      12  \0");
        pad_cstr_with_spaces(&mut buf, 20);
        retired::format_leaf_saved(&mut buf, 7);
        assert_eq!(&buf[..26], b"     3      12          7\0");
    }
}
