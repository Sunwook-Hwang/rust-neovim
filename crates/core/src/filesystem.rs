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

use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    fs,
};
use core::ffi::{CStr, c_long};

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

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileId {
    inode: u64,
    device: u64,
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
enum Query {
    Path(*const u8),
    Link(*const u8),
    Fd(i32),
}

unsafe fn metadata(query: Query) -> UvResult<Stat> {
    match query {
        Query::Path(path) | Query::Link(path) if path.is_null() => {
            Err(UvError(reovim_fs_modes.invalid))
        }
        // SAFETY: The FileInfo ABI passes NUL-terminated paths when non-null.
        Query::Path(path) => fs::stat(unsafe { CStr::from_ptr(path.cast()) }),
        // SAFETY: The FileInfo ABI passes NUL-terminated paths when non-null.
        Query::Link(path) => fs::lstat(unsafe { CStr::from_ptr(path.cast()) }),
        Query::Fd(fd) => fs::fstat(fd),
    }
}

unsafe fn fileinfo(query: Query, out: *mut Stat) -> bool {
    // SAFETY: Caller passes valid `Query` path (or null) and writable `out` `Stat` pointer.
    unsafe {
        let stat = metadata(query);
        let found = stat.is_ok();
        out.write(stat.unwrap_or_default());
        found
    }
}

pub unsafe extern "C" fn reovim_os_fileinfo(path: *const u8, out: *mut Stat) -> bool {
    // SAFETY: Caller passes null or NUL-terminated `path` and writable `out`.
    unsafe { fileinfo(Query::Path(path), out) }
}
pub unsafe extern "C" fn reovim_os_fileinfo_link(path: *const u8, out: *mut Stat) -> bool {
    // SAFETY: Caller passes null or NUL-terminated `path` and writable `out`.
    unsafe { fileinfo(Query::Link(path), out) }
}
pub unsafe extern "C" fn reovim_os_fileinfo_fd(fd: i32, out: *mut Stat) -> bool {
    // SAFETY: Caller passes writable `out` `Stat` pointer.
    unsafe { fileinfo(Query::Fd(fd), out) }
}

pub(crate) unsafe extern "C" fn reovim_os_fileinfo_id_equal(
    a: *const Stat,
    b: *const Stat,
) -> bool {
    // SAFETY: Caller passes valid readable `Stat` pointers `a` and `b`.
    unsafe { (*a).id() == (*b).id() }
}
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_inode(info: *const Stat) -> u64 {
    // SAFETY: Caller passes a valid readable `Stat` pointer.
    unsafe { (*info).inode }
}
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_size(info: *const Stat) -> u64 {
    // SAFETY: Caller passes a valid readable `Stat` pointer.
    unsafe { (*info).size }
}
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_hardlinks(info: *const Stat) -> u64 {
    // SAFETY: Caller passes a valid readable `Stat` pointer.
    unsafe { (*info).links }
}
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_blocksize(info: *const Stat) -> u64 {
    // SAFETY: Caller passes a valid readable `Stat` pointer.
    unsafe { (*info).block_size }
}

pub(crate) unsafe extern "C" fn reovim_os_fileid(path: *const u8, id: *mut FileId) -> bool {
    // SAFETY: Caller passes null or NUL-terminated `path` and writable `id`.
    unsafe {
        if let Ok(info) = metadata(Query::Path(path)) {
            id.write(info.id());
            true
        } else {
            false
        }
    }
}

pub unsafe extern "C" fn reovim_os_getperm(path: *const u8) -> i32 {
    // SAFETY: Caller passes null or a valid NUL-terminated `path`.
    unsafe { metadata(Query::Path(path)).map_or_else(|error| error.0, |s| s.mode as i32) }
}
pub unsafe extern "C" fn reovim_os_path_exists(path: *const u8) -> bool {
    // SAFETY: Caller passes null or a valid NUL-terminated `path`.
    unsafe { metadata(Query::Path(path)).is_ok() }
}

pub unsafe fn has_nonempty_file(path: *const u8) -> bool {
    // SAFETY: Caller passes null or a valid NUL-terminated `path`.
    unsafe { metadata(Query::Path(path)).is_ok_and(|stat| stat.size != 0) }
}

pub unsafe extern "C" fn reovim_os_isdir(path: *const u8) -> bool {
    // SAFETY: Caller passes null or a valid NUL-terminated `path`.
    unsafe { metadata(Query::Path(path)).is_ok_and(|s| s.is_dir()) }
}
unsafe extern "C" fn reovim_os_file_owned(_path: *const u8) -> bool {
    #[cfg(unix)]
    // SAFETY: Caller passes null or a valid NUL-terminated `_path`; `getuid()` has no preconditions.
    unsafe {
        let uid = u64::from(getuid());
        let file = metadata(Query::Path(_path));
        let link = metadata(Query::Link(_path));
        file.is_ok_and(|f| f.uid == uid) && link.is_ok_and(|f| f.uid == uid)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

unsafe fn accessible(path: *const u8, mode: i32) -> bool {
    // SAFETY: the editor passes a NUL-terminated path.
    fs::access(unsafe { CStr::from_ptr(path.cast()) }, mode).is_ok()
}

pub unsafe extern "C" fn reovim_os_file_is_readable(path: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `path`.
    unsafe { accessible(path, reovim_fs_modes.read_mode) }
}
pub unsafe extern "C" fn reovim_os_file_is_writable(path: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `path`.
    unsafe {
        if !accessible(path, reovim_fs_modes.write_mode) {
            0
        } else if reovim_os_isdir(path) {
            2
        } else {
            1
        }
    }
}

pub use reovim_os_getperm as os_getperm;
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
