//! Buffer argument lookup preserves temporary option and diagnostic state.
use super::*;
use core::ffi::CStr;
use reovim_state::typed_refs::LiveBuffer;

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

pub(crate) fn reovim_tv_get_buf<'a>(tv: &Value, current_tab: i32) -> Option<LiveBuffer<'a>> {
    // SAFETY: `tv` is a valid `Value` reference on the editor main thread; the buffer lookups and
    // the `curbuf`/`lastbuf` slots yield null or a live buffer.
    unsafe {
        if tv.kind == NUMBER {
            return LiveBuffer::from_raw(funcs_retired::native::buflist_findnr(
                tv.data.number as i32,
            ));
        }
        if tv.kind != STRING {
            return None;
        }
        let name = tv.data.string;
        if name.is_null() {
            return LiveBuffer::from_raw(*buffer_builtins_funcs_retired::current());
        }
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        match classify_buffer_name(name_bytes) {
            BufferNameKind::Current => {
                return LiveBuffer::from_raw(*buffer_builtins_funcs_retired::current());
            }
            BufferNameKind::Last => {
                return LiveBuffer::from_raw(*buffer_builtins_funcs_retired::last());
            }
            BufferNameKind::Pattern => {}
        }
        let saved_magic = reovim_base::option_values::MAGIC.get();
        reovim_base::option_values::MAGIC.set(true);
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
        reovim_base::option_values::MAGIC.set(saved_magic);
        *buffer_builtins_funcs_retired::compatibility() = saved_compat;
        if buffer.is_null() {
            buffer = funcs_retired::native::find_buffer(ptr::from_ref(tv).cast_mut());
        }
        LiveBuffer::from_raw(buffer)
    }
}

pub(crate) fn reovim_tv_get_buf_from_arg<'a>(tv: &Value) -> Option<LiveBuffer<'a>> {
    if !crate::value::expression::check_str_or_nr_val(tv) {
        return None;
    }
    reovim_base::editor_globals::add_emsg_off(1);
    let buffer = reovim_tv_get_buf(tv, 0);
    reovim_base::editor_globals::add_emsg_off(-1);
    buffer
}

pub(crate) fn reovim_get_buf_arg<'a>(tv: &Value) -> Option<LiveBuffer<'a>> {
    reovim_base::editor_globals::add_emsg_off(1);
    let buffer = reovim_tv_get_buf(tv, 0);
    reovim_base::editor_globals::add_emsg_off(-1);
    if buffer.is_none() {
        let mut numbuf = [0u8; 65];
        let text = safe_tv::get_string_buf(tv, &mut numbuf).unwrap_or(c"");
        safe_tv::emit_string_error(c"E158: Invalid buffer name: %s", text);
    }
    buffer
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
