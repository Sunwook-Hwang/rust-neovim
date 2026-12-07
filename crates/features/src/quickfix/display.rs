//! List and jump messages preserve filtering, scratch lifetime and scroll order.
use super::{Entry, Stack, command, render, retired};
use crate::ffi::libc_ext::snprintf;
use crate::{
    garray::{self, GArray},
    message, text,
    value::abi_types::Exarg,
    value::window,
};
use core::{ffi::c_void, ptr};
const FALLBACK: [i32; 3] = [5, 12, 58];
use crate::options::field;
unsafe fn append(a: *mut GArray, c: u8) {
    unsafe {
        garray::grow(a, 1);
        *(*a).data.add((*a).len as usize) = c;
        (*a).len += 1;
    }
}
unsafe fn separator() {
    unsafe {
        message::reovim_msg_puts_hl(c":".as_ptr().cast(), *retired::qfSep_hl_id.get(), false);
    }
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
        if *crate::message::host::column() > 0 {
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
        let types = render::reovim_qf_render_types(i32::from((*e).kind), (*e).number);
        garray::concat(a, types, garray::string_len(types));
        append(a, 0);
        if *(*a).data != 0 {
            message::reovim_msg_puts_hl((*a).data, *retired::qfLine_hl_id.get(), false);
        }
        separator();
        if !(*e).pattern.is_null() {
            a = render::reovim_qf_render_get();
            render::reovim_qf_render_format(a, (*e).pattern);
            append(a, 0);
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
        append(a, 0);
        message::reovim_msg_prt_line((*a).data, false);
    }
}
unsafe fn list(e: *mut Exarg) {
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
        if crate::upcalls_l4_eval::reovim_upcall_l4e_get_list_range(
            &raw mut arg,
            &raw mut first,
            &raw mut last,
        ) == 0
            || *arg != 0
        {
            crate::message::semsg_fmt(
                c"E488: Trailing characters: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(arg)],
            );
            return;
        }
        let l = (*s).lists.add((*s).current as usize);
        if plus {
            last = (*l).index.wrapping_add(first);
            first = (*l).index;
        } else {
            let count = (*l).count;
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
unsafe fn jump_message(s: *mut Stack, index: i32, e: *mut Entry, old: *mut c_void, line: i32) {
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
        let deleted: *const u8 = if (*e).cleared != 0 {
            c" (line deleted)".as_ptr().cast()
        } else {
            c"".as_ptr().cast()
        };
        let types = render::reovim_qf_render_types(i32::from((*e).kind), (*e).number);
        let length = snprintf(
            io,
            retired::IOSIZE,
            c"(%d of %d)%s%s: ".as_ptr().cast(),
            index,
            (*(*s).lists.add((*s).current as usize)).count,
            deleted,
            types,
        )
        .max(0) as usize;
        garray::concat(a, io, length.min(retired::IOSIZE - 1));
        render::reovim_qf_render_format(a, text::reovim_text_skipwhite((*e).text));
        append(a, 0);
        let scroll = *crate::message::host::scroll();
        if *crate::value::window::host::current_buf() == old
            && (*field::<crate::value::mbyte::Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line
                == line
        {
            *crate::message::host::scroll() = 1;
        } else if (*crate::message::host::scrolled() == 0
            || (*crate::message::host::command_height() == 0
                && *crate::message::host::scrolled() == 1))
            && crate::options::reovim_shortmess(i32::from(b'O'))
        {
            *crate::message::host::scroll() = 0;
        }
        message::reovim_msg_ext_set_kind(c"quickfix".as_ptr().cast());
        message::reovim_msg_keep((*a).data, 0, true, false);
        *crate::message::host::scroll() = scroll;
        render::reovim_qf_render_clear();
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*))=>{
/// # Safety
/// Native entries, scratch buffers, message state and live windows obey their original contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*){unsafe{$inner($($a),*)}}
};}
export!(reovim_qf_display_entry,list_entry,(e:*mut Entry,index:i32,selected:bool));
export!(reovim_qf_display_list,list,(e:*mut Exarg));
export!(reovim_qf_display_jump,jump_message,(s:*mut Stack,index:i32,e:*mut Entry,old:*mut c_void,line:i32));

#[cfg(test)]
mod qf_display_prefix_tests {
    use super::format_qf_entry_prefix;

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
}
