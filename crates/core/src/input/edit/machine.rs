//! Insert state machine composes completion, literal and movement kernels.
use super::{controller::InsertState, cursor, text::InsertTextHost};
use crate::input::{buffer, complete, state::VimState};
#[repr(C)]
pub struct MachineHost {
    pub text: *const InsertTextHost,
    pub stop: *const bool,
    pub ignore: i32,
    pub no_op: i32,
    pub backspace: i32,
    pub keypad_enter: i32,
    pub control_left: i32,
    pub control_right: i32,
    pub terminal_offset: usize,
    pub modified_offset: usize,
    pub wrap_offset: usize,
    pub smooth_offset: usize,
    pub height_offset: usize,
    pub scrollbind_offset: usize,
    pub cursorbind_offset: usize,
    pub did_timestamps: *mut bool,
    pub need_timestamps: *const bool,
    pub message_scroll: *mut i32,
    pub fold_insert: u32,
    pub timestamps: unsafe extern "C" fn(i32) -> i32,
    pub dispatch: *const super::dispatch::DispatchHost,
}
impl MachineHost {
    #[inline]
    pub(crate) unsafe fn close_folds(&self) {
        unsafe { crate::fold::retired::entry_foldCheckClose() }
    }
    #[inline]
    pub(crate) unsafe fn scrollbind(&self, check: bool) {
        unsafe {
            crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(
                check,
                crate::host_tables::normal_mode(),
            )
        }
    }
}
/// # Safety
/// VimState is the leading field of a live Native InsertState with valid insert services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_execute(
    state: *mut VimState,
    key: i32,
    host: *const MachineHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let s = state.cast::<InsertState>();
        let t = &*h.text;
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let completion = c.completion;
        if *h.stop {
            if key != h.ignore && key != h.no_op {
                buffer::reovim_vungetc(key, b);
            }
            (*s).count = 0;
            (*s).no_move = true;
            complete::reovim_ins_compl_prep(27, completion);
            return 0;
        }
        if key == h.ignore || key == h.no_op {
            return -1;
        }
        (*s).character = key;
        if key != c.event_key {
            *super::retired::did_cursorhold() = true;
        }
        if complete::tail::reovim_ins_compl_active(completion)
            && (*cursor(e)).col >= complete::tail::reovim_ins_compl_col(completion)
            && complete::tail::reovim_ins_compl_has_shown_match(completion)
            && super::super::complete::reovim_pum_wanted(c.completion)
        {
            if ((*s).character == h.backspace || (*s).character == 8)
                && (*cursor(e)).col > complete::tail::reovim_ins_compl_col(completion)
            {
                (*s).character = complete::reovim_ins_compl_bs(completion);
                if (*s).character == 0 {
                    return 1;
                }
            }
            if !complete::tail::reovim_ins_compl_used_match(completion) {
                if (*s).character == 12
                    && (!complete::tail::reovim_ctrl_x_mode_line_or_eval(completion)
                        || complete::tail::reovim_ins_compl_long_shown_match(completion))
                {
                    complete::reovim_ins_compl_addfrommatch(completion);
                    return 1;
                }
                if complete::reovim_ins_compl_accept_char((*s).character, completion) {
                    let text = super::text::reovim_do_insert_char_pre((*s).character, t);
                    if !text.is_null() {
                        let mut p = text;
                        while *p != 0 {
                            complete::reovim_ins_compl_addleader(
                                crate::utf8::reovim_utf_ptr2char(p),
                                completion,
                            );
                            p = p.add(crate::grapheme::reovim_utfc_ptr2len(p, (*e.mbyte).compose)
                                as usize);
                        }
                        crate::allocation::reovim_xfree(text.cast(), e.allocation);
                    } else {
                        complete::reovim_ins_compl_addleader((*s).character, completion);
                    }
                    return 1;
                }
                if ((*s).character == 25
                    || (complete::tail::reovim_ins_compl_enter_selects(completion)
                        && ((*s).character == 13
                            || (*s).character == h.keypad_enter
                            || (*s).character == 10)))
                    && super::arrow::reovim_stop_arrow(a) == 1
                {
                    complete::reovim_ins_compl_delete(false, completion);
                    if complete::tail::reovim_ins_compl_preinsert_longest(completion)
                        && !complete::tail::reovim_ins_compl_is_match_selected(completion)
                    {
                        complete::reovim_ins_compl_insert(false, true, completion);
                        complete::tail::reovim_ins_compl_init_get_longest(completion);
                        return 1;
                    } else {
                        complete::reovim_ins_compl_insert(false, false, completion);
                    }
                } else if matches!((*s).character, 0 | 9 | 10 | 32)
                    && complete::tail::reovim_ins_compl_preinsert_effect(completion)
                {
                    complete::reovim_ins_compl_delete(false, completion);
                }
            }
        }
        complete::tail::reovim_ins_compl_init_get_longest(completion);
        if complete::reovim_ins_compl_prep((*s).character, completion) {
            return 1;
        }
        if (*s).character == 28 {
            super::redraw::reovim_ins_redraw(false, t.redraw);
            *b.no_mapping += 1;
            *b.allow_keys += 1;
            (*s).character = buffer::reovim_plain_vgetc(b);
            *b.no_mapping -= 1;
            *b.allow_keys -= 1;
            if !matches!((*s).character, 14 | 7 | 15) {
                buffer::reovim_vungetc((*s).character, b);
                (*s).character = 28;
            } else {
                if (*s).character == 15 {
                    super::lifecycle::reovim_ins_ctrl_o(l);
                    *super::retired::ins_at_eol() = false;
                    (*s).no_move = true;
                }
                (*s).count = 0;
                return 0;
            }
        }
        if (*s).character != c.event_key {
            (*s).character = crate::input::digraph::reovim_do_digraph((*s).character);
        }
        if matches!((*s).character, 22 | 17)
            && complete::tail::reovim_ctrl_x_mode_cmdline(completion)
        {
            super::controller::reovim_insert_do_complete(s, c);
            super::controller::reovim_insert_handle_key_post(s, c);
            return 1;
        }
        if matches!((*s).character, 22 | 17) {
            super::text::reovim_ins_ctrl_v(t);
            (*s).character = 22;
            return 1;
        }
        if c.indent_on() && complete::tail::reovim_ctrl_x_mode_none(completion) {
            (*s).line_white = crate::value::indent::reovim_inindent(0, t.indent);
            if c.indent_key((*s).character, 33, (*s).line_white)
                && super::arrow::reovim_stop_arrow(a) == 1
            {
                c.expression_indent();
                return 1;
            }
            if *e.cindent
                && c.indent_key((*s).character, 42, (*s).line_white)
                && super::arrow::reovim_stop_arrow(a) == 1
            {
                c.expression_indent();
            }
        }
        if *(*b.current_window)
            .cast::<u8>()
            .add((*t.ui).rightleft)
            .cast::<i32>()
            != 0
        {
            let pairs = [
                ((*c.movement).left_key, (*c.movement).right_key),
                (l.selection_keys[6], l.selection_keys[7]),
                (h.control_left, h.control_right),
            ];
            for (left, right) in pairs {
                if (*s).character == left {
                    (*s).character = right;
                    break;
                }
                if (*s).character == right {
                    (*s).character = left;
                    break;
                }
            }
        }
        if super::lifecycle::reovim_ins_start_select((*s).character, l) {
            return 1;
        }
        super::dispatch::reovim_insert_handle_key(s, h.dispatch)
    }
}

