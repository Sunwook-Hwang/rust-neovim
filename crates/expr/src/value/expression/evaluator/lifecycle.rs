//! Evaluator entrypoints and EXITFREE cleanup preserve native service order.
use super::*;

/// `VV_ARGV`
const ARGV_INDEX: i32 = 89;

pub(crate) fn eval_init() {
    // SAFETY: Initializes global variable and user-function tables on the main thread.
    unsafe {
        vars::reovim_vars_init();
        userfunc::reovim_user_func_init();
    }
}

#[cfg(feature = "exitfree")]
pub(crate) fn eval_clear() {
    // SAFETY: Runs EXITFREE teardown on the main thread after all active execution ends.
    unsafe {
        // Native eval_clear (EXITFREE): free_locales() is a no-op without HAVE_WORKING_LIBINTL,
        // which this build never defines (the removed cleanup table named it NULL).
        vars::reovim_vars_clear_all();
        crate::runtime::reovim_free_scriptnames();
        crate::runtime::reovim_free_autoload_scriptnames();
        gc::reovim_gc_collect(crate::value::expression::evaluator::eval_host::gc(), false);
        userfunc::reovim_user_free_all_functions();
    }
}

pub(crate) fn eval_to_string(source: &core::ffi::CStr, join: bool, simple: bool) -> *mut u8 {
    // SAFETY: `source` is a valid NUL-terminated expression C string on the main thread.
    unsafe {
        reovim_eval_to_string_eap(
            source.as_ptr().cast_mut().cast(),
            join,
            ptr::null_mut(),
            simple,
        )
    }
}

pub(crate) fn eval_expr(
    source: &core::ffi::CStr,
    command: Option<&mut crate::value::abi_types::ExCommand>,
) -> *mut Value {
    let cmd_ptr = command.map_or(ptr::null_mut(), |c| ptr::from_mut(c).cast());
    // SAFETY: `source` is a valid expression C string and `cmd_ptr` is null or a live `ExCommand`.
    unsafe { parser::reovim_eval_expr_ext(source.as_ptr().cast_mut().cast(), cmd_ptr, false) }
}

pub(crate) unsafe fn set_argv_var(argv: *mut *mut u8, count: i32) {
    // SAFETY: Caller supplies an `argv` array of `count` NUL-terminated C strings.
    unsafe {
        let list = crate::value::reovim_tv_list_alloc(count as isize);
        (*list).lock = 2;
        for i in 0..count {
            crate::value::reovim_tv_list_append_string(list, *argv.add(i as usize), -1);
            (*(*list).last).value.lock = 2;
        }
        reovim_set_vim_var_list(ARGV_INDEX, list);
    }
}

pub(crate) fn get_callback_depth() -> i32 {
    // SAFETY: `callback_depth` is a main-thread global integer.
    unsafe { *crate::value::expression::evaluator::eval_host::callback_depth() }
}

pub(crate) fn is_luafunc(partial: *mut Partial) -> bool {
    // SAFETY: Compares pointer identity against the global `v:lua` partial without dereferencing `partial`.
    unsafe { partial == super::vars::reovim_vars_get_partial(101_i32) }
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
    // SAFETY: `exestack` is non-empty during execution on the main thread.
    unsafe {
        let stack = super::retired::hosts::exestack
            .get()
            .cast_const()
            .cast::<GArray>();
        let entry = (*stack)
            .data
            .cast::<provider::StackEntry>()
            .add(((*stack).len - 1) as usize);
        let source = (*entry).name;
        let text = if source.is_null() {
            None
        } else {
            Some(core::ffi::CStr::from_ptr(source.cast()).to_bytes())
        };
        format_source_name_line_bytes(text, (*entry).line, out);
    }
}
