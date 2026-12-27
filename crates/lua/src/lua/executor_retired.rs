//! Retired `lua/executor.c` (REOVIM_RUST_CORE): its C entry points, `active_lstate`, the
//! file-scope state (`global_lstate`, `in_fast_callback`, `in_script`, `require_ref`,
//! `main_thread`, `reovim_lua_key_recursive`), the generated
//! `builtin_modules` table, and luv/event/timer host helpers live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
pub(super) use crate::ffi::libc_ext::pthread_exit;
use crate::garray::GArray;
pub(super) use crate::lua::luv::luaopen_luv;
pub(super) use crate::lua::luv::{luv_set_callback, luv_set_cthread, luv_set_loop, luv_set_thread};
use crate::runtime_rs::uv::os::ThreadId;
use crate::startup::globals_retired as globals;
use core::mem::size_of;
use core::sync::atomic::{AtomicBool, AtomicI32};
use reovim_base::SyncCell;

pub(super) use crate::lua::converter::api_wrappers_retired::nlua_add_api_functions;
pub(super) use crate::message::msg_putchar;
pub(super) use crate::paths::retired::entry_fix_fname as fix_fname;
pub(super) use crate::profile_retired::time_msg;
pub(super) use crate::profile_retired::{time_pop, time_push};
pub(super) use crate::screen::retired::redraw_curbuf_later;
pub(super) use crate::storage::memline::native::{ml_get_buf, ml_get_buf_len, ml_replace};
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;

pub(super) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(super) use crate::completion::ex_getln_retired::{
    c_cmdpreview_get_bufnr as cmdpreview_get_bufnr, c_cmdpreview_get_ns as cmdpreview_get_ns,
    c_script_get as script_get, c_ui_ext_cmdline_block_leave as ui_ext_cmdline_block_leave,
};
pub(super) use crate::completion::ex_getln_retired::{
    c_get_user_input as get_user_input,
    c_ui_ext_cmdline_block_append as ui_ext_cmdline_block_append,
};
pub(super) use crate::completion::user_context::usercmd_retired::uc_mods;
pub(super) use crate::completion::user_context::usercmd_retired::uc_split_args_iter;
pub(super) use crate::event::rpc_channel::retired::{rpc_send_call, rpc_send_event};
pub(super) use crate::input::buffer::retired::vgetc;
pub(super) use crate::lua::converter::treesitter::retired::nlua_treesitter_init;
pub(super) use crate::os_time::entry_os_hrtime as os_hrtime;
pub(super) use crate::runtime::retired::{
    c_cmd_source_buffer as cmd_source_buffer, c_find_script_by_name as find_script_by_name,
    c_new_script_item as new_script_item, c_script_is_lua as script_is_lua,
};
pub(super) use crate::startup::main_retired::os_exit;
pub(super) use crate::startup::main_retired::preserve_exit;
pub(super) use crate::ui::retired::ui_has;
pub(super) use crate::ui::retired::{ui_add_cb, ui_flush, ui_remove_cb};

// Values of the original C expressions (the test checks each one against C).
pub(crate) const IOSIZE: usize = 1025;
/// `LUA_ERRMEM`, `LUVF_CALLBACK_NOEXIT`.
pub(crate) const LUA_ERRMEM: i32 = 4;
pub(crate) const LUVF_CALLBACK_NOEXIT: i32 = 1;
pub(crate) const CMD_equal: i32 = 552;
pub(crate) const UPD_NOT_VALID: i32 = 40;
/// `EX_NOSPC`, `EX_NEEDARG`, `EX_EXTRA`.
pub(crate) const ARGUMENT_FLAGS: [u32; 3] = [16, 128, 4];
/// `offsetof(cmdmod_T, cmod_flags / cmod_split / cmod_tab / cmod_verbose)`.
pub(crate) const CMDMOD_OFFSETS: [usize; 4] = {
    use reovim_base::globals_retired as globals;
    [
        globals::CMDMOD_FLAGS,
        globals::CMDMOD_SPLIT,
        globals::CMDMOD_TAB,
        globals::CMDMOD_VERBOSE,
    ]
};
/// `WSP_ABOVE, WSP_BELOW, WSP_TOP, WSP_BOT, WSP_VERT, WSP_HOR`.
pub(crate) const SPLIT_FLAGS: [i32; 6] = [128, 64, 8, 16, 2, 4];
/// `CMOD_SILENT, CMOD_ERRSILENT, CMOD_UNSILENT, CMOD_SANDBOX, CMOD_NOAUTOCMD, CMOD_BROWSE,
/// CMOD_CONFIRM, CMOD_HIDE, CMOD_KEEPALT, CMOD_KEEPJUMPS, CMOD_KEEPMARKS, CMOD_KEEPPATTERNS,
/// CMOD_LOCKMARKS, CMOD_NOSWAPFILE`.
pub(crate) const MODIFIER_FLAGS: [i32; 14] = [
    2, 4, 8, 1, 16, 64, 128, 32, 256, 1024, 512, 4096, 2048, 8192,
];
/// `kUICmdline`.
pub(super) const UI_CMDLINE: i32 = 0;
/// `LUA_REFNIL`.
const LUA_REFNIL: i32 = -1;

