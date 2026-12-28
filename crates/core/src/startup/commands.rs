//! Run startup Ex commands in their original script contexts.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{main_retired as host, params::StartupParams};
use crate::{
    environment::access::getenv_bytes,
    upcalls_features::reovim_upcall_feat_qf_jump as qf_jump,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
    value::abi_types::ScriptContext,
    value::execution_stack::{self, Kind, Name},
};
use core::ffi::CStr;
use reovim_base::editor_globals::CURRENT_SCRIPT;
use std::ffi::CString;

pub(super) fn execute_env(env: &CStr) -> bool {
    let Some(cmd) = getenv_bytes(env).and_then(|cmd| CString::new(cmd).ok()) else {
        return false;
    };
    execution_stack::push(Kind::Environment, Some(Name::Shared(env.into())), 0);
    let context = CURRENT_SCRIPT.get();
    let script = CURRENT_SCRIPT.enter(ScriptContext {
        id: -4,
        sequence: 0,
        line: 0,
        ..context
    });
    do_cmdline_cmd(&cmd);
    execution_stack::pop();
    drop(script);
    true
}

pub(super) fn exe_pre_commands(params: &StartupParams) {
    if params.pre_commands.is_empty() {
        return;
    }
    host::set_startup_cursor_lnum(0);
    execution_stack::push(
        Kind::Arguments,
        Some(Name::Fixed(c"pre-vimrc command line")),
        0,
    );
    CURRENT_SCRIPT.set_id(-2);
    for command in &params.pre_commands {
        do_cmdline_cmd(command);
    }
    execution_stack::pop();
    CURRENT_SCRIPT.set_id(0);
    host::startup_time_msg(c"--cmd commands");
}

pub(super) fn exe_commands(params: &StartupParams) {
    let quickfix = params.edit_type == host::EDIT_QF;
    reovim_base::editor_globals::set_msg_scroll(1);
    if params.tagname.is_none() && host::startup_cursor_lnum() <= 1 {
        host::set_startup_cursor_lnum(0);
    }
    execution_stack::push(Kind::Arguments, Some(Name::Fixed(c"command line")), 0);
    CURRENT_SCRIPT.set(ScriptContext {
        id: -3,
        sequence: 0,
        ..CURRENT_SCRIPT.get()
    });
    for command in &params.commands {
        do_cmdline_cmd(command);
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
