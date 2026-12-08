//! List and jump messages preserve filtering, scratch lifetime and scroll order.
use super::{Entry, Stack, command, render, retired};
use crate::{garray, message, text, value::abi_types::Exarg, value::window};
use core::{ffi::c_void, ptr};
const FALLBACK: [i32; 3] = [5, 12, 58];
use crate::options::field;
unsafe fn separator() {
    // SAFETY: `qfSep_hl_id` is a main-thread highlight ID static and `":"` is NUL-terminated.
    unsafe {
        message::reovim_msg_puts_hl(c":".as_ptr().cast(), *retired::qfSep_hl_id.get(), false);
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

unsafe fn list_entry(e: *mut Entry, index: i32, selected: bool) {
    unsafe {
        let io = retired::iobuff_ptr();
        let io_buf = core::slice::from_raw_parts_mut(io, retired::IOSIZE);
        let mut fname = ptr::null_mut();
        let module = !(*e).module.is_null() && *(*e).module != 0;
        if module {
            let mod_bytes = core::ffi::CStr::from_ptr((*e).module.cast()).to_bytes();
            format_qf_entry_prefix(io_buf, index, Some(mod_bytes));
        } else {
            if (*e).buffer != 0 {
                let b = window::reovim_buflist_findnr((*e).buffer);
                if !b.is_null() {
                    fname = if (*e).filename.is_null() {
                        *field(b, render::BUFFER_NAME)
                    } else {
                        (*e).filename
                    };
                    if (*e).kind == 1 {
                        fname = crate::paths::path_tail(fname);
                    }
                }
            }
            let fname_bytes =
                (!fname.is_null()).then(|| core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
            format_qf_entry_prefix(io_buf, index, fname_bytes);
        }
        let mut filtered = true;
        if module {
            filtered = message::reovim_message_filtered((*e).module);
        }
        if filtered && !fname.is_null() {
            filtered = message::reovim_message_filtered(fname);
        }
        if filtered && !(*e).pattern.is_null() {
            filtered = message::reovim_message_filtered((*e).pattern);
        }
        if filtered {
            filtered = message::reovim_message_filtered((*e).text);
        }
        if filtered {
            return;
        }
        if reovim_base::editor_globals::msg_col() > 0 {
            message::reovim_msg_putchar(i32::from(b'\n'));
        }
        message::reovim_msg_outtrans(
            io,
            if selected {
                FALLBACK[2]
            } else {
                *retired::qfFile_hl_id.get()
            },
            false,
        );
        if (*e).line != 0 {
            separator();
        }
        let mut a = render::reovim_qf_render_get();
        if (*e).line != 0 {
            render::reovim_qf_render_range(a, e);
        }
        let mut type_buf = [0u8; 32];
        let type_len =
            render::format_qf_type_label(i32::from((*e).kind), (*e).number, &mut type_buf);
        if type_len > 0 {
            garray::concat(a, type_buf.as_ptr(), type_len);
        }
        garray::reovim_ga_append(a, 0);
        if *(*a).data != 0 {
            message::reovim_msg_puts_hl((*a).data, *retired::qfLine_hl_id.get(), false);
        }
        separator();
        if !(*e).pattern.is_null() {
            a = render::reovim_qf_render_get();
            render::reovim_qf_render_format(a, (*e).pattern);
            garray::reovim_ga_append(a, 0);
            message::reovim_msg_puts((*a).data);
            separator();
        }
        message::reovim_msg_puts(c" ".as_ptr().cast());
        a = render::reovim_qf_render_get();
        let value = if !fname.is_null() || (*e).line != 0 {
            text::reovim_text_skipwhite((*e).text)
        } else {
            (*e).text
        };
        render::reovim_qf_render_format(a, value);
        garray::reovim_ga_append(a, 0);
        message::reovim_msg_prt_line((*a).data, false);
    }
}
/// # Safety
/// Native Exarg, quickfix stack, and message state obey their live-editor contracts.
pub unsafe extern "C-unwind" fn reovim_qf_display_list(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let s = command::reovim_qf_command_stack(e, true);
        if s.is_null() {
            return;
        }
        if (*s).count <= 0 || (*(*s).lists.add((*s).current as usize)).count <= 0 {
            crate::message::emsg(c"E42: No Errors".as_ptr().cast());
            return;
        }
        let mut arg = (*e).arg;
        let plus = *arg == b'+';
        if plus {
            arg = arg.add(1);
        }
        let (mut first, mut last) = (1, -1);
        if crate::completion::reovim_get_list_range(&raw mut arg, &raw mut first, &raw mut last)
            == 0
            || *arg != 0
        {
            crate::message::semsg_fmt(
                c"E488: Trailing characters: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(arg)],
            );
            return;
        }
        let l = (*s).lists.add((*s).current as usize);
        let (first, last) = resolve_list_range(plus, first, last, (*l).index, (*l).count);
        crate::value::window::eval_retired::reovim_window_shorten_names();
        let highlights = [
            retired::qfFile_hl_id.get(),
            retired::qfSep_hl_id.get(),
            retired::qfLine_hl_id.get(),
        ];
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
        let all = (*e).forceit != 0 || (*l).none_valid;
        message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        let mut item = (*l).first;
        let mut i = 1;
        while !*retired::got_int_ptr() && i <= (*l).count && !item.is_null() {
            if ((*item).valid != 0 || all) && first <= i && i <= last {
                list_entry(item, i, i == (*l).index);
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            item = (*item).next;
            i += 1;
        }
        render::reovim_qf_render_clear();
    }
}
/// # Safety
/// Native entries, scratch buffers, message state and live windows obey their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_display_jump(
    s: *mut Stack,
    index: i32,
    e: *mut Entry,
    old: *mut c_void,
    line: i32,
) {
    // SAFETY: `s`, `e`, and `old` are valid main-thread quickfix/buffer pointers.
    unsafe {
        let a = render::reovim_qf_render_get();
        if *crate::message::host::scrolled() == 0 {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(
                *crate::value::window::host::current_win(),
            );
            if reovim_base::editor_globals::must_redraw() != 0 {
                crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
            }
        }
        let io = retired::iobuff_ptr();
        let io_buf = core::slice::from_raw_parts_mut(io, retired::IOSIZE);
        let mut type_buf = [0u8; 32];
        let type_len =
            render::format_qf_type_label(i32::from((*e).kind), (*e).number, &mut type_buf);
        let count = (*(*s).lists.add((*s).current as usize)).count;
        let length = format_qf_jump_header(
            io_buf,
            index,
            count,
            (*e).cleared != 0,
            &type_buf[..type_len],
        );
        garray::concat(a, io, length);
        render::reovim_qf_render_format(a, text::reovim_text_skipwhite((*e).text));
        garray::reovim_ga_append(a, 0);
        let scroll = reovim_base::editor_globals::msg_scroll();
        if *crate::value::window::host::current_buf() == old
            && (*field::<crate::value::mbyte::Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line
                == line
        {
            reovim_base::editor_globals::set_msg_scroll(1);
        } else if (*crate::message::host::scrolled() == 0
            || (*crate::message::host::command_height() == 0
                && *crate::message::host::scrolled() == 1))
            && crate::options::reovim_shortmess(i32::from(b'O'))
        {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        message::reovim_msg_ext_set_kind(c"quickfix".as_ptr().cast());
        message::reovim_msg_keep((*a).data, 0, true, false);
        reovim_base::editor_globals::set_msg_scroll(scroll);
        render::reovim_qf_render_clear();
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
