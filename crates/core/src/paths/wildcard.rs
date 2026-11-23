//! Filter filesystem matches and collect the output of backtick expansion.
use super::directory::reovim_path_add_separator;
use super::resolve::ResolveHost;
use super::with_url;
use crate::allocation::{AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use crate::garray::{ArrayHost, GArray, grow};
use crate::text::{length, reovim_text_skipwhite};
use core::{ffi::c_char, ptr, slice};

const EW_DIR: i32 = 0x01;
const EW_FILE: i32 = 0x02;
const EW_NOTFOUND: i32 = 0x04;
const EW_ADDSLASH: i32 = 0x08;
const EW_SILENT: i32 = 0x20;
const EW_EXEC: i32 = 0x40;
const EW_ALLLINKS: i32 = 0x1000;
const EW_SHELLCMD: i32 = 0x2000;

#[repr(C)]
pub(super) struct WildHost {
    pub(super) resolve: *const ResolveHost,
    pub(super) arrays: *const ArrayHost,
    pub(super) illegal: *const u8,
    pub(super) opposite_separator: *const u8,
    pub(super) exists: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) link_exists: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) is_directory: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) executable: unsafe extern "C" fn(*const u8, *mut *mut u8, bool) -> bool,
    pub(super) eval: unsafe extern "C-unwind" fn(*mut u8, bool, bool) -> *mut u8,
    pub(super) shell_output:
        unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, *mut usize) -> *mut u8,
    pub(super) shell_silent: i32,
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_backtick(p: *const u8) -> bool {
    unsafe { *p == b'`' && *p.add(1) != 0 && *p.add(length(p) - 1) == b'`' }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_adjust_slashes(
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

pub(super) unsafe extern "C" fn reovim_path_add_file(
    gap: *mut GArray,
    name: *const u8,
    expand: i32,
    platform: u32,
    host: &WildHost,
) {
    unsafe {
        if expand & EW_NOTFOUND == 0 {
            let exists = if expand & EW_ALLLINKS != 0 {
                host.link_exists
            } else {
                host.exists
            };
            if !exists(name) {
                return;
            }
        }
        let size = length(name);
        if !host.illegal.is_null() {
            let illegal = slice::from_raw_parts(host.illegal, length(host.illegal));
            if slice::from_raw_parts(name, size)
                .iter()
                .any(|c| illegal.contains(c))
            {
                return;
            }
        }
        let dir = (host.is_directory)(name);
        if expand & (if dir { EW_DIR } else { EW_FILE }) == 0 {
            return;
        }
        if !dir
            && expand & EW_EXEC != 0
            && !(host.executable)(name, ptr::null_mut(), expand & EW_SHELLCMD == 0)
        {
            return;
        }
        let resolve = &*host.resolve;
        let owned = reovim_xmalloc(size + 1 + usize::from(dir), resolve.allocation).cast();
        ptr::copy_nonoverlapping(name, owned, size + 1);
        let normal = *resolve.pathsep as c_char;
        if !host.opposite_separator.is_null() {
            reovim_path_adjust_slashes(owned, normal, *host.opposite_separator as c_char);
        }
        if dir && expand & EW_ADDSLASH != 0 {
            reovim_path_add_separator(owned, resolve.maxpath, platform, normal);
        }
        grow(host.arrays, gap, 1);
        *(*gap).data.cast::<*mut u8>().add((*gap).len as usize) = owned;
        (*gap).len += 1;
    }
}

pub(super) unsafe extern "C" fn reovim_path_free_wild(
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

pub(super) unsafe extern "C-unwind" fn reovim_path_expand_backtick(
    gap: *mut GArray,
    pattern: *const u8,
    expand: i32,
    platform: u32,
    host: &WildHost,
) -> i32 {
    unsafe {
        let alloc = (*host.resolve).allocation;
        let cmd = reovim_xmemdupz(pattern.add(1).cast(), length(pattern) - 2, alloc).cast::<u8>();
        let output = if *cmd == b'=' {
            (host.eval)(cmd.add(1), true, false)
        } else {
            let flags = if expand & EW_SILENT != 0 {
                host.shell_silent
            } else {
                0
            };
            (host.shell_output)(cmd, ptr::null_mut(), flags, ptr::null_mut())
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
                reovim_path_add_file(gap, start, expand, platform, host);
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
