//! Insert key dispatch composes Rust controllers; viewport and command services keep their owners.
use super::controller::InsertState;
use crate::input::{buffer, complete};
#[repr(C)]
pub struct DispatchHost {
    pub keys: [i32; 61],
    pub command_window: *const i32,
    pub command_result: *mut i32,
    pub popup_active: *mut bool,
    pub popup_finish: *const bool,
    pub location_list: usize,
    pub undo_synced: usize,
    pub completion_option: usize,
    pub quickfix_flags: i32,
}
impl DispatchHost {
    #[inline]
    unsafe fn command(&self) {
        unsafe {
            let e = &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                .cast::<crate::input::edit::text::InsertTextHost>())
            .controller)
                .lifecycle)
                .arrow)
                .edit;
            crate::command::commandline::reovim_do_cmdline(
                core::ptr::null_mut(),
                Some(command_key_line),
                e.buffers.cast_mut().cast(),
                0,
                (&raw const crate::command::ex_docmd_retired::reovim_commandline_host)
                    .cast::<crate::command::commandline::CommandlineHost>(),
            );
        }
    }
    #[inline]
    unsafe fn quickfix(&self, text: *const u8) -> i32 {
        unsafe {
            crate::command::commandline::reovim_do_cmdline(
                text.cast_mut(),
                None,
                core::ptr::null_mut(),
                self.quickfix_flags,
                (&raw const crate::command::ex_docmd_retired::reovim_commandline_host)
                    .cast::<crate::command::commandline::CommandlineHost>(),
            )
        }
    }
}
// Like Native getcmdkeycmd, this getter is neither source/function/autocmd/loop input.
// Its cookie borrows the process-lifetime input Host and is not retained after do_cmdline.
unsafe extern "C-unwind" fn command_key_line(
    prompt: i32,
    cookie: *mut core::ffi::c_void,
    indent: i32,
    concatenate: bool,
) -> *mut u8 {
    unsafe {
        crate::input::buffer::reovim_getcmdkeycmd(
            prompt,
            core::ptr::null_mut(),
            indent,
            concatenate,
            cookie.cast(),
        )
    }
}

impl DispatchHost {
    #[inline]
    pub(crate) unsafe fn smart_indent(&self, character: i32) {
        unsafe {
            crate::value::indent::reovim_ins_try_si(
                character,
                (*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .indent,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn flush(&self) {
        unsafe {
            let e = &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                .cast::<crate::input::edit::text::InsertTextHost>())
            .controller)
                .lifecycle)
                .arrow)
                .edit;
            let m = super::messages(e);
            crate::ui::reovim_ui_flush((*m).ui)
        }
    }
}

