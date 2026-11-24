//! Quickfix window creation and file-window selection preserve live editor state.
use super::{Stack, buffer, command, lifecycle, properties, retired, window_state};
use crate::{
    command::{file_edit::reovim_do_ecmd, ranges::Exarg},
    options::{self, OptionData, OptionString, OptionValue},
    storage::buffer::reovim_buffer_type,
    value::{mbyte::Position, window},
};
use core::{ffi::c_void, ptr};
const OPTION_IDS: [i32; 4] = [297, 29, 27, 109];
const USE_LAST: u32 = 32;
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(o).cast() }
}
pub(super) unsafe fn is_type(b: *mut c_void, t: i32) -> bool {
    unsafe { reovim_buffer_type(b, t, &raw const retired::reovim_storage_buffer_host) }
}
unsafe fn reset() {
    unsafe {
        let w = &retired::reovim_window_host;
        *field::<i32>(*w.current_win, w.win_scrollbind) = 0;
        *field::<i32>(*w.current_win, w.win_cursorbind) = 0;
    }
}
unsafe fn find_help() -> *mut c_void {
    unsafe {
        let w = &retired::reovim_window_host;
        let mut p = *w.first_win;
        while !p.is_null() {
            if is_type(*field(p, w.win_buffer), 0)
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
unsafe fn find_normal() -> *mut c_void {
    unsafe {
        let w = &retired::reovim_window_host;
        let mut p = *w.first_win;
        while !p.is_null() {
            if is_type(*field(p, w.win_buffer), 1) {
                return p;
            }
            p = *field(p, w.win_next);
        }
        ptr::null_mut()
    }
}
unsafe fn goto_quickfix(s: *mut Stack, resize: bool, size: i32, vertical: bool) -> i32 {
    unsafe {
        let p = properties::reovim_qf_find_window(s);
        if p.is_null() {
            return 0;
        }
        let w = &retired::reovim_window_host;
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
unsafe fn goto_tab_file(number: i32) -> bool {
    unsafe {
        let w = &retired::reovim_window_host;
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
unsafe fn goto_location_file(mut p: *mut c_void, number: i32, reference: *mut Stack) {
    unsafe {
        let w = &retired::reovim_window_host;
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
                    if is_type(*field(p, w.win_buffer), 1) {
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
        if (*field::<*mut Stack>(p, retired::reovim_quickfix_host.window_list)).is_null()
            && !reference.is_null()
        {
            lifecycle::reovim_qf_set_location(p, reference);
        }
    }
}
unsafe fn goto_quick_file(number: i32) {
    unsafe {
        let w = &retired::reovim_window_host;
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
            if is_type(*field(p, w.win_buffer), 2)
                && (*field::<*mut Stack>(p, retired::reovim_quickfix_host.window_reference))
                    .is_null()
            {
                let previous = *w.prev_win;
                if retired::swb_flags & USE_LAST != 0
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
                && is_type(*field(p, w.win_buffer), 1)
            {
                alternate = p;
            }
        }
        window::reovim_win_goto(p, w);
    }
}
unsafe fn open_file(reference: *mut Stack) -> i32 {
    unsafe {
        let w = &retired::reovim_window_host;
        let flags = 0x80 | if reference.is_null() { 0 } else { 0x100 };
        if window::reovim_win_split(0, flags, w) == 0 {
            return 0;
        }
        retired::p_swb = w.empty_option;
        retired::swb_flags = 0;
        reset();
        if !reference.is_null() {
            lifecycle::reovim_qf_set_location(*w.current_win, reference);
        }
        1
    }
}
unsafe fn option(slot: usize, text: Option<&'static [u8]>) {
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
            OPTION_IDS[slot],
            value,
            retired::OPT_LOCAL,
            &raw const retired::reovim_option_host,
        );
    }
}
unsafe fn set_options() {
    unsafe {
        option(0, None);
        option(1, Some(b"quickfix\0"));
        option(2, Some(b"hide\0"));
        reset();
        *field::<i32>(
            *retired::reovim_window_host.current_win,
            retired::reovim_window_host.win_diff,
        ) = 0;
        option(3, Some(b"manual\0"));
    }
}
unsafe fn open_new(s: *mut Stack, height: i32) -> i32 {
    unsafe {
        let w = &retired::reovim_window_host;
        let mut old = *w.current_win;
        let tab = *w.current_tab;
        let b = window_state::reovim_qf_find_buffer(s);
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
        reset();
        if (*s).kind == 1 {
            *field::<*mut Stack>(
                *w.current_win,
                retired::reovim_quickfix_host.window_reference,
            ) = s;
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
            &raw const retired::reovim_file_edit_host,
        ) == 0
        {
            return 0;
        }
        if b.is_null() {
            (*s).buffer = *field::<i32>(*w.current_buf, w.buf_number);
        }
        if !is_type(*w.current_buf, 2) {
            set_options();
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
unsafe fn open(e: *mut Exarg) {
    unsafe {
        let s = command::reovim_qf_command_stack(e, true);
        if s.is_null() {
            return;
        }
        let owner = &raw const retired::reovim_quickfix_host;
        super::reovim_qf_increment_busy(owner);
        let height = if (*e).addr_count != 0 { (*e).line2 } else { 10 };
        let w = &retired::reovim_window_host;
        (w.reset_visual)();
        let mut status = 0;
        if *w.tab_modifier == 0 {
            status = goto_quickfix(s, (*e).addr_count != 0, height, *w.split_modifiers & 2 != 0);
        }
        if status == 0 && open_new(s, height) == 0 {
            super::reovim_qf_decrement_busy(owner);
            return;
        }
        let l = (*s).lists.add((*s).current as usize);
        buffer::reovim_qf_buffer_title(l);
        let line = (*l).index;
        buffer::reovim_qf_buffer_fill(
            l,
            *w.current_buf,
            ptr::null_mut(),
            *field(*w.current_win, w.win_handle),
        );
        super::reovim_qf_decrement_busy(owner);
        let p = field::<Position>(*w.current_win, w.win_cursor);
        (*p).line = line;
        (*p).col = 0;
        crate::cursor::reovim_check_cursor(*w.current_win, (*(*w.mouse).viewport).cursor);
        crate::cursor::viewport::scroll::update_topline(*w.current_win);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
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
/// # Safety
/// Native supplies a live Ex command and the canonical Quickfix owner.
pub unsafe extern "C-unwind" fn reovim_qf_open_native(e: *mut Exarg) {
    unsafe { open(e) }
}
