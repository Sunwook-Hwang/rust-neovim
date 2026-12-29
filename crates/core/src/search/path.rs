//! Include traversal keeps active and visited files in separate Rust collections.
use super::retired::{
    PathPrepareAction as Prepare, PathUiEvent as Ui, emit_path_ui as emit,
    prepare_path_window as prepare,
};
use super::*;
use crate::regex::{Match, Program};
use crate::upcalls_l5_input;
use core::ffi::CStr;
use reovim_base::option_text::{OptionTextRef, StringOption};
use reovim_base::typed_refs::{BufferTag, LiveWindow, StringField, buf, win};
use std::collections::VecDeque;
use std::ffi::CString;
/// `LSIZE`.
pub(crate) const LINE_SIZE: usize = 512;

/// An included file: one that is read, or one that was read to its end.
struct PathFile {
    file: Option<super::PathReader>,
    name: CString,
    /// Files are counted as they are opened, from 1.
    number: usize,
    line: i32,
    matched: bool,
}
/// Under which file name the last matches were listed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NameShown {
    /// Under none: nothing was listed yet, or the buffer has no name.
    None,
    Buffer,
    File(usize),
}
/// An option of the current buffer, or where that is empty the global one.
fn local_or_global(field: StringField<BufferTag>, global: &StringOption) -> OptionTextRef {
    crate::value::window::host::curbuf_live()
        .and_then(|buffer| buffer.read_cstr(field))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| global.read())
}
fn is_word(character: u8) -> bool {
    crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc(i32::from(character))
}
/// Whether `line` is a comment, other than a `#define` line.
fn starts_comment(line: &[u8]) -> bool {
    let define = byte(line, 0) == b'#'
        && super::compare_prefix(
            false,
            rest(line, super::skip_ascii_blanks(line, 1)).to_bytes(),
            b"define",
            6,
        ) == 0;
    !define
        && crate::storage::change::leader::current_leader_length(
            rest(line, 0).to_bytes(),
            false,
            true,
        ) != 0
}
/// Adds `next`, the first word of a line, to the completion that ended the line before it, with
/// the blanks that a join of the two lines puts between them.
fn join_word(joined: &mut Vec<u8>, next: &[u8]) {
    if next.first() != Some(&b')') && joined.last() != Some(&b'\t') {
        if joined.last() != Some(&b' ') {
            joined.push(b' ');
        }
        if reovim_base::option_values::JOINSPACES.get()
            && matches!(joined.iter().nth_back(1), Some(b'.' | b'?' | b'!'))
        {
            joined.push(b' ');
        }
    }
    joined.extend_from_slice(next);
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

/// The byte at `at`, a NUL past the end.
fn byte(line: &[u8], at: usize) -> u8 {
    line.get(at).copied().unwrap_or(0)
}
/// What `line` holds from `at` to its NUL.
fn rest(line: &[u8], at: usize) -> &CStr {
    line.get(at..)
        .and_then(|text| CStr::from_bytes_until_nul(text).ok())
        .unwrap_or(c"")
}
/// The file name in `line` that a message shows when no file is found for it. The include pattern
/// matched up to `end`; `from` is where the name begins or where the search for it does.
fn unresolved_name(line: &[u8], from: usize, end: usize, use_match: bool) -> CString {
    let is_file = |at| crate::regex::reovim_regex_is_file(i32::from(byte(line, at)));
    let mut start = from;
    let mut stop = end;
    if !use_match {
        while byte(line, start) != 0 && !is_file(start) {
            start += 1;
        }
        stop = start;
        while is_file(stop) {
            stop += 1;
        }
    }
    if stop <= start {
        return rest(line, end).to_owned();
    }
    if start > 0 {
        if matches!(byte(line, start - 1), b'"' | b'<') {
            start -= 1;
        }
        if matches!(byte(line, stop), b'"' | b'>') {
            stop += 1;
        }
    }
    CString::new(&line[start..stop]).unwrap_or_default()
}

/// `find_pattern_in_path()`. `pattern` is empty when the word to complete is, and for "checkpath".
#[allow(clippy::too_many_arguments)]
pub fn find_pattern_in_path(
    pattern: &[u8],
    mut direction: i32,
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
    let magic = i32::from(super::magic_set());
    let mut matched = Match::default();
    let mut include = Match::default();
    let mut define = Match::default();
    if kind != 3 && kind != 2 && !upcalls_l5_input::reovim_upcall_l5i_compl_status_sol() {
        let pattern = build_path_pattern(pattern, whole);
        let pattern = rest(&pattern, 0);
        matched.ic = ignorecase_opt(
            pattern,
            i32::from(reovim_base::option_values::IGNORECASE.get()),
            i32::from(reovim_base::option_values::SMARTCASE.get()),
        ) != 0;
        matched.prog = Program::compile(pattern, magic);
        if matched.prog.is_none() {
            return;
        }
    }
    let inc = local_or_global(buf::INCLUDE, &reovim_base::option_values::INCLUDE);
    if !inc.is_empty() {
        include.prog = Program::compile(&inc, magic);
        if include.prog.is_none() {
            return;
        }
    }
    if kind == 2 {
        let def = local_or_global(buf::DEFINE, &reovim_base::option_values::DEFINE);
        if !def.is_empty() {
            define.prog = Program::compile(&def, magic);
            if define.prog.is_none() {
                return;
            }
        }
    }
    // The option does not change during this traversal. Cache its extraction mode.
    let use_match = inc.to_bytes().windows(3).any(|w| w == b"\\zs");
    drop(inc);
    // The files that are read, each included by the one before it. The current buffer includes the
    // first one, and is what is read when there is none.
    let mut active: Vec<PathFile> = Vec::new();
    let mut visited: VecDeque<PathFile> = VecDeque::new();
    let mut previous = NameShown::None;
    let mut files_opened = 0usize;
    let mut displayed_depth = -1i32;
    let mut match_count = 1;
    let mut shown = false;
    let mut found = false;
    // Whether `line` was read already, by a completion that goes on in it.
    let mut already = false;
    let preview = reovim_base::editor_globals::g_do_tagpreview();
    let mut saved_window = ptr::null_mut();
    let cur_lines = crate::value::window::host::curbuf_live().map_or(0, |b| b.read(buf::LINES));
    end_line = end_line.min(cur_lines);
    let mut line_number = start_line.min(end_line);
    // The line that is searched, with its NUL. Places in it are offsets, which stay when another
    // line is read into it.
    let mut line = vec![0u8; LINE_SIZE];
    super::state::copy_line(line_number, &mut line);
    'lines: loop {
        if include.find(rest(&line, 0), 0) {
            let (start, end) = include.range(0).unwrap_or_default();
            let from = if use_match { start } else { end };
            let mut new_name = {
                let full_name = crate::value::window::host::curbuf_live()
                    .and_then(|b| b.read_cstr(buf::FULL_NAME));
                let parent = match active.last() {
                    Some(file) => Some(file.name.as_c_str()),
                    None => full_name.as_deref(),
                };
                super::retired::resolve_included(
                    rest(&line, from),
                    end.wrapping_sub(start),
                    use_match,
                    parent,
                )
            };
            let mut seen = false;
            if let Some(name) = &new_name
                && let Some(file) = active.iter().chain(visited.iter()).find(|file| {
                    crate::paths::native::full_compare(name, &file.name, true, true)
                        & super::retired::EQUAL_FILES
                        != 0
                })
            {
                if kind != 3 && action == 4 && file.matched {
                    super::message_char(10);
                    if !reovim_base::editor_globals::got_int() {
                        emit(Ui::HomeReplace(name));
                        emit(Ui::PreviouslyListedNote);
                        previous = NameShown::None;
                    }
                }
                new_name = None;
                seen = true;
            }
            if kind == 3 && (action == 4 || (new_name.is_none() && !seen)) {
                if shown {
                    super::message_char(10);
                } else {
                    super::goto_cmdline(true);
                    emit(Ui::IncludedFilesHeader);
                    if action != 4 {
                        emit(Ui::NotFoundInHeader);
                    }
                    emit(Ui::InPathHeader);
                }
                shown = true;
                while displayed_depth < (active.len() as i32 - 1)
                    && !reovim_base::editor_globals::got_int()
                {
                    displayed_depth += 1;
                    for _ in 0..displayed_depth {
                        emit(Ui::Indent);
                    }
                    emit(Ui::HomeReplace(&active[displayed_depth as usize].name));
                    emit(Ui::ArrowNewline);
                }
                if !reovim_base::editor_globals::got_int() {
                    for _ in 0..=displayed_depth {
                        emit(Ui::Indent);
                    }
                    if let Some(name) = &new_name {
                        emit(Ui::OutTrans(name));
                    } else {
                        emit(Ui::OutTrans(&unresolved_name(&line, from, end, use_match)));
                        if action == 4 {
                            emit(if seen {
                                Ui::AlreadyListed
                            } else {
                                Ui::NotFound
                            });
                        }
                    }
                }
            }
            if let Some(name) = new_name
                && let Some(file) = super::PathReader::open(&name)
            {
                if action == 5 && !super::short_message(b'C') && !silent {
                    emit(Ui::ScanningFile(&name));
                } else if reovim_base::option_values::VERBOSE.get() >= 5 {
                    emit(Ui::SearchingVerbose(&name));
                }
                files_opened += 1;
                active.push(PathFile {
                    file: Some(file),
                    name,
                    number: files_opened,
                    line: 0,
                    matched: false,
                });
            }
        } else {
            let mut p = 0;
            loop {
                let mut defined = false;
                if define.find(rest(&line, 0), 0) {
                    p = define.range(0).unwrap_or_default().1;
                    while byte(&line, p) != 0 && !is_word(byte(&line, p)) {
                        p += 1;
                    }
                    defined = true;
                }
                let mut start = 0;
                let mut hit = false;
                if define.prog.is_none() || defined {
                    if defined || upcalls_l5_input::reovim_upcall_l5i_compl_status_sol() {
                        start = super::skip_ascii_blanks(&line, p);
                        hit = super::compare_prefix(
                            reovim_base::option_values::IGNORECASE.get(),
                            rest(&line, start).to_bytes(),
                            pattern,
                            pattern.len(),
                        ) == 0;
                        if hit && defined && whole && is_word(byte(&line, start + pattern.len())) {
                            hit = false;
                        }
                    } else if matched.find(rest(&line, 0), p) {
                        hit = true;
                        start = matched.range(0).unwrap_or_default().0;
                        if skip_comments {
                            hit = !starts_comment(&line);
                            p = super::skip_ascii_blanks(&line, 0);
                            if hit
                                || (byte(&line, p) == b'/' && byte(&line, p + 1) == b'*')
                                || byte(&line, p) == b'*'
                            {
                                p = 0;
                                while byte(&line, p) != 0 && p < start {
                                    let next = byte(&line, p + 1);
                                    if hit && byte(&line, p) == b'/' && matches!(next, b'*' | b'/')
                                    {
                                        hit = false;
                                        if next == b'/' {
                                            break;
                                        }
                                        p += 1;
                                    } else if !hit && byte(&line, p) == b'*' && next == b'/' {
                                        hit = true;
                                        p += 1;
                                    }
                                    p += 1;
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
                    p = start;
                    'completion: {
                        let adding = upcalls_l5_input::reovim_upcall_l5i_compl_status_adding();
                        let compl_len = upcalls_l5_input::reovim_upcall_l5i_compl_len() as usize;
                        if adding && rest(&line, p).count_bytes() >= compl_len {
                            p += compl_len;
                            if crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc(
                                decode_utf8_char(rest(&line, p).to_bytes()),
                            ) {
                                break 'completion;
                            }
                            p += upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(
                                rest(&line, p).to_bytes(),
                            );
                        }
                        p += upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(
                            rest(&line, p).to_bytes(),
                        );
                        let mut continuation = false;
                        let mut joined: Vec<u8> = Vec::new();
                        // The match is the first `len` bytes of `text`.
                        let mut len = p - start;
                        let mut text = rest(&line, start).to_bytes();
                        if adding && len == compl_len {
                            // Both words are shorter than LSIZE, together less than C's IOSIZE.
                            joined.extend_from_slice(&text[..len]);
                            if let Some(file) = active.last_mut() {
                                if file
                                    .file
                                    .as_mut()
                                    .is_none_or(|reader| reader.read_line(&mut line))
                                {
                                    break 'completion;
                                }
                            } else {
                                if line_number >= end_line {
                                    break 'completion;
                                }
                                line_number += 1;
                                super::state::copy_line(line_number, &mut line);
                            }
                            already = true;
                            let next = super::skip_ascii_blanks(&line, 0);
                            p = next;
                            p += upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(
                                rest(&line, p).to_bytes(),
                            );
                            p += upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(
                                rest(&line, p).to_bytes(),
                            );
                            if p > next {
                                join_word(&mut joined, &line[next..p]);
                                continuation = true;
                            }
                            text = &joined;
                            len = joined.len();
                            if len == compl_len {
                                break 'completion;
                            }
                        }
                        let result = upcalls_l5_input::reovim_upcall_l5i_compl_add_infercase(
                            text,
                            len,
                            reovim_base::option_values::IGNORECASE.get(),
                            active.last().map(|file| file.name.to_bytes()),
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
                    let buffer_name = active
                        .is_empty()
                        .then(|| {
                            crate::value::window::host::curbuf_live()
                                .and_then(|b| b.read_cstr(buf::FNAME))
                        })
                        .flatten();
                    let (current, name) = match active.last() {
                        Some(file) => (NameShown::File(file.number), Some(file.name.as_c_str())),
                        None if buffer_name.is_some() => {
                            (NameShown::Buffer, buffer_name.as_deref())
                        }
                        None => (NameShown::None, None),
                    };
                    if current != previous {
                        if shown {
                            super::message_char(10);
                        }
                        if !reovim_base::editor_globals::got_int()
                            && let Some(name) = name
                        {
                            emit(Ui::HomeReplace(name));
                        }
                        previous = current;
                    }
                    shown = true;
                    if !reovim_base::editor_globals::got_int() {
                        let (file, lnum) = if let Some(last) = active.last_mut() {
                            (last.file.as_mut(), &mut last.line)
                        } else {
                            (None, &mut line_number)
                        };
                        show_pat_in_path(&mut line, kind, true, action, file, lnum, match_count);
                        match_count += 1;
                    }
                    for file in &mut active {
                        file.matched = true;
                    }
                } else {
                    count -= 1;
                    if count <= 0 {
                        found = true;
                        if active.is_empty() && line_number == curwin_cursor_line() && preview == 0
                        {
                            emit(Ui::ErrMatchOnCurrentLine);
                        } else if action == 1 {
                            let (file, lnum) = if let Some(last) = active.last_mut() {
                                (last.file.as_mut(), &mut last.line)
                            } else {
                                (None, &mut line_number)
                            };
                            show_pat_in_path(&mut line, kind, shown, action, file, lnum, 1);
                            shown = true;
                        } else {
                            if preview != 0 {
                                saved_window = super::curwin_ptr();
                                prepare(Prepare::TagPreview);
                            }
                            if action == 3 {
                                if !split_window() {
                                    break 'lines;
                                }
                                prepare(Prepare::ClearScrollCursorBind);
                            }
                            if let Some(last) = active.last() {
                                if crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                                    0,
                                    Some(&last.name),
                                    true,
                                    last.line,
                                    force,
                                ) > 0
                                {
                                    break 'lines;
                                }
                                set_curwin_cursor_line(last.line);
                            } else {
                                if preview != 0 {
                                    let Some(number) = listed_window(saved_window)
                                        .and_then(LiveWindow::buffer)
                                        .map(|b| b.number())
                                    else {
                                        break 'lines;
                                    };
                                    if crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                                        number,
                                        None,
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
                                prepare(Prepare::CheckCursor);
                            }
                        }
                        if action != 1 {
                            set_curwin_cursor_col_and_want(start as i32);
                        }
                        if preview != 0
                            && super::curwin_ptr() != saved_window
                            && let Some(window) = listed_window(saved_window)
                        {
                            prepare(Prepare::ValidateAndRedraw);
                            enter_window(window);
                        }
                        break 'lines;
                    }
                }
                if define.prog.is_some()
                    || action != 5
                    || upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
                    || byte(&line, start) == 0
                    || byte(
                        &line,
                        start + super::cluster_len(rest(&line, start).to_bytes()),
                    ) == 0
                {
                    break;
                }
            }
        }
        super::line_breakcheck();
        if action == 5 {
            upcalls_l5_input::reovim_upcall_l5i_compl_check_keys(30, false);
        }
        if reovim_base::editor_globals::got_int()
            || upcalls_l5_input::reovim_upcall_l5i_compl_interrupted()
        {
            break;
        }
        while !already && let Some(last) = active.last_mut() {
            if !last
                .file
                .as_mut()
                .is_none_or(|reader| reader.read_line(&mut line))
            {
                break;
            }
            // Its descriptor closes here; the name stays, for the files that are found later.
            last.file = None;
            if let Some(file) = active.pop() {
                visited.push_front(file);
            }
            displayed_depth = displayed_depth.min(active.len() as i32 - 1);
        }
        if let Some(last) = active.last_mut() {
            last.line += 1;
            strip_trailing_crlf(&mut line);
        } else if !already {
            line_number += 1;
            if line_number > end_line {
                break;
            }
            super::state::copy_line(line_number, &mut line);
        }
        already = false;
    }
    if kind == 3 {
        if !shown {
            emit(if action != 4 {
                Ui::AllIncludedFound
            } else {
                Ui::NoIncludedFiles
            });
        }
    } else if !found && action != 5 && !silent {
        if reovim_base::editor_globals::got_int()
            || upcalls_l5_input::reovim_upcall_l5i_compl_interrupted()
        {
            super::search_error(super::SearchErrorKind::Interrupted);
        } else {
            emit(if kind == 2 {
                Ui::ErrNoDefinition
            } else {
                Ui::ErrNoPattern
            });
        }
    }
    if action == 1 || action == 4 {
        emit(Ui::MsgEnd);
    }
}

/// The window `window`, `None` when it is not in the current tab page any more.
fn listed_window<'a>(window: *mut c_void) -> Option<LiveWindow<'a>> {
    LiveWindow::find(window).filter(|_| valid_window(window))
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
    use super::{build_path_pattern, strip_trailing_crlf};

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
