//! Identifier, expression and WORD boundaries at a buffer position.
use super::*;
use crate::cursor::mouse::control::Command;
use crate::input::buffer::OperatorArguments;
use crate::storage::memline::with_buf_line_cstr;
use crate::value::textobject;
use reovim_state::typed_refs::LiveWindow;

const IDENT: i32 = 1;
const STRING: i32 = 2;
const EVAL: i32 = 4;

fn is_eval_item(bytes: &[u8], idx: usize, col: &mut i32, nesting: &mut i32, dir: i32) -> bool {
    let Some(&ch) = bytes.get(idx) else {
        return false;
    };
    let (open, close) = if dir < 0 { (b']', b'[') } else { (b'[', b']') };
    if ch == open {
        *nesting += 1;
    }
    if *nesting > 0 {
        if ch == close {
            *nesting -= 1;
        }
        return true;
    }
    if ch == b'.' {
        return true;
    }
    let arrow = if dir < 0 {
        ch == b'>' && idx > 0 && bytes[idx - 1] == b'-'
    } else {
        ch == b'-' && bytes.get(idx + 1) == Some(&b'>')
    };
    if arrow {
        *col += dir;
    }
    arrow
}

/// Whether `text` has only blanks up to its first NUL.
fn is_blank(text: &[u8]) -> bool {
    matches!(
        text.iter().find(|byte| !matches!(byte, b' ' | b'\t')),
        None | Some(0)
    )
}

/// Where the item that `flags` ask for starts in a line, and how many bytes it has: under byte
/// `start`, or behind it. `line` is the line from its start.
fn ident_in_line(line: &[u8], start: usize, flags: i32) -> Option<(usize, usize)> {
    // The line ends at the first NUL from `start` on.
    let start = start.min(line.len());
    let end = memchr::memchr(0, &line[start..]).map_or(line.len(), |nul| start + nul);
    let line = &line[..end];
    let class = |at: usize| crate::value::mbyte::class(&line[at..]);
    let width = |at: usize| reovim_base::mbyte::cluster_len(&line[at..]);
    let eval = flags & EVAL != 0;
    let mut pass = i32::from(flags & IDENT == 0);
    let mut col;
    let mut kind;
    loop {
        col = start;
        while col < end {
            if eval && line[col] == b']' {
                break;
            }
            kind = class(col);
            if kind != 0 && (pass == 1 || kind != 1) {
                break;
            }
            col += width(col);
        }
        let mut nesting = i32::from(line.get(col) == Some(&b']'));
        kind = if eval && nesting != 0 {
            crate::value::mbyte::class(b"a")
        } else {
            class(col)
        };
        while col > 0 && kind != 0 {
            let mut prev = reovim_base::mbyte::previous_start(line, col) as i32;
            let previous_kind = class(prev as usize);
            if kind != previous_kind
                && (pass == 0 || previous_kind == 0 || flags & IDENT != 0)
                && (!eval
                    || prev == 0
                    || !is_eval_item(
                        &line[..=prev as usize],
                        prev as usize,
                        &mut prev,
                        &mut nesting,
                        -1,
                    ))
            {
                break;
            }
            col = prev as usize;
        }
        kind = kind.min(2);
        if flags & STRING == 0 || kind == 2 {
            break;
        }
        pass += 1;
        if pass >= 2 {
            break;
        }
    }
    if col >= end || (pass == 0 && kind != 2) {
        return None;
    }
    let word = &line[col..];
    let cursor_offset = start as i32 - col as i32;
    let mut len = 0;
    let mut nesting = 0;
    kind = crate::value::mbyte::class(word);
    while (len as usize) < word.len() {
        let current = crate::value::mbyte::class(&word[len as usize..]);
        let matches = if pass == 0 {
            current == kind
        } else {
            current != 0
        };
        if !(matches
            || eval
                && len <= cursor_offset
                && is_eval_item(word, len as usize, &mut len, &mut nesting, 1))
        {
            break;
        }
        len += reovim_base::mbyte::cluster_len(&word[len as usize..]) as i32;
    }
    Some((col, len as usize))
}

/// `find_ident_at_pos()`: where in line `lnum` of `window` the item that `flags` ask for starts, and
/// how many bytes it has. `None`, with an error message, when there is none.
/// 'iskeyword' always comes from the current buffer, even for another window.
pub fn find_ident_at_pos(
    window: LiveWindow<'_>,
    lnum: i32,
    start: i32,
    flags: i32,
) -> Option<(usize, usize)> {
    let buffer = window.buffer().expect("live w_buffer");
    let found = crate::storage::memline::with_stored_line(buffer, lnum, |line| {
        ident_in_line(line, start.max(0) as usize, flags)
    });
    if found.is_none() {
        crate::value::normal_mode::retired::callbacks::ident_missing(flags & STRING != 0);
    }
    found
}

