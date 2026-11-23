//! Substitute execution, confirmation, multiline edits and preview collection.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    display::DisplayHost,
    global::GlobalHost,
    normal::NormalCommandHost,
    operations::cursor,
    printing::{
        reovim_print_line, reovim_print_line_body, reovim_sub_join_lines, reovim_sub_message,
    },
    ranges::{Exarg, lines},
    sub_preview::{PreviewHost, PreviewLines, Results, SubResult, reovim_show_sub},
    substitution::{
        Flags, Replacement, SubstitutionHost, reovim_sub_delimiter, reovim_sub_flags,
        reovim_sub_grow, reovim_sub_set, reovim_sub_skip,
    },
};
use crate::regex::reovim_vim_regsub_multi;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xmallocz, reovim_xstrdup, reovim_xstrnsave},
    decoration::MarkPos,
    ex_eval::reovim_aborting,
    garray::string_len,
    regex::{MultiMatch, Pos, Prog, RegexHost, reovim_regtilde, reovim_vim_regexec_multi},
    value::expression::text::reovim_getdigits_int,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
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
pub struct SubstituteHost {
    pub global: *const GlobalHost,
    pub normal: *const NormalCommandHost,
    pub display: *const DisplayHost,
    pub substitution: *const SubstitutionHost,
    pub preview: *const PreviewHost,
    pub regex: *const RegexHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub flags: *mut Flags,
    pub preview_highlight: *mut i32,
    pub no_undo_sync: *mut i32,
    pub lazy: *mut i32,
    pub search_lines: *mut i32,
    pub search_endcol: *mut i32,
    pub highlight: *mut bool,
    pub command_height: *const i64,
    pub command_window_height: *const i64,
    pub need_wait: *mut bool,
    pub multiline: unsafe extern "C" fn(*const Prog) -> i32,
    pub free_regex: unsafe extern "C" fn(*mut Prog),
    pub cursor_bind: unsafe extern "C" fn(),
    pub vcol: unsafe extern "C" fn(
        *mut c_void,
        *mut crate::value::mbyte::Position,
        *mut i32,
        *mut i32,
        *mut i32,
    ),
    pub command_prompt: unsafe extern "C-unwind" fn(*mut u8) -> *mut u8,
    pub prompt: unsafe extern "C-unwind" fn(*mut u8) -> i32,
    pub commandline: unsafe extern "C" fn(bool),
    pub scroll_up: unsafe extern "C" fn(),
    pub scroll_down: unsafe extern "C" fn(),
    pub mark_adjust: unsafe extern "C" fn(i32, i32, i32, i32, i32),
    pub advance: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub has_folds: unsafe extern "C" fn(*mut c_void) -> bool,
    pub changed_window: unsafe extern "C" fn(*mut c_void),
    pub disable_preview: unsafe extern "C" fn(),
    pub search_pattern: unsafe extern "C" fn() -> *mut u8,
}
unsafe fn sub_error(kind: i32, text: *const u8, length: i32) {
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
                crate::message::emsg(c"Interrupted".as_ptr().cast());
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
unsafe fn id(h: &SubstituteHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &SubstituteHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn expression(s: *const u8) -> bool {
    unsafe { *s == b'\\' && *s.add(1) == b'=' }
}
#[allow(clippy::too_many_arguments)]
unsafe fn adjust(
    first_line: &mut i32,
    first_text: &mut *mut u8,
    nmatch: i32,
    line2: i32,
    again: &mut bool,
    skip: bool,
    copycol: &mut i32,
    h: &SubstituteHost,
) {
    unsafe {
        let p = &*(*h.global).printing;
        let alloc = (*(*(*p.range).lookup).arguments).allocation;
        if nmatch > 1 {
            let ml = crate::host_tables::memline();
            *first_line += nmatch - 1;
            reovim_xfree((*first_text).cast(), alloc);
            *first_text = reovim_xstrnsave(
                crate::storage::memline::reovim_ml_get(*first_line, ml),
                crate::storage::memline::reovim_ml_length(*first_line, ml) as usize,
                alloc,
            );
            if *first_line <= line2 {
                *again = true;
            } else {
                (*h.flags).do_all = false;
            }
        }
        if skip {
            reovim_xfree((*first_text).cast(), alloc);
            *first_text = reovim_xstrdup(c"".as_ptr().cast(), alloc);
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_sub(
    e: *mut Exarg,
    mut time: u64,
    namespace: i32,
    preview_number: i32,
    host: *const SubstituteHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let g = &*h.global;
        let p = &*g.printing;
        let n = &*h.normal;
        let display = &*h.display;
        let r = &*g.range;
        let d = &*g.dispatch;
        let s = &*h.substitution;
        let alloc = (*(*r.lookup).arguments).allocation;
        let ex = (*n.exceptions).primitive;
        let mut pat = ptr::null_mut();
        let mut sub: *mut u8 = ptr::null_mut();
        let mut patlen = 0;
        let mut has_delimiter = false;
        let mut quit = false;
        let mut got_match = false;
        let mut command = (*e).arg;
        let mut first_changed = 0;
        let mut last_changed = 0;
        let old_count = lines(r);
        let mut first_text: *mut u8 = ptr::null_mut();
        let mut endcolumn = false;
        let keep = (*d.modifiers).flags & id(h, 0) != 0;
        let old_cursor = *cursor(&*n.operations);
        let mut preview_results = Vec::new();
        let mut preview_needed = 0;
        let mut undo_saved = false;
        if *p.busy == 0 {
            *p.substitutions = 0;
            *p.sub_lines = 0;
        }
        let start_substitutions = *p.substitutions;
        let mut which = if (*e).cmdidx == id(h, 1) {
            id(h, 2)
        } else {
            id(h, 3)
        };
        if *(*e).cmd == b's'
            && *command != 0
            && !matches!(*command, b' ' | b'\t')
            && !b"0123456789cegriIp|\"".contains(&*command)
        {
            if reovim_sub_delimiter(i32::from(*command as i8), h.substitution) == 0 {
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
                    which = id(h, 4);
                }
                pat = c"".as_ptr().cast_mut().cast();
                delimiter = *command as i32;
                command = command.add(1);
                has_delimiter = true;
            } else {
                which = id(h, 2);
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
                    h.regex,
                );
                if *command as i32 == delimiter {
                    *command = 0;
                    command = command.add(1);
                    has_delimiter = true;
                }
                patlen = string_len(pat);
            }
            let replacement = command;
            command = reovim_sub_skip(command, delimiter, h.substitution);
            sub = reovim_xstrdup(replacement, alloc);
            if (*e).skip == 0 && !keep && namespace <= 0 {
                reovim_sub_set(
                    Replacement {
                        sub: reovim_xstrdup(sub, alloc),
                        timestamp: crate::os_time::reovim_os_time() as i64,
                        additional_data: ptr::null_mut(),
                    },
                    h.substitution,
                );
            }
        } else if (*e).skip == 0 {
            if (*s.replacement).sub.is_null() {
                sub_error(1, ptr::null(), 0);
                return 0;
            }
            sub = reovim_xstrdup((*s.replacement).sub, alloc);
            endcolumn = *field::<i32>(*r.window, 0, h) == id(h, 5);
        }
        if !sub.is_null()
            && reovim_sub_join_lines(
                e,
                pat,
                patlen,
                sub,
                command,
                namespace <= 0,
                keep,
                g.printing,
            )
        {
            reovim_xfree(sub.cast(), alloc);
            return 0;
        }
        command = reovim_sub_flags(command, h.flags, &mut which, h.substitution);
        let saved_all = (*h.flags).do_all;
        let saved_ask = (*h.flags).do_ask;
        command = crate::text::reovim_text_skipwhite(command);
        if (*command).is_ascii_digit() {
            let count_start = command;
            let count = reovim_getdigits_int(r.text, &mut command, false, i32::MAX);
            if count <= 0 && (*e).skip == 0 && (*h.flags).do_error {
                sub_error(2, ptr::null(), 0);
                reovim_xfree(sub.cast(), alloc);
                return 0;
            } else if count == i32::MAX {
                sub_error(3, count_start, command.offset_from(count_start) as i32);
                reovim_xfree(sub.cast(), alloc);
                return 0;
            }
            (*e).line1 = (*e).line2;
            (*e).line2 = ((*e).line2 + count - 1).min(lines(r));
        }
        command = crate::text::reovim_text_skipwhite(command);
        if *command != 0 && *command != b'"' {
            (*e).nextcmd = reovim_cmd_check_nextcmd(command);
            if (*e).nextcmd.is_null() {
                sub_error(4, command, 0);
                reovim_xfree(sub.cast(), alloc);
                return 0;
            }
        }
        if (*e).skip != 0 {
            reovim_xfree(sub.cast(), alloc);
            return 0;
        }
        if !(*h.flags).do_count && !(d.modifiable)(*r.buffer) {
            sub_error(5, ptr::null(), 0);
            reovim_xfree(sub.cast(), alloc);
            return 0;
        }
        let mut match_storage = MaybeUninit::<MultiMatch>::uninit();
        let m = match_storage.as_mut_ptr();
        if (g.compile)(
            pat,
            patlen,
            ptr::null_mut(),
            id(h, 3),
            which,
            if namespace > 0 { 0 } else { id(h, 6) },
            m,
        ) == 0
        {
            if (*h.flags).do_error {
                sub_error(6, ptr::null(), 0);
            }
            reovim_xfree(sub.cast(), alloc);
            return 0;
        }
        if (*h.flags).do_ic == 1 {
            (*m).ic = 1;
        } else if (*h.flags).do_ic == 2 {
            (*m).ic = 0;
        }
        assert!(!sub.is_null());
        if expression(sub) {
            let replacement = reovim_xstrdup(sub, alloc);
            reovim_xfree(sub.cast(), alloc);
            sub = replacement;
        } else {
            let replacement = reovim_regtilde(
                sub,
                crate::options::magic_isset() as i32,
                namespace > 0,
                h.regex,
            );
            if replacement != sub {
                reovim_xfree(sub.cast(), alloc);
                sub = replacement;
            }
        }
        let mut line2 = (*e).line2;
        let mut timed_out = 0;
        let mut line = (*e).line1;
        while line <= line2
            && !quit
            && timed_out == 0
            && !reovim_aborting(ex)
            && (namespace <= 0
                || preview_needed as i64 <= *h.command_window_height
                || line <= *field::<i32>(*r.window, 1, h))
        {
            let mut nmatch = reovim_vim_regexec_multi(
                m,
                *r.window,
                *r.buffer,
                line,
                0,
                &mut time,
                &mut timed_out,
                h.regex,
            );
            if nmatch != 0 {
                let mut copycol = 0;
                let mut matchcol = 0;
                let mut previous_col = id(h, 5);
                let mut new_text: *mut u8 = ptr::null_mut();
                let mut new_capacity = 0;
                let mut did_sub = false;
                let mut matched_below = 0;
                let mut skip_match = false;
                let mut first_line = line;
                let mut line_matches = Vec::<LineData>::new();
                if !got_match {
                    ((*(*n.lifecycle).buffers).mark)();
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
                        reovim_xfree(first_text.cast(), alloc);
                        first_text = ptr::null_mut();
                    }
                    current.start.row = first_line;
                    if line > lines(r) {
                        break;
                    }
                    let ml = crate::host_tables::memline();
                    if first_text.is_null() {
                        first_text = reovim_xstrnsave(
                            crate::storage::memline::reovim_ml_get(first_line, ml),
                            crate::storage::memline::reovim_ml_length(first_line, ml) as usize,
                            alloc,
                        );
                    }
                    (*cursor(&*n.operations)).line = line;
                    let mut again = false;
                    'replace: {
                        if matchcol == previous_col
                            && (*m).end[0].line == 0
                            && matchcol == (*m).end[0].col
                        {
                            if *first_text.add(matchcol as usize) == 0 {
                                skip_match = true;
                            } else {
                                matchcol += crate::grapheme::utfc_ptr2len(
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
                        if (*h.flags).do_count {
                            if nmatch > 1 {
                                matchcol = string_len(first_text) as i32;
                                nmatch = 1;
                                skip_match = true;
                            }
                            *p.substitutions += 1;
                            did_sub = true;
                            if !expression(sub) {
                                break 'replace;
                            }
                        }
                        if (*h.flags).do_ask && namespace <= 0 {
                            let mut typed = 0;
                            let saved_state = *n.state;
                            (*cursor(&*n.operations)).col = (*m).start[0].col;
                            if *field::<i32>(*r.window, 3, h) != 0 {
                                (h.cursor_bind)();
                            }
                            if core::ffi::CStr::from_ptr(*(*g.filename).cpoptions.cast())
                                .to_bytes()
                                .contains(&(id(h, 7) as u8))
                            {
                                *h.no_undo_sync += 1;
                            }
                            while (*h.flags).do_ask {
                                if *d.exmode {
                                    reovim_print_line_body(
                                        line,
                                        (*h.flags).do_number,
                                        (*h.flags).do_list,
                                        g.printing,
                                    );
                                    let mut sc = 0;
                                    let mut ec = 0;
                                    (h.vcol)(
                                        *r.window,
                                        cursor(&*n.operations),
                                        &mut sc,
                                        ptr::null_mut(),
                                        ptr::null_mut(),
                                    );
                                    (*cursor(&*n.operations)).col = ((*m).end[0].col - 1).max(0);
                                    (h.vcol)(
                                        *r.window,
                                        cursor(&*n.operations),
                                        ptr::null_mut(),
                                        ptr::null_mut(),
                                        &mut ec,
                                    );
                                    (*cursor(&*n.operations)).col = (*m).start[0].col;
                                    if (*h.flags).do_number || *field::<i32>(*r.window, 4, h) != 0 {
                                        let width = crate::screen::reovim_number_width(
                                            *r.window,
                                            crate::host_tables::screen(),
                                        ) + 1;
                                        sc += width;
                                        ec += width;
                                    }
                                    let prompt =
                                        reovim_xmallocz(ec as usize + 1, alloc).cast::<u8>();
                                    ptr::write_bytes(prompt, b' ', sc as usize);
                                    ptr::write_bytes(
                                        prompt.add(sc as usize),
                                        b'^',
                                        (ec - sc + 1) as usize,
                                    );
                                    let response = (h.command_prompt)(prompt);
                                    if !*(*crate::host_tables::ui()).extensions.add(4) {
                                        crate::message::msg_putchar(10);
                                    }
                                    reovim_xfree(prompt.cast(), alloc);
                                    typed = if response.is_null() {
                                        0
                                    } else {
                                        let c = *response as i32;
                                        reovim_xfree(response.cast(), alloc);
                                        c
                                    };
                                    if *n.normal_busy != 0 && typed == 0 {
                                        typed = b'q' as i32;
                                    }
                                } else {
                                    let mut original_line: *mut u8 = ptr::null_mut();
                                    let mut length_change = 0;
                                    let lazy = *h.lazy != 0;
                                    let fold = *field::<i32>(*r.window, 5, h);
                                    *field::<i32>(*r.window, 5, h) = 0;
                                    let disabled = *display.disabled;
                                    *display.disabled = 0;
                                    *h.lazy = 0;
                                    if !new_text.is_null() {
                                        original_line = reovim_xstrnsave(
                                            crate::storage::memline::reovim_ml_get(line, ml),
                                            crate::storage::memline::reovim_ml_length(line, ml)
                                                as usize,
                                            alloc,
                                        );
                                        let left = string_len(new_text);
                                        let right = first_text.add(copycol as usize);
                                        let replacement =
                                            reovim_xmalloc(left + string_len(right) + 1, alloc)
                                                .cast::<u8>();
                                        ptr::copy_nonoverlapping(new_text, replacement, left);
                                        ptr::copy_nonoverlapping(
                                            right,
                                            replacement.add(left),
                                            string_len(right) + 1,
                                        );
                                        length_change = string_len(replacement) as i32
                                            - string_len(original_line) as i32;
                                        (*cursor(&*n.operations)).col += length_change;
                                        crate::storage::memline::reovim_ml_replace_current(
                                            line,
                                            replacement,
                                            false,
                                            ml,
                                        );
                                    }
                                    *h.search_lines = (*m).end[0].line - (*m).start[0].line;
                                    *h.search_endcol = (*m).end[0].col + length_change;
                                    if *h.search_lines == 0 && *h.search_endcol == 0 {
                                        *h.search_endcol = 1;
                                    }
                                    *h.highlight = true;
                                    (display.topline)(*r.window);
                                    (*crate::host_tables::screen()).validate_cursor(*r.window);
                                    crate::screen::redraw_later(*r.window, id(h, 8));
                                    crate::screen::show_cursor_info_later(true);
                                    crate::screen::update_screen();
                                    crate::screen::redraw_later(*r.window, id(h, 8));
                                    *field::<i32>(*r.window, 5, h) = fold;
                                    let sub_bytes =
                                        core::slice::from_raw_parts(sub, string_len(sub));
                                    let mut prompt_buf = Vec::with_capacity(sub_bytes.len() + 72);
                                    prompt_buf.extend_from_slice(b"replace with ");
                                    prompt_buf.extend_from_slice(sub_bytes);
                                    prompt_buf.extend_from_slice(
                                        b"? (y)es/(n)o/(a)ll/(q)uit/(l)ast/scroll up(^E)/down(^Y)",
                                    );
                                    let io_dst =
                                        core::slice::from_raw_parts_mut((*g.filename).io, 1025);
                                    crate::message::copy_fixed_message(io_dst, &prompt_buf);
                                    let prompt = reovim_xstrdup((*g.filename).io, alloc);
                                    typed = (h.prompt)(prompt);
                                    *h.highlight = false;
                                    reovim_xfree(prompt.cast(), alloc);
                                    *n.did_out = false;
                                    (h.commandline)(true);
                                    *h.lazy = lazy as i32;
                                    *display.disabled = disabled;
                                    if !original_line.is_null() {
                                        crate::storage::memline::reovim_ml_replace_current(
                                            line,
                                            original_line,
                                            false,
                                            ml,
                                        );
                                    }
                                }
                                *h.need_wait = false;
                                match typed {
                                    113 | 27 | 3 => {
                                        quit = true;
                                        break;
                                    }
                                    110 | 121 => break,
                                    108 => {
                                        (*h.flags).do_all = false;
                                        line2 = line;
                                        break;
                                    }
                                    97 => {
                                        (*h.flags).do_ask = false;
                                        break;
                                    }
                                    5 => (h.scroll_up)(),
                                    25 => (h.scroll_down)(),
                                    _ => {}
                                }
                            }
                            *n.state = saved_state;
                            (n.mouse)();
                            if core::ffi::CStr::from_ptr(*(*g.filename).cpoptions.cast())
                                .to_bytes()
                                .contains(&(id(h, 7) as u8))
                            {
                                *h.no_undo_sync -= 1;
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
                        (*cursor(&*n.operations)).col = (*m).start[0].col;
                        if nmatch > lines(r) - first_line + 1 {
                            nmatch = lines(r) - first_line + 1;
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
                                h,
                            );
                            line += nmatch - 1;
                            break 'replace;
                        }
                        if namespace <= 0 || has_delimiter {
                            let line_start = line;
                            let saved_modifiable = *field::<i32>(*r.buffer, 2, h);
                            let saved_sandbox = *d.sandbox;
                            if (*h.flags).do_count {
                                *field::<i32>(*r.buffer, 2, h) = 0;
                                *d.sandbox += 1;
                            }
                            let saved_flags = ptr::read(h.flags);
                            *(*g.filename).textlock += 1;
                            let mut sublen = reovim_vim_regsub_multi(
                                m,
                                first_line - (*m).start[0].line,
                                sub,
                                first_text,
                                0,
                                4 | if crate::options::magic_isset() { 2 } else { 0 },
                                h.regex,
                            );
                            *(*g.filename).textlock -= 1;
                            ptr::write(h.flags, saved_flags);
                            if sublen == 0 || reovim_aborting(ex) || (*h.flags).do_count {
                                *field::<i32>(*r.buffer, 2, h) = saved_modifiable;
                                *d.sandbox = saved_sandbox;
                                break 'replace;
                            }
                            let rest = if nmatch == 1 {
                                first_text
                            } else {
                                matched_below += nmatch - 1;
                                crate::storage::memline::reovim_ml_get(first_line + nmatch - 1, ml)
                            };
                            let copy_len = (*m).start[0].col - copycol;
                            let new_end = reovim_sub_grow(
                                &mut new_text,
                                &mut new_capacity,
                                string_len(rest) as i32 - (*m).end[0].col + copy_len + sublen + 1,
                                h.substitution,
                            );
                            ptr::copy(first_text.add(copycol as usize), new_end, copy_len as usize);
                            let new_end = new_end.add(copy_len as usize);
                            if new_capacity - copy_len < sublen {
                                sublen = new_capacity - copy_len - 1;
                            }
                            let start_col = new_end.offset_from(new_text) as i32;
                            current.start.col = start_col;
                            *(*g.filename).textlock += 1;
                            reovim_vim_regsub_multi(
                                m,
                                first_line - (*m).start[0].line,
                                sub,
                                new_end,
                                sublen,
                                1 | 4 | if crate::options::magic_isset() { 2 } else { 0 },
                                h.regex,
                            );
                            *(*g.filename).textlock -= 1;
                            *p.substitutions += 1;
                            did_sub = true;
                            (*cursor(&*n.operations)).col = 0;
                            copycol = (*m).end[0].col;
                            adjust(
                                &mut first_line,
                                &mut first_text,
                                nmatch,
                                line2,
                                &mut again,
                                skip_match,
                                &mut copycol,
                                h,
                            );
                            let start = (*m).start[0];
                            let end = (*m).end[0];
                            let mut replaced_bytes = 0isize;
                            for i in 0..nmatch - 1 {
                                replaced_bytes += string_len(
                                    crate::storage::memline::reovim_ml_get(line_start + i, ml),
                                ) as isize
                                    + 1;
                            }
                            replaced_bytes += (end.col - start.col) as isize;
                            let before = line;
                            let change = crate::host_tables::storage_change();
                            let mut scan = new_end;
                            while *scan != 0 {
                                if *scan == b'\\' && *scan.add(1) != 0 {
                                    sublen -= 1;
                                    ptr::copy(scan.add(1), scan, string_len(scan.add(1)) + 1);
                                } else if *scan == 13 {
                                    if crate::storage::undo::reovim_undo_save_range(
                                        line,
                                        1,
                                        1,
                                        (*change).undo,
                                    ) == 1
                                    {
                                        *scan = 0;
                                        crate::storage::memline::reovim_ml_append_current(
                                            line - 1,
                                            new_text,
                                            scan.offset_from(new_text) as i32 + 1,
                                            0,
                                            ml,
                                        );
                                        (h.mark_adjust)(line + 1, id(h, 9), 1, 0, id(h, 10));
                                        if (*h.flags).do_ask {
                                            crate::storage::change::reovim_change_appended(
                                                *r.buffer,
                                                line - 1,
                                                1,
                                                change,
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
                                        (*cursor(&*n.operations)).line += 1;
                                        ptr::copy(
                                            scan.add(1),
                                            new_text,
                                            string_len(scan.add(1)) + 1,
                                        );
                                        scan = new_text;
                                        continue;
                                    }
                                } else {
                                    scan =
                                        scan.add(crate::grapheme::utfc_ptr2len(scan) as usize - 1);
                                }
                                scan = scan.add(1);
                            }
                            let end_col = string_len(new_text) as i32;
                            current.end.col = end_col;
                            current.end.row = line;
                            let matchcols =
                                end.col - if end.line == start.line { start.col } else { 0 };
                            let subcols = end_col - if line == line_start { start_col } else { 0 };
                            if !undo_saved {
                                crate::storage::undo::reovim_undo_save_cursor((*change).undo);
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
                        || *(*ex).interrupted
                        || quit
                        || line > line2
                        || !((*h.flags).do_all || again)
                        || (*first_text.add(matchcol as usize) == 0
                            && nmatch <= 1
                            && (h.multiline)((*m).prog) == 0);
                    nmatch = -1;
                    let flush = last
                        || matched_below > 0
                        || {
                            nmatch = reovim_vim_regexec_multi(
                                m,
                                *r.window,
                                *r.buffer,
                                first_line,
                                matchcol,
                                &mut time,
                                &mut timed_out,
                                h.regex,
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
                            let change = crate::host_tables::storage_change();
                            if crate::storage::undo::reovim_undo_save_range(
                                line,
                                1,
                                0,
                                (*change).undo,
                            ) != 1
                            {
                                break 'matches;
                            }
                            crate::storage::memline::reovim_ml_replace_current(
                                line, new_text, true, ml,
                            );
                            for change in &line_matches {
                                crate::extmark::native::extmark_splice(
                                    *r.buffer,
                                    change.before - 1,
                                    change.start_col,
                                    change.end.line - change.start.line,
                                    change.matchcols,
                                    change.matchbytes,
                                    change.after - change.before,
                                    change.subcols,
                                    change.subbytes,
                                    id(h, 11),
                                );
                            }
                            line_matches.clear();
                            if matched_below > 0 {
                                line += 1;
                                if crate::storage::undo::reovim_undo_save_range(
                                    line,
                                    matched_below,
                                    2,
                                    (*change).undo,
                                ) != 1
                                {
                                    break 'matches;
                                }
                                for _ in 0..matched_below {
                                    crate::storage::memline::reovim_ml_delete_current(line, 0, ml);
                                }
                                (h.mark_adjust)(
                                    line,
                                    line + matched_below - 1,
                                    id(h, 9),
                                    -matched_below,
                                    id(h, 10),
                                );
                                if (*h.flags).do_ask {
                                    crate::storage::change::reovim_change_deleted(
                                        *r.buffer,
                                        line,
                                        matched_below,
                                        change,
                                    );
                                }
                                line -= 1;
                                line2 -= matched_below;
                                matched_below = 0;
                            }
                            if (*h.flags).do_ask {
                                crate::storage::change::views::reovim_change_bytes(
                                    line,
                                    0,
                                    crate::host_tables::storage_view(),
                                );
                            } else {
                                if first_changed == 0 {
                                    first_changed = line;
                                }
                                last_changed = line + 1;
                            }
                            first_line = line;
                            reovim_xfree(first_text.cast(), alloc);
                            first_text = new_text;
                            new_text = ptr::null_mut();
                            matchcol = string_len(first_text) as i32 - matchcol;
                            previous_col = string_len(first_text) as i32 - previous_col;
                            copycol = 0;
                        }
                        if nmatch == -1 && !last {
                            nmatch = reovim_vim_regexec_multi(
                                m,
                                *r.window,
                                *r.buffer,
                                first_line,
                                matchcol,
                                &mut time,
                                &mut timed_out,
                                h.regex,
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
                    crate::input::os::line_breakcheck();
                }
                if did_sub {
                    *p.sub_lines += 1;
                }
                reovim_xfree(new_text.cast(), alloc);
                reovim_xfree(first_text.cast(), alloc);
                first_text = ptr::null_mut();
            }
            crate::input::os::line_breakcheck();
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
        *field::<isize>(*r.buffer, 8, h) = 0;
        if first_changed != 0 {
            let delta = lines(r) - old_count;
            crate::storage::change::views::changed_lines(
                *r.buffer,
                first_changed,
                0,
                last_changed - delta,
                delta,
                false,
            );
            let added = (last_changed - first_changed) as i64;
            crate::storage::updates::buf_updates_send_changes(
                *r.buffer,
                first_changed,
                added,
                added - delta as i64,
            );
        }
        reovim_xfree(first_text.cast(), alloc);
        if (*h.flags).do_count {
            *cursor(&*n.operations) = old_cursor;
        }
        let msg_host = (*crate::host_tables::ui()).messages;
        if *p.substitutions > start_substitutions {
            if (*d.modifiers).flags & id(h, 12) == 0 {
                let start = field::<crate::value::mbyte::Position>(*r.buffer, 6, h);
                let end = field::<crate::value::mbyte::Position>(*r.buffer, 7, h);
                (*start).line = (*e).line1;
                (*end).line = line2;
                (*start).col = 0;
                (*end).col = 0;
            }
            if *p.busy == 0 {
                if !(*h.flags).do_ask {
                    if endcolumn {
                        (h.advance)(*r.window, id(h, 5));
                    } else {
                        ((*n.operations).begin)(id(h, 13));
                    }
                }
                if namespace <= 0
                    && !reovim_sub_message((*h.flags).do_count, g.printing)
                    && (*h.flags).do_ask
                    && *h.command_height > 0
                {
                    crate::message::reovim_msg(c"".as_ptr().cast(), 0, msg_host);
                }
            } else {
                *p.need_begin = 1;
            }
            if (*h.flags).do_print {
                reovim_print_line(
                    (*cursor(&*n.operations)).line,
                    (*h.flags).do_number,
                    (*h.flags).do_list,
                    true,
                    g.printing,
                );
            }
        } else if *p.busy == 0 {
            if *(*ex).interrupted {
                sub_error(7, ptr::null(), 0);
            } else if got_match {
                if *h.command_height > 0 && !*(*crate::host_tables::ui()).extensions.add(4) {
                    crate::message::reovim_msg(c"".as_ptr().cast(), 0, msg_host);
                }
            } else if (*h.flags).do_error {
                sub_error(8, (h.search_pattern)(), 0);
            }
        }
        if (*h.flags).do_ask && (h.has_folds)(*r.window) {
            (h.changed_window)(*r.window);
        }
        (h.free_regex)((*m).prog);
        reovim_xfree(sub.cast(), alloc);
        (*h.flags).do_all = saved_all;
        (*h.flags).do_ask = saved_ask;
        let mut result = 0;
        if namespace > 0 && !reovim_aborting(ex) {
            if quit
                || crate::profile::reovim_profile_passed_limit(
                    time,
                    crate::os_time::reovim_os_hrtime,
                )
            {
                (h.disable_preview)();
            } else if **(*h.preview).inccommand != 0 && !pat.is_null() {
                if *h.preview_highlight == 0 {
                    *h.preview_highlight = crate::highlight_group::reovim_syn_check_group(
                        c"Substitute".as_ptr().cast(),
                        10,
                        crate::host_tables::highlight_group(),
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
                    *h.preview_highlight,
                    namespace,
                    preview_number,
                    h.preview,
                );
            }
        }
        result
    }
}

crate::foundations::layout!(
    reovim_substitute_controller_host_layout,
    SubstituteHost {
        global,
        normal,
        display,
        substitution,
        preview,
        regex,
        offsets,
        ids,
        flags,
        preview_highlight,
        no_undo_sync,
        lazy,
        search_lines,
        search_endcol,
        highlight,
        command_height,
        command_window_height,
        need_wait,
        multiline,
        free_regex,
        cursor_bind,
        vcol,
        command_prompt,
        prompt,
        commandline,
        scroll_up,
        scroll_down,
        mark_adjust,
        advance,
        has_folds,
        changed_window,
        disable_preview,
        search_pattern
    }
);
