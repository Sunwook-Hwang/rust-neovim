//! Production callback defaults enter Rust owners without a C parent relay.
//! Custom Host callbacks and the public Native spell ABI remain available.
use super::{characters, dictionary, language};
use core::ffi::c_void;

pub extern "C-unwind" fn reovim_spell_option_direct() -> *const u8 {
    language::reovim_spell_language_option()
}
pub extern "C-unwind" fn reovim_spell_reload_direct() {
    dictionary::reovim_spell_dictionary_reload();
}
pub extern "C-unwind" fn reovim_spell_window_direct(w: *mut c_void) -> bool {
    characters::reovim_spell_check_window(w)
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_spell_table_init_direct() {
    characters::reovim_spell_table_init();
}
