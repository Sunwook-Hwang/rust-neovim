//! Link-time downcalls from L2 `reovim-storage` to higher layers (`R1b`).
//!
//! Every symbol here is either already exported with `#[unsafe(no_mangle)]` or defined as a
//! `reovim_upcall_l2_*` target in `reovim-core`, so linking resolves a direct call with zero
//! `nm -gU` diff. Exact signatures are verified at compile time in `reovim-core`'s
//! `upcall_checks.rs`.

use core::ffi::c_void;
use reovim_base::array_host::GArray;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    /// `ga_init(gap, itemsize, growsize)` of `garray_retired.rs`.
    pub fn ga_init(gap: *mut GArray, itemsize: i32, growsize: i32);
    /// `ga_concat_len(gap, s, len)` of `garray_retired.rs`.
    pub fn ga_concat_len(gap: *mut GArray, s: *const u8, len: usize);
    /// `read_eintr` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_read_eintr(fd: i32, buf: *mut c_void, size: usize) -> isize;
    /// `write_eintr` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_write_eintr(fd: i32, buf: *mut c_void, size: usize) -> isize;
    /// `os_fsync` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_fsync(fd: i32) -> i32;
    /// `os_remove` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_remove(path: *const u8) -> i32;
    /// `block_size` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_block_size(fd: i32) -> u64;
    /// `link_exists` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_link_exists(name: *const u8) -> bool;
    /// `cloexec` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_cloexec(fd: i32);
    /// `os_breakcheck` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_breakcheck();
    /// `os_char_avail` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_char_avail() -> bool;
    /// `FullName_save` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_full_name_save(fname: *const u8, force: bool) -> *mut u8;
    /// `ml_get_buf` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    /// `ml_open_file` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_ml_open_file(buf: *mut c_void);
    /// `error` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_error(kind: i32);
    /// `diff::compare::cluster` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_cluster(p: *const u8) -> i32;
    /// `diff::compare::fold` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_fold(code: i32) -> i32;
    /// `diff::hunk::reovim_xdiff_out` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_xdiff_out(
        sa: i32,
        ca: i32,
        sb: i32,
        cb: i32,
        priv_: *mut c_void,
    ) -> i32;
    /// Read `memline::Lines.{count, flags}` for `diff_engine`.
    pub fn reovim_upcall_l2_diff_ml_lines_info(
        buffer: *mut c_void,
        count: *mut i32,
        flags: *mut i32,
    );
    /// `memline::reovim_ml_get_length` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_ml_get_length(buffer: *mut c_void, lnum: i32) -> i32;
    /// `options::reovim_default_fileformat` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2_fileio_default_fileformat(read_host: *const c_void) -> i32;
    /// `options::reovim_set_fileformat` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2_fileio_set_fileformat(
        format: i32,
        flags: i32,
        read_host: *const c_void,
    );
    /// `storage::memline::reovim_ml_append_current` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2_fileio_ml_append_current(
        lnum: i32,
        line: *mut u8,
        len: i32,
        newfile: i32,
        read_host: *const c_void,
    ) -> i32;
    /// Run one `mbyte.iconv` step and report whether `errno == EINVAL` (incomplete).
    pub fn reovim_upcall_l2_fileio_iconv_step(
        read_host: *const c_void,
        fd: *mut c_void,
        input: *mut *const u8,
        left: *mut usize,
        output: *mut *mut u8,
        room: *mut usize,
        incomplete: *mut bool,
    ) -> usize;
    /// `value::mbyte::reovim_utf_head_off` callback for `fileio_read_decode`.
    pub fn reovim_upcall_l2_fileio_utf_head_off(
        read_host: *const c_void,
        base: *const u8,
        p: *const u8,
    ) -> i32;
    /// Read current buffer line count and binary flag for `fileio_read_decode`.
    pub fn reovim_upcall_l2_fileio_decode_context(
        read_host: *const c_void,
        line_count: *mut i32,
        is_binary: *mut bool,
    );
    pub fn reovim_upcall_l2_fs_os_file_mkdir(path: *mut u8, mode: i32) -> i32;
    pub fn reovim_upcall_l2_fs_stdin_fd() -> i32;
    pub fn reovim_upcall_l2_fs_uv_open(path: *const u8, flags: i32, mode: i32) -> i32;
    pub fn reovim_upcall_l2_fs_uv_close(fd: i32) -> i32;
    pub fn reovim_upcall_l2_fs_uv_from_sys_error(error: i32) -> i32;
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
    pub fn reovim_upcall_l2_fs_replace_stdin_to_conin();
    // PR A4i (`memline` core)
    pub fn reovim_upcall_l2_ml_curbuf_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l2_ml_inhibit_ptr() -> *const i32;
    pub fn reovim_upcall_l2_ml_error(kind: i32, b: *mut c_void, arg: i64);
    pub fn reovim_upcall_l2_ml_open_buffer() -> i32;
    pub fn reovim_upcall_l2_ml_get_fileformat(buf: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_ml_utf_head_off(base: *const u8, p: *const u8) -> i32;
    pub fn reovim_upcall_l2_ml_utfc_ptr2len(text: *const u8) -> i32;
    // PR A4j (`fileio_encoding`, `fileio_patterns`, `fileio_read_stream`)
    pub fn reovim_upcall_l2_fileio_p_enc() -> *mut u8;
    pub fn reovim_upcall_l2_fileio_p_ccv() -> *mut u8;
    pub fn reovim_upcall_l2_fileio_p_fencs() -> *mut u8;
    pub fn reovim_upcall_l2_fileio_p_ffs() -> *mut u8;
    pub fn reovim_upcall_l2_fileio_got_int_ptr() -> *mut bool;
    pub fn reovim_upcall_l2_fileio_enc_canon_props(name: *const u8) -> i32;
    pub fn reovim_upcall_l2_fileio_enc_canonize(name: *const u8) -> *mut u8;
    pub fn reovim_upcall_l2_fileio_my_iconv_open(to: *const u8, from: *const u8) -> *mut c_void;
    pub fn reovim_upcall_l2_fileio_get_fileformat_force(buf: *mut c_void, eap: *mut c_void) -> i32;
    pub fn reovim_upcall_l2_fileio_set_ff(t: i32, flags: i32);
    pub fn reovim_upcall_l2_fileio_os_remove(name: *const u8) -> i32;
    pub fn reovim_upcall_l2_fileio_has_undofile(name: *const u8) -> bool;
    pub fn reovim_upcall_l2_fileio_emsg(msg: *const u8);
    pub fn reovim_upcall_l2_fileio_iconv_close(cd: *mut c_void);
    pub fn reovim_upcall_l2_fileio_read_host_ptr() -> *const c_void;
    pub fn reovim_upcall_l4e_t_chartab() -> *mut u8;
    pub fn reovim_upcall_l5i_os_breakcheck();
    pub fn reovim_upcall_l2_fileio_convert(name: *mut u8, enc: *mut u8, fd: *mut i32) -> *mut u8;
    pub fn reovim_upcall_l2_fileio_exarg_info(
        cmd: *mut c_void,
        bad_char: *mut i32,
        force_ff: *mut i32,
        force_enc_ptr: *mut *mut u8,
    );
    pub fn reovim_upcall_l2_pat_tail(p: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l2_pat_copy_option_part(
        option: *mut *mut u8,
        buf: *mut u8,
        maxlen: usize,
        sep_chars: *mut u8,
    ) -> usize;
    pub fn reovim_upcall_l2_pat_regcomp(pat: *mut u8, magic: i32) -> *mut c_void;
    pub fn reovim_upcall_l2_pat_regexec_file(prog: *mut c_void, line: *mut u8) -> bool;
    pub fn reovim_upcall_l2_pat_regfree(prog: *mut c_void);
    // PR A4k (`paths` core 9 modules)
    pub fn reovim_upcall_l4e_globpath(
        a: *mut u8,
        b: *mut u8,
        c: *mut reovim_base::array_host::GArray,
        d: i32,
        e: bool,
    );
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
    pub fn reovim_upcall_l4e_t_concat_str(a: *const u8, b: *const u8) -> *mut u8;
    pub fn reovim_upcall_l4e_t_rem_backslash(a: *const u8) -> bool;
    pub fn reovim_upcall_l2_path_os_can_exe(
        name: *const u8,
        path: *mut *mut u8,
        force: bool,
    ) -> bool;
    pub fn reovim_upcall_l2_path_os_dirname(buf: *mut u8, len: usize) -> i32;
    pub fn reovim_upcall_l2_path_os_realpath(name: *const u8, buf: *mut u8, len: usize) -> *mut u8;
    pub fn reovim_upcall_l2_path_os_isdir(name: *const u8) -> bool;
    pub fn reovim_upcall_l2_path_os_path_exists(name: *const u8) -> bool;
    pub fn reovim_upcall_l2_path_os_file_is_readable(name: *const u8) -> bool;
    pub fn reovim_upcall_l2_path_os_fileid(path: *const u8, id: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_path_os_scandir(dir: *mut c_void, path: *const u8) -> bool;
    pub fn reovim_upcall_l2_path_os_scandir_next(dir: *mut c_void) -> *const u8;
    pub fn reovim_upcall_l2_path_os_closedir(dir: *mut c_void);
    pub fn reovim_upcall_l2_path_link_exists(name: *const u8) -> bool;
    pub fn reovim_upcall_l2_path_link_id(name: *const u8, id: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_path_expand_env(src: *mut u8, dst: *mut u8, dstlen: i32) -> usize;
    pub fn reovim_upcall_l2_path_expand_env_save_opt(source: *mut u8, one: bool) -> *mut u8;
    pub fn reovim_upcall_l2_path_get_cmd_output(
        cmd: *mut u8,
        infile: *mut u8,
        flags: i32,
        len: *mut usize,
    ) -> *mut u8;
    pub fn reovim_upcall_l2_path_os_expand_wildcards(
        num_pat: i32,
        pat: *mut *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
    pub fn reovim_upcall_l2_path_option_var(opt_idx: i32) -> *const c_void;
    pub fn reovim_upcall_l2_path_mb_isalpha(c: i32) -> bool;
    pub fn reovim_upcall_l2_path_mb_toupper(c: i32) -> i32;
    pub fn reovim_upcall_l2_path_mb_strcmp_ic(ic: bool, a: *const u8, b: *const u8) -> i32;
    pub fn reovim_upcall_l2_path_arabic_shaping() -> bool;
    pub fn reovim_upcall_l2_path_emsg_off_ptr() -> *mut i32;
    pub fn reovim_upcall_l2_path_emsg_silent_ptr() -> *mut i32;
    pub fn reovim_upcall_l2_path_fix_case(name: *mut u8);
    pub fn reovim_upcall_l2_path_regexec_ic(prog: *mut c_void, ic: bool, line: *mut u8) -> bool;
    // PR A4l (`paths/file_search` 5 submodules)
    pub fn reovim_upcall_l4e_t_getdigits_int32(a: *mut *mut u8, b: bool, c: i32) -> i32;
    pub fn reovim_upcall_l4e_t_getdigits_long(
        a: *mut *mut u8,
        b: bool,
        c: core::ffi::c_long,
    ) -> core::ffi::c_long;
    pub fn reovim_upcall_l2_path_mb_tolower(c: i32) -> i32;
    pub fn reovim_upcall_l2_fs_p_cpo() -> *mut u8;
    pub fn reovim_upcall_l2_fs_init_error(invalid_depth: bool);
    pub fn reovim_upcall_l2_fs_state_host_ptr() -> *const c_void;
    // PR A4m (`storage/undo` 11 files, 112 KB) — reuse existing Track C + L2 undo upcalls
    pub fn reovim_upcall_l3_spell_check_window(wp: *mut c_void) -> bool;
    pub fn reovim_upcall_l4e_expr_map_locked() -> bool;
    pub fn reovim_upcall_l4e_text_locked() -> bool;
    pub fn reovim_upcall_l4e_text_locked_msg();
    pub fn reovim_upcall_l4e_e_get_buf_arg(a: *mut c_void) -> *mut c_void;
    pub fn reovim_upcall_l5c_check_cursor(wp: *mut c_void);
    pub fn reovim_upcall_l5c_check_cursor_col(wp: *mut c_void);
    pub fn reovim_upcall_l5c_coladvance(wp: *mut c_void, wcol: i32) -> i32;
    pub fn reovim_upcall_l5c_getviscol() -> i32;
    pub fn reovim_upcall_l5c_check_cursor_lnum(wp: *mut c_void);
    pub fn reovim_upcall_l5c_check_pos(buf: *mut c_void, pos: *mut reovim_base::Position);
    pub fn reovim_upcall_l5e_m_adjust(l1: i32, l2: i32, amt: i32, amt_after: i32, ext: i32);
    pub fn reovim_upcall_l5i_buf_beep_flush();
    pub fn reovim_upcall_l5i_edit_beginline(flags: i32);
    pub fn reovim_upcall_l5i_os_fast_breakcheck();
    pub fn reovim_upcall_l6s_redraw_later(wp: *mut c_void, kind: i32);
    pub fn reovim_upcall_l6s_redraw_winline(wp: *mut c_void, lnum: i32);
    pub fn reovim_upcall_l2_undo_global_ptr(which: i32) -> *mut c_void;
    pub fn reovim_upcall_l2_undo_curwin_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l2_undo_firstwin_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l2_undo_firstbuf_ptr() -> *mut *mut c_void;
    pub fn reovim_upcall_l2_undo_buffer_empty(buf: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_undo_buffer_type(buf: *mut c_void, kind: i32) -> bool;
    pub fn reovim_upcall_l2_undo_bt_dontwrite(buf: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_undo_change_format_differs(buf: *mut c_void, check_empty: bool)
    -> bool;
    pub fn reovim_upcall_l2_undo_change_unchanged(buf: *mut c_void, ff: bool, empty: bool);
    pub fn reovim_upcall_l2_undo_change_bytes(lnum: i32, col: i32);
    pub fn reovim_upcall_l2_undo_change_lines(
        buf: *mut c_void,
        l1: i32,
        col: i32,
        l2: i32,
        xtra: i32,
        ext: bool,
    );
    pub fn reovim_upcall_l2_undo_change_warning(buf: *mut c_void, col: i32);
    pub fn reovim_upcall_l2_undo_changed(buf: *mut c_void);
    pub fn reovim_upcall_l2_undo_update_tick(buf: *mut c_void);
    pub fn reovim_upcall_l2_undo_update_unload(buf: *mut c_void, reload: bool);
    pub fn reovim_upcall_l2_undo_extmark_splice_cols(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
        undo: i32,
    );
    pub fn reovim_upcall_l2_undo_virtual_active(wp: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_undo_setpcmark();
    pub fn reovim_upcall_l2_undo_concat_fnames(f1: *const u8, f2: *const u8, sep: bool) -> *mut u8;
    pub fn reovim_upcall_l2_undo_vim_ispathsep(c: i32) -> bool;
    pub fn reovim_upcall_l2_undo_block_autocmds();
    pub fn reovim_upcall_l2_undo_unblock_autocmds();
    pub fn reovim_upcall_l2_undo_fold_open_cursor();
    pub fn reovim_upcall_l2_undo_os_getperm(name: *const u8) -> i32;
    pub fn reovim_upcall_l2_undo_os_setperm(name: *const u8, perm: i32) -> i32;
    pub fn reovim_upcall_l2_undo_os_fsync(fd: i32) -> i32;
    pub fn reovim_upcall_l2_undo_os_time() -> u64;
    pub fn reovim_upcall_l2_undo_os_localtime_r(t: *const i64, tm: *mut c_void) -> *mut c_void;
    pub fn reovim_upcall_l2_undo_messaging() -> bool;
    pub fn reovim_upcall_l2_undo_msg_start();
    pub fn reovim_upcall_l2_undo_msg_end() -> bool;
    pub fn reovim_upcall_l2_undo_msg_ext_set_kind(kind: *const u8);
    pub fn reovim_upcall_l2_undo_msg_putchar(c: i32);
    pub fn reovim_upcall_l2_undo_msg_puts(text: *const u8);
    pub fn reovim_upcall_l2_undo_verbose_enter();
    pub fn reovim_upcall_l2_undo_verbose_leave();
    pub fn reovim_upcall_l2_undo_native_error(id: i32);
    pub fn reovim_upcall_l2_undo_native_corruption(tag: *const u8, name: *const u8);
    pub fn reovim_upcall_l2_undo_native_replay_message(kind: i32);
    pub fn reovim_upcall_l2_undo_native_extmark(object: *const c_void, undo: bool);
    pub fn reovim_upcall_l2_undo_native_apply_error();
    pub fn reovim_upcall_l2_undo_native_time_error(step: i32, internal: bool);
    pub fn reovim_upcall_l2_undo_native_calendar(
        out: *mut u8,
        capacity: usize,
        stamp: i64,
        format: *const u8,
    ) -> usize;
    pub fn reovim_upcall_l2_undo_native_seconds(out: *mut u8, capacity: usize, seconds: i64);
    pub fn reovim_upcall_l2_undo_native_summary(
        kind: i32,
        count: i64,
        undo: bool,
        sequence: i32,
        stamp: *const u8,
    );
    pub fn reovim_upcall_l2_undo_native_leaf_prefix(
        out: *mut u8,
        capacity: usize,
        sequence: i32,
        changes: i32,
    );
    pub fn reovim_upcall_l2_undo_native_leaf_saved(out: *mut u8, capacity: usize, saved: i32);
    pub fn reovim_upcall_l2_undo_native_list_message(header: bool);
    pub fn reovim_upcall_l2_undo_native_make_directory(directory: *const u8) -> bool;
    pub fn reovim_upcall_l2_undo_native_metadata_string(value: *mut c_void) -> *const u8;
    pub fn reovim_upcall_l2_undo_native_resolve(name: *const u8, out: *mut u8) -> i32;
    pub fn reovim_upcall_l2_undo_native_descriptor_read(
        fd: i32,
        out: *mut u8,
        length: usize,
    ) -> isize;
    pub fn reovim_upcall_l2_undo_native_file_group(
        original: *const u8,
        filename: *const u8,
        fd: i32,
        perm: i32,
    );
    pub fn reovim_upcall_l2_undo_native_file_acl(original: *const u8, filename: *const u8);
    pub fn reovim_upcall_l2_undo_native_owner_matches(
        original: *const u8,
        filename: *const u8,
    ) -> bool;
    pub fn reovim_upcall_l2_undo_native_file_message(
        kind: i32,
        name: *const u8,
        tag: *const u8,
        count: i64,
        heads: i64,
    );
    // `storage/change` (107 KB) — reuse Track C + L2 change upcalls
    pub fn reovim_upcall_l3_check_linecomment(line: *const u8) -> i32;
    pub fn reovim_upcall_l3_linewhite(lnum: i32) -> bool;
    pub fn reovim_upcall_l3_showmatch(c: i32);
    pub fn reovim_upcall_l4d_diff_internal() -> i32;
    pub fn reovim_upcall_l4d_diff_update_line(lnum: i32);
    pub fn reovim_upcall_l4d_diff_lnum_win(lnum: i32, wp: *mut c_void) -> i32;
    pub fn reovim_upcall_l4e_t_getdigits_int(a: *mut *mut u8, b: bool, c: i32) -> i32;
    pub fn reovim_upcall_l4e_t_ptr2cells(a: *const u8) -> i32;
    pub fn reovim_upcall_l4e_t_vim_strnsize(a: *const u8, b: i32) -> i32;
    pub fn reovim_upcall_l4e_t_getwhitecols_curline() -> isize;
    pub fn reovim_upcall_l5c_check_visual_pos();
    pub fn reovim_upcall_l5c_coladvance_force(a: i32) -> i32;
    pub fn reovim_upcall_l5c_getvcol(
        a: *mut c_void,
        b: *mut reovim_base::Position,
        c: *mut i32,
        d: *mut i32,
        e: *mut i32,
    );
    pub fn reovim_upcall_l5c_linetabsize_eol(a: *mut c_void, b: i32) -> i32;
    pub fn reovim_upcall_l5c_win_chartabsize(a: *mut c_void, b: *mut u8, c: i32) -> i32;
    pub fn reovim_upcall_l5c_invalidate_botline_win(a: *mut c_void);
    pub fn reovim_upcall_l5c_changed_line_abv_curs_win(a: *mut c_void);
    pub fn reovim_upcall_l5c_changed_cline_bef_curs(a: *mut c_void);
    pub fn reovim_upcall_l5c_set_topline(a: *mut c_void, b: i32);
    pub fn reovim_upcall_l5c_approximate_botline_win(a: *mut c_void);
    pub fn reovim_upcall_l5c_sms_marker_overlap(a: *mut c_void, b: i32) -> i32;
    pub fn reovim_upcall_l5e_m_col_adjust(a: i32, b: i32, c: i32, d: i32, e: i32);
    pub fn reovim_upcall_l5e_i_set_indent(a: i32, b: i32) -> bool;
    pub fn reovim_upcall_l5e_i_copy_indent(a: i32, b: *mut u8) -> bool;
    pub fn reovim_upcall_l5e_i_get_sw_value(a: *mut c_void) -> i32;
    pub fn reovim_upcall_l5e_i_fixthisline(a: unsafe extern "C" fn() -> i32);
    pub fn reovim_upcall_l5e_i_may_do_si() -> bool;
    pub fn reovim_upcall_l5e_i_use_indentexpr_for_lisp() -> bool;
    pub fn reovim_upcall_l5e_i_size_ts(a: *const u8, b: i64, c: *mut i32) -> i32;
    pub fn reovim_upcall_l5e_i_native_edit_findmatch(a: i32) -> *mut reovim_base::Position;
    pub fn reovim_upcall_l5e_ci_cin_is_cinword(a: *const u8) -> bool;
    pub fn reovim_upcall_l5e_ci_do_c_expr_indent();
    pub fn reovim_upcall_l5e_ci_in_cinkeys(a: i32, b: i32, c: bool) -> bool;
    pub fn reovim_upcall_l5e_tf_comp_textwidth(a: bool) -> i32;
    pub fn reovim_upcall_l5e_tf_has_format_option(a: i32) -> bool;
    pub fn reovim_upcall_l5i_compl_active() -> bool;
    pub fn reovim_upcall_l5i_edit_prompt_text() -> *mut u8;
    pub fn reovim_upcall_l5i_edit_replace_push(a: *mut u8, b: usize);
    pub fn reovim_upcall_l5i_edit_replace_push_nul();
    pub fn reovim_upcall_l6s_set_must_redraw(kind: i32);
    pub fn reovim_upcall_l6s_redraw_buf_status_later(buffer: *mut c_void);
    pub fn reovim_upcall_l6s_showmode() -> i32;
    pub fn reovim_upcall_l2_chg_global_ptr(which: i32) -> *mut c_void;
    pub fn reovim_upcall_l2_chg_get_ve_flags(wp: *mut c_void) -> u32;
    pub fn reovim_upcall_l2_chg_storage_set_flags(buf: *mut c_void);
    pub fn reovim_upcall_l2_chg_storage_open_file(buf: *mut c_void);
    pub fn reovim_upcall_l2_chg_buffer_increment_tick(buf: *mut c_void);
    pub fn reovim_upcall_l2_chg_update_changes(
        buf: *mut c_void,
        lnum: i32,
        added: i64,
        removed: i64,
    );
    pub fn reovim_upcall_l2_chg_window_redraw_line(buf: *mut c_void, lnum: i32);
    pub fn reovim_upcall_l2_chg_extmark_adjust(
        buf: *mut c_void,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
        undo: i32,
    );
    pub fn reovim_upcall_l2_chg_extmark_splice(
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
    pub fn reovim_upcall_l2_chg_find_wl_entry(wp: *mut c_void, lnum: i32) -> i32;
    pub fn reovim_upcall_l2_chg_fold_update(wp: *mut c_void, top: i32, bot: i32);
    pub fn reovim_upcall_l2_chg_has_folding(wp: *mut c_void) -> bool;
    pub fn reovim_upcall_l2_chg_fold(
        wp: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
    ) -> bool;
    pub fn reovim_upcall_l2_chg_msg_clr_eos();
    pub fn reovim_upcall_l2_chg_msg_delay(ms: u64, ignore_input: bool);
    pub fn reovim_upcall_l2_chg_wait_return(redraw: i32);
    pub fn reovim_upcall_l2_chg_invalid_count(count: i32);
    pub fn reovim_upcall_l2_chg_readonly_event(buf: *mut c_void);
    pub fn reovim_upcall_l2_chg_readonly_warning();
    pub fn reovim_upcall_l2_chg_ui_active() -> bool;
    pub fn reovim_upcall_l2_chg_ui_ext_messages() -> bool;
    pub fn reovim_upcall_l2_chg_open_lisp_indent();
    pub fn reovim_upcall_l2_chg_mb_adjust_cursor();
    pub fn reovim_upcall_l2_chg_mb_prevptr(base: *mut u8, p: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l2_chg_utf_composinglike(
        p1: *const u8,
        p2: *const u8,
        state: *mut i32,
    ) -> bool;
    pub fn reovim_upcall_l2_chg_utf_head_off(base: *const u8, p: *const u8) -> i32;
    pub fn reovim_upcall_l2_chg_utf_iscomposing_first(c: i32) -> bool;
    pub fn reovim_upcall_l2_chg_utfc_ptr2len(p: *const u8) -> i32;
}
