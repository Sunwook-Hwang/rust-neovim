//! The functions of the Ex commands in crates that `reovim-command` does not depend on.
//!
//! The dispatch cannot name them, so the editor, which knows every crate, hands them over at startup.
use reovim_command::command::handlers::{OuterHandlers, set_outer_handlers};
use reovim_edit::{
    input::{self, digraph, mapping, register::controller as register},
    value::{indent, marks},
};
use reovim_eval::{ex_session::retired as session, version::retired as version};
use reovim_lua::lua::converter::{executor, secure};
use reovim_runtime::runtime;
use reovim_ui::{matches::builtins as matches, menu, signs::commands as signs, syntax};

static HANDLERS: OuterHandlers = OuterHandlers {
    abbreviate: |command| mapping::ex_abbreviate(command),
    abclear: |command| mapping::ex_abclear(command),
    changes: |_| reovim_edit::value::marks::reovim_ex_changes(),
    clearjumps: |_| reovim_edit::value::marks::reovim_ex_clearjumps(),
    delmarks: |command| marks::reovim_ex_delmarks(command),
    display: |command| register::reovim_ex_display(command),
    doautoall: reovim_events::autocmd::context::reovim_autocmd_all_buffers,
    emenu: |command| menu::execution::ex_emenu(command),
    finish: runtime::commands::reovim_ex_finish,
    history: |command| input::history::reovim_ex_history(command),
    intro: |_| version::ex_intro(),
    jumps: |_| reovim_edit::value::marks::reovim_ex_jumps(),
    loadkeymap: |command| digraph::reovim_ex_loadkeymap(command),
    loadview: |command| session::c_ex_loadview(command),
    lua: executor::ex_lua,
    luado: |command| executor::ex_luado(command),
    luafile: |command| executor::ex_luafile(command),
    map: |command| mapping::ex_map(command),
    mapclear: |command| mapping::ex_mapclear(command),
    marks: |command| marks::reovim_ex_marks(command),
    r#match: matches::ex_match,
    menu: |command| menu::registry::ex_menu(command),
    menutranslate: |command| menu::translation::ex_menutranslate(command),
    mkrc: |command| session::c_ex_mkrc(command),
    options: |_| runtime::commands::reovim_ex_options(),
    ownsyntax: |command| syntax::ex_ownsyntax(command),
    packadd: |command| runtime::pack::reovim_ex_packadd(command),
    packloadall: |command| runtime::pack::reovim_ex_packloadall(command),
    retab: |command| indent::ex_retab(command),
    runtime: |command| runtime::source::reovim_ex_runtime(command),
    scriptencoding: |command| runtime::commands::reovim_ex_scriptencoding(command),
    scriptnames: runtime::script_info::reovim_ex_scriptnames,
    set: |command| reovim_options::options::ex_set(command),
    sign: signs::ex_sign,
    source: runtime::commands::reovim_ex_source,
    syntax: syntax::ex_syntax,
    syntime: |command| syntax::ex_syntime(command),
    trust: |command| secure::ex_trust(command),
    unmap: |command| mapping::ex_unmap(command),
    version: |command| version::ex_version(command),
};

/// Lets the dispatch run the Ex commands of every crate.
#[unsafe(no_mangle)]
pub(crate) extern "Rust" fn reovim_upcall_core_install_commands() {
    set_outer_handlers(&HANDLERS);
    crate::builtin_functions::install();
}
