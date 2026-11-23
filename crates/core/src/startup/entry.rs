//! Owns process startup from argument validation through the VimEnter and UIEnter events.
use super::params::StartupParams as Params;
use core::ffi::{CStr, c_char, c_void};
use core::ptr;

type Argv = *mut *mut c_char;
type Window = *mut c_void;
#[path = "entry_host.rs"]
mod host;
use host::EntryHost;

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

    fn appname_is_valid() -> bool;
    fn nlua_run_script(argv: Argv, argc: i32, lua_arg0: i32) -> !;
    fn event_init();
    fn early_init(params: *mut Params);
    fn set_argv_var(argv: Argv, argc: i32);
    fn nlua_init(argv: Argv, argc: i32, lua_arg0: i32);
    fn ui_client_start_server(exe: *const c_char, argc: usize, argv: Argv) -> u64;
    fn ui_client_run() -> !;
    fn server_init(addr: *const c_char) -> bool;
    fn win_init_size();
    fn default_grid_alloc() -> bool;
    fn set_init_2(headless: bool);
    fn init_highlight(both: bool, reset: bool);
    fn ui_comp_syn_init();
    fn input_start();
    fn remote_ui_wait_for_attach();
    fn win_new_screensize();
    fn open_scriptin(path: *mut c_char) -> bool;
    fn nlua_init_defaults();
    fn filetype_plugin_enable();
    fn filetype_maybe_enable();
    fn syn_maybe_enable();
    fn load_plugins();
    fn set_init_3();
    fn shada_read_everything(path: *const c_char, force: bool, missing_ok: bool) -> i32;
    fn setmouse();
    fn setpcmark();
    fn diff_win_options(window: Window, add_buf: bool);
    fn shorten_fnames(force: i32);
    fn do_autochdir();
    fn do_autocmd_uienter_all();
    fn get_default_register_name() -> i32;
    fn set_reg_var(c: i32);
    fn update_topline(window: Window);
    fn check_scrollbind(lines: i32, cols: i32);
    fn eval_has_provider(name: *const c_char, fast: bool) -> bool;
    fn nlua_exec_file(path: *const c_char) -> bool;
    fn getout(code: i32) -> !;
    fn os_exit(code: i32) -> !;
    fn exit(code: i32) -> !;
    fn abort() -> !;
}

unsafe extern "C-unwind" {
    fn screenclear();
    fn msg_putchar(c: i32);
}

const EDIT_STDIN: i32 = 2;
const EDIT_QF: i32 = 4;
const NO_BUFFERS: i32 = 1;

unsafe fn initialize(argc: i32, argv: Argv, params: *mut Params, h: &EntryHost) {
    unsafe {
        if !appname_is_valid() {
            (h.stderr_text)(c"$NVIM_APPNAME must be a name or relative path.\n".as_ptr());
            exit(1);
        }
        if argc > 1 && (h.equal_arg)(*argv.add(1), c"-ll".as_ptr()) {
            if argc == 2 {
                (h.missing_lua_arg)(*argv.add(1));
                exit(1);
            }
            nlua_run_script(argv, argc, 3);
        }
        (h.init_params)(params, argc, argv);
        (h.init_startuptime)(params);
        for i in 1..(*params).argc {
            if (h.equal_arg)(*(*params).argv.add(i as usize), c"--clean".as_ptr()) {
                (*params).clean = true;
                break;
            }
        }
        event_init();
        early_init(params);
        set_argv_var(argv, argc);
        (h.check_and_set_isatty)(params);
        (h.command_line_scan)(params);
        (h.set_argf_var)();
        nlua_init(argv, argc, (*params).lua_arg0);
        (h.timing)(c"init lua interpreter".as_ptr());
    }
}

