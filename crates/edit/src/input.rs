//! Input and editing state borrows native storage and allocation ownership.
// Native callbacks can change the interrupt flag through raw host pointers.
#![allow(clippy::while_immutable_condition)]
pub mod buffer;
pub mod upcall_exports;
pub mod hosts {}
pub mod digraph;
pub mod history;
pub mod mapping;
pub mod os;
pub mod reader;
pub mod state;
pub mod tui;
use crate::regex::{Match, Prog};
use crate::value::TypedPayload;
use core::ffi::{CStr, c_void};
use core::ptr;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};

#[repr(C)]
#[derive(Clone, Copy)]
pub union HistoryFunctionData {
    pub float_function: unsafe extern "C" fn(f64) -> f64,
    pub api_handler: *const c_void,
    pub null: *mut c_void,
}

/// Safe Rust constructor for a regex `Match` (`regmatch_T`) bound to `prog`, without `mem::zeroed()`.
pub(crate) fn empty_regex_match(prog: *mut Prog) -> Match {
    Match {
        prog,
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

/// Safe Rust constructor for an empty `Callback` (`Callback`) without `mem::zeroed()`.
pub(crate) const fn empty_callback() -> crate::value::Callback {
    crate::value::Callback::None
}

/// The context that measures characters in `window`; `plines::init` gives it the line.
#[inline]
pub fn empty_character_size_context(
    window: reovim_state::typed_refs::LiveWindow<'_>,
) -> crate::decoration::CharacterSizeContext<'_> {
    crate::decoration::CharacterSizeContext {
        window,
        line: ptr::null_mut(),
        tabstop: false,
        wrap_indent: false,
        indent_width: 0,
        left_width: 0,
        right_width: 0,
        maximum_head: 0,
        inline_marks: None,
    }
}

pub(crate) const IO_CAPACITY: usize = 1025;

pub(crate) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(crate) use crate::completion::boundary::reovim_get_cmdline_firstc as first_character;
pub(crate) use crate::value::control::reovim_value_bool_checked as value_number_checked;
pub(crate) use crate::value::control::reovim_value_number as value_number;
pub(crate) use crate::value::control::reovim_value_string_buffer as value_string_buffer;
pub(crate) use crate::value::control::reovim_value_string_checked as value_string_checked;

pub(crate) use crate::message::reovim_msg_ext_set_kind as set_message_kind;
pub(crate) use crate::message::reovim_msg_ext_set_kind as msg_ext_set_kind;
#[inline]
pub(crate) fn msg_puts_title(text: &CStr) {
    crate::message::msg_puts_title_bytes(text.to_bytes());
}
#[inline]
pub(crate) fn msg_puts(text: &CStr) {
    crate::message::msg_puts_bytes(text.to_bytes());
}
#[inline]
pub(crate) fn msg_putchar(c: i32) {
    crate::message::reovim_msg_putchar(c);
}
#[inline]
fn os_time_now() -> u64 {
    crate::os_time::entry_os_time()
}
#[inline]
pub(crate) fn msg_outtrans(text: &CStr, attr: i32, file: bool) {
    crate::message::msg_outtrans_bytes(text.to_bytes(), attr, file);
}
#[inline]
pub(crate) fn msg_filtered(text: Option<&CStr>) -> bool {
    crate::message::filtered_cstr(text.unwrap_or(c""))
}
#[inline]
pub(crate) fn message(text: &CStr, highlight: i32) -> bool {
    crate::message::msg_cstr(text, highlight)
}
#[inline]
pub(crate) fn argument_error(format: &CStr, text: &CStr) {
    crate::message::semsg_fmt(format, &[crate::message::FormatArg::Str(text)]);
}
pub(crate) use crate::message::reovim_msg_putchar as put_character;
fn format_history_title_into<'a>(out: &'a mut [u8], name: &[u8]) -> Option<&'a CStr> {
    if out.is_empty() {
        return None;
    }
    let limit = out.len() - 1;
    let mut pos = 0;
    for chunk in [b"\n      #  ".as_slice(), name, b" history".as_slice()] {
        let take = chunk.len().min(limit.saturating_sub(pos));
        out[pos..pos + take].copy_from_slice(&chunk[..take]);
        pos += take;
    }
    out[pos] = 0;
    CStr::from_bytes_until_nul(&out[..=pos]).ok()
}

fn history_title(name: &CStr) {
    let mut buffer = [0u8; IO_CAPACITY];
    if let Some(title) = format_history_title_into(&mut buffer, name.to_bytes()) {
        msg_puts_title(title);
    }
}

pub(crate) use crate::regex::reovim_vim_regcomp as compile;
#[inline]
pub(crate) fn execute(matched: &mut Match, text: &CStr, column: i32) -> bool {
    // SAFETY: `matched` is a compiled `Match` and `text` is NUL-terminated on the main thread.
    unsafe { crate::regex::reovim_vim_regexec_string(matched, text.as_ptr().cast(), column, false) }
}

pub(crate) use crate::text::entry_xstrlcpy as string_copy;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width as string_width;

pub(crate) use crate::allocation::reovim_xfree as free;
pub(crate) use crate::allocation::reovim_xmalloc as allocate;
pub(crate) use crate::allocation::reovim_xstrnsave as save_string;

pub mod register;

pub mod complete;
pub mod word_index;

pub mod clipboard;

pub mod edit;

pub mod prompt;

#[cfg(test)]
mod input_history_safe_tests {
    #[test]
    fn safe_constructors_for_regex_match_callback_and_charsize_context() {
        let m = super::empty_regex_match(core::ptr::null_mut());
        assert!(m.prog.is_null());
        assert!(!m.ic);
        assert_eq!(m.col, 0);
        assert!(m.start.iter().all(|p| p.is_null()));
        assert!(m.end.iter().all(|p| p.is_null()));

        let cb = super::empty_callback();
        assert!(cb.is_none());
    }

    #[test]
    fn formats_history_title_without_truncating_standard_names() {
        let mut buf = [0xAAu8; 64];
        let title = super::format_history_title_into(&mut buf, b"cmd").unwrap();
        assert_eq!(title, c"\n      #  cmd history");

        let mut tiny = [0xAAu8; 10];
        let truncated = super::format_history_title_into(&mut tiny, b"search").unwrap();
        assert_eq!(truncated.to_bytes(), b"\n      # ");
        assert!(super::format_history_title_into(&mut [], b"cmd").is_none());
    }
}
