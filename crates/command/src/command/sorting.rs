//! Sorting and adjacent duplicate removal keep Native line ownership and interrupted cleanup order.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    ex_cmds_retired::{sort_ic, sort_lc},
    operations::cursor,
    printing::reovim_sort_string_compare,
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
use core::{mem, ptr};
use reovim_base::SyncCell;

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

const IDS: [i32; 8] = [1, 2, 4, 128, 1, 0, 1, 5];

static SORTBUF1: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static SORTBUF2: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static SORT_NR: SyncCell<bool> = SyncCell::new(false);
static SORT_RX: SyncCell<bool> = SyncCell::new(false);
static SORT_FLT: SyncCell<bool> = SyncCell::new(false);
static SORT_ABORT: SyncCell<bool> = SyncCell::new(false);

use super::ex_cmds_retired::{fast_breakcheck, last_search_pat, mark_adjust, strtod, vim_regfree};

unsafe fn reset() {
    unsafe {
        *SORT_ABORT.get() = false;
        *sort_lc.get() = false;
        *sort_ic.get() = false;
        *SORT_NR.get() = false;
        *SORT_RX.get() = false;
        *SORT_FLT.get() = false;
    }
}

unsafe fn pattern_slot(m: *mut Match) -> *mut *mut Prog {
    unsafe { ptr::addr_of_mut!((*m).prog) }
}

unsafe fn pattern(m: *mut Match) -> *mut Prog {
    unsafe { pattern_slot(m).read() }
}

unsafe fn comparison(a: *const u8, b: *const u8) -> i32 {
    unsafe { reovim_sort_string_compare(a.cast(), b.cast()) }
}

