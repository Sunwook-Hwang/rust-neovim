//! Replacement parsing, nested evaluation state, and capture copying.
use super::*;
/// Case transformation requested by `\u` / `\l` / `\U` / `\L` in regex replacement strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseTransform {
    None,
    Upper,
    Lower,
}

/// Pure Safe Rust state transition for one-shot (`once`) vs sticky (`all`) case transforms.
pub fn next_case_transform(once: &mut i32, all: i32) -> CaseTransform {
    let mode = if *once != 0 {
        let mode = *once;
        *once = 0;
        mode
    } else {
        all
    };
    match mode {
        1 => CaseTransform::Upper,
        2 => CaseTransform::Lower,
        _ => CaseTransform::None,
    }
}

/// Pure Safe Rust normalization of evaluated `\=` replacement bytes: converts `\n` to `\r`
/// when `preserve_linebreak` is false and reports whether any escaped backslash pair was seen.
pub fn normalize_eval_sub_bytes(bytes: &mut [u8], preserve_linebreak: bool) -> bool {
    let mut i = 0usize;
    let mut slash = false;
    while i < bytes.len() {
        if bytes[i] == b'\n' && !preserve_linebreak {
            bytes[i] = b'\r';
            i += 1;
        } else if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
            if bytes[i] == b'\n' && !preserve_linebreak {
                bytes[i] = b'\r';
            }
            slash = true;
            i += 1;
        } else {
            i += 1;
        }
    }
    slash
}

