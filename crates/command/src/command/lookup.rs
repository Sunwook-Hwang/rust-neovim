//! Built-in and user-command lookup retains Native table ordering and abbreviations.
use super::arguments::reovim_cmd_one_letter;
use crate::completion::{
    registry::{reovim_expand_user_command_name, reovim_get_user_command_name},
    user_context::reovim_find_ucmd,
};
pub use crate::ex_cmds_table::Definition;
use crate::ex_cmds_table::Handler;
use core::ffi::CStr;
use reovim_base::{ex_scan::skip_ex_range, expand::UserCommandMatch};
use reovim_features::ex_command::ExCommand;
pub struct Modifier {
    pub name: &'static CStr,
    pub minimum: i32,
    pub count: i32,
}

#[inline(always)]
pub fn commands() -> &'static [Definition] {
    &super::ex_docmd_retired::CMDNAMES
}
#[inline(always)]
pub(crate) fn count() -> i32 {
    super::ex_docmd_retired::CMD_SIZE
}
#[inline(always)]
pub(crate) fn generated_count() -> i32 {
    super::ex_docmd_retired::COMMAND_COUNT
}
#[inline(always)]
pub(crate) fn modifiers() -> &'static [Modifier] {
    &super::ex_docmd_retired::cmdmods.0
}
#[inline(always)]
pub(crate) fn ids() -> &'static [i32] {
    &super::ex_docmd_retired::reovim_ex_lookup_ids
}
/// Match `a` and `b` up to `n` bytes (stopping at NUL if either C string is shorter).
pub(crate) fn matches_c_prefix(a: &[u8], b: &[u8], n: usize) -> bool {
    if n == 0 {
        return true;
    }
    if a.len() < n || b.len() < n {
        a == b
    } else {
        // Command names are short: comparing them here costs less than a call.
        a.iter().zip(b).take(n).all(|(a, b)| a == b)
    }
}

/// Scan an Ex command name token at the start of `bytes`, returning
/// `(scanned_len, lookup_len, delete_flags)` where `delete_flags` is `1` (`dl`) or `4` (`dp`).
pub(crate) fn scan_ex_cmd_token(bytes: &[u8]) -> (usize, usize, i32) {
    let mut len = bytes.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    if bytes.starts_with(b"py") {
        len += bytes[len..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric())
            .count();
    }
    if len == 0
        && matches!(
            bytes.first(),
            Some(b'@' | b'!' | b'=' | b'>' | b'<' | b'&' | b'~' | b'#')
        )
    {
        len = 1;
    }
    let mut lookup_len = len;
    let mut flags = 0;
    if len >= 2
        && bytes[0] == b'd'
        && matches!(bytes[len - 1], b'l' | b'p')
        && b"delete".starts_with(&bytes[..len - 1])
        && !b"delete".starts_with(&bytes[..len])
    {
        lookup_len = len - 1;
        flags = if bytes[len - 1] == b'l' { 1 } else { 4 };
    }
    (len, lookup_len, flags)
}

/// Match a command modifier name (`input` as exact or `>= minimum` prefix of `mod_name`),
/// returning `Some(2)` for exact match or `Some(1)` for abbreviated match.
pub(crate) fn match_modifier_name(input: &[u8], mod_name: &[u8], minimum: i32) -> Option<i32> {
    if mod_name.starts_with(input) && input.len() as i32 >= minimum {
        Some(if input.len() == mod_name.len() { 2 } else { 1 })
    } else {
        None
    }
}

/// Whether a byte can be in a command name. Every command looks at every byte of its name.
const IS_NAME_BYTE: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < table.len() {
        table[byte] = (byte as u8).is_ascii_alphanumeric();
        byte += 1;
    }
    table
};

/// The command that a name stands for.
pub struct FoundCommand {
    /// Its index; [`count`] when there is no such command.
    pub index: i32,
    /// The print flag in `:dl` and `:dp`.
    flags: i32,
    user: Option<UserCommandMatch>,
    /// The name is the full name of the command.
    full: bool,
    /// The bytes of the name; `None` when it abbreviates more than one user command.
    length: Option<usize>,
}

impl FoundCommand {
    /// Makes `e` run this command. Returns the length of its name.
    #[inline]
    pub fn store(self, e: &mut ExCommand<'_>) -> Option<usize> {
        e.set_cmdidx(self.index);
        e.add_flags(self.flags);
        if let Some(user) = self.user {
            e.set_argt(user.flags);
            e.set_user_index(user.index);
            e.set_addr_type(user.address);
        }
        self.length
    }
}

