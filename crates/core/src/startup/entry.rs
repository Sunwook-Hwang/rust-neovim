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
use reovim_base::typed_refs::{LiveWindow, win};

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
/// be spawned before `early_init` and client-side Lua init skipped).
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

fn prespawn_tui_server(params: &Params) -> bool {
    if !host::entry_has_terminal() {
        return false;
    }
    let argc = params.argc as usize;
    if argc == 0 || params.argv.is_null() {
        return false;
    }
    // SAFETY: Caller passes `params` with valid OS `argv[0..argc]` C strings on the main thread.
    let argv_slice = unsafe { core::slice::from_raw_parts(params.argv, argc) };
    let mut arg_slices: Vec<&[u8]> = Vec::with_capacity(argc.saturating_sub(1));
    for &p in &argv_slice[1..] {
        if p.is_null() {
            return false;
        }
        // SAFETY: Non-null `argv` entry is a valid NUL-terminated C string.
        arg_slices.push(unsafe { CStr::from_ptr(p) }.to_bytes());
    }
    if !can_prespawn_tui_server(&arg_slices) {
        return false;
    }
    let argv0 = argv_slice[0];
    let exename = if argv0.is_null() {
        c"nvim".as_ptr()
    } else {
        argv0.cast_const()
    };
    let mut exepath = [0 as c_char; host::MAXPATHL];
    // SAFETY: `exename` is a valid NUL-terminated C string and `exepath` is writable.
    unsafe { early::resolve_exepath(exename, &mut exepath, true) };
    // SAFETY: Main-thread write to global `ui_client_forward_stdin`.
    unsafe {
        *globals_retired::ui_client_forward_stdin
            .get()
            .cast::<bool>() = !reovim_base::editor_globals::stdin_isatty();
    }
    // SAFETY: `exepath` is NUL-terminated and `params.argv[0..argc]` is valid.
    let channel =
        unsafe { ui_client_start_server(exepath.as_ptr().cast(), argc, params.argv.cast()) };
    if channel == 0 {
        return false;
    }
    // SAFETY: Main-thread write to global `ui_client_channel_id`.
    unsafe {
        *globals_retired::ui_client_channel_id.get().cast::<u64>() = channel;
    }
    host::startup_time_msg(c"ui client server spawned");
    true
}

unsafe fn initialize(argc: i32, argv: Argv, params: &mut Params) {
    // SAFETY: Caller passes valid OS `argc`/`argv` on the main thread.
    unsafe {
        if !appname_is_valid() {
            host::entry_stderr_text(c"$NVIM_APPNAME must be a name or relative path.\n");
            std::process::exit(1);
        }
        if argc > 1
            && CStr::from_ptr(*argv.add(1))
                .to_bytes()
                .eq_ignore_ascii_case(b"-ll")
        {
            if argc == 2 {
                host::entry_missing_lua_arg(*argv.add(1));
                std::process::exit(1);
            }
            nlua_run_script(argv.cast(), argc, 3);
        }
        early::init_params(params, argc, argv);
        super::init_startuptime(params.argc, params.argv.cast());
        for i in 1..params.argc {
            if CStr::from_ptr(*params.argv.add(i as usize))
                .to_bytes()
                .eq_ignore_ascii_case(b"--clean")
            {
                params.clean = true;
                break;
            }
        }
        host::event_init();
        super::check_and_set_isatty();
        let prespawned = prespawn_tui_server(params);
        host::early_init(Some(params));
        set_argv_var(argv.cast(), argc);
        scan::command_line_scan(params);
        early::set_argf_var();
        if !prespawned {
            nlua_init(argv.cast(), argc, params.lua_arg0);
            host::startup_time_msg(c"init lua interpreter");
        }
    }
}

