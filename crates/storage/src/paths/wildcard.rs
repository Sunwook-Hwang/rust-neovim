//! Filter filesystem matches and collect the output of backtick expansion.
use super::directory::reovim_path_add_separator;
use super::retired::{
    K_SHELL_OPT_SILENT, MAXPATHL, PATHSEP_STR, eval_to_string, get_cmd_output, os_can_exe,
    os_isdir, os_path_exists, path_link_exists, reovim_allocation_host, reovim_array_host,
};
use super::with_url;
use core::{ffi::c_char, ptr};
use reovim_base::allocation::{AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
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

pub unsafe extern "C" fn reovim_path_backtick(p: *const u8) -> bool {
    unsafe { *p == b'`' && *p.add(1) != 0 && *p.add(length(p) - 1) == b'`' }
}

pub unsafe extern "C" fn reovim_path_adjust_slashes(
    path: *mut u8,
    normal: c_char,
    opposite: c_char,
) {
    unsafe {
        if with_url(path) != 0 || (*path == b'`' && length(path) > 2 && reovim_path_backtick(path))
        {
            return;
        }
        let mut p = path;
        while *p != 0 {
            if *p == opposite as u8 {
                *p = normal as u8;
            }
            p = p.add(1);
        }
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
        let owned = reovim_xmalloc(
            size + 1 + usize::from(dir),
            &raw const reovim_allocation_host,
        )
        .cast();
        ptr::copy_nonoverlapping(name, owned, size + 1);
        let normal = *PATHSEP_STR as c_char;
        if dir && expand & EW_ADDSLASH != 0 {
            reovim_path_add_separator(owned, MAXPATHL, platform, normal);
        }
        grow(&raw const reovim_array_host, gap, 1);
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

pub unsafe extern "C" fn reovim_path_free_wild(
    count: i32,
    files: *mut *mut u8,
    allocation: *const AllocationHost,
) {
    unsafe {
        if count <= 0 || files.is_null() {
            return;
        }
        for i in (0..count as usize).rev() {
            reovim_xfree((*files.add(i)).cast(), allocation);
        }
        reovim_xfree(files.cast(), allocation);
    }
}

pub unsafe extern "C-unwind" fn reovim_path_expand_backtick(
    gap: *mut GArray,
    pattern: *const u8,
    expand: i32,
    platform: u32,
) -> i32 {
    unsafe {
        let alloc = &raw const reovim_allocation_host;
        let cmd = reovim_xmemdupz(pattern.add(1).cast(), length(pattern) - 2, alloc).cast::<u8>();
        let output = if *cmd == b'=' {
            eval_to_string(cmd.add(1), true, false)
        } else {
            let flags = if expand & EW_SILENT != 0 {
                K_SHELL_OPT_SILENT
            } else {
                0
            };
            get_cmd_output(cmd, ptr::null_mut(), flags, ptr::null_mut())
        };
        reovim_xfree(cmd.cast(), alloc);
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
        reovim_xfree(output.cast(), alloc);
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            unsafe {
                reovim_path_adjust_slashes(buf.as_mut_ptr(), b'\\' as c_char, b'/' as c_char);
            }
            assert_eq!(&buf[..buf.len() - 1], expected.as_bytes());
        }
    }
}