/// A copy of the item under or after the cursor that `flags` ask for, and the byte of the line where
/// it starts. `None` when there is none.
pub fn ident_under_cursor(flags: i32) -> Option<(Vec<u8>, usize)> {
    let current = cursor();
    let (col, len) = find_ident_at_pos(crate::cursor::curwin(), current.line, current.col, flags)?;
    let buffer = crate::cursor::curbuf();
    let text = crate::storage::memline::with_stored_line(buffer, current.line, |line| {
        line[col..col + len].to_vec()
    });
    (len != 0).then_some((text, col))
}

/// Pure Safe Rust check that byte `offset` in `line` is not inside a C-style
/// string literal or comment (`/* ... */` or `//`).
pub(super) fn is_ident_bytes(line: &[u8], offset: usize) -> bool {
    let mut comment = false;
    let mut quote = 0u8;
    let mut prev = 0u8;
    for &c in line.iter().take(offset) {
        if c == 0 {
            break;
        }
        if quote != 0 {
            if prev != b'\\' && c == quote {
                quote = 0;
            }
        } else if comment {
            if prev == b'*' && c == b'/' {
                comment = false;
            }
        } else if matches!(c, b'\'' | b'"') {
            quote = c;
        } else if prev == b'/' {
            if c == b'/' {
                return false;
            }
            comment = c == b'*';
        }
        prev = c;
    }
    !comment && quote == 0
}

pub fn reovim_do_nv_ident(first: i32, second: i32) {
    let mut cmd = Command {
        character: first,
        next: second,
        ..Command::default()
    };
    nv_ident(&mut cmd);
}

/// `find_decl()`: moves the cursor to where `word`, as far as its first NUL, is declared.
pub fn find_decl(word: &[u8], local: bool, this_block: bool, mut flags: i32) -> bool {
    let word = &word[..memchr::memchr(0, word).unwrap_or(word.len())];
    let word_chars =
        crate::value::expression::text::is_word_char(reovim_base::mbyte::char_value(word));
    let mut pattern = Vec::with_capacity(word.len() + 6);
    pattern.extend_from_slice(br"\V");
    if word_chars {
        pattern.extend_from_slice(br"\<");
    }
    pattern.extend_from_slice(word);
    if word_chars {
        pattern.extend_from_slice(br"\>");
    }
    let origin = cursor();
    let wrap = reovim_base::option_values::WRAPSCAN.replace(false);
    let smart = reovim_base::option_values::SMARTCASE.replace(false);
    let mut inclusive = false;
    let paragraph_line;
    if !local || !textobject::findpar(&mut inclusive, BACKWARD, 1, i32::from(b'{'), false) {
        crate::value::normal_mode::retired::setpcmark();
        set_cursor_line(1);
        paragraph_line = 1;
    } else {
        paragraph_line = cursor().line;
        while cursor().line > 1 {
            if with_buf_line(crate::cursor::curbuf(), cursor().line, |line| {
                is_blank(line)
            }) {
                break;
            }
            update_cursor(|pos| pos.line -= 1);
        }
    }
    set_cursor_col(0);
    let mut candidate = None;
    let found = loop {
        let mut at = cursor();
        let found = crate::search::patterns::search_in_buffer(
            Some(crate::cursor::curwin()),
            crate::cursor::curbuf(),
            &mut at,
            FORWARD,
            &pattern,
            flags,
            2,
        ) != 0;
        set_cursor(at);
        if !found || cursor().line >= origin.line {
            if let Some(pos) = candidate {
                set_cursor(pos);
                break true;
            }
            break false;
        }
        if this_block {
            let travel = i64::from(origin.line - cursor().line + 1);
            let end = crate::search::patterns::find_match_limit(None, i32::from(b'}'), 2, travel);
            if let Some(end) = end
                && end.line < origin.line
            {
                set_cursor(end);
                continue;
            }
        }
        let current = cursor();
        let (comment, valid) = with_buf_line_cstr(crate::cursor::curbuf(), current.line, |line| {
            (
                crate::value::normal_mode::retired::callbacks::comment_leader(
                    core::ffi::CStr::from_bytes_until_nul(line).unwrap_or_default(),
                ),
                is_ident_bytes(line, current.col.max(0) as usize),
            )
        });
        if comment {
            update_cursor(|pos| pos.line += 1);
            set_cursor_col(0);
            continue;
        }
        if !valid && let Some(pos) = candidate {
            set_cursor(pos);
            break true;
        }
        if valid && !local {
            break true;
        }
        if valid && cursor().line >= paragraph_line {
            if let Some(pos) = candidate {
                set_cursor(pos);
            }
            break true;
        }
        candidate = valid.then(|| cursor());
        flags &= !0x100; // SEARCH_START
    };
    if found {
        set_curswant_later(true);
        crate::value::normal_mode::retired::reset_search_dir();
    } else {
        set_cursor(origin);
    }
    reovim_base::option_values::WRAPSCAN.set(wrap);
    reovim_base::option_values::SMARTCASE.set(smart);
    found
}