unsafe fn transformed(c: i32, once: &mut i32, all: i32) -> i32 {
    // SAFETY: `case_upper` / `case_lower` operate on valid Unicode scalar/Vim char codes.
    unsafe {
        match next_case_transform(once, all) {
            CaseTransform::Upper => super::case_upper(c),
            CaseTransform::Lower => super::case_lower(c),
            CaseTransform::None => c,
        }
    }
}
/// Pure Safe Rust bounds check for whether a regex substitution output buffer has room.
pub const fn has_sub_room(copy: bool, offset: usize, needed: usize, capacity: i32) -> bool {
    !(copy && offset as i64 + needed as i64 > capacity as i64)
}
unsafe fn room(copy: bool, offset: usize, needed: usize, capacity: i32) -> bool {
    unsafe {
        if !has_sub_room(copy, offset, needed, capacity) {
            const MSG: &[u8] = b"vim_regsub_both(): not enough space";
            crate::upcalls::reovim_upcall_l0_siemsg_bytes(MSG.as_ptr(), MSG.len());
            false
        } else {
            true
        }
    }
}
unsafe fn vim_regsub_both_inner<const BULK: bool>(
    source: *mut u8,
    expr: *mut c_void,
    dest: *mut u8,
    capacity: i32,
    flags: i32,
) -> i32 {
    unsafe {
        let copy = flags & 1 != 0;
        if source.is_null() && expr.is_null() || dest.is_null() {
            const MSG: &[u8] = b"E38: Null argument";
            crate::upcalls::reovim_upcall_l0_semsg_bytes(MSG.as_ptr(), MSG.len());
            return 0;
        }
        if prog_magic_wrong() != 0 {
            return 0;
        }
        if super::sub_nesting_get() == 4 {
            const MSG: &[u8] = b"E1290: substitute nesting too deep";
            crate::upcalls::reovim_upcall_l0_semsg_bytes(MSG.as_ptr(), MSG.len());
            return 0;
        }
        let nested = super::sub_nesting_get() as usize;
        let mut src = source;
        let mut out = 0usize;
        if !expr.is_null() || *source == b'\\' && *source.add(1) == b'=' {
            let slot = super::eval_result().add(nested);
            if copy {
                if !(*slot).is_null() {
                    let len = garray::string_len(*slot);
                    if len < capacity as usize {
                        ptr::copy_nonoverlapping(*slot, dest, len + 1);
                        out += len;
                        super::free((*slot).cast());
                        *slot = ptr::null_mut();
                    }
                }
            } else {
                let previous = super::can_submatch_get();
                let mut saved = core::mem::MaybeUninit::<SubMatch>::uninit();
                super::free((*slot).cast());
                *slot = ptr::null_mut();
                if previous {
                    ptr::copy_nonoverlapping(super::rsm(), saved.as_mut_ptr(), 1);
                }
                super::can_submatch_set(true);
                (*super::rsm()).single = (*super::rex()).single;
                (*super::rsm()).multi = (*super::rex()).multi;
                (*super::rsm()).first = (*super::rex()).first;
                (*super::rsm()).maxline = (*super::rex()).maxline;
                (*super::rsm()).linebreak = i32::from((*super::rex()).linebreak);
                {
                    let _nesting_guard = super::SubNestingGuard::enter();
                    if !expr.is_null() {
                        *slot = crate::upcalls::reovim_upcall_l3_regex_sub_eval_expr(
                            expr,
                            (*super::rsm()).single,
                        );
                    } else {
                        *slot = crate::upcalls::reovim_upcall_l4e_setting_eval(
                            source.add(2),
                            true,
                            false,
                        );
                    }
                }
                if !(*slot).is_null() {
                    let len = garray::string_len(*slot);
                    let slice = core::slice::from_raw_parts_mut(*slot, len);
                    let slash = normalize_eval_sub_bytes(slice, (*super::rsm()).linebreak != 0);
                    if slash && flags & 4 != 0 {
                        let text = super::reovim_regex_escape_backslash(*slot);
                        super::free((*slot).cast());
                        *slot = text;
                    }
                    out += garray::string_len(*slot);
                }
                super::can_submatch_set(previous);
                if previous {
                    ptr::copy_nonoverlapping(saved.as_ptr(), super::rsm(), 1);
                }
            }
        } else {
            let mut once = 0;
            let mut all = 0;
            let mut no = -1;
            loop {
                if BULK
                    && once == 0
                    && all == 0
                    && *src != 0
                    && *src < 128
                    && *src != b'\\'
                    && (*src != b'&' || flags & 2 == 0)
                {
                    let start = src;
                    while *src != 0
                        && *src < 128
                        && *src != b'\\'
                        && (*src != b'&' || flags & 2 == 0)
                    {
                        src = src.add(1);
                    }
                    // The final ASCII base may belong to the next Unicode cluster.
                    if *src >= 128 {
                        src = src.sub(1);
                    }
                    let len = src.offset_from(start) as usize;
                    if len != 0 {
                        if !room(copy, out, len, capacity) {
                            return 0;
                        }
                        if copy {
                            ptr::copy(start, dest.add(out), len);
                        }
                        out += len;
                        continue;
                    }
                }
                let mut c = i32::from(*src);
                src = src.add(1);
                if c == 0 {
                    break;
                }
                if c == 38 && flags & 2 != 0 {
                    no = 0;
                } else if c == 92 && *src != 0 {
                    if *src == b'&' && flags & 2 == 0 {
                        src = src.add(1);
                        no = 0;
                    } else if (*src).is_ascii_digit() {
                        no = i32::from(*src - b'0');
                        src = src.add(1);
                    } else if b"uUlLeE".contains(&*src) {
                        match *src {
                            b'u' => once = 1,
                            b'U' => all = 1,
                            b'l' => once = 2,
                            b'L' => all = 2,
                            _ => {
                                once = 0;
                                all = 0;
                            }
                        }
                        src = src.add(1);
                        continue;
                    }
                }
                if no < 0 {
                    if c == 0x80 && *src != 0 && *src.add(1) != 0 {
                        if !room(copy, out, 3, capacity) {
                            return 0;
                        }
                        if copy {
                            *dest.add(out) = c as u8;
                            *dest.add(out + 1) = *src;
                            *dest.add(out + 2) = *src.add(1);
                        }
                        out += 3;
                        src = src.add(2);
                        continue;
                    }
                    if c == 92 && *src != 0 {
                        match *src {
                            b'r' => {
                                c = 13;
                                src = src.add(1);
                            }
                            b'n' => {
                                c = 10;
                                src = src.add(1);
                            }
                            b't' => {
                                c = 9;
                                src = src.add(1);
                            }
                            b'b' => {
                                c = 8;
                                src = src.add(1);
                            }
                            _ => {
                                if flags & 4 != 0 {
                                    if !room(copy, out, 1, capacity) {
                                        return 0;
                                    }
                                    if copy {
                                        *dest.add(out) = b'\\';
                                    }
                                    out += 1;
                                }
                                c = i32::from(*src);
                                src = src.add(1);
                            }
                        }
                    } else {
                        c = utf8::reovim_utf_ptr2char(src.sub(1));
                    }
                    let code = transformed(c, &mut once, all);
                    let total = cluster(src.sub(1));
                    let charlen = char_bytes(code);
                    if !room(copy, out, charlen, capacity) {
                        return 0;
                    }
                    if copy {
                        unicode::reovim_utf_char2bytes(code, dest.add(out));
                    }
                    out += charlen - 1;
                    let len = utf8::reovim_utf_ptr2len(src.sub(1)) as usize;
                    if len < total {
                        if !room(copy, out, total - len, capacity) {
                            return 0;
                        }
                        if copy {
                            ptr::copy(src.sub(1).add(len), dest.add(out + 1), total - len);
                        }
                        out += total - len;
                    }
                    src = src.add(total - 1);
                    out += 1;
                } else {
                    let n = no as usize;
                    let mut line_number = 0;
                    let mut remaining = 0;
                    let mut s;
                    if (*super::rex()).single.is_null() {
                        let m = (*super::rex()).multi;
                        line_number = (*m).start[n].line;
                        if line_number < 0 || (*m).end[n].line < 0 {
                            s = ptr::null_mut();
                        } else {
                            s = line(line_number).add((*m).start[n].col as usize);
                            remaining = if (*m).end[n].line == line_number {
                                (*m).end[n].col - (*m).start[n].col
                            } else {
                                line_len(line_number) - (*m).start[n].col
                            };
                        }
                    } else {
                        let m = (*super::rex()).single;
                        s = (*m).start[n];
                        if (*m).end[n].is_null() {
                            s = ptr::null_mut();
                        } else {
                            remaining = (*m).end[n].offset_from(s) as i32;
                        }
                    }
                    if !s.is_null() {
                        loop {
                            if remaining == 0 {
                                if (*super::rex()).single.is_null() {
                                    let m = (*super::rex()).multi;
                                    if (*m).end[n].line == line_number {
                                        break;
                                    }
                                    if !room(copy, out, 1, capacity) {
                                        return 0;
                                    }
                                    if copy {
                                        *dest.add(out) = b'\r';
                                    }
                                    out += 1;
                                    line_number += 1;
                                    s = line(line_number);
                                    remaining = if (*m).end[n].line == line_number {
                                        (*m).end[n].col
                                    } else {
                                        line_len(line_number)
                                    };
                                } else {
                                    break;
                                }
                            } else if *s == 0 {
                                if copy {
                                    const MSG: &[u8] = b"E43: Damaged match string";
                                    crate::upcalls::reovim_upcall_l0_siemsg_bytes(
                                        MSG.as_ptr(),
                                        MSG.len(),
                                    );
                                }
                                return out as i32 + 1;
                            } else {
                                if BULK && once == 0 && all == 0 && *s < 128 {
                                    let bytes = core::slice::from_raw_parts(s, remaining as usize);
                                    let len = bytes
                                        .iter()
                                        .position(|&c| {
                                            c == 0
                                                || c >= 128
                                                || (flags & 4 != 0 && matches!(c, b'\r' | b'\\'))
                                        })
                                        .unwrap_or(bytes.len());
                                    if len != 0 {
                                        if !room(copy, out, len, capacity) {
                                            return 0;
                                        }
                                        if copy {
                                            ptr::copy(s, dest.add(out), len);
                                        }
                                        out += len;
                                        s = s.add(len);
                                        remaining -= len as i32;
                                        continue;
                                    }
                                }
                                if flags & 4 != 0 && matches!(*s, b'\r' | b'\\') {
                                    if !room(copy, out, 2, capacity) {
                                        return 0;
                                    }
                                    if copy {
                                        *dest.add(out) = b'\\';
                                        *dest.add(out + 1) = *s;
                                    }
                                    out += 2;
                                } else {
                                    let code =
                                        transformed(utf8::reovim_utf_ptr2char(s), &mut once, all);
                                    let len = utf8::reovim_utf_ptr2len(s) - 1;
                                    s = s.add(len as usize);
                                    remaining -= len;
                                    let charlen = char_bytes(code);
                                    if !room(copy, out, charlen, capacity) {
                                        return 0;
                                    }
                                    if copy {
                                        unicode::reovim_utf_char2bytes(code, dest.add(out));
                                    }
                                    out += charlen;
                                }
                                s = s.add(1);
                                remaining -= 1;
                            }
                        }
                    }
                    no = -1;
                }
            }
        }
        if copy {
            *dest.add(out) = 0;
        }
        out as i32 + 1
    }
}
unsafe fn vim_regsub_both(
    source: *mut u8,
    expr: *mut c_void,
    dest: *mut u8,
    capacity: i32,
    flags: i32,
) -> i32 {
    unsafe {
        // Compile out bulk checks for Unicode-leading or case-transforming
        // replacements; these retain the compact original loops.
        let bulk = !source.is_null()
            && *source != 0
            && *source < 128
            && *source.add(1) < 128
            && !core::slice::from_raw_parts(source, garray::string_len(source))
                .windows(2)
                .any(|pair| pair[0] == b'\\' && b"uUlLeE".contains(&pair[1]));
        if bulk {
            vim_regsub_both_inner::<true>(source, expr, dest, capacity, flags)
        } else {
            vim_regsub_both_inner::<false>(source, expr, dest, capacity, flags)
        }
    }
}

