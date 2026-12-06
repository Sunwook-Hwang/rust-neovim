//! Ex command prefixes, separators and ++ arguments retain Native byte contracts.
use crate::{allocation::reovim_xstrdup, os_shell::utfc_ptr2len, text::reovim_text_skipwhite};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[inline(always)]
pub(crate) fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_ex_argument_offsets.as_ptr()
}
#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_argument_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn dollar() -> *mut u8 {
    super::ex_docmd_retired::dollar_command.get().cast()
}
unsafe fn arg(e: *mut c_void) -> *mut u8 {
    unsafe { *super::slot_at(e, self::offsets(), 0) }
}
fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Map a command flag prefix byte (`l`, `p`, `#`) to its Exarg `flags` bit.
pub(crate) fn parse_cmd_flag(b: u8) -> Option<i32> {
    match b {
        b'l' => Some(1),
        b'p' => Some(4),
        b'#' => Some(2),
        _ => None,
    }
}

/// Key kind for `++<opt>=<val>` Ex command arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueArgOpt {
    FileFormat,
    Encoding,
    Bad,
}

/// Parse a `++<opt>=` prefix starting after `++`, returning `(offset_after_eq, kind)`.
pub(crate) fn parse_value_argopt(bytes: &[u8]) -> Option<(usize, ValueArgOpt)> {
    const PREFIXES: [(&[u8], ValueArgOpt); 5] = [
        (b"fileformat=", ValueArgOpt::FileFormat),
        (b"ff=", ValueArgOpt::FileFormat),
        (b"encoding=", ValueArgOpt::Encoding),
        (b"enc=", ValueArgOpt::Encoding),
        (b"bad=", ValueArgOpt::Bad),
    ];
    for (pat, kind) in PREFIXES {
        if bytes.starts_with(pat) {
            return Some((pat.len(), kind));
        }
    }
    None
}

/// Return `true` if `bytes` is a valid `++fileformat=` value (`dos`, `unix`, or `mac`).
pub(crate) fn is_valid_fileformat(bytes: &[u8]) -> bool {
    matches!(bytes, b"dos" | b"unix" | b"mac")
}
/// Finds the offset immediately after the first `|` or `\n` command separator.
pub(crate) fn find_nextcmd_offset(bytes: &[u8]) -> Option<usize> {
    bytes
        .iter()
        .position(|&b| matches!(b, b'|' | b'\n'))
        .map(|pos| pos + 1)
}

/// If `bytes` begins with optional spaces/tabs followed by `|` or `\n`,
/// returns the offset immediately after that separator.
pub(crate) fn check_nextcmd_offset(bytes: &[u8]) -> Option<usize> {
    let i = bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    match bytes.get(i) {
        Some(b'|' | b'\n') => Some(i + 1),
        _ => None,
    }
}

/// Matches `input` against an Ex command name prefix of at least `min` bytes,
/// ensuring the match is not followed by an ASCII letter. On match, returns
/// the offset in `input` after skipping trailing spaces/tabs.
pub(crate) fn checkforcmd_match(input: &[u8], cmd: &[u8], min: i32) -> Option<usize> {
    let matched = input
        .iter()
        .zip(cmd.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let next = input.get(matched).copied().unwrap_or(0);
    if matched as i32 >= min && !next.is_ascii_alphabetic() {
        let rest = &input[matched..];
        let ws = rest
            .iter()
            .position(|&b| !matches!(b, b' ' | b'\t'))
            .unwrap_or(rest.len());
        Some(matched + ws)
    } else {
        None
    }
}

/// Special single-letter Ex commands recognized before general lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OneLetterCmd {
    Mark,
    Substitute,
}

/// Detects Neovim's special single-letter Ex commands (`:k` and `:s` variants).
pub(crate) fn match_one_letter_cmd(bytes: &[u8]) -> Option<OneLetterCmd> {
    let b = |idx: usize| bytes.get(idx).copied().unwrap_or(0);
    if b(0) == b'k' && (b(1) != b'e' || (b(1) == b'e' && b(2) != b'e')) {
        return Some(OneLetterCmd::Mark);
    }
    if b(0) == b's'
        && ((b(1) == b'c'
            && (b(2) == 0
                || (!matches!(b(2), b's' | b'r')
                    && (b(3) == 0 || (b(3) != b'i' && b(4) != b'p')))))
            || b(1) == b'g'
            || (b(1) == b'i' && !matches!(b(2), b'm' | b'l' | b'g'))
            || b(1) == b'I'
            || (b(1) == b'r' && b(2) != b'e'))
    {
        return Some(OneLetterCmd::Substitute);
    }
    None
}