pub(super) fn nv_gd(oa: &mut OperatorArguments, next: i32, this_block: i32) {
    if !ident_under_cursor(IDENT)
        .is_some_and(|(word, _)| find_decl(&word, next == i32::from(b'd'), this_block != 0, 0x100))
    {
        clearopbeep(oa);
        return;
    }
    if crate::value::normal_mode::retired::callbacks::fdo_has(fdo_ids_table()[1])
        && reovim_base::editor_globals::key_typed()
        && oa.operation == OP_NOP
    {
        crate::value::normal_mode::retired::foldOpenCursor();
    }
    if crate::value::normal_mode::retired::callbacks::show_search_count() {
        reovim_base::editor_globals::set_clear_cmdline(true);
    }
}

// Build the keyword command while the selected text and 'keywordprg' are owned by
// the caller. Opening a terminal tab can run autocommands that replace either.
fn keyword_prefix(
    count: i32,
    program: &[u8],
    help: bool,
    ex: bool,
    word: &[u8],
    out: &mut Vec<u8>,
) -> Option<usize> {
    if help {
        out.extend_from_slice(b"help! ");
        return Some(0);
    }
    if ex {
        out.extend_from_slice(program);
        out.push(b' ');
        if count != 0 {
            out.extend_from_slice(count.to_string().as_bytes());
            out.push(b' ');
        }
        return Some(0);
    }
    let skip = word.iter().take_while(|&&b| b == b'-').count();
    if skip == word.len() {
        crate::value::normal_mode::retired::callbacks::ident_missing(false);
        return None;
    }
    let man = matches!(program, b"man" | b"man -s");
    if count != 0 && !man {
        out.extend_from_slice(format!(".,.+{}", count - 1).as_bytes());
    }
    crate::value::normal_mode::retired::do_cmdline_cmd(c"tabnew");
    out.extend_from_slice(b"terminal ");
    out.extend_from_slice(if count == 0 && program == b"man -s" {
        b"man"
    } else {
        program
    });
    out.push(b' ');
    if count != 0 && man {
        out.extend_from_slice(count.to_string().as_bytes());
        out.push(b' ');
    }
    Some(skip)
}

