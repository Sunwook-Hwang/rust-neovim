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

pub(super) unsafe fn nv_visual(cap: *mut Command) {
    unsafe {
        if (*cap).character == CTRL_Q {
            (*cap).character = CTRL_V;
        }
        let oa = (*cap).operator;
        let mode = (*cap).character;
        if (*oa).operation != OP_NOP {
            (*oa).force = mode;
            *crate::value::normal_mode::host::motion_force() = mode;
            *crate::value::normal_mode::host::finish_op() = false;
            return;
        }
        *crate::value::normal_mode::host::visual_select() = (*cap).argument != 0;
        if *crate::value::normal_mode::host::visual_active() {
            if *crate::value::normal_mode::host::visual_mode() == mode {
                end_visual_mode();
            } else {
                *crate::value::normal_mode::host::visual_mode() = mode;
                crate::value::normal_mode::retired::callbacks::show_mode();
                crate::value::normal_mode::retired::may_trigger_modechanged();
            }
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
            return;
        }
        if (*cap).count > 0 && *crate::value::operators::retired::ops_hf::resel_visual_mode() != 0 {
            *crate::value::normal_mode::host::visual() = *cursor();
            *crate::value::normal_mode::host::visual_active() = true;
            *crate::value::normal_mode::host::visual_reselect() = 1;
            if (*cap).argument == 0 {
                may_start_select(i32::from(b'c'));
            }
            crate::value::normal_mode::retired::setmouse();
            if *crate::startup::globals_retired::p_smd
                .get()
                .cast_const()
                .cast::<i32>()
                != 0
                && *crate::message::host::silent() == 0
            {
                *crate::startup::globals_retired::redraw_cmdline
                    .get()
                    .cast::<bool>() = true;
            }
            let count = (*cap).count;
            let lines = *crate::value::operators::retired::ops_hf::resel_visual_line_count();
            if *crate::value::operators::retired::ops_hf::resel_visual_mode() != i32::from(b'v')
                || lines > 1
            {
                (*cursor()).line = (*cursor())
                    .line
                    .wrapping_add(lines.wrapping_mul(count).wrapping_sub(1));
                crate::value::normal_mode::retired::callbacks::check_cursor_cb();
            }
            *crate::value::normal_mode::host::visual_mode() =
                *crate::value::operators::retired::ops_hf::resel_visual_mode();
            let want = field::<i32>(*crate::value::normal_mode::host::current_win(), 148_usize);
            let col = *crate::value::operators::retired::ops_hf::resel_visual_vcol();
            if *crate::value::normal_mode::host::visual_mode() == i32::from(b'v') {
                if lines <= 1 {
                    viewport::reovim_update_curswant_force();
                    *want = (*want)
                        .wrapping_add(col.wrapping_mul(count))
                        .wrapping_sub(i32::from(
                            **crate::value::normal_mode::host::selection() != b'e',
                        ));
                } else {
                    *want = col;
                }
                crate::value::normal_mode::retired::callbacks::col_advance(*want);
            }
            if col == MAXCOL {
                *want = MAXCOL;
                crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            } else if *crate::value::normal_mode::host::visual_mode() == CTRL_V {
                let line = (*cursor()).line;
                (*cursor()).line = (*crate::value::normal_mode::host::visual()).line;
                viewport::reovim_update_curswant_force();
                *want = (*want)
                    .wrapping_add(col.wrapping_mul(count))
                    .wrapping_sub(1);
                (*cursor()).line = line;
                if **crate::value::normal_mode::host::selection() == b'e' {
                    *want = (*want).wrapping_add(1);
                }
                crate::value::normal_mode::retired::callbacks::col_advance(*want);
            } else {
                set_curswant_later(true);
            }
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
        } else {
            if (*cap).argument == 0 {
                may_start_select(i32::from(b'c'));
            }
            n_start_visual_mode(mode);
            if *crate::value::normal_mode::host::visual_mode() != i32::from(b'V')
                && **crate::value::normal_mode::host::selection() == b'e'
            {
                (*cap).count_one += 1;
            } else {
                *crate::value::normal_mode::host::visual_select_exclu_adj() = false;
            }
            if (*cap).count > 0 {
                (*cap).count_one -= 1;
                if (*cap).count_one > 0 {
                    if *crate::value::normal_mode::host::visual_mode() == i32::from(b'v')
                        || *crate::value::normal_mode::host::visual_mode() == CTRL_V
                    {
                        nv_right(cap.cast());
                    } else if *crate::value::normal_mode::host::visual_mode() == i32::from(b'V') {
                        nv_down(cap.cast());
                    }
                }
            }
        }
    }
}
export!(reovim_nv_visual,nv_visual,(cap:*mut Command)->());

