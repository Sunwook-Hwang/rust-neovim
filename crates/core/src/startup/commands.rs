//! Run startup Ex commands in their original script contexts.
use crate::value::expression::evaluator::parser::ScriptContext;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;

unsafe extern "C" {
    fn estack_push(kind: c_int, name: *const c_char, line: c_int) -> *mut c_void;
    fn estack_pop();
    fn os_getenv(key: *const u8) -> *mut u8;
    fn do_cmdline_cmd(cmd: *const c_char) -> c_int;
    fn xfree(address: *mut c_void);
    fn qf_jump(info: *mut c_void, direction: c_int, error: c_int, force: c_int);
}

#[repr(C)]
struct Commands {
    context: *mut ScriptContext,
    cursor: extern "C" fn() -> *mut c_int,
    depth: *const c_int,
    check_depth: extern "C" fn(c_int),
    timing: extern "C" fn(*const c_char),
    msg_scroll: *mut c_int,
    exmode: *const bool,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_execute_env(env: *const c_char, host: *const Commands) -> c_int {
    unsafe {
        let cmd = os_getenv(env.cast());
        if cmd.is_null() {
            return 0;
        }
        let h = &*host;
        estack_push(7, env, 0);
        let depth = *h.depth;
        let saved = *h.context;
        (*h.context).id = -4;
        (*h.context).sequence = 0;
        (*h.context).line = 0;
        do_cmdline_cmd(cmd.cast());
        (h.check_depth)(depth);
        estack_pop();
        *h.context = saved;
        xfree(cmd.cast());
        1
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_exe_pre_commands(
    cmds: *const *const c_char,
    count: c_int,
    label: *const c_char,
    host: *const Commands,
) {
    if count <= 0 {
        return;
    }
    unsafe {
        let h = &*host;
        *(h.cursor)() = 0;
        estack_push(6, label, 0);
        let depth = *h.depth;
        (*h.context).id = -2;
        for i in 0..count as usize {
            do_cmdline_cmd(*cmds.add(i));
        }
        (h.check_depth)(depth);
        estack_pop();
        (*h.context).id = 0;
        (h.timing)(c"--cmd commands".as_ptr());
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_exe_commands(
    cmds: *const *mut c_char,
    to_free: *const c_char,
    count: c_int,
    tagname: *const c_char,
    quickfix: bool,
    host: *const Commands,
) {
    unsafe {
        let h = &*host;
        *h.msg_scroll = 1;
        let cursor = (h.cursor)();
        if tagname.is_null() && *cursor <= 1 {
            *cursor = 0;
        }
        estack_push(6, c"command line".as_ptr(), 0);
        let depth = *h.depth;
        (*h.context).id = -3;
        (*h.context).sequence = 0;
        for i in 0..count as usize {
            do_cmdline_cmd(*cmds.add(i));
            if *to_free.add(i) != 0 {
                xfree((*cmds.add(i)).cast());
            }
        }
        (h.check_depth)(depth);
        estack_pop();
        (*h.context).id = 0;
        // A command may have switched windows or entered Ex mode.
        let cursor = (h.cursor)();
        if *cursor == 0 {
            *cursor = 1;
        }
        if !*h.exmode {
            *h.msg_scroll = 0;
        }
        if quickfix {
            qf_jump(ptr::null_mut(), 0, 0, 0);
        }
        (h.timing)(c"executing command arguments".as_ptr());
    }
}
