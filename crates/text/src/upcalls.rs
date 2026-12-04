//! Link-time upcall imports resolved by `reovim-state` / `reovim-core` (`R1b`).

use core::ffi::c_void;

unsafe extern "C-unwind" {
    pub fn reovim_upcall_l3_curwin_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l3_p_verbose_ptr() -> *mut i64;
    pub fn reovim_upcall_l3_got_int_ptr() -> *mut bool;
    pub fn reovim_upcall_l3_veryfast_breakcheck();
    pub fn reovim_upcall_l3_fast_breakcheck();
    pub fn reovim_upcall_l3_utfc_ptr2len(p: *const u8) -> i32;
    pub fn reovim_upcall_l3_spell_wordtree_compressing();
    pub fn reovim_upcall_l3_spell_wordtree_compressed(
        spin: *mut c_void,
        name: *const u8,
        n: i32,
        tot: i32,
        perc: i64,
    );
    pub fn reovim_upcall_l3_spell_sugtable_append(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        len: i32,
    ) -> bool;
    pub fn reovim_upcall_l3_curbuf_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l3_firstbuf_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l3_firstwin_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l3_p_enc_ptr() -> *mut *mut u8;
    pub fn reovim_upcall_l3_p_arshape_ptr() -> *mut i32;
    pub fn reovim_upcall_l3_p_tbidi_ptr() -> *mut i32;
    pub fn reovim_upcall_l3_mb_isupper(c: i32) -> bool;
    pub fn reovim_upcall_l3_mb_islower(c: i32) -> bool;
    pub fn reovim_upcall_l3_mb_toupper(c: i32) -> i32;
    pub fn reovim_upcall_l3_utf_head_off(base: *const u8, p: *const u8) -> i32;
    pub fn reovim_upcall_l3_utf_class(c: i32, chartab: *const u64) -> i32;
    pub fn reovim_upcall_l3_emsg(s: *const u8);
    pub fn reovim_upcall_l3_valid_name(val: *const u8, list: *const u8) -> bool;
    pub fn reovim_upcall_l3_copy_option_part(
        option: *mut *mut u8,
        buf: *mut u8,
        maxlen: usize,
        sep_chars: *mut u8,
    ) -> usize;
    pub fn reovim_upcall_l3_text_fname(c: i32) -> bool;
    pub fn reovim_upcall_l3_os_fopen(path: *const u8, flags: *const u8) -> *mut c_void;
    pub fn reovim_upcall_l3_os_remove(path: *const u8) -> i32;
    pub fn reovim_upcall_l3_semsg_str(fmt: *const u8, arg: *const u8);
    pub fn reovim_upcall_l3_storage_open(b: *mut c_void) -> i32;
    pub fn reovim_upcall_l3_storage_open_file(b: *mut c_void);
    pub fn reovim_upcall_l3_storage_close(b: *mut c_void, del: i32);
    pub fn reovim_upcall_l3_regex_free_program(prog: *mut crate::regex_types::Prog);
    pub fn reovim_upcall_l3_regex_exec_program(
        prog: *mut *mut crate::regex_types::Prog,
        ic: bool,
        line: *const u8,
        col: i32,
    ) -> bool;
    pub fn reovim_upcall_l3_log_open_memline_err(line: u32);
    pub fn reovim_upcall_l3_regex_exec_cap(
        prog: *mut *mut crate::regex_types::Prog,
        input: *mut u8,
        cap: *mut i32,
    );
    pub fn reovim_upcall_l3_vim_regcomp(
        expr: *const u8,
        flags: i32,
    ) -> *mut crate::regex_types::Prog;
    pub fn reovim_upcall_l3_vim_fgets(buf: *mut u8, size: i32, fp: *mut c_void) -> bool;
    pub fn reovim_upcall_l3_line_breakcheck();
    pub fn reovim_upcall_l3_enc_canonize(enc: *const u8) -> *mut u8;
    pub fn reovim_upcall_l3_spell_affix_reading(spin: *mut c_void, fname: *const u8);
    pub fn reovim_upcall_l3_spell_affix_conv_active(spin: *mut c_void) -> bool;
    pub fn reovim_upcall_l3_spell_affix_convert(spin: *mut c_void, line: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l3_spell_affix_conv_setup_failed(spin: *mut c_void, enc: *mut u8) -> bool;
    pub fn reovim_upcall_l3_spell_affix_conv_fail(spin: *mut c_void);
    pub fn reovim_upcall_l3_smsg_bytes(ptr: *const u8, len: usize);
    pub fn reovim_upcall_l3_smsg_s(fmt: *const u8, s1: *const u8);
    pub fn reovim_upcall_l3_smsg_ss(fmt: *const u8, s1: *const u8, s2: *const u8);
    pub fn reovim_upcall_l3_smsg_sss(fmt: *const u8, s1: *const u8, s2: *const u8, s3: *const u8);
    pub fn reovim_upcall_l3_smsg_su(fmt: *const u8, s1: *const u8, n: u64);
    pub fn reovim_upcall_l3_smsg_sus(fmt: *const u8, s1: *const u8, n: u64, s2: *const u8);
    pub fn reovim_upcall_l3_smsg_us(fmt: *const u8, n: u64, s1: *const u8);
    pub fn reovim_upcall_l3_os_time() -> u64;
    pub fn reovim_upcall_l3_spell_wordfile_reading_dic(spin: *mut c_void, fname: *const u8);
    pub fn reovim_upcall_l3_spell_wordfile_reading_words(spin: *mut c_void, fname: *const u8);
    pub fn reovim_upcall_l3_spell_wordfile_progress(lnum: i32, count: i32, w: *const u8);
    pub fn reovim_upcall_l3_spell_wordfile_ignored(spin: *mut c_void, count: i32);
    pub fn reovim_upcall_l3_semsg_bytes(ptr: *const u8, len: usize);
    pub fn reovim_upcall_l3_semsg_ss(fmt: *const u8, s1: *const u8, s2: *const u8);
    pub fn reovim_upcall_l3_path_tail(fname: *const u8) -> *mut u8;
    pub fn reovim_upcall_l3_estack_push(kind: i32, name: *mut u8, line: i32);
    pub fn reovim_upcall_l3_estack_pop();
    pub fn reovim_upcall_l3_spell_file_reading(notopen: bool, name: *const u8);
    pub fn reovim_upcall_l3_smsg_u(fmt: *const u8, n: u64);
    pub fn reovim_upcall_l3_semsg_u(fmt: *const u8, n: u64);
    pub fn reovim_upcall_l3_verbose_enter();
    pub fn reovim_upcall_l3_verbose_leave();
    pub fn reovim_upcall_l3_os_path_exists(path: *const u8) -> bool;
    pub fn reovim_upcall_l3_os_isdir(path: *const u8) -> bool;
    pub fn reovim_upcall_l3_fnamecmp(a: *const u8, b: *const u8) -> i32;
    pub fn reovim_upcall_l3_spell_sugfile_line_count(buf: *mut c_void) -> i32;
    pub fn reovim_upcall_l3_spell_sugfile_line(
        buf: *mut c_void,
        lnum: i32,
        len: *mut i32,
    ) -> *const u8;
    pub fn reovim_upcall_l3_spell_sugfile_show(text: *const u8);
    pub fn reovim_upcall_l3_spell_builder_conv_none(spin: *mut c_void);
    pub fn reovim_upcall_l3_spell_builder_conv_reset(spin: *mut c_void);
    pub fn reovim_upcall_l3_internal_error(msg: *const u8);
    pub fn reovim_upcall_l3_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    pub fn reovim_upcall_l3_utf_iscomposing(c: i32) -> bool;
    pub fn reovim_upcall_l3_os_breakcheck();
    pub fn reovim_upcall_l3_profile_setlimit(msec: i64) -> u64;
    pub fn reovim_upcall_l3_profile_passed_limit(tm: u64) -> bool;
    pub fn reovim_upcall_l3_p_sps_ptr() -> *mut *mut u8;
    pub fn reovim_upcall_l3_getdigits_int(pp: *mut *mut u8, strict: bool, def: i32) -> i32;
    pub fn reovim_upcall_l3_plain_vgetc() -> i32;
    pub fn reovim_upcall_l3_spell_sugdrive_expr_each(
        badword: *mut u8,
        expr: *mut u8,
        visit: unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
        ctx: *mut c_void,
    );
    pub fn reovim_upcall_l3_p_msm_ptr() -> *mut *mut u8;
    pub fn reovim_upcall_l3_redraw_all_later(kind: i32);
    pub fn reovim_upcall_l3_free_wild(count: i32, files: *mut *mut u8);
    pub fn reovim_upcall_l3_is_pathsep(c: i32) -> bool;
    pub fn reovim_upcall_l3_get_xdg_home(kind: i32) -> *mut u8;
    pub fn reovim_upcall_l3_os_mkdir_recurse(
        path: *const u8,
        mode: i32,
        failed: *mut *mut u8,
    ) -> i32;
    pub fn reovim_upcall_l3_tempname() -> *mut u8;
    pub fn reovim_upcall_l3_directory_exists(path: *const u8) -> bool;
    pub fn reovim_upcall_l3_path_tail_with_sep(fname: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l3_spell_command_arglist(
        arg: *mut u8,
        fcount: *mut i32,
        fnames: *mut *mut *mut u8,
    ) -> bool;
    pub fn reovim_upcall_l3_spell_wordlist_message(
        kind: i32,
        fname: *const u8,
        word: *const u8,
        len: i32,
        n: i32,
    );
    pub fn reovim_upcall_l3_spell_wordlist_find_buffer(fname: *mut u8) -> *mut c_void;
    pub fn reovim_upcall_l3_spell_wordlist_changed(buf: *mut c_void) -> bool;
    pub fn reovim_upcall_l3_spell_wordlist_reload(buf: *mut c_void);
    pub fn reovim_upcall_l3_spell_wordlist_set(name: *const u8);
    pub fn reovim_upcall_l3_expand_env(src: *const u8, dst: *mut u8, dstlen: i32);
    #[cfg(not(unix))]
    pub fn reovim_upcall_l3_same_file_nonunix(a: *const u8, b: *const u8) -> bool;
    pub fn reovim_upcall_l3_do_in_runtimepath(
        name: *const u8,
        flags: i32,
        cb: unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
        cookie: *mut c_void,
    ) -> i32;
    pub fn reovim_upcall_l3_autocmd_spellfilemissing(
        lang: *mut u8,
        fname: *mut u8,
        buf: *mut c_void,
    ) -> bool;
    pub fn reovim_upcall_l3_starting_val() -> i32;
    pub fn reovim_upcall_l3_do_cmdline_cmd(cmd: *const u8);
    pub fn reovim_upcall_l3_bufref_init(bufref: *mut c_void, buf: *mut c_void);
    pub fn reovim_upcall_l3_bufref_and_win_valid(bufref: *mut c_void, w: *mut c_void) -> bool;
    pub fn reovim_upcall_l3_redraw_later(w: *mut c_void, kind: i32);
    pub fn reovim_upcall_l3_syn_can_spell(w: *mut c_void, lnum: i32, col: i32) -> bool;
    pub fn reovim_upcall_l3_syntax_present(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l3_decor_spell_col(
        w: *mut c_void,
        lnum: i32,
        previous: *mut i32,
        col: i32,
    ) -> i32;
    pub fn reovim_upcall_l3_decor_state_push() -> *mut c_void;
    pub fn reovim_upcall_l3_decor_state_pop(saved: *mut c_void);
    pub fn reovim_upcall_l3_regex_exec_end(
        prog: *mut *mut crate::regex_types::Prog,
        input: *mut u8,
        endpoint: *mut u8,
    ) -> bool;
    pub fn reovim_upcall_l3_ml_get_length(buf: *mut c_void, lnum: i32) -> i32;
    pub fn reovim_upcall_l3_p_ws_val() -> i32;
    pub fn reovim_upcall_l3_nav_wrap_warn(backwards: bool);
    pub fn reovim_upcall_l3_sugcmd_message(kind: i32, len: i32, ptr: *const u8);
    pub fn reovim_upcall_l3_sugcmd_choose_begin(badlen: i32, badptr: *const u8) -> bool;
    pub fn reovim_upcall_l3_sugcmd_msg_puts(s: *const u8);
    pub fn reovim_upcall_l3_sugcmd_msg_advance(col: i32);
    pub fn reovim_upcall_l3_sugcmd_msg_newline(is_last: bool);
    pub fn reovim_upcall_l3_sugcmd_choose_prompt(count: i32, msg_scroll_save: i32) -> i32;
    pub fn reovim_upcall_l3_sugcmd_msg_state(
        scroll_out: *mut i32,
        rows_out: *mut i32,
        verbose_out: *mut i32,
    );
    pub fn reovim_upcall_l3_sugcmd_set_confirm_kind();
    pub fn reovim_upcall_l3_sugcmd_visual_select(
        cursor_lnum: i32,
        cursor_col: *mut i32,
        badlen_out: *mut i32,
    ) -> i32;
    pub fn reovim_upcall_l3_sugcmd_cursor_line(len_out: *mut usize) -> *const u8;
    pub fn reovim_upcall_l3_sugcmd_beep_flush();
    pub fn reovim_upcall_l3_sugcmd_undo_save_cursor() -> bool;
    pub fn reovim_upcall_l3_sugcmd_apply_replace(
        lnum: i32,
        new_line: *mut u8,
        col: i32,
        redo_len: i32,
        orglen: i32,
        wordlen: i32,
    );
    // Track C already-exported L4/L5 upcalls reused directly by `regex_engine`.
    pub fn reovim_upcall_l4e_profile_passed_limit(limit: u64) -> bool;
    pub fn reovim_upcall_l4e_setting_eval(
        s: *mut u8,
        use_sandbox: bool,
        use_curwin: bool,
    ) -> *mut u8;
    pub fn reovim_upcall_l5c_getvvcol(
        w: *mut c_void,
        pos: *mut c_void,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    pub fn reovim_upcall_l5e_i_native_message(msg: *const u8);
    pub fn reovim_upcall_l5e_i_native_message_arg(msg: *const u8, arg: *const u8);
    pub fn reovim_upcall_l5e_i_native_tabstop() -> i32;
    // L3 regex engine upcalls.
    pub fn reovim_upcall_l3_regex_isprintc(c: i32) -> bool;
    pub fn reovim_upcall_l3_regex_mb_tolower(c: i32) -> i32;
    pub fn reovim_upcall_l3_regex_p_cpo_ptr() -> *const *mut u8;
    pub fn reovim_upcall_l3_regex_message_arg(msg: *const u8, arg: *const u8);
    pub fn reovim_upcall_l3_regex_iemsg(msg: *const u8);
    pub fn reovim_upcall_l3_regex_getdigits(pp: *mut *mut u8, strict: bool, def: i32) -> i32;
    pub fn reovim_upcall_l3_regex_is_ident(c: i32) -> bool;
    pub fn reovim_upcall_l3_regex_is_file(c: i32) -> bool;
    pub fn reovim_upcall_l3_regex_word_text(p: *const u8, buf: *const c_void) -> bool;
    pub fn reovim_upcall_l3_regex_mark_position(
        buf: *mut c_void,
        win: *mut c_void,
        name: i32,
        line_out: *mut i32,
        col_out: *mut i32,
    ) -> bool;
    pub fn reovim_upcall_l3_regex_visual_pos_ptr() -> *const c_void;
    pub fn reovim_upcall_l3_regex_visual_active_ptr() -> *const bool;
    pub fn reovim_upcall_l3_regex_visual_mode_ptr() -> *const i32;
    pub fn reovim_upcall_l3_regex_p_sel_ptr() -> *const *mut u8;
    pub fn reovim_upcall_l3_regex_called_emsg_ptr() -> *const i32;
    pub fn reovim_upcall_l3_regex_arabic_shaping() -> bool;
    pub fn reovim_upcall_l3_regex_input_unicode_property(c: i32) -> u32;
    pub fn reovim_upcall_l3_regex_tv_list_alloc(len: i64) -> *mut c_void;
    pub fn reovim_upcall_l3_regex_tv_list_append_string(
        list: *mut c_void,
        s: *const u8,
        len: isize,
    );
    pub fn reovim_upcall_l3_regex_option_engine_ptr() -> *mut i64;
    pub fn reovim_upcall_l3_regex_maxmem() -> i64;
    pub fn reovim_upcall_l3_regex_line_len(buf: *mut c_void, lnum: i32) -> i32;
    pub fn reovim_upcall_l3_regex_class_error(c: i64);
    pub fn reovim_upcall_l3_regex_virtual_width(
        win: *mut c_void,
        line: i32,
        text: *const u8,
        col: i32,
    ) -> i32;
    pub fn reovim_upcall_l3_regex_bt_error(kind: i32, magic: bool, c: i32);
    pub fn reovim_upcall_l3_regex_sub_error(kind: i32);
    pub fn reovim_upcall_l3_regex_sub_eval_expr(
        expr: *mut c_void,
        single_match: *mut crate::regex_types::Match,
    ) -> *mut u8;
    // PR A3r (`spell_output`): reuse existing Track C exports + 13 L3 helpers.
    pub fn reovim_upcall_l5i_compl_add_infercase(
        a: *mut u8,
        b: i32,
        c: bool,
        d: *mut u8,
        e: i32,
        f: bool,
        g: i32,
    ) -> i32;
    pub fn reovim_upcall_l5i_os_line_breakcheck();
    pub fn reovim_upcall_l5i_compl_interrupted() -> bool;
    pub fn reovim_upcall_l5i_compl_check_keys(a: i32, b: bool);
    pub fn reovim_upcall_l4e_sub_message(a: bool) -> bool;
    pub fn reovim_upcall_l3_out_iobuff_ptr() -> *mut u8;
    pub fn reovim_upcall_l3_out_p_ic_val() -> i32;
    pub fn reovim_upcall_l3_out_p_ws_ptr() -> *mut i32;
    pub fn reovim_upcall_l3_out_sub_nsubs_ptr() -> *mut i32;
    pub fn reovim_upcall_l3_out_sub_nlines_ptr() -> *mut i32;
    pub fn reovim_upcall_l3_out_ml_append_current(n: i32, p: *mut u8);
    pub fn reovim_upcall_l3_out_ml_delete_current(n: i32);
    pub fn reovim_upcall_l3_out_ml_replace_current(lnum: i32, line: *mut u8, copy: bool);
    pub fn reovim_upcall_l3_out_change_inserted(lnum: i32, col: i32, old_len: i32, new_len: i32);
    pub fn reovim_upcall_l3_out_do_search(pattern: *const u8, len: usize) -> i32;
    pub fn reovim_upcall_l3_out_msg_start_list();
    pub fn reovim_upcall_l3_out_msg_putchar(c: i32);
    pub fn reovim_upcall_l3_out_msg_end();
    pub fn reovim_upcall_l3_out_ex_dump_open_new_buf() -> bool;
}
