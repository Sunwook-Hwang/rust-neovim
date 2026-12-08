//! Ex navigation and history preserve range, message and buffer-update ordering.
use super::{Stack, adjacent, buffer, command, jump, properties};
use crate::options::field;
use crate::{message, value::abi_types::Exarg, value::mbyte::Position};
use command::reovim_qf_command_stack as stack;
use core::{ffi::CStr, ptr};

const IDS: [i32; 32] = [
    91, 257, 59, 243, 104, 261, 67, 235, 62, 228, 66, 234, 101, 259, 44, 211, 86, 252, 102, 260,
    45, 212, 48, 57, 56, 52, 214, 223, 222, 219, 85, 251,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavigationError {
    NoErrors,
    NoLocationList,
    InvalidRange,
    BottomOfStack,
    TopOfStack,
    NoMoreItems,
}

impl NavigationError {
    const fn message(self) -> &'static CStr {
        match self {
            Self::NoErrors => c"E42: No Errors",
            Self::NoLocationList => c"E776: No location list",
            Self::InvalidRange => c"E16: Invalid range",
            Self::BottomOfStack => c"E380: At bottom of quickfix stack",
            Self::TopOfStack => c"E381: At top of quickfix stack",
            Self::NoMoreItems => c"E553: No more items",
        }
    }

    unsafe fn emit(self) {
        // SAFETY: Message is a static NUL-terminated Vim error literal.
        unsafe {
            crate::message::emsg(self.message().as_ptr().cast());
        }
    }
}

// These are compiler-provided command identities, grouped by their original switch cases.
#[inline]
fn command_in(e: &Exarg, range: core::ops::Range<usize>) -> bool {
    IDS[range].contains(&e.cmdidx)
}

/// Pure Safe Rust step calculation for `:colder` / `:cnewer` / `:lolder` / `:lnewer`.
/// Returns `(new_current, optional_boundary_error)`.
fn step_history_age(
    mut current: i32,
    count: i32,
    mut steps: i32,
    older: bool,
) -> (i32, Option<NavigationError>) {
    while steps != 0 {
        steps = steps.wrapping_sub(1);
        if older {
            if current == 0 {
                return (current, Some(NavigationError::BottomOfStack));
            }
            current -= 1;
        } else {
            if current >= count - 1 {
                return (current, Some(NavigationError::TopOfStack));
            }
            current += 1;
        }
    }
    (current, None)
}

