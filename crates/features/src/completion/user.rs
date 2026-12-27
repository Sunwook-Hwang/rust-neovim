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
/// The name of a kind of completion, `None` for one that `-complete=` does not know.
pub(in crate::completion) fn completion_name(kind: i32) -> Option<&'static CStr> {
    *retired::command_complete.get(usize::try_from(kind).ok()?)?
}
/// The kind of completion that `name` names.
pub(super) fn completion_kind(name: &[u8]) -> Option<i32> {
    retired::command_complete
        .iter()
        .position(|candidate| candidate.is_some_and(|candidate| candidate.to_bytes() == name))
        .map(|kind| kind as i32)
}
pub(crate) fn reovim_get_user_cmd_complete(index: i32) -> *mut u8 {
    if index >= retired::command_complete.len() as i32 {
        return ptr::null_mut();
    }
    let name = completion_name(index).filter(|_| index != retired::EXPAND_USER_LUA);
    super::registry::lent(name.unwrap_or(c""))
}
/// The value of `-complete=` for `kind` with the function `argument`; `None` for a kind without a
/// name and for a Lua function.
pub(crate) fn reovim_cmdcomplete_type_to_str(kind: i32, argument: &CStr) -> Option<Vec<u8>> {
    let name = completion_name(kind).filter(|_| kind != retired::EXPAND_USER_LUA)?;
    let mut text = name.to_bytes().to_vec();
    if kind == retired::EXPAND_USER_DEFINED || kind == retired::EXPAND_USER_LIST {
        text.push(b',');
        text.extend_from_slice(argument.to_bytes());
    }
    Some(text)
}
pub(crate) fn reovim_cmdcomplete_str_to_type(text: &CStr) -> i32 {
    let text = text.to_bytes();
    if text.starts_with(b"custom,") {
        return retired::EXPAND_USER_DEFINED;
    }
    if text.starts_with(b"customlist,") {
        return retired::EXPAND_USER_LIST;
    }
    completion_kind(text).unwrap_or(retired::EXPAND_NOTHING)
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
