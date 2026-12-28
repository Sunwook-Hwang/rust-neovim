//! Sequential BT instructions share decoding and capture bookkeeping in Rust.
use super::super::RegStack;
use super::*;
const FAIL: i32 = 1;
const CONT: i32 = 2;
const BREAK: i32 = 3;
const MATCHED: i32 = 4;
const NO: i32 = 5;
fn save_capture(rex: &mut Rex<'_>, item: &mut RegItem, z: bool, end: bool, n: usize) {
    let here = rex.here();
    item.saved.pos = if z {
        super::super::zsub_swap_pos(end, n, here)
    } else {
        core::mem::replace(&mut captures(rex, end)[n], here)
    };
}
/// The starts or the ends of the groups.
fn captures<'r>(rex: &'r mut Rex<'_>, end: bool) -> &'r mut [Pos; 10] {
    if end { rex.end } else { rex.start }
}
/// Reports a stack that outgrew 'maxmempattern'; `pushed` tells whether the item still fitted.
fn pushed_or_error(pushed: bool) -> bool {
    if !pushed {
        super::super::emsg_cstr(c"E363: Pattern uses more memory than 'maxmempattern'");
    }
    pushed
}
fn push_item(stack: &mut RegStack, item: RegItem) -> bool {
    pushed_or_error(stack.push(item, super::super::maxmem_value()))
}
#[inline]
fn limit(bytes: &[u8]) -> i64 {
    i64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}
