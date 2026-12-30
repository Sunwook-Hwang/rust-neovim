//! File, buffer and expression intake preserves autocommand and list lifetimes.
use super::{
    List, Stack, command, control, input::Source, jump, properties, retired, window_state,
};
use crate::{
    autocmd::dispatch,
    ex_command::ExCommand,
    options::{self, GivenValue},
    storage::memline::Lines,
    value::{self, Value, window},
};
use core::ptr;
use reovim_base::{buffer_store::BufferNumber, option_values::OptionTextRef};
use reovim_state::typed_refs::{BufferRef, buf, win};
use std::ffi::CString;
const IDS: [i32; 18] = [
    65, 68, 51, 233, 236, 218, 55, 69, 49, 221, 237, 217, 64, 70, 50, 232, 238, 216,
];
pub(super) const EVENTS: [i32; 2] = [90, 89];
const ERRORFILE_OPTION: i32 = crate::options::ids::K_OPT_ERRORFILE;

fn intake_error_message(code: i32) -> Option<&'static core::ffi::CStr> {
    match code {
        0 => Some(c"E474: Invalid argument"),
        1 => Some(c"E681: Buffer is not loaded"),
        2 => Some(c"E16: Invalid range"),
        3 => Some(c"E777: String or List expected"),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum BufferArgTarget {
    Current,
    Number(i32),
    Invalid,
}

fn parse_buffer_arg(arg: &[u8]) -> BufferArgTarget {
    if arg.is_empty() {
        return BufferArgTarget::Current;
    }
    let digits_end = arg.iter().take_while(|b| b.is_ascii_digit()).count();
    if !arg[digits_end..].iter().all(|&b| matches!(b, b' ' | b'\t')) {
        return BufferArgTarget::Invalid;
    }
    BufferArgTarget::Number(reovim_base::text::atoi(&arg[..digits_end]))
}

fn validate_line_range(
    addr_count: i32,
    line1: i32,
    line2: i32,
    total_lines: i32,
) -> Option<(i32, i32)> {
    let (l1, l2) = if addr_count == 0 {
        (1, total_lines)
    } else {
        (line1, line2)
    };
    if l1 < 1 || l1 > total_lines || l2 < 1 || l2 > total_lines {
        None
    } else {
        Some((l1, l2))
    }
}

fn is_valid_expr_value(kind: i32, has_string: bool) -> bool {
    (kind == 2 && has_string) || kind == 4
}

fn intake_error(code: i32) {
    let Some(msg) = intake_error_message(code) else {
        return;
    };
    crate::message::emsg_cstr(msg);
}
use crate::options::field;
fn name(cmd: i32, group: usize) -> Option<&'static core::ffi::CStr> {
    const NAMES: [[&core::ffi::CStr; 6]; 3] = [
        [
            c"cfile",
            c"cgetfile",
            c"caddfile",
            c"lfile",
            c"lgetfile",
            c"laddfile",
        ],
        [
            c"cbuffer",
            c"cgetbuffer",
            c"caddbuffer",
            c"lbuffer",
            c"lgetbuffer",
            c"laddbuffer",
        ],
        [
            c"cexpr",
            c"cgetexpr",
            c"caddexpr",
            c"lexpr",
            c"lgetexpr",
            c"laddexpr",
        ],
    ];
    IDS[group * 6..group * 6 + 6]
        .iter()
        .position(|&i| i == cmd)
        .map(|i| NAMES[group][i])
}
fn apply(cmd: i32, group: usize, post: bool, file: bool) -> bool {
    let Some(name) = name(cmd, group) else {
        return false;
    };
    let event = crate::autocmd::AutoEvent::current(EVENTS[usize::from(post)]).named(Some(name));
    crate::autocmd::fire(if file {
        event.file(crate::autocmd::AutoText::BufferName).forced()
    } else {
        event
    })
}
fn pre(cmd: i32, group: usize, file: bool) -> bool {
    !(apply(cmd, group, false, file) && crate::upcalls_features::reovim_upcall_feat_ex_aborting())
}
fn new_list(cmd: i32, group: usize) -> bool {
    cmd != IDS[group * 6 + 2] && cmd != IDS[group * 6 + 5]
}
fn jumps(cmd: i32, group: usize) -> bool {
    cmd == IDS[group * 6] || cmd == IDS[group * 6 + 3]
}
/// 'makeencoding' in the current buffer.
pub(super) fn make_encoding() -> OptionTextRef {
    reovim_base::live_state::current_buffer()
        .and_then(|buffer| buffer.read_cstr(buf::MAKEENCODING))
        .filter(|local| !local.is_empty())
        .unwrap_or_else(|| reovim_base::option_values::MAKEENCODING.read())
}
/// `:cfile`, `:cgetfile`, `:caddfile` and their `:l...` forms.
pub fn reovim_qf_intake_file(e: &mut ExCommand<'_>) {
    if !pre(e.cmdidx, 0, false) {
        return;
    }
    if !e.arg().is_empty() {
        options::set_direct(ERRORFILE_OPTION, GivenValue::Text(e.arg_cstr()), 0, 0);
    }
    let encoding = make_encoding();
    let win = crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist(e.cmdidx)
        .then(crate::value::window::host::curwin_id)
        .flatten();
    super::stacks::enter();
    let result = command::reovim_qf_command_initialize(
        win,
        &reovim_base::option_values::ERRORFILE.read(),
        None,
        new_list(e.cmdidx, 0),
        &command::title_of(e.line()),
        &encoding,
    );
    let Some(s) = command::filled_stack(win) else {
        super::stacks::leave();
        return;
    };
    if result >= 0 {
        s.with_current(|l| l.bump_changed());
    }
    let id = s.current_id();
    apply(e.cmdidx, 0, true, false);
    if result > 0 && jumps(e.cmdidx, 0) && window_state::reovim_qf_valid_id(win, id) {
        jump::reovim_qf_jump_first(&s, id, e.forceit);
    }
    super::stacks::leave();
}
fn buffer_args(e: &mut ExCommand<'_>) -> Option<BufferNumber> {
    let number = match parse_buffer_arg(e.arg()) {
        BufferArgTarget::Current => BufferNumber::of_opt(reovim_base::live_state::current_buffer()),
        // The number 0 is the alternate file.
        BufferArgTarget::Number(0) => BufferNumber::from(
            crate::value::window::host::curwin_live()
                .map_or(0, |window| window.read(win::ALT_FNUM)),
        ),
        BufferArgTarget::Number(number) => BufferNumber::from(number),
        BufferArgTarget::Invalid => BufferNumber::from(0),
    };
    let Some(buffer) = number.get() else {
        intake_error(0);
        return None;
    };
    if !buffer.is_loaded() {
        intake_error(1);
        return None;
    }
    let count = buffer.line_count();
    let Some((l1, l2)) = validate_line_range(e.addr_count, e.line1, e.line2, count) else {
        if e.addr_count == 0 {
            e.set_line1(1);
            e.set_line2(count);
        }
        intake_error(2);
        return None;
    };
    e.set_line1(l1);
    e.set_line2(l2);
    Some(number)
}
/// `:cbuffer`, `:cgetbuffer`, `:caddbuffer` and their `:l...` forms.
pub fn reovim_qf_intake_buffer(e: &mut ExCommand<'_>) {
    if !pre(e.cmdidx, 1, true) {
        return;
    }
    let (s, win) = command::allocated_stack(e.cmdidx);
    let Some(buffer) = buffer_args(e) else {
        return;
    };
    let mut title = command::title_of(e.line());
    let short = buffer
        .get()
        .and_then(|buffer| buffer.read_cstr(buf::SFNAME));
    if let Some(short) = short {
        title = buffer_title(title.to_bytes(), short.to_bytes());
    }
    super::stacks::enter();
    let from = control::Intake {
        source: Source::Lines {
            buffer,
            first: e.line1,
            last: e.line2,
        },
        format: None,
        title: Some(&title),
        encoding: None,
    };
    let new = new_list(e.cmdidx, 1);
    let mut result = control::reovim_qf_initialize(&s, s.current.get(), new, &from);
    if s.is_empty() {
        super::stacks::leave();
        return;
    }
    if result >= 0 {
        s.with_current(|l| l.bump_changed());
    }
    let id = s.current_id();
    let current = || BufferNumber::of_opt(reovim_base::live_state::current_buffer());
    let previous = current();
    if name(e.cmdidx, 1).is_some() {
        apply(e.cmdidx, 1, true, true);
        if current() != previous {
            result = 0;
        }
    }
    if result > 0 && jumps(e.cmdidx, 1) && window_state::reovim_qf_valid_id(win, id) {
        jump::reovim_qf_jump_first(&s, id, e.forceit);
    }
    super::stacks::leave();
}
fn expr_core(e: &ExCommand<'_>, tv: &mut Value) -> i32 {
    let (s, win) = command::allocated_stack(e.cmdidx);
    if !is_valid_expr_value(tv.kind(), tv.as_text().is_some()) {
        intake_error(3);
        return 0;
    }
    super::stacks::enter();
    let from = control::Intake {
        source: Source::Value(tv),
        format: None,
        title: Some(&command::title_of(e.line())),
        encoding: None,
    };
    let new = new_list(e.cmdidx, 2);
    let result = control::reovim_qf_initialize(&s, s.current.get(), new, &from);
    if s.is_empty() {
        super::stacks::leave();
        return 0;
    }
    if result >= 0 {
        s.with_current(|l| l.bump_changed());
    }
    let id = s.current_id();
    apply(e.cmdidx, 2, true, true);
    if result > 0 && jumps(e.cmdidx, 2) && window_state::reovim_qf_valid_id(win, id) {
        jump::reovim_qf_jump_first(&s, id, e.forceit);
    }
    super::stacks::leave();
    1
}
/// `:cexpr`, `:cgetexpr`, `:caddexpr` and their `:l...` forms.
pub fn reovim_qf_intake_expr(e: &mut ExCommand<'_>) {
    if !pre(e.cmdidx, 2, true) {
        return;
    }
    if let Some(mut value) = crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_argument(e) {
        expr_core(e, &mut value);
        value.clear();
    }
}

