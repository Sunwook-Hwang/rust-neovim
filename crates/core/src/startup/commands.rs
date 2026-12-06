//! Run startup Ex commands in their original script contexts.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{globals_retired, main_retired as host, params::StartupParams};
use crate::{
    allocation::xfree,
    environment::access::os_getenv,
    upcalls_l3::reovim_upcall_l3_qf_jump as qf_jump,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
    upcalls_l4_eval::{
        reovim_upcall_l4e_estack_pop as estack_pop, reovim_upcall_l4e_estack_push as estack_push,
    },
    value::abi_types::ScriptContext,
};
use core::ffi::{c_char, c_int};
use core::ptr;

pub(super) unsafe fn execute_env(env: *const c_char) -> c_int {
    unsafe {
        let cmd = os_getenv(env.cast());
        if cmd.is_null() {
            return 0;
        }
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        estack_push(7, env.cast_mut().cast(), 0);
        let saved = *context;
        (*context).id = -4;
        (*context).sequence = 0;
        (*context).line = 0;
        do_cmdline_cmd(cmd);
        estack_pop();
        *context = saved;
        xfree(cmd.cast());
        1
    }
}

pub(super) unsafe fn exe_pre_commands(params: *const StartupParams) {
    unsafe {
        let count = (*params).n_pre_commands;
        if count <= 0 {
            return;
        }
        let cmds = (*params).pre_commands.as_ptr();
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        *host::startup_cursor() = 0;
        estack_push(6, c"pre-vimrc command line".as_ptr().cast_mut().cast(), 0);
        (*context).id = -2;
        for i in 0..count as usize {
            do_cmdline_cmd((*cmds.add(i)).cast());
        }
        estack_pop();
        (*context).id = 0;
        host::startup_time_msg(c"--cmd commands".as_ptr());
    }
}

pub(super) unsafe fn exe_commands(params: *const StartupParams) {
    unsafe {
        let cmds = (*params).commands.as_ptr();
        let to_free = (*params).cmds_tofree.as_ptr();
        let count = (*params).n_commands;
        let tagname = (*params).tagname;
        let quickfix = (*params).edit_type == host::EDIT_QF;
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        *globals_retired::msg_scroll.get().cast::<c_int>() = 1;
        let cursor = host::startup_cursor();
        if tagname.is_null() && *cursor <= 1 {
            *cursor = 0;
        }
        estack_push(6, c"command line".as_ptr().cast_mut().cast(), 0);
        (*context).id = -3;
        (*context).sequence = 0;
        for i in 0..count as usize {
            do_cmdline_cmd((*cmds.add(i)).cast());
            if *to_free.add(i) != 0 {
                xfree((*cmds.add(i)).cast());
            }
        }
        estack_pop();
        (*context).id = 0;
        // A command may have switched windows or entered Ex mode.
        let cursor = host::startup_cursor();
        if *cursor == 0 {
            *cursor = 1;
        }
        if !*globals_retired::exmode_active
            .get()
            .cast_const()
            .cast::<bool>()
        {
            *globals_retired::msg_scroll.get().cast::<c_int>() = 0;
        }
        if quickfix {
            qf_jump(ptr::null_mut(), 0, 0, 0);
        }
        host::startup_time_msg(c"executing command arguments".as_ptr());
    }
}