/// Where the search for the command that `name` starts begins in the command table.
fn first_candidate(name: &[u8], length: usize) -> i32 {
    match name.first() {
        Some(first @ b'a'..=b'z') => {
            if self::generated_count() != self::count() {
                super::ex_docmd_retired::reovim_ex_lookup_fatal();
            }
            let first = usize::from(first - b'a');
            let index = i32::from(super::ex_docmd_retired::CMDIDXS1[first]);
            match name.get(1) {
                Some(second @ b'a'..=b'z') if length != 1 => {
                    let second = usize::from(second - b'a');
                    index + i32::from(super::ex_docmd_retired::CMDIDXS2[first][second])
                }
                _ => index,
            }
        }
        Some(b'A'..=b'Z') => self::ids()[0],
        _ => self::ids()[1],
    }
}

/// Finds the command whose name starts `text`.
#[inline]
pub fn reovim_cmd_find_ex_command(text: &[u8]) -> FoundCommand {
    let mut found = FoundCommand {
        index: self::count(),
        flags: 0,
        user: None,
        full: false,
        length: Some(1),
    };
    if let Some(index) = reovim_cmd_one_letter(text) {
        found.index = index;
        found.full = true;
        return found;
    }
    let run = text
        .iter()
        .take_while(|&&byte| IS_NAME_BYTE[usize::from(byte)])
        .count();
    let name = &text[..text.len().min(run + 1)];
    let (mut length, lookup_len, flags) = scan_ex_cmd_token(name);
    found.flags = flags;
    let start = first_candidate(name, lookup_len);
    if !(lookup_len == 3 && name.starts_with(b"def")) && start < self::count() {
        let start = usize::try_from(start).expect("a command index");
        if let Some(index) = crate::ex_cmds_table::first_with_prefix(start, &name[..lookup_len]) {
            found.index = index as i32;
            found.full = commands()[index].name.count_bytes() == lookup_len;
        }
    }
    if found.index == self::count() && text.first().is_some_and(u8::is_ascii_uppercase) {
        length = run;
        if let Some(user) = reovim_find_ucmd(&text[..run]) {
            found.index = if user.buffer_local {
                crate::completion::user_context::usercmd_retired::CMD_USER_BUF
            } else {
                crate::completion::user_context::usercmd_retired::CMD_USER
            };
            found.full = user.exact;
            let name_length = user.name_length;
            found.user = Some(user);
            match name_length {
                Some(name_length) => length = name_length,
                None => {
                    found.length = None;
                    return found;
                }
            }
        }
    }
    if length == 0 {
        found.index = self::count();
    }
    found.length = Some(length);
    found
}

/// What `exists(':name')` gives.
pub(crate) fn reovim_cmd_exists(name: &[u8]) -> i32 {
    if let Some(status) = self::modifiers()
        .iter()
        .find_map(|m| match_modifier_name(name, m.name.to_bytes(), m.minimum))
    {
        return status;
    }
    let text = without_digit(name);
    let found = reovim_cmd_find_ex_command(text);
    let Some(length) = found.length else {
        return 3;
    };
    let other_digit = name.first().is_some_and(u8::is_ascii_digit) && found.index != self::ids()[2];
    let has_more = text[length..]
        .iter()
        .any(|byte| !matches!(byte, b' ' | b'\t'));
    if other_digit || has_more || found.index == self::count() {
        0
    } else {
        1 + i32::from(found.full)
    }
}

/// `name` without the digit of `:2match` and `:3match`.
fn without_digit(name: &[u8]) -> &[u8] {
    name.strip_prefix(b"2")
        .or_else(|| name.strip_prefix(b"3"))
        .unwrap_or(name)
}

