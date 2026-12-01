//! Shared Lua stat representation for filesystem requests and poll notifications.

use crate::{ffi::luajit as lua, filesystem::Stat, lua::converter::State};

/// Push the luv stat table for a native filesystem snapshot.
///
/// # Safety
/// `l` is live and the caller permits Lua to unwind.
#[inline(never)]
pub(super) unsafe fn push_stat(l: *mut State, stat: &Stat) {
    // SAFETY: The caller supplies a live Lua stack; each field uses a static key
    // and does not retain the borrowed snapshot.
    unsafe {
        lua::lua_createtable(l, 0, 23);
        for (name, number) in [
            (c"dev", stat.device),
            (c"mode", stat.mode),
            (c"nlink", stat.links),
            (c"uid", stat.uid),
            (c"gid", stat.gid),
            (c"rdev", stat.special_device),
            (c"ino", stat.inode),
            (c"size", stat.size),
            (c"blksize", stat.block_size),
            (c"blocks", stat.blocks),
            (c"flags", stat.flags),
            (c"gen", stat.generation),
        ] {
            lua::lua_pushinteger(l, number as isize);
            lua::lua_setfield(l, -2, name.as_ptr().cast());
        }

        for (name, [sec, nsec]) in [c"atime", c"mtime", c"ctime", c"birthtime"]
            .into_iter()
            .zip(stat.times)
        {
            lua::lua_createtable(l, 0, 2);
            lua::lua_pushinteger(l, sec as isize);
            lua::lua_setfield(l, -2, c"sec".as_ptr().cast());
            lua::lua_pushinteger(l, nsec as isize);
            lua::lua_setfield(l, -2, c"nsec".as_ptr().cast());
            lua::lua_setfield(l, -2, name.as_ptr().cast());
        }

        let file_type = match stat.mode & 0o170000 {
            0o100000 => c"file",
            0o040000 => c"directory",
            0o120000 => c"link",
            0o010000 => c"fifo",
            #[cfg(unix)]
            0o140000 => c"socket",
            0o020000 => c"char",
            #[cfg(unix)]
            0o060000 => c"block",
            _ => return,
        };
        lua::lua_pushstring(l, file_type.as_ptr().cast());
        lua::lua_setfield(l, -2, c"type".as_ptr().cast());
    }
}
