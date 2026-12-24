//! The function of every Ex command, and the one place that calls it.
use super::*;
use crate::ex_cmds_table::{Handler, Preview};
use reovim_features::ex_command::{ExCommand, Exarg};
use std::sync::OnceLock;

/// A command function that takes the C record of the running command.
pub type RawHandler = unsafe extern "C-unwind" fn(*mut Exarg);

/// The commands whose functions live in the crates built on this one. This crate cannot name those
/// functions: a reference to one would keep every binary without its crate, such as the unit tests of
/// `reovim-ui`, from starting.
pub struct OuterHandlers {
    pub abbreviate: RawHandler,
    pub abclear: RawHandler,
    pub changes: RawHandler,
    pub clearjumps: RawHandler,
    pub delmarks: RawHandler,
    pub display: RawHandler,
    pub doautoall: RawHandler,
    pub emenu: RawHandler,
    pub finish: RawHandler,
    pub history: RawHandler,
    pub intro: RawHandler,
    pub jumps: RawHandler,
    pub loadkeymap: RawHandler,
    pub loadview: RawHandler,
    pub lua: RawHandler,
    pub luado: RawHandler,
    pub luafile: RawHandler,
    pub map: RawHandler,
    pub mapclear: RawHandler,
    pub marks: RawHandler,
    pub r#match: RawHandler,
    pub menu: RawHandler,
    pub menutranslate: RawHandler,
    pub mkrc: RawHandler,
    pub options: RawHandler,
    pub ownsyntax: RawHandler,
    pub packadd: RawHandler,
    pub packloadall: RawHandler,
    pub retab: RawHandler,
    pub runtime: RawHandler,
    pub scriptencoding: RawHandler,
    pub scriptnames: RawHandler,
    pub sign: RawHandler,
    pub source: RawHandler,
    pub syntax: RawHandler,
    pub syntime: RawHandler,
    pub trust: RawHandler,
    pub unmap: RawHandler,
    pub version: RawHandler,
}

static OUTER: OnceLock<&'static OuterHandlers> = OnceLock::new();

/// Lets the dispatch run the commands of the crates built on this one. The editor, which knows
/// every crate, calls it before it starts.
pub fn set_outer_handlers(handlers: &'static OuterHandlers) {
    OUTER.get_or_init(|| handlers);
}

fn outer() -> &'static OuterHandlers {
    OUTER.get().expect("main() sets the outer handlers")
}

