//! Link-time downcalls to `L8 reovim-runtime` and `L9 reovim-lsp-ts` (`R1b`).
//!
//! All 17 symbols here are cold lifecycle/Ex-command/unload boundaries resolved at
//! link time with zero runtime hook tables and compile-time signature verification
//! in `crate::upcall_checks_l8_l9`.

#![allow(dead_code, improper_ctypes)]

#[cfg(feature = "steel")]
use crate::value::Value;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // L8 reovim-runtime
    #[cfg(not(test))]
    pub fn reovim_upcall_l8_flush_deferred_insert_shows();
    #[cfg(not(test))]
    pub fn reovim_upcall_l8_run_checkhealth(
        mods_ptr: *const u8,
        mods_len: usize,
        arg_ptr: *const u8,
        arg_len: usize,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_l8_health_complete_names(out: *mut Vec<String>);

    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l8_try_call_native_man_fn(
        name_ptr: *const u8,
        name_len: usize,
        args: *mut Value,
        count: i32,
        result: *mut Value,
    ) -> bool;

    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l8_dump_filetype_stats();
    #[cfg(not(test))]
    pub fn reovim_upcall_l8_matchparen_load_native();
    #[cfg(not(test))]
    pub fn reovim_upcall_l8_discard_processes();
    pub fn reovim_upcall_l8_shada_check_marks_read();
    pub fn reovim_upcall_l8_shada_read_everything(
        path: *const u8,
        force: bool,
        missing_ok: bool,
    ) -> i32;
    pub fn reovim_upcall_l8_shada_encode_buflist() -> crate::script::api_object::ApiString;
    pub fn reovim_upcall_l8_shada_encode_gvars() -> crate::script::api_object::ApiString;
    pub fn reovim_upcall_l8_shada_encode_jumps() -> crate::script::api_object::ApiString;
    pub fn reovim_upcall_l8_shada_encode_regs() -> crate::script::api_object::ApiString;
    pub fn reovim_upcall_l8_shada_read_string(
        data: crate::script::api_object::ApiString,
        flags: i32,
    );

    // L9 reovim-lsp-ts
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_lsp_dump_send_stats();
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ex_lsp(arg_ptr: *const u8, arg_len: usize);
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_lsp_complete(
        line_ptr: *const u8,
        line_len: usize,
        out: *mut Vec<String>,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_lsp_terminate_remaining();
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_lsp_client_count() -> usize;
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ts_discard_bg_parses();
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ts_on_buffer_unload(bufnr: i32);
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ts_active_highlight_lang(bufnr: i32, out: *mut Option<String>);
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ts_stop_in_editor(bufnr: i32) -> bool;
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ts_start_in_editor(bufnr: i32, lang_ptr: *const u8, lang_len: usize);
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_ts_get_captures_at_cursor(win: i32, out: *mut Vec<String>);
    #[cfg(not(test))]
    pub fn reovim_upcall_l9_read_memline_line(bufnr: i32, row: usize, out: *mut String);

    // L10 reovim-steel (startup hook registration + Ex/eval/API entry points)
    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l10_register_editor_hooks();
    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l10_ex_steel(command: *mut crate::value::abi_types::ExCommand);
    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l10_ex_steeldo(command: *mut crate::value::abi_types::ExCommand);
    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l10_ex_steelfile(command: *mut crate::value::abi_types::ExCommand);
    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l10_f_steeleval(
        args: *mut Value,
        result: *mut Value,
        data: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(all(feature = "steel", not(test)))]
    pub fn reovim_upcall_l10_nvim_exec_steel(
        code: crate::script::api_object::ApiString,
        args: crate::script::api_object::ApiArray,
        arena: *mut crate::allocation::Arena,
        err: *mut crate::script::api_object::ApiError,
    ) -> crate::script::api_object::ApiObject;
}

#[cfg(test)]
pub use l8_test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod l8_test_stubs {
    #[cfg(feature = "steel")]
    use super::Value;

    pub unsafe extern "C-unwind" fn reovim_upcall_l8_flush_deferred_insert_shows() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_run_checkhealth(
        _: *const u8,
        _: usize,
        _: *const u8,
        _: usize,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_health_complete_names(_: *mut Vec<String>) {}
    #[cfg(feature = "steel")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_try_call_native_man_fn(
        _: *const u8,
        _: usize,
        _: *mut Value,
        _: i32,
        _: *mut Value,
    ) -> bool {
        false
    }
    #[cfg(feature = "steel")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_dump_filetype_stats() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_matchparen_load_native() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_discard_processes() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_check_marks_read() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_read_everything(
        _: *const u8,
        _: bool,
        _: bool,
    ) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_buflist()
    -> crate::script::api_object::ApiString {
        crate::script::api_object::ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        }
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_gvars()
    -> crate::script::api_object::ApiString {
        crate::script::api_object::ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        }
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_jumps()
    -> crate::script::api_object::ApiString {
        crate::script::api_object::ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        }
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_regs()
    -> crate::script::api_object::ApiString {
        crate::script::api_object::ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        }
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_read_string(
        _: crate::script::api_object::ApiString,
        _: i32,
    ) {
    }
}

