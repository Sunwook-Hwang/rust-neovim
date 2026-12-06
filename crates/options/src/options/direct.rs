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
    #[inline]
    pub unsafe fn clear_error(&self, err: *mut ApiError) {
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(err) }
    }
    #[inline]
    pub unsafe fn command_clear_error(&self, err: *mut ApiError) {
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(err) }
    }
    #[inline]
    pub unsafe fn arena_dict(&self, arena: *mut c_void, size: usize) -> ApiDict {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_arena_dict(
                arena.cast(),
                size,
            )
        }
    }
    #[inline]
    pub unsafe fn free_api_object(&self, obj: ApiObject) {
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_free_object_native(obj) }
    }
    #[inline]
    pub unsafe fn command_try_enter(&self, state: *mut c_void) {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_command_try_enter(
                state,
            )
        }
    }
    #[inline]
    pub unsafe fn command_try_leave(&self, state: *mut c_void, err: *mut ApiError) {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_command_try_leave(
                state, err,
            )
        }
    }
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
    #[inline]
    pub unsafe fn cmdpreview_create_namespace(&self, name: ApiString) -> i64 {
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_create_namespace_native(name) }
    }

    // ── Screen / Popup / Grid / Highlight / Indent / Fuzzy / Signs ──────────
    #[inline]
    pub unsafe fn all_redraw(&self, kind: i32) {
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(kind) }
    }
    #[inline]
    pub unsafe fn completion_grid_puts(
        &self,
        col: i32,
        text: *const u8,
        len: i32,
        attr: i32,
    ) -> i32 {
        // SAFETY: caller upholds valid grid column and string slice preconditions of `grid_line_puts`.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(col, text, len, attr) }
    }
    #[inline]
    pub unsafe fn popup_height(&self) -> i32 {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_get_height() }
    }
    #[inline]
    pub unsafe fn popup_clear(&self) {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_clear() }
    }
    #[inline]
    pub unsafe fn popup_undisplay(&self, immediate: bool) {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay(immediate) }
    }
    #[inline]
    pub unsafe fn cmdwin_hide_popup(&self, immediate: bool) {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_undisplay(immediate) }
    }
    #[inline]
    pub unsafe fn popup_visible(&self) -> bool {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible() }
    }
    #[inline]
    pub unsafe fn cmdline_popup_check_clear(&self) {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_check_clear() }
    }
    #[inline]
    pub unsafe fn fuzzy_string_match(&self, text: *mut u8, pattern: *const u8) -> i32 {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_fuzzy_match_str(text, pattern) }
    }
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
    #[inline]
    pub unsafe fn completion_word_end(&self, ptr: *mut u8) -> *mut u8 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(ptr) }
    }
    #[inline]
    pub unsafe fn completion_use_popup(&self, needed: bool) -> bool {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_compl_use_pum(needed) }
    }
    #[inline]
    pub unsafe fn prompt_generation(&self) -> u32 {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_last_prompt_id() }
    }
    #[inline]
    pub unsafe fn completion_initialize(&self, xp: *mut c_void) {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_expand_init(xp) }
    }
    #[inline]
    pub unsafe fn cmdline_init_search(&self, state: *mut c_void) {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_init_incsearch(state) }
    }
    #[inline]
    pub unsafe fn cmdline_ui_hide(&self, abort: bool) {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_ui_ext_cmdline_hide(abort) }
    }
    #[inline]
    pub unsafe fn no_search_highlight(&self, flag: bool) {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(flag) }
    }
    #[inline]
    pub unsafe fn completion_sign_context(&self, xp: *mut c_void, arg: *mut u8) {
        unsafe { crate::upcalls_l2::reovim_upcall_l2_sign_set_context_in_sign_cmd(xp, arg) }
    }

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
    #[inline]
    pub unsafe fn cursor_shape(&self) {
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape() }
    }
    #[inline]
    pub unsafe fn completion_ui_flush(&self) {
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_flush() }
    }
    #[inline]
    pub unsafe fn search_busy_start(&self) {
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start() }
    }
    #[inline]
    pub unsafe fn search_busy_stop(&self) {
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop() }
    }

    // ── Options / Completion / Syntax / Search / Mbyte / Text / UTF8 ────────
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub unsafe fn completion_wildcard_context(
        &self,
        command: *mut c_void,
        argument: *const u8,
        filter: bool,
        xp: *mut c_void,
        context: *mut i32,
    ) {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_set_ctx_wildcard(
                command, argument, filter, xp, context,
            )
        }
    }
    #[inline]
    pub unsafe fn reset_highlight_expansion(&self) {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_reset_expand_highlight() }
    }
    #[inline]
    pub unsafe fn cmdpreview_save_search(&self) {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_save_search_patterns() }
    }
    #[inline]
    pub unsafe fn cmdpreview_restore_search(&self) {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_restore_search_patterns() }
    }
    #[inline]
    pub unsafe fn character(&self, p: *const u8) -> i32 {
        unsafe { crate::utf8::reovim_utf_ptr2char(p) }
    }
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
    #[inline]
    pub unsafe fn char_cells(&self, c: i32) -> i32 {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_char2cells(c) }
    }
    #[inline]
    pub unsafe fn digits_int(&self, pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        // SAFETY: link-time L4 eval text upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_int(pp, strict, def) }
    }
    #[inline]
    pub unsafe fn completion_translate_byte(&self, c: i32) -> *mut u8 {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_transchar_byte_buf(
                *(*self.windows()).current_buf(),
                c,
            )
        }
    }
    #[inline]
    pub unsafe fn menu_separator(&self, name: *const u8) -> bool {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_menu_is_separator(name) }
    }
    #[inline]
    pub unsafe fn completion_is_directory(&self, name: *const u8) -> bool {
        unsafe { crate::filesystem::reovim_os_isdir(name) }
    }
    #[inline]
    pub unsafe fn completion_next_command(&self, p: *const u8) -> *mut u8 {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd(p) }
    }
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
    #[inline]
    pub unsafe fn callback_free(&self, cb: *mut Callback) {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(cb) }
    }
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
    #[inline]
    pub unsafe fn cmdline_color_global_dictionary(&self) -> *mut Dict {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_global_dict() }
    }
    #[inline]
    pub unsafe fn cmdline_set_variable_character(&self, c: i32) {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_char(c) }
    }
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
    #[inline]
    pub unsafe fn cmdline_digraph(&self, ch: i32) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_dig_do(ch) }
    }
    #[inline]
    pub unsafe fn cmdline_get_digraph(&self, cmdline: bool) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_dig_get(cmdline) }
    }
    #[inline]
    pub unsafe fn stuff_character(&self, c: i32) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuffchar_readbuff(c) }
    }
    #[inline]
    pub unsafe fn completion_character_available(&self) -> bool {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_char_avail() }
    }
    #[inline]
    pub unsafe fn completion_peek_character(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_vpeekc() }
    }
    #[inline]
    pub unsafe fn cmdline_insert_typeahead(
        &self,
        s: *mut u8,
        noremap: i32,
        offset: i32,
        nottyped: bool,
        silent: bool,
    ) -> i32 {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_typebuf(
                s, noremap, offset, nottyped, silent,
            )
        }
    }
    #[inline]
    pub unsafe fn command_stuff_empty(&self) -> bool {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty() }
    }
    #[inline]
    pub unsafe fn command_peek_any(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_vpeekc_any() }
    }
    #[inline]
    pub unsafe fn cmdline_plain_character(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_plain_vgetc() }
    }
    #[inline]
    pub unsafe fn cmdline_unget_character(&self, c: i32) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_vungetc(c) }
    }
    #[inline]
    pub unsafe fn cmdline_get_character(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_vgetc() }
    }
    #[inline]
    pub unsafe fn cmdline_stuff_read_buffer(&self, s: *const u8) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_readbuff_spec(s) }
    }
    #[inline]
    pub unsafe fn cmdline_execute_lua(&self, may_repeat: bool, discard: bool) -> bool {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_map_execute_lua(may_repeat, discard)
        }
    }
    #[inline]
    pub unsafe fn completion_beep_flush(&self) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush() }
    }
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
    #[inline]
    pub unsafe fn cmdline_check_abbreviation(
        &self,
        c: i32,
        line: *mut u8,
        col: i32,
        mincol: i32,
    ) -> bool {
        // SAFETY: link-time L5 input upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_map_check_abbr(c, line, col, mincol) }
    }
    #[inline]
    pub unsafe fn command_language_mapping(&self, rhs: *const u8, mode: i32, abbr: bool) -> bool {
        // SAFETY: link-time L5 input upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_map_to_exists_mode(rhs, mode, abbr) }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn completion_map_context(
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
            crate::upcalls_l5_input::reovim_upcall_l5i_map_set_context(
                xp, cmd, arg, force, abbrev, unmap, index,
            )
        }
    }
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
    #[inline]
    pub unsafe fn command_safe_state(&self, safe: bool) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_st_may_trigger_safestate(safe) }
    }
    #[inline]
    pub unsafe fn cmdline_handle_event(&self) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_st_handle_k_event() }
    }
    #[inline]
    pub unsafe fn cmdline_mode_changed(&self) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_st_may_trigger_modechanged() }
    }
    #[inline]
    pub unsafe fn expression_map_locked(&self) -> bool {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_expr_locked() }
    }
    #[inline]
    pub unsafe fn cmdline_valid_register(&self, reg: i32, writing: bool) -> bool {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_reg_valid_yank(reg, writing) }
    }
    #[inline]
    pub unsafe fn cmdline_special_register(
        &self,
        reg: i32,
        output: *mut *mut u8,
        allocated: *mut bool,
        error: bool,
    ) -> bool {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_spec(reg, output, allocated, error)
        }
    }
    #[inline]
    pub unsafe fn cmdline_register_paste(&self, reg: i32, literal: bool, remcr: bool) -> bool {
        // SAFETY: link-time L5 input upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_reg_cmdline_paste(reg, literal, remcr) }
    }
    #[inline]
    pub unsafe fn cmdline_expression_register(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_expr() }
    }
    #[inline]
    pub unsafe fn cmdline_expression_line(&self) -> *mut u8 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_expr_line() }
    }
    #[inline]
    pub unsafe fn cmdwin_save_batch(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_cb_save() }
    }
    #[inline]
    pub unsafe fn cmdwin_restore_batch(&self, saved: i32) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_cb_restore(saved) }
    }
    #[inline]
    pub unsafe fn cmdline_paste_breakcheck(&self) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck() }
    }
    #[inline]
    pub unsafe fn cmdline_history_length(&self) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_len() }
    }
    #[inline]
    pub unsafe fn cmdline_history_index(&self, hist_type: i32) -> *mut i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_idx_ptr(hist_type) }
    }
    #[inline]
    pub unsafe fn cmdline_history_entries(&self, hist_type: i32) -> *mut c_void {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_table(hist_type).cast() }
    }
    #[inline]
    pub unsafe fn cmdline_history_initialize(&self) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_init() }
    }
    #[inline]
    pub unsafe fn cmdline_history_type(&self, c: i32) -> i32 {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_char2type(c) }
    }
    #[inline]
    pub unsafe fn cmdline_history_add(
        &self,
        hist_type: i32,
        text: *const u8,
        len: usize,
        mapping: bool,
        sep: i32,
    ) {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_h_add(hist_type, text, len, mapping, sep)
        }
    }

    // ── Fold / Storage / Memline / Undo / Normal Mode / Extmark ─────────────
    #[inline]
    pub unsafe fn buffer_is_changed(&self) -> bool {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_current_changed() }
    }
    #[inline]
    pub unsafe fn undo_sync(&self, force: bool) {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_sync(force) }
    }
    #[inline]
    pub unsafe fn read_undo(&self, name: *mut u8, hash: *const u8, orig: *const u8) {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_read_file(name, hash, orig) }
    }
    #[inline]
    pub unsafe fn cmdpreview_clear_undo(&self, b: *mut c_void) {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_clear(b) }
    }
    #[inline]
    pub unsafe fn cmdpreview_free_blocks(&self, b: *mut c_void) {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_block_free(b) }
    }
    #[inline]
    pub unsafe fn completion_current_line(&self, line: i32) -> *mut u8 {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get(line) }
    }
    #[inline]
    pub unsafe fn cmdline_position_increase(&self, lp: *mut Position) -> i32 {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_ml_increment_skip(lp) }
    }
    #[inline]
    pub unsafe fn cmdline_position_decrease(&self, lp: *mut Position) -> i32 {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_ml_decrement_skip(lp) }
    }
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
    #[inline]
    pub unsafe fn cmdwin_replace_line(&self, lnum: i32, line: *mut u8, copy: bool) -> i32 {
        // SAFETY: caller upholds valid line number and C string preconditions of `ml_replace_current`.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_ml_replace_current(lnum, line, copy) }
    }
    #[inline]
    pub unsafe fn cmdwin_normal_enter(&self, cmdwin: bool, noexmode: bool) {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_enter(cmdwin, noexmode) }
    }
    #[inline]
    pub unsafe fn cmdpreview_clear_marks(
        &self,
        buf: *mut c_void,
        ns: u32,
        lr: i32,
        lc: i32,
        ur: i32,
        uc: i32,
    ) -> bool {
        // SAFETY: caller upholds buffer pointer and range preconditions of `extmark_clear`.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_extmark_clear(buf, ns, lr, lc, ur, uc) }
    }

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
    #[inline]
    pub unsafe fn completion_free_regex(&self, prog: *mut crate::value::abi_types::Prog) {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_regex_free_program(prog) }
    }
    #[inline]
    pub unsafe fn search_parse_modifiers(
        &self,
        command: *mut c_void,
        error: *mut *const u8,
        modifiers: *mut c_void,
        skip: bool,
    ) -> i32 {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_parse_modifiers(
                command, error, modifiers, skip,
            )
        }
    }
    #[inline]
    pub unsafe fn search_parse_address(
        &self,
        command: *mut c_void,
        error: *mut *const u8,
        silent: bool,
    ) -> i32 {
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_parse_address(command, error, silent) }
    }
    #[inline]
    pub unsafe fn cmdpreview_parse(
        &self,
        text: *mut *mut u8,
        command: *mut c_void,
        parsed: *mut c_void,
        error: *mut *const u8,
    ) -> bool {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_parse_cmdline(text, command, parsed, error)
        }
    }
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
