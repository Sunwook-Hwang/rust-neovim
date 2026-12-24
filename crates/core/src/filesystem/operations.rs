//! Filesystem changes, recursive directory creation, enumeration and canonicalization.
use crate::allocation::xmalloc;
use crate::paths::is_pathsep;
use crate::runtime_rs::uv::{error::UvError, fs, os};
use crate::text::reovim_text_strlcpy;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::ffi::CString;

pub fn is_dir_bytes(path: &[u8]) -> bool {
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

/// Where the last name of `path` starts, separators before it included.
pub fn tail_sep_offset(path: &[u8]) -> usize {
    let tail = reovim_base::paths::tail_sep_bytes(path, reovim_base::paths::HOST_PATH_FLAGS, |b| {
        b.is_ascii_alphabetic()
    });
    path.len() - tail.len()
}

#[cfg(unix)]
pub type Owner = u32;
#[cfg(windows)]
pub(crate) type Owner = u8;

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

/// A directory that could not be made: the libuv status and the part of the path that failed.
#[derive(Debug, PartialEq, Eq)]
pub struct MkdirError {
    pub status: i32,
    pub failed: CString,
}

/// Makes `path` and the directories above it that are missing. Returns the first one made, as it is
/// spelled in `path`, or `None` when everything was there.
pub fn mkdir_recurse(path: &CStr, mode: i32) -> Result<Option<CString>, MkdirError> {
    let path = path.to_bytes();
    let head_len =
        reovim_base::paths::past_head_offset(path, reovim_base::paths::HOST_PATH_FLAGS, |b| {
            b.is_ascii_alphabetic()
        });
    let sep = crate::paths::native::separator_byte();
    let mut first = None;
    for end in mkdir_recurse_prefixes(path, head_len, sep, is_dir_bytes, tail_sep_offset) {
        let directory = CString::new(&path[..end]).unwrap_or_default();
        let status = UvError::status(fs::mkdir(&directory, mode));
        if status != 0 && is_dir_bytes(&path[..end]) {
            // Another process made it since the plan was drawn up; the editor and its UI client
            // both do so for a new state directory. It is there, which is what was asked for.
            continue;
        }
        if status != 0 {
            return Err(MkdirError {
                status,
                failed: directory,
            });
        }
        first.get_or_insert(directory);
    }
    Ok(first)
}

/// Makes the directories above the file `path`; reports a failure and returns its status.
pub fn os_file_mkdir(path: &CStr, mode: i32) -> i32 {
    let path = path.to_bytes();
    let tail_offset = tail_sep_offset(path);
    if tail_offset == 0 || is_dir_bytes(&path[..tail_offset]) {
        return 0;
    }
    if path.last().is_some_and(|&b| is_pathsep(i32::from(b))) {
        crate::message::emsg_cstr(c"E32: No file name");
        return -1;
    }
    let parent = CString::new(&path[..tail_offset]).unwrap_or_default();
    match mkdir_recurse(&parent, mode) {
        Ok(_) => 0,
        Err(MkdirError { status, failed }) => {
            crate::message::semsg_bytes(
                &[
                    b"E739: Cannot create directory ",
                    failed.to_bytes(),
                    b": ",
                    UvError(status).message().as_bytes(),
                ]
                .concat(),
            );
            status
        }
    }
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