/// `title (short_name)`, at most `IOSIZE` with its NUL.
fn buffer_title(title: &[u8], short_name: &[u8]) -> CString {
    let mut text = [title, b" (", short_name, b")"].concat();
    text.truncate(retired::IOSIZE - 1);
    CString::new(text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_buffer_arg_handles_empty_numeric_trailing_space_and_invalid() {
        assert_eq!(parse_buffer_arg(b""), BufferArgTarget::Current);
        assert_eq!(parse_buffer_arg(b"42"), BufferArgTarget::Number(42));
        assert_eq!(parse_buffer_arg(b"7  \t"), BufferArgTarget::Number(7));
        assert_eq!(parse_buffer_arg(b"   "), BufferArgTarget::Number(0));
        assert_eq!(parse_buffer_arg(b"12abc"), BufferArgTarget::Invalid);
        assert_eq!(parse_buffer_arg(b"-5"), BufferArgTarget::Invalid);
    }

    #[test]
    fn validate_line_range_defaults_when_no_addr_and_rejects_out_of_bounds() {
        assert_eq!(validate_line_range(0, 0, 0, 10), Some((1, 10)));
        assert_eq!(validate_line_range(0, 0, 0, 0), None);
        assert_eq!(validate_line_range(2, 2, 8, 10), Some((2, 8)));
        assert_eq!(validate_line_range(2, 0, 8, 10), None);
        assert_eq!(validate_line_range(2, 2, 11, 10), None);
    }

    #[test]
    fn is_valid_expr_value_accepts_non_null_string_or_list() {
        assert!(is_valid_expr_value(2, true));
        assert!(!is_valid_expr_value(2, false));
        assert!(is_valid_expr_value(4, false));
        assert!(!is_valid_expr_value(1, true));
    }

    #[test]
    fn intake_error_message_maps_known_codes() {
        assert_eq!(intake_error_message(0), Some(c"E474: Invalid argument"));
        assert_eq!(intake_error_message(1), Some(c"E681: Buffer is not loaded"));
        assert_eq!(intake_error_message(2), Some(c"E16: Invalid range"));
        assert_eq!(
            intake_error_message(3),
            Some(c"E777: String or List expected")
        );
        assert_eq!(intake_error_message(99), None);
    }

    #[test]
    fn buffer_title_keeps_raw_bytes_and_fits_iosize() {
        let title = super::buffer_title(b":cbuffer", b"a\xff.txt");
        assert_eq!(title.as_bytes(), b":cbuffer (a\xff.txt)");
        let long = super::buffer_title(b":cb", &[b'x'; 2 * super::retired::IOSIZE]);
        assert_eq!(long.as_bytes_with_nul().len(), super::retired::IOSIZE);
    }
}
