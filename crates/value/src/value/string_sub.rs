//! `do_string_sub()`: substitution in a text of its own, for `substitute()` and file name modifiers.
use crate::regex::{CompiledRegex, Replacement};
use core::ffi::CStr;
use reovim_base::option_values::{CPOPTIONS, IGNORECASE};
use std::borrow::Cow;

/// `RE_MAGIC + RE_STRING`.
const RE_MAGIC_STRING: i32 = 3;

/// `text` with the first match of `pattern`, or every match when `all`, replaced by `new`. It comes
/// back unchanged when nothing matches, or after the error of a pattern or a replacement.
pub fn do_string_sub<'t>(
    text: &'t CStr,
    pattern: &CStr,
    new: Replacement<'_>,
    all: bool,
) -> Cow<'t, [u8]> {
    let blank_cpo = CPOPTIONS.blank();
    let replaced = CompiledRegex::compile(pattern, RE_MAGIC_STRING).and_then(|mut regex| {
        regex.set_ignorecase(IGNORECASE.get());
        regex.substitute(text, new, all)
    });
    crate::options::restore_cpoptions(blank_cpo);
    replaced.map_or(Cow::Borrowed(text.to_bytes()), Cow::Owned)
}
