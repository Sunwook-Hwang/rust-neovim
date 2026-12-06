//! Replacement ownership, substitute flags and shell redirection builders.
use super::ex_cmds_retired::substitution_native as native;
pub use crate::value::abi_types::Replacement;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xrealloc},
    garray::string_len,
    text::{reovim_text_skiptowhite, reovim_text_strlcat, reovim_text_strlcpy},
};
use core::{ptr, slice};
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub do_all: bool,
    pub do_ask: bool,
    pub do_count: bool,
    pub do_error: bool,
    pub do_print: bool,
    pub do_list: bool,
    pub do_number: bool,
    pub do_ic: i32,
}

/// Format `fmt` into `out`, replacing the first `%s` with `value` and `%%` with `%`,
/// always NUL-terminating when `out` is non-empty. Returns the number of bytes written
/// excluding the trailing NUL.
pub(crate) fn format_percent_s_slice(out: &mut [u8], fmt: &[u8], value: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let max = out.len() - 1;
    let mut written = 0usize;
    let mut i = 0usize;
    let mut replaced = false;
    while i < fmt.len() && written < max {
        if fmt[i] == b'%' && i + 1 < fmt.len() && fmt[i + 1] == b'%' {
            out[written] = b'%';
            written += 1;
            i += 2;
        } else if !replaced && fmt[i] == b'%' && i + 1 < fmt.len() && fmt[i + 1] == b's' {
            let take = value.len().min(max - written);
            out[written..written + take].copy_from_slice(&value[..take]);
            written += take;
            replaced = true;
            i += 2;
        } else {
            out[written] = fmt[i];
            written += 1;
            i += 1;
        }
    }
    out[written] = 0;
    written
}

/// Format `" <opt> <name>\0"` into `out`, truncating to `out.len() - 1` bytes plus NUL.
/// Returns the number of bytes written excluding the trailing NUL.
pub(crate) fn format_redir_pair_slice(out: &mut [u8], opt: &[u8], name: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let max = out.len() - 1;
    let mut written = 0usize;
    let push_bytes = |src: &[u8], dst: &mut [u8], w: &mut usize| {
        let take = src.len().min(max - *w);
        dst[*w..*w + take].copy_from_slice(&src[..take]);
        *w += take;
    };
    push_bytes(b" ", out, &mut written);
    push_bytes(opt, out, &mut written);
    push_bytes(b" ", out, &mut written);
    push_bytes(name, out, &mut written);
    out[written] = 0;
    written
}

