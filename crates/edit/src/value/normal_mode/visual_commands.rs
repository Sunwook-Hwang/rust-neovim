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

pub fn reovim_nv_visual(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a live `OperatorArguments`
    // and visual/cursor/window globals are initialized.
    unsafe {
        if cap.character == CTRL_Q {
            cap.character = CTRL_V;
        }
        let oa = cap.operator;
        let mode = cap.character;
        if (*oa).operation != OP_NOP {
            (*oa).force = mode;
            reovim_base::editor_globals::set_motion_force(mode);
            *crate::value::normal_mode::host::finish_op() = false;
            return;
        }
        *crate::value::normal_mode::host::visual_select() = cap.argument != 0;
        if *crate::value::normal_mode::host::visual_active() {
            if reovim_base::editor_globals::visual_mode() == mode {
                end_visual_mode();
            } else {
                reovim_base::editor_globals::set_visual_mode(mode);
                crate::value::normal_mode::retired::callbacks::show_mode();
                crate::value::normal_mode::retired::may_trigger_modechanged();
            }
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
            return;
        }
        if cap.count > 0 && reovim_base::editor_globals::resel_visual_mode() != 0 {
            *crate::value::normal_mode::host::visual() = *cursor();
            *crate::value::normal_mode::host::visual_active() = true;
            reovim_base::editor_globals::set_visual_reselect(1);
            if cap.argument == 0 {
                may_start_select(i32::from(b'c'));
            }
            crate::value::normal_mode::retired::setmouse();
            if *crate::startup::globals_retired::p_smd
                .get()
                .cast_const()
                .cast::<i32>()
                != 0
                && reovim_base::editor_globals::msg_silent() == 0
            {
                reovim_base::editor_globals::set_redraw_cmdline(true);
            }
            let count = cap.count;
            let lines = reovim_base::editor_globals::resel_visual_line_count();
            if reovim_base::editor_globals::resel_visual_mode() != i32::from(b'v') || lines > 1 {
                (*cursor()).line = (*cursor())
                    .line
                    .wrapping_add(lines.wrapping_mul(count).wrapping_sub(1));
                crate::value::normal_mode::retired::callbacks::check_cursor_cb();
            }
            reovim_base::editor_globals::set_visual_mode(
                reovim_base::editor_globals::resel_visual_mode(),
            );
            let want = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::CURSWANT);
            let col = reovim_base::editor_globals::resel_visual_vcol();
            if reovim_base::editor_globals::visual_mode() == i32::from(b'v') {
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
            } else if reovim_base::editor_globals::visual_mode() == CTRL_V {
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
            if cap.argument == 0 {
                may_start_select(i32::from(b'c'));
            }
            n_start_visual_mode(mode);
            if reovim_base::editor_globals::visual_mode() != i32::from(b'V')
                && **crate::value::normal_mode::host::selection() == b'e'
            {
                cap.count_one += 1;
            } else {
                reovim_base::editor_globals::set_visual_select_exclu_adj(0);
            }
            if cap.count > 0 {
                cap.count_one -= 1;
                if cap.count_one > 0 {
                    if reovim_base::editor_globals::visual_mode() == i32::from(b'v')
                        || reovim_base::editor_globals::visual_mode() == CTRL_V
                    {
                        nv_right(cap);
                    } else if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
                        nv_down(cap);
                    }
                }
            }
        }
    }
}
pub(super) use reovim_nv_visual as nv_visual;

pub fn reovim_get_visual_text(
    cap: Option<&mut Command>,
    out: &mut *mut u8,
    length: &mut usize,
) -> bool {
    // SAFETY: Single-threaded editor runtime; visual/cursor/buffer globals are initialized
    // and any `Some(cap)` carries a live `OperatorArguments` pointer.
    unsafe {
        if reovim_base::editor_globals::visual_mode() != i32::from(b'V') {
            unadjust_for_sel();
        }
        let cur = cursor();
        if (*crate::value::normal_mode::host::visual()).line != (*cur).line {
            if let Some(cap) = cap {
                clearopbeep(&mut *cap.operator);
            }
            return false;
        }
        if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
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
                    core::ffi::CStr::from_ptr((*out).add(diff).cast()),
                ) as usize
            };
        }
        reset_visual_and_resel();
        true
    }
}
pub(super) use reovim_get_visual_text as get_visual_text;

