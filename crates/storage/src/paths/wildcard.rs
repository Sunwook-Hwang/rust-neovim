//! Filter filesystem matches and collect the output of backtick expansion.
use super::directory::reovim_path_add_separator;
use super::retired::{
    K_SHELL_OPT_SILENT, MAXPATHL, PATHSEP_STR, get_cmd_output, os_can_exe, os_isdir,
    os_path_exists, path_link_exists,
};
use super::with_url;
use core::{ffi::c_char, ptr, slice};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use reovim_base::garray::{GArray, grow};
use reovim_base::text::{length, reovim_text_skipwhite};

const EW_DIR: i32 = 0x01;
const EW_FILE: i32 = 0x02;
const EW_NOTFOUND: i32 = 0x04;
const EW_ADDSLASH: i32 = 0x08;
const EW_SILENT: i32 = 0x20;
const EW_EXEC: i32 = 0x40;
const EW_ALLLINKS: i32 = 0x1000;
const EW_SHELLCMD: i32 = 0x2000;

/// Returns `true` if `bytes` is a backtick-quoted command (`len >= 2`, starts and ends with `` ` ``).
fn is_backtick_quoted(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == b'`' && bytes[bytes.len() - 1] == b'`'
}

/// Replaces every occurrence of `opposite` with `normal` in `bytes`.
fn replace_slashes_in_place(bytes: &mut [u8], normal: u8, opposite: u8) {
    for b in bytes {
        if *b == opposite {
            *b = normal;
        }
    }
}

pub unsafe extern "C" fn reovim_path_backtick(p: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    let bytes = unsafe { slice::from_raw_parts(p, length(p)) };
    is_backtick_quoted(bytes)
}

pub unsafe extern "C" fn reovim_path_adjust_slashes(
    path: *mut u8,
    normal: c_char,
    opposite: c_char,
) {
    // SAFETY: Caller passes a valid writable NUL-terminated path string.
    unsafe {
        let len = length(path);
        let bytes = slice::from_raw_parts_mut(path, len);
        if with_url(path) != 0 || (len > 2 && is_backtick_quoted(bytes)) {
            return;
        }
        replace_slashes_in_place(bytes, normal as u8, opposite as u8);
    }
}

/// Adds a path whose existence and directory status are already known (e.g. from `d_type`),
/// skipping redundant `os_path_exists` and `os_isdir` syscalls.
///
/// # Safety
/// `gap` is a live `GArray` of `*mut u8`; `name` is a valid NUL-terminated path string.
pub(super) unsafe fn reovim_path_add_file_known(
    gap: *mut GArray,
    name: *const u8,
    expand: i32,
    platform: u32,
    dir: bool,
) {
    // SAFETY: Caller guarantees `gap` and `name` are valid and `dir` matches `os_isdir(name)`.
    unsafe {
        if expand & (if dir { EW_DIR } else { EW_FILE }) == 0 {
            return;
        }
        if !dir
            && expand & EW_EXEC != 0
            && !os_can_exe(name, ptr::null_mut(), expand & EW_SHELLCMD == 0)
        {
            return;
        }
        let size = length(name);
        let owned = reovim_xmalloc(size + 1 + usize::from(dir)).cast();
        ptr::copy_nonoverlapping(name, owned, size + 1);
        let normal = *PATHSEP_STR as c_char;
        if dir && expand & EW_ADDSLASH != 0 {
            reovim_path_add_separator(owned, MAXPATHL, platform, normal);
        }
        grow(gap, 1);
        *(*gap).data.cast::<*mut u8>().add((*gap).len as usize) = owned;
        (*gap).len += 1;
    }
}

pub unsafe extern "C" fn reovim_path_add_file(
    gap: *mut GArray,
    name: *const u8,
    expand: i32,
    platform: u32,
) {
    // SAFETY: Caller guarantees `gap` is a live `GArray` and `name` is a valid NUL-terminated path.
    unsafe {
        if expand & EW_NOTFOUND == 0 {
            let exists = if expand & EW_ALLLINKS != 0 {
                path_link_exists(name)
            } else {
                os_path_exists(name)
            };
            if !exists {
                return;
            }
        }
        let dir = os_isdir(name);
        reovim_path_add_file_known(gap, name, expand, platform, dir);
    }
}

pub unsafe extern "C" fn reovim_path_free_wild(count: i32, files: *mut *mut u8) {
    // SAFETY: Caller passes an owned `files[..count]` array of heap strings allocated by xmalloc.
    unsafe {
        if count <= 0 || files.is_null() {
            return;
        }
        for i in (0..count as usize).rev() {
            reovim_xfree((*files.add(i)).cast());
        }
        reovim_xfree(files.cast());
    }
}

pub unsafe extern "C-unwind" fn reovim_path_expand_backtick(
    gap: *mut GArray,
    pattern: *const u8,
    expand: i32,
    platform: u32,
) -> i32 {
    // SAFETY: Caller guarantees `gap` is a live `GArray` and `pattern` is a valid backtick-quoted string.
    unsafe {
        let cmd = reovim_xmemdupz(pattern.add(1).cast(), length(pattern) - 2).cast::<u8>();
        let output = if *cmd == b'=' {
            crate::upcalls::reovim_upcall_l4e_e_eval_to_string(cmd.add(1).cast(), true, false)
                .cast::<u8>()
        } else {
            let flags = if expand & EW_SILENT != 0 {
                K_SHELL_OPT_SILENT
            } else {
                0
            };
            get_cmd_output(cmd, ptr::null_mut(), flags, ptr::null_mut())
        };
        reovim_xfree(cmd.cast());
        if output.is_null() {
            return -1;
        }
        let mut count = 0;
        let mut p = output;
        while *p != 0 {
            let start = reovim_text_skipwhite(p);
            p = start;
            while !matches!(*p, 0 | b'\r' | b'\n') {
                p = p.add(1);
            }
            if p > start {
                let saved = *p;
                *p = 0;
                reovim_path_add_file(gap, start, expand, platform);
                *p = saved;
                count += 1;
            }
            while matches!(*p, b'\r' | b'\n') {
                p = p.add(1);
            }
        }
        reovim_xfree(output.cast());
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backtick_quoted_checks_delimiters_and_length() {
        assert!(!is_backtick_quoted(b""));
        assert!(!is_backtick_quoted(b"`"));
        assert!(is_backtick_quoted(b"``"));
        assert!(is_backtick_quoted(b"`ls`"));
        assert!(!is_backtick_quoted(b"`ls"));
    }

    #[test]
    fn slash_adjust_respects_quoted_commands_and_urls() {
        for (input, expected) in [
            ("a/b\\c", "a\\b\\c"),
            ("file:/dir/a", "file:/dir/a"),
            ("`a/b`", "`a/b`"),
            ("`a/b", "`a\\b"),
            ("a/́/b", "a\\́\\b"),
        ] {
            let mut buf = input.as_bytes().to_vec();
            buf.push(0);
            // SAFETY: `buf` is a valid NUL-terminated mutable buffer.
            unsafe {
                reovim_path_adjust_slashes(buf.as_mut_ptr(), b'\\' as c_char, b'/' as c_char);
            }
            assert_eq!(&buf[..buf.len() - 1], expected.as_bytes());
        }
    }
}
