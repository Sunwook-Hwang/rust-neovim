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
use crate::options::field;
use command::reovim_qf_command_stack as stack;
// These are compiler-provided command identities, grouped by their original switch cases.
fn command_in(e: &Exarg, range: core::ops::Range<usize>) -> bool {
    IDS[range].contains(&e.cmdidx)
}
fn format_i32_to(dst: &mut [u8], pos: &mut usize, value: i32) {
    let mut tmp = [0u8; 16];
    let mut start = tmp.len();
    let mut mag = value.unsigned_abs();
    loop {
        start -= 1;
        tmp[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if value < 0 {
        start -= 1;
        tmp[start] = b'-';
    }
    let max_len = dst.len().saturating_sub(1);
    let digits = &tmp[start..];
    let take = digits.len().min(max_len.saturating_sub(*pos));
    dst[*pos..*pos + take].copy_from_slice(&digits[..take]);
    *pos += take;
}

fn format_history_message(
    dst: &mut [u8],
    lead: &[u8],
    list_num: i32,
    total_lists: i32,
    error_count: i32,
    title: Option<&[u8]>,
) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let push_bytes = |dst: &mut [u8], pos: &mut usize, bytes: &[u8]| {
        let take = bytes.len().min(max_len.saturating_sub(*pos));
        dst[*pos..*pos + take].copy_from_slice(&bytes[..take]);
        *pos += take;
    };
    push_bytes(dst, &mut pos, lead);
    push_bytes(dst, &mut pos, b"error list ");
    format_i32_to(dst, &mut pos, list_num);
    push_bytes(dst, &mut pos, b" of ");
    format_i32_to(dst, &mut pos, total_lists);
    push_bytes(dst, &mut pos, b"; ");
    format_i32_to(dst, &mut pos, error_count);
    push_bytes(dst, &mut pos, b" errors ");
    if let Some(title_bytes) = title {
        if pos < 34 {
            let pad_end = 34.min(max_len);
            dst[pos..pad_end].fill(b' ');
            pos = pad_end;
        }
        push_bytes(dst, &mut pos, title_bytes);
    }
    dst[pos] = 0;
    pos
}

#[inline(never)]
unsafe fn history_message(s: *mut Stack, index: i32, lead: *const u8) {
    unsafe {
        let l = (*s).lists.add(index as usize);
        let mut text = [0u8; 1025];
        let lead_bytes = core::ffi::CStr::from_ptr(lead.cast()).to_bytes();
        let title_bytes = (!(*l).title.is_null())
            .then(|| core::ffi::CStr::from_ptr((*l).title.cast()).to_bytes());
        format_history_message(
            &mut text,
            lead_bytes,
            index + 1,
            (*s).count,
            (*l).count,
            title_bytes,
        );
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
            let valid = adjacent::reovim_qf_nth_file_or_entry(
                (*s).current_list_ptr(),
                n,
                command_in(&*e, 10..12),
            );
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
        let l = (*s).current_list_ptr();
        if !l.as_ref().is_some_and(super::List::is_valid) {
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
        if (*s).current_list().is_none_or(super::List::is_empty) {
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

#[cfg(test)]
mod history_message_tests {
    use super::format_history_message;

    #[test]
    fn format_history_message_pads_to_34_and_preserves_raw_title() {
        let mut buf = [0xffu8; 128];
        let n = format_history_message(&mut buf, b"> ", 1, 2, 3, None);
        assert_eq!(&buf[..n + 1], b"> error list 1 of 2; 3 errors \0");

        let n = format_history_message(&mut buf, b"  ", 1, 2, 3, Some(b":make \xff"));
        assert_eq!(
            &buf[..n + 1],
            b"  error list 1 of 2; 3 errors     :make \xff\0"
        );
    }
}
