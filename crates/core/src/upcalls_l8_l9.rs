//! Link-time downcalls to `L8 reovim-runtime` (`R1b`).
//!
//! All 7 symbols here are cold lifecycle/unload boundaries resolved at
//! link time with zero runtime hook tables and compile-time signature verification
//! in `crate::upcall_checks_l8_l9`.

#![allow(dead_code, improper_ctypes)]

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // L8 reovim-runtime
    pub safe fn reovim_upcall_l8_shada_check_marks_read();
    pub fn reovim_upcall_l8_shada_read_everything(
        path: *const u8,
        force: bool,
        missing_ok: bool,
    ) -> i32;
    pub safe fn reovim_upcall_l8_shada_encode_buflist() -> crate::script::api_object::ApiString;
    pub safe fn reovim_upcall_l8_shada_encode_gvars() -> crate::script::api_object::ApiString;
    pub safe fn reovim_upcall_l8_shada_encode_jumps() -> crate::script::api_object::ApiString;
    pub safe fn reovim_upcall_l8_shada_encode_regs() -> crate::script::api_object::ApiString;
    pub fn reovim_upcall_l8_shada_read_string(
        data: crate::script::api_object::ApiString,
        flags: i32,
    );
}
