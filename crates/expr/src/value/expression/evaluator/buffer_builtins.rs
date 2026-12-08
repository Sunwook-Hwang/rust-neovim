//! Buffer argument lookup preserves temporary option and diagnostic state.
use super::*;
use core::ffi::CStr;

/// Pure Safe Rust classification of string buffer selectors (`""`, `"$"`, or pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BufferNameKind {
    Current,
    Last,
    Pattern,
}

#[inline]
pub(crate) fn classify_buffer_name(name: &[u8]) -> BufferNameKind {
    match name {
        b"" => BufferNameKind::Current,
        b"$" => BufferNameKind::Last,
        _ => BufferNameKind::Pattern,
    }
}

pub(crate) unsafe fn reovim_tv_get_buf(tv: *mut Value, current_tab: i32) -> *mut c_void {
    // SAFETY: Caller supplies a valid `Value` pointer on the main thread.
    unsafe {
        if (*tv).kind == NUMBER {
            return funcs_retired::native::buflist_findnr((*tv).data.number as i32);
        }
        if (*tv).kind != STRING {
            return ptr::null_mut();
        }
        let name = (*tv).data.string;
        if name.is_null() {
            return *buffer_builtins_funcs_retired::current();
        }
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        match classify_buffer_name(name_bytes) {
            BufferNameKind::Current => return *buffer_builtins_funcs_retired::current(),
            BufferNameKind::Last => return *buffer_builtins_funcs_retired::last(),
            BufferNameKind::Pattern => {}
        }
        let saved_magic = *buffer_builtins_funcs_retired::magic();
        *buffer_builtins_funcs_retired::magic() = 1;
        let saved_compat = *buffer_builtins_funcs_retired::compatibility();
        *buffer_builtins_funcs_retired::compatibility() = buffer_builtins_funcs_retired::empty();
        let number = funcs_retired::native::buflist_findpat(
            name,
            name.add(name_bytes.len()),
            true,
            false,
            current_tab != 0,
        );
        let mut buffer = funcs_retired::native::buflist_findnr(number);
        *buffer_builtins_funcs_retired::magic() = saved_magic;
        *buffer_builtins_funcs_retired::compatibility() = saved_compat;
        if buffer.is_null() {
            buffer = funcs_retired::native::find_buffer(tv);
        }
        buffer
    }
}

pub(crate) unsafe fn reovim_tv_get_buf_from_arg(tv: *mut Value) -> *mut c_void {
    // SAFETY: Caller supplies a valid `Value` pointer on the main thread.
    unsafe {
        if !crate::value::expression::reovim_tv_check_str_or_nr(tv) {
            return ptr::null_mut();
        }
        reovim_base::editor_globals::add_emsg_off(1);
        let buffer = reovim_tv_get_buf(tv, 0);
        reovim_base::editor_globals::add_emsg_off(-1);
        buffer
    }
}

pub(crate) unsafe fn reovim_get_buf_arg(tv: *mut Value) -> *mut c_void {
    // SAFETY: Caller supplies a valid `Value` pointer on the main thread.
    unsafe {
        reovim_base::editor_globals::add_emsg_off(1);
        let buffer = reovim_tv_get_buf(tv, 0);
        reovim_base::editor_globals::add_emsg_off(-1);
        if buffer.is_null() {
            let mut numbuf = [0u8; 65];
            let text = crate::value::reovim_tv_get_string_buf_chk(tv, numbuf.as_mut_ptr());
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E158: Invalid buffer name: %s".as_ptr().cast(),
                if text.is_null() {
                    crate::value::host::empty()
                } else {
                    text
                },
            );
        }
        buffer
    }
}

#[path = "buffer_builtins_funcs_retired.rs"]
pub mod buffer_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{BufferNameKind, classify_buffer_name};

    #[test]
    fn classify_buffer_name_distinguishes_current_last_and_pattern() {
        assert_eq!(classify_buffer_name(b""), BufferNameKind::Current);
        assert_eq!(classify_buffer_name(b"$"), BufferNameKind::Last);
        assert_eq!(classify_buffer_name(b"$foo"), BufferNameKind::Pattern);
        assert_eq!(classify_buffer_name(b"init.lua"), BufferNameKind::Pattern);
    }
}