unsafe fn connect(argc: i32, argv: Argv, params: &mut Params) -> *mut c_char {
    // SAFETY: Caller passes valid OS `argc`/`argv` and scanned `StartupParams` on the main thread.
    unsafe {
        if reovim_base::editor_globals::embedded_mode() && !host::entry_stdio_channel() {
            std::process::abort();
        }
        let fname = if host::entry_has_files() {
            early::get_fname()
        } else {
            ptr::null_mut()
        };
        if *globals_retired::recoverymode
            .get()
            .cast_const()
            .cast::<bool>()
            && fname.is_null()
        {
            reovim_base::editor_globals::set_headless_mode(true);
        }
        let builtin = host::entry_has_terminal()
            && !reovim_base::editor_globals::headless_mode()
            && !reovim_base::editor_globals::embedded_mode()
            && !reovim_base::editor_globals::silent_mode();
        if params.remote != 0 {
            let remote_idx = params.remote;
            let server_addr = params.server_addr;
            remote::remote_request(params, remote_idx, server_addr, argc, argv, builtin);
        }
        if builtin
            && *globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>()
                == 0
        {
            *globals_retired::ui_client_forward_stdin
                .get()
                .cast::<bool>() = !reovim_base::editor_globals::stdin_isatty();
            let channel = ui_client_start_server(
                host::entry_program_path().cast(),
                params.argc as usize,
                params.argv.cast(),
            );
            if channel == 0 {
                host::entry_stderr_text(c"Failed to start Nvim server!\n");
                host::os_exit(1);
            }
            *globals_retired::ui_client_channel_id.get().cast::<u64>() = channel;
        }
        if *globals_retired::ui_client_channel_id
            .get()
            .cast_const()
            .cast::<u64>()
            != 0
        {
            ui_client_run();
        }
        debug_assert!(
            *globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>()
                == 0
                && !builtin
        );
        if !server_init(params.listen_addr.cast()) {
            host::entry_server_error();
        }
        host::startup_time_msg(c"expanding arguments");
        fname
    }
}

fn prepare_screen(params: &mut Params) -> bool {
    // SAFETY: Runs on the editor main thread during startup screen initialization.
    unsafe {
        if params.diff_mode != 0 && params.window_count == -1 {
            params.window_count = 0;
        }
        *globals_retired::RedrawingDisabled.get().cast::<i32>() += 1;
        host::entry_unbuffer_stdout();
        reovim_base::editor_globals::set_full_screen(!reovim_base::editor_globals::silent_mode());
        win_init_size();
        if params.diff_mode != 0 {
            host::entry_diff_first_window();
        }
        host::entry_set_message_row();
        default_grid_alloc();
        set_init_2(reovim_base::editor_globals::headless_mode());
        host::startup_time_msg(c"inits 2");
        reovim_base::editor_globals::set_msg_scroll(1);
        *globals_retired::no_wait_return.get().cast::<i32>() = 1;
        init_highlight(true, false);
        ui_comp_syn_init();
        host::startup_time_msg(c"init highlight");
        reovim_base::editor_globals::set_debug_break_level(params.use_debug_break_level);
        if !reovim_base::editor_globals::stdin_isatty()
            && !params.input_istext
            && reovim_base::editor_globals::silent_mode()
            && reovim_base::editor_globals::exmode_active()
        {
            input_start();
        }
        let remote = reovim_base::editor_globals::embedded_mode()
            && !reovim_base::editor_globals::headless_mode();
        if remote {
            host::startup_time_msg(c"waiting for UI");
            remote_ui_wait_for_attach();
            host::startup_time_msg(c"done waiting for UI");
            host::entry_save_window_height();
        }
        *globals_retired::starting.get().cast::<i32>() = NO_BUFFERS;
        screenclear();
        win_new_screensize();
        host::startup_time_msg(c"clear screen");
        remote
    }
}

