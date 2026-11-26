//! Native filesystem request layout and result access for Lua luv.

use crate::ffi::libuv as ffi;
use core::{ffi::c_void, mem::MaybeUninit};

pub(crate) use ffi::{
    LuaFsCallback as Callback, fs_access_unwind as access, fs_chmod_unwind as chmod,
    fs_chown_unwind as chown, fs_close_unwind as close, fs_closedir_unwind as closedir,
    fs_copyfile_unwind as copyfile, fs_fchmod_unwind as fchmod, fs_fchown_unwind as fchown,
    fs_fdatasync_unwind as fdatasync, fs_fstat_unwind as fstat, fs_fsync_unwind as fsync,
    fs_ftruncate_unwind as ftruncate, fs_futime_unwind as futime, fs_lchown_unwind as lchown,
    fs_link_unwind as link, fs_lstat_unwind as lstat, fs_lutime_unwind as lutime,
    fs_mkdir_unwind as mkdir, fs_mkdtemp_unwind as mkdtemp, fs_mkstemp_unwind as mkstemp,
    fs_open_unwind as open, fs_opendir_unwind as opendir, fs_read_unwind as read,
    fs_readlink_unwind as readlink, fs_realpath_unwind as realpath, fs_rename_unwind as rename,
    fs_rmdir_unwind as rmdir, fs_scandir_unwind as scandir, fs_sendfile_unwind as sendfile,
    fs_stat_unwind as stat, fs_statfs_unwind as statfs, fs_symlink_unwind as symlink,
    fs_unlink_unwind as unlink, fs_utime_unwind as utime, fs_write_unwind as write,
};
use ffi::{fs_readdir_unwind as submit_readdir, uv_fs_get_type};
pub(crate) use ffi::{
    uv_fs_get_path as path, uv_fs_get_ptr as output, uv_fs_get_result as result,
    uv_fs_get_statbuf as statbuf, uv_fs_req_cleanup as cleanup, uv_req_get_type as req_kind,
};

pub(crate) mod kind {
    pub(crate) const OPEN: i32 = 1;
    pub(crate) const CLOSE: i32 = 2;
    pub(crate) const READ: i32 = 3;
    pub(crate) const WRITE: i32 = 4;
    pub(crate) const SENDFILE: i32 = 5;
    pub(crate) const STAT: i32 = 6;
    pub(crate) const LSTAT: i32 = 7;
    pub(crate) const FSTAT: i32 = 8;
    pub(crate) const FTRUNCATE: i32 = 9;
    pub(crate) const UTIME: i32 = 10;
    pub(crate) const FUTIME: i32 = 11;
    pub(crate) const ACCESS: i32 = 12;
    pub(crate) const CHMOD: i32 = 13;
    pub(crate) const FCHMOD: i32 = 14;
    pub(crate) const FSYNC: i32 = 15;
    pub(crate) const FDATASYNC: i32 = 16;
    pub(crate) const UNLINK: i32 = 17;
    pub(crate) const RMDIR: i32 = 18;
    pub(crate) const MKDIR: i32 = 19;
    pub(crate) const MKDTEMP: i32 = 20;
    pub(crate) const RENAME: i32 = 21;
    pub(crate) const SCANDIR: i32 = 22;
    pub(crate) const LINK: i32 = 23;
    pub(crate) const SYMLINK: i32 = 24;
    pub(crate) const READLINK: i32 = 25;
    pub(crate) const CHOWN: i32 = 26;
    pub(crate) const FCHOWN: i32 = 27;
    pub(crate) const REALPATH: i32 = 28;
    pub(crate) const COPYFILE: i32 = 29;
    pub(crate) const LCHOWN: i32 = 30;
    pub(crate) const OPENDIR: i32 = 31;
    pub(crate) const READDIR: i32 = 32;
    pub(crate) const CLOSEDIR: i32 = 33;
    pub(crate) const STATFS: i32 = 34;
    pub(crate) const MKSTEMP: i32 = 35;
    pub(crate) const LUTIME: i32 = 36;
}

pub(crate) unsafe fn kind(req: *mut c_void) -> i32 {
    // SAFETY: req is a submitted uv_fs_t.
    unsafe { uv_fs_get_type(req) }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Dirent {
    pub(crate) name: *const u8,
    pub(crate) kind: i32,
}

#[repr(C)]
struct DirectoryPrefix {
    entries: *mut Dirent,
    count: usize,
}

pub(crate) const DIRENT_SIZE: usize = size_of::<Dirent>();

pub(crate) unsafe fn directory_entries(dir: *mut c_void, entries: *mut c_void, count: usize) {
    // SAFETY: this matches the public prefix of uv_dir_t. Lua roots count writable dirents.
    unsafe {
        dir.cast::<DirectoryPrefix>().write(DirectoryPrefix {
            entries: entries.cast(),
            count,
        });
    }
}

pub(crate) unsafe fn directory_entry(dir: *mut c_void, index: usize) -> Dirent {
    // SAFETY: the caller only reads entries reported initialized by successful uv_fs_readdir,
    // before request cleanup frees the entry names.
    unsafe { (*dir.cast::<DirectoryPrefix>()).entries.add(index).read() }
}

pub(crate) unsafe fn readdir(
    loop_: *mut c_void,
    req: *mut c_void,
    dir: *mut c_void,
    cb: Callback,
) -> i32 {
    // SAFETY: caller keeps the directory and its entry array live until request completion.
    unsafe { submit_readdir(loop_, req, dir, cb) }
}

pub(crate) unsafe fn scandir_next(req: *mut c_void) -> Result<Option<Dirent>, i32> {
    let mut entry = MaybeUninit::<Dirent>::uninit();
    // SAFETY: req is a live uv_fs_t. The stack slot meets uv_dirent_t's size and alignment.
    let result = unsafe { ffi::uv_fs_scandir_next(req, entry.as_mut_ptr().cast()) };
    match result {
        super::UV_EOF => Ok(None),
        ..0 => Err(result),
        // SAFETY: libuv populated both public dirent fields on success.
        _ => Ok(Some(unsafe { entry.assume_init() })),
    }
}

pub(crate) unsafe fn close_directory(loop_: *mut c_void, dir: *mut c_void) {
    // SAFETY: with_request supplies properly aligned storage and cleans it after the synchronous
    // operation. The caller owns the open directory and transfers ownership back to libuv.
    unsafe {
        super::with_request(|req| closedir(loop_, req, dir, None));
    }
}

pub(crate) unsafe fn statfs_fields(req: *mut c_void) -> [u64; 8] {
    // SAFETY: successful uv_fs_statfs stores a uv_statfs_t pointer in req. Its public prefix
    // contains eight uint64_t fields in this order in the pinned libuv.
    unsafe { output(req).cast::<[u64; 8]>().read() }
}
