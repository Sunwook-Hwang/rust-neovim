//! Substitute execution, confirmation, multiline edits and preview collection.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    ex_cmds_retired::substitution_native,
    operations::cursor,
    printing::{
        reovim_print_line, reovim_print_line_body, reovim_sub_join_lines, reovim_sub_message,
    },
    ranges::{Exarg, lines},
    sub_preview::{OptVal, PreviewLines, Results, SubResult, reovim_show_sub},
    substitution::{
        Flags, Replacement, reovim_sub_delimiter, reovim_sub_flags, reovim_sub_grow,
        reovim_sub_set, reovim_sub_skip,
    },
};
use crate::command::ex_docmd_retired::dispatch_native;
use crate::command::ex_docmd_retired::normal_native;
use crate::regex::reovim_vim_regsub_multi;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup, reovim_xstrnsave},
    decoration::{ApiString, MarkPos},
    ex_eval::reovim_aborting,
    garray::string_len,
    regex::{MultiMatch, Pos, reovim_regtilde, reovim_vim_regexec_multi},
    value::expression::text::reovim_getdigits_int,
};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    ptr,
};

#[derive(Clone, Copy)]
struct LineData {
    start_col: i32,
    start: Pos,
    end: Pos,
    matchcols: i32,
    matchbytes: isize,
    subcols: i32,
    subbytes: isize,
    before: i32,
    after: i32,
}

#[repr(C)]
pub(super) struct Callback {
    data: *mut c_void,
    kind: i32,
}

const CALLBACK_NONE: Callback = Callback {
    data: ptr::null_mut(),
    kind: 0,
};
const OPT_VAL_STRING: i32 = 2;
const OPT_INCCOMMAND: i32 = crate::options::ids::K_OPT_INCCOMMAND;
const SID_NONE: i32 = -6;
const EXPAND_NOTHING: i32 = 0;
const HLF_R: i32 = 18;

const IDS: [i32; 14] = [
    4096, 555, 2, 1, 0, 2147483647, 32, 117, 35, 2147483647, 0, 1, 2048, 5,
];

struct SubstituteRuntimeState {
    flags: UnsafeCell<Flags>,
    preview_highlight: Cell<i32>,
}

impl SubstituteRuntimeState {
    const fn new() -> Self {
        Self {
            flags: UnsafeCell::new(Flags {
                do_all: false,
                do_ask: false,
                do_count: false,
                do_error: true,
                do_print: false,
                do_list: false,
                do_number: false,
                do_ic: 0, // kSubHonorOptions
            }),
            preview_highlight: Cell::new(0),
        }
    }
}

std::thread_local! {
    static SUB_STATE: SubstituteRuntimeState = const { SubstituteRuntimeState::new() };
}

#[inline]
fn flags_ptr() -> *mut Flags {
    SUB_STATE.with(|s| s.flags.get())
}

#[inline]
fn preview_highlight_ptr() -> *mut i32 {
    SUB_STATE.with(|s| s.preview_highlight.as_ptr())
}

