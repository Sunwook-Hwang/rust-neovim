//! Link-time downcalls from L1–L4 into L5 (`value::normal_mode` and `input`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use crate::value::abi_types::OperatorArguments;
use core::ffi::CStr;
use reovim_base::typed_refs::LiveWindowMut;
type B = bool;
type N = i32;
use crate::event::multiqueue::Queue;

/// What a register holds for `get_reg_contents`: owned text (null when absent) or a list.
pub enum RegisterContents {
    Text(Option<reovim_base::heap_text::HeapText>),
    List(Option<crate::value::shared::OwnedList>),
}
#[allow(clashing_extern_declarations, dead_code)]
/// Lends a line, and the first column in which an abbreviation can begin, to what it is called with.
pub type LendLine<'a> = &'a mut (dyn FnMut(&mut dyn FnMut(&[u8], usize)) + 'a);

unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l5i_nm_init_normal_cmds();
    pub safe fn reovim_upcall_l5i_nm_normal_enter(a: B, b: B);
    pub safe fn reovim_upcall_l5i_nm_end_visual_mode();
    pub safe fn reovim_upcall_l5i_nm_reset_visual_and_resel();
    pub safe fn reovim_upcall_l5i_nm_reset_visual();
    pub safe fn reovim_upcall_l5i_nm_do_check_scrollbind(a: B);
    pub safe fn reovim_upcall_l5i_nm_check_scrollbind(a: N, b: N);
    pub safe fn reovim_upcall_l5i_nm_may_start_select(a: N);
    pub safe fn reovim_upcall_l5i_nm_unadjust_for_sel_inner(a: &mut reovim_base::Position) -> B;
    pub safe fn reovim_upcall_l5i_nm_set_cursor_for_append();
    pub safe fn reovim_upcall_l5i_nm_clear_showcmd();
    pub safe fn reovim_upcall_l5i_nm_add_to_showcmd(a: N) -> B;
    pub safe fn reovim_upcall_l5i_nm_do_nv_ident(a: N, b: N);
    pub safe fn reovim_upcall_l5i_nm_cursor_line_len() -> N;
    pub safe fn reovim_upcall_l5i_buf_beep_flush();
    pub safe fn reovim_upcall_l5i_buf_stuff_empty() -> B;
    pub safe fn reovim_upcall_l5i_buf_stuffchar_readbuff(a: N);
    pub safe fn reovim_upcall_l5i_buf_ins_char_typebuf(a: N, b: N, c: B) -> N;
    pub safe fn reovim_upcall_l5i_buf_typebuf_typed() -> N;
    pub safe fn reovim_upcall_l5i_buf_vpeekc() -> N;
    pub safe fn reovim_upcall_l5i_buf_vpeekc_any() -> N;
    pub safe fn reovim_upcall_l5i_buf_vungetc(a: N);
    pub safe fn reovim_upcall_l5i_buf_vgetc() -> N;
    pub safe fn reovim_upcall_l5i_buf_safe_vgetc() -> N;
    pub safe fn reovim_upcall_l5i_buf_plain_vgetc() -> N;
    pub safe fn reovim_upcall_l5i_buf_char_avail() -> B;
    pub safe fn reovim_upcall_l5i_buf_flush_buffers(a: N);
    pub safe fn reovim_upcall_l5i_buf_typeahead_noflush(a: N);
    pub safe fn reovim_upcall_l5i_buf_map_execute_lua(a: B, b: B) -> B;
    pub safe fn reovim_upcall_l5i_os_breakcheck();
    pub safe fn reovim_upcall_l5i_os_line_breakcheck();
    pub safe fn reovim_upcall_l5i_os_fast_breakcheck();
    pub safe fn reovim_upcall_l5i_os_input_blocking() -> B;
    pub safe fn reovim_upcall_l5i_os_input_available() -> usize;
    pub safe fn reovim_upcall_l5i_st_may_trigger_safestate(a: B);
    pub safe fn reovim_upcall_l5i_st_handle_k_event();
    pub safe fn reovim_upcall_l5i_st_may_trigger_modechanged();
    pub safe fn reovim_upcall_l5i_cb_start_batch();
    pub safe fn reovim_upcall_l5i_cb_end_batch();
    pub safe fn reovim_upcall_l5i_cb_save() -> N;
    pub safe fn reovim_upcall_l5i_cb_restore(a: N);
    pub safe fn reovim_upcall_l5i_h_len() -> N;
    pub safe fn reovim_upcall_l5i_h_newest(a: N) -> N;
    pub safe fn reovim_upcall_l5i_h_init();
    pub safe fn reovim_upcall_l5i_h_char2type(a: N) -> N;
    pub safe fn reovim_upcall_l5i_os_input_ready(a: Option<Queue>) -> B;
    pub safe fn reovim_upcall_l5i_os_veryfast_breakcheck();
    pub safe fn reovim_upcall_l5i_os_isatty(a: N) -> B;
    pub safe fn reovim_upcall_l5i_os_char_avail() -> B;
    pub safe fn reovim_upcall_l5i_buf_using_script() -> N;
    pub safe fn reovim_upcall_l5i_buf_typebuf_maplen() -> N;
    pub safe fn reovim_upcall_l5i_st_get_real_state() -> N;
    pub safe fn reovim_upcall_l5i_os_stop();
    pub safe fn reovim_upcall_l5i_buf_reset_redobuff();
    pub safe fn reovim_upcall_l5i_buf_append_char_redobuff(a: N);

    // C6a-4: complete, digraph, prompt, mapping, register, edit, history, buffer/os
    pub safe fn reovim_upcall_l5i_compl_active() -> B;
    pub safe fn reovim_upcall_l5i_compl_ctrl_x_mode() -> N;
    pub safe fn reovim_upcall_l5i_compl_set_cpt_callbacks(flags: N) -> N;
    pub safe fn reovim_upcall_l5i_compl_status_sol() -> B;
    pub safe fn reovim_upcall_l5i_compl_len() -> N;
    pub safe fn reovim_upcall_l5i_compl_status_adding() -> B;
    pub safe fn reovim_upcall_l5i_compl_interrupted() -> B;
    pub safe fn reovim_upcall_l5i_compl_ctrl_x_not_default() -> B;
    pub safe fn reovim_upcall_l5i_compl_check_keys(a: N, b: B);
    pub safe fn reovim_upcall_l5i_dig_list(a: B);
    pub safe fn reovim_upcall_l5i_dig_do(a: N) -> N;
    pub safe fn reovim_upcall_l5i_dig_get(a: B) -> N;
    pub safe fn reovim_upcall_l5i_prompt_get_keystroke(a: Option<Queue>) -> N;
    pub safe fn reovim_upcall_l5i_map_langmap_init();
    pub safe fn reovim_upcall_l5i_map_langmap_adjust_mb(a: N) -> N;
    pub safe fn reovim_upcall_l5i_reg_do_execreg(a: N, b: N, c: N, d: N) -> N;
    pub safe fn reovim_upcall_l5i_reg_valid_yank(a: N, b: B) -> B;
    pub safe fn reovim_upcall_l5i_reg_cmdline_paste(a: N, b: B, c: B) -> B;
    pub safe fn reovim_upcall_l5i_reg_get_expr() -> N;
    pub safe fn reovim_upcall_l5i_reg_default_name() -> N;
    pub safe fn reovim_upcall_l5i_reg_clear();
    pub safe fn reovim_upcall_l5i_reg_get_unname() -> N;
    pub safe fn reovim_upcall_l5i_reg_get_yank(a: N, b: N);
    pub safe fn reovim_upcall_l5i_reg_op_set_previous(a: i8) -> B;
    pub safe fn reovim_upcall_l5i_edit_beginline(a: N);
    pub safe fn reovim_upcall_l5i_edit_get_literal(a: B) -> N;
    pub safe fn reovim_upcall_l5i_edit_has_event(a: N) -> B;
    pub safe fn reovim_upcall_l5i_edit_free_last_insert();
    pub safe fn reovim_upcall_l5i_edit_replace_push_nul();
    pub safe fn reovim_upcall_l5i_buf_close_all_scripts();
    pub safe fn reovim_upcall_l5i_os_input_start();
    // B6: last L1-L4 -> L5 input/normal_mode/state refs (defined in `reovim_edit::upcall_exports`).
    pub safe fn reovim_upcall_l5i_nm_op_pending() -> B;
    pub safe fn reovim_upcall_l5i_st_get_mode(a: &mut [u8; 4]);
    pub safe fn reovim_upcall_l5i_st_get_was_safe_state() -> B;
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l5i_nm_normal_cmd(operator: &mut OperatorArguments, b: B);
    pub safe fn reovim_upcall_l5i_nm_check_text_or_curbuf_locked(
        a: Option<&mut OperatorArguments>,
    ) -> B;
    pub safe fn reovim_upcall_l5i_reg_op_yank(operator: &mut OperatorArguments, b: B) -> B;
    pub safe fn reovim_upcall_l5i_nm_get_vtopline(
        window: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> N;
    pub safe fn reovim_upcall_l5i_edit_cursor_down_inner(a: &mut LiveWindowMut<'_>, b: N, c: B);
    pub safe fn reovim_upcall_l5i_edit_cursor_up_inner(a: &mut LiveWindowMut<'_>, b: N, c: B);
    pub safe fn reovim_upcall_l5i_st_virtual_active(
        a: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> B;
}

// The text is lent here, so the Rust ABI is used.
#[cfg(not(test))]
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l5i_dig_get_for_char(character: N) -> Option<[u8; 2]>;
    pub safe fn reovim_upcall_l5i_reg_do_put(name: N, direction: N, count: N, flags: N);
    pub safe fn reovim_upcall_l5i_reg_set_expr_line(line: Option<&[u8]>);
    /// Text of a special register (`%`, `#`, `=`, `:`, `/`, `.`, `_`, or cursor word/line/file):
    /// `None` if not a special register, `Some(None)` if empty/missing, `Some(Some(line))` if set.
    pub safe fn reovim_upcall_l5i_reg_get_spec(
        regname: N,
        errmsg: B,
    ) -> Option<Option<reovim_base::yank_register::RegisterLine>>;
    /// Evaluated text of the `=` expression register.
    pub safe fn reovim_upcall_l5i_reg_get_expr_line()
    -> Option<reovim_base::yank_register::RegisterLine>;
    /// Reads typed characters from the file `name`; false when it cannot be opened.
    pub safe fn reovim_upcall_l5i_buf_open_scriptin(name: &core::ffi::CStr) -> B;
    /// Gives `mode` one key after the other until it ends.
    pub safe fn reovim_upcall_l5i_st_enter(mode: &mut dyn reovim_base::input_mode::InputMode);
    /// Asks the question until the answer is `y` or `n`.
    pub safe fn reovim_upcall_l5i_prompt_ask_yesno(a: &CStr) -> N;
    /// Reads a line of [`crate::key_lines::CommandKeys`]; none when it is not complete.
    pub safe fn reovim_upcall_l5i_buf_command_key_line()
    -> Option<reovim_base::line_source::SourceLine>;
    /// Puts `keys` in the typeahead; returns false after an error when it would become too long.
    pub safe fn reovim_upcall_l5i_buf_insert_typeahead(
        keys: &[u8],
        noremap: i32,
        offset: usize,
        not_typed: bool,
        silent: bool,
    ) -> bool;
    pub safe fn reovim_upcall_l5i_dig_put(definitions: &[u8]);
}

// The command and its argument are lent here, so the Rust ABI is used.
unsafe extern "Rust" {
    /// How many bytes of `text` are before its first word.
    pub safe fn reovim_upcall_l5i_compl_find_word_start(text: &[u8]) -> usize;
    /// Where the word at the start of `text` ends.
    pub safe fn reovim_upcall_l5i_compl_find_word_end(text: &[u8]) -> usize;
    /// Adds a match that is found in `filename`, none for the current buffer.
    pub safe fn reovim_upcall_l5i_compl_add_infercase(
        text: &[u8],
        len: usize,
        ignore_case: bool,
        filename: Option<&[u8]>,
        direction: i32,
        continuation: bool,
        score: i32,
    ) -> i32;
    /// Sets what the argument of the mapping command `command`, whose number is `command_index`,
    /// completes to.
    pub safe fn reovim_upcall_l5i_map_set_context(
        xp: &reovim_base::expand::Expand,
        command: &core::ffi::CStr,
        argument: &core::ffi::CStr,
        force: B,
        abbreviation: B,
        unmap: B,
        command_index: N,
    );
}

// Mappings: the texts are lent, so the Rust ABI is used.
unsafe extern "Rust" {
    /// Escapes `text` for a script (`:mkexrc` / `:mksession`), returning the bytes to write.
    pub safe fn reovim_upcall_l5i_map_escape_for_script(text: &[u8], what: N) -> Vec<u8>;
    /// The commands that map again what `buffer` has, or what all buffers have, and whether every
    /// mapping could be written.
    pub safe fn reovim_upcall_l5i_map_makemap(
        buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> (Vec<u8>, B);
    /// Replaces the abbreviation in the line supplied by `with_line` before `column`, if
    /// `character` ends one. `with_line` borrows the text only while searching, before any
    /// `<expr>` replacement runs.
    pub safe fn reovim_upcall_l5i_map_check_abbr(
        character: N,
        column: usize,
        with_line: LendLine<'_>,
    ) -> B;
    /// Whether a mapping of the modes `mode` has `right` in its right side.
    pub safe fn reovim_upcall_l5i_map_to_exists_mode(right: &[u8], mode: N, abbreviation: B) -> B;
    /// Maps `lhs` to `rhs`, which is not mapped again, in the current buffer when `local`.
    pub safe fn reovim_upcall_l5i_map_add(lhs: &[u8], rhs: &[u8], mode: N, local: B);
    /// Removes the mappings, or the abbreviations, that only `buffer` has.
    pub safe fn reovim_upcall_l5i_map_clear_buffer(
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
        abbreviations: B,
    );
}

#[cfg(test)]
pub fn reovim_upcall_l5i_buf_insert_typeahead(
    _: &[u8],
    _: i32,
    _: usize,
    _: bool,
    _: bool,
) -> bool {
    true
}

#[cfg(test)]
pub fn reovim_upcall_l5i_buf_command_key_line() -> Option<reovim_base::line_source::SourceLine> {
    None
}
#[cfg(test)]
pub fn reovim_upcall_l5i_buf_open_scriptin(_: &CStr) -> B {
    false
}
#[cfg(test)]
pub fn reovim_upcall_l5i_dig_put(_: &[u8]) {}
#[cfg(test)]
pub fn reovim_upcall_l5i_prompt_ask_yesno(_: &CStr) -> i32 {
    0
}

// The names that the generic completion asks for one at a time: the completion is lent, so the
// Rust ABI is used.
unsafe extern "Rust" {
    /// Keeps `text` on the replace stack, for <BS>.
    pub safe fn reovim_upcall_l5i_edit_replace_push(text: &[u8]);
    /// Ends Visual mode. The current line from where the selection starts, and how many bytes of it
    /// are selected; `None` when the selection is in more than one line.
    pub safe fn reovim_upcall_l5i_nm_get_visual_text() -> Option<(Vec<u8>, usize)>;
    /// A copy of the item under or after the cursor that `flags` (`FIND_IDENT` and so on) ask for,
    /// and the byte of the line where it starts.
    pub safe fn reovim_upcall_l5i_nm_ident_under_cursor(flags: N) -> Option<(Vec<u8>, usize)>;
    /// `find_decl()`: moves the cursor to where `word` is declared.
    pub safe fn reovim_upcall_l5i_nm_find_decl(word: &[u8], local: B, this_block: B, flags: N)
    -> B;
    /// The mappings and arguments of a mapping command that match: scored against `fuzzy` when
    /// that is given.
    pub safe fn reovim_upcall_l5i_map_expand(
        fuzzy: Option<&core::ffi::CStr>,
        matches: &mut reovim_base::found_names::NameMatches<'_>,
    ) -> Option<reovim_base::found_names::FoundNames>;
    /// Asks for a number, or for one key; without a prompt the usual one for a number is shown.
    /// `mouse_used` is set when the answer was a click.
    pub safe fn reovim_upcall_l5i_prompt_for_input(
        prompt: Option<&core::ffi::CStr>,
        highlight: N,
        one_key: B,
        mouse_used: Option<&mut B>,
    ) -> N;
    /// Writes `text` to a register, or adds it with `append`.
    pub safe fn reovim_upcall_l5i_reg_write_contents(register: N, text: &[u8], append: B);
    /// Writes `text` to a register with explicit motion type and block width.
    pub safe fn reovim_upcall_l5i_reg_write_contents_ex(
        register: N,
        text: &[u8],
        append: B,
        motion: N,
        width: N,
    );
    /// Writes `lines` to a register with explicit motion type and block width.
    pub safe fn reovim_upcall_l5i_reg_write_contents_lst(
        register: N,
        lines: &[&[u8]],
        append: B,
        motion: N,
        width: N,
    );
    /// Returns the contents of `register` as owned text or a list (`flags & 4 != 0`).
    pub safe fn reovim_upcall_l5i_reg_get_contents(register: N, flags: N) -> RegisterContents;
    /// Returns the motion type and optional block width of `register`, or `None` when empty.
    pub safe fn reovim_upcall_l5i_reg_get_type(register: N) -> Option<(N, Option<N>)>;
    /// The lines, motion type and block width of `register`, all of one look at it.
    pub safe fn reovim_upcall_l5i_reg_get_info(
        register: N,
    ) -> Option<(crate::value::shared::OwnedList, N, N)>;
    /// Adds a line to history `kind`: `in_mapping`, `separator`.
    pub safe fn reovim_upcall_l5i_h_add(
        kind: N,
        text: &core::ffi::CStr,
        length: usize,
        in_mapping: B,
        separator: u8,
    );
    /// Reads 'keymap' of the current buffer; the text of an error.
    pub safe fn reovim_upcall_l5i_dig_keymap_init() -> Option<&'static core::ffi::CStr>;
    /// The next index of a history, where the line starts with a text when one is given.
    pub safe fn reovim_upcall_l5i_h_step(
        kind: N,
        current: N,
        start: N,
        prefix: Option<&[u8]>,
        next_match: B,
    ) -> N;
    /// The line at an index of a history and the character that started the search.
    pub safe fn reovim_upcall_l5i_h_line(
        kind: N,
        index: N,
    ) -> Option<(std::rc::Rc<core::ffi::CStr>, u8)>;
    pub safe fn reovim_upcall_l5i_h_get_history_arg(
        a: &reovim_base::expand::Expand,
        b: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_st_enter(_: &mut dyn reovim_base::input_mode::InputMode) {}
    use super::B;

    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_dig_keymap_init() -> Option<&'static core::ffi::CStr> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_nm_get_visual_text() -> Option<(Vec<u8>, usize)> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_nm_ident_under_cursor(_: N) -> Option<(Vec<u8>, usize)> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_nm_find_decl(_: &[u8], _: B, _: B, _: N) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_reg_get_spec(
        _: N,
        _: B,
    ) -> Option<Option<reovim_base::yank_register::RegisterLine>> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5i_reg_get_expr_line() -> Option<reovim_base::yank_register::RegisterLine> {
        None
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_map_clear_buffer(_: reovim_base::typed_refs::LiveBuffer<'_>, _: B) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_compl_find_word_start(_: &[u8]) -> usize {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_compl_find_word_end(text: &[u8]) -> usize {
        text.len()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_compl_add_infercase(
        _: &[u8],
        _: usize,
        _: bool,
        _: Option<&[u8]>,
        _: i32,
        _: bool,
        _: i32,
    ) -> i32 {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_map_expand(
        _: Option<&core::ffi::CStr>,
        _: &mut reovim_base::found_names::NameMatches<'_>,
    ) -> Option<reovim_base::found_names::FoundNames> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_prompt_for_input(
        _: Option<&core::ffi::CStr>,
        _: N,
        _: B,
        _: Option<&mut B>,
    ) -> N {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_write_contents(_: N, _: &[u8], _: B) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_write_contents_ex(_: N, _: &[u8], _: B, _: N, _: N) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_write_contents_lst(_: N, _: &[&[u8]], _: B, _: N, _: N) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_get_contents(_: N, _: N) -> RegisterContents {
        RegisterContents::Text(None)
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_get_type(_: N) -> Option<(N, Option<N>)> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_get_info(_: N) -> Option<(crate::value::shared::OwnedList, N, N)> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_h_add(_: N, _: &core::ffi::CStr, _: usize, _: B, _: u8) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_h_step(_: N, _: N, start: N, _: Option<&[u8]>, _: B) -> N {
        start
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_h_line(_: N, _: N) -> Option<(std::rc::Rc<core::ffi::CStr>, u8)> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_h_get_history_arg(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_set_expr_line(_: Option<&[u8]>) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_reg_do_put(_: N, _: N, _: N, _: N) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_map_escape_for_script(_: &[u8], _: N) -> Vec<u8> {
        Vec::new()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l5i_dig_get_for_char(_: N) -> Option<[u8; 2]> {
        None
    }

    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l5i_nm_normal_cmd(&mut OperatorArguments, B);
        reovim_upcall_l5i_nm_check_text_or_curbuf_locked(Option<&mut OperatorArguments>) -> B;
        reovim_upcall_l5i_reg_op_yank(&mut OperatorArguments, B) -> B;
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l5i_buf_beep_flush();
        reovim_upcall_l5i_buf_char_avail() -> B;
        reovim_upcall_l5i_buf_flush_buffers(N);
        reovim_upcall_l5i_buf_ins_char_typebuf(N, N, B) -> N;
        reovim_upcall_l5i_buf_map_execute_lua(B, B) -> B;
        reovim_upcall_l5i_buf_plain_vgetc() -> N;
        reovim_upcall_l5i_buf_safe_vgetc() -> N;
        reovim_upcall_l5i_buf_stuff_empty() -> B;
        reovim_upcall_l5i_buf_stuffchar_readbuff(N);
        reovim_upcall_l5i_buf_typeahead_noflush(N);
        reovim_upcall_l5i_buf_typebuf_maplen() -> N;
        reovim_upcall_l5i_buf_typebuf_typed() -> N;
        reovim_upcall_l5i_buf_using_script() -> N;
        reovim_upcall_l5i_buf_vgetc() -> N;
        reovim_upcall_l5i_buf_vpeekc() -> N;
        reovim_upcall_l5i_buf_vpeekc_any() -> N;
        reovim_upcall_l5i_buf_vungetc(N);
        reovim_upcall_l5i_cb_end_batch();
        reovim_upcall_l5i_cb_restore(N);
        reovim_upcall_l5i_cb_save() -> N;
        reovim_upcall_l5i_cb_start_batch();
        reovim_upcall_l5i_compl_active() -> B;
        reovim_upcall_l5i_compl_check_keys(N, B);
        reovim_upcall_l5i_compl_ctrl_x_not_default() -> B;
        reovim_upcall_l5i_compl_interrupted() -> B;
        reovim_upcall_l5i_compl_len() -> N;
        reovim_upcall_l5i_compl_set_cpt_callbacks(N) -> N;
        reovim_upcall_l5i_compl_status_adding() -> B;
        reovim_upcall_l5i_compl_status_sol() -> B;
        reovim_upcall_l5i_dig_do(N) -> N;
        reovim_upcall_l5i_dig_get(B) -> N;
        reovim_upcall_l5i_dig_list(B);
        reovim_upcall_l5i_edit_beginline(N);
        reovim_upcall_l5i_edit_get_literal(B) -> N;
        reovim_upcall_l5i_edit_has_event(N) -> B;
        reovim_upcall_l5i_h_char2type(N) -> N;
        reovim_upcall_l5i_h_newest(N) -> N;
        reovim_upcall_l5i_h_init();
        reovim_upcall_l5i_h_len() -> N;
        reovim_upcall_l5i_map_langmap_adjust_mb(N) -> N;
        reovim_upcall_l5i_nm_add_to_showcmd(N) -> B;
        reovim_upcall_l5i_nm_check_scrollbind(N, N);
        reovim_upcall_l5i_nm_clear_showcmd();
        reovim_upcall_l5i_nm_do_check_scrollbind(B);
        reovim_upcall_l5i_nm_do_nv_ident(N, N);
        reovim_upcall_l5i_nm_end_visual_mode();
        reovim_upcall_l5i_nm_normal_enter(B, B);
        reovim_upcall_l5i_nm_op_pending() -> B;
        reovim_upcall_l5i_nm_reset_visual();
        reovim_upcall_l5i_nm_reset_visual_and_resel();
        reovim_upcall_l5i_nm_set_cursor_for_append();
        reovim_upcall_l5i_nm_unadjust_for_sel_inner(&mut reovim_base::Position) -> B;
        reovim_upcall_l5i_os_breakcheck();
        reovim_upcall_l5i_os_char_avail() -> B;
        reovim_upcall_l5i_os_fast_breakcheck();
        reovim_upcall_l5i_os_input_available() -> usize;
        reovim_upcall_l5i_os_input_blocking() -> B;
        reovim_upcall_l5i_os_input_ready(Option<Queue>) -> B;
        reovim_upcall_l5i_os_line_breakcheck();
        reovim_upcall_l5i_os_stop();
        reovim_upcall_l5i_os_veryfast_breakcheck();
        reovim_upcall_l5i_prompt_get_keystroke(Option<Queue>) -> N;
        reovim_upcall_l5i_reg_cmdline_paste(N, B, B) -> B;
        reovim_upcall_l5i_reg_do_execreg(N, N, N, N) -> N;
        reovim_upcall_l5i_reg_get_expr() -> N;
        reovim_upcall_l5i_reg_get_unname() -> N;
        reovim_upcall_l5i_reg_get_yank(N, N);
        reovim_upcall_l5i_reg_op_set_previous(i8) -> B;
        reovim_upcall_l5i_reg_valid_yank(N, B) -> B;
        reovim_upcall_l5i_st_get_mode(&mut [u8; 4]);
        reovim_upcall_l5i_st_get_real_state() -> N;
        reovim_upcall_l5i_st_get_was_safe_state() -> B;
        reovim_upcall_l5i_st_handle_k_event();
        reovim_upcall_l5i_st_may_trigger_modechanged();
        reovim_upcall_l5i_st_may_trigger_safestate(B);
    }
    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l5i_edit_cursor_down_inner(&mut LiveWindowMut<'_>, N, B);
        reovim_upcall_l5i_edit_cursor_up_inner(&mut LiveWindowMut<'_>, N, B);
        reovim_upcall_l5i_nm_get_vtopline(reovim_base::typed_refs::LiveWindow<'_>) -> N;
        reovim_upcall_l5i_st_virtual_active(reovim_base::typed_refs::LiveWindow<'_>) -> B;
    }
}
