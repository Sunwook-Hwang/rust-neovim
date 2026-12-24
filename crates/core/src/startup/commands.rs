//! Run startup Ex commands in their original script contexts.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{globals_retired, main_retired as host, params::StartupParams};
use crate::{
    allocation::xfree, environment::access::os_getenv,
    upcalls_features::reovim_upcall_feat_qf_jump as qf_jump,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
    upcalls_l4_eval::reovim_upcall_l4e_estack_push as estack_push,
    upcalls_runtime::reovim_upcall_rt_estack_pop as estack_pop, value::abi_types::ScriptContext,
};
use core::ffi::{CStr, c_int};
use core::ptr;

pub(super) fn execute_env(env: &CStr) -> c_int {
    // SAFETY: `env` is a valid NUL-terminated environment variable name on the main thread.
    unsafe {
        let cmd = os_getenv(env.as_ptr().cast());
        if cmd.is_null() {
            return 0;
        }
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        estack_push(7, env.as_ptr().cast_mut().cast(), 0);
        let saved = *context;
        (*context).id = -4;
        (*context).sequence = 0;
        (*context).line = 0;
        do_cmdline_cmd(CStr::from_ptr(cmd.cast()));
        estack_pop();
        *context = saved;
        xfree(cmd.cast());
        1
    }
}

pub(super) fn exe_pre_commands(params: &StartupParams) {
    // SAFETY: `params` holds `n_pre_commands` valid NUL-terminated startup commands on the main thread.
    unsafe {
        let count = params.n_pre_commands;
        if count <= 0 {
            return;
        }
        let cmds = params.pre_commands.as_ptr();
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        host::set_startup_cursor_lnum(0);
        estack_push(6, c"pre-vimrc command line".as_ptr().cast_mut().cast(), 0);
        (*context).id = -2;
        for i in 0..count as usize {
            do_cmdline_cmd(CStr::from_ptr((*cmds.add(i)).cast()));
        }
        estack_pop();
        (*context).id = 0;
        host::startup_time_msg(c"--cmd commands");
    }
}

pub(super) fn exe_commands(params: &StartupParams) {
    // SAFETY: `params` holds `n_commands` valid NUL-terminated startup commands on the main thread.
    unsafe {
        let cmds = params.commands.as_ptr();
        let to_free = params.cmds_tofree.as_ptr();
        let count = params.n_commands;
        let tagname = params.tagname;
        let quickfix = params.edit_type == host::EDIT_QF;
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        reovim_base::editor_globals::set_msg_scroll(1);
        if tagname.is_null() && host::startup_cursor_lnum() <= 1 {
            host::set_startup_cursor_lnum(0);
        }
        estack_push(6, c"command line".as_ptr().cast_mut().cast(), 0);
        (*context).id = -3;
        (*context).sequence = 0;
        for i in 0..count as usize {
            do_cmdline_cmd(CStr::from_ptr((*cmds.add(i)).cast()));
            if *to_free.add(i) != 0 {
                xfree((*cmds.add(i)).cast());
            }
        }
        estack_pop();
        (*context).id = 0;
        // A command may have switched windows or entered Ex mode.
        if host::startup_cursor_lnum() == 0 {
            host::set_startup_cursor_lnum(1);
        }
        if !reovim_base::editor_globals::exmode_active() {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        if quickfix {
            qf_jump(ptr::null_mut(), 0, 0, 0);
        }
        host::startup_time_msg(c"executing command arguments");
    }
}
