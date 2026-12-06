//! Direct Rust methods replacing collapsed `OptionHost` C callback pointers.
use super::*;
use crate::{
    script::api_object::HlAttrs,
    script::api_object::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
    value::{Callback, Dict, List, Value, mbyte::Position},
};
use core::ffi::c_void;

static CMDLINE_COLOR_PREVIOUS_PROMPT: SyncCell<u32> = SyncCell::new(u32::MAX);
static CMDLINE_COLOR_PREVIOUS_ERRORS: SyncCell<i32> = SyncCell::new(0);
static COMPLETION_FIRST_MATCH: SyncCell<i32> = SyncCell::new(0);
static CMDLINE_LEVEL: SyncCell<i32> = SyncCell::new(0);

macro_rules! host_forward {
    ($(#[$meta:meta])* $name:ident ($($arg:ident : $typ:ty),* $(,)?) $(-> $ret:ty)? => $target:path) => {
        $(#[$meta])*
        #[inline]
        pub unsafe fn $name(&self, $($arg: $typ),*) $(-> $ret)? {
            // SAFETY: Caller obeys the forwarded upcall/module C-ABI contract on the main thread.
            unsafe { $target($($arg),*) }
        }
    };
}

impl OptionHost {
    #[inline(always)]
    pub fn messages(&self) -> *const crate::message::Host {
        (&raw const crate::message::retired::reovim_message_core_host).cast()
    }
    // ── Formatting & error string helpers ───────────────────────────────────
    #[inline]
    pub unsafe fn preview_window_error(&self) -> *const u8 {
        c"E590: A preview window already exists".as_ptr().cast()
    }
    #[inline]
    pub unsafe fn modeline_error(&self) -> *const u8 {
        c"E520: Not allowed in a modeline".as_ptr().cast()
    }
    #[inline]
    pub unsafe fn modeline_expression_error(&self) -> *const u8 {
        c"E992: Not allowed in a modeline when 'modelineexpr' is off"
            .as_ptr()
            .cast()
    }
    #[inline]
    pub unsafe fn quickfix_min_error(&self) -> *const u8 {
        c"E1542: Cannot have a negative or zero number of quickfix/location lists"
            .as_ptr()
            .cast()
    }
    #[inline]
    pub unsafe fn quickfix_max_error(&self) -> *const u8 {
        c"E1543: Cannot have more than a hundred quickfix/location lists"
            .as_ptr()
            .cast()
    }
    #[inline]
    pub unsafe fn number_required_error(&self) -> *const u8 {
        c"E521: Number required after =".as_ptr().cast()
    }
    #[inline]
    pub unsafe fn cmdwin_changed_error(&self) -> *const u8 {
        c"E199: Active window or buffer changed or deleted"
            .as_ptr()
            .cast()
    }

    // ── Pure Rust / libc / static-counter helpers ───────────────────────────
    #[inline]
    pub unsafe fn option_write_header(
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
    pub unsafe fn cmdline_compare_insensitive(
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
    pub unsafe fn completion_is_user_command(&self, index: i32) -> bool {
        index < 0
    }
    #[inline]
    pub unsafe fn cmdline_color_error_limit(&self) -> i32 {
        1
    }
    #[inline]
    pub unsafe fn cmdline_color_previous_prompt(&self) -> *mut u32 {
        CMDLINE_COLOR_PREVIOUS_PROMPT.get()
    }
    #[inline]
    pub unsafe fn cmdline_color_previous_errors(&self) -> *mut i32 {
        CMDLINE_COLOR_PREVIOUS_ERRORS.get()
    }
    #[inline]
    pub unsafe fn completion_first_match(&self) -> *mut i32 {
        COMPLETION_FIRST_MATCH.get()
    }
    #[inline]
    pub unsafe fn cmdline_level(&self) -> *mut i32 {
        CMDLINE_LEVEL.get()
    }

    // ── Direct Spell & API incoming / native exports ────────────────────────
    host_forward!(clear_error(err: *mut ApiError) => crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native);
    host_forward!(command_clear_error(err: *mut ApiError) => crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native);
    #[inline]
    pub unsafe fn arena_dict(&self, arena: *mut c_void, size: usize) -> ApiDict {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_arena_dict(
                arena.cast(),
                size,
            )
        }
    }
    host_forward!(free_api_object(obj: ApiObject) => crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_free_object_native);
    host_forward!(command_try_enter(state: *mut c_void) => crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_command_try_enter);
    host_forward!(command_try_leave(state: *mut c_void, err: *mut ApiError) => crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_command_try_leave);
    #[inline]
    pub unsafe fn cmdline_arena_array(
        &self,
        arena: *mut crate::script::api_object::UiArena,
        size: usize,
    ) -> ApiArray {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_array(
                arena.cast(),
                size,
            )
        }
    }
    #[inline]
    pub unsafe fn cmdpreview_create_buffer(
        &self,
        listed: bool,
        scratch: bool,
        err: *mut ApiError,
    ) -> i64 {
        unsafe {
            i64::from(
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_nvim_create_buf(
                    listed, scratch, err,
                ),
            )
        }
    }
    host_forward!(cmdpreview_create_namespace(name: ApiString) -> i64 => crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_create_namespace_native);

    // ── Screen / Popup / Grid / Highlight / Indent / Fuzzy / Signs ──────────
    host_forward!(all_redraw(kind: i32) => crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later);
    host_forward!(completion_grid_puts(col: i32, text: *const u8, len: i32, attr: i32) -> i32 => crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts);
    host_forward!(popup_height() -> i32 => crate::upcalls_l6_grid::reovim_upcall_l6g_pum_get_height);
    host_forward!(popup_clear() => crate::upcalls_l6_grid::reovim_upcall_l6g_pum_clear);
    host_forward!(popup_undisplay(immediate: bool) => crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay);
    host_forward!(cmdwin_hide_popup(immediate: bool) => crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay);
    host_forward!(popup_visible() -> bool => crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible);
    host_forward!(cmdline_popup_check_clear() => crate::upcalls_l6_grid::reovim_upcall_l6g_pum_check_clear);
    host_forward!(fuzzy_string_match(text: *mut u8, pattern: *const u8) -> i32 => crate::upcalls_l3::reovim_upcall_l3_fuzzy_match_str);
    #[inline]
    pub unsafe fn fuzzy_string_convert(
        &self,
        fuzzy: *mut crate::value::abi_types::FuzzyString,
        matches: *mut *mut *mut u8,
        count: i32,
        functions: bool,
    ) {
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_fuzzymatches_to_strmatches(
                fuzzy.cast(),
                matches,
                count,
                functions,
            )
        }
    }
    host_forward!(completion_word_end(ptr: *mut u8) -> *mut u8 => crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end);
    host_forward!(completion_use_popup(needed: bool) -> bool => crate::upcalls_l4_eval::reovim_upcall_l4e_compl_use_pum);
    host_forward!(prompt_generation() -> u32 => crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_last_prompt_id);
    host_forward!(completion_initialize(xp: *mut c_void) => crate::upcalls_l4_eval::reovim_upcall_l4e_expand_init);
    host_forward!(cmdline_init_search(state: *mut c_void) => crate::upcalls_l4_eval::reovim_upcall_l4e_init_incsearch);
    host_forward!(cmdline_ui_hide(abort: bool) => crate::upcalls_l4_eval::reovim_upcall_l4e_ui_ext_cmdline_hide);
    host_forward!(no_search_highlight(flag: bool) => crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch);
    host_forward!(completion_sign_context(xp: *mut c_void, arg: *mut u8) => crate::upcalls_l2::reovim_upcall_l2_sign_set_context_in_sign_cmd);

    // ── Messages & UI (reached via self.screen.messages / .ui) ──────────────
    #[inline]
    pub unsafe fn cmdline_grid_validate(&self) {
        unsafe { crate::message::reovim_msg_grid_validate(self.messages()) }
    }
    #[inline]
    pub unsafe fn message_goto(&self, row: i32, col: i32) {
        unsafe { crate::message::reovim_msg_cursor_goto(row, col, self.messages()) }
    }
    #[inline]
    pub unsafe fn message_clear(&self) {
        unsafe { crate::message::reovim_msg_clr_eos(self.messages()) }
    }
    #[inline]
    pub unsafe fn cmdline_clear_eos(&self) {
        unsafe { crate::message::reovim_msg_clr_eos(self.messages()) }
    }
    #[inline]
    pub unsafe fn message_restart_cmdline(&self) {
        unsafe { crate::message::reovim_sb_text_restart_cmdline(self.messages()) }
    }
    #[inline]
    pub unsafe fn cmdline_text_end(&self) {
        unsafe { crate::message::reovim_sb_text_end_cmdline(self.messages()) }
    }
    #[inline]
    pub unsafe fn message_character(&self, c: i32) {
        unsafe { crate::message::reovim_msg_putchar(c, self.messages()) }
    }
    #[inline]
    pub unsafe fn message_text(&self, text: *const u8, len: i32, hl: i32, hist: bool) -> i32 {
        // SAFETY: caller upholds valid string slice and message host preconditions.
        unsafe { crate::message::reovim_msg_outtrans_len(text, len, hl, hist, self.messages()) }
    }
    #[inline]
    pub unsafe fn message_advance(&self, col: i32) {
        unsafe { crate::message::reovim_msg_advance(col, self.messages()) }
    }
    #[inline]
    pub unsafe fn cmdline_message_check(&self) {
        unsafe { crate::message::reovim_msg_check(self.messages()) }
    }
    #[inline]
    pub unsafe fn cmdline_prompt_text(&self, s: *const u8, hl: i32, hist: bool) {
        unsafe { crate::message::reovim_msg_puts_hl(s, hl, hist, self.messages()) }
    }
    #[inline]
    pub unsafe fn completion_display_text(&self, s: *const u8, hl: i32, hist: bool) -> i32 {
        unsafe { crate::message::reovim_msg_outtrans(s, hl, hist, self.messages()) }
    }
    #[inline]
    pub unsafe fn completion_display_long(&self, s: *const u8, hl: i32) {
        unsafe { crate::message::reovim_msg_outtrans_long(s, hl, self.messages()) }
    }
    #[inline]
    pub unsafe fn completion_display_plain(&self, s: *const u8) {
        unsafe { crate::message::reovim_msg_puts(s, self.messages()) }
    }
    #[inline]
    pub unsafe fn completion_message_kind(&self, kind: *const u8) {
        unsafe { crate::message::reovim_msg_ext_set_kind(kind, self.messages()) }
    }
    #[inline]
    pub unsafe fn empty_message(&self) {
        unsafe {
            let _ = crate::message::reovim_msg(c"".as_ptr().cast(), 0, self.messages());
        }
    }
    #[inline]
    pub unsafe fn search_message_start(&self) {
        unsafe { crate::message::reovim_msg_starthere(self.messages()) }
    }
    #[inline]
    pub unsafe fn completion_message_scroll_up(&self, throttle: bool, zerocmd: bool) {
        unsafe { crate::message::reovim_msg_scroll_up(throttle, zerocmd, self.messages()) }
    }
    #[inline]
    pub unsafe fn cmdline_message_puts_len(&self, s: *const u8, len: isize, hl: i32, hist: bool) {
        // SAFETY: caller upholds valid string slice and message host preconditions.
        unsafe { crate::message::reovim_msg_puts_len(s, len, hl, hist, self.messages()) }
    }
    host_forward!(cursor_shape() => crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape);
    host_forward!(completion_ui_flush() => crate::upcalls_l6_ui::reovim_upcall_l6u_flush);
    host_forward!(search_busy_start() => crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start);
    host_forward!(search_busy_stop() => crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop);

    // ── Options / Completion / Syntax / Search / Mbyte / Text / UTF8 ────────
    host_forward!(#[allow(clippy::too_many_arguments)] completion_wildcard_context(command: *mut c_void, argument: *const u8, filter: bool, xp: *mut c_void, context: *mut i32) => crate::upcalls_l4_eval::reovim_upcall_l4e_set_ctx_wildcard);
    host_forward!(reset_highlight_expansion() => crate::upcalls_l3::reovim_upcall_l3_reset_expand_highlight);
    host_forward!(cmdpreview_save_search() => crate::upcalls_l3::reovim_upcall_l3_save_search_patterns);
    host_forward!(cmdpreview_restore_search() => crate::upcalls_l3::reovim_upcall_l3_restore_search_patterns);
    host_forward!(character(p: *const u8) -> i32 => crate::utf8::reovim_utf_ptr2char);
    #[inline]
    pub unsafe fn cluster_length(&self, p: *const u8) -> i32 {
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
    host_forward!(char_cells(c: i32) -> i32 => crate::upcalls_l4_eval::reovim_upcall_l4e_t_char2cells);
    host_forward!(digits_int(pp: *mut *mut u8, strict: bool, def: i32) -> i32 => crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_int);
    #[inline]
    pub unsafe fn completion_translate_byte(&self, c: i32) -> *mut u8 {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_transchar_byte_buf(
                *(*self.windows()).current_buf(),
                c,
            )
        }
    }
    host_forward!(menu_separator(name: *const u8) -> bool => crate::upcalls_l4_eval::reovim_upcall_l4e_menu_is_separator);
    host_forward!(completion_is_directory(name: *const u8) -> bool => crate::filesystem::reovim_os_isdir);
    host_forward!(completion_next_command(p: *const u8) -> *mut u8 => crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd);
    #[inline]
    pub unsafe fn search_skip_range(&self, cmd: *const u8, ctx: *mut i32) -> *mut u8 {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_ex_range(cmd, ctx, 0) }
    }

    // ── Evaluator / Expression / Vars / Userfunc / Lua / Hashtab ────────────
    #[inline]
    pub unsafe fn option_as_tv(&self, value: OptionValue, numbool: bool) -> Value {
        unsafe {
            let eval_val: crate::value::abi_types::OptionValue =
                core::ptr::read((&raw const value).cast());
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_optval_as_tv(eval_val, numbool)
        }
    }
    host_forward!(callback_free(cb: *mut Callback) => crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free);
    #[inline]
    pub unsafe fn script_heredoc(
        &self,
        command: *mut c_void,
        cmd: *mut u8,
        script: bool,
    ) -> *mut List {
        // SAFETY: link-time L4 eval upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_heredoc(command.cast(), cmd, script) }
    }
    host_forward!(cmdline_color_global_dictionary() -> *mut Dict => crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_global_dict);
    host_forward!(cmdline_set_variable_character(c: i32) => crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_char);
    #[inline]
    pub unsafe fn completion_hash_insert(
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
                (&raw const crate::foundations::hashtab_retired::REOVIM_HASH_HOST),
            )
        }
    }
    #[inline]
    pub unsafe fn call_user_lua(&self, xp: *mut c_void, result: *mut Value) {
        unsafe {
            crate::upcalls::reovim_lua_user_expand(xp, result, crate::host_tables::lua_runtime())
        }
    }
    #[inline]
    pub unsafe fn completion_lua_matches(
        &self,
        count: *mut i32,
        results: *mut *mut *mut u8,
    ) -> i32 {
        unsafe {
            crate::upcalls::reovim_lua_expand_get_matches(
                count,
                results,
                crate::host_tables::lua_runtime(),
            )
        }
    }
    #[inline]
    pub unsafe fn completion_lua_pattern(&self, xp: *mut c_void) {
        unsafe { crate::upcalls::reovim_lua_expand_pat(xp, crate::host_tables::lua_runtime()) }
    }

    // ── Input / Digraph / Mapping / State / Register / Clipboard / History ──
    host_forward!(cmdline_digraph(ch: i32) -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_dig_do);
    host_forward!(cmdline_get_digraph(cmdline: bool) -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_dig_get);
    host_forward!(stuff_character(c: i32) => crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuffchar_readbuff);
    host_forward!(completion_character_available() -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_buf_char_avail);
    host_forward!(completion_peek_character() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_buf_vpeekc);
    host_forward!(cmdline_insert_typeahead(s: *mut u8, noremap: i32, offset: i32, nottyped: bool, silent: bool) -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_typebuf);
    host_forward!(command_stuff_empty() -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty);
    host_forward!(command_peek_any() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_buf_vpeekc_any);
    host_forward!(cmdline_plain_character() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_buf_plain_vgetc);
    host_forward!(cmdline_unget_character(c: i32) => crate::upcalls_l5_input::reovim_upcall_l5i_buf_vungetc);
    host_forward!(cmdline_get_character() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_buf_vgetc);
    host_forward!(cmdline_stuff_read_buffer(s: *const u8) => crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_readbuff_spec);
    host_forward!(cmdline_execute_lua(may_repeat: bool, discard: bool) -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_buf_map_execute_lua);
    host_forward!(completion_beep_flush() => crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush);
    #[inline]
    pub unsafe fn completion_mappings(
        &self,
        pat: *mut u8,
        regmatch: *mut crate::value::abi_types::Match,
        count: *mut i32,
        matches: *mut *mut *mut u8,
    ) -> i32 {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_map_expand(
                pat,
                regmatch.cast(),
                count,
                matches,
            )
        }
    }
    host_forward!(cmdline_check_abbreviation(c: i32, line: *mut u8, col: i32, mincol: i32) -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_map_check_abbr);
    host_forward!(command_language_mapping(rhs: *const u8, mode: i32, abbr: bool) -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_map_to_exists_mode);
    host_forward!(#[allow(clippy::too_many_arguments)] completion_map_context(xp: *mut c_void, cmd: *mut u8, arg: *mut u8, force: bool, abbrev: bool, unmap: bool, index: i32) -> *mut u8 => crate::upcalls_l5_input::reovim_upcall_l5i_map_set_context);
    #[inline]
    pub unsafe fn cmdwin_add_mapping(
        &self,
        lhs: *const u8,
        rhs: *const u8,
        mode: i32,
        buffer: bool,
    ) {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_map_add(
                lhs.cast_mut(),
                rhs.cast_mut(),
                mode,
                buffer,
            )
        }
    }
    host_forward!(command_safe_state(safe: bool) => crate::upcalls_l5_input::reovim_upcall_l5i_st_may_trigger_safestate);
    host_forward!(cmdline_handle_event() => crate::upcalls_l5_input::reovim_upcall_l5i_st_handle_k_event);
    host_forward!(cmdline_mode_changed() => crate::upcalls_l5_input::reovim_upcall_l5i_st_may_trigger_modechanged);
    host_forward!(expression_map_locked() -> bool => crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_expr_locked);
    host_forward!(cmdline_valid_register(reg: i32, writing: bool) -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_reg_valid_yank);
    host_forward!(cmdline_special_register(reg: i32, output: *mut *mut u8, allocated: *mut bool, error: bool) -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_spec);
    host_forward!(cmdline_register_paste(reg: i32, literal: bool, remcr: bool) -> bool => crate::upcalls_l5_input::reovim_upcall_l5i_reg_cmdline_paste);
    host_forward!(cmdline_expression_register() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_expr);
    host_forward!(cmdline_expression_line() -> *mut u8 => crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_expr_line);
    host_forward!(cmdwin_save_batch() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_cb_save);
    host_forward!(cmdwin_restore_batch(saved: i32) => crate::upcalls_l5_input::reovim_upcall_l5i_cb_restore);
    host_forward!(cmdline_paste_breakcheck() => crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck);
    host_forward!(cmdline_history_length() -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_h_len);
    host_forward!(cmdline_history_index(hist_type: i32) -> *mut i32 => crate::upcalls_l5_input::reovim_upcall_l5i_h_idx_ptr);
    #[inline]
    pub unsafe fn cmdline_history_entries(&self, hist_type: i32) -> *mut c_void {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_table(hist_type).cast() }
    }
    host_forward!(cmdline_history_initialize() => crate::upcalls_l5_input::reovim_upcall_l5i_h_init);
    host_forward!(cmdline_history_type(c: i32) -> i32 => crate::upcalls_l5_input::reovim_upcall_l5i_h_char2type);
    host_forward!(cmdline_history_add(hist_type: i32, text: *const u8, len: usize, mapping: bool, sep: i32) => crate::upcalls_l5_input::reovim_upcall_l5i_h_add);

    // ── Fold / Storage / Memline / Undo / Normal Mode / Extmark ─────────────
    host_forward!(buffer_is_changed() -> bool => crate::upcalls_l2_storage::reovim_upcall_l2s_undo_current_changed);
    host_forward!(undo_sync(force: bool) => crate::upcalls_l2_storage::reovim_upcall_l2s_undo_sync);
    host_forward!(read_undo(name: *mut u8, hash: *const u8, orig: *const u8) => crate::upcalls_l2_storage::reovim_upcall_l2s_undo_read_file);
    host_forward!(cmdpreview_clear_undo(b: *mut c_void) => crate::upcalls_l2_storage::reovim_upcall_l2s_undo_clear);
    host_forward!(cmdpreview_free_blocks(b: *mut c_void) => crate::upcalls_l2_storage::reovim_upcall_l2s_undo_block_free);
    host_forward!(completion_current_line(line: i32) -> *mut u8 => crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get);
    host_forward!(cmdline_position_increase(lp: *mut Position) -> i32 => crate::upcalls_l2_storage::reovim_upcall_l2s_ml_increment_skip);
    host_forward!(cmdline_position_decrease(lp: *mut Position) -> i32 => crate::upcalls_l2_storage::reovim_upcall_l2s_ml_decrement_skip);
    #[inline]
    pub unsafe fn cmdwin_append_line(
        &self,
        lnum: i32,
        line: *mut u8,
        len: i32,
        newfile: bool,
    ) -> i32 {
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_ml_append_current(
                lnum,
                line,
                len,
                i32::from(newfile),
            )
        }
    }
    host_forward!(cmdwin_replace_line(lnum: i32, line: *mut u8, copy: bool) -> i32 => crate::upcalls_l2_storage::reovim_upcall_l2s_ml_replace_current);
    host_forward!(cmdwin_normal_enter(cmdwin: bool, noexmode: bool) => crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_enter);
    host_forward!(cmdpreview_clear_marks(buf: *mut c_void, ns: u32, lr: i32, lc: i32, ur: i32, uc: i32) -> bool => crate::upcalls_l2::reovim_upcall_l2_extmark_clear);

    // ── Autocmd / Regex / Parser / Write / Arena / Env ──────────────────────
    #[inline]
    pub unsafe fn autocommands(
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
    pub unsafe fn command_has_event(&self, event: i32) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_has_event(
                event,
                &raw const reovim_autocmd_dispatch_host,
            )
        }
    }
    #[inline]
    pub unsafe fn cmdpreview_block_events(&self) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_block(&raw const reovim_autocmd_dispatch_host)
        }
    }
    #[inline]
    pub unsafe fn cmdpreview_unblock_events(&self) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_unblock(
                &raw const reovim_autocmd_dispatch_host,
            )
        }
    }
    #[inline]
    pub unsafe fn cmdpreview_prepare_buffer(&self, state: *mut c_void, buf: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_prepare(
                state.cast(),
                buf,
                &raw const reovim_autocmd_context_host,
            )
        }
    }
    #[inline]
    pub unsafe fn cmdpreview_restore_buffer(&self, state: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_restore(
                state.cast(),
                &raw const reovim_autocmd_context_host,
            )
        }
    }
    #[inline]
    pub unsafe fn regex_execute(&self, regmatch: *mut c_void, line: *const u8, col: i32) -> i32 {
        unsafe {
            i32::from(crate::upcalls_l3::reovim_upcall_l3_regex_exec(
                regmatch.cast(),
                line,
                col,
            ))
        }
    }
    host_forward!(completion_free_regex(prog: *mut crate::value::abi_types::Prog) => crate::upcalls_l3::reovim_upcall_l3_regex_free_program);
    host_forward!(search_parse_modifiers(command: *mut c_void, error: *mut *const u8, modifiers: *mut c_void, skip: bool) -> i32 => crate::upcalls_l4_eval::reovim_upcall_l4e_parse_modifiers);
    host_forward!(search_parse_address(command: *mut c_void, error: *mut *const u8, silent: bool) -> i32 => crate::upcalls_l4_eval::reovim_upcall_l4e_parse_address);
    host_forward!(cmdpreview_parse(text: *mut *mut u8, command: *mut c_void, parsed: *mut c_void, error: *mut *const u8) -> bool => crate::upcalls_l4_eval::reovim_upcall_l4e_parse_cmdline);
    #[inline]
    pub unsafe fn cmdpreview_rename_buffer(&self, name: *const u8) -> i32 {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_write_rename(name.cast_mut()) }
    }
    #[inline]
    pub unsafe fn cmdline_arena_alloc(
        &self,
        arena: *mut crate::script::api_object::UiArena,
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
    pub unsafe fn cmdline_arena_finish(
        &self,
        arena: *mut crate::script::api_object::UiArena,
    ) -> *mut c_void {
        unsafe {
            crate::allocation::reovim_arena_finish(arena.cast(), &raw const reovim_allocation_host)
                .cast()
        }
    }
    #[inline]
    pub unsafe fn cmdline_arena_free(&self, memory: *mut c_void) {
        unsafe {
            crate::allocation::reovim_arena_mem_free(
                memory.cast(),
                &raw const reovim_allocation_host,
            )
        }
    }
    #[inline]
    pub unsafe fn completion_home_display(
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
}
