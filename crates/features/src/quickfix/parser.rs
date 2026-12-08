//! Errorformat grammar compiles directly into the canonical regex owner.
use crate::regex::Prog;
use core::ptr;
const COMPILE_FLAGS: i32 = 3;
const COMMAND_SIZE: usize = 1024;

pub struct Format {
    pub program: *mut Prog,
    pub captures: [i8; 14],
    pub prefix: i8,
    pub flags: i8,
    pub continue_here: i32,
}

impl Drop for Format {
    fn drop(&mut self) {
        if !self.program.is_null() {
            // SAFETY: `self.program` was compiled by `reovim_vim_regcomp` and is uniquely owned here.
            unsafe { crate::regex::boundaries::reovim_regex_free_program(self.program) };
            self.program = ptr::null_mut();
        }
    }
}

pub struct Fields {
    pub filename: Vec<u8>,
    pub buffer: i32,
    pub module: Vec<u8>,
    pub message: Vec<u8>,
    pub line: i32,
    pub end_line: i32,
    pub column: i32,
    pub end_column: i32,
    pub visual: bool,
    pub pattern: Vec<u8>,
    pub number: i32,
    pub kind: i8,
    pub user: *mut crate::value::Value,
    pub valid: bool,
}

impl Fields {
    /// Allocates owned NUL-terminated working buffers for `'errorformat'` parsing.
    pub(super) fn new() -> Self {
        Self {
            filename: vec![0u8; COMMAND_SIZE + 1],
            buffer: 0,
            module: vec![0u8; COMMAND_SIZE + 1],
            message: vec![0u8; COMMAND_SIZE + 1],
            line: 0,
            end_line: 0,
            column: 0,
            end_column: 0,
            visual: false,
            pattern: vec![0u8; COMMAND_SIZE + 1],
            number: -1,
            kind: 0,
            user: ptr::null_mut(),
            valid: false,
        }
    }

    #[inline]
    pub(super) fn clear_filename(&mut self) {
        if let Some(first) = self.filename.first_mut() {
            *first = 0;
        }
    }

    #[inline]
    pub(super) fn has_filename(&self) -> bool {
        self.filename.first().copied().unwrap_or(0) != 0
    }

    #[inline]
    pub(super) fn has_message(&self) -> bool {
        self.message.first().copied().unwrap_or(0) != 0
    }

    #[inline]
    pub(super) fn filename_ptr(&mut self) -> *mut u8 {
        self.filename.as_mut_ptr()
    }

    #[inline]
    pub(super) fn module_ptr(&mut self) -> *mut u8 {
        self.module.as_mut_ptr()
    }

    #[inline]
    pub(super) fn message_ptr(&mut self) -> *mut u8 {
        self.message.as_mut_ptr()
    }

    #[inline]
    pub(super) fn pattern_ptr(&mut self) -> *mut u8 {
        self.pattern.as_mut_ptr()
    }

    /// Copies `src` into `self.message` (growing if needed), always NUL-terminating.
    pub(super) fn copy_message(&mut self, src: &[u8]) {
        if src.len() >= self.message.len() {
            self.message.resize(src.len() + 1, 0);
        }
        copy_cstr_bounded(&mut self.message, src);
    }

    /// Resets per-line fields before testing a candidate `Format`.
    pub(super) fn reset_for_match(&mut self, multiscan: bool) {
        self.clear_filename();
        self.buffer = 0;
        if let Some(first) = self.module.first_mut() {
            *first = 0;
        }
        if let Some(first) = self.pattern.first_mut() {
            *first = 0;
        }
        if !multiscan && let Some(first) = self.message.first_mut() {
            *first = 0;
        }
        self.line = 0;
        self.end_line = 0;
        self.column = 0;
        self.end_column = 0;
        self.visual = false;
        self.number = -1;
        self.kind = 0;
    }

