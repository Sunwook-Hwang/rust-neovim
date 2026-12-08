//! Initialize or reuse a downward/upward search and encode recursive depth limits.
use super::{
    ApiString, CBytes, Context, FullName_save, PATHSEPSTR, StackFrame, cstr_into_cbytes,
    fs_full_name, isalpha, state::*, state_host,
};
use crate::paths::{BACKSLASH, reovim_path_abs_name, reovim_path_tail, separator};
use core::ptr;
use reovim_base::allocation::reovim_xmalloc;
use reovim_base::text::length;
use reovim_base::text_unicode::{reovim_text_strchr, starts};

unsafe fn reset_scratch(s: *mut ApiString, p: *const u8, size: usize) {
    unsafe {
        ptr::copy(p, (*s).data, size);
        *(*s).data.add(size) = 0;
        (*s).size = size;
    }
}
pub unsafe fn append(s: *mut ApiString, p: *const u8, size: usize) {
    unsafe {
        let end = (*s).data.add((*s).size);
        ptr::copy(p, end, size);
        *end.add(size) = 0;
        (*s).size += size;
    }
}
pub fn needs_separator(bytes: &[u8], flags: u32) -> bool {
    bytes
        .last()
        .is_none_or(|&b| !separator(i32::from(b as i8), flags, false))
}

unsafe fn set_stops(ctx: &mut Context, mut walker: *mut u8, flags: u32) {
    // SAFETY: Caller supplies a valid NUL-terminated stopdir list.
    unsafe {
        let state = state_host();
        let scratch = state.scratch;
        while *walker == b';' {
            walker = walker.add(1);
        }
        let mut stops = Vec::new();
        loop {
            let end = reovim_text_strchr(walker, i32::from(b';'));
            let len = if end.is_null() {
                length(walker)
            } else {
                end.offset_from(walker) as usize
            };
            let stop = if *walker != 0
                && !reovim_path_abs_name(walker, flags)
                && len + 1 < state.maxpath
            {
                reset_scratch(scratch, walker, len);
                // The native filename resolver receives the remaining stop list.
                cstr_into_cbytes(FullName_save(walker, len != 0)).unwrap_or_default()
            } else {
                CBytes::from_bytes(core::slice::from_raw_parts(walker, len))
            };
            stops.push(stop);
            if end.is_null() {
                break;
            }
            walker = end.add(1);
        }
        ctx.stops = Some(stops);
    }
}

