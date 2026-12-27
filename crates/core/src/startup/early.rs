//! Process, option and argument-list initialization.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{main_retired as host, params::StartupParams};
use crate::{
    allocation::xfree,
    environment::{
        access::{os_getenv, os_unsetenv},
        home::init_homedir,
        identity::os_hint_priority,
        locale::{init_locale, set_lang_var},
    },
    options::lifecycle::set_init_tablocal,
    os_time::os_realtime,
    paths::{path_tail, retired::entry_path_guess_exepath},
    text::xstrlcpy,
    upcalls_features::reovim_upcall_feat_qf_init_stack as qf_init_stack,
    upcalls_l4_display::reovim_upcall_l4d_hl_init as highlight_init,
    upcalls_l4_eval::{
        reovim_upcall_l4e_e_set_vim_var as set_vim_var,
        reovim_upcall_l4e_runtime_init as runtime_init,
        reovim_upcall_l4e_v_set_nr as set_vim_var_nr,
        reovim_upcall_l4e_v_set_str as set_vim_var_string,
    },
    value::{headers::reovim_header_list_lock, window::frame::direct::win_alloc_first},
};
use core::ffi::{c_char, c_int};

use crate::logging::file::log_init;
use crate::options::option_retired::c_set_init_1 as set_init_1;
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_init as eval_init;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_init_normal_cmds as init_normal_cmds;
use reovim_base::arglist::Args;
use std::ffi::CString;

pub(super) fn early_init(clean: bool, argv0: Option<&core::ffi::CStr>) {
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

pub(super) fn resolve_exepath(
    exename: &core::ffi::CStr,
    exepath: &mut [c_char; host::MAXPATHL],
    unset_launcher: bool,
) {
    // SAFETY: `exename` is a valid NUL-terminated CStr; `exepath` is a writable `MAXPATHL` buffer.
    unsafe {
        let path = exepath.as_mut_ptr();
        let capacity = exepath.len();
        let key = c"REOVIM_PORTABLE_LAUNCHER";
        let launcher = os_getenv(key.as_ptr().cast());
        if !launcher.is_null() && *launcher != 0 {
            xstrlcpy(path.cast(), launcher, capacity);
            if unset_launcher {
                os_unsetenv(key.as_ptr().cast());
            }
        } else if let Ok(found) = crate::runtime_rs::uv::os::exepath() {
            let found = found.iter().take(capacity - 1).chain(&[0]);
            for (to, from) in exepath.iter_mut().zip(found) {
                *to = *from as c_char;
            }
        } else {
            entry_path_guess_exepath(exename.as_ptr().cast(), path.cast(), capacity);
        }
        xfree(launcher.cast());
    }
}

fn init_path(exename: &core::ffi::CStr) {
    let mut exepath = [0 as c_char; host::MAXPATHL];
    resolve_exepath(exename, &mut exepath, true);
    // SAFETY: `exepath` and `exename` are valid NUL-terminated C strings on the main thread.
    unsafe {
        set_vim_var_string(host::VV_PROGPATH, exepath.as_ptr().cast(), -1);
        set_vim_var_string(host::VV_PROGNAME, path_tail(exename.as_ptr().cast()), -1);
    }
}

/// The first file of the command line.
pub(super) fn get_fname() -> Option<CString> {
    Args::global().shown_name(0)
}

pub(super) fn set_argf_var() {
    let list = crate::value::List::alloc_new(-3);
    for argument in Args::global().arguments().iter() {
        let name = crate::paths::native::full_name_text(argument.shown_name(), false);
        list.append_text(Some(&name));
    }
    // SAFETY: the list is new and only this function has it.
    unsafe {
        reovim_header_list_lock(core::ptr::from_mut(list).cast(), 2, false);
        set_vim_var(
            host::VV_ARGF,
            crate::value::owned::OwnedList::share(list).into(),
        );
    }
}

pub(super) fn init_params(params: &mut StartupParams, argc: c_int, argv: *mut *mut c_char) {
    *params = StartupParams::for_argv(argc, argv);
}
