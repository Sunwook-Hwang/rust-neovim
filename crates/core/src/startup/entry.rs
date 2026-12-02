//! Owns process startup from argument validation through the VimEnter and UIEnter events.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    buffers, commands, config, early, globals_retired, main_retired as host,
    params::StartupParams as Params, remote, scan, windows,
};
use crate::{
    environment::stdpaths::appname_is_valid,
    event::server::server_init,
    upcalls::{nlua_exec_file, nlua_init, nlua_init_defaults, nlua_run_script},
    upcalls_l4_display::reovim_upcall_l4d_diff_win_options as diff_win_options,
    upcalls_l4_display::reovim_upcall_l4d_hg_init as init_highlight,
    upcalls_l4_eval::{
        reovim_upcall_l4e_e_eval_has_provider as eval_has_provider,
        reovim_upcall_l4e_e_set_reg_var as set_reg_var,
        reovim_upcall_l4e_load_plugins as load_plugins,
    },
    upcalls_l4_eval::{
        reovim_upcall_l4e_filetype_maybe_enable as filetype_maybe_enable,
        reovim_upcall_l4e_filetype_plugin_enable as filetype_plugin_enable,
    },
    upcalls_l5_cursor::{
        reovim_upcall_l5c_setmouse as setmouse, reovim_upcall_l5c_update_topline as update_topline,
    },
    upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark,
    upcalls_l5_input::reovim_upcall_l5i_nm_check_scrollbind as check_scrollbind,
    upcalls_l5_input::{
        reovim_upcall_l5i_buf_open_scriptin as open_scriptin,
        reovim_upcall_l5i_os_input_start as input_start,
        reovim_upcall_l5i_reg_default_name as get_default_register_name,
    },
    upcalls_l6_api::reovim_upcall_l6a_remote_ui_wait_for_attach as remote_ui_wait_for_attach,
    upcalls_l6_grid::reovim_upcall_l6g_comp_syn_init as ui_comp_syn_init,
    upcalls_l6_screen::{
        reovim_upcall_l6s_default_grid_alloc as default_grid_alloc,
        reovim_upcall_l6s_screenclear as screenclear,
    },
    upcalls_l6_ui::{
        reovim_upcall_l6u_cl_run as ui_client_run,
        reovim_upcall_l6u_cl_start_server as ui_client_start_server,
    },
    upcalls_l6_ui::{
        reovim_upcall_l6u_do_autocmd_uienter_all as do_autocmd_uienter_all,
        reovim_upcall_l6u_syn_maybe_enable as syn_maybe_enable,
    },
    upcalls_l8_l9::reovim_upcall_l8_shada_read_everything as shada_read_everything,
    value::window::frame::direct::{do_autochdir, win_init_size, win_new_screensize},
};
use core::ffi::{CStr, c_char, c_void};
use core::ptr;

type Argv = *mut *mut c_char;
type Window = *mut c_void;

use crate::options::option_retired::{c_set_init_2 as set_init_2, c_set_init_3 as set_init_3};
use crate::upcalls_l2::reovim_upcall_l2_shorten_fnames as shorten_fnames;
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_argv_var as set_argv_var;

const EDIT_STDIN: i32 = 2;
const EDIT_QF: i32 = 4;
const NO_BUFFERS: i32 = 1;

/// Conservative argv pre-scan for RS-021: returns `true` only when the
/// invocation is guaranteed to run as a builtin TUI client (so the server can
/// be spawned before `early_init` and client-side Lua/Steel init skipped).
/// Any non-TUI, remote, early-exit, or unrecognized flag returns `false` and
/// falls back to the standard serial `command_line_scan` path.
fn can_prespawn_tui_server(args: &[&[u8]]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        if arg == b"--" {
            return true;
        }
        if !arg.starts_with(b"-") || arg.starts_with(b"+") || arg == b"-" {
            i += 1;
            continue;
        }
        if let Some(long) = arg.strip_prefix(b"--") {
            if matches!(long, b"clean" | b"noplugin" | b"literal") {
                i += 1;
                continue;
            }
            if matches!(long, b"cmd" | b"listen" | b"startuptime") {
                if i + 1 >= args.len() {
                    return false;
                }
                i += 2;
                continue;
            }
            if long.starts_with(b"cmd=")
                || long.starts_with(b"listen=")
                || long.starts_with(b"startuptime=")
            {
                i += 1;
                continue;
            }
            return false;
        }
        // Short option cluster starting with single '-'.
        let bytes = &arg[1..];
        let mut j = 0;
        let mut consumed_next = false;
        while j < bytes.len() {
            match bytes[j] {
                b'u' | b'i' | b'c' | b'S' | b's' | b'w' | b'W' | b't' | b'q' | b'U' => {
                    if j + 1 != bytes.len() || i + 1 >= args.len() {
                        return false;
                    }
                    consumed_next = true;
                    break;
                }
                b'n' | b'R' | b'M' | b'm' | b'b' | b'd' | b'Z' | b'A' | b'H' => {
                    j += 1;
                }
                b'o' | b'O' | b'p' | b'V' => {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                }
                _ => return false,
            }
        }
        i += if consumed_next { 2 } else { 1 };
    }
    true
}

