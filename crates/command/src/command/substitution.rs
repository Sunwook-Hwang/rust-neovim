//! Replacement ownership, substitute flags and shell redirection builders.
use super::ex_cmds_retired::substitution_native as native;
use crate::allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xrealloc};
pub use crate::value::abi_types::Replacement;
use core::{ffi::CStr, ptr, slice};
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

/// Ignore-case override specified by `:substitute` flags (`i` / `I`).
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SubIgnoreCase {
    #[default]
    Default = 0,
    Ignore = 1,
    NoIgnore = 2,
}

impl Flags {
    /// Reset flags to defaults for a fresh `:substitute` invocation.
    pub(crate) fn reset(&mut self, global_default: bool) {
        *self = Self {
            do_all: global_default,
            do_error: true,
            do_ic: SubIgnoreCase::Default as i32,
            ..Self::default()
        };
    }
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
        flags.reset(global_default);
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
            b'i' => flags.do_ic = SubIgnoreCase::Ignore as i32,
            b'I' => flags.do_ic = SubIgnoreCase::NoIgnore as i32,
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

use native::id;

/// Pure Safe Rust scanner for an unquoted `|` pipe separator in a shell command (`reovim_filter_pipe`).
pub(crate) fn find_filter_pipe_offset(cmd: &[u8], rem_bs: impl Fn(&[u8]) -> bool) -> Option<usize> {
    let mut quoted = false;
    let mut i = 0usize;
    while i < cmd.len() {
        let b = cmd[i];
        if !quoted && b == b'|' {
            return Some(i);
        }
        if b == b'"' {
            quoted = !quoted;
        } else if rem_bs(&cmd[i..]) {
            i += 1;
        }
        i += 1;
    }
    None
}

/// Target shell dialect for filter command formatting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FilterShell {
    Powershell,
    UnixFish,
    UnixBourne,
    NonUnix,
}

impl FilterShell {
    pub(crate) fn detect(shell_tail: &[u8], is_unix: bool) -> Self {
        if shell_tail.starts_with(b"pwsh") || shell_tail.starts_with(b"powershell") {
            Self::Powershell
        } else if is_unix {
            if shell_tail.starts_with(b"fish") {
                Self::UnixFish
            } else {
                Self::UnixBourne
            }
        } else {
            Self::NonUnix
        }
    }
}

/// Pure Safe Rust specification for building a shell filter command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FilterCommandSpec<'a> {
    pub shell: FilterShell,
    pub cmd: &'a [u8],
    pub input: Option<&'a [u8]>,
    pub output: Option<&'a [u8]>,
    pub shell_redir: &'a [u8],
    pub pipe_offset: Option<usize>,
    pub do_in: bool,
}

