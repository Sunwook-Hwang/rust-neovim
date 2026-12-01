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
}