unsafe fn prespawn_tui_server(params: *mut Params) -> bool {
    unsafe {
        if !host::entry_has_terminal() {
            return false;
        }
        let argc = (*params).argc as usize;
        if argc == 0 || (*params).argv.is_null() {
            return false;
        }
        let mut arg_slices: Vec<&[u8]> = Vec::with_capacity(argc.saturating_sub(1));
        for idx in 1..argc {
            let p = *(*params).argv.add(idx);
            if p.is_null() {
                return false;
            }
            arg_slices.push(CStr::from_ptr(p).to_bytes());
        }
        if !can_prespawn_tui_server(&arg_slices) {
            return false;
        }
        let argv0 = *(*params).argv;
        let exename = if argv0.is_null() {
            c"nvim".as_ptr()
        } else {
            argv0.cast_const()
        };
        let mut exepath = [0 as c_char; host::MAXPATHL];
        early::resolve_exepath(exename, &mut exepath, true);
        *(&raw mut globals_retired::ui_client_forward_stdin).cast::<bool>() =
            !*(&raw const globals_retired::stdin_isatty).cast::<bool>();
        let channel = ui_client_start_server(exepath.as_ptr().cast(), argc, (*params).argv.cast());
        if channel == 0 {
            return false;
        }
        *(&raw mut globals_retired::ui_client_channel_id).cast::<u64>() = channel;
        host::startup_time_msg(c"ui client server spawned".as_ptr());
        true
    }
}

unsafe fn initialize(argc: i32, argv: Argv, params: *mut Params) {
    unsafe {
        if !appname_is_valid() {
            host::entry_stderr_text(c"$NVIM_APPNAME must be a name or relative path.\n".as_ptr());
            std::process::exit(1);
        }
        if argc > 1 && host::entry_equal_arg(*argv.add(1), c"-ll".as_ptr()) {
            if argc == 2 {
                host::entry_missing_lua_arg(*argv.add(1));
                std::process::exit(1);
            }
            nlua_run_script(argv.cast(), argc, 3);
        }
        early::init_params(params, argc, argv);
        super::init_startuptime((*params).argc, (*params).argv.cast());
        for i in 1..(*params).argc {
            if host::entry_equal_arg(*(*params).argv.add(i as usize), c"--clean".as_ptr()) {
                (*params).clean = true;
                break;
            }
        }
        host::event_init();
        super::check_and_set_isatty();
        let prespawned = prespawn_tui_server(params);
        host::early_init(params);
        if !prespawned {
            #[cfg(feature = "steel")]
            crate::upcalls_l8_l9::register_steel_editor_hooks();
        }
        set_argv_var(argv.cast(), argc);
        scan::command_line_scan(params);
        early::set_argf_var();
        if !prespawned {
            #[cfg(feature = "steel")]
            {
                let steel_mode = config::is_steel_startup(params);
                crate::runtime::steel_loader::set_steel_startup_mode(steel_mode);
                if steel_mode {
                    crate::script::lua_abi::defer_lua_init(argv.cast(), argc, (*params).lua_arg0);
                } else {
                    nlua_init(argv.cast(), argc, (*params).lua_arg0);
                    host::startup_time_msg(c"init lua interpreter".as_ptr());
                }
            }
            #[cfg(not(feature = "steel"))]
            {
                nlua_init(argv.cast(), argc, (*params).lua_arg0);
                host::startup_time_msg(c"init lua interpreter".as_ptr());
            }
        }
    }
}