#[inline]
const fn empty_multi_match() -> MultiMatch {
    const ZERO_POS: Pos = Pos { line: 0, col: 0 };
    MultiMatch {
        prog: ptr::null_mut(),
        start: [ZERO_POS; 10],
        end: [ZERO_POS; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

use super::ex_cmds_retired::{
    changed_window_setting, coladvance, do_check_cursorbind, get_search_pat, getcmdline_prompt,
    getvcol, gotocmdline, hasAnyFolding, mark_adjust, prompt_for_input, re_multiline,
    scrolldown_clamp, scrollup_clamp, search_regcomp, set_option_direct, vim_regfree,
};
fn disable_preview() {
    set_option_direct(
        OPT_INCCOMMAND,
        OptVal {
            kind: OPT_VAL_STRING,
            data: ApiString {
                data: c"".as_ptr().cast_mut().cast(),
                size: 0,
            },
        },
        0,
        SID_NONE,
    );
}

fn sub_error(kind: i32, text: *const u8, length: i32) {
    // SAFETY: Static format strings are NUL-terminated; `text`/`length` are valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(c"E10: \\ should be followed by /, ? or &".as_ptr().cast());
            }
            1 => {
                crate::message::emsg(
                    c"E33: No previous substitute regular expression"
                        .as_ptr()
                        .cast(),
                );
            }
            2 => {
                crate::message::emsg(c"E939: Positive count required".as_ptr().cast());
            }
            3 => {
                let len = length.max(0) as usize;
                let slice = if text.is_null() {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(text, len)
                };
                let mut msg = Vec::with_capacity(24 + slice.len());
                msg.extend_from_slice(b"E1510: Value too large: ");
                msg.extend_from_slice(slice);
                crate::message::semsg_bytes(&msg);
            }
            4 => {
                crate::message::semsg_fmt(
                    c"E488: Trailing characters: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            5 => {
                crate::message::emsg(
                    c"E21: Cannot make changes, 'modifiable' is off"
                        .as_ptr()
                        .cast(),
                );
            }
            6 => {
                crate::message::emsg(c"E476: Invalid command".as_ptr().cast());
            }
            7 => {
                crate::message::emsg(reovim_base::errors::E_INTERR.as_ptr().cast());
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E486: Pattern not found: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
        }
    }
}

#[inline]
fn is_sub_expr(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\\=")
}

#[allow(clippy::too_many_arguments)]
fn adjust(
    first_line: &mut i32,
    first_text: &mut *mut u8,
    nmatch: i32,
    line2: i32,
    again: &mut bool,
    skip: bool,
    copycol: &mut i32,
) {
    // SAFETY: `first_text` is a heap-allocated line copy and memline/flags globals are live.
    unsafe {
        if nmatch > 1 {
            *first_line += nmatch - 1;
            reovim_xfree((*first_text).cast());
            *first_text = reovim_xstrnsave(
                crate::storage::memline::reovim_ml_get(*first_line),
                crate::storage::memline::reovim_ml_length(*first_line) as usize,
            );
            if *first_line <= line2 {
                *again = true;
            } else {
                (*flags_ptr()).do_all = false;
            }
        }
        if skip {
            reovim_xfree((*first_text).cast());
            *first_text = reovim_xstrdup(c"".as_ptr().cast());
            *copycol = 0;
        }
    }
}

fn push_preview(results: &mut Vec<SubResult>, needed: &mut i32, result: SubResult, namespace: i32) {
    if namespace > 0 {
        let count = result.end.row - result.start.row + 1;
        *needed += if results
            .last()
            .is_some_and(|last| last.end.row == result.start.row)
        {
            count - 1
        } else {
            count
        };
        results.push(result);
    }
}

/// # Safety
/// Match captures are read only after Native compilation/execution initializes their active slots. Callbacks may reenter and change static substitute flags; saved flags are restored at the original boundaries.
pub(crate) unsafe extern "C-unwind" fn reovim_do_sub(
    e: *mut Exarg,
    mut time: u64,
    namespace: i32,
    preview_number: i32,
) -> i32 {
    unsafe {
        let mut pat = ptr::null_mut();
        let mut sub: *mut u8 = ptr::null_mut();
        let mut patlen = 0;
        let mut has_delimiter = false;
        let mut quit = false;
        let mut got_match = false;
        let mut command = (*e).arg;
        let mut first_changed = 0;
        let mut last_changed = 0;
        let old_count = lines();
        let mut first_text: *mut u8 = ptr::null_mut();
        let mut endcolumn = false;
        let keep = (*dispatch_native::modifiers()).flags & IDS[0] != 0;
        let old_cursor = *cursor();
        let mut preview_results = Vec::new();
        let mut preview_needed = 0;
        let mut undo_saved = false;
        if reovim_base::editor_globals::global_busy() == 0 {
            reovim_base::editor_globals::set_sub_nsubs(0);
            reovim_base::editor_globals::set_sub_nlines(0);
        }
        let start_substitutions = reovim_base::editor_globals::sub_nsubs();
        let mut which = if (*e).cmdidx == IDS[1] {
            IDS[2]
        } else {
            IDS[3]
        };
        if *(*e).cmd == b's'
            && *command != 0
            && !matches!(*command, b' ' | b'\t')
            && !b"0123456789cegriIp|\"".contains(&*command)
        {
            if reovim_sub_delimiter(i32::from(*command as i8)) == 0 {
                return 0;
            }
            let delimiter;
            if *command == b'\\' {
                command = command.add(1);
                if !b"/?&".contains(&*command) {
                    sub_error(0, ptr::null(), 0);
                    return 0;
                }
                if *command != b'&' {
                    which = IDS[4];
                }
                pat = c"".as_ptr().cast_mut().cast();
                delimiter = *command as i32;
                command = command.add(1);
                has_delimiter = true;
            } else {
                which = IDS[2];
                delimiter = *command as i32;
                command = command.add(1);
                pat = command;
                command = crate::regex::reovim_skip_regexp_ex(
                    command,
                    delimiter,
                    crate::options::magic_isset() as i32,
                    &mut (*e).arg,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                if *command as i32 == delimiter {
                    *command = 0;
                    command = command.add(1);
                    has_delimiter = true;
                }
                patlen = string_len(pat);
            }
            let replacement = command;
            command = reovim_sub_skip(command, delimiter);
            sub = reovim_xstrdup(replacement);
            if (*e).skip == 0 && !keep && namespace <= 0 {
                reovim_sub_set(Replacement {
                    sub: reovim_xstrdup(sub),
                    timestamp: crate::os_time::reovim_os_time() as i64,
                    additional_data: ptr::null_mut(),
                });
            }
        } else if (*e).skip == 0 {
            if (*substitution_native::replacement()).sub.is_null() {
                sub_error(1, ptr::null(), 0);
                return 0;
            }
            sub = reovim_xstrdup((*substitution_native::replacement()).sub);
            endcolumn =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(*super::ranges::window())
                    .read(reovim_state::typed_refs::win::CURSWANT)
                    == IDS[5];
        }
        if !sub.is_null()
            && reovim_sub_join_lines(e, pat, patlen, sub, command, namespace <= 0, keep)
        {
            reovim_xfree(sub.cast());
            return 0;
        }
        command = reovim_sub_flags(command, flags_ptr(), &mut which);
        let saved_all = (*flags_ptr()).do_all;
        let saved_ask = (*flags_ptr()).do_ask;
        command = crate::text::reovim_text_skipwhite(command);
        if (*command).is_ascii_digit() {
            let count_start = command;
            let count = reovim_getdigits_int(&mut command, false, i32::MAX);
            if count <= 0 && (*e).skip == 0 && (*flags_ptr()).do_error {
                sub_error(2, ptr::null(), 0);
                reovim_xfree(sub.cast());
                return 0;
            } else if count == i32::MAX {
                sub_error(3, count_start, command.offset_from(count_start) as i32);
                reovim_xfree(sub.cast());
                return 0;
            }
            (*e).line1 = (*e).line2;
            (*e).line2 = ((*e).line2 + count - 1).min(lines());
        }
        command = crate::text::reovim_text_skipwhite(command);
        if *command != 0 && *command != b'"' {
            (*e).nextcmd = reovim_cmd_check_nextcmd(command);
            if (*e).nextcmd.is_null() {
                sub_error(4, command, 0);
                reovim_xfree(sub.cast());
                return 0;
            }
        }
        if (*e).skip != 0 {
            reovim_xfree(sub.cast());
            return 0;
        }
        if !(*flags_ptr()).do_count
            && !crate::command::ex_docmd_retired::reovim_dispatch_modifiable(
                *super::ranges::buffer(),
            )
        {
            sub_error(5, ptr::null(), 0);
            reovim_xfree(sub.cast());
            return 0;
        }
        let mut match_storage = empty_multi_match();
        let m = &raw mut match_storage;
        if search_regcomp(
            pat,
            patlen,
            ptr::null_mut(),
            IDS[3],
            which,
            if namespace > 0 { 0 } else { IDS[6] },
            m,
        ) == 0
        {
            if (*flags_ptr()).do_error {
                sub_error(6, ptr::null(), 0);
            }
            reovim_xfree(sub.cast());
            return 0;
        }
        if (*flags_ptr()).do_ic == 1 {
            (*m).ic = 1;
        } else if (*flags_ptr()).do_ic == 2 {
            (*m).ic = 0;
        }
        assert!(!sub.is_null());
        if is_sub_expr(core::ffi::CStr::from_ptr(sub.cast()).to_bytes()) {
            let replacement = reovim_xstrdup(sub);
            reovim_xfree(sub.cast());
            sub = replacement;
        } else {
            let replacement =
                reovim_regtilde(sub, crate::options::magic_isset() as i32, namespace > 0);
            if replacement != sub {
                reovim_xfree(sub.cast());
                sub = replacement;
            }
        }
        let mut line2 = (*e).line2;
        let mut timed_out = 0;
        let mut line = (*e).line1;
        let sub_bytes = core::slice::from_raw_parts(sub, string_len(sub));
        let literal_pat: Option<&[u8]> = if namespace <= 0
            && !(*flags_ptr()).do_ask
            && !(*flags_ptr()).do_count
            && !(*flags_ptr()).do_print
            && !(*flags_ptr()).do_list
            && !(*flags_ptr()).do_number
            && (*m).ic == 0
            && !pat.is_null()
            && patlen > 0
            && re_multiline((*m).prog.cast()) == 0
            && !is_sub_expr(core::ffi::CStr::from_ptr(sub.cast()).to_bytes())
            && sub_bytes
                .iter()
                .all(|&b| (0x20..=0x7E).contains(&b) && !matches!(b, b'\\' | b'&' | b'~'))
        {
            let pbytes = core::slice::from_raw_parts(pat, patlen);
            if pbytes.iter().all(|&b| {
                (0x20..=0x7E).contains(&b)
                    && !matches!(
                        b,
                        b'\\'
                            | b'.'
                            | b'*'
                            | b'^'
                            | b'$'
                            | b'['
                            | b']'
                            | b'~'
                            | b'&'
                            | b'?'
                            | b'+'
                            | b'='
                            | b'('
                            | b')'
                            | b'{'
                            | b'}'
                            | b'|'
                            | b'<'
                            | b'>'
                            | b'@'
                            | b'%'
                            | b'#'
                    )
            }) {
                Some(pbytes)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(pat_bytes) = literal_pat {
            let finder = reovim_state::memchr::memmem::Finder::new(pat_bytes);
            let mut out_buf: Vec<u8> = Vec::with_capacity(256);
            let mut match_cols: Vec<i32> = Vec::with_capacity(8);
            let pat_len_i32 = pat_bytes.len() as i32;
            let pat_len_isize = pat_bytes.len() as isize;
            let sub_len_i32 = sub_bytes.len() as i32;
            let sub_len_isize = sub_bytes.len() as isize;
            let same_len = pat_bytes.len() == sub_bytes.len();
            let do_all = (*flags_ptr()).do_all;
            let mut undo_saved_until: i32 = 0;
            let mut consecutive_matches: u32 = 0;
            let find_next = |raw: *const u8, line_bytes: &[u8], mut from: usize| -> Option<usize> {
                while let Some(rel) = finder.find(&line_bytes[from..]) {
                    let mpos = from + rel;
                    let end = mpos + pat_bytes.len();
                    if end < line_bytes.len()
                        && line_bytes[end] >= 0x80
                        && crate::os_shell::utfc_ptr2len(raw.add(end - 1)) > 1
                    {
                        from = mpos + 1;
                        continue;
                    }
                    return Some(mpos);
                }
                None
            };
            const SIMD_WINDOW_LINES: i32 = 65_536;
            let sp = crate::storage::parallel_search::SimplePattern {
                kind: crate::storage::parallel_search::SimplePatKind::Contains,
                needle: pat_bytes,
                ignore_case: false,
            };
            let mut allow_simd_jump = true;
            let mut miss_streak: u32 = 0;
            let mut pending_hits: Vec<crate::storage::parallel_search::LineHit> = Vec::new();
            let mut pending_idx: usize = 0;
            let mut pending_end: i32 = 0;
            let mut window_was_sparse = false;
            let mut prev_match_line: i32 = 0;
            while line <= line2 && !reovim_aborting() {
                if pending_idx < pending_hits.len() {
                    line = pending_hits[pending_idx].lnum;
                    pending_idx += 1;
                    if line > line2 {
                        break;
                    }
                } else if pending_end > 0 {
                    let next_line = pending_end.saturating_add(1);
                    pending_hits.clear();
                    pending_idx = 0;
                    pending_end = 0;
                    if next_line > line2 {
                        break;
                    }
                    line = next_line;
                    if window_was_sparse {
                        miss_streak = 8;
                    }
                }
                if pending_end == 0
                    && allow_simd_jump
                    && miss_streak >= 8
                    && line2.saturating_sub(line) >= 1024
                {
                    let win_end = line.saturating_add(SIMD_WINDOW_LINES - 1).min(line2);
                    let deadline = if time != 0 {
                        let now_ns = crate::os_time::reovim_os_hrtime();
                        if time <= now_ns {
                            break;
                        }
                        Some(
                            std::time::Instant::now()
                                + std::time::Duration::from_nanos(time - now_ns),
                        )
                    } else {
                        None
                    };
                    match crate::storage::parallel_search::scan_matching_lines_with_deadline(
                        *super::ranges::buffer(),
                        line,
                        win_end,
                        sp,
                        Some(crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck),
                        deadline,
                    ) {
                        crate::storage::parallel_search::ScanOutcome::Done(hits) => {
                            let win_len = (win_end - line + 1) as usize;
                            if hits.is_empty() {
                                consecutive_matches = 0;
                                if win_end >= line2 {
                                    break;
                                }
                                line = win_end.saturating_add(1);
                                continue;
                            }
                            window_was_sparse = hits.len() * 4 < win_len;
                            miss_streak = 0;
                            pending_hits = hits;
                            pending_idx = 1;
                            pending_end = win_end;
                            line = pending_hits[0].lnum;
                        }
                        crate::storage::parallel_search::ScanOutcome::Interrupted => {
                            break;
                        }
                        crate::storage::parallel_search::ScanOutcome::Fallback => {
                            allow_simd_jump = false;
                        }
                    }
                }
                let (raw, raw_len_i32) =
                    crate::storage::memline::ml_get_with_length(*super::ranges::buffer(), line);
                let raw_len = raw_len_i32.max(0) as usize;
                let line_bytes = core::slice::from_raw_parts(raw, raw_len);
                if let Some(first_pos) = find_next(raw, line_bytes, 0) {
                    miss_streak = 0;
                    if line != prev_match_line.saturating_add(1) {
                        consecutive_matches = 0;
                    }
                    if !got_match {
                        super::ex_cmds_retired::setpcmark();
                        got_match = true;
                    }
                    (*cursor()).line = line;
                    (*cursor()).col = 0;
                    if !undo_saved {
                        crate::storage::undo::reovim_undo_save_cursor();
                        undo_saved = true;
                    }
                    out_buf.clear();
                    match_cols.clear();
                    out_buf.extend_from_slice(&line_bytes[..first_pos]);
                    match_cols.push(out_buf.len() as i32);
                    out_buf.extend_from_slice(sub_bytes);
                    let mut pos = first_pos + pat_bytes.len();
                    if do_all {
                        while !reovim_base::editor_globals::got_int() {
                            let Some(mpos) = find_next(raw, line_bytes, pos) else {
                                break;
                            };
                            // The general path polls after discovering the next match.
                            // That match is still replaced if the poll observes Ctrl-C.
                            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                            out_buf.extend_from_slice(&line_bytes[pos..mpos]);
                            match_cols.push(out_buf.len() as i32);
                            out_buf.extend_from_slice(sub_bytes);
                            pos = mpos + pat_bytes.len();
                        }
                    }
                    out_buf.extend_from_slice(&line_bytes[pos..]);
                    let new_len = out_buf.len();
                    out_buf.push(0);
                    if line > undo_saved_until {
                        let ok = if time == 0
                            && consecutive_matches >= 4
                            && !crate::storage::memline::reovim_ml_has_update_listeners(
                                *super::ranges::buffer(),
                            ) {
                            let max_end = line2.min(lines());
                            let max_chunk = (max_end - line + 1).clamp(1, 4096);
                            // Only pre-save the contiguous run of lines that actually match so
                            // unmodified trailing lines never pollute the undo entry ('] mark,
                            // change count, on_lines).
                            let mut chunk = 1i32;
                            while chunk < max_chunk {
                                let (p_raw, p_len_i32) =
                                    crate::storage::memline::ml_get_with_length(
                                        *super::ranges::buffer(),
                                        line + chunk,
                                    );
                                let p_len = p_len_i32.max(0) as usize;
                                let p_bytes = core::slice::from_raw_parts(p_raw, p_len);
                                if find_next(p_raw, p_bytes, 0).is_none() {
                                    break;
                                }
                                chunk += 1;
                            }
                            if chunk > 1 {
                                let res =
                                    crate::storage::undo::reovim_undo_save_sub_range(line, chunk);
                                if res == 1 {
                                    undo_saved_until = line + chunk - 1;
                                }
                                res
                            } else {
                                crate::storage::undo::reovim_undo_save_range(line, 1, 0)
                            }
                        } else {
                            crate::storage::undo::reovim_undo_save_range(line, 1, 0)
                        };
                        if ok != 1 {
                            break;
                        }
                    }
                    prev_match_line = line;
                    consecutive_matches = consecutive_matches.saturating_add(1);
                    let replaced_in_place = same_len
                        && crate::storage::memline::reovim_ml_replace_same_len_in_place(
                            line,
                            &out_buf[..new_len],
                        );
                    if !replaced_in_place {
                        crate::storage::memline::reovim_ml_replace_current_len(
                            line,
                            out_buf.as_mut_ptr(),
                            new_len,
                            true,
                        );
                    }
                    for &start_col in &match_cols {
                        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
                            *super::ranges::buffer(),
                            line - 1,
                            start_col,
                            0,
                            pat_len_i32,
                            pat_len_isize,
                            0,
                            sub_len_i32,
                            sub_len_isize,
                            IDS[11],
                        );
                    }
                    reovim_base::editor_globals::add_sub_nsubs(match_cols.len() as i32);
                    reovim_base::editor_globals::add_sub_nlines(1);
                    if first_changed == 0 {
                        first_changed = line;
                    }
                    last_changed = line + 1;
                } else {
                    consecutive_matches = 0;
                    miss_streak = miss_streak.saturating_add(1);
                }
                crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                if time != 0
                    && crate::profile::reovim_profile_passed_limit(
                        time,
                        crate::os_time::reovim_os_hrtime,
                    )
                {
                    break;
                }
                line += 1;
            }
            if undo_saved_until > 0 && last_changed <= undo_saved_until {
                let last_mod = if last_changed > 0 {
                    last_changed - 1
                } else {
                    0
                };
                crate::storage::undo::reovim_undo_trim_sub_tail(last_mod);
            }
        } else {
            while line <= line2
                && !quit
                && timed_out == 0
                && !reovim_aborting()
                && (namespace <= 0
                    || preview_needed as i64
                        <= (*crate::startup::globals_retired::p_cwh
                            .get()
                            .cast_const()
                            .cast::<i64>())
                    || line
                        <= reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *super::ranges::window(),
                        )
                        .read(reovim_state::typed_refs::win::BOTLINE))
            {
                let mut nmatch = reovim_vim_regexec_multi(
                    m,
                    *super::ranges::window(),
                    *super::ranges::buffer(),
                    line,
                    0,
                    &mut time,
                    &mut timed_out,
                );
                if nmatch != 0 {
                    let mut copycol = 0;
                    let mut matchcol = 0;
                    let mut previous_col = IDS[5];
                    let mut new_text: *mut u8 = ptr::null_mut();
                    let mut new_capacity = 0;
                    let mut did_sub = false;
                    let mut matched_below = 0;
                    let mut skip_match = false;
                    let mut first_line = line;
                    let mut line_matches = Vec::<LineData>::new();
                    if !got_match {
                        super::ex_cmds_retired::setpcmark();
                        got_match = true;
                    }
                    'matches: loop {
                        let mut current = SubResult {
                            start: MarkPos { row: 0, col: 0 },
                            end: MarkPos { row: 0, col: 0 },
                            pre_match: 0,
                        };
                        let start = (*m).start[0];
                        if start.line > 0 {
                            current.pre_match = line;
                            line += start.line;
                            first_line += start.line;
                            nmatch -= start.line;
                            reovim_xfree(first_text.cast());
                            first_text = ptr::null_mut();
                        }
                        current.start.row = first_line;
                        if line > lines() {
                            break;
                        }
                        if first_text.is_null() {
                            first_text = reovim_xstrnsave(
                                crate::storage::memline::reovim_ml_get(first_line),
                                crate::storage::memline::reovim_ml_length(first_line) as usize,
                            );
                        }
                        (*cursor()).line = line;
                        let mut again = false;
                        'replace: {
                            if matchcol == previous_col
                                && (*m).end[0].line == 0
                                && matchcol == (*m).end[0].col
                            {
                                if *first_text.add(matchcol as usize) == 0 {
                                    skip_match = true;
                                } else {
                                    matchcol += crate::os_shell::utfc_ptr2len(
                                        first_text.add(matchcol as usize),
                                    );
                                }
                                current.start.col = matchcol;
                                current.end.row = first_line;
                                current.end.col = matchcol;
                                break 'replace;
                            }
                            matchcol = (*m).end[0].col;
                            previous_col = matchcol;
                            if (*flags_ptr()).do_count {
                                if nmatch > 1 {
                                    matchcol = string_len(first_text) as i32;
                                    nmatch = 1;
                                    skip_match = true;
                                }
                                reovim_base::editor_globals::add_sub_nsubs(1);
                                did_sub = true;
                                if !is_sub_expr(core::ffi::CStr::from_ptr(sub.cast()).to_bytes()) {
                                    break 'replace;
                                }
                            }
                            if (*flags_ptr()).do_ask && namespace <= 0 {
                                let mut typed = 0;
                                let saved_state = normal_native::state();
                                (*cursor()).col = (*m).start[0].col;
                                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *super::ranges::window(),
                                )
                                .read(reovim_state::typed_refs::win::CURSORBIND)
                                    != 0
                                {
                                    do_check_cursorbind();
                                }
                                if core::ffi::CStr::from_ptr(
                                    *crate::command::ex_docmd_retired::filename_native::cpoptions()
                                        .cast(),
                                )
                                .to_bytes()
                                .contains(&(IDS[7] as u8))
                                {
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() + 1,
                                    );
                                }
                                while (*flags_ptr()).do_ask {
                                    if reovim_base::editor_globals::exmode_active() {
                                        reovim_print_line_body(
                                            line,
                                            (*flags_ptr()).do_number,
                                            (*flags_ptr()).do_list,
                                        );
                                        let mut sc = 0;
                                        let mut ec = 0;
                                        getvcol(
                                            *super::ranges::window(),
                                            cursor(),
                                            &mut sc,
                                            ptr::null_mut(),
                                            ptr::null_mut(),
                                        );
                                        (*cursor()).col = ((*m).end[0].col - 1).max(0);
                                        getvcol(
                                            *super::ranges::window(),
                                            cursor(),
                                            ptr::null_mut(),
                                            ptr::null_mut(),
                                            &mut ec,
                                        );
                                        (*cursor()).col = (*m).start[0].col;
                                        if (*flags_ptr()).do_number
                                            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                                *super::ranges::window(),
                                            )
                                            .read(reovim_state::typed_refs::win::NUMBER)
                                                != 0
                                        {
                                            let width =
                                            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(
                                                *super::ranges::window(),
                                            ) + 1;
                                            sc += width;
                                            ec += width;
                                        }
                                        let mut prompt = build_confirm_caret_prompt(sc, ec);
                                        let response = getcmdline_prompt(
                                            -1,
                                            prompt.as_mut_ptr(),
                                            0,
                                            EXPAND_NOTHING,
                                            ptr::null_mut(),
                                            CALLBACK_NONE,
                                            false,
                                            ptr::null_mut(),
                                        );
                                        if !*crate::upcalls_l6_ui::reovim_upcall_l6u_ext().add(4) {
                                            crate::message::msg_putchar(10);
                                        }
                                        typed = if response.is_null() {
                                            0
                                        } else {
                                            let c = *response as i32;
                                            reovim_xfree(response.cast());
                                            c
                                        };
                                        if reovim_base::editor_globals::ex_normal_busy() != 0
                                            && typed == 0
                                        {
                                            typed = b'q' as i32;
                                        }
                                    } else {
                                        let mut original_line: *mut u8 = ptr::null_mut();
                                        let mut length_change = 0;
                                        let lazy = (*crate::startup::globals_retired::p_lz
                                            .get()
                                            .cast::<i32>())
                                            != 0;
                                        let cur_win =
                                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                                *super::ranges::window(),
                                            );
                                        let fold =
                                            cur_win.read(reovim_state::typed_refs::win::FOLDENABLE);
                                        cur_win.write(reovim_state::typed_refs::win::FOLDENABLE, 0);
                                        let disabled =
                                            reovim_base::editor_globals::redrawing_disabled();
                                        reovim_base::editor_globals::set_redrawing_disabled(0);
                                        (*crate::startup::globals_retired::p_lz
                                            .get()
                                            .cast::<i32>()) = 0;
                                        if !new_text.is_null() {
                                            original_line = reovim_xstrnsave(
                                                crate::storage::memline::reovim_ml_get(line),
                                                crate::storage::memline::reovim_ml_length(line)
                                                    as usize,
                                            );
                                            let left = string_len(new_text);
                                            let right = first_text.add(copycol as usize);
                                            let replacement =
                                                reovim_xmalloc(left + string_len(right) + 1)
                                                    .cast::<u8>();
                                            ptr::copy_nonoverlapping(new_text, replacement, left);
                                            ptr::copy_nonoverlapping(
                                                right,
                                                replacement.add(left),
                                                string_len(right) + 1,
                                            );
                                            length_change = string_len(replacement) as i32
                                                - string_len(original_line) as i32;
                                            (*cursor()).col += length_change;
                                            crate::storage::memline::reovim_ml_replace_current(
                                                line,
                                                replacement,
                                                false,
                                            );
                                        }
                                        (*crate::startup::globals_retired::search_match_lines
                                            .get()
                                            .cast::<i32>()) = (*m).end[0].line - (*m).start[0].line;
                                        (*crate::startup::globals_retired::search_match_endcol
                                            .get()
                                            .cast::<i32>()) = (*m).end[0].col + length_change;
                                        if (*crate::startup::globals_retired::search_match_lines.get().cast::<i32>()) == 0 && (*crate::startup::globals_retired::search_match_endcol.get().cast::<i32>()) == 0 {
                                        (*crate::startup::globals_retired::search_match_endcol.get().cast::<i32>()) = 1;
                                    }
                                        reovim_base::editor_globals::set_highlight_match(1);
                                        super::ex_docmd_retired::update_topline(
                                            *super::ranges::window(),
                                        );
                                        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
                                            *super::ranges::window(),
                                        );
                                        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                                            *super::ranges::window(),
                                            IDS[8],
                                        );
                                        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(true);
                                        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
                                        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                                            *super::ranges::window(),
                                            IDS[8],
                                        );
                                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                            *super::ranges::window(),
                                        )
                                        .write(reovim_state::typed_refs::win::FOLDENABLE, fold);
                                        let sub_bytes =
                                            core::slice::from_raw_parts(sub, string_len(sub));
                                        let mut prompt = build_replace_confirm_prompt(sub_bytes);
                                        typed = prompt_for_input(
                                            prompt.as_mut_ptr(),
                                            HLF_R,
                                            true,
                                            ptr::null_mut(),
                                        );
                                        reovim_base::editor_globals::set_highlight_match(0);
                                        reovim_base::editor_globals::set_msg_didout(false);
                                        gotocmdline(true);
                                        (*crate::startup::globals_retired::p_lz
                                            .get()
                                            .cast::<i32>()) = lazy as i32;
                                        reovim_base::editor_globals::set_redrawing_disabled(
                                            disabled,
                                        );
                                        if !original_line.is_null() {
                                            crate::storage::memline::reovim_ml_replace_current(
                                                line,
                                                original_line,
                                                false,
                                            );
                                        }
                                    }
                                    reovim_base::editor_globals::set_need_wait_return(false);
                                    match typed {
                                        113 | 27 | 3 => {
                                            quit = true;
                                            break;
                                        }
                                        110 | 121 => break,
                                        108 => {
                                            (*flags_ptr()).do_all = false;
                                            line2 = line;
                                            break;
                                        }
                                        97 => {
                                            (*flags_ptr()).do_ask = false;
                                            break;
                                        }
                                        5 => scrollup_clamp(),
                                        25 => scrolldown_clamp(),
                                        _ => {}
                                    }
                                }
                                normal_native::set_state(saved_state);
                                crate::command::ex_docmd_retired::setmouse();
                                if core::ffi::CStr::from_ptr(
                                    *crate::command::ex_docmd_retired::filename_native::cpoptions()
                                        .cast(),
                                )
                                .to_bytes()
                                .contains(&(IDS[7] as u8))
                                {
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() - 1,
                                    );
                                }
                                if typed == 110 {
                                    if nmatch > 1 {
                                        matchcol = string_len(first_text) as i32;
                                        skip_match = true;
                                    }
                                    break 'replace;
                                }
                                if quit {
                                    break 'replace;
                                }
                            }
                            (*cursor()).col = (*m).start[0].col;
                            if nmatch > lines() - first_line + 1 {
                                nmatch = lines() - first_line + 1;
                                current.end.row = first_line + nmatch;
                                skip_match = true;
                                if nmatch < 0 {
                                    break 'replace;
                                }
                            }
                            if namespace > 0 && !has_delimiter {
                                current.start.col = (*m).start[0].col;
                                if current.end.row == 0 {
                                    current.end.row = first_line + nmatch - 1;
                                }
                                current.end.col = (*m).end[0].col;
                                adjust(
                                    &mut first_line,
                                    &mut first_text,
                                    nmatch,
                                    line2,
                                    &mut again,
                                    skip_match,
                                    &mut copycol,
                                );
                                line += nmatch - 1;
                                break 'replace;
                            }
                            if namespace <= 0 || has_delimiter {
                                let line_start = line;
                                let cur_buf =
                                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                        *super::ranges::buffer(),
                                    );
                                let saved_modifiable =
                                    cur_buf.read(reovim_state::typed_refs::buf::MODIFIABLE);
                                let saved_sandbox = reovim_base::editor_globals::sandbox();
                                if (*flags_ptr()).do_count {
                                    cur_buf.write(reovim_state::typed_refs::buf::MODIFIABLE, 0);
                                    reovim_base::editor_globals::adjust_sandbox(1);
                                }
                                let saved_flags = ptr::read(flags_ptr().cast_const());
                                crate::command::ex_docmd_retired::filename_native::set_textlock(
                                    crate::command::ex_docmd_retired::filename_native::textlock()
                                        + 1,
                                );
                                let mut sublen = reovim_vim_regsub_multi(
                                    m,
                                    first_line - (*m).start[0].line,
                                    sub,
                                    first_text,
                                    0,
                                    4 | if crate::options::magic_isset() { 2 } else { 0 },
                                );
                                crate::command::ex_docmd_retired::filename_native::set_textlock(
                                    crate::command::ex_docmd_retired::filename_native::textlock()
                                        - 1,
                                );
                                ptr::write(flags_ptr(), saved_flags);
                                if sublen == 0 || reovim_aborting() || (*flags_ptr()).do_count {
                                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                        *super::ranges::buffer(),
                                    )
                                    .write(
                                        reovim_state::typed_refs::buf::MODIFIABLE,
                                        saved_modifiable,
                                    );
                                    reovim_base::editor_globals::set_sandbox(saved_sandbox);
                                    break 'replace;
                                }
                                let rest = if nmatch == 1 {
                                    first_text
                                } else {
                                    matched_below += nmatch - 1;
                                    crate::storage::memline::reovim_ml_get(first_line + nmatch - 1)
                                };
                                let copy_len = (*m).start[0].col - copycol;
                                let new_end = reovim_sub_grow(
                                    &mut new_text,
                                    &mut new_capacity,
                                    string_len(rest) as i32 - (*m).end[0].col
                                        + copy_len
                                        + sublen
                                        + 1,
                                );
                                ptr::copy(
                                    first_text.add(copycol as usize),
                                    new_end,
                                    copy_len as usize,
                                );
                                let new_end = new_end.add(copy_len as usize);
                                if new_capacity - copy_len < sublen {
                                    sublen = new_capacity - copy_len - 1;
                                }
                                let start_col = new_end.offset_from(new_text) as i32;
                                current.start.col = start_col;
                                crate::command::ex_docmd_retired::filename_native::set_textlock(
                                    crate::command::ex_docmd_retired::filename_native::textlock()
                                        + 1,
                                );
                                reovim_vim_regsub_multi(
                                    m,
                                    first_line - (*m).start[0].line,
                                    sub,
                                    new_end,
                                    sublen,
                                    1 | 4 | if crate::options::magic_isset() { 2 } else { 0 },
                                );
                                crate::command::ex_docmd_retired::filename_native::set_textlock(
                                    crate::command::ex_docmd_retired::filename_native::textlock()
                                        - 1,
                                );
                                reovim_base::editor_globals::add_sub_nsubs(1);
                                did_sub = true;
                                (*cursor()).col = 0;
                                copycol = (*m).end[0].col;
                                adjust(
                                    &mut first_line,
                                    &mut first_text,
                                    nmatch,
                                    line2,
                                    &mut again,
                                    skip_match,
                                    &mut copycol,
                                );
                                let start = (*m).start[0];
                                let end = (*m).end[0];
                                let mut replaced_bytes = 0isize;
                                for i in 0..nmatch - 1 {
                                    replaced_bytes += string_len(
                                        crate::storage::memline::reovim_ml_get(line_start + i),
                                    )
                                        as isize
                                        + 1;
                                }
                                replaced_bytes += (end.col - start.col) as isize;
                                let before = line;
                                let mut scan = new_end;
                                while *scan != 0 {
                                    if *scan == b'\\' && *scan.add(1) != 0 {
                                        sublen -= 1;
                                        ptr::copy(scan.add(1), scan, string_len(scan.add(1)) + 1);
                                    } else if *scan == 13 {
                                        if crate::storage::undo::reovim_undo_save_range(line, 1, 1)
                                            == 1
                                        {
                                            *scan = 0;
                                            crate::storage::memline::reovim_ml_append_current(
                                                line - 1,
                                                new_text,
                                                scan.offset_from(new_text) as i32 + 1,
                                                0,
                                            );
                                            mark_adjust(line + 1, IDS[9], 1, 0, IDS[10]);
                                            if (*flags_ptr()).do_ask {
                                                crate::storage::change::reovim_change_appended(
                                                    *super::ranges::buffer(),
                                                    line - 1,
                                                    1,
                                                );
                                            } else {
                                                if first_changed == 0 {
                                                    first_changed = line;
                                                }
                                                last_changed = line + 1;
                                            }
                                            first_line += 1;
                                            line += 1;
                                            line2 += 1;
                                            (*cursor()).line += 1;
                                            ptr::copy(
                                                scan.add(1),
                                                new_text,
                                                string_len(scan.add(1)) + 1,
                                            );
                                            scan = new_text;
                                            continue;
                                        }
                                    } else {
                                        scan = scan
                                            .add(crate::os_shell::utfc_ptr2len(scan) as usize - 1);
                                    }
                                    scan = scan.add(1);
                                }
                                let end_col = string_len(new_text) as i32;
                                current.end.col = end_col;
                                current.end.row = line;
                                let matchcols =
                                    end.col - if end.line == start.line { start.col } else { 0 };
                                let subcols =
                                    end_col - if line == line_start { start_col } else { 0 };
                                if !undo_saved {
                                    crate::storage::undo::reovim_undo_save_cursor();
                                    undo_saved = true;
                                }
                                line_matches.push(LineData {
                                    start_col,
                                    start,
                                    end,
                                    matchcols,
                                    matchbytes: replaced_bytes,
                                    subcols,
                                    subbytes: (sublen - 1) as isize,
                                    before,
                                    after: line,
                                });
                            }
                        }
                        let last = skip_match
                            || reovim_base::editor_globals::got_int()
                            || quit
                            || line > line2
                            || !((*flags_ptr()).do_all || again)
                            || (*first_text.add(matchcol as usize) == 0
                                && nmatch <= 1
                                && re_multiline((*m).prog.cast()) == 0);
                        nmatch = -1;
                        let flush = last
                            || matched_below > 0
                            || {
                                nmatch = reovim_vim_regexec_multi(
                                    m,
                                    *super::ranges::window(),
                                    *super::ranges::buffer(),
                                    first_line,
                                    matchcol,
                                    &mut time,
                                    &mut timed_out,
                                );
                                nmatch == 0
                            }
                            || (*m).start[0].line > 0;
                        if flush {
                            if !new_text.is_null() {
                                let len = string_len(new_text);
                                ptr::copy_nonoverlapping(
                                    first_text.add(copycol as usize),
                                    new_text.add(len),
                                    string_len(first_text.add(copycol as usize)) + 1,
                                );
                                matchcol = string_len(first_text) as i32 - matchcol;
                                previous_col = string_len(first_text) as i32 - previous_col;
                                if crate::storage::undo::reovim_undo_save_range(line, 1, 0) != 1 {
                                    break 'matches;
                                }
                                crate::storage::memline::reovim_ml_replace_current(
                                    line, new_text, true,
                                );
                                for change in &line_matches {
                                    crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
                                        *super::ranges::buffer(),
                                        change.before - 1,
                                        change.start_col,
                                        change.end.line - change.start.line,
                                        change.matchcols,
                                        change.matchbytes,
                                        change.after - change.before,
                                        change.subcols,
                                        change.subbytes,
                                        IDS[11],
                                    );
                                }
                                line_matches.clear();
                                if matched_below > 0 {
                                    line += 1;
                                    if crate::storage::undo::reovim_undo_save_range(
                                        line,
                                        matched_below,
                                        2,
                                    ) != 1
                                    {
                                        break 'matches;
                                    }
                                    for _ in 0..matched_below {
                                        crate::storage::memline::reovim_ml_delete_current(line, 0);
                                    }
                                    mark_adjust(
                                        line,
                                        line + matched_below - 1,
                                        IDS[9],
                                        -matched_below,
                                        IDS[10],
                                    );
                                    if (*flags_ptr()).do_ask {
                                        crate::storage::change::reovim_change_deleted(
                                            *super::ranges::buffer(),
                                            line,
                                            matched_below,
                                        );
                                    }
                                    line -= 1;
                                    line2 -= matched_below;
                                    matched_below = 0;
                                }
                                if (*flags_ptr()).do_ask {
                                    crate::storage::change::views::reovim_change_bytes(line, 0);
                                } else {
                                    if first_changed == 0 {
                                        first_changed = line;
                                    }
                                    last_changed = line + 1;
                                }
                                first_line = line;
                                reovim_xfree(first_text.cast());
                                first_text = new_text;
                                new_text = ptr::null_mut();
                                matchcol = string_len(first_text) as i32 - matchcol;
                                previous_col = string_len(first_text) as i32 - previous_col;
                                copycol = 0;
                            }
                            if nmatch == -1 && !last {
                                nmatch = reovim_vim_regexec_multi(
                                    m,
                                    *super::ranges::window(),
                                    *super::ranges::buffer(),
                                    first_line,
                                    matchcol,
                                    &mut time,
                                    &mut timed_out,
                                );
                            }
                            if nmatch <= 0 {
                                if nmatch == -1 {
                                    line -= (*m).start[0].line;
                                }
                                push_preview(
                                    &mut preview_results,
                                    &mut preview_needed,
                                    current,
                                    namespace,
                                );
                                break;
                            }
                        }
                        push_preview(
                            &mut preview_results,
                            &mut preview_needed,
                            current,
                            namespace,
                        );
                        crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                    }
                    if did_sub {
                        reovim_base::editor_globals::add_sub_nlines(1);
                    }
                    reovim_xfree(new_text.cast());
                    reovim_xfree(first_text.cast());
                    first_text = ptr::null_mut();
                }
                crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                if timed_out != 0
                    || crate::profile::reovim_profile_passed_limit(
                        time,
                        crate::os_time::reovim_os_hrtime,
                    )
                {
                    quit = true;
                }
                line += 1;
            }
        }
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
            .write(reovim_state::typed_refs::buf::DELETED_BYTES2, 0);
        if first_changed != 0 {
            let delta = lines() - old_count;
            crate::storage::change::views::changed_lines(
                *super::ranges::buffer(),
                first_changed,
                0,
                last_changed - delta,
                delta,
                false,
            );
            let added = (last_changed - first_changed) as i64;
            crate::storage::updates::buf_updates_send_changes(
                *super::ranges::buffer(),
                first_changed,
                added,
                added - delta as i64,
            );
        }
        reovim_xfree(first_text.cast());
        if (*flags_ptr()).do_count {
            *cursor() = old_cursor;
        }
        if reovim_base::editor_globals::sub_nsubs() > start_substitutions {
            if (*dispatch_native::modifiers()).flags & IDS[12] == 0 {
                let cur_buf = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *super::ranges::buffer(),
                );
                let start = cur_buf.field(reovim_state::typed_refs::buf::OP_START);
                let end = cur_buf.field(reovim_state::typed_refs::buf::OP_END);
                (*start).line = (*e).line1;
                (*end).line = line2;
                (*start).col = 0;
                (*end).col = 0;
            }
            if reovim_base::editor_globals::global_busy() == 0 {
                if !(*flags_ptr()).do_ask {
                    if endcolumn {
                        coladvance(*super::ranges::window(), IDS[5]);
                    } else {
                        crate::command::ex_docmd_retired::beginline(IDS[13]);
                    }
                }
                if namespace <= 0
                    && !reovim_sub_message((*flags_ptr()).do_count)
                    && (*flags_ptr()).do_ask
                    && (*crate::startup::globals_retired::p_ch
                        .get()
                        .cast_const()
                        .cast::<i64>())
                        > 0
                {
                    crate::message::reovim_msg(c"".as_ptr().cast(), 0);
                }
            } else {
                *super::ex_cmds_retired::printing_native::need_begin() = 1;
            }
            if (*flags_ptr()).do_print {
                reovim_print_line(
                    (*cursor()).line,
                    (*flags_ptr()).do_number,
                    (*flags_ptr()).do_list,
                    true,
                );
            }
        } else if reovim_base::editor_globals::global_busy() == 0 {
            if reovim_base::editor_globals::got_int() {
                sub_error(7, ptr::null(), 0);
            } else if got_match {
                if (*crate::startup::globals_retired::p_ch
                    .get()
                    .cast_const()
                    .cast::<i64>())
                    > 0
                    && !*crate::upcalls_l6_ui::reovim_upcall_l6u_ext().add(4)
                {
                    crate::message::reovim_msg(c"".as_ptr().cast(), 0);
                }
            } else if (*flags_ptr()).do_error {
                sub_error(8, get_search_pat(), 0);
            }
        }
        if (*flags_ptr()).do_ask && hasAnyFolding(*super::ranges::window()) != 0 {
            changed_window_setting(*super::ranges::window());
        }
        vim_regfree((*m).prog.cast());
        reovim_xfree(sub.cast());
        (*flags_ptr()).do_all = saved_all;
        (*flags_ptr()).do_ask = saved_ask;
        let mut result = 0;
        if namespace > 0 && !reovim_aborting() {
            if quit
                || crate::profile::reovim_profile_passed_limit(
                    time,
                    crate::os_time::reovim_os_hrtime,
                )
            {
                disable_preview();
            } else if *(*crate::startup::globals_retired::p_icm
                .get()
                .cast_const()
                .cast::<*mut u8>())
                != 0
                && !pat.is_null()
            {
                if *preview_highlight_ptr() == 0 {
                    *preview_highlight_ptr() =
                        crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                            c"Substitute".as_ptr().cast(),
                            10,
                        );
                }
                let preview = PreviewLines {
                    results: Results {
                        size: preview_results.len(),
                        capacity: preview_results.capacity(),
                        items: preview_results.as_mut_ptr(),
                    },
                    lines_needed: preview_needed,
                };
                result = reovim_show_sub(
                    e,
                    old_cursor,
                    &preview,
                    *preview_highlight_ptr(),
                    namespace,
                    preview_number,
                );
            }
        }
        result
    }
}

