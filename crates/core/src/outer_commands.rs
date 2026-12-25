//! The functions of the Ex commands in crates that `reovim-command` does not depend on.
//!
//! The dispatch cannot name them, so the editor, which knows every crate, hands them over at startup.
use reovim_command::command::handlers::{OuterHandlers, set_outer_handlers};
use reovim_edit::{
    foundations::cmdhist_retired as cmdhist,
    input::{
        digraph::retired as digraph, mapping::retired as mapping, register::retired as register,
    },
    value::{indent::retired as indent, marks::retired as marks},
};
use reovim_eval::{ex_session::retired as session, version::retired as version};
use reovim_lua::lua::converter::{executor, secure};
use reovim_runtime::runtime;
use reovim_ui::{
    matches::retired as matches, menu::retired as menu, signs::commands as signs, syntax,
};

static HANDLERS: OuterHandlers = OuterHandlers {
    abbreviate: mapping::ex_abbreviate,
    abclear: mapping::ex_abclear,
    changes: |_| reovim_edit::value::marks::reovim_ex_changes(),
    clearjumps: |_| reovim_edit::value::marks::reovim_ex_clearjumps(),
    delmarks: marks::entry_ex_delmarks,
    display: register::entry_ex_display,
    doautoall: reovim_events::autocmd::context::reovim_autocmd_all_buffers,
    emenu: menu::ex_emenu,
    finish: runtime::commands::reovim_ex_finish,
    history: cmdhist::entry_ex_history,
    intro: |_| version::ex_intro(),
    jumps: |_| reovim_edit::value::marks::reovim_ex_jumps(),
    loadkeymap: digraph::ex_loadkeymap,
    loadview: |command| session::c_ex_loadview(command),
    lua: executor::reovim_lua_ex_lua,
    luado: executor::reovim_lua_ex_luado,
    luafile: executor::reovim_lua_ex_luafile,
    map: mapping::ex_map,
    mapclear: mapping::ex_mapclear,
    marks: marks::entry_ex_marks,
    r#match: matches::entry_ex_match,
    menu: menu::ex_menu,
    menutranslate: menu::ex_menutranslate,
    mkrc: |command| session::c_ex_mkrc(command),
    options: |_| runtime::commands::reovim_ex_options(),
    ownsyntax: syntax::entry_ex_ownsyntax,
    packadd: |command| runtime::pack::reovim_ex_packadd(command),
    packloadall: |command| runtime::pack::reovim_ex_packloadall(command),
    retab: indent::entry_ex_retab,
    runtime: |command| runtime::source::reovim_ex_runtime(command),
    scriptencoding: |command| runtime::commands::reovim_ex_scriptencoding(command),
    scriptnames: runtime::script_info::reovim_ex_scriptnames,
    set: reovim_options::options::ex_set,
    sign: signs::ex_sign,
    source: runtime::commands::reovim_ex_source,
    syntax: syntax::entry_ex_syntax,
    syntime: syntax::entry_ex_syntime,
    trust: secure::entry_ex_trust,
    unmap: mapping::ex_unmap,
    version: |command| version::ex_version(command),
};

/// Lets the dispatch run the Ex commands of every crate.
#[unsafe(no_mangle)]
extern "Rust" fn reovim_upcall_core_install_commands() {
    set_outer_handlers(&HANDLERS);
    crate::builtin_functions::install();
}
