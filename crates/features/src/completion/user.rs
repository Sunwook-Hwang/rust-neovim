//! User-command names, bounded argument iteration and completion metadata.
use super::user_context::usercmd_retired as retired;
use super::*;
pub use reovim_base::text::{
    split_user_cmd_arg, uc_nargs_upper_bound_bytes, validate_user_cmd_name,
};
pub use reovim_state::completion_facade::user::{
    reovim_ends_excmd, reovim_uc_nargs_upper_bound, reovim_uc_split_args_iter,
    reovim_uc_validate_name,
};
fn choice(names: &[&core::ffi::CStr], index: i32) -> *mut u8 {
    names
        .get(index as usize)
        .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
pub extern "C" fn reovim_get_user_cmd_flags(index: i32) -> *mut u8 {
    choice(
        &[
            c"addr",
            c"bang",
            c"bar",
            c"buffer",
            c"complete",
            c"count",
            c"nargs",
            c"range",
            c"register",
            c"keepscript",
        ],
        index,
    )
}
pub extern "C" fn reovim_get_user_cmd_nargs(index: i32) -> *mut u8 {
    choice(&[c"0", c"1", c"*", c"?", c"+"], index)
}
/// # Safety
/// Completion table storage is readable and keeps its Native lifetime.
pub unsafe extern "C" fn reovim_get_command_complete(index: i32) -> *mut u8 {
    if index < 0 || index as usize >= retired::COMPLETION_COUNT {
        ptr::null_mut()
    } else {
        retired::command_complete.0[index as usize].cast_mut()
    }
}
/// # Safety
/// Completion table storage is readable and keeps its Native lifetime.
pub unsafe extern "C" fn reovim_get_user_cmd_complete(index: i32) -> *mut u8 {
    unsafe {
        if index >= retired::COMPLETION_COUNT as i32 {
            return ptr::null_mut();
        }
        let name = reovim_get_command_complete(index);
        if name.is_null() || index == retired::EXPAND_USER_LUA {
            c"".as_ptr().cast_mut().cast()
        } else {
            name
        }
    }
}
/// # Safety
/// Native allocator and table are valid; custom completions have a valid function name.
pub unsafe extern "C" fn reovim_cmdcomplete_type_to_str(
    index: i32,
    argument: *const u8,
) -> *mut u8 {
    unsafe {
        let name = reovim_get_command_complete(index);
        if name.is_null() || index == retired::EXPAND_USER_LUA {
            return ptr::null_mut();
        }
        let name = bytes(name);
        let custom = index == retired::EXPAND_USER_DEFINED || index == retired::EXPAND_USER_LIST;
        let extra = if custom { bytes(argument) } else { &[] };
        let length = name.len() + if custom { extra.len() + 1 } else { 0 };
        let output = crate::options::retired::xmalloc(length + 1);
        ptr::copy_nonoverlapping(name.as_ptr(), output, name.len());
        if custom {
            *output.add(name.len()) = b',';
            ptr::copy_nonoverlapping(extra.as_ptr(), output.add(name.len() + 1), extra.len());
        }
        *output.add(length) = 0;
        output
    }
}
/// # Safety
/// Input and borrowed completion table contain readable Native NUL strings.
pub unsafe extern "C" fn reovim_cmdcomplete_str_to_type(text: *const u8) -> i32 {
    unsafe {
        if has_prefix(text, b"custom,") {
            return retired::EXPAND_USER_DEFINED;
        }
        if has_prefix(text, b"customlist,") {
            return retired::EXPAND_USER_LIST;
        }
        let text = bytes(text);
        let first = text.first().copied().unwrap_or(0);
        for index in 0..retired::COMPLETION_COUNT {
            let candidate = retired::command_complete.0[index];
            if !candidate.is_null() && *candidate == first && text == bytes(candidate) {
                return index as i32;
            }
        }
        retired::EXPAND_NOTHING
    }
}

#[cfg(test)]
mod tests {
    use super::{split_user_cmd_arg, validate_user_cmd_name};

    #[test]
    fn split_user_cmd_arg_unescapes_spaces_and_backslashes() {
        let input = br"  foo\ bar \\baz  tail";
        let mut out = [0u8; 32];

        let (end1, len1, done1) = split_user_cmd_arg(input, 0, &mut out);
        assert!(!done1);
        assert_eq!(&out[..len1], b"foo bar");

        let (end2, len2, done2) = split_user_cmd_arg(input, end1, &mut out);
        assert!(!done2);
        assert_eq!(&out[..len2], br"\baz");

        let (_end3, len3, done3) = split_user_cmd_arg(input, end2, &mut out);
        assert!(done3);
        assert_eq!(&out[..len3], b"tail");

        // Escaped final space does not read past slice end.
        let escaped_tail = br"x\ ";
        let (_e, len_t, done_t) = split_user_cmd_arg(escaped_tail, 0, &mut out);
        assert!(done_t);
        assert_eq!(&out[..len_t], b"x ");
    }

    #[test]
    fn validate_user_cmd_name_checks_alnum_and_excmd_delimiters() {
        assert_eq!(validate_user_cmd_name(b"MyCmd123 arg"), Some(8));
        assert_eq!(validate_user_cmd_name(b"MyCmd|bar"), Some(5));
        assert_eq!(validate_user_cmd_name(b"MyCmd"), Some(5));
        assert_eq!(validate_user_cmd_name(b""), Some(0));
        assert_eq!(validate_user_cmd_name(b"123Bad"), None);
        assert_eq!(validate_user_cmd_name(b"Bad_Name"), None);
    }
}
