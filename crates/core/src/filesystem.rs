//! Synchronous libuv filesystem requests and the editor's FileInfo/FileID API.
#[cfg(unix)]
pub use descriptors::reovim_os_set_cloexec;
#[cfg(windows)]
pub(crate) use descriptors::translate_sys_error;
pub use descriptors::{reovim_fileio_read_eintr, reovim_os_fopen, reovim_os_open};
pub(crate) use reovim_base::filesystem_attributes as attributes;
pub use reovim_storage::filesystem_buffered as buffered;
pub use reovim_storage::filesystem_descriptors as descriptors;
pub mod executable;
#[cfg(unix)]
pub use executable::chdir;
pub use executable::reovim_os_can_exe;
pub mod operations;
pub mod tempdir;
#[cfg(windows)]
mod windows_links;

use crate::runtime_rs::uv::fs;
use core::ffi::{CStr, c_long};
use reovim_storage::paths::identity::FileId;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Stat {
    pub device: u64,
    pub mode: u64,
    pub links: u64,
    pub uid: u64,
    pub gid: u64,
    pub special_device: u64,
    pub inode: u64,
    pub size: u64,
    pub block_size: u64,
    pub blocks: u64,
    pub flags: u64,
    pub generation: u64,
    pub times: [[c_long; 2]; 4],
}

impl Stat {
    // libuv's uv_timespec_t uses C long, which is 32 bits on Windows.
    #[allow(clippy::unnecessary_cast)]
    pub fn modified_time(&self) -> (i64, i64) {
        (self.times[1][0] as i64, self.times[1][1] as i64)
    }

    pub(crate) fn id(&self) -> FileId {
        FileId {
            inode: self.inode,
            device: self.device,
        }
    }

    pub(crate) fn is_dir(&self) -> bool {
        self.mode & reovim_fs_modes.type_mask == reovim_fs_modes.directory
    }
}

#[repr(C)]
pub(super) struct Modes {
    pub(super) invalid: i32,
    read_mode: i32,
    write_mode: i32,
    pub(super) type_mask: u64,
    pub(super) directory: u64,
}

#[cfg(unix)]
const UV_EINVAL: i32 = -22;
#[cfg(windows)]
const UV_EINVAL: i32 = -4071;

#[allow(non_upper_case_globals)]
pub(super) static reovim_fs_modes: Modes = Modes {
    invalid: UV_EINVAL,
    read_mode: 4,
    write_mode: 2,
    type_mask: 0o170000,
    directory: 0o040000,
};

#[cfg(unix)]
use crate::ffi::libc_ext::getuid;
/// Borrow the path argument of a C entry point; null is a path that names nothing.
///
/// # Safety
/// `path` is null or a NUL-terminated string that stays live and unchanged for `'a`.
unsafe fn path_arg<'a>(path: *const u8) -> Option<&'a CStr> {
    // SAFETY: Non-null `path` is NUL-terminated per this function's contract.
    (!path.is_null()).then(|| unsafe { CStr::from_ptr(path.cast()) })
}

/// What `path` is, links followed; `None` when it cannot be read.
pub fn fileinfo(path: &CStr) -> Option<Stat> {
    fs::stat(path).ok()
}

/// What `path` is, a link standing for itself; `None` when it cannot be read.
pub fn fileinfo_link(path: &CStr) -> Option<Stat> {
    fs::lstat(path).ok()
}

/// The block size of the file system `fd` is on; 0 when it cannot be read.
pub(crate) fn block_size(fd: i32) -> u64 {
    fs::fstat(fd).map_or(0, |stat| stat.block_size)
}

/// The mode of `path`, or a negative libuv code.
pub fn os_getperm(path: &CStr) -> i32 {
    fs::stat(path).map_or_else(|error| error.0, |stat| stat.mode as i32)
}

pub unsafe extern "C" fn reovim_os_path_exists(path: *const u8) -> bool {
    // SAFETY: Caller passes null or a valid NUL-terminated `path`.
    unsafe { path_arg(path) }.is_some_and(|path| fileinfo(path).is_some())
}

pub fn has_nonempty_file(path: &CStr) -> bool {
    fileinfo(path).is_some_and(|stat| stat.size != 0)
}

pub unsafe extern "C" fn reovim_os_isdir(path: *const u8) -> bool {
    // SAFETY: Caller passes null or a valid NUL-terminated `path`.
    unsafe { path_arg(path) }.is_some_and(|path| fileinfo(path).is_some_and(|stat| stat.is_dir()))
}

/// Whether both `path` and what it links to belong to this user.
#[cfg(unix)]
fn file_owned(path: &CStr) -> bool {
    // SAFETY: `getuid()` has no preconditions.
    let uid = u64::from(unsafe { getuid() });
    [fileinfo(path), fileinfo_link(path)]
        .iter()
        .all(|stat| stat.as_ref().is_some_and(|stat| stat.uid == uid))
}
#[cfg(not(unix))]
fn file_owned(_path: &CStr) -> bool {
    true
}

pub fn file_is_readable(path: &CStr) -> bool {
    fs::access(path, reovim_fs_modes.read_mode).is_ok()
}
pub fn file_is_writable(path: &CStr) -> bool {
    fs::access(path, reovim_fs_modes.write_mode).is_ok()
}

pub use reovim_os_isdir as os_isdir;
pub use reovim_os_path_exists as os_path_exists;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_helpers_decode_id_dir_and_mtime() {
        let mut st = Stat {
            device: 7,
            inode: 42,
            mode: 0o040755,
            ..Stat::default()
        };
        st.times[1] = [1_700_000_000, 123_456];
        assert!(st.is_dir());
        assert_eq!(st.modified_time(), (1_700_000_000, 123_456));
        assert_eq!(
            st.id(),
            FileId {
                inode: 42,
                device: 7
            }
        );

        let reg = Stat {
            mode: 0o100644,
            ..Stat::default()
        };
        assert!(!reg.is_dir());
    }
}