pub(super) unsafe fn get_visual_text(
    cap: *mut Command,
    out: *mut *mut u8,
    length: *mut usize,
) -> bool {
    unsafe {
        if *crate::value::normal_mode::host::visual_mode() != i32::from(b'V') {
            unadjust_for_sel();
        }
        let cur = cursor();
        if (*crate::value::normal_mode::host::visual()).line != (*cur).line {
            if !cap.is_null() {
                clearopbeep((*cap).operator.cast());
            }
            return false;
        }
        if *crate::value::normal_mode::host::visual_mode() == i32::from(b'V') {
            *out = (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast();
            *length = (crate::value::normal_mode::retired::get_cursor_line_len)() as usize;
        } else {
            let (first, last) = if ((*cur).col, (*cur).extra)
                < (
                    (*crate::value::normal_mode::host::visual()).col,
                    (*crate::value::normal_mode::host::visual()).extra,
                ) {
                (cur, crate::value::normal_mode::host::visual())
            } else {
                (crate::value::normal_mode::host::visual(), cur)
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
        reset_visual_and_resel();
        true
    }
}
export!(reovim_get_visual_text,get_visual_text,(cap:*mut Command,out:*mut *mut u8,length:*mut usize)->bool);

pub(super) unsafe fn nv_object(cap: *mut Command) {
    unsafe {
        let count = (*cap).count_one;
        let include = (*cap).character != i32::from(b'i');
        let op = (*cap).operator.cast();
        let saved =
            field::<*const u8>(*crate::value::normal_mode::host::current_buf(), 10568_usize)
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
        *field::<*const u8>(*crate::value::normal_mode::host::current_buf(), 10568_usize) = saved;
        if !ok {
            clearopbeep(op);
        }
        crate::cursor::reovim_adjust_cursor_col();
        set_curswant_later(true);
    }
}
export!(reovim_nv_object,nv_object,(cap:*mut Command)->());

pub(super) unsafe fn nv_put_opt(cap: *mut Command, fix_indent: bool) {
    unsafe {
        let oa = (*cap).operator;
        let fold_offset = crate::fold::host::enabled();
        let saved_fold = load::<i32>(*crate::value::normal_mode::host::current_win(), fold_offset);
        if (*oa).operation != OP_NOP {
            if (*oa).operation == OP_DELETE && (*cap).character == i32::from(b'p') {
                clearop(oa.cast());
                crate::value::normal_mode::retired::nv_diffgetput(
                    true,
                    (*cap).operator_count as usize,
                );
            } else {
                clearopbeep(oa.cast());
            }
            return;
        }
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            let start =
                load::<Position>(*crate::value::normal_mode::host::current_buf(), 11224_usize);
            if (*cursor()).line != start.line {
                clearopbeep(oa.cast());
                return;
            }
            (*cursor()).col = start.col;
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
        prep_redo_cmd(cap.cast());
        if cmd == b'g' {
            flags |= PUT_CURSEND;
        } else if cmd == b'z' {
            flags |= PUT_BLOCK_INNER;
        }
        let mut saved = ptr::null_mut();
        let mut empty = false;
        let visual = *crate::value::normal_mode::host::visual_active();
        if visual {
            let name = (*oa).register;
            let clip = matches!(u8::try_from(name), Ok(b'+' | b'*'))
                && crate::input::clipboard::unnamed_clipboard_active();
            if matches!(u8::try_from(name), Ok(0 | b'"' | b'-' | b'0'..=b'9')) || clip {
                saved = register::reovim_copy_register(name);
            }
            *field::<i32>(*crate::value::normal_mode::host::current_win(), fold_offset) = 0;
            if !*crate::value::normal_mode::host::visual_active()
                || *crate::value::normal_mode::host::visual_mode() == VISUAL_LINE
                || name != i32::from(b'.')
            {
                (*cap).character = i32::from(b'd');
                (*cap).next = 0;
                (*oa).register = if cmd == b'P' { i32::from(b'_') } else { 0 };
                *crate::message::host::silent() += 1;
                nv_operator(cap.cast());
                crate::value::operators::reovim_do_pending_operator(cap.cast(), 0, false);
                empty =
                    load::<i32>(*crate::value::normal_mode::host::current_buf(), 40_usize) & 1 != 0;
                *crate::message::host::silent() -= 1;
                (*oa).register = name;
            }
            match *crate::value::normal_mode::host::visual_mode() {
                VISUAL_LINE => flags |= PUT_LINE,
                VISUAL_CHAR => flags |= PUT_LINE_SPLIT,
                CTRL_V if dir == FORWARD => flags |= PUT_LINE_FORWARD,
                _ => {}
            }
            let start =
                load::<Position>(*crate::value::normal_mode::host::current_buf(), 7704_usize);
            let cursor_before_start =
                if *crate::value::normal_mode::host::visual_mode() == VISUAL_LINE {
                    (*cursor()).line < start.line
                } else {
                    (*cursor()).col < start.col
                };
            dir = if cursor_before_start {
                FORWARD
            } else {
                BACKWARD
            };
            *crate::value::normal_mode::host::visual_active() = true;
        }
        register::put::reovim_do_put((*oa).register, saved, dir, (*cap).count_one, flags);
        if !saved.is_null() {
            register::reovim_free_register(saved);
            crate::allocation::reovim_xfree(saved.cast());
        }
        if visual {
            if saved_fold != 0 {
                *field::<i32>(*crate::value::normal_mode::host::current_win(), fold_offset) = 1;
            }
            let b = *crate::value::normal_mode::host::current_buf();
            *field::<Position>(b, 1424_usize) = load(b, 7704_usize);
            let end = field::<Position>(b, 1436_usize);
            *end = load(b, 7728_usize);
            if **crate::value::normal_mode::host::selection() == b'e' {
                (crate::storage::memline::native::inc)(end);
            }
        }
        if empty && *crate::storage::memline::reovim_ml_get(line_count()) == 0 {
            crate::storage::memline::reovim_ml_delete_current(line_count(), 1);
            crate::storage::change::reovim_change_deleted(
                *crate::value::normal_mode::host::current_buf(),
                line_count() + 1,
                1,
            );
            if (*cursor()).line > line_count() {
                (*cursor()).line = line_count();
                crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            }
        }
        (crate::value::operators::retired::reovim_ops_auto_format)();
    }
}
export!(reovim_nv_put_opt,nv_put_opt,(cap:*mut Command,fix_indent:bool)->());