/// Parses a base-10 integer prefix with C `strtol(..., 10)` whitespace/sign/saturation semantics.
/// Returns `(Some(value), consumed_bytes)` when at least one digit was parsed, or `(None, 0)`.
fn parse_c_decimal_i64(bytes: &[u8]) -> (Option<i64>, usize) {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        match bytes[i] {
            b'-' => {
                neg = true;
                i += 1;
            }
            b'+' => {
                i += 1;
            }
            _ => {}
        }
    }
    let digit_start = i;
    let mut acc: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let digit = i64::from(bytes[i] - b'0');
        acc = if neg {
            acc.saturating_mul(10).saturating_sub(digit)
        } else {
            acc.saturating_mul(10).saturating_add(digit)
        };
        i += 1;
    }
    if i == digit_start {
        (None, 0)
    } else {
        (Some(acc), i)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum WildEncodeResult {
    Complete(Vec<u8>),
    Truncated(Vec<u8>),
    InvalidDepth,
}

/// Encodes `**[<depth>]` recursive wildcard tokens from the `*`-prefixed suffix of a search path.
fn encode_wild_parts(wild: &[u8], flags: u32, maxpath: usize) -> WildEncodeResult {
    let mut out = Vec::with_capacity(wild.len());
    let mut i = 0;
    while i < wild.len() {
        if out.len() + 5 >= maxpath {
            return WildEncodeResult::Truncated(out);
        }
        if wild[i..].starts_with(b"**") {
            i += 2;
            let (depth, consumed) = parse_c_decimal_i64(&wild[i..]);
            i += consumed;
            match depth {
                Some(0) => {}
                Some(d) if (1..255).contains(&d) => {
                    out.extend_from_slice(&[b'*', b'*', d as u8]);
                }
                _ => {
                    out.extend_from_slice(&[b'*', b'*', 30]);
                }
            }
            if i < wild.len() && !separator(i32::from(wild[i]), flags, false) {
                return WildEncodeResult::InvalidDepth;
            }
        } else {
            out.push(wild[i]);
            i += 1;
        }
    }
    WildEncodeResult::Complete(out)
}

unsafe fn parts(ctx: &mut Context, path: *mut u8, flags: u32) -> bool {
    // SAFETY: Caller guarantees `path` is a valid NUL-terminated path string.
    unsafe {
        let state = state_host();
        let path_bytes = core::slice::from_raw_parts(path, length(path));
        let Some(star_pos) = memchr::memchr(b'*', path_bytes) else {
            ctx.fixed = CBytes::from_bytes(path_bytes);
            return true;
        };
        ctx.fixed = CBytes::from_bytes(&path_bytes[..star_pos]);
        match encode_wild_parts(&path_bytes[star_pos..], flags, state.maxpath) {
            WildEncodeResult::InvalidDepth => {
                const MSG: &[u8] = if cfg!(windows) {
                    b"E343: Invalid path: '**[number]' must be at the end of the path or be followed by '\\'."
                } else {
                    b"E343: Invalid path: '**[number]' must be at the end of the path or be followed by '/'."
                };
                crate::upcalls::reovim_upcall_l0_semsg_bytes(MSG.as_ptr(), MSG.len());
                false
            }
            WildEncodeResult::Truncated(encoded) => {
                const MSG: &[u8] = b"E854: Path too long for completion";
                crate::upcalls::reovim_upcall_l0_semsg_bytes(MSG.as_ptr(), MSG.len());
                ctx.wild = Some(CBytes::from_bytes(&encoded));
                true
            }
            WildEncodeResult::Complete(encoded) => {
                ctx.wild = Some(CBytes::from_bytes(&encoded));
                true
            }
        }
    }
}

unsafe fn prepare(
    ctx: &mut Context,
    mut path: *mut u8,
    stops: *mut u8,
    related: *mut u8,
    level: i32,
    flags: u32,
) -> bool {
    // SAFETY: Caller supplies valid NUL-terminated path/stops/related pointers.
    unsafe {
        let state = state_host();
        let scratch = state.scratch;
        let cap = state.maxpath;
        let sep = PATHSEPSTR.as_ptr();
        if (*scratch).data.is_null() {
            (*scratch).size = 0;
            (*scratch).data = reovim_xmalloc(cap).cast();
        }
        if *path == b'.'
            && (*path.add(1) == 0 || separator((*path.add(1)).into(), flags, false))
            && (ctx.tag == 0
                || reovim_text_strchr(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(7).cast::<*mut u8>(),
                    i32::from(b'd'),
                )
                .is_null())
            && !related.is_null()
        {
            let n = reovim_path_tail(related, flags, isalpha).offset_from(related) as usize;
            ctx.start = if !reovim_path_abs_name(related, flags) && n + 1 < cap {
                reset_scratch(scratch, related, n);
                cstr_into_cbytes(FullName_save((*scratch).data, false))
            } else {
                Some(CBytes::from_bytes(core::slice::from_raw_parts(related, n)))
            };
            path = path.add(1);
            if *path != 0 {
                path = path.add(1);
            }
        } else if *path == 0 || !reovim_path_abs_name(path, flags) {
            if flags & BACKSLASH != 0 && *path != 0 && *path.add(1) == b':' {
                let drive = [*path, b':', 0];
                if fs_full_name(drive.as_ptr(), (*scratch).data, cap, true) == 0 {
                    return false;
                }
                path = path.add(2);
            } else if crate::upcalls::reovim_upcall_l2_path_os_dirname((*scratch).data, cap) == 0 {
                return false;
            }
            (*scratch).size = length((*scratch).data);
            ctx.start = Some(CBytes::from_bytes(core::slice::from_raw_parts(
                (*scratch).data,
                (*scratch).size,
            )));
        }
        if !stops.is_null() {
            set_stops(ctx, stops, flags);
        }
        ctx.level = level;
        if !parts(ctx, path, flags) {
            return false;
        }
        if ctx.start.is_none() {
            ctx.start = Some(ctx.fixed.clone());
            ctx.fixed.clear();
        }
        let start = ctx.start.as_ref().expect("start initialized above");
        if start.len() + ctx.fixed.len() + 3 >= cap {
            const MSG: &[u8] = b"E854: Path too long for completion";
            crate::upcalls::reovim_upcall_l0_semsg_bytes(MSG.as_ptr(), MSG.len());
            return false;
        }
        reset_scratch(scratch, start.as_ptr(), start.len());
        if needs_separator(start.as_bytes(), flags) {
            append(scratch, sep, 1);
        }
        let mut candidate = Vec::with_capacity((*scratch).size + ctx.fixed.len() + 1);
        candidate.extend_from_slice(core::slice::from_raw_parts(
            (*scratch).data,
            (*scratch).size,
        ));
        candidate.extend_from_slice(ctx.fixed.as_bytes());
        candidate.push(0);
        if crate::upcalls::reovim_upcall_l3_os_isdir(candidate.as_ptr()) {
            if !ctx.fixed.is_empty() {
                append(scratch, ctx.fixed.as_ptr(), ctx.fixed.len());
                if needs_separator(ctx.fixed.as_bytes(), flags) {
                    append(scratch, sep, 1);
                }
            }
        } else {
            let tail = reovim_path_tail(ctx.fixed.as_ptr(), flags, isalpha).cast_const();
            let mut n = ctx.fixed.len();
            if tail > ctx.fixed.as_ptr() {
                n = tail.offset_from(ctx.fixed.as_ptr()) as usize - 1;
                if n >= 2
                    && starts(ctx.fixed.as_ptr(), b"..")
                    && (n == 2 || ctx.fixed.as_bytes()[2] == *sep)
                {
                    return false;
                }
                append(scratch, ctx.fixed.as_ptr(), n);
                if needs_separator(ctx.fixed.as_bytes(), flags) {
                    append(scratch, sep, 1);
                }
            }
            if let Some(wild) = ctx.wild.as_mut() {
                wild.prepend_bytes(&ctx.fixed.as_bytes()[n..]);
            }
        }
        let fixed_slice = core::slice::from_raw_parts((*scratch).data, (*scratch).size);
        let wild_slice = ctx.wild.as_ref().map_or(&[][..], CBytes::as_bytes);
        ctx.stack
            .push(StackFrame::new(fixed_slice, wild_slice, level, 0));
        true
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_file_search_init(
    path: *mut u8,
    name: *mut u8,
    name_len: usize,
    stops: *mut u8,
    level: i32,
    free_visited: i32,
    what: i32,
    mut ctx: *mut Context,
    tag: i32,
    related: *mut u8,
    flags: u32,
) -> *mut Context {
    // SAFETY: Caller supplies valid NUL-terminated path/name/stops/related pointers and nullable `ctx`.
    unsafe {
        let state = state_host();
        if ctx.is_null() {
            ctx = Box::into_raw(Box::new(Context::new()));
        }
        let ctx_ref = &mut *ctx;
        ctx_ref.what = what;
        ctx_ref.tag = tag;
        ctx_ref.clear();
        if free_visited == 1 {
            ctx_ref.clear_visited();
        } else {
            ctx_ref.files = Some(get_or_insert_list(
                name,
                name_len,
                &mut ctx_ref.file_lists,
                state,
            ));
            ctx_ref.dirs = Some(get_or_insert_list(
                name,
                name_len,
                &mut ctx_ref.dir_lists,
                state,
            ));
        }
        if prepare(ctx_ref, path, stops, related, level, flags) {
            ctx_ref.file = if name.is_null() {
                CBytes::empty()
            } else {
                CBytes::from_bytes(core::slice::from_raw_parts(name, name_len))
            };
            return ctx;
        }
        reovim_file_search_cleanup(ctx, state);
        ptr::null_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::UNIX;

    #[test]
    fn parse_c_decimal_i64_handles_signs_spaces_and_non_digits() {
        assert_eq!(parse_c_decimal_i64(b"42/foo"), (Some(42), 2));
        assert_eq!(parse_c_decimal_i64(b"  -7x"), (Some(-7), 4));
        assert_eq!(parse_c_decimal_i64(b"+0"), (Some(0), 2));
        assert_eq!(parse_c_decimal_i64(b"/foo"), (None, 0));
        assert_eq!(parse_c_decimal_i64(b"  +abc"), (None, 0));
        assert_eq!(
            parse_c_decimal_i64(b"99999999999999999999999"),
            (Some(i64::MAX), 23)
        );
    }

    #[test]
    fn encode_wild_parts_encodes_starstar_depths_and_errors() {
        assert_eq!(
            encode_wild_parts(b"**", UNIX, 4096),
            WildEncodeResult::Complete(vec![b'*', b'*', 30])
        );
        assert_eq!(
            encode_wild_parts(b"**5/src/*.rs", UNIX, 4096),
            WildEncodeResult::Complete(b"**\x05/src/*.rs".to_vec())
        );
        assert_eq!(
            encode_wild_parts(b"**0/foo", UNIX, 4096),
            WildEncodeResult::Complete(b"/foo".to_vec())
        );
        assert_eq!(
            encode_wild_parts(b"**255/foo", UNIX, 4096),
            WildEncodeResult::Complete(vec![b'*', b'*', 30, b'/', b'f', b'o', b'o'])
        );
        assert_eq!(
            encode_wild_parts(b"**5foo", UNIX, 4096),
            WildEncodeResult::InvalidDepth
        );
        assert_eq!(
            encode_wild_parts(b"abcdef", UNIX, 8),
            WildEncodeResult::Truncated(b"abc".to_vec())
        );
    }

    #[test]
    fn encode_wild_parts_handles_backslash_and_multiple_starstars() {
        assert_eq!(
            encode_wild_parts(b"**2\\**3\\*.c", BACKSLASH, 4096),
            WildEncodeResult::Complete(b"**\x02\\**\x03\\*.c".to_vec())
        );
        assert_eq!(
            encode_wild_parts(b"*.rs", UNIX, 4096),
            WildEncodeResult::Complete(b"*.rs".to_vec())
        );
    }

    #[test]
    fn needs_separator_checks_trailing_path_sep() {
        assert!(needs_separator(b"", UNIX));
        assert!(needs_separator(b"foo", UNIX));
        assert!(!needs_separator(b"foo/", UNIX));
        assert!(needs_separator(b"foo\\", UNIX));
        assert!(!needs_separator(b"foo\\", BACKSLASH));
    }
}
