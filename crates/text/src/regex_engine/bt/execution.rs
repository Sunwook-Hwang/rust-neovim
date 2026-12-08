//! Sequential BT instructions share decoding and capture bookkeeping in Rust.
use super::*;
const FAIL: i32 = 1;
const CONT: i32 = 2;
const BREAK: i32 = 3;
const MATCHED: i32 = 4;
const NO: i32 = 5;
fn save_capture(item: &mut RegItem, z: bool, end: bool, n: usize) {
    // SAFETY: `n` is an in-bounds capture index and `rex()` holds editor-thread pointers.
    unsafe {
        let r = super::super::rex();
        if (*r).single.is_null() {
            if z {
                let cur = Pos {
                    line: (*r).line_number,
                    col: (*r).input.offset_from((*r).line) as i32,
                };
                item.saved.location.pos = super::super::zsub_swap_pos(end, n, cur);
            } else {
                let base = if end { (*r).endpos } else { (*r).startpos };
                save_se_multi(&mut item.saved.location, &mut *base.add(n));
            }
        } else if z {
            item.saved.location.ptr = super::super::zsub_swap_ptr(end, n, (*r).input);
        } else {
            let base = if end { (*r).endp } else { (*r).startp };
            save_se_one(&mut item.saved.location, &mut *base.add(n));
        }
    }
}
fn push_frame(frame: super::super::RegFrame) -> bool {
    if super::super::regstack_try_push(frame, crate::regex_engine::maxmem_value()) {
        true
    } else {
        // SAFETY: `message()` displays a static NUL-terminated error message on overflow.
        unsafe {
            super::super::message(
                c"E363: Pattern uses more memory than 'maxmempattern'"
                    .as_ptr()
                    .cast(),
            );
        }
        false
    }
}
#[inline]
fn limit(bytes: &[u8]) -> i64 {
    i64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}
