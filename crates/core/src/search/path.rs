//! Include traversal keeps active and visited files in separate Rust collections.
use super::*;
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use reovim_base::typed_refs::{BufferTag, FieldOffset, LiveWindow, buf, win};
use std::collections::VecDeque;
/// `IOSIZE`.
pub(crate) const IO_SIZE: usize = 1025;
/// `LSIZE`.
pub(crate) const LINE_SIZE: usize = 512;

struct PathFile {
    file: Option<super::PathReader>,
    name: *mut u8,
    line: i32,
    matched: bool,
}
#[inline]
fn curbuf_ptr_field(field: FieldOffset<BufferTag, *mut u8>) -> *mut u8 {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.read(field))
}
#[inline]
fn curwin_cursor_line() -> i32 {
    crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::CURSOR).line)
}
#[inline]
fn set_curwin_cursor_line(line: i32) {
    if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
        let mut pos = w.read(win::CURSOR);
        pos.line = line;
        w.write(win::CURSOR, pos);
    }
}
#[inline]
fn set_curwin_cursor_col_and_want(col: i32) {
    if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
        let mut pos = w.read(win::CURSOR);
        pos.col = col;
        w.write(win::CURSOR, pos);
        w.write(win::SET_CURSWANT, 1);
    }
}
/// Pure Safe Rust trailing `\r`/`\n` stripper for NUL-terminated line buffers.
fn strip_trailing_crlf(buf: &mut [u8]) {
    let mut n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if n > 0 && buf[n - 1] == b'\n' {
        n -= 1;
        buf[n] = 0;
    }
    if n > 0 && buf[n - 1] == b'\r' {
        buf[n - 1] = 0;
    }
}
const fn empty_match() -> Match {
    Match {
        prog: ptr::null_mut(),
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

fn path_match(m: &mut Match, line: &core::ffi::CStr, col: i32) -> bool {
    if m.prog.is_null() {
        return false;
    }
    // SAFETY: `m.prog` is a non-null compiled regex program and `line` is NUL-terminated.
    unsafe { reovim_vim_regexec_string(m, line.as_ptr().cast_mut().cast(), col, false) }
}
/// Pure Safe Rust builder for NUL-terminated path-search regex patterns, optionally
/// wrapped in `\<...\>` word boundaries and stopping at the first embedded NUL.
fn build_path_pattern(bytes: &[u8], whole: bool) -> Vec<u8> {
    let prefix = bytes.split(|&b| b == 0).next().unwrap_or(&[]);
    let mut out = Vec::with_capacity(prefix.len() + if whole { 5 } else { 1 });
    if whole {
        out.extend_from_slice(b"\\<");
    }
    out.extend_from_slice(prefix);
    if whole {
        out.extend_from_slice(b"\\>");
    }
    out.push(0);
    out
}

/// # Safety
/// Host offsets and services refer to the pinned editor, and pattern has len accessible bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_find_pattern_in_path(
    pattern: *mut u8,
    mut direction: i32,
    len: usize,
    whole: bool,
    skip_comments: bool,
    kind: i32,
    mut count: i32,
    action: i32,
    start_line: i32,
    mut end_line: i32,
    force: bool,
    silent: bool,
) {
    // SAFETY: Caller upholds the `# Safety` contract for editor state and `pattern[..len]`.
    unsafe {
        // The word to complete may be empty: the pointer is null then, and it never ends in a NUL.
        let pattern: &[u8] = if len == 0 || pattern.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(pattern, len)
        };
        let mut file_line_buf = vec![0u8; LINE_SIZE];
        let mut matched = empty_match();
        let mut include = empty_match();
        let mut define = empty_match();
        'compile: {
            if kind != 3
                && kind != 2
                && !crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
            {
                let mut pat = build_path_pattern(pattern, whole);
                matched.ic = ignorecase_opt(
                    core::ffi::CStr::from_bytes_until_nul(&pat).unwrap_or(c""),
                    i32::from(reovim_base::option_values::IGNORECASE.get()),
                    i32::from(reovim_base::option_values::SMARTCASE.get()),
                ) != 0;
                matched.prog = reovim_vim_regcomp(pat.as_mut_ptr(), i32::from(super::magic_set()));
                if matched.prog.is_null() {
                    break 'compile;
                }
            }
            let mut inc = curbuf_ptr_field(buf::INCLUDE);
            let include_option = reovim_base::option_values::INCLUDE.read();
            if *inc == 0 {
                inc = include_option.as_ptr().cast_mut().cast();
            }
            if *inc != 0 {
                include.prog = reovim_vim_regcomp(inc, i32::from(super::magic_set()));
                if include.prog.is_null() {
                    break 'compile;
                }
            }
            let mut def = curbuf_ptr_field(buf::DEFINE);
            let define_option = reovim_base::option_values::DEFINE.read();
            if *def == 0 {
                def = define_option.as_ptr().cast_mut().cast();
            }
            if kind == 2 && *def != 0 {
                define.prog = reovim_vim_regcomp(def, i32::from(super::magic_set()));
                if define.prog.is_null() {
                    break 'compile;
                }
            }
            // The option does not change during this traversal. Cache its extraction mode.
            let inc_bytes = core::ffi::CStr::from_ptr(inc.cast()).to_bytes();
            let use_match = inc_bytes.windows(3).any(|w| w == b"\\zs");
            let mut active: Vec<PathFile> = Vec::new();
            let mut visited: VecDeque<PathFile> = VecDeque::new();
            let mut current_name = curbuf_ptr_field(buf::FNAME);
            let mut previous_name = ptr::null_mut();
            let mut displayed_depth = -1i32;
            let mut match_count = 1;
            let mut shown = false;
            let mut found = false;
            let mut already = ptr::null_mut::<u8>();
            let preview = reovim_base::editor_globals::g_do_tagpreview();
            let mut saved_window = ptr::null_mut();
            let cur_lines =
                crate::value::window::host::curbuf_live().map_or(0, |b| b.read(buf::LINES));
            end_line = end_line.min(cur_lines);
            let mut line_number = start_line.min(end_line);
            let mut line =
                super::state::reovim_search_copy_line(line_number, file_line_buf.as_mut_ptr());
            'lines: loop {
                if path_match(&mut include, core::ffi::CStr::from_ptr(line.cast()), 0) {
                    let parent = if current_name == curbuf_ptr_field(buf::FNAME) {
                        curbuf_ptr_field(buf::FULL_NAME)
                    } else {
                        current_name
                    };
                    let from = if use_match {
                        include.start[0]
                    } else {
                        include.end[0]
                    };
                    let mut new_name = super::retired::reovim_path_resolve(
                        core::ffi::CStr::from_ptr(from.cast()),
                        include.end[0].offset_from(include.start[0]) as usize,
                        use_match,
                        (!parent.is_null()).then(|| core::ffi::CStr::from_ptr(parent.cast())),
                    );
                    let mut seen = false;
                    if !new_name.is_null() {
                        for file in active.iter().chain(visited.iter()) {
                            if (crate::paths::retired::entry_path_full_compare(
                                new_name, file.name, true, true,
                            ) & super::retired::EQUAL_FILES)
                                != 0
                            {
                                if kind != 3 && action == 4 && file.matched {
                                    super::message_char(10);
                                    if !reovim_base::editor_globals::got_int() {
                                        super::retired::emit_path_ui(
                                            super::retired::PathUiEvent::HomeReplace(
                                                core::ffi::CStr::from_ptr(new_name.cast()),
                                            ),
                                        );
                                        super::retired::emit_path_ui(
                                            super::retired::PathUiEvent::PreviouslyListedNote,
                                        );
                                        previous_name = ptr::null_mut();
                                    }
                                }
                                crate::allocation::xfree(new_name.cast());
                                new_name = ptr::null_mut();
                                seen = true;
                                break;
                            }
                        }
                    }
                    if kind == 3 && (action == 4 || (new_name.is_null() && !seen)) {
                        if shown {
                            super::message_char(10);
                        } else {
                            super::goto_cmdline(true);
                            super::retired::emit_path_ui(
                                super::retired::PathUiEvent::IncludedFilesHeader,
                            );
                            if action != 4 {
                                super::retired::emit_path_ui(
                                    super::retired::PathUiEvent::NotFoundInHeader,
                                );
                            }
                            super::retired::emit_path_ui(super::retired::PathUiEvent::InPathHeader);
                        }
                        shown = true;
                        while displayed_depth < (active.len() as i32 - 1)
                            && !reovim_base::editor_globals::got_int()
                        {
                            displayed_depth += 1;
                            for _ in 0..displayed_depth {
                                super::retired::emit_path_ui(super::retired::PathUiEvent::Indent);
                            }
                            super::retired::emit_path_ui(super::retired::PathUiEvent::HomeReplace(
                                core::ffi::CStr::from_ptr(
                                    active[displayed_depth as usize].name.cast(),
                                ),
                            ));
                            super::retired::emit_path_ui(super::retired::PathUiEvent::ArrowNewline);
                        }
                        if !reovim_base::editor_globals::got_int() {
                            for _ in 0..=displayed_depth {
                                super::retired::emit_path_ui(super::retired::PathUiEvent::Indent);
                            }
                            if !new_name.is_null() {
                                super::retired::emit_path_ui(
                                    super::retired::PathUiEvent::OutTrans(
                                        core::ffi::CStr::from_ptr(new_name.cast()),
                                    ),
                                );
                            } else {
                                let mut p = from;
                                let mut n = if use_match {
                                    include.end[0].offset_from(p) as usize
                                } else {
                                    while *p != 0
                                        && !crate::regex::reovim_regex_is_file(i32::from(*p))
                                    {
                                        p = p.add(1);
                                    }
                                    let mut n = 0;
                                    while crate::regex::reovim_regex_is_file(i32::from(*p.add(n))) {
                                        n += 1;
                                    }
                                    n
                                };
                                if n == 0 {
                                    p = include.end[0];
                                    n = core::ffi::CStr::from_ptr(p.cast()).to_bytes().len();
                                } else if p > line {
                                    if matches!(*p.sub(1), b'"' | b'<') {
                                        p = p.sub(1);
                                        n += 1;
                                    }
                                    if matches!(*p.add(n), b'"' | b'>') {
                                        n += 1;
                                    }
                                }
                                let saved = *p.add(n);
                                *p.add(n) = 0;
                                super::retired::emit_path_ui(
                                    super::retired::PathUiEvent::OutTrans(
                                        core::ffi::CStr::from_ptr(p.cast()),
                                    ),
                                );
                                *p.add(n) = saved;
                            }
                            if new_name.is_null() && action == 4 {
                                super::retired::emit_path_ui(if seen {
                                    super::retired::PathUiEvent::AlreadyListed
                                } else {
                                    super::retired::PathUiEvent::NotFound
                                });
                            }
                        }
                    }
                    if !new_name.is_null() {
                        if let Some(file) =
                            super::PathReader::open(core::ffi::CStr::from_ptr(new_name.cast()))
                        {
                            active.push(PathFile {
                                file: Some(file),
                                name: new_name,
                                line: 0,
                                matched: false,
                            });
                            current_name = new_name;
                            if action == 5 && !super::short_message(b'C') && !silent {
                                super::retired::emit_path_ui(
                                    super::retired::PathUiEvent::ScanningFile(
                                        core::ffi::CStr::from_ptr(new_name.cast()),
                                    ),
                                );
                            } else if reovim_base::option_values::VERBOSE.get() >= 5 {
                                super::retired::emit_path_ui(
                                    super::retired::PathUiEvent::SearchingVerbose(
                                        core::ffi::CStr::from_ptr(new_name.cast()),
                                    ),
                                );
                            }
                        } else {
                            crate::allocation::xfree(new_name.cast());
                        }
                    }
                } else {
                    let mut p = line;
                    loop {
                        let mut defined = false;
                        if path_match(&mut define, core::ffi::CStr::from_ptr(line.cast()), 0) {
                            p = define.end[0];
                            while *p != 0
                                && !crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc(
                                    i32::from(*p),
                                )
                            {
                                p = p.add(1);
                            }
                            defined = true;
                        }
                        let mut start = ptr::null_mut();
                        let mut hit = false;
                        if define.prog.is_null() || defined {
                            if defined
                                || crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
                            {
                                start = reovim_base::text::reovim_text_skipwhite(p);
                                hit = super::compare_prefix(
                                    reovim_base::option_values::IGNORECASE.get(),
                                    core::ffi::CStr::from_ptr(start.cast()).to_bytes(),
                                    pattern,
                                    len,
                                ) == 0;
                                if hit
                                    && defined
                                    && whole
                                    && crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc(
                                        i32::from(*start.add(len)),
                                    )
                                {
                                    hit = false;
                                }
                            } else if path_match(
                                &mut matched,
                                core::ffi::CStr::from_ptr(line.cast()),
                                p.offset_from(line) as i32,
                            ) {
                                hit = true;
                                start = matched.start[0];
                                if skip_comments {
                                    if (*line != b'#'
                                        || super::compare_prefix(
                                            false,
                                            core::ffi::CStr::from_ptr(
                                                reovim_base::text::reovim_text_skipwhite(
                                                    line.add(1),
                                                )
                                                .cast(),
                                            )
                                            .to_bytes(),
                                            b"define",
                                            6,
                                        ) != 0)
                                        && crate::storage::change::retired::get_leader_len(
                                            line,
                                            ptr::null_mut(),
                                            false,
                                            true,
                                        ) != 0
                                    {
                                        hit = false;
                                    }
                                    p = reovim_base::text::reovim_text_skipwhite(line);
                                    if hit || (*p == b'/' && *p.add(1) == b'*') || *p == b'*' {
                                        p = line;
                                        while *p != 0 && p < start {
                                            if hit && *p == b'/' && matches!(*p.add(1), b'*' | b'/')
                                            {
                                                hit = false;
                                                if *p.add(1) == b'/' {
                                                    break;
                                                }
                                                p = p.add(1);
                                            } else if !hit && *p == b'*' && *p.add(1) == b'/' {
                                                hit = true;
                                                p = p.add(1);
                                            }
                                            p = p.add(1);
                                        }
                                    }
                                }
                            }
                        }
                        if !hit {
                            break;
                        }
                        if action == 5 {
                            if active.is_empty() && line_number == curwin_cursor_line() {
                                break 'lines;
                            }
                            found = true;
                            let mut aux = start;
                            p = start;
                            'completion: {
                                let compl_len =
                                    crate::upcalls_l5_input::reovim_upcall_l5i_compl_len();
                                if crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_adding()
                                    && core::ffi::CStr::from_ptr(p.cast()).to_bytes().len()
                                        >= compl_len as usize
                                {
                                    p = p.add(compl_len as usize);
                                    if crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc(
                                        crate::utf8::reovim_utf_ptr2char(p),
                                    ) {
                                        break 'completion;
                                    }
                                    p = p.add(crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(core::ffi::CStr::from_ptr(p.cast()).to_bytes()));
                                }
                                p = p.add(
                                    crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(
                                        core::ffi::CStr::from_ptr(p.cast()).to_bytes(),
                                    ),
                                );
                                let mut n = p.offset_from(aux) as usize;
                                let mut continuation = false;
                                if crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_adding()
                                    && n == compl_len as usize
                                {
                                    ptr::copy_nonoverlapping(aux, retired::io_buffer(), n);
                                    if active.is_empty() {
                                        if line_number >= end_line {
                                            break 'completion;
                                        }
                                        line_number += 1;
                                        line = super::state::reovim_search_copy_line(
                                            line_number,
                                            file_line_buf.as_mut_ptr(),
                                        );
                                    } else {
                                        if active
                                            .last_mut()
                                            .and_then(|f| f.file.as_mut())
                                            .is_none_or(|reader| {
                                                reader.read_line(&mut file_line_buf)
                                            })
                                        {
                                            break 'completion;
                                        }
                                        line = file_line_buf.as_mut_ptr();
                                    }
                                    aux = reovim_base::text::reovim_text_skipwhite(line);
                                    already = aux;
                                    p = aux.add(crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(core::ffi::CStr::from_ptr(aux.cast()).to_bytes()));
                                    p = p.add(crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(core::ffi::CStr::from_ptr(p.cast()).to_bytes()));
                                    if p > aux {
                                        if *aux != b')' && *retired::io_buffer().add(n - 1) != b'\t'
                                        {
                                            if *retired::io_buffer().add(n - 1) != b' ' {
                                                *retired::io_buffer().add(n) = b' ';
                                                n += 1;
                                            }
                                            if reovim_base::option_values::JOINSPACES.get()
                                                && matches!(
                                                    *retired::io_buffer().add(n - 2),
                                                    b'.' | b'?' | b'!'
                                                )
                                            {
                                                *retired::io_buffer().add(n) = b' ';
                                                n += 1;
                                            }
                                        }
                                        if p.offset_from(aux) as usize >= IO_SIZE - n {
                                            p = aux.add(IO_SIZE - n - 1);
                                        }
                                        let extra = p.offset_from(aux) as usize;
                                        ptr::copy_nonoverlapping(
                                            aux,
                                            retired::io_buffer().add(n),
                                            extra,
                                        );
                                        n += extra;
                                        continuation = true;
                                    }
                                    *retired::io_buffer().add(n) = 0;
                                    aux = retired::io_buffer();
                                    if n == compl_len as usize {
                                        break 'completion;
                                    }
                                }
                                let filename = (current_name != curbuf_ptr_field(buf::FNAME)
                                    && !current_name.is_null())
                                .then(|| core::ffi::CStr::from_ptr(current_name.cast()).to_bytes());
                                let result =
                                    crate::upcalls_l5_input::reovim_upcall_l5i_compl_add_infercase(
                                        core::slice::from_raw_parts(aux, n),
                                        reovim_base::option_values::IGNORECASE.get(),
                                        filename,
                                        direction,
                                        continuation,
                                        0,
                                    );
                                if result == 1 {
                                    direction = 1;
                                } else if result == 0 {
                                    break 'lines;
                                }
                            }
                        } else if action == 4 {
                            found = true;
                            if !shown {
                                super::goto_cmdline(true);
                            }
                            if current_name != previous_name {
                                if shown {
                                    super::message_char(10);
                                }
                                if !reovim_base::editor_globals::got_int()
                                    && !current_name.is_null()
                                {
                                    super::retired::emit_path_ui(
                                        super::retired::PathUiEvent::HomeReplace(
                                            core::ffi::CStr::from_ptr(current_name.cast()),
                                        ),
                                    );
                                }
                                previous_name = current_name;
                            }
                            shown = true;
                            if !reovim_base::editor_globals::got_int() {
                                let (file, lnum) = if let Some(last) = active.last_mut() {
                                    (last.file.as_mut(), &mut last.line)
                                } else {
                                    (None, &mut line_number)
                                };
                                show_pat_in_path(
                                    &mut file_line_buf,
                                    kind,
                                    true,
                                    action,
                                    file,
                                    lnum,
                                    match_count,
                                );
                                line = file_line_buf.as_mut_ptr();
                                match_count += 1;
                            }
                            for file in &mut active {
                                file.matched = true;
                            }
                        } else {
                            count -= 1;
                            if count <= 0 {
                                found = true;
                                if active.is_empty()
                                    && line_number == curwin_cursor_line()
                                    && preview == 0
                                {
                                    super::retired::emit_path_ui(
                                        super::retired::PathUiEvent::ErrMatchOnCurrentLine,
                                    );
                                } else if action == 1 {
                                    let (file, lnum) = if let Some(last) = active.last_mut() {
                                        (last.file.as_mut(), &mut last.line)
                                    } else {
                                        (None, &mut line_number)
                                    };
                                    show_pat_in_path(
                                        &mut file_line_buf,
                                        kind,
                                        shown,
                                        action,
                                        file,
                                        lnum,
                                        1,
                                    );
                                    line = file_line_buf.as_mut_ptr();
                                    shown = true;
                                } else {
                                    if preview != 0 {
                                        saved_window = super::curwin_ptr();
                                        super::retired::prepare_path_window(
                                            super::retired::PathPrepareAction::TagPreview,
                                        );
                                    }
                                    if action == 3 {
                                        if !split_window() {
                                            break 'lines;
                                        }
                                        super::retired::prepare_path_window(
                                            super::retired::PathPrepareAction::ClearScrollCursorBind,
                                        );
                                    }
                                    if active.is_empty() {
                                        if preview != 0 {
                                            if !valid_window(saved_window) {
                                                break 'lines;
                                            }
                                            let Some(number) = LiveWindow::from_raw(saved_window)
                                                .and_then(LiveWindow::buffer)
                                                .map(|b| b.number())
                                            else {
                                                break 'lines;
                                            };
                                            if crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                                                number,
                                                ptr::null_mut(),
                                                ptr::null_mut(),
                                                true,
                                                line_number,
                                                force,
                                            ) > 0
                                            {
                                                break 'lines;
                                            }
                                        } else {
                                            super::previous_mark();
                                        }
                                        set_curwin_cursor_line(line_number);
                                        super::retired::prepare_path_window(
                                            super::retired::PathPrepareAction::CheckCursor,
                                        );
                                    } else {
                                        let last = active.last().unwrap();
                                        if crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                                            0,
                                            last.name,
                                            ptr::null_mut(),
                                            true,
                                            last.line,
                                            force,
                                        ) > 0
                                        {
                                            break 'lines;
                                        }
                                        set_curwin_cursor_line(last.line);
                                    }
                                }
                                if action != 1 {
                                    set_curwin_cursor_col_and_want(start.offset_from(line) as i32);
                                }
                                if preview != 0
                                    && super::curwin_ptr() != saved_window
                                    && valid_window(saved_window)
                                    && let Some(saved_live) = LiveWindow::from_raw(saved_window)
                                {
                                    super::retired::prepare_path_window(
                                        super::retired::PathPrepareAction::ValidateAndRedraw,
                                    );
                                    enter_window(saved_live);
                                }
                                break 'lines;
                            }
                        }
                        if !define.prog.is_null()
                            || action != 5
                            || crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
                            || *start == 0
                            || *start.add(crate::grapheme::reovim_utfc_ptr2len(start) as usize) == 0
                        {
                            break;
                        }
                    }
                }
                super::line_breakcheck();
                if action == 5 {
                    crate::upcalls_l5_input::reovim_upcall_l5i_compl_check_keys(30, false);
                }
                if reovim_base::editor_globals::got_int()
                    || crate::upcalls_l5_input::reovim_upcall_l5i_compl_interrupted()
                {
                    break;
                }
                while !active.is_empty() && already.is_null() {
                    if !active
                        .last_mut()
                        .and_then(|f| f.file.as_mut())
                        .is_none_or(|reader| reader.read_line(&mut file_line_buf))
                    {
                        line = file_line_buf.as_mut_ptr();
                        break;
                    }
                    let mut file = active.pop().unwrap();
                    file.file = None;
                    visited.push_front(file);
                    current_name = active
                        .last()
                        .map_or_else(|| curbuf_ptr_field(buf::FNAME), |f| f.name);
                    displayed_depth = displayed_depth.min(active.len() as i32 - 1);
                }
                if let Some(last) = active.last_mut() {
                    last.line += 1;
                    strip_trailing_crlf(&mut file_line_buf);
                    line = file_line_buf.as_mut_ptr();
                } else if already.is_null() {
                    line_number += 1;
                    if line_number > end_line {
                        break;
                    }
                    line = super::state::reovim_search_copy_line(
                        line_number,
                        file_line_buf.as_mut_ptr(),
                    );
                }
                already = ptr::null_mut();
            }
            for file in active {
                crate::allocation::xfree(file.name.cast());
            }
            for file in visited {
                crate::allocation::xfree(file.name.cast());
            }
            if kind == 3 {
                if !shown {
                    super::retired::emit_path_ui(if action != 4 {
                        super::retired::PathUiEvent::AllIncludedFound
                    } else {
                        super::retired::PathUiEvent::NoIncludedFiles
                    });
                }
            } else if !found && action != 5 && !silent {
                if reovim_base::editor_globals::got_int()
                    || crate::upcalls_l5_input::reovim_upcall_l5i_compl_interrupted()
                {
                    super::search_error(super::SearchErrorKind::Interrupted);
                } else {
                    super::retired::emit_path_ui(if kind == 2 {
                        super::retired::PathUiEvent::ErrNoDefinition
                    } else {
                        super::retired::PathUiEvent::ErrNoPattern
                    });
                }
            }
            if action == 1 || action == 4 {
                super::retired::emit_path_ui(super::retired::PathUiEvent::MsgEnd);
            }
        }
        crate::regex::entry_vim_regfree(matched.prog);
        crate::regex::entry_vim_regfree(include.prog);
        crate::regex::entry_vim_regfree(define.prog);
    }
}