unsafe fn connect(argc: i32, argv: Argv, params: *mut Params) -> *mut c_char {
    unsafe {
        if *(&raw const globals_retired::embedded_mode).cast::<bool>()
            && !host::entry_stdio_channel()
        {
            std::process::abort();
        }
        let fname = if host::entry_has_files() {
            early::get_fname()
        } else {
            ptr::null_mut()
        };
        if *(&raw const globals_retired::recoverymode).cast::<bool>() && fname.is_null() {
            *(&raw mut globals_retired::headless_mode).cast::<bool>() = true;
        }
        let builtin = host::entry_has_terminal()
            && !*(&raw const globals_retired::headless_mode).cast::<bool>()
            && !*(&raw const globals_retired::embedded_mode).cast::<bool>()
            && !*(&raw const globals_retired::silent_mode).cast::<bool>();
        if (*params).remote != 0 {
            remote::remote_request(
                params,
                (*params).remote,
                (*params).server_addr,
                argc,
                argv,
                builtin,
            );
        }
        if builtin && *(&raw const globals_retired::ui_client_channel_id).cast::<u64>() == 0 {
            *(&raw mut globals_retired::ui_client_forward_stdin).cast::<bool>() =
                !*(&raw const globals_retired::stdin_isatty).cast::<bool>();
            let channel = ui_client_start_server(
                host::entry_program_path().cast(),
                (*params).argc as usize,
                (*params).argv.cast(),
            );
            if channel == 0 {
                host::entry_stderr_text(c"Failed to start Nvim server!\n".as_ptr());
                host::os_exit(1);
            }
            *(&raw mut globals_retired::ui_client_channel_id).cast::<u64>() = channel;
        }
        if *(&raw const globals_retired::ui_client_channel_id).cast::<u64>() != 0 {
            ui_client_run();
        }
        debug_assert!(
            *(&raw const globals_retired::ui_client_channel_id).cast::<u64>() == 0 && !builtin
        );
        if !server_init((*params).listen_addr.cast()) {
            host::entry_server_error();
        }
        host::startup_time_msg(c"expanding arguments".as_ptr());
        fname
    }
}

unsafe fn prepare_screen(params: *mut Params) -> bool {
    unsafe {
        if (*params).diff_mode != 0 && (*params).window_count == -1 {
            (*params).window_count = 0;
        }
        *(&raw mut globals_retired::RedrawingDisabled).cast::<i32>() += 1;
        host::entry_unbuffer_stdout();
        *(&raw mut globals_retired::full_screen).cast::<bool>() =
            !*(&raw const globals_retired::silent_mode).cast::<bool>();
        win_init_size();
        if (*params).diff_mode != 0 {
            host::entry_diff_first_window();
        }
        host::entry_set_message_row();
        default_grid_alloc();
        set_init_2(*(&raw const globals_retired::headless_mode).cast::<bool>());
        host::startup_time_msg(c"inits 2".as_ptr());
        *(&raw mut globals_retired::msg_scroll).cast::<i32>() = 1;
        *(&raw mut globals_retired::no_wait_return).cast::<i32>() = 1;
        init_highlight(true, false);
        ui_comp_syn_init();
        host::startup_time_msg(c"init highlight".as_ptr());
        *(&raw mut globals_retired::debug_break_level).cast::<i32>() =
            (*params).use_debug_break_level;
        if !*(&raw const globals_retired::stdin_isatty).cast::<bool>()
            && !(*params).input_istext
            && *(&raw const globals_retired::silent_mode).cast::<bool>()
            && *(&raw const globals_retired::exmode_active).cast::<bool>()
        {
            input_start();
        }
        let remote = *(&raw const globals_retired::embedded_mode).cast::<bool>()
            && !*(&raw const globals_retired::headless_mode).cast::<bool>();
        if remote {
            host::startup_time_msg(c"waiting for UI".as_ptr());
            remote_ui_wait_for_attach();
            host::startup_time_msg(c"done waiting for UI".as_ptr());
            host::entry_save_window_height();
        }
        *(&raw mut globals_retired::starting).cast::<i32>() = NO_BUFFERS;
        screenclear();
        win_new_screensize();
        host::startup_time_msg(c"clear screen".as_ptr());
        remote
    }
}