const K_INS: i64 = -100000;
const K_KINS: i64 = -100001;
const K_SELECT: i64 = -100002;
const K_HELP: i64 = -100003;
const K_F1: i64 = -100004;
const K_XF1: i64 = -100005;
const K_ZERO: i64 = -100006;
const K_DEL: i64 = -100007;
const K_KDEL: i64 = -100008;
const K_BS: i64 = -100009;
const K_LEFTMOUSE: i64 = -100010;
const K_LEFTMOUSE_NM: i64 = -100011;
const K_LEFTDRAG: i64 = -100012;
const K_LEFTRELEASE: i64 = -100013;
const K_LEFTRELEASE_NM: i64 = -100014;
const K_MOUSEMOVE: i64 = -100015;
const K_MIDDLEMOUSE: i64 = -100016;
const K_MIDDLEDRAG: i64 = -100017;
const K_MIDDLERELEASE: i64 = -100018;
const K_RIGHTMOUSE: i64 = -100019;
const K_RIGHTDRAG: i64 = -100020;
const K_RIGHTRELEASE: i64 = -100021;
const K_X1MOUSE: i64 = -100022;
const K_X1DRAG: i64 = -100023;
const K_X1RELEASE: i64 = -100024;
const K_X2MOUSE: i64 = -100025;
const K_X2DRAG: i64 = -100026;
const K_X2RELEASE: i64 = -100027;
const K_MOUSEDOWN: i64 = -100028;
const K_MOUSEUP: i64 = -100029;
const K_MOUSELEFT: i64 = -100030;
const K_MOUSERIGHT: i64 = -100031;
const K_IGNORE: i64 = -100032;
const K_PASTE_START: i64 = -100033;
const K_EVENT: i64 = -100034;
const K_COMMAND: i64 = -100035;
const K_LUA: i64 = -100036;
const K_HOME: i64 = -100037;
const K_KHOME: i64 = -100038;
const K_S_HOME: i64 = -100039;
const K_C_HOME: i64 = -100040;
const K_END: i64 = -100041;
const K_KEND: i64 = -100042;
const K_S_END: i64 = -100043;
const K_C_END: i64 = -100044;
const K_LEFT: i64 = -100045;
const K_S_LEFT: i64 = -100046;
const K_C_LEFT: i64 = -100047;
const K_RIGHT: i64 = -100048;
const K_S_RIGHT: i64 = -100049;
const K_C_RIGHT: i64 = -100050;
const K_UP: i64 = -100051;
const K_S_UP: i64 = -100052;
const K_PAGEUP: i64 = -100053;
const K_KPAGEUP: i64 = -100054;
const K_DOWN: i64 = -100055;
const K_S_DOWN: i64 = -100056;
const K_PAGEDOWN: i64 = -100057;
const K_KPAGEDOWN: i64 = -100058;
const K_S_TAB: i64 = -100059;
const K_KENTER: i64 = -100060;
unsafe fn autocomplete(s: *mut InsertState, h: &DispatchHost, after_delete: bool) {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let e = &*(*(*c.lifecycle).arrow).edit;
        let b = &*e.buffers;
        if complete::reovim_ins_compl_has_autocomplete(
            (&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>(),
        ) && !buffer::reovim_char_avail(b)
        {
            if after_delete {
                if (*super::cursor(e)).col <= 0 {
                    return;
                }
                (*s).character = crate::cursor::reovim_char_before_cursor((*t.indent).cursor);
            }
            if crate::unicode::reovim_isprint((*s).character, (*t.text).chartab) {
                (*c.movement).redraw(*b.current_window, (*c.movement).redraw_valid);
                (*t.redraw).screen();
                h.flush();
                complete::tail::reovim_ins_compl_enable_autocomplete(
                    (&raw const crate::input::complete::retired::reovim_complete_host)
                        .cast::<crate::input::complete::CompleteHost>(),
                );
                super::controller::reovim_insert_do_complete(s, c);
            }
        }
    }
}
unsafe fn normal(s: *mut InsertState, h: &DispatchHost) {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        if *(&raw const crate::startup::globals_retired::p_paste).cast::<i32>() == 0 {
            let text = super::text::reovim_do_insert_char_pre((*s).character, t);
            if !text.is_null() {
                if *text != 0 && super::arrow::reovim_stop_arrow(a) != 0 {
                    let mut p = text;
                    while *p != 0 {
                        (*s).character = crate::utf8::reovim_utf_ptr2char(p);
                        if (*s).character == 13
                            || (*s).character == h.keys[60]
                            || (*s).character == 10
                        {
                            super::lifecycle::reovim_ins_eol((*s).character, l);
                        } else {
                            crate::storage::change::reovim_change_insert_character(
                                (*s).character,
                                t.changes,
                            );
                        }
                        p = p
                            .add(crate::grapheme::reovim_utfc_ptr2len(p, (*e.mbyte).compose)
                                as usize);
                    }
                    buffer::reovim_AppendToRedobuffLit(text, -1, b);
                }
                crate::allocation::reovim_xfree(text.cast(), e.allocation);
                (*s).character = 0;
            }
            if (*s).character == 0 {
                return;
            }
        }
        h.smart_indent((*s).character);
        if (*s).character == 32 {
            (*s).inserted_space = 1;
            if crate::value::indent::reovim_inindent(0, t.indent) {
                *e.cindent = false;
            }
            if *(&raw const crate::input::edit::retired::Insstart_blank_vcol).cast::<i32>()
                == m.max_column
                && (*super::cursor(e)).line == (*a.start).line
            {
                *(&raw const crate::input::edit::retired::Insstart_blank_vcol)
                    .cast::<i32>()
                    .cast_mut() = super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                );
            }
        }
        if crate::unicode::reovim_isword(
            (*s).character,
            super::buffer(e).add(t.keyword_offset).cast(),
            super::reovim_input_unicode_property,
        ) || (!super::arrow::reovim_echeck_abbr(
            if (*s).character >= 256 {
                (*s).character + 256
            } else {
                (*s).character
            },
            a,
        ) && (*s).character != 29)
        {
            super::text::reovim_insert_special((*s).character, 0, 0, t);
            *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() += 1;
            *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() += 1;
        }
        l.auto_format(false, true);
        a.open_fold();
        autocomplete(s, h, false);
    }
}
unsafe fn popup(s: *mut InsertState, h: &DispatchHost) {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let e = &*(*(*c.lifecycle).arrow).edit;
        if *h.popup_active {
            if (*(&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>())
            .popup_visible()
            {
                *super::retired::edit_submode_extra() = core::ptr::null_mut();
                super::controller::reovim_insert_do_complete(s, c);
                if *h.popup_finish {
                    complete::reovim_ins_compl_prep(
                        25,
                        (&raw const crate::input::complete::retired::reovim_complete_host)
                            .cast::<crate::input::complete::CompleteHost>(),
                    );
                }
            }
            *h.popup_active = false;
        }
        if *super::buffer(e).add(h.undo_synced).cast::<bool>() {
            *e.need_undo.cast_mut() = true;
        }
    }
}
/// # Safety
/// Live InsertState and Native owner services follow the original insert-key branch contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_handle_key(
    s: *mut InsertState,
    host: *const DispatchHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let cp = (&raw const crate::input::complete::retired::reovim_complete_host)
            .cast::<crate::input::complete::CompleteHost>();
        let raw = (*s).character;
        let key = if raw >= 0 {
            i64::from(raw)
        } else {
            h.keys
                .iter()
                .position(|k| *k == raw)
                .map_or(i64::MIN, |index| -100000 - index as i64)
        };
        match key {
            27 | 3 => {
                if raw != 27 || !super::arrow::reovim_echeck_abbr(283, a) {
                    if raw == 3 && *super::retired::cmdwin_type() != 0 {
                        *super::retired::cmdwin_result() = h.keys[32];
                        *(*b.state).interrupted.cast_mut() = false;
                        (*s).no_move = true;
                        return 0;
                    }
                    if raw == 3
                        && crate::storage::buffer::reovim_buffer_type(
                            super::buffer(e).cast(),
                            4,
                            (*t.changes).buffer,
                        )
                    {
                        if crate::value::expression::evaluator::prompt::reovim_prompt_interrupt(
                            (&raw const crate::input::edit::retired::reovim_prompt_host)
                                .cast::<crate::value::expression::evaluator::prompt::PromptHost>(),
                        ) {
                            if !crate::storage::buffer::reovim_buffer_type(
                                super::buffer(e).cast(),
                                4,
                                (*t.changes).buffer,
                            ) {
                                return 0;
                            }
                        } else {
                            return 0;
                        }
                    } else {
                        return 0;
                    }
                }
            }
            15 => {
                if complete::tail::reovim_ctrl_x_mode_omni(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else if !super::arrow::reovim_echeck_abbr(271, a) {
                    super::lifecycle::reovim_ins_ctrl_o(l);
                    if (*m.motion).virtual_flags(*b.current_window) & (*m.motion).onemore != 0 {
                        *super::retired::ins_at_eol() = false;
                        (*s).no_move = true;
                    }
                    (*s).count = 0;
                    return 0;
                }
            }
            K_INS | K_KINS => super::controller::reovim_ins_insert((*s).replace_state, c),
            K_SELECT => {}
            K_HELP | K_F1 | K_XF1 => {
                buffer::reovim_stuffcharReadbuff(h.keys[3], b);
                return 0;
            }
            32 | K_ZERO | 0 | 1 => {
                if raw == 32 && *b.modifiers != 4 {
                    normal(s, h);
                } else {
                    if super::text::reovim_stuff_inserted(0, 1, i32::from(raw == 1), t) == 0
                        && raw != 1
                    {
                        return 0;
                    }
                    (*s).inserted_space = 0;
                }
            }
            18 => {
                if complete::tail::reovim_ctrl_x_mode_register(cp)
                    && !complete::tail::reovim_ins_compl_active(cp)
                {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    super::register::reovim_ins_reg(
                        (&raw const crate::input::edit::retired::reovim_insert_register_host)
                            .cast::<crate::input::edit::register::RegisterInsertHost>(),
                    );
                    l.auto_format(false, true);
                    (*s).inserted_space = 0;
                }
            }
            7 => super::controller::reovim_ins_ctrl_g(c),
            30 => super::controller::reovim_ins_ctrl_hat(c),
            31 => {
                if *super::retired::p_ari() == 0 {
                    normal(s, h);
                } else {
                    super::controller::reovim_ins_ctrl_(c);
                }
            }
            4 | 20 => {
                if raw == 4 && complete::tail::reovim_ctrl_x_mode_path_defines(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else if raw == 20 && complete::tail::reovim_ctrl_x_mode_thesaurus(cp) {
                    if complete::reovim_check_compl_option(false, cp) {
                        super::controller::reovim_insert_do_complete(s, c);
                    }
                } else {
                    super::text::reovim_ins_shift(raw, (*s).last_character, t);
                    l.auto_format(false, true);
                    (*s).inserted_space = 0;
                }
            }
            K_DEL | K_KDEL => {
                super::controller::reovim_ins_del(c);
                l.auto_format(false, true);
            }
            K_BS | 8 => {
                (*s).did_backspace = super::backspace::reovim_ins_bs(
                    raw,
                    1,
                    core::ptr::addr_of_mut!((*s).inserted_space),
                    (&raw const crate::input::edit::retired::reovim_insert_backspace_host)
                        .cast::<crate::input::edit::backspace::BackspaceHost>(),
                );
                l.auto_format(false, true);
                if (*s).did_backspace {
                    autocomplete(s, h, true);
                }
            }
            23 => {
                if crate::storage::buffer::reovim_buffer_type(
                    super::buffer(e).cast(),
                    4,
                    (*t.changes).buffer,
                ) && *b.modifiers & 2 == 0
                {
                    buffer::reovim_stuffcharReadbuff(23, b);
                    *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() = 65;
                    (*s).no_move = true;
                    (*s).count = 0;
                    return 0;
                }
                (*s).did_backspace = super::backspace::reovim_ins_bs(
                    raw,
                    2,
                    core::ptr::addr_of_mut!((*s).inserted_space),
                    (&raw const crate::input::edit::retired::reovim_insert_backspace_host)
                        .cast::<crate::input::edit::backspace::BackspaceHost>(),
                );
                l.auto_format(false, true);
                if (*s).did_backspace {
                    autocomplete(s, h, true);
                }
            }
            21 => {
                if complete::tail::reovim_ctrl_x_mode_function(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    (*s).did_backspace = super::backspace::reovim_ins_bs(
                        raw,
                        4,
                        core::ptr::addr_of_mut!((*s).inserted_space),
                        (&raw const crate::input::edit::retired::reovim_insert_backspace_host)
                            .cast::<crate::input::edit::backspace::BackspaceHost>(),
                    );
                    l.auto_format(false, true);
                    (*s).inserted_space = 0;
                    if (*s).did_backspace {
                        autocomplete(s, h, true);
                    }
                }
            }
            K_LEFTMOUSE | K_LEFTMOUSE_NM | K_LEFTDRAG | K_LEFTRELEASE | K_LEFTRELEASE_NM
            | K_MOUSEMOVE | K_MIDDLEMOUSE | K_MIDDLEDRAG | K_MIDDLERELEASE | K_RIGHTMOUSE
            | K_RIGHTDRAG | K_RIGHTRELEASE | K_X1MOUSE | K_X1DRAG | K_X1RELEASE | K_X2MOUSE
            | K_X2DRAG | K_X2RELEASE => crate::cursor::mouse::click::reovim_ins_mouse(
                raw,
                (&raw const crate::cursor::mouse::retired::reovim_mouse_click_host)
                    .cast::<crate::cursor::mouse::click::Host>(),
            ),
            K_MOUSEDOWN => crate::cursor::mouse::control::reovim_ins_mousescroll(
                0,
                (&raw const crate::cursor::mouse::retired::reovim_mouse_control_host)
                    .cast::<crate::cursor::mouse::control::Host>(),
            ),
            K_MOUSEUP => crate::cursor::mouse::control::reovim_ins_mousescroll(
                1,
                (&raw const crate::cursor::mouse::retired::reovim_mouse_control_host)
                    .cast::<crate::cursor::mouse::control::Host>(),
            ),
            K_MOUSELEFT => crate::cursor::mouse::control::reovim_ins_mousescroll(
                -1,
                (&raw const crate::cursor::mouse::retired::reovim_mouse_control_host)
                    .cast::<crate::cursor::mouse::control::Host>(),
            ),
            K_MOUSERIGHT => crate::cursor::mouse::control::reovim_ins_mousescroll(
                -2,
                (&raw const crate::cursor::mouse::retired::reovim_mouse_control_host)
                    .cast::<crate::cursor::mouse::control::Host>(),
            ),
            K_IGNORE => {}
            K_PASTE_START => {
                buffer::reovim_paste_repeat(1, b);
                popup(s, h);
            }
            K_EVENT => {
                crate::input::state::reovim_state_handle_k_event(b.state);
                if *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 1 {
                    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = -1;
                }
                popup(s, h);
            }
            K_COMMAND => {
                h.command();
                popup(s, h);
            }
            K_LUA => {
                buffer::reovim_map_execute_lua(false, false, b);
                popup(s, h);
            }
            K_HOME | K_KHOME | K_S_HOME | K_C_HOME => super::movement::reovim_ins_home(raw, m),
            K_END | K_KEND | K_S_END | K_C_END => super::movement::reovim_ins_end(raw, m),
            K_LEFT => {
                if *b.modifiers & 6 != 0 {
                    super::movement::reovim_ins_s_left(m);
                } else {
                    super::movement::reovim_ins_left(m);
                }
            }
            K_S_LEFT | K_C_LEFT => super::movement::reovim_ins_s_left(m),
            K_RIGHT => {
                if *b.modifiers & 6 != 0 {
                    super::movement::reovim_ins_s_right(m);
                } else {
                    super::movement::reovim_ins_right(m);
                }
            }
            K_S_RIGHT | K_C_RIGHT => super::movement::reovim_ins_s_right(m),
            K_UP => {
                if (*cp).popup_visible() {
                    super::controller::reovim_insert_do_complete(s, c);
                } else if *b.modifiers & 2 != 0 {
                    super::movement::reovim_ins_pageup(m);
                } else {
                    super::movement::reovim_ins_up(false, m);
                }
            }
            K_S_UP | K_PAGEUP | K_KPAGEUP => {
                if (*cp).popup_visible() {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    super::movement::reovim_ins_pageup(m);
                }
            }
            K_DOWN => {
                if (*cp).popup_visible() {
                    super::controller::reovim_insert_do_complete(s, c);
                } else if *b.modifiers & 2 != 0 {
                    super::movement::reovim_ins_pagedown(m);
                } else {
                    super::movement::reovim_ins_down(false, m);
                }
            }
            K_S_DOWN | K_PAGEDOWN | K_KPAGEDOWN => {
                if (*cp).popup_visible() {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    super::movement::reovim_ins_pagedown(m);
                }
            }
            K_S_TAB | 9 => {
                if key == K_S_TAB {
                    (*s).character = 9;
                }
                if complete::tail::reovim_ctrl_x_mode_path_patterns(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    (*s).inserted_space = 0;
                    if super::spacing::reovim_ins_tab(
                        (&raw const crate::input::edit::retired::reovim_insert_spacing_host)
                            .cast::<crate::input::edit::spacing::SpacingHost>(),
                    ) {
                        normal(s, h);
                    } else {
                        l.auto_format(false, true);
                    }
                }
            }
            K_KENTER | 13 | 10 => {
                if key == K_KENTER {
                    (*s).character = 13;
                }
                if crate::storage::buffer::reovim_buffer_type(
                    super::buffer(e).cast(),
                    2,
                    (*t.changes).buffer,
                ) && (*s).character == 13
                {
                    let command = if (*(*b.current_window)
                        .cast::<u8>()
                        .add(h.location_list)
                        .cast::<*mut core::ffi::c_void>())
                    .is_null()
                    {
                        c".cc"
                    } else {
                        c".ll"
                    };
                    h.quickfix(command.as_ptr().cast_mut().cast());
                } else if *super::retired::cmdwin_type() != 0 {
                    *super::retired::cmdwin_result() = 13;
                    return 0;
                } else if *b.modifiers & 2 == 0
                    && crate::storage::buffer::reovim_buffer_type(
                        super::buffer(e).cast(),
                        4,
                        (*t.changes).buffer,
                    )
                {
                    crate::value::expression::evaluator::prompt::reovim_prompt_submit(
                        (&raw const crate::input::edit::retired::reovim_prompt_host)
                            .cast::<crate::value::expression::evaluator::prompt::PromptHost>(),
                    );
                    if !crate::storage::buffer::reovim_buffer_type(
                        super::buffer(e).cast(),
                        4,
                        (*t.changes).buffer,
                    ) {
                        return 0;
                    }
                } else {
                    if !super::lifecycle::reovim_ins_eol((*s).character, l) {
                        return 0;
                    }
                    l.auto_format(false, false);
                    (*s).inserted_space = 0;
                }
            }
            11 => {
                if complete::tail::reovim_ctrl_x_mode_dictionary(cp) {
                    if complete::reovim_check_compl_option(true, cp) {
                        super::controller::reovim_insert_do_complete(s, c);
                    }
                } else {
                    (*s).character = super::text::reovim_ins_digraph(t);
                    if (*s).character != 0 {
                        normal(s, h);
                    }
                }
            }
            24 => complete::reovim_ins_ctrl_x(cp),
            29 => {
                if complete::tail::reovim_ctrl_x_mode_tags(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    normal(s, h);
                }
            }
            6 => {
                if complete::tail::reovim_ctrl_x_mode_files(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    normal(s, h);
                }
            }
            115 | 19 => {
                if complete::tail::reovim_ctrl_x_mode_spell(cp) {
                    super::controller::reovim_insert_do_complete(s, c);
                } else {
                    normal(s, h);
                }
            }
            12 | 16 | 14 => {
                if (raw == 12 && !complete::tail::reovim_ctrl_x_mode_whole_line(cp))
                    || (**super::buffer(e).add(h.completion_option).cast::<*mut u8>() == 0
                        && (complete::tail::reovim_ctrl_x_mode_normal(cp)
                            || complete::tail::reovim_ctrl_x_mode_whole_line(cp))
                        && !complete::reovim_compl_status_local(cp))
                {
                    normal(s, h);
                } else {
                    super::controller::reovim_insert_do_complete(s, c);
                }
            }
            25 | 5 => {
                (*s).character = super::text::reovim_ins_ctrl_ey(raw, t);
            }
            _ => normal(s, h),
        }
        super::controller::reovim_insert_handle_key_post(s, c);
        1
    }
}
