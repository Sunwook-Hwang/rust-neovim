//! Autocommand metadata and bounded argument parsing retain Native event identities.
use crate::script::api_object::ApiString;
use core::{
    ffi::{CStr, c_void},
    fmt::Write,
};
#[repr(C)]
pub struct EventName {
    pub length: usize,
    pub name: *const u8,
    pub event: i32,
}
include!("autocmd/event_lookup.rs");
pub mod commands;
pub mod context;
pub mod dispatch;
pub mod engine;
pub mod execution;
pub mod groups;
pub mod registration;
pub mod registry;
pub mod retired;
pub mod triggers;

fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

pub(super) fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    object.wrapping_byte_add(offset).cast()
}

fn current_buffer_i32(offset: usize) -> i32 {
    // SAFETY: Caller invokes on the main editor thread where `CURRENT_BUFFER` holds an `i32` field at `offset`.
    unsafe { *(*CURRENT_BUFFER).byte_add(offset).cast::<i32>() }
}

pub(crate) fn opt_cstr<'a>(text: *const u8) -> Option<&'a CStr> {
    if text.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees non-null `text` is a valid NUL-terminated C string.
        Some(unsafe { CStr::from_ptr(text.cast()) })
    }
}

pub(crate) fn slice_from_raw<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 || ptr.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `ptr` is valid for `len` bytes.
        unsafe { core::slice::from_raw_parts(ptr, len) }
    }
}

fn is_global_ignored(input: *const u8) -> bool {
    // SAFETY: `IGNORED` points to the live main-thread `p_ei` global.
    unsafe { input == *IGNORED }
}

/// Pure Safe Rust lookup of an autocmd event name (ASCII case-insensitive).
/// Returns the canonical event number (`0..COUNT`), or `COUNT` if unknown.
pub(crate) fn lookup_event(source: &[u8]) -> i32 {
    let (lo, hi) = bucket(source);
    for &idx in &retired::EVENT_HASH[lo..hi] {
        let idx = idx as usize;
        if source.eq_ignore_ascii_case(retired::event_name_bytes(idx)) {
            return retired::EVENT_NAMES[idx].event.abs();
        }
    }
    COUNT
}

/// Pure Safe Rust parser for a single event name from a comma/whitespace/bar-delimited list.
/// Returns `(event_nr, bytes_consumed)` where `bytes_consumed` skips a single trailing `,`.
pub(crate) fn parse_event(input: &[u8]) -> (i32, usize) {
    let end = input
        .iter()
        .position(|&b| white(b) || b == b',' || b == b'|')
        .unwrap_or(input.len());
    let event = lookup_event(&input[..end]);
    let next = if input.get(end) == Some(&b',') {
        end + 1
    } else {
        end
    };
    (event, next)
}

/// Pure Safe Rust evaluation of `'eventignore'` / `'eventignorewin'` for a given event.
pub(crate) fn is_event_ignored(event: i32, input: &[u8], is_global: bool) -> bool {
    let mut result = false;
    let mut pos = 0;
    while pos < input.len() {
        let unignore = input[pos] == b'-';
        if unignore {
            pos += 1;
        }
        let rest = &input[pos..];
        if rest.len() >= 3
            && rest[..3].eq_ignore_ascii_case(b"all")
            && matches!(rest.get(3), None | Some(b','))
        {
            result = (is_global && pos == 0) || retired::EVENT_NAMES[event as usize].event <= 0;
            pos += 3 + usize::from(rest.get(3) == Some(&b','));
        } else {
            let (parsed, adv) = parse_event(rest);
            pos += adv;
            if parsed == event {
                if unignore {
                    return false;
                }
                result = true;
            }
        }
    }
    result
}

