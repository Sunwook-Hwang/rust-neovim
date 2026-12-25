//! Ex command prefixes, separators and ++ arguments retain Native byte contracts.
use super::ranges::Exarg;
use crate::{allocation::reovim_xstrdup, os_shell::utfc_ptr2len, text::reovim_text_skipwhite};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[inline(always)]
pub(crate) fn ids() -> &'static [i32] {
    &super::ex_docmd_retired::reovim_ex_argument_ids
}
#[inline(always)]
pub(crate) fn dollar() -> *mut u8 {
    super::ex_docmd_retired::dollar_command_ptr()
}
fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

pub(crate) fn skipwhite_offset(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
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
/// The bytes from `p` on that `keep` accepts. It reads one byte further than that, never the rest of
/// the line: the parser asks this at every command of a line.
pub(crate) fn leading<'a>(p: *const u8, mut keep: impl FnMut(u8) -> bool) -> &'a [u8] {
    // SAFETY: Callers pass text readable through NUL, and the walk stops at the NUL.
    unsafe {
        let mut len = 0;
        while *p.add(len) != 0 && keep(*p.add(len)) {
            len += 1;
        }
        core::slice::from_raw_parts(p, len)
    }
}

/// What `leading` finds and the byte after it, when the text does not end there.
pub(crate) fn leading_and_next<'a>(p: *const u8, mut keep: impl FnMut(u8) -> bool) -> &'a [u8] {
    let mut inside = true;
    leading(p, |b| {
        let take = inside;
        inside = inside && keep(b);
        take
    })
}

/// The first `limit` bytes at `p`, fewer when the text ends before that.
pub(crate) fn first_bytes<'a>(p: *const u8, limit: usize) -> &'a [u8] {
    let mut left = limit;
    leading(p, |_| {
        let more = left > 0;
        left = left.saturating_sub(1);
        more
    })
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
    let i = skipwhite_offset(bytes);
    match bytes.get(i) {
        Some(b'|' | b'\n') => Some(i + 1),
        _ => None,
    }
}

/// Matches `input` against an Ex command name prefix of at least `min` bytes,
/// ensuring the match is not followed by an ASCII letter. On match, returns
/// how many bytes matched. One byte of `input` more than `cmd` has is enough.
pub(crate) fn checkforcmd_match(input: &[u8], cmd: &[u8], min: i32) -> Option<usize> {
    let matched = input
        .iter()
        .zip(cmd.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let next = input.get(matched).copied().unwrap_or(0);
    if matched as i32 >= min && !next.is_ascii_alphabetic() {
        Some(matched)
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

/// The command after the first `|` or line break in the NUL-terminated text at `p`, or null.
pub fn reovim_cmd_find_nextcmd(p: *const u8) -> *mut u8 {
    after_separator(p.wrapping_add(leading(p, |b| !matches!(b, b'|' | b'\n')).len()))
}

/// The command after `p` when only spaces and tabs come before a `|` or line break, or null.
pub fn reovim_cmd_check_nextcmd(p: *mut u8) -> *mut u8 {
    after_separator(p.wrapping_add(leading(p, |b| matches!(b, b' ' | b'\t')).len()))
}

fn after_separator(p: *const u8) -> *mut u8 {
    match first_bytes(p, 1) {
        [b'|' | b'\n'] => p.wrapping_add(1).cast_mut(),
        _ => ptr::null_mut(),
    }
}
/// # Safety
/// `pp` points to a NUL-terminated text; it is moved past the command `cmd` and the blanks after it.
pub unsafe fn reovim_cmd_checkforcmd(pp: *mut *mut u8, cmd: &[u8], min: i32) -> bool {
    // SAFETY: Caller guarantees `pp` and `*pp` are valid, and that `*pp` ends in a NUL.
    unsafe {
        // Most commands differ at the second letter: do not look at the rest of those.
        if min > 1 && **pp != 0 && Some(&*(*pp).add(1)) != cmd.get(1) {
            return false;
        }
        let input = first_bytes(*pp, cmd.len() + 1);
        if let Some(matched) = checkforcmd_match(input, cmd, min) {
            *pp = reovim_text_skipwhite((*pp).add(matched));
            true
        } else {
            false
        }
    }
}
/// The command index when the text at `p` starts with one of the one-letter commands.
pub(crate) fn reovim_cmd_one_letter(p: *const u8) -> Option<i32> {
    // They start with one of two letters: do not look at the rest of any other command.
    if !matches!(first_bytes(p, 1), [b'k' | b's']) {
        return None;
    }
    match_one_letter_cmd(first_bytes(p, 5)).map(|command| match command {
        OneLetterCmd::Mark => ids()[0],
        OneLetterCmd::Substitute => ids()[1],
    })
}
pub extern "C" fn reovim_cmd_has_expr_args(id: i32) -> bool {
    super::ex_docmd_retired::reovim_ex_argument_ids[6..=10].contains(&id)
}
/// # Safety
/// Input is writable through NUL; compose implements the existing Native Unicode policy.
/// Unescapes a leading backslash-escaped Ex argument in-place within `buf`
/// (which includes its terminating NUL byte) and returns the byte offset of
/// the argument's end.
fn skip_arg_unescape_with(buf: &mut [u8], char_len: impl Fn(&[u8]) -> usize) -> usize {
    let mut pos = 0usize;
    while pos < buf.len() && buf[pos] != 0 && !space(buf[pos]) && buf[pos] != b'\\' {
        let step = char_len(&buf[pos..]).max(1);
        pos = (pos + step).min(buf.len());
    }
    if pos >= buf.len() || buf[pos] == 0 || space(buf[pos]) {
        return pos;
    }
    let mut src = pos;
    let mut dst = pos;
    while src < buf.len() && buf[src] != 0 && !space(buf[src]) {
        if buf[src] == b'\\' && buf.get(src + 1).is_some_and(|&b| b != 0) {
            src += 1;
        }
        let step = char_len(&buf[src..]).max(1).min(buf.len() - src);
        if dst != src {
            buf.copy_within(src..src + step, dst);
        }
        src += step;
        dst += step;
    }
    if dst != src {
        // Shift the untouched suffix once, including its terminating NUL.
        let suffix_nul = buf[src..]
            .iter()
            .position(|&b| b == 0)
            .map_or(buf.len() - src, |i| i + 1);
        buf.copy_within(src..src + suffix_nul, dst);
        // Repeated Native STRMOVE leaves each removed trailing byte zeroed.
        let removed = src - dst;
        let zero_start = dst + suffix_nul;
        let zero_end = (zero_start + removed).min(buf.len());
        buf[zero_start..zero_end].fill(0);
    }
    dst
}

pub unsafe fn reovim_cmd_skip_arg(p: *mut u8, remove: bool) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated mutable C string `p`.
    unsafe {
        let total = CStr::from_ptr(p.cast()).to_bytes_with_nul().len();
        let buf = core::slice::from_raw_parts_mut(p, total);
        let char_len = |s: &[u8]| utfc_ptr2len(s.as_ptr()) as usize;
        let end = if remove {
            skip_arg_unescape_with(buf, char_len)
        } else {
            reovim_base::ex_scan::skip_argument(buf)
        };
        p.add(end)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArgCmdTarget {
    Dollar,
    Slice(usize),
}

fn parse_argcmd_with(
    buf: &mut [u8],
    char_len: impl Fn(&[u8]) -> usize,
) -> Option<(ArgCmdTarget, usize)> {
    if buf.first().copied() != Some(b'+') {
        return None;
    }
    let rest = &mut buf[1..];
    let (target, mut next) = if rest.first().is_none_or(|&b| b == 0 || space(b)) {
        (ArgCmdTarget::Dollar, 1)
    } else {
        let arg_end = 1 + skip_arg_unescape_with(rest, char_len);
        let next = if buf.get(arg_end).is_some_and(|&b| b != 0) {
            buf[arg_end] = 0;
            arg_end + 1
        } else {
            arg_end
        };
        (ArgCmdTarget::Slice(1), next)
    };
    next += skipwhite_offset(&buf[next..]);
    Some((target, next))
}

fn parse_cmd_flags(bytes: &[u8]) -> (i32, usize) {
    let mut flags = 0;
    let mut pos = 0;
    while let Some(&b) = bytes.get(pos) {
        let Some(flag) = parse_cmd_flag(b) else {
            break;
        };
        flags |= flag;
        pos += 1;
        pos += skipwhite_offset(&bytes[pos..]);
    }
    (flags, pos)
}

fn should_parse_bang(cmdidx: i32, first_byte: u8) -> bool {
    first_byte == b'!' && !ids()[1..4].contains(&cmdidx)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedRegister {
    regname: i32,
    expr_offset: Option<usize>,
    advance: usize,
}

/// `EX_REGSTR`: the command takes a register name.
const EX_REGSTR: u32 = 0x200;

fn parse_register_arg(
    cmdidx: i32,
    argt: u32,
    bytes: &[u8],
    valid_reg: impl Fn(i32, bool) -> bool,
) -> Option<ParsedRegister> {
    let &reg = bytes.first()?;
    if argt & EX_REGSTR == 0
        || (cmdidx < 0 && reg == b'=')
        || (argt & 0x400 != 0 && reg.is_ascii_digit())
    {
        return None;
    }
    let allow_unnamed = cmdidx >= 0 && cmdidx != ids()[4] && cmdidx != ids()[5];
    if !valid_reg(i32::from(reg as i8), allow_unnamed) {
        return None;
    }
    let rest = &bytes[1..];
    if reg == b'=' && !rest.is_empty() {
        Some(ParsedRegister {
            regname: i32::from(reg),
            expr_offset: Some(1),
            advance: bytes.len(),
        })
    } else {
        Some(ParsedRegister {
            regname: i32::from(reg),
            expr_offset: None,
            advance: 1 + skipwhite_offset(rest),
        })
    }
}

fn parse_argopt_with(
    eap: &mut Exarg,
    buf: &mut [u8],
    arg_to_cmd_offset: impl FnOnce() -> i32,
) -> (bool, Option<usize>) {
    let nul_len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let bytes = &buf[..nul_len];
    if bytes.starts_with(b"bin") || bytes.starts_with(b"nobin") {
        let start = if bytes[0] == b'n' {
            eap.force_bin = 2;
            2
        } else {
            eap.force_bin = 1;
            0
        };
        let Some(matched) = checkforcmd_match(&bytes[start..], b"binary", 3) else {
            return (false, None);
        };
        let next = start + matched;
        return (true, Some(next + skipwhite_offset(&bytes[next..])));
    }
    if bytes.starts_with(b"edit") && !bytes.get(4).is_some_and(u8::is_ascii_alphabetic) {
        eap.read_edit = 1;
        return (true, Some(4 + skipwhite_offset(&bytes[4..])));
    }
    if bytes.first() == Some(&b'p') && !bytes.get(1).is_some_and(u8::is_ascii_alphabetic) {
        eap.mkdir_p = 1;
        return (true, Some(1 + skipwhite_offset(&bytes[1..])));
    }
    let Some((val_start, opt_kind)) = parse_value_argopt(bytes) else {
        return (false, None);
    };
    let index = arg_to_cmd_offset() + val_start as i32;
    match opt_kind {
        ValueArgOpt::FileFormat => eap.force_ff = index,
        ValueArgOpt::Encoding => eap.force_enc = index,
        ValueArgOpt::Bad => {}
    }
    let val_end = val_start + reovim_base::ex_scan::skip_argument(&buf[val_start..]);
    let next_arg = val_end + skipwhite_offset(&buf[val_end..]);
    if val_end < buf.len() {
        buf[val_end] = 0;
    }
    let val = &mut buf[val_start..val_end];
    match opt_kind {
        ValueArgOpt::FileFormat => {
            if !is_valid_fileformat(val) {
                return (false, Some(next_arg));
            }
            eap.force_ff = i32::from(val[0]);
        }
        ValueArgOpt::Encoding => val.make_ascii_lowercase(),
        ValueArgOpt::Bad => {
            if !reovim_cmd_get_bad_opt(val, eap) {
                return (false, Some(next_arg));
            }
        }
    }
    (true, Some(next_arg))
}

/// # Safety
/// Writable argument and pointer slot follow getargcmd's Native contract.
pub unsafe fn reovim_cmd_getargcmd(pp: *mut *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `pp` and `*pp` point to a mutable NUL-terminated C string.
    unsafe {
        let p = *pp;
        let total = CStr::from_ptr(p.cast()).to_bytes_with_nul().len();
        let buf = core::slice::from_raw_parts_mut(p, total);
        let char_len = |s: &[u8]| utfc_ptr2len(s.as_ptr()) as usize;
        let Some((target, next)) = parse_argcmd_with(buf, char_len) else {
            return ptr::null_mut();
        };
        *pp = p.add(next);
        match target {
            ArgCmdTarget::Dollar => self::dollar(),
            ArgCmdTarget::Slice(start) => p.add(start),
        }
    }
}
/// # Safety
/// Command fields and host offsets follow the Native Ex argument layout.
pub(crate) fn reovim_cmd_get_flags(e: *mut c_void) {
    // SAFETY: Caller guarantees `e` is a valid `Exarg` pointer with a NUL-terminated `arg`.
    unsafe {
        let e = &mut *e.cast::<Exarg>();
        let bytes = leading(e.arg, |b| {
            parse_cmd_flag(b).is_some() || matches!(b, b' ' | b'\t')
        });
        let (flags, consumed) = parse_cmd_flags(bytes);
        e.flags |= flags;
        e.arg = e.arg.add(consumed);
    }
}
/// # Safety
/// Native command IDs and writable argument slot are valid.
pub(crate) fn reovim_cmd_parse_bang(e: *const c_void, pp: *mut *mut u8) -> bool {
    // SAFETY: Caller guarantees `e` is a valid `Exarg` and `*pp` is a valid non-null C string pointer.
    unsafe {
        let e = &*e.cast::<Exarg>();
        let p = *pp;
        if should_parse_bang(e.cmdidx, *p) {
            *pp = p.add(1);
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Register callbacks preserve ownership of the duplicated expression string.
pub unsafe extern "C-unwind" fn reovim_cmd_parse_register(e: *mut c_void) {
    // SAFETY: Caller guarantees `e` is a valid `Exarg` with a NUL-terminated `arg` pointer.
    unsafe {
        let e = &mut *e.cast::<Exarg>();
        if e.argt & EX_REGSTR == 0 {
            return;
        }
        let bytes = CStr::from_ptr(e.arg.cast()).to_bytes();
        let Some(parsed) = parse_register_arg(e.cmdidx, e.argt, bytes, |reg, allow| {
            super::ex_docmd_retired::valid_yank_reg(reg, allow)
        }) else {
            return;
        };
        e.regname = parsed.regname;
        if let Some(expr_offset) = parsed.expr_offset
            && e.skip == 0
        {
            super::ex_docmd_retired::set_expr_line(reovim_xstrdup(e.arg.add(expr_offset)));
        }
        e.arg = e.arg.add(parsed.advance);
    }
}
/// Parses a `++bad=<val>` option value from `bytes` and stores it in `e.bad_char`.
pub(crate) fn reovim_cmd_get_bad_opt(bytes: &[u8], e: &mut Exarg) -> bool {
    let Some(value) = parse_bad_opt(bytes) else {
        return false;
    };
    e.bad_char = value;
    true
}
/// # Safety
/// Index is nonnegative; returned static strings are borrowed and must not be mutated.
pub unsafe extern "C-unwind" fn reovim_cmd_get_bad_name(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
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
pub unsafe extern "C-unwind" fn reovim_cmd_get_argopt_name(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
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
pub unsafe fn reovim_cmd_getargopt(e: *mut c_void) -> i32 {
    // SAFETY: `e` is a live `exarg_T` pointer with a mutable NUL-terminated command string.
    unsafe {
        let eap = &mut *e.cast::<Exarg>();
        let p = eap.arg.add(2);
        let total = CStr::from_ptr(p.cast()).to_bytes_with_nul().len();
        let buf = core::slice::from_raw_parts_mut(p, total);
        let cmd = eap.cmd;
        let (ok, next_arg) = parse_argopt_with(eap, buf, || p.offset_from(cmd) as i32);
        if let Some(offset) = next_arg {
            eap.arg = p.add(offset);
        }
        i32::from(ok)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ArgCmdTarget, Exarg, OneLetterCmd, ParsedRegister, ValueArgOpt, checkforcmd_match,
        first_bytes, ids, is_valid_fileformat, leading, match_one_letter_cmd, parse_argcmd_with,
        parse_argopt_with, parse_bad_opt, parse_cmd_flag, parse_cmd_flags, parse_register_arg,
        parse_value_argopt, reovim_cmd_check_nextcmd, reovim_cmd_find_nextcmd,
        reovim_cmd_get_bad_opt, should_parse_bang,
    };
    use core::ptr;

    fn utf8_char_len(s: &[u8]) -> usize {
        core::str::from_utf8(s)
            .ok()
            .and_then(|t| t.chars().next().map(char::len_utf8))
            .unwrap_or(1)
    }

    fn dummy_exarg() -> Exarg {
        Exarg {
            arg: ptr::null_mut(),
            args: ptr::null_mut(),
            arglens: ptr::null_mut(),
            argc: 0,
            nextcmd: ptr::null_mut(),
            cmd: ptr::null_mut(),
            cmdlinep: ptr::null_mut(),
            cmdline_tofree: ptr::null_mut(),
            cmdidx: 0,
            argt: 0,
            skip: 0,
            forceit: 0,
            addr_count: 0,
            line1: 0,
            line2: 0,
            addr_type: 0,
            flags: 0,
            do_ecmd_cmd: ptr::null_mut(),
            do_ecmd_lnum: 0,
            append: 0,
            usefilter: 0,
            amount: 0,
            regname: 0,
            force_bin: 0,
            read_edit: 0,
            mkdir_p: 0,
            force_ff: 0,
            force_enc: 0,
            bad_char: 0,
            useridx: 0,
            errmsg: ptr::null_mut(),
            ea_getline: ptr::null(),
            cookie: ptr::null_mut(),
            cstack: ptr::null_mut(),
            line_end: ptr::null_mut(),
            line_kept: ptr::null_mut(),
        }
    }

    #[test]
    fn find_and_check_nextcmd() {
        let offset = |text: &core::ffi::CStr, next: *mut u8| {
            (!next.is_null()).then(|| next.addr() - text.as_ptr().addr())
        };
        let find =
            |text: &core::ffi::CStr| offset(text, reovim_cmd_find_nextcmd(text.as_ptr().cast()));
        assert_eq!(find(c"echo 1 | echo 2"), Some(8));
        assert_eq!(find(c"echo 1\necho 2"), Some(7));
        assert_eq!(find(c"echo 1"), None);

        let check = |text: &core::ffi::CStr| {
            offset(
                text,
                reovim_cmd_check_nextcmd(text.as_ptr().cast_mut().cast()),
            )
        };
        assert_eq!(check(c" \t|next"), Some(3));
        assert_eq!(check(c"\nnext"), Some(1));
        assert_eq!(check(c"  foo|bar"), None);
        assert_eq!(check(c"   "), None);
    }

    #[test]
    fn leading_and_next_takes_one_byte_more() {
        let word = |text: &'static core::ffi::CStr| {
            super::leading_and_next(text.as_ptr().cast(), |b| b.is_ascii_alphabetic())
        };
        assert_eq!(word(c"let x"), b"let ");
        assert_eq!(word(c"let"), b"let");
        assert_eq!(word(c"=x"), b"=");
        assert_eq!(word(c""), b"");
    }

    #[test]
    fn leading_and_first_bytes_stop_at_the_nul() {
        let text = c"12ab".as_ptr().cast();
        assert_eq!(leading(text, |b| b.is_ascii_digit()), b"12");
        assert_eq!(leading(text, |_| true), b"12ab");
        assert_eq!(first_bytes(text, 3), b"12a");
        assert_eq!(first_bytes(text, 9), b"12ab");
        assert_eq!(first_bytes(text, 0), b"");
    }

    #[test]
    fn checkforcmd_matches_abbreviations() {
        assert_eq!(checkforcmd_match(b"sil! foo", b"silent", 3), Some(3));
        assert_eq!(checkforcmd_match(b"silent \t foo", b"silent", 3), Some(6));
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

    #[test]
    fn skip_arg_scan_and_unescape_handle_escapes_and_suffix() {
        use super::skip_arg_unescape_with;

        let mut buf = b"foo\\ bar\\ baz next\0".to_vec();
        let end = skip_arg_unescape_with(&mut buf, utf8_char_len);
        assert_eq!(end, 11);
        assert_eq!(&buf[..end], b"foo bar baz");
        assert_eq!(&buf[end..end + 6], b" next\0");
        assert_eq!(&buf[end + 6..], &[0, 0]);
    }

    #[test]
    fn parse_cmd_flags_accumulates_and_skips_whitespace() {
        assert_eq!(parse_cmd_flags(b"l \tp# rest"), (7, 5));
        assert_eq!(parse_cmd_flags(b"rest"), (0, 0));
        assert_eq!(parse_cmd_flags(b""), (0, 0));
    }

    #[test]
    fn should_parse_bang_respects_command_exceptions() {
        assert!(should_parse_bang(ids()[0], b'!'));
        assert!(!should_parse_bang(ids()[1], b'!'));
        assert!(!should_parse_bang(ids()[2], b'!'));
        assert!(!should_parse_bang(ids()[3], b'!'));
        assert!(!should_parse_bang(ids()[0], b'x'));
    }

    #[test]
    fn parse_register_arg_handles_expr_and_named_registers() {
        assert_eq!(
            parse_register_arg(0, 0x200, b"a \trest", |_, allow| allow),
            Some(ParsedRegister {
                regname: i32::from(b'a'),
                expr_offset: None,
                advance: 3,
            })
        );
        assert_eq!(
            parse_register_arg(0, 0x200, b"=1+2", |_, allow| allow),
            Some(ParsedRegister {
                regname: i32::from(b'='),
                expr_offset: Some(1),
                advance: 4,
            })
        );
        assert_eq!(parse_register_arg(-1, 0x200, b"=1+2", |_, _| true), None);
        assert_eq!(parse_register_arg(0, 0x600, b"1 rest", |_, _| true), None);
        assert_eq!(
            parse_register_arg(ids()[4], 0x200, b"a rest", |_, allow| !allow),
            Some(ParsedRegister {
                regname: i32::from(b'a'),
                expr_offset: None,
                advance: 2,
            })
        );
    }

    #[test]
    fn parse_argcmd_with_handles_dollar_and_escaped_commands() {
        let mut plain = b"file\0".to_vec();
        assert_eq!(parse_argcmd_with(&mut plain, utf8_char_len), None);

        let mut dollar = b"+  \tfile\0".to_vec();
        assert_eq!(
            parse_argcmd_with(&mut dollar, utf8_char_len),
            Some((ArgCmdTarget::Dollar, 4))
        );

        let mut escaped = b"+echo\\ 1  file\0".to_vec();
        assert_eq!(
            parse_argcmd_with(&mut escaped, utf8_char_len),
            Some((ArgCmdTarget::Slice(1), 10))
        );
        assert_eq!(&escaped[1..7], b"echo 1");
        assert_eq!(escaped[7], 0);
        assert_eq!(&escaped[10..14], b"file");
    }

    #[test]
    fn reovim_cmd_get_bad_opt_and_parse_argopt_update_exarg() {
        let mut e = dummy_exarg();
        assert!(reovim_cmd_get_bad_opt(b"drop", &mut e));
        assert_eq!(e.bad_char, -2);
        assert!(!reovim_cmd_get_bad_opt(b"bogus", &mut e));

        let mut bin_e = dummy_exarg();
        let mut bin_buf = b"nobin  file\0".to_vec();
        assert_eq!(
            parse_argopt_with(&mut bin_e, &mut bin_buf, || 0),
            (true, Some(7))
        );
        assert_eq!(bin_e.force_bin, 2);

        let mut edit_e = dummy_exarg();
        let mut edit_buf = b"edit\t file\0".to_vec();
        assert_eq!(
            parse_argopt_with(&mut edit_e, &mut edit_buf, || 0),
            (true, Some(6))
        );
        assert_eq!(edit_e.read_edit, 1);

        let mut ff_e = dummy_exarg();
        let mut ff_buf = b"ff=unix file\0".to_vec();
        assert_eq!(
            parse_argopt_with(&mut ff_e, &mut ff_buf, || 10),
            (true, Some(8))
        );
        assert_eq!(ff_e.force_ff, i32::from(b'u'));
        assert_eq!(ff_buf[7], 0);

        let mut bad_ff_e = dummy_exarg();
        let mut bad_ff_buf = b"ff=crlf file\0".to_vec();
        assert_eq!(
            parse_argopt_with(&mut bad_ff_e, &mut bad_ff_buf, || 10),
            (false, Some(8))
        );
        assert_eq!(bad_ff_e.force_ff, 13);

        let mut enc_e = dummy_exarg();
        let mut enc_buf = b"enc=UTF-8\0".to_vec();
        assert_eq!(
            parse_argopt_with(&mut enc_e, &mut enc_buf, || 5),
            (true, Some(9))
        );
        assert_eq!(enc_e.force_enc, 9);
        assert_eq!(&enc_buf[4..9], b"utf-8");

        let mut bad_e = dummy_exarg();
        let mut bad_buf = b"bad=keep file\0".to_vec();
        assert_eq!(
            parse_argopt_with(&mut bad_e, &mut bad_buf, || 0),
            (true, Some(9))
        );
        assert_eq!(bad_e.bad_char, -1);
    }
}