#[cfg(test)]
pub use l9_test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod l9_test_stubs {
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_dump_send_stats() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ex_lsp(_: *const u8, _: usize) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_complete(
        _: *const u8,
        _: usize,
        _: *mut Vec<String>,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_terminate_remaining() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_client_count() -> usize {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_discard_bg_parses() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_on_buffer_unload(_: i32) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_active_highlight_lang(
        _: i32,
        _: *mut Option<String>,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_stop_in_editor(_: i32) -> bool {
        false
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_start_in_editor(
        _: i32,
        _: *const u8,
        _: usize,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_get_captures_at_cursor(
        _: i32,
        _: *mut Vec<String>,
    ) {
    }
}

#[cfg(all(feature = "steel", test))]
pub use l10_test_stubs::*;

#[cfg(all(feature = "steel", test))]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod l10_test_stubs {
    use super::*;
    pub unsafe extern "C-unwind" fn reovim_upcall_l10_register_editor_hooks() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l10_ex_steel(
        _: *mut crate::value::abi_types::ExCommand,
    ) {
        unreachable!("reovim-steel not linked in reovim-state --lib unit tests")
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l10_ex_steeldo(
        _: *mut crate::value::abi_types::ExCommand,
    ) {
        unreachable!("reovim-steel not linked in reovim-state --lib unit tests")
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l10_ex_steelfile(
        _: *mut crate::value::abi_types::ExCommand,
    ) {
        unreachable!("reovim-steel not linked in reovim-state --lib unit tests")
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l10_f_steeleval(
        _: *mut Value,
        _: *mut Value,
        _: crate::value::abi_types::EvalFuncData,
    ) {
        unreachable!("reovim-steel not linked in reovim-state --lib unit tests")
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l10_nvim_exec_steel(
        _: crate::script::api_object::ApiString,
        _: crate::script::api_object::ApiArray,
        _: *mut crate::allocation::Arena,
        _: *mut crate::script::api_object::ApiError,
    ) -> crate::script::api_object::ApiObject {
        unreachable!("reovim-steel not linked in reovim-state --lib unit tests")
    }
}

#[cfg(feature = "steel")]
#[inline]
pub(crate) fn register_steel_editor_hooks() {
    // SAFETY: Link-time upcall target verified in `upcall_checks`.
    unsafe { reovim_upcall_l10_register_editor_hooks() }
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[cfg(feature = "steel")]
#[inline]
pub unsafe extern "C-unwind" fn ex_steel(command: *mut crate::value::abi_types::ExCommand) {
    // SAFETY: Link-time upcall target verified in `upcall_checks`.
    unsafe { reovim_upcall_l10_ex_steel(command) }
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[cfg(feature = "steel")]
#[inline]
pub unsafe extern "C-unwind" fn ex_steeldo(command: *mut crate::value::abi_types::ExCommand) {
    // SAFETY: Link-time upcall target verified in `upcall_checks`.
    unsafe { reovim_upcall_l10_ex_steeldo(command) }
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[cfg(feature = "steel")]
#[inline]
pub unsafe extern "C-unwind" fn ex_steelfile(command: *mut crate::value::abi_types::ExCommand) {
    // SAFETY: Link-time upcall target verified in `upcall_checks`.
    unsafe { reovim_upcall_l10_ex_steelfile(command) }
}

/// # Safety
/// `args` and `result` must satisfy the Vimscript eval builtin contract.
#[cfg(feature = "steel")]
#[inline]
pub unsafe extern "C" fn f_steeleval(
    args: *mut Value,
    result: *mut Value,
    data: crate::value::abi_types::EvalFuncData,
) {
    // SAFETY: Link-time upcall target verified in `upcall_checks`.
    unsafe { reovim_upcall_l10_f_steeleval(args, result, data) }
}

/// # Safety
/// Pointers must satisfy the Neovim API dispatch contract.
#[cfg(feature = "steel")]
#[inline]
pub unsafe fn nvim_exec_steel(
    code: crate::script::api_object::ApiString,
    args: crate::script::api_object::ApiArray,
    arena: *mut crate::allocation::Arena,
    err: *mut crate::script::api_object::ApiError,
) -> crate::script::api_object::ApiObject {
    // SAFETY: Link-time upcall target verified in `upcall_checks`.
    unsafe { reovim_upcall_l10_nvim_exec_steel(code, args, arena, err) }
}

#[inline]
pub fn flush_deferred_insert_shows() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_flush_deferred_insert_shows() }
}

#[inline]
pub fn run_checkhealth(mods: &str, arg: &str) {
    // SAFETY: `mods` and `arg` are valid UTF-8 slices for the duration of the call.
    unsafe {
        reovim_upcall_l8_run_checkhealth(mods.as_ptr(), mods.len(), arg.as_ptr(), arg.len());
    }
}

#[inline]
pub fn health_complete_names() -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: `out` is a valid stack-owned `Vec<String>` populated by the upcall.
    unsafe { reovim_upcall_l8_health_complete_names(&raw mut out) };
    out
}

/// # Safety
/// `args` and `result` must satisfy `try_call_native_man_fn`.
#[cfg(feature = "steel")]
#[inline]
pub unsafe fn try_call_native_man_fn(
    name: &[u8],
    args: *mut Value,
    count: i32,
    result: *mut Value,
) -> bool {
    // SAFETY: Caller guarantees valid `Value` pointers; `name` is a valid byte slice.
    unsafe {
        reovim_upcall_l8_try_call_native_man_fn(name.as_ptr(), name.len(), args, count, result)
    }
}

#[cfg(feature = "steel")]
#[inline]
pub fn dump_filetype_stats() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_dump_filetype_stats() }
}

#[inline]
pub fn matchparen_load_native() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_matchparen_load_native() }
}

#[inline]
pub fn discard_processes() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_discard_processes() }
}

#[inline]
pub fn lsp_dump_send_stats() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_lsp_dump_send_stats() }
}

