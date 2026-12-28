//! Process, option and argument-list initialization.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::main_retired as host;
use crate::{
    environment::{
        access::{getenv_bytes, os_unsetenv},
        home::init_homedir,
        identity::os_hint_priority,
        locale::{init_locale, set_lang_var},
    },
    options::lifecycle::set_init_tablocal,
    os_time::os_realtime,
    paths::{native::path_tail_slice, retired::guess_exepath},
    upcalls_features::reovim_upcall_feat_qf_init_stack as qf_init_stack,
    upcalls_l4_display::reovim_upcall_l4d_hl_init as highlight_init,
    upcalls_l4_eval::{
        reovim_upcall_l4e_e_set_vim_var as set_vim_var,
        reovim_upcall_l4e_runtime_init as runtime_init,
        reovim_upcall_l4e_v_set_nr as set_vim_var_nr,
        reovim_upcall_l4e_v_set_text as set_vim_var_text,
    },
    value::window::frame::direct::win_alloc_first,
};
use core::ffi::CStr;

use crate::logging::file::log_init;
use crate::options::option_retired::c_set_init_1 as set_init_1;
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_init as eval_init;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_init_normal_cmds as init_normal_cmds;
use reovim_base::arglist::Args;
use std::ffi::CString;

pub(super) fn early_init(clean: bool, argv0: Option<&CStr>) {
    os_hint_priority();
    crate::value::execution_stack::push(crate::value::execution_stack::Kind::Top, None, 0);
    eval_init();
    set_vim_var_nr(host::VV_STARTTIME, os_realtime());
    init_path(argv0.unwrap_or(c"nvim"));
    init_normal_cmds();
    runtime_init();
    highlight_init();
    host::startup_time_msg(c"early init");
    init_locale();
    set_init_tablocal();
    win_alloc_first();
    host::startup_time_msg(c"init first window");
    init_homedir();
    set_init_1(clean);
    log_init();
    host::startup_time_msg(c"inits 1");
    set_lang_var();
    qf_init_stack();
}

/// The path of this program, which was started as `exename`.
pub(super) fn resolve_exepath(exename: &CStr) -> CString {
    let launcher = getenv_bytes(c"REOVIM_PORTABLE_LAUNCHER");
    let mut path = if let Some(launcher) = launcher {
        os_unsetenv(c"REOVIM_PORTABLE_LAUNCHER");
        launcher
    } else if let Ok(found) = crate::runtime_rs::uv::os::exepath() {
        found
    } else {
        let mut guess = [0; host::MAXPATHL];
        guess_exepath(exename, &mut guess);
        guess.to_vec()
    };
    let end = path.iter().position(|&b| b == 0).unwrap_or(path.len());
    path.truncate(end.min(host::MAXPATHL - 1));
    CString::new(path).unwrap_or_default()
}

fn init_path(exename: &CStr) {
    let exepath = resolve_exepath(exename);
    set_vim_var_text(host::VV_PROGPATH, Some(exepath.to_bytes()));
    set_vim_var_text(host::VV_PROGNAME, Some(path_tail_slice(exename.to_bytes())));
}

/// The first file of the command line.
pub(super) fn get_fname() -> Option<CString> {
    Args::global().shown_name(0)
}

pub(super) fn set_argf_var() {
    let mut list = crate::value::owned::OwnedList::new();
    for argument in Args::global().arguments().iter() {
        let name = crate::paths::native::full_name_text(&argument.shown_name(), false);
        list.append_text(Some(&name));
    }
    list.lock = 2;
    set_vim_var(host::VV_ARGF, list.into());
}
