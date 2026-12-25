//! Ex navigation and history preserve range, message and buffer-update ordering.
use super::{StackHandle, adjacent, buffer, command, jump, properties};
use crate::{ex_command::ExCommand, message, value::window::host};
use core::{ffi::CStr, ptr};
use reovim_state::typed_refs::{buf, win};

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

    fn emit(self) {
        crate::message::emsg_cstr(self.message());
    }
}

// These are compiler-provided command identities, grouped by their original switch cases.
#[inline]
fn command_in(e: &ExCommand<'_>, range: core::ops::Range<usize>) -> bool {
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
fn history_message(s: StackHandle, index: i32, lead: &CStr) {
    let mut text = [0u8; 1025];
    let shown = s.with(|s| {
        let l = s.slot(usize::try_from(index).ok()?)?;
        // SAFETY: `l.title` is null or a NUL-terminated text the list owns.
        let title = (!l.title.is_null()).then(|| unsafe { CStr::from_ptr(l.title.cast()) });
        let (at, title) = (index + 1, title.map(CStr::to_bytes));
        format_history_message(&mut text, lead.to_bytes(), at, s.count, l.count, title);
        Some(())
    });
    if shown.is_none() {
        return;
    }
    let width = crate::value::window::host::columns_val() - 1;
    // SAFETY: `text` is NUL-terminated and 1025 bytes long.
    unsafe { message::reovim_trunc_string(text.as_ptr(), text.as_mut_ptr(), width, 1025) };
    if let Ok(text) = CStr::from_bytes_until_nul(&text) {
        message::msg_cstr(text, 0);
    }
}

/// Tells which list is current and shows it in the quickfix window.
fn show_current(s: StackHandle) {
    history_message(s, s.with(|s| s.current), c"");
    buffer::reovim_qf_buffer_update(s.as_ptr(), ptr::null_mut());
}

/// `:chistory` and `:lhistory`.
pub fn reovim_qf_history(e: &mut ExCommand<'_>) {
    let s = command::selected_stack(e.cmdidx, false);
    let (count, current) = s.map_or((0, 0), |s| s.with(|s| (s.count, s.current)));
    if e.addr_count > 0 {
        let Some(s) = s else {
            NavigationError::NoLocationList.emit();
            return;
        };
        if e.line2 > 0 && e.line2 <= count {
            s.with(|s| s.current = e.line2 - 1);
            show_current(s);
        } else {
            NavigationError::InvalidRange.emit();
        }
        return;
    }
    let Some(s) = s.filter(|_| count > 0) else {
        message::msg_cstr(c"No entries", 0);
        return;
    };
    for i in 0..count {
        history_message(s, i, if i == current { c"> " } else { c"  " });
    }
}

/// `:colder`, `:cnewer`, `:lolder` and `:lnewer`.
pub fn reovim_qf_age(e: &mut ExCommand<'_>) {
    let Some(s) = command::selected_stack(e.cmdidx, true) else {
        return;
    };
    let n = if e.addr_count != 0 { e.line2 } else { 1 };
    let (current, count) = s.with(|s| (s.current, s.count));
    let (current, error) = step_history_age(current, count, n, command_in(e, 0..2));
    s.with(|s| s.current = current);
    if let Some(error) = error {
        error.emit();
    }
    show_current(s);
}

/// `:cc`, `:cfirst`, `:clast`, `:cdo`, `:cfdo` and their `:l...` forms.
pub fn reovim_qf_select(e: &mut ExCommand<'_>) {
    let Some(s) = command::selected_stack(e.cmdidx, true) else {
        return;
    };
    let mut index = if e.addr_count > 0 {
        e.line2
    } else if command_in(e, 2..4) {
        0
    } else if command_in(e, 4..8) {
        1
    } else {
        32767
    };
    if command_in(e, 8..12) {
        let n = if e.addr_count > 0 {
            usize::try_from(e.line1).expect("a range starts at line 0 or later")
        } else {
            1
        };
        let files = command_in(e, 10..12);
        let valid = s.with(|s| {
            s.current_slot()
                .map_or(1, |l| adjacent::nth_file_or_entry(l, n, files))
        });
        index = i32::try_from(valid).expect("an entry number fits a line number");
    }
    jump::reovim_qf_jump(s.as_ptr(), 0, index, e.forceit);
}

/// `:cnext`, `:cprevious`, `:cnfile`, `:cpfile` and their `:l...` forms.
pub fn reovim_qf_next(e: &mut ExCommand<'_>) {
    let Some(s) = command::selected_stack(e.cmdidx, true) else {
        return;
    };
    let n = if e.addr_count > 0 && !command_in(e, 8..12) {
        e.line2
    } else {
        1
    };
    jump::reovim_qf_jump(s.as_ptr(), next_jump_direction(e.cmdidx), n, e.forceit);
}

/// `:cabove`, `:cbelow`, `:cbefore`, `:cafter` and their `:l...` forms.
pub fn reovim_qf_nearby(e: &mut ExCommand<'_>) {
    if e.addr_count > 0 && e.line2 <= 0 {
        NavigationError::InvalidRange.emit();
        return;
    }
    let flags = if command_in(e, 22..26) { 1 } else { 2 };
    let Some(b) = host::curbuf_live().filter(|b| b.read(buf::HAS_QF_ENTRY) & flags != 0) else {
        NavigationError::NoErrors.emit();
        return;
    };
    let Some(s) = command::selected_stack(e.cmdidx, true) else {
        return;
    };
    let Some(mut position) = host::curwin_live().map(|w| w.read(win::CURSOR)) else {
        return;
    };
    position.col += 1;
    let number = b.read(buf::NUMBER);
    let n = if e.addr_count > 0 { e.line2 } else { 0 };
    let is_one_of = |ids: [usize; 4]| ids.iter().any(|&id| IDS[id] == e.cmdidx);
    let direction = if is_one_of([23, 25, 27, 29]) { 1 } else { -1 };
    let linewise = is_one_of([22, 23, 26, 27]);
    let index = s.with(|s| {
        let l = s.current_slot().filter(|l| l.is_valid())?;
        Some(adjacent::from_position(
            l, number, &position, n, direction, linewise,
        ))
    });
    match index {
        None => NavigationError::NoErrors.emit(),
        Some(index) if index > 0 => jump::reovim_qf_jump(s.as_ptr(), 0, index, 0),
        Some(_) => NavigationError::NoMoreItems.emit(),
    }
}

/// Opens the current quickfix/location-list entry in the current window or a split.
pub extern "C-unwind" fn reovim_qf_view(split: bool) {
    // SAFETY: Global quickfix stack and `curwin` are live on the editor main thread.
    unsafe {
        let mut s = super::retired::global_stack_ptr();
        assert!(!s.is_null());
        let curwin = crate::value::window::host::curwin_live();
        let is_ll = curwin.is_some_and(properties::ll_window);
        if let Some(curwin) = curwin.filter(|_| is_ll) {
            s = super::retired::win_ll_ref(curwin);
        }
        if s.is_null() || (*s).current_list().is_none_or(super::List::is_empty) {
            NavigationError::NoErrors.emit();
            return;
        }
        let curwin_line = host::curwin_live().map_or(0, |w| w.read(win::CURSOR).line);
        if split {
            jump::reovim_qf_jump_new(s, 0, curwin_line, 0, true);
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
