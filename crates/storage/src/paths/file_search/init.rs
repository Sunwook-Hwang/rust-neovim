//! Initialize or reuse a downward/upward search and encode recursive depth limits.
use super::{
    CBytes, Context, PATHSEPSTR, StackFrame, fs_full_name, isalpha, resolve_full_name_cbytes,
    state::*, state_host,
};
use crate::paths::{BACKSLASH, reovim_path_abs_name, reovim_path_tail, separator};
use core::{ffi::CStr, ptr};
use reovim_base::text::length;
use reovim_base::text_unicode::{reovim_text_strchr, starts};

pub fn needs_separator(bytes: &[u8], flags: u32) -> bool {
    bytes
        .last()
        .is_none_or(|&b| !separator(i32::from(b as i8), flags, false))
}

fn set_stops(ctx: &mut Context, walker: &CStr, flags: u32) {
    let state = state_host();
    let bytes_with_nul = walker.to_bytes_with_nul();
    let mut pos = 0;
    while bytes_with_nul[pos] == b';' {
        pos += 1;
    }
    let mut stops = Vec::new();
    loop {
        let tail_cstr = CStr::from_bytes_with_nul(&bytes_with_nul[pos..])
            .expect("stopdir tail is NUL-terminated");
        let tail_bytes = tail_cstr.to_bytes();
        let semi = memchr::memchr(b';', tail_bytes);
        let len = semi.unwrap_or(tail_bytes.len());
        // SAFETY: `tail_cstr` is a valid NUL-terminated CStr.
        let is_abs = unsafe { reovim_path_abs_name(tail_cstr.as_ptr().cast(), flags) };
        let stop = if !tail_bytes.is_empty() && !is_abs && len + 1 < state.maxpath {
            // The native filename resolver receives the remaining stop list.
            resolve_full_name_cbytes(tail_cstr, len != 0).unwrap_or_default()
        } else {
            CBytes::from_bytes(&tail_bytes[..len])
        };
        stops.push(stop);
        let Some(off) = semi else {
            break;
        };
        pos += off + 1;
    }
    ctx.stops = Some(stops);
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

fn parts(ctx: &mut Context, path_bytes: &[u8], flags: u32) -> bool {
    let state = state_host();
    let Some(star_pos) = memchr::memchr(b'*', path_bytes) else {
        ctx.fixed = CBytes::from_bytes(path_bytes);
        return true;
    };
    ctx.fixed = CBytes::from_bytes(&path_bytes[..star_pos]);
    let (ok, err_msg): (bool, Option<&[u8]>) = match encode_wild_parts(
        &path_bytes[star_pos..],
        flags,
        state.maxpath,
    ) {
        WildEncodeResult::InvalidDepth => {
            const MSG: &[u8] = if cfg!(windows) {
                b"E343: Invalid path: '**[number]' must be at the end of the path or be followed by '\\'."
            } else {
                b"E343: Invalid path: '**[number]' must be at the end of the path or be followed by '/'."
            };
            (false, Some(MSG))
        }
        WildEncodeResult::Truncated(encoded) => {
            const MSG: &[u8] = b"E854: Path too long for completion";
            ctx.wild = Some(CBytes::from_bytes(&encoded));
            (true, Some(MSG))
        }
        WildEncodeResult::Complete(encoded) => {
            ctx.wild = Some(CBytes::from_bytes(&encoded));
            (true, None)
        }
    };
    if let Some(msg) = err_msg {
        // SAFETY: `msg` is a static UTF-8 error message slice.
        unsafe { crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len()) };
    }
    ok
}

