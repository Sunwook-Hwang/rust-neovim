//! Jump controllers preserve list invalidation, live window state and recovery order.
use super::{
    Entry, List, Stack, buffer, control, lifecycle,
    open::{self, OpenHost},
    properties, window_state,
};
use crate::{
    command::{buffer_commands, file_edit},
    fold,
    garray::string_len,
    input::edit::motion::{self, MotionHost},
    search::patterns::{self, SearchHost},
    storage::{buffer::reovim_buffer_current_no_write, memline::Lines},
    value::{mbyte::Position, window},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct JumpHost {
    pub opens: *const OpenHost,
    pub search: *const SearchHost,
    pub motion: *const MotionHost,
    pub folds: *const fold::QueryHost,
    pub help_height: *const i64,
    pub buffer_windows: usize,
    pub fold_flags: *const u32,
    pub fold_quickfix: u32,
    pub advance: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub display: *const super::display::DisplayHost,
}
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
unsafe fn help_window(h: &JumpHost, s: *mut Stack, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let o = &*h.opens;
        let w = open::windows(o);
        let p = if *w.tab_modifier != 0 || new {
            ptr::null_mut()
        } else {
            open::reovim_qf_open_find_help(o)
        };
        if !p.is_null() && *field::<i32>(*field(p, w.win_buffer), h.buffer_windows) > 0 {
            window::reovim_win_enter_ext(p, 1 | 8 | 16, w);
        } else {
            let mut flags = 0x20;
            if *w.split_modifiers == 0
                && *field::<i32>(*w.current_win, w.win_width) != *w.columns
                && *field::<i32>(*w.current_win, w.win_width) < 80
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
            if i64::from(*field::<i32>(*w.current_win, w.win_height)) < *h.help_height {
                window::reovim_win_setheight_win(*h.help_height as i32, *w.current_win, w);
            }
            if (*s).kind == 1 && !new {
                lifecycle::reovim_qf_set_location(
                    *w.current_win,
                    s,
                    (*(*(*o.commands).buffer).render).lifecycle,
                );
            }
        }
        *w.restart_edit = 0;
        1
    }
}
unsafe fn usable_window(h: &JumpHost, number: i32, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let o = &*h.opens;
        let w = open::windows(o);
        let reference: *mut Stack = if new {
            ptr::null_mut()
        } else {
            *field(*w.current_win, open::owner(o).window_reference)
        };
        let mut selected = ptr::null_mut();
        let mut usable = false;
        if !reference.is_null() {
            selected = properties::reovim_qf_find_file_window(reference, open::control(o));
            usable = !selected.is_null();
        }
        if !usable {
            usable = !open::reovim_qf_open_find_normal(o).is_null();
        }
        if !usable && *o.switch_flags & w.switchbuf_usetab != 0 {
            usable = open::reovim_qf_open_tab_file(number, o);
        }
        if (*w.first_win == *w.last_win && open::is_type(o, *w.current_buf, 2)) || !usable || new {
            if open::reovim_qf_open_file(reference, o) != 1 {
                return 0;
            }
            *opened = true;
        } else if !(*field::<*mut Stack>(*w.current_win, open::owner(o).window_reference)).is_null()
        {
            open::reovim_qf_open_location_file(selected, number, reference, o);
        } else {
            open::reovim_qf_open_quick_file(number, o);
        }
        1
    }
}
unsafe fn goto_line(h: &JumpHost, line: i32, column: i32, visual: i8, pattern: *mut u8) {
    unsafe {
        let o = &*h.opens;
        let w = open::windows(o);
        let cursor = (*(*w.mouse).viewport).cursor;
        if pattern.is_null() {
            if line > 0 {
                let lines = field::<Lines>(
                    *w.current_buf,
                    (*(*(*open::control(o).flow).input).memline).lines_offset,
                );
                (*field::<Position>(*w.current_win, w.win_cursor)).line = line.min((*lines).count);
            }
            if column > 0 {
                (*field::<Position>(*w.current_win, w.win_cursor)).extra = 0;
                if visual == 1 {
                    (h.advance)(*w.current_win, column - 1);
                } else {
                    (*field::<Position>(*w.current_win, w.win_cursor)).col = column - 1;
                }
                *field::<bool>(*w.current_win, w.win_set_curswant) = true;
                crate::cursor::reovim_check_cursor(*w.current_win, cursor);
            } else {
                motion::reovim_beginline(1 | 4, h.motion);
            }
        } else {
            let saved = *field::<Position>(*w.current_win, w.win_cursor);
            (*field::<Position>(*w.current_win, w.win_cursor)).line = 0;
            if patterns::reovim_do_search(
                ptr::null_mut(),
                i32::from(b'/'),
                i32::from(b'/'),
                pattern,
                string_len(pattern),
                1,
                0x400,
                ptr::null_mut(),
                h.search,
            ) == 0
            {
                *field::<Position>(*w.current_win, w.win_cursor) = saved;
            }
        }
    }
}
unsafe fn changed(_h: &JumpHost, kind: i32) {
    unsafe {
        jump_error(if kind == 0 { 1 } else { 2 });
    }
}
unsafe fn edit_buffer(
    h: &JumpHost,
    s: *mut Stack,
    e: *mut Entry,
    force: i32,
    previous: i32,
    opened: *mut bool,
) -> i32 {
    unsafe {
        let o = &*h.opens;
        let w = open::windows(o);
        let l = current(s);
        let tick = (*l).changed;
        let old = (*s).current;
        let kind = (*l).kind;
        let id = (*l).id;
        let mut result = 1;
        if (*e).kind == 1 {
            let buffers = (*(*(*(*o.file_edit).editing).normal).lifecycle).buffers;
            if !buffer_commands::reovim_cmd_can_abandon(*w.current_buf, force != 0, buffers) {
                reovim_buffer_current_no_write((*open::control(o).flow).buffer);
                return 0;
            }
            result = file_edit::reovim_do_ecmd(
                (*e).buffer,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                1 + 2,
                if previous == *field::<i32>(*w.current_win, w.win_handle) {
                    *w.current_win
                } else {
                    ptr::null_mut()
                },
                o.file_edit,
            );
        } else {
            let number = (*e).buffer;
            if force == 0
                && *field::<i32>(*w.current_win, w.win_fixbuf) != 0
                && *field::<i32>(*w.current_buf, w.buf_number) != number
            {
                if (*s).kind == 1 {
                    jump_error(3);
                    return 0;
                }
                let p = *w.prev_win;
                if window::reovim_tabpage_win_valid(*w.current_tab, p, w)
                    && *field::<i32>(p, w.win_fixbuf) == 0
                    && !open::is_type(o, *field(p, w.win_buffer), 2)
                {
                    window::reovim_win_goto(p, w);
                }
                if *field::<i32>(*w.current_win, w.win_fixbuf) != 0 {
                    if window::reovim_win_split(0, 0, w) == 1 {
                        *opened = true;
                    }
                    if *field::<i32>(*w.current_win, w.win_fixbuf) != 0 {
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
            if p.is_null() && *field::<*mut Stack>(*w.current_win, open::owner(o).window_list) != s
            {
                jump_error(4);
                *opened = false;
                return 6;
            }
        }
        if kind == 0 && !window_state::reovim_qf_valid_id(ptr::null_mut(), id, open::control(o)) {
            changed(h, 0);
            return 6;
        }
        if old != (*s).current
            || tick != (*l).changed
            || !control::reovim_qf_entry_present(l, e, open::control(o))
        {
            changed(h, kind);
            return 6;
        }
        result
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn to_buffer(
    h: &JumpHost,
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
        let o = &*h.opens;
        let w = open::windows(o);
        let old = *w.current_buf;
        let line = (*field::<Position>(*w.current_win, w.win_cursor)).line;
        let mut result = 1;
        if (*e).buffer != 0 {
            result = edit_buffer(h, s, e, force, previous, opened);
            if result != 1 {
                return result;
            }
        }
        if *w.current_buf == old {
            crate::value::marks::reovim_setpcmark(w.marks_host);
        }
        goto_line(h, (*e).line, (*e).column, (*e).visual, (*e).pattern);
        if *h.fold_flags & h.fold_quickfix != 0 && openfold != 0 {
            fold::reovim_fold_open_cursor(h.folds);
        }
        if print {
            super::display::reovim_qf_display_jump(s, index, e, old, line, h.display);
        }
        result
    }
}
unsafe fn open_window(
    h: &JumpHost,
    s: *mut Stack,
    e: *mut Entry,
    new: bool,
    opened: *mut bool,
) -> i32 {
    unsafe {
        let o = &*h.opens;
        let w = open::windows(o);
        let l = current(s);
        let tick = (*l).changed;
        let old = (*s).current;
        let kind = (*l).kind;
        if (*e).kind == 1
            && (!open::is_type(o, *field(*w.current_win, w.win_buffer), 0) || *w.tab_modifier != 0)
            && help_window(h, s, new, opened) == 0
        {
            return 0;
        }
        if old != (*s).current
            || tick != (*l).changed
            || !control::reovim_qf_entry_present(l, e, open::control(o))
        {
            changed(h, kind);
            return 6;
        }
        if open::is_type(o, *w.current_buf, 2) && !*opened {
            if (*e).buffer == 0 {
                return 2;
            }
            if usable_window(h, (*e).buffer, new, opened) == 0 {
                return 0;
            }
        }
        if old != (*s).current
            || tick != (*l).changed
            || !control::reovim_qf_entry_present(l, e, open::control(o))
        {
            changed(h, kind);
            return 6;
        }
        1
    }
}
unsafe fn jump_new(
    h: &JumpHost,
    mut s: *mut Stack,
    direction: i32,
    number: i32,
    force: i32,
    new: bool,
) {
    unsafe {
        let o = &*h.opens;
        let w = open::windows(o);
        let old_switch = *o.switchbuf;
        let old_flags = *o.switch_flags;
        let key = *(*(*o.commands).buffer).key_typed;
        if s.is_null() {
            s = *open::owner(o).global;
            assert!(!s.is_null());
        }
        if super::reovim_qf_stack_empty(s) || super::reovim_qf_list_empty(current(s)) {
            jump_error(0);
            return;
        }
        super::reovim_qf_increment_busy(open::owner(o));
        let l = current(s);
        let old_e = (*l).current;
        let old_index = (*l).index;
        let mut index = old_index;
        let mut e =
            control::reovim_qf_get_entry(l, number, direction, &mut index, open::control(o));
        if e.is_null() {
            e = old_e;
            index = old_index;
        } else {
            (*l).index = index;
            (*l).current = e;
            let print = !buffer::reovim_qf_buffer_position(s, old_index, (*o.commands).buffer);
            let previous = *field::<i32>(*w.current_win, w.win_handle);
            let mut opened = false;
            let result = open_window(h, s, e, new, &mut opened);
            if result == 0 {
                e = old_e;
                index = old_index;
            } else if result == 6 {
                s = ptr::null_mut();
                e = ptr::null_mut();
            } else if result != 2 {
                let result = to_buffer(
                    h,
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
                        window::reovim_win_close(*w.current_win, true, false, w);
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
        if *o.switchbuf != old_switch && *o.switchbuf == w.empty_option {
            *o.switchbuf = old_switch;
            *o.switch_flags = old_flags;
        }
        super::reovim_qf_decrement_busy(open::owner(o));
    }
}
unsafe fn jump(h: &JumpHost, s: *mut Stack, direction: i32, number: i32, force: i32) {
    unsafe { jump_new(h, s, direction, number, force, false) }
}
unsafe fn first(h: &JumpHost, s: *mut Stack, id: u32, force: i32) {
    unsafe {
        if super::reovim_qf_restore(s, id) == 0
            || !window::reovim_check_can_set_curbuf_forceit(force, open::windows(&*h.opens))
        {
            return;
        }
        if !super::reovim_qf_list_empty(current(s)) {
            jump(h, s, 0, 0, force);
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Live Quickfix and editor state satisfy the corresponding Native jump contract.
#[unsafe(no_mangle)]#[allow(clippy::too_many_arguments)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const JumpHost)->$r{unsafe{$inner(&*host,$($a),*)}}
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
/// # Safety
/// Output has capacity usize slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_jump_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let values = [
        size_of::<JumpHost>(),
        align_of::<JumpHost>(),
        offset_of!(JumpHost, opens),
        offset_of!(JumpHost, search),
        offset_of!(JumpHost, motion),
        offset_of!(JumpHost, folds),
        offset_of!(JumpHost, help_height),
        offset_of!(JumpHost, buffer_windows),
        offset_of!(JumpHost, fold_flags),
        offset_of!(JumpHost, fold_quickfix),
        offset_of!(JumpHost, display),
        offset_of!(JumpHost, advance),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
