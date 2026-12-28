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

safe_entry!("path_full_compare", entry_path_full_compare,
(s1: CStrArg<'_>, s2: CStrArg<'_>, checkname: bool, expandenv: bool) -> i32,
    identity::full_compare(s1.text(), s2.text(), checkname, expandenv, PLATFORM));
safe_entry!("path_tail", entry_path_tail, (fname: Option<CStrArg<'_>>) -> *mut u8, {
    let Some(fname) = fname else {
        return c"".as_ptr().cast_mut().cast();
    };
    let offset = tail_start_offset(fname.text().to_bytes(), PLATFORM, letter);
    fname.as_ptr().cast::<u8>().wrapping_add(offset).cast_mut()
});
safe_entry!("path_tail_with_sep", entry_path_tail_with_sep, (fname: CStrArg<'_>) -> *mut u8, {
    let name = fname.text().to_bytes();
    let offset = name.len() - tail_sep_bytes(name, PLATFORM, letter).len();
    fname.as_ptr().cast::<u8>().wrapping_add(offset).cast_mut()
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
safe_entry!("invocation_path_tail", entry_invocation_path_tail,
(invocation: CStrArg<'_>, len: Option<&mut usize>) -> *const u8, {
    let bytes = invocation.text().to_bytes_with_nul();
    let range = invocation_range(&bytes[..bytes.len() - 1]);
    if let Some(len) = len {
        *len = range.len();
    }
    bytes[range.start..].as_ptr()
});
safe_entry!("path_head_length", entry_path_head_length, () -> i32,
    search::reovim_path_head_length(PLATFORM));
safe_entry!("vim_ispathsep", entry_vim_ispathsep, (c: i32) -> bool,
    reovim_path_separator(c, PLATFORM, false));
safe_entry!("vim_ispathlistsep", entry_vim_ispathlistsep, (c: i32) -> bool,
    reovim_path_list_separator(c, PLATFORM));

/// # Safety
/// `s` is a writable NUL-terminated path buffer.
#[unsafe(export_name = "shorten_dir")]
pub unsafe extern "C" fn entry_shorten_dir(s: *mut u8) {
    // SAFETY: Caller passes a writable NUL-terminated buffer `s`.
    let buf = unsafe { core::slice::from_raw_parts_mut(s, CStr::from_ptr(s.cast()).count_bytes()) };
    native::shorten_dir(buf, 1);
}

safe_entry!("dir_of_file_exists", entry_dir_of_file_exists, (fname: CStrArg<'_>) -> bool,
    super::native::directory_exists(fname.text()));
safe_entry!("path_fnamecmp", entry_path_fnamecmp, (f1: CStrArg<'_>, f2: CStrArg<'_>) -> i32,
    compare::fnamecmp(f1.text().to_bytes(), f2.text().to_bytes(), PLATFORM));
safe_entry!("path_fnamencmp", entry_path_fnamencmp,
    (f1: CStrArg<'_>, f2: CStrArg<'_>, len: usize) -> i32,
    compare::fnamencmp(f1.text().to_bytes(), f2.text().to_bytes(), len, PLATFORM));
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

/// # Safety
/// `f1` is an owned, NUL-terminated editor allocation disjoint from `f2`.
#[unsafe(export_name = "concat_fnames_realloc")]
pub unsafe extern "C" fn entry_concat_fnames_realloc(
    f1: *mut u8,
    f2: CStrArg<'_>,
    sep: bool,
) -> *mut u8 {
    let second = f2.text().to_bytes();
    // SAFETY: `f1` is an owned NUL-terminated host allocation disjoint from `f2`; `dest` holds
    // `len1 + second.len() + 3` writable bytes.
    unsafe {
        let len1 = reovim_base::text::length(f1);
        let cap = len1 + second.len() + 3;
        let dest = reovim_base::allocation::reovim_xrealloc(f1.cast(), cap).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(dest, cap);
        directory::write_concat_suffix(dst, len1, second, sep, PLATFORM, PATHSEP_BYTE);
        dest
    }
}

/// # Safety
/// `p` points to a writable NUL-terminated buffer of `MAXPATHL` bytes.
#[unsafe(export_name = "add_pathsep")]
pub unsafe extern "C" fn entry_add_pathsep(p: *mut u8) -> bool {
    // SAFETY: Caller passes a writable `MAXPATHL`-byte path buffer.
    let buf = unsafe { core::slice::from_raw_parts_mut(p, MAXPATHL) };
    native::add_pathsep(buf)
}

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
safe_entry!("path_has_wildcard", entry_path_has_wildcard, (p: CStrArg<'_>) -> bool,
    wild_bytes(p.text().to_bytes(), PLATFORM, 0));
safe_entry!("gettail_dir", entry_gettail_dir, (fname: CStrArg<'_>) -> *const u8, {
    let bytes = fname.text().to_bytes_with_nul();
    let offset = directory::directory_end(
        &bytes[..bytes.len() - 1],
        PLATFORM,
        reovim_base::live_state::arabic_shaping(),
    );
    bytes[offset..].as_ptr()
});

/// # Safety
/// When `path_len >= 2`, `p` is readable for `path_len` bytes.
#[unsafe(export_name = "path_has_drive_letter")]
pub unsafe extern "C" fn entry_path_has_drive_letter(p: *const u8, path_len: usize) -> bool {
    if path_len < 2 {
        return false;
    }
    // SAFETY: Caller passes readable `p[..path_len]`.
    let slice = unsafe { core::slice::from_raw_parts(p, path_len) };
    drive_bytes(slice)
}

safe_entry!("path_is_url", entry_path_is_url, (p: CStrArg<'_>) -> i32,
    url_bytes(p.text().to_bytes()));
safe_entry!("path_with_url", entry_path_with_url, (fname: CStrArg<'_>) -> i32,
    with_url_bytes(fname.text().to_bytes()));
safe_entry!("path_with_extension", entry_path_with_extension,
    (path: CStrArg<'_>, extension: CStrArg<'_>) -> bool,
    compare::has_extension(path.text().to_bytes(), extension.text().to_bytes()));

/// # Safety
/// `buf` is writable for `len` bytes.
#[unsafe(export_name = "vim_FullName")]
pub unsafe extern "C" fn entry_vim_full_name(
    fname: Option<CStrArg<'_>>,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    if len == 0 {
        return 0;
    }
    // SAFETY: Caller passes writable `buf[..len]`.
    let out = unsafe { core::slice::from_raw_parts_mut(buf, len) };
    out[0] = 0;
    match fname {
        Some(name) => resolve::full_name_into(name.text(), out, force, PLATFORM),
        None => 0,
    }
}

#[unsafe(export_name = "fix_fname")]
pub extern "C" fn entry_fix_fname(fname: CStrArg<'_>) -> *mut u8 {
    crate::value::duplicate_bytes(native::fix_name_text(fname.text()).to_bytes())
}

/// # Safety
/// `name` is a writable NUL-terminated path buffer.
#[unsafe(export_name = "path_fix_case")]
pub unsafe extern "C" fn entry_path_fix_case(name: *mut u8) {
    // SAFETY: Caller passes a writable NUL-terminated buffer `name`; `identity::fix_case`
    // only returns a replacement of the same byte length.
    unsafe {
        if let Some(fixed) = identity::fix_case(CStr::from_ptr(name.cast())) {
            core::ptr::copy_nonoverlapping(fixed.as_ptr().cast(), name, fixed.count_bytes());
        }
    }
}

/// # Safety
/// `b` and `p` point into the same readable path buffer when `p > b`.
#[unsafe(export_name = "after_pathsep")]
pub unsafe extern "C" fn entry_after_pathsep(b: *const u8, p: *const u8) -> i32 {
    if p <= b {
        return 0;
    }
    // SAFETY: Caller passes pointers into the same readable allocation with `p > b`.
    let prefix = unsafe { core::slice::from_raw_parts(b, p.offset_from(b) as usize) };
    i32::from(ends_with_separator(prefix, PLATFORM))
}

safe_entry!("same_directory", entry_same_directory,
    (f1: Option<CStrArg<'_>>, f2: Option<CStrArg<'_>>) -> bool,
    matches!((f1, f2), (Some(f1), Some(f2)) if same_directory(f1.text(), f2.text())));

/// Whether the file `first` is in the directory of `second`, which is a full name.
pub(crate) fn same_directory(first: &CStr, second: &CStr) -> bool {
    compare::same_directory(first, second, &mut [0u8; MAXPATHL], PLATFORM)
}
safe_entry!("pathcmp", entry_pathcmp, (p: CStrArg<'_>, q: CStrArg<'_>, maxlen: i32) -> i32,
    compare::path_compare(p.text(), q.text(), maxlen, PLATFORM));
/// Where the part of the full name `file` after the current directory begins; 0 when it is not in it.
pub fn offset_in_current_directory(file: &CStr) -> usize {
    search::offset_in_current_directory(file, PLATFORM)
}
safe_entry!("path_try_shorten_fname", entry_path_try_shorten_fname,
(full_path: Option<CStrArg<'_>>) -> *mut u8, {
    let Some(full_path) = full_path else {
        return core::ptr::null_mut();
    };
    let offset = search::offset_in_current_directory(full_path.text(), PLATFORM);
    full_path
        .as_ptr()
        .cast::<u8>()
        .wrapping_add(offset)
        .cast_mut()
});
safe_entry!("path_shorten_fname", entry_path_shorten_fname,
(full_path: Option<CStrArg<'_>>, dir_name: CStrArg<'_>) -> *mut u8, {
    let Some(full_path) = full_path else {
        return core::ptr::null_mut();
    };
    search::offset_in_directory(full_path.text(), dir_name.text(), PLATFORM).map_or(
        core::ptr::null_mut(),
        |start| {
            full_path
                .as_ptr()
                .cast::<u8>()
                .wrapping_add(start)
                .cast_mut()
        },
    )
});
safe_entry!("match_suffix", entry_match_suffix, (fname: CStrArg<'_>) -> bool, {
    let su = reovim_base::option_values::SUFFIXES.read();
    compare::has_listed_suffix(fname.text().to_bytes(), su.to_bytes(), PLATFORM)
});

/// # Safety
/// `buffer` is writable for `len` bytes.
#[unsafe(export_name = "path_full_dir_name")]
pub unsafe extern "C" fn entry_path_full_dir_name(
    directory: CStrArg<'_>,
    buffer: *mut u8,
    len: usize,
) -> i32 {
    // SAFETY: Caller passes writable `buffer[..len]`.
    let out = unsafe { core::slice::from_raw_parts_mut(buffer, len) };
    i32::from(resolve::full_directory(directory.text(), out, PLATFORM))
}

safe_entry!("path_is_absolute", entry_path_is_absolute, (fname: CStrArg<'_>) -> bool,
    is_absolute_bytes(fname.text().to_bytes(), PLATFORM));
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
