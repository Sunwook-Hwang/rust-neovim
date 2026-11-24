//! Direct Rust methods replacing collapsed `OptionHost` C callback pointers.
use super::*;
use crate::{
    decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
    highlight::HlAttrs,
    value::{Callback, Dict, List, Value, mbyte::Position},
};
use core::ffi::c_void;

static mut CMDLINE_COLOR_PREVIOUS_PROMPT: u32 = u32::MAX;
static mut CMDLINE_COLOR_PREVIOUS_ERRORS: i32 = 0;
static mut COMPLETION_FIRST_MATCH: i32 = 0;
static mut CMDLINE_LEVEL: i32 = 0;

#[inline]
fn optval_type_name(kind: i32) -> *const u8 {
    match kind {
        -1 => c"nil".as_ptr().cast(),
        0 => c"boolean".as_ptr().cast(),
        1 => c"number".as_ptr().cast(),
        2 => c"string".as_ptr().cast(),
        _ => unreachable!(),
    }
}

#[inline]
unsafe fn write_i64_buf(buf: &mut [u8; 32], value: i64) -> *const u8 {
    let mut tmp = [0u8; 24];
    let mut len = 0usize;
    let neg = value < 0;
    let mut mag = value.unsigned_abs();
    loop {
        tmp[len] = b'0' + (mag % 10) as u8;
        len += 1;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    let mut pos = 0usize;
    if neg {
        buf[pos] = b'-';
        pos += 1;
    }
    while len > 0 {
        len -= 1;
        buf[pos] = tmp[len];
        pos += 1;
    }
    buf[pos] = 0;
    buf.as_ptr()
}

impl OptionHost {
    // ── Formatting & error string helpers ───────────────────────────────────
    #[inline]
    pub(crate) unsafe fn format_illegal(&self, out: *mut u8, capacity: usize, character: i32) {
        unsafe {
            let fmt =
                crate::options::retired::translate(c"E539: Illegal character <%s>".as_ptr().cast());
            let ch = crate::options::retired::transchar(character);
            snprintf(out, capacity, fmt, ch);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_after(&self, out: *mut u8, capacity: usize, character: i32) {
        unsafe {
            let fmt = crate::options::retired::translate(
                c"E535: Illegal character after <%c>".as_ptr().cast(),
            );
            snprintf(out, capacity, fmt, character);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_field(
        &self,
        out: *mut u8,
        capacity: usize,
        format: *const u8,
        field: *const u8,
    ) {
        unsafe {
            let fmt = crate::options::retired::translate(format);
            snprintf(out, capacity, fmt, field);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_number(&self, out: *mut u8, capacity: usize, value: i64) {
        unsafe {
            let mut buf = [0u8; 32];
            let s = write_i64_buf(&mut buf, value);
            snprintf(out, capacity, c"%s".as_ptr().cast(), s);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_quoted(&self, out: *mut u8, capacity: usize, value: *const u8) {
        unsafe {
            snprintf(out, capacity, c"\"%s\"".as_ptr().cast(), value);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_missing(&self, out: *mut u8, capacity: usize, character: i32) {
        unsafe {
            let fmt = crate::options::retired::translate(
                c"E526: Missing number after <%s>".as_ptr().cast(),
            );
            let ch = self.completion_translate_byte(character);
            snprintf(out, capacity, fmt, ch);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_event_name(
        &self,
        out: *mut u8,
        size: usize,
        subtract: bool,
        name: *const u8,
    ) {
        unsafe {
            let prefix: *const u8 = if subtract {
                c"-".as_ptr().cast()
            } else {
                c"".as_ptr().cast()
            };
            snprintf(out, size, c"%s%s".as_ptr().cast(), prefix, name);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_minimum(&self, out: *mut u8, size: usize, rows: bool, count: i32) {
        unsafe {
            let raw: *const u8 = if rows {
                c"E593: Need at least %d lines".as_ptr().cast()
            } else {
                c"E594: Need at least %d columns".as_ptr().cast()
            };
            let fmt = crate::options::retired::translate(raw);
            snprintf(out, size, fmt, count);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_type_error(
        &self,
        out: *mut u8,
        size: usize,
        name: *const u8,
        expected: i32,
        actual: i32,
        representation: *const u8,
    ) {
        unsafe {
            let fmt = crate::options::retired::translate(
                c"Invalid value for option '%s': expected %s, got %s %s"
                    .as_ptr()
                    .cast(),
            );
            snprintf(
                out,
                size,
                fmt,
                name,
                optval_type_name(expected),
                optval_type_name(actual),
                representation,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn format_unknown_option(&self, out: *mut u8, size: usize, name: *const u8) {
        unsafe {
            let fmt =
                crate::options::retired::translate(c"E355: Unknown option: %s".as_ptr().cast());
            snprintf(out, size, fmt, name);
        }
    }
    #[inline]
    pub(crate) unsafe fn format_option_error(
        &self,
        out: *mut u8,
        capacity: usize,
        error: *const u8,
    ) -> i32 {
        unsafe {
            let translated = crate::options::retired::translate(error);
            snprintf(out, capacity, c"%s".as_ptr().cast(), translated)
        }
    }
    #[inline]
    pub(crate) unsafe fn preview_window_error(&self) -> *const u8 {
        c"E590: A preview window already exists".as_ptr().cast()
    }
    #[inline]
    pub(crate) unsafe fn modeline_error(&self) -> *const u8 {
        c"E520: Not allowed in a modeline".as_ptr().cast()
    }
    #[inline]
    pub(crate) unsafe fn modeline_expression_error(&self) -> *const u8 {
        c"E992: Not allowed in a modeline when 'modelineexpr' is off"
            .as_ptr()
            .cast()
    }
    #[inline]
    pub(crate) unsafe fn quickfix_min_error(&self) -> *const u8 {
        c"E1542: Cannot have a negative or zero number of quickfix/location lists"
            .as_ptr()
            .cast()
    }
    #[inline]
    pub(crate) unsafe fn quickfix_max_error(&self) -> *const u8 {
        c"E1543: Cannot have more than a hundred quickfix/location lists"
            .as_ptr()
            .cast()
    }
    #[inline]
    pub(crate) unsafe fn number_required_error(&self) -> *const u8 {
        c"E521: Number required after =".as_ptr().cast()
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_changed_error(&self) -> *const u8 {
        c"E199: Active window or buffer changed or deleted"
            .as_ptr()
            .cast()
    }

    // ── Pure Rust / libc / static-counter helpers ───────────────────────────
    #[inline]
    pub(crate) unsafe fn user_id(&self) -> u32 {
        #[cfg(unix)]
        unsafe {
            getuid()
        }
        #[cfg(not(unix))]
        {
            1
        }
    }
    #[inline]
    pub(crate) unsafe fn option_write_header(
        &self,
        stream: *mut c_void,
        kind: i32,
        command: *const u8,
        name: *const u8,
        argument: *const u8,
    ) -> i32 {
        unsafe {
            match kind {
                0 => fprintf(stream, c"%s %s%s".as_ptr().cast(), command, argument, name),
                1 => fprintf(stream, c"%s %s=".as_ptr().cast(), command, name),
                2 => fprintf(stream, c"%s %s+=".as_ptr().cast(), command, name),
                _ => fprintf(stream, c"if &%s != '%s'".as_ptr().cast(), name, argument),
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn option_write_number(&self, stream: *mut c_void, number: i64) -> i32 {
        unsafe {
            let mut buf = [0u8; 32];
            let s = write_i64_buf(&mut buf, number);
            fputs(s, stream)
        }
    }
    #[inline]
    pub(crate) unsafe fn option_write_text(&self, stream: *mut c_void, text: *const u8) -> i32 {
        unsafe { fputs(text, stream) }
    }
    #[inline]
    pub(crate) unsafe fn option_write_eol(&self, stream: *mut c_void) -> i32 {
        unsafe { crate::ex_session::reovim_put_eol(stream) }
    }
    #[inline]
    pub(crate) unsafe fn option_write_line(&self, stream: *mut c_void, text: *mut u8) -> i32 {
        unsafe { crate::ex_session::reovim_put_line(stream, text) }
    }
    #[inline]
    pub(crate) unsafe fn option_write_escaped(
        &self,
        stream: *mut c_void,
        text: *const u8,
        kind: i32,
    ) -> i32 {
        unsafe {
            crate::input::mapping::reovim_put_escstr(
                stream,
                text,
                kind,
                (&raw const crate::input::digraph::retired::reovim_mapping_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_compare_insensitive(
        &self,
        a: *const u8,
        b: *const u8,
        size: usize,
    ) -> i32 {
        unsafe {
            let mut i = 0usize;
            while i < size {
                let ca = *a.add(i);
                let cb = *b.add(i);
                let la = ca.to_ascii_lowercase();
                let lb = cb.to_ascii_lowercase();
                if la != lb || ca == 0 {
                    return i32::from(la) - i32::from(lb);
                }
                i += 1;
            }
            0
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_is_user_command(&self, index: i32) -> bool {
        index < 0
    }
    #[inline]
    pub(crate) unsafe fn cmdline_color_error_limit(&self) -> i32 {
        1
    }
    #[inline]
    pub(crate) unsafe fn cmdline_color_previous_prompt(&self) -> *mut u32 {
        &raw mut CMDLINE_COLOR_PREVIOUS_PROMPT
    }
    #[inline]
    pub(crate) unsafe fn cmdline_color_previous_errors(&self) -> *mut i32 {
        &raw mut CMDLINE_COLOR_PREVIOUS_ERRORS
    }
    #[inline]
    pub(crate) unsafe fn completion_first_match(&self) -> *mut i32 {
        &raw mut COMPLETION_FIRST_MATCH
    }
    #[inline]
    pub(crate) unsafe fn cmdline_level(&self) -> *mut i32 {
        &raw mut CMDLINE_LEVEL
    }
    #[inline]
    pub(crate) unsafe fn is_tty(&self, name: *const u8) -> bool {
        unsafe { !reovim_find_tty_option_end(name, self).is_null() }
    }

    // ── Direct Spell & API incoming / native exports ────────────────────────
    #[inline]
    pub(crate) unsafe fn spell_language(&self, window: *mut c_void) -> *const u8 {
        unsafe { crate::spell::incoming::reovim_spell_option_language_direct(window) }
    }
    #[inline]
    pub(crate) unsafe fn valid_spellfile(&self, path: *const u8) -> bool {
        unsafe { crate::spell::incoming::reovim_spell_valid_file_direct(path) }
    }
    #[inline]
    pub(crate) unsafe fn valid_spelllang(&self, path: *const u8) -> bool {
        unsafe { crate::spell::incoming::reovim_spell_valid_language_direct(path) }
    }
    #[inline]
    pub(crate) unsafe fn spell_option(&self) -> *const u8 {
        unsafe { crate::spell::incoming::reovim_spell_option_direct() }
    }
    #[inline]
    pub(crate) unsafe fn reload_spell(&self) {
        unsafe { crate::spell::incoming::reovim_spell_reload_direct() }
    }
    #[inline]
    pub(crate) unsafe fn compile_spell_cap(&self, synblock: *mut c_void) -> *const u8 {
        unsafe { crate::spell::incoming::reovim_spell_compile_cap_direct(synblock) }
    }
    #[inline]
    pub(crate) unsafe fn clear_error(&self, err: *mut ApiError) {
        unsafe { crate::api::helpers::reovim_api_api_clear_error_native(err) }
    }
    #[inline]
    pub(crate) unsafe fn command_clear_error(&self, err: *mut ApiError) {
        unsafe { crate::api::helpers::reovim_api_api_clear_error_native(err) }
    }
    #[inline]
    pub(crate) unsafe fn create_namespace(&self) -> i32 {
        unsafe { crate::api::extmark::reovim_api_create_anonymous_namespace_native() }
    }
    #[inline]
    pub(crate) unsafe fn arena_dict(&self, arena: *mut c_void, size: usize) -> ApiDict {
        unsafe {
            crate::api::incoming::reovim_api_indirect_reovim_option_arena_dict(arena.cast(), size)
        }
    }
    #[inline]
    pub(crate) unsafe fn invalid_option_name(&self, err: *mut ApiError, name: *const u8) {
        unsafe {
            crate::api::incoming::reovim_api_indirect_reovim_option_invalid_option_name(err, name)
        }
    }
    #[inline]
    pub(crate) unsafe fn option_api_error(&self, err: *mut ApiError, text: *const u8) {
        unsafe { crate::api::incoming::reovim_api_indirect_reovim_option_api_error(err, text) }
    }
    #[inline]
    pub(crate) unsafe fn free_api_object(&self, obj: ApiObject) {
        unsafe { crate::api::helpers::reovim_api_api_free_object_native(obj) }
    }
    #[inline]
    pub(crate) unsafe fn command_try_enter(&self, state: *mut c_void) {
        unsafe { crate::api::incoming::reovim_api_indirect_reovim_command_try_enter(state) }
    }
    #[inline]
    pub(crate) unsafe fn command_try_leave(&self, state: *mut c_void, err: *mut ApiError) {
        unsafe { crate::api::incoming::reovim_api_indirect_reovim_command_try_leave(state, err) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_arena_array(
        &self,
        arena: *mut crate::ui::Arena,
        size: usize,
    ) -> ApiArray {
        unsafe { crate::api::incoming::reovim_api_direct_arena_array(arena.cast(), size) }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_create_buffer(
        &self,
        listed: bool,
        scratch: bool,
        err: *mut ApiError,
    ) -> i64 {
        unsafe {
            i64::from(crate::api::incoming::reovim_api_direct_nvim_create_buf(
                listed, scratch, err,
            ))
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_create_namespace(&self, name: ApiString) -> i64 {
        unsafe { crate::api::extmark::reovim_api_create_namespace_native(name) }
    }

    // ── Screen / Popup / Grid / Highlight / Indent / Fuzzy / Signs ──────────
    #[inline]
    pub(crate) unsafe fn briopt(&self, s: *mut u8, w: *mut c_void) -> bool {
        unsafe {
            crate::value::indent::reovim_briopt_check(
                s,
                w,
                (*(*self.completion_status()).lines()).indent,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn all_redraw(&self, kind: i32) {
        unsafe { crate::screen::reovim_redraw_all_later(kind, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_redraw(&self, kind: i32) {
        unsafe { crate::screen::reovim_redraw_curbuf_later(kind, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn redraw_buffer_status(&self, buffer: *mut c_void) {
        unsafe { crate::screen::reovim_redraw_buf_status_later(buffer, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn redraw_buffer(&self, buffer: *mut c_void, kind: i32) {
        unsafe { crate::screen::reovim_redraw_buf_later(buffer, kind, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn redraw_window_line(&self, window: *mut c_void, line: i32) {
        unsafe { crate::screen::reovim_redraw_winline(window, line, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn status_redraw_buffer(&self, buffer: *mut c_void) {
        unsafe { crate::screen::reovim_status_redraw_buf(buffer, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn compute_columns(&self) {
        unsafe { crate::screen::reovim_comp_col(self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn show_mode(&self) -> i32 {
        unsafe { crate::screen::reovim_showmode(self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn status_redraw(&self) {
        unsafe { crate::screen::reovim_status_redraw_curbuf(self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn screen_resize(&self, width: i32, height: i32) {
        unsafe { crate::screen::reovim_screen_resize(width, height, self.screen()) }
    }
    #[inline]
    pub(crate) unsafe fn glyph_from_char(&self, c: i32) -> u32 {
        unsafe {
            crate::grid::controller::abi::reovim_grid_schar_from_char(
                c,
                (&raw const crate::api::win_config::reovim_grid_host).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn glyph_from_string(&self, s: *const u8) -> u32 {
        unsafe {
            crate::grid::controller::abi::reovim_grid_schar_from_str(
                s,
                (&raw const crate::api::win_config::reovim_grid_host).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_grid_puts(
        &self,
        col: i32,
        text: *const u8,
        len: i32,
        attr: i32,
    ) -> i32 {
        unsafe {
            crate::grid::controller::abi::reovim_grid_grid_line_puts(
                col,
                text,
                len,
                attr,
                (&raw const crate::api::win_config::reovim_grid_host).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn invalidate_blends(&self) {
        unsafe {
            crate::highlight::core::abi::reovim_hlcore_hl_invalidate_blends(
                (*super::PROVIDERS).highlight(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn define_highlight(&self, ns: i32, id: i32, attrs: HlAttrs, link: i32) {
        unsafe {
            crate::highlight::core::abi::reovim_hlcore_ns_hl_def(
                ns,
                id,
                attrs,
                link,
                ptr::null_mut(),
                (*super::PROVIDERS).highlight(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn init_highlight(&self, both: bool, reset: bool) {
        unsafe {
            crate::highlight_group::reovim_init_highlight(both, reset, self.highlight_groups())
        }
    }
    #[inline]
    pub(crate) unsafe fn highlight_changed(&self) {
        unsafe { crate::highlight_group::reovim_highlight_changed(self.highlight_groups()) }
    }
    #[inline]
    pub(crate) unsafe fn popup_drawn(&self) -> bool {
        unsafe { crate::popupmenu::reovim_pum_drawn() }
    }
    #[inline]
    pub(crate) unsafe fn popup_height(&self) -> i32 {
        unsafe { crate::popupmenu::reovim_pum_get_height() }
    }
    #[inline]
    pub(crate) unsafe fn popup_clear(&self) {
        unsafe { crate::popupmenu::reovim_pum_clear() }
    }
    #[inline]
    pub(crate) unsafe fn popup_undisplay(&self, immediate: bool) {
        unsafe { crate::popupmenu::reovim_pum_undisplay(immediate) }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_hide_popup(&self, immediate: bool) {
        unsafe { crate::popupmenu::reovim_pum_undisplay(immediate) }
    }
    #[inline]
    pub(crate) unsafe fn popup_visible(&self) -> bool {
        unsafe { crate::popupmenu::reovim_pum_visible() }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_popup_check_clear(&self) {
        unsafe { crate::popupmenu::reovim_pum_check_clear() }
    }
    #[inline]
    pub(crate) unsafe fn fuzzy_string_match(&self, text: *mut u8, pattern: *const u8) -> i32 {
        unsafe {
            crate::fuzzy::reovim_fuzzy_match_str(
                text,
                pattern,
                &raw const crate::fuzzy::retired::reovim_fuzzy_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn fuzzy_string_convert(
        &self,
        fuzzy: *mut crate::completion::FuzzyString,
        matches: *mut *mut *mut u8,
        count: i32,
        functions: bool,
    ) {
        unsafe {
            crate::fuzzy::reovim_fuzzymatches_to_strmatches(
                fuzzy.cast(),
                matches,
                count,
                functions,
                &raw const crate::fuzzy::retired::reovim_fuzzy_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_callbacks(&self, args: *mut OptionSet) -> i32 {
        unsafe {
            crate::input::complete::reovim_set_cpt_callbacks(
                args,
                &raw const crate::input::complete::retired::reovim_complete_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_word_end(&self, ptr: *mut u8) -> *mut u8 {
        unsafe {
            crate::input::complete::reovim_find_word_end(
                ptr,
                &raw const crate::input::complete::retired::reovim_complete_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_use_popup(&self, needed: bool) -> bool {
        unsafe {
            crate::completion::boundary::reovim_cmdline_compl_use_pum(
                needed,
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn prompt_generation(&self) -> u32 {
        unsafe {
            crate::completion::boundary::reovim_get_cmdline_last_prompt_id(
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_initialize(&self, xp: *mut c_void) {
        unsafe {
            crate::completion::boundary::reovim_ExpandInit(
                xp,
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_init_search(&self, state: *mut c_void) {
        unsafe {
            crate::completion::boundary::reovim_init_incsearch_state(
                state,
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_ui_hide(&self, abort: bool) {
        unsafe {
            crate::completion::boundary::reovim_ui_ext_cmdline_hide(
                abort,
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn no_search_highlight(&self, flag: bool) {
        unsafe {
            crate::command::settings::reovim_set_no_hlsearch(
                flag,
                &raw const crate::command::ex_docmd_retired::reovim_ex_setting_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_sign_context(&self, xp: *mut c_void, arg: *mut u8) {
        unsafe {
            crate::signs::abi::reovim_sign_set_context_in_sign_cmd(
                xp,
                arg,
                (*self.completion_status()).signs(),
            )
        }
    }

    // ── Messages & UI (reached via self.screen.messages / .ui) ──────────────
    #[inline]
    pub(crate) unsafe fn validate_message_grid(&self) {
        unsafe { crate::message::reovim_msg_grid_validate((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_grid_validate(&self) {
        unsafe { crate::message::reovim_msg_grid_validate((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn messages_changed(&self) -> i32 {
        unsafe { crate::message::reovim_messagesopt_changed((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn verbose_stop(&self) {
        unsafe { crate::message::reovim_verbose_stop((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn verbose_open(&self) -> i32 {
        unsafe { crate::message::reovim_verbose_open((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn message_goto(&self, row: i32, col: i32) {
        unsafe { crate::message::reovim_msg_cursor_goto(row, col, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn message_clear(&self) {
        unsafe { crate::message::reovim_msg_clr_eos((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_clear_eos(&self) {
        unsafe { crate::message::reovim_msg_clr_eos((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn message_restart_cmdline(&self) {
        unsafe { crate::message::reovim_sb_text_restart_cmdline((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_text_end(&self) {
        unsafe { crate::message::reovim_sb_text_end_cmdline((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn message_character(&self, c: i32) {
        unsafe { crate::message::reovim_msg_putchar(c, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn message_text(
        &self,
        text: *const u8,
        len: i32,
        hl: i32,
        hist: bool,
    ) -> i32 {
        unsafe {
            crate::message::reovim_msg_outtrans_len(
                text,
                len,
                hl,
                hist,
                (*self.screen()).messages(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn message_advance(&self, col: i32) {
        unsafe { crate::message::reovim_msg_advance(col, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_message_check(&self) {
        unsafe { crate::message::reovim_msg_check((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_prompt_text(&self, s: *const u8, hl: i32, hist: bool) {
        unsafe { crate::message::reovim_msg_puts_hl(s, hl, hist, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_display_text(&self, s: *const u8, hl: i32, hist: bool) -> i32 {
        unsafe { crate::message::reovim_msg_outtrans(s, hl, hist, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_display_long(&self, s: *const u8, hl: i32) {
        unsafe { crate::message::reovim_msg_outtrans_long(s, hl, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_display_plain(&self, s: *const u8) {
        unsafe { crate::message::reovim_msg_puts(s, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_message_kind(&self, kind: *const u8) {
        unsafe { crate::message::reovim_msg_ext_set_kind(kind, (*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn option_list_kind(&self) {
        unsafe {
            crate::message::reovim_msg_ext_set_kind(
                c"list_cmd".as_ptr().cast(),
                (*self.screen()).messages(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn option_title(&self, kind: i32) {
        unsafe {
            let raw: *const u8 = match kind {
                0 => c"\n--- Options ---".as_ptr().cast(),
                1 => c"\n--- Global option values ---".as_ptr().cast(),
                _ => c"\n--- Local option values ---".as_ptr().cast(),
            };
            let title = crate::options::retired::translate(raw);
            crate::message::reovim_msg_puts_title(title, (*self.screen()).messages());
        }
    }
    #[inline]
    pub(crate) unsafe fn empty_message(&self) {
        unsafe {
            let _ = crate::message::reovim_msg(c"".as_ptr().cast(), 0, (*self.screen()).messages());
        }
    }
    #[inline]
    pub(crate) unsafe fn variable_error(&self) {
        unsafe {
            let msg = crate::options::retired::translate(c"E356: get_varp ERROR".as_ptr().cast());
            crate::message::reovim_iemsg(msg, (*self.screen()).messages());
        }
    }
    #[inline]
    pub(crate) unsafe fn search_message_start(&self) {
        unsafe { crate::message::reovim_msg_starthere((*self.screen()).messages()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_message_scroll_up(&self, throttle: bool, zerocmd: bool) {
        unsafe {
            crate::message::reovim_msg_scroll_up(throttle, zerocmd, (*self.screen()).messages())
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_message_puts_len(
        &self,
        s: *const u8,
        len: isize,
        hl: i32,
        hist: bool,
    ) {
        unsafe {
            crate::message::reovim_msg_puts_len(s, len, hl, hist, (*self.screen()).messages())
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_shape(&self) {
        unsafe { crate::ui::reovim_ui_cursor_shape((*(*self.screen()).messages()).ui()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_ui_flush(&self) {
        unsafe { crate::ui::reovim_ui_flush((*(*self.screen()).messages()).ui()) }
    }
    #[inline]
    pub(crate) unsafe fn search_busy_start(&self) {
        unsafe { crate::ui::reovim_ui_busy_start((*(*self.screen()).messages()).ui()) }
    }
    #[inline]
    pub(crate) unsafe fn search_busy_stop(&self) {
        unsafe { crate::ui::reovim_ui_busy_stop((*(*self.screen()).messages()).ui()) }
    }

    // ── Options / Completion / Syntax / Search / Mbyte / Text / UTF8 ────────
    #[inline]
    pub(crate) unsafe fn fill_cursorline_flags(&self, val: *mut u8, win: *mut c_void) -> i32 {
        unsafe { reovim_fill_culopt_flags(val, win, self) }
    }
    #[inline]
    pub(crate) unsafe fn check_wildmode(&self) -> i32 {
        unsafe { crate::completion::reovim_check_opt_wim(self) }
    }
    #[inline]
    pub(crate) unsafe fn set_fileformat_string(&self, s: *const u8, flags: i32) {
        unsafe {
            let value = OptionValue {
                kind: 2,
                data: OptionData {
                    string: OptionString {
                        data: s.cast_mut(),
                        size: bytes(s).len(),
                    },
                },
            };
            reovim_set_option_direct(super::FILEFORMAT_INDEX, value, flags, 0, self);
        }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn expand_generic(
        &self,
        pattern: *const u8,
        xp: *mut c_void,
        regmatch: *mut c_void,
        out: *mut *mut *mut u8,
        count: *mut i32,
        getter: OptionGetter,
        escape: bool,
    ) {
        unsafe {
            crate::completion::reovim_ExpandGeneric(
                pattern,
                xp,
                regmatch.cast(),
                out,
                count,
                getter,
                escape,
                self,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_wildcard_context(
        &self,
        command: *mut c_void,
        argument: *const u8,
        filter: bool,
        xp: *mut c_void,
        context: *mut i32,
    ) {
        unsafe {
            crate::completion::reovim_set_context_for_wildcard_arg(
                command, argument, filter, xp, context, self,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn title_changed(&self) {
        unsafe { lifecycle::reovim_did_set_title() }
    }
    #[inline]
    pub(crate) unsafe fn redraw_titles(&self) {
        unsafe { lifecycle::reovim_redraw_titles() }
    }
    #[inline]
    pub(crate) unsafe fn check_blending(&self, window: *mut c_void) {
        unsafe { lifecycle::reovim_check_blending(window) }
    }
    #[inline]
    pub(crate) unsafe fn expand_string_generic(
        &self,
        args: *mut OptionExpand,
        count: *mut i32,
        matches: *mut *mut *mut u8,
    ) -> i32 {
        unsafe { strings::reovim_expand_set_str_generic(args, count, matches) }
    }
    #[inline]
    pub(crate) unsafe fn canon_encoding(&self, enc: *mut u8) -> *mut u8 {
        unsafe { crate::value::mbyte::reovim_enc_canonize(enc, self.mbyte()) }
    }
    #[inline]
    pub(crate) unsafe fn reset_highlight_expansion(&self) {
        unsafe { crate::syntax::reovim_reset_expand_highlight(self.completion_syntax()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_save_search(&self) {
        unsafe { crate::search::patterns::reovim_save_search_patterns(self.completion_search()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_restore_search(&self) {
        unsafe { crate::search::patterns::reovim_restore_search_patterns(self.completion_search()) }
    }
    #[inline]
    pub(crate) unsafe fn character(&self, p: *const u8) -> i32 {
        unsafe { crate::utf8::reovim_utf_ptr2char(p) }
    }
    #[inline]
    pub(crate) unsafe fn cluster_length(&self, p: *const u8) -> i32 {
        unsafe {
            if *p == 0 {
                return 0;
            }
            if *p < 0x80 && *p.add(1) < 0x80 {
                return 1;
            }
            crate::grapheme::reovim_cluster_len(
                p,
                0,
                false,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *self.arabic_shape() != 0 && *self.terminal_bidi() == 0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn hex_pair(&self, p: *const u8) -> i32 {
        unsafe { crate::text::reovim_text_hexbyte(p) }
    }
    #[inline]
    pub(crate) unsafe fn init_chartab(&self) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_buf_init_chartab(
                (*self.windows()).text_host,
                *(*self.windows()).current_buf,
                true,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_chartab(&self, buf: *mut c_void, global: bool) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_buf_init_chartab(
                (*self.windows()).text_host,
                buf,
                global,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn check_keyword(&self, var: *mut u8) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_parse_isopt(
                (*self.windows()).text_host,
                var,
                ptr::null_mut(),
                true,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn char_cells(&self, c: i32) -> i32 {
        unsafe { crate::value::expression::text::reovim_char2cells((*self.windows()).text_host, c) }
    }
    #[inline]
    pub(crate) unsafe fn digits_int(&self, pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_getdigits_int(
                (*self.windows()).text_host,
                pp,
                strict,
                def,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_translate_byte(&self, c: i32) -> *mut u8 {
        unsafe {
            crate::value::expression::text::reovim_transchar_byte_buf(
                (*self.windows()).text_host,
                *(*self.windows()).current_buf,
                c,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn menu_separator(&self, name: *const u8) -> bool {
        unsafe { crate::menu::reovim_menu_is_separator(name) }
    }
    #[inline]
    pub(crate) unsafe fn completion_is_directory(&self, name: *const u8) -> bool {
        unsafe { crate::filesystem::reovim_os_isdir(name) }
    }
    #[inline]
    pub(crate) unsafe fn completion_next_command(&self, p: *const u8) -> *mut u8 {
        unsafe { crate::command::arguments::reovim_cmd_find_nextcmd(p) }
    }
    #[inline]
    pub(crate) unsafe fn search_skip_range(&self, cmd: *const u8, ctx: *mut i32) -> *mut u8 {
        unsafe { crate::command::reovim_ex_range(cmd, ctx, 0) }
    }

    // ── Evaluator / Expression / Vars / Userfunc / Lua / Hashtab ────────────
    #[inline]
    pub(crate) unsafe fn unlet(&self, name: *const u8, len: usize, force: bool) -> i32 {
        unsafe {
            crate::value::expression::evaluator::parser::reovim_do_unlet(
                self.command_evaluator(),
                name,
                len,
                force,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn option_as_tv(&self, value: OptionValue, numbool: bool) -> Value {
        unsafe {
            let eval_val: crate::value::expression::evaluator::OptionValue =
                core::ptr::read((&raw const value).cast());
            crate::value::expression::evaluator::reovim_optval_as_tv(
                self.command_evaluator(),
                eval_val,
                numbool,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_vim_string(&self, index: i32, value: *const u8, size: isize) {
        unsafe {
            crate::value::expression::evaluator::reovim_set_vim_var_string(
                self.command_evaluator(),
                index,
                value,
                size,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn callback_free(&self, cb: *mut Callback) {
        unsafe { crate::value::expression::reovim_callback_free(self.completion_expression(), cb) }
    }
    #[inline]
    pub(crate) unsafe fn callback_from_value(&self, cb: *mut Callback, arg: *const Value) -> bool {
        unsafe {
            crate::value::expression::evaluator::reovim_callback_from_typval(
                self.command_evaluator(),
                cb,
                arg,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn variable_value(&self, name: *const u8) -> *mut u8 {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
                name,
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn get_vim_string(&self, index: i32) -> *mut u8 {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_get_string(
                index,
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_vim_value(&self, index: i32, value: *mut Value) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_set_value(
                index,
                value,
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn reset_option_vars(&self) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_reset_options(
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn script_heredoc(
        &self,
        command: *mut c_void,
        cmd: *mut u8,
        script: bool,
    ) -> *mut List {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_heredoc(
                command.cast(),
                cmd,
                script,
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_color_global_dictionary(&self) -> *mut Dict {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_get_global_dict(
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_set_variable_character(&self, c: i32) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_set_char(
                c,
                (*(*self.screen()).messages()).vars(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn scriptlocal_name(&self, name: *mut u8) -> *mut u8 {
        unsafe {
            crate::value::expression::evaluator::userfunc::reovim_user_get_scriptlocal_funcname(
                (*(*(*self.screen()).messages()).vars()).user(),
                name,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_hash_insert(
        &self,
        ht: *mut crate::hashtab::HashTable,
        hi: *mut crate::hashtab::HashItem,
        key: *mut u8,
        hash: usize,
    ) {
        unsafe {
            crate::hashtab::reovim_hash_add_item_full(
                ht,
                hi,
                key,
                hash,
                (*(*(*self.screen()).messages()).vars()).hash(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn lua_set_context(&self, current: *mut OptionContext) {
        unsafe {
            crate::lua::converter::executor::reovim_lua_set_sctx(
                current.cast(),
                (*(*(*self.screen()).messages()).ui()).lua_runtime(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn call_user_lua(&self, xp: *mut c_void, result: *mut Value) {
        unsafe {
            crate::lua::converter::executor::reovim_lua_user_expand(
                xp,
                result,
                (*(*(*self.screen()).messages()).ui()).lua_runtime(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_lua_matches(
        &self,
        count: *mut i32,
        results: *mut *mut *mut u8,
    ) -> i32 {
        unsafe {
            crate::lua::converter::executor::reovim_lua_expand_get_matches(
                count,
                results,
                (*(*(*self.screen()).messages()).ui()).lua_runtime(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_lua_pattern(&self, xp: *mut c_void) {
        unsafe {
            crate::lua::converter::executor::reovim_lua_expand_pat(
                xp,
                (*(*(*self.screen()).messages()).ui()).lua_runtime(),
            )
        }
    }

    // ── Input / Digraph / Mapping / State / Register / Clipboard / History ──
    #[inline]
    pub(crate) unsafe fn init_keymap(&self) -> *mut u8 {
        unsafe { crate::input::digraph::reovim_keymap_init() }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_digraph(&self, ch: i32) -> i32 {
        unsafe { crate::input::digraph::reovim_do_digraph(ch) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_get_digraph(&self, cmdline: bool) -> i32 {
        unsafe { crate::input::digraph::reovim_get_digraph(cmdline) }
    }
    #[inline]
    pub(crate) unsafe fn stuff_character(&self, c: i32) {
        unsafe {
            crate::input::buffer::reovim_stuffcharReadbuff(
                c,
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_character_available(&self) -> bool {
        unsafe {
            crate::input::buffer::reovim_char_avail(
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_peek_character(&self) -> i32 {
        unsafe {
            crate::input::buffer::reovim_vpeekc(
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_insert_typeahead(
        &self,
        s: *mut u8,
        noremap: i32,
        offset: i32,
        nottyped: bool,
        silent: bool,
    ) -> i32 {
        unsafe {
            crate::input::buffer::reovim_ins_typebuf(
                s,
                noremap,
                offset,
                nottyped,
                silent,
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn command_stuff_empty(&self) -> bool {
        unsafe {
            crate::input::buffer::reovim_stuff_empty(
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn command_peek_any(&self) -> i32 {
        unsafe {
            crate::input::buffer::reovim_vpeekc_any(
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_plain_character(&self) -> i32 {
        unsafe {
            crate::input::buffer::reovim_plain_vgetc(
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_unget_character(&self, c: i32) {
        unsafe {
            crate::input::buffer::reovim_vungetc(
                c,
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_get_character(&self) -> i32 {
        unsafe {
            crate::input::buffer::reovim_vgetc(
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_stuff_read_buffer(&self, s: *const u8) {
        unsafe {
            crate::input::buffer::reovim_stuffReadbuffSpec(
                s,
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_execute_lua(&self, may_repeat: bool, discard: bool) -> bool {
        unsafe {
            crate::input::buffer::reovim_map_execute_lua(
                may_repeat,
                discard,
                (&raw const crate::input::digraph::retired::reovim_input_buffer_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_beep_flush(&self) {
        unsafe { crate::input::reader::reovim_beep_flush(crate::input::reader::rh_hf::mapping()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_mappings(
        &self,
        pat: *mut u8,
        regmatch: *mut crate::regex::Match,
        count: *mut i32,
        matches: *mut *mut *mut u8,
    ) -> i32 {
        unsafe {
            crate::input::mapping::reovim_ExpandMappings(
                pat,
                regmatch,
                count,
                matches,
                (&raw const crate::input::digraph::retired::reovim_mapping_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_check_abbreviation(
        &self,
        c: i32,
        line: *mut u8,
        col: i32,
        mincol: i32,
    ) -> bool {
        unsafe {
            crate::input::mapping::reovim_check_abbr(
                c,
                line,
                col,
                mincol,
                (&raw const crate::input::digraph::retired::reovim_mapping_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn command_language_mapping(
        &self,
        rhs: *const u8,
        mode: i32,
        abbr: bool,
    ) -> bool {
        unsafe {
            crate::input::mapping::reovim_map_to_exists_mode(
                rhs,
                mode,
                abbr,
                (&raw const crate::input::digraph::retired::reovim_mapping_host),
            )
        }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn completion_map_context(
        &self,
        xp: *mut c_void,
        cmd: *mut u8,
        arg: *mut u8,
        force: bool,
        abbrev: bool,
        unmap: bool,
        index: i32,
    ) -> *mut u8 {
        unsafe {
            crate::input::mapping::reovim_set_context_in_map_cmd(
                xp,
                cmd,
                arg,
                force,
                abbrev,
                unmap,
                index,
                (&raw const crate::input::digraph::retired::reovim_mapping_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_add_mapping(
        &self,
        lhs: *const u8,
        rhs: *const u8,
        mode: i32,
        buffer: bool,
    ) {
        unsafe {
            crate::input::mapping::entry::reovim_mapping_add(
                lhs.cast_mut(),
                rhs.cast_mut(),
                mode,
                buffer,
                (&raw const crate::input::digraph::retired::reovim_mapping_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn command_safe_state(&self, safe: bool) {
        unsafe {
            crate::input::state::reovim_may_trigger_safestate(
                safe,
                crate::input::buffer::buffer_hf::state(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_handle_event(&self) {
        unsafe {
            crate::input::state::reovim_state_handle_k_event(
                crate::input::buffer::buffer_hf::state(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_mode_changed(&self) {
        unsafe {
            crate::input::state::reovim_may_trigger_modechanged(
                crate::input::buffer::buffer_hf::state(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn expression_map_locked(&self) -> bool {
        unsafe {
            crate::command::lifecycle::reovim_cmd_expression_locked(
                (*(*self.screen()).messages()).sleep_host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_valid_register(&self, reg: i32, writing: bool) -> bool {
        unsafe {
            crate::input::register::reovim_valid_yank_reg(
                reg,
                writing,
                (*(*self.screen()).messages()).registers(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_special_register(
        &self,
        reg: i32,
        output: *mut *mut u8,
        allocated: *mut bool,
        error: bool,
    ) -> bool {
        unsafe {
            crate::input::register::reovim_get_spec_reg(
                reg,
                output,
                allocated,
                error,
                (*(*self.screen()).messages()).registers(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_register_paste(
        &self,
        reg: i32,
        literal: bool,
        remcr: bool,
    ) -> bool {
        unsafe {
            crate::input::register::reovim_cmdline_paste_reg(
                reg,
                literal,
                remcr,
                (*(*self.screen()).messages()).registers(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_expression_register(&self) -> i32 {
        unsafe {
            crate::input::register::reovim_get_expr_register(
                (*(*self.screen()).messages()).registers(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_expression_line(&self) -> *mut u8 {
        unsafe {
            crate::input::register::reovim_get_expr_line((*(*self.screen()).messages()).registers())
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_save_batch(&self) -> i32 {
        unsafe { crate::input::clipboard::reovim_clipboard_save() }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_restore_batch(&self, saved: i32) {
        unsafe { crate::input::clipboard::reovim_clipboard_restore(saved) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_paste_breakcheck(&self) {
        unsafe { crate::input::os::reovim_line_breakcheck(&raw const reovim_os_input_host) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_history_length(&self) -> i32 {
        unsafe { crate::input::reovim_history_length(&raw const reovim_input_host) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_history_index(&self, hist_type: i32) -> *mut i32 {
        unsafe {
            crate::input::reovim_history_index_pointer(hist_type, &raw const reovim_input_host)
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_history_entries(&self, hist_type: i32) -> *mut c_void {
        unsafe {
            crate::input::reovim_history_table(hist_type, &raw const reovim_input_host).cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_history_initialize(&self) {
        unsafe { crate::input::reovim_init_history(&raw const reovim_input_host) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_history_type(&self, c: i32) -> i32 {
        unsafe { crate::input::reovim_hist_char2type(c, &raw const reovim_input_host) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_history_add(
        &self,
        hist_type: i32,
        text: *const u8,
        len: usize,
        mapping: bool,
        sep: i32,
    ) {
        unsafe {
            crate::input::reovim_add_to_history(
                hist_type,
                text,
                len,
                mapping,
                sep,
                &raw const reovim_input_host,
            )
        }
    }

    // ── Fold / Storage / Memline / Undo / Normal Mode / Extmark ─────────────
    #[inline]
    pub(crate) unsafe fn fold_expression(&self, w: *mut c_void) -> bool {
        unsafe { crate::fold::reovim_fold_method_expr(w, &raw const reovim_fold_host) }
    }
    #[inline]
    pub(crate) unsafe fn fold_indent(&self, w: *mut c_void) -> bool {
        unsafe { crate::fold::reovim_fold_method_indent(w, &raw const reovim_fold_host) }
    }
    #[inline]
    pub(crate) unsafe fn fold_marker(&self, w: *mut c_void) -> bool {
        unsafe { crate::fold::reovim_fold_method_marker(w, &raw const reovim_fold_host) }
    }
    #[inline]
    pub(crate) unsafe fn fold_diff(&self, w: *mut c_void) -> bool {
        unsafe { crate::fold::reovim_fold_method_diff(w, &raw const reovim_fold_host) }
    }
    #[inline]
    pub(crate) unsafe fn fold_syntax(&self, w: *mut c_void) -> bool {
        unsafe { crate::fold::reovim_fold_method_syntax(w, &raw const reovim_fold_host) }
    }
    #[inline]
    pub(crate) unsafe fn fold_update(&self, w: *mut c_void) {
        unsafe { crate::fold::reovim_fold_update_all(w, &raw const reovim_fold_mutation_host) }
    }
    #[inline]
    pub(crate) unsafe fn new_fold_level(&self) {
        unsafe { crate::fold::reovim_fold_new_level(&raw const reovim_fold_query_host) }
    }
    #[inline]
    pub(crate) unsafe fn prompt_buffer(&self, b: *mut c_void) -> bool {
        unsafe {
            crate::storage::buffer::reovim_buffer_type(
                b,
                4,
                (*self.completion_status()).storage_buffer(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn save_file_format(&self, b: *mut c_void) {
        unsafe {
            crate::storage::change::reovim_change_save_format(
                b,
                &raw const reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn open_swap(&self, b: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_open_file(
                b,
                &raw const REOVIM_STORAGE_LIFECYCLE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn open_swapfiles(&self) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_all(
                0,
                false,
                &raw const REOVIM_STORAGE_LIFECYCLE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn memline_flags(&self, b: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_set_flags(
                b,
                &raw const REOVIM_STORAGE_LIFECYCLE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_is_changed(&self) -> bool {
        unsafe {
            crate::storage::undo::reovim_undo_current_changed(
                (&raw const crate::storage::undo::retired::reovim_storage_undo_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn undo_sync(&self, force: bool) {
        unsafe {
            crate::storage::undo::reovim_undo_sync(
                force,
                (&raw const crate::storage::undo::retired::reovim_storage_undo_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn undo_hash(&self, b: *mut c_void, hash: *mut u8) {
        unsafe {
            crate::storage::undo::metadata::reovim_undo_hash(
                b,
                hash,
                (&raw const crate::storage::undo::retired::reovim_storage_undo_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn read_undo(&self, name: *mut u8, hash: *const u8, orig: *const u8) {
        unsafe { crate::storage::undo::file::reovim_undo_read_file(name, hash, orig) }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_clear_undo(&self, b: *mut c_void) {
        unsafe {
            crate::storage::undo::reovim_undo_clear(
                b,
                (&raw const crate::storage::undo::retired::reovim_storage_undo_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_free_blocks(&self, b: *mut c_void) {
        unsafe {
            crate::storage::undo::reovim_undo_block_free(
                b,
                (&raw const crate::storage::undo::retired::reovim_storage_undo_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_current_line(&self, line: i32) -> *mut u8 {
        unsafe { crate::storage::memline::reovim_ml_get(line, &raw const REOVIM_MEMLINE_HOST.0) }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_position_increase(&self, lp: *mut Position) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_increment_skip(
                lp.cast(),
                &raw const REOVIM_MEMLINE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_position_decrease(&self, lp: *mut Position) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_decrement_skip(
                lp.cast(),
                &raw const REOVIM_MEMLINE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_append_line(
        &self,
        lnum: i32,
        line: *mut u8,
        len: i32,
        newfile: bool,
    ) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_append_current(
                lnum,
                line,
                len,
                i32::from(newfile),
                &raw const REOVIM_MEMLINE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_replace_line(&self, lnum: i32, line: *mut u8, copy: bool) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_replace_current(
                lnum,
                line,
                copy,
                &raw const REOVIM_MEMLINE_HOST.0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn check_scrollbind(&self, check: bool) {
        unsafe {
            crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(
                check,
                &raw const reovim_normal_mode_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn get_topline(&self, w: *mut c_void) -> i32 {
        unsafe {
            crate::value::normal_mode::scrollbind::reovim_get_vtopline(
                w,
                &raw const reovim_normal_mode_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_normal_enter(&self, cmdwin: bool, noexmode: bool) {
        unsafe {
            crate::value::normal_mode::state::reovim_normal_enter(
                cmdwin,
                noexmode,
                &raw const reovim_normal_mode_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_clear_marks(
        &self,
        buf: *mut c_void,
        ns: u32,
        lr: i32,
        lc: i32,
        ur: i32,
        uc: i32,
    ) -> bool {
        unsafe { crate::extmark::abi::reovim_em_extmark_clear(buf, ns, lr, lc, ur, uc) }
    }

    // ── Autocmd / Regex / Parser / Write / Arena / Env ──────────────────────
    #[inline]
    pub(crate) unsafe fn autocommands(
        &self,
        event: i32,
        fname: *mut u8,
        io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                event,
                fname,
                io,
                force,
                buf,
                &raw const reovim_autocmd_dispatch_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn command_has_event(&self, event: i32) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_has_event(
                event,
                &raw const reovim_autocmd_dispatch_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_block_events(&self) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_block(&raw const reovim_autocmd_dispatch_host)
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_unblock_events(&self) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_unblock(
                &raw const reovim_autocmd_dispatch_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn option_context_prepare(&self, state: *mut c_void, buf: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_prepare(
                state.cast(),
                buf,
                &raw const reovim_autocmd_context_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn option_context_restore(&self, state: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_restore(
                state.cast(),
                &raw const reovim_autocmd_context_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_prepare_buffer(&self, state: *mut c_void, buf: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_prepare(
                state.cast(),
                buf,
                &raw const reovim_autocmd_context_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_restore_buffer(&self, state: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_restore(
                state.cast(),
                &raw const reovim_autocmd_context_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn event_name(&self, xp: *mut c_void, index: i32, window: bool) -> *mut u8 {
        unsafe {
            crate::autocmd::groups::reovim_autocmd_event_no_group(
                xp,
                index,
                window,
                core::ptr::null(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn regex_execute(
        &self,
        regmatch: *mut c_void,
        line: *const u8,
        col: i32,
    ) -> i32 {
        unsafe {
            i32::from(crate::regex::boundaries::reovim_regex_exec(
                regmatch.cast(),
                line,
                col,
                &raw const reovim_regex_boundary_host,
            ))
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_free_regex(&self, prog: *mut crate::regex::Prog) {
        unsafe {
            crate::regex::boundaries::reovim_regex_free_program(
                prog.cast(),
                &raw const reovim_regex_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn search_parse_modifiers(
        &self,
        command: *mut c_void,
        error: *mut *const u8,
        modifiers: *mut c_void,
        skip: bool,
    ) -> i32 {
        unsafe {
            crate::command::parser::reovim_parse_modifiers(
                command.cast(),
                error,
                modifiers.cast(),
                skip,
                &raw const reovim_command_parser_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn search_parse_address(
        &self,
        command: *mut c_void,
        error: *mut *const u8,
        silent: bool,
    ) -> i32 {
        unsafe {
            crate::command::parser::reovim_parse_address(
                command.cast(),
                error,
                silent,
                &raw const reovim_command_parser_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_parse(
        &self,
        text: *mut *mut u8,
        command: *mut c_void,
        parsed: *mut c_void,
        error: *mut *const u8,
    ) -> bool {
        unsafe {
            crate::command::parser::reovim_parse_cmdline(
                text,
                command.cast(),
                parsed.cast(),
                error,
                &raw const reovim_command_parser_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdpreview_rename_buffer(&self, name: *const u8) -> i32 {
        unsafe {
            crate::command::write_commands::reovim_write_rename(
                name.cast_mut(),
                &raw const reovim_write_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_arena_alloc(
        &self,
        arena: *mut crate::ui::Arena,
        size: usize,
        align: bool,
    ) -> *mut u8 {
        unsafe {
            crate::allocation::reovim_arena_alloc(
                arena.cast(),
                size,
                align,
                &raw const reovim_allocation_host,
            )
            .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_arena_finish(&self, arena: *mut crate::ui::Arena) -> *mut c_void {
        unsafe {
            crate::allocation::reovim_arena_finish(arena.cast(), &raw const reovim_allocation_host)
                .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdline_arena_free(&self, memory: *mut c_void) {
        unsafe {
            crate::allocation::reovim_arena_mem_free(
                memory.cast(),
                &raw const reovim_allocation_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_environment(
        &self,
        name: *const u8,
        value: *const u8,
        overwrite: i32,
    ) -> i32 {
        unsafe { crate::environment::reovim_os_setenv(name, value, overwrite) }
    }
    #[inline]
    pub(crate) unsafe fn replace_home(&self, source: *const u8, destination: *mut u8, size: usize) {
        unsafe {
            crate::environment::reovim_home_replace(false, source, destination, size, false);
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_home_display(
        &self,
        source: *const u8,
        destination: *mut u8,
        length: usize,
    ) {
        unsafe {
            crate::environment::reovim_home_replace(false, source, destination, length, true);
        }
    }

    // ── Pass-2 collapsed callbacks ──────────────────────────────────────────
    #[inline]
    pub(crate) unsafe fn buflisted_event(&self, buffer: *mut c_void, listed: bool) {
        const EVENT_BUFADD: i32 = 0;
        const EVENT_BUFDELETE: i32 = 2;
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                if listed {
                    EVENT_BUFADD
                } else {
                    EVENT_BUFDELETE
                },
                ptr::null_mut(),
                ptr::null_mut(),
                true,
                buffer,
                &raw const reovim_autocmd_dispatch_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn parse_cino(&self, buffer: *mut c_void) {
        unsafe { crate::value::cindent::retired::native_parse_cino(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn close_swap(&self, buffer: *mut c_void, force: bool) {
        unsafe {
            crate::storage::memfile::reovim_mf_close_file(
                buffer,
                force,
                &raw const reovim_memfile_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn free_filemark(&self, mark: *mut c_void) {
        unsafe {
            let value = ptr::read(mark.cast::<crate::value::marks::Mark>());
            crate::value::marks::reovim_free_fmark(value, crate::host_tables::mark());
        }
    }
    #[inline]
    pub(crate) unsafe fn configure_float(&self, window: *mut c_void) {
        unsafe {
            let config = window.byte_add(crate::value::window::WIN_CONFIG);
            crate::value::window::reovim_win_config_float(window, config, self.windows());
        }
    }
    #[inline]
    pub(crate) unsafe fn ui_option_set(&self, name: OptionString, value: ApiObject) {
        unsafe {
            crate::ui::retired::ui_call_option_set(
                ApiString {
                    data: name.data,
                    size: name.size,
                },
                value,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn check_screen_size(&self) {
        const MIN_COLUMNS: i32 = 12;
        unsafe extern "C" fn min_rows() -> i32 {
            unsafe {
                crate::value::window::min_rows_for_all_tabpages(&*crate::host_tables::window())
            }
        }
        unsafe {
            crate::screen::reovim_check_screensize(min_rows, MIN_COLUMNS, self.screen());
        }
    }
    #[inline]
    pub(crate) unsafe fn arabic_warning(&self) {
        const HLF_W: i32 = 26;
        const VV_WARNINGMSG: i32 = 4;
        unsafe {
            let warning = crate::options::retired::translate(
                c"W17: Arabic requires UTF-8, do ':set encoding=utf-8'"
                    .as_ptr()
                    .cast(),
            );
            let msgs = (*self.screen()).messages();
            crate::message::reovim_msg_source(HLF_W, msgs);
            crate::message::reovim_msg(warning, HLF_W, msgs);
            self.set_vim_string(VV_WARNINGMSG, warning, -1);
        }
    }
}
