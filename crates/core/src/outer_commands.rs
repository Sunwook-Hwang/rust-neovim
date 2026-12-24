//! The functions of the Ex commands that crates above `reovim-command` own.
//!
//! The dispatch cannot name them, so the editor, which knows every crate, hands them over at startup.
use reovim_command::command::handlers::{OuterHandlers, set_outer_handlers};
use reovim_features::ex_command::Exarg;

unsafe extern "C-unwind" {
    fn ex_abbreviate(command: *mut Exarg);
    fn ex_abclear(command: *mut Exarg);
    fn ex_changes(command: *mut Exarg);
    fn ex_clearjumps(command: *mut Exarg);
    fn ex_delmarks(command: *mut Exarg);
    fn ex_display(command: *mut Exarg);
    fn ex_doautoall(command: *mut Exarg);
    fn ex_history(command: *mut Exarg);
    fn ex_intro(command: *mut Exarg);
    fn ex_jumps(command: *mut Exarg);
    fn ex_loadkeymap(command: *mut Exarg);
    fn ex_loadview(command: *mut Exarg);
    fn ex_map(command: *mut Exarg);
    fn ex_mapclear(command: *mut Exarg);
    fn ex_marks(command: *mut Exarg);
    fn ex_match(command: *mut Exarg);
    fn ex_menutranslate(command: *mut Exarg);
    fn ex_mkrc(command: *mut Exarg);
    fn ex_ownsyntax(command: *mut Exarg);
    fn ex_retab(command: *mut Exarg);
    fn ex_sign(command: *mut Exarg);
    fn ex_syntax(command: *mut Exarg);
    fn ex_syntime(command: *mut Exarg);
    fn ex_trust(command: *mut Exarg);
    fn ex_unmap(command: *mut Exarg);
    fn ex_version(command: *mut Exarg);
    fn reovim_lua_ex_lua(command: *mut Exarg);
    fn reovim_lua_ex_luado(command: *mut Exarg);
    fn reovim_lua_ex_luafile(command: *mut Exarg);
    fn reovim_upcall_l6u_menu_ex_emenu(command: *mut Exarg);
    fn reovim_upcall_l6u_menu_ex_menu(command: *mut Exarg);
    fn reovim_upcall_rt_ex_finish(command: *mut Exarg);
    fn reovim_upcall_rt_ex_options(command: *mut Exarg);
    fn reovim_upcall_rt_ex_packadd(command: *mut Exarg);
    fn reovim_upcall_rt_ex_packloadall(command: *mut Exarg);
    fn reovim_upcall_rt_ex_runtime(command: *mut Exarg);
    fn reovim_upcall_rt_ex_scriptencoding(command: *mut Exarg);
    fn reovim_upcall_rt_ex_scriptnames(command: *mut Exarg);
    fn reovim_upcall_rt_ex_source(command: *mut Exarg);
}

static HANDLERS: OuterHandlers = OuterHandlers {
    abbreviate: ex_abbreviate,
    abclear: ex_abclear,
    changes: ex_changes,
    clearjumps: ex_clearjumps,
    delmarks: ex_delmarks,
    display: ex_display,
    doautoall: ex_doautoall,
    emenu: reovim_upcall_l6u_menu_ex_emenu,
    finish: reovim_upcall_rt_ex_finish,
    history: ex_history,
    intro: ex_intro,
    jumps: ex_jumps,
    loadkeymap: ex_loadkeymap,
    loadview: ex_loadview,
    lua: reovim_lua_ex_lua,
    luado: reovim_lua_ex_luado,
    luafile: reovim_lua_ex_luafile,
    map: ex_map,
    mapclear: ex_mapclear,
    marks: ex_marks,
    r#match: ex_match,
    menu: reovim_upcall_l6u_menu_ex_menu,
    menutranslate: ex_menutranslate,
    mkrc: ex_mkrc,
    options: reovim_upcall_rt_ex_options,
    ownsyntax: ex_ownsyntax,
    packadd: reovim_upcall_rt_ex_packadd,
    packloadall: reovim_upcall_rt_ex_packloadall,
    retab: ex_retab,
    runtime: reovim_upcall_rt_ex_runtime,
    scriptencoding: reovim_upcall_rt_ex_scriptencoding,
    scriptnames: reovim_upcall_rt_ex_scriptnames,
    sign: ex_sign,
    source: reovim_upcall_rt_ex_source,
    syntax: ex_syntax,
    syntime: ex_syntime,
    trust: ex_trust,
    unmap: ex_unmap,
    version: ex_version,
};

/// Lets the dispatch run the Ex commands of every crate.
#[unsafe(no_mangle)]
extern "Rust" fn reovim_upcall_core_install_commands() {
    set_outer_handlers(&HANDLERS);
}
