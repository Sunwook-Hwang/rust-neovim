//! Include traversal keeps active and visited files in separate Rust collections.
use super::*;
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use std::collections::VecDeque;
const PATHHOST_BUF_FNAME: usize = 176;
const PATHHOST_BUF_FFNAME: usize = 160;
const PATHHOST_BUF_INCLUDE: usize = 10464;
const PATHHOST_BUF_DEFINE: usize = 10456;
const PATHHOST_BUF_NUMBER: usize = 0;
/// `offsetof(win_T, w_set_curswant)`.
pub(crate) const WIN_SET_CURSWANT: usize = 152;
/// `IOSIZE`.
pub(crate) const IO_SIZE: usize = 1025;
/// `LSIZE`.
pub(crate) const LINE_SIZE: usize = 512;

#[repr(C)]
pub struct PathHost(pub u8);
struct PathFile {
    file: *mut c_void,
    name: *mut u8,
    line: i32,
    matched: bool,
}
use crate::ffi::libc_ext::fclose;
unsafe fn buffer_string(h: &PathHost, offset: usize) -> *mut u8 {
    unsafe {
        ptr::read(
            (*(*h.search()).current_buf())
                .cast::<u8>()
                .add(offset)
                .cast::<*mut u8>(),
        )
    }
}
unsafe fn path_match(h: &PathHost, m: &mut Match, line: *mut u8, col: i32) -> bool {
    unsafe {
        !m.prog.is_null() && reovim_vim_regexec_string(m, line, col, false, (*h.search()).regex())
    }
}
unsafe fn cursor(h: &PathHost) -> *mut crate::value::mbyte::Position {
    unsafe {
        (*(*h.search()).current_win())
            .cast::<u8>()
            .add(crate::regex::WINDOW_CURSOR)
            .cast()
    }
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
    host: *const PathHost,
) {
    unsafe {
        let h = &*host;
        let s = &*h.search();
        let r = &*s.regex();
        let _values = &*s.values();
        let file_line = crate::allocation::xmalloc(LINE_SIZE).cast::<u8>();
        let mut matched: Match = core::mem::zeroed();
        let mut include: Match = core::mem::zeroed();
        let mut define: Match = core::mem::zeroed();
        'compile: {
            if kind != 3
                && kind != 2
                && !crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
            {
                let pat = crate::allocation::xmalloc(len + 5).cast::<u8>();
                let mut n = 0;
                if whole {
                    *pat = b'\\';
                    *pat.add(1) = b'<';
                    n = 2;
                }
                let mut used = 0;
                while used < len && *pattern.add(used) != 0 {
                    *pat.add(n) = *pattern.add(used);
                    used += 1;
                    n += 1;
                }
                if whole {
                    *pat.add(n) = b'\\';
                    *pat.add(n + 1) = b'>';
                    n += 2;
                }
                *pat.add(n) = 0;
                matched.ic = ignorecase_opt(s, pat, *s.ignorecase(), *s.smartcase()) != 0;
                matched.prog = reovim_vim_regcomp(pat, i32::from(s.magic_set()), s.regex());
                crate::allocation::xfree(pat.cast());
                if matched.prog.is_null() {
                    break 'compile;
                }
            }
            let mut inc = buffer_string(h, PATHHOST_BUF_INCLUDE);
            if *inc == 0 {
                inc = *h.include_option();
            }
            if *inc != 0 {
                include.prog = reovim_vim_regcomp(inc, i32::from(s.magic_set()), s.regex());
                if include.prog.is_null() {
                    break 'compile;
                }
            }
            let mut def = buffer_string(h, PATHHOST_BUF_DEFINE);
            if *def == 0 {
                def = *h.define_option();
            }
            if kind == 2 && *def != 0 {
                define.prog = reovim_vim_regcomp(def, i32::from(s.magic_set()), s.regex());
                if define.prog.is_null() {
                    break 'compile;
                }
            }
            // The option does not change during this traversal. Cache its extraction mode.
            let inc_bytes = core::ffi::CStr::from_ptr(inc.cast()).to_bytes();
            let use_match = inc_bytes.windows(3).any(|w| w == b"\\zs");
            let mut active: Vec<PathFile> = Vec::new();
            let mut visited: VecDeque<PathFile> = VecDeque::new();
            let mut current_name = buffer_string(h, PATHHOST_BUF_FNAME);
            let mut previous_name = ptr::null_mut();
            let mut displayed_depth = -1i32;
            let mut match_count = 1;
            let mut shown = false;
            let mut found = false;
            let mut already = ptr::null_mut::<u8>();
            let preview = *h.tag_preview();
            let mut saved_window = ptr::null_mut();
            end_line = end_line.min(ptr::read(
                (*s.current_buf())
                    .cast::<u8>()
                    .add(super::BUF_LINES)
                    .cast::<i32>(),
            ));
            let mut line_number = start_line.min(end_line);
            let mut line = super::retired::get_line_and_copy(line_number, file_line);
            'lines: loop {
                if path_match(h, &mut include, line, 0) {
                    let parent = if current_name == buffer_string(h, PATHHOST_BUF_FNAME) {
                        buffer_string(h, PATHHOST_BUF_FFNAME)
                    } else {
                        current_name
                    };
                    let from = if use_match {
                        include.start[0]
                    } else {
                        include.end[0]
                    };
                    let mut new_name = super::retired::reovim_path_resolve(
                        from,
                        include.end[0].offset_from(include.start[0]) as usize,
                        use_match,
                        parent,
                    );
                    let mut seen = false;
                    if !new_name.is_null() {
                        for file in active.iter().chain(visited.iter()) {
                            if super::retired::reovim_path_equal(new_name, file.name) {
                                if kind != 3 && action == 4 && file.matched {
                                    s.message_char(10);
                                    if !*r.got_int() {
                                        super::retired::reovim_path_ui(4, new_name);
                                        super::retired::reovim_path_ui(5, ptr::null_mut());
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
                            s.message_char(10);
                        } else {
                            s.goto_cmdline(true);
                            super::retired::reovim_path_ui(0, ptr::null_mut());
                            if action != 4 {
                                super::retired::reovim_path_ui(2, ptr::null_mut());
                            }
                            super::retired::reovim_path_ui(3, ptr::null_mut());
                        }
                        shown = true;
                        while displayed_depth < (active.len() as i32 - 1) && !*r.got_int() {
                            displayed_depth += 1;
                            for _ in 0..displayed_depth {
                                super::retired::reovim_path_ui(1, ptr::null_mut());
                            }
                            super::retired::reovim_path_ui(
                                4,
                                active[displayed_depth as usize].name,
                            );
                            super::retired::reovim_path_ui(6, ptr::null_mut());
                        }
                        if !*r.got_int() {
                            for _ in 0..=displayed_depth {
                                super::retired::reovim_path_ui(1, ptr::null_mut());
                            }
                            if !new_name.is_null() {
                                super::retired::reovim_path_ui(7, new_name);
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
                                super::retired::reovim_path_ui(7, p);
                                *p.add(n) = saved;
                            }
                            if new_name.is_null() && action == 4 {
                                super::retired::reovim_path_ui(
                                    if seen { 8 } else { 9 },
                                    ptr::null_mut(),
                                );
                            }
                        }
                    }
                    if !new_name.is_null() {
                        let file = super::retired::reovim_path_open(new_name);
                        if file.is_null() {
                            crate::allocation::xfree(new_name.cast());
                        } else {
                            active.push(PathFile {
                                file,
                                name: new_name,
                                line: 0,
                                matched: false,
                            });
                            current_name = new_name;
                            if action == 5 && !s.short_message(b'C') && !silent {
                                super::retired::reovim_path_ui(10, new_name);
                            } else if *r.verbose() >= 5 {
                                super::retired::reovim_path_ui(11, new_name);
                            }
                        }
                    }
                } else {
                    let mut p = line;
                    loop {
                        let mut defined = false;
                        if path_match(h, &mut define, line, 0) {
                            p = define.end[0];
                            while *p != 0
                                && !crate::value::expression::text::retired::entry_vim_iswordc(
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
                                start = skip_spaces(p);
                                hit = s.compare_prefix(*s.ignorecase() != 0, start, pattern, len)
                                    == 0;
                                if hit
                                    && defined
                                    && whole
                                    && crate::value::expression::text::retired::entry_vim_iswordc(
                                        i32::from(*start.add(len)),
                                    )
                                {
                                    hit = false;
                                }
                            } else if path_match(h, &mut matched, line, p.offset_from(line) as i32)
                            {
                                hit = true;
                                start = matched.start[0];
                                if skip_comments {
                                    if (*line != b'#'
                                        || s.compare_prefix(
                                            false,
                                            skip_spaces(line.add(1)),
                                            c"define".as_ptr().cast(),
                                            6,
                                        ) != 0)
                                        && super::retired::reovim_path_leader(line) != 0
                                    {
                                        hit = false;
                                    }
                                    p = skip_spaces(line);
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
                            if active.is_empty() && line_number == (*cursor(h)).line {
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
                                    if super::retired::reovim_path_word_ptr(p) {
                                        break 'completion;
                                    }
                                    p = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(p);
                                }
                                p = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(
                                    p,
                                );
                                let mut n = p.offset_from(aux) as usize;
                                let mut continuation = false;
                                if crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_adding()
                                    && n == compl_len as usize
                                {
                                    ptr::copy_nonoverlapping(aux, h.io_buffer(), n);
                                    if active.is_empty() {
                                        if line_number >= end_line {
                                            break 'completion;
                                        }
                                        line_number += 1;
                                        line = super::retired::get_line_and_copy(
                                            line_number,
                                            file_line,
                                        );
                                    } else {
                                        line = file_line;
                                        if s.read_path_line(line, active.last().unwrap().file) {
                                            break 'completion;
                                        }
                                    }
                                    aux = skip_spaces(line);
                                    already = aux;
                                    p = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(aux);
                                    p = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(p);
                                    if p > aux {
                                        if *aux != b')' && *h.io_buffer().add(n - 1) != b'\t' {
                                            if *h.io_buffer().add(n - 1) != b' ' {
                                                *h.io_buffer().add(n) = b' ';
                                                n += 1;
                                            }
                                            if *h.joinspaces() != 0
                                                && matches!(
                                                    *h.io_buffer().add(n - 2),
                                                    b'.' | b'?' | b'!'
                                                )
                                            {
                                                *h.io_buffer().add(n) = b' ';
                                                n += 1;
                                            }
                                        }
                                        if p.offset_from(aux) as usize >= IO_SIZE - n {
                                            p = aux.add(IO_SIZE - n - 1);
                                        }
                                        let extra = p.offset_from(aux) as usize;
                                        ptr::copy_nonoverlapping(aux, h.io_buffer().add(n), extra);
                                        n += extra;
                                        continuation = true;
                                    }
                                    *h.io_buffer().add(n) = 0;
                                    aux = h.io_buffer();
                                    if n == compl_len as usize {
                                        break 'completion;
                                    }
                                }
                                let filename =
                                    if current_name == buffer_string(h, PATHHOST_BUF_FNAME) {
                                        ptr::null_mut()
                                    } else {
                                        current_name
                                    };
                                let result = super::retired::reovim_path_completion(
                                    aux,
                                    n as i32,
                                    *s.ignorecase(),
                                    filename,
                                    direction,
                                    continuation,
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
                                s.goto_cmdline(true);
                            }
                            if current_name != previous_name {
                                if shown {
                                    s.message_char(10);
                                }
                                if !*r.got_int() {
                                    super::retired::reovim_path_ui(4, current_name);
                                }
                                previous_name = current_name;
                            }
                            shown = true;
                            if !*r.got_int() {
                                let (file, lnum) = if let Some(last) = active.last_mut() {
                                    (last.file, &mut last.line as *mut i32)
                                } else {
                                    (ptr::null_mut(), &mut line_number as *mut i32)
                                };
                                show_pat_in_path(
                                    s,
                                    line,
                                    kind,
                                    true,
                                    action,
                                    file,
                                    lnum,
                                    match_count,
                                );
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
                                    && line_number == (*cursor(h)).line
                                    && preview == 0
                                {
                                    super::retired::reovim_path_ui(12, ptr::null_mut());
                                } else if action == 1 {
                                    let (file, lnum) = if let Some(last) = active.last_mut() {
                                        (last.file, &mut last.line as *mut i32)
                                    } else {
                                        (ptr::null_mut(), &mut line_number as *mut i32)
                                    };
                                    show_pat_in_path(s, line, kind, shown, action, file, lnum, 1);
                                    shown = true;
                                } else {
                                    if preview != 0 {
                                        saved_window = *s.current_win();
                                        super::retired::reovim_path_prepare(0);
                                    }
                                    if action == 3 {
                                        if !h.split_window() {
                                            break 'lines;
                                        }
                                        super::retired::reovim_path_prepare(1);
                                    }
                                    if active.is_empty() {
                                        if preview != 0 {
                                            if !h.valid_window(saved_window) {
                                                break 'lines;
                                            }
                                            let buf = ptr::read(
                                                saved_window
                                                    .cast::<u8>()
                                                    .add(crate::regex::WINDOW_BUFFER)
                                                    .cast::<*mut c_void>(),
                                            );
                                            let number = ptr::read(
                                                buf.cast::<u8>()
                                                    .add(PATHHOST_BUF_NUMBER)
                                                    .cast::<i32>(),
                                            );
                                            if !super::retired::reovim_path_getfile(
                                                number,
                                                ptr::null_mut(),
                                                line_number,
                                                force,
                                            ) {
                                                break 'lines;
                                            }
                                        } else {
                                            s.previous_mark();
                                        }
                                        (*cursor(h)).line = line_number;
                                        super::retired::reovim_path_prepare(2);
                                    } else {
                                        let last = active.last().unwrap();
                                        if !super::retired::reovim_path_getfile(
                                            0, last.name, last.line, force,
                                        ) {
                                            break 'lines;
                                        }
                                        (*cursor(h)).line = last.line;
                                    }
                                }
                                if action != 1 {
                                    (*cursor(h)).col = start.offset_from(line) as i32;
                                    *(*s.current_win())
                                        .cast::<u8>()
                                        .add(WIN_SET_CURSWANT)
                                        .cast::<i32>() = 1;
                                }
                                if preview != 0
                                    && *s.current_win() != saved_window
                                    && h.valid_window(saved_window)
                                {
                                    super::retired::reovim_path_prepare(3);
                                    h.enter_window(saved_window);
                                }
                                break 'lines;
                            }
                        }
                        if !define.prog.is_null()
                            || action != 5
                            || crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
                            || *start == 0
                            || *start.add(crate::grapheme::reovim_utfc_ptr2len(
                                start,
                                crate::value::mbyte::retired::utf_composinglike,
                            ) as usize)
                                == 0
                        {
                            break;
                        }
                    }
                }
                s.line_breakcheck();
                if action == 5 {
                    super::retired::reovim_path_keys();
                }
                if *r.got_int() || crate::upcalls_l5_input::reovim_upcall_l5i_compl_interrupted() {
                    break;
                }
                while !active.is_empty() && already.is_null() {
                    line = file_line;
                    if !s.read_path_line(line, active.last().unwrap().file) {
                        break;
                    }
                    let mut file = active.pop().unwrap();
                    fclose(file.file);
                    file.file = ptr::null_mut();
                    visited.push_front(file);
                    current_name = active
                        .last()
                        .map_or_else(|| buffer_string(h, PATHHOST_BUF_FNAME), |f| f.name);
                    displayed_depth = displayed_depth.min(active.len() as i32 - 1);
                }
                if let Some(last) = active.last_mut() {
                    last.line += 1;
                    let mut n = core::ffi::CStr::from_ptr(line.cast()).to_bytes().len();
                    if n > 0 && *line.add(n - 1) == b'\n' {
                        n -= 1;
                        *line.add(n) = 0;
                    }
                    if n > 0 && *line.add(n - 1) == b'\r' {
                        *line.add(n - 1) = 0;
                    }
                } else if already.is_null() {
                    line_number += 1;
                    if line_number > end_line {
                        break;
                    }
                    line = super::retired::get_line_and_copy(line_number, file_line);
                }
                already = ptr::null_mut();
            }
            for file in active {
                fclose(file.file);
                crate::allocation::xfree(file.name.cast());
            }
            for file in visited {
                crate::allocation::xfree(file.name.cast());
            }
            if kind == 3 {
                if !shown {
                    super::retired::reovim_path_ui(
                        if action != 4 { 13 } else { 14 },
                        ptr::null_mut(),
                    );
                }
            } else if !found && action != 5 && !silent {
                if *r.got_int() || crate::upcalls_l5_input::reovim_upcall_l5i_compl_interrupted() {
                    s.search_error(1, ptr::null());
                } else {
                    super::retired::reovim_path_ui(
                        if kind == 2 { 15 } else { 16 },
                        ptr::null_mut(),
                    );
                }
            }
            if action == 1 || action == 4 {
                super::retired::reovim_path_ui(17, ptr::null_mut());
            }
        }
        crate::allocation::xfree(file_line.cast());
        crate::regex::entry_vim_regfree(matched.prog);
        crate::regex::entry_vim_regfree(include.prog);
        crate::regex::entry_vim_regfree(define.prog);
    }
}

impl PathHost {
    #[inline]
    pub(crate) unsafe fn split_window(&self) -> bool {
        unsafe { crate::value::window::reovim_win_split(0, 0, crate::host_tables::window()) != 0 }
    }
    #[inline]
    pub(crate) unsafe fn valid_window(&self, a0: *mut c_void) -> bool {
        unsafe { crate::value::window::control::valid_window(&*crate::host_tables::window(), a0) }
    }
    #[inline]
    pub(crate) unsafe fn enter_window(&self, a0: *mut c_void) {
        unsafe {
            crate::value::window::reovim_win_enter_ext(a0, 1 | 8 | 16, crate::host_tables::window())
        }
    }
}
