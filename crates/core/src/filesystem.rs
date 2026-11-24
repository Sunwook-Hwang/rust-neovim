//! Synchronous libuv filesystem requests and the editor's FileInfo/FileID API.
pub(crate) mod attributes;
pub(crate) mod buffered;
pub(crate) mod descriptors;
mod directory;
#[cfg(unix)]
pub(crate) use descriptors::reovim_os_set_cloexec;
#[cfg(windows)]
pub(crate) use descriptors::translate_sys_error;
pub(crate) use descriptors::{reovim_fileio_read_eintr, reovim_os_fopen, reovim_os_open};
pub(crate) mod executable;
#[cfg(unix)]
pub(crate) use executable::chdir;
pub(crate) use executable::reovim_os_can_exe;
pub(crate) mod operations;
pub(crate) mod tempdir;
mod transfer;
#[cfg(windows)]
mod windows_links;

use core::{
    ffi::{c_long, c_void},
    mem::MaybeUninit,
    ptr,
};

#[repr(C, align(16))]
struct Request([MaybeUninit<u8>; 1024]);

// The caller initializes the request with one synchronous libuv filesystem call and
// copies any result it needs before returning. fs.c checks the storage against uv_fs_t.
unsafe fn with_request<T>(f: impl FnOnce(*mut c_void) -> T) -> T {
    unsafe {
        let mut storage = MaybeUninit::<Request>::uninit();
        let req = storage.as_mut_ptr().cast();
        let output = f(req);
        uv_fs_req_cleanup(req);
        output
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub(crate) struct Stat {
    device: u64,
    pub(crate) mode: u64,
    links: u64,
    uid: u64,
    pub(crate) gid: u64,
    special_device: u64,
    inode: u64,
    pub(crate) size: u64,
    block_size: u64,
    blocks: u64,
    flags: u64,
    generation: u64,
    times: [[c_long; 2]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, PartialEq, Eq)]
pub(crate) struct FileId {
    inode: u64,
    device: u64,
}

impl Stat {
    // libuv's uv_timespec_t uses C long, which is 32 bits on Windows.
    #[allow(clippy::unnecessary_cast)]
    pub(crate) fn modified_time(&self) -> (i64, i64) {
        (self.times[1][0] as i64, self.times[1][1] as i64)
    }

    fn id(&self) -> FileId {
        FileId {
            inode: self.inode,
            device: self.device,
        }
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

type Callback = Option<unsafe extern "C" fn(*mut c_void)>;

unsafe extern "C" {
    fn uv_fs_stat(loop_: *mut c_void, req: *mut c_void, path: *const u8, callback: Callback)
    -> i32;
    fn uv_fs_lstat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: Callback,
    ) -> i32;
    fn uv_fs_fstat(loop_: *mut c_void, req: *mut c_void, fd: i32, callback: Callback) -> i32;
    fn uv_fs_access(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        callback: Callback,
    ) -> i32;
    fn uv_fs_get_statbuf(req: *mut c_void) -> *mut Stat;
    fn uv_fs_req_cleanup(req: *mut c_void);
    #[cfg(unix)]
    fn getuid() -> u32;
}

enum Query {
    Path(*const u8),
    Link(*const u8),
    Fd(i32),
}

unsafe fn metadata(query: Query) -> Result<Stat, i32> {
    unsafe {
        if matches!(query, Query::Path(p) | Query::Link(p) if p.is_null()) {
            return Err(reovim_fs_modes.invalid);
        }
        with_request(|req| {
            let status = match query {
                Query::Path(p) => uv_fs_stat(ptr::null_mut(), req, p, None),
                Query::Link(p) => uv_fs_lstat(ptr::null_mut(), req, p, None),
                Query::Fd(fd) => uv_fs_fstat(ptr::null_mut(), req, fd, None),
            };
            if status == 0 {
                Ok(uv_fs_get_statbuf(req).read())
            } else {
                Err(status)
            }
        })
    }
}

unsafe fn fileinfo(query: Query, out: *mut Stat) -> bool {
    unsafe {
        let stat = metadata(query);
        let found = stat.is_ok();
        out.write(stat.unwrap_or_default());
        found
    }
}

#[unsafe(export_name = "os_fileinfo")]
pub(crate) unsafe extern "C" fn reovim_os_fileinfo(path: *const u8, out: *mut Stat) -> bool {
    unsafe { fileinfo(Query::Path(path), out) }
}
#[unsafe(export_name = "os_fileinfo_link")]
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_link(path: *const u8, out: *mut Stat) -> bool {
    unsafe { fileinfo(Query::Link(path), out) }
}
#[unsafe(export_name = "os_fileinfo_fd")]
unsafe extern "C" fn reovim_os_fileinfo_fd(fd: i32, out: *mut Stat) -> bool {
    unsafe { fileinfo(Query::Fd(fd), out) }
}

#[unsafe(export_name = "os_fileinfo_id_equal")]
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_id_equal(
    a: *const Stat,
    b: *const Stat,
) -> bool {
    unsafe { (*a).id() == (*b).id() }
}
#[unsafe(export_name = "os_fileinfo_id")]
unsafe extern "C" fn reovim_os_fileinfo_id(info: *const Stat, id: *mut FileId) {
    unsafe { id.write((*info).id()) }
}
#[unsafe(export_name = "os_fileinfo_inode")]
unsafe extern "C" fn reovim_os_fileinfo_inode(info: *const Stat) -> u64 {
    unsafe { (*info).inode }
}
#[unsafe(export_name = "os_fileinfo_size")]
unsafe extern "C" fn reovim_os_fileinfo_size(info: *const Stat) -> u64 {
    unsafe { (*info).size }
}
#[unsafe(export_name = "os_fileinfo_hardlinks")]
pub(crate) unsafe extern "C" fn reovim_os_fileinfo_hardlinks(info: *const Stat) -> u64 {
    unsafe { (*info).links }
}
#[unsafe(export_name = "os_fileinfo_blocksize")]
unsafe extern "C" fn reovim_os_fileinfo_blocksize(info: *const Stat) -> u64 {
    unsafe { (*info).block_size }
}

#[unsafe(export_name = "os_fileid")]
pub(crate) unsafe extern "C" fn reovim_os_fileid(path: *const u8, id: *mut FileId) -> bool {
    unsafe {
        if let Ok(info) = metadata(Query::Path(path)) {
            id.write(info.id());
            true
        } else {
            false
        }
    }
}
#[unsafe(export_name = "os_fileid_equal")]
unsafe extern "C" fn reovim_os_fileid_equal(a: *const FileId, b: *const FileId) -> bool {
    unsafe { *a == *b }
}
#[unsafe(export_name = "os_fileid_equal_fileinfo")]
unsafe extern "C" fn reovim_os_fileid_equal_fileinfo(id: *const FileId, info: *const Stat) -> bool {
    unsafe { *id == (*info).id() }
}

#[unsafe(export_name = "os_getperm")]
pub(crate) unsafe extern "C" fn reovim_os_getperm(path: *const u8) -> i32 {
    unsafe { metadata(Query::Path(path)).map_or_else(|code| code, |s| s.mode as i32) }
}
#[unsafe(export_name = "os_path_exists")]
pub(crate) unsafe extern "C" fn reovim_os_path_exists(path: *const u8) -> bool {
    unsafe { metadata(Query::Path(path)).is_ok() }
}

pub(crate) unsafe fn has_nonempty_file(path: *const u8) -> bool {
    unsafe { metadata(Query::Path(path)).is_ok_and(|stat| stat.size != 0) }
}

#[unsafe(export_name = "os_isdir")]
pub(crate) unsafe extern "C" fn reovim_os_isdir(path: *const u8) -> bool {
    unsafe {
        metadata(Query::Path(path))
            .is_ok_and(|s| s.mode & reovim_fs_modes.type_mask == reovim_fs_modes.directory)
    }
}
#[unsafe(export_name = "os_isrealdir")]
unsafe extern "C" fn reovim_os_isrealdir(path: *const u8) -> bool {
    unsafe {
        metadata(Query::Link(path))
            .is_ok_and(|s| s.mode & reovim_fs_modes.type_mask == reovim_fs_modes.directory)
    }
}
#[unsafe(export_name = "os_file_owned")]
unsafe extern "C" fn reovim_os_file_owned(_path: *const u8) -> bool {
    #[cfg(unix)]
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
    unsafe { with_request(|req| uv_fs_access(ptr::null_mut(), req, path, mode, None)) == 0 }
}

#[unsafe(export_name = "os_file_is_readable")]
pub(crate) unsafe extern "C" fn reovim_os_file_is_readable(path: *const u8) -> bool {
    unsafe { accessible(path, reovim_fs_modes.read_mode) }
}
#[unsafe(export_name = "os_file_is_writable")]
pub(crate) unsafe extern "C" fn reovim_os_file_is_writable(path: *const u8) -> i32 {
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

pub(crate) unsafe fn os_getperm(path: *const u8) -> i32 {
    unsafe { reovim_os_getperm(path) }
}

pub(crate) unsafe fn os_isdir(path: *const u8) -> bool {
    unsafe { reovim_os_isdir(path) }
}

pub(crate) unsafe fn os_path_exists(path: *const u8) -> bool {
    unsafe { reovim_os_path_exists(path) }
}