unsafe extern "C-unwind" {
    fn ex_breakadd(command: *mut Exarg);
    fn ex_breakdel(command: *mut Exarg);
    fn ex_breaklist(command: *mut Exarg);
    fn ex_call(command: *mut Exarg);
    fn ex_comclear(command: *mut Exarg);
    fn ex_command(command: *mut Exarg);
    fn ex_debug(command: *mut Exarg);
    fn ex_debuggreedy(command: *mut Exarg);
    fn ex_delcommand(command: *mut Exarg);
    fn ex_delfunction(command: *mut Exarg);
    fn ex_echo(command: *mut Exarg);
    fn ex_echohl(command: *mut Exarg);
    fn ex_endfunction(command: *mut Exarg);
    fn ex_execute(command: *mut Exarg);
    fn ex_function(command: *mut Exarg);
    fn ex_let(command: *mut Exarg);
    fn ex_lockvar(command: *mut Exarg);
    fn ex_messages(command: *mut Exarg);
    fn ex_profile(command: *mut Exarg);
    fn ex_return(command: *mut Exarg);
    fn ex_set(command: *mut Exarg);
    fn ex_undojoin(command: *mut Exarg);
    fn ex_undolist(command: *mut Exarg);
    fn ex_unlet(command: *mut Exarg);
    fn reovim_spell_ex_dump_direct(command: *mut Exarg);
    fn reovim_spell_info_direct(command: *mut Exarg);
    fn reovim_spell_repall_direct(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cbelow(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cbottom(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cbuffer(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cc(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cclose(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cexpr(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cfile(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cnext(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_copen(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_cwindow(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_helpgrep(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_make(command: *mut Exarg);
    fn reovim_upcall_feat_qf_ex_vimgrep(command: *mut Exarg);
    fn reovim_upcall_feat_qf_qf_age(command: *mut Exarg);
    fn reovim_upcall_feat_qf_qf_history(command: *mut Exarg);
    fn reovim_upcall_feat_qf_qf_list(command: *mut Exarg);
    fn reovim_upcall_l4d_ex_diffgetput(command: *mut Exarg);
    fn reovim_upcall_l4d_ex_diffoff(command: *mut Exarg);
    fn reovim_upcall_l4d_ex_diffpatch(command: *mut Exarg);
    fn reovim_upcall_l4d_ex_diffsplit(command: *mut Exarg);
    fn reovim_upcall_l4d_ex_diffthis(command: *mut Exarg);
    fn reovim_upcall_l4d_ex_diffupdate(command: *mut Exarg);
}

/// Runs `command`, whose table entry names `handler`.
pub(super) fn run(handler: Handler, command: &mut ExCommand<'_>) {
    let raw: RawHandler = match handler {
        Handler::DoAscii => return line_editing::reovim_do_ascii(),
        Handler::DoTags => return reovim_features::tag::display::reovim_tag_show_stack(),
        Handler::DoWqall => return write_controller::reovim_do_wqall(command),
        Handler::Align => return printing::reovim_ex_align(command),
        Handler::All => return crate::arglist::all::reovim_arglist_ex_all(command),
        Handler::Append => return line_editing::reovim_ex_append(command),
        Handler::Argadd => return crate::arglist::commands::reovim_arglist_argadd(command),
        Handler::Argdedupe => return crate::arglist::index::reovim_ex_argdedupe(command),
        Handler::Argdelete => return crate::arglist::commands::reovim_arglist_argdelete(command),
        Handler::Argedit => return crate::arglist::commands::reovim_arglist_argedit(command),
        Handler::Args => return crate::arglist::commands::reovim_arglist_args(command),
        Handler::Argument => return crate::arglist::commands::reovim_arglist_argument(command),
        Handler::At => return normal::reovim_ex_at(command),
        Handler::Autocmd => return features::reovim_ex_autocmd(command),
        Handler::Bang => return services::reovim_ex_bang(command),
        Handler::Blast => return navigation::reovim_ex_blast(command),
        Handler::Bmodified => return navigation::reovim_ex_bmodified(command),
        Handler::Bnext => return navigation::reovim_ex_bnext(command),
        Handler::Bprevious => return navigation::reovim_ex_bprevious(command),
        Handler::Break => return reovim_features::ex_eval::commands::reovim_ex_break(command),
        Handler::Brewind => return navigation::reovim_ex_brewind(command),
        Handler::Buffer => return navigation::reovim_ex_do_buffer(command),
        Handler::Bunload => return navigation::reovim_ex_bunload(command),
        Handler::Catch => return reovim_features::ex_eval::try_commands::reovim_ex_catch(command),
        Handler::Cd => return directories::reovim_ex_cd(command),
        Handler::Change => return printing::reovim_ex_change(command),
        Handler::Checkhealth => return ui::reovim_ex_checkhealth(command),
        Handler::Checkpath => return features::reovim_ex_checkpath(command),
        Handler::Checktime => return buffer_commands::reovim_ex_checktime(command),
        Handler::Close => return navigation::reovim_ex_close(command),
        Handler::Colorscheme => return settings::reovim_ex_colorscheme(command),
        Handler::Compiler => return buffer_commands::reovim_ex_compiler(command),
        Handler::Connect => return ui::reovim_ex_connect(command),
        Handler::Continue => {
            return reovim_features::ex_eval::commands::reovim_ex_continue(command);
        }
        Handler::Copymove => return operations::reovim_ex_copymove(command),
        Handler::Cquit => return ui::reovim_ex_cquit(command),
        Handler::Detach => return ui::reovim_ex_detach(command),
        Handler::Digraphs => return features::reovim_ex_digraphs(command),
        Handler::Doautocmd => return features::reovim_ex_doautocmd(command),
        Handler::Drop => return buffer_commands::reovim_ex_drop(command),
        Handler::Edit => return files::reovim_ex_edit(command),
        Handler::Else => return reovim_features::ex_eval::commands::reovim_ex_else(command),
        Handler::Endif => return reovim_features::ex_eval::commands::reovim_ex_endif(command),
        Handler::Endtry => {
            return reovim_features::ex_eval::try_commands::reovim_ex_endtry(command);
        }
        Handler::Endwhile => {
            return reovim_features::ex_eval::commands::reovim_ex_endwhile(command);
        }
        Handler::Equal => return operations::reovim_ex_equal(command),
        Handler::Eval => return reovim_features::ex_eval::commands::reovim_ex_eval(command),
        Handler::Exit => return editing::reovim_ex_exit(command),
        Handler::Exusage => return help::retired::ex_exusage(),
        Handler::Fclose => return services::reovim_ex_fclose(command),
        Handler::File => return write_commands::reovim_ex_file(command),
        Handler::Filetype => return settings::reovim_ex_filetype(command),
        Handler::Finally => {
            return reovim_features::ex_eval::try_commands::reovim_ex_finally(command);
        }
        Handler::Find => return editing::reovim_ex_find(command),
        Handler::Findpat => return features::reovim_ex_findpat(command),
        Handler::Fold => return features::reovim_ex_fold(command),
        Handler::Folddo => return features::reovim_ex_folddo(command),
        Handler::Foldopen => return features::reovim_ex_foldopen(command),
        Handler::Global => return global::reovim_ex_global(command),
        Handler::Goto => return services::reovim_ex_goto(command),
        Handler::Hide => return navigation::reovim_ex_hide(command),
        Handler::Highlight => return settings::reovim_ex_highlight(command),
        Handler::If => return reovim_features::ex_eval::commands::reovim_ex_if(command),
        Handler::Iput => return operations::reovim_ex_iput(command),
        Handler::Join => return operations::reovim_ex_join(command),
        Handler::Last => return crate::arglist::commands::reovim_arglist_last(command),
        Handler::Later => return operations::reovim_ex_later(command),
        Handler::Listdo => return buffer_commands::reovim_ex_listdo(command),
        Handler::Lsp => return ui::reovim_ex_lsp(command),
        Handler::Mark => return operations::reovim_ex_mark(command),
        Handler::Mode => return display::reovim_ex_mode(command),
        Handler::Next => return crate::arglist::commands::reovim_arglist_next(command),
        Handler::Ni => return settings::reovim_ex_ni(command),
        Handler::Nogui => return ui::reovim_ex_nogui(command),
        Handler::Nohlsearch => return settings::reovim_ex_nohlsearch(command),
        Handler::Normal => return normal::reovim_ex_normal(command),
        Handler::Oldfiles => return global::reovim_ex_oldfiles(command),
        Handler::Only => return navigation::reovim_ex_only(command),
        Handler::Operators => return operations::reovim_ex_operators(command),
        Handler::Pbuffer => return navigation::reovim_ex_pbuffer(command),
        Handler::Pclose => return navigation::reovim_ex_pclose(command),
        Handler::Pedit => return editing::reovim_ex_preview_edit(command),
        Handler::Perl => return buffer_commands::reovim_ex_perl(command),
        Handler::Perldo => return buffer_commands::reovim_ex_perldo(command),
        Handler::Perlfile => return buffer_commands::reovim_ex_perlfile(command),
        Handler::Popup => return services::reovim_ex_popup(command),
        Handler::Preserve => return services::reovim_ex_preserve(command),
        Handler::Previous => return crate::arglist::commands::reovim_arglist_previous(command),
        Handler::Print => return operations::reovim_ex_print(command),
        Handler::Psearch => return features::reovim_ex_psearch(command),
        Handler::Ptag => return features::reovim_ex_ptag(command),
        Handler::Put => return operations::reovim_ex_put(command),
        Handler::Pwd => return directories::reovim_ex_pwd(command),
        Handler::Py3file => return buffer_commands::reovim_ex_py3file(command),
        Handler::Pydo3 => return buffer_commands::reovim_ex_pydo3(command),
        Handler::Python3 => return buffer_commands::reovim_ex_python3(command),
        Handler::Quit => return editing::reovim_ex_quit(command),
        Handler::Quitall => return editing::reovim_ex_quitall(command),
        Handler::Read => return files::reovim_ex_read(command),
        Handler::Recover => return files::reovim_ex_recover(command),
        Handler::Redir => return redirection::reovim_ex_redir(command),
        Handler::Redo => return services::reovim_ex_redo(command),
        Handler::Redraw => return display::reovim_ex_redraw(command),
        Handler::Redrawstatus => return display::reovim_ex_redrawstatus(command),
        Handler::Redrawtabline => return display::reovim_ex_redrawtabline(command),
        Handler::Resize => return navigation::reovim_ex_resize(command),
        Handler::Restart => return restart::reovim_ex_restart(command),
        Handler::Rewind => return crate::arglist::commands::reovim_arglist_rewind(command),
        Handler::Ruby => return buffer_commands::reovim_ex_ruby(command),
        Handler::Rubydo => return buffer_commands::reovim_ex_rubydo(command),
        Handler::Rubyfile => return buffer_commands::reovim_ex_rubyfile(command),
        Handler::Rundo => return operations::reovim_ex_rundo(command),
        Handler::ScriptNi => return settings::reovim_ex_script_ni(command),
        Handler::Setfiletype => return settings::reovim_ex_setfiletype(command),
        Handler::Shada => return files::reovim_ex_shada(command),
        Handler::Sleep => return lifecycle::reovim_ex_sleep(command),
        Handler::Sort => return sorting::reovim_ex_sort(command),
        Handler::Splitview => return editing::reovim_ex_splitview(command),
        Handler::Stag => return features::reovim_ex_stag(command),
        Handler::Startinsert => return display::reovim_ex_startinsert(command),
        Handler::Stop => return lifecycle::reovim_ex_stop(command),
        Handler::Stopinsert => return display::reovim_ex_stopinsert(command),
        Handler::Submagic => return operations::reovim_ex_submagic(command),
        Handler::Substitute => return global::reovim_ex_substitute_entry(command),
        Handler::Swapname => return files::reovim_ex_swapname(command),
        Handler::Syncbind => return normal::reovim_ex_syncbind(),
        Handler::Tabclose => return navigation::reovim_ex_tabclose(command),
        Handler::Tabmove => return navigation::reovim_ex_tabmove(command),
        Handler::Tabnext => return navigation::reovim_ex_tabnext(command),
        Handler::Tabonly => return navigation::reovim_ex_tabonly(command),
        Handler::Tabs => return ui::reovim_ex_tabs(),
        Handler::Tag => return features::reovim_ex_tag(command),
        Handler::Terminal => return shell_controller::reovim_ex_terminal(command),
        Handler::Throw => return reovim_features::ex_eval::commands::reovim_ex_throw(command),
        Handler::Try => return reovim_features::ex_eval::commands::reovim_ex_try(command),
        Handler::Undo => return operations::reovim_ex_undo(command),
        Handler::Uniq => return sorting::reovim_ex_uniq(command),
        Handler::Update => return write_commands::reovim_ex_update(command),
        Handler::Viusage => return help::retired::ex_viusage(),
        Handler::While => return reovim_features::ex_eval::commands::reovim_ex_while(command),
        Handler::Wincmd => return normal::reovim_ex_wincmd(command),
        Handler::Winsize => return navigation::reovim_ex_winsize(command),
        Handler::Wnext => return write_commands::reovim_ex_wnext(command),
        Handler::Write => return write_commands::reovim_ex_write(command),
        Handler::Wrongmodifier => return settings::reovim_ex_wrongmodifier(command),
        Handler::Wundo => return operations::reovim_ex_wundo(command),
        Handler::Z => return printing::reovim_ex_z(command),
        // Handlers of other crates that still take the C record.
        Handler::BuflistList => reovim_state::storage::buffer_retired::buflist_list,
        Handler::Abbreviate => outer().abbreviate,
        Handler::Abclear => outer().abclear,
        Handler::Breakadd => ex_breakadd,
        Handler::Breakdel => ex_breakdel,
        Handler::Breaklist => ex_breaklist,
        Handler::BufferAll => reovim_state::storage::buffer_retired::ex_buffer_all,
        Handler::Call => ex_call,
        Handler::Cbelow => reovim_upcall_feat_qf_ex_cbelow,
        Handler::Cbottom => reovim_upcall_feat_qf_ex_cbottom,
        Handler::Cbuffer => reovim_upcall_feat_qf_ex_cbuffer,
        Handler::Cc => reovim_upcall_feat_qf_ex_cc,
        Handler::Cclose => reovim_upcall_feat_qf_ex_cclose,
        Handler::Cexpr => reovim_upcall_feat_qf_ex_cexpr,
        Handler::Cfile => reovim_upcall_feat_qf_ex_cfile,
        Handler::Changes => outer().changes,
        Handler::Clearjumps => outer().clearjumps,
        Handler::Cnext => reovim_upcall_feat_qf_ex_cnext,
        Handler::Comclear => ex_comclear,
        Handler::Command => ex_command,
        Handler::Copen => reovim_upcall_feat_qf_ex_copen,
        Handler::Cwindow => reovim_upcall_feat_qf_ex_cwindow,
        Handler::Debug => ex_debug,
        Handler::Debuggreedy => ex_debuggreedy,
        Handler::Delcommand => ex_delcommand,
        Handler::Delfunction => ex_delfunction,
        Handler::Delmarks => outer().delmarks,
        Handler::Diffgetput => reovim_upcall_l4d_ex_diffgetput,
        Handler::Diffoff => reovim_upcall_l4d_ex_diffoff,
        Handler::Diffpatch => reovim_upcall_l4d_ex_diffpatch,
        Handler::Diffsplit => reovim_upcall_l4d_ex_diffsplit,
        Handler::Diffthis => reovim_upcall_l4d_ex_diffthis,
        Handler::Diffupdate => reovim_upcall_l4d_ex_diffupdate,
        Handler::Display => outer().display,
        Handler::Doautoall => outer().doautoall,
        Handler::Echo => ex_echo,
        Handler::Echohl => ex_echohl,
        Handler::Emenu => outer().emenu,
        Handler::Endfunction => ex_endfunction,
        Handler::Execute => ex_execute,
        Handler::Finish => outer().finish,
        Handler::Function => ex_function,
        Handler::Help => help::retired::ex_help,
        Handler::Helpclose => help::retired::ex_helpclose,
        Handler::Helptags => help::retired::ex_helptags,
        Handler::Helpgrep => reovim_upcall_feat_qf_ex_helpgrep,
        Handler::History => outer().history,
        Handler::Intro => outer().intro,
        Handler::Jumps => outer().jumps,
        Handler::Language => reovim_state::environment::locale::ex_language,
        Handler::Let => ex_let,
        Handler::Loadkeymap => outer().loadkeymap,
        Handler::Loadview => outer().loadview,
        Handler::Lockvar => ex_lockvar,
        Handler::Lua => outer().lua,
        Handler::Luado => outer().luado,
        Handler::Luafile => outer().luafile,
        Handler::Make => reovim_upcall_feat_qf_ex_make,
        Handler::Map => outer().map,
        Handler::Mapclear => outer().mapclear,
        Handler::Marks => outer().marks,
        Handler::Match => outer().r#match,
        Handler::Menu => outer().menu,
        Handler::Menutranslate => outer().menutranslate,
        Handler::Messages => ex_messages,
        Handler::Mkrc => outer().mkrc,
        Handler::Mkspell => reovim_state::spell::retired::entry_ex_mkspell,
        Handler::Options => outer().options,
        Handler::Ownsyntax => outer().ownsyntax,
        Handler::Packadd => outer().packadd,
        Handler::Packloadall => outer().packloadall,
        Handler::Profile => ex_profile,
        Handler::Retab => outer().retab,
        Handler::Return => ex_return,
        Handler::Runtime => outer().runtime,
        Handler::Scriptencoding => outer().scriptencoding,
        Handler::Scriptnames => outer().scriptnames,
        Handler::Set => ex_set,
        Handler::Sign => outer().sign,
        Handler::Source => outer().source,
        Handler::Spell => reovim_state::spell::retired::entry_ex_spell,
        Handler::Syntax => outer().syntax,
        Handler::Syntime => outer().syntime,
        Handler::Trust => outer().trust,
        Handler::Undojoin => ex_undojoin,
        Handler::Undolist => ex_undolist,
        Handler::Unlet => ex_unlet,
        Handler::Unmap => outer().unmap,
        Handler::Version => outer().version,
        Handler::Vimgrep => reovim_upcall_feat_qf_ex_vimgrep,
        Handler::QfAge => reovim_upcall_feat_qf_qf_age,
        Handler::QfHistory => reovim_upcall_feat_qf_qf_history,
        Handler::QfList => reovim_upcall_feat_qf_qf_list,
        Handler::Spelldump => reovim_spell_ex_dump_direct,
        Handler::Spellinfo => reovim_spell_info_direct,
        Handler::Spellrepall => reovim_spell_repall_direct,
    };
    // SAFETY: These handlers take the record of the running command, which `command` borrows.
    unsafe { raw(command.as_mut_ptr()) }
}

/// Shows what `command` would do, with highlights in `namespace` and a list of lines in `buffer`.
pub(super) fn preview(
    preview: Preview,
    command: &mut ExCommand<'_>,
    namespace: i32,
    buffer: i32,
) -> i32 {
    match preview {
        Preview::SubstitutePreview => {
            global::reovim_ex_substitute_preview_entry(command, namespace, buffer)
        }
        Preview::SubmagicPreview => {
            operations::reovim_ex_submagic_preview(command, namespace, buffer)
        }
    }
}
