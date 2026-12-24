//! Built-in and user-command lookup retains Native table ordering and abbreviations.
use super::arguments::reovim_cmd_one_letter;
pub use crate::ex_cmds_table::Definition;
use crate::{
    allocation::reovim_xstrdup,
    completion::{
        registry::{reovim_expand_user_command_name, reovim_get_user_command_name},
        user_context::reovim_find_ucmd,
    },
    text::reovim_text_skipwhite,
    value::Value,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Modifier {
    pub name: *const u8,
    pub minimum: i32,
    pub count: i32,
}

#[inline(always)]
pub fn commands() -> *const Definition {
    super::ex_docmd_retired::CMDNAMES.0.as_ptr()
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
pub(crate) fn index1() -> *const u16 {
    super::ex_docmd_retired::CMDIDXS1.as_ptr()
}
#[inline(always)]
pub(crate) fn index2() -> *const u8 {
    super::ex_docmd_retired::CMDIDXS2.as_ptr().cast()
}
#[inline(always)]
pub(crate) fn modifiers() -> &'static [Modifier] {
    &super::ex_docmd_retired::cmdmods.0
}
#[inline(always)]
pub(crate) fn ids() -> &'static [i32] {
    &super::ex_docmd_retired::reovim_ex_lookup_ids
}
#[inline(always)]
pub(crate) fn functions() -> &'static [*const c_void] {
    &super::ex_docmd_retired::reovim_ex_lookup_functions.0
}
#[inline(always)]
pub(crate) fn user_index() -> usize {
    156
}
#[inline(always)]
pub(crate) fn expand_nothing() -> i32 {
    super::ex_docmd_retired::EXPAND_NOTHING
}
/// Match `a` and `b` up to `n` bytes (stopping at NUL if either C string is shorter).
pub(crate) fn matches_c_prefix(a: &[u8], b: &[u8], n: usize) -> bool {
    if n == 0 {
        return true;
    }
    if a.len() < n || b.len() < n {
        a == b
    } else {
        a[..n] == b[..n]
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

/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_find_ex_command(
    e: *mut c_void,
    full: *mut i32,
) -> *mut u8 {
    // SAFETY: `e` is a valid `Exarg*`, `full` is null or writable, and `(*eap).cmd` is NUL-terminated.
    unsafe {
        let eap = e.cast::<super::ranges::Exarg>();
        let mut p = (*eap).cmd;
        if let Some(index) = reovim_cmd_one_letter(p) {
            (*eap).cmdidx = index;
            p = p.add(1);
            if !full.is_null() {
                *full = 1;
            }
        } else {
            let word = super::arguments::leading(p, |b| b.is_ascii_alphanumeric()).len();
            let cmd_bytes = super::arguments::first_bytes(p, word + 1);
            let (scanned_len, lookup_len, extra_flags) = scan_ex_cmd_token(cmd_bytes);
            p = p.add(scanned_len);
            (*eap).flags |= extra_flags;
            let length = lookup_len as i32;
            let first = *(*eap).cmd;
            let index = if first.is_ascii_lowercase() {
                let second = if length == 1 { 0 } else { *(*eap).cmd.add(1) };
                if self::generated_count() != self::count() {
                    super::ex_docmd_retired::reovim_ex_lookup_fatal();
                }
                let mut index = i32::from(*self::index1().add((first - b'a') as usize));
                if second.is_ascii_lowercase() {
                    index += i32::from(
                        *self::index2()
                            .add((first - b'a') as usize * 26 + (second - b'a') as usize),
                    );
                }
                index
            } else if first.is_ascii_uppercase() {
                self::ids()[0]
            } else {
                self::ids()[1]
            };
            (*eap).cmdidx = index;
            assert!(index >= 0);
            if length == 3 && cmd_bytes.starts_with(b"def") {
                (*eap).cmdidx = self::count();
            }
            while (*eap).cmdidx < self::count() {
                let entry = &super::ex_docmd_retired::CMDNAMES.0[(*eap).cmdidx as usize];
                let entry_name = core::ffi::CStr::from_ptr(entry.name.cast()).to_bytes();
                if matches_c_prefix(entry_name, cmd_bytes, length as usize) {
                    if !full.is_null() && *entry.name.add(length as usize) == 0 {
                        *full = 1;
                    }
                    break;
                }
                (*eap).cmdidx += 1;
            }
            if (*eap).cmdidx == self::count() && (*(*eap).cmd).is_ascii_uppercase() {
                while (*p).is_ascii_alphanumeric() {
                    p = p.add(1);
                }
                let length = p.offset_from((*eap).cmd) as usize;
                let name = core::slice::from_raw_parts((*eap).cmd, length);
                if let Some(found) = reovim_find_ucmd(name) {
                    (*eap).cmdidx = if found.buffer_local {
                        crate::completion::user_context::usercmd_retired::CMD_USER_BUF
                    } else {
                        crate::completion::user_context::usercmd_retired::CMD_USER
                    };
                    (*eap).argt = found.flags;
                    (*eap).useridx = found.index;
                    (*eap).addr_type = found.address;
                    if found.exact && !full.is_null() {
                        *full = 1;
                    }
                    let Some(length) = found.name_length else {
                        return ptr::null_mut();
                    };
                    p = (*eap).cmd.add(length);
                }
            }
            if p == (*eap).cmd {
                (*eap).cmdidx = self::count();
            }
        }
        p
    }
}
pub(crate) extern "C-unwind" fn reovim_cmd_exists(name: *const u8, e: *mut c_void) -> i32 {
    // SAFETY: `name` is NUL-terminated and `e` is live `exarg_T` storage on the editor thread.
    unsafe {
        let eap = e.cast::<super::ranges::Exarg>();
        let input = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        for m in self::modifiers() {
            let mod_name = core::ffi::CStr::from_ptr(m.name.cast()).to_bytes();
            if let Some(status) = match_modifier_name(input, mod_name, m.minimum) {
                return status;
            }
        }
        (*eap).cmd = if matches!(*name, b'2' | b'3') {
            name.add(1)
        } else {
            name
        }
        .cast_mut();
        (*eap).cmdidx = 0;
        (*eap).flags = 0;
        let mut full = 0;
        let p = reovim_cmd_find_ex_command(e, &mut full);
        if p.is_null() {
            return 3;
        }
        if (*name).is_ascii_digit() && (*eap).cmdidx != self::ids()[2] {
            return 0;
        }
        if *reovim_text_skipwhite(p) != 0 {
            return 0;
        }
        if (*eap).cmdidx == self::count() {
            0
        } else if full != 0 {
            2
        } else {
            1
        }
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_get_cmdidx(cmd: *const u8, length: usize) -> i32 {
    // SAFETY: `cmd` is a NUL-terminated C string of at least `length` bytes (or shorter if NUL-terminated).
    unsafe {
        let cmd_bytes = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        if length == 3 && cmd_bytes.starts_with(b"def") {
            return self::count();
        }
        let one_letter = reovim_cmd_one_letter(cmd);
        let mut index = one_letter.unwrap_or(0);
        if one_letter.is_none() {
            while index < self::count() {
                let entry_name = core::ffi::CStr::from_ptr(
                    super::ex_docmd_retired::CMDNAMES.0[index as usize]
                        .name
                        .cast(),
                )
                .to_bytes();
                if matches_c_prefix(entry_name, cmd_bytes, length) {
                    break;
                }
                index += 1;
            }
        }
        index
    }
}
pub extern "C-unwind" fn reovim_cmd_get_argt(index: i32) -> u32 {
    super::ex_docmd_retired::CMDNAMES.0[index as usize].flags
}
pub extern "C-unwind" fn reovim_cmd_is_loclist(index: i32) -> bool {
    if index < 0 || index >= self::count() {
        false
    } else {
        // SAFETY: Bounds-checked `index` indexes static `CMDNAMES` whose `name` is NUL-terminated.
        unsafe { *super::ex_docmd_retired::CMDNAMES.0[index as usize].name == b'l' }
    }
}
pub extern "C-unwind" fn reovim_cmd_is_map(index: i32) -> bool {
    if index < 0 {
        return false;
    }
    let function = super::ex_docmd_retired::CMDNAMES.0[index as usize].function;
    self::functions()[..5].contains(&function)
}
pub extern "C-unwind" fn reovim_cmd_is_ni(index: i32) -> bool {
    index >= 0
        && self::functions()[5..7]
            .contains(&super::ex_docmd_retired::CMDNAMES.0[index as usize].function)
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_after_range(e: *mut c_void) -> *mut u8 {
    // SAFETY: `e` is a valid `Exarg*` with a NUL-terminated `cmd` string.
    unsafe {
        let eap = e.cast::<super::ranges::Exarg>();
        let saved = (*eap).cmd;
        (*eap).cmd = super::reovim_ex_range(saved);
        let p = reovim_cmd_find_ex_command(e, ptr::null_mut());
        (*eap).cmd = saved;
        p
    }
}
pub(crate) extern "C-unwind" fn reovim_cmd_fullcommand(
    arguments: *mut Value,
    result: *mut Value,
    e: *mut c_void,
) {
    // SAFETY: `arguments`, `result`, and `e` are live editor-thread pointers.
    unsafe {
        let eap = e.cast::<super::ranges::Exarg>();
        let mut name = crate::value::typval_retired::entry_tv_get_string(arguments.cast())
            .cast::<u8>()
            .cast_mut();
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        while *name == b':' {
            name = name.add(1);
        }
        name = super::reovim_ex_range(name);
        (*eap).cmd = if matches!(*name, b'2' | b'3') {
            name.add(1)
        } else {
            name
        };
        (*eap).cmdidx = 0;
        (*eap).flags = 0;
        let p = reovim_cmd_find_ex_command(e, ptr::null_mut());
        let index = (*eap).cmdidx;
        if p.is_null() || index == self::count() {
            return;
        }
        let name = if index < 0 {
            reovim_get_user_command_name(
                *e.cast::<u8>().add(self::user_index()).cast::<i32>(),
                index,
            )
        } else {
            super::ex_docmd_retired::CMDNAMES.0[index as usize].name
        };
        (*result).data.string = reovim_xstrdup(name);
    }
}
/// # Safety
/// Native command tables, IDs and parser fields must follow the original function contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_get_name(_context: *mut c_void, index: i32) -> *mut u8 {
    if index >= self::count() {
        reovim_expand_user_command_name(index)
    } else {
        super::ex_docmd_retired::CMDNAMES.0[index as usize].name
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
