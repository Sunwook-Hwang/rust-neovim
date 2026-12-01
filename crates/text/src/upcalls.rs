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
    pub fn reovim_upcall_l3_spell_casefold(
        w: *const c_void,
        p: *const u8,
        n: i32,
        b: *mut u8,
        z: i32,
    ) -> i32;
    pub fn reovim_upcall_l3_spell_caps(w: *const u8, e: *const u8) -> i32;
    pub fn reovim_upcall_l3_spell_dictionary_open() -> *mut c_void;
}
