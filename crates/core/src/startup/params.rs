//! C ABI of `mparm_T` (`nvim/main.h`). Pointer fields borrow native argv or editor storage.
use core::ffi::{c_char, c_int};
use core::ptr;

#[repr(C)]
pub struct StartupParams {
    pub argc: c_int,
    pub argv: *mut *mut c_char,
    pub use_vimrc: *mut c_char,
    pub clean: bool,
    pub n_commands: c_int,
    pub commands: [*mut c_char; 10],
    pub cmds_tofree: [c_char; 10],
    pub n_pre_commands: c_int,
    pub pre_commands: [*mut c_char; 10],
    pub luaf: *mut c_char,
    pub lua_arg0: c_int,
    pub edit_type: c_int,
    pub tagname: *mut c_char,
    pub use_ef: *mut c_char,
    pub input_istext: bool,
    pub no_swap_file: c_int,
    pub use_debug_break_level: c_int,
    pub window_count: c_int,
    pub window_layout: c_int,
    pub diff_mode: c_int,
    pub listen_addr: *mut c_char,
    pub remote: c_int,
    pub server_addr: *mut c_char,
    pub scriptin: *mut c_char,
    pub scriptout: *mut c_char,
    pub scriptout_append: bool,
    pub had_stdin_file: bool,
}

impl Default for StartupParams {
    fn default() -> Self {
        Self {
            argc: 0,
            argv: ptr::null_mut(),
            use_vimrc: ptr::null_mut(),
            clean: false,
            n_commands: 0,
            commands: [ptr::null_mut(); 10],
            cmds_tofree: [0; 10],
            n_pre_commands: 0,
            pre_commands: [ptr::null_mut(); 10],
            luaf: ptr::null_mut(),
            lua_arg0: 0,
            edit_type: 0,
            tagname: ptr::null_mut(),
            use_ef: ptr::null_mut(),
            input_istext: false,
            no_swap_file: 0,
            use_debug_break_level: 0,
            window_count: 0,
            window_layout: 0,
            diff_mode: 0,
            listen_addr: ptr::null_mut(),
            remote: 0,
            server_addr: ptr::null_mut(),
            scriptin: ptr::null_mut(),
            scriptout: ptr::null_mut(),
            scriptout_append: false,
            had_stdin_file: false,
        }
    }
}

impl StartupParams {
    pub(super) fn for_argv(argc: c_int, argv: *mut *mut c_char) -> Self {
        Self {
            argc,
            argv,
            use_debug_break_level: -1,
            window_count: -1,
            lua_arg0: -1,
            ..Self::default()
        }
    }
}