pub(super) fn step(scan: *mut u8, next: *mut *mut u8) -> i32 {
    // SAFETY: `scan` points into a live BT bytecode program and `rex()` holds active match state.
    unsafe {
        let r = super::super::rex();
        let multi = (*r).single.is_null();
        let raw = i32::from(*scan);
        let newline = (50..=78).contains(&raw);
        if !(*r).linebreak
            && newline
            && multi
            && *(*r).input == 0
            && (*r).line_number <= (*r).maxline
        {
            reg_nextline();
            return CONT;
        }
        if (*r).linebreak && newline && *(*r).input == 10 {
            (*r).input = (*r).input.add(cluster((*r).input));
            return CONT;
        }
        let op = if newline { raw - 30 } else { raw };
        let operand = scan.add(3);
        let mut status = CONT;
        match op {
            1 => {
                if (*r).input != (*r).line {
                    status = NO;
                }
            }
            2 => {
                if *(*r).input != 0 {
                    status = NO;
                }
            }
            201 => {
                if (*r).line_number != 0 || (*r).input != (*r).line || (multi && (*r).first > 1) {
                    status = NO;
                }
            }
            202 => {
                if (*r).line_number != (*r).maxline || *(*r).input != 0 {
                    status = NO;
                }
            }
            203 => {
                if (*r).win.is_null() {
                    status = NO;
                } else {
                    let p = ptr::read(
                        (*r).win
                            .cast::<u8>()
                            .add(super::super::window_cursor())
                            .cast::<crate::regex_engine::Position>(),
                    );
                    if p.line != (*r).line_number + (*r).first
                        || p.col != (*r).input.offset_from((*r).line) as i32
                    {
                        status = NO;
                    }
                }
            }
            207 => {
                let col = if multi {
                    (*r).input.offset_from((*r).line)
                } else {
                    0
                };
                let p = super::super::mark_position(i32::from(*operand));
                if multi {
                    (*r).line = line((*r).line_number);
                    (*r).input = (*r).line.offset(col);
                }
                if let Some(p) = p.filter(|p| p.line > 0) {
                    let lnum = (*r).line_number + (*r).first;
                    let mark_col = if p.line == lnum && p.col == i32::MAX {
                        line_len(p.line - (*r).first)
                    } else {
                        p.col
                    };
                    let cmp = *operand.add(1);
                    let ordering = if p.line == lnum {
                        mark_col.cmp(&((*r).input.offset_from((*r).line) as i32))
                    } else {
                        p.line.cmp(&lnum)
                    };
                    if match ordering {
                        core::cmp::Ordering::Equal => matches!(cmp, b'<' | b'>'),
                        core::cmp::Ordering::Less => cmp != b'>',
                        core::cmp::Ordering::Greater => cmp != b'<',
                    } {
                        status = NO;
                    }
                } else {
                    status = NO;
                }
            }
            208 => {
                if !reg_match_visual() {
                    status = NO;
                }
            }
            204 => {
                let bytes = core::slice::from_raw_parts(scan, 8);
                if !multi || re_num_cmp(((*r).line_number + (*r).first) as u32, bytes) == 0 {
                    status = NO;
                }
            }
            205 => {
                let bytes = core::slice::from_raw_parts(scan, 8);
                if re_num_cmp((*r).input.offset_from((*r).line) as u32 + 1, bytes) == 0 {
                    status = NO;
                }
            }
            206 => {
                let win = if (*r).win.is_null() {
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>()
                } else {
                    (*r).win
                };
                let mut n = if multi {
                    (*r).first + (*r).line_number
                } else {
                    1
                };
                let buf = ptr::read(
                    win.cast::<u8>()
                        .add(super::super::window_buffer())
                        .cast::<*mut c_void>(),
                );
                if multi
                    && (n <= 0
                        || n > ptr::read(
                            buf.cast::<u8>()
                                .add(super::super::buffer_line_count())
                                .cast::<i32>(),
                        ))
                {
                    n = 1;
                }
                let v = crate::regex_engine::reovim_regex_virtual_width(
                    win,
                    n,
                    (*r).line,
                    (*r).input.offset_from((*r).line) as i32,
                );
                let bytes = core::slice::from_raw_parts(scan, 8);
                if re_num_cmp(v as u32 + 1, bytes) == 0 {
                    status = NO;
                }
            }
            15 => {
                let empty = *(*r).input == 0;
                let class = crate::regex_engine::reovim_regex_class((*r).input, (*r).buf);
                if empty || class <= 1 || reg_prev_class() == class {
                    status = NO;
                }
            }
            16 => {
                let prev = reg_prev_class();
                if (*r).input == (*r).line
                    || crate::regex_engine::reovim_regex_class((*r).input, (*r).buf) == prev
                    || prev == 0
                    || prev == 1
                {
                    status = NO;
                }
            }
            20 | 23..=48 => {
                let c = utf8::reovim_utf_ptr2char((*r).input);
                let accepted = match op {
                    20 => c != 0,
                    23 | 24 => {
                        super::super::is_ident(c) && (op == 23 || !(*(*r).input).is_ascii_digit())
                    }
                    25 | 26 => {
                        super::super::word_text((*r).input, (*r).buf)
                            && (op == 25 || !(*(*r).input).is_ascii_digit())
                    }
                    27 | 28 => {
                        crate::regex_engine::reovim_regex_is_file(c)
                            && (op == 27 || !(*(*r).input).is_ascii_digit())
                    }
                    29 | 30 => {
                        super::super::is_print(c) && (op == 29 || !(*(*r).input).is_ascii_digit())
                    }
                    31 => matches!(c, 9 | 32),
                    32 => c != 0 && !matches!(c, 9 | 32),
                    _ => {
                        let mask = [1, 2, 4, 8, 16, 32, 64, 128][((op - 33) / 2) as usize];
                        if c == 0 || !(0..256).contains(&c) {
                            op % 2 == 0 && c != 0
                        } else {
                            let yes = i32::from(super::super::class_tab_at(c as u8)) & mask != 0;
                            if op % 2 == 1 { yes } else { !yes }
                        }
                    }
                };
                if accepted {
                    (*r).input = (*r).input.add(cluster((*r).input));
                } else {
                    status = NO;
                }
            }
            5 => {
                if *operand != *(*r).input && !(*r).ic {
                    status = NO;
                } else if *operand != 0 {
                    let mut n = if *operand.add(1) == 0 && !(*r).ic {
                        1
                    } else {
                        garray::string_len(operand) as i32
                    };
                    if !(*operand.add(1) == 0 && !(*r).ic)
                        && cstrncmp(operand, (*r).input, &mut n) != 0
                    {
                        status = NO;
                    }
                    if status != NO
                        && compose((*r).input, (*r).input.offset(n as isize), ptr::null_mut())
                        && !(*r).icombine
                        && **next != 209
                    {
                        status = NO;
                    }
                    if status != NO {
                        (*r).input = (*r).input.offset(n as isize);
                    }
                }
            }
            21 | 22 => {
                let c = utf8::reovim_utf_ptr2char((*r).input);
                if c == 0 || cstrchr(operand, c).is_null() == (op == 21) {
                    status = NO;
                } else {
                    let n = cluster(operand) - utf8::reovim_utf_ptr2len(operand) as usize;
                    let q = operand.add(utf8::reovim_utf_ptr2len(operand) as usize);
                    (*r).input = (*r)
                        .input
                        .add(utf8::reovim_utf_ptr2len((*r).input) as usize);
                    for i in 0..n {
                        if *q.add(i) != *(*r).input.add(i) {
                            status = NO;
                            break;
                        }
                    }
                    (*r).input = (*r).input.add(n);
                }
            }
            200 => {
                let mut n = cluster(operand) as i32;
                if n < 2 {
                    return NO;
                }
                let ch = utf8::reovim_utf_ptr2char(operand);
                if legacy_composing(ch) {
                    status = NO;
                    let mut i = 0usize;
                    while *(*r).input.add(i) != 0 {
                        let input = utf8::reovim_utf_ptr2char((*r).input.add(i));
                        if !legacy_composing(input) {
                            if i > 0 {
                                break;
                            }
                        } else if ch == input {
                            n = (i + cluster((*r).input.add(i))) as i32;
                            status = MATCHED;
                            break;
                        }
                        i += utf8::reovim_utf_ptr2len((*r).input.add(i)) as usize;
                    }
                } else if cstrncmp(operand, (*r).input, &mut n) != 0 {
                    return NO;
                }
                (*r).input = (*r).input.offset(n as isize);
            }
            209 => {
                while legacy_composing(utf8::reovim_utf_ptr2char((*r).input)) {
                    (*r).input = (*r)
                        .input
                        .add(utf8::reovim_utf_ptr2len((*r).input) as usize);
                }
            }
            NOTHING => {}
            BACK => {
                let existing = super::super::backpos_find_saved(scan);
                if let Some((_, ref prev_saved)) = existing
                    && reg_save_equal(prev_saved)
                {
                    status = NO;
                }
                if status != NO {
                    let mut saved = Saved::zeroed();
                    reg_save(&mut saved);
                    super::super::backpos_set_or_push(existing.map(|(i, _)| i), scan, saved);
                }
            }
            80..=99 | 111..=119 | 121..=129 => {
                let z = op >= 110;
                let end = if z { op >= 120 } else { op >= 90 };
                let base = if z {
                    if end { 120 } else { 110 }
                } else if end {
                    90
                } else {
                    80
                };
                if z {
                    cleanup_zsubexpr();
                } else {
                    cleanup_subexpr();
                }
                let mut frame = super::super::RegFrame::plain(
                    if z {
                        if end { 4 } else { 3 }
                    } else if end {
                        2
                    } else {
                        1
                    },
                    scan,
                );
                frame.item.no = (op - base) as i16;
                save_capture(&mut frame.item, z, end, (op - base) as usize);
                if !push_frame(frame) {
                    status = FAIL;
                }
            }
            NOPEN | NCLOSE => {
                if !push_frame(super::super::RegFrame::plain(0, scan)) {
                    status = FAIL;
                }
            }
            101..=109 => {
                cleanup_subexpr();
                let n = (op - 100) as usize;
                let mut bytes = 0;
                if !multi {
                    let a = *(*r).startp.add(n);
                    let b = *(*r).endp.add(n);
                    if !a.is_null() && !b.is_null() {
                        bytes = b.offset_from(a) as i32;
                        if cstrncmp(a, (*r).input, &mut bytes) != 0 {
                            status = NO;
                        }
                    }
                } else {
                    let a = *(*r).startpos.add(n);
                    let b = *(*r).endpos.add(n);
                    if a.line >= 0 && b.line >= 0 {
                        if a.line == (*r).line_number && b.line == (*r).line_number {
                            bytes = b.col - a.col;
                            if cstrncmp((*r).line.offset(a.col as isize), (*r).input, &mut bytes)
                                != 0
                            {
                                status = NO;
                            }
                        } else {
                            let result =
                                match_with_backref(a.line, a.col, b.line, b.col, &mut bytes);
                            if result != MATCHED {
                                status = result;
                            }
                        }
                    }
                }
                (*r).input = (*r).input.offset(bytes as isize);
            }
            131..=139 => {
                cleanup_zsubexpr();
                let ext = *super::super::ext_in();
                if !ext.is_null() {
                    let text = (*ext).matches[(op - 130) as usize];
                    if !text.is_null() {
                        let mut n = garray::string_len(text) as i32;
                        if cstrncmp(text, (*r).input, &mut n) != 0 {
                            status = NO;
                        } else {
                            (*r).input = (*r).input.offset(n as isize);
                        }
                    }
                }
            }
            BRANCH => {
                if i32::from(**next) != BRANCH {
                    *next = operand;
                } else if !push_frame(super::super::RegFrame::plain(5, scan)) {
                    status = FAIL;
                } else {
                    status = BREAK;
                }
            }
            BRACE_LIMITS => {
                let n = i32::from(**next);
                if n == BRACE_SIMPLE {
                    super::super::brace_simple_min_set(limit(core::slice::from_raw_parts(
                        scan.add(3),
                        4,
                    )));
                    super::super::brace_simple_max_set(limit(core::slice::from_raw_parts(
                        scan.add(7),
                        4,
                    )));
                } else if (140..150).contains(&n) {
                    let i = (n - 140) as usize;
                    super::super::COMPLEX_BRACES.init(
                        i,
                        limit(core::slice::from_raw_parts(scan.add(3), 4)),
                        limit(core::slice::from_raw_parts(scan.add(7), 4)),
                    );
                } else {
                    super::super::internal_message(c"BRACE_LIMITS".as_ptr().cast());
                    status = FAIL;
                }
            }
            140..=149 => {
                let i = (op - 140) as usize;
                let (count, min, max) = super::super::COMPLEX_BRACES.inc_and_bounds(i);
                let state = if count <= min.min(max) {
                    6
                } else if min <= max && count <= max {
                    7
                } else if min > max && count <= min {
                    8
                } else {
                    -1
                };
                if state >= 0 {
                    let mut frame = super::super::RegFrame::plain(state, scan);
                    if state != 8 {
                        frame.item.no = i as i16;
                        *next = operand;
                    }
                    reg_save(&mut frame.item.saved);
                    if !push_frame(frame) {
                        status = FAIL;
                    }
                }
            }
            BRACE_SIMPLE | STAR | PLUS => {
                let first = if **next == 5 { *(*next).add(3) } else { 0 };
                let folded = if **next == 5 && (*r).ic {
                    if super::super::is_upper(i32::from(first)) {
                        super::super::case_lower(i32::from(first))
                    } else {
                        super::super::case_upper(i32::from(first))
                    }
                } else {
                    i32::from(first)
                };
                let min = if op == BRACE_SIMPLE {
                    super::super::brace_simple_min_get()
                } else if op == STAR {
                    0
                } else {
                    1
                };
                let max = if op == BRACE_SIMPLE {
                    super::super::brace_simple_max_get()
                } else {
                    32767i64 << 16
                };
                let count = i64::from(regrepeat(operand, max));
                if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                    return FAIL;
                }
                if count < min.min(max) {
                    status = NO;
                } else {
                    let frame = super::super::RegFrame::with_star(
                        if min <= max { 12 } else { 13 },
                        scan,
                        super::super::Star {
                            next: i32::from(first),
                            folded,
                            count,
                            min,
                            max,
                        },
                    );
                    if !push_frame(frame) {
                        status = FAIL;
                    } else {
                        status = BREAK;
                    }
                }
            }
            NOMATCH | MATCH | SUBPAT => {
                let mut frame = super::super::RegFrame::plain(9, scan);
                frame.item.no = op as i16;
                reg_save(&mut frame.item.saved);
                if !push_frame(frame) {
                    status = FAIL;
                } else {
                    *next = operand;
                }
            }
            BEHIND | NOBEHIND => {
                let mut behind = Behind::zeroed();
                save_subexpr(&mut behind);
                let mut frame = super::super::RegFrame::with_behind(10, scan, behind);
                frame.item.no = op as i16;
                reg_save(&mut frame.item.saved);
                if !push_frame(frame) {
                    status = FAIL;
                }
            }
            BHPOS => {
                let behind = super::super::behind_pos_get();
                if !reg_save_equal(&behind) {
                    status = NO;
                }
            }
            18 => {
                let c = i32::from(*(*r).input);
                if (c != 0 || !multi || (*r).line_number > (*r).maxline || (*r).linebreak)
                    && (c != 10 || !(*r).linebreak)
                {
                    status = NO;
                } else if (*r).linebreak {
                    (*r).input = (*r).input.add(cluster((*r).input));
                } else {
                    reg_nextline();
                }
            }
            END => status = MATCHED,
            _ => {
                super::super::internal_message(c"E44: Corrupted regexp program".as_ptr().cast());
                status = FAIL;
            }
        }
        status
    }
}
fn restore_capture(item: &RegItem) {
    // SAFETY: Caller passes a valid `RegItem` captured during `save_capture`.
    unsafe {
        let state = item.state;
        let z = matches!(state, 3 | 4);
        let end = matches!(state, 2 | 4);
        let n = item.no as usize;
        let r = super::super::rex();
        if (*r).single.is_null() {
            if z {
                super::super::zsub_set_pos(end, n, item.saved.location.pos);
            } else {
                let base = if end { (*r).endpos } else { (*r).startpos };
                *base.add(n) = item.saved.location.pos;
            }
        } else if z {
            super::super::zsub_set_ptr(end, n, item.saved.location.ptr);
        } else {
            let base = if end { (*r).endp } else { (*r).startp };
            *base.add(n) = item.saved.location.ptr;
        }
    }
}
fn back_char(p: *mut u8) -> *mut u8 {
    // SAFETY: `p` points past the start of the active NUL-terminated `rex().line`.
    unsafe {
        let q = p.sub(1);
        q.sub(crate::regex_engine::reovim_regex_head_off((*super::super::rex()).line, q) as usize)
    }
}
pub(super) fn regmatch(mut scan: *mut u8, time: *const u64, timed_out: *mut i32) -> bool {
    // SAFETY: `scan` points into a live BT program and `time`/`timed_out` are valid optional timeout pointers.
    unsafe {
        let r = super::super::rex();
        super::super::regstack_reset();
        super::super::backpos_reset();
        let mut time_count = 0;
        loop {
            reg_breakcheck();
            let mut status;
            loop {
                if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
                    || scan.is_null()
                {
                    status = FAIL;
                    break;
                }
                if !time.is_null() {
                    time_count += 1;
                    if time_count == 100 {
                        time_count = 0;
                        if crate::upcalls::reovim_upcall_l4e_profile_passed_limit(*time) {
                            if !timed_out.is_null() {
                                *timed_out = 1;
                            }
                            status = FAIL;
                            break;
                        }
                    }
                }
                let mut next = regnext(scan);
                status = step(scan, &mut next);
                if status != CONT {
                    break;
                }
                scan = next;
            }
            while status != FAIL
                && let Some(mut frame) = super::super::regstack_pop_frame()
            {
                let mut keep = false;
                match frame.item.state {
                    0 => {
                        scan = frame.item.scan;
                    }
                    1..=4 => {
                        if status == NO {
                            restore_capture(&frame.item);
                        }
                        scan = frame.item.scan;
                    }
                    5 => {
                        if status == MATCHED {
                            scan = frame.item.scan;
                        } else {
                            if status != BREAK {
                                reg_restore(&frame.item.saved);
                                scan = frame.item.scan;
                            }
                            if scan.is_null() || i32::from(*scan) != BRANCH {
                                status = NO;
                                scan = frame.item.scan;
                            } else {
                                frame.item.scan = regnext(scan);
                                reg_save(&mut frame.item.saved);
                                scan = scan.add(3);
                                keep = true;
                            }
                        }
                    }
                    6 | 7 => {
                        let state = frame.item.state;
                        if status == NO {
                            reg_restore(&frame.item.saved);
                            super::super::COMPLEX_BRACES.dec(frame.item.no as usize);
                            if state == 7 {
                                status = CONT;
                            }
                        }
                        scan = frame.item.scan;
                        if status == CONT && state == 7 {
                            scan = regnext(scan);
                        }
                    }
                    8 => {
                        if status == NO {
                            reg_restore(&frame.item.saved);
                        }
                        scan = frame.item.scan;
                        if status == NO {
                            scan = scan.add(3);
                            status = CONT;
                        }
                    }
                    9 => {
                        if status
                            == if i32::from(frame.item.no) == NOMATCH {
                                MATCHED
                            } else {
                                NO
                            }
                        {
                            status = NO;
                        } else {
                            status = CONT;
                            if i32::from(frame.item.no) != SUBPAT {
                                reg_restore(&frame.item.saved);
                            }
                        }
                        scan = frame.item.scan;
                        if status == CONT {
                            scan = regnext(scan);
                        }
                    }
                    10 => {
                        if status == NO {
                            scan = frame.item.scan;
                        } else if let super::super::RegExtra::Behind(ref mut behind) = frame.extra {
                            reg_save(&mut behind.after);
                            behind.behind = super::super::behind_pos_get();
                            super::super::behind_pos_set(frame.item.saved);
                            frame.item.state = 11;
                            reg_restore(&frame.item.saved);
                            scan = frame.item.scan.add(7);
                            keep = true;
                        }
                    }
                    11 => {
                        let super::super::RegExtra::Behind(ref mut behind) = frame.extra else {
                            super::super::internal_message(
                                c"E44: Corrupted regexp program".as_ptr().cast(),
                            );
                            return false;
                        };
                        let cur_behind = super::super::behind_pos_get();
                        if status == MATCHED && reg_save_equal(&cur_behind) {
                            super::super::behind_pos_set(behind.behind);
                            if i32::from(frame.item.no) == BEHIND {
                                reg_restore(&behind.after);
                            } else {
                                status = NO;
                                restore_subexpr(behind);
                            }
                            scan = frame.item.scan;
                        } else {
                            let limit =
                                limit(core::slice::from_raw_parts(frame.item.scan.add(3), 4));
                            let mut advance = true;
                            if (*r).single.is_null() {
                                let mut p = frame.item.saved.location.pos;
                                let target = cur_behind.location.pos;
                                let distance = (if p.line < target.line {
                                    garray::string_len((*r).line) as i32
                                } else {
                                    target.col
                                }) - p.col;
                                if limit > 0 && i64::from(distance) >= limit {
                                    advance = false;
                                } else if p.col == 0 {
                                    if p.line < target.line {
                                        advance = false;
                                    } else {
                                        p.line -= 1;
                                        frame.item.saved.location.pos = p;
                                        if line(p.line).is_null() {
                                            advance = false;
                                        } else {
                                            reg_restore(&frame.item.saved);
                                            p.col = garray::string_len((*r).line) as i32;
                                        }
                                    }
                                } else {
                                    let text = line(p.line);
                                    let q = text.offset(p.col as isize - 1);
                                    p.col -=
                                        crate::regex_engine::reovim_regex_head_off(text, q) + 1;
                                }
                                frame.item.saved.location.pos = p;
                            } else {
                                let p = frame.item.saved.location.ptr;
                                if p == (*r).line {
                                    advance = false;
                                } else {
                                    let q = back_char(p);
                                    frame.item.saved.location.ptr = q;
                                    if limit > 0
                                        && cur_behind.location.ptr.offset_from(q) as i64 > limit
                                    {
                                        advance = false;
                                    }
                                }
                            }
                            if advance {
                                reg_restore(&frame.item.saved);
                                scan = frame.item.scan.add(7);
                                if status == MATCHED {
                                    status = NO;
                                    restore_subexpr(behind);
                                }
                                keep = true;
                            } else {
                                super::super::behind_pos_set(behind.behind);
                                if i32::from(frame.item.no) == NOBEHIND {
                                    reg_restore(&behind.after);
                                    status = MATCHED;
                                } else if status == MATCHED {
                                    status = NO;
                                    restore_subexpr(behind);
                                }
                                scan = frame.item.scan;
                            }
                        }
                    }
                    12 | 13 => {
                        let super::super::RegExtra::Star(ref mut star) = frame.extra else {
                            super::super::internal_message(
                                c"E44: Corrupted regexp program".as_ptr().cast(),
                            );
                            return false;
                        };
                        if status == MATCHED {
                            scan = frame.item.scan;
                        } else {
                            if status != BREAK {
                                reg_restore(&frame.item.saved);
                            }
                            loop {
                                if status != BREAK {
                                    if frame.item.state == 12 {
                                        star.count -= 1;
                                        if star.count < star.min {
                                            break;
                                        }
                                        if (*r).input == (*r).line {
                                            if (*r).line_number == 0 {
                                                status = NO;
                                                break;
                                            }
                                            (*r).line_number -= 1;
                                            (*r).line = line((*r).line_number);
                                            if (*r).line.is_null() {
                                                break;
                                            }
                                            (*r).input =
                                                (*r).line.add(line_len((*r).line_number) as usize);
                                            reg_breakcheck();
                                        } else {
                                            (*r).input = back_char((*r).input);
                                        }
                                    } else {
                                        if star.count == star.min
                                            || regrepeat(frame.item.scan.add(3), 1) == 0
                                        {
                                            break;
                                        }
                                        star.count += 1;
                                    }
                                    if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20)
                                        .cast::<bool>()
                                    {
                                        break;
                                    }
                                } else {
                                    status = NO;
                                }
                                if star.next == 0
                                    || i32::from(*(*r).input) == star.next
                                    || i32::from(*(*r).input) == star.folded
                                {
                                    reg_save(&mut frame.item.saved);
                                    scan = regnext(frame.item.scan);
                                    status = CONT;
                                    break;
                                }
                            }
                            if status != CONT {
                                scan = frame.item.scan;
                                status = NO;
                            } else {
                                keep = true;
                            }
                        }
                    }
                    _ => {
                        super::super::internal_message(
                            c"E44: Corrupted regexp program".as_ptr().cast(),
                        );
                        return false;
                    }
                }
                if keep {
                    super::super::regstack_push_back(frame);
                    break;
                }
                if status == CONT {
                    break;
                }
            }
            if status == CONT {
                continue;
            }
            if super::super::regstack_is_empty() || status == FAIL {
                if scan.is_null() {
                    super::super::internal_message(
                        c"E44: Corrupted regexp program".as_ptr().cast(),
                    );
                }
                return status == MATCHED;
            }
        }
    }
}
