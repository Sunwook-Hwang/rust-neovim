//! Initialize or reuse a downward/upward search and encode recursive depth limits.
use super::{
    ApiString, Context, FullName_save, PATHSEPSTR, cstr_as_api_string, fs_full_name, isalpha,
    state::*, state_host,
};
use crate::paths::{
    BACKSLASH, reovim_path_abs_name, reovim_path_after_separator, reovim_path_tail, separator,
};
use core::{mem::size_of, ptr};
use reovim_base::allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xrealloc};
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
pub unsafe fn needs_separator(s: ApiString, flags: u32) -> bool {
    unsafe { reovim_path_after_separator(s.data, s.data.add(s.size), flags) == 0 }
}

unsafe fn set_stops(ctx: *mut Context, mut walker: *mut u8, flags: u32) {
    unsafe {
        let state = state_host();
        let scratch = state.scratch;
        while *walker == b';' {
            walker = walker.add(1);
        }
        let mut n = 0;
        (*ctx).stops = reovim_xmalloc(size_of::<ApiString>()).cast();
        loop {
            (*ctx).stops =
                reovim_xrealloc((*ctx).stops.cast(), (n + 2) * size_of::<ApiString>()).cast();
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
                cstr_as_api_string(FullName_save(walker, len != 0))
            } else {
                copy_string(walker, len, state)
            };
            (*ctx).stops.add(n).write(stop);
            n += 1;
            if end.is_null() {
                break;
            }
            walker = end.add(1);
        }
        (*ctx).stops.add(n).write(ApiString {
            data: ptr::null_mut(),
            size: 0,
        });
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

unsafe fn parts(ctx: *mut Context, path: *mut u8, flags: u32) -> bool {
    // SAFETY: Caller guarantees `ctx` is writable and `path` is a valid NUL-terminated path string.
    unsafe {
        let state = state_host();
        let path_bytes = core::slice::from_raw_parts(path, length(path));
        let Some(star_pos) = memchr::memchr(b'*', path_bytes) else {
            (*ctx).fixed = copy_string(path, path_bytes.len(), state);
            return true;
        };
        (*ctx).fixed = copy_string(path, star_pos, state);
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
                (*ctx).wild = copy_string(encoded.as_ptr(), encoded.len(), state);
                true
            }
            WildEncodeResult::Complete(encoded) => {
                (*ctx).wild = copy_string(encoded.as_ptr(), encoded.len(), state);
                true
            }
        }
    }
}

unsafe fn prepare(
    ctx: *mut Context,
    mut path: *mut u8,
    stops: *mut u8,
    related: *mut u8,
    level: i32,
    flags: u32,
) -> bool {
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
            && ((*ctx).tag == 0
                || reovim_text_strchr(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(7).cast::<*mut u8>(),
                    i32::from(b'd'),
                )
                .is_null())
            && !related.is_null()
        {
            let n = reovim_path_tail(related, flags, isalpha).offset_from(related) as usize;
            (*ctx).start = if !reovim_path_abs_name(related, flags) && n + 1 < cap {
                reset_scratch(scratch, related, n);
                cstr_as_api_string(FullName_save((*scratch).data, false))
            } else {
                copy_string(related, n, state)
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
            (*ctx).start = copy_string((*scratch).data, (*scratch).size, state);
        }
        if !stops.is_null() {
            set_stops(ctx, stops, flags);
        }
        (*ctx).level = level;
        if !parts(ctx, path, flags) {
            return false;
        }
        if (*ctx).start.data.is_null() {
            (*ctx).start = copy_string((*ctx).fixed.data, (*ctx).fixed.size, state);
            *(*ctx).fixed.data = 0;
            (*ctx).fixed.size = 0;
        }
        let fixed = (*ctx).fixed;
        let start = (*ctx).start;
        if start.size + fixed.size + 3 >= cap {
            const MSG: &[u8] = b"E854: Path too long for completion";
            crate::upcalls::reovim_upcall_l0_semsg_bytes(MSG.as_ptr(), MSG.len());
            return false;
        }
        reset_scratch(scratch, start.data, start.size);
        if needs_separator(start, flags) {
            append(scratch, sep, 1);
        }
        let mut candidate = Vec::with_capacity((*scratch).size + fixed.size + 1);
        candidate.extend_from_slice(core::slice::from_raw_parts(
            (*scratch).data,
            (*scratch).size,
        ));
        candidate.extend_from_slice(core::slice::from_raw_parts(fixed.data, fixed.size + 1));
        if crate::upcalls::reovim_upcall_l3_os_isdir(candidate.as_ptr()) {
            if fixed.size != 0 {
                append(scratch, fixed.data, fixed.size);
                if needs_separator(fixed, flags) {
                    append(scratch, sep, 1);
                }
            }
        } else {
            let tail = reovim_path_tail(fixed.data, flags, isalpha);
            let mut n = fixed.size;
            if tail > fixed.data {
                n = tail.offset_from(fixed.data) as usize - 1;
                if n >= 2 && starts(fixed.data, b"..") && (n == 2 || *fixed.data.add(2) == *sep) {
                    return false;
                }
                append(scratch, fixed.data, n);
                if needs_separator(fixed, flags) {
                    append(scratch, sep, 1);
                }
            }
            let wild = (*ctx).wild;
            if !wild.data.is_null() {
                let prefix = fixed.size - n;
                let out = reovim_xmalloc(prefix + wild.size + 1).cast::<u8>();
                ptr::copy_nonoverlapping(fixed.data.add(n), out, prefix);
                ptr::copy_nonoverlapping(wild.data, out.add(prefix), wild.size + 1);
                reovim_xfree(wild.data.cast());
                (*ctx).wild = ApiString {
                    data: out,
                    size: prefix + wild.size,
                };
            }
        }
        let stack = reovim_file_search_stack_new(
            (*scratch).data,
            (*scratch).size,
            (*ctx).wild.data,
            (*ctx).wild.size,
            level,
            0,
            state,
        );
        reovim_file_search_push(ctx, stack);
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
    unsafe {
        let state = state_host();
        if ctx.is_null() {
            ctx = reovim_xcalloc(1, size_of::<Context>()).cast();
        }
        (*ctx).what = what;
        (*ctx).tag = tag;
        reovim_file_search_clear(ctx, state);
        if free_visited == 1 {
            reovim_file_search_free_visited(ctx, state);
            (*ctx).files = ptr::null_mut();
            (*ctx).dirs = ptr::null_mut();
        } else {
            (*ctx).files =
                reovim_file_search_get_list(name, name_len, &raw mut (*ctx).file_lists, state);
            (*ctx).dirs =
                reovim_file_search_get_list(name, name_len, &raw mut (*ctx).dir_lists, state);
        }
        if prepare(ctx, path, stops, related, level, flags) {
            (*ctx).file = copy_string(name, name_len, state);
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
}