/// Pure Safe Rust validator for `'eventignore'` / `'eventignorewin'`.
/// Returns `true` if every entry is valid, `false` otherwise.
pub(crate) fn check_eventignore(input: &[u8], is_local: bool) -> bool {
    let mut rest = input;
    while !rest.is_empty() {
        if rest.len() >= 3
            && rest[..3].eq_ignore_ascii_case(b"all")
            && matches!(rest.get(3), None | Some(b','))
        {
            let adv = 3 + usize::from(rest.get(3) == Some(&b','));
            rest = &rest[adv..];
        } else {
            if rest[0] == b'-' {
                rest = &rest[1..];
            }
            let (event, adv) = parse_event(rest);
            rest = &rest[adv..];
            if event == COUNT || (is_local && retired::EVENT_NAMES[event as usize].event > 0) {
                return false;
            }
        }
    }
    true
}

pub(crate) use reovim_base::text::is_buflocal_pattern;

/// Parsed target of a `<buffer...>` autocmd pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuflocalRef {
    Current,
    Autocmd,
    Number(i32),
    Invalid,
}

/// Pure Safe Rust parser for `<buffer>`, `<buffer=abuf>`, and `<buffer=N>`.
pub(crate) fn parse_buflocal_ref(pat: &[u8]) -> BuflocalRef {
    debug_assert!(is_buflocal_pattern(pat));
    if pat.len() == 8 {
        return BuflocalRef::Current;
    }
    if pat.len() > 9 && pat[7] == b'=' {
        if pat.eq_ignore_ascii_case(b"<buffer=abuf>") {
            return BuflocalRef::Autocmd;
        }
        let digits = &pat[8..pat.len() - 1];
        if digits.iter().all(u8::is_ascii_digit) {
            let n = core::str::from_utf8(digits)
                .ok()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            return BuflocalRef::Number(n);
        }
    }
    BuflocalRef::Invalid
}

/// Pure Safe Rust formatter for `<buffer=N>\0` into a 25-byte buffer.
pub(crate) fn format_buflocal_pat(number: i32, dest: &mut [u8; 25]) {
    struct FixedBuf<'a> {
        buf: &'a mut [u8; 25],
        len: usize,
    }
    impl Write for FixedBuf<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let bytes = s.as_bytes();
            let n = bytes.len().min(24 - self.len);
            self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
            self.len += n;
            Ok(())
        }
    }
    let mut out = FixedBuf { buf: dest, len: 0 };
    let _ = write!(out, "<buffer={number}>");
    out.buf[out.len] = 0;
}

pub(crate) use reovim_state::autocmd_facade::retired::{
    aucmd_span_pattern as pattern_span, aupat_is_buflocal as local_pattern,
};

fn local_number(pattern: &[u8]) -> i32 {
    match parse_buflocal_ref(pattern) {
        BuflocalRef::Current => current_buffer_i32(BUFFER_NUMBER),
        BuflocalRef::Autocmd => reovim_base::editor_globals::autocmd_bufnr(),
        BuflocalRef::Number(n) => n,
        BuflocalRef::Invalid => 0,
    }
}

fn normalize(dest: &mut [u8; 25], pattern: &[u8], number: i32) {
    debug_assert!(is_buflocal_pattern(pattern));
    let number = if number == 0 {
        current_buffer_i32(BUFFER_HANDLE)
    } else {
        number
    };
    format_buflocal_pat(number, dest);
}

/// Pure Safe Rust check for an autocmd flag token followed by ASCII whitespace (`++once`, `++nested`, `nested`).
#[inline]
pub(crate) fn match_flag_prefix(input: &[u8], pat: &[u8]) -> bool {
    input.starts_with(pat) && input.get(pat.len()).copied().is_some_and(white)
}

fn flag(value: &mut bool, command: &mut *mut u8, pattern: &CStr) -> bool {
    // SAFETY: `*command` is a NUL-terminated C string and `pattern` is a static CStr.
    unsafe {
        let pat = pattern.to_bytes();
        let bytes = CStr::from_ptr((*command).cast()).to_bytes();
        if match_flag_prefix(bytes, pat) {
            if *value {
                crate::message::semsg_fmt(
                    c"E983: Duplicate argument: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(pattern.as_ptr().cast())],
                );
                return true;
            }
            *value = true;
            *command = crate::text::reovim_text_skipwhite((*command).add(pat.len()));
        }
        false
    }
}

