//! Sorting and adjacent duplicate removal keep Native line ownership and interrupted cleanup order.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    operations::cursor,
    printing::{PrintingHost, reovim_sort_string_compare},
    ranges::Exarg,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    garray::string_len,
    regex::{Match, Prog},
    text::{
        reovim_text_skiptobin, reovim_text_skiptodigit, reovim_text_skiptohex,
        reovim_text_skipwhite, reovim_text_str2nr,
    },
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LineKey {
    pub start: i64,
    pub end: i64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NumberKey {
    pub value: i64,
    pub present: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union SortKey {
    pub line: LineKey,
    pub number: NumberKey,
    pub float: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SortRecord {
    pub line: i32,
    pub key: SortKey,
}
#[repr(C)]
pub struct SortingHost {
    pub printing: *const PrintingHost,
    pub first: *mut *mut u8,
    pub second: *mut *mut u8,
    pub locale: *mut bool,
    pub ignore_case: *mut bool,
    pub numeric: *mut bool,
    pub regex_key: *mut bool,
    pub float: *mut bool,
    pub aborted: *mut bool,
    pub regexp_ignore: *const i32,
    pub ids: *const i32,
    pub breakcheck: unsafe extern "C" fn(),
    pub skip_regexp: unsafe extern "C-unwind" fn(*mut u8, i32, i32) -> *mut u8,
    pub last_pattern: unsafe extern "C" fn() -> *mut u8,
    pub compile: unsafe extern "C-unwind" fn(*const u8, i32) -> *mut Prog,
    pub execute: unsafe extern "C-unwind" fn(*mut Match, *const u8, i32) -> bool,
    pub free_regexp: unsafe extern "C" fn(*mut Prog),
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
    pub sort: unsafe extern "C" fn(*mut SortRecord, usize),
    pub delete: unsafe extern "C-unwind" fn(i32) -> i32,
    pub adjust: unsafe extern "C-unwind" fn(i32, i32, i32, i32, i32),
    pub splice:
        unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, isize, i32, i32, isize, i32),
}
unsafe fn id(h: &SortingHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn allocation(h: &SortingHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*(*h.printing).range).lookup).arguments).allocation }
}
unsafe fn reset(h: &SortingHost) {
    unsafe {
        *h.aborted = false;
        *h.locale = false;
        *h.ignore_case = false;
        *h.numeric = false;
        *h.regex_key = false;
        *h.float = false;
    }
}
unsafe fn pattern_slot(m: *mut Match) -> *mut *mut Prog {
    unsafe { ptr::addr_of_mut!((*m).prog) }
}
unsafe fn pattern(m: *mut Match) -> *mut Prog {
    unsafe { pattern_slot(m).read() }
}
unsafe fn comparison(a: *const u8, b: *const u8, h: &SortingHost) -> i32 {
    unsafe { reovim_sort_string_compare(a.cast(), b.cast(), h.printing) }
}
unsafe fn bounds(line: *mut u8, len: i32, m: *mut Match, h: &SortingHost) -> (i32, i32) {
    unsafe {
        let mut start = 0;
        let mut end = len;
        if !pattern(m).is_null() {
            if (h.execute)(m, line, 0) {
                if *h.regex_key {
                    start = (*m).start[0].offset_from(line) as i32;
                    end = (*m).end[0].offset_from(line) as i32;
                } else {
                    start = (*m).end[0].offset_from(line) as i32;
                }
            } else {
                end = 0;
            }
        }
        (start, end)
    }
}
/// # Safety
/// Records contain the key variant selected by Native sort flags; line buffers are allocated for the longest key plus NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_sort_records_compare(
    a: *const SortRecord,
    b: *const SortRecord,
    host: *const SortingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let p = &*h.printing;
        let left = *a;
        let right = *b;
        if *h.aborted {
            return 0;
        }
        (h.breakcheck)();
        if *p.interrupted {
            *h.aborted = true;
        }
        let result = if *h.numeric {
            let left = left.key.number;
            let right = right.key.number;
            if left.present != right.present {
                if left.present { 1 } else { -1 }
            } else if left.value == right.value {
                0
            } else if left.value > right.value {
                1
            } else {
                -1
            }
        } else if *h.float {
            let left = left.key.float;
            let right = right.key.float;
            if left == right {
                0
            } else if left > right {
                1
            } else {
                -1
            }
        } else {
            let l = left.key.line;
            let r = right.key.line;
            let line = (p.line)(left.line);
            ptr::copy_nonoverlapping(
                line.add(l.start as usize),
                *h.first,
                (l.end - l.start + 1) as usize,
            );
            *(*h.first).add((l.end - l.start) as usize) = 0;
            let line = (p.line)(right.line);
            ptr::copy_nonoverlapping(
                line.add(r.start as usize),
                *h.second,
                (r.end - r.start + 1) as usize,
            );
            *(*h.second).add((r.end - r.start) as usize) = 0;
            comparison(*h.first, *h.second, h)
        };
        if result == 0 {
            left.line - right.line
        } else {
            result
        }
    }
}
/// # Safety
/// Exarg range is validated; Native regex/line/undo callbacks retain the original mutation and allocation contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_sort(e: *mut Exarg, host: *const SortingHost) {
    unsafe {
        let h = &*host;
        let p = &*h.printing;
        let r = &*p.range;
        let alloc = allocation(h);
        let mut count = ((*e).line2 - (*e).line1) as usize + 1;
        if count <= 1 || (p.save)((*e).line1 - 1, (*e).line2 + 1) == 0 {
            return;
        }
        *h.first = ptr::null_mut();
        *h.second = ptr::null_mut();
        let mut storage = mem::MaybeUninit::<Match>::uninit();
        let regexp = storage.as_mut_ptr();
        pattern_slot(regexp).write(ptr::null_mut());
        let records =
            reovim_xmalloc(count * mem::size_of::<SortRecord>(), alloc).cast::<SortRecord>();
        reset(h);
        let mut maximum = 0;
        let mut unique = false;
        let mut numeric_format = 0;
        let mut formats = 0;
        let mut changed = false;
        'sort: {
            let mut arg = (*e).arg;
            while *arg != 0 {
                match *arg {
                    b' ' | b'\t' => {}
                    b'i' => *h.ignore_case = true,
                    b'l' => *h.locale = true,
                    b'r' => *h.regex_key = true,
                    b'n' => {
                        *h.numeric = true;
                        formats += 1;
                    }
                    b'f' => {
                        *h.float = true;
                        formats += 1;
                    }
                    b'b' => {
                        numeric_format = id(h, 0) | id(h, 3);
                        formats += 1;
                    }
                    b'o' => {
                        numeric_format = id(h, 1) | id(h, 3);
                        formats += 1;
                    }
                    b'x' => {
                        numeric_format = id(h, 2) | id(h, 3);
                        formats += 1;
                    }
                    b'u' => unique = true,
                    b'"' => break,
                    _ => {
                        let next = reovim_cmd_check_nextcmd(arg);
                        if !next.is_null() {
                            (*e).nextcmd = reovim_cmd_check_nextcmd(arg);
                            break;
                        }
                        if !(*arg).is_ascii_alphabetic() && pattern(regexp).is_null() {
                            let end = (h.skip_regexp)(arg.add(1), i32::from(*arg as i8), 1);
                            if end.is_null() {
                                break 'sort;
                            }
                            *end = 0;
                            let source = if end == arg.add(1) {
                                if (h.last_pattern)().is_null() {
                                    (h.error)(0, ptr::null());
                                    break 'sort;
                                }
                                (h.last_pattern)()
                            } else {
                                arg.add(1)
                            };
                            pattern_slot(regexp).write((h.compile)(source, id(h, 4)));
                            if pattern(regexp).is_null() {
                                break 'sort;
                            }
                            arg = end;
                            ptr::addr_of_mut!((*regexp).ic).write(*h.regexp_ignore != 0);
                        } else {
                            (h.error)(1, arg);
                            break 'sort;
                        }
                    }
                }
                arg = arg.add(1);
            }
            if formats > 1 {
                (h.error)(2, ptr::null());
                break 'sort;
            }
            *h.numeric |= numeric_format != 0;
            let mut line = (*e).line1;
            while line <= (*e).line2 {
                let mut text = (p.line)(line);
                let len = (p.line_length)(line);
                maximum = maximum.max(len);
                let (start, end) = bounds(text, len, regexp, h);
                let record = records.add((line - (*e).line1) as usize);
                if *h.numeric || *h.float {
                    let terminator = text.add(end as usize);
                    let saved = *terminator;
                    *terminator = 0;
                    let begin = text.add(start as usize);
                    if *h.numeric {
                        text = if numeric_format & id(h, 2) != 0 {
                            reovim_text_skiptohex(begin)
                        } else if numeric_format & id(h, 0) != 0 {
                            reovim_text_skiptobin(begin)
                        } else {
                            reovim_text_skiptodigit(begin)
                        };
                        if text > begin && *text.sub(1) == b'-' {
                            text = text.sub(1);
                        }
                        let present = *text != 0;
                        let value = ptr::addr_of_mut!((*record).key.number.value);
                        ptr::addr_of_mut!((*record).key.number.present).write(present);
                        if !present {
                            value.write(0);
                        } else {
                            reovim_text_str2nr(
                                text,
                                ptr::null_mut(),
                                ptr::null_mut(),
                                numeric_format,
                                value,
                                ptr::null_mut(),
                                0,
                                false,
                                ptr::null_mut(),
                            );
                        }
                    } else {
                        text = reovim_text_skipwhite(begin);
                        if *text == b'+' {
                            text = reovim_text_skipwhite(text.add(1));
                        }
                        unsafe extern "C" {
                            fn strtod(p: *const u8, end: *mut *mut u8) -> f64;
                        }
                        ptr::addr_of_mut!((*record).key.float).write(if *text == 0 {
                            -f64::MAX
                        } else {
                            strtod(text, ptr::null_mut())
                        });
                    }
                    *terminator = saved;
                } else {
                    ptr::addr_of_mut!((*record).key.line).write(LineKey {
                        start: i64::from(start),
                        end: i64::from(end),
                    });
                }
                ptr::addr_of_mut!((*record).line).write(line);
                if !pattern(regexp).is_null() {
                    (h.breakcheck)();
                }
                if *p.interrupted {
                    break 'sort;
                }
                line += 1;
            }
            *h.first = reovim_xmalloc(maximum as usize + 1, alloc).cast::<u8>();
            *h.second = reovim_xmalloc(maximum as usize + 1, alloc).cast::<u8>();
            (h.sort)(records, count);
            if *h.aborted {
                break 'sort;
            }
            let mut old_bytes = 0isize;
            let mut new_bytes = 0isize;
            let mut line = (*e).line2;
            let mut i = 0;
            while i < count {
                let source = (*records.add(if (*e).forceit != 0 { count - i - 1 } else { i })).line;
                if source + count as i32 - 1 != line {
                    changed = true;
                }
                let text = (p.line)(source);
                let bytes = ((p.line_length)(source) + 1) as isize;
                old_bytes = old_bytes.wrapping_add(bytes);
                if !unique || i == 0 || comparison(text, *h.first, h) != 0 {
                    ptr::copy_nonoverlapping(text, *h.first, string_len(text) + 1);
                    let target = line;
                    line += 1;
                    if (p.append)(target, *h.first, 0, false) == 0 {
                        break;
                    }
                    new_bytes = new_bytes.wrapping_add(bytes);
                }
                (h.breakcheck)();
                if *p.interrupted {
                    break 'sort;
                }
                i += 1;
            }
            if i == count {
                for _ in 0..count {
                    (h.delete)((*e).line1);
                }
            } else {
                count = 0;
            }
            let deleted = count as i32 - (line - (*e).line2);
            if deleted > 0 {
                (h.adjust)(
                    (*e).line2 - deleted,
                    (*e).line2,
                    i32::MAX,
                    -deleted,
                    id(h, 5),
                );
                (p.more)(-deleted);
            } else if deleted < 0 {
                (h.adjust)((*e).line2, i32::MAX, -deleted, 0, id(h, 5));
            }
            if changed || deleted != 0 {
                (h.splice)(
                    *r.buffer,
                    (*e).line1 - 1,
                    0,
                    count as i32,
                    0,
                    old_bytes,
                    line - (*e).line2,
                    0,
                    new_bytes,
                    id(h, 6),
                );
                (p.changed_lines)(*r.buffer, (*e).line1, 0, (*e).line2 + 1, -deleted, true);
            }
            (*cursor(&*p.operations)).line = (*e).line1;
            ((*p.operations).begin)(id(h, 7));
        }
        reovim_xfree(records.cast(), alloc);
        reovim_xfree((*h.first).cast(), alloc);
        reovim_xfree((*h.second).cast(), alloc);
        (h.free_regexp)(pattern(regexp));
        if *p.interrupted {
            (h.error)(3, ptr::null());
        }
    }
}
/// # Safety
/// Mutable line contents permit the temporary key terminator; copies precede deletion and Native callbacks retain buffer ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_uniq(e: *mut Exarg, host: *const SortingHost) {
    unsafe {
        let h = &*host;
        let p = &*h.printing;
        let r = &*p.range;
        let alloc = allocation(h);
        let mut count = (*e).line2 - (*e).line1 + 1;
        let mut maximum = 0;
        let mut unique = false;
        let duplicates = (*e).forceit != 0;
        let mut deleted = 0;
        let mut changed = false;
        if count <= 1 || (p.save)((*e).line1 - 1, (*e).line2 + 1) == 0 {
            return;
        }
        *h.first = ptr::null_mut();
        let mut storage = mem::MaybeUninit::<Match>::uninit();
        let regexp = storage.as_mut_ptr();
        pattern_slot(regexp).write(ptr::null_mut());
        reset(h);
        'uniq: {
            let mut arg = (*e).arg;
            while *arg != 0 {
                match *arg {
                    b' ' | b'\t' => {}
                    b'i' => *h.ignore_case = true,
                    b'l' => *h.locale = true,
                    b'r' => *h.regex_key = true,
                    b'u' => {
                        if !duplicates {
                            unique = true;
                        }
                    }
                    b'"' => break,
                    _ => {
                        let next = reovim_cmd_check_nextcmd(arg);
                        if (*e).nextcmd.is_null() && !next.is_null() {
                            (*e).nextcmd = reovim_cmd_check_nextcmd(arg);
                            break;
                        }
                        if !(*arg).is_ascii_alphabetic() && pattern(regexp).is_null() {
                            let end = (h.skip_regexp)(arg.add(1), i32::from(*arg as i8), 1);
                            if end.is_null() {
                                break 'uniq;
                            }
                            *end = 0;
                            let source = if end == arg.add(1) {
                                if (h.last_pattern)().is_null() {
                                    (h.error)(0, ptr::null());
                                    break 'uniq;
                                }
                                (h.last_pattern)()
                            } else {
                                arg.add(1)
                            };
                            pattern_slot(regexp).write((h.compile)(source, id(h, 4)));
                            if pattern(regexp).is_null() {
                                break 'uniq;
                            }
                            arg = end;
                            ptr::addr_of_mut!((*regexp).ic).write(*h.regexp_ignore != 0);
                        } else {
                            (h.error)(1, arg);
                            break 'uniq;
                        }
                    }
                }
                arg = arg.add(1);
            }
            for line in (*e).line1..=(*e).line2 {
                maximum = maximum.max((p.line_length)(line));
                if *p.interrupted {
                    break 'uniq;
                }
            }
            *h.first = reovim_xmalloc(maximum as usize + 1, alloc).cast::<u8>();
            let mut continuing = false;
            let mut next_unmatched = false;
            let mut done = (*e).line1 - 1;
            let mut i = 0;
            while i < count {
                let line = (*e).line1 + i;
                let text = (p.line)(line);
                let len = (p.line_length)(line);
                let (start, end) = bounds(text, len, regexp, h);
                let mut saved = 0;
                if end > 0 {
                    saved = *text.add(end as usize);
                    *text.add(end as usize) = 0;
                }
                let mut equal = i > 0 && comparison(text.add(start as usize), *h.first, h) == 0;
                let mut remove = 0;
                if next_unmatched {
                    equal = false;
                    next_unmatched = false;
                }
                if !unique && !duplicates {
                    if equal {
                        remove = line;
                    } else {
                        ptr::copy_nonoverlapping(
                            text.add(start as usize),
                            *h.first,
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                } else if duplicates {
                    if equal {
                        done = line - 1;
                        remove = line;
                        continuing = true;
                    } else {
                        if i > 0 && !continuing && line - 1 > done {
                            remove = line - 1;
                            next_unmatched = true;
                        } else if i >= count - 1 {
                            remove = line;
                        }
                        continuing = false;
                        ptr::copy_nonoverlapping(
                            text.add(start as usize),
                            *h.first,
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                } else {
                    if equal {
                        remove = if !continuing { line - 1 } else { line };
                        continuing = true;
                    } else {
                        if i == 0 && continuing {
                            remove = line;
                        }
                        continuing = false;
                        ptr::copy_nonoverlapping(
                            text.add(start as usize),
                            *h.first,
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                }
                if end > 0 {
                    *text.add(end as usize) = saved;
                }
                if remove > 0 {
                    (h.delete)(remove);
                    i -= line - remove + 1;
                    count -= 1;
                    deleted += 1;
                    changed = true;
                }
                (h.breakcheck)();
                if *p.interrupted {
                    break 'uniq;
                }
                i += 1;
            }
            (h.adjust)(
                (*e).line2 - deleted,
                (*e).line2,
                i32::MAX,
                -deleted,
                id(h, if changed { 6 } else { 5 }),
            );
            (p.more)(-deleted);
            if changed {
                (p.changed_lines)(*r.buffer, (*e).line1, 0, (*e).line2 + 1, -deleted, true);
            }
            (*cursor(&*p.operations)).line = (*e).line1;
            ((*p.operations).begin)(id(h, 7));
        }
        reovim_xfree((*h.first).cast(), alloc);
        (h.free_regexp)(pattern(regexp));
        if *p.interrupted {
            (h.error)(3, ptr::null());
        }
    }
}

crate::foundations::layout!(
    reovim_line_sorting_host_layout,
    SortingHost {
        printing,
        first,
        second,
        locale,
        ignore_case,
        numeric,
        regex_key,
        float,
        aborted,
        regexp_ignore,
        ids,
        breakcheck,
        skip_regexp,
        last_pattern,
        compile,
        execute,
        free_regexp,
        error,
        sort,
        delete,
        adjust,
        splice
    }
);

crate::foundations::layout!(reovim_sort_line_key_layout, LineKey { start, end });

crate::foundations::layout!(reovim_sort_number_key_layout, NumberKey { value, present });

crate::foundations::layout!(reovim_sort_record_layout, SortRecord { line, key });