/// The index of the command that the first `length` bytes of `name` abbreviate.
pub fn reovim_cmd_get_cmdidx(name: &[u8], length: usize) -> i32 {
    if length == 3 && name.starts_with(b"def") {
        return self::count();
    }
    reovim_cmd_one_letter(name).unwrap_or_else(|| {
        commands()[..self::count() as usize]
            .iter()
            .position(|command| matches_c_prefix(command.name.to_bytes(), name, length))
            .map_or(self::count(), |index| index as i32)
    })
}
pub extern "C-unwind" fn reovim_cmd_get_argt(index: i32) -> u32 {
    super::ex_docmd_retired::CMDNAMES[index as usize].flags
}
pub extern "C-unwind" fn reovim_cmd_is_loclist(index: i32) -> bool {
    if index < 0 || index >= self::count() {
        false
    } else {
        commands()[index as usize].name.to_bytes().starts_with(b"l")
    }
}
pub extern "C-unwind" fn reovim_cmd_is_map(index: i32) -> bool {
    use Handler::{Abbreviate, Abclear, Map, Mapclear, Unmap};
    let handler = handler(index);
    matches!(handler, Some(Map | Unmap | Mapclear | Abbreviate | Abclear))
}
pub extern "C-unwind" fn reovim_cmd_is_ni(index: i32) -> bool {
    matches!(handler(index), Some(Handler::Ni | Handler::ScriptNi))
}
/// The handler of built-in command `index`; `None` for a user command.
fn handler(index: i32) -> Option<Handler> {
    let index = usize::try_from(index).ok()?;
    commands().get(index).map(|command| command.handler)
}
/// Finds the command of `e`, which stands after its range. Returns the offset of what follows the name.
#[inline]
pub(crate) fn reovim_cmd_after_range(e: &mut ExCommand<'_>) -> Option<usize> {
    let text = e.cmd();
    let start = range_length(text);
    let found = reovim_cmd_find_ex_command(&text[start..]);
    found.store(e).map(|length| start + length)
}

/// The length of the range that `text` starts with.
#[inline]
fn range_length(text: &[u8]) -> usize {
    // Most commands have none, and no range starts with a letter.
    if text.first().is_some_and(u8::is_ascii_alphabetic) {
        0
    } else {
        skip_ex_range(text).0
    }
}

/// What `fullcommand()` gives for `text`, which may start with colons and a range.
pub(crate) fn full_command_name(text: &[u8]) -> Option<Vec<u8>> {
    let colons = text.iter().take_while(|&&byte| byte == b':').count();
    let text = &text[colons..];
    let found = reovim_cmd_find_ex_command(without_digit(&text[range_length(text)..]));
    found.length?;
    let Some(user) = found.user else {
        let index = usize::try_from(found.index).ok()?;
        return commands()
            .get(index)
            .map(|command| command.name.to_bytes().to_vec());
    };
    let name = reovim_get_user_command_name(user.index, found.index);
    // SAFETY: The name of the user command that was just found.
    (!name.is_null()).then(|| unsafe { CStr::from_ptr(name.cast()) }.to_bytes().to_vec())
}
/// Returns the command name for built-in or user command `index` during completion.
pub fn reovim_cmd_get_name(_context: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if index >= self::count() {
        reovim_expand_user_command_name(index)
    } else {
        commands()[index as usize].name.as_ptr().cast_mut().cast()
    }
}

#[cfg(test)]
mod tests {
    use super::{match_modifier_name, matches_c_prefix, scan_ex_cmd_token};

    #[test]
    fn matches_c_prefix_respects_prefix_len_and_nul_boundaries() {
        assert!(matches_c_prefix(b"edit", b"ed", 2));
        assert!(matches_c_prefix(b"edit", b"edit", 10));
        assert!(!matches_c_prefix(b"edit", b"ed", 4));
        assert!(!matches_c_prefix(b"ed", b"edit", 4));
        assert!(matches_c_prefix(b"", b"anything", 0));
    }

    #[test]
    fn scan_ex_cmd_token_handles_py_symbols_and_delete_suffixes() {
        assert_eq!(scan_ex_cmd_token(b"write foo"), (5, 5, 0));
        assert_eq!(scan_ex_cmd_token(b"py3file a.py"), (7, 7, 0));
        assert_eq!(scan_ex_cmd_token(b"!ls"), (1, 1, 0));
        assert_eq!(scan_ex_cmd_token(b"dl"), (2, 1, 1));
        assert_eq!(scan_ex_cmd_token(b"dp"), (2, 1, 4));
        assert_eq!(scan_ex_cmd_token(b"dell"), (4, 3, 1));
        assert_eq!(scan_ex_cmd_token(b"del"), (3, 3, 0));
        assert_eq!(scan_ex_cmd_token(b"deletel"), (7, 6, 1));
    }

    #[test]
    fn match_modifier_name_distinguishes_exact_abbreviated_and_too_short() {
        assert_eq!(match_modifier_name(b"silent", b"silent", 3), Some(2));
        assert_eq!(match_modifier_name(b"sil", b"silent", 3), Some(1));
        assert_eq!(match_modifier_name(b"si", b"silent", 3), None);
        assert_eq!(match_modifier_name(b"silentx", b"silent", 3), None);
    }
}