pub(crate) fn reovim_autocmd_event_parse(
    source: *const u8,
    end: *mut *mut u8,
    _h: *const core::ffi::c_void,
) -> i32 {
    let bytes = opt_cstr(source).map_or(&[][..], CStr::to_bytes);
    let (event, next) = parse_event(bytes);
    // SAFETY: Caller provides a valid `end` out-pointer and `next <= bytes.len()` within `source`.
    unsafe {
        end.write(source.add(next).cast_mut());
    }
    event
}

pub fn reovim_autocmd_event_string(s: ApiString, _h: *const core::ffi::c_void) -> i32 {
    lookup_event(slice_from_raw(s.data, s.size))
}

pub fn reovim_autocmd_event_name(event: i32, _h: *const core::ffi::c_void) -> *const u8 {
    if (0..COUNT).contains(&event) {
        retired::EVENT_NAMES[event as usize].name
    } else {
        c"Unknown".as_ptr().cast()
    }
}

pub fn reovim_autocmd_event_ignored(
    event: i32,
    input: *mut u8,
    _h: *const core::ffi::c_void,
) -> bool {
    let bytes = opt_cstr(input).map_or(&[][..], CStr::to_bytes);
    is_event_ignored(event, bytes, is_global_ignored(input))
}

pub fn reovim_autocmd_check_ignored(input: *mut u8, _h: *const core::ffi::c_void) -> i32 {
    let bytes = opt_cstr(input).map_or(&[][..], CStr::to_bytes);
    i32::from(check_eventignore(bytes, !is_global_ignored(input)))
}

pub fn reovim_autocmd_local_number(
    pattern: *const u8,
    size: i32,
    _h: *const core::ffi::c_void,
) -> i32 {
    local_number(slice_from_raw(pattern, usize::try_from(size).unwrap_or(0)))
}

pub fn reovim_autocmd_normalize(
    dest: *mut u8,
    pattern: *const u8,
    size: i32,
    number: i32,
    _h: *const core::ffi::c_void,
) {
    let slice = slice_from_raw(pattern, usize::try_from(size).unwrap_or(0));
    // SAFETY: Caller provides a writable 25-byte `dest` buffer per `aupat_normalize_buflocal_pat` ABI.
    let out = unsafe { &mut *dest.cast::<[u8; 25]>() };
    normalize(out, slice, number);
}

pub fn reovim_autocmd_supported(event: *const u8, _h: *const core::ffi::c_void) -> bool {
    let bytes = opt_cstr(event).map_or(&[][..], CStr::to_bytes);
    parse_event(bytes).0 != COUNT
}
crate::foundations::layout!(
    reovim_autocmd_metadata_layout,
    EventName {
        length,
        name,
        event
    }
);

// Compile-time values that replaced `MetadataHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&EVENT_NAMES`
pub(crate) const NAMES: *const EventName = (&raw const crate::autocmd::retired::EVENT_NAMES).cast();
/// `NUM_EVENTS`
pub(crate) const COUNT: i32 = crate::autocmd::retired::NUM_EVENTS as i32;
/// `&p_ei`
pub(crate) const IGNORED: *const *mut u8 = crate::startup::globals_retired::p_ei
    .get()
    .cast_const()
    .cast();
/// `&curbuf`
pub(crate) const CURRENT_BUFFER: *const *mut c_void = crate::startup::globals_retired::curbuf
    .get()
    .cast_const()
    .cast();
