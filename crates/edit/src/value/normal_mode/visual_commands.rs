//! Visual selection, text-object dispatch and put over an active selection.
use super::*;
use crate::cursor::{mouse::control::Command, viewport};
use crate::input::register;
use crate::storage::memline::with_buf_line;
use crate::value::textobject;
use reovim_base::registers;
use reovim_base::typed_refs::{buf, win};

const VISUAL_LINE: i32 = b'V' as i32;
const VISUAL_CHAR: i32 = b'v' as i32;
const PUT_FIXINDENT: i32 = 1;
const PUT_CURSEND: i32 = 2;
const PUT_LINE: i32 = 8;
const PUT_LINE_SPLIT: i32 = 16;
const PUT_LINE_FORWARD: i32 = 32;
const PUT_BLOCK_INNER: i32 = 64;

pub fn reovim_nv_visual(cap: &mut Command) {
    {
        if cap.character == CTRL_Q {
            cap.character = CTRL_V;
        }
        let mode = cap.character;
        if cap.operator.operation != OP_NOP {
            cap.operator.force = mode;
            reovim_base::editor_globals::set_motion_force(mode);
            reovim_base::editor_globals::set_finish_op(false);
            return;
        }
        reovim_base::editor_globals::set_visual_select(cap.argument != 0);
        if reovim_base::editor_globals::visual_active() {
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
            reovim_base::editor_globals::VISUAL.set(cursor());
            reovim_base::editor_globals::set_visual_active(true);
            reovim_base::editor_globals::set_visual_reselect(1);
            if cap.argument == 0 {
                may_start_select(i32::from(b'c'));
            }
            crate::value::normal_mode::retired::setmouse();
            if reovim_base::option_values::SHOWMODE.get()
                && reovim_base::editor_globals::msg_silent() == 0
            {
                reovim_base::editor_globals::set_redraw_cmdline(true);
            }
            let count = cap.count;
            let lines = reovim_base::editor_globals::resel_visual_line_count();
            if reovim_base::editor_globals::resel_visual_mode() != i32::from(b'v') || lines > 1 {
                set_cursor_line(
                    cursor()
                        .line
                        .wrapping_add(lines.wrapping_mul(count).wrapping_sub(1)),
                );
                crate::value::normal_mode::retired::callbacks::check_cursor_cb();
            }
            reovim_base::editor_globals::set_visual_mode(
                reovim_base::editor_globals::resel_visual_mode(),
            );
            let want = || crate::cursor::curwin().read(win::CURSWANT);
            let set_want = |col| window_cursor::current_mut().write(win::CURSWANT, col);
            let col = reovim_base::editor_globals::resel_visual_vcol();
            if reovim_base::editor_globals::visual_mode() == i32::from(b'v') {
                if lines <= 1 {
                    viewport::reovim_update_curswant_force();
                    set_want(
                        want()
                            .wrapping_add(col.wrapping_mul(count))
                            .wrapping_sub(i32::from(
                                reovim_base::option_values::SELECTION.first_byte() != b'e',
                            )),
                    );
                } else {
                    set_want(col);
                }
                crate::value::normal_mode::retired::callbacks::col_advance(want());
            }
            if col == MAXCOL {
                set_want(MAXCOL);
                crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            } else if reovim_base::editor_globals::visual_mode() == CTRL_V {
                let line = cursor().line;
                set_cursor_line(reovim_base::editor_globals::VISUAL.get().line);
                viewport::reovim_update_curswant_force();
                set_want(want().wrapping_add(col.wrapping_mul(count)).wrapping_sub(1));
                set_cursor_line(line);
                if reovim_base::option_values::SELECTION.first_byte() == b'e' {
                    set_want(want().wrapping_add(1));
                }
                crate::value::normal_mode::retired::callbacks::col_advance(want());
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
                && reovim_base::option_values::SELECTION.first_byte() == b'e'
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

/// Where a selection that is inside of one line starts, and its number of bytes. Ends Visual mode.
/// With a selection in more lines the pending operator of `cap` is cleared, with a beep.
fn take_selection(cap: Option<&mut Command>) -> Option<(Position, usize)> {
    if reovim_base::editor_globals::visual_mode() != i32::from(b'V') {
        unadjust_for_sel();
    }
    let visual = reovim_base::editor_globals::VISUAL.get();
    if visual.line != cursor().line {
        if let Some(cap) = cap {
            clearopbeep(&mut cap.operator);
        }
        return None;
    }
    let linewise = reovim_base::editor_globals::visual_mode() == i32::from(b'V');
    let (mut first, last) = if (cursor().col, cursor().extra) < (visual.col, visual.extra) {
        (cursor(), visual)
    } else {
        (visual, cursor())
    };
    let size = with_buf_line(crate::cursor::curbuf(), first.line, |line| {
        if linewise {
            first.col = 0;
            return line.len();
        }
        let start = (first.col as usize).min(line.len());
        let end = (last.col as usize).min(line.len());
        if start == line.len() {
            return 0;
        }
        end - start
            + crate::value::normal_mode::retired::callbacks::grapheme_cluster_len(
                &line[end..],
                crate::value::mbyte::arabic_shaping(),
            ) as usize
    });
    reset_visual_and_resel();
    Some((first, size))
}

/// The current line from where the selection starts, and how many bytes of it are selected; `None`
/// when the selection is in more than one line. Ends Visual mode.
pub(crate) fn visual_text(cap: Option<&mut Command>) -> Option<(Vec<u8>, usize)> {
    let (first, size) = take_selection(cap)?;
    let text = with_buf_line(crate::cursor::curbuf(), first.line, |line| {
        line[(first.col as usize).min(line.len())..].to_vec()
    });
    Some((text, size))
}

pub(super) fn nv_object(cap: &mut Command) {
    let count = cap.count_one;
    let include = cap.character != i32::from(b'i');
    let view = cap.view();
    let saved = view.buffer.to_mut().replace_text(
        reovim_state::typed_refs::buf::MATCHPAIRS,
        Some(reovim_base::option_text::OptionText::copy_of(
            b"(:),{:},[:],<:>",
        )),
    );
    let ok = match u8::try_from(cap.next) {
        Ok(c @ (b'w' | b'W')) => {
            textobject::current_word(view, &mut cap.operator, count, include, c == b'W') != 0
        }
        Ok(c @ (b'b' | b'(' | b')' | b'B' | b'{' | b'}' | b'[' | b']' | b'<' | b'>')) => {
            let (a, b) = match c {
                b'b' | b'(' | b')' => (b'(', b')'),
                b'B' | b'{' | b'}' => (b'{', b'}'),
                b'[' | b']' => (b'[', b']'),
                _ => (b'<', b'>'),
            };
            textobject::current_block(
                &mut cap.operator,
                count,
                include,
                i32::from(a),
                i32::from(b),
            ) != 0
        }
        Ok(b't') => {
            cap.result |= 2;
            textobject::current_tagblock(&mut cap.operator, count, include) != 0
        }
        Ok(b'p') => {
            textobject::current_par(&mut cap.operator, count, include, i32::from(b'p')) != 0
        }
        Ok(b's') => textobject::current_sent(&mut cap.operator, count, include) != 0,
        Ok(b'"' | b'\'' | b'`') => {
            textobject::current_quote(&mut cap.operator, count, include, cap.next)
        }
        _ => false,
    };
    cap.view()
        .buffer
        .to_mut()
        .set_text(reovim_state::typed_refs::buf::MATCHPAIRS, saved);
    if !ok {
        clearopbeep(&mut cap.operator);
    }
    crate::cursor::adjust_cursor_col(cap.view());
    set_curswant_later(true);
}

thread_local! {
    /// Whether the last interactive plain put took its text from the outside clipboard, so `.`
    /// repeats the same put even after Visual `p` wrote the replaced selection to `""`.
    static LAST_PUT_OUTSIDE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Pure decision for whether a normal/visual put (`p`, `P`, `gp`, `gP`, `]p`, `[p`, `zp`) asks the
/// screen's clipboard instead of the editor's own unnamed register.
fn should_use_outside_clipboard(
    reg: i32,
    ex_normal_busy: i32,
    reg_executing: i32,
    key_stuffed: bool,
    outside_newer: bool,
    last_put_outside: bool,
) -> bool {
    if reg != 0 || ex_normal_busy != 0 || reg_executing != 0 {
        return false;
    }
    if key_stuffed {
        last_put_outside
    } else {
        outside_newer
    }
}

pub(super) fn nv_put_opt(cap: &mut Command, fix_indent: bool) {
    {
        let view = cap.view();
        let saved_fold = view.window.read(win::FOLDENABLE);
        if cap.operator.operation != OP_NOP {
            if cap.operator.operation == OP_DELETE && cap.character == i32::from(b'p') {
                clearop(&mut cap.operator);
                crate::value::normal_mode::retired::nv_diffgetput(
                    true,
                    cap.operator_count as usize,
                );
            } else {
                clearopbeep(&mut cap.operator);
            }
            return;
        }
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable_in(view.buffer) {
            let start = crate::value::normal_mode::retired::callbacks::with_curbuf(|b| {
                b.mark_position(reovim_base::buffer_marks::BufferMark::PROMPT)
            });
            if cursor().line != start.line {
                clearopbeep(&mut cap.operator);
                return;
            }
            set_cursor_col(start.col);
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
        let mut saved = None;
        let stuffed = reovim_base::editor_globals::key_stuffed();
        let try_outside = should_use_outside_clipboard(
            cap.operator.register,
            reovim_base::editor_globals::ex_normal_busy(),
            reovim_base::editor_globals::reg_executing(),
            stuffed,
            reovim_base::clipboard_screens::outside_is_newer(),
            LAST_PUT_OUTSIDE.get(),
        );
        if try_outside
            && crate::value::expression::evaluator::provider::screen_clipboard()
            && let Some(outside) = crate::input::clipboard::screen::paste_outside()
        {
            saved = Some(std::rc::Rc::new(outside));
        }
        if !stuffed && cap.operator.register == 0 {
            LAST_PUT_OUTSIDE.set(saved.is_some());
        }
        let mut empty = false;
        let visual = reovim_base::editor_globals::visual_active();
        if visual {
            let name = cap.operator.register;
            let clip = matches!(u8::try_from(name), Ok(b'+' | b'*'))
                && crate::input::clipboard::unnamed_clipboard_active();
            if saved.is_none()
                && (matches!(u8::try_from(name), Ok(0 | b'"' | b'-' | b'0'..=b'9')) || clip)
            {
                // What the deletion below writes does not change the register that is held.
                saved = Some(registers::get(register::yank_register(name, 0)));
            }
            window_cursor::current_mut().write(win::FOLDENABLE, 0);
            if !reovim_base::editor_globals::visual_active()
                || reovim_base::editor_globals::visual_mode() == VISUAL_LINE
                || name != i32::from(b'.')
            {
                cap.character = i32::from(b'd');
                cap.next = 0;
                cap.operator.register = if cmd == b'P' { i32::from(b'_') } else { 0 };
                super::sync_op_pending(&cap.operator);
                reovim_base::editor_globals::add_msg_silent(1);
                nv_operator(cap);
                crate::value::operators::do_pending_operator(cap, 0, false);
                empty = crate::cursor::curbuf().has_no_lines();
                reovim_base::editor_globals::add_msg_silent(-(1));
                cap.operator.register = name;
                super::sync_op_pending(&cap.operator);
            }
            match reovim_base::editor_globals::visual_mode() {
                VISUAL_LINE => flags |= PUT_LINE,
                VISUAL_CHAR => flags |= PUT_LINE_SPLIT,
                CTRL_V if dir == FORWARD => flags |= PUT_LINE_FORWARD,
                _ => {}
            }
            let start = crate::cursor::curbuf().read(reovim_state::typed_refs::buf::OP_START);
            let cursor_before_start = if reovim_base::editor_globals::visual_mode() == VISUAL_LINE {
                cursor().line < start.line
            } else {
                cursor().col < start.col
            };
            dir = if cursor_before_start {
                FORWARD
            } else {
                BACKWARD
            };
            reovim_base::editor_globals::set_visual_active(true);
        }
        register::put::do_put(
            cap.operator.register,
            saved.as_deref(),
            dir,
            cap.count_one,
            flags,
        );
        if visual {
            if saved_fold != 0 {
                window_cursor::current_mut().write(win::FOLDENABLE, 1);
            }
            let mut buffer = crate::cursor::curbuf().to_mut();
            let start = buffer.read(buf::OP_START);
            buffer.write(buf::VISUAL_START, start);
            let mut end = buffer.read(buf::OP_END);
            if reovim_base::option_values::SELECTION.first_byte() == b'e' {
                crate::storage::memline::native::inc(&mut end);
            }
            buffer.write(buf::VISUAL_END, end);
        }
        if empty
            && with_buf_line(crate::cursor::curbuf(), line_count(), |line| {
                matches!(line, [] | [0, ..])
            })
        {
            crate::storage::memline::reovim_ml_delete_current(line_count(), 1);
            crate::storage::change::reovim_change_deleted(
                reovim_base::live_state::current_buffer_ptr(),
                line_count() + 1,
                1,
            );
            if cursor().line > line_count() {
                set_cursor_line(line_count());
                crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            }
        }
        (crate::value::operators::retired::reovim_ops_auto_format)();
    }
}

#[cfg(test)]
mod tests {
    use super::should_use_outside_clipboard;

    #[test]
    fn outside_clipboard_applies_only_to_interactive_plain_puts_and_dot_repeat() {
        // Plain typed/mapped p when outside is newer.
        assert!(should_use_outside_clipboard(0, 0, 0, false, true, false));
        // Plain p when outside is not newer.
        assert!(!should_use_outside_clipboard(0, 0, 0, false, false, true));
        // Explicit registers (`""p`, `"+p`, `"ap`) never go through plain-put override.
        assert!(!should_use_outside_clipboard(
            i32::from(b'"'),
            0,
            0,
            false,
            true,
            true
        ));
        assert!(!should_use_outside_clipboard(
            i32::from(b'+'),
            0,
            0,
            false,
            true,
            true
        ));
        // Scripts (`:normal p`, `feedkeys(..., 'x')`) and macros (`@a`) stay nvim.
        assert!(!should_use_outside_clipboard(0, 1, 0, false, true, true));
        assert!(!should_use_outside_clipboard(
            0,
            0,
            i32::from(b'a'),
            false,
            true,
            true
        ));
        // `.` repeats the same put (outside or own), independent of current outside_newer.
        assert!(should_use_outside_clipboard(0, 0, 0, true, false, true));
        assert!(!should_use_outside_clipboard(0, 0, 0, true, true, false));
    }
}