#[inline]
pub fn ex_lsp(arg: &str) {
    // SAFETY: `arg` is a valid UTF-8 slice for the duration of the call.
    unsafe { reovim_upcall_l9_ex_lsp(arg.as_ptr(), arg.len()) }
}

#[inline]
pub fn lsp_complete(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: `line` is valid UTF-8 and `out` is a valid stack-owned `Vec<String>`.
    unsafe { reovim_upcall_l9_lsp_complete(line.as_ptr(), line.len(), &raw mut out) };
    out
}

#[inline]
pub fn lsp_terminate_remaining() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_lsp_terminate_remaining() }
}

#[inline]
pub fn lsp_client_count() -> usize {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_lsp_client_count() }
}

#[inline]
pub fn ts_discard_bg_parses() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_ts_discard_bg_parses() }
}

#[inline]
pub fn ts_on_buffer_unload(bufnr: i32) {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_ts_on_buffer_unload(bufnr) }
}

#[inline]
pub fn ts_active_highlight_lang(bufnr: i32) -> Option<String> {
    let mut out = None;
    // SAFETY: `out` is a valid stack-owned `Option<String>` populated by the upcall.
    unsafe { reovim_upcall_l9_ts_active_highlight_lang(bufnr, &raw mut out) };
    out
}

#[inline]
pub fn ts_stop_in_editor(bufnr: i32) -> bool {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_ts_stop_in_editor(bufnr) }
}

#[inline]
pub fn ts_get_captures_at_cursor(win: i32) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: `out` is a valid stack-owned `Vec<String>` populated by the upcall.
    unsafe { reovim_upcall_l9_ts_get_captures_at_cursor(win, &raw mut out) };
    out
}

#[cfg(not(test))]
#[inline]
pub fn read_memline_line(bufnr: i32, row: usize) -> String {
    let mut out = String::new();
    // SAFETY: `out` is a valid stack-owned `String` populated by the upcall.
    unsafe { reovim_upcall_l9_read_memline_line(bufnr, row, &raw mut out) };
    out
}

#[inline]
pub fn ts_start_in_editor(bufnr: i32, lang: &str) {
    // SAFETY: `lang` is a valid UTF-8 slice for the duration of the call.
    unsafe { reovim_upcall_l9_ts_start_in_editor(bufnr, lang.as_ptr(), lang.len()) }
}
