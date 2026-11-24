//! Pure-Rust build-time code generators for Neovim tables (`gen_char_blob.lua`,
//! `gen_ex_cmds.lua`, `gen_options.lua`).

pub mod ex_cmds;
pub mod lua_modules;
pub mod lua_value;
pub mod options;