pub fn reovim_nv_ident(cap: &mut Command) {
    {
        let g = cap.character == i32::from(b'g');
        let key = if g { cap.next } else { cap.character };
        let key = if key == 0xa3 { i32::from(b'#') } else { key };
        let forward = key == i32::from(b'*');
        let searching = forward || key == i32::from(b'#');
        let keyword = key == i32::from(b'K');
        // The text, how many bytes of it are asked for, and the byte of the line where it starts.
        let mut selection = None;
        if keyword || matches!(key, 93 | 29) {
            if reovim_base::editor_globals::visual_active() {
                selection = visual_commands::visual_text(Some(cap));
                if selection.is_none() {
                    return;
                }
            }
            if checkclearopq(&mut cap.operator) {
                return;
            }
        }
        let selected = selection.is_some();
        let (mut bytes, len, start) = match selection {
            Some((text, size)) => (text, size, 0),
            None => match ident_under_cursor(if searching { IDENT | STRING } else { IDENT }) {
                Some((text, start)) => {
                    let len = text.len();
                    (text, len, start)
                }
                None => {
                    clearop(&mut cap.operator);
                    return;
                }
            },
        };
        let mut kp = crate::cursor::curbuf()
            .read_cstr_bytes(reovim_state::typed_refs::buf::KEYWORD_PROGRAM)
            .to_vec();
        if kp.is_empty() {
            kp.extend_from_slice(reovim_base::option_values::KEYWORDPRG.read().to_bytes());
        }
        let bang = kp == b":help!";
        let help = matches!(kp.as_slice(), b"" | b":he" | b":help" | b":help!");
        let ex = kp.starts_with(b":");
        if help && !bang {
            // A selection of blanks is no word only when nothing but blanks follows in the line.
            if is_blank(&bytes) {
                crate::value::normal_mode::retired::callbacks::ident_missing(false);
                return;
            }
        }
        bytes.truncate(len);
        let mut command = Vec::with_capacity(2 * len + 30 + kp.len());
        let mut skip = 0;
        if searching {
            crate::value::normal_mode::retired::setpcmark();
            set_cursor_col(start as i32);
            if !g
                && crate::value::expression::text::is_word_char(reovim_base::mbyte::char_value(
                    &bytes,
                ))
            {
                command.extend_from_slice(br"\<");
            }
            reovim_base::editor_globals::set_no_smartcase(true);
        } else if keyword {
            let Some(offset) = keyword_prefix(cap.count, &kp, help, ex, &bytes, &mut command)
            else {
                return;
            };
            if bytes.len() == offset {
                return;
            }
            skip = offset;
        } else if key == i32::from(b']') {
            command.extend_from_slice(b"tselect ");
        } else if crate::cursor::curbuf().read(reovim_state::typed_refs::buf::HELP) {
            command.extend_from_slice(b"help! ");
        } else if g {
            command.extend_from_slice(b"tjump ");
        } else if cap.count == 0 {
            command.extend_from_slice(b"tag ");
        } else {
            command.extend_from_slice(format!(":{}tag ", cap.count).as_bytes());
        }
        if keyword && bang && !selected {
            command.truncate(5);
        } else if keyword && !help {
            if ex {
                let argument = &bytes[skip..];
                let end = memchr::memchr(0, argument).unwrap_or(argument.len());
                command.extend_from_slice(&reovim_features::completion::escaped_file_name(
                    argument[..end].into(),
                    0,
                ));
            } else {
                command.extend_from_slice(&crate::value::expression::text::shellescape(
                    &bytes[skip..],
                    true,
                    true,
                ));
            }
        } else {
            let escapes: &[u8] = if searching {
                match (forward, crate::search::patterns::magic_set()) {
                    (true, true) => br"/.*~[^$\",
                    (true, false) => br"/^$\",
                    (false, true) => br"/?.*~[^$\",
                    (false, false) => br"/?^$\",
                }
            } else if keyword {
                b"\\|\"\n*?["
            } else if crate::cursor::curbuf()
                .read_cstr_bytes(reovim_state::typed_refs::buf::FILETYPE)
                == b"help"
            {
                b""
            } else {
                b"\\|\"\n["
            };
            // The source escapes the first byte of each cluster only. Composing
            // characters cannot match an ASCII escape, but a cluster may span ASCII.
            let mut i = 0;
            while i < len {
                if escapes.contains(&bytes[i]) {
                    command.push(b'\\');
                }
                let step = (crate::value::normal_mode::retired::callbacks::grapheme_cluster_len(
                    &bytes[i..len],
                    crate::value::mbyte::arabic_shaping(),
                ) as usize)
                    .max(1)
                    .min(len - i);
                command.extend_from_slice(&bytes[i..i + step]);
                i += step;
            }
        }
        if searching {
            if !g {
                let last = reovim_base::mbyte::previous_start(&bytes, bytes.len());
                if crate::value::expression::text::is_word_char(reovim_base::mbyte::char_value(
                    &bytes[last..],
                )) {
                    command.extend_from_slice(br"\>");
                }
            }
            let n = command.len();
            command.push(0);
            crate::input::history::init();
            let pattern = core::ffi::CStr::from_bytes_until_nul(&command).unwrap_or_default();
            crate::search::patterns::history(pattern, n);
            normal_search(
                cap,
                i32::from(if forward { b'/' } else { b'?' }),
                pattern,
                0,
                None,
            );
        } else {
            command.push(0);
            reovim_base::editor_globals::set_g_tag_at_cursor(1);
            crate::value::normal_mode::retired::do_cmdline_cmd(
                core::ffi::CStr::from_bytes_until_nul(&command).unwrap_or_default(),
            );
            reovim_base::editor_globals::set_g_tag_at_cursor(0);
            if keyword && !ex && !help {
                reovim_base::editor_globals::set_restart_edit(i32::from(b'i'));
                crate::value::normal_mode::retired::callbacks::keyword_terminal_map();
            }
        }
    }
}
pub(super) use reovim_nv_ident as nv_ident;