const _: () = assert!(size_of::<ApiObject>() == 32);
const _: () = assert!(size_of::<GArray>() == 24);

// File-scope state of the retired file.

/// `lua_State *active_lstate = NULL;`
pub static active_lstate: SyncCell<*mut State> = SyncCell::new(ptr::null_mut());
pub(crate) use crate::script::lua_abi::{global_lstate, in_fast_callback};
pub(crate) static in_script: AtomicBool = AtomicBool::new(false);
pub(crate) static require_ref: AtomicI32 = AtomicI32::new(LUA_REFNIL);
static main_thread: std::sync::Mutex<ThreadId> = std::sync::Mutex::new(ThreadId::UNRECORDED);
thread_local! {
    /// The names `vim._expand_pat` gave, until the completion takes them.
    pub(super) static EXPANDED_NAMES: core::cell::RefCell<reovim_base::found_names::FoundNames> =
        core::cell::RefCell::default();
}
pub(crate) static reovim_lua_key_recursive: AtomicBool = AtomicBool::new(false);

// `static ModuleDef builtin_modules[]` (lua/vim_module.generated.h), embedded by `build.rs`.
include!(concat!(env!("OUT_DIR"), "/lua_modules.rs"));
/// The builtin module table the kernels index.
pub(super) fn builtin_modules() -> &'static [Module] {
    &BUILTIN_MODULES
}

/// As the C function.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn api_free_luaref(ref_: i32) {
    reovim_lua_free_ref(ref_)
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn nlua_is_deferred_safe() -> bool {
    reovim_lua_deferred_safe()
}
// The ported `static` host helpers.

/// A step in the file of `--startuptime`.
pub(super) struct StartupStep {
    relative: u64,
    start: u64,
}

impl StartupStep {
    pub(super) fn is_timed() -> bool {
        globals::time_fd.long(0) != 0
    }

    pub(super) fn begin() -> Self {
        let (mut relative, mut start) = (0, 0);
        time_push(&mut relative, &mut start);
        Self { relative, start }
    }

    /// Writes the line for the module `name`, unless it failed to load.
    pub(super) fn end(self, name: Option<std::ffi::CString>) {
        if let Some(name) = name {
            let text = [b"require('", name.to_bytes(), b"')\0"].concat();
            time_msg(text.as_ptr(), &self.start);
        }
        time_pop(self.relative);
    }
}

/// The number of the Lua script `path`, which gets one if it is new.
pub(super) fn script_of_lua(path: &[u8]) -> i32 {
    let path = [path, b"\0"].concat();
    // SAFETY: `path` ends with a NUL; the full name belongs to the new script, or is freed here.
    unsafe {
        let full = fix_fname(path.as_ptr());
        let mut id = find_script_by_name(full);
        if id > 0 {
            reovim_base::allocation::ops::free(full.cast());
        } else {
            let script = new_script_item(full, &mut id);
            (*script.cast::<crate::value::abi_types::ScriptItem>()).lua = true;
        }
        id
    }
}

/// `path` with the home directory as `~`.
pub(super) fn path_from_home(path: &[u8]) -> Vec<u8> {
    let mut text = vec![0; path.len() + 2];
    let length = crate::environment::home::home_replace_into(path, &mut text, true);
    text.truncate(length);
    text
}

