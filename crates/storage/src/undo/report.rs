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
    let delta = now.wrapping_sub(stamp);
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

pub fn format_time_slice(dst: &mut [u8], stamp: i64) {
    if dst.is_empty() {
        return;
    }
    let format = match classify_time_delta(retired::os_time().cast_signed(), stamp) {
        TimeFormat::SecondsAgo(delta) => {
            retired::format_seconds(dst, delta);
            return;
        }
        TimeFormat::TimeOfDay => c"%H:%M:%S",
        TimeFormat::FullDateTime => c"%Y/%m/%d %H:%M:%S",
    };
    if retired::calendar(dst, stamp, format) == 0 {
        dst[0] = 0;
    }
}

pub fn undo_end(mut did_undo: bool, absolute: bool, quiet: bool) {
    if reovim_base::editor_globals::FDO_FLAGS.intersects(retired::FDO_FLAG_UNDO)
        && reovim_base::editor_globals::key_typed()
    {
        retired::foldOpenCursor();
    }
    if quiet || reovim_base::editor_globals::global_busy() != 0 || !retired::messaging() {
        return;
    }
    let cur_buf = current_live_mut();
    let cur_buf = cur_buf.as_ref();
    if cur_buf.has_no_lines() {
        retired::add_u_newcount(-1);
    }
    let newcount = retired::get_u_newcount();
    let (kind, oldcount) = classify_undo_summary(retired::get_u_oldcount(), newcount);
    retired::set_u_oldcount(oldcount);
    let step = with_steps(|steps| {
        let current = cur_buf.read(buf::U_CURHEAD);
        let before = steps.get(steps.to_undo(cur_buf));
        let shown = if current.is_none() {
            before
        } else if absolute && before.is_some() {
            did_undo = false;
            before
        } else if did_undo {
            steps.get(current)
        } else {
            before
        };
        shown.map(|header| (header.sequence, header.time))
    });
    let mut text = [0u8; 80];
    if let Some((_, time)) = step {
        format_time_slice(&mut text, time);
    }
    for win in reovim_base::live_state::windows() {
        if win.read(win::BUFFER) == current() && win.read(win::CONCEAL) > 0 {
            crate::upcalls::reovim_upcall_l6s_redraw_later(win, UPDATE_INVALID);
        }
    }
    if reovim_base::editor_globals::visual_active() {
        let mut visual = reovim_base::editor_globals::VISUAL.get();
        retired::check_pos(current_live_mut().as_ref(), &mut visual);
        reovim_base::editor_globals::VISUAL.set(visual);
    }
    retired::summary(
        kind,
        i64::from(oldcount).abs(),
        did_undo,
        step.map_or(0, |(sequence, _)| sequence),
        CStr::from_bytes_until_nul(&text).unwrap_or_default(),
    );
}

/// The newest state of each branch of the undo tree of `buf`, as `:undolist` shows it: its number, how
/// many changes lead to it, its time and the number of the write in it.
fn leaves(buf: LiveBuffer<'_>) -> Vec<(i32, i32, i64, i32)> {
    let mark = retired::next_lastmark();
    let no_mark = retired::next_lastmark();
    let mut leaves = Vec::with_capacity(20);
    let mut changes = 1;
    let mut at = buf.read(buf::U_OLDHEAD);
    steps::with_steps_mut(|steps| {
        while let Some(header) = steps.get_mut(at) {
            let is_new = header.walk != mark && header.walk != no_mark;
            if header.previous.is_none() && is_new {
                leaves.push((header.sequence, changes, header.time, header.save_number));
            }
            header.walk = mark;
            let here = at;
            let (next, previous) = (header.next, header.previous);
            let (alternate, alternate_previous) = (header.alternate, header.alternate_previous);
            let unseen = |id| {
                steps
                    .get(id)
                    .is_some_and(|to: &Header| to.walk != no_mark && to.walk != mark)
            };
            if unseen(previous) {
                at = previous;
                changes += 1;
            } else if unseen(alternate) {
                at = alternate;
            } else if alternate_previous.is_none() && unseen(next) {
                at = next;
                changes -= 1;
            } else {
                if let Some(header) = steps.get_mut(here) {
                    header.walk = no_mark;
                }
                if alternate_previous.is_some() {
                    at = alternate_previous;
                } else {
                    at = next;
                    changes -= 1;
                }
            }
        }
    });
    leaves
}

/// `:undolist`.
/// # Safety
/// Undo tree is well formed and Native messaging services are live during list rendering.
pub fn undo_list() {
    let mut line_buf = [0u8; 256];
    let text_end = |line: &[u8]| line.iter().position(|&b| b == 0).unwrap_or(line.len() - 1);
    let mut entries: Vec<Vec<u8>> = leaves(current_live_mut().as_ref())
        .into_iter()
        .map(|(sequence, changes, time, save_number)| {
            retired::format_leaf_prefix(&mut line_buf, sequence, changes);
            let len = text_end(&line_buf);
            format_time_slice(&mut line_buf[len..], time);
            if save_number > 0 {
                pad_cstr_with_spaces(&mut line_buf, 33);
                retired::format_leaf_saved(&mut line_buf, save_number);
            }
            line_buf[..text_end(&line_buf)].to_vec()
        })
        .collect();
    retired::msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
    if entries.is_empty() {
        retired::reovim_undo_native_list_message(false);
        return;
    }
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
        retired::msg_puts(item);
    }
    retired::msg_end();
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
