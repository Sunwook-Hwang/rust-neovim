//! Quickfix window creation and file-window selection preserve live editor state.
use super::{
    Stack, buffer,
    command::{self, CommandHost},
    lifecycle, properties, window_state,
};
use crate::{
    command::{
        file_edit::{FileEditHost, reovim_do_ecmd},
        ranges::Exarg,
    },
    options::{self, OptionData, OptionString, OptionValue},
    storage::buffer::reovim_buffer_type,
    value::{
        mbyte::Position,
        window::{self, WindowHost},
    },
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct OpenHost {
    pub commands: *const CommandHost,
    pub file_edit: *const FileEditHost,
    pub option_ids: [i32; 4],
    pub option_local: i32,
    pub switchbuf: *mut *mut u8,
    pub switch_flags: *mut u32,
    pub use_last: u32,
}
pub(super) unsafe fn control(h: &OpenHost) -> &super::control::ControlHost {
    unsafe { &*(*(*(*(*(*h.commands).buffer).render).lifecycle).setters).control }
}
pub(super) unsafe fn windows(h: &OpenHost) -> &WindowHost {
    unsafe { &*(*control(h).flow).windows }
}
pub(super) unsafe fn owner(h: &OpenHost) -> &super::Host {
    unsafe { &*(*(*control(h).flow).parser).ownership }
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(o).cast() }
}
pub(super) unsafe fn is_type(h: &OpenHost, b: *mut c_void, t: i32) -> bool {
    unsafe { reovim_buffer_type(b, t, (*control(h).flow).buffer) }
}
unsafe fn reset(h: &OpenHost) {
    unsafe {
        let w = windows(h);
        *field::<i32>(*w.current_win, w.win_scrollbind) = 0;
        *field::<i32>(*w.current_win, w.win_cursorbind) = 0;
    }
}
unsafe fn find_help(h: &OpenHost) -> *mut c_void {
    unsafe {
        let w = windows(h);
        let mut p = *w.first_win;
        while !p.is_null() {
            if is_type(h, *field(p, w.win_buffer), 0)
                && !*field::<bool>(p, w.win_hide)
                && *field::<bool>(p, w.win_focusable)
            {
                return p;
            }
            p = *field(p, w.win_next);
        }
        ptr::null_mut()
    }
}
unsafe fn find_normal(h: &OpenHost) -> *mut c_void {
    unsafe {
        let w = windows(h);
        let mut p = *w.first_win;
        while !p.is_null() {
            if is_type(h, *field(p, w.win_buffer), 1) {
                return p;
            }
            p = *field(p, w.win_next);
        }
        ptr::null_mut()
    }
}
unsafe fn goto_quickfix(
    h: &OpenHost,
    s: *mut Stack,
    resize: bool,
    size: i32,
    vertical: bool,
) -> i32 {
    unsafe {
        let p = properties::reovim_qf_find_window(s, control(h));
        if p.is_null() {
            return 0;
        }
        let w = windows(h);
        window::reovim_win_goto(p, w);
        if resize {
            if vertical {
                if size != *field::<i32>(p, w.win_width) {
                    window::reovim_win_setwidth_win(size, *w.current_win, w);
                }
            } else if size != *field::<i32>(p, w.win_height)
                && *field::<i32>(p, w.win_height)
                    + *field::<i32>(p, w.win_hsep)
                    + *field::<i32>(p, w.win_status_height)
                    + window::reovim_tabline_height(w)
                    < *w.cmdline_row
            {
                window::reovim_win_setheight_win(size, *w.current_win, w);
            }
        }
        1
    }
}
unsafe fn goto_tab_file(h: &OpenHost, number: i32) -> bool {
    unsafe {
        let w = windows(h);
        let mut t = *w.first_tab;
        while !t.is_null() {
            let mut p = if t == *w.current_tab {
                *w.first_win
            } else {
                *field(t, w.tab_first)
            };
            while !p.is_null() {
                if *field::<i32>(*field(p, w.win_buffer), w.buf_number) == number {
                    window::reovim_goto_tabpage_win(t, p, w);
                    return true;
                }
                p = *field(p, w.win_next);
            }
            t = *field(t, w.tab_next);
        }
        false
    }
}
unsafe fn goto_location_file(h: &OpenHost, mut p: *mut c_void, number: i32, reference: *mut Stack) {
    unsafe {
        let w = windows(h);
        if p.is_null() {
            let mut candidate = *w.first_win;
            while !candidate.is_null() {
                if *field::<i32>(*field(candidate, w.win_buffer), w.buf_number) == number {
                    p = candidate;
                    break;
                }
                candidate = *field(candidate, w.win_next);
            }
            if p.is_null() {
                p = *w.current_win;
                loop {
                    if is_type(h, *field(p, w.win_buffer), 1) {
                        break;
                    }
                    let previous = *field::<*mut c_void>(p, w.win_prev);
                    p = if previous.is_null() {
                        *w.last_win
                    } else {
                        previous
                    };
                    if p == *w.current_win {
                        break;
                    }
                }
            }
        }
        window::reovim_win_goto(p, w);
        if (*field::<*mut Stack>(p, owner(h).window_list)).is_null() && !reference.is_null() {
            lifecycle::reovim_qf_set_location(
                p,
                reference,
                (*(*(*h.commands).buffer).render).lifecycle,
            );
        }
    }
}
unsafe fn goto_quick_file(h: &OpenHost, number: i32) {
    unsafe {
        let w = windows(h);
        let mut p = *w.current_win;
        let mut alternate: *mut c_void = ptr::null_mut();
        loop {
            if *field::<i32>(*field(p, w.win_buffer), w.buf_number) == number {
                break;
            }
            let previous = *field::<*mut c_void>(p, w.win_prev);
            p = if previous.is_null() {
                *w.last_win
            } else {
                previous
            };
            if is_type(h, *field(p, w.win_buffer), 2)
                && (*field::<*mut Stack>(p, owner(h).window_reference)).is_null()
            {
                let previous = *w.prev_win;
                if *h.switch_flags & h.use_last != 0
                    && window::reovim_tabpage_win_valid(*w.current_tab, previous, w)
                    && *field::<i32>(previous, w.win_fixbuf) == 0
                {
                    p = previous;
                } else if !alternate.is_null() {
                    p = alternate;
                } else {
                    let previous = *field::<*mut c_void>(*w.current_win, w.win_prev);
                    p = if !previous.is_null() {
                        previous
                    } else {
                        *field(*w.current_win, w.win_next)
                    };
                }
                break;
            }
            if alternate.is_null()
                && *field::<i32>(p, w.win_preview) == 0
                && *field::<i32>(p, w.win_fixbuf) == 0
                && is_type(h, *field(p, w.win_buffer), 1)
            {
                alternate = p;
            }
        }
        window::reovim_win_goto(p, w);
    }
}
unsafe fn open_file(h: &OpenHost, reference: *mut Stack) -> i32 {
    unsafe {
        let w = windows(h);
        let flags = 0x80 | if reference.is_null() { 0 } else { 0x100 };
        if window::reovim_win_split(0, flags, w) == 0 {
            return 0;
        }
        *h.switchbuf = w.empty_option;
        *h.switch_flags = 0;
        reset(h);
        if !reference.is_null() {
            lifecycle::reovim_qf_set_location(
                *w.current_win,
                reference,
                (*(*(*h.commands).buffer).render).lifecycle,
            );
        }
        1
    }
}
unsafe fn option(h: &OpenHost, slot: usize, text: Option<&'static [u8]>) {
    unsafe {
        let value = if let Some(s) = text {
            OptionValue {
                kind: 2,
                data: OptionData {
                    string: OptionString {
                        data: s.as_ptr().cast_mut(),
                        size: s.len() - 1,
                    },
                },
            }
        } else {
            OptionValue {
                kind: 0,
                data: OptionData { boolean: 0 },
            }
        };
        options::reovim_set_option_value_give_err(
            h.option_ids[slot],
            value,
            h.option_local,
            (*(*control(h).flow).parser).options,
        );
    }
}
unsafe fn set_options(h: &OpenHost) {
    unsafe {
        option(h, 0, None);
        option(h, 1, Some(b"quickfix\0"));
        option(h, 2, Some(b"hide\0"));
        reset(h);
        *field::<i32>(*windows(h).current_win, windows(h).win_diff) = 0;
        option(h, 3, Some(b"manual\0"));
    }
}
unsafe fn open_new(h: &OpenHost, s: *mut Stack, height: i32) -> i32 {
    unsafe {
        let w = windows(h);
        let mut old = *w.current_win;
        let tab = *w.current_tab;
        let b = window_state::reovim_qf_find_buffer(s, control(h));
        let previous = *w.current_win;
        let mut flags = 0;
        if *w.split_modifiers == 0 {
            flags = if (*s).kind == 0 { 0x10 } else { 0x40 };
        }
        flags |= 0x100;
        if (*s).kind == 0 {
            flags |= 0x400;
        }
        if window::reovim_win_split(height, flags, w) == 0 {
            return 0;
        }
        reset(h);
        if (*s).kind == 1 {
            *field::<*mut Stack>(*w.current_win, owner(h).window_reference) = s;
            (*s).refs += 1;
        }
        if old != *w.current_win {
            old = ptr::null_mut();
        }
        let number = if b.is_null() {
            0
        } else {
            *field::<i32>(b, w.buf_number)
        };
        let flags = 0x01 + 0x40 + if b.is_null() { 0 } else { 0x04 };
        if reovim_do_ecmd(
            number,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            flags,
            old,
            h.file_edit,
        ) == 0
        {
            return 0;
        }
        if b.is_null() {
            (*s).buffer = *field::<i32>(*w.current_buf, w.buf_number);
        }
        if !is_type(h, *w.current_buf, 2) {
            set_options(h);
        }
        if *w.current_tab == tab && *field::<i32>(*w.current_win, w.win_width) == *w.columns {
            window::reovim_win_setheight_win(height, *w.current_win, w);
        }
        *field::<i32>(*w.current_win, w.win_fixheight) = 1;
        if window::reovim_tabpage_win_valid(*w.current_tab, previous, w) {
            *w.prev_win = previous;
        }
        1
    }
}
unsafe fn open(h: &OpenHost, e: *mut Exarg) {
    unsafe {
        let s = command::reovim_qf_command_stack(e, true, h.commands);
        if s.is_null() {
            return;
        }
        super::reovim_qf_increment_busy(owner(h));
        let height = if (*e).addr_count != 0 { (*e).line2 } else { 10 };
        let w = windows(h);
        (w.reset_visual)();
        let mut status = 0;
        if *w.tab_modifier == 0 {
            status = goto_quickfix(
                h,
                s,
                (*e).addr_count != 0,
                height,
                *w.split_modifiers & 2 != 0,
            );
        }
        if status == 0 && open_new(h, s, height) == 0 {
            super::reovim_qf_decrement_busy(owner(h));
            return;
        }
        let l = (*s).lists.add((*s).current as usize);
        let b = (*h.commands).buffer;
        buffer::reovim_qf_buffer_title(l, b);
        let line = (*l).index;
        buffer::reovim_qf_buffer_fill(
            l,
            *w.current_buf,
            ptr::null_mut(),
            *field(*w.current_win, w.win_handle),
            b,
        );
        super::reovim_qf_decrement_busy(owner(h));
        let p = field::<Position>(*w.current_win, w.win_cursor);
        (*p).line = line;
        (*p).col = 0;
        crate::cursor::reovim_check_cursor(*w.current_win, (*(*w.mouse).viewport).cursor);
        ((*b).topline)(*w.current_win);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const OpenHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_qf_open_find_help,find_help,()->*mut c_void);
export!(reovim_qf_open_find_normal,find_normal,()->*mut c_void);
export!(reovim_qf_open_goto,goto_quickfix,(s:*mut Stack,resize:bool,size:i32,vertical:bool)->i32);
export!(reovim_qf_open_tab_file,goto_tab_file,(number:i32)->bool);
export!(reovim_qf_open_location_file,goto_location_file,(p:*mut c_void,number:i32,reference:*mut Stack)->());
export!(reovim_qf_open_quick_file,goto_quick_file,(number:i32)->());
export!(reovim_qf_open_file,open_file,(reference:*mut Stack)->i32);
export!(reovim_qf_open_options,set_options,()->());
export!(reovim_qf_open_new,open_new,(s:*mut Stack,height:i32)->i32);
export!(reovim_qf_open,open,(e:*mut Exarg)->());
unsafe extern "C" {
    static reovim_quickfix_open_host: OpenHost;
}
/// # Safety
/// Native supplies a live Ex command and the canonical Quickfix owner.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_qf_open_native(e: *mut Exarg) {
    unsafe { open(&reovim_quickfix_open_host, e) }
}
/// # Safety
/// Output has capacity usize slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_open_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let values = [
        size_of::<OpenHost>(),
        align_of::<OpenHost>(),
        offset_of!(OpenHost, commands),
        offset_of!(OpenHost, file_edit),
        offset_of!(OpenHost, option_ids),
        offset_of!(OpenHost, option_local),
        offset_of!(OpenHost, switchbuf),
        offset_of!(OpenHost, switch_flags),
        offset_of!(OpenHost, use_last),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