unsafe fn configure(params: *mut Params, fname: *mut c_char) {
    unsafe {
        if super::edit_stdin_params(params) {
            (*params).edit_type = EDIT_STDIN;
        }
        if !(*params).scriptin.is_null() && !open_scriptin((*params).scriptin.cast()) {
            host::os_exit(2);
        }
        if !(*params).scriptout.is_null()
            && !host::entry_open_script_output((*params).scriptout, (*params).scriptout_append)
        {
            host::entry_script_output_error((*params).scriptout);
            host::os_exit(2);
        }
        #[cfg(feature = "steel")]
        {
            if crate::runtime::steel_loader::is_steel_startup_mode() {
                crate::script::steel_hooks::init_defaults();
            } else {
                nlua_init_defaults();
            }
        }
        #[cfg(not(feature = "steel"))]
        nlua_init_defaults();
        host::startup_time_msg(c"init default mappings & autocommands".as_ptr());
        let none = !(*params).use_vimrc.is_null() && CStr::from_ptr((*params).use_vimrc) == c"NONE";
        if none {
            *(&raw mut globals_retired::p_lpl).cast::<i32>() = i32::from((*params).clean);
        }
        commands::exe_pre_commands(params);
        if !none || (*params).clean {
            filetype_plugin_enable();
        }
        config::source_startup_scripts(params);
        if !none || (*params).clean {
            filetype_maybe_enable();
            syn_maybe_enable();
        }
        host::entry_mark_init();
        load_plugins();
        (*params).window_layout =
            super::set_window_layout((*params).diff_mode != 0, (*params).window_layout);
        if *(&raw const globals_retired::recoverymode).cast::<bool>() && fname.is_null() {
            host::entry_list_swap_files();
            host::os_exit(0);
        }
        set_init_3();
        host::startup_time_msg(c"inits 3".as_ptr());
        if (*params).no_swap_file != 0 {
            *(&raw mut globals_retired::p_uc).cast::<i64>() = 0;
        }
        if *(&raw const globals_retired::silent_mode).cast::<bool>() {
            *(&raw mut globals_retired::p_ut).cast::<i64>() = 1;
        }
        let p_shada = *(&raw const globals_retired::p_shada).cast::<*const c_char>();
        if *p_shada != 0 {
            shada_read_everything(ptr::null(), false, true);
            host::startup_time_msg(c"reading ShaDa".as_ptr());
        }
        if host::entry_oldfiles_missing() {
            host::entry_init_oldfiles();
        }
        buffers::handle_quickfix((*params).edit_type, (*params).use_ef);
    }
}

unsafe fn open_buffers(params: *mut Params) {
    unsafe {
        *(&raw mut globals_retired::starting).cast::<i32>() = NO_BUFFERS;
        *(&raw mut globals_retired::no_wait_return).cast::<i32>() = 0;
        if !*(&raw const globals_retired::exmode_active).cast::<bool>() {
            *(&raw mut globals_retired::msg_scroll).cast::<i32>() = 0;
        }
        if (*params).edit_type == EDIT_STDIN
            && !*(&raw const globals_retired::recoverymode).cast::<bool>()
        {
            buffers::read_stdin();
        }
        setmouse();
        host::entry_redraw_window();
        *(&raw mut globals_retired::no_wait_return).cast::<i32>() = 1;
        windows::create_windows(params);
        host::startup_time_msg(c"opening buffers".as_ptr());
        host::entry_clear_swap_command();
        if *(&raw const globals_retired::exmode_active).cast::<bool>() {
            host::entry_last_line();
        }
        host::entry_buf_enter();
        host::startup_time_msg(c"BufEnter autocommands".as_ptr());
        setpcmark();
        if (*params).edit_type == EDIT_QF {
            host::entry_first_error();
            host::startup_time_msg(c"jump to first error".as_ptr());
        }
        windows::edit_buffers(params);
        if (*params).diff_mode != 0 {
            let mut win = *(&raw const globals_retired::firstwin).cast::<Window>();
            while !win.is_null() {
                if host::entry_diff_window_valid(win) {
                    diff_win_options(win, true);
                }
                win = host::entry_next_window(win);
            }
        }
        shorten_fnames(0);
        buffers::handle_tag((*params).tagname);
        if (*params).n_commands > 0 {
            commands::exe_commands(params);
        }
    }
}

