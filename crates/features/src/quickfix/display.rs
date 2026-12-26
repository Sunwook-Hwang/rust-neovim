//! List and jump messages preserve filtering, scratch lifetime and scroll order.
use super::{Entry, EntryKey, ListHandle, StackHandle, command, render, retired};
use crate::{ex_command::ExCommand, message, text, value::window};
use core::ffi::{CStr, c_void};
use reovim_base::buffer_store::BufferNumber;
const FALLBACK: [i32; 3] = [5, 12, 58];
use crate::options::field;
fn separator() {
    {
        crate::message::msg_puts_hl_bytes(b":", retired::hl_sep_id(), false);
    }
}

/// Pure Safe Rust range resolution for `:clist` / `:llist` (`+N` relative or signed bounds).
pub(crate) fn resolve_list_range(
    plus: bool,
    mut first: i32,
    mut last: i32,
    current_idx: i32,
    count: i32,
) -> (i32, i32) {
    if plus {
        last = current_idx.wrapping_add(first);
        first = current_idx;
    } else {
        if first < 0 {
            first = if first.wrapping_neg() > count {
                0
            } else {
                first.wrapping_add(count).wrapping_add(1)
            };
        }
        if last < 0 {
            last = if last.wrapping_neg() > count {
                0
            } else {
                last.wrapping_add(count).wrapping_add(1)
            };
        }
    }
    (first, last)
}