    /// Records a non-matching line as an invalid entry carrying the raw line text.
    pub(super) fn set_nomatch(&mut self, src: &[u8]) {
        self.clear_filename();
        self.line = 0;
        self.valid = false;
        self.copy_message(src);
    }
}
fn format_parser_error(code: i32, c: u8) -> Option<Vec<u8>> {
    let (prefix, suffix): (&[u8], &[u8]) = match code {
        372 => (b"E372: Too many %", b" in format string"),
        373 => (b"E373: Unexpected %", b" in format string"),
        374 => return Some(b"E374: Missing ] in format string".to_vec()),
        375 => (b"E375: Unsupported %", b" in format string"),
        376 => (b"E376: Invalid %", b" in format string prefix"),
        377 => (b"E377: Invalid %", b" in format string"),
        378 => return Some(b"E378: 'errorformat' contains no pattern".to_vec()),
        _ => return None,
    };
    let mut out = Vec::with_capacity(prefix.len() + 1 + suffix.len());
    out.extend_from_slice(prefix);
    out.push(c);
    out.extend_from_slice(suffix);
    Some(out)
}

unsafe fn parser_error(code: i32, c: i32) {
    if let Some(msg) = format_parser_error(code, c as u8) {
        // SAFETY: `semsg_bytes` formats a valid byte slice on the editor main thread.
        unsafe { crate::message::semsg_bytes(&msg) };
    }
}
const CODES: &[u8; 14] = b"fbnlecktmrpvso";
const PATTERNS: [&[u8]; 14] = [
    b".\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b"\\d\\+",
    b".",
    b".\\+",
    b".*",
    b"[-\t .]*",
    b"\\d\\+",
    b".\\+",
    b".\\+",
];
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct EfmState {
    captures: [i8; 14],
    prefix: i8,
    flags: i8,
    continue_here: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EfmError {
    code: i32,
    ch: i32,
}

fn byte_at(slice: &[u8], index: usize) -> u8 {
    slice.get(index).copied().unwrap_or(0)
}

fn efm_specifier_safe(
    code_byte: u8,
    next_byte: u8,
    state: &mut EfmState,
    index: usize,
    round: i32,
    out: &mut Vec<u8>,
) -> Result<(), EfmError> {
    if state.captures[index] != 0 {
        return Err(EfmError {
            code: 372,
            ch: i32::from(code_byte),
        });
    }
    if (index != 0 && index < 9 && b"DXOPQ".contains(&(state.prefix as u8)))
        || (index == 9 && !b"OPQ".contains(&(state.prefix as u8)))
    {
        return Err(EfmError {
            code: 373,
            ch: i32::from(code_byte),
        });
    }
    state.captures[index] = round.wrapping_add(1) as i8;
    out.extend_from_slice(b"\\(");
    if code_byte == b'f' && next_byte != 0 {
        out.extend_from_slice(if !matches!(next_byte, b'\\' | b'%') {
            b".\\{-1,}"
        } else {
            b"\\f\\+"
        });
    } else {
        out.extend_from_slice(PATTERNS[index]);
    }
    out.extend_from_slice(b"\\)");
    Ok(())
}

fn efm_scanf_safe(
    full: &[u8],
    pos: &mut usize,
    end: usize,
    out: &mut Vec<u8>,
) -> Result<(), EfmError> {
    let mut i = *pos;
    let first = byte_at(full, i);
    if !matches!(first, b'[' | b'\\') {
        return Err(EfmError {
            code: 375,
            ch: i32::from(first),
        });
    }
    out.push(first);
    if first == b'[' {
        if byte_at(full, i + 1) == b'^' {
            i += 1;
            out.push(byte_at(full, i));
        }
        if i < end {
            i += 1;
            out.push(byte_at(full, i));
            while i < end {
                i += 1;
                let b = byte_at(full, i);
                out.push(b);
                if b == b']' {
                    break;
                }
            }
            if i == end {
                return Err(EfmError { code: 374, ch: 0 });
            }
        }
    } else if i < end {
        i += 1;
        out.push(byte_at(full, i));
    }
    out.extend_from_slice(b"\\+");
    *pos = i;
    Ok(())
}

fn efm_prefix_safe(full: &[u8], pos: &mut usize, state: &mut EfmState) -> Result<(), EfmError> {
    let mut i = *pos;
    let mut b = byte_at(full, i);
    if matches!(b, b'+' | b'-') {
        state.flags = b as i8;
        i += 1;
        b = byte_at(full, i);
    }
    if b"DXAEWINCZGOPQ".contains(&b) {
        state.prefix = b as i8;
        *pos = i;
        Ok(())
    } else {
        Err(EfmError {
            code: 376,
            ch: i32::from(b),
        })
    }
}

fn compile_efm_pattern(full: &[u8], len: usize, state: &mut EfmState) -> Result<Vec<u8>, EfmError> {
    let mut out = Vec::with_capacity(len * 2 + 16);
    out.push(b'^');
    let mut round = 0;
    let mut i = 0;
    while i < len {
        let mut b = byte_at(full, i);
        if b == b'%' {
            i += 1;
            let code = byte_at(full, i);
            if let Some(idx) = CODES.iter().position(|&c| c == code) {
                efm_specifier_safe(code, byte_at(full, i + 1), state, idx, round, &mut out)?;
                round += 1;
            } else if code == b'*' {
                i += 1;
                efm_scanf_safe(full, &mut i, len, &mut out)?;
            } else if b"%\\.^$~[".contains(&code) {
                out.push(code);
            } else if code == b'#' {
                out.push(b'*');
            } else if code == b'>' {
                state.continue_here = 1;
            } else if i == 1 {
                efm_prefix_safe(full, &mut i, state)?;
            } else {
                return Err(EfmError {
                    code: 377,
                    ch: i32::from(code),
                });
            }
        } else {
            if b == b'\\' && i + 1 < len {
                i += 1;
                b = byte_at(full, i);
            } else if b".*^$~[".contains(&b) {
                out.push(b'\\');
            }
            if b != 0 {
                out.push(b);
            }
        }
        i += 1;
    }
    out.push(b'$');
    Ok(out)
}

fn efm_part_length(input: &[u8]) -> usize {
    let mut i = 0;
    while i < input.len() {
        match input[i] {
            b',' => break,
            b'\\' => {
                i += 1;
                if i < input.len() {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    i
}

/// Pure Safe Rust `%p` pointer-line visual column calculation (1-based, 8-column tab stops).
pub(crate) fn pointer_visual_column(span: &[u8]) -> i32 {
    let mut col: i32 = 0;
    for &b in span {
        col += 1;
        if b == b'\t' {
            col += 7;
            col -= col % 8;
        }
    }
    col + 1
}

/// Pure Safe Rust `%s` quickfix search pattern formatter (`^\V<span[..cap]>\$`) with trailing NUL.
/// Returns the written byte length excluding the NUL terminator.
pub(crate) fn format_search_pattern(span: &[u8], out: &mut [u8]) -> usize {
    if out.len() < 6 {
        if let Some(first) = out.first_mut() {
            *first = 0;
        }
        return 0;
    }
    let max_body = out.len() - 6;
    let body_len = span
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(span.len())
        .min(max_body);
    out[..3].copy_from_slice(b"^\\V");
    out[3..3 + body_len].copy_from_slice(&span[..body_len]);
    out[3 + body_len] = b'\\';
    out[4 + body_len] = b'$';
    out[5 + body_len] = 0;
    5 + body_len
}

/// Pure Safe Rust bounded C-string append into a NUL-terminated buffer (`out`).
/// Returns the new NUL-terminated byte length.
pub(crate) fn append_cstr_bounded(dst: &mut [u8], src: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let cur_len = dst.iter().position(|&b| b == 0).unwrap_or(dst.len() - 1);
    let src_len = src.iter().position(|&b| b == 0).unwrap_or(src.len());
    let avail = (dst.len() - 1).saturating_sub(cur_len);
    let take = src_len.min(avail);
    dst[cur_len..cur_len + take].copy_from_slice(&src[..take]);
    let new_len = cur_len + take;
    dst[new_len] = 0;
    new_len
}

/// Pure Safe Rust replacement for C `atol(p) as i32` on a NUL-terminated byte slice.
pub(crate) fn parse_c_i32(bytes: &[u8]) -> i32 {
    let mut idx = 0;
    while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        idx += 1;
    }
    let neg = if idx < bytes.len() && bytes[idx] == b'-' {
        idx += 1;
        true
    } else {
        if idx < bytes.len() && bytes[idx] == b'+' {
            idx += 1;
        }
        false
    };
    let mut acc: i64 = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        acc = acc
            .wrapping_mul(10)
            .wrapping_add(i64::from(bytes[idx] - b'0'));
        idx += 1;
    }
    if neg {
        acc.wrapping_neg() as i32
    } else {
        acc as i32
    }
}

/// Pure Safe Rust bounded C-string copy into a NUL-terminated buffer (`dst`),
/// stopping at the first NUL byte in `src` or `dst.len() - 1`.
pub(crate) fn copy_cstr_bounded(dst: &mut [u8], src: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let copied = src
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(src.len())
        .min(dst.len() - 1);
    dst[..copied].copy_from_slice(&src[..copied]);
    dst[copied] = 0;
    copied
}

/// Compiles a NUL-terminated `'errorformat'` string into an owned `Vec<Format>`.
/// Returns `None` on empty option or regex compilation error (freeing any compiled entries via `Drop`).
///
/// # Safety
/// `input` is a valid NUL-terminated `'errorformat'` string on the editor main thread.
pub(super) unsafe fn parse_efm_list(mut input: *mut u8) -> Option<Vec<Format>> {
    // SAFETY: `input` is a valid NUL-terminated string on the editor main thread.
    unsafe {
        let mut formats = Vec::new();
        let mut saw_any = false;
        while *input != 0 {
            saw_any = true;
            let remaining = core::ffi::CStr::from_ptr(input.cast()).to_bytes();
            let len = efm_part_length(remaining);
            let mut state = EfmState::default();
            let compiled = match compile_efm_pattern(remaining, len, &mut state) {
                Ok(mut pat) => {
                    pat.push(0);
                    pat
                }
                Err(err) => {
                    parser_error(err.code, err.ch);
                    return None;
                }
            };
            let program =
                crate::regex::reovim_vim_regcomp(compiled.as_ptr().cast_mut(), COMPILE_FLAGS);
            if program.is_null() {
                return None;
            }
            formats.push(Format {
                program,
                captures: state.captures,
                prefix: state.prefix,
                flags: state.flags,
                continue_here: state.continue_here,
            });
            input = crate::options::reovim_skip_to_option_part(input.add(len));
        }
        // The empty-pattern error only applies to an initially empty option, not parse failures.
        if !saw_any {
            parser_error(378, 0);
            return None;
        }
        Some(formats)
    }
}

unsafe fn field(
    m: &crate::regex::Match,
    index: i32,
    f: &mut Fields,
    code: usize,
    prefix: i32,
) -> i32 {
    // SAFETY: `m` is a completed regex match over a live NUL-terminated input buffer.
    unsafe {
        let p = m.start[index as usize];
        let end = m.end[index as usize];
        if p.is_null() {
            return 0;
        }
        match code {
            0 => {
                if end.is_null() {
                    return 0;
                }
                let c = *end;
                *end = 0;
                crate::environment::expand::reovim_expand_env_esc(
                    p,
                    f.filename_ptr(),
                    COMMAND_SIZE as i32,
                    false,
                    false,
                    ptr::null(),
                );
                *end = c;
                if b"OPQ".contains(&(prefix as u8))
                    && !crate::filesystem::reovim_os_path_exists(f.filename_ptr())
                {
                    return 0;
                }
            }
            1 => {
                let n = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes());
                if crate::value::window::reovim_buflist_findnr(n).is_null() {
                    return 0;
                }
                f.buffer = n;
            }
            2 => f.number = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes()),
            3 => f.line = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes()),
            4 => f.end_line = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes()),
            5 => f.column = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes()),
            6 => f.end_column = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes()),
            7 => f.kind = *p as i8,
            8 => {
                if end.is_null() {
                    return 0;
                }
                let span = core::slice::from_raw_parts(p, end.offset_from(p) as usize);
                f.copy_message(span);
            }
            10 => {
                if end.is_null() {
                    return 0;
                }
                let span = core::slice::from_raw_parts(p, end.offset_from(p) as usize);
                f.column = pointer_visual_column(span);
                f.visual = true;
            }
            11 => {
                f.column = parse_c_i32(core::ffi::CStr::from_ptr(p.cast()).to_bytes());
                f.visual = true;
            }
            12 => {
                if end.is_null() {
                    return 0;
                }
                let span = core::slice::from_raw_parts(p, end.offset_from(p) as usize);
                format_search_pattern(span, &mut f.pattern);
            }
            13 => {
                if end.is_null() {
                    return 0;
                }
                let span = core::slice::from_raw_parts(p, end.offset_from(p) as usize);
                let cap = f.module.len().min(COMMAND_SIZE);
                append_cstr_bounded(&mut f.module[..cap], span);
            }
            _ => unreachable!(),
        }
        1
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn extract(
    input: &[u8],
    fmt: &Format,
    m: &crate::regex::Match,
    f: &mut Fields,
    multiline: bool,
    multiscan: bool,
    out: &mut *mut u8,
) -> i32 {
    // SAFETY: `m` is a completed regex match over `input`.
    unsafe {
        let prefix = fmt.prefix as u8;
        if matches!(prefix, b'C' | b'Z') && !multiline {
            return 0;
        }
        f.kind = if b"EWIN".contains(&prefix) {
            prefix as i8
        } else {
            0
        };
        for i in 0..14 {
            let n = i32::from(fmt.captures[i]);
            let status = if i == 0 && n > 0 {
                field(m, n, f, 0, i32::from(prefix))
            } else if i == 8 {
                if fmt.flags == b'+' as i8 && !multiscan {
                    f.copy_message(input);
                    1
                } else if n > 0 {
                    field(m, n, f, 8, 0)
                } else {
                    1
                }
            } else if i == 9 && n > 0 {
                let p = m.start[n as usize];
                if p.is_null() {
                    0
                } else {
                    *out = p;
                    1
                }
            } else if n > 0 {
                field(m, n, f, i, 0)
            } else {
                1
            };
            if status != 1 {
                return status;
            }
        }
        1
    }
}