pub(super) fn nv_object(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a valid `OperatorArguments`
    // and `curbuf`/textobject globals are initialized.
    unsafe {
        let count = cap.count_one;
        let include = cap.character != i32::from(b'i');
        let oa = cap.operator;
        let op = oa.cast();
        let saved = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_buf(),
        )
        .field(reovim_state::typed_refs::FieldOffset::<
            reovim_state::typed_refs::BufferTag,
            *const u8,
        >::new(crate::value::window::CLEANUP_B_P_MPS))
        .replace(c"(:),{:},[:],<:>".as_ptr().cast());
        let ok = match u8::try_from(cap.next) {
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
                cap.result |= 2;
                textobject::reovim_current_tagblock(op, count, include) != 0
            }
            Ok(b'p') => textobject::reovim_current_par(op, count, include, i32::from(b'p')) != 0,
            Ok(b's') => textobject::reovim_current_sent(op, count, include) != 0,
            Ok(b'"' | b'\'' | b'`') => {
                textobject::reovim_current_quote(op, count, include, cap.next)
            }
            _ => false,
        };
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_buf(),
        )
        .write(
            reovim_state::typed_refs::FieldOffset::<
                reovim_state::typed_refs::BufferTag,
                *const u8,
            >::new(crate::value::window::CLEANUP_B_P_MPS),
            saved,
        );
        if !ok {
            clearopbeep(&mut *oa);
        }
        crate::cursor::reovim_adjust_cursor_col();
        set_curswant_later(true);
    }
}

pub(super) fn nv_put_opt(cap: &mut Command, fix_indent: bool) {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a valid `OperatorArguments`
    // and `curwin`/`curbuf`/register/visual globals are initialized.
    unsafe {
        let oa = cap.operator;
        let fold_offset = crate::fold::host::enabled();
        let saved_fold = load::<i32>(*crate::value::normal_mode::host::current_win(), fold_offset);
        if (*oa).operation != OP_NOP {
            if (*oa).operation == OP_DELETE && cap.character == i32::from(b'p') {
                clearop(&mut *oa);
                crate::value::normal_mode::retired::nv_diffgetput(
                    true,
                    cap.operator_count as usize,
                );
            } else {
                clearopbeep(&mut *oa);
            }
            return;
        }
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            let start = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::PROMPT_MARK)
            .cast::<Position>();
            if (*cursor()).line != start.line {
                clearopbeep(&mut *oa);
                return;
            }
            (*cursor()).col = start.col;
            cap.character = i32::from(b'P');
        }
        // All put command and register names are single-byte ASCII.
        let cmd = cap.character as u8;
        let next = cap.next;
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
        prep_redo_cmd(cap);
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
                || reovim_base::editor_globals::visual_mode() == VISUAL_LINE
                || name != i32::from(b'.')
            {
                cap.character = i32::from(b'd');
                cap.next = 0;
                (*oa).register = if cmd == b'P' { i32::from(b'_') } else { 0 };
                reovim_base::editor_globals::add_msg_silent(1);
                nv_operator(cap);
                crate::value::operators::reovim_do_pending_operator(
                    (cap as *mut Command).cast(),
                    0,
                    false,
                );
                empty = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::normal_mode::host::current_buf(),
                )
                .read(reovim_state::typed_refs::FieldOffset::<
                    reovim_state::typed_refs::BufferTag,
                    i32,
                >::new(40))
                    & 1
                    != 0;
                reovim_base::editor_globals::add_msg_silent(-(1));
                (*oa).register = name;
            }
            match reovim_base::editor_globals::visual_mode() {
                VISUAL_LINE => flags |= PUT_LINE,
                VISUAL_CHAR => flags |= PUT_LINE_SPLIT,
                CTRL_V if dir == FORWARD => flags |= PUT_LINE_FORWARD,
                _ => {}
            }
            let start = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_buf(),
            )
            .read(reovim_state::typed_refs::FieldOffset::<
                reovim_state::typed_refs::BufferTag,
                Position,
            >::new(7704));
            let cursor_before_start = if reovim_base::editor_globals::visual_mode() == VISUAL_LINE {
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
        register::put::reovim_do_put((*oa).register, saved, dir, cap.count_one, flags);
        if !saved.is_null() {
            register::reovim_free_register(saved);
            crate::allocation::reovim_xfree(saved.cast());
        }
        if visual {
            if saved_fold != 0 {
                *field::<i32>(*crate::value::normal_mode::host::current_win(), fold_offset) = 1;
            }
            let b = *crate::value::normal_mode::host::current_buf();
            const BUF_VISUAL_END: reovim_state::typed_refs::FieldOffset<
                reovim_state::typed_refs::BufferTag,
                Position,
            > = reovim_state::typed_refs::FieldOffset::new(1436);
            const BUF_OP_START: reovim_state::typed_refs::FieldOffset<
                reovim_state::typed_refs::BufferTag,
                Position,
            > = reovim_state::typed_refs::FieldOffset::new(7704);
            const BUF_OP_END: reovim_state::typed_refs::FieldOffset<
                reovim_state::typed_refs::BufferTag,
                Position,
            > = reovim_state::typed_refs::FieldOffset::new(7728);
            let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b);
            *buf_ref
                .field(reovim_state::typed_refs::buf::VISUAL)
                .cast::<Position>() = buf_ref.read(BUF_OP_START);
            let end = buf_ref.field(BUF_VISUAL_END);
            *end = buf_ref.read(BUF_OP_END);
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
