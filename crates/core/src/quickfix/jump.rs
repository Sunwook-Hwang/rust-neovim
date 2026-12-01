//! Jump controllers preserve list invalidation, live window state and recovery order.
use super::{
    Entry, List, Stack, buffer, control, display, lifecycle, open, properties, retired,
    window_state,
};
use crate::{
    command::{buffer_commands, file_edit},
    fold,
    garray::string_len,
    input::edit::motion,
    search::patterns,
    storage::{buffer::reovim_buffer_current_no_write, memline::Lines},
    value::{mbyte::Position, window},
};
use core::{ffi::c_void, ptr};
pub(super) const BUFFER_WINDOWS: usize = 136;
const FOLD_QUICKFIX: u32 = 32;
unsafe fn jump_error(code: i32) {
    let msg = match code {
        0 => c"E42: No Errors",
        1 => c"E925: Current quickfix list was changed",
        2 => c"E926: Current location list was changed",
        3 => c"E1513: Cannot switch buffer. 'winfixbuf' is enabled",
        4 => c"E924: Current window was closed",
        _ => return,
    };
    unsafe {
        crate::message::emsg(msg.as_ptr().cast());
    }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn current(s: *mut Stack) -> *mut List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
unsafe fn help_window(s: *mut Stack, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let w = retired::window_host();
        let p = if *w.tab_modifier() != 0 || new {
            ptr::null_mut()
        } else {
            open::reovim_qf_open_find_help()
        };
        if !p.is_null()
            && *field::<i32>(*field(p, crate::value::window::WIN_BUFFER), BUFFER_WINDOWS) > 0
        {
            window::reovim_win_enter_ext(p, 1 | 8 | 16, w);
        } else {
            let mut flags = 0x20;
            if *w.split_modifiers() == 0
                && *field::<i32>(*w.current_win(), crate::value::window::WIN_WIDTH) != *w.columns()
                && *field::<i32>(*w.current_win(), crate::value::window::WIN_WIDTH) < 80
            {
                flags |= 8;
            }
            if (*s).kind == 1 && !new {
                flags |= 0x100;
            }
            if window::reovim_win_split(0, flags, w) == 0 {
                return 0;
            }
            *opened = true;
            if i64::from(*field::<i32>(
                *w.current_win(),
                crate::value::window::WIN_HEIGHT,
            )) < *retired::p_hh_ptr()
            {
                window::reovim_win_setheight_win(*retired::p_hh_ptr() as i32, *w.current_win(), w);
            }
            if (*s).kind == 1 && !new {
                lifecycle::reovim_qf_set_location(*w.current_win(), s);
            }
        }
        *w.restart_edit() = 0;
        1
    }
}
unsafe fn usable_window(number: i32, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let w = retired::window_host();
        let reference: *mut Stack = if new {
            ptr::null_mut()
        } else {
            *field(*w.current_win(), crate::quickfix::OFF_WIN_LL_REF)
        };
        let mut selected = ptr::null_mut();
        let mut usable = false;
        if !reference.is_null() {
            selected = properties::reovim_qf_find_file_window(reference);
            usable = !selected.is_null();
        }
        if !usable {
            usable = !open::reovim_qf_open_find_normal().is_null();
        }
        if !usable && *retired::swb_flags_ptr() & crate::value::window::SWITCHBUF_USETAB != 0 {
            usable = open::reovim_qf_open_tab_file(number);
        }
        if (*w.first_win() == *w.last_win() && open::is_type(*w.current_buf(), 2)) || !usable || new
        {
            if open::reovim_qf_open_file(reference) != 1 {
                return 0;
            }
            *opened = true;
        } else if !(*field::<*mut Stack>(*w.current_win(), crate::quickfix::OFF_WIN_LL_REF))
            .is_null()
        {
            open::reovim_qf_open_location_file(selected, number, reference);
        } else {
            open::reovim_qf_open_quick_file(number);
        }
        1
    }
}
unsafe fn goto_line(line: i32, column: i32, visual: i8, pattern: *mut u8) {
    unsafe {
        let w = retired::window_host();
        let cursor = crate::host_tables::cursor();
        if pattern.is_null() {
            if line > 0 {
                let lines = field::<Lines>(*w.current_buf(), crate::storage::memline::LINES_OFFSET);
                (*field::<Position>(*w.current_win(), w.win_cursor())).line =
                    line.min((*lines).count);
            }
            if column > 0 {
                (*field::<Position>(*w.current_win(), w.win_cursor())).extra = 0;
                if visual == 1 {
                    retired::coladvance(*w.current_win(), column - 1);
                } else {
                    (*field::<Position>(*w.current_win(), w.win_cursor())).col = column - 1;
                }
                *field::<bool>(*w.current_win(), crate::value::window::WIN_SET_CURSWANT) = true;
                crate::cursor::reovim_check_cursor(*w.current_win(), cursor);
            } else {
                motion::reovim_beginline(1 | 4, &raw const retired::reovim_insert_motion_host);
            }
        } else {
            let saved = *field::<Position>(*w.current_win(), w.win_cursor());
            (*field::<Position>(*w.current_win(), w.win_cursor())).line = 0;
            if patterns::reovim_do_search(
                ptr::null_mut(),
                i32::from(b'/'),
                i32::from(b'/'),
                pattern,
                string_len(pattern),
                1,
                0x400,
                ptr::null_mut(),
                &raw const retired::reovim_search_host,
            ) == 0
            {
                *field::<Position>(*w.current_win(), w.win_cursor()) = saved;
            }
        }
    }
}
unsafe fn changed(kind: i32) {
    unsafe {
        jump_error(if kind == 0 { 1 } else { 2 });
    }
}
unsafe fn edit_buffer(
    s: *mut Stack,
    e: *mut Entry,
    force: i32,
    previous: i32,
    opened: *mut bool,
) -> i32 {
    unsafe {
        let w = retired::window_host();
        let l = current(s);
        let tick = (*l).changed;
        let old = (*s).current;
        let kind = (*l).kind;
        let id = (*l).id;
        let mut result = 1;
        if (*e).kind == 1 {
            let buffers = (*crate::command::ex_docmd_retired::normal_native::lifecycle()).buffers();
            if !buffer_commands::reovim_cmd_can_abandon(*w.current_buf(), force != 0, buffers) {
                reovim_buffer_current_no_write(retired::storage_buffer_host());
                return 0;
            }
            result = file_edit::reovim_do_ecmd(
                (*e).buffer,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                1 + 2,
                if previous == *field::<i32>(*w.current_win(), crate::value::window::WIN_HANDLE) {
                    *w.current_win()
                } else {
                    ptr::null_mut()
                },
            );
        } else {
            let number = (*e).buffer;
            if force == 0
                && *field::<i32>(*w.current_win(), crate::value::window::WIN_FIXBUF) != 0
                && *field::<i32>(*w.current_buf(), crate::value::window::BUF_NUMBER) != number
            {
                if (*s).kind == 1 {
                    jump_error(3);
                    return 0;
                }
                let p = *w.prev_win();
                if window::reovim_tabpage_win_valid(*w.current_tab(), p, w)
                    && *field::<i32>(p, crate::value::window::WIN_FIXBUF) == 0
                    && !open::is_type(*field(p, crate::value::window::WIN_BUFFER), 2)
                {
                    window::reovim_win_goto(p, w);
                }
                if *field::<i32>(*w.current_win(), crate::value::window::WIN_FIXBUF) != 0 {
                    if window::reovim_win_split(0, 0, w) == 1 {
                        *opened = true;
                    }
                    if *field::<i32>(*w.current_win(), crate::value::window::WIN_FIXBUF) != 0 {
                        jump_error(3);
                        result = 0;
                    }
                }
            }
            if result == 1 {
                result = window::reovim_buflist_getfile(number, 1, 1 | 4, force, w);
            }
        }
        if kind == 1 {
            let p = window::reovim_win_id2wp(previous, w);
            if p.is_null()
                && *field::<*mut Stack>(*w.current_win(), crate::quickfix::OFF_WIN_LL) != s
            {
                jump_error(4);
                *opened = false;
                return 6;
            }
        }
        if kind == 0 && !window_state::reovim_qf_valid_id(ptr::null_mut(), id) {
            changed(0);
            return 6;
        }
        if old != (*s).current || tick != (*l).changed || !control::reovim_qf_entry_present(l, e) {
            changed(kind);
            return 6;
        }
        result
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn to_buffer(
    s: *mut Stack,
    index: i32,
    e: *mut Entry,
    force: i32,
    previous: i32,
    opened: *mut bool,
    openfold: i32,
    print: bool,
) -> i32 {
    unsafe {
        let w = retired::window_host();
        let old = *w.current_buf();
        let line = (*field::<Position>(*w.current_win(), w.win_cursor())).line;
        let mut result = 1;
        if (*e).buffer != 0 {
            result = edit_buffer(s, e, force, previous, opened);
            if result != 1 {
                return result;
            }
        }
        if *w.current_buf() == old {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        }
        goto_line((*e).line, (*e).column, (*e).visual, (*e).pattern);
        if *retired::fdo_flags_ptr() & FOLD_QUICKFIX != 0 && openfold != 0 {
            fold::reovim_fold_open_cursor(&raw const crate::fold::retired::reovim_fold_query_host);
        }
        if print {
            display::reovim_qf_display_jump(s, index, e, old, line);
        }
        result
    }
}
unsafe fn open_window(s: *mut Stack, e: *mut Entry, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let w = retired::window_host();
        let l = current(s);
        let tick = (*l).changed;
        let old = (*s).current;
        let kind = (*l).kind;
        if (*e).kind == 1
            && (!open::is_type(
                *field(*w.current_win(), crate::value::window::WIN_BUFFER),
                0,
            ) || *w.tab_modifier() != 0)
            && help_window(s, new, opened) == 0
        {
            return 0;
        }
        if old != (*s).current || tick != (*l).changed || !control::reovim_qf_entry_present(l, e) {
            changed(kind);
            return 6;
        }
        if open::is_type(*w.current_buf(), 2) && !*opened {
            if (*e).buffer == 0 {
                return 2;
            }
            if usable_window((*e).buffer, new, opened) == 0 {
                return 0;
            }
        }
        if old != (*s).current || tick != (*l).changed || !control::reovim_qf_entry_present(l, e) {
            changed(kind);
            return 6;
        }
        1
    }
}
unsafe fn jump_new(mut s: *mut Stack, direction: i32, number: i32, force: i32, new: bool) {
    unsafe {
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        let old_switch = *retired::p_swb_ptr();
        let old_flags = *retired::swb_flags_ptr();
        let key = *retired::key_typed_ptr();
        if s.is_null() {
            s = *owner.global();
            assert!(!s.is_null());
        }
        if super::reovim_qf_stack_empty(s) || super::reovim_qf_list_empty(current(s)) {
            jump_error(0);
            return;
        }
        super::reovim_qf_increment_busy(owner);
        let l = current(s);
        let old_e = (*l).current;
        let old_index = (*l).index;
        let mut index = old_index;
        let mut e = control::reovim_qf_get_entry(l, number, direction, &mut index);
        if e.is_null() {
            e = old_e;
            index = old_index;
        } else {
            (*l).index = index;
            (*l).current = e;
            let print = !buffer::reovim_qf_buffer_position(s, old_index);
            let previous = *field::<i32>(*w.current_win(), crate::value::window::WIN_HANDLE);
            let mut opened = false;
            let result = open_window(s, e, new, &mut opened);
            if result == 0 {
                e = old_e;
                index = old_index;
            } else if result == 6 {
                s = ptr::null_mut();
                e = ptr::null_mut();
            } else if result != 2 {
                let result = to_buffer(
                    s,
                    index,
                    e,
                    force,
                    previous,
                    &mut opened,
                    i32::from(key),
                    print,
                );
                if result == 6 {
                    s = ptr::null_mut();
                    e = ptr::null_mut();
                }
                if result != 1 {
                    if opened {
                        window::reovim_win_close(*w.current_win(), true, false, w);
                    }
                    if !e.is_null() && (*e).buffer != 0 {
                        e = old_e;
                        index = old_index;
                    }
                }
            }
        }
        if !s.is_null() {
            (*l).current = e;
            (*l).index = index;
        }
        if *retired::p_swb_ptr() != old_switch && *retired::p_swb_ptr() == w.empty_option() {
            *retired::p_swb_ptr() = old_switch;
            *retired::swb_flags_ptr() = old_flags;
        }
        super::reovim_qf_decrement_busy(owner);
    }
}
unsafe fn jump(s: *mut Stack, direction: i32, number: i32, force: i32) {
    unsafe { jump_new(s, direction, number, force, false) }
}
unsafe fn first(s: *mut Stack, id: u32, force: i32) {
    unsafe {
        if super::reovim_qf_restore(s, id) == 0
            || !window::reovim_check_can_set_curbuf_forceit(
                force,
                retired::window_host() as *const _,
            )
        {
            return;
        }
        if !super::reovim_qf_list_empty(current(s)) {
            jump(s, 0, 0, force);
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Live Quickfix and editor state satisfy the corresponding Native jump contract.
#[allow(clippy::too_many_arguments)]pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_qf_jump_help,help_window,(s:*mut Stack,new:bool,opened:*mut bool)->i32);
export!(reovim_qf_jump_usable,usable_window,(number:i32,new:bool,opened:*mut bool)->i32);
export!(reovim_qf_jump_line,goto_line,(line:i32,column:i32,visual:i8,pattern:*mut u8)->());
export!(reovim_qf_jump_edit,edit_buffer,(s:*mut Stack,e:*mut Entry,force:i32,previous:i32,opened:*mut bool)->i32);
export!(reovim_qf_jump_buffer,to_buffer,(s:*mut Stack,index:i32,e:*mut Entry,force:i32,previous:i32,opened:*mut bool,openfold:i32,print:bool)->i32);
export!(reovim_qf_jump_open,open_window,(s:*mut Stack,e:*mut Entry,new:bool,opened:*mut bool)->i32);
export!(reovim_qf_jump_new,jump_new,(s:*mut Stack,direction:i32,number:i32,force:i32,new:bool)->());
export!(reovim_qf_jump,jump,(s:*mut Stack,direction:i32,number:i32,force:i32)->());
export!(reovim_qf_jump_first,first,(s:*mut Stack,id:u32,force:i32)->());
