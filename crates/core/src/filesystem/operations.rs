//! Filesystem changes, recursive directory creation, enumeration and canonicalization.
use crate::allocation::{xfree, xmalloc, xmemdupz};
use crate::paths::{full_name_save, is_pathsep};
use crate::runtime_rs::uv::{error::UvError, fs, os};
use crate::text::reovim_text_strlcpy;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

fn is_dir_bytes(path: &[u8]) -> bool {
    if path.is_empty() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::path::Path::new(std::ffi::OsStr::from_bytes(path)).is_dir()
    }
    #[cfg(not(unix))]
    {
        core::str::from_utf8(path).is_ok_and(|s| std::path::Path::new(s).is_dir())
    }
}

fn tail_sep_offset(path: &[u8]) -> usize {
    let tail = reovim_base::paths::tail_sep_bytes(path, reovim_base::paths::HOST_PATH_FLAGS, |b| {
        b.is_ascii_alphabetic()
    });
    path.len() - tail.len()
}

#[cfg(unix)]
pub type Owner = u32;
#[cfg(windows)]
pub(crate) type Owner = u8;

#[cfg(windows)]
const PATHSEP: u8 = b'\\';
#[cfg(not(windows))]
const PATHSEP: u8 = b'/';

pub unsafe extern "C" fn reovim_os_dirname(buf: *mut u8, capacity: usize) -> i32 {
    unsafe {
        let mut size = capacity;
        let status = os::cwd_into(buf, &mut size);
        if status == 0 {
            return 1;
        }
        reovim_text_strlcpy(buf, UvError(status).message_ptr(), size.min(capacity));
        0
    }
}
pub(crate) use os::exepath_into as reovim_os_exepath;
pub(crate) unsafe extern "C" fn reovim_os_copy(from: *const u8, to: *const u8, flags: i32) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe {
        UvError::status(fs::copyfile(
            CStr::from_ptr(from.cast()),
            CStr::from_ptr(to.cast()),
            flags,
        ))
    }
}
pub(crate) fn reovim_os_fsync(fd: i32, calls: &mut i64) -> i32 {
    let status = UvError::status(fs::fsync(fd));
    *calls += 1;
    status
}
pub unsafe extern "C" fn os_fsync(fd: i32) -> i32 {
    // SAFETY: Main-thread mutable access to `g_stats.fsync` counter.
    let calls = unsafe { &mut *crate::startup::globals_retired::g_stats.get().cast::<i64>() };
    reovim_os_fsync(fd, calls)
}
pub unsafe extern "C" fn reovim_os_setperm(path: *const u8, mode: i32) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { i32::from(fs::chmod(CStr::from_ptr(path.cast()), mode).is_ok()) }
}
pub extern "C" fn reovim_os_fchown(fd: i32, uid: Owner, gid: Owner) -> i32 {
    UvError::status(fs::fchown(fd, uid, gid))
}
pub(crate) fn reovim_os_rename(from: &CStr, to: &CStr) -> i32 {
    i32::from(fs::rename(from, to).is_ok())
}
pub unsafe extern "C" fn reovim_os_mkdir(path: *const u8, mode: i32) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::mkdir(CStr::from_ptr(path.cast()), mode)) }
}

/// Pure Safe Rust planner for `os_mkdir_recurse`: returns the prefix lengths of each
/// missing directory component to create in order.
fn mkdir_recurse_prefixes(
    path: &[u8],
    head_len: usize,
    sep: u8,
    mut is_dir: impl FnMut(&[u8]) -> bool,
    mut tail_sep: impl FnMut(&[u8]) -> usize,
) -> Vec<usize> {
    let end = path.len();
    let mut cursor = end;
    let mut cuts = Vec::new();
    while !is_dir(&path[..cursor]) {
        let next = tail_sep(&path[..cursor]);
        cuts.push(cursor);
        if next <= head_len {
            cursor = head_len;
            break;
        }
        cursor = next;
    }
    let mut to_create = Vec::with_capacity(cuts.len());
    let mut prev = cursor;
    for next_end in cuts.into_iter().rev() {
        if next_end == end && path[prev..next_end].iter().all(|&b| b == sep) {
            break;
        }
        to_create.push(next_end);
        prev = next_end;
    }
    to_create
}

