//! Non-Unix startup expansion and Windows shellslash option changes.
use super::retired;
use core::ffi::CStr;
use reovim_base::arglist::Args;
use std::ffi::CString;

/// Expands the wildcards in the files of the command line. The buffers `numbers` were made for them.
pub fn reovim_arglist_expand_startup(numbers: &[i32]) {
    let _suffixes = reovim_base::option_values::SUFFIXES.blank();
    let args = Args::global();
    let names: Vec<CString> = args
        .arguments()
        .iter()
        .map(|argument| argument.given_name().to_owned())
        .collect();
    let patterns: Vec<&CStr> = names.iter().map(CString::as_c_str).collect();
    if let Some(files) = crate::paths::native::expand_wildcards(&patterns, 2 | 4 | 8 | 0x200)
        .filter(|files| !files.is_empty())
    {
        retired::set(&args, &files, true, numbers);
    }
}

pub fn reovim_arglist_adjust_slashes() {
    let global = Args::global();
    global.rename(retired::adjusted_name);
    for args in reovim_base::live_state::all_windows().filter_map(|window| window.args()) {
        if args != global {
            args.rename(retired::adjusted_name);
        }
    }
}
