//! Evaluator entrypoints and EXITFREE cleanup preserve native service order.
use super::*;
use crate::allocation::HeapText;
use crate::value::execution_stack;

/// `VV_ARGV`
const ARGV_INDEX: i32 = 89;

pub(crate) fn eval_init() {
    vars::init();
}

/// Evaluates `source` and returns its value as a text, `None` on failure.
pub fn eval_to_text(source: &CStr, join: bool, simple: bool) -> Option<std::ffi::CString> {
    let frame = super::EvaluatorFrame::new();
    let text = super::eval_to_owned_string(&frame, source, join, simple)?;
    Some((*text).to_owned())
}

/// Evaluates `source` and returns its value as an owned string, NULL on failure.
pub fn eval_to_string(source: &core::ffi::CStr, join: bool, simple: bool) -> *mut u8 {
    let frame = super::EvaluatorFrame::new();
    HeapText::raw_or_null(super::eval_to_owned_string(&frame, source, join, simple))
}

pub(crate) fn set_argv_var(args: &[std::ffi::CString]) {
    let mut list = crate::value::owned::OwnedList::with_capacity(args.len() as isize);
    list.lock = 2;
    for (at, arg) in args.iter().enumerate() {
        list.append_text(Some(arg));
        if let Some(value) = list.items.get_mut(at) {
            value.lock = 2;
        }
    }
    set_vim_var(ARGV_INDEX, list.into());
}

pub(crate) fn is_luafunc(partial: *mut Partial) -> bool {
    super::vars::lua_partial().is_some_and(|lua| ptr::eq(lua.as_ptr(), partial))
}

/// Pure Safe Rust formatter for `eval_fmt_source_name_line`: writes `"?"` when `source` is
/// `None`, or `"{source}:{line}"` truncated to `out.len() - 1` bytes with a trailing NUL.
pub fn format_source_name_line_bytes(source: Option<&[u8]>, line: i32, out: &mut [u8]) -> usize {
    let Some(limit) = out.len().checked_sub(1) else {
        return 0;
    };
    let mut offset = 0usize;
    let mut emit = |byte: u8| {
        if offset < limit {
            out[offset] = byte;
            offset += 1;
        }
    };
    match source {
        None => emit(b'?'),
        Some(text) => {
            for &byte in text {
                emit(byte);
            }
            emit(b':');
            if line < 0 {
                emit(b'-');
            }
            let mut magnitude = line.unsigned_abs();
            let mut digits = [0u8; 10];
            let mut n = 0usize;
            loop {
                digits[n] = b'0' + (magnitude % 10) as u8;
                n += 1;
                magnitude /= 10;
                if magnitude == 0 {
                    break;
                }
            }
            while n > 0 {
                n -= 1;
                emit(digits[n]);
            }
        }
    }
    out[offset] = 0;
    offset
}

pub(crate) fn eval_fmt_source_name_line(out: &mut [u8]) {
    if out.is_empty() {
        return;
    }
    let source = execution_stack::name();
    format_source_name_line_bytes(
        source.as_deref().map(core::ffi::CStr::to_bytes),
        execution_stack::line(),
        out,
    );
}
