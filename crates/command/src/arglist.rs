//! Commands and functions of the argument lists, which `reovim_base::arglist` keeps.
pub(crate) mod all;
pub(crate) mod commands;
mod edit;
pub(crate) mod index;
#[cfg_attr(not(windows), allow(dead_code))]
mod platform;
mod query;

use crate::value::window::{host, reovim_buf_set_name, reovim_buflist_add};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use reovim_base::arglist::{Args, Argument};
use reovim_base::found_names::FoundNames;
use reovim_state::typed_refs::{LiveWindowMut, win};

static ARGLIST_LOCKED: AtomicBool = AtomicBool::new(false);

#[inline]
pub(super) fn arglist_locked() -> bool {
    ARGLIST_LOCKED.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_arglist_locked(locked: bool) {
    ARGLIST_LOCKED.store(locked, Ordering::Relaxed);
}

/// The argument list of the current window.
fn current_args() -> Option<Args> {
    host::curwin_live()?.args()
}

/// Whether the lists may change. An autocommand that wants to while one of them changes gets E1156.
fn may_change() -> bool {
    if arglist_locked() {
        retired::lock_error();
    }
    !arglist_locked()
}

const LISTED: i32 = 2;
const REUSE_CURRENT: i32 = 1;

#[inline]
const fn arg_add_flags(will_edit: bool) -> i32 {
    LISTED | if will_edit { REUSE_CURRENT } else { 0 }
}

#[inline]
fn adjusted_index_after_insert(cur_idx: i32, old_count: i32, after: i32, count: i32) -> i32 {
    if old_count > 0 && cur_idx >= after {
        cur_idx + count
    } else {
        cur_idx
    }
}

fn set_locked(win: &mut LiveWindowMut<'_>, locked: bool) {
    set_arglist_locked(locked);
    win.write(win::LOCKED, locked);
}

/// The number of the buffer for the argument `name`, which is made when there is none.
fn add_buffer(name: &CStr, flags: i32) -> i32 {
    // SAFETY: `name` ends with a NUL and is only read.
    unsafe { reovim_buflist_add(name.as_ptr().cast_mut().cast(), flags) }
}

/// Puts `files` in the list of the current window, behind its first `after` arguments.
fn add_files(files: &FoundNames, after: i32, will_edit: bool) {
    if !may_change() || files.is_empty() {
        return;
    }
    let (Some(mut win), Some(args)) = (host::curwin_live_mut(), current_args()) else {
        return;
    };
    let old_count = args.len();
    let after = after.clamp(0, old_count);
    let start = after as usize;
    let flags = arg_add_flags(will_edit);
    args.open_gap(start, files.len());
    // BufAdd can switch the current window while the original window stays locked.
    set_locked(&mut win, true);
    for (place, name) in (start..).zip(files.names()) {
        args.set_name(place, name.to_owned());
        args.set_number(place, add_buffer(name, flags));
    }
    set_locked(&mut win, false);
    args.close_gap();
    let index = win.read(win::ARG_INDEX);
    let index = adjusted_index_after_insert(index, old_count, after, files.len() as i32);
    win.write(win::ARG_INDEX, index);
}

pub mod retired {
    use super::*;

    pub(super) fn lock_error() {
        emit_emsg(c"E1156: Cannot change the argument list recursively");
    }

    fn emit_emsg(msg: &'static CStr) {
        crate::message::emsg_cstr(msg);
    }

    /// Formats `"E480: No match: <pattern>\0"` into `dst`, truncating cleanly and NUL-terminating.
    pub(super) fn format_no_match_message(dst: &mut [u8], pattern: &[u8]) -> usize {
        if dst.is_empty() {
            return 0;
        }
        const PREFIX: &[u8] = b"E480: No match: ";
        let cap = dst.len() - 1;
        let prefix_len = PREFIX.len().min(cap);
        dst[..prefix_len].copy_from_slice(&PREFIX[..prefix_len]);
        let pat_nul = pattern
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(pattern.len());
        let pat_len = pat_nul.min(cap - prefix_len);
        dst[prefix_len..prefix_len + pat_len].copy_from_slice(&pattern[..pat_len]);
        let total = prefix_len + pat_len;
        dst[total] = 0;
        total
    }

    pub(super) fn no_match(pattern: Option<&[u8]>) {
        let Some(bytes) = pattern else {
            emit_emsg(c"E479: No match");
            return;
        };
        let mut buf = [0u8; 1025];
        format_no_match_message(&mut buf, bytes);
        if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
            crate::message::emsg_cstr(msg);
        }
    }

    pub(super) fn command_error(which: i32) {
        const ERRORS: [&CStr; 6] = [
            c"E163: There is only one file to edit",
            c"E164: Cannot go before first file",
            c"E165: Cannot go beyond last file",
            c"E610: No argument to delete",
            c"E474: Invalid argument",
            c"E16: Invalid range",
        ];
        let msg = ERRORS.get(which as usize).copied().unwrap_or(ERRORS[4]);
        emit_emsg(msg);
    }

    pub(super) fn all_error(command_window: bool) {
        let msg = if command_window {
            c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
        } else {
            c"E249: Window layout changed unexpectedly"
        };
        emit_emsg(msg);
    }

    /// What happens to the name of an argument where `'shellslash'` is.
    #[cfg_attr(not(windows), allow(clippy::unnecessary_wraps))]
    pub(super) fn adjusted_name(name: &CStr) -> std::ffi::CString {
        #[cfg(windows)]
        {
            let mut bytes = name.to_bytes_with_nul().to_vec();
            crate::paths::native::adjust_slashes(bytes.as_mut_ptr());
            CStr::from_bytes_until_nul(&bytes)
                .unwrap_or_default()
                .to_owned()
        }
        #[cfg(not(windows))]
        name.to_owned()
    }

    /// Takes one window away from `args`.
    pub(super) fn unlink(args: &Args) {
        if args.release() && arglist_locked() {
            lock_error();
        }
    }
    pub(crate) fn alist_unlink(list: *mut c_void) {
        if let Some(args) = Args::find(list) {
            unlink(&args);
        }
    }
    /// Adds the argument `name` at the end of `args`, with a buffer when `buffer_flags` are given.
    pub(super) fn append(args: &Args, name: &CStr, buffer_flags: Option<i32>) {
        if !may_change() {
            return;
        }
        let Some(mut win) = host::curwin_live_mut() else {
            return;
        };
        set_locked(&mut win, true);
        let name = adjusted_name(name);
        let number = buffer_flags.map_or(0, |flags| add_buffer(&name, flags));
        args.push(Argument::new(name, number));
        set_locked(&mut win, false);
    }
    /// Adds a file of the command line to the global list.
    pub fn add_startup_file(name: &CStr, use_curbuf: bool) {
        append(&Args::global(), name, Some(arg_add_flags(use_curbuf)));
    }
    /// Replaces the arguments of `args` by `files`. The buffers `numbers` get the names in their order.
    pub(super) fn set(args: &Args, files: &FoundNames, use_curbuf: bool, numbers: &[i32]) {
        if !may_change() {
            return;
        }
        args.clear();
        for (i, name) in files.names().enumerate() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if let Some(&number) = numbers.get(i) {
                set_arglist_locked(true);
                // SAFETY: `name` ends with a NUL and is only read.
                unsafe { reovim_buf_set_name(number, name.as_ptr().cast_mut().cast()) };
                set_arglist_locked(false);
            }
            append(args, name, Some(arg_add_flags(use_curbuf)));
            crate::upcalls_edit::reovim_upcall_l5i_os_breakcheck();
        }
        if args.is_global() {
            reovim_base::editor_globals::set_arg_had_last(false);
        }
    }
    pub fn get_arglist_name(_xp: &reovim_base::expand::Expand, idx: i32) -> *mut u8 {
        let name = |argument: &Argument| argument.shown_name().as_ptr().cast_mut().cast();
        current_args()
            .and_then(|args| args.at(idx, name))
            .unwrap_or(ptr::null_mut())
    }
    pub fn get_arglist_exp(text: &CStr, wildignore: bool) -> Option<FoundNames> {
        edit::reovim_arglist_expand(text, wildignore)
    }
    pub(crate) use all::reovim_arglist_ex_all as open_all;
    pub(crate) use commands::{
        reovim_arglist_argfile as do_argfile, reovim_arglist_rewind as rewind,
    };
    pub(crate) use edit::replace as set_arglist;
    pub(crate) use index::reovim_arglist_check_index_default as check_arg_idx;
    pub(crate) use index::reovim_arglist_editing_index_default as editing_arg_idx;
    #[cfg(windows)]
    pub use platform::{
        reovim_arglist_adjust_slashes as alist_slash_adjust,
        reovim_arglist_expand_startup as alist_expand,
    };
    pub use query::reovim_arglist_all_default as arg_all;
    pub use query::{f_argc, f_argidx, f_arglistid, f_argv};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_index_and_flags_helpers() {
        assert_eq!(arg_add_flags(false), LISTED);
        assert_eq!(arg_add_flags(true), LISTED | REUSE_CURRENT);
        assert_eq!(adjusted_index_after_insert(0, 0, 0, 3), 0);
        assert_eq!(adjusted_index_after_insert(1, 2, 2, 3), 1);
        assert_eq!(adjusted_index_after_insert(2, 2, 2, 3), 5);
    }

    #[test]
    fn format_no_match_message_formats_and_truncates() {
        let mut buf = [0xAAu8; 64];
        let len = retired::format_no_match_message(&mut buf, b"*.rs");
        assert_eq!(&buf[..=len], b"E480: No match: *.rs\0");

        let mut small = [0xAAu8; 20];
        let small_len = retired::format_no_match_message(&mut small, b"abcdef");
        assert_eq!(&small[..=small_len], b"E480: No match: abc\0");

        let mut nul_in = [0xAAu8; 32];
        let nul_len = retired::format_no_match_message(&mut nul_in, b"foo\0bar");
        assert_eq!(&nul_in[..=nul_len], b"E480: No match: foo\0");
    }
}
