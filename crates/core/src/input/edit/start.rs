//! Insert lifecycle enters the Rust state engine and retains reentry/redo ordering.
use super::{controller::InsertState, cursor, escape::EscapeHost, machine::MachineHost};
use crate::input::{buffer, complete};
use core::ffi::c_void;
#[repr(C)]
pub struct StartHost {
    pub machine: *const MachineHost,
    pub escape: *const EscapeHost,
    pub paste: *mut super::Position,
    pub old_line: *mut i32,
    pub need_start: *mut bool,
    pub silent: *const i32,
    pub highlight_needed: *const bool,
    pub last_tick: usize,
    pub enter_event: i32,
    pub leave_event: i32,
    pub notify: *const crate::storage::change::notify::NotifyHost,
}
impl StartHost {
    #[inline]
    pub(crate) unsafe fn update_folds(&self) {
        unsafe {
            crate::fold::reovim_fold_update_after_insert(
                &raw const super::reovim_fold_mutation_host,
            )
        }
    }
    #[inline]
    unsafe fn warning(&self, buffer: *mut c_void, column: i32) {
        unsafe {
            crate::storage::change::notify::reovim_change_warning(buffer, column, self.notify)
        }
    }
}

impl StartHost {
    #[inline]
    pub(crate) unsafe fn delay(&self, scroll: bool) {
        unsafe {
            let e = &*(*(*(*(*(*self.machine).text).controller).lifecycle).arrow).edit;
            let m = super::messages(e);
            crate::message::reovim_msg_check_for_delay(scroll, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn highlight(&self) {
        unsafe {
            let e = &*(*(*(*(*(*self.machine).text).controller).lifecycle).arrow).edit;
            let m = super::messages(e);
            crate::highlight_group::reovim_highlight_changed((*(*m).screen).highlights)
        }
    }
}

/// # Safety
/// InsertState and current buffer/window remain valid through the ordered Native callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_enter(state: *mut InsertState, host: *const StartHost) {
    unsafe {
        let h = &*host;
        let s = state;
        let mhost = &*h.machine;
        let esc = &*h.escape;
        let t = &*mhost.text;
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let mode = (*b.state).mode.cast_mut();
        (*s).did_backspace = true;
        (*s).old_top_fill = -1;
        (*s).replace_state = 0x110;
        (*s).pending_command = (*s).command_character;
        (*s).just_started = true;
        *l.restarted.cast_mut() = *l.restart_edit;
        h.delay(true);
        *a.update_original = true;
        complete::reovim_ins_compl_clear(c.completion);
        if !matches!((*s).command_character, 114 | 118) {
            let saved = *cursor(e);
            let name = if (*s).command_character == 82 {
                c"r"
            } else if (*s).command_character == 86 {
                c"v"
            } else {
                c"i"
            };
            c.set_variable(c.insert_mode_index, name.as_ptr().cast(), 1);
            c.set_variable(t.character_variable, core::ptr::null(), -1);
            super::controller::reovim_ins_apply_autocmds(h.enter_event, c);
            if *h.highlight_needed {
                h.highlight();
            }
            let current = *cursor(e);
            if (current.line != saved.line
                || current.col != saved.col
                || current.extra != saved.extra)
                && *t.variable_string(t.character_variable) == 0
                && saved.line <= *super::buffer(e).add(a.line_count_offset).cast::<i32>()
            {
                let saved_mode = *mode;
                *cursor(e) = saved;
                *mode = 16;
                l.check_column(*b.current_window);
                *mode = saved_mode;
            }
        }
        if (*h.paste).line != 0 {
            *a.start = *h.paste;
        } else {
            *a.start = *cursor(e);
            if (*s).start_line != 0 {
                (*a.start).col = 0;
            }
        }
        *a.start_width =
            crate::input::edit::retired::reovim_insert_line_width(super::arrow::current_line(a));
        *t.blank_column.cast_mut() = m.max_column;
        if !*l.auto_indent {
            *a.indent_column = 0;
        }
        if (*s).command_character != 0 && *l.restart_edit == 0 {
            buffer::reovim_ResetRedobuff(b);
            buffer::reovim_AppendNumberToRedobuff((*s).count, b);
            if matches!((*s).command_character, 86 | 118) {
                buffer::reovim_AppendCharToRedobuff(103, b);
                buffer::reovim_AppendCharToRedobuff(
                    if (*s).command_character == 118 {
                        114
                    } else {
                        82
                    },
                    b,
                );
            } else {
                buffer::reovim_AppendCharToRedobuff((*s).command_character, b);
                if (*s).command_character == 103 {
                    buffer::reovim_AppendCharToRedobuff(73, b);
                } else if (*s).command_character == 114 {
                    (*s).count = 1;
                }
            }
        }
        if (*s).command_character == 82 {
            *mode = 0x110;
        } else if matches!((*s).command_character, 86 | 118) {
            *mode = 0x310;
            (*s).replace_state = 0x310;
            *a.original_lines = *super::buffer(e).add(a.line_count_offset).cast::<i32>();
            *a.changed_lines = 1;
        } else {
            *mode = 16;
        }
        super::super::state::reovim_may_trigger_modechanged(b.state);
        *mhost.stop.cast_mut() = false;
        if l.character() == 9 || crate::input::edit::retired::reovim_insert_inline_text() {
            *(*b.current_window)
                .cast::<u8>()
                .add(esc.window_valid)
                .cast::<i32>() &= !7;
        }
        if *super::buffer(e).add(c.input_mode_offset).cast::<i64>() == 1 {
            *mode |= 32;
        }
        esc.mouse();
        t.clear_show();
        *l.reverse.cast_mut() = *mode == 16 && *c.reverse_option != 0;
        if *l.reverse {
            super::ui::reovim_undisplay_dollar(l.ui);
        }
        *m.reverse_characters = 0;
        *m.reverse_legal = 0;
        *m.reverse_column.cast_mut() = -1;
        if *l.restart_edit != 0 && buffer::reovim_stuff_empty(b) {
            *super::retired::arrow_used() = (*h.paste).line == 0;
            *l.restart_edit = 0;
            (*t.ui).validate_virtual(*b.current_window);
            (*t.redraw).cursor_want();
            if (*super::retired::ins_at_eol() && (*cursor(e)).line == *h.old_line)
                || *(*b.current_window)
                    .cast::<u8>()
                    .add(m.want_offset)
                    .cast::<i32>()
                    > *(*b.current_window)
                        .cast::<u8>()
                        .add((*t.ui).virtual_column)
                        .cast::<i32>()
            {
                let p = super::arrow::current_line(a).add((*cursor(e)).col as usize);
                if *p != 0 {
                    if *p.add(1) == 0 {
                        (*cursor(e)).col += 1;
                    } else {
                        (*s).index = crate::grapheme::reovim_utfc_ptr2len(p, (*e.mbyte).compose);
                        if *p.add((*s).index as usize) == 0 {
                            (*cursor(e)).col += (*s).index;
                        }
                    }
                }
            }
            *super::retired::ins_at_eol() = false;
        } else {
            *super::retired::arrow_used() = false;
        }
        *h.need_start = false;
        *e.need_undo.cast_mut() = true;
        (*h.paste).line = 0;
        *e.cindent = true;
        if *l.restarted == 0 {
            a.open_fold();
        }
        (*s).index = 0;
        if *esc.show_mode != 0 && *h.silent == 0 {
            (*s).index = c.show_mode();
        }
        if *l.restarted == 0 {
            h.warning(
                super::buffer(e).cast(),
                if (*s).index == 0 { 0 } else { (*s).index + 1 },
            );
        }
        c.cursor_shape();
        crate::input::digraph::reovim_do_digraph(-1);
        let inserted = buffer::reovim_get_inserted(b);
        *a.skip = inserted.size as i32;
        if !inserted.data.is_null() {
            crate::allocation::reovim_xfree(inserted.data.cast(), e.allocation);
        }
        *l.old_indent = 0;
        loop {
            crate::input::state::reovim_state_enter(core::ptr::addr_of_mut!((*s).state), b.state);
            if super::escape::reovim_ins_esc(
                core::ptr::addr_of_mut!((*s).count),
                (*s).command_character,
                (*s).no_move,
                esc,
            ) {
                break;
            }
        }
        if *super::retired::ins_at_eol() {
            *h.old_line = (*cursor(e)).line;
        }
        (*t.redraw).clear_popup();
        h.update_folds();
        if !matches!((*s).command_character, 114 | 118) && (*s).character != 3 {
            super::controller::reovim_ins_apply_autocmds(h.leave_event, c);
        }
        *super::retired::did_cursorhold() = false;
        if !buffer::reovim_char_avail(b)
            && *super::buffer(e).add((*t.redraw).ticks[0]).cast::<i64>()
                == *super::buffer(e).add(c.changed_tick_offset).cast::<i64>()
        {
            *super::buffer(e).add(h.last_tick).cast::<i64>() =
                *super::buffer(e).add(c.changed_tick_offset).cast::<i64>();
        }
    }
}