/// # Safety
/// VimState starts a live InsertState; Native state is re-read after viewport and autocmd services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_check(
    state: *mut VimState,
    host: *const MachineHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let s = state.cast::<InsertState>();
        let t = &*h.text;
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        if *m.reverse_legal == 0 {
            *m.reverse_column.cast_mut() = -1;
        } else {
            *m.reverse_legal = 0;
        }
        if *super::retired::arrow_used() {
            (*s).count = 0;
        }
        if *a.update_original {
            *a.original_start.cast_mut() = *a.start;
        }
        if !(*super::buffer(e)
            .add(h.terminal_offset)
            .cast::<*mut core::ffi::c_void>())
        .is_null()
            && !*h.stop
        {
            *h.stop.cast_mut() = true;
            *l.restart_edit = 73;
            buffer::reovim_stuffcharReadbuff(h.no_op, b);
        }
        if *h.stop && !complete::tail::reovim_ins_compl_active(c.completion) {
            (*s).count = 0;
            return 0;
        }
        if !*super::retired::arrow_used() {
            *(*b.current_window)
                .cast::<u8>()
                .add(m.set_want_offset)
                .cast::<bool>() = true;
        }
        if buffer::reovim_stuff_empty(b) {
            *h.did_timestamps = false;
            if *h.need_timestamps {
                (h.timestamps)(0);
            }
        }
        *h.message_scroll = 0;
        if *m.fold_flags & h.fold_insert != 0 {
            a.open_fold();
        }
        if !buffer::reovim_char_avail(b) {
            h.close_folds();
        }
        if crate::storage::buffer::reovim_buffer_type(
            super::buffer(e).cast(),
            4,
            (*t.changes).buffer,
        ) {
            super::text::reovim_init_prompt((*s).pending_command, t);
            (*s).pending_command = 0;
        }
        if *super::buffer(e).add(h.modified_offset).cast::<bool>()
            && *(*b.current_window)
                .cast::<u8>()
                .add(h.wrap_offset)
                .cast::<i32>()
                != 0
            && *(*b.current_window)
                .cast::<u8>()
                .add(h.smooth_offset)
                .cast::<i32>()
                == 0
            && !(*s).did_backspace
            && *(*b.current_window)
                .cast::<u8>()
                .add(m.top_line_offset)
                .cast::<i32>()
                == (*s).old_top_line
            && *(*b.current_window)
                .cast::<u8>()
                .add(m.top_fill_offset)
                .cast::<i32>()
                == (*s).old_top_fill
            && (*s).count <= 1
        {
            (*s).minimum_column = *(*b.current_window)
                .cast::<u8>()
                .add((*t.ui).column)
                .cast::<i32>();
            h.validate_column(*b.current_window);
            let indent = &*t.indent;
            let column = super::ui::reovim_get_nolist_virtcol(t.ui);
            let tab = crate::regex::reovim_tabstop_at(
                column,
                *super::buffer(e).add(indent.buf_ts).cast::<i64>(),
                *super::buffer(e).add(indent.buf_vts).cast::<*mut i32>(),
                false,
                indent.tabstops,
            );
            if *(*b.current_window)
                .cast::<u8>()
                .add((*t.ui).column)
                .cast::<i32>()
                < (*s).minimum_column - tab
                && i64::from(
                    *(*b.current_window)
                        .cast::<u8>()
                        .add((*t.ui).row)
                        .cast::<i32>(),
                ) == i64::from(
                    *(*b.current_window)
                        .cast::<u8>()
                        .add(h.height_offset)
                        .cast::<i32>()
                        - 1,
                ) - crate::options::reovim_get_scrolloff_value(
                    *b.current_window,
                    (*t.changes).options,
                )
                && ((*super::cursor(e)).line
                    != *(*b.current_window)
                        .cast::<u8>()
                        .add(m.top_line_offset)
                        .cast::<i32>()
                    || *(*b.current_window)
                        .cast::<u8>()
                        .add(m.top_fill_offset)
                        .cast::<i32>()
                        > 0)
            {
                if *(*b.current_window)
                    .cast::<u8>()
                    .add(m.top_fill_offset)
                    .cast::<i32>()
                    > 0
                {
                    *(*b.current_window)
                        .cast::<u8>()
                        .add(m.top_fill_offset)
                        .cast::<i32>() -= 1;
                } else if (*m.motion).fold(
                    *b.current_window,
                    *(*b.current_window)
                        .cast::<u8>()
                        .add(m.top_line_offset)
                        .cast::<i32>(),
                    core::ptr::null_mut(),
                    core::ptr::addr_of_mut!((*s).old_top_line),
                ) {
                    h.set_top(*b.current_window, (*s).old_top_line + 1);
                } else {
                    h.set_top(
                        *b.current_window,
                        *(*b.current_window)
                            .cast::<u8>()
                            .add(m.top_line_offset)
                            .cast::<i32>()
                            + 1,
                    );
                }
            }
        }
        if (*s).count <= 1 {
            (*t.ui).update_top(*b.current_window);
        }
        (*s).did_backspace = false;
        if (*s).count <= 1 {
            (*t.ui).validate_cursor(*b.current_window);
        }
        super::redraw::reovim_ins_redraw(true, t.redraw);
        if *(*b.current_window)
            .cast::<u8>()
            .add(h.scrollbind_offset)
            .cast::<i32>()
            != 0
        {
            h.scrollbind(true);
        }
        if *(*b.current_window)
            .cast::<u8>()
            .add(h.cursorbind_offset)
            .cast::<i32>()
            != 0
        {
            h.cursorbind();
        }
        if (*s).count <= 1 {
            (*t.redraw).cursor_want();
        }
        (*s).old_top_line = *(*b.current_window)
            .cast::<u8>()
            .add(m.top_line_offset)
            .cast::<i32>();
        (*s).old_top_fill = *(*b.current_window)
            .cast::<u8>()
            .add(m.top_fill_offset)
            .cast::<i32>();
        if (*s).character != c.event_key {
            (*s).last_character = (*s).character;
        }
        *m.sync_undo = if *m.sync_undo == -1 { 1 } else { 0 };
        if (*s).just_started {
            (*s).just_started = false;
            if complete::reovim_ins_compl_has_autocomplete(c.completion)
                && !buffer::reovim_char_avail(b)
                && (*super::cursor(e)).col > 0
            {
                (*s).character = crate::cursor::reovim_char_before_cursor((*t.indent).cursor);
                if crate::unicode::reovim_isprint((*s).character, (*t.text).chartab) {
                    complete::tail::reovim_ins_compl_enable_autocomplete(c.completion);
                    complete::tail::reovim_ins_compl_init_get_longest(c.completion);
                    super::controller::reovim_insert_do_complete(s, c);
                    super::controller::reovim_insert_handle_key_post(s, c);
                    return 1;
                }
            }
        }
        1
    }
}
#[repr(C)]
pub struct EntryHost {
    pub machine: *const MachineHost,
    pub normal_busy: *const i32,
    pub force_restart: *mut bool,
    pub sandbox: *const i32,
    pub quit: *const crate::command::lifecycle::LifecycleHost,
    pub errors: [*const u8; 2],
    pub start: *const super::start::StartHost,
}
impl EntryHost {
    #[inline]
    pub(crate) unsafe fn terminal_enter(&self) -> bool {
        unsafe { crate::terminal::reovim_terminal_enter() }
    }
    #[inline]
    unsafe fn expression_locked(&self) -> bool {
        unsafe {
            crate::command::lifecycle::reovim_cmd_expression_locked(super::retired::quit_host())
        }
    }
    #[inline]
    unsafe fn error(&self, which: i32) {
        unsafe {
            let e = &*(*(*(*(*(*self.machine).text).controller).lifecycle).arrow).edit;
            (*e.buffers).error(self.errors[usize::from(which != 0)]);
        }
    }
}

