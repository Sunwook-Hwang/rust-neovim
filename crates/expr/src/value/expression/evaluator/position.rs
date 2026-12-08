//! Vim position conversion shares Rust list and Unicode traversal.
use super::retired::hosts;
use super::*;
use reovim_state::typed_refs::{FMarkTag, FieldOffset, LiveBuffer, LiveFMark, LiveWindow, fmark, win};
pub type PositionHost = u8;
/// `offsetof(fmark_T, fnum)`
const FMARK_FNUM: FieldOffset<FMarkTag, i32> = FieldOffset::new(12);

#[inline]
fn cluster_len_bytes(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first < 0x80 && bytes.get(1).copied().unwrap_or(0) < 0x80 {
        return 1;
    }
    reovim_base::grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .min(bytes.len())
    .max(1)
}

fn count_clusters_bytes(bytes: &[u8], arabic: bool) -> i32 {
    let mut offset = if bytes.len() >= 8 && bytes[..8].iter().all(|&b| b < 128) {
        // A following combining character may attach to the last ASCII base.
        reovim_base::text_unicode::ascii_run_bytes(bytes) - 1
    } else {
        0
    };
    let mut count = offset as i32;
    while let Some(rest) = bytes.get(offset..).filter(|r| !r.is_empty()) {
        offset += cluster_len_bytes(rest, arabic);
        count = count.wrapping_add(1);
    }
    count
}

fn characters(buffer: LiveBuffer<'_>, line: i32) -> i32 {
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::storage::memline::native::with_buf_line(buffer, line, |bytes| {
        count_clusters_bytes(bytes, arabic)
    })
}

fn line_length(buffer: LiveBuffer<'_>, line: i32, charcol: bool) -> i32 {
    if charcol {
        characters(buffer, line)
    } else {
        crate::storage::memline::native::with_buf_line(buffer, line, |bytes| bytes.len() as i32)
    }
}

fn byteidx_to_charidx_buf(buffer: LiveBuffer<'_>, line: i32, byte_col: i32) -> i32 {
    if !buffer.is_loaded() {
        return -1;
    }
    let arabic = crate::value::mbyte::arabic_shaping();
    let clamped_line = line.min(buffer.line_count());
    crate::storage::memline::native::with_buf_line(buffer, clamped_line, |bytes| {
        parser::byteidx_to_charidx_bytes(bytes, byte_col, |rest| cluster_len_bytes(rest, arabic))
    })
}

#[inline]
fn from_base_pos(pos: reovim_base::Position) -> Position {
    Position {
        line: pos.line,
        column: pos.col,
        added: pos.extra,
    }
}

#[inline]
fn window_cursor_pos(win: LiveWindow<'_>) -> Position {
    from_base_pos(win.read(win::CURSOR))
}

#[inline]
fn finalize_charcol(mut pos: Position, charcol: bool, buf: LiveBuffer<'_>) -> Position {
    if charcol {
        pos.column = byteidx_to_charidx_buf(buf, pos.line, pos.column);
    }
    pos
}