/// Parses a `++bad=<val>` option value (`keep`, `drop`, or a single-byte character).
pub(crate) fn parse_bad_opt(bytes: &[u8]) -> Option<i32> {
    if bytes.eq_ignore_ascii_case(b"keep") {
        Some(-1)
    } else if bytes.eq_ignore_ascii_case(b"drop") {
        Some(-2)
    } else if bytes.len() == 1 && crate::value::mbyte::retired::utf8len_tab[bytes[0] as usize] == 1
    {
        Some(i32::from(bytes[0]))
    } else {
        None
    }
}

/// # Safety
/// Input is readable through NUL; output points within the same allocation or is null.
pub unsafe extern "C" fn reovim_cmd_find_nextcmd(p: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is readable through NUL; `offset <= bytes.len()`.
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        match find_nextcmd_offset(bytes) {
            Some(offset) => p.add(offset).cast_mut(),
            None => ptr::null_mut(),
        }
    }
}
/// # Safety
/// Input is readable through NUL.
pub unsafe extern "C" fn reovim_cmd_check_nextcmd(p: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is readable through NUL; `offset <= bytes.len()`.
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        match check_nextcmd_offset(bytes) {
            Some(offset) => p.add(offset),
            None => ptr::null_mut(),
        }
    }
}
/// # Safety
/// Pointer slot and both strings follow checkforcmd's Native contract.
pub unsafe extern "C" fn reovim_cmd_checkforcmd(
    pp: *mut *mut u8,
    cmd: *const u8,
    min: i32,
) -> bool {
    // SAFETY: Caller guarantees `pp`, `*pp`, and `cmd` are valid NUL-terminated pointers; `offset <= input.len()`.
    unsafe {
        let input = CStr::from_ptr((*pp).cast()).to_bytes();
        let cmd_bytes = CStr::from_ptr(cmd.cast()).to_bytes();
        if let Some(offset) = checkforcmd_match(input, cmd_bytes, min) {
            *pp = (*pp).add(offset);
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Command and output index are valid; host provides Native command IDs.
pub unsafe extern "C" fn reovim_cmd_one_letter(p: *const u8, index: *mut i32) -> i32 {
    // SAFETY: Caller guarantees `p` is NUL-terminated and `index` is writable; host IDs table has >= 2 entries.
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        match match_one_letter_cmd(bytes) {
            Some(OneLetterCmd::Mark) => {
                *index = *self::ids();
                1
            }
            Some(OneLetterCmd::Substitute) => {
                *index = *self::ids().add(1);
                1
            }
            None => 0,
        }
    }
}
/// # Safety
/// Host IDs are the five Native expression command IDs.
pub unsafe extern "C" fn reovim_cmd_has_expr_args(id: i32) -> bool {
    unsafe {
        let ids = self::ids();
        id == *ids.add(6)
            || id == *ids.add(7)
            || id == *ids.add(8)
            || id == *ids.add(9)
            || id == *ids.add(10)
    }
}
/// # Safety
/// Input is writable through NUL; compose implements the existing Native Unicode policy.
pub unsafe extern "C" fn reovim_cmd_skip_arg(mut p: *mut u8, remove: bool) -> *mut u8 {
    unsafe {
        if !remove {
            while *p != 0 && !space(*p) {
                if *p == b'\\' && *p.add(1) != 0 {
                    p = p.add(1);
                }
                p = p.add(utfc_ptr2len(p) as usize);
            }
            return p;
        }
        while *p != 0 && !space(*p) && *p != b'\\' {
            p = p.add(utfc_ptr2len(p) as usize);
        }
        if *p == 0 || space(*p) {
            return p;
        }
        let mut source = p;
        let mut destination = p;
        while *source != 0 && !space(*source) {
            if *source == b'\\' && *source.add(1) != 0 {
                source = source.add(1);
            }
            let length = utfc_ptr2len(source) as usize;
            if destination != source {
                ptr::copy(source, destination, length);
            }
            source = source.add(length);
            destination = destination.add(length);
        }
        if destination != source {
            // Shift the untouched suffix once, including its terminating NUL.
            let suffix = CStr::from_ptr(source.cast()).count_bytes() + 1;
            ptr::copy(source, destination, suffix);
            // Repeated Native STRMOVE leaves each removed trailing byte zeroed.
            ptr::write_bytes(
                destination.add(suffix),
                0,
                source.offset_from(destination) as usize,
            );
        }
        destination
    }
}
/// # Safety
/// Writable argument and pointer slot follow getargcmd's Native contract.
pub unsafe extern "C" fn reovim_cmd_getargcmd(pp: *mut *mut u8) -> *mut u8 {
    unsafe {
        let mut p = *pp;
        let mut command = ptr::null_mut();
        if *p == b'+' {
            p = p.add(1);
            if space(*p) || *p == 0 {
                command = self::dollar();
            } else {
                command = p;
                p = reovim_cmd_skip_arg(command, true);
                if *p != 0 {
                    *p = 0;
                    p = p.add(1);
                }
            }
            p = reovim_text_skipwhite(p);
            *pp = p;
        }
        command
    }
}
/// # Safety
/// Command fields and host offsets follow the Native Ex argument layout.
pub unsafe extern "C" fn reovim_cmd_get_flags(e: *mut c_void) {
    unsafe {
        while let Some(flag) = parse_cmd_flag(*arg(e)) {
            *super::slot_at::<i32>(e, self::offsets(), 4) |= flag;
            *super::slot_at::<*mut u8>(e, self::offsets(), 0) =
                reovim_text_skipwhite(arg(e).add(1));
        }
    }
}
/// # Safety
/// Native command IDs and writable argument slot are valid.
pub unsafe extern "C" fn reovim_cmd_parse_bang(e: *const c_void, pp: *mut *mut u8) -> bool {
    unsafe {
        let id = *super::slot_at::<i32>(e.cast_mut(), self::offsets(), 1);
        if **pp == b'!' && !core::slice::from_raw_parts(self::ids().add(1), 3).contains(&id) {
            *pp = (*pp).add(1);
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Register callbacks preserve ownership of the duplicated expression string.
pub unsafe extern "C-unwind" fn reovim_cmd_parse_register(e: *mut c_void) {
    unsafe {
        let id = *super::slot_at::<i32>(e, self::offsets(), 1);
        if *super::slot_at::<u32>(e, self::offsets(), 2) & 0x200 != 0
            && *arg(e) != 0
            && (id >= 0 || *arg(e) != b'=')
            && !(*super::slot_at::<u32>(e, self::offsets(), 2) & 0x400 != 0
                && (*arg(e)).is_ascii_digit())
            && super::ex_docmd_retired::valid_yank_reg(
                i32::from(*arg(e) as i8),
                id >= 0 && id != *self::ids().add(4) && id != *self::ids().add(5),
            )
        {
            *super::slot_at::<i32>(e, self::offsets(), 5) = i32::from(*arg(e));
            *super::slot_at::<*mut u8>(e, self::offsets(), 0) = arg(e).add(1);
            if *arg(e).sub(1) == b'=' && *arg(e) != 0 {
                if *super::slot_at::<i32>(e, self::offsets(), 3) == 0 {
                    super::ex_docmd_retired::set_expr_line(reovim_xstrdup(arg(e)));
                }
                *super::slot_at::<*mut u8>(e, self::offsets(), 0) =
                    arg(e).add(CStr::from_ptr(arg(e).cast()).count_bytes());
            }
            *super::slot_at::<*mut u8>(e, self::offsets(), 0) = reovim_text_skipwhite(arg(e));
        }
    }
}
/// # Safety
/// Input is terminated and command fields use Native offsets.
pub unsafe extern "C" fn reovim_cmd_get_bad_opt(p: *const u8, e: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `p` is NUL-terminated and `e` is a valid `exarg_T` pointer.
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        let Some(value) = parse_bad_opt(bytes) else {
            return 0;
        };
        *super::slot_at::<i32>(e, self::offsets(), 11) = value;
        1
    }
}
/// # Safety
/// Index is nonnegative; returned static strings are borrowed and must not be mutated.
pub unsafe extern "C" fn reovim_cmd_get_bad_name(_context: *mut c_void, index: i32) -> *mut u8 {
    match index {
        0 => c"?".as_ptr(),
        1 => c"keep".as_ptr(),
        2 => c"drop".as_ptr(),
        _ => return ptr::null_mut(),
    }
    .cast_mut()
    .cast()
}
/// # Safety
/// Index is nonnegative; returned static strings are borrowed and must not be mutated.
pub unsafe extern "C" fn reovim_cmd_get_argopt_name(_context: *mut c_void, index: i32) -> *mut u8 {
    match index {
        0 => c"fileformat=".as_ptr(),
        1 => c"encoding=".as_ptr(),
        2 => c"binary".as_ptr(),
        3 => c"nobinary".as_ptr(),
        4 => c"bad=".as_ptr(),
        5 => c"edit".as_ptr(),
        6 => c"p".as_ptr(),
        _ => return ptr::null_mut(),
    }
    .cast_mut()
    .cast()
}
/// # Safety
/// Command is mutable through NUL and option callbacks follow getargopt's Native contract.
pub unsafe extern "C" fn reovim_cmd_getargopt(e: *mut c_void) -> i32 {
    unsafe {
        let mut p = arg(e).add(2);
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        if bytes.starts_with(b"bin") || bytes.starts_with(b"nobin") {
            if bytes[0] == b'n' {
                p = p.add(2);
                *super::slot_at::<i32>(e, self::offsets(), 6) = 2;
            } else {
                *super::slot_at::<i32>(e, self::offsets(), 6) = 1;
            }
            if !reovim_cmd_checkforcmd(&mut p, c"binary".as_ptr().cast(), 3) {
                return 0;
            }
            *super::slot_at::<*mut u8>(e, self::offsets(), 0) = reovim_text_skipwhite(p);
            return 1;
        }
        if bytes.starts_with(b"edit") && !bytes.get(4).is_some_and(u8::is_ascii_alphabetic) {
            *super::slot_at::<i32>(e, self::offsets(), 7) = 1;
            *super::slot_at::<*mut u8>(e, self::offsets(), 0) = reovim_text_skipwhite(p.add(4));
            return 1;
        }
        if bytes.first() == Some(&b'p') && !bytes.get(1).is_some_and(u8::is_ascii_alphabetic) {
            *super::slot_at::<i32>(e, self::offsets(), 8) = 1;
            *super::slot_at::<*mut u8>(e, self::offsets(), 0) = reovim_text_skipwhite(p.add(1));
            return 1;
        }
        let Some((eq_offset, opt_kind)) = parse_value_argopt(bytes) else {
            return 0;
        };
        p = p.add(eq_offset);
        let kind = match opt_kind {
            ValueArgOpt::FileFormat => 9,
            ValueArgOpt::Encoding => 10,
            ValueArgOpt::Bad => 11,
        };
        let index = p.offset_from(*super::slot_at::<*mut u8>(e, self::offsets(), 12)) as i32;
        if kind != 11 {
            *super::slot_at::<i32>(e, self::offsets(), kind) = index;
        }
        p = reovim_cmd_skip_arg(p, false);
        *super::slot_at::<*mut u8>(e, self::offsets(), 0) = reovim_text_skipwhite(p);
        *p = 0;
        if kind == 9 {
            let start = (*super::slot_at::<*mut u8>(e, self::offsets(), 12))
                .add(*super::slot_at::<i32>(e, self::offsets(), 9) as usize);
            if !is_valid_fileformat(CStr::from_ptr(start.cast()).to_bytes()) {
                return 0;
            }
            *super::slot_at::<i32>(e, self::offsets(), 9) =
                i32::from(
                    *(*super::slot_at::<*mut u8>(e, self::offsets(), 12))
                        .add(*super::slot_at::<i32>(e, self::offsets(), 9) as usize),
                );
        } else if kind == 10 {
            let q = (*super::slot_at::<*mut u8>(e, self::offsets(), 12))
                .add(*super::slot_at::<i32>(e, self::offsets(), 10) as usize);
            let q_len = CStr::from_ptr(q.cast()).count_bytes();
            core::slice::from_raw_parts_mut(q, q_len).make_ascii_lowercase();
        } else if reovim_cmd_get_bad_opt(
            (*super::slot_at::<*mut u8>(e, self::offsets(), 12)).add(index as usize),
            e,
        ) == 0
        {
            return 0;
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OneLetterCmd, ValueArgOpt, check_nextcmd_offset, checkforcmd_match, find_nextcmd_offset,
        is_valid_fileformat, match_one_letter_cmd, parse_bad_opt, parse_cmd_flag,
        parse_value_argopt,
    };

    #[test]
    fn find_and_check_nextcmd_offsets() {
        assert_eq!(find_nextcmd_offset(b"echo 1 | echo 2"), Some(8));
        assert_eq!(find_nextcmd_offset(b"echo 1\necho 2"), Some(7));
        assert_eq!(find_nextcmd_offset(b"echo 1"), None);

        assert_eq!(check_nextcmd_offset(b" \t|next"), Some(3));
        assert_eq!(check_nextcmd_offset(b"\nnext"), Some(1));
        assert_eq!(check_nextcmd_offset(b"  foo|bar"), None);
        assert_eq!(check_nextcmd_offset(b"   "), None);
    }

    #[test]
    fn checkforcmd_matches_abbreviations_and_skips_whitespace() {
        assert_eq!(checkforcmd_match(b"sil! foo", b"silent", 3), Some(3));
        assert_eq!(checkforcmd_match(b"silent \t foo", b"silent", 3), Some(9));
        assert_eq!(checkforcmd_match(b"sil", b"silent", 3), Some(3));
        assert_eq!(checkforcmd_match(b"si foo", b"silent", 3), None);
        assert_eq!(checkforcmd_match(b"silentx foo", b"silent", 3), None);
    }

    #[test]
    fn match_one_letter_cmd_distinguishes_k_and_s_exceptions() {
        assert_eq!(match_one_letter_cmd(b"ka"), Some(OneLetterCmd::Mark));
        assert_eq!(match_one_letter_cmd(b"ke"), Some(OneLetterCmd::Mark));
        assert_eq!(match_one_letter_cmd(b"keepalt"), None);

        assert_eq!(match_one_letter_cmd(b"sc"), Some(OneLetterCmd::Substitute));
        assert_eq!(match_one_letter_cmd(b"scg"), Some(OneLetterCmd::Substitute));
        assert_eq!(match_one_letter_cmd(b"scriptnames"), None);
        assert_eq!(match_one_letter_cmd(b"scs"), None);
        assert_eq!(match_one_letter_cmd(b"sg"), Some(OneLetterCmd::Substitute));
        assert_eq!(match_one_letter_cmd(b"si"), Some(OneLetterCmd::Substitute));
        assert_eq!(match_one_letter_cmd(b"silent"), None);
        assert_eq!(match_one_letter_cmd(b"sI"), Some(OneLetterCmd::Substitute));
        assert_eq!(match_one_letter_cmd(b"sr"), Some(OneLetterCmd::Substitute));
        assert_eq!(match_one_letter_cmd(b"srewind"), None);
        assert_eq!(match_one_letter_cmd(b""), None);
    }

    #[test]
    fn parse_bad_opt_accepts_keep_drop_and_single_byte() {
        assert_eq!(parse_bad_opt(b"keep"), Some(-1));
        assert_eq!(parse_bad_opt(b"KeEp"), Some(-1));
        assert_eq!(parse_bad_opt(b"drop"), Some(-2));
        assert_eq!(parse_bad_opt(b"DROP"), Some(-2));
        assert_eq!(parse_bad_opt(b"?"), Some(i32::from(b'?')));
        assert_eq!(parse_bad_opt(b""), None);
        assert_eq!(parse_bad_opt(b"??"), None);
        assert_eq!(parse_bad_opt(&[0xC3]), None);
    }

    #[test]
    fn parse_cmd_flag_maps_l_p_and_hash() {
        assert_eq!(parse_cmd_flag(b'l'), Some(1));
        assert_eq!(parse_cmd_flag(b'p'), Some(4));
        assert_eq!(parse_cmd_flag(b'#'), Some(2));
        assert_eq!(parse_cmd_flag(b'x'), None);
    }

    #[test]
    fn parse_value_argopt_and_fileformat_validate_keys_and_values() {
        assert_eq!(
            parse_value_argopt(b"ff=unix"),
            Some((3, ValueArgOpt::FileFormat))
        );
        assert_eq!(
            parse_value_argopt(b"fileformat=dos"),
            Some((11, ValueArgOpt::FileFormat))
        );
        assert_eq!(
            parse_value_argopt(b"enc=utf-8"),
            Some((4, ValueArgOpt::Encoding))
        );
        assert_eq!(
            parse_value_argopt(b"encoding=latin1"),
            Some((9, ValueArgOpt::Encoding))
        );
        assert_eq!(parse_value_argopt(b"bad=drop"), Some((4, ValueArgOpt::Bad)));
        assert_eq!(parse_value_argopt(b"ff"), None);
        assert_eq!(parse_value_argopt(b"encx=utf-8"), None);

        assert!(is_valid_fileformat(b"dos"));
        assert!(is_valid_fileformat(b"unix"));
        assert!(is_valid_fileformat(b"mac"));
        assert!(!is_valid_fileformat(b"crlf"));
    }
}
