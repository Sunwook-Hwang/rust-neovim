//! Filter filesystem matches and collect the output of backtick expansion.
use super::retired::{
    K_SHELL_OPT_SILENT, PATHSEP_STR, get_cmd_output, os_can_exe, os_isdir, os_path_exists,
    path_link_exists,
};
use super::{separator, with_url_bytes};
use core::{
    ffi::{CStr, c_char},
    ptr, slice,
};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc};
use reovim_base::garray::{GArray, grow};
use reovim_base::text::length;

const EW_DIR: i32 = 0x01;
const EW_FILE: i32 = 0x02;
const EW_NOTFOUND: i32 = 0x04;
const EW_ADDSLASH: i32 = 0x08;
const EW_SILENT: i32 = 0x20;
const EW_EXEC: i32 = 0x40;
const EW_ALLLINKS: i32 = 0x1000;
const EW_SHELLCMD: i32 = 0x2000;

/// Returns `true` if `bytes` is a backtick-quoted command (`len >= 2`, starts and ends with `` ` ``).
pub(super) fn is_backtick_quoted(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == b'`' && bytes[bytes.len() - 1] == b'`'
}

/// Replaces every occurrence of `opposite` with `normal` in `bytes` unless `has_url` is set or
/// `bytes` is a backtick-quoted command of length > 2.
pub fn adjust_slashes_bytes(bytes: &mut [u8], normal: u8, opposite: u8, has_url: bool) {
    if has_url || (bytes.len() > 2 && is_backtick_quoted(bytes)) {
        return;
    }
    for b in bytes {
        if *b == opposite {
            *b = normal;
        }
    }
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
        let has_url = with_url_bytes(bytes) != 0;
        adjust_slashes_bytes(bytes, normal as u8, opposite as u8, has_url);
    }
}

/// Adds a path whose existence and directory status are already known (e.g. from `d_type`),
/// skipping redundant `os_path_exists` and `os_isdir` syscalls.
pub(super) fn reovim_path_add_file_known(
    gap: &mut GArray,
    name: &CStr,
    expand: i32,
    platform: u32,
    dir: bool,
) {
    if expand & (if dir { EW_DIR } else { EW_FILE }) == 0 {
        return;
    }
    let name_ptr = name.as_ptr().cast::<u8>();
    let name_bytes = name.to_bytes();
    let size = name_bytes.len();
    let add_sep = dir
        && expand & EW_ADDSLASH != 0
        && name_bytes
            .last()
            .is_some_and(|&b| !separator(i32::from(b as c_char), platform, false));
    // SAFETY: `name_ptr` is a valid NUL-terminated CStr of `size` bytes and `gap` is a live `GArray` of `*mut u8`.
    unsafe {
        if !dir
            && expand & EW_EXEC != 0
            && !os_can_exe(name_ptr, ptr::null_mut(), expand & EW_SHELLCMD == 0)
        {
            return;
        }
        let owned = reovim_xmalloc(size + 1 + usize::from(add_sep)).cast::<u8>();
        let out = slice::from_raw_parts_mut(owned, size + 1 + usize::from(add_sep));
        out[..size].copy_from_slice(name_bytes);
        if add_sep {
            out[size] = *PATHSEP_STR;
            out[size + 1] = 0;
        } else {
            out[size] = 0;
        }
        grow(gap, 1);
        *gap.data.cast::<*mut u8>().add(gap.len as usize) = owned;
        gap.len += 1;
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
                path_link_exists(CStr::from_ptr(name.cast()))
            } else {
                os_path_exists(CStr::from_ptr(name.cast()))
            };
            if !exists {
                return;
            }
        }
        let dir = os_isdir(CStr::from_ptr(name.cast()));
        reovim_path_add_file_known(
            &mut *gap,
            CStr::from_ptr(name.cast()),
            expand,
            platform,
            dir,
        );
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
        let pat_bytes = slice::from_raw_parts(pattern.add(1), length(pattern) - 2);
        let mut cmd = Vec::with_capacity(pat_bytes.len() + 1);
        cmd.extend_from_slice(pat_bytes);
        cmd.push(0);
        let output = if cmd[0] == b'=' {
            crate::upcalls::reovim_upcall_l4e_e_eval_to_string(
                cmd.as_mut_ptr().add(1).cast(),
                true,
                false,
            )
            .cast::<u8>()
        } else {
            let flags = if expand & EW_SILENT != 0 {
                K_SHELL_OPT_SILENT
            } else {
                0
            };
            get_cmd_output(cmd.as_mut_ptr(), ptr::null_mut(), flags, ptr::null_mut())
        };
        if output.is_null() {
            return -1;
        }
        let mut count = 0;
        let out_bytes = CStr::from_ptr(output.cast()).to_bytes();
        let mut line_buf = Vec::new();
        for line in out_bytes.split(|&b| matches!(b, b'\r' | b'\n')) {
            let ws = line
                .iter()
                .position(|&b| !matches!(b, b' ' | b'\t'))
                .unwrap_or(line.len());
            let trimmed = &line[ws..];
            if !trimmed.is_empty() {
                line_buf.clear();
                line_buf.extend_from_slice(trimmed);
                line_buf.push(0);
                reovim_path_add_file(gap, line_buf.as_ptr(), expand, platform);
                count += 1;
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
        for (input, has_url, expected) in [
            ("a/b\\c", false, "a\\b\\c"),
            ("file:/dir/a", true, "file:/dir/a"),
            ("`a/b`", false, "`a/b`"),
            ("`a/b", false, "`a\\b"),
            ("a/́/b", false, "a\\́\\b"),
        ] {
            let mut buf = input.as_bytes().to_vec();
            adjust_slashes_bytes(&mut buf, b'\\', b'/', has_url);
            assert_eq!(buf, expected.as_bytes());
        }
    }
}