/// `offsetof(buf_T, b_fnum)`
pub(crate) const BUFFER_NUMBER: usize = 0;
/// `offsetof(buf_T, handle)`
pub(crate) const BUFFER_HANDLE: usize = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_and_parse_event_case_insensitive() {
        let bufread = lookup_event(b"BufRead");
        assert!((0..COUNT).contains(&bufread));
        assert_eq!(lookup_event(b"bufread"), bufread);
        assert_eq!(lookup_event(b"BUFREAD"), bufread);
        assert_eq!(lookup_event(b"NoSuchEvent"), COUNT);
        assert_eq!(lookup_event(b""), COUNT);

        assert_eq!(parse_event(b"BufRead,BufWrite"), (bufread, 8));
        assert_eq!(parse_event(b"BufRead *.rs"), (bufread, 7));
        assert_eq!(parse_event(b"BufRead|echo"), (bufread, 7));
        assert_eq!(parse_event(b"BufRead"), (bufread, 7));
    }

    #[test]
    fn eventignore_check_and_eval() {
        let bufenter = lookup_event(b"BufEnter");
        let bufread = lookup_event(b"BufRead");
        assert!(is_event_ignored(bufread, b"all", true));
        assert!(is_event_ignored(bufread, b"BufRead,BufWrite", true));
        assert!(!is_event_ignored(bufenter, b"BufRead,BufWrite", true));
        assert!(!is_event_ignored(bufread, b"all,-BufRead", true));
        assert!(is_event_ignored(bufenter, b"all,-BufRead", true));

        assert!(check_eventignore(b"", false));
        assert!(check_eventignore(b"all", false));
        assert!(check_eventignore(b"BufRead,-BufWrite", false));
        assert!(!check_eventignore(b"NotAnEvent", false));
    }

    #[test]
    fn pattern_span_bytes_commas_braces_and_escapes() {
        use reovim_base::text::autocmd_pattern_span_bytes as pattern_span_bytes;
        assert_eq!(pattern_span_bytes(b"*.rs,*.ts"), (0, 4));
        assert_eq!(pattern_span_bytes(b",,,*.rs,*.ts"), (3, 4));
        assert_eq!(pattern_span_bytes(b"*.{c,h},*.rs"), (0, 7));
        assert_eq!(pattern_span_bytes(b"a\\,b,c"), (0, 4));
        assert_eq!(pattern_span_bytes(b",,,"), (3, 0));
        assert_eq!(pattern_span_bytes(b""), (0, 0));
    }

    #[test]
    fn buflocal_pattern_parse_and_format() {
        assert!(is_buflocal_pattern(b"<buffer>"));
        assert!(is_buflocal_pattern(b"<buffer=42>"));
        assert!(!is_buflocal_pattern(b"<buf>"));
        assert!(!is_buflocal_pattern(b"<buffer"));

        assert_eq!(parse_buflocal_ref(b"<buffer>"), BuflocalRef::Current);
        assert_eq!(parse_buflocal_ref(b"<buffer=abuf>"), BuflocalRef::Autocmd);
        assert_eq!(parse_buflocal_ref(b"<buffer=ABUF>"), BuflocalRef::Autocmd);
        assert_eq!(parse_buflocal_ref(b"<buffer=42>"), BuflocalRef::Number(42));
        assert_eq!(parse_buflocal_ref(b"<buffer=0>"), BuflocalRef::Number(0));
        assert_eq!(parse_buflocal_ref(b"<buffer=abc>"), BuflocalRef::Invalid);
        assert_eq!(parse_buflocal_ref(b"<buffer=>"), BuflocalRef::Invalid);

        let mut buf = [0xAAu8; 25];
        format_buflocal_pat(42, &mut buf);
        assert_eq!(&buf[..11], b"<buffer=42>");
        assert_eq!(buf[11], 0);
    }

    #[test]
    fn flag_and_nomodeline_prefix_helpers() {
        assert!(match_flag_prefix(b"++once echo hi", b"++once"));
        assert!(match_flag_prefix(b"++once\techo", b"++once"));
        assert!(!match_flag_prefix(b"++once", b"++once"));
        assert!(!match_flag_prefix(b"++oncex echo", b"++once"));

        use reovim_base::text::strip_nomodeline_prefix;
        assert_eq!(strip_nomodeline_prefix(b"<nomodeline>  BufRead"), Some(14));
        assert_eq!(strip_nomodeline_prefix(b"<nomodeline>\tBufRead"), Some(13));
        assert_eq!(strip_nomodeline_prefix(b"<nomodeline>"), Some(12));
        assert_eq!(strip_nomodeline_prefix(b"BufRead"), None);
    }
}
