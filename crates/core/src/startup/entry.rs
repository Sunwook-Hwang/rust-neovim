//! Owns process startup from argument validation through the VimEnter and UIEnter events.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    buffers, commands, config, early, main_retired as host, params::StartupParams as Params,
    remote, scan, windows,
};
use crate::{
    api::ui::remote_ui_wait_for_attach,
    command::settings::{filetype_maybe_enable, filetype_plugin_enable},
    compositor::ui_comp_syn_init,
    cursor::{mouse::setmouse, viewport::scroll::update_topline},
    diff::windows::diff_win_options,
    environment::stdpaths::appname_is_valid,
    event::server::server_init,
    highlight_group::init_highlight,
    input::{buffer::open_scriptin, os::input_start, register::get_default_register_name},
    lua::converter::executor::{nlua_exec_file, nlua_init, nlua_init_defaults, nlua_run_script},
    runtime::pack::load_plugins,
    screen::{default_grid_alloc, screenclear},
    shada::shada_read_everything,
    syntax::direct::syn_maybe_enable,
    ui::do_autocmd_uienter_all,
    value::{
        expression::evaluator::{parser::direct::set_reg_var, provider::direct::eval_has_provider},
        marks::direct::setpcmark,
        normal_mode::scrollbind::direct::check_scrollbind,
        window::frame::direct::{do_autochdir, win_init_size, win_new_screensize},
    },
};
use core::ffi::{CStr, c_char, c_void};
use core::ptr;

type Argv = *mut *mut c_char;
type Window = *mut c_void;

unsafe extern "C" {
    static mut embedded_mode: bool;
    static mut headless_mode: bool;
    static mut silent_mode: bool;
    static mut recoverymode: bool;
    static mut stdin_isatty: bool;
    static mut exmode_active: bool;
    static mut ui_client_channel_id: u64;
    static mut ui_client_forward_stdin: bool;
    static mut RedrawingDisabled: i32;
    static mut full_screen: bool;
    static mut msg_scroll: i32;
    static mut no_wait_return: i32;
    static mut debug_break_level: i32;
    static mut starting: i32;
    static mut p_lpl: i32;
    static mut p_uc: i64;
    static mut p_ut: i64;
    static mut p_shada: *const c_char;
    static mut firstwin: Window;
    static mut curwin: Window;
    static mut restart_edit: i32;
    static mut msg_didout: bool;

    fn set_argv_var(argv: Argv, argc: i32);
    fn ui_client_start_server(exe: *const c_char, argc: usize, argv: Argv) -> u64;
    fn ui_client_run() -> !;
    fn set_init_2(headless: bool);
    fn set_init_3();
    fn shorten_fnames(force: i32);
    fn exit(code: i32) -> !;
    fn abort() -> !;
}

const EDIT_STDIN: i32 = 2;
const EDIT_QF: i32 = 4;
const NO_BUFFERS: i32 = 1;