fn var2fpos_list(tv: &Value, buf: LiveBuffer<'_>, charcol: bool) -> Option<Position> {
    let mut iter = safe_tv::ListIter::from_val(tv);
    let line = TypvalRef::from_ref(iter.next()?).get_number_checked()? as i32;
    if line <= 0 || line > buf.line_count() {
        return None;
    }
    let item1_ref = TypvalRef::from_ref(iter.next()?);
    let mut col = item1_ref.get_number_checked()? as i32;
    let length = line_length(buf, line, charcol);
    if item1_ref.is_dollar_string() {
        col = length + 1;
    }
    if col == 0 || col > length + 1 {
        return None;
    }
    let added = iter
        .next()
        .and_then(|item2| TypvalRef::from_ref(item2).get_number_checked())
        .unwrap_or(0) as i32;
    Some(Position {
        line,
        column: col - 1,
        added,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NamePosTarget {
    Cursor,
    Visual,
    Mark { name: i32, write_fnum: bool },
    WindowTop,
    WindowBottom,
    LastLine,
    LineEnd,
}

fn parse_name_target(name: &[u8], dollar: bool) -> Option<NamePosTarget> {
    if name.starts_with(b".") {
        Some(NamePosTarget::Cursor)
    } else if name == b"v" {
        Some(NamePosTarget::Visual)
    } else if let Some(&mark_byte) = name.strip_prefix(b"'").and_then(|rest| rest.first()) {
        Some(NamePosTarget::Mark {
            name: i32::from(mark_byte),
            write_fnum: mark_byte.is_ascii_uppercase() || mark_byte.is_ascii_digit(),
        })
    } else if name == b"'" {
        Some(NamePosTarget::Mark {
            name: 0,
            write_fnum: false,
        })
    } else {
        match name {
            [b'w', b'0', ..] if dollar => Some(NamePosTarget::WindowTop),
            [b'w', b'$', ..] if dollar => Some(NamePosTarget::WindowBottom),
            [b'$', ..] => Some(if dollar {
                NamePosTarget::LastLine
            } else {
                NamePosTarget::LineEnd
            }),
            _ => None,
        }
    }
}

pub(crate) unsafe fn reovim_var2fpos(
    tv: *const Value,
    dollar: bool,
    number: *mut i32,
    charcol: bool,
    window: *mut u8,
) -> *mut Position {
    // SAFETY: Caller supplies valid `tv`, writable `number` (for uppercase/digit marks),
    // and live `window` on the editor main thread.
    unsafe {
        let Some(tv_ref) = tv.as_ref() else {
            return ptr::null_mut();
        };
        let Some(win_ref) = LiveWindow::from_raw(window.cast()) else {
            return ptr::null_mut();
        };
        let Some(buf_ref) = win_ref.buffer() else {
            return ptr::null_mut();
        };
        let mut fnum_out = None;
        let resolved = if tv_ref.kind == LIST {
            var2fpos_list(tv_ref, buf_ref, charcol)
        } else {
            let mut buf = [0u8; 65];
            let Some(name_cstr) = safe_tv::get_string_buf(tv_ref, &mut buf) else {
                return ptr::null_mut();
            };
            match parse_name_target(name_cstr.to_bytes(), dollar) {
                Some(NamePosTarget::Cursor) => {
                    let pos = window_cursor_pos(win_ref);
                    (pos.line != 0).then(|| finalize_charcol(pos, charcol, buf_ref))
                }
                Some(NamePosTarget::Visual) => {
                    let visual_here = *crate::startup::globals_retired::VIsual_active
                        .get()
                        .cast_const()
                        .cast::<bool>()
                        && window == hosts::curwin().cast::<u8>();
                    let pos = if visual_here {
                        from_base_pos(
                            *hosts::VIsual
                                .get()
                                .cast_const()
                                .cast::<reovim_base::Position>(),
                        )
                    } else {
                        window_cursor_pos(win_ref)
                    };
                    (pos.line != 0).then(|| finalize_charcol(pos, charcol, buf_ref))
                }
                Some(NamePosTarget::Mark { name, write_fnum }) => {
                    let mark_ptr =
                        hosts::reovim_position_mark(buf_ref.as_ptr(), win_ref.as_ptr(), name);
                    let Some(mark_ref) = LiveFMark::from_raw(mark_ptr.cast_mut().cast()) else {
                        return ptr::null_mut();
                    };
                    let pos = from_base_pos(mark_ref.read(fmark::POSITION));
                    if pos.line <= 0 {
                        return ptr::null_mut();
                    }
                    if write_fnum {
                        fnum_out = Some(mark_ref.read(FMARK_FNUM));
                    }
                    Some(finalize_charcol(pos, charcol, buf_ref))
                }
                Some(NamePosTarget::WindowTop) => {
                    check_cursor(win_ref.as_ptr());
                    update_top(win_ref.as_ptr());
                    Some(Position {
                        line: win_ref.topline().max(1),
                        column: 0,
                        added: 0,
                    })
                }
                Some(NamePosTarget::WindowBottom) => {
                    check_cursor(win_ref.as_ptr());
                    validate_bottom(win_ref.as_ptr());
                    let bottom = win_ref.botline();
                    Some(Position {
                        line: if bottom > 0 { bottom - 1 } else { 0 },
                        column: 0,
                        added: 0,
                    })
                }
                Some(NamePosTarget::LastLine) => Some(Position {
                    line: buf_ref.line_count(),
                    column: 0,
                    added: 0,
                }),
                Some(NamePosTarget::LineEnd) => {
                    let cursor_line = win_ref.read(win::CURSOR).line;
                    Some(Position {
                        line: cursor_line,
                        column: line_length(buf_ref, cursor_line, charcol),
                        added: 0,
                    })
                }
                None => None,
            }
        };
        let Some(pos_val) = resolved else {
            return ptr::null_mut();
        };
        if let Some(fnum) = fnum_out
            && let Some(number_slot) = number.as_mut()
        {
            *number_slot = fnum;
        }
        let pos_slot = hosts::position_result_ptr().cast::<Position>();
        *pos_slot = pos_val;
        pos_slot
    }
}

use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_moved as check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline as update_top;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win as validate_bottom;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_clusters_handles_ascii_combining_and_arabic() {
        assert_eq!(count_clusters_bytes(b"", false), 0);
        assert_eq!(count_clusters_bytes(b"hello", false), 5);
        assert_eq!(count_clusters_bytes(b"abcdefghij", false), 10);
        assert_eq!(count_clusters_bytes(b"e\xcc\x81a", false), 2);
        assert_eq!(count_clusters_bytes(b"abcdefge\xcc\x81", false), 8);
        assert_eq!(count_clusters_bytes("\u{0644}\u{0627}".as_bytes(), false), 2);
        assert_eq!(count_clusters_bytes("\u{0644}\u{0627}".as_bytes(), true), 1);
    }

    #[test]
    fn parse_name_target_matches_vim_position_specs() {
        assert_eq!(parse_name_target(b".", false), Some(NamePosTarget::Cursor));
        assert_eq!(
            parse_name_target(b".extra", true),
            Some(NamePosTarget::Cursor)
        );
        assert_eq!(parse_name_target(b"v", false), Some(NamePosTarget::Visual));
        assert_eq!(parse_name_target(b"v2", false), None);
        assert_eq!(
            parse_name_target(b"'a", false),
            Some(NamePosTarget::Mark {
                name: i32::from(b'a'),
                write_fnum: false,
            })
        );
        assert_eq!(
            parse_name_target(b"'A", false),
            Some(NamePosTarget::Mark {
                name: i32::from(b'A'),
                write_fnum: true,
            })
        );
        assert_eq!(
            parse_name_target(b"'0", false),
            Some(NamePosTarget::Mark {
                name: i32::from(b'0'),
                write_fnum: true,
            })
        );
        assert_eq!(
            parse_name_target(b"'", false),
            Some(NamePosTarget::Mark {
                name: 0,
                write_fnum: false,
            })
        );
        assert_eq!(parse_name_target(b"w0", false), None);
        assert_eq!(
            parse_name_target(b"w0", true),
            Some(NamePosTarget::WindowTop)
        );
        assert_eq!(parse_name_target(b"w$", false), None);
        assert_eq!(
            parse_name_target(b"w$", true),
            Some(NamePosTarget::WindowBottom)
        );
        assert_eq!(
            parse_name_target(b"$", false),
            Some(NamePosTarget::LineEnd)
        );
        assert_eq!(
            parse_name_target(b"$", true),
            Some(NamePosTarget::LastLine)
        );
        assert_eq!(parse_name_target(b"", false), None);
        assert_eq!(parse_name_target(b"foo", true), None);
    }
}
