//! List and jump messages preserve filtering, scratch lifetime and scroll order.
use super::{Entry, Stack, command, navigation::NavigationHost, open, render};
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
#[repr(C)]
pub struct DisplayHost {
    pub navigation: *const NavigationHost,
    pub highlights: [*mut i32; 3],
    pub fallback: [i32; 3],
    pub redraw: *const i32,
    pub screen: unsafe extern "C" fn() -> i32,
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn opens(h: &DisplayHost) -> &open::OpenHost {
    unsafe { &*(*(*h.navigation).jumps).opens }
}
unsafe fn renders(h: &DisplayHost) -> *const render::RenderHost {
    unsafe { (*(*opens(h).commands).buffer).render }
}
unsafe fn messages(h: &DisplayHost) -> *const message::Host {
    unsafe { (*h.navigation).messages }
}
unsafe fn append(h: &DisplayHost, a: *mut GArray, c: u8) {
    unsafe {
        garray::grow((*messages(h)).arrays, a, 1);
        *(*a).data.add((*a).len as usize) = c;
        (*a).len += 1;
    }
}
unsafe fn separator(h: &DisplayHost) {
    unsafe {
        message::reovim_msg_puts_hl(c":".as_ptr().cast(), *h.highlights[1], false, messages(h));
    }
}
unsafe fn list_entry(h: &DisplayHost, e: *mut Entry, index: i32, selected: bool) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let flow = &*open::control(o).flow;
        let input = &*flow.input;
        let r = renders(h);
        let m = messages(h);
        let mut fname = ptr::null_mut();
        let module = !(*e).module.is_null() && *(*e).module != 0;
        if module {
            snprintf(
                input.io,
                input.io_size,
                c"%2d %s".as_ptr().cast(),
                index,
                (*e).module,
            );
        } else {
            if (*e).buffer != 0 {
                let b = window::reovim_buflist_findnr((*e).buffer, w);
                if !b.is_null() {
                    fname = if (*e).filename.is_null() {
                        *field(b, (*r).buffer_name)
                    } else {
                        (*e).filename
                    };
                    if (*e).kind == 1 {
                        fname = crate::paths::path_tail(fname);
                    }
                }
            }
            if fname.is_null() {
                snprintf(input.io, input.io_size, c"%2d".as_ptr().cast(), index);
            } else {
                snprintf(
                    input.io,
                    input.io_size,
                    c"%2d %s".as_ptr().cast(),
                    index,
                    fname,
                );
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
            input.io,
            if selected {
                h.fallback[2]
            } else {
                *h.highlights[0]
            },
            false,
            m,
        );
        if (*e).line != 0 {
            separator(h);
        }
        let mut a = render::reovim_qf_render_get(r);
        if (*e).line != 0 {
            render::reovim_qf_render_range(a, e, r);
        }
        let types = render::reovim_qf_render_types(i32::from((*e).kind), (*e).number, r);
        garray::concat((*m).arrays, a, types, garray::string_len(types));
        append(h, a, 0);
        if *(*a).data != 0 {
            message::reovim_msg_puts_hl((*a).data, *h.highlights[2], false, m);
        }
        separator(h);
        if !(*e).pattern.is_null() {
            a = render::reovim_qf_render_get(r);
            render::reovim_qf_render_format(a, (*e).pattern, r);
            append(h, a, 0);
            message::reovim_msg_puts((*a).data, m);
            separator(h);
        }
        message::reovim_msg_puts(c" ".as_ptr().cast(), m);
        a = render::reovim_qf_render_get(r);
        let value = if !fname.is_null() || (*e).line != 0 {
            text::reovim_text_skipwhite((*e).text)
        } else {
            (*e).text
        };
        render::reovim_qf_render_format(a, value, r);
        append(h, a, 0);
        message::reovim_msg_prt_line((*a).data, false, m);
    }
}
unsafe fn list(h: &DisplayHost, e: *mut Exarg) {
    unsafe {
        let o = opens(h);
        let c = open::control(o);
        let s = command::reovim_qf_command_stack(e, true, o.commands);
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
            (*messages(h)).options,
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
        (open::windows(o).shorten_names)();
        for (i, name) in [c"qfFileName", c"qfSeparator", c"qfLineNr"]
            .into_iter()
            .enumerate()
        {
            let id = crate::highlight_group::boundary::reovim_group_syn_name2id(
                name.as_ptr().cast(),
                (*messages(h)).groups,
            );
            *h.highlights[i] = if id == 0 {
                h.fallback[usize::from(i == 2)]
            } else {
                id
            };
        }
        let all = (*e).forceit != 0 || (*l).none_valid;
        message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), messages(h));
        let mut item = (*l).first;
        let mut i = 1;
        while !*c.interrupted && i <= (*l).count && !item.is_null() {
            if ((*item).valid != 0 || all) && first <= i && i <= last {
                list_entry(h, item, i, i == (*l).index);
            }
            crate::input::os::reovim_os_breakcheck((*(*messages(h)).prompt_input).os);
            item = (*item).next;
            i += 1;
        }
        render::reovim_qf_render_clear(renders(h));
    }
}
unsafe fn jump_message(
    h: &DisplayHost,
    s: *mut Stack,
    index: i32,
    e: *mut Entry,
    old: *mut c_void,
    line: i32,
) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let m = messages(h);
        let r = renders(h);
        let a = render::reovim_qf_render_get(r);
        if *(*m).scrolled == 0 {
            ((*(*o.commands).buffer).topline)(*w.current_win);
            if *h.redraw != 0 {
                (h.screen)();
            }
        }
        let input = &*(*open::control(o).flow).input;
        let translate = (*h.navigation).translate;
        let deleted = if (*e).cleared != 0 {
            translate(c" (line deleted)".as_ptr().cast())
        } else {
            c"".as_ptr().cast()
        };
        let types = render::reovim_qf_render_types(i32::from((*e).kind), (*e).number, r);
        let length = snprintf(
            input.io,
            input.io_size,
            translate(c"(%d of %d)%s%s: ".as_ptr().cast()),
            index,
            (*(*s).lists.add((*s).current as usize)).count,
            deleted,
            types,
        )
        .max(0) as usize;
        garray::concat((*m).arrays, a, input.io, length.min(input.io_size - 1));
        render::reovim_qf_render_format(a, text::reovim_text_skipwhite((*e).text), r);
        append(h, a, 0);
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
        render::reovim_qf_render_clear(r);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*))=>{
/// # Safety
/// Native entries, scratch buffers, message state and live windows obey their original contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const DisplayHost){unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_qf_display_entry,list_entry,(e:*mut Entry,index:i32,selected:bool));
export!(reovim_qf_display_list,list,(e:*mut Exarg));
export!(reovim_qf_display_jump,jump_message,(s:*mut Stack,index:i32,e:*mut Entry,old:*mut c_void,line:i32));
/// # Safety
/// Output has capacity writable usize elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_display_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let a = [
        size_of::<DisplayHost>(),
        align_of::<DisplayHost>(),
        offset_of!(DisplayHost, navigation),
        offset_of!(DisplayHost, highlights),
        offset_of!(DisplayHost, fallback),
        offset_of!(DisplayHost, redraw),
        offset_of!(DisplayHost, screen),
    ];
    if capacity >= a.len() {
        unsafe {
            ptr::copy_nonoverlapping(a.as_ptr(), out, a.len());
        }
    }
    a.len()
}