/// Pure Safe Rust formatter for the `"(index of count)[ (line deleted)]<types>: "` jump header.
/// Writes a NUL-terminated string into `dst` and returns the byte length excluding the NUL.
pub(crate) fn format_qf_jump_header(
    dst: &mut [u8],
    index: i32,
    count: i32,
    cleared: bool,
    type_label: &[u8],
) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    let fmt_i32 = |n: i32, tmp: &mut [u8; 16]| -> usize {
        let mut start = tmp.len();
        let mut mag = i64::from(n).unsigned_abs();
        loop {
            start -= 1;
            tmp[start] = b'0' + (mag % 10) as u8;
            mag /= 10;
            if mag == 0 {
                break;
            }
        }
        if n < 0 {
            start -= 1;
            tmp[start] = b'-';
        }
        start
    };
    let mut tmp = [0u8; 16];
    push(b"(");
    let s = fmt_i32(index, &mut tmp);
    push(&tmp[s..]);
    push(b" of ");
    let s = fmt_i32(count, &mut tmp);
    push(&tmp[s..]);
    push(b")");
    if cleared {
        push(b" (line deleted)");
    }
    push(type_label);
    push(b": ");
    dst[pos] = 0;
    pos
}
fn format_qf_entry_prefix(dst: &mut [u8], index: i32, label: Option<&[u8]>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    let mut tmp = [0u8; 16];
    let mut start = tmp.len();
    let mut mag = index.unsigned_abs();
    loop {
        start -= 1;
        tmp[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if index < 0 {
        start -= 1;
        tmp[start] = b'-';
    }
    let digits = &tmp[start..];
    if digits.len() < 2 {
        push(b" ");
    }
    push(digits);
    if let Some(bytes) = label {
        push(b" ");
        push(bytes);
    }
    dst[pos] = 0;
    pos
}

/// What `:clist` shows of an entry: one text, and where its parts end.
struct ShownEntry {
    label: usize,
    position: usize,
    /// `None` without a pattern.
    pattern: Option<usize>,
    has_line: bool,
}

/// Puts what is shown of `e` in `out`, or gives `None` when `:filter` takes it out.
fn shown_entry(e: &Entry, index: i32, out: &mut Vec<u8>) -> Option<ShownEntry> {
    let module = e.module.as_deref();
    let buffer = BufferNumber::from(e.buffer)
        .get()
        .filter(|_| module.is_none() && e.buffer != 0);
    let full = buffer.and_then(|b| b.read_cstr(reovim_state::typed_refs::buf::FNAME));
    let name = buffer.and(e.filename.as_deref()).or(full).map(|name| {
        let tail = crate::paths::native::path_tail_slice(name.to_bytes()).len();
        let start = name.to_bytes().len() - tail;
        if e.kind == 1 { &name[start..] } else { name }
    });
    let mut filtered = [module, name, e.pattern.as_deref(), Some(&*e.text)]
        .into_iter()
        .flatten();
    if filtered.all(crate::message::filtered_cstr) {
        return None;
    }
    out.clear();
    let mut label = [0u8; retired::IOSIZE];
    let label_len = format_qf_entry_prefix(&mut label, index, module.or(name).map(CStr::to_bytes));
    out.extend_from_slice(&label[..label_len]);
    if e.line != 0 {
        render::append_qf_range(out, e);
    }
    let mut type_buf = [0u8; 32];
    let type_len = render::format_qf_type_label(i32::from(e.kind), e.number, &mut type_buf);
    out.extend_from_slice(&type_buf[..type_len]);
    let position = out.len();
    let pattern = e.pattern.as_deref().map(|pattern| {
        render::append_collapsed_qf_text(out, pattern.to_bytes());
        out.len()
    });
    let text = e.text.to_bytes();
    let text = if name.is_some() || e.line != 0 {
        render::skip_blanks(text)
    } else {
        text
    };
    render::append_collapsed_qf_text(out, text);
    Some(ShownEntry {
        label: label_len,
        position,
        pattern,
        has_line: e.line != 0,
    })
}

/// Prints an entry: `text` and `shown` come from [`shown_entry`].
fn list_entry(shown: &ShownEntry, text: &[u8], selected: bool) {
    if reovim_base::editor_globals::msg_col() > 0 {
        message::reovim_msg_putchar(i32::from(b'\n'));
    }
    let highlight = if selected {
        FALLBACK[2]
    } else {
        retired::hl_file_id()
    };
    crate::message::msg_outtrans_bytes(&text[..shown.label], highlight, false);
    if shown.has_line {
        separator();
    }
    if shown.position > shown.label {
        let position = &text[shown.label..shown.position];
        crate::message::msg_puts_hl_bytes(position, retired::hl_line_id(), false);
    }
    separator();
    if let Some(end) = shown.pattern {
        crate::message::msg_puts_bytes(&text[shown.position..end]);
        separator();
    }
    crate::message::msg_puts_bytes(b" ");
    crate::message::msg_prt_line_bytes(&text[shown.pattern.unwrap_or(shown.position)..], false);
}

/// `:clist` and `:llist`.
pub fn reovim_qf_display_list(e: &mut ExCommand<'_>) {
    // SAFETY: The selected stack and the list it shows are live on the editor main thread.
    unsafe {
        let Some(s) = command::selected_stack(e.cmdidx, true).map(StackHandle::as_ptr) else {
            return;
        };
        if (&*s).current_list().is_none_or(|list| list.is_empty()) {
            crate::message::emsg_cstr(c"E42: No Errors");
            return;
        }
        let plus = e.arg().starts_with(b"+");
        let numbers = &e.arg_cstr()[usize::from(plus)..];
        let (range, end) = reovim_base::text::parse_list_range(numbers.to_bytes());
        let Some(range) = range.filter(|_| numbers[end..].is_empty()) else {
            crate::message::semsg_fmt(
                c"E488: Trailing characters: %s",
                &[crate::message::FormatArg::Str(&numbers[end..])],
            );
            return;
        };
        let (first, last) = (range.first.unwrap_or(1), range.last.unwrap_or(-1));
        let l = (*s).current_list_ptr();
        let (first, last) =
            resolve_list_range(plus, first, last, (*l).contents.index, (*l).count());
        // The names of all buffers, but not those that are already short.
        crate::fileio::retired::c_shorten_fnames(0);
        let (file_hl, sep_hl, line_hl) = retired::hl_id_ptrs();
        let highlights = [file_hl, sep_hl, line_hl];
        for (i, name) in [c"qfFileName", c"qfSeparator", c"qfLineNr"]
            .into_iter()
            .enumerate()
        {
            let id =
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id(name.as_ptr().cast());
            *highlights[i] = if id == 0 {
                FALLBACK[usize::from(i == 2)]
            } else {
                id
            };
        }
        let all = e.forceit != 0 || (*l).contents.none_valid;
        message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
        let l = ListHandle::new(&mut *l);
        let mut text = render::ScratchBuf::take();
        // A user interface in Lua sees the messages and can change the list.
        let start = l.with(|l| (l.id, l.freed));
        let mut i = 1;
        while !reovim_base::editor_globals::got_int()
            && l.with(|l| i <= l.count() && (l.id, l.freed) == start)
        {
            let shown = l.with(|l| {
                let e = &l.entries()[i as usize - 1];
                if (e.valid || all) && first <= i && i <= last {
                    shown_entry(e, i, &mut text).map(|shown| (shown, i == l.index))
                } else {
                    None
                }
            });
            if let Some((shown, selected)) = shown {
                list_entry(&shown, &text, selected);
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            i += 1;
        }
        drop(text);
        render::scratch_clear();
    }
}
/// Prints the quickfix jump status line after jumping to entry `e` at 1-based `index`.
pub(super) fn reovim_qf_display_jump(
    s: StackHandle,
    index: i32,
    e: EntryKey,
    old: *const c_void,
    line: i32,
) {
    // SAFETY: `e` strings, message state, and current window/buffer globals are live on the editor thread.
    unsafe {
        let mut buf = render::ScratchBuf::take();
        if reovim_base::editor_globals::msg_scrolled() == 0 {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(
                crate::value::window::host::curwin(),
            );
            if reovim_base::editor_globals::must_redraw() != 0 {
                crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
            }
        }
        let count = s.with(|stack| stack.current_slot().map_or(0, |l| l.count()));
        // The redraw evaluates expressions of the user, which can free the entry.
        let there = e.with(|e| {
            let mut header = [0u8; retired::IOSIZE];
            let mut type_buf = [0u8; 32];
            let type_len = render::format_qf_type_label(i32::from(e.kind), e.number, &mut type_buf);
            let length =
                format_qf_jump_header(&mut header, index, count, e.cleared, &type_buf[..type_len]);
            buf.extend_from_slice(&header[..length]);
            render::append_collapsed_qf_text(&mut buf, render::skip_blanks(e.text.to_bytes()));
            buf.push(0);
        });
        if there.is_none() {
            return;
        }
        let scroll = reovim_base::editor_globals::msg_scroll();
        if (*crate::value::window::host::current_buf()).cast_const() == old
            && (*field::<crate::value::mbyte::Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line
                == line
        {
            reovim_base::editor_globals::set_msg_scroll(1);
        } else if (reovim_base::editor_globals::msg_scrolled() == 0
            || (reovim_base::option_values::CMDHEIGHT.get() == 0
                && reovim_base::editor_globals::msg_scrolled() == 1))
            && reovim_base::option_values::shortmess(b'O')
        {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::Quickfix);
        crate::message::msg_keep_cstr(
            core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c""),
            0,
            true,
            false,
        );
        reovim_base::editor_globals::set_msg_scroll(scroll);
        render::scratch_clear();
    }
}

#[cfg(test)]
mod qf_display_prefix_tests {
    use super::{format_qf_entry_prefix, format_qf_jump_header, resolve_list_range};

    #[test]
    fn format_qf_entry_prefix_handles_index_and_optional_label() {
        let mut buf = [0xffu8; 32];
        let n = format_qf_entry_prefix(&mut buf, 1, None);
        assert_eq!(&buf[..n + 1], b" 1\0");

        let n = format_qf_entry_prefix(&mut buf, 12, Some(b"src/lib.rs"));
        assert_eq!(&buf[..n + 1], b"12 src/lib.rs\0");

        let mut small = [0xffu8; 6];
        let n = format_qf_entry_prefix(&mut small, 3, Some(b"abcdef"));
        assert_eq!(&small[..n + 1], b" 3 ab\0");

        // Non-UTF-8 raw filename bytes are preserved verbatim without U+FFFD.
        let n = format_qf_entry_prefix(&mut buf, 4, Some(&[0xfe, b'/', 0xff]));
        assert_eq!(&buf[..n + 1], b" 4 \xfe/\xff\0");
    }

    #[test]
    fn resolve_list_range_handles_plus_and_negative_bounds() {
        assert_eq!(resolve_list_range(true, 3, -1, 5, 10), (5, 8));
        assert_eq!(resolve_list_range(false, 1, -1, 1, 10), (1, 10));
        assert_eq!(resolve_list_range(false, -3, -1, 1, 10), (8, 10));
        assert_eq!(resolve_list_range(false, -20, -20, 1, 10), (0, 0));
    }

    #[test]
    fn format_qf_jump_header_formats_normal_cleared_and_truncated() {
        let mut buf = [0xffu8; 64];
        let n = format_qf_jump_header(&mut buf, 2, 7, false, b" error  42");
        assert_eq!(&buf[..n + 1], b"(2 of 7) error  42: \0");

        let n = format_qf_jump_header(&mut buf, 1, 3, true, b"");
        assert_eq!(&buf[..n + 1], b"(1 of 3) (line deleted): \0");

        let mut tiny = [0xffu8; 8];
        let n = format_qf_jump_header(&mut tiny, 12, 34, false, b" warn");
        assert_eq!(&tiny[..n + 1], b"(12 of \0");
    }
}