pub(super) fn step(
    rex: &mut Rex<'_>,
    stack: &mut RegStack,
    scan: *mut u8,
    next: *mut *mut u8,
) -> i32 {
    // SAFETY: `scan` points into a live BT bytecode program and `rex` holds active match state.
    unsafe {
        let multi = rex.multi;
        // The end of the line is the character NUL, which the bytes C0 80 are too: only a byte that
        // starts a longer character has to be decoded.
        let current = || match *rex.input {
            byte @ ..0xc0 => i32::from(byte),
            _ => utf8::reovim_utf_ptr2char(rex.input),
        };
        let raw = i32::from(*scan);
        let newline = (50..=78).contains(&raw);
        if !rex.linebreak && newline && multi && *rex.input == 0 && rex.line_number <= rex.maxline {
            reg_nextline(rex);
            return CONT;
        }
        if rex.linebreak && newline && *rex.input == 10 {
            rex.input = rex.input.add(cluster(rex.input));
            return CONT;
        }
        let op = if newline { raw - 30 } else { raw };
        let operand = scan.add(3);
        let mut status = CONT;
        match op {
            1 => {
                if rex.input != rex.line {
                    status = NO;
                }
            }
            2 => {
                if current() != 0 {
                    status = NO;
                }
            }
            201 => {
                if rex.line_number != 0 || rex.input != rex.line || (multi && rex.first > 1) {
                    status = NO;
                }
            }
            202 => {
                if rex.line_number != rex.maxline || current() != 0 {
                    status = NO;
                }
            }
            203 => {
                let cursor = rex.win.map(|win| {
                    ptr::read(
                        win.as_ptr()
                            .cast::<u8>()
                            .add(super::super::window_cursor())
                            .cast::<crate::regex_engine::Position>(),
                    )
                });
                let here = (rex.line_number + rex.first, rex.column());
                if cursor.is_none_or(|p| (p.line, p.col) != here) {
                    status = NO;
                }
            }
            207 => {
                let col = if multi {
                    rex.input.offset_from(rex.line)
                } else {
                    0
                };
                let p = super::super::mark_position(rex, i32::from(*operand));
                if multi {
                    rex.line = line(rex, rex.line_number);
                    rex.input = rex.line.offset(col);
                }
                if let Some(p) = p.filter(|p| p.line > 0) {
                    let lnum = rex.line_number + rex.first;
                    let mark_col = if p.line == lnum && p.col == i32::MAX {
                        line_len(rex, p.line - rex.first)
                    } else {
                        p.col
                    };
                    let cmp = *operand.add(1);
                    let ordering = if p.line == lnum {
                        mark_col.cmp(&rex.column())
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
                if !reg_match_visual(rex) {
                    status = NO;
                }
            }
            204 => {
                let bytes = core::slice::from_raw_parts(scan, 8);
                if !multi || re_num_cmp((rex.line_number + rex.first) as u32, bytes) == 0 {
                    status = NO;
                }
            }
            205 => {
                let bytes = core::slice::from_raw_parts(scan, 8);
                if re_num_cmp(rex.input.offset_from(rex.line) as u32 + 1, bytes) == 0 {
                    status = NO;
                }
            }
            206 => {
                let win = rex.window();
                let mut n = if multi {
                    rex.first + rex.line_number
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
                let text = CStr::from_ptr(rex.line.cast()).to_bytes();
                let v = rex.live_window().map_or(0, |win| {
                    crate::upcalls::reovim_upcall_l5c_text_cells(win, n, text, rex.column())
                });
                let bytes = core::slice::from_raw_parts(scan, 8);
                if re_num_cmp(v as u32 + 1, bytes) == 0 {
                    status = NO;
                }
            }
            15 => {
                let empty = current() == 0;
                let class = crate::regex_engine::reovim_regex_class(rex.input, rex.buffer_ptr());
                if empty || class <= 1 || reg_prev_class(rex) == class {
                    status = NO;
                }
            }
            16 => {
                let prev = reg_prev_class(rex);
                if rex.input == rex.line
                    || crate::regex_engine::reovim_regex_class(rex.input, rex.buffer_ptr()) == prev
                    || prev == 0
                    || prev == 1
                {
                    status = NO;
                }
            }
            20 | 23..=48 => {
                let c = utf8::reovim_utf_ptr2char(rex.input);
                let accepted = match op {
                    20 => c != 0,
                    23 | 24 => {
                        super::super::is_ident(c) && (op == 23 || !(*rex.input).is_ascii_digit())
                    }
                    25 | 26 => {
                        super::super::word_text(rex.input, rex.buffer_ptr())
                            && (op == 25 || !(*rex.input).is_ascii_digit())
                    }
                    27 | 28 => {
                        crate::regex_engine::reovim_regex_is_file(c)
                            && (op == 27 || !(*rex.input).is_ascii_digit())
                    }
                    29 | 30 => {
                        super::super::is_print(c) && (op == 29 || !(*rex.input).is_ascii_digit())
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
                    rex.input = rex.input.add(cluster(rex.input));
                } else {
                    status = NO;
                }
            }
            5 => {
                if *operand != *rex.input && !rex.ic {
                    status = NO;
                } else if *operand != 0 {
                    let mut n = if *operand.add(1) == 0 && !rex.ic {
                        1
                    } else {
                        garray::string_len(operand) as i32
                    };
                    if !(*operand.add(1) == 0 && !rex.ic)
                        && cstrncmp(rex, operand, rex.input, &mut n) != 0
                    {
                        status = NO;
                    }
                    if status != NO
                        && compose(rex.input, rex.input.offset(n as isize), &mut 0)
                        && !rex.icombine
                        && **next != 209
                    {
                        status = NO;
                    }
                    if status != NO {
                        rex.input = rex.input.offset(n as isize);
                    }
                }
            }
            21 | 22 => {
                let c = utf8::reovim_utf_ptr2char(rex.input);
                if c == 0 || cstrchr(rex, operand, c).is_null() == (op == 21) {
                    status = NO;
                } else {
                    let n = cluster(operand) - utf8::reovim_utf_ptr2len(operand) as usize;
                    let q = operand.add(utf8::reovim_utf_ptr2len(operand) as usize);
                    rex.input = rex.input.add(utf8::reovim_utf_ptr2len(rex.input) as usize);
                    for i in 0..n {
                        if *q.add(i) != *rex.input.add(i) {
                            status = NO;
                            break;
                        }
                    }
                    rex.input = rex.input.add(n);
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
                    while *rex.input.add(i) != 0 {
                        let input = utf8::reovim_utf_ptr2char(rex.input.add(i));
                        if !legacy_composing(input) {
                            if i > 0 {
                                break;
                            }
                        } else if ch == input {
                            n = (i + cluster(rex.input.add(i))) as i32;
                            status = MATCHED;
                            break;
                        }
                        i += utf8::reovim_utf_ptr2len(rex.input.add(i)) as usize;
                    }
                } else if cstrncmp(rex, operand, rex.input, &mut n) != 0 {
                    return NO;
                }
                rex.input = rex.input.offset(n as isize);
            }
            209 => {
                while legacy_composing(utf8::reovim_utf_ptr2char(rex.input)) {
                    rex.input = rex.input.add(utf8::reovim_utf_ptr2len(rex.input) as usize);
                }
            }
            NOTHING => {}
            BACK => {
                let existing = super::super::backpos_find_saved(scan);
                if let Some((_, ref prev_saved)) = existing
                    && reg_save_equal(rex, prev_saved)
                {
                    status = NO;
                }
                if status != NO {
                    let mut saved = Saved::zeroed();
                    reg_save(rex, &mut saved);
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
                    cleanup_zsubexpr(rex);
                } else {
                    cleanup_subexpr(rex);
                }
                let mut item = RegItem::new(
                    if z {
                        if end { 4 } else { 3 }
                    } else if end {
                        2
                    } else {
                        1
                    },
                    scan,
                );
                item.no = (op - base) as i16;
                save_capture(rex, &mut item, z, end, (op - base) as usize);
                if !push_item(stack, item) {
                    status = FAIL;
                }
            }
            NOPEN | NCLOSE => {
                if !push_item(stack, RegItem::new(0, scan)) {
                    status = FAIL;
                }
            }
            101..=109 => {
                cleanup_subexpr(rex);
                let n = (op - 100) as usize;
                let mut bytes = 0;
                let a = rex.start[n];
                let b = rex.end[n];
                if a.line >= 0 && b.line >= 0 {
                    if a.line == rex.line_number && b.line == rex.line_number {
                        bytes = b.col - a.col;
                        let text = rex.line.offset(a.col as isize);
                        if cstrncmp(rex, text, rex.input, &mut bytes) != 0 {
                            status = NO;
                        }
                    } else {
                        let result =
                            match_with_backref(rex, a.line, a.col, b.line, b.col, &mut bytes);
                        if result != MATCHED {
                            status = result;
                        }
                    }
                }
                rex.input = rex.input.offset(bytes as isize);
            }
            131..=139 => {
                cleanup_zsubexpr(rex);
                let groups = super::super::ext_in();
                if let Some(text) = groups.as_deref().and_then(|g| g.group((op - 130) as usize)) {
                    let mut n = text.count_bytes() as i32;
                    if cstrncmp(rex, text.as_ptr().cast_mut().cast(), rex.input, &mut n) != 0 {
                        status = NO;
                    } else {
                        rex.input = rex.input.offset(n as isize);
                    }
                }
            }
            BRANCH => {
                if i32::from(**next) != BRANCH {
                    *next = operand;
                } else if !push_item(stack, RegItem::new(5, scan)) {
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
                    super::super::internal_message(c"BRACE_LIMITS");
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
                    let mut item = RegItem::new(state, scan);
                    if state != 8 {
                        item.no = i as i16;
                        *next = operand;
                    }
                    reg_save(rex, &mut item.saved);
                    if !push_item(stack, item) {
                        status = FAIL;
                    }
                }
            }
            BRACE_SIMPLE | STAR | PLUS => {
                let first = if **next == 5 { *(*next).add(3) } else { 0 };
                let folded = if **next == 5 && rex.ic {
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
                let count = i64::from(regrepeat(rex, operand, max));
                if reovim_base::editor_globals::got_int() {
                    return FAIL;
                }
                if count < min.min(max) {
                    status = NO;
                } else {
                    let star = super::super::Star {
                        next: i32::from(first),
                        folded,
                        count,
                        min,
                        max,
                    };
                    let item = RegItem::new(if min <= max { 12 } else { 13 }, scan);
                    let maxmem = super::super::maxmem_value();
                    if !pushed_or_error(stack.push_star(item, star, maxmem)) {
                        status = FAIL;
                    } else {
                        status = BREAK;
                    }
                }
            }
            NOMATCH | MATCH | SUBPAT => {
                let mut item = RegItem::new(9, scan);
                item.no = op as i16;
                reg_save(rex, &mut item.saved);
                if !push_item(stack, item) {
                    status = FAIL;
                } else {
                    *next = operand;
                }
            }
            BEHIND | NOBEHIND => {
                let mut behind = Behind::zeroed();
                save_subexpr(rex, &mut behind);
                let mut item = RegItem::new(10, scan);
                item.no = op as i16;
                reg_save(rex, &mut item.saved);
                let maxmem = super::super::maxmem_value();
                if !pushed_or_error(stack.push_behind(item, behind, maxmem)) {
                    status = FAIL;
                }
            }
            BHPOS => {
                let behind = super::super::behind_pos_get();
                if !reg_save_equal(rex, &behind) {
                    status = NO;
                }
            }
            18 => {
                let c = current();
                if (c != 0 || !multi || rex.line_number > rex.maxline || rex.linebreak)
                    && (c != 10 || !rex.linebreak)
                {
                    status = NO;
                } else if rex.linebreak {
                    rex.input = rex.input.add(cluster(rex.input));
                } else {
                    reg_nextline(rex);
                }
            }
            END => status = MATCHED,
            _ => {
                super::super::internal_message(c"E44: Corrupted regexp program");
                status = FAIL;
            }
        }
        status
    }
}
fn restore_capture(rex: &mut Rex<'_>, item: &RegItem) {
    let (z, end) = (matches!(item.state, 3 | 4), matches!(item.state, 2 | 4));
    let n = item.no as usize;
    if z {
        super::super::zsub_set_pos(end, n, item.saved.pos);
    } else {
        captures(rex, end)[n] = item.saved.pos;
    }
}
fn back_char(rex: &mut Rex<'_>, p: *mut u8) -> *mut u8 {
    // SAFETY: `p` points past the start of the active NUL-terminated `rex().line`.
    unsafe {
        let q = p.sub(1);
        q.sub(crate::regex_engine::reovim_regex_head_off(rex.line, q) as usize)
    }
}
pub(super) fn regmatch(rex: &mut Rex<'_>, scan: *mut u8) -> bool {
    super::super::with_regstack(|stack| run(rex, stack, scan))
}
fn run(rex: &mut Rex<'_>, stack: &mut RegStack, mut scan: *mut u8) -> bool {
    // SAFETY: `scan` points into a live BT program.
    unsafe {
        super::super::backpos_reset();
        let mut time_count = 0;
        loop {
            reg_breakcheck(rex);
            let mut status;
            loop {
                if reovim_base::editor_globals::got_int() || scan.is_null() {
                    status = FAIL;
                    break;
                }
                if rex.deadline.is_some() {
                    time_count += 1;
                    if time_count == 100 {
                        time_count = 0;
                        if super::super::did_time_out(rex) {
                            status = FAIL;
                            break;
                        }
                    }
                }
                let mut next = regnext(scan);
                status = step(rex, stack, scan, &mut next);
                if status != CONT {
                    break;
                }
                scan = next;
            }
            while status != FAIL
                && let Some(mut item) = stack.top()
            {
                let mut keep = false;
                match item.state {
                    0 => {
                        scan = item.scan;
                    }
                    1..=4 => {
                        if status == NO {
                            restore_capture(rex, &item);
                        }
                        scan = item.scan;
                    }
                    5 => {
                        if status == MATCHED {
                            scan = item.scan;
                        } else {
                            if status != BREAK {
                                reg_restore(rex, &item.saved);
                                scan = item.scan;
                            }
                            if scan.is_null() || i32::from(*scan) != BRANCH {
                                status = NO;
                                scan = item.scan;
                            } else {
                                item.scan = regnext(scan);
                                reg_save(rex, &mut item.saved);
                                scan = scan.add(3);
                                keep = true;
                            }
                        }
                    }
                    6 | 7 => {
                        let state = item.state;
                        if status == NO {
                            reg_restore(rex, &item.saved);
                            super::super::COMPLEX_BRACES.dec(item.no as usize);
                            if state == 7 {
                                status = CONT;
                            }
                        }
                        scan = item.scan;
                        if status == CONT && state == 7 {
                            scan = regnext(scan);
                        }
                    }
                    8 => {
                        if status == NO {
                            reg_restore(rex, &item.saved);
                        }
                        scan = item.scan;
                        if status == NO {
                            scan = scan.add(3);
                            status = CONT;
                        }
                    }
                    9 => {
                        if status
                            == if i32::from(item.no) == NOMATCH {
                                MATCHED
                            } else {
                                NO
                            }
                        {
                            status = NO;
                        } else {
                            status = CONT;
                            if i32::from(item.no) != SUBPAT {
                                reg_restore(rex, &item.saved);
                            }
                        }
                        scan = item.scan;
                        if status == CONT {
                            scan = regnext(scan);
                        }
                    }
                    10 => {
                        if status == NO {
                            scan = item.scan;
                        } else if let Some(behind) = stack.top_behind() {
                            reg_save(rex, &mut behind.after);
                            behind.behind = super::super::behind_pos_get();
                            super::super::behind_pos_set(item.saved);
                            item.state = 11;
                            reg_restore(rex, &item.saved);
                            scan = item.scan.add(7);
                            keep = true;
                        }
                    }
                    11 => {
                        let Some(behind) = stack.top_behind() else {
                            super::super::internal_message(c"E44: Corrupted regexp program");
                            return false;
                        };
                        let cur_behind = super::super::behind_pos_get();
                        if status == MATCHED && reg_save_equal(rex, &cur_behind) {
                            super::super::behind_pos_set(behind.behind);
                            if i32::from(item.no) == BEHIND {
                                reg_restore(rex, &behind.after);
                            } else {
                                status = NO;
                                restore_subexpr(rex, behind);
                            }
                            scan = item.scan;
                        } else {
                            let limit = limit(core::slice::from_raw_parts(item.scan.add(3), 4));
                            let mut advance = true;
                            if rex.multi {
                                let mut p = item.saved.pos;
                                let target = cur_behind.pos;
                                let distance = (if p.line < target.line {
                                    garray::string_len(rex.line) as i32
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
                                        item.saved.pos = p;
                                        if line(rex, p.line).is_null() {
                                            advance = false;
                                        } else {
                                            reg_restore(rex, &item.saved);
                                            p.col = garray::string_len(rex.line) as i32;
                                        }
                                    }
                                } else {
                                    let text = line(rex, p.line);
                                    let q = text.offset(p.col as isize - 1);
                                    p.col -=
                                        crate::regex_engine::reovim_regex_head_off(text, q) + 1;
                                }
                                item.saved.pos = p;
                            } else {
                                let col = item.saved.pos.col;
                                if col == 0 {
                                    advance = false;
                                } else {
                                    let q = back_char(rex, rex.line.offset(col as isize));
                                    item.saved.pos.col = text_distance(rex.line, q);
                                    if limit > 0
                                        && i64::from(cur_behind.pos.col - item.saved.pos.col)
                                            > limit
                                    {
                                        advance = false;
                                    }
                                }
                            }
                            if advance {
                                reg_restore(rex, &item.saved);
                                scan = item.scan.add(7);
                                if status == MATCHED {
                                    status = NO;
                                    restore_subexpr(rex, behind);
                                }
                                keep = true;
                            } else {
                                super::super::behind_pos_set(behind.behind);
                                if i32::from(item.no) == NOBEHIND {
                                    reg_restore(rex, &behind.after);
                                    status = MATCHED;
                                } else if status == MATCHED {
                                    status = NO;
                                    restore_subexpr(rex, behind);
                                }
                                scan = item.scan;
                            }
                        }
                    }
                    12 | 13 => {
                        let Some(star) = stack.top_star() else {
                            super::super::internal_message(c"E44: Corrupted regexp program");
                            return false;
                        };
                        if status == MATCHED {
                            scan = item.scan;
                        } else {
                            if status != BREAK {
                                reg_restore(rex, &item.saved);
                            }
                            loop {
                                if status != BREAK {
                                    if item.state == 12 {
                                        star.count -= 1;
                                        if star.count < star.min {
                                            break;
                                        }
                                        if rex.input == rex.line {
                                            if rex.line_number == 0 {
                                                status = NO;
                                                break;
                                            }
                                            rex.line_number -= 1;
                                            rex.line = line(rex, rex.line_number);
                                            if rex.line.is_null() {
                                                break;
                                            }
                                            rex.input = rex
                                                .line
                                                .add(line_len(rex, rex.line_number) as usize);
                                            reg_breakcheck(rex);
                                        } else {
                                            rex.input = back_char(rex, rex.input);
                                        }
                                    } else {
                                        if star.count == star.min
                                            || regrepeat(rex, item.scan.add(3), 1) == 0
                                        {
                                            break;
                                        }
                                        star.count += 1;
                                    }
                                    if reovim_base::editor_globals::got_int() {
                                        break;
                                    }
                                } else {
                                    status = NO;
                                }
                                if star.next == 0
                                    || i32::from(*rex.input) == star.next
                                    || i32::from(*rex.input) == star.folded
                                {
                                    reg_save(rex, &mut item.saved);
                                    scan = regnext(item.scan);
                                    status = CONT;
                                    break;
                                }
                            }
                            if status != CONT {
                                scan = item.scan;
                                status = NO;
                            } else {
                                keep = true;
                            }
                        }
                    }
                    _ => {
                        super::super::internal_message(c"E44: Corrupted regexp program");
                        return false;
                    }
                }
                if keep {
                    stack.set_top(item);
                    break;
                }
                stack.pop();
                if status == CONT {
                    break;
                }
            }
            if status == CONT {
                continue;
            }
            if stack.is_empty() || status == FAIL {
                if scan.is_null() {
                    super::super::internal_message(c"E44: Corrupted regexp program");
                }
                return status == MATCHED;
            }
        }
    }
}
