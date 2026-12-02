//! Visual selection, text-object dispatch and put over an active selection.
use super::*;
use crate::cursor::{mouse::control::Command, viewport};
use crate::input::register;
use crate::value::textobject;

const VISUAL_LINE: i32 = b'V' as i32;
const VISUAL_CHAR: i32 = b'v' as i32;
const PUT_FIXINDENT: i32 = 1;
const PUT_CURSEND: i32 = 2;
const PUT_LINE: i32 = 8;
const PUT_LINE_SPLIT: i32 = 16;
const PUT_LINE_FORWARD: i32 = 32;
const PUT_BLOCK_INNER: i32 = 64;

pub(super) unsafe fn nv_visual(h: &NormalHost, cap: *mut Command) {
    unsafe {
        if (*cap).character == CTRL_Q {
            (*cap).character = CTRL_V;
        }
        let oa = (*cap).operator;
        let mode = (*cap).character;
        if (*oa).operation != OP_NOP {
            (*oa).force = mode;
            *h.motion_force() = mode;
            *h.finish_op() = false;
            return;
        }
        *h.visual_select() = (*cap).argument != 0;
        if *h.visual_active() {
            if *h.visual_mode() == mode {
                end_visual_mode(h);
            } else {
                *h.visual_mode() = mode;
                crate::value::normal_mode::retired::callbacks::show_mode();
                crate::value::normal_mode::retired::may_trigger_modechanged();
            }
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
            return;
        }
        let ops = &*h.ops();
        if (*cap).count > 0 && *ops.resel_visual_mode() != 0 {
            let view = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            *h.visual() = *cursor(h);
            *h.visual_active() = true;
            *h.visual_reselect() = 1;
            if (*cap).argument == 0 {
                may_start_select(h, i32::from(b'c'));
            }
            crate::value::normal_mode::retired::setmouse();
            if *(&raw const crate::startup::globals_retired::p_smd).cast::<i32>() != 0
                && *(*h.messages()).silent() == 0
            {
                *(&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>() = true;
            }
            let count = (*cap).count;
            let lines = *ops.resel_visual_line_count();
            if *ops.resel_visual_mode() != i32::from(b'v') || lines > 1 {
                (*cursor(h)).line = (*cursor(h))
                    .line
                    .wrapping_add(lines.wrapping_mul(count).wrapping_sub(1));
                crate::value::normal_mode::retired::callbacks::check_cursor_cb();
            }
            *h.visual_mode() = *ops.resel_visual_mode();
            let want = field::<i32>(*h.current_win(), 148_usize);
            let col = *ops.resel_visual_vcol();
            if *h.visual_mode() == i32::from(b'v') {
                if lines <= 1 {
                    viewport::reovim_update_curswant_force(view);
                    *want = (*want)
                        .wrapping_add(col.wrapping_mul(count))
                        .wrapping_sub(i32::from(**h.selection() != b'e'));
                } else {
                    *want = col;
                }
                crate::value::normal_mode::retired::callbacks::col_advance(*want);
            }
            if col == MAXCOL {
                *want = MAXCOL;
                crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            } else if *h.visual_mode() == CTRL_V {
                let line = (*cursor(h)).line;
                (*cursor(h)).line = (*h.visual()).line;
                viewport::reovim_update_curswant_force(view);
                *want = (*want)
                    .wrapping_add(col.wrapping_mul(count))
                    .wrapping_sub(1);
                (*cursor(h)).line = line;
                if **h.selection() == b'e' {
                    *want = (*want).wrapping_add(1);
                }
                crate::value::normal_mode::retired::callbacks::col_advance(*want);
            } else {
                set_curswant_later(h, true);
            }
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
        } else {
            if (*cap).argument == 0 {
                may_start_select(h, i32::from(b'c'));
            }
            n_start_visual_mode(h, mode);
            if *h.visual_mode() != i32::from(b'V') && **h.selection() == b'e' {
                (*cap).count_one += 1;
            } else {
                *h.visual_select_exclu_adj() = false;
            }
            if (*cap).count > 0 {
                (*cap).count_one -= 1;
                if (*cap).count_one > 0 {
                    if *h.visual_mode() == i32::from(b'v') || *h.visual_mode() == CTRL_V {
                        nv_right(h, cap.cast());
                    } else if *h.visual_mode() == i32::from(b'V') {
                        nv_down(h, cap.cast());
                    }
                }
            }
        }
    }
}
export!(reovim_nv_visual,nv_visual,(cap:*mut Command)->());

pub(super) unsafe fn get_visual_text(
    h: &NormalHost,
    cap: *mut Command,
    out: *mut *mut u8,
    length: *mut usize,
) -> bool {
    unsafe {
        if *h.visual_mode() != i32::from(b'V') {
            unadjust_for_sel(h);
        }
        let cur = cursor(h);
        if (*h.visual()).line != (*cur).line {
            if !cap.is_null() {
                clearopbeep(h, (*cap).operator.cast());
            }
            return false;
        }
        if *h.visual_mode() == i32::from(b'V') {
            *out = (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast();
            *length = (crate::value::normal_mode::retired::get_cursor_line_len)() as usize;
        } else {
            let (first, last) =
                if ((*cur).col, (*cur).extra) < ((*h.visual()).col, (*h.visual()).extra) {
                    (cur, h.visual())
                } else {
                    (h.visual(), cur)
                };
            *out = crate::value::normal_mode::retired::ml_get_pos(first);
            *length = if **out == 0 {
                0
            } else {
                let diff = ((*last).col - (*first).col) as usize;
                diff + crate::value::normal_mode::retired::callbacks::char_len(
                    (*out).add(diff).cast(),
                ) as usize
            };
        }
        reset_visual_and_resel(h);
        true
    }
}
export!(reovim_get_visual_text,get_visual_text,(cap:*mut Command,out:*mut *mut u8,length:*mut usize)->bool);

pub(super) unsafe fn nv_object(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let count = (*cap).count_one;
        let include = (*cap).character != i32::from(b'i');
        let op = (*cap).operator.cast();
        let saved = field::<*const u8>(*h.current_buf(), 10568_usize)
            .replace(c"(:),{:},[:],<:>".as_ptr().cast());
        let ok = match u8::try_from((*cap).next) {
            Ok(c @ (b'w' | b'W')) => {
                textobject::reovim_current_word(op, count, include, c == b'W') != 0
            }
            Ok(c @ (b'b' | b'(' | b')' | b'B' | b'{' | b'}' | b'[' | b']' | b'<' | b'>')) => {
                let (a, b) = match c {
                    b'b' | b'(' | b')' => (b'(', b')'),
                    b'B' | b'{' | b'}' => (b'{', b'}'),
                    b'[' | b']' => (b'[', b']'),
                    _ => (b'<', b'>'),
                };
                textobject::reovim_current_block(op, count, include, i32::from(a), i32::from(b))
                    != 0
            }
            Ok(b't') => {
                (*cap).result |= 2;
                textobject::reovim_current_tagblock(op, count, include) != 0
            }
            Ok(b'p') => textobject::reovim_current_par(op, count, include, i32::from(b'p')) != 0,
            Ok(b's') => textobject::reovim_current_sent(op, count, include) != 0,
            Ok(b'"' | b'\'' | b'`') => {
                textobject::reovim_current_quote(op, count, include, (*cap).next)
            }
            _ => false,
        };
        *field::<*const u8>(*h.current_buf(), 10568_usize) = saved;
        if !ok {
            clearopbeep(h, op);
        }
        let _view = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        crate::cursor::reovim_adjust_cursor_col(crate::cursor::hosts::cursor());
        set_curswant_later(h, true);
    }
}
export!(reovim_nv_object,nv_object,(cap:*mut Command)->());

pub(super) unsafe fn nv_put_opt(h: &NormalHost, cap: *mut Command, fix_indent: bool) {
    unsafe {
        let oa = (*cap).operator;
        let m = &*h.messages();
        let reg = &*crate::input::hosts::register();
        let put = &*crate::input::register::reg_hf::put_host();
        let ops = &*h.ops();
        let fold_offset =
            (*(*crate::fold::retired::reovim_fold_query_host.control()).tree()).enabled();
        let saved_fold = load::<i32>(*h.current_win(), fold_offset);
        if (*oa).operation != OP_NOP {
            if (*oa).operation == OP_DELETE && (*cap).character == i32::from(b'p') {
                clearop(h, oa.cast());
                crate::value::normal_mode::retired::nv_diffgetput(
                    true,
                    (*cap).operator_count as usize,
                );
            } else {
                clearopbeep(h, oa.cast());
            }
            return;
        }
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            let start = load::<Position>(*h.current_buf(), 11224_usize);
            if (*cursor(h)).line != start.line {
                clearopbeep(h, oa.cast());
                return;
            }
            (*cursor(h)).col = start.col;
            (*cap).character = i32::from(b'P');
        }
        // All put command and register names are single-byte ASCII.
        let cmd = (*cap).character as u8;
        let next = (*cap).next;
        let mut flags = if fix_indent { PUT_FIXINDENT } else { 0 };
        let mut dir = if fix_indent {
            if cmd == b']' && next == i32::from(b'p') {
                FORWARD
            } else {
                BACKWARD
            }
        } else if cmd == b'P' || (matches!(cmd, b'g' | b'z') && next == i32::from(b'P')) {
            BACKWARD
        } else {
            FORWARD
        };
        prep_redo_cmd(h, cap.cast());
        if cmd == b'g' {
            flags |= PUT_CURSEND;
        } else if cmd == b'z' {
            flags |= PUT_BLOCK_INNER;
        }
        let mut saved = ptr::null_mut();
        let mut empty = false;
        let visual = *h.visual_active();
        if visual {
            let name = (*oa).register;
            let clip = matches!(u8::try_from(name), Ok(b'+' | b'*'))
                && crate::input::clipboard::unnamed_clipboard_active();
            if matches!(u8::try_from(name), Ok(0 | b'"' | b'-' | b'0'..=b'9')) || clip {
                saved = register::reovim_copy_register(name, reg);
            }
            *field::<i32>(*h.current_win(), fold_offset) = 0;
            if !*h.visual_active() || *h.visual_mode() == VISUAL_LINE || name != i32::from(b'.') {
                (*cap).character = i32::from(b'd');
                (*cap).next = 0;
                (*oa).register = if cmd == b'P' { i32::from(b'_') } else { 0 };
                *m.silent() += 1;
                nv_operator(h, cap.cast());
                crate::value::operators::reovim_do_pending_operator(cap.cast(), 0, false, ops);
                empty = load::<i32>(*h.current_buf(), 40_usize) & 1 != 0;
                *m.silent() -= 1;
                (*oa).register = name;
            }
            match *h.visual_mode() {
                VISUAL_LINE => flags |= PUT_LINE,
                VISUAL_CHAR => flags |= PUT_LINE_SPLIT,
                CTRL_V if dir == FORWARD => flags |= PUT_LINE_FORWARD,
                _ => {}
            }
            let start = load::<Position>(*h.current_buf(), 7704_usize);
            let cursor_before_start = if *h.visual_mode() == VISUAL_LINE {
                (*cursor(h)).line < start.line
            } else {
                (*cursor(h)).col < start.col
            };
            dir = if cursor_before_start {
                FORWARD
            } else {
                BACKWARD
            };
            *h.visual_active() = true;
        }
        register::put::reovim_do_put((*oa).register, saved, dir, (*cap).count_one, flags, put);
        if !saved.is_null() {
            register::reovim_free_register(saved, reg);
            crate::allocation::reovim_xfree(saved.cast(), m.allocation());
        }
        if visual {
            if saved_fold != 0 {
                *field::<i32>(*h.current_win(), fold_offset) = 1;
            }
            let b = *h.current_buf();
            *field::<Position>(b, 1424_usize) = load(b, 7704_usize);
            let end = field::<Position>(b, 1436_usize);
            *end = load(b, 7728_usize);
            if **h.selection() == b'e' {
                (crate::storage::memline::native::inc)(end);
            }
        }
        let mem = (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
            .cast::<crate::storage::memline::Host>();
        if empty && *crate::storage::memline::reovim_ml_get(line_count(h), mem) == 0 {
            crate::storage::memline::reovim_ml_delete_current(line_count(h), 1, mem);
            crate::storage::change::reovim_change_deleted(
                *h.current_buf(),
                line_count(h) + 1,
                1,
                (&raw const crate::storage::change::retired::reovim_storage_change_host),
            );
            if (*cursor(h)).line > line_count(h) {
                (*cursor(h)).line = line_count(h);
                crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            }
        }
        (crate::value::operators::retired::reovim_ops_auto_format)();
    }
}
export!(reovim_nv_put_opt,nv_put_opt,(cap:*mut Command,fix_indent:bool)->());
