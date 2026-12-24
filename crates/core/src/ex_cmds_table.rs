//! The generated Ex command table (`ex_cmds_defs.rs`) and its entry type. It stays in
//! reovim-state with the other generated tables; reovim-command reads it, and its `handlers`
//! module says which function a [`Handler`] is.

use core::ffi::CStr;

pub struct Definition {
    pub name: &'static CStr,
    pub handler: Handler,
    pub preview: Option<Preview>,
    pub flags: u32,
    pub address: i32,
}

include!(concat!(env!("OUT_DIR"), "/ex_cmds_defs.rs"));

/// The first eight bytes of a command name as one number, with zeros behind a shorter name.
const fn name_key(name: &[u8]) -> u64 {
    let mut key = [0; 8];
    let mut i = 0;
    while i < name.len() && i < key.len() {
        key[i] = name[i];
        i += 1;
    }
    u64::from_le_bytes(key)
}

/// [`name_key`] of every command. The table is searched for each command line that is executed.
static NAME_KEYS: [u64; CMDNAMES.len()] = {
    let mut keys = [0; CMDNAMES.len()];
    let mut i = 0;
    while i < keys.len() {
        keys[i] = name_key(CMDNAMES[i].name.to_bytes());
        i += 1;
    }
    keys
};

/// The first command from `from` on whose name starts with `word`.
pub fn first_with_prefix(from: usize, word: &[u8]) -> Option<usize> {
    let key = name_key(word);
    let mask = u64::MAX
        .checked_shr(64 - 8 * word.len().min(8) as u32)
        .unwrap_or(0);
    let matches = |index: &usize| {
        NAME_KEYS[*index] & mask == key
            && (word.len() <= 8 || CMDNAMES[*index].name.to_bytes().starts_with(word))
    };
    (from..CMDNAMES.len()).find(matches)
}

#[cfg(test)]
mod tests {
    use super::{CMDNAMES, first_with_prefix};

    #[test]
    fn first_with_prefix_answers_like_a_search_of_the_names() {
        let names = || CMDNAMES.iter().map(|command| command.name.to_bytes());
        let words = names().flat_map(|name| (0..=name.len()).map(move |end| &name[..end]));
        let others: [&[u8]; 4] = [b"xyzzy", b"highlightx", b"noautocmdd", b"zz"];
        for word in words.chain(others) {
            for from in [0, 40, CMDNAMES.len() - 1] {
                let slow = names().skip(from).position(|name| name.starts_with(word));
                assert_eq!(
                    first_with_prefix(from, word),
                    slow.map(|at| at + from),
                    "{word:?}"
                );
            }
        }
    }
}