/// Pure Safe Rust shell filter command builder (`reovim_filter_command`).
pub(crate) fn build_filter_command_bytes(spec: FilterCommandSpec<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(spec.cmd.len() + 32);
    match spec.shell {
        FilterShell::Powershell => {
            if let Some(inp) = spec.input {
                out.extend_from_slice(b"& { Get-Content ");
                out.extend_from_slice(inp);
                out.extend_from_slice(b" | & ");
                out.extend_from_slice(spec.cmd);
                out.extend_from_slice(b" }");
            } else if spec.do_in {
                out.extend_from_slice(b" $input | ");
                out.extend_from_slice(spec.cmd);
            } else {
                out.extend_from_slice(spec.cmd);
            }
        }
        FilterShell::UnixFish | FilterShell::UnixBourne => {
            if spec.input.is_some() || spec.output.is_some() {
                if spec.shell == FilterShell::UnixFish {
                    out.extend_from_slice(b"begin; ");
                    out.extend_from_slice(spec.cmd);
                    out.extend_from_slice(b"; end");
                } else {
                    out.push(b'(');
                    out.extend_from_slice(spec.cmd);
                    out.push(b')');
                }
            } else {
                out.extend_from_slice(spec.cmd);
            }
            if let Some(inp) = spec.input {
                out.extend_from_slice(b" < ");
                out.extend_from_slice(inp);
            }
        }
        FilterShell::NonUnix => {
            if let Some(inp) = spec.input {
                let head = spec.pipe_offset.map_or(spec.cmd, |off| &spec.cmd[..off]);
                out.extend_from_slice(head);
                out.extend_from_slice(b" < ");
                out.extend_from_slice(inp);
                if let Some(off) = spec.pipe_offset {
                    out.push(b' ');
                    out.extend_from_slice(&spec.cmd[off..]);
                }
            } else {
                out.extend_from_slice(spec.cmd);
            }
        }
    }
    if let Some(out_path) = spec.output {
        let mut redir_buf = vec![0u8; spec.shell_redir.len() + out_path.len() + 8];
        let redir_len = format_percent_s_slice(&mut redir_buf, spec.shell_redir, out_path);
        if has_percent_s(spec.shell_redir) {
            out.push(b' ');
            out.extend_from_slice(&redir_buf[..redir_len]);
        } else {
            out.push(b' ');
            out.extend_from_slice(spec.shell_redir);
            out.push(b' ');
            out.extend_from_slice(out_path);
        }
    }
    out
}

const SUB_GROW_SLACK: i32 = 50;

/// Growth decision for an `xcalloc`-managed `:substitute` replacement buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubGrowPlan {
    Init {
        new_capacity: i32,
    },
    Keep {
        write_offset: usize,
    },
    Realloc {
        write_offset: usize,
        previous_capacity: usize,
        new_capacity: i32,
    },
}

pub(crate) fn plan_sub_buffer_growth(
    current_len: Option<usize>,
    current_capacity: i32,
    needed: i32,
) -> SubGrowPlan {
    let Some(len) = current_len else {
        return SubGrowPlan::Init {
            new_capacity: needed + SUB_GROW_SLACK,
        };
    };
    let total_needed = needed + len as i32;
    if total_needed > current_capacity {
        SubGrowPlan::Realloc {
            write_offset: len,
            previous_capacity: current_capacity as usize,
            new_capacity: total_needed + SUB_GROW_SLACK,
        }
    } else {
        SubGrowPlan::Keep { write_offset: len }
    }
}

/// Outcome of scanning a `:substitute` replacement string up to its closing delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubSkipOutcome {
    /// Found an unescaped `delimiter` at `delim_offset`; trailing flags start at `next_offset`.
    Delimited {
        delim_offset: usize,
        next_offset: usize,
    },
    /// Reached end of command before finding an unescaped closing `delimiter`.
    Unterminated { end_offset: usize },
}

pub(crate) fn scan_sub_replacement(
    bytes: &[u8],
    delimiter: i32,
    mut cluster_len: impl FnMut(&[u8]) -> usize,
) -> SubSkipOutcome {
    let mut i = 0usize;
    while i < bytes.len() {
        if i32::from(bytes[i] as i8) == delimiter {
            return SubSkipOutcome::Delimited {
                delim_offset: i,
                next_offset: i + 1,
            };
        }
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
        }
        let step = cluster_len(&bytes[i..]).max(1);
        i = (i + step).min(bytes.len());
    }
    SubSkipOutcome::Unterminated { end_offset: i }
}

/// Span of an un-delimited `:vimgrep` identifier word before whitespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IdentWordSpan {
    pub word_end: usize,
    pub next_offset: usize,
    pub has_trailing_space: bool,
}

