//! Ex navigation and history preserve range, message and buffer-update ordering.
use super::{
    Stack, adjacent, buffer, command,
    jump::{self, JumpHost},
    open, properties,
};
use crate::{command::ranges::Exarg, garray::string_len, message, value::mbyte::Position};
use core::{ffi::c_void, ptr};
unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
#[repr(C)]
pub struct NavigationHost {
    pub jumps: *const JumpHost,
    pub messages: *const message::Host,
    pub ids: [i32; 32],
    pub buffer_flags: usize,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
}
unsafe fn navigation_error(code: i32) {
    let msg = match code {
        0 => c"E42: No Errors",
        1 => c"E776: No location list",
        2 => c"E16: Invalid range",
        3 => c"E380: At bottom of quickfix stack",
        4 => c"E381: At top of quickfix stack",
        5 => c"E553: No more items",
        _ => return,
    };
    unsafe {
        crate::message::emsg(msg.as_ptr().cast());
    }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn current(s: *mut Stack) -> *mut super::List {
    unsafe { (*s).lists.add((*s).current as usize) }
}
unsafe fn stack(h: &NavigationHost, e: *mut Exarg, print: bool) -> *mut Stack {
    unsafe { command::reovim_qf_command_stack(e, print, (*(*h.jumps).opens).commands) }
}
// These are compiler-provided command identities, grouped by their original switch cases.
fn command_in(h: &NavigationHost, e: &Exarg, range: core::ops::Range<usize>) -> bool {
    h.ids[range].contains(&e.cmdidx)
}
#[inline(never)]
unsafe fn history_message(h: &NavigationHost, s: *mut Stack, index: i32, lead: *const u8) {
    unsafe {
        let l = (*s).lists.add(index as usize);
        let mut text = [0u8; 1025];
        snprintf(
            text.as_mut_ptr(),
            text.len(),
            (h.translate)(c"%serror list %d of %d; %d errors ".as_ptr().cast()),
            lead,
            index + 1,
            (*s).count,
            (*l).count,
        );
        if !(*l).title.is_null() {
            let mut n = string_len(text.as_ptr());
            if n < 34 {
                text[n..34].fill(b' ');
                text[34] = 0;
                n = 34;
            }
            let mut title = (*l).title;
            while n < text.len() - 1 && *title != 0 {
                text[n] = *title;
                n += 1;
                title = title.add(1);
            }
            text[n] = 0;
        }
        message::reovim_trunc_string(
            text.as_ptr(),
            text.as_mut_ptr(),
            *(*h.messages).columns - 1,
            1025,
            h.messages,
        );
        message::reovim_msg(text.as_ptr(), 0, h.messages);
    }
}
unsafe fn history(h: &NavigationHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, false);
        if (*e).addr_count > 0 {
            if s.is_null() {
                navigation_error(1);
                return;
            }
            if (*e).line2 > 0 && (*e).line2 <= (*s).count {
                (*s).current = (*e).line2 - 1;
                history_message(h, s, (*s).current, c"".as_ptr().cast());
                buffer::reovim_qf_buffer_update(
                    s,
                    ptr::null_mut(),
                    (*(*(*h.jumps).opens).commands).buffer,
                );
            } else {
                navigation_error(2);
            }
            return;
        }
        if s.is_null() || (*s).count <= 0 {
            message::reovim_msg((h.translate)(c"No entries".as_ptr().cast()), 0, h.messages);
        } else {
            let mut i = 0;
            while i < (*s).count {
                history_message(
                    h,
                    s,
                    i,
                    if i == (*s).current {
                        c"> ".as_ptr().cast()
                    } else {
                        c"  ".as_ptr().cast()
                    },
                );
                i += 1;
            }
        }
    }
}
unsafe fn age(h: &NavigationHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, true);
        if s.is_null() {
            return;
        }
        let mut n = if (*e).addr_count != 0 { (*e).line2 } else { 1 };
        while n != 0 {
            n = n.wrapping_sub(1);
            if command_in(h, &*e, 0..2) {
                if (*s).current == 0 {
                    navigation_error(3);
                    break;
                }
                (*s).current -= 1;
            } else {
                if (*s).current >= (*s).count - 1 {
                    navigation_error(4);
                    break;
                }
                (*s).current += 1;
            }
        }
        history_message(h, s, (*s).current, c"".as_ptr().cast());
        buffer::reovim_qf_buffer_update(s, ptr::null_mut(), (*(*(*h.jumps).opens).commands).buffer);
    }
}
unsafe fn select(h: &NavigationHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, true);
        if s.is_null() {
            return;
        }
        let mut index = if (*e).addr_count > 0 {
            (*e).line2
        } else if command_in(h, &*e, 2..4) {
            0
        } else if command_in(h, &*e, 4..8) {
            1
        } else {
            32767
        };
        if command_in(h, &*e, 8..12) {
            let n = if (*e).addr_count > 0 {
                assert!((*e).line1 >= 0);
                (*e).line1 as usize
            } else {
                1
            };
            let valid = adjacent::reovim_qf_nth_file_or_entry(
                current(s),
                n,
                command_in(h, &*e, 10..12),
                open::control(&*(*h.jumps).opens),
            );
            assert!(valid <= i32::MAX as usize);
            index = valid as i32;
        }
        jump::reovim_qf_jump(s, 0, index, (*e).forceit, h.jumps);
    }
}
unsafe fn next(h: &NavigationHost, e: *mut Exarg) {
    unsafe {
        let s = stack(h, e, true);
        if s.is_null() {
            return;
        }
        let n = if (*e).addr_count > 0 && !command_in(h, &*e, 8..12) {
            (*e).line2
        } else {
            1
        };
        let direction = if command_in(h, &*e, 12..16) {
            -1
        } else if command_in(h, &*e, 16..18) || command_in(h, &*e, 10..12) {
            3
        } else if command_in(h, &*e, 18..22) {
            -3
        } else {
            1
        };
        jump::reovim_qf_jump(s, direction, n, (*e).forceit, h.jumps);
    }
}
unsafe fn nearby(h: &NavigationHost, e: *mut Exarg) {
    unsafe {
        if (*e).addr_count > 0 && (*e).line2 <= 0 {
            navigation_error(2);
            return;
        }
        let o = &*(*h.jumps).opens;
        let w = open::windows(o);
        let flags = if command_in(h, &*e, 22..26) { 1 } else { 2 };
        if *field::<i32>(*w.current_buf, h.buffer_flags) & flags == 0 {
            navigation_error(0);
            return;
        }
        let s = stack(h, e, true);
        if s.is_null() {
            return;
        }
        let l = current(s);
        if !super::reovim_qf_list_valid(l) {
            navigation_error(0);
            return;
        }
        let direction = if [h.ids[23], h.ids[25], h.ids[27], h.ids[29]].contains(&(*e).cmdidx) {
            1
        } else {
            -1
        };
        let mut p = *field::<Position>(*w.current_win, w.win_cursor);
        p.col += 1;
        let index = adjacent::reovim_qf_adjacent(
            l,
            *field::<i32>(*w.current_buf, w.buf_number),
            &mut p,
            if (*e).addr_count > 0 { (*e).line2 } else { 0 },
            direction,
            [h.ids[22], h.ids[23], h.ids[26], h.ids[27]].contains(&(*e).cmdidx),
            open::control(o),
        );
        if index > 0 {
            jump::reovim_qf_jump(s, 0, index, 0, h.jumps);
        } else {
            navigation_error(5);
        }
    }
}
unsafe fn view(h: &NavigationHost, split: bool) {
    unsafe {
        let o = &*(*h.jumps).opens;
        let w = open::windows(o);
        let owner = open::owner(o);
        let mut s = *owner.global;
        assert!(!s.is_null());
        if properties::ll_window(open::control(o), *w.current_win) {
            s = *field(*w.current_win, owner.window_reference);
        }
        if (*current(s)).count <= 0 {
            navigation_error(0);
            return;
        }
        if split {
            jump::reovim_qf_jump_new(
                s,
                0,
                (*field::<Position>(*w.current_win, w.win_cursor)).line,
                0,
                true,
                h.jumps,
            );
            crate::command::services::reovim_do_cmdline_cmd(
                c"clearjumps".as_ptr().cast(),
                (*(*(*o.file_edit).editing).normal).services,
            );
            return;
        }
        crate::command::services::reovim_do_cmdline_cmd(
            if properties::ll_window(open::control(o), *w.current_win) {
                c".ll".as_ptr().cast()
            } else {
                c".cc".as_ptr().cast()
            },
            (*(*(*o.file_edit).editing).normal).services,
        );
    }
}
macro_rules! export {($name:ident,$inner:ident,($($a:ident:$t:ty),*))=>{
/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
#[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const NavigationHost){unsafe {$inner(&*host,$($a),*)}}
};}
export!(reovim_qf_history_message,history_message,(s:*mut Stack,index:i32,lead:*const u8));
export!(reovim_qf_history,history,(e:*mut Exarg));
export!(reovim_qf_age,age,(e:*mut Exarg));
export!(reovim_qf_select,select,(e:*mut Exarg));
export!(reovim_qf_next,next,(e:*mut Exarg));
export!(reovim_qf_nearby,nearby,(e:*mut Exarg));
export!(reovim_qf_view,view,(split:bool));
/// # Safety
/// Output has capacity writable usize elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_navigation_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let v = [
        size_of::<NavigationHost>(),
        align_of::<NavigationHost>(),
        offset_of!(NavigationHost, jumps),
        offset_of!(NavigationHost, messages),
        offset_of!(NavigationHost, ids),
        offset_of!(NavigationHost, buffer_flags),
        offset_of!(NavigationHost, translate),
    ];
    if capacity >= v.len() {
        unsafe {
            ptr::copy_nonoverlapping(v.as_ptr(), out, v.len());
        }
    }
    v.len()
}