fn configure(params: &mut Params, has_fname: bool) {
    if super::edit_stdin_params(params) {
        params.edit_type = EDIT_STDIN;
    }
    if !params.scriptin.is_null() {
        // SAFETY: Non-null `params.scriptin` is a valid NUL-terminated path from CLI scan.
        if !unsafe { open_scriptin(params.scriptin.cast()) } {
            // SAFETY: Terminates the process on unreadable `-s` script input.
            unsafe { host::os_exit(2) };
        }
    }
    if !params.scriptout.is_null() {
        // SAFETY: Non-null `params.scriptout` is a valid NUL-terminated path from CLI scan.
        if !unsafe { host::entry_open_script_output(params.scriptout, params.scriptout_append) } {
            // SAFETY: Non-null `params.scriptout` is a valid NUL-terminated path from CLI scan.
            unsafe { host::entry_script_output_error(params.scriptout) };
            // SAFETY: Terminates the process on unwritable `-w`/`-W` script output.
            unsafe { host::os_exit(2) };
        }
    }
    // SAFETY: Main-thread startup initialization of default Lua mappings and autocommands.
    unsafe { nlua_init_defaults() };
    host::startup_time_msg(c"init default mappings & autocommands");
    // SAFETY: Non-null `params.use_vimrc` is a valid NUL-terminated C string from CLI scan.
    let none =
        !params.use_vimrc.is_null() && unsafe { CStr::from_ptr(params.use_vimrc) } == c"NONE";
    if none {
        // SAFETY: Main-thread write to global `p_lpl` option.
        unsafe { *globals_retired::p_lpl.get().cast::<i32>() = i32::from(params.clean) };
    }
    commands::exe_pre_commands(params);
    if !none || params.clean {
        // SAFETY: Main-thread startup enable of filetype plugins.
        unsafe { filetype_plugin_enable() };
    }
    config::source_startup_scripts(params);
    if !none || params.clean {
        // SAFETY: Main-thread startup enable of filetype and syntax highlighting.
        unsafe {
            filetype_maybe_enable();
            syn_maybe_enable();
        }
    }
    host::entry_mark_init();
    // SAFETY: Main-thread startup plugin loading.
    unsafe { load_plugins() };
    params.window_layout = super::set_window_layout(params.diff_mode != 0, params.window_layout);
    // SAFETY: Main-thread read of global `recoverymode`.
    let recovery = unsafe {
        *globals_retired::recoverymode
            .get()
            .cast_const()
            .cast::<bool>()
    };
    if recovery && !has_fname {
        host::entry_list_swap_files();
        // SAFETY: Terminates the process after listing swap files in recovery mode.
        unsafe { host::os_exit(0) };
    }
    // SAFETY: Main-thread startup phase 3 initialization.
    unsafe { set_init_3() };
    host::startup_time_msg(c"inits 3");
    if params.no_swap_file != 0 {
        // SAFETY: Main-thread write to global `p_uc` option.
        unsafe { *globals_retired::p_uc.get().cast::<i64>() = 0 };
    }
    if reovim_base::editor_globals::silent_mode() {
        // SAFETY: Main-thread write to global `p_ut` option.
        unsafe { *globals_retired::p_ut.get().cast::<i64>() = 1 };
    }
    // SAFETY: Main-thread read of global `p_shada` C string option.
    let read_shada = unsafe {
        let p_shada = *globals_retired::p_shada
            .get()
            .cast_const()
            .cast::<*const c_char>();
        *p_shada != 0
    };
    if read_shada {
        // SAFETY: Main-thread startup ShaDa read.
        unsafe { shada_read_everything(ptr::null(), false, true) };
        host::startup_time_msg(c"reading ShaDa");
    }
    if host::entry_oldfiles_missing() {
        host::entry_init_oldfiles();
    }
    // SAFETY: Non-null `params.use_ef` is a valid NUL-terminated C string from CLI scan.
    let use_ef = (!params.use_ef.is_null()).then(|| unsafe { CStr::from_ptr(params.use_ef) });
    buffers::handle_quickfix(params.edit_type, use_ef);
}

