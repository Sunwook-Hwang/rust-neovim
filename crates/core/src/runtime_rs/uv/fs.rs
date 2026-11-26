//! Filesystem operations on native C path bytes.

pub(crate) use super::backend::libuv::{
    access, chmod, chown, close, closedir, copyfile, fchown, fstat, fsync, lstat, mkdir, mkdtemp,
    open, realpath, rename, rmdir, scandir, scandir_next, stat, unlink, utime,
};

pub(crate) use super::backend::libuv::fs_extra::{
    DirEntry, access_async, chmod_async, copyfile_async, fchmod, link, lstat_async, mkdir_async,
    open_async, read, read_async, readlink, readlink_async, rmdir_async, scan, scandir_async,
    stat_async, symlink, symlink_async, unlink_async, write,
};

pub(crate) fn open_flags(flags: &str) -> Option<i32> {
    crate::filesystem::descriptors::script_open_flags(flags)
}
