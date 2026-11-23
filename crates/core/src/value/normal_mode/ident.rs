//! Identifier, expression and WORD boundaries at a buffer position.
use super::*;
use crate::cursor::mouse::control::Command;
use crate::input::buffer::OperatorArguments;

const IDENT: i32 = 1;
const STRING: i32 = 2;
const EVAL: i32 = 4;

unsafe fn find_is_eval_item(
    _: &NormalHost,
    p: *const u8,
    col: *mut i32,
    nesting: *mut i32,
    dir: i32,
) -> bool {
    unsafe {
        let (open, close) = if dir < 0 { (b']', b'[') } else { (b'[', b']') };
        if *p == open {
            *nesting += 1;
        }
        if *nesting > 0 {
            if *p == close {
                *nesting -= 1;
            }
            return true;
        }
        if *p == b'.' {
            return true;
        }
        let arrow = if dir < 0 {
            *p == b'>' && *p.sub(1) == b'-'
        } else {
            *p == b'-' && *p.add(1) == b'>'
        };
        if arrow {
            *col += dir;
        }
        arrow
    }
}
export!(reovim_find_is_eval_item,find_is_eval_item,(p:*const u8,col:*mut i32,nesting:*mut i32,dir:i32) -> bool);

unsafe fn find_ident_at_pos(
    h: &NormalHost,
    win: *mut c_void,
    lnum: i32,
    start: i32,
    text: *mut *mut u8,
    textcol: *mut i32,
    flags: i32,
) -> usize {
    unsafe {
        let messages = &*h.messages;
        let screen = &*messages.screen;
        let buffer = load(win, (*screen.windows).win_buffer);
        let line = crate::storage::memline::reovim_ml_get_buf(
            buffer,
            lnum,
            (*(*screen.status).storage_buffer).memline,
        );
        // 'iskeyword' always comes from the current buffer, even for another window.
        let chartab = field::<u64>(*h.current_buf, h.buf_keyword_table);
        let class = |p| {
            crate::unicode::reovim_mb_class(
                p,
                chartab,
                crate::input::edit::reovim_input_unicode_property,
            )
        };
        let width = |p: *const u8| (h.utfc_ptr2len)(p.cast());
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
                prev -= crate::value::mbyte::reovim_utf_head_off(
                    line,
                    line.add(prev as usize),
                    messages.mbyte,
                );
                let p = line.add(prev as usize);
                let previous_kind = class(p);
                if kind != previous_kind
                    && (pass == 0 || previous_kind == 0 || flags & IDENT != 0)
                    && (!eval || prev == 0 || !find_is_eval_item(h, p, &mut prev, &mut nesting, -1))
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
            (h.ident_missing)(flags & STRING != 0);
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
                    && find_is_eval_item(h, p, &mut col, &mut nesting, 1))
            {
                break;
            }
            col += width(word.add(col as usize));
        }
        col as usize
    }
}
export!(reovim_find_ident_at_pos,find_ident_at_pos,(win:*mut c_void,lnum:i32,start:i32,text:*mut *mut u8,textcol:*mut i32,flags:i32) -> usize);

unsafe fn find_ident_under_cursor(
    h: &NormalHost,
    text: *mut *mut u8,
    flags: i32,
    offset: *mut i32,
) -> usize {
    unsafe {
        let mut col = 0;
        let current = *cursor(h);
        let len = find_ident_at_pos(
            h,
            *h.current_win,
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
            *offset = (*cursor(h)).col - col;
        }
        len
    }
}
export!(reovim_find_ident_under_cursor,find_ident_under_cursor,(text:*mut *mut u8,flags:i32,offset:*mut i32) -> usize);

unsafe fn is_ident(_: &NormalHost, line: *const u8, offset: i32) -> bool {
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

unsafe fn do_nv_ident(h: &NormalHost, first: i32, second: i32) {
    unsafe {
        let mut operator: OperatorArguments = core::mem::zeroed();
        let mut cmd: Command = core::mem::zeroed();
        cmd.operator = &mut operator;
        cmd.character = first;
        cmd.next = second;
        (h.nv_ident)(&mut cmd);
    }
}
export!(reovim_do_nv_ident,do_nv_ident,(first:i32,second:i32) -> ());
