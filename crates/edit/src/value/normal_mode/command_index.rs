//! Key lookup in normal.c's immutable nv_cmds table.
use core::{ffi::c_void, slice};

#[repr(C)]
pub struct NormalCommand {
    key: i32,
    pub(super) handler: unsafe extern "C-unwind" fn(*mut c_void),
    pub(super) flags: u16,
    pub(super) argument: i16,
}

/// # Safety
/// `commands` and `index` are disjoint arrays of `count` entries from normal.c.
/// The caller guarantees that every table offset fits in an i16.
pub unsafe extern "C" fn reovim_init_normal_cmds(
    commands: *const NormalCommand,
    index: *mut i16,
    count: usize,
) -> i32 {
    let commands = unsafe { slice::from_raw_parts(commands, count) };
    let index = unsafe { slice::from_raw_parts_mut(index, count) };
    for (row, entry) in index.iter_mut().enumerate() {
        *entry = row as i16;
    }
    // One-time startup sort over the static normal-mode table (~150 entries); insertion sort
    // avoids monomorphizing `core::slice::sort` (~8 KiB) for this cold init path.
    for i in 1..index.len() {
        let row = index[i];
        let key = commands[row as usize].key.unsigned_abs();
        let mut j = i;
        while j > 0 && commands[index[j - 1] as usize].key.unsigned_abs() > key {
            index[j] = index[j - 1];
            j -= 1;
        }
        index[j] = row;
    }
    let linear = index
        .iter()
        .enumerate()
        .take_while(|&(key, &row)| commands[row as usize].key == key as i32)
        .count();
    linear as i32 - 1
}

/// # Safety
/// The two tables, their size, and `max_linear` must match the most recent
/// initialization by `reovim_init_normal_cmds`.
pub unsafe extern "C" fn reovim_find_command(
    key: i32,
    commands: *const NormalCommand,
    index: *const i16,
    count: usize,
    max_linear: i32,
) -> i32 {
    if key >= 0x100 {
        return -1;
    }
    let key = key.unsigned_abs();
    let index = unsafe { slice::from_raw_parts(index, count) };
    let linear = (max_linear + 1) as usize;
    if (key as usize) < linear {
        return i32::from(index[key as usize]);
    }
    let commands = unsafe { slice::from_raw_parts(commands, count) };
    let sparse = &index[linear..];
    sparse
        .binary_search_by_key(&key, |&row| commands[row as usize].key.unsigned_abs())
        .map_or(-1, |at| i32::from(sparse[at]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_returns_original_rows_across_the_linear_boundary() {
        unsafe extern "C-unwind" fn handler(_: *mut c_void) {}
        let commands = [-1024, 1, 0, 126, -3].map(|key| NormalCommand {
            key,
            handler,
            flags: 0,
            argument: 0,
        });
        let count = commands.len();
        let mut index = [0; 5];
        let max = unsafe { reovim_init_normal_cmds(commands.as_ptr(), index.as_mut_ptr(), count) };
        assert_eq!(max, 1);
        for (key, expected) in [
            (0, 2),
            (1, 1),
            (-1, 1),
            (2, -1),
            (-3, 4),
            (3, 4),
            (126, 3),
            (-1024, 0),
            (1024, -1),
            (i32::MIN, -1),
        ] {
            let row =
                unsafe { reovim_find_command(key, commands.as_ptr(), index.as_ptr(), count, max) };
            assert_eq!(row, expected, "key {key}");
        }
    }
}
