//! Run startup Ex commands in their original script contexts.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{main_retired as host, params::StartupParams};
use crate::{
    allocation::xfree,
    environment::access::os_getenv,
    upcalls_features::reovim_upcall_feat_qf_jump as qf_jump,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
    value::abi_types::ScriptContext,
    value::execution_stack::{self, Kind, Name},
};
use core::ffi::{CStr, c_int};
use reovim_base::editor_globals::CURRENT_SCRIPT;

pub(super) fn execute_env(env: &CStr) -> c_int {
    // SAFETY: `env` is a valid NUL-terminated environment variable name on the main thread.
    unsafe {
        let cmd = os_getenv(env.as_ptr().cast());
        if cmd.is_null() {
            return 0;
        }
        execution_stack::push(Kind::Environment, Some(Name::Shared(env.into())), 0);
        let context = CURRENT_SCRIPT.get();
        let script = CURRENT_SCRIPT.enter(ScriptContext {
            id: -4,
            sequence: 0,
            line: 0,
            ..context
        });
        do_cmdline_cmd(CStr::from_ptr(cmd.cast()));
        execution_stack::pop();
        drop(script);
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
        host::set_startup_cursor_lnum(0);
        execution_stack::push(
            Kind::Arguments,
            Some(Name::Fixed(c"pre-vimrc command line")),
            0,
        );
        CURRENT_SCRIPT.set_id(-2);
        for i in 0..count as usize {
            do_cmdline_cmd(CStr::from_ptr((*cmds.add(i)).cast()));
        }
        execution_stack::pop();
        CURRENT_SCRIPT.set_id(0);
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
        reovim_base::editor_globals::set_msg_scroll(1);
        if tagname.is_null() && host::startup_cursor_lnum() <= 1 {
            host::set_startup_cursor_lnum(0);
        }
        execution_stack::push(Kind::Arguments, Some(Name::Fixed(c"command line")), 0);
        CURRENT_SCRIPT.set(ScriptContext {
            id: -3,
            sequence: 0,
            ..CURRENT_SCRIPT.get()
        });
        for i in 0..count as usize {
            do_cmdline_cmd(CStr::from_ptr((*cmds.add(i)).cast()));
            if *to_free.add(i) != 0 {
                xfree((*cmds.add(i)).cast());
            }
        }
        execution_stack::pop();
        CURRENT_SCRIPT.set_id(0);
        // A command may have switched windows or entered Ex mode.
        if host::startup_cursor_lnum() == 0 {
            host::set_startup_cursor_lnum(1);
        }
        if !reovim_base::editor_globals::exmode_active() {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        if quickfix {
            qf_jump(0, 0, 0);
        }
        host::startup_time_msg(c"executing command arguments");
    }
}
