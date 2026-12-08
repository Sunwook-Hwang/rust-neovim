//! Process, option and argument-list initialization.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{
    globals_retired, main_retired as host,
    params::{StartupParams, global_alist, global_alist_mut},
};
use crate::{
    allocation::xfree,
    environment::{
        access::{os_getenv, os_unsetenv},
        home::init_homedir,
        identity::os_hint_priority,
        locale::{init_locale, set_lang_var},
    },
    filesystem::operations::os_exepath,
    options::lifecycle::set_init_tablocal,
    os_time::os_realtime,
    paths::{
        path_tail,
        retired::{entry_path_guess_exepath, entry_vim_full_name},
    },
    text::xstrlcpy,
    upcalls_features::reovim_upcall_feat_qf_init_stack as qf_init_stack,
    upcalls_l4_display::reovim_upcall_l4d_hl_init as highlight_init,
    upcalls_l4_eval::{
        reovim_upcall_l4e_cmdline_init as cmdline_init,
        reovim_upcall_l4e_e_set_vim_var_list as set_vim_var_list,
        reovim_upcall_l4e_estack_init as estack_init,
        reovim_upcall_l4e_runtime_init as runtime_init,
        reovim_upcall_l4e_v_set_nr as set_vim_var_nr,
        reovim_upcall_l4e_v_set_str as set_vim_var_string,
    },
    value::{
        headers::reovim_header_list_lock, tv_list_alloc, tv_list_append_string,
        window::frame::direct::win_alloc_first,
    },
};
use core::ffi::{c_char, c_int};

use crate::logging::retired::log_init;
use crate::options::option_retired::c_set_init_1 as set_init_1;
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_init as eval_init;
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_alist_init as alist_init, reovim_upcall_l4e_alist_name as alist_name,
};
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_init_normal_cmds as init_normal_cmds;

pub(super) unsafe fn early_init(clean: bool, argv0: *const c_char) {
    // SAFETY: Runs once on the main thread during editor startup with valid `argv0` or NULL.
    unsafe {
        os_hint_priority();
        estack_init();
        cmdline_init();
        eval_init();
        set_vim_var_nr(host::VV_STARTTIME, os_realtime());
        init_path(if argv0.is_null() {
            c"nvim".as_ptr()
        } else {
            argv0
        });
        init_normal_cmds();
        runtime_init();
        highlight_init();
        host::startup_time_msg(c"early init".as_ptr());
        init_locale();
        set_init_tablocal();
        win_alloc_first();
        host::startup_time_msg(c"init first window".as_ptr());
        alist_init(globals_retired::global_alist.get().cast());
        global_alist_mut().id = 0;
        init_homedir();
        set_init_1(clean);
        log_init();
        host::startup_time_msg(c"inits 1".as_ptr());
        set_lang_var();
        qf_init_stack();
    }
}

pub(super) unsafe fn resolve_exepath(
    exename: *const c_char,
    exepath: &mut [c_char; host::MAXPATHL],
    unset_launcher: bool,
) {
    // SAFETY: `exename` is a valid NUL-terminated C string; `exepath` is a writable `MAXPATHL` buffer.
    unsafe {
        let path = exepath.as_mut_ptr();
        let capacity = exepath.len();
        let key = c"REOVIM_PORTABLE_LAUNCHER";
        let launcher = os_getenv(key.as_ptr().cast());
        let mut len = capacity;
        if !launcher.is_null() && *launcher != 0 {
            xstrlcpy(path.cast(), launcher, capacity);
            if unset_launcher {
                os_unsetenv(key.as_ptr().cast());
            }
        } else if os_exepath(path.cast(), &mut len) != 0 {
            entry_path_guess_exepath(exename.cast(), path.cast(), capacity);
        }
        xfree(launcher.cast());
    }
}

unsafe fn init_path(exename: *const c_char) {
    // SAFETY: `exename` is a valid NUL-terminated C string on the main thread.
    unsafe {
        let mut exepath = [0 as c_char; host::MAXPATHL];
        resolve_exepath(exename, &mut exepath, true);
        set_vim_var_string(host::VV_PROGPATH, exepath.as_ptr().cast(), -1);
        set_vim_var_string(host::VV_PROGNAME, path_tail(exename.cast()), -1);
    }
}

pub(super) unsafe fn get_fname() -> *mut c_char {
    // SAFETY: `global_alist` is initialized on the main thread; `entries()` returns valid `ArgEntry` records.
    unsafe {
        let first = global_alist()
            .entries()
            .first()
            .map_or(core::ptr::null_mut(), |e| {
                core::ptr::from_ref(e).cast_mut().cast()
            });
        alist_name(first).cast()
    }
}

pub(super) unsafe fn set_argf_var() {
    // SAFETY: `global_alist` and `NameBuff` are valid main-thread globals during startup.
    unsafe {
        let namebuf = globals_retired::NameBuff.get().cast::<c_char>();
        let list = tv_list_alloc(-3);
        for entry in global_alist().entries() {
            let name = alist_name(core::ptr::from_ref(entry).cast_mut().cast()).cast::<c_char>();
            if !name.is_null() {
                entry_vim_full_name(name.cast(), namebuf.cast(), host::MAXPATHL, false);
                tv_list_append_string(list, namebuf.cast(), -1);
            }
        }
        reovim_header_list_lock(list.cast(), 2, false);
        set_vim_var_list(host::VV_ARGF, list);
    }
}

pub(super) unsafe fn init_params(params: *mut StartupParams, argc: c_int, argv: *mut *mut c_char) {
    // SAFETY: Caller passes a valid writable `StartupParams` pointer.
    unsafe {
        *params = StartupParams::for_argv(argc, argv);
    }
}