/// Asks for a command of `debug.debug()`; `None` when the user gave up.
pub(super) fn ask_debug_command() -> Option<std::ffi::CString> {
    let args = [
        Value::with_lock(
            TypedPayload::Text(c"lua_debug> ".as_ptr().cast_mut().cast()),
            2,
        ),
        Value::new(TypedPayload::Unknown),
    ];
    let mut input = Value::new(TypedPayload::Unknown);
    // SAFETY: Both arguments live until the call returns, which only reads them.
    unsafe { get_user_input(args.as_ptr(), &mut input, false, false) };
    let command = input.as_text().map(core::ffi::CStr::to_owned);
    if ui_has(UI_CMDLINE) {
        let mut line = [0; IOSIZE];
        let shown = command.as_deref().unwrap_or_default().to_bytes();
        format_lua_debug_line_into(&mut line, shown);
        // SAFETY: `line` ends with a NUL and is copied.
        unsafe { ui_ext_cmdline_block_append(0, line.as_ptr()) };
    } else {
        msg_putchar(10);
    }
    input.clear();
    command
}

/// The words of the argument of a user command, as `<f-args>` splits them.
pub(super) fn split_command_words(argument: &core::ffi::CStr) -> Vec<Vec<u8>> {
    let length = argument.count_bytes();
    let (mut end, mut size) = (0, 0);
    let mut word = vec![0; length];
    let mut words = Vec::new();
    loop {
        // SAFETY: `argument` has `length` bytes, and no word is longer.
        let done = unsafe {
            uc_split_args_iter(
                argument.as_ptr().cast(),
                length,
                &mut end,
                word.as_mut_ptr(),
                &mut size,
            )
        };
        if size > 0 {
            words.push(word[..size].to_vec());
        }
        if done {
            return words;
        }
    }
}

/// The modifiers of the command that runs, as text.
pub(super) fn current_modifiers_text() -> Vec<u8> {
    let mut text = [0; 200];
    // SAFETY: `cmdmod` is a static, which only this thread uses.
    let length = unsafe { uc_mods(&mut text, globals::cmdmod.get().cast_const().cast(), false) };
    text[..length].to_vec()
}

/// Ends the editor, and keeps its swap files, when Lua has no memory for a callback.
pub(super) fn exit_out_of_memory() {
    // SAFETY: The text is static.
    unsafe { preserve_exit(reovim_base::errors::E_OUTOFMEM.as_ptr().cast()) }
}

/// Ends the thread of a worker, whose Lua state is closed.
pub(super) fn end_thread() -> ! {
    // SAFETY: The frames below are those of the thread's own function, which hold nothing.
    unsafe { pthread_exit(ptr::null_mut()) }
}
/// LuaJIT's default panic handler output for an unprotected error, then `exit(EXIT_FAILURE)`.
pub(super) fn reovim_lua_main_thread_current() -> bool {
    main_thread
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .same_as(ThreadId::current())
}
pub(super) fn reovim_lua_record_main_thread() {
    *main_thread.lock().unwrap_or_else(|e| e.into_inner()) = ThreadId::current();
}
/// Pure Safe Rust bounded formatter for `"lua_debug> <text>\0"` into a fixed buffer.
pub fn format_lua_debug_line_into(out: &mut [u8], text: &[u8]) {
    const PREFIX: &[u8] = b"lua_debug> ";
    if out.is_empty() {
        return;
    }
    let limit = out.len() - 1;
    let prefix_len = PREFIX.len().min(limit);
    out[..prefix_len].copy_from_slice(&PREFIX[..prefix_len]);
    let body_len = text.len().min(limit - prefix_len);
    out[prefix_len..prefix_len + body_len].copy_from_slice(&text[..body_len]);
    out[prefix_len + body_len] = 0;
}

#[cfg(test)]
mod executor_retired_safe_tests {
    use super::format_lua_debug_line_into;

    #[test]
    fn format_lua_debug_line_bounds_and_nul_terminates() {
        let mut buf = [0xAAu8; 20];
        format_lua_debug_line_into(&mut buf, b"print(1)");
        assert_eq!(&buf[..20], b"lua_debug> print(1)\0");

        let mut tiny = [0xAAu8; 6];
        format_lua_debug_line_into(&mut tiny, b"abcdef");
        assert_eq!(&tiny[..6], b"lua_d\0");

        let mut empty: [u8; 0] = [];
        format_lua_debug_line_into(&mut empty, b"x");
    }
}
