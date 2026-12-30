//! Shared Lua stat representation for filesystem requests and poll notifications.

use super::LuvStack;
use crate::filesystem::Stat;

/// Push the luv stat table for a native filesystem snapshot.
#[inline(never)]
pub(super) fn push_stat(s: LuvStack, stat: &Stat) {
    s.create_table(0, 23);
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
        s.set_int_field(name, number as isize);
    }

    for (name, [sec, nsec]) in [c"atime", c"mtime", c"ctime", c"birthtime"]
        .into_iter()
        .zip(stat.times)
    {
        s.create_table(0, 2);
        s.set_int_field(c"sec", sec as isize);
        s.set_int_field(c"nsec", nsec as isize);
        s.set_field(-2, name);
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
    s.push_cstr(file_type);
    s.set_field(-2, c"type");
}