unsafe fn connect(argc: i32, argv: Argv, params: *mut Params, h: &EntryHost) -> *mut c_char {
    unsafe {
        let mut saved_stderr = -1;
        if embedded_mode {
            saved_stderr = (h.save_stderr)();
            if !(h.stdio_channel)() {
                abort();
            }
        }
        let fname = if (h.has_files)() {
            (h.get_fname)(params)
        } else {
            ptr::null_mut()
        };
        if recoverymode && fname.is_null() {
            headless_mode = true;
        }
        let builtin = (h.has_terminal)() && !headless_mode && !embedded_mode && !silent_mode;
        if (*params).remote != 0 {
            (h.remote_request)(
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
            let channel =
                ui_client_start_server((h.program_path)(), (*params).argc as usize, (*params).argv);
            if channel == 0 {
                (h.stderr_text)(c"Failed to start Nvim server!\n".as_ptr());
                os_exit(1);
            }
            ui_client_channel_id = channel;
        }
        if ui_client_channel_id != 0 {
            ui_client_run();
        }
        debug_assert!(ui_client_channel_id == 0 && !builtin);
        if !server_init((*params).listen_addr) {
            (h.close_stderr)(saved_stderr, true);
            (h.server_error)();
        }
        (h.close_stderr)(saved_stderr, false);
        (h.timing)(c"expanding arguments".as_ptr());
        fname
    }
}

unsafe fn prepare_screen(params: *mut Params, h: &EntryHost) -> bool {
    unsafe {
        if (*params).diff_mode != 0 && (*params).window_count == -1 {
            (*params).window_count = 0;
        }
        RedrawingDisabled += 1;
        (h.unbuffer_stdout)();
        full_screen = !silent_mode;
        win_init_size();
        if (*params).diff_mode != 0 {
            (h.diff_first_window)();
        }
        (h.set_message_row)();
        default_grid_alloc();
        set_init_2(headless_mode);
        (h.timing)(c"inits 2".as_ptr());
        msg_scroll = 1;
        no_wait_return = 1;
        init_highlight(true, false);
        ui_comp_syn_init();
        (h.timing)(c"init highlight".as_ptr());
        debug_break_level = (*params).use_debug_break_level;
        if !stdin_isatty && !(*params).input_istext && silent_mode && exmode_active {
            input_start();
        }
        let remote = embedded_mode && !headless_mode;
        if remote {
            (h.timing)(c"waiting for UI".as_ptr());
            remote_ui_wait_for_attach();
            (h.timing)(c"done waiting for UI".as_ptr());
            (h.save_window_height)();
        }
        starting = NO_BUFFERS;
        screenclear();
        win_new_screensize();
        (h.timing)(c"clear screen".as_ptr());
        remote
    }
}

unsafe fn configure(params: *mut Params, fname: *mut c_char, h: &EntryHost) {
    unsafe {
        if (h.edit_stdin)(params) {
            (*params).edit_type = EDIT_STDIN;
        }
        if !(*params).scriptin.is_null() && !open_scriptin((*params).scriptin) {
            os_exit(2);
        }
        if !(*params).scriptout.is_null()
            && !(h.open_script_output)((*params).scriptout, (*params).scriptout_append)
        {
            (h.script_output_error)((*params).scriptout);
            os_exit(2);
        }
        nlua_init_defaults();
        (h.timing)(c"init default mappings & autocommands".as_ptr());
        let none = !(*params).use_vimrc.is_null() && CStr::from_ptr((*params).use_vimrc) == c"NONE";
        if none {
            p_lpl = i32::from((*params).clean);
        }
        (h.exe_pre_commands)(params);
        if !none || (*params).clean {
            filetype_plugin_enable();
        }
        (h.source_startup_scripts)(params);
        if !none || (*params).clean {
            filetype_maybe_enable();
            syn_maybe_enable();
        }
        (h.mark_init)();
        load_plugins();
        (h.set_window_layout)(params);
        if recoverymode && fname.is_null() {
            (h.list_swap_files)();
            os_exit(0);
        }
        set_init_3();
        (h.timing)(c"inits 3".as_ptr());
        if (*params).no_swap_file != 0 {
            p_uc = 0;
        }
        if silent_mode {
            p_ut = 1;
        }
        if *p_shada != 0 {
            shada_read_everything(ptr::null(), false, true);
            (h.timing)(c"reading ShaDa".as_ptr());
        }
        if (h.oldfiles_missing)() {
            (h.init_oldfiles)();
        }
        (h.handle_quickfix)(params);
    }
}

unsafe fn open_buffers(params: *mut Params, h: &EntryHost) {
    unsafe {
        starting = NO_BUFFERS;
        no_wait_return = 0;
        if !exmode_active {
            msg_scroll = 0;
        }
        if (*params).edit_type == EDIT_STDIN && !recoverymode {
            (h.read_stdin)();
        }
        setmouse();
        (h.redraw_window)();
        no_wait_return = 1;
        (h.create_windows)(params);
        (h.timing)(c"opening buffers".as_ptr());
        (h.clear_swap_command)();
        if exmode_active {
            (h.last_line)();
        }
        (h.buf_enter)();
        (h.timing)(c"BufEnter autocommands".as_ptr());
        setpcmark();
        if (*params).edit_type == EDIT_QF {
            (h.first_error)();
            (h.timing)(c"jump to first error".as_ptr());
        }
        (h.edit_buffers)(params);
        if (*params).diff_mode != 0 {
            let mut win = firstwin;
            while !win.is_null() {
                if (h.diff_window_valid)(win) {
                    diff_win_options(win, true);
                }
                win = (h.next_window)(win);
            }
        }
        shorten_fnames(0);
        (h.handle_tag)((*params).tagname);
        if (*params).n_commands > 0 {
            (h.exe_commands)(params);
        }
    }
}

unsafe fn enter(params: *mut Params, remote: bool, caller: *const c_char, h: &EntryHost) {
    unsafe {
        starting = 0;
        RedrawingDisabled = 0;
        (h.redraw_all)();
        no_wait_return = 0;
        do_autochdir();
        (h.vim_enter)();
        (h.timing)(c"VimEnter autocommands".as_ptr());
        if remote {
            do_autocmd_uienter_all();
            (h.timing)(c"UIEnter autocommands".as_ptr());
        }
        (h.windows_title)(remote);
        set_reg_var(get_default_register_name());
        if (h.scrollbound_diff)() {
            update_topline(curwin);
            check_scrollbind(0, 0);
            (h.timing)(c"diff scrollbinding".as_ptr());
        }
        if restart_edit != 0 {
            (h.stuff_nop)();
        }
        if (h.unnamed_clipboard)() {
            eval_has_provider(c"clipboard".as_ptr(), false);
        }
        if !(*params).luaf.is_null() {
            msg_scroll = 1;
            (h.log_lua)(caller);
            let ok = nlua_exec_file((*params).luaf);
            (h.timing)(c"executing Lua -l script".as_ptr());
            if msg_didout {
                msg_putchar(i32::from(b'\n'));
                msg_didout = false;
            }
            getout(i32::from(!ok));
        }
    }
}

/// # Safety
/// The native entry supplies its own writable mparm_T and the process argv; all callback
/// targets and their backing editor state remain alive until control enters the main loop.
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_main_entry(
    argc: i32,
    argv: Argv,
    params: *mut Params,
    caller: *const c_char,
    h: *const EntryHost,
) {
    unsafe {
        let h = &*h;
        initialize(argc, argv, params, h);
        let fname = connect(argc, argv, params, h);
        let remote = prepare_screen(params, h);
        configure(params, fname, h);
        open_buffers(params, h);
        enter(params, remote, caller, h);
    }
}
