//! Key lookup in normal.c's immutable nv_cmds table.
use core::ffi::c_void;

#[repr(C)]
pub struct NormalCommand {
    key: i32,
    pub(super) handler: unsafe fn(*mut c_void),
    pub(super) flags: u16,
    pub(super) argument: i16,
}

/// Initialize the sorted lookup index for `commands` and return `max_linear`.
pub fn init_normal_cmds(commands: &[NormalCommand], index: &mut [i16]) -> i32 {
    debug_assert_eq!(commands.len(), index.len());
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

/// Look up `key` in the sorted `index` over `commands`, returning its row or `-1`.
pub fn find_command(key: i32, commands: &[NormalCommand], index: &[i16], max_linear: i32) -> i32 {
    if key >= 0x100 {
        return -1;
    }
    let key = key.unsigned_abs();
    let linear = (max_linear + 1) as usize;
    if (key as usize) < linear {
        return i32::from(index[key as usize]);
    }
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
        unsafe fn handler(_: *mut c_void) {}
        let commands = [-1024, 1, 0, 126, -3].map(|key| NormalCommand {
            key,
            handler,
            flags: 0,
            argument: 0,
        });
        let mut index = [0; 5];
        let max = init_normal_cmds(&commands, &mut index);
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
            let row = find_command(key, &commands, &index, max);
            assert_eq!(row, expected, "key {key}");
        }
    }
}
