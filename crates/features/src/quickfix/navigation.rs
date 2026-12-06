//! Ex navigation and history preserve range, message and buffer-update ordering.
use super::{Stack, adjacent, buffer, command, jump, properties, retired};
use crate::ffi::libc_ext::snprintf;
use crate::{garray::string_len, message, value::abi_types::Exarg, value::mbyte::Position};
use core::{ffi::c_void, ptr};
const IDS: [i32; 32] = [
    91, 257, 59, 243, 104, 261, 67, 235, 62, 228, 66, 234, 101, 259, 44, 211, 86, 252, 102, 260,
    45, 212, 48, 57, 56, 52, 214, 223, 222, 219, 85, 251,
];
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
unsafe fn stack(e: *mut Exarg, print: bool) -> *mut Stack {
    unsafe { command::reovim_qf_command_stack(e, print) }
}
// These are compiler-provided command identities, grouped by their original switch cases.
fn command_in(e: &Exarg, range: core::ops::Range<usize>) -> bool {
    IDS[range].contains(&e.cmdidx)
}
#[inline(never)]
unsafe fn history_message(s: *mut Stack, index: i32, lead: *const u8) {
    unsafe {
        let l = (*s).lists.add(index as usize);
        let mut text = [0u8; 1025];
        snprintf(
            text.as_mut_ptr(),
            text.len(),
            c"%serror list %d of %d; %d errors ".as_ptr().cast(),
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
            *crate::message::host::columns() - 1,
            1025,
        );
        message::reovim_msg(text.as_ptr(), 0);
    }
}
unsafe fn history(e: *mut Exarg) {
    unsafe {
        let s = stack(e, false);
        if (*e).addr_count > 0 {
            if s.is_null() {
                navigation_error(1);
                return;
            }
            if (*e).line2 > 0 && (*e).line2 <= (*s).count {
                (*s).current = (*e).line2 - 1;
                history_message(s, (*s).current, c"".as_ptr().cast());
                buffer::reovim_qf_buffer_update(s, ptr::null_mut());
            } else {
                navigation_error(2);
            }
            return;
        }
        if s.is_null() || (*s).count <= 0 {
            message::reovim_msg(c"No entries".as_ptr().cast(), 0);
        } else {
            let mut i = 0;
            while i < (*s).count {
                history_message(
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
unsafe fn age(e: *mut Exarg) {
    unsafe {
        let s = stack(e, true);
        if s.is_null() {
            return;
        }
        let mut n = if (*e).addr_count != 0 { (*e).line2 } else { 1 };
        while n != 0 {
            n = n.wrapping_sub(1);
            if command_in(&*e, 0..2) {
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
        history_message(s, (*s).current, c"".as_ptr().cast());
        buffer::reovim_qf_buffer_update(s, ptr::null_mut());
    }
}
unsafe fn select(e: *mut Exarg) {
    unsafe {
        let s = stack(e, true);
        if s.is_null() {
            return;
        }
        let mut index = if (*e).addr_count > 0 {
            (*e).line2
        } else if command_in(&*e, 2..4) {
            0
        } else if command_in(&*e, 4..8) {
            1
        } else {
            32767
        };
        if command_in(&*e, 8..12) {
            let n = if (*e).addr_count > 0 {
                assert!((*e).line1 >= 0);
                (*e).line1 as usize
            } else {
                1
            };
            let valid =
                adjacent::reovim_qf_nth_file_or_entry(current(s), n, command_in(&*e, 10..12));
            assert!(valid <= i32::MAX as usize);
            index = valid as i32;
        }
        jump::reovim_qf_jump(s, 0, index, (*e).forceit);
    }
}
unsafe fn next(e: *mut Exarg) {
    unsafe {
        let s = stack(e, true);
        if s.is_null() {
            return;
        }
        let n = if (*e).addr_count > 0 && !command_in(&*e, 8..12) {
            (*e).line2
        } else {
            1
        };
        let direction = if command_in(&*e, 12..16) {
            -1
        } else if command_in(&*e, 16..18) || command_in(&*e, 10..12) {
            3
        } else if command_in(&*e, 18..22) {
            -3
        } else {
            1
        };
        jump::reovim_qf_jump(s, direction, n, (*e).forceit);
    }
}
unsafe fn nearby(e: *mut Exarg) {
    unsafe {
        if (*e).addr_count > 0 && (*e).line2 <= 0 {
            navigation_error(2);
            return;
        }
        let flags = if command_in(&*e, 22..26) { 1 } else { 2 };
        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::HAS_QF_ENTRY)
            & flags
            == 0
        {
            navigation_error(0);
            return;
        }
        let s = stack(e, true);
        if s.is_null() {
            return;
        }
        let l = current(s);
        if !super::reovim_qf_list_valid(l) {
            navigation_error(0);
            return;
        }
        let direction = if [IDS[23], IDS[25], IDS[27], IDS[29]].contains(&(*e).cmdidx) {
            1
        } else {
            -1
        };
        let mut p = *field::<Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        );
        p.col += 1;
        let index = adjacent::reovim_qf_adjacent(
            l,
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::NUMBER),
            &mut p,
            if (*e).addr_count > 0 { (*e).line2 } else { 0 },
            direction,
            [IDS[22], IDS[23], IDS[26], IDS[27]].contains(&(*e).cmdidx),
        );
        if index > 0 {
            jump::reovim_qf_jump(s, 0, index, 0);
        } else {
            navigation_error(5);
        }
    }
}
unsafe fn view(split: bool) {
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        if properties::ll_window(*crate::value::window::host::current_win()) {
            s = *field(
                *crate::value::window::host::current_win(),
                crate::quickfix::OFF_WIN_LL_REF,
            );
        }
        if (*current(s)).count <= 0 {
            navigation_error(0);
            return;
        }
        if split {
            jump::reovim_qf_jump_new(
                s,
                0,
                (*field::<Position>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                ))
                .line,
                0,
                true,
            );
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(c"clearjumps".as_ptr().cast());
            return;
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
            if properties::ll_window(*crate::value::window::host::current_win()) {
                c".ll".as_ptr().cast()
            } else {
                c".cc".as_ptr().cast()
            },
        );
    }
}
macro_rules! export {($name:ident,$inner:ident,($($a:ident:$t:ty),*))=>{
/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
 pub unsafe extern "C-unwind" fn $name($($a:$t),*){unsafe {$inner($($a),*)}}
};}
export!(reovim_qf_history_message,history_message,(s:*mut Stack,index:i32,lead:*const u8));
export!(reovim_qf_history,history,(e:*mut Exarg));
export!(reovim_qf_age,age,(e:*mut Exarg));
export!(reovim_qf_select,select,(e:*mut Exarg));
export!(reovim_qf_next,next,(e:*mut Exarg));
export!(reovim_qf_nearby,nearby,(e:*mut Exarg));
export!(reovim_qf_view,view,(split:bool));