unsafe fn bounds(line: *mut u8, len: i32, m: *mut Match) -> (i32, i32) {
    unsafe {
        let mut start = 0;
        let mut end = len;
        if !pattern(m).is_null() {
            if crate::regex::reovim_vim_regexec_string(m, line, 0, false) {
                if *SORT_RX.get() {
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

unsafe fn sort_error(kind: i32, text: *const u8) {
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(c"E35: No previous regular expression".as_ptr().cast());
            }
            1 => {
                crate::message::semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            2 => {
                crate::message::emsg(c"E474: Invalid argument".as_ptr().cast());
            }
            _ => {
                crate::message::emsg((&raw const crate::startup::globals_retired::e_interr).cast());
            }
        }
    }
}

/// # Safety
/// Records contain the key variant selected by Native sort flags; line buffers are allocated for the longest key plus NUL.
pub(crate) unsafe extern "C-unwind" fn reovim_sort_records_compare(
    a: *const SortRecord,
    b: *const SortRecord,
) -> i32 {
    unsafe {
        let left = *a;
        let right = *b;
        if *SORT_ABORT.get() {
            return 0;
        }
        fast_breakcheck();
        if *super::ex_cmds_retired::printing_native::interrupted() {
            *SORT_ABORT.get() = true;
        }
        let result = if *SORT_NR.get() {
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
        } else if *SORT_FLT.get() {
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
            let line = crate::storage::memline::reovim_ml_get(left.line);
            ptr::copy_nonoverlapping(
                line.add(l.start as usize),
                *SORTBUF1.get(),
                (l.end - l.start + 1) as usize,
            );
            *(*SORTBUF1.get()).add((l.end - l.start) as usize) = 0;
            let line = crate::storage::memline::reovim_ml_get(right.line);
            ptr::copy_nonoverlapping(
                line.add(r.start as usize),
                *SORTBUF2.get(),
                (r.end - r.start + 1) as usize,
            );
            *(*SORTBUF2.get()).add((r.end - r.start) as usize) = 0;
            comparison(*SORTBUF1.get(), *SORTBUF2.get())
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
pub(crate) unsafe extern "C-unwind" fn reovim_ex_sort(e: *mut Exarg) {
    unsafe {
        let mut count = ((*e).line2 - (*e).line1) as usize + 1;
        if count <= 1
            || crate::storage::undo::reovim_undo_save_current((*e).line1 - 1, (*e).line2 + 1) == 0
        {
            return;
        }
        *SORTBUF1.get() = ptr::null_mut();
        *SORTBUF2.get() = ptr::null_mut();
        let mut storage = mem::MaybeUninit::<Match>::uninit();
        let regexp = storage.as_mut_ptr();
        pattern_slot(regexp).write(ptr::null_mut());
        let records = reovim_xmalloc(count * mem::size_of::<SortRecord>()).cast::<SortRecord>();
        reset();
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
                    b'i' => *sort_ic.get() = true,
                    b'l' => *sort_lc.get() = true,
                    b'r' => *SORT_RX.get() = true,
                    b'n' => {
                        *SORT_NR.get() = true;
                        formats += 1;
                    }
                    b'f' => {
                        *SORT_FLT.get() = true;
                        formats += 1;
                    }
                    b'b' => {
                        numeric_format = IDS[0] | IDS[3];
                        formats += 1;
                    }
                    b'o' => {
                        numeric_format = IDS[1] | IDS[3];
                        formats += 1;
                    }
                    b'x' => {
                        numeric_format = IDS[2] | IDS[3];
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
                            let end = crate::regex::reovim_skip_regexp_err(
                                arg.add(1),
                                i32::from(*arg as i8),
                                1,
                            );
                            if end.is_null() {
                                break 'sort;
                            }
                            *end = 0;
                            let source = if end == arg.add(1) {
                                if last_search_pat().is_null() {
                                    sort_error(0, ptr::null());
                                    break 'sort;
                                }
                                last_search_pat()
                            } else {
                                arg.add(1)
                            };
                            pattern_slot(regexp)
                                .write(crate::regex::reovim_vim_regcomp(source, IDS[4]));
                            if pattern(regexp).is_null() {
                                break 'sort;
                            }
                            arg = end;
                            ptr::addr_of_mut!((*regexp).ic).write(
                                (*crate::startup::globals_retired::p_ic
                                    .get()
                                    .cast_const()
                                    .cast::<i32>())
                                    != 0,
                            );
                        } else {
                            sort_error(1, arg);
                            break 'sort;
                        }
                    }
                }
                arg = arg.add(1);
            }
            if formats > 1 {
                sort_error(2, ptr::null());
                break 'sort;
            }
            *SORT_NR.get() |= numeric_format != 0;
            let mut line = (*e).line1;
            while line <= (*e).line2 {
                let mut text = crate::storage::memline::reovim_ml_get(line);
                let len = crate::storage::memline::reovim_ml_length(line);
                maximum = maximum.max(len);
                let (start, end) = bounds(text, len, regexp);
                let record = records.add((line - (*e).line1) as usize);
                if *SORT_NR.get() || *SORT_FLT.get() {
                    let terminator = text.add(end as usize);
                    let saved = *terminator;
                    *terminator = 0;
                    let begin = text.add(start as usize);
                    if *SORT_NR.get() {
                        text = if numeric_format & IDS[2] != 0 {
                            reovim_text_skiptohex(begin)
                        } else if numeric_format & IDS[0] != 0 {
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
                    fast_breakcheck();
                }
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'sort;
                }
                line += 1;
            }
            *SORTBUF1.get() = reovim_xmalloc(maximum as usize + 1).cast::<u8>();
            *SORTBUF2.get() = reovim_xmalloc(maximum as usize + 1).cast::<u8>();
            unsafe extern "C" fn sort_records_qsort_cmp(
                a: *const core::ffi::c_void,
                b: *const core::ffi::c_void,
            ) -> i32 {
                // SAFETY: `qsort` passes valid pointers into the `records` array of `SortRecord`.
                unsafe {
                    reovim_sort_records_compare(a.cast::<SortRecord>(), b.cast::<SortRecord>())
                }
            }
            crate::ffi::libc_ext::qsort(
                records.cast(),
                count,
                size_of::<SortRecord>(),
                sort_records_qsort_cmp,
            );
            if *SORT_ABORT.get() {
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
                let text = crate::storage::memline::reovim_ml_get(source);
                let bytes = (crate::storage::memline::reovim_ml_length(source) + 1) as isize;
                old_bytes = old_bytes.wrapping_add(bytes);
                if !unique || i == 0 || comparison(text, *SORTBUF1.get()) != 0 {
                    ptr::copy_nonoverlapping(text, *SORTBUF1.get(), string_len(text) + 1);
                    let target = line;
                    line += 1;
                    if crate::storage::memline::reovim_ml_append_current(
                        target,
                        *SORTBUF1.get(),
                        0,
                        0,
                    ) == 0
                    {
                        break;
                    }
                    new_bytes = new_bytes.wrapping_add(bytes);
                }
                fast_breakcheck();
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'sort;
                }
                i += 1;
            }
            if i == count {
                for _ in 0..count {
                    crate::storage::memline::reovim_ml_delete_current((*e).line1, 0);
                }
            } else {
                count = 0;
            }
            let deleted = count as i32 - (line - (*e).line2);
            if deleted > 0 {
                mark_adjust((*e).line2 - deleted, (*e).line2, i32::MAX, -deleted, IDS[5]);
                crate::message::reovim_msgmore(-deleted);
            } else if deleted < 0 {
                mark_adjust((*e).line2, i32::MAX, -deleted, 0, IDS[5]);
            }
            if changed || deleted != 0 {
                crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
                    *super::ranges::buffer(),
                    (*e).line1 - 1,
                    0,
                    count as i32,
                    0,
                    old_bytes,
                    line - (*e).line2,
                    0,
                    new_bytes,
                    IDS[6],
                );
                crate::storage::change::views::changed_lines(
                    *super::ranges::buffer(),
                    (*e).line1,
                    0,
                    (*e).line2 + 1,
                    -deleted,
                    true,
                );
            }
            (*cursor()).line = (*e).line1;
            crate::command::ex_docmd_retired::beginline(IDS[7]);
        }
        reovim_xfree(records.cast());
        reovim_xfree((*SORTBUF1.get()).cast());
        reovim_xfree((*SORTBUF2.get()).cast());
        vim_regfree(pattern(regexp));
        if *super::ex_cmds_retired::printing_native::interrupted() {
            sort_error(3, ptr::null());
        }
    }
}

/// # Safety
/// Mutable line contents permit the temporary key terminator; copies precede deletion and Native callbacks retain buffer ownership.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_uniq(e: *mut Exarg) {
    unsafe {
        let mut count = (*e).line2 - (*e).line1 + 1;
        let mut maximum = 0;
        let mut unique = false;
        let duplicates = (*e).forceit != 0;
        let mut deleted = 0;
        let mut changed = false;
        if count <= 1
            || crate::storage::undo::reovim_undo_save_current((*e).line1 - 1, (*e).line2 + 1) == 0
        {
            return;
        }
        *SORTBUF1.get() = ptr::null_mut();
        let mut storage = mem::MaybeUninit::<Match>::uninit();
        let regexp = storage.as_mut_ptr();
        pattern_slot(regexp).write(ptr::null_mut());
        reset();
        'uniq: {
            let mut arg = (*e).arg;
            while *arg != 0 {
                match *arg {
                    b' ' | b'\t' => {}
                    b'i' => *sort_ic.get() = true,
                    b'l' => *sort_lc.get() = true,
                    b'r' => *SORT_RX.get() = true,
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
                            let end = crate::regex::reovim_skip_regexp_err(
                                arg.add(1),
                                i32::from(*arg as i8),
                                1,
                            );
                            if end.is_null() {
                                break 'uniq;
                            }
                            *end = 0;
                            let source = if end == arg.add(1) {
                                if last_search_pat().is_null() {
                                    sort_error(0, ptr::null());
                                    break 'uniq;
                                }
                                last_search_pat()
                            } else {
                                arg.add(1)
                            };
                            pattern_slot(regexp)
                                .write(crate::regex::reovim_vim_regcomp(source, IDS[4]));
                            if pattern(regexp).is_null() {
                                break 'uniq;
                            }
                            arg = end;
                            ptr::addr_of_mut!((*regexp).ic).write(
                                (*crate::startup::globals_retired::p_ic
                                    .get()
                                    .cast_const()
                                    .cast::<i32>())
                                    != 0,
                            );
                        } else {
                            sort_error(1, arg);
                            break 'uniq;
                        }
                    }
                }
                arg = arg.add(1);
            }
            for line in (*e).line1..=(*e).line2 {
                maximum = maximum.max(crate::storage::memline::reovim_ml_length(line));
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'uniq;
                }
            }
            *SORTBUF1.get() = reovim_xmalloc(maximum as usize + 1).cast::<u8>();
            let mut continuing = false;
            let mut next_unmatched = false;
            let mut done = (*e).line1 - 1;
            let mut i = 0;
            while i < count {
                let line = (*e).line1 + i;
                let text = crate::storage::memline::reovim_ml_get(line);
                let len = crate::storage::memline::reovim_ml_length(line);
                let (start, end) = bounds(text, len, regexp);
                let mut saved = 0;
                if end > 0 {
                    saved = *text.add(end as usize);
                    *text.add(end as usize) = 0;
                }
                let mut equal = i > 0 && comparison(text.add(start as usize), *SORTBUF1.get()) == 0;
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
                            *SORTBUF1.get(),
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
                            *SORTBUF1.get(),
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
                            *SORTBUF1.get(),
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                }
                if end > 0 {
                    *text.add(end as usize) = saved;
                }
                if remove > 0 {
                    crate::storage::memline::reovim_ml_delete_current(remove, 0);
                    i -= line - remove + 1;
                    count -= 1;
                    deleted += 1;
                    changed = true;
                }
                fast_breakcheck();
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'uniq;
                }
                i += 1;
            }
            mark_adjust(
                (*e).line2 - deleted,
                (*e).line2,
                i32::MAX,
                -deleted,
                IDS[if changed { 6 } else { 5 }],
            );
            crate::message::reovim_msgmore(-deleted);
            if changed {
                crate::storage::change::views::changed_lines(
                    *super::ranges::buffer(),
                    (*e).line1,
                    0,
                    (*e).line2 + 1,
                    -deleted,
                    true,
                );
            }
            (*cursor()).line = (*e).line1;
            crate::command::ex_docmd_retired::beginline(IDS[7]);
        }
        reovim_xfree((*SORTBUF1.get()).cast());
        vim_regfree(pattern(regexp));
        if *super::ex_cmds_retired::printing_native::interrupted() {
            sort_error(3, ptr::null());
        }
    }
}