unsafe fn vim_regsub(
    m: *mut Match,
    source: *mut u8,
    expr: *mut c_void,
    dest: *mut u8,
    len: i32,
    flags: i32,
) -> i32 {
    unsafe {
        let busy = super::rex_in_use_get();
        let mut saved = core::mem::MaybeUninit::<Rex>::uninit();
        if busy {
            ptr::copy_nonoverlapping(super::rex(), saved.as_mut_ptr(), 1);
        }
        super::rex_in_use_set(true);
        (*super::rex()).single = m;
        (*super::rex()).multi = ptr::null_mut();
        (*super::rex()).maxline = 0;
        (*super::rex()).buf =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(21).cast::<*mut core::ffi::c_void>();
        (*super::rex()).linebreak = true;
        let result = vim_regsub_both(source, expr, dest, len, flags);
        super::rex_in_use_set(busy);
        if busy {
            ptr::copy_nonoverlapping(saved.as_ptr(), super::rex(), 1);
        }
        result
    }
}
unsafe fn vim_regsub_multi(
    m: *mut MultiMatch,
    line: i32,
    source: *mut u8,
    dest: *mut u8,
    len: i32,
    flags: i32,
) -> i32 {
    unsafe {
        let busy = super::rex_in_use_get();
        let mut saved = core::mem::MaybeUninit::<Rex>::uninit();
        if busy {
            ptr::copy_nonoverlapping(super::rex(), saved.as_mut_ptr(), 1);
        }
        super::rex_in_use_set(true);
        (*super::rex()).single = ptr::null_mut();
        (*super::rex()).multi = m;
        (*super::rex()).buf =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(21).cast::<*mut core::ffi::c_void>();
        (*super::rex()).first = line;
        (*super::rex()).maxline = ptr::read(
            (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(21)
                .cast::<*mut core::ffi::c_void>())
            .cast::<u8>()
            .add(super::buffer_line_count())
            .cast::<i32>(),
        ) - line;
        (*super::rex()).linebreak = false;
        let result = vim_regsub_both(source, ptr::null_mut(), dest, len, flags);
        super::rex_in_use_set(busy);
        if busy {
            ptr::copy_nonoverlapping(saved.as_ptr(), super::rex(), 1);
        }
        result
    }
}
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Replacement, destination and borrowed host state follow the pinned C contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: caller upholds the regex substitute FFI contract.
            unsafe { $kernel($($arg),*) }
        }
    };
}
export!(reovim_vim_regsub,vim_regsub,(m:*mut Match,source:*mut u8,expr:*mut c_void,dest:*mut u8,len:i32,flags:i32) -> i32);
export!(reovim_vim_regsub_multi,vim_regsub_multi,(m:*mut MultiMatch,line:i32,source:*mut u8,dest:*mut u8,len:i32,flags:i32) -> i32);

#[cfg(test)]
mod substitute_safe_tests {
    use super::{CaseTransform, has_sub_room, next_case_transform, normalize_eval_sub_bytes};

    #[test]
    fn case_transform_and_eval_sub_normalization() {
        let mut once = 1;
        assert_eq!(next_case_transform(&mut once, 2), CaseTransform::Upper);
        assert_eq!(once, 0);
        assert_eq!(next_case_transform(&mut once, 2), CaseTransform::Lower);
        assert_eq!(next_case_transform(&mut once, 0), CaseTransform::None);

        let mut buf = b"a\nb\\\nc\\d".to_vec();
        assert!(normalize_eval_sub_bytes(&mut buf, false));
        assert_eq!(&buf, b"a\rb\\\rc\\d");

        let mut plain = b"a\nb".to_vec();
        assert!(!normalize_eval_sub_bytes(&mut plain, true));
        assert_eq!(&plain, b"a\nb");

        assert!(has_sub_room(false, 100, 50, 10));
        assert!(has_sub_room(true, 6, 4, 10));
        assert!(!has_sub_room(true, 7, 4, 10));
    }
}
