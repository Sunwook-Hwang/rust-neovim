//! Replacement parsing, nested evaluation state, and capture copying.
use super::*;
unsafe fn transformed(h: &RegexHost, c: i32, once: &mut i32, all: i32) -> i32 {
    unsafe {
        let mode = if *once != 0 {
            let mode = *once;
            *once = 0;
            mode
        } else {
            all
        };
        match mode {
            1 => h.case_upper(c),
            2 => h.case_lower(c),
            _ => c,
        }
    }
}
unsafe fn room(_h: &RegexHost, copy: bool, offset: usize, needed: usize, capacity: i32) -> bool {
    unsafe {
        if copy && offset as i64 + needed as i64 > i64::from(capacity) {
            crate::regex::reovim_regex_sub_error(2);
            false
        } else {
            true
        }
    }
}
unsafe fn vim_regsub_both_inner<const BULK: bool>(
    h: &RegexHost,
    source: *mut u8,
    expr: *mut Value,
    dest: *mut u8,
    capacity: i32,
    flags: i32,
) -> i32 {
    unsafe {
        let copy = flags & 1 != 0;
        if source.is_null() && expr.is_null() || dest.is_null() {
            crate::regex::reovim_regex_sub_error(0);
            return 0;
        }
        if prog_magic_wrong(h) != 0 {
            return 0;
        }
        if *h.sub_nesting() == 4 {
            crate::regex::reovim_regex_sub_error(1);
            return 0;
        }
        let nested = *h.sub_nesting() as usize;
        let mut src = source;
        let mut out = 0usize;
        if !expr.is_null() || *source == b'\\' && *source.add(1) == b'=' {
            let slot = h.eval_result().add(nested);
            if copy {
                if !(*slot).is_null() {
                    let len = garray::string_len(*slot);
                    if len < capacity as usize {
                        ptr::copy_nonoverlapping(*slot, dest, len + 1);
                        out += len;
                        h.free((*slot).cast());
                        *slot = ptr::null_mut();
                    }
                }
            } else {
                let previous = *h.can_submatch();
                let mut saved = core::mem::MaybeUninit::<SubMatch>::uninit();
                h.free((*slot).cast());
                *slot = ptr::null_mut();
                if previous {
                    ptr::copy_nonoverlapping(h.rsm(), saved.as_mut_ptr(), 1);
                }
                *h.can_submatch() = true;
                (*h.rsm()).single = (*h.rex()).single;
                (*h.rsm()).multi = (*h.rex()).multi;
                (*h.rsm()).first = (*h.rex()).first;
                (*h.rsm()).maxline = (*h.rex()).maxline;
                (*h.rsm()).linebreak = i32::from((*h.rex()).linebreak);
                *h.sub_nesting() += 1;
                if !expr.is_null() {
                    let mut matched = core::mem::zeroed::<StaticList10>();
                    matched.list.lock = 2;
                    let mut ret = Value {
                        kind: 2,
                        lock: 0,
                        data: crate::value::Payload {
                            string: ptr::null_mut(),
                        },
                    };
                    let mut args = [Value {
                        kind: 0,
                        lock: 0,
                        data: crate::value::Payload { number: 0 },
                    }; 2];
                    args[0].kind = 4;
                    args[0].data.list = &mut matched.list;
                    if matches!((*expr).kind, 3 | 9) {
                        crate::regex::reovim_regex_sub_call(expr, args.as_mut_ptr(), &mut ret);
                    }
                    if matched.list.len > 0 {
                        clear_submatch_list(h, &mut matched);
                    }
                    if ret.kind == 0 {
                        *slot = ptr::null_mut();
                    } else {
                        let mut buf = [0u8; 65];
                        let text = crate::value::reovim_tv_get_string_buf_chk(
                            h.values(),
                            &ret,
                            buf.as_mut_ptr(),
                        );
                        *slot = if text.is_null() {
                            ptr::null_mut()
                        } else {
                            duplicate(h, text, garray::string_len(text))
                        };
                    }
                    crate::value::typval_retired::entry_tv_clear(&mut ret);
                } else {
                    *slot = crate::regex::reovim_regex_sub_evaluate(source.add(2));
                }
                *h.sub_nesting() -= 1;
                if !(*slot).is_null() {
                    let mut p = *slot;
                    let mut slash = false;
                    while *p != 0 {
                        if *p == b'\n' && (*h.rsm()).linebreak == 0 {
                            *p = b'\r';
                        } else if *p == b'\\' && *p.add(1) != 0 {
                            p = p.add(1);
                            if *p == b'\n' && (*h.rsm()).linebreak == 0 {
                                *p = b'\r';
                            }
                            slash = true;
                        }
                        p = p.add(utf8::reovim_utf_ptr2len(p) as usize);
                    }
                    if slash && flags & 4 != 0 {
                        let text = crate::regex::reovim_regex_escape_backslash(*slot);
                        h.free((*slot).cast());
                        *slot = text;
                    }
                    out += garray::string_len(*slot);
                }
                *h.can_submatch() = previous;
                if previous {
                    ptr::copy_nonoverlapping(saved.as_ptr(), h.rsm(), 1);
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
                        if !room(h, copy, out, len, capacity) {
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
                        if !room(h, copy, out, 3, capacity) {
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
                                    if !room(h, copy, out, 1, capacity) {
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
                    let code = transformed(h, c, &mut once, all);
                    let total = cluster(h, src.sub(1));
                    let charlen = char_bytes(code);
                    if !room(h, copy, out, charlen, capacity) {
                        return 0;
                    }
                    if copy {
                        unicode::reovim_utf_char2bytes(code, dest.add(out));
                    }
                    out += charlen - 1;
                    let len = utf8::reovim_utf_ptr2len(src.sub(1)) as usize;
                    if len < total {
                        if !room(h, copy, out, total - len, capacity) {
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
                    if (*h.rex()).single.is_null() {
                        let m = (*h.rex()).multi;
                        line_number = (*m).start[n].line;
                        if line_number < 0 || (*m).end[n].line < 0 {
                            s = ptr::null_mut();
                        } else {
                            s = line(h, line_number).add((*m).start[n].col as usize);
                            remaining = if (*m).end[n].line == line_number {
                                (*m).end[n].col - (*m).start[n].col
                            } else {
                                line_len(h, line_number) - (*m).start[n].col
                            };
                        }
                    } else {
                        let m = (*h.rex()).single;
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
                                if (*h.rex()).single.is_null() {
                                    let m = (*h.rex()).multi;
                                    if (*m).end[n].line == line_number {
                                        break;
                                    }
                                    if !room(h, copy, out, 1, capacity) {
                                        return 0;
                                    }
                                    if copy {
                                        *dest.add(out) = b'\r';
                                    }
                                    out += 1;
                                    line_number += 1;
                                    s = line(h, line_number);
                                    remaining = if (*m).end[n].line == line_number {
                                        (*m).end[n].col
                                    } else {
                                        line_len(h, line_number)
                                    };
                                } else {
                                    break;
                                }
                            } else if *s == 0 {
                                if copy {
                                    crate::regex::reovim_regex_sub_error(3);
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
                                        if !room(h, copy, out, len, capacity) {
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
                                    if !room(h, copy, out, 2, capacity) {
                                        return 0;
                                    }
                                    if copy {
                                        *dest.add(out) = b'\\';
                                        *dest.add(out + 1) = *s;
                                    }
                                    out += 2;
                                } else {
                                    let code = transformed(
                                        h,
                                        utf8::reovim_utf_ptr2char(s),
                                        &mut once,
                                        all,
                                    );
                                    let len = utf8::reovim_utf_ptr2len(s) - 1;
                                    s = s.add(len as usize);
                                    remaining -= len;
                                    let charlen = char_bytes(code);
                                    if !room(h, copy, out, charlen, capacity) {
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
    h: &RegexHost,
    source: *mut u8,
    expr: *mut Value,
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
            vim_regsub_both_inner::<true>(h, source, expr, dest, capacity, flags)
        } else {
            vim_regsub_both_inner::<false>(h, source, expr, dest, capacity, flags)
        }
    }
}

unsafe fn vim_regsub(
    h: &RegexHost,
    m: *mut Match,
    source: *mut u8,
    expr: *mut Value,
    dest: *mut u8,
    len: i32,
    flags: i32,
) -> i32 {
    unsafe {
        let busy = *h.rex_in_use();
        let mut saved = core::mem::MaybeUninit::<Rex>::uninit();
        if busy {
            ptr::copy_nonoverlapping(h.rex(), saved.as_mut_ptr(), 1);
        }
        *h.rex_in_use() = true;
        (*h.rex()).single = m;
        (*h.rex()).multi = ptr::null_mut();
        (*h.rex()).maxline = 0;
        (*h.rex()).buf = *h.current_buf();
        (*h.rex()).linebreak = true;
        let result = vim_regsub_both(h, source, expr, dest, len, flags);
        *h.rex_in_use() = busy;
        if busy {
            ptr::copy_nonoverlapping(saved.as_ptr(), h.rex(), 1);
        }
        result
    }
}
unsafe fn vim_regsub_multi(
    h: &RegexHost,
    m: *mut MultiMatch,
    line: i32,
    source: *mut u8,
    dest: *mut u8,
    len: i32,
    flags: i32,
) -> i32 {
    unsafe {
        let busy = *h.rex_in_use();
        let mut saved = core::mem::MaybeUninit::<Rex>::uninit();
        if busy {
            ptr::copy_nonoverlapping(h.rex(), saved.as_mut_ptr(), 1);
        }
        *h.rex_in_use() = true;
        (*h.rex()).single = ptr::null_mut();
        (*h.rex()).multi = m;
        (*h.rex()).buf = *h.current_buf();
        (*h.rex()).first = line;
        (*h.rex()).maxline = ptr::read(
            (*h.current_buf())
                .cast::<u8>()
                .add(h.buffer_line_count())
                .cast::<i32>(),
        ) - line;
        (*h.rex()).linebreak = false;
        let result = vim_regsub_both(h, source, ptr::null_mut(), dest, len, flags);
        *h.rex_in_use() = busy;
        if busy {
            ptr::copy_nonoverlapping(saved.as_ptr(), h.rex(), 1);
        }
        result
    }
}
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Replacement, destination and borrowed host state follow the pinned C contract.
        #[allow(clippy::too_many_arguments, dead_code)]
        pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const RegexHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
export!(reovim_vim_regsub,vim_regsub,(m:*mut Match,source:*mut u8,expr:*mut Value,dest:*mut u8,len:i32,flags:i32) -> i32);
export!(reovim_vim_regsub_multi,vim_regsub_multi,(m:*mut MultiMatch,line:i32,source:*mut u8,dest:*mut u8,len:i32,flags:i32) -> i32);
export!(reovim_vim_regsub_both,vim_regsub_both,(source:*mut u8,expr:*mut Value,dest:*mut u8,len:i32,flags:i32) -> i32);