unsafe fn enter(params: *mut Params, remote: bool) {
    unsafe {
        *(&raw mut globals_retired::starting).cast::<i32>() = 0;
        *(&raw mut globals_retired::RedrawingDisabled).cast::<i32>() = 0;
        host::entry_redraw_all();
        *(&raw mut globals_retired::no_wait_return).cast::<i32>() = 0;
        do_autochdir();
        host::entry_vim_enter();
        host::startup_time_msg(c"VimEnter autocommands".as_ptr());
        #[cfg(feature = "steel")]
        crate::allocation::release_startup_heap();
        if remote {
            do_autocmd_uienter_all();
            host::startup_time_msg(c"UIEnter autocommands".as_ptr());
        }
        set_reg_var(get_default_register_name());
        if host::entry_scrollbound_diff() {
            update_topline(*(&raw const globals_retired::curwin).cast::<Window>());
            check_scrollbind(0, 0);
            host::startup_time_msg(c"diff scrollbinding".as_ptr());
        }
        if *(&raw const globals_retired::restart_edit).cast::<i32>() != 0 {
            host::entry_stuff_nop();
        }
        if host::entry_unnamed_clipboard() {
            eval_has_provider(c"clipboard".as_ptr().cast(), false);
        }
        if !(*params).luaf.is_null() {
            *(&raw mut globals_retired::msg_scroll).cast::<i32>() = 1;
            let ok = nlua_exec_file((*params).luaf.cast());
            host::startup_time_msg(c"executing Lua -l script".as_ptr());
            if *(&raw const globals_retired::msg_didout).cast::<bool>() {
                crate::message::msg_putchar(i32::from(b'\n'));
                *(&raw mut globals_retired::msg_didout).cast::<bool>() = false;
            }
            super::getout(i32::from(!ok));
        }
        if super::build_cache_mode() {
            // Quit from the main loop, after work that VimEnter deferred with timer_start(0).
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                c"call timer_start(0, {-> execute('qa!')})".as_ptr().cast(),
            );
        }
    }
}

pub(super) unsafe fn main_entry(argc: i32, argv: Argv, params: *mut Params) {
    unsafe {
        #[cfg(feature = "steel")]
        crate::allocation::purge_freed_heap_immediately();
        initialize(argc, argv, params);
        let fname = connect(argc, argv, params);
        let remote = prepare_screen(params);
        configure(params, fname);
        open_buffers(params);
        enter(params, remote);
    }
}

#[cfg(test)]
mod tests {
    use super::can_prespawn_tui_server;

    #[test]
    fn prespawn_accepts_safe_tui_invocations() {
        assert!(can_prespawn_tui_server(&[]));
        assert!(can_prespawn_tui_server(&[b"--clean", b"+qa!"]));
        assert!(can_prespawn_tui_server(&[
            b"--clean",
            b"--startuptime",
            b"/tmp/st.log",
            b"foo.rs",
        ]));
        assert!(can_prespawn_tui_server(&[
            b"-u", b"NONE", b"-i", b"NONE", b"-nR", b"-o2", b"a.txt"
        ]));
        assert!(can_prespawn_tui_server(&[b"--", b"--headless"]));
        assert!(can_prespawn_tui_server(&[b"-"]));
    }

    #[test]
    fn prespawn_rejects_non_tui_remote_or_unknown_flags() {
        for bad in [
            &[b"--headless" as &[u8]][..],
            &[b"--embed"],
            &[b"--version"],
            &[b"--help"],
            &[b"--api-info"],
            &[b"--server", b"/tmp/sock"],
            &[b"--remote", b"foo.txt"],
            &[b"--remote-ui"],
            &[b"-es"],
            &[b"-Es"],
            &[b"-l", b"script.lua"],
            &[b"-v"],
            &[b"-h"],
            &[b"-r"],
            &[b"--unknown-flag"],
            &[b"-u"],
            &[b"--startuptime"],
        ] {
            assert!(!can_prespawn_tui_server(bad), "should reject {bad:?}");
        }
    }
}
