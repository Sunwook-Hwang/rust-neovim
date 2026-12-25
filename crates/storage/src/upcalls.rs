//! Link-time downcalls from L2 `reovim-storage` to higher layers (`R1b`).
//!
//! Every symbol here is either already exported with `#[unsafe(no_mangle)]` or defined as a
//! `reovim_upcall_l2_*` target in `reovim-core`, so linking resolves a direct call with zero
//! `nm -gU` diff. Exact signatures are verified at compile time in `reovim-core`'s
//! `upcall_checks.rs`.

use crate::paths::identity::FileId;
use core::ffi::c_void;
use reovim_base::array_host::GArray;

/// Gets the name of each entry of a directory, and answers whether to go on.
pub type EachName<'a> = &'a mut dyn FnMut(&core::ffi::CStr) -> bool;

// Rust values are lent here, so the Rust ABI is used; the definitions are in `reovim-core`.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l3_sugcmd_msg_puts(text: &[u8]);
    pub safe fn reovim_upcall_l2_undo_msg_ext_set_kind(
        kind: reovim_base::message_kind::MessageKind,
    );
    pub safe fn reovim_upcall_l2_mf_block_size(fd: i32) -> u64;
    pub safe fn reovim_upcall_l2_path_os_can_exe(name: &core::ffi::CStr, use_path: bool) -> bool;
    pub safe fn reovim_upcall_l2_path_os_dirname(
        buf: &mut [u8],
    ) -> Result<&core::ffi::CStr, &'static core::ffi::CStr>;
    pub safe fn reovim_upcall_l2_path_os_realpath(path: &core::ffi::CStr, buf: &mut [u8]) -> bool;
    pub safe fn reovim_upcall_l2_path_os_scandir(
        path: &core::ffi::CStr,
        each: EachName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l2_path_os_file_is_readable(name: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2_path_os_fileid(path: &core::ffi::CStr) -> Option<FileId>;
    pub safe fn reovim_upcall_l2_path_link_exists(name: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2_path_link_id(name: &core::ffi::CStr) -> Option<FileId>;
    pub safe fn reovim_upcall_l2_fs_os_file_mkdir(path: &core::ffi::CStr, mode: i32) -> i32;
    pub safe fn reovim_upcall_l3_os_remove(path: &core::ffi::CStr) -> i32;
    pub safe fn reovim_upcall_l3_os_isdir(path: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l3_os_path_exists(path: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2_undo_native_make_directory(directory: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2_undo_os_getperm(path: &core::ffi::CStr) -> i32;
    pub safe fn reovim_upcall_l2_undo_os_setperm(path: &core::ffi::CStr, perm: i32) -> bool;
    pub safe fn reovim_upcall_l2_undo_native_calendar(
        out: &mut [u8],
        stamp: i64,
        format: &core::ffi::CStr,
    ) -> usize;
    pub safe fn reovim_upcall_l2_undo_native_summary(
        kind: i32,
        count: i64,
        undo: bool,
        sequence: i32,
        stamp: &core::ffi::CStr,
    );
    pub safe fn reovim_upcall_l2_undo_native_resolve(
        name: &core::ffi::CStr,
    ) -> Option<std::ffi::CString>;
    pub safe fn reovim_upcall_l2_undo_native_file_group(
        original: &core::ffi::CStr,
        filename: &core::ffi::CStr,
        fd: i32,
        perm: i32,
    );
    pub safe fn reovim_upcall_l2_undo_native_file_acl(
        original: &core::ffi::CStr,
        filename: &core::ffi::CStr,
    );
    pub safe fn reovim_upcall_l2_undo_native_owner_matches(
        original: &core::ffi::CStr,
        filename: &core::ffi::CStr,
    ) -> bool;
    pub safe fn reovim_upcall_l2_undo_native_file_message(
        message: crate::undo::file::UndoFileMessage<'_>,
    );
}

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    /// `ga_init(gap, itemsize, growsize)` of `garray_retired.rs`.
    pub fn ga_init(gap: *mut GArray, itemsize: i32, growsize: i32);
    /// `ga_concat_len(gap, s, len)` of `garray_retired.rs`.
    pub fn ga_concat_len(gap: *mut GArray, s: *const u8, len: usize);
    /// `read_eintr` callback for `memfile`.
    /// `write_eintr` callback for `memfile`.
    /// `os_fsync` callback for `memfile`.
    pub safe fn reovim_upcall_l2_mf_os_fsync(fd: i32) -> i32;
    /// `os_remove` callback for `memfile`.
    /// `block_size` callback for `memfile`.
    /// `link_exists` callback for `memfile`.
    /// `cloexec` callback for `memfile`.
    /// `os_breakcheck` callback for `memfile`.
    /// `os_char_avail` callback for `memfile`.
    pub safe fn reovim_upcall_l5i_os_char_avail() -> bool;
    /// `FullName_save` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_full_name_save(fname: *const u8, force: bool) -> *mut u8;
    /// `ml_get_buf` callback for `memfile`.
    pub fn reovim_upcall_l2s_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    /// `ml_open_file` callback for `memfile`.
    pub safe fn reovim_upcall_l2s_storage_open_file(
        buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    );
    /// `diff::hunk::reovim_xdiff_out` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_xdiff_out(
        sa: i32,
        ca: i32,
        sb: i32,
        cb: i32,
        priv_: *mut c_void,
    ) -> i32;
    /// `memline::reovim_ml_get_length` callback for `diff_engine`.
    /// `options::reovim_default_fileformat` callback for `fileio_read_lines`.
    pub safe fn reovim_upcall_opt_reovim_default_fileformat() -> i32;
    /// `options::reovim_set_fileformat` callback for `fileio_read_lines`.
    pub safe fn reovim_upcall_opt_reovim_set_fileformat(format: i32, flags: i32);
    /// `storage::memline::reovim_ml_append_current` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2s_ml_append_current(
        lnum: i32,
        line: *mut u8,
        len: usize,
        newfile: i32,
    ) -> i32;
    /// Run one `mbyte.iconv` step and report whether `errno == EINVAL` (incomplete).
    pub fn reovim_upcall_l2_fileio_iconv_step(
        fd: *mut c_void,
        input: *mut *const u8,
        left: *mut usize,
        output: *mut *mut u8,
        room: *mut usize,
        incomplete: *mut bool,
    ) -> usize;
    /// `value::mbyte::reovim_utf_head_off` callback for `fileio_read_decode`.
    pub fn reovim_upcall_l3_utf_head_off(base: *const u8, p: *const u8) -> i32;
    /// Read current buffer line count and binary flag for `fileio_read_decode`.
    pub fn reovim_upcall_l2_fileio_decode_context(line_count: *mut i32, is_binary: *mut bool);
    pub fn reovim_upcall_l2_fs_uv_open(path: *const u8, flags: i32, mode: i32) -> i32;
    pub safe fn reovim_upcall_l2_fs_uv_close(fd: i32) -> i32;
    pub safe fn reovim_upcall_l2_fs_uv_from_sys_error(error: i32) -> i32;
    #[cfg(unix)]
    pub fn reovim_upcall_l2_fs_log_cloexec_err(
        level: i32,
        prefix: *const u8,
        prefix_len: usize,
        fd: i32,
        saved_errno: i32,
        line: u32,
    );
    #[cfg(windows)]
    pub safe fn reovim_upcall_l2_fs_replace_stdin_to_conin();
    // PR A4i (`memline` core)
    pub fn reovim_upcall_l2_ml_error(kind: i32, b: *mut c_void, arg: i64);
    pub safe fn reovim_upcall_l2_ml_open_buffer() -> i32;
    pub fn reovim_upcall_opt_reovim_get_fileformat(buf: *const c_void) -> i32;
    pub fn reovim_upcall_l3_utfc_ptr2len(text: *const u8) -> i32;
    // PR A4j (`fileio_encoding`, `fileio_patterns`, `fileio_read_stream`)
    pub fn reovim_upcall_l3_smsg_bytes(ptr: *const u8, len: usize);
    pub fn reovim_upcall_l2_fileio_enc_canon_props(name: *const u8) -> i32;
    pub fn reovim_upcall_l3_enc_canonize(name: *const u8) -> *mut u8;
    pub fn reovim_upcall_l2_fileio_my_iconv_open(to: *const u8, from: *const u8) -> *mut c_void;
    pub fn reovim_upcall_opt_reovim_get_fileformat_force(
        buf: *const c_void,
        eap: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_l2_fileio_iconv_close(cd: *mut c_void);
    pub fn reovim_upcall_l4e_t_chartab() -> *mut u8;
    pub safe fn reovim_upcall_l5i_os_breakcheck();
    pub fn reovim_upcall_l2_fileio_convert(name: *mut u8, enc: *mut u8, fd: *mut i32) -> *mut u8;
    pub fn reovim_upcall_l2_fileio_exarg_info(
        cmd: *mut c_void,
        bad_char: *mut i32,
        force_ff: *mut i32,
        force_enc_ptr: *mut *mut u8,
    );
    pub fn reovim_upcall_l3_vim_regcomp(pat: *mut u8, magic: i32) -> *mut c_void;
    pub fn reovim_upcall_l3_regex_free_program(prog: *mut c_void);
    // PR A4k (`paths` core 9 modules)
    pub fn reovim_upcall_l4e_e_eval_to_string(a: *mut c_void, b: bool, c: bool) -> *mut c_void;
    pub fn reovim_upcall_l4e_eval_filename(
        a: *mut u8,
        b: *const u8,
        c: *mut usize,
        d: *mut i32,
        e: *mut *const u8,
        f: *mut i32,
        g: bool,
    ) -> *mut u8;
    pub fn reovim_upcall_l4e_t_rem_backslash(a: *const u8) -> bool;
    pub fn reovim_upcall_l3_expand_env(src: *const u8, dst: *mut u8, dstlen: i32);
    pub fn reovim_upcall_l2_path_expand_env_save_opt(source: *mut u8, one: bool) -> *mut u8;
    pub fn reovim_upcall_l2_path_get_cmd_output(
        cmd: *mut u8,
        infile: *mut u8,
        flags: i32,
        len: *mut usize,
    ) -> *mut u8;

    pub safe fn reovim_upcall_l2_path_mb_isalpha(c: i32) -> bool;
    pub safe fn reovim_upcall_l3_mb_toupper(c: i32) -> i32;
    pub fn reovim_upcall_l2_path_mb_strcmp_ic(ic: bool, a: *const u8, b: *const u8) -> i32;
    pub fn reovim_upcall_l2_path_fix_case(name: *mut u8);
    pub fn reovim_upcall_l2_path_regexec_ic(
        prog: *mut *mut c_void,
        ic: bool,
        line: *mut u8,
    ) -> bool;
    // PR A4l (`paths/file_search` 5 submodules)
    pub safe fn reovim_upcall_l3_regex_mb_tolower(c: i32) -> i32;
    pub safe fn reovim_upcall_l2_fs_state_host_ptr() -> *const c_void;
    // PR A4m (`storage/undo` 11 files, 112 KB) — reuse existing Track C + L2 undo upcalls
    pub fn reovim_upcall_l3_spell_check_window(wp: *mut c_void) -> bool;
    pub safe fn reovim_upcall_l4e_expr_map_locked() -> bool;
    pub safe fn reovim_upcall_feat_cmp_text_locked() -> bool;
    pub safe fn reovim_upcall_feat_cmp_text_locked_msg();
    pub fn reovim_upcall_l4e_e_get_buf_arg(a: *mut c_void) -> *mut c_void;
    pub safe fn reovim_upcall_l5c_check_cursor(a: reovim_base::typed_refs::LiveWindow<'_>);
    pub safe fn reovim_upcall_l5c_check_cursor_col(a: reovim_base::typed_refs::LiveWindow<'_>);
    pub safe fn reovim_upcall_l5c_coladvance(
        a: reovim_base::typed_refs::LiveWindow<'_>,
        b: i32,
    ) -> i32;
    pub safe fn reovim_upcall_l5c_getviscol() -> i32;
    pub safe fn reovim_upcall_l5c_check_cursor_lnum(a: reovim_base::typed_refs::LiveWindow<'_>);
    pub fn reovim_upcall_l5c_check_pos(buf: *mut c_void, pos: *mut reovim_base::Position);
    pub safe fn reovim_upcall_l5e_m_adjust(l1: i32, l2: i32, amt: i32, amt_after: i32, ext: i32);
    pub safe fn reovim_upcall_l5i_buf_beep_flush();
    pub safe fn reovim_upcall_l5i_edit_beginline(flags: i32);
    pub safe fn reovim_upcall_l5i_os_fast_breakcheck();
    pub safe fn reovim_upcall_l6s_redraw_later(
        wp: reovim_base::typed_refs::LiveWindow<'_>,
        kind: i32,
    );
    pub fn reovim_upcall_l6s_redraw_winline(wp: *mut c_void, lnum: i32);
    pub fn reovim_upcall_l2s_buffer_empty(buf: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_buffer_type(buf: *mut c_void, kind: i32) -> bool;
    pub fn reovim_upcall_l2_undo_bt_dontwrite(buf: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_undo_update_tick(buf: *mut c_void);
    pub fn reovim_upcall_l2s_update_unload(buf: *mut c_void, reload: bool);
    pub fn reovim_upcall_l4d_em_splice_cols(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
        undo: i32,
    );
    pub fn reovim_upcall_l5i_st_virtual_active(wp: *mut c_void) -> bool;
    pub safe fn reovim_upcall_l5e_m_setpcmark();
    pub safe fn reovim_upcall_ev_ac_block_autocmds();
    pub safe fn reovim_upcall_ev_ac_unblock_autocmds();
    pub safe fn reovim_upcall_feat_fold_open_cursor();
    pub safe fn reovim_upcall_l2_undo_messaging() -> bool;
    pub safe fn reovim_upcall_l2_undo_msg_start();
    pub safe fn reovim_upcall_l2_undo_msg_end() -> bool;
    pub safe fn reovim_upcall_l3_out_msg_putchar(c: i32);
    pub safe fn reovim_upcall_l3_verbose_enter();
    pub safe fn reovim_upcall_l3_verbose_leave();
    pub fn reovim_upcall_l4d_em_apply_undo(undo_info: crate::undo::UndoObject, undo: bool);
    pub safe fn reovim_upcall_l2_undo_native_list_message(header: bool);
    // `storage/change` (107 KB) — reuse Track C + L2 change upcalls
    pub fn reovim_upcall_l3_check_linecomment(line: *const u8) -> i32;
    pub safe fn reovim_upcall_l3_linewhite(lnum: i32) -> bool;
    pub safe fn reovim_upcall_l3_showmatch(c: i32);
    pub safe fn reovim_upcall_l4d_diff_internal() -> i32;
    pub safe fn reovim_upcall_l4d_diff_update_line(lnum: i32);
    pub fn reovim_upcall_l4d_diff_lnum_win(lnum: i32, wp: *mut c_void) -> i32;
    pub fn reovim_upcall_l4e_t_ptr2cells(a: *const u8) -> i32;
    pub fn reovim_upcall_l4e_t_vim_strnsize(a: *const u8, b: i32) -> i32;
    pub safe fn reovim_upcall_l4e_t_getwhitecols_curline() -> isize;
    pub safe fn reovim_upcall_l5c_check_visual_pos();
    pub safe fn reovim_upcall_l5c_coladvance_force(a: i32) -> i32;
    pub fn reovim_upcall_l5c_getvcol(
        a: *mut c_void,
        b: *mut reovim_base::Position,
        c: *mut i32,
        d: *mut i32,
        e: *mut i32,
    );
    pub safe fn reovim_upcall_l5c_linetabsize_eol(
        a: reovim_base::typed_refs::LiveWindow<'_>,
        b: i32,
    ) -> i32;
    pub fn reovim_upcall_l5c_win_chartabsize(a: *mut c_void, b: *mut u8, c: i32) -> i32;
    pub safe fn reovim_upcall_l5c_invalidate_botline_win(
        a: reovim_base::typed_refs::LiveWindow<'_>,
    );
    pub safe fn reovim_upcall_l5c_changed_line_abv_curs_win(
        a: reovim_base::typed_refs::LiveWindow<'_>,
    );
    pub safe fn reovim_upcall_l5c_changed_cline_bef_curs(
        a: reovim_base::typed_refs::LiveWindow<'_>,
    );
    pub safe fn reovim_upcall_l5c_set_topline(a: reovim_base::typed_refs::LiveWindow<'_>, b: i32);
    pub safe fn reovim_upcall_l5c_approximate_botline_win(
        a: reovim_base::typed_refs::LiveWindow<'_>,
    );
    pub safe fn reovim_upcall_l5c_sms_marker_overlap(
        a: reovim_base::typed_refs::LiveWindow<'_>,
        b: i32,
    ) -> i32;
    pub safe fn reovim_upcall_l5e_m_col_adjust(a: i32, b: i32, c: i32, d: i32, e: i32);
    pub safe fn reovim_upcall_l5e_i_set_indent(a: i32, b: i32) -> bool;
    pub fn reovim_upcall_l5e_i_copy_indent(a: i32, b: *mut u8) -> bool;
    pub fn reovim_upcall_l5e_i_get_sw_value(a: *mut c_void) -> i32;
    pub fn reovim_upcall_l5e_i_fixthisline(a: unsafe extern "C" fn() -> i32);
    pub safe fn reovim_upcall_l5e_i_may_do_si() -> bool;
    pub safe fn reovim_upcall_l5e_i_use_indentexpr_for_lisp() -> bool;
    pub fn reovim_upcall_l5e_i_size_ts(a: *const u8, b: i64, c: *mut i32) -> i32;
    pub safe fn reovim_upcall_l5e_i_native_edit_findmatch(a: i32) -> *mut reovim_base::Position;
    pub fn reovim_upcall_l5e_ci_cin_is_cinword(a: *const u8) -> bool;
    pub safe fn reovim_upcall_l5e_ci_do_c_expr_indent();
    pub safe fn reovim_upcall_l5e_ci_in_cinkeys(a: i32, b: i32, c: bool) -> bool;
    pub safe fn reovim_upcall_l5e_tf_comp_textwidth(a: bool) -> i32;
    pub safe fn reovim_upcall_l5e_tf_has_format_option(a: i32) -> bool;
    pub safe fn reovim_upcall_l5i_compl_active() -> bool;
    pub fn reovim_upcall_l5i_edit_prompt_text() -> *mut u8;
    pub fn reovim_upcall_l5i_edit_replace_push(a: *mut u8, b: usize);
    pub safe fn reovim_upcall_l5i_edit_replace_push_nul();
    pub safe fn reovim_upcall_l6s_set_must_redraw(kind: i32);
    pub fn reovim_upcall_l6s_redraw_buf_status_later(buffer: *mut c_void);
    pub safe fn reovim_upcall_l6s_showmode() -> i32;
    pub fn reovim_upcall_opt_lc_reovim_get_ve_flags(wp: *mut c_void) -> u32;
    pub fn reovim_upcall_l2s_storage_set_flags(buf: *mut c_void);
    pub fn reovim_upcall_l2_chg_buffer_increment_tick(buf: *mut c_void);
    pub fn reovim_upcall_l2_chg_update_changes(
        buf: *mut c_void,
        lnum: i32,
        added: i64,
        removed: i64,
    );
    pub fn reovim_upcall_l2_chg_window_redraw_line(buf: *mut c_void, lnum: i32);
    pub fn reovim_upcall_l4d_em_adjust(
        buf: *mut c_void,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
        undo: i32,
    );
    pub fn reovim_upcall_l4d_em_splice(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_row: i32,
        old_col: i32,
        old_byte: isize,
        new_row: i32,
        new_col: i32,
        new_byte: isize,
        undo: i32,
    );
    pub fn reovim_upcall_feat_fold_update(wp: *mut c_void, top: i32, bot: i32);
    pub safe fn reovim_upcall_feat_fold_has_any_folding(
        wp: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> bool;
    pub fn reovim_upcall_feat_fold_has_folding_win(
        wp: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
        cache: bool,
        info: *mut c_void,
    ) -> bool;
    pub safe fn reovim_upcall_l2_chg_msg_clr_eos();
    pub safe fn reovim_upcall_l2_chg_msg_delay(ms: u64, ignore_input: bool);
    pub safe fn reovim_upcall_l2_chg_wait_return(redraw: i32);
    pub fn reovim_upcall_ev_ac_apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    pub safe fn reovim_upcall_l2_chg_readonly_warning();
    pub safe fn reovim_upcall_l6u_active() -> usize;
    pub safe fn reovim_upcall_l6u_has(ext: i32) -> bool;
    pub safe fn reovim_upcall_l2_chg_open_lisp_indent();
    pub safe fn reovim_upcall_l2_chg_mb_adjust_cursor();
    pub fn reovim_upcall_l2_chg_mb_prevptr(base: *mut u8, p: *mut u8) -> *mut u8;
}

/// Returns whether Arabic shaping is active (`'arabicshape'` set and `'termbidi'` unset).
pub fn arabic_shaping() -> bool {
    reovim_base::live_state::arabic_shaping()
}

// The lists are lent here, so the Rust ABI is used.
unsafe extern "Rust" {
    /// What the shell expands `patterns` to.
    pub safe fn reovim_upcall_l2_path_os_expand_wildcards(
        patterns: &[&core::ffi::CStr],
        flags: i32,
    ) -> Option<reovim_base::found_names::FoundNames>;
    /// Adds the files that `file` matches in each directory of `path`.
    pub safe fn reovim_upcall_l4e_globpath(
        path: &[u8],
        file: &[u8],
        found: &mut reovim_base::found_names::FoundNames,
        options: i32,
        directories: bool,
    );
}