#[inline]
fn split_window() -> bool {
    crate::value::window::reovim_win_split(0, 0) != 0
}
pub(crate) use crate::value::window::control::valid_window;
#[inline]
fn enter_window(win: LiveWindow<'_>) {
    crate::value::window::frame::win_enter_ext(Some(win), 1 | 8 | 16);
}

#[cfg(test)]
mod tests {
    use super::{build_path_pattern, empty_match, strip_trailing_crlf};

    #[test]
    fn empty_match_is_zero_initialized() {
        let m = empty_match();
        assert!(m.prog.is_null());
        assert_eq!(m.col, 0);
        assert!(!m.ic);
        assert!(m.start.iter().all(|p| p.is_null()));
        assert!(m.end.iter().all(|p| p.is_null()));
    }

    #[test]
    fn build_path_pattern_wraps_whole_words_and_stops_at_nul() {
        assert_eq!(build_path_pattern(b"foo", false), b"foo\0");
        assert_eq!(build_path_pattern(b"foo", true), b"\\<foo\\>\0");
        assert_eq!(build_path_pattern(b"foo\0bar", true), b"\\<foo\\>\0");
        assert_eq!(build_path_pattern(b"", false), b"\0");
        assert_eq!(build_path_pattern(b"", true), b"\\<\\>\0");
    }

    #[test]
    fn strip_trailing_crlf_trims_lf_and_crlf_in_place() {
        let mut lf = *b"hello\n\0xx";
        strip_trailing_crlf(&mut lf);
        assert_eq!(&lf[..6], b"hello\0");

        let mut crlf = *b"world\r\n\0x";
        strip_trailing_crlf(&mut crlf);
        assert_eq!(&crlf[..6], b"world\0");

        let mut cr_only = *b"mac\r\0";
        strip_trailing_crlf(&mut cr_only);
        assert_eq!(&cr_only[..4], b"mac\0");

        let mut empty = *b"\0abc";
        strip_trailing_crlf(&mut empty);
        assert_eq!(&empty[..1], b"\0");
    }
}