/// Pure Safe Rust builder for the `:substitute` confirm caret prompt (`"   ^^^\\0"`).
fn build_confirm_caret_prompt(start_col: i32, end_col: i32) -> Vec<u8> {
    let sc = start_col.max(0) as usize;
    let ec = end_col.max(start_col.max(0)) as usize;
    let carets = ec - sc + 1;
    let mut out = Vec::with_capacity(sc + carets + 1);
    out.resize(sc, b' ');
    out.resize(sc + carets, b'^');
    out.push(0);
    out
}

/// Pure Safe Rust builder for the `:substitute` interactive confirm prompt, capped at 1024 bytes + NUL.
fn build_replace_confirm_prompt(sub: &[u8]) -> Vec<u8> {
    const MAX_LEN: usize = 1024;
    const PREFIX: &[u8] = b"replace with ";
    const SUFFIX: &[u8] = b"? (y)es/(n)o/(a)ll/(q)uit/(l)ast/scroll up(^E)/down(^Y)";
    let mut out = Vec::with_capacity((PREFIX.len() + sub.len() + SUFFIX.len()).min(MAX_LEN) + 1);
    for part in [PREFIX, sub, SUFFIX] {
        let remaining = MAX_LEN.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        out.extend_from_slice(&part[..part.len().min(remaining)]);
    }
    out.push(0);
    out
}

#[cfg(test)]
mod confirm_prompt_tests {
    use super::{build_confirm_caret_prompt, build_replace_confirm_prompt};

    #[test]
    fn confirm_caret_prompt_handles_normal_and_clamped_columns() {
        assert_eq!(build_confirm_caret_prompt(2, 4), b"  ^^^\0");
        assert_eq!(build_confirm_caret_prompt(0, 0), b"^\0");
        assert_eq!(build_confirm_caret_prompt(5, 2), b"     ^\0");
        assert_eq!(build_confirm_caret_prompt(-2, 1), b"^^\0");
    }

    #[test]
    fn replace_confirm_prompt_formats_and_caps_at_iosize() {
        assert_eq!(
            build_replace_confirm_prompt(b"foo"),
            b"replace with foo? (y)es/(n)o/(a)ll/(q)uit/(l)ast/scroll up(^E)/down(^Y)\0"
        );
        let huge = vec![b'x'; 2000];
        let capped = build_replace_confirm_prompt(&huge);
        assert_eq!(capped.len(), 1025);
        assert_eq!(capped[1024], 0);
        assert!(capped.starts_with(b"replace with xxx"));
    }
}
