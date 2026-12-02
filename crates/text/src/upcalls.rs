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
    pub fn reovim_upcall_l3_spell_language_parse_direct(w: *mut c_void);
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
}
