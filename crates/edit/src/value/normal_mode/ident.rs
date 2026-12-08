//! Identifier, expression and WORD boundaries at a buffer position.
use super::*;
use crate::cursor::mouse::control::Command;
use crate::input::buffer::OperatorArguments;
use crate::value::textobject;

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

unsafe fn find_ident_at_pos(
    win: *mut c_void,
    lnum: i32,
    start: i32,
    text: *mut *mut u8,
    textcol: *mut i32,
    flags: i32,
) -> usize {
    unsafe {
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let line = crate::storage::memline::reovim_ml_get_buf(buffer, lnum);
        // 'iskeyword' always comes from the current buffer, even for another window.
        let chartab = field::<u64>(*crate::value::normal_mode::host::current_buf(), 5592_usize);
        let class = |p| {
            crate::unicode::reovim_mb_class(
                p,
                chartab,
                crate::input::edit::reovim_input_unicode_property,
            )
        };
        let width =
            |p: *const u8| crate::value::normal_mode::retired::callbacks::char_len(p.cast());
        let eval = flags & EVAL != 0;
        let mut pass = i32::from(flags & IDENT == 0);
        let mut col;
        let mut kind;
        loop {
            col = start;
            while *line.add(col as usize) != 0 {
                let p = line.add(col as usize);
                if eval && *p == b']' {
                    break;
                }
                kind = class(p);
                if kind != 0 && (pass == 1 || kind != 1) {
                    break;
                }
                col += width(p);
            }
            let p = line.add(col as usize);
            let mut nesting = i32::from(*p == b']');
            kind = if eval && nesting != 0 {
                class(c"a".as_ptr().cast())
            } else {
                class(p)
            };
            while col > 0 && kind != 0 {
                let mut prev = col - 1;
                prev -= crate::value::mbyte::reovim_utf_head_off(line, line.add(prev as usize));
                let p = line.add(prev as usize);
                let previous_kind = class(p);
                if kind != previous_kind
                    && (pass == 0 || previous_kind == 0 || flags & IDENT != 0)
                    && (!eval
                        || prev == 0
                        || !is_eval_item(
                            core::slice::from_raw_parts(line, (prev + 1) as usize),
                            prev as usize,
                            &mut prev,
                            &mut nesting,
                            -1,
                        ))
                {
                    break;
                }
                col = prev;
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
        let word = line.add(col as usize);
        if *word == 0 || (pass == 0 && kind != 2) {
            crate::value::normal_mode::retired::callbacks::ident_missing(flags & STRING != 0);
            return 0;
        }
        *text = word;
        if !textcol.is_null() {
            *textcol = col;
        }
        let cursor_offset = start - col;
        col = 0;
        let mut nesting = 0;
        kind = class(word);
        loop {
            let p = word.add(col as usize);
            if *p == 0 {
                break;
            }
            let current = class(p);
            let matches = if pass == 0 {
                current == kind
            } else {
                current != 0
            };
            if !(matches
                || eval
                    && col <= cursor_offset
                    && is_eval_item(
                        core::ffi::CStr::from_ptr(word.cast()).to_bytes(),
                        col as usize,
                        &mut col,
                        &mut nesting,
                        1,
                    ))
            {
                break;
            }
            col += width(word.add(col as usize));
        }
        col as usize
    }
}
export!(reovim_find_ident_at_pos,find_ident_at_pos,(win:*mut c_void,lnum:i32,start:i32,text:*mut *mut u8,textcol:*mut i32,flags:i32) -> usize);

pub(super) unsafe fn find_ident_under_cursor(
    text: *mut *mut u8,
    flags: i32,
    offset: *mut i32,
) -> usize {
    unsafe {
        let mut col = 0;
        let current = *cursor();
        let len = find_ident_at_pos(
            *crate::value::normal_mode::host::current_win(),
            current.line,
            current.col,
            text,
            if offset.is_null() {
                ptr::null_mut()
            } else {
                &mut col
            },
            flags,
        );
        if !offset.is_null() {
            *offset = (*cursor()).col - col;
        }
        len
    }
}
export!(reovim_find_ident_under_cursor,find_ident_under_cursor,(text:*mut *mut u8,flags:i32,offset:*mut i32) -> usize);

unsafe fn is_ident(line: *const u8, offset: i32) -> bool {
    unsafe {
        let mut comment = false;
        let mut quote = 0;
        let mut prev = 0;
        for i in 0..offset {
            let c = *line.add(i as usize);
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
}
export!(reovim_is_ident,is_ident,(line:*const u8,offset:i32) -> bool);

unsafe fn do_nv_ident(first: i32, second: i32) {
    unsafe {
        let mut operator = crate::cursor::mouse::control::empty_operator_arguments();
        let mut cmd = Command {
            operator: &mut operator,
            character: first,
            next: second,
            ..Command::default()
        };
        nv_ident(&mut cmd);
    }
}
export!(reovim_do_nv_ident,do_nv_ident,(first:i32,second:i32) -> ());

unsafe fn find_decl(
    word: *mut u8,
    len: usize,
    local: bool,
    this_block: bool,
    mut flags: i32,
) -> bool {
    unsafe {
        // Preserve the spelling before moving the cursor, which can replace the cached line.
        let word_chars = crate::value::normal_mode::retired::vim_iswordp(word);
        let mut pattern = Vec::with_capacity(len + 7);
        pattern.extend_from_slice(br"\V");
        if word_chars {
            pattern.extend_from_slice(br"\<");
        }
        let input = core::slice::from_raw_parts(word, len);
        pattern.extend_from_slice(&input[..input.iter().position(|&c| c == 0).unwrap_or(len)]);
        if word_chars {
            pattern.extend_from_slice(br"\>");
        }
        pattern.push(0);
        let origin = *cursor();
        let wrap = (&raw mut (*crate::value::textobject_retired::p_ws())).replace(0);
        let smart = crate::search::patterns::retired::smartcase()
            .cast_mut()
            .replace(0);
        let mut inclusive = false;
        let paragraph_line;
        if !local
            || !textobject::reovim_findpar(&mut inclusive, BACKWARD, 1, i32::from(b'{'), false)
        {
            crate::value::normal_mode::retired::setpcmark();
            (*cursor()).line = 1;
            paragraph_line = 1;
        } else {
            paragraph_line = (*cursor()).line;
            while (*cursor()).line > 1 {
                let mut p =
                    (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast::<u8>();
                while matches!(*p, b' ' | b'\t') {
                    p = p.add(1);
                }
                if *p == 0 {
                    break;
                }
                (*cursor()).line -= 1;
            }
        }
        (*cursor()).col = 0;
        let mut candidate = None;
        let found = loop {
            let matched = crate::search::patterns::reovim_searchit(
                *crate::value::normal_mode::host::current_win(),
                *crate::value::normal_mode::host::current_buf(),
                cursor(),
                ptr::null_mut(),
                FORWARD,
                pattern.as_mut_ptr(),
                pattern.len() - 1,
                1,
                flags,
                2,
                ptr::null_mut(),
            ) != 0
                && (*cursor()).line < origin.line;
            if !matched {
                if let Some(pos) = candidate {
                    *cursor() = pos;
                    break true;
                }
                break false;
            }
            if this_block {
                let travel = i64::from(origin.line - (*cursor()).line + 1);
                let end = crate::search::patterns::reovim_findmatchlimit(
                    ptr::null_mut(),
                    i32::from(b'}'),
                    2,
                    travel,
                );
                if !end.is_null() && (*end).line < origin.line {
                    *cursor() = *end;
                    continue;
                }
            }
            if crate::value::normal_mode::retired::callbacks::comment_leader(
                (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast(),
            ) {
                (*cursor()).line += 1;
                (*cursor()).col = 0;
                continue;
            }
            let valid = is_ident(
                (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast(),
                (*cursor()).col,
            );
            if !valid && let Some(pos) = candidate {
                *cursor() = pos;
                break true;
            }
            if valid && !local {
                break true;
            }
            if valid && (*cursor()).line >= paragraph_line {
                if let Some(pos) = candidate {
                    *cursor() = pos;
                }
                break true;
            }
            candidate = valid.then(|| *cursor());
            flags &= !0x100; // SEARCH_START
        };
        if found {
            set_curswant_later(true);
            crate::value::normal_mode::retired::reset_search_dir();
        } else {
            *cursor() = origin;
        }
        (*crate::value::textobject_retired::p_ws()) = wrap;
        *crate::search::patterns::retired::smartcase().cast_mut() = smart;
        found
    }
}
export!(reovim_find_decl,find_decl,(word:*mut u8,len:usize,local:bool,this_block:bool,flags:i32)->bool);

pub(super) unsafe fn nv_gd(oa: *mut OperatorArguments, next: i32, this_block: i32) {
    unsafe {
        let mut word = ptr::null_mut();
        let len = find_ident_under_cursor(&mut word, IDENT, ptr::null_mut());
        if len == 0 || !find_decl(word, len, next == i32::from(b'd'), this_block != 0, 0x100) {
            clearopbeep(oa.cast());
            return;
        }
        if crate::value::normal_mode::retired::callbacks::fdo_has(
            *crate::value::normal_mode::host::fdo_ids().add(1),
        ) && crate::value::normal_mode::retired::callbacks::key_typed()
            && (*oa).operation == OP_NOP
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
        if crate::value::normal_mode::retired::callbacks::show_search_count() {
            reovim_base::editor_globals::set_clear_cmdline(true);
        }
    }
}
export!(reovim_nv_gd,nv_gd,(oa:*mut OperatorArguments,next:i32,this_block:i32)->());

// Build the keyword command while the selected text and 'keywordprg' are owned by
// the caller. Opening a terminal tab can run autocommands that replace either.
unsafe fn keyword_prefix(
    count: i32,
    program: &[u8],
    help: bool,
    ex: bool,
    word: &[u8],
    out: &mut Vec<u8>,
) -> Option<usize> {
    unsafe {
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
        crate::value::normal_mode::retired::do_cmdline_cmd(c"tabnew".as_ptr().cast());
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
}

#[allow(clippy::too_many_arguments)]
unsafe fn nv_k_getcmd(
    cap: *mut Command,
    kp: *const u8,
    help: bool,
    ex: bool,
    word: *mut *mut u8,
    n: usize,
    buf: *mut u8,
    size: usize,
    used: *mut usize,
) -> usize {
    unsafe {
        let program = core::ffi::CStr::from_ptr(kp.cast()).to_bytes().to_vec();
        let bytes = core::slice::from_raw_parts(*word, n).to_vec();
        let mut prefix = Vec::new();
        let Some(skip) = keyword_prefix((*cap).count, &program, help, ex, &bytes, &mut prefix)
        else {
            *word = (*word).wrapping_add(n);
            crate::allocation::reovim_xfree(buf.cast());
            return 0;
        };
        // nv_ident reserves twice the selected byte count plus the program and numeric prefix.
        debug_assert!(prefix.len() < size);
        ptr::copy_nonoverlapping(prefix.as_ptr(), buf, prefix.len());
        *buf.add(prefix.len()) = 0;
        *used = prefix.len();
        *word = (*word).wrapping_add(skip);
        n - skip
    }
}
export!(reovim_nv_K_getcmd,nv_k_getcmd,(cap:*mut Command,kp:*const u8,help:bool,ex:bool,word:*mut *mut u8,n:usize,buf:*mut u8,size:usize,used:*mut usize)->usize);

pub(super) unsafe fn nv_ident(cap: *mut Command) {
    unsafe {
        use core::ffi::CStr;
        let g = (*cap).character == i32::from(b'g');
        let key = if g { (*cap).next } else { (*cap).character };
        let key = if key == 0xa3 { i32::from(b'#') } else { key };
        let forward = key == i32::from(b'*');
        let searching = forward || key == i32::from(b'#');
        let keyword = key == i32::from(b'K');
        let mut p = ptr::null_mut();
        let mut len = 0;
        if keyword || matches!(key, 93 | 29) {
            if *crate::value::normal_mode::host::visual_active()
                && !visual_commands::get_visual_text(cap, &mut p, &mut len)
            {
                return;
            }
            if checkclearopq((*cap).operator.cast()) {
                return;
            }
        }
        let selected = !p.is_null();
        if !selected {
            let mut offset = 0;
            len = find_ident_under_cursor(
                &mut p,
                if searching { IDENT | STRING } else { IDENT },
                &mut offset,
            );
            if len == 0 {
                clearop((*cap).operator.cast());
                return;
            }
        }
        let local: *const u8 = load(*crate::value::normal_mode::host::current_buf(), 10536_usize);
        let kp = CStr::from_ptr(
            if *local == 0 {
                *crate::value::normal_mode::host::keywordprg()
            } else {
                local
            }
            .cast(),
        )
        .to_bytes()
        .to_vec();
        let bang = kp == b":help!";
        let help = matches!(kp.as_slice(), b"" | b":he" | b":help" | b":help!");
        let ex = kp.starts_with(b":");
        if help && !bang {
            let mut first = p;
            while matches!(*first, b' ' | b'\t') {
                first = first.add(1);
            }
            if *first == 0 {
                crate::value::normal_mode::retired::callbacks::ident_missing(false);
                return;
            }
        }
        let bytes = core::slice::from_raw_parts(p, len).to_vec();
        let mut command = Vec::with_capacity(2 * len + 30 + kp.len());
        let mut skip = 0;
        if searching {
            crate::value::normal_mode::retired::setpcmark();
            (*cursor()).col = p
                .offset_from((crate::value::normal_mode::retired::get_cursor_line_ptr)().cast())
                as i32;
            if !g && crate::value::normal_mode::retired::vim_iswordp(p) {
                command.extend_from_slice(br"\<");
            }
            reovim_base::editor_globals::set_no_smartcase(true);
        } else if keyword {
            let Some(offset) = keyword_prefix((*cap).count, &kp, help, ex, &bytes, &mut command)
            else {
                return;
            };
            if bytes.len() == offset {
                return;
            }
            skip = offset;
        } else if key == i32::from(b']') {
            command.extend_from_slice(b"tselect ");
        } else if reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::HELP)
        {
            command.extend_from_slice(b"help! ");
        } else if g {
            command.extend_from_slice(b"tjump ");
        } else if (*cap).count == 0 {
            command.extend_from_slice(b"tag ");
        } else {
            command.extend_from_slice(format!(":{}tag ", (*cap).count).as_bytes());
        }
        if keyword && bang && !selected {
            command.truncate(5);
        } else if keyword && !help {
            let mut argument = bytes[skip..].to_vec();
            argument.push(0);
            let escaped = if ex {
                crate::completion::reovim_vim_strsave_fnameescape(argument.as_ptr(), 0)
            } else {
                crate::value::expression::text::reovim_vim_strsave_shellescape(
                    argument.as_ptr(),
                    true,
                    true,
                )
            };
            command.extend_from_slice(CStr::from_ptr(escaped.cast()).to_bytes());
            crate::allocation::reovim_xfree(escaped.cast());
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
            } else if CStr::from_ptr(load(
                *crate::value::normal_mode::host::current_buf(),
                crate::value::window::BUFFER_FILETYPE,
            ))
            .to_bytes()
                == b"help"
            {
                b""
            } else {
                b"\\|\"\n["
            };
            // The source escapes the first byte of each cluster only. Composing
            // characters cannot match an ASCII escape, but a cluster may span ASCII.
            let mut terminated = bytes;
            terminated.push(0);
            let mut i = 0;
            while i < len {
                if escapes.contains(&terminated[i]) {
                    command.push(b'\\');
                }
                let step = (crate::value::normal_mode::retired::callbacks::char_len(
                    terminated.as_ptr().add(i).cast(),
                ) as usize)
                    .max(1)
                    .min(len - i);
                command.extend_from_slice(&terminated[i..i + step]);
                i += step;
            }
        }
        if searching {
            if !g {
                let base = (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast::<u8>();
                let end = p.add(len);
                let last = if end > base {
                    let prev = end.sub(1);
                    prev.sub(crate::value::mbyte::reovim_utf_head_off(base, prev) as usize)
                } else {
                    end
                };
                if crate::value::normal_mode::retired::vim_iswordp(last) {
                    command.extend_from_slice(br"\>");
                }
            }
            let n = command.len();
            command.push(0);
            crate::input::reovim_init_history();
            crate::search::patterns::history(command.as_mut_ptr(), n);
            normal_search(
                cap.cast(),
                i32::from(if forward { b'/' } else { b'?' }),
                command.as_mut_ptr().cast(),
                n,
                0,
                ptr::null_mut(),
            );
        } else {
            command.push(0);
            reovim_base::editor_globals::set_g_tag_at_cursor(1);
            crate::value::normal_mode::retired::do_cmdline_cmd(command.as_ptr());
            reovim_base::editor_globals::set_g_tag_at_cursor(0);
            if keyword && !ex && !help {
                reovim_base::editor_globals::set_restart_edit(i32::from(b'i'));
                crate::value::normal_mode::retired::callbacks::keyword_terminal_map();
            }
        }
    }
}
export!(reovim_nv_ident,nv_ident,(cap:*mut Command)->());