#[repr(C)]
struct Session {
    state: InsertState,
    host: *const MachineHost,
}
unsafe extern "C" fn check(state: *mut VimState) -> i32 {
    unsafe { reovim_insert_check(state, (*state.cast::<Session>()).host) }
}
unsafe extern "C" fn execute(state: *mut VimState, key: i32) -> i32 {
    unsafe { reovim_insert_execute(state, key, (*state.cast::<Session>()).host) }
}
/// # Safety
/// Native insert/terminal callbacks obey ownership and do not retain the stack session.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_edit(
    command: i32,
    start_line: bool,
    count: i32,
    host: *const EntryHost,
) -> bool {
    unsafe {
        let h = &*host;
        let machine = &*h.machine;
        let t = &*machine.text;
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        if !(*super::buffer(e)
            .add(machine.terminal_offset)
            .cast::<*mut core::ffi::c_void>())
        .is_null()
        {
            if *h.normal_busy != 0 {
                *l.restart_edit = 105;
                *super::retired::force_restart_edit() = true;
                return false;
            }
            return h.terminal_enter();
        }
        if *h.sandbox != 0 {
            h.error(0);
            return false;
        }
        if *t.text_lock != 0
            || complete::tail::reovim_ins_compl_active(c.completion)
            || *c.busy
            || (*c.completion).popup_visible()
            || h.expression_locked()
        {
            h.error(1);
            return false;
        }
        let mut session = Session {
            host: h.machine,
            state: InsertState {
                state: VimState {
                    check: Some(check),
                    execute,
                },
                command: core::ptr::null_mut(),
                minimum_column: 0,
                command_character: command,
                pending_command: 0,
                just_started: false,
                start_line: i32::from(start_line),
                count,
                character: 0,
                last_character: 0,
                index: 0,
                did_backspace: false,
                line_white: false,
                old_top_line: 0,
                old_top_fill: 0,
                inserted_space: 0,
                replace_state: 0,
                restarted_edit: 0,
                no_move: false,
            },
        };
        super::start::reovim_insert_enter(core::ptr::addr_of_mut!(session.state), h.start);
        session.state.character == 15
    }
}

impl MachineHost {
    #[inline]
    pub(crate) unsafe fn validate_column(&self, a0: *mut core::ffi::c_void) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::reovim_validate_cursor_col(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_top(&self, a0: *mut core::ffi::c_void, a1: i32) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::reovim_set_topline(a0, a1, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn cursorbind(&self) {
        unsafe {
            let e = &*(*(*(*(*self.text).controller).lifecycle).arrow).edit;
            let v = super::viewport(e);
            crate::cursor::viewport::scroll::reovim_do_check_cursorbind((*v).scroll)
        }
    }
}
