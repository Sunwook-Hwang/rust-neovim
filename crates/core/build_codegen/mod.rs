//! Pure-Rust build-time code generators for Neovim tables (`gen_char_blob.lua`,
//! `gen_ex_cmds.lua`, `gen_options.lua`, `gen_eval.lua`, `gen_api_dispatch.lua`,
//! `gen_api_metadata.lua`).

pub mod api_dispatch;
pub mod api_metadata;
pub mod api_steel;
pub mod c_grammar;
pub mod eval_funcs;
pub mod ex_cmds;
pub mod hashy;
pub mod lua_modules;
pub mod lua_value;
pub mod options;
pub mod symbol_resolver;
pub mod utf8proc;

pub mod steel_overlay;
