//! Link-time upcall imports resolved by `reovim-state` / `reovim-core` (`R1b`).

use core::ffi::{CStr, c_void};
use std::ffi::CString;

/// What `z=` found when it looked for a Visual area.
pub enum VisualWord {
    /// Visual mode is not active.
    Inactive,
    /// The area has more than one line.
    SeveralLines,
    /// The area starts at the cursor and has this many bytes.
    Selected(i32),
}

// Rust values are lent here, so the Rust ABI is used; the definitions are in `reovim-core`.
unsafe extern "Rust" {
    /// Lends line `lnum` of `buf`, without its NUL, to `read`, which does not read another line.
    pub safe fn reovim_upcall_l2s_ml_with_line(
        buf: reovim_base::typed_refs::LiveBuffer<'_>,
        lnum: i32,
        read: &mut dyn FnMut(&[u8]),
    );
    /// The first and the last cell of the character at `pos` in the line, with 'virtualedit'.
    pub safe fn reovim_upcall_l5c_vvcols(
        win: reovim_base::typed_refs::LiveWindow<'_>,
        pos: &mut reovim_base::Position,
    ) -> (i32, i32);
    /// Cells of the first `limit` bytes of `text`, which is line `line` of `win`. Reads no line.
    pub safe fn reovim_upcall_l5c_text_cells(
        win: reovim_base::typed_refs::LiveWindow<'_>,
        line: i32,
        text: &[u8],
        limit: i32,
    ) -> i32;
    /// The place of the mark `name` in `(buf, win)`. Can read lines of the buffer.
    pub safe fn reovim_upcall_l3_regex_mark_position(
        buf: reovim_base::typed_refs::BufferRef,
        win: Option<reovim_base::typed_refs::WindowRef>,
        name: i32,
    ) -> Option<reovim_base::Position>;
    /// Whether the decorations of `w` ask for spell checking at `col` of line `lnum`: 1 yes, 0 no, else
    /// they do not say. `previous` is the line that was asked for before.
    pub safe fn reovim_upcall_l3_decor_spell_col(
        w: reovim_base::typed_refs::LiveWindow<'_>,
        lnum: i32,
        previous: &mut i32,
        col: i32,
    ) -> i32;
    /// Takes the state of the decorations that are drawn now; a fresh one is in its place.
    pub safe fn reovim_upcall_l3_decor_state_push() -> Box<dyn core::any::Any>;
    /// Puts the state back that [`reovim_upcall_l3_decor_state_push`] gave.
    pub safe fn reovim_upcall_l3_decor_state_pop(saved: Box<dyn core::any::Any>);
    pub safe fn reovim_upcall_l6u_syn_present(
        window: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l3_spell_sugtable_append(
        buf: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
        lnum: i32,
        line: &[u8],
    ) -> bool;
    pub safe fn reovim_upcall_l2s_ml_append_current(n: i32, line: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2s_ml_replace_current(n: i32, text: &core::ffi::CStr) -> bool;
    /// The spell file `name` is read until [`reovim_upcall_l3_spell_source_end`].
    pub safe fn reovim_upcall_l3_spell_source_begin(name: &core::ffi::CStr);
    pub safe fn reovim_upcall_l3_spell_source_end();
    /// Adds a match that is found in `filename`, none for the current buffer.
    pub safe fn reovim_upcall_l5i_compl_add_infercase(
        text: &[u8],
        ignore_case: bool,
        filename: Option<&[u8]>,
        direction: i32,
        continuation: bool,
        score: i32,
    ) -> i32;
    pub safe fn reovim_autocmd_fire(request: reovim_base::autocmd_event::AutoEvent<'_>) -> bool;
    /// The files that the arguments in `text` name; `'wildignore'` counts when `wildignore`.
    pub safe fn reovim_upcall_l4e_alist_exp(
        text: &core::ffi::CStr,
        wildignore: bool,
    ) -> Option<reovim_base::found_names::FoundNames>;
    pub safe fn reovim_upcall_l3_sugcmd_msg_puts(text: &[u8]);
    pub safe fn reovim_upcall_l2_undo_msg_ext_set_kind(
        kind: reovim_base::message_kind::MessageKind,
    );
    pub safe fn reovim_upcall_l4e_do_cmdline_cmd(command: &core::ffi::CStr) -> i32;
    pub safe fn reovim_upcall_l3_os_remove(path: &core::ffi::CStr) -> i32;
    pub safe fn reovim_upcall_l3_os_isdir(path: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l3_os_path_exists(path: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l3_directory_exists(path: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l3_smsg(text: &[u8]);
    pub safe fn reovim_upcall_l3_spell_wordfile_progress(lnum: i32, count: i32, word: &CStr);
    pub safe fn reovim_upcall_l3_spell_sugfile_show(text: &CStr);
    /// Hands each word that `expr` of 'spellsuggest' gives for `badword` to `visit`, with its score.
    pub safe fn reovim_upcall_l3_spell_sugdrive_expr_each(
        badword: &CStr,
        expr: &CStr,
        visit: &mut dyn FnMut(&[u8], i32),
    );
    pub safe fn reovim_upcall_l3_data_home() -> Option<Vec<u8>>;
    pub safe fn reovim_upcall_l3_tempname() -> Option<CString>;
    /// `name` with the home directory as `~`.
    pub safe fn reovim_upcall_l3_home_replaced(name: &CStr) -> Vec<u8>;
    /// The number of the loaded buffer of the file `name`, and whether it is changed.
    pub safe fn reovim_upcall_l3_spell_wordlist_buffer(name: &CStr) -> Option<(i32, bool)>;
    pub safe fn reovim_upcall_l3_spell_wordlist_reload(buffer: i32);
    pub safe fn reovim_upcall_l3_spell_wordlist_set(name: &CStr);
    /// Starts the list of `z=` for the word `bad` and returns whether 'rightleft' is set.
    pub safe fn reovim_upcall_l3_sugcmd_choose_begin(bad: &[u8]) -> bool;
    pub safe fn reovim_upcall_l3_sugcmd_visual_select() -> VisualWord;
    pub safe fn reovim_upcall_l3_sugcmd_cursor_line() -> CString;
    pub safe fn reovim_upcall_l3_sugcmd_apply_replace(
        lnum: i32,
        new_line: &CStr,
        col: i32,
        redo_len: i32,
        orglen: i32,
        wordlen: i32,
    );
    pub safe fn reovim_upcall_l3_out_do_search(pattern: &CStr) -> bool;
    /// `do_in_runtimepath()`: `visit` gets the files that one pattern of `name` matches in one
    /// place, and whether all of them are wanted.
    pub safe fn reovim_upcall_l4e_do_in_runtimepath(
        name: &core::ffi::CStr,
        flags: i32,
        visit: &mut dyn FnMut(&[&core::ffi::CStr], bool),
    ) -> i32;
    /// Makes `text` line `lnum` of the current buffer.
    pub safe fn reovim_upcall_l3_out_replace_line(lnum: i32, text: &[u8]) -> bool;
    pub safe fn reovim_upcall_l3_os_mkdir_recurse(path: &core::ffi::CStr, mode: i32) -> bool;
}

unsafe extern "C-unwind" {

    pub safe fn reovim_upcall_l5i_os_veryfast_breakcheck();
    pub safe fn reovim_upcall_l5i_os_fast_breakcheck();
    pub fn reovim_upcall_l3_utfc_ptr2len(p: *const u8) -> i32;
    pub safe fn reovim_upcall_l3_spell_wordtree_compressing();
    pub safe fn reovim_upcall_l3_mb_isupper(c: i32) -> bool;
    pub safe fn reovim_upcall_l3_mb_islower(c: i32) -> bool;
    pub safe fn reovim_upcall_l3_mb_toupper(c: i32) -> i32;
    pub fn reovim_upcall_l3_utf_head_off(base: *const u8, p: *const u8) -> i32;
    pub safe fn reovim_upcall_l3_text_fname(c: i32) -> bool;
    pub safe fn reovim_upcall_l2s_ml_open(
        buf: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l2s_storage_open_file(
        buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    );
    pub safe fn reovim_upcall_l2s_storage_close(
        buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
        delete: bool,
    );
    pub safe fn reovim_upcall_l3_log_open_memline_err(line: u32);
    pub safe fn reovim_upcall_l3_verbose_enter();
    pub safe fn reovim_upcall_l3_verbose_leave();
    pub fn reovim_upcall_l2s_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    pub safe fn reovim_upcall_l5i_os_breakcheck();
    pub safe fn reovim_upcall_l5i_buf_plain_vgetc() -> i32;
    pub safe fn reovim_upcall_l6s_redraw_all_later(kind: i32);
    pub fn reovim_upcall_l3_expand_env(src: *const u8, dst: *mut u8, dstlen: i32);
    #[cfg(not(unix))]
    pub fn reovim_upcall_l3_same_file_nonunix(a: *const u8, b: *const u8) -> bool;
    pub safe fn reovim_upcall_l6s_redraw_later(
        w: reovim_base::typed_refs::LiveWindow<'_>,
        kind: i32,
    );
    pub safe fn reovim_upcall_l3_syn_can_spell(
        w: reovim_base::typed_refs::LiveWindow<'_>,
        lnum: i32,
        col: i32,
    ) -> bool;
    pub safe fn reovim_upcall_l3_nav_wrap_warn(backwards: bool);
    pub safe fn reovim_upcall_l3_sugcmd_msg_advance(col: i32);
    pub safe fn reovim_upcall_l6u_has(ext: i32) -> bool;
    pub safe fn reovim_upcall_l3_sugcmd_choose_prompt(count: i32, msg_scroll_save: i32) -> i32;
    pub safe fn reovim_upcall_l5i_buf_beep_flush();
    pub safe fn reovim_upcall_l3_sugcmd_undo_save_cursor() -> bool;
    // Track C already-exported L4/L5 upcalls reused directly by `regex_engine`.
    pub safe fn reovim_upcall_l4e_profile_passed_limit(limit: u64) -> bool;
    pub fn reovim_upcall_l4e_setting_eval(
        s: *mut u8,
        use_sandbox: bool,
        use_curwin: bool,
    ) -> *mut u8;
    pub fn reovim_upcall_l5e_i_native_message(msg: *const u8);
    pub fn reovim_upcall_l5e_i_native_message_arg(msg: *const u8, arg: *const u8);
    pub safe fn reovim_upcall_l5e_i_native_tabstop() -> i32;
    // L3 regex engine upcalls.
    pub safe fn reovim_upcall_l3_regex_mb_tolower(c: i32) -> i32;
    pub safe fn reovim_upcall_l3_regex_is_ident(c: i32) -> bool;
    pub safe fn reovim_upcall_l3_regex_is_file(c: i32) -> bool;
    pub fn reovim_upcall_l4e_t_vim_iswordp_buf(p: *const u8, buf: *const c_void) -> bool;
    pub safe fn reovim_upcall_l3_regex_tv_list_alloc(len: i64) -> *mut c_void;
    pub fn reovim_upcall_l3_regex_tv_list_append_string(
        list: *mut c_void,
        s: *const u8,
        len: isize,
    );
    pub fn reovim_upcall_l2s_ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    pub fn reovim_upcall_l3_regex_sub_eval_expr(expr: *mut c_void, found: *const c_void)
    -> *mut u8;
    // PR A3r (`spell_output`): reuse existing Track C exports + 13 L3 helpers.
    pub safe fn reovim_upcall_l5i_os_line_breakcheck();
    pub safe fn reovim_upcall_l5i_compl_interrupted() -> bool;
    pub safe fn reovim_upcall_l5i_compl_check_keys(a: i32, b: bool);
    pub safe fn reovim_upcall_l4e_sub_message(a: bool) -> bool;
    pub safe fn reovim_upcall_l2s_ml_delete_current(n: i32, flags: i32) -> i32;
    pub safe fn reovim_upcall_l2s_inserted_bytes(lnum: i32, col: i32, old_len: i32, new_len: i32);
    pub safe fn reovim_upcall_l2_undo_msg_start();
    pub safe fn reovim_upcall_l3_out_msg_putchar(c: i32);
    pub safe fn reovim_upcall_l2_undo_msg_end() -> bool;
    pub safe fn reovim_upcall_l3_out_ex_dump_open_new_buf() -> bool;
}

/// Returns whether Arabic shaping is active (`'arabicshape'` set and `'termbidi'` unset).
pub fn arabic_shaping() -> bool {
    reovim_base::live_state::arabic_shaping()
}

/// The entries that a unit test of this crate links and that another crate defines.
#[cfg(test)]
mod test_stubs {
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_do_in_runtimepath(
        _: &core::ffi::CStr,
        _: i32,
        _: &mut dyn FnMut(&[&core::ffi::CStr], bool),
    ) -> i32 {
        0
    }
}