fn os_mkdir_recurse_cstr(
    path: &CStr,
    mode: i32,
    failed: &mut *mut u8,
    mut created: Option<&mut *mut u8>,
    sep: u8,
) -> i32 {
    let path_bytes = path.to_bytes();
    let head_len = reovim_base::paths::past_head_offset(
        path_bytes,
        reovim_base::paths::HOST_PATH_FLAGS,
        |b| b.is_ascii_alphabetic(),
    );
    let prefixes = mkdir_recurse_prefixes(path_bytes, head_len, sep, is_dir_bytes, tail_sep_offset);
    let mut scratch = Vec::with_capacity(path_bytes.len() + 1);
    for prefix_len in prefixes {
        scratch.clear();
        scratch.extend_from_slice(&path_bytes[..prefix_len]);
        scratch.push(0);
        let prefix_cstr = CStr::from_bytes_until_nul(&scratch).unwrap_or(c"");
        let status = UvError::status(fs::mkdir(prefix_cstr, mode));
        if status != 0 && is_dir_bytes(&path_bytes[..prefix_len]) {
            // Another process made it since the plan was drawn up; the editor and its UI client
            // both do so for a new state directory. It is there, which is what was asked for.
            continue;
        }
        if status != 0 {
            // SAFETY: `scratch[..prefix_len]` is valid; `xmemdupz` allocates a NUL-terminated copy.
            *failed = unsafe { xmemdupz(scratch.as_ptr().cast(), prefix_len).cast() };
            return status;
        }
        if let Some(created_slot) = created.as_deref_mut()
            && created_slot.is_null()
        {
            // SAFETY: `scratch` is a valid NUL-terminated path buffer.
            *created_slot = unsafe { full_name_save(scratch.as_ptr(), false) };
        }
    }
    0
}

pub(crate) unsafe fn reovim_os_mkdir_recurse(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
    created: *mut *mut u8,
    sep: u8,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated `path` and valid `failed`/optional `created` out-pointers.
    let (path_cstr, failed_ref, created_ref) = unsafe {
        (
            CStr::from_ptr(path.cast()),
            &mut *failed,
            (!created.is_null()).then(|| &mut *created),
        )
    };
    os_mkdir_recurse_cstr(path_cstr, mode, failed_ref, created_ref, sep)
}

pub unsafe extern "C" fn os_mkdir_recurse_c(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
    created: *mut *mut u8,
) -> i32 {
    // SAFETY: Caller passes valid C pointers per `os_mkdir_recurse` contract.
    unsafe { reovim_os_mkdir_recurse(path, mode, failed, created, PATHSEP) }
}

fn os_file_mkdir_cstr(path: &CStr, mode: i32, sep: u8, no_name: &CStr, mkdir_error: &CStr) -> i32 {
    let path_bytes = path.to_bytes();
    let tail_offset = tail_sep_offset(path_bytes);
    if tail_offset == 0 || is_dir_bytes(&path_bytes[..tail_offset]) {
        return 0;
    }
    if path_bytes
        .last()
        .copied()
        .is_some_and(|b| is_pathsep(i32::from(b)))
    {
        // SAFETY: `no_name` is a static NUL-terminated error message.
        unsafe { crate::message::emsg(no_name.as_ptr().cast()) };
        return -1;
    }
    let mut parent = Vec::with_capacity(tail_offset + 1);
    parent.extend_from_slice(&path_bytes[..tail_offset]);
    parent.push(0);
    let parent_cstr = CStr::from_bytes_until_nul(&parent).unwrap_or(c"");
    let mut failed = ptr::null_mut();
    let status = os_mkdir_recurse_cstr(parent_cstr, mode, &mut failed, None, sep);
    if status < 0 {
        // SAFETY: `mkdir_error`, `failed`, and `UvError::message_ptr` are valid NUL-terminated strings.
        unsafe {
            crate::message::semsg_fmt(
                mkdir_error.as_ptr().cast(),
                &[
                    crate::message::FormatArg::Str(failed),
                    crate::message::FormatArg::Str(UvError(status).message_ptr()),
                ],
            );
            xfree(failed.cast());
        }
    }
    status
}

