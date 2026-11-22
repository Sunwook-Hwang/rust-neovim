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
    pub clock: unsafe extern "C" fn() -> u64,
    pub magic: unsafe extern "C" fn() -> bool,
    pub skip_regexp: unsafe extern "C" fn(*mut u8, i32, i32, *mut *mut u8) -> *mut u8,
    pub error: unsafe extern "C-unwind" fn(i32, *const u8, i32),
    pub multiline: unsafe extern "C" fn(*const Prog) -> i32,
    pub free_regex: unsafe extern "C" fn(*mut Prog),
    pub passed_limit: unsafe extern "C" fn(u64) -> bool,
    pub cursor_bind: unsafe extern "C" fn(),
    pub vcol: unsafe extern "C" fn(
        *mut c_void,
        *mut crate::value::mbyte::Position,
        *mut i32,
        *mut i32,
        *mut i32,
    ),
    pub command_prompt: unsafe extern "C-unwind" fn(*mut u8) -> *mut u8,
    pub messages_ui: unsafe extern "C" fn() -> bool,
    pub putchar: unsafe extern "C" fn(i32),
    pub replace: unsafe extern "C" fn(i32, *mut u8, bool) -> i32,
    pub validate: unsafe extern "C" fn(*mut c_void),
    pub redraw: unsafe extern "C" fn(*mut c_void, i32),
    pub show_cursor: unsafe extern "C" fn(bool),
    pub update_screen: unsafe extern "C-unwind" fn() -> i32,
    pub format_prompt: unsafe extern "C" fn(*const u8),
    pub prompt: unsafe extern "C-unwind" fn(*mut u8) -> i32,
    pub commandline: unsafe extern "C" fn(bool),
    pub scroll_up: unsafe extern "C" fn(),
    pub scroll_down: unsafe extern "C" fn(),
    pub undo_insert: unsafe extern "C" fn(i32) -> i32,
    pub mark_adjust: unsafe extern "C" fn(i32, i32, i32, i32, i32),
    pub appended: unsafe extern "C" fn(i32, i32),
    pub undo_cursor: unsafe extern "C" fn() -> i32,
    pub undo_sub: unsafe extern "C" fn(i32) -> i32,
    pub splice: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, isize, i32, i32, isize, i32),
    pub undo_delete: unsafe extern "C" fn(i32, i32) -> i32,
    pub deleted: unsafe extern "C" fn(i32, i32),
    pub changed_bytes: unsafe extern "C" fn(i32, i32),
    pub updates: unsafe extern "C" fn(*mut c_void, i32, i64, i64),
    pub advance: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub has_folds: unsafe extern "C" fn(*mut c_void) -> bool,
    pub changed_window: unsafe extern "C" fn(*mut c_void),
    pub disable_preview: unsafe extern "C" fn(),
    pub highlight_group: unsafe extern "C" fn() -> i32,
    pub search_pattern: unsafe extern "C" fn() -> *mut u8,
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
            *first_line += nmatch - 1;
            reovim_xfree((*first_text).cast(), alloc);
            *first_text = reovim_xstrnsave(
                (p.line)(*first_line),
                (p.line_length)(*first_line) as usize,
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
                    (h.error)(0, ptr::null(), 0);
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
                command = (h.skip_regexp)(command, delimiter, (h.magic)() as i32, &mut (*e).arg);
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
                        timestamp: (h.clock)() as i64,
                        additional_data: ptr::null_mut(),
                    },
                    h.substitution,
                );
            }
        } else if (*e).skip == 0 {
            if (*s.replacement).sub.is_null() {
                (h.error)(1, ptr::null(), 0);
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
                (h.error)(2, ptr::null(), 0);
                reovim_xfree(sub.cast(), alloc);
                return 0;
            } else if count == i32::MAX {
                (h.error)(3, count_start, command.offset_from(count_start) as i32);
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
                (h.error)(4, command, 0);
                reovim_xfree(sub.cast(), alloc);
                return 0;
            }
        }
        if (*e).skip != 0 {
            reovim_xfree(sub.cast(), alloc);
            return 0;
        }
        if !(*h.flags).do_count && !(d.modifiable)(*r.buffer) {
            (h.error)(5, ptr::null(), 0);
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
                (h.error)(6, ptr::null(), 0);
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
            let replacement = reovim_regtilde(sub, (h.magic)() as i32, namespace > 0, h.regex);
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
                    if first_text.is_null() {
                        first_text = reovim_xstrnsave(
                            (p.line)(first_line),
                            (p.line_length)(first_line) as usize,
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
                                matchcol += (s.character_length)(first_text.add(matchcol as usize));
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
                                        let width = (p.number_width)(*r.window) + 1;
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
                                    if !(h.messages_ui)() {
                                        (h.putchar)(10);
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
                                            (p.line)(line),
                                            (p.line_length)(line) as usize,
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
                                        (h.replace)(line, replacement, false);
                                    }
                                    *h.search_lines = (*m).end[0].line - (*m).start[0].line;
                                    *h.search_endcol = (*m).end[0].col + length_change;
                                    if *h.search_lines == 0 && *h.search_endcol == 0 {
                                        *h.search_endcol = 1;
                                    }
                                    *h.highlight = true;
                                    (display.topline)(*r.window);
                                    (h.validate)(*r.window);
                                    (h.redraw)(*r.window, id(h, 8));
                                    (h.show_cursor)(true);
                                    (h.update_screen)();
                                    (h.redraw)(*r.window, id(h, 8));
                                    *field::<i32>(*r.window, 5, h) = fold;
                                    (h.format_prompt)(sub);
                                    let prompt = reovim_xstrdup((*g.filename).io, alloc);
                                    typed = (h.prompt)(prompt);
                                    *h.highlight = false;
                                    reovim_xfree(prompt.cast(), alloc);
                                    *n.did_out = false;
                                    (h.commandline)(true);
                                    *h.lazy = lazy as i32;
                                    *display.disabled = disabled;
                                    if !original_line.is_null() {
                                        (h.replace)(line, original_line, false);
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
                                4 | if (h.magic)() { 2 } else { 0 },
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
                                (p.line)(first_line + nmatch - 1)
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
                                1 | 4 | if (h.magic)() { 2 } else { 0 },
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
                                replaced_bytes += string_len((p.line)(line_start + i)) as isize + 1;
                            }
                            replaced_bytes += (end.col - start.col) as isize;
                            let before = line;
                            let mut scan = new_end;
                            while *scan != 0 {
                                if *scan == b'\\' && *scan.add(1) != 0 {
                                    sublen -= 1;
                                    ptr::copy(scan.add(1), scan, string_len(scan.add(1)) + 1);
                                } else if *scan == 13 {
                                    if (h.undo_insert)(line) == 1 {
                                        *scan = 0;
                                        (p.append)(
                                            line - 1,
                                            new_text,
                                            scan.offset_from(new_text) as i32 + 1,
                                            false,
                                        );
                                        (h.mark_adjust)(line + 1, id(h, 9), 1, 0, id(h, 10));
                                        if (*h.flags).do_ask {
                                            (h.appended)(line - 1, 1);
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
                                    scan = scan.add((s.character_length)(scan) as usize - 1);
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
                                (h.undo_cursor)();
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
                            if (h.undo_sub)(line) != 1 {
                                break 'matches;
                            }
                            (h.replace)(line, new_text, true);
                            for change in &line_matches {
                                (h.splice)(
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
                                if (h.undo_delete)(line, matched_below) != 1 {
                                    break 'matches;
                                }
                                for _ in 0..matched_below {
                                    (p.delete_line)(line);
                                }
                                (h.mark_adjust)(
                                    line,
                                    line + matched_below - 1,
                                    id(h, 9),
                                    -matched_below,
                                    id(h, 10),
                                );
                                if (*h.flags).do_ask {
                                    (h.deleted)(line, matched_below);
                                }
                                line -= 1;
                                line2 -= matched_below;
                                matched_below = 0;
                            }
                            if (*h.flags).do_ask {
                                (h.changed_bytes)(line, 0);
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
                    (g.breakcheck)();
                }
                if did_sub {
                    *p.sub_lines += 1;
                }
                reovim_xfree(new_text.cast(), alloc);
                reovim_xfree(first_text.cast(), alloc);
                first_text = ptr::null_mut();
            }
            (g.breakcheck)();
            if timed_out != 0 || (h.passed_limit)(time) {
                quit = true;
            }
            line += 1;
        }
        *field::<isize>(*r.buffer, 8, h) = 0;
        if first_changed != 0 {
            let delta = lines(r) - old_count;
            (p.changed_lines)(
                *r.buffer,
                first_changed,
                0,
                last_changed - delta,
                delta,
                false,
            );
            let added = (last_changed - first_changed) as i64;
            (h.updates)(*r.buffer, first_changed, added, added - delta as i64);
        }
        reovim_xfree(first_text.cast(), alloc);
        if (*h.flags).do_count {
            *cursor(&*n.operations) = old_cursor;
        }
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
                    (p.message)(c"".as_ptr().cast(), 0);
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
                (h.error)(7, ptr::null(), 0);
            } else if got_match {
                if *h.command_height > 0 && !(h.messages_ui)() {
                    (p.message)(c"".as_ptr().cast(), 0);
                }
            } else if (*h.flags).do_error {
                (h.error)(8, (h.search_pattern)(), 0);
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
            if quit || (h.passed_limit)(time) {
                (h.disable_preview)();
            } else if **(*h.preview).inccommand != 0 && !pat.is_null() {
                if *h.preview_highlight == 0 {
                    *h.preview_highlight = (h.highlight_group)();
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
        clock,
        magic,
        skip_regexp,
        error,
        multiline,
        free_regex,
        passed_limit,
        cursor_bind,
        vcol,
        command_prompt,
        messages_ui,
        putchar,
        replace,
        validate,
        redraw,
        show_cursor,
        update_screen,
        format_prompt,
        prompt,
        commandline,
        scroll_up,
        scroll_down,
        undo_insert,
        mark_adjust,
        appended,
        undo_cursor,
        undo_sub,
        splice,
        undo_delete,
        deleted,
        changed_bytes,
        updates,
        advance,
        has_folds,
        changed_window,
        disable_preview,
        highlight_group,
        search_pattern
    }
);