/// Return `true` if `opt` contains an unescaped `%s` placeholder (skipping `%%`).
pub(crate) fn has_percent_s(opt: &[u8]) -> bool {
    let mut i = 0usize;
    while i < opt.len() {
        if opt[i] != b'%' {
            i += 1;
            continue;
        }
        if i + 1 < opt.len() {
            if opt[i + 1] == b's' {
                return true;
            }
            if opt[i + 1] == b'%' {
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    false
}

/// Append a shell redirection (`opt` + `name`) onto the NUL-terminated string already in `buf`.
pub(crate) fn append_redir_slice(buf: &mut [u8], opt: &[u8], name: &[u8]) {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if end >= buf.len() {
        return;
    }
    if has_percent_s(opt) {
        if end + 1 >= buf.len() {
            buf[end] = 0;
            return;
        }
        buf[end] = b' ';
        format_percent_s_slice(&mut buf[end + 1..], opt, name);
    } else {
        format_redir_pair_slice(&mut buf[end..], opt, name);
    }
}

/// Parse `:substitute` flags from `cmd`, updating `flags` and returning
/// `(consumed_bytes, optional_pattern_override)`.
pub(crate) fn parse_sub_flags(
    cmd: &[u8],
    flags: &mut Flags,
    global_default: bool,
    r_pattern_id: i32,
) -> (usize, Option<i32>) {
    let mut i = 0usize;
    let mut pattern_override = None;
    if cmd.first() == Some(&b'&') {
        i = 1;
    } else {
        flags.do_all = global_default;
        flags.do_ask = false;
        flags.do_error = true;
        flags.do_print = false;
        flags.do_list = false;
        flags.do_count = false;
        flags.do_number = false;
        flags.do_ic = 0;
    }
    while i < cmd.len() {
        match cmd[i] {
            b'g' => flags.do_all = !flags.do_all,
            b'c' => flags.do_ask = !flags.do_ask,
            b'n' => flags.do_count = true,
            b'e' => flags.do_error = !flags.do_error,
            b'r' => pattern_override = Some(r_pattern_id),
            b'p' => flags.do_print = true,
            b'#' => {
                flags.do_print = true;
                flags.do_number = true;
            }
            b'l' => {
                flags.do_print = true;
                flags.do_list = true;
            }
            b'i' => flags.do_ic = 1,
            b'I' => flags.do_ic = 2,
            _ => break,
        }
        i += 1;
    }
    if flags.do_count {
        flags.do_ask = false;
    }
    (i, pattern_override)
}

/// Parse trailing `:vimgrep` flags (`g`, `j`, `f`) and return `(consumed_bytes, flag_mask)`.
pub(crate) fn parse_vimgrep_flags(
    tail: &[u8],
    g_flag: i32,
    j_flag: i32,
    f_flag: i32,
) -> (usize, i32) {
    let mut i = 0usize;
    let mut mask = 0i32;
    while i < tail.len() {
        match tail[i] {
            b'g' => mask |= g_flag,
            b'j' => mask |= j_flag,
            b'f' => mask |= f_flag,
            _ => break,
        }
        i += 1;
    }
    (i, mask)
}

unsafe fn id(i: usize) -> i32 {
    // SAFETY: Caller passes a valid index into the static substitution ID table.
    unsafe { *native::ids().add(i) }
}
unsafe fn prefix(p: *const u8, b: &[u8]) -> bool {
    // SAFETY: `p` is a NUL-terminated C string; we check length before comparing bytes.
    unsafe {
        let len = string_len(p);
        slice::from_raw_parts(p, len).starts_with(b)
    }
}
/// # Safety
/// Replacement points to readable storage; the returned value retains Native borrowed ownership.
pub(crate) unsafe extern "C" fn reovim_sub_get(output: *mut Replacement) {
    unsafe {
        *output = *native::replacement();
    }
}
/// # Safety
/// Transferred string is allocated; unchanged additional_data is retained without freeing.
pub(crate) unsafe extern "C" fn reovim_sub_set(sub: Replacement) {
    unsafe {
        reovim_xfree((*native::replacement()).sub.cast());
        if sub.additional_data != (*native::replacement()).additional_data {
            reovim_xfree((*native::replacement()).additional_data);
        }
        *native::replacement() = sub;
    }
}
/// # Safety
/// Capacity and needed_len satisfy Native signed-size preconditions; allocation is writable.
pub(crate) unsafe extern "C" fn reovim_sub_grow(
    start: *mut *mut u8,
    capacity: *mut i32,
    mut needed: i32,
) -> *mut u8 {
    unsafe {
        if (*start).is_null() {
            *capacity = needed + 50;
            *start = reovim_xcalloc(1, *capacity as usize).cast();
            **start = 0;
            *start
        } else {
            let len = string_len(*start);
            needed += len as i32;
            if needed > *capacity {
                let previous = *capacity as usize;
                *capacity = needed + 50;
                let added = *capacity as usize - previous;
                *start = reovim_xrealloc((*start).cast(), *capacity as usize).cast();
                ptr::write_bytes((*start).add(previous), 0, added);
            }
            (*start).add(len)
        }
    }
}
/// # Safety
/// Flags and pattern selector are writable and command is terminated.
pub(crate) unsafe extern "C" fn reovim_sub_flags(
    cmd: *mut u8,
    f: *mut Flags,
    pattern: *mut i32,
) -> *mut u8 {
    // SAFETY: `cmd` is NUL-terminated, `f` and `pattern` are valid writable pointers.
    unsafe {
        let len = string_len(cmd);
        let cmd_bytes = slice::from_raw_parts(cmd, len);
        let (consumed, pat) =
            parse_sub_flags(cmd_bytes, &mut *f, *native::global_default() != 0, id(0));
        if let Some(p) = pat {
            *pattern = p;
        }
        cmd.add(consumed)
    }
}
fn is_valid_sub_delimiter(c: i32) -> bool {
    !u8::try_from(c).is_ok_and(|b| b.is_ascii_alphabetic())
}

/// # Safety
/// Delimiter follows Native ctype input requirements (unsigned byte or EOF).
pub(crate) unsafe extern "C-unwind" fn reovim_sub_delimiter(c: i32) -> i32 {
    if !is_valid_sub_delimiter(c) {
        // SAFETY: `emsg` takes a static NUL-terminated error string.
        unsafe {
            crate::message::emsg(
                c"E146: Regular expressions can't be delimited by letters"
                    .as_ptr()
                    .cast(),
            );
        }
        0
    } else {
        1
    }
}
/// # Safety
/// Replacement is writable through NUL and the composed-character service preserves Native stepping.
pub(crate) unsafe extern "C" fn reovim_sub_skip(mut p: *mut u8, delimiter: i32) -> *mut u8 {
    unsafe {
        while *p != 0 {
            if i32::from(*p as i8) == delimiter {
                *p = 0;
                return p.add(1);
            }
            if *p == b'\\' && *p.add(1) != 0 {
                p = p.add(1);
            }
            p = p.add(crate::os_shell::utfc_ptr2len(p) as usize);
        }
        p
    }
}
/// # Safety
/// Pattern is writable and optional output/flags slots follow Native caller contracts.
pub(crate) unsafe extern "C" fn reovim_vimgrep_pattern(
    mut p: *mut u8,
    subject: *mut *mut u8,
    flags: *mut i32,
) -> *mut u8 {
    unsafe {
        if super::ex_cmds_retired::vim_isIDc(i32::from(*p)) {
            if !subject.is_null() {
                *subject = p;
            }
            p = reovim_text_skiptowhite(p);
            if !subject.is_null() && *p != 0 {
                *p = 0;
                p = p.add(1);
            }
        } else {
            if !subject.is_null() {
                *subject = p.add(1);
            }
            let c = i32::from(*p);
            p = crate::regex::reovim_skip_regexp_ex(
                p.add(1),
                c,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if i32::from(*p as i8) != c {
                return ptr::null_mut();
            }
            if !subject.is_null() {
                *p = 0;
            }
            p = p.add(1);
            let tail = slice::from_raw_parts(p, string_len(p));
            let (consumed, mask) = parse_vimgrep_flags(tail, id(1), id(2), id(3));
            if !flags.is_null() {
                *flags |= mask;
            }
            p = p.add(consumed);
        }
        p
    }
}
/// # Safety
/// Shell command is terminated and rem_backslash observes current Native option state.
pub(crate) unsafe extern "C" fn reovim_filter_pipe(cmd: *const u8) -> *mut u8 {
    unsafe {
        let mut quoted = false;
        let mut p = cmd;
        while *p != 0 {
            if !quoted && *p == b'|' {
                return p.cast_mut();
            }
            if *p == b'"' {
                quoted = !quoted;
            } else if super::ex_cmds_retired::rem_backslash(p) {
                p = p.add(1);
            }
            p = p.add(1);
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Shell redirection format satisfies the original printf contract; output has buflen capacity.
pub(crate) unsafe extern "C" fn reovim_filter_append_redir(
    buf: *mut u8,
    len: usize,
    opt: *const u8,
    name: *const u8,
) {
    // SAFETY: `buf` has `len` writable bytes; `opt` and `name` are NUL-terminated C strings.
    unsafe {
        let out = slice::from_raw_parts_mut(buf, len);
        let opt_bytes = slice::from_raw_parts(opt, string_len(opt));
        let name_bytes = slice::from_raw_parts(name, string_len(name));
        append_redir_slice(out, opt_bytes, name_bytes);
    }
}

pub(crate) use reovim_filter_append_redir as append_redir;
/// # Safety
/// Previous command global and error service retain Native contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_filter_has_previous() -> i32 {
    unsafe {
        if (*native::previous()).is_null() {
            crate::message::emsg(c"E34: No previous command".as_ptr().cast());
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Shell globals and input strings remain readable across Native allocation callbacks.
pub(crate) unsafe extern "C" fn reovim_filter_command(
    cmd: *mut u8,
    input: *mut u8,
    output: *mut u8,
    do_in: bool,
) -> *mut u8 {
    unsafe {
        let fish = cfg!(unix)
            && prefix(
                super::ex_cmds_retired::invocation_path_tail(*native::shell(), ptr::null_mut()),
                b"fish",
            );
        let pwsh = prefix(
            super::ex_cmds_retired::invocation_path_tail(*native::shell(), ptr::null_mut()),
            b"pwsh",
        ) || prefix(
            super::ex_cmds_retired::invocation_path_tail(*native::shell(), ptr::null_mut()),
            b"powershell",
        );
        let mut len = string_len(cmd) + 1;
        len += if fish {
            b"begin; ; end".len()
        } else if !pwsh {
            2
        } else {
            0
        };
        if !input.is_null() {
            len += string_len(input)
                + if pwsh {
                    b"& { Get-Content  | &  }".len() + 6
                } else {
                    b" {  <  } ".len()
                };
        }
        if do_in && pwsh {
            len += b" $input | \0".len();
        }
        if !output.is_null() {
            len += string_len(output) + string_len(*native::shell_redir()) + 2;
        }
        let buf = reovim_xmalloc(len).cast::<u8>();
        if pwsh {
            if !input.is_null() {
                reovim_text_strlcpy(buf, c"& { Get-Content ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, input, len - 1);
                reovim_text_strlcat(buf, c" | & ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, cmd, len - 1);
                reovim_text_strlcat(buf, c" }".as_ptr().cast(), len - 1);
            } else if do_in {
                reovim_text_strlcpy(buf, c" $input | ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, cmd, len);
            } else {
                reovim_text_strlcpy(buf, cmd, len);
            }
        } else if cfg!(unix) {
            if !input.is_null() || !output.is_null() {
                let fmt = if fish {
                    b"begin; %s; end".as_slice()
                } else {
                    b"(%s)".as_slice()
                };
                format_percent_s_slice(
                    slice::from_raw_parts_mut(buf, len),
                    fmt,
                    slice::from_raw_parts(cmd, string_len(cmd)),
                );
            } else {
                reovim_text_strlcpy(buf, cmd, len);
            }
            if !input.is_null() {
                reovim_text_strlcat(buf, c" < ".as_ptr().cast(), len - 1);
                reovim_text_strlcat(buf, input, len - 1);
            }
        } else {
            reovim_text_strlcpy(buf, cmd, len);
            if !input.is_null() {
                if **native::shell_quote() == 0 {
                    let pipe = reovim_filter_pipe(buf);
                    if !pipe.is_null() {
                        *pipe = 0;
                    }
                }
                reovim_text_strlcat(buf, c" < ".as_ptr().cast(), len);
                reovim_text_strlcat(buf, input, len);
                if **native::shell_quote() == 0 {
                    let pipe = reovim_filter_pipe(cmd);
                    if !pipe.is_null() {
                        reovim_text_strlcat(buf, c" ".as_ptr().cast(), len - 1);
                        reovim_text_strlcat(buf, pipe, len - 1);
                    }
                }
            }
        }
        if !output.is_null() {
            reovim_filter_append_redir(buf, len, *native::shell_redir(), output);
        }
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cstr_prefix(buf: &[u8]) -> &[u8] {
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        &buf[..len]
    }

    #[test]
    fn format_percent_s_replaces_first_and_escapes_percent() {
        let mut buf = [0u8; 32];
        let n = format_percent_s_slice(&mut buf, b"2>&1 | tee %% %s %s", b"out.txt");
        assert_eq!(cstr_prefix(&buf), b"2>&1 | tee % out.txt %s");
        assert_eq!(n, b"2>&1 | tee % out.txt %s".len());
    }

    #[test]
    fn format_percent_s_truncates_and_nul_terminates() {
        let mut buf = [0xAAu8; 8];
        let n = format_percent_s_slice(&mut buf, b"(%s)", b"abcdefghi");
        assert_eq!(n, 7);
        assert_eq!(&buf, b"(abcdef\0");

        let mut empty: [u8; 0] = [];
        assert_eq!(format_percent_s_slice(&mut empty, b"%s", b"x"), 0);
    }

    #[test]
    fn format_redir_pair_writes_spaced_pair_and_truncates() {
        let mut buf = [0u8; 20];
        let n = format_redir_pair_slice(&mut buf, b">", b"/tmp/out");
        assert_eq!(cstr_prefix(&buf), b" > /tmp/out");
        assert_eq!(n, 11);

        let mut small = [0xFFu8; 6];
        let n = format_redir_pair_slice(&mut small, b">>", b"/tmp/file");
        assert_eq!(n, 5);
        assert_eq!(&small, b" >> /\0");
    }

    #[test]
    fn has_percent_s_handles_escaped_percent_and_trailing_percent() {
        assert!(has_percent_s(b"> %s 2>&1"));
        assert!(!has_percent_s(b"> %%s 2>&1"));
        assert!(has_percent_s(b"%%%s"));
        assert!(!has_percent_s(b">"));
        assert!(!has_percent_s(b"trailing%"));
    }

    #[test]
    fn append_redir_uses_percent_s_or_pair_mode() {
        let mut buf = [0u8; 40];
        buf[..4].copy_from_slice(b"sort");
        append_redir_slice(&mut buf, b"> %s 2>&1", b"out.log");
        assert_eq!(cstr_prefix(&buf), b"sort > out.log 2>&1");

        let mut buf2 = [0u8; 40];
        buf2[..4].copy_from_slice(b"sort");
        append_redir_slice(&mut buf2, b">", b"out.log");
        assert_eq!(cstr_prefix(&buf2), b"sort > out.log");
    }

    #[test]
    fn parse_sub_flags_resets_toggles_and_clears_ask_on_count() {
        let mut f = Flags::default();
        let (n, pat) = parse_sub_flags(b"gcer#liI tail", &mut f, false, 7);
        assert_eq!(n, 8);
        assert_eq!(pat, Some(7));
        assert!(f.do_all);
        assert!(f.do_ask);
        assert!(!f.do_error);
        assert!(f.do_print);
        assert!(f.do_number);
        assert!(f.do_list);
        assert_eq!(f.do_ic, 2);

        // Leading '&' preserves prior flags; 'n' forces do_ask = false.
        let (n2, pat2) = parse_sub_flags(b"&n", &mut f, false, 7);
        assert_eq!(n2, 2);
        assert_eq!(pat2, None);
        assert!(f.do_all);
        assert!(f.do_count);
        assert!(!f.do_ask);

        // global_default = true toggled off by 'g'.
        let (n3, _) = parse_sub_flags(b"g", &mut f, true, 7);
        assert_eq!(n3, 1);
        assert!(!f.do_all);
        assert!(f.do_error);
    }

    #[test]
    fn parse_vimgrep_flags_accumulates_bits_until_other_byte() {
        assert_eq!(parse_vimgrep_flags(b"gjf rest", 1, 2, 4), (3, 7));
        assert_eq!(parse_vimgrep_flags(b"jj", 1, 2, 4), (2, 2));
        assert_eq!(parse_vimgrep_flags(b" foo", 1, 2, 4), (0, 0));
    }

    #[test]
    fn is_valid_sub_delimiter_rejects_ascii_letters_and_allows_punctuation() {
        assert!(!is_valid_sub_delimiter(i32::from(b'a')));
        assert!(!is_valid_sub_delimiter(i32::from(b'Z')));
        assert!(is_valid_sub_delimiter(i32::from(b'/')));
        assert!(is_valid_sub_delimiter(i32::from(b'#')));
        assert!(is_valid_sub_delimiter(i32::from(b'0')));
        assert!(is_valid_sub_delimiter(-1));
    }
}
