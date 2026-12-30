//! The types of filesystem requests for Lua luv.

pub mod kind {
    pub const OPEN: i32 = 1;
    pub const CLOSE: i32 = 2;
    pub const READ: i32 = 3;
    pub const WRITE: i32 = 4;
    pub const SENDFILE: i32 = 5;
    pub const STAT: i32 = 6;
    pub const LSTAT: i32 = 7;
    pub const FSTAT: i32 = 8;
    pub const FTRUNCATE: i32 = 9;
    pub const UTIME: i32 = 10;
    pub const FUTIME: i32 = 11;
    pub const ACCESS: i32 = 12;
    pub const CHMOD: i32 = 13;
    pub const FCHMOD: i32 = 14;
    pub const FSYNC: i32 = 15;
    pub const FDATASYNC: i32 = 16;
    pub const UNLINK: i32 = 17;
    pub const RMDIR: i32 = 18;
    pub const MKDIR: i32 = 19;
    pub const MKDTEMP: i32 = 20;
    pub const RENAME: i32 = 21;
    pub const SCANDIR: i32 = 22;
    pub const LINK: i32 = 23;
    pub const SYMLINK: i32 = 24;
    pub const READLINK: i32 = 25;
    pub const CHOWN: i32 = 26;
    pub const FCHOWN: i32 = 27;
    pub const REALPATH: i32 = 28;
    pub const COPYFILE: i32 = 29;
    pub const LCHOWN: i32 = 30;
    pub const OPENDIR: i32 = 31;
    pub const READDIR: i32 = 32;
    pub const CLOSEDIR: i32 = 33;
    pub const STATFS: i32 = 34;
    pub const MKSTEMP: i32 = 35;
    pub const LUTIME: i32 = 36;
}
