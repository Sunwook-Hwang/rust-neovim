//! Names the function behind every builtin function. The evaluator calls them, but does not depend on
//! all the crates they live in.
use reovim_display::diff::retired as diff_retired;
use reovim_expr::value::builtin;
use reovim_expr::value::expression;
use reovim_expr::value::expression::evaluator;
use reovim_expr::value::expression::evaluator::builtin_table::{Body, set_builtin_bodies};
use reovim_expr::value::expression::text;
use reovim_runtime::runtime;
use reovim_state::builtin_definitions::{COUNT, DEFINITIONS, Function};
use reovim_state::search::patterns::retired as search_retired;
use reovim_state::value::mbyte::retired as mbyte_retired;
use reovim_state::value::{Value, abi_types::EvalFuncData};
use reovim_state::value::{typval_retired, window};
use reovim_ui::matches::builtins as matches;
use reovim_ui::menu::metadata as menu;
use reovim_ui::signs::builtins as signs;
use reovim_value::value::buffer;
use reovim_value::value::fs;

unsafe extern "C" {
    fn f_api_info(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_argc(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_argidx(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_arglistid(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_argv(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_beeps(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_equal(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_equalfile(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_exception(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_fails(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_false(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_inrange(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_match(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_nobeep(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_notequal(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_notmatch(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_report(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_assert_true(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_byteidx(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_byteidxcomp(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_chdir(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_cindent(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_cmdcomplete_info(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_complete(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_complete_add(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_complete_check(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_complete_info(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_ctxpop(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_delete(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_digraph_get(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_digraph_getlist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_digraph_set(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_digraph_setlist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_executable(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_execute(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_exepath(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_expand(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_extend(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_extendnew(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_filecopy(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_filter(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_finddir(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_findfile(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_fnamemodify(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foldclosed(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foldclosedend(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foldlevel(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foldtext(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foldtextresult(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foreach(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_foreground(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_fullcommand(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getchar(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcharmod(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcharstr(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdcomplpat(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdcompltype(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdline(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdpos(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdprompt(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdscreenpos(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcmdtype(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcompletion(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getcompletiontype(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getloclist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getmousepos(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getqflist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_getscriptinfo(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_glob(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_glob2regpat(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_globpath(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_hasmapto(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_histadd(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_histdel(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_histget(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_histnr(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_indent(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_input(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_inputdialog(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_inputsave(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_inputsecret(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_last_buffer_nr(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_lispindent(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_map(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_maparg(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_mapcheck(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_maplist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_mapnew(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_mapset(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_matchfuzzy(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_matchfuzzypos(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_mkdir(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_pathshorten(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_preinserted(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_readblob(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_readdir(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_readfile(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_rename(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_resolve(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_rpcstart(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_rpcstop(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_screenpos(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_setcharsearch(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_setcmdline(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_setcmdpos(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_setloclist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_setqflist(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_simplify(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_strcharlen(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_strftime(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_string(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_strptime(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_strwidth(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_tagfiles(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_tempname(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_termopen(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_test_garbagecollect_now(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_test_write_list_log(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_timer_stopall(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_undofile(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_undotree(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_virtcol2col(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_wildtrigger(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_windowsversion(args: *mut Value, ret: *mut Value, data: EvalFuncData);
    fn f_writefile(args: *mut Value, ret: *mut Value, data: EvalFuncData);
}

const fn body(function: Function) -> Body {
    use Body::{Api, ApiAllocated, Math, Plain, Raw, Reads, Takes, View};
    use Function as F;
    match function {
        F::Api(place) => {
            let method = &reovim_ui::api::dispatch_retired::method_handlers.0[place as usize];
            let call = method.function.expect("an API function");
            if method.allocated {
                ApiAllocated(call)
            } else {
                Api(call)
            }
        }
        F::Changenr => Plain(builtin::reovim_builtin_changenr),
        F::Debugbreak => Takes(builtin::reovim_builtin_debugbreak),
        F::DidFiletype => Plain(builtin::reovim_builtin_did_filetype),
        F::Eventhandler => Plain(builtin::reovim_builtin_eventhandler),
        F::Getchangelist => Takes(builtin::reovim_builtin_getchangelist),
        F::Getcharsearch => Plain(builtin::reovim_builtin_getcharsearch),
        F::Getfontname => Plain(builtin::reovim_builtin_getfontname),
        F::Getjumplist => Takes(builtin::reovim_builtin_getjumplist),
        F::Getmarklist => Takes(builtin::reovim_builtin_getmarklist),
        F::Mode => Takes(builtin::reovim_builtin_mode),
        F::PumGetpos => Plain(builtin::reovim_builtin_pum_getpos),
        F::Pumvisible => Plain(builtin::reovim_builtin_pumvisible),
        F::Searchdecl => Takes(builtin::reovim_builtin_searchdecl),
        F::Serverstart => Takes(builtin::reovim_builtin_serverstart),
        F::Serverstop => Takes(builtin::reovim_builtin_serverstop),
        F::State => Takes(builtin::reovim_builtin_state),
        F::Swapfilelist => Plain(builtin::reovim_builtin_swapfilelist),
        F::Swapinfo => Takes(builtin::reovim_builtin_swapinfo),
        F::Swapname => Takes(builtin::reovim_builtin_swapname),
        F::Taglist => Takes(builtin::reovim_builtin_taglist),
        F::Wildmenumode => Plain(builtin::reovim_builtin_wildmenumode),
        F::Wordcount => Plain(builtin::reovim_builtin_wordcount),
        F::Abs => Takes(expression::reovim_f_abs),
        F::Add => Takes(expression::reovim_f_add),
        F::And => Takes(expression::reovim_f_and),
        F::Atan2 => Takes(expression::reovim_f_atan2),
        F::Count => Takes(expression::reovim_f_count),
        F::Deepcopy => Takes(expression::reovim_f_deepcopy),
        F::Empty => Takes(expression::reovim_f_empty),
        F::Float2nr => Takes(expression::reovim_f_float2nr),
        F::Fmod => Takes(expression::reovim_f_fmod),
        F::HasKey => Takes(expression::reovim_f_has_key),
        F::Index => Takes(expression::reovim_f_index),
        F::Indexof => Takes(expression::reovim_f_indexof),
        F::Insert => Takes(expression::reovim_f_insert),
        F::Invert => Takes(expression::reovim_f_invert),
        F::Isinf => Takes(expression::reovim_f_isinf),
        F::Isnan => Takes(expression::reovim_f_isnan),
        F::Items => Takes(expression::reovim_f_items),
        F::Join => Takes(expression::reovim_f_join),
        F::Len => Takes(expression::reovim_f_len),
        F::List2str => Takes(expression::reovim_f_list2str),
        F::Nr2char => Takes(expression::reovim_f_nr2char),
        F::Or => Takes(expression::reovim_f_or),
        F::Pow => Takes(expression::reovim_f_pow),
        F::Range => Takes(expression::reovim_f_range),
        F::Reduce => Takes(expression::reovim_f_reduce),
        F::Remove => Takes(expression::reovim_f_remove),
        F::Repeat => Takes(expression::reovim_f_repeat),
        F::Reverse => Takes(expression::reovim_f_reverse),
        F::Srand => Takes(expression::reovim_f_srand),
        F::Type => Takes(expression::reovim_f_type),
        F::Xor => Takes(expression::reovim_f_xor),
        F::Call => Takes(evaluator::reovim_f_call),
        F::Char2nr => Takes(evaluator::reovim_f_char2nr),
        F::Dictwatcheradd => Takes(evaluator::reovim_f_dictwatcheradd),
        F::Dictwatcherdel => Takes(evaluator::reovim_f_dictwatcherdel),
        F::Escape => Takes(evaluator::reovim_f_escape),
        F::Eval => Takes(evaluator::reovim_f_eval),
        F::Exists => Takes(evaluator::reovim_f_exists),
        F::Get => Takes(evaluator::reovim_f_get),
        F::JsonDecode => Takes(evaluator::reovim_f_json_decode),
        F::Luaeval => Takes(evaluator::reovim_f_luaeval),
        F::Matchbufline => Takes(evaluator::reovim_f_matchbufline),
        F::Matchstrlist => Takes(evaluator::reovim_f_matchstrlist),
        F::Msgpackdump => Takes(evaluator::reovim_f_msgpackdump),
        F::Msgpackparse => Takes(evaluator::reovim_f_msgpackparse),
        F::Rand => Takes(evaluator::reovim_f_rand),
        F::Split => Takes(evaluator::reovim_f_split),
        F::Str2float => Takes(evaluator::reovim_f_str2float),
        F::Submatch => Takes(evaluator::reovim_f_submatch),
        F::Substitute => Takes(evaluator::reovim_f_substitute),
        F::Copy => Takes(evaluator::builtins::reovim_f_copy),
        F::Flatten => Takes(evaluator::builtins::reovim_f_flatten),
        F::Flattennew => Takes(evaluator::builtins::reovim_f_flattennew),
        F::Funcref => Takes(evaluator::builtins::reovim_f_funcref),
        F::Function => Takes(evaluator::builtins::reovim_f_function),
        F::JsonEncode => Takes(evaluator::builtins::reovim_f_json_encode),
        F::Match => Takes(evaluator::builtins::reovim_f_match),
        F::Matchend => Takes(evaluator::builtins::reovim_f_matchend),
        F::Matchlist => Takes(evaluator::builtins::reovim_f_matchlist),
        F::Matchstr => Takes(evaluator::builtins::reovim_f_matchstr),
        F::Matchstrpos => Takes(evaluator::builtins::reovim_f_matchstrpos),
        F::Max => Takes(evaluator::builtins::reovim_f_max),
        F::Min => Takes(evaluator::builtins::reovim_f_min),
        F::Chanclose => Takes(evaluator::channel_builtins::reovim_f_chanclose),
        F::Chansend => Takes(evaluator::channel_builtins::reovim_f_chansend),
        F::Jobpid => Takes(evaluator::channel_builtins::reovim_f_jobpid),
        F::Jobresize => Takes(evaluator::channel_builtins::reovim_f_jobresize),
        F::Jobstop => Takes(evaluator::channel_builtins::reovim_f_jobstop),
        F::Jobwait => Takes(evaluator::channel_builtins::reovim_jobwait),
        F::Sockconnect => Takes(evaluator::channel_builtins::reovim_f_sockconnect),
        F::Stdioopen => Takes(evaluator::channel_builtins::reovim_f_stdioopen),
        F::Ctxget => Takes(evaluator::context_builtins::reovim_f_ctxget),
        F::Ctxpush => Takes(evaluator::context_builtins::reovim_f_ctxpush),
        F::Ctxset => Takes(evaluator::context_builtins::reovim_f_ctxset),
        F::Ctxsize => Plain(evaluator::context_builtins::reovim_f_ctxsize),
        F::Byte2line => Takes(evaluator::cursor::reovim_f_byte2line),
        F::Charcol => Takes(evaluator::cursor::reovim_f_charcol),
        F::Col => Takes(evaluator::cursor::reovim_f_col),
        F::Cursor => Takes(evaluator::cursor::reovim_f_cursor),
        F::Getcharpos => Takes(evaluator::cursor::reovim_f_getcharpos),
        F::Getcurpos => Takes(evaluator::cursor::reovim_f_getcurpos),
        F::Getcursorcharpos => Takes(evaluator::cursor::reovim_f_getcursorcharpos),
        F::Getpos => Takes(evaluator::cursor::reovim_f_getpos),
        F::Gettagstack => Takes(evaluator::cursor::reovim_f_gettagstack),
        F::Line => Takes(evaluator::cursor::reovim_f_line),
        F::Line2byte => Takes(evaluator::cursor::reovim_f_line2byte),
        F::Nextnonblank => Takes(evaluator::cursor::reovim_f_nextnonblank),
        F::Prevnonblank => Takes(evaluator::cursor::reovim_f_prevnonblank),
        F::Setcharpos => Takes(evaluator::cursor::reovim_f_setcharpos),
        F::Setcursorcharpos => Takes(evaluator::cursor::reovim_f_setcursorcharpos),
        F::Setpos => Takes(evaluator::cursor::reovim_f_setpos),
        F::Settagstack => Takes(evaluator::cursor::reovim_f_settagstack),
        F::Shiftwidth => Takes(evaluator::cursor::reovim_f_shiftwidth),
        F::Tabpagebuflist => Takes(evaluator::cursor::reovim_f_tabpagebuflist),
        F::Visualmode => Takes(evaluator::cursor::reovim_f_visualmode),
        F::Environ => Plain(evaluator::environment::reovim_f_environ),
        F::Getenv => Takes(evaluator::environment::reovim_f_getenv),
        F::Getpid => Plain(evaluator::environment::reovim_f_getpid),
        F::Hostname => Plain(evaluator::environment::reovim_f_hostname),
        F::Localtime => Plain(evaluator::environment::reovim_f_localtime),
        F::Reltime => Takes(evaluator::environment::reovim_f_reltime),
        F::Reltimefloat => Takes(evaluator::environment::reovim_f_reltimefloat),
        F::Reltimestr => Takes(evaluator::environment::reovim_f_reltimestr),
        F::Setenv => Takes(evaluator::environment::reovim_f_setenv),
        F::Stdpath => Takes(evaluator::environment::reovim_f_stdpath),
        F::Has => Takes(evaluator::features::reovim_f_has),
        F::Garbagecollect => Takes(evaluator::gc::reovim_f_garbagecollect),
        F::Feedkeys => Takes(evaluator::input_builtins::reovim_f_feedkeys),
        F::Fnameescape => Takes(evaluator::input_builtins::reovim_f_fnameescape),
        F::Inputlist => Takes(evaluator::input_builtins::reovim_f_inputlist),
        F::Inputrestore => Plain(evaluator::input_builtins::reovim_f_inputrestore),
        F::Jobstart => Takes(evaluator::job_start::reovim_job_start),
        F::Islocked => Takes(evaluator::lvalue::reovim_f_islocked),
        F::Id => Takes(evaluator::printf::reovim_f_id),
        F::Printf => Takes(evaluator::printf::reovim_f_printf),
        F::PromptGetinput => Takes(evaluator::prompt::reovim_f_prompt_getinput),
        F::PromptGetprompt => Takes(evaluator::prompt::reovim_f_prompt_getprompt),
        F::Perleval => Takes(evaluator::provider::reovim_f_perleval),
        F::Py3eval => Takes(evaluator::provider::reovim_f_py3eval),
        F::Rubyeval => Takes(evaluator::provider::reovim_f_rubyeval),
        F::Getregion => Takes(evaluator::region_builtins::reovim_region_strings),
        F::Getregionpos => Takes(evaluator::region_builtins::reovim_region_ranges),
        F::Getreg => Takes(evaluator::registers::reovim_f_getreg),
        F::Getreginfo => Takes(evaluator::registers::reovim_f_getreginfo),
        F::Getregtype => Takes(evaluator::registers::reovim_f_getregtype),
        F::RegExecuting => Plain(evaluator::registers::reovim_f_reg_executing),
        F::RegRecorded => Plain(evaluator::registers::reovim_f_reg_recorded),
        F::RegRecording => Plain(evaluator::registers::reovim_f_reg_recording),
        F::Setreg => Takes(evaluator::registers::reovim_f_setreg),
        F::Expandcmd => Takes(evaluator::remaining_builtins::reovim_remaining_expandcmd),
        F::MenuGet => Takes(evaluator::remaining_builtins::reovim_remaining_menu),
        F::Rpcnotify => Takes(evaluator::rpc_builtins::reovim_rpc_notify),
        F::Rpcrequest => Takes(evaluator::rpc_builtins::reovim_rpc_request),
        F::Serverlist => Takes(evaluator::rpc_builtins::reovim_rpc_serverlist),
        F::Getbufvar => Takes(evaluator::scoped_vars::reovim_f_getbufvar),
        F::Gettabvar => Takes(evaluator::scoped_vars::reovim_f_gettabvar),
        F::Gettabwinvar => Takes(evaluator::scoped_vars::reovim_f_gettabwinvar),
        F::Getwinvar => Takes(evaluator::scoped_vars::reovim_f_getwinvar),
        F::Setbufvar => Takes(evaluator::scoped_vars::reovim_f_setbufvar),
        F::Settabvar => Takes(evaluator::scoped_vars::reovim_f_settabvar),
        F::Settabwinvar => Takes(evaluator::scoped_vars::reovim_f_settabwinvar),
        F::Setwinvar => Takes(evaluator::scoped_vars::reovim_f_setwinvar),
        F::Screenattr => Takes(evaluator::screen_builtins::reovim_f_screenattr),
        F::Screenchar => Takes(evaluator::screen_builtins::reovim_f_screenchar),
        F::Screenchars => Takes(evaluator::screen_builtins::reovim_f_screenchars),
        F::Screencol => Plain(evaluator::screen_builtins::reovim_f_screencol),
        F::Screenrow => Plain(evaluator::screen_builtins::reovim_f_screenrow),
        F::Screenstring => Takes(evaluator::screen_builtins::reovim_f_screenstring),
        F::Search => Takes(evaluator::search_builtins::reovim_f_search),
        F::Searchpair => Takes(evaluator::search_builtins::reovim_f_searchpair),
        F::Searchpairpos => Takes(evaluator::search_builtins::reovim_f_searchpairpos),
        F::Searchpos => Takes(evaluator::search_builtins::reovim_f_searchpos),
        F::Confirm => Takes(evaluator::services::reovim_f_confirm),
        F::Libcall => Takes(evaluator::services::reovim_f_libcall),
        F::Libcallnr => Takes(evaluator::services::reovim_f_libcallnr),
        F::Soundfold => Takes(evaluator::spell_builtins::reovim_f_soundfold),
        F::Spellbadword => Takes(evaluator::spell_builtins::reovim_f_spellbadword),
        F::Spellsuggest => Takes(evaluator::spell_builtins::reovim_f_spellsuggest),
        F::SynID => Takes(evaluator::syntax_builtins::reovim_f_synID),
        F::SynIDattr => Takes(evaluator::syntax_builtins::reovim_f_synIDattr),
        F::SynIDtrans => Takes(evaluator::syntax_builtins::reovim_f_synIDtrans),
        F::Synconcealed => Takes(evaluator::syntax_builtins::reovim_f_synconcealed),
        F::Synstack => Takes(evaluator::syntax_builtins::reovim_f_synstack),
        F::Gettext => Takes(evaluator::text_builtins::reovim_f_gettext),
        F::Interrupt => Plain(evaluator::text_builtins::reovim_f_interrupt),
        F::Keytrans => Takes(evaluator::text_builtins::reovim_f_keytrans),
        F::Setfperm => Takes(evaluator::text_builtins::reovim_f_setfperm),
        F::Sha256 => Takes(evaluator::text_builtins::reovim_f_sha256),
        F::Shellescape => Takes(evaluator::text_builtins::reovim_f_shellescape),
        F::TimerInfo => Takes(evaluator::timer::reovim_f_timer_info),
        F::TimerPause => Takes(evaluator::timer::reovim_f_timer_pause),
        F::TimerStart => Takes(evaluator::timer::reovim_f_timer_start),
        F::TimerStop => Takes(evaluator::timer::reovim_f_timer_stop),
        F::HlID => Takes(evaluator::viewport_builtins::reovim_viewport_highlight_id),
        F::Hlexists => Takes(evaluator::viewport_builtins::reovim_viewport_highlight_exists),
        F::Virtcol => Takes(evaluator::viewport_builtins::reovim_viewport_virtcol),
        F::Wait => Takes(evaluator::wait_builtin::reovim_wait_builtin),
        F::Charidx => Takes(text::reovim_f_charidx),
        F::Str2list => Takes(text::reovim_f_str2list),
        F::Str2nr => Takes(text::reovim_f_str2nr),
        F::Strcharpart => Takes(text::reovim_f_strcharpart),
        F::Strchars => Takes(text::reovim_f_strchars),
        F::Strdisplaywidth => Takes(text::reovim_f_strdisplaywidth),
        F::Strgetchar => Takes(text::reovim_f_strgetchar),
        F::Stridx => Takes(text::reovim_f_stridx),
        F::Strlen => Takes(text::reovim_f_strlen),
        F::Strpart => Takes(text::reovim_f_strpart),
        F::Strridx => Takes(text::reovim_f_strridx),
        F::Strtrans => Takes(text::reovim_f_strtrans),
        F::Strutf16len => Takes(text::reovim_f_strutf16len),
        F::Tolower => Takes(text::reovim_f_tolower),
        F::Toupper => Takes(text::reovim_f_toupper),
        F::Tr => Takes(text::reovim_f_tr),
        F::Trim => Takes(text::reovim_f_trim),
        F::Utf16idx => Takes(text::reovim_f_utf16idx),
        F::Getstacktrace => Plain(runtime::reovim_f_getstacktrace),
        F::Getcmdwintype => View(window::f_getcmdwintype),
        F::Gettabinfo => View(window::f_gettabinfo),
        F::Getwininfo => View(window::f_getwininfo),
        F::Getwinpos => View(window::f_getwinpos),
        F::Getwinposx => View(window::f_getwinposx),
        F::Getwinposy => View(window::f_getwinposy),
        F::Tabpagenr => View(window::f_tabpagenr),
        F::Tabpagewinnr => View(window::f_tabpagewinnr),
        F::WinExecute => View(window::f_win_execute),
        F::WinFindbuf => View(window::f_win_findbuf),
        F::WinGetid => View(window::f_win_getid),
        F::WinGettype => View(window::f_win_gettype),
        F::WinGotoid => View(window::f_win_gotoid),
        F::WinId2tabwin => View(window::f_win_id2tabwin),
        F::WinId2win => View(window::f_win_id2win),
        F::WinMoveSeparator => View(window::f_win_move_separator),
        F::WinMoveStatusline => View(window::f_win_move_statusline),
        F::WinScreenpos => View(window::f_win_screenpos),
        F::WinSplitmove => View(window::f_win_splitmove),
        F::Winbufnr => View(window::f_winbufnr),
        F::Wincol => View(window::f_wincol),
        F::Winheight => View(window::f_winheight),
        F::Winlayout => View(window::f_winlayout),
        F::Winline => View(window::f_winline),
        F::Winnr => View(window::f_winnr),
        F::Winrestcmd => View(window::f_winrestcmd),
        F::Winrestview => View(window::f_winrestview),
        F::Winsaveview => View(window::f_winsaveview),
        F::Winwidth => View(window::f_winwidth),
        F::Clearmatches => Takes(matches::f_clearmatches),
        F::Getmatches => Takes(matches::f_getmatches),
        F::Matchadd => Reads(matches::f_matchadd),
        F::Matchaddpos => Reads(matches::f_matchaddpos),
        F::Matcharg => Reads(matches::f_matcharg),
        F::Matchdelete => Takes(matches::f_matchdelete),
        F::Setmatches => Takes(matches::f_setmatches),
        F::MenuInfo => Reads(menu::reovim_f_menu_info),
        F::SignDefine => Reads(signs::f_sign_define),
        F::SignGetdefined => Reads(signs::f_sign_getdefined),
        F::SignGetplaced => Takes(signs::f_sign_getplaced),
        F::SignJump => Takes(signs::f_sign_jump),
        F::SignPlace => Takes(signs::f_sign_place),
        F::SignPlacelist => Reads(signs::f_sign_placelist),
        F::SignUndefine => Reads(signs::f_sign_undefine),
        F::SignUnplace => Reads(signs::f_sign_unplace),
        F::SignUnplacelist => Reads(signs::f_sign_unplacelist),
        F::Append => View(buffer::f_append),
        F::Appendbufline => View(buffer::f_appendbufline),
        F::Bufadd => View(buffer::f_bufadd),
        F::Bufexists => View(buffer::f_bufexists),
        F::Buflisted => View(buffer::f_buflisted),
        F::Bufload => View(buffer::f_bufload),
        F::Bufloaded => View(buffer::f_bufloaded),
        F::Bufname => View(buffer::f_bufname),
        F::Bufnr => View(buffer::f_bufnr),
        F::Bufwinid => View(buffer::f_bufwinid),
        F::Bufwinnr => View(buffer::f_bufwinnr),
        F::Deletebufline => View(buffer::f_deletebufline),
        F::Getbufinfo => View(buffer::f_getbufinfo),
        F::Getbufline => View(buffer::f_getbufline),
        F::Getbufoneline => View(buffer::f_getbufoneline),
        F::Getline => View(buffer::f_getline),
        F::PromptAppendbuf => View(buffer::f_prompt_appendbuf),
        F::PromptSetcallback => View(buffer::f_prompt_setcallback),
        F::PromptSetinterrupt => View(buffer::f_prompt_setinterrupt),
        F::PromptSetprompt => View(buffer::f_prompt_setprompt),
        F::Setbufline => View(buffer::f_setbufline),
        F::Setline => View(buffer::f_setline),
        F::Browse => View(fs::f_browse),
        F::Browsedir => View(fs::f_browsedir),
        F::Filereadable => View(fs::f_filereadable),
        F::Filewritable => View(fs::f_filewritable),
        F::Getcwd => View(fs::f_getcwd),
        F::Getfperm => View(fs::f_getfperm),
        F::Getfsize => View(fs::f_getfsize),
        F::Getftime => View(fs::f_getftime),
        F::Getftype => View(fs::f_getftype),
        F::Haslocaldir => View(fs::f_haslocaldir),
        F::Isabsolutepath => View(fs::f_isabsolutepath),
        F::Isdirectory => View(fs::f_isdirectory),
        F::Acos => Math(f64::acos),
        F::Asin => Math(f64::asin),
        F::Atan => Math(f64::atan),
        F::Ceil => Math(f64::ceil),
        F::Cos => Math(f64::cos),
        F::Cosh => Math(f64::cosh),
        F::Exp => Math(f64::exp),
        F::Floor => Math(f64::floor),
        F::Log => Math(f64::ln),
        F::Log10 => Math(f64::log10),
        F::Round => Math(f64::round),
        F::Sin => Math(f64::sin),
        F::Sinh => Math(f64::sinh),
        F::Sqrt => Math(f64::sqrt),
        F::Tan => Math(f64::tan),
        F::Tanh => Math(f64::tanh),
        F::Trunc => Math(f64::trunc),
        F::ApiInfo => Raw(f_api_info),
        F::Argc => Raw(f_argc),
        F::Argidx => Raw(f_argidx),
        F::Arglistid => Raw(f_arglistid),
        F::Argv => Raw(f_argv),
        F::AssertBeeps => Raw(f_assert_beeps),
        F::AssertEqual => Raw(f_assert_equal),
        F::AssertEqualfile => Raw(f_assert_equalfile),
        F::AssertException => Raw(f_assert_exception),
        F::AssertFails => Raw(f_assert_fails),
        F::AssertFalse => Raw(f_assert_false),
        F::AssertInrange => Raw(f_assert_inrange),
        F::AssertMatch => Raw(f_assert_match),
        F::AssertNobeep => Raw(f_assert_nobeep),
        F::AssertNotequal => Raw(f_assert_notequal),
        F::AssertNotmatch => Raw(f_assert_notmatch),
        F::AssertReport => Raw(f_assert_report),
        F::AssertTrue => Raw(f_assert_true),
        F::Blob2list => Raw(typval_retired::f_blob2list),
        F::Byteidx => Raw(f_byteidx),
        F::Byteidxcomp => Raw(f_byteidxcomp),
        F::Charclass => Raw(mbyte_retired::f_charclass),
        F::Chdir => Raw(f_chdir),
        F::Cindent => Raw(f_cindent),
        F::CmdcompleteInfo => Raw(f_cmdcomplete_info),
        F::Complete => Raw(f_complete),
        F::CompleteAdd => Raw(f_complete_add),
        F::CompleteCheck => Raw(f_complete_check),
        F::CompleteInfo => Raw(f_complete_info),
        F::Ctxpop => Raw(f_ctxpop),
        F::Delete => Raw(f_delete),
        F::DiffFiller => Raw(diff_retired::f_diff_filler),
        F::DiffHlID => Raw(diff_retired::f_diff_hlID),
        F::DigraphGet => Raw(f_digraph_get),
        F::DigraphGetlist => Raw(f_digraph_getlist),
        F::DigraphSet => Raw(f_digraph_set),
        F::DigraphSetlist => Raw(f_digraph_setlist),
        F::Executable => Raw(f_executable),
        F::Execute => Raw(f_execute),
        F::Exepath => Raw(f_exepath),
        F::Expand => Raw(f_expand),
        F::Extend => Raw(f_extend),
        F::Extendnew => Raw(f_extendnew),
        F::Filecopy => Raw(f_filecopy),
        F::Filter => Raw(f_filter),
        F::Finddir => Raw(f_finddir),
        F::Findfile => Raw(f_findfile),
        F::Fnamemodify => Raw(f_fnamemodify),
        F::Foldclosed => Raw(f_foldclosed),
        F::Foldclosedend => Raw(f_foldclosedend),
        F::Foldlevel => Raw(f_foldlevel),
        F::Foldtext => Raw(f_foldtext),
        F::Foldtextresult => Raw(f_foldtextresult),
        F::Foreach => Raw(f_foreach),
        F::Foreground => Raw(f_foreground),
        F::Fullcommand => Raw(f_fullcommand),
        F::Getcellwidths => Raw(mbyte_retired::f_getcellwidths),
        F::Getchar => Raw(f_getchar),
        F::Getcharmod => Raw(f_getcharmod),
        F::Getcharstr => Raw(f_getcharstr),
        F::Getcmdcomplpat => Raw(f_getcmdcomplpat),
        F::Getcmdcompltype => Raw(f_getcmdcompltype),
        F::Getcmdline => Raw(f_getcmdline),
        F::Getcmdpos => Raw(f_getcmdpos),
        F::Getcmdprompt => Raw(f_getcmdprompt),
        F::Getcmdscreenpos => Raw(f_getcmdscreenpos),
        F::Getcmdtype => Raw(f_getcmdtype),
        F::Getcompletion => Raw(f_getcompletion),
        F::Getcompletiontype => Raw(f_getcompletiontype),
        F::Getloclist => Raw(f_getloclist),
        F::Getmousepos => Raw(f_getmousepos),
        F::Getqflist => Raw(f_getqflist),
        F::Getscriptinfo => Raw(f_getscriptinfo),
        F::Glob => Raw(f_glob),
        F::Glob2regpat => Raw(f_glob2regpat),
        F::Globpath => Raw(f_globpath),
        F::Hasmapto => Raw(f_hasmapto),
        F::Histadd => Raw(f_histadd),
        F::Histdel => Raw(f_histdel),
        F::Histget => Raw(f_histget),
        F::Histnr => Raw(f_histnr),
        F::Iconv => Raw(mbyte_retired::f_iconv),
        F::Indent => Raw(f_indent),
        F::Input => Raw(f_input),
        F::Inputdialog => Raw(f_inputdialog),
        F::Inputsave => Raw(f_inputsave),
        F::Inputsecret => Raw(f_inputsecret),
        F::Keys => Raw(typval_retired::f_keys),
        F::LastBufferNr => Raw(f_last_buffer_nr),
        F::Lispindent => Raw(f_lispindent),
        F::List2blob => Raw(typval_retired::f_list2blob),
        F::Map => Raw(f_map),
        F::Maparg => Raw(f_maparg),
        F::Mapcheck => Raw(f_mapcheck),
        F::Maplist => Raw(f_maplist),
        F::Mapnew => Raw(f_mapnew),
        F::Mapset => Raw(f_mapset),
        F::Matchfuzzy => Raw(f_matchfuzzy),
        F::Matchfuzzypos => Raw(f_matchfuzzypos),
        F::Mkdir => Raw(f_mkdir),
        F::Pathshorten => Raw(f_pathshorten),
        F::Preinserted => Raw(f_preinserted),
        F::Readblob => Raw(f_readblob),
        F::Readdir => Raw(f_readdir),
        F::Readfile => Raw(f_readfile),
        F::Rename => Raw(f_rename),
        F::Resolve => Raw(f_resolve),
        F::Rpcstart => Raw(f_rpcstart),
        F::Rpcstop => Raw(f_rpcstop),
        F::Screenpos => Raw(f_screenpos),
        F::Searchcount => Raw(search_retired::f_searchcount),
        F::Setcellwidths => Raw(mbyte_retired::f_setcellwidths),
        F::Setcharsearch => Raw(f_setcharsearch),
        F::Setcmdline => Raw(f_setcmdline),
        F::Setcmdpos => Raw(f_setcmdpos),
        F::Setloclist => Raw(f_setloclist),
        F::Setqflist => Raw(f_setqflist),
        F::Simplify => Raw(f_simplify),
        F::Slice => Reads(evaluator::parser::reovim_f_slice),
        F::Sort => Raw(typval_retired::f_sort),
        F::Strcharlen => Raw(f_strcharlen),
        F::Strftime => Raw(f_strftime),
        F::String => Raw(f_string),
        F::Strptime => Raw(f_strptime),
        F::Strwidth => Raw(f_strwidth),
        F::System => Takes(|args, ret| evaluator::system::reovim_system_output(args, ret, false)),
        F::Systemlist => {
            Takes(|args, ret| evaluator::system::reovim_system_output(args, ret, true))
        }
        F::Tagfiles => Raw(f_tagfiles),
        F::Tempname => Raw(f_tempname),
        F::Termopen => Raw(f_termopen),
        F::TestGarbagecollectNow => Raw(f_test_garbagecollect_now),
        F::TestWriteListLog => Raw(f_test_write_list_log),
        F::TimerStopall => Raw(f_timer_stopall),
        F::Undofile => Raw(f_undofile),
        F::Undotree => Raw(f_undotree),
        F::Uniq => Raw(typval_retired::f_uniq),
        F::Values => Raw(typval_retired::f_values),
        F::Virtcol2col => Raw(f_virtcol2col),
        F::Wildtrigger => Raw(f_wildtrigger),
        F::Windowsversion => Raw(f_windowsversion),
        F::Writefile => Raw(f_writefile),
    }
}

static BODIES: [Body; COUNT] = {
    let mut bodies = [body(DEFINITIONS[0].function); COUNT];
    let mut place = 1;
    while place < COUNT {
        bodies[place] = body(DEFINITIONS[place].function);
        place += 1;
    }
    bodies
};

/// Lets the evaluator call the builtin functions of every crate.
pub(crate) fn install() {
    set_builtin_bodies(&BODIES);
}