pub unsafe extern "C" fn os_file_mkdir(path: *mut u8, mode: i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated path buffer.
    let path_cstr = unsafe { CStr::from_ptr(path.cast()) };
    os_file_mkdir_cstr(
        path_cstr,
        mode,
        PATHSEP,
        c"E32: No file name",
        c"E739: Cannot create directory %s: %s",
    )
}

pub(super) fn mkdtemp(template: &CStr) -> Result<Vec<u8>, i32> {
    let mut created_bytes = Vec::new();
    let status = UvError::status(fs::mkdtemp(template, |created| {
        created_bytes.extend_from_slice(created.to_bytes_with_nul());
    }));
    if status == 0 {
        Ok(created_bytes)
    } else {
        Err(status)
    }
}
pub unsafe extern "C" fn reovim_os_rmdir(path: *const u8) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::rmdir(CStr::from_ptr(path.cast()))) }
}
pub(crate) unsafe extern "C" fn reovim_os_scandir(req: *mut c_void, path: *const u8) -> bool {
    // SAFETY: the editor provides uninitialized Directory storage and a C string.
    unsafe { fs::scandir(req, CStr::from_ptr(path.cast())) }
}

pub use fs::scandir_next as os_scandir_next;

pub(crate) use fs::closedir as reovim_os_closedir;
pub unsafe extern "C" fn reovim_os_remove(path: *const u8) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::unlink(CStr::from_ptr(path.cast()))) }
}
pub unsafe extern "C" fn reovim_os_realpath(name: *const u8, buf: *mut u8, size: usize) -> *mut u8 {
    // SAFETY: name is a C string. If non-null, buf is writable for size bytes.
    unsafe {
        fs::realpath(CStr::from_ptr(name.cast()), |resolved| {
            let out = if buf.is_null() {
                xmalloc(size).cast()
            } else {
                buf
            };
            reovim_text_strlcpy(out, resolved.as_ptr().cast(), size);
            out
        })
        .unwrap_or(ptr::null_mut())
    }
}

pub(crate) use reovim_os_exepath as os_exepath;
pub use reovim_os_fchown as os_fchown;

pub unsafe fn os_mkdir_recurse(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
    created: *mut *mut u8,
) -> i32 {
    let sep = if cfg!(windows) { b'\\' } else { b'/' };
    // SAFETY: Caller passes valid C pointers per `os_mkdir_recurse` contract.
    unsafe { reovim_os_mkdir_recurse(path, mode, failed, created, sep) }
}

pub use reovim_os_remove as os_remove;

#[cfg(test)]
mod tests {
    use super::mkdir_recurse_prefixes;

    fn posix_tail_sep(p: &[u8]) -> usize {
        let mut i = p.len();
        while i > 1 && p[i - 1] != b'/' {
            i -= 1;
        }
        while i > 1 && p[i - 1] == b'/' {
            i -= 1;
        }
        if i == 1 && p.first() == Some(&b'/') {
            1
        } else if i == p.len() {
            0
        } else {
            i
        }
    }

    #[test]
    fn mkdir_recurse_prefixes_plans_nested_trailing_and_existing_paths() {
        // Already existing directory -> nothing to create.
        let p = b"/tmp";
        assert_eq!(
            mkdir_recurse_prefixes(p, 1, b'/', |s| s == b"/tmp", posix_tail_sep),
            Vec::<usize>::new()
        );

        // Nested missing components created outer-to-inner.
        let p = b"/tmp/a/b/c";
        let lens = mkdir_recurse_prefixes(p, 1, b'/', |s| s == b"/tmp", posix_tail_sep);
        let dirs: Vec<&[u8]> = lens.into_iter().map(|n| &p[..n]).collect();
        assert_eq!(
            dirs,
            vec![&b"/tmp/a"[..], &b"/tmp/a/b"[..], &b"/tmp/a/b/c"[..]]
        );

        // Trailing separators are skipped instead of creating a duplicate directory.
        let p = b"/tmp/a///";
        let lens = mkdir_recurse_prefixes(p, 1, b'/', |s| s == b"/tmp", posix_tail_sep);
        let dirs: Vec<&[u8]> = lens.into_iter().map(|n| &p[..n]).collect();
        assert_eq!(dirs, vec![&b"/tmp/a"[..]]);
    }
}
