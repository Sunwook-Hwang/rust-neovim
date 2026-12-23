//! File, buffer and expression intake preserves autocommand and list lifetimes.
use super::{List, Stack, command, control, jump, properties, retired, window_state};
use crate::{
    autocmd::dispatch,
    options::{self, OptionData, OptionString, OptionValue},
    storage::memline::Lines,
    value::abi_types::Exarg,
    value::{self, Value, window},
};
use core::ptr;
use reovim_state::typed_refs::{BufferRef, buf};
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
    let mut n: i32 = 0;
    for &b in &arg[..digits_end] {
        n = n.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    BufferArgTarget::Number(n)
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
    // SAFETY: `msg` is a static NUL-terminated error message.
    unsafe {
        crate::message::emsg(msg.as_ptr().cast());
    }
}
use crate::options::field;
fn name(cmd: i32, group: usize) -> *mut u8 {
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
        .map_or(ptr::null_mut(), |i| {
            NAMES[group][i].as_ptr().cast_mut().cast()
        })
}
fn apply(cmd: i32, group: usize, post: bool, file: bool) -> bool {
    // SAFETY: Main-thread autocmd dispatch for quickfix events.
    unsafe {
        let n = name(cmd, group);
        if n.is_null() {
            return false;
        }
        let b = *crate::value::window::host::current_buf();
        dispatch::reovim_autocmd_apply(
            EVENTS[usize::from(post)],
            n,
            if file {
                BufferRef::from_raw_unchecked(b).read(buf::FNAME)
            } else {
                ptr::null_mut()
            },
            file,
            b,
        )
    }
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
/// # Safety
/// Native Ex arguments, buffer/list lifetime and autocommand/evaluator state follow their original contracts.
pub(crate) fn reovim_qf_intake_file(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        if !pre((*e).cmdidx, 0, false) {
            return;
        }
        if *(*e).arg != 0 {
            options::reovim_set_option_direct(
                ERRORFILE_OPTION,
                OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: (*e).arg,
                            size: crate::garray::string_len((*e).arg),
                        },
                    },
                },
                0,
                0,
            );
        }
        let local = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::MAKEENCODING);
        let makeencoding = reovim_base::option_values::MAKEENCODING.read();
        let encoding = if *local != 0 {
            local
        } else {
            makeencoding.as_ptr().cast_mut().cast()
        };
        let win = if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            *crate::value::window::host::current_win()
        } else {
            ptr::null_mut()
        };
        super::reovim_qf_increment_busy();
        let result = command::reovim_qf_command_initialize(
            win,
            reovim_base::option_values::ERRORFILE.read().as_ptr().cast(),
            reovim_base::option_values::ERRORFORMAT
                .read()
                .as_ptr()
                .cast_mut()
                .cast(),
            i32::from(new_list((*e).cmdidx, 0)),
            command::reovim_qf_command_title(*(*e).cmdlinep),
            encoding,
        );
        if let Some(live_win) = reovim_state::typed_refs::LiveWindow::from_raw(win) {
            s = properties::window_stack(live_win);
            if s.is_null() {
                super::reovim_qf_decrement_busy();
                return;
            }
        }
        if result >= 0
            && let Some(l) = (*s).current_slot_mut()
        {
            l.bump_changed();
        }
        let id = (*s).current_slot().map_or(0, |l| l.id);
        apply((*e).cmdidx, 0, true, false);
        if result > 0 && jumps((*e).cmdidx, 0) && window_state::reovim_qf_valid_id(win, id) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit);
        }
        super::reovim_qf_decrement_busy();
    }
}
fn buffer_args(e: &mut Exarg) -> Option<reovim_state::typed_refs::BufferRef> {
    // SAFETY: Caller guarantees `e` and `e.arg` are valid on the editor main thread.
    unsafe {
        let arg_bytes = core::ffi::CStr::from_ptr(e.arg.cast()).to_bytes();
        let b = match parse_buffer_arg(arg_bytes) {
            BufferArgTarget::Current => *crate::value::window::host::current_buf(),
            BufferArgTarget::Number(nr) => window::reovim_buflist_findnr(nr),
            BufferArgTarget::Invalid => ptr::null_mut(),
        };
        let Some(buf_ref) = reovim_state::typed_refs::BufferRef::from_raw(b) else {
            intake_error(0);
            return None;
        };
        let lines = &*field::<Lines>(b, crate::storage::memline::LINES_OFFSET);
        if lines.file.is_null() {
            intake_error(1);
            return None;
        }
        let Some((l1, l2)) = validate_line_range(e.addr_count, e.line1, e.line2, lines.count)
        else {
            if e.addr_count == 0 {
                e.line1 = 1;
                e.line2 = lines.count;
            }
            intake_error(2);
            return None;
        };
        e.line1 = l1;
        e.line2 = l2;
        Some(buf_ref)
    }
}
/// # Safety
/// Native Ex arguments, buffer/list lifetime and autocommand/evaluator state follow their original contracts.
pub(crate) fn reovim_qf_intake_buffer(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        if !pre((*e).cmdidx, 1, true) {
            return;
        }
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win);
        let Some(buf_ref) = buffer_args(&mut *e) else {
            return;
        };
        let b = buf_ref.as_ptr();
        let mut title = command::reovim_qf_command_title(*(*e).cmdlinep);
        let short = buf_ref.read(reovim_state::typed_refs::buf::SFNAME);
        if !short.is_null() {
            let io = retired::iobuff_ptr();
            let io_buf = core::slice::from_raw_parts_mut(io, retired::IOSIZE);
            let title_bytes = core::ffi::CStr::from_ptr(title.cast()).to_bytes();
            let short_bytes = core::ffi::CStr::from_ptr(short.cast()).to_bytes();
            format_buffer_title(io_buf, title_bytes, short_bytes);
            title = io;
        }
        super::reovim_qf_increment_busy();
        let mut result = control::reovim_qf_initialize(
            s,
            (*s).current,
            ptr::null(),
            b,
            ptr::null_mut(),
            reovim_base::option_values::ERRORFORMAT
                .read()
                .as_ptr()
                .cast_mut()
                .cast(),
            new_list((*e).cmdidx, 1),
            (*e).line1,
            (*e).line2,
            title,
            ptr::null_mut(),
        );
        if (*s).count <= 0 {
            super::reovim_qf_decrement_busy();
            return;
        }
        if result >= 0
            && let Some(l) = (*s).current_slot_mut()
        {
            l.bump_changed();
        }
        let id = (*s).current_slot().map_or(0, |l| l.id);
        let previous = *crate::value::window::host::current_buf();
        if !name((*e).cmdidx, 1).is_null() {
            apply((*e).cmdidx, 1, true, true);
            if *crate::value::window::host::current_buf() != previous {
                result = 0;
            }
        }
        if result > 0 && jumps((*e).cmdidx, 1) && window_state::reovim_qf_valid_id(win, id) {
            jump::reovim_qf_jump_first(s, id, (*e).forceit);
        }
        super::reovim_qf_decrement_busy();
    }
}
fn expr_core(e: &Exarg, tv: *mut Value) -> i32 {
    // SAFETY: Caller guarantees `e` and `tv` are valid pointers.
    unsafe {
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win);
        if !is_valid_expr_value((*tv).kind, !(*tv).data.string.is_null()) {
            intake_error(3);
            return 0;
        }
        super::reovim_qf_increment_busy();
        let result = control::reovim_qf_initialize(
            s,
            (*s).current,
            ptr::null(),
            ptr::null_mut(),
            tv,
            reovim_base::option_values::ERRORFORMAT
                .read()
                .as_ptr()
                .cast_mut()
                .cast(),
            new_list(e.cmdidx, 2),
            0,
            0,
            command::reovim_qf_command_title(*e.cmdlinep),
            ptr::null_mut(),
        );
        if (*s).count <= 0 {
            super::reovim_qf_decrement_busy();
            return 0;
        }
        if result >= 0
            && let Some(l) = (*s).current_slot_mut()
        {
            l.bump_changed();
        }
        let id = (*s).current_slot().map_or(0, |l| l.id);
        apply(e.cmdidx, 2, true, true);
        if result > 0 && jumps(e.cmdidx, 2) && window_state::reovim_qf_valid_id(win, id) {
            jump::reovim_qf_jump_first(s, id, e.forceit);
        }
        super::reovim_qf_decrement_busy();
        1
    }
}
/// # Safety
/// Native Ex arguments, buffer/list lifetime and autocommand/evaluator state follow their original contracts.
pub(crate) fn reovim_qf_intake_expr(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        if !pre((*e).cmdidx, 2, true) {
            return;
        }
        let tv = crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_expr((*e).arg.cast(), e.cast())
            .cast::<Value>();
        if tv.is_null() {
            return;
        }
        expr_core(&*e, tv);
        value::reovim_tv_free(tv);
    }
}

fn format_buffer_title(dst: &mut [u8], title: &[u8], short_name: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    for part in [title, b" (".as_slice(), short_name, b")".as_slice()] {
        let take = part.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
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
    fn format_buffer_title_preserves_raw_bytes_and_truncates() {
        let mut buf = [0xffu8; 32];
        let n = super::format_buffer_title(&mut buf, b":cbuffer", b"a\xff.txt");
        assert_eq!(&buf[..n + 1], b":cbuffer (a\xff.txt)\0");

        let mut small = [0xffu8; 8];
        let n = super::format_buffer_title(&mut small, b":cb", b"file");
        assert_eq!(&small[..n + 1], b":cb (fi\0");
    }
}
