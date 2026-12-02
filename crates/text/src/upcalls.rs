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
    pub fn reovim_upcall_l3_spell_dictionary_open() -> *mut c_void;
    pub fn reovim_upcall_l3_curbuf_ptr() -> *mut *mut c_void;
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
    pub fn reovim_upcall_l3_semsg_str(fmt: *const u8, arg: *const u8);
    pub fn reovim_upcall_l3_spell_dictionary_count_word(
        p: *mut crate::spell_models::Slang,
        w: *mut u8,
        n: i32,
        c: u8,
    );
    pub fn reovim_upcall_l3_spell_dictionary_compound_pattern(
        p: *mut u8,
        n: i32,
        a: *mut reovim_base::garray::GArray,
    ) -> bool;
    pub fn reovim_upcall_l3_spell_dictionary_compound(
        p: *mut crate::spell_models::Slang,
        w: *const u8,
        f: *const u8,
    ) -> bool;
    pub fn reovim_upcall_l3_spell_dictionary_compound_rule(
        p: *mut crate::spell_models::Slang,
        f: *const u8,
    ) -> bool;
    pub fn reovim_upcall_l3_spell_dictionary_prefix(
        n: i32,
        i: i32,
        f: i32,
        w: *mut u8,
        p: *mut crate::spell_models::Slang,
        r: bool,
    ) -> i32;
    pub fn reovim_upcall_l3_regex_exec_cap(
        prog: *mut *mut crate::regex_types::Prog,
        input: *mut u8,
        cap: *mut i32,
    );
}