/// Pure Safe Rust direction lookup for `:cnext` / `:cprevious` / `:cnfile` / `:cpfile` families.
fn next_jump_direction(cmdidx: i32) -> i32 {
    if IDS[12..16].contains(&cmdidx) {
        -1
    } else if IDS[16..18].contains(&cmdidx) || IDS[10..12].contains(&cmdidx) {
        3
    } else if IDS[18..22].contains(&cmdidx) {
        -3
    } else {
        1
    }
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
unsafe fn history_message(s: *mut Stack, index: i32, lead: &CStr) {
    // SAFETY: `s` is a valid quickfix/loclist `Stack` and `index` is within `0..(*s).capacity`.
    unsafe {
        let Some(l) = usize::try_from(index).ok().and_then(|idx| (*s).slot(idx)) else {
            return;
        };
        let mut text = [0u8; 1025];
        let title_bytes = (!l.title.is_null()).then(|| CStr::from_ptr(l.title.cast()).to_bytes());
        format_history_message(
            &mut text,
            lead.to_bytes(),
            index + 1,
            (*s).count,
            l.count,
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

/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_history(e: *mut Exarg) {
    // SAFETY: Caller supplies a valid `Exarg` on the editor main thread.
    unsafe {
        let s = stack(e, false);
        if (*e).addr_count > 0 {
            if s.is_null() {
                NavigationError::NoLocationList.emit();
                return;
            }
            if (*e).line2 > 0 && (*e).line2 <= (*s).count {
                (*s).current = (*e).line2 - 1;
                history_message(s, (*s).current, c"");
                buffer::reovim_qf_buffer_update(s, ptr::null_mut());
            } else {
                NavigationError::InvalidRange.emit();
            }
            return;
        }
        if s.is_null() || (*s).count <= 0 {
            message::reovim_msg(c"No entries".as_ptr().cast(), 0);
        } else {
            for i in 0..(*s).count {
                history_message(s, i, if i == (*s).current { c"> " } else { c"  " });
            }
        }
    }
}

/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_age(e: *mut Exarg) {
    // SAFETY: Caller supplies a valid `Exarg` on the editor main thread.
    unsafe {
        let s = stack(e, true);
        if s.is_null() {
            return;
        }
        let n = if (*e).addr_count != 0 { (*e).line2 } else { 1 };
        let (next_cur, err) = step_history_age((*s).current, (*s).count, n, command_in(&*e, 0..2));
        (*s).current = next_cur;
        if let Some(error) = err {
            error.emit();
        }
        history_message(s, (*s).current, c"");
        buffer::reovim_qf_buffer_update(s, ptr::null_mut());
    }
}

/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_select(e: *mut Exarg) {
    // SAFETY: Caller supplies a valid `Exarg` on the editor main thread.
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

/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_next(e: *mut Exarg) {
    // SAFETY: Caller supplies a valid `Exarg` on the editor main thread.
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
        let direction = next_jump_direction((*e).cmdidx);
        jump::reovim_qf_jump(s, direction, n, (*e).forceit);
    }
}

/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_nearby(e: *mut Exarg) {
    // SAFETY: Caller supplies a valid `Exarg` on the editor main thread.
    unsafe {
        if (*e).addr_count > 0 && (*e).line2 <= 0 {
            NavigationError::InvalidRange.emit();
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
            NavigationError::NoErrors.emit();
            return;
        }
        let s = stack(e, true);
        if s.is_null() {
            return;
        }
        let l = (*s).current_list_ptr();
        if !l.as_ref().is_some_and(super::List::is_valid) {
            NavigationError::NoErrors.emit();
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
            NavigationError::NoMoreItems.emit();
        }
    }
}

/// # Safety
/// Native Ex ranges, live lists, windows and message state satisfy their original contracts.
pub unsafe extern "C-unwind" fn reovim_qf_view(split: bool) {
    // SAFETY: Global quickfix stack and `curwin` are live on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        let is_ll = properties::ll_window(*crate::value::window::host::current_win());
        if is_ll {
            s = *field(
                *crate::value::window::host::current_win(),
                crate::quickfix::OFF_WIN_LL_REF,
            );
        }
        if s.is_null() || (*s).current_list().is_none_or(super::List::is_empty) {
            NavigationError::NoErrors.emit();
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
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(if is_ll {
            c".ll".as_ptr().cast()
        } else {
            c".cc".as_ptr().cast()
        });
    }
}

#[cfg(test)]
mod history_message_tests {
    use super::*;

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

    #[test]
    fn step_history_age_clamps_at_stack_ends_and_reports_errors() {
        assert_eq!(step_history_age(2, 3, 1, true), (1, None));
        assert_eq!(
            step_history_age(1, 3, 5, true),
            (0, Some(NavigationError::BottomOfStack))
        );
        assert_eq!(step_history_age(0, 3, 2, false), (2, None));
        assert_eq!(
            step_history_age(2, 3, 1, false),
            (2, Some(NavigationError::TopOfStack))
        );
    }

    #[test]
    fn next_jump_direction_maps_command_groups() {
        assert_eq!(next_jump_direction(IDS[12]), -1);
        assert_eq!(next_jump_direction(IDS[16]), 3);
        assert_eq!(next_jump_direction(IDS[18]), -3);
        assert_eq!(next_jump_direction(IDS[0]), 1);
    }
}
