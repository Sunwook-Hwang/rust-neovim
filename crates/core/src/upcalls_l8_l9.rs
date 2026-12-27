//! Link-time downcalls to `L8 reovim-runtime` (`R1b`).
//!
//! All 7 symbols here are cold lifecycle/unload boundaries resolved at
//! link time with zero runtime hook tables and compile-time signature verification
//! in `crate::upcall_checks_l8_l9`.

#![allow(dead_code, improper_ctypes)]

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "Rust" {
    // What a context keeps of the editor, in the bytes of a ShaDa file.
    pub safe fn reovim_upcall_l8_shada_encode_buflist() -> Vec<u8>;
    pub safe fn reovim_upcall_l8_shada_encode_gvars() -> Vec<u8>;
    pub safe fn reovim_upcall_l8_shada_encode_jumps() -> Vec<u8>;
    pub safe fn reovim_upcall_l8_shada_encode_regs() -> Vec<u8>;
    /// Reads the file `path`, or the one of 'shadafile' and 'shada' without a name.
    pub safe fn reovim_upcall_l8_shada_read_everything(
        path: Option<&core::ffi::CStr>,
        force: bool,
        missing_ok: bool,
    ) -> i32;
    pub safe fn reovim_upcall_l8_shada_read_string(data: &[u8], flags: i32);
}
unsafe extern "C-unwind" {
    // L8 reovim-runtime
    pub safe fn reovim_upcall_l8_shada_check_marks_read();
}
