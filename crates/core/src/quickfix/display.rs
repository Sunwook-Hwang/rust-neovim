//! List and jump messages preserve filtering, scratch lifetime and scroll order.
use super::{Entry, Stack, command, render, retired};
use crate::{
    command::ranges::Exarg,
    garray::{self, GArray},
    message, text,
    value::window,
};
use core::{ffi::c_void, ptr};
unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
const FALLBACK: [i32; 3] = [5, 12, 58];
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn messages() -> *const message::Host {
    &raw const retired::reovim_message_core_host
}
unsafe fn append(a: *mut GArray, c: u8) {
    unsafe {
        garray::grow((*messages()).arrays, a, 1);
        *(*a).data.add((*a).len as usize) = c;
        (*a).len += 1;
    }
}
unsafe fn separator() {
    unsafe {
        message::reovim_msg_puts_hl(
            c":".as_ptr().cast(),
            retired::qfSep_hl_id,
            false,
            messages(),
        );
    }
}
unsafe fn list_entry(e: *mut Entry, index: i32, selected: bool) {
    unsafe {
        let w = &retired::reovim_window_host;
        let io = &raw mut retired::IObuff;
        let m = messages();
        let mut fname = ptr::null_mut();
        let module = !(*e).module.is_null() && *(*e).module != 0;
        if module {
            snprintf(
                io,
                retired::IOSIZE,
                c"%2d %s".as_ptr().cast(),
                index,
                (*e).module,
            );
        } else {
            if (*e).buffer != 0 {
                let b = window::reovim_buflist_findnr((*e).buffer, w);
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
            if fname.is_null() {
                snprintf(io, retired::IOSIZE, c"%2d".as_ptr().cast(), index);
            } else {
                snprintf(io, retired::IOSIZE, c"%2d %s".as_ptr().cast(), index, fname);
            }
        }
        let mut filtered = true;
        if module {
            filtered = message::reovim_message_filtered((*e).module, m);
        }
        if filtered && !fname.is_null() {
            filtered = message::reovim_message_filtered(fname, m);
        }
        if filtered && !(*e).pattern.is_null() {
            filtered = message::reovim_message_filtered((*e).pattern, m);
        }
        if filtered {
            filtered = message::reovim_message_filtered((*e).text, m);
        }
        if filtered {
            return;
        }
        if *(*m).column > 0 {
            message::reovim_msg_putchar(i32::from(b'\n'), m);
        }
        message::reovim_msg_outtrans(
            io,
            if selected {
                FALLBACK[2]
            } else {
                retired::qfFile_hl_id
            },
            false,
            m,
        );
        if (*e).line != 0 {
            separator();
        }
        let mut a = render::reovim_qf_render_get();
        if (*e).line != 0 {
            render::reovim_qf_render_range(a, e);
        }
        let types = render::reovim_qf_render_types(i32::from((*e).kind), (*e).number);
        garray::concat((*m).arrays, a, types, garray::string_len(types));
        append(a, 0);
        if *(*a).data != 0 {
            message::reovim_msg_puts_hl((*a).data, retired::qfLine_hl_id, false, m);
        }
        separator();
        if !(*e).pattern.is_null() {
            a = render::reovim_qf_render_get();
            render::reovim_qf_render_format(a, (*e).pattern);
            append(a, 0);
            message::reovim_msg_puts((*a).data, m);
            separator();
        }
        message::reovim_msg_puts(c" ".as_ptr().cast(), m);
        a = render::reovim_qf_render_get();
        let value = if !fname.is_null() || (*e).line != 0 {
            text::reovim_text_skipwhite((*e).text)
        } else {
            (*e).text
        };
        render::reovim_qf_render_format(a, value);
        append(a, 0);
        message::reovim_msg_prt_line((*a).data, false, m);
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
        if crate::completion::reovim_get_list_range(
            &mut arg,
            &mut first,
            &mut last,
            (*messages()).options,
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
            &raw mut retired::qfFile_hl_id,
            &raw mut retired::qfSep_hl_id,
            &raw mut retired::qfLine_hl_id,
        ];
        for (i, name) in [c"qfFileName", c"qfSeparator", c"qfLineNr"]
            .into_iter()
            .enumerate()
        {
            let id = crate::highlight_group::boundary::reovim_group_syn_name2id(
                name.as_ptr().cast(),
                (*messages()).groups,
            );
            *highlights[i] = if id == 0 {
                FALLBACK[usize::from(i == 2)]
            } else {
                id
            };
        }
        let all = (*e).forceit != 0 || (*l).none_valid;
        message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), messages());
        let mut item = (*l).first;
        let mut i = 1;
        while !retired::got_int && i <= (*l).count && !item.is_null() {
            if ((*item).valid != 0 || all) && first <= i && i <= last {
                list_entry(item, i, i == (*l).index);
            }
            crate::input::os::reovim_os_breakcheck((*(*messages()).prompt_input).os);
            item = (*item).next;
            i += 1;
        }
        render::reovim_qf_render_clear();
    }
}
unsafe fn jump_message(s: *mut Stack, index: i32, e: *mut Entry, old: *mut c_void, line: i32) {
    unsafe {
        let w = &retired::reovim_window_host;
        let m = messages();
        let a = render::reovim_qf_render_get();
        if *(*m).scrolled == 0 {
            crate::cursor::viewport::scroll::update_topline(*w.current_win);
            if retired::must_redraw != 0 {
                crate::screen::update_screen();
            }
        }
        let io = &raw mut retired::IObuff;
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
        garray::concat((*m).arrays, a, io, length.min(retired::IOSIZE - 1));
        render::reovim_qf_render_format(a, text::reovim_text_skipwhite((*e).text));
        append(a, 0);
        let scroll = *(*m).scroll;
        if *w.current_buf == old
            && (*field::<crate::value::mbyte::Position>(*w.current_win, w.win_cursor)).line == line
        {
            *(*m).scroll = 1;
        } else if (*(*m).scrolled == 0 || (*(*m).command_height == 0 && *(*m).scrolled == 1))
            && crate::options::reovim_shortmess(i32::from(b'O'), (*m).options)
        {
            *(*m).scroll = 0;
        }
        message::reovim_msg_ext_set_kind(c"quickfix".as_ptr().cast(), m);
        message::reovim_msg_keep((*a).data, 0, true, false, m);
        *(*m).scroll = scroll;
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
