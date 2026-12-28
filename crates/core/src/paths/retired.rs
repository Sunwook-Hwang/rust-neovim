//! Retired `path.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points live here.
#![allow(non_upper_case_globals)]
use super::*;

use crate::environment::access::getenv_bytes;
use core::ffi::CStr;
use reovim_base::cstr_arg::CStrArg;
pub(super) const MAXPATHL: usize = 4096;

pub(super) const PLATFORM: u32 = HOST_PATH_FLAGS;

#[cfg(unix)]
pub(super) const PATHSEP_BYTE: u8 = b'/';
#[cfg(windows)]
pub(super) const PATHSEP_BYTE: u8 = b'\\';

#[cfg(unix)]
pub(super) const PATHSEP_CHAR: core::ffi::c_char = b'/' as core::ffi::c_char;
#[cfg(windows)]
pub(super) const PATHSEP_CHAR: core::ffi::c_char = b'\\' as core::ffi::c_char;

#[cfg(unix)]
const ENV_SEPCHAR: u8 = b':';
#[cfg(windows)]
const ENV_SEPCHAR: u8 = b';';

fn letter(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
}

macro_rules! safe_entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `path.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `path.c` pointer and lifetime contract.
            unsafe { $body }
        }
    };
}

entry!("path_full_compare", entry_path_full_compare,
(s1: *mut u8, s2: *mut u8, checkname: bool, expandenv: bool) -> i32, {
    identity::full_compare(
        CStr::from_ptr(s1.cast()),
        CStr::from_ptr(s2.cast()),
        checkname,
        expandenv,
        PLATFORM,
    )
});
entry!("path_tail", entry_path_tail, (fname: *const u8) -> *mut u8,
if fname.is_null() {
    c"".as_ptr().cast_mut().cast()
} else {
    fname.add(tail_start_offset(CStr::from_ptr(fname.cast()).to_bytes(), PLATFORM, letter)).cast_mut()
});
entry!("path_tail_with_sep", entry_path_tail_with_sep, (fname: *mut u8) -> *mut u8,
{
    let name = CStr::from_ptr(fname.cast()).to_bytes();
    fname.add(name.len() - tail_sep_bytes(name, PLATFORM, letter).len())
});
pub(super) fn invocation_range(invocation: &[u8]) -> core::ops::Range<usize> {
    invocation_tail_range(
        invocation,
        PLATFORM,
        letter,
        reovim_base::live_state::arabic_shaping(),
        reovim_base::grapheme::stateful_break,
    )
}
entry!("invocation_path_tail", entry_invocation_path_tail,
(invocation: *const u8, len: *mut usize) -> *const u8,
{
    let range = invocation_range(CStr::from_ptr(invocation.cast()).to_bytes());
    if let Some(len) = len.as_mut() {
        *len = range.len();
    }
    invocation.add(range.start)
});
safe_entry!("path_head_length", entry_path_head_length, () -> i32,
    search::reovim_path_head_length(PLATFORM));
safe_entry!("vim_ispathsep", entry_vim_ispathsep, (c: i32) -> bool,
    reovim_path_separator(c, PLATFORM, false));
safe_entry!("vim_ispathlistsep", entry_vim_ispathlistsep, (c: i32) -> bool,
    reovim_path_list_separator(c, PLATFORM));
entry!("shorten_dir", entry_shorten_dir, (s: *mut u8) -> (),
native::shorten_dir(
    core::slice::from_raw_parts_mut(s, CStr::from_ptr(s.cast()).count_bytes()),
    1,
));
entry!("dir_of_file_exists", entry_dir_of_file_exists, (fname: *mut u8) -> bool,
    super::native::directory_exists(core::ffi::CStr::from_ptr(fname.cast())));
entry!("path_fnamecmp", entry_path_fnamecmp, (f1: *const u8, f2: *const u8) -> i32,
    compare::fnamecmp(CStr::from_ptr(f1.cast()).to_bytes(), CStr::from_ptr(f2.cast()).to_bytes(), PLATFORM));
entry!("path_fnamencmp", entry_path_fnamencmp,
    (f1: *const u8, f2: *const u8, len: usize) -> i32,
    compare::fnamencmp(CStr::from_ptr(f1.cast()).to_bytes(), CStr::from_ptr(f2.cast()).to_bytes(), len, PLATFORM));
#[unsafe(export_name = "concat_fnames")]
pub extern "C" fn entry_concat_fnames(f1: CStrArg<'_>, f2: CStrArg<'_>, sep: bool) -> *mut u8 {
    let joined = directory::concat(
        f1.text().to_bytes(),
        f2.text().to_bytes(),
        sep,
        PLATFORM,
        PATHSEP_CHAR as u8,
    );
    crate::value::duplicate_bytes(&joined)
}
entry!("concat_fnames_realloc", entry_concat_fnames_realloc,
    (f1: *mut u8, f2: *const u8, sep: bool) -> *mut u8,
    directory::reovim_path_concat_realloc(f1, f2, sep, PLATFORM, PATHSEP_CHAR));
entry!("add_pathsep", entry_add_pathsep, (p: *mut u8) -> bool,
    native::add_pathsep(core::slice::from_raw_parts_mut(p, MAXPATHL)));
#[unsafe(export_name = "FullName_save")]
pub extern "C" fn entry_full_name_save(fname: Option<CStrArg<'_>>, force: bool) -> *mut u8 {
    let Some(fname) = fname else {
        return core::ptr::null_mut();
    };
    let full = native::full_name_text(fname.text(), force);
    crate::value::duplicate_bytes(full.to_bytes())
}

#[unsafe(export_name = "save_abs_path")]
pub extern "C" fn entry_save_abs_path(name: CStrArg<'_>) -> *mut u8 {
    let cstr = name.text();
    if is_absolute_bytes(cstr.to_bytes(), PLATFORM) {
        crate::value::duplicate_bytes(cstr.to_bytes())
    } else {
        let full = native::full_name_text(cstr, true);
        crate::value::duplicate_bytes(full.to_bytes())
    }
}
/// Whether `text` has a character that asks for the files that match.
pub fn has_wildcard(text: &CStr) -> bool {
    wild_bytes(text.to_bytes(), PLATFORM, 0)
}
entry!("path_has_wildcard", entry_path_has_wildcard, (p: *const u8) -> bool,
    wild_bytes(CStr::from_ptr(p.cast()).to_bytes(), PLATFORM, 0));
entry!("gettail_dir", entry_gettail_dir, (fname: *const u8) -> *const u8,
fname.add(directory::directory_end(
    CStr::from_ptr(fname.cast()).to_bytes(),
    PLATFORM,
    reovim_base::live_state::arabic_shaping(),
)));
entry!("path_has_drive_letter", entry_path_has_drive_letter,
    (p: *const u8, path_len: usize) -> bool,
    path_len >= 2 && drive_bytes(core::slice::from_raw_parts(p, path_len)));
entry!("path_is_url", entry_path_is_url, (p: *const u8) -> i32,
    url_bytes(CStr::from_ptr(p.cast()).to_bytes()));
entry!("path_with_url", entry_path_with_url, (fname: *const u8) -> i32,
    with_url_bytes(CStr::from_ptr(fname.cast()).to_bytes()));
entry!("path_with_extension", entry_path_with_extension,
    (path: *const u8, extension: *const u8) -> bool,
    compare::has_extension(CStr::from_ptr(path.cast()).to_bytes(), CStr::from_ptr(extension.cast()).to_bytes()));
/// # Safety
/// `fname` is null or NUL-terminated; `buf` is writable for `len` bytes.
#[unsafe(export_name = "vim_FullName")]
pub unsafe extern "C" fn entry_vim_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    if len == 0 {
        return 0;
    }
    // SAFETY: Caller passes writable `buf[..len]` and nullable NUL-terminated `fname`.
    let (out, name) = unsafe {
        let out = core::slice::from_raw_parts_mut(buf, len);
        let name = (!fname.is_null()).then(|| CStr::from_ptr(fname.cast()));
        (out, name)
    };
    out[0] = 0;
    match name {
        Some(name) => resolve::full_name_into(name, out, force, PLATFORM),
        None => 0,
    }
}

/// # Safety
/// `fname` is a NUL-terminated path string.
#[unsafe(export_name = "fix_fname")]
pub unsafe extern "C" fn entry_fix_fname(fname: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    let name = unsafe { CStr::from_ptr(fname.cast()) };
    crate::value::duplicate_bytes(native::fix_name_text(name).to_bytes())
}
entry!("path_fix_case", entry_path_fix_case, (name: *mut u8) -> (), {
    if let Some(fixed) = identity::fix_case(CStr::from_ptr(name.cast())) {
        core::ptr::copy_nonoverlapping(fixed.as_ptr().cast(), name, fixed.count_bytes());
    }
});
entry!("after_pathsep", entry_after_pathsep, (b: *const u8, p: *const u8) -> i32,
    i32::from(p > b
        && ends_with_separator(core::slice::from_raw_parts(b, p.offset_from(b) as usize), PLATFORM)));
entry!("same_directory", entry_same_directory, (f1: *mut u8, f2: *mut u8) -> bool,
    !f1.is_null() && !f2.is_null()
        && same_directory(CStr::from_ptr(f1.cast()), CStr::from_ptr(f2.cast())));

/// Whether the file `first` is in the directory of `second`, which is a full name.
pub(crate) fn same_directory(first: &CStr, second: &CStr) -> bool {
    compare::same_directory(first, second, &mut [0u8; MAXPATHL], PLATFORM)
}
entry!("pathcmp", entry_pathcmp, (p: *const u8, q: *const u8, maxlen: i32) -> i32,
    compare::path_compare(CStr::from_ptr(p.cast()), CStr::from_ptr(q.cast()), maxlen, PLATFORM));
/// Where the part of the full name `file` after the current directory begins; 0 when it is not in it.
pub fn offset_in_current_directory(file: &CStr) -> usize {
    search::offset_in_current_directory(file, PLATFORM)
}
entry!("path_try_shorten_fname", entry_path_try_shorten_fname, (full_path: *mut u8) -> *mut u8,
if full_path.is_null() {
    full_path
} else {
    full_path.add(search::offset_in_current_directory(CStr::from_ptr(full_path.cast()), PLATFORM))
});
/// # Safety
/// `full_path` is null or NUL-terminated.
#[unsafe(export_name = "path_shorten_fname")]
pub unsafe extern "C" fn entry_path_shorten_fname(
    full_path: *mut u8,
    dir_name: CStrArg<'_>,
) -> *mut u8 {
    if full_path.is_null() {
        return full_path;
    }
    // SAFETY: `full_path` is non-null and NUL-terminated; offset lies within it.
    unsafe {
        search::offset_in_directory(CStr::from_ptr(full_path.cast()), dir_name.text(), PLATFORM)
            .map_or(core::ptr::null_mut(), |start| full_path.add(start))
    }
}
entry!("match_suffix", entry_match_suffix, (fname: *mut u8) -> bool, {
    let su = reovim_base::option_values::SUFFIXES.read();
    compare::has_listed_suffix(CStr::from_ptr(fname.cast()).to_bytes(), su.to_bytes(), PLATFORM)
});
entry!("path_full_dir_name", entry_path_full_dir_name,
(directory: *mut u8, buffer: *mut u8, len: usize) -> i32,
i32::from(resolve::full_directory(
    CStr::from_ptr(directory.cast()),
    core::slice::from_raw_parts_mut(buffer, len),
    PLATFORM,
)));
entry!("path_is_absolute", entry_path_is_absolute, (fname: *const u8) -> bool,
    is_absolute_bytes(CStr::from_ptr(fname.cast()).to_bytes(), PLATFORM));
/// The path of the program that was started as `argv0`, by $PATH.
pub fn guess_exepath(argv0: &CStr, buf: &mut [u8]) {
    expand::guess_executable(
        argv0,
        buf,
        getenv_bytes(c"PATH").as_deref(),
        ENV_SEPCHAR,
        PLATFORM,
    );
}
