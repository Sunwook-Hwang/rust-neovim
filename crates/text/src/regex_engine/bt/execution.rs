//! Sequential BT instructions share decoding and capture bookkeeping in Rust.
use super::*;
const FAIL: i32 = 1;
const CONT: i32 = 2;
const BREAK: i32 = 3;
const MATCHED: i32 = 4;
const NO: i32 = 5;
#[repr(C)]
pub(super) struct Star {
    pub next: i32,
    pub folded: i32,
    pub count: i64,
    pub min: i64,
    pub max: i64,
}
#[repr(C)]
struct BackPosition {
    scan: *mut u8,
    saved: Saved,
}
unsafe fn save_capture(item: *mut RegItem, z: bool, end: bool, n: usize) {
    unsafe {
        let saved = ptr::addr_of_mut!((*item).saved).cast::<SaveExpr>();
        if (*super::super::rex()).single.is_null() {
            let base = if z {
                if end {
                    super::super::reg_endzpos()
                } else {
                    super::super::reg_startzpos()
                }
            } else if end {
                (*super::super::rex()).endpos
            } else {
                (*super::super::rex()).startpos
            };
            save_se_multi(saved, base.add(n));
        } else {
            let base = if z {
                if end {
                    super::super::reg_endzp()
                } else {
                    super::super::reg_startzp()
                }
            } else if end {
                (*super::super::rex()).endp
            } else {
                (*super::super::rex()).startp
            };
            save_se_one(saved, base.add(n));
        }
    }
}
unsafe fn extra_stack(size: usize) -> bool {
    unsafe {
        if i64::from((*super::super::regstack()).len as u32 >> 10)
            >= crate::regex_engine::maxmem_value()
        {
            super::super::message(
                c"E363: Pattern uses more memory than 'maxmempattern'"
                    .as_ptr()
                    .cast(),
            );
            false
        } else {
            super::super::grow(super::super::regstack(), size as i32);
            (*super::super::regstack()).len += size as i32;
            true
        }
    }
}
unsafe fn limit(scan: *mut u8, offset: usize) -> i64 {
    unsafe {
        i64::from(u32::from_be_bytes([
            *scan.add(offset),
            *scan.add(offset + 1),
            *scan.add(offset + 2),
            *scan.add(offset + 3),
        ]))
    }
}
pub(super) unsafe fn step(scan: *mut u8, next: *mut *mut u8) -> i32 {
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
                let mut p = Pos { line: 0, col: 0 };
                let exists = super::super::mark_position((*r).buf, i32::from(*operand), &mut p);
                if multi {
                    (*r).line = line((*r).line_number);
                    (*r).input = (*r).line.offset(col);
                }
                if !exists || p.line <= 0 {
                    status = NO;
                } else {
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
                }
            }
            208 => {
                if !reg_match_visual() {
                    status = NO;
                }
            }
            204 => {
                if !multi || re_num_cmp(((*r).line_number + (*r).first) as u32, scan) == 0 {
                    status = NO;
                }
            }
            205 => {
                if re_num_cmp((*r).input.offset_from((*r).line) as u32 + 1, scan) == 0 {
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
                if re_num_cmp(v as u32 + 1, scan) == 0 {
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
                            let yes =
                                i32::from(*super::super::class_tab().add(c as usize)) & mask != 0;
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
                let mut i = 0;
                let array = super::super::backpos();
                while i < (*array).len
                    && (*(*array).data.cast::<BackPosition>().add(i as usize)).scan != scan
                {
                    i += 1;
                }
                if i == (*array).len {
                    super::super::grow(array, 1);
                    (*array).len += 1;
                    (*(*array).data.cast::<BackPosition>().add(i as usize)).scan = scan;
                } else if reg_save_equal(ptr::addr_of!(
                    (*(*array).data.cast::<BackPosition>().add(i as usize)).saved
                )) {
                    status = NO;
                }
                if status != NO {
                    reg_save(
                        ptr::addr_of_mut!(
                            (*(*array).data.cast::<BackPosition>().add(i as usize)).saved
                        ),
                        array,
                    );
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
                let item = regstack_push(
                    if z {
                        if end { 4 } else { 3 }
                    } else if end {
                        2
                    } else {
                        1
                    },
                    scan,
                );
                if item.is_null() {
                    status = FAIL;
                } else {
                    (*item).no = (op - base) as i16;
                    save_capture(item, z, end, (op - base) as usize);
                }
            }
            NOPEN | NCLOSE => {
                if regstack_push(0, scan).is_null() {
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
                } else if regstack_push(5, scan).is_null() {
                    status = FAIL;
                } else {
                    status = BREAK;
                }
            }
            BRACE_LIMITS => {
                let n = i32::from(**next);
                if n == BRACE_SIMPLE {
                    *super::super::brace_simple_min() = limit(scan, 3);
                    *super::super::brace_simple_max() = limit(scan, 7);
                } else if (140..150).contains(&n) {
                    let i = (n - 140) as usize;
                    *super::super::brace_min().add(i) = limit(scan, 3);
                    *super::super::brace_max().add(i) = limit(scan, 7);
                    *super::super::brace_count().add(i) = 0;
                } else {
                    super::super::internal_message(c"BRACE_LIMITS".as_ptr().cast());
                    status = FAIL;
                }
            }
            140..=149 => {
                let i = (op - 140) as usize;
                *super::super::brace_count().add(i) += 1;
                let count = i64::from(*super::super::brace_count().add(i));
                let min = *super::super::brace_min().add(i);
                let max = *super::super::brace_max().add(i);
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
                    let item = regstack_push(state, scan);
                    if item.is_null() {
                        status = FAIL;
                    } else {
                        if state != 8 {
                            (*item).no = i as i16;
                            *next = operand;
                        }
                        reg_save(ptr::addr_of_mut!((*item).saved), super::super::backpos());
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
                    *super::super::brace_simple_min()
                } else if op == STAR {
                    0
                } else {
                    1
                };
                let max = if op == BRACE_SIMPLE {
                    *super::super::brace_simple_max()
                } else {
                    32767i64 << 16
                };
                let count = i64::from(regrepeat(operand, max));
                if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                    return FAIL;
                }
                if count < min.min(max) {
                    status = NO;
                } else if !extra_stack(size_of::<Star>()) {
                    status = FAIL;
                } else {
                    let item = regstack_push(if min <= max { 12 } else { 13 }, scan);
                    if item.is_null() {
                        status = FAIL;
                    } else {
                        ptr::write(
                            item.cast::<Star>().sub(1),
                            Star {
                                next: i32::from(first),
                                folded,
                                count,
                                min,
                                max,
                            },
                        );
                        status = BREAK;
                    }
                }
            }
            NOMATCH | MATCH | SUBPAT => {
                let item = regstack_push(9, scan);
                if item.is_null() {
                    status = FAIL;
                } else {
                    (*item).no = op as i16;
                    reg_save(ptr::addr_of_mut!((*item).saved), super::super::backpos());
                    *next = operand;
                }
            }
            BEHIND | NOBEHIND => {
                if !extra_stack(size_of::<Behind>()) {
                    status = FAIL;
                } else {
                    let item = regstack_push(10, scan);
                    if item.is_null() {
                        status = FAIL;
                    } else {
                        save_subexpr(item.cast::<Behind>().sub(1));
                        (*item).no = op as i16;
                        reg_save(ptr::addr_of_mut!((*item).saved), super::super::backpos());
                    }
                }
            }
            BHPOS => {
                if !reg_save_equal(super::super::behind_position()) {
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
unsafe fn restore_capture(item: *mut RegItem) {
    unsafe {
        let state = (*item).state;
        let z = matches!(state, 3 | 4);
        let end = matches!(state, 2 | 4);
        let n = (*item).no as usize;
        if (*super::super::rex()).single.is_null() {
            let base = if z {
                if end {
                    super::super::reg_endzpos()
                } else {
                    super::super::reg_startzpos()
                }
            } else if end {
                (*super::super::rex()).endpos
            } else {
                (*super::super::rex()).startpos
            };
            *base.add(n) = (*item).saved.location.pos;
        } else {
            let base = if z {
                if end {
                    super::super::reg_endzp()
                } else {
                    super::super::reg_startzp()
                }
            } else if end {
                (*super::super::rex()).endp
            } else {
                (*super::super::rex()).startp
            };
            *base.add(n) = (*item).saved.location.ptr;
        }
    }
}
unsafe fn back_char(p: *mut u8) -> *mut u8 {
    unsafe {
        let q = p.sub(1);
        q.sub(crate::regex_engine::reovim_regex_head_off((*super::super::rex()).line, q) as usize)
    }
}
unsafe fn top() -> *mut RegItem {
    unsafe {
        if (*super::super::regstack()).len == 0 {
            return ptr::null_mut();
        }
        (*super::super::regstack())
            .data
            .add((*super::super::regstack()).len as usize)
            .cast::<RegItem>()
            .sub(1)
    }
}
pub(super) unsafe fn regmatch(mut scan: *mut u8, time: *const u64, timed_out: *mut i32) -> bool {
    unsafe {
        let r = super::super::rex();
        let stack = super::super::regstack();
        let backs = super::super::backpos();
        (*stack).len = 0;
        (*backs).len = 0;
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
            while (*stack).len != 0 && status != FAIL {
                let item = top();
                let saved = ptr::addr_of_mut!((*item).saved);
                match (*item).state {
                    0 => regstack_pop(&mut scan),
                    1..=4 => {
                        if status == NO {
                            restore_capture(item);
                        }
                        regstack_pop(&mut scan);
                    }
                    5 => {
                        if status == MATCHED {
                            regstack_pop(&mut scan);
                        } else {
                            if status != BREAK {
                                reg_restore(saved, backs);
                                scan = (*item).scan;
                            }
                            if scan.is_null() || i32::from(*scan) != BRANCH {
                                status = NO;
                                regstack_pop(&mut scan);
                            } else {
                                (*item).scan = regnext(scan);
                                reg_save(saved, backs);
                                scan = scan.add(3);
                            }
                        }
                    }
                    6 | 7 => {
                        let state = (*item).state;
                        if status == NO {
                            reg_restore(saved, backs);
                            *super::super::brace_count().add((*item).no as usize) -= 1;
                            if state == 7 {
                                status = CONT;
                            }
                        }
                        regstack_pop(&mut scan);
                        if status == CONT && state == 7 {
                            scan = regnext(scan);
                        }
                    }
                    8 => {
                        if status == NO {
                            reg_restore(saved, backs);
                        }
                        regstack_pop(&mut scan);
                        if status == NO {
                            scan = scan.add(3);
                            status = CONT;
                        }
                    }
                    9 => {
                        if status
                            == if i32::from((*item).no) == NOMATCH {
                                MATCHED
                            } else {
                                NO
                            }
                        {
                            status = NO;
                        } else {
                            status = CONT;
                            if i32::from((*item).no) != SUBPAT {
                                reg_restore(saved, backs);
                            }
                        }
                        regstack_pop(&mut scan);
                        if status == CONT {
                            scan = regnext(scan);
                        }
                    }
                    10 => {
                        let behind = item.cast::<Behind>().sub(1);
                        if status == NO {
                            regstack_pop(&mut scan);
                            (*stack).len -= size_of::<Behind>() as i32;
                        } else {
                            reg_save(ptr::addr_of_mut!((*behind).after), backs);
                            (*behind).behind = *super::super::behind_position();
                            *super::super::behind_position() = *saved;
                            (*item).state = 11;
                            reg_restore(saved, backs);
                            scan = (*item).scan.add(7);
                        }
                    }
                    11 => {
                        let behind = item.cast::<Behind>().sub(1);
                        if status == MATCHED && reg_save_equal(super::super::behind_position()) {
                            *super::super::behind_position() = (*behind).behind;
                            if i32::from((*item).no) == BEHIND {
                                reg_restore(ptr::addr_of_mut!((*behind).after), backs);
                            } else {
                                status = NO;
                                restore_subexpr(behind);
                            }
                            regstack_pop(&mut scan);
                            (*stack).len -= size_of::<Behind>() as i32;
                        } else {
                            let limit = limit((*item).scan, 3);
                            let mut advance = true;
                            if (*r).single.is_null() {
                                let mut p = (*saved).location.pos;
                                let target = (*super::super::behind_position()).location.pos;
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
                                        (*saved).location.pos = p;
                                        if line(p.line).is_null() {
                                            advance = false;
                                        } else {
                                            reg_restore(saved, backs);
                                            p.col = garray::string_len((*r).line) as i32;
                                        }
                                    }
                                } else {
                                    let text = line(p.line);
                                    let q = text.offset(p.col as isize - 1);
                                    p.col -=
                                        crate::regex_engine::reovim_regex_head_off(text, q) + 1;
                                }
                                (*saved).location.pos = p;
                            } else {
                                let p = (*saved).location.ptr;
                                if p == (*r).line {
                                    advance = false;
                                } else {
                                    let q = back_char(p);
                                    (*saved).location.ptr = q;
                                    if limit > 0
                                        && (*super::super::behind_position())
                                            .location
                                            .ptr
                                            .offset_from(q)
                                            as i64
                                            > limit
                                    {
                                        advance = false;
                                    }
                                }
                            }
                            if advance {
                                reg_restore(saved, backs);
                                scan = (*item).scan.add(7);
                                if status == MATCHED {
                                    status = NO;
                                    restore_subexpr(behind);
                                }
                            } else {
                                *super::super::behind_position() = (*behind).behind;
                                if i32::from((*item).no) == NOBEHIND {
                                    reg_restore(ptr::addr_of_mut!((*behind).after), backs);
                                    status = MATCHED;
                                } else if status == MATCHED {
                                    status = NO;
                                    restore_subexpr(behind);
                                }
                                regstack_pop(&mut scan);
                                (*stack).len -= size_of::<Behind>() as i32;
                            }
                        }
                    }
                    12 | 13 => {
                        let star = item.cast::<Star>().sub(1);
                        if status == MATCHED {
                            regstack_pop(&mut scan);
                            (*stack).len -= size_of::<Star>() as i32;
                        } else {
                            if status != BREAK {
                                reg_restore(saved, backs);
                            }
                            loop {
                                if status != BREAK {
                                    if (*item).state == 12 {
                                        (*star).count -= 1;
                                        if (*star).count < (*star).min {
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
                                        if (*star).count == (*star).min
                                            || regrepeat((*item).scan.add(3), 1) == 0
                                        {
                                            break;
                                        }
                                        (*star).count += 1;
                                    }
                                    if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20)
                                        .cast::<bool>()
                                    {
                                        break;
                                    }
                                } else {
                                    status = NO;
                                }
                                if (*star).next == 0
                                    || i32::from(*(*r).input) == (*star).next
                                    || i32::from(*(*r).input) == (*star).folded
                                {
                                    reg_save(saved, backs);
                                    scan = regnext((*item).scan);
                                    status = CONT;
                                    break;
                                }
                            }
                            if status != CONT {
                                regstack_pop(&mut scan);
                                (*stack).len -= size_of::<Star>() as i32;
                                status = NO;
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
                if status == CONT || item == top() {
                    break;
                }
            }
            if status == CONT {
                continue;
            }
            if (*stack).len == 0 || status == FAIL {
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