unsafe fn initialize(argc: i32, argv: Argv, params: *mut Params) {
    unsafe {
        if !appname_is_valid() {
            host::entry_stderr_text(c"$NVIM_APPNAME must be a name or relative path.\n".as_ptr());
            exit(1);
        }
        if argc > 1 && host::entry_equal_arg(*argv.add(1), c"-ll".as_ptr()) {
            if argc == 2 {
                host::entry_missing_lua_arg(*argv.add(1));
                exit(1);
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
        host::early_init(params);
        set_argv_var(argv, argc);
        super::check_and_set_isatty();
        scan::command_line_scan(params);
        early::set_argf_var();
        nlua_init(argv.cast(), argc, (*params).lua_arg0);
        host::startup_time_msg(c"init lua interpreter".as_ptr());
    }
}

unsafe fn connect(argc: i32, argv: Argv, params: *mut Params) -> *mut c_char {
    unsafe {
        if embedded_mode && !host::entry_stdio_channel() {
            abort();
        }
        let fname = if host::entry_has_files() {
            early::get_fname()
        } else {
            ptr::null_mut()
        };
        if recoverymode && fname.is_null() {
            headless_mode = true;
        }
        let builtin =
            host::entry_has_terminal() && !headless_mode && !embedded_mode && !silent_mode;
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
        if builtin && ui_client_channel_id == 0 {
            ui_client_forward_stdin = !stdin_isatty;
            let channel = ui_client_start_server(
                host::entry_program_path(),
                (*params).argc as usize,
                (*params).argv,
            );
            if channel == 0 {
                host::entry_stderr_text(c"Failed to start Nvim server!\n".as_ptr());
                host::os_exit(1);
            }
            ui_client_channel_id = channel;
        }
        if ui_client_channel_id != 0 {
            ui_client_run();
        }
        debug_assert!(ui_client_channel_id == 0 && !builtin);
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
        RedrawingDisabled += 1;
        host::entry_unbuffer_stdout();
        full_screen = !silent_mode;
        win_init_size();
        if (*params).diff_mode != 0 {
            host::entry_diff_first_window();
        }
        host::entry_set_message_row();
        default_grid_alloc();
        set_init_2(headless_mode);
        host::startup_time_msg(c"inits 2".as_ptr());
        msg_scroll = 1;
        no_wait_return = 1;
        init_highlight(true, false);
        ui_comp_syn_init();
        host::startup_time_msg(c"init highlight".as_ptr());
        debug_break_level = (*params).use_debug_break_level;
        if !stdin_isatty && !(*params).input_istext && silent_mode && exmode_active {
            input_start();
        }
        let remote = embedded_mode && !headless_mode;
        if remote {
            host::startup_time_msg(c"waiting for UI".as_ptr());
            remote_ui_wait_for_attach();
            host::startup_time_msg(c"done waiting for UI".as_ptr());
            host::entry_save_window_height();
        }
        starting = NO_BUFFERS;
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
        nlua_init_defaults();
        host::startup_time_msg(c"init default mappings & autocommands".as_ptr());
        let none = !(*params).use_vimrc.is_null() && CStr::from_ptr((*params).use_vimrc) == c"NONE";
        if none {
            p_lpl = i32::from((*params).clean);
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
        if recoverymode && fname.is_null() {
            host::entry_list_swap_files();
            host::os_exit(0);
        }
        set_init_3();
        host::startup_time_msg(c"inits 3".as_ptr());
        if (*params).no_swap_file != 0 {
            p_uc = 0;
        }
        if silent_mode {
            p_ut = 1;
        }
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
        starting = NO_BUFFERS;
        no_wait_return = 0;
        if !exmode_active {
            msg_scroll = 0;
        }
        if (*params).edit_type == EDIT_STDIN && !recoverymode {
            buffers::read_stdin();
        }
        setmouse();
        host::entry_redraw_window();
        no_wait_return = 1;
        windows::create_windows(params);
        host::startup_time_msg(c"opening buffers".as_ptr());
        host::entry_clear_swap_command();
        if exmode_active {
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
            let mut win = firstwin;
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
        starting = 0;
        RedrawingDisabled = 0;
        host::entry_redraw_all();
        no_wait_return = 0;
        do_autochdir();
        host::entry_vim_enter();
        host::startup_time_msg(c"VimEnter autocommands".as_ptr());
        if remote {
            do_autocmd_uienter_all();
            host::startup_time_msg(c"UIEnter autocommands".as_ptr());
        }
        set_reg_var(get_default_register_name());
        if host::entry_scrollbound_diff() {
            update_topline(curwin);
            check_scrollbind(0, 0);
            host::startup_time_msg(c"diff scrollbinding".as_ptr());
        }
        if restart_edit != 0 {
            host::entry_stuff_nop();
        }
        if host::entry_unnamed_clipboard() {
            eval_has_provider(c"clipboard".as_ptr().cast(), false);
        }
        if !(*params).luaf.is_null() {
            msg_scroll = 1;
            let ok = nlua_exec_file((*params).luaf.cast());
            host::startup_time_msg(c"executing Lua -l script".as_ptr());
            if msg_didout {
                crate::message::msg_putchar(i32::from(b'\n'));
                msg_didout = false;
            }
            super::getout(i32::from(!ok));
        }
    }
}

pub(super) unsafe fn main_entry(argc: i32, argv: Argv, params: *mut Params) {
    unsafe {
        initialize(argc, argv, params);
        let fname = connect(argc, argv, params);
        let remote = prepare_screen(params);
        configure(params, fname);
        open_buffers(params);
        enter(params, remote);
    }
}
