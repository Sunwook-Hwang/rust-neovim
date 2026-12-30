//! What the command line asks for (`mparm_T` of `nvim/main.h`), with a text of its own for each name.
use core::ffi::c_int;
use std::{ffi::CString, rc::Rc};

/// How many `+command`, `-c` and `-S` arguments there can be, and how many `--cmd`.
pub const MAX_ARG_CMDS: usize = 10;

#[derive(Default)]
pub struct StartupParams {
    /// The arguments of the process, its own name first.
    pub args: Rc<[CString]>,
    pub use_vimrc: Option<CString>,
    pub clean: bool,
    pub commands: Vec<CString>,
    pub pre_commands: Vec<CString>,
    /// The script of `-l`, and which of `args` it is.
    pub lua_script: Option<(CString, usize)>,
    pub edit_type: c_int,
    pub tagname: Option<CString>,
    pub use_ef: Option<CString>,
    pub input_istext: bool,
    pub no_swap_file: bool,
    pub use_debug_break_level: c_int,
    pub window_count: c_int,
    pub window_layout: c_int,
    pub diff_mode: bool,
    pub listen_addr: Option<CString>,
    /// Which of `args` starts with `--remote`.
    pub remote: Option<usize>,
    pub server_addr: Option<CString>,
    pub scriptin: Option<CString>,
    pub scriptout: Option<CString>,
    pub scriptout_append: bool,
    pub had_stdin_file: bool,
}

impl StartupParams {
    pub(super) fn new(args: Rc<[CString]>) -> Self {
        Self {
            args,
            use_debug_break_level: -1,
            window_count: -1,
            ..Self::default()
        }
    }
}