fn prepare(
    ctx: &mut Context,
    path: &CStr,
    stops: Option<&CStr>,
    related: Option<&CStr>,
    level: i32,
    flags: u32,
) -> bool {
    let state = state_host();
    let cap = state.maxpath;
    let sep = PATHSEPSTR[0];
    let mut path_bytes = path.to_bytes_with_nul();
    // SAFETY: `path_bytes`, `related`, and upcall pointers are valid NUL-terminated C strings.
    unsafe {
        if path_bytes[0] == b'.'
            && (path_bytes[1] == 0 || separator(path_bytes[1].into(), flags, false))
            && (ctx.tag == 0
                || reovim_text_strchr(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(7).cast::<*mut u8>(),
                    i32::from(b'd'),
                )
                .is_null())
            && let Some(related_cstr) = related
        {
            let related_ptr = related_cstr.as_ptr().cast::<u8>();
            let n = reovim_path_tail(related_ptr, flags, isalpha).offset_from(related_ptr) as usize;
            let related_prefix = CBytes::from_bytes(&related_cstr.to_bytes()[..n]);
            ctx.start = if !reovim_path_abs_name(related_ptr, flags) && n + 1 < cap {
                resolve_full_name_cbytes(related_prefix.as_c_str(), false)
            } else {
                Some(related_prefix)
            };
            path_bytes = &path_bytes[1..];
            if path_bytes[0] != 0 {
                path_bytes = &path_bytes[1..];
            }
        } else if path_bytes[0] == 0 || !reovim_path_abs_name(path_bytes.as_ptr(), flags) {
            let mut dir_buf = vec![0u8; cap];
            if flags & BACKSLASH != 0 && path_bytes[0] != 0 && path_bytes[1] == b':' {
                let drive_arr = [path_bytes[0], b':', 0];
                let drive =
                    CStr::from_bytes_with_nul(&drive_arr).expect("drive prefix is NUL-terminated");
                if fs_full_name(drive, &mut dir_buf, true) == 0 {
                    return false;
                }
                path_bytes = &path_bytes[2..];
            } else if crate::upcalls::reovim_upcall_l2_path_os_dirname(dir_buf.as_mut_ptr(), cap)
                == 0
            {
                return false;
            }
            let dir_len = length(dir_buf.as_ptr());
            ctx.start = Some(CBytes::from_bytes(&dir_buf[..dir_len]));
        }
        if let Some(stops_cstr) = stops {
            set_stops(ctx, stops_cstr, flags);
        }
        ctx.level = level;
        if !parts(ctx, &path_bytes[..path_bytes.len() - 1], flags) {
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
        let mut fixed_buf = Vec::with_capacity(start.len() + ctx.fixed.len() + 2);
        fixed_buf.extend_from_slice(start.as_bytes());
        if needs_separator(start.as_bytes(), flags) {
            fixed_buf.push(sep);
        }
        let mut candidate = Vec::with_capacity(fixed_buf.len() + ctx.fixed.len() + 1);
        candidate.extend_from_slice(&fixed_buf);
        candidate.extend_from_slice(ctx.fixed.as_bytes());
        candidate.push(0);
        if crate::upcalls::reovim_upcall_l3_os_isdir(candidate.as_ptr()) {
            if !ctx.fixed.is_empty() {
                fixed_buf.extend_from_slice(ctx.fixed.as_bytes());
                if needs_separator(ctx.fixed.as_bytes(), flags) {
                    fixed_buf.push(sep);
                }
            }
        } else {
            let tail = reovim_path_tail(ctx.fixed.as_ptr(), flags, isalpha).cast_const();
            let mut n = ctx.fixed.len();
            if tail > ctx.fixed.as_ptr() {
                n = tail.offset_from(ctx.fixed.as_ptr()) as usize - 1;
                if n >= 2
                    && starts(ctx.fixed.as_ptr(), b"..")
                    && (n == 2 || ctx.fixed.as_bytes()[2] == sep)
                {
                    return false;
                }
                fixed_buf.extend_from_slice(&ctx.fixed.as_bytes()[..n]);
                if needs_separator(ctx.fixed.as_bytes(), flags) {
                    fixed_buf.push(sep);
                }
            }
            if let Some(wild) = ctx.wild.as_mut() {
                wild.prepend_bytes(&ctx.fixed.as_bytes()[n..]);
            }
        }
        let wild_slice = ctx.wild.as_ref().map_or(&[][..], CBytes::as_bytes);
        ctx.stack
            .push(StackFrame::new(&fixed_buf, wild_slice, level, 0));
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
        let path_cstr = CStr::from_ptr(path.cast());
        let name_cstr = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
        let stops_cstr = (!stops.is_null()).then(|| CStr::from_ptr(stops.cast()));
        let related_cstr = (!related.is_null()).then(|| CStr::from_ptr(related.cast()));
        ctx_ref.what = what;
        ctx_ref.tag = tag;
        ctx_ref.clear();
        if free_visited == 1 {
            ctx_ref.clear_visited();
        } else {
            ctx_ref.files = Some(get_or_insert_list(
                name_cstr,
                name_len,
                &mut ctx_ref.file_lists,
                state,
            ));
            ctx_ref.dirs = Some(get_or_insert_list(
                name_cstr,
                name_len,
                &mut ctx_ref.dir_lists,
                state,
            ));
        }
        if prepare(ctx_ref, path_cstr, stops_cstr, related_cstr, level, flags) {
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