/// Matches `input` (mutable NUL-terminated buffer of `len` bytes) against `fmt`, populating `fields`.
///
/// # Safety
/// `input` is a valid mutable NUL-terminated buffer of at least `len` bytes.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn parse_fields(
    input: *mut u8,
    len: usize,
    fmt: &mut Format,
    fields: &mut Fields,
    multiline: bool,
    multiscan: bool,
    tail: &mut *mut u8,
) -> i32 {
    // SAFETY: `input` is a valid mutable NUL-terminated buffer of at least `len` bytes.
    unsafe {
        if multiscan && !b"OPQ".contains(&(fmt.prefix as u8)) {
            return 0;
        }
        fields.reset_for_match(multiscan);
        *tail = ptr::null_mut();
        let mut m = crate::regex::Match {
            prog: fmt.program,
            start: [ptr::null_mut(); 10],
            end: [ptr::null_mut(); 10],
            col: 0,
            ic: true,
        };
        let matched = crate::regex::boundaries::reovim_regex_exec(&raw mut m, input, 0);
        fmt.program = m.prog;
        if matched {
            let input_slice = if len == 0 || input.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(input, len)
            };
            extract(input_slice, fmt, &m, fields, multiline, multiscan, tail)
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EfmError, EfmState, append_cstr_bounded, compile_efm_pattern, copy_cstr_bounded,
        efm_part_length, format_search_pattern, parse_c_i32, pointer_visual_column,
    };

    #[test]
    fn pointer_visual_column_expands_tabs_to_8_col_stops() {
        assert_eq!(pointer_visual_column(b""), 1);
        assert_eq!(pointer_visual_column(b"   "), 4);
        assert_eq!(pointer_visual_column(b"\t"), 9);
        assert_eq!(pointer_visual_column(b"ab\tc"), 10);
        assert_eq!(pointer_visual_column(b"\t\t"), 17);
    }

    #[test]
    fn format_search_pattern_and_append_cstr_bounded_respect_caps() {
        let mut pat = [0xAAu8; 16];
        let n = format_search_pattern(b"foo", &mut pat);
        assert_eq!(&pat[..n], b"^\\Vfoo\\$");
        assert_eq!(pat[n], 0);

        let mut small = [0xAAu8; 8];
        let n2 = format_search_pattern(b"abcdef", &mut small);
        assert_eq!(&small[..n2], b"^\\Vab\\$");
        assert_eq!(small[n2], 0);

        let mut dst = [0u8; 8];
        assert_eq!(append_cstr_bounded(&mut dst, b"mod"), 3);
        assert_eq!(&dst[..4], b"mod\0");
        assert_eq!(append_cstr_bounded(&mut dst, b"_abcdef"), 7);
        assert_eq!(&dst[..8], b"mod_abc\0");
    }

    #[test]
    fn efm_part_length_respects_backslash_escaped_commas() {
        assert_eq!(efm_part_length(b""), 0);
        assert_eq!(efm_part_length(b"%f:%l:%m,%f:%m"), 8);
        assert_eq!(efm_part_length(b"foo\\,bar,baz"), 8);
        assert_eq!(efm_part_length(b"foo\\\\,bar"), 5);
        assert_eq!(efm_part_length(b"trailing\\"), 9);
    }

    #[test]
    fn efm_compile_pattern_builds_regex_and_reports_errors() {
        let mut state = EfmState::default();
        let regex = compile_efm_pattern(b"%f:%l:%c: %m", 12, &mut state).unwrap();
        assert_eq!(
            regex,
            b"^\\(.\\{-1,}\\):\\(\\d\\+\\):\\(\\d\\+\\): \\(.\\+\\)$"
        );
        assert_eq!(state.captures[0], 1); // %f
        assert_eq!(state.captures[3], 2); // %l
        assert_eq!(state.captures[5], 3); // %c
        assert_eq!(state.captures[8], 4); // %m

        let mut dup_state = EfmState::default();
        assert_eq!(
            compile_efm_pattern(b"%l:%l", 5, &mut dup_state),
            Err(EfmError {
                code: 372,
                ch: i32::from(b'l')
            })
        );

        let mut bracket_state = EfmState::default();
        assert_eq!(
            compile_efm_pattern(b"%*[a-z", 6, &mut bracket_state),
            Err(EfmError { code: 374, ch: 0 })
        );

        let mut prefix_state = EfmState::default();
        let prefixed = compile_efm_pattern(b"%-Gignore.%#", 12, &mut prefix_state).unwrap();
        assert_eq!(prefixed, b"^ignore\\.*$");
        assert_eq!(prefix_state.flags, b'-' as i8);
        assert_eq!(prefix_state.prefix, b'G' as i8);
    }

    #[test]
    fn parse_c_i32_and_copy_cstr_bounded_match_c_semantics() {
        assert_eq!(parse_c_i32(b""), 0);
        assert_eq!(parse_c_i32(b"42"), 42);
        assert_eq!(parse_c_i32(b" \t+123abc"), 123);
        assert_eq!(parse_c_i32(b" -99:rest"), -99);
        assert_eq!(parse_c_i32(b"abc"), 0);

        let mut dst = [0xAAu8; 6];
        assert_eq!(copy_cstr_bounded(&mut dst, b"hello"), 5);
        assert_eq!(&dst, b"hello\0");
        assert_eq!(copy_cstr_bounded(&mut dst, b"ab\0cd"), 2);
        assert_eq!(&dst[..3], b"ab\0");
        assert_eq!(copy_cstr_bounded(&mut dst, b"0123456789"), 5);
        assert_eq!(&dst, b"01234\0");
        assert_eq!(copy_cstr_bounded(&mut [], b"x"), 0);
    }

    #[test]
    fn format_parser_error_formats_known_codes_and_ignores_unknown() {
        assert_eq!(
            super::format_parser_error(372, b'f'),
            Some(b"E372: Too many %f in format string".to_vec())
        );
        assert_eq!(
            super::format_parser_error(374, 0),
            Some(b"E374: Missing ] in format string".to_vec())
        );
        assert_eq!(
            super::format_parser_error(378, 0),
            Some(b"E378: 'errorformat' contains no pattern".to_vec())
        );
        assert_eq!(super::format_parser_error(999, b'x'), None);
    }

    #[test]
    fn fields_owned_buffers_copy_grow_reset_and_nomatch() {
        let mut f = super::Fields::new();
        assert!(!f.has_filename());
        assert!(!f.has_message());

        let big = vec![b'x'; 2048];
        f.copy_message(&big);
        assert!(f.has_message());
        assert_eq!(&f.message[..2048], big.as_slice());
        assert_eq!(f.message[2048], 0);

        f.line = 42;
        f.valid = true;
        f.set_nomatch(b"raw line");
        assert!(!f.has_filename());
        assert_eq!(f.line, 0);
        assert!(!f.valid);
        assert_eq!(&f.message[..9], b"raw line\0");

        f.reset_for_match(true);
        assert_eq!(&f.message[..9], b"raw line\0");
        f.reset_for_match(false);
        assert!(!f.has_message());
        assert_eq!(f.number, -1);
    }
}