fn open_buffers(params: &mut Params) {
    // SAFETY: Main-thread writes to startup globals `starting` and `no_wait_return`.
    unsafe {
        *globals_retired::starting.get().cast::<i32>() = NO_BUFFERS;
        *globals_retired::no_wait_return.get().cast::<i32>() = 0;
    }
    if !reovim_base::editor_globals::exmode_active() {
        reovim_base::editor_globals::set_msg_scroll(0);
    }
    // SAFETY: Main-thread read of global `recoverymode`.
    let recovery = unsafe {
        *globals_retired::recoverymode
            .get()
            .cast_const()
            .cast::<bool>()
    };
    if params.edit_type == EDIT_STDIN && !recovery {
        buffers::read_stdin();
    }
    // SAFETY: Main-thread startup mouse initialization.
    unsafe { setmouse() };
    host::entry_redraw_window();
    // SAFETY: Main-thread write to global `no_wait_return`.
    unsafe { *globals_retired::no_wait_return.get().cast::<i32>() = 1 };
    windows::create_windows(params);
    host::startup_time_msg(c"opening buffers");
    host::entry_clear_swap_command();
    if reovim_base::editor_globals::exmode_active() {
        host::entry_last_line();
    }
    host::entry_buf_enter();
    host::startup_time_msg(c"BufEnter autocommands");
    // SAFETY: Main-thread startup mark initialization.
    unsafe { setpcmark() };
    if params.edit_type == EDIT_QF {
        host::entry_first_error();
        host::startup_time_msg(c"jump to first error");
    }
    windows::edit_buffers(params);
    if params.diff_mode != 0 {
        // SAFETY: Main-thread traversal of live `firstwin` window list.
        unsafe {
            let mut win_ptr = *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<Window>();
            while let Some(win_ref) = LiveWindow::from_raw(win_ptr) {
                if win_ref.read(win::ARG_IDX_INVALID) == 0 {
                    diff_win_options(win_ref.as_ptr(), true);
                }
                win_ptr = win_ref.read(win::NEXT);
            }
        }
    }
    // SAFETY: Main-thread startup buffer filename shortening.
    unsafe { shorten_fnames(0) };
    // SAFETY: Non-null `params.tagname` is a valid NUL-terminated C string from CLI scan.
    let tagname = (!params.tagname.is_null()).then(|| unsafe { CStr::from_ptr(params.tagname) });
    buffers::handle_tag(tagname);
    if params.n_commands > 0 {
        commands::exe_commands(params);
    }
}

fn enter(params: &Params, remote: bool) {
    // SAFETY: Main-thread writes to startup globals `starting` and `RedrawingDisabled`.
    unsafe {
        *globals_retired::starting.get().cast::<i32>() = 0;
        *globals_retired::RedrawingDisabled.get().cast::<i32>() = 0;
    }
    host::entry_redraw_all();
    // SAFETY: Main-thread write to global `no_wait_return` and autochdir hook.
    unsafe {
        *globals_retired::no_wait_return.get().cast::<i32>() = 0;
        do_autochdir();
    }
    host::entry_vim_enter();
    host::startup_time_msg(c"VimEnter autocommands");
    crate::allocation::release_startup_heap();
    if remote {
        // SAFETY: Main-thread UIEnter autocommand dispatch.
        unsafe { do_autocmd_uienter_all() };
        host::startup_time_msg(c"UIEnter autocommands");
    }
    // SAFETY: Main-thread default register variable setup.
    unsafe { set_reg_var(get_default_register_name()) };
    if host::entry_scrollbound_diff() {
        // SAFETY: Main-thread scrollbind update on live `curwin`.
        unsafe {
            update_topline(*globals_retired::curwin.get().cast_const().cast::<Window>());
            check_scrollbind(0, 0);
        }
        host::startup_time_msg(c"diff scrollbinding");
    }
    if reovim_base::editor_globals::restart_edit() != 0 {
        host::entry_stuff_nop();
    }
    if host::entry_unnamed_clipboard() {
        // SAFETY: Static NUL-terminated provider name on the main thread.
        unsafe { eval_has_provider(c"clipboard".as_ptr().cast(), false) };
    }
    if !params.luaf.is_null() {
        reovim_base::editor_globals::set_msg_scroll(1);
        // SAFETY: Non-null `params.luaf` is a valid NUL-terminated path from CLI scan.
        let ok = unsafe { nlua_exec_file(params.luaf.cast()) };
        host::startup_time_msg(c"executing Lua -l script");
        if reovim_base::editor_globals::msg_didout() {
            // SAFETY: Main-thread newline flush after `-l` Lua script output.
            unsafe { crate::message::msg_putchar(i32::from(b'\n')) };
            reovim_base::editor_globals::set_msg_didout(false);
        }
        // SAFETY: Main-thread exit with `-l` Lua script status.
        unsafe { super::getout(i32::from(!ok)) };
    }
}

pub(super) unsafe fn main_entry(argc: i32, argv: Argv, params: &mut Params) {
    crate::allocation::configure_startup_allocator();
    // SAFETY: Caller passes valid OS `argc`/`argv` on the main thread.
    let fname = unsafe {
        initialize(argc, argv, params);
        connect(argc, argv, params)
    };
    let remote = prepare_screen(params);
    configure(params, !fname.is_null());
    open_buffers(params);
    enter(params, remote);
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
