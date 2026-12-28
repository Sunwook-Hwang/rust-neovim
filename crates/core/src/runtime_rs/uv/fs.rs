//! Filesystem operations on native C path bytes.

pub use super::backend::libuv::{
    access, chmod, chown, close, copyfile, each_entry, fchown, fstat, fsync, lstat, mkdir, mkdtemp,
    open, realpath, rename, rmdir, stat, unlink, utime,
};

pub use super::backend::libuv::fs_extra::{write, write_all};

pub fn open_flags(flags: &str) -> Option<i32> {
    // UV_FS_O_SYNC uses each target's O_SYNC, or FILE_FLAG_WRITE_THROUGH on Windows.
    #[cfg(windows)]
    const SYNC: i32 = 0x0800_0000;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const SYNC: i32 = if cfg!(any(target_arch = "sparc", target_arch = "sparc64")) {
        0x0080_2000
    } else if cfg!(any(target_arch = "mips", target_arch = "mips64")) {
        0x0000_4010
    } else {
        0x0010_1000
    };
    #[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
    const SYNC: i32 = 0x0080;

    let (base, extra) = match flags {
        "r" | "r+" | "w" | "w+" | "wx" | "xw" | "xw+" | "a" | "a+" | "ax" | "xa" | "xa+" => {
            (flags, 0)
        }
        "wx+" => ("xw+", 0),
        "ax+" => ("xa+", 0),
        "rs" | "sr" => ("r", SYNC),
        "rs+" | "sr+" => ("r+", SYNC),
        _ => return None,
    };
    let bits = crate::filesystem::descriptors::script_open_flags(base)? | extra;
    // Libuv opens Windows files in binary mode without the CRT's _O_BINARY flag.
    #[cfg(windows)]
    let bits = bits & !0x8000;
    Some(bits)
}