pub(crate) fn scan_vimgrep_ident_word(bytes: &[u8], terminate: bool) -> IdentWordSpan {
    let word_end = bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    let has_trailing_space = word_end < bytes.len();
    let next_offset = if terminate && has_trailing_space {
        word_end + 1
    } else {
        word_end
    };
    IdentWordSpan {
        word_end,
        next_offset,
        has_trailing_space,
    }
}
/// # Safety
/// Replacement points to readable storage; the returned value retains Native borrowed ownership.
pub unsafe fn reovim_sub_get(output: *mut Replacement) {
    // SAFETY: `output` is a valid writable `Replacement*` and `native::replacement()` is initialized.
    unsafe {
        *output = *native::replacement();
    }
}
/// # Safety
/// Transferred string is allocated; unchanged additional_data is retained without freeing.
pub(crate) fn reovim_sub_set(sub: Replacement) {
    // SAFETY: Main-thread replacement global is initialized; transferred pointers are heap-allocated.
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
pub(crate) fn reovim_sub_grow(start: *mut *mut u8, capacity: *mut i32, needed: i32) -> *mut u8 {
    // SAFETY: `start` and `capacity` are valid writable out-pointers for an `xcalloc`-managed buffer.
    unsafe {
        let current_len =
            (!(*start).is_null()).then(|| CStr::from_ptr((*start).cast()).count_bytes());
        match plan_sub_buffer_growth(current_len, *capacity, needed) {
            SubGrowPlan::Init { new_capacity } => {
                *capacity = new_capacity;
                let buf = reovim_xcalloc(1, new_capacity as usize).cast::<u8>();
                *buf = 0;
                *start = buf;
                buf
            }
            SubGrowPlan::Keep { write_offset } => (*start).add(write_offset),
            SubGrowPlan::Realloc {
                write_offset,
                previous_capacity,
                new_capacity,
            } => {
                *capacity = new_capacity;
                let grown = reovim_xrealloc((*start).cast(), new_capacity as usize).cast::<u8>();
                slice::from_raw_parts_mut(
                    grown.add(previous_capacity),
                    new_capacity as usize - previous_capacity,
                )
                .fill(0);
                *start = grown;
                grown.add(write_offset)
            }
        }
    }
}
/// # Safety
/// Flags and pattern selector are writable and command is terminated.
pub(crate) fn reovim_sub_flags(cmd: *mut u8, f: *mut Flags, pattern: *mut i32) -> *mut u8 {
    // SAFETY: `cmd` is NUL-terminated, `f` and `pattern` are valid writable pointers.
    unsafe {
        let cmd_bytes = CStr::from_ptr(cmd.cast()).to_bytes();
        let (consumed, pat) = parse_sub_flags(
            cmd_bytes,
            &mut *f,
            reovim_base::option_values::GDEFAULT.get(),
            id(0),
        );
        if let Some(p) = pat {
            *pattern = p;
        }
        cmd.add(consumed)
    }
}
fn is_valid_sub_delimiter(c: i32) -> bool {
    !u8::try_from(c).is_ok_and(|b| b.is_ascii_alphabetic())
}

pub(crate) fn reovim_sub_delimiter(c: i32) -> i32 {
    if !is_valid_sub_delimiter(c) {
        crate::message::emsg_cstr(c"E146: Regular expressions can't be delimited by letters");
        0
    } else {
        1
    }
}
/// # Safety
/// Replacement is writable through NUL and the composed-character service preserves Native stepping.
pub(crate) fn reovim_sub_skip(p: *mut u8, delimiter: i32) -> *mut u8 {
    // SAFETY: `p` is a writable NUL-terminated C string.
    unsafe {
        let len = CStr::from_ptr(p.cast()).count_bytes();
        let bytes = slice::from_raw_parts(p, len);
        match scan_sub_replacement(bytes, delimiter, |rest| {
            crate::os_shell::utfc_ptr2len(rest.as_ptr()) as usize
        }) {
            SubSkipOutcome::Delimited {
                delim_offset,
                next_offset,
            } => {
                *p.add(delim_offset) = 0;
                p.add(next_offset)
            }
            SubSkipOutcome::Unterminated { end_offset } => p.add(end_offset),
        }
    }
}
/// # Safety
/// Pattern is writable and optional output/flags slots follow Native caller contracts.
pub(crate) fn reovim_vimgrep_pattern(
    mut p: *mut u8,
    subject: *mut *mut u8,
    flags: *mut i32,
) -> *mut u8 {
    // SAFETY: `p` is a writable NUL-terminated C string; `subject`/`flags` are null or writable.
    unsafe {
        if super::ex_cmds_retired::vim_isIDc(i32::from(*p)) {
            let len = CStr::from_ptr(p.cast()).count_bytes();
            let span = scan_vimgrep_ident_word(slice::from_raw_parts(p, len), !subject.is_null());
            if !subject.is_null() {
                *subject = p;
                if span.has_trailing_space {
                    *p.add(span.word_end) = 0;
                }
            }
            p = p.add(span.next_offset);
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
            let tail = CStr::from_ptr(p.cast()).to_bytes();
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
/// Shell redirection format satisfies the original printf contract; output has buflen capacity.
pub(crate) fn reovim_filter_append_redir(
    buf: *mut u8,
    len: usize,
    opt: *const u8,
    name: *const u8,
) {
    // SAFETY: `buf` has `len` writable bytes; `opt` and `name` are NUL-terminated C strings.
    unsafe {
        let out = slice::from_raw_parts_mut(buf, len);
        let opt_bytes = CStr::from_ptr(opt.cast()).to_bytes();
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        append_redir_slice(out, opt_bytes, name_bytes);
    }
}

pub(crate) use reovim_filter_append_redir as append_redir;
pub(crate) fn reovim_filter_has_previous() -> i32 {
    // SAFETY: Main-thread previous-filter global is initialized.
    let has_previous = unsafe { !(*native::previous()).is_null() };
    if has_previous {
        1
    } else {
        crate::message::emsg_cstr(c"E34: No previous command");
        0
    }
}
/// # Safety
/// Shell globals and input strings remain readable across Native allocation callbacks.
pub(crate) fn reovim_filter_command(
    cmd: *mut u8,
    input: *mut u8,
    output: *mut u8,
    do_in: bool,
) -> *mut u8 {
    // SAFETY: `cmd` and shell globals are NUL-terminated; `input` and `output` are NULL or NUL-terminated.
    unsafe {
        let tail_ptr =
            super::ex_cmds_retired::invocation_path_tail(*native::shell(), ptr::null_mut());
        let shell_tail = CStr::from_ptr(tail_ptr.cast()).to_bytes();
        let cmd_bytes = CStr::from_ptr(cmd.cast()).to_bytes();
        let input_bytes = (!input.is_null()).then(|| CStr::from_ptr(input.cast()).to_bytes());
        let output_bytes = (!output.is_null()).then(|| CStr::from_ptr(output.cast()).to_bytes());
        let shell_redir = CStr::from_ptr((*native::shell_redir()).cast()).to_bytes();
        let shell = FilterShell::detect(shell_tail, cfg!(unix));
        let pipe_offset = if matches!(shell, FilterShell::NonUnix) && **native::shell_quote() == 0 {
            find_filter_pipe_offset(cmd_bytes, |rest| {
                super::ex_cmds_retired::rem_backslash(rest.as_ptr())
            })
        } else {
            None
        };
        let built = build_filter_command_bytes(FilterCommandSpec {
            shell,
            cmd: cmd_bytes,
            input: input_bytes,
            output: output_bytes,
            shell_redir,
            pipe_offset,
            do_in,
        });
        let buf = reovim_xmalloc(built.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(built.as_ptr(), buf, built.len());
        *buf.add(built.len()) = 0;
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

    #[test]
    fn find_filter_pipe_and_build_filter_command_handle_shells() {
        let rem_bs = |s: &[u8]| s.len() >= 2 && s[0] == b'\\';
        assert_eq!(
            find_filter_pipe_offset(b"a \"|\" \\| b | c", rem_bs),
            Some(11)
        );
        assert_eq!(find_filter_pipe_offset(b"sort", rem_bs), None);

        assert_eq!(
            build_filter_command_bytes(FilterCommandSpec {
                shell: FilterShell::detect(b"sh", true),
                cmd: b"sort",
                input: Some(b"in.tmp"),
                output: Some(b"out.tmp"),
                shell_redir: b">%s 2>&1",
                pipe_offset: None,
                do_in: false,
            }),
            b"(sort) < in.tmp >out.tmp 2>&1"
        );
        assert_eq!(
            build_filter_command_bytes(FilterCommandSpec {
                shell: FilterShell::detect(b"fish", true),
                cmd: b"sort",
                input: Some(b"in.tmp"),
                output: None,
                shell_redir: b">",
                pipe_offset: None,
                do_in: false,
            }),
            b"begin; sort; end < in.tmp"
        );
        assert_eq!(
            build_filter_command_bytes(FilterCommandSpec {
                shell: FilterShell::detect(b"pwsh", true),
                cmd: b"sort",
                input: Some(b"in.tmp"),
                output: None,
                shell_redir: b">",
                pipe_offset: None,
                do_in: false,
            }),
            b"& { Get-Content in.tmp | & sort }"
        );
        assert_eq!(
            build_filter_command_bytes(FilterCommandSpec {
                shell: FilterShell::detect(b"cmd.exe", false),
                cmd: b"sort | findstr x",
                input: Some(b"in.tmp"),
                output: None,
                shell_redir: b">",
                pipe_offset: Some(5),
                do_in: false,
            }),
            b"sort  < in.tmp | findstr x"
        );
    }

    #[test]
    fn scan_sub_replacement_handles_escapes_multibyte_and_unterminated() {
        let utf8_len = |s: &[u8]| {
            s.first().map_or(0, |&b| {
                if b < 0x80 {
                    1
                } else if b & 0xE0 == 0xC0 {
                    2
                } else {
                    1
                }
            })
        };
        assert_eq!(
            scan_sub_replacement(b"a\\/b/g", i32::from(b'/'), utf8_len),
            SubSkipOutcome::Delimited {
                delim_offset: 4,
                next_offset: 5,
            }
        );
        assert_eq!(
            scan_sub_replacement(b"a\\\xc3\xa9/g", i32::from(b'/'), utf8_len),
            SubSkipOutcome::Delimited {
                delim_offset: 4,
                next_offset: 5,
            }
        );
        assert_eq!(
            scan_sub_replacement(b"foo\\", i32::from(b'/'), utf8_len),
            SubSkipOutcome::Unterminated { end_offset: 4 }
        );
    }

    #[test]
    fn scan_vimgrep_ident_word_and_sub_buffer_growth_plan() {
        assert_eq!(
            scan_vimgrep_ident_word(b"needle rest", true),
            IdentWordSpan {
                word_end: 6,
                next_offset: 7,
                has_trailing_space: true,
            }
        );
        assert_eq!(
            scan_vimgrep_ident_word(b"needle rest", false),
            IdentWordSpan {
                word_end: 6,
                next_offset: 6,
                has_trailing_space: true,
            }
        );
        assert_eq!(
            scan_vimgrep_ident_word(b"needle", true),
            IdentWordSpan {
                word_end: 6,
                next_offset: 6,
                has_trailing_space: false,
            }
        );

        assert_eq!(
            plan_sub_buffer_growth(None, 0, 12),
            SubGrowPlan::Init { new_capacity: 62 }
        );
        assert_eq!(
            plan_sub_buffer_growth(Some(10), 62, 20),
            SubGrowPlan::Keep { write_offset: 10 }
        );
        assert_eq!(
            plan_sub_buffer_growth(Some(10), 25, 20),
            SubGrowPlan::Realloc {
                write_offset: 10,
                previous_capacity: 25,
                new_capacity: 80,
            }
        );
    }
}
