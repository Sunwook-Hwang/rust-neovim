//! Link-time upcall targets exported for L0 `reovim-base` (`R1b`).

/// `LOGLVL_WRN` of `log.h`.
const LOGLVL_WRN: i32 = 3;

/// # Safety
/// Link-time upcall target invoked from `reovim_base::garray_retired::reovim_array_warn`.
#[unsafe(export_name = "reovim_upcall_l0_array_warn")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_array_warn(kind: i32, a: usize, b: usize) {
    // SAFETY: forwards the exact `__func__` and `__LINE__` of the retired `garray.c` callback.
    unsafe {
        if kind == 0 {
            crate::logging::log_fmt(
                LOGLVL_WRN,
                core::ptr::null(),
                c"reovim_array_warn",
                22,
                true,
                format_args!("trying to set an invalid ga_growsize: {}", a as i32),
            );
        } else if kind == 1 {
            crate::logging::log_fmt(
                LOGLVL_WRN,
                core::ptr::null(),
                c"reovim_array_warn",
                24,
                true,
                format_args!("ga_growsize({}) is less than 1", a as i32),
            );
        } else {
            crate::logging::log_fmt(
                LOGLVL_WRN,
                core::ptr::null(),
                c"reovim_array_warn",
                26,
                true,
                format_args!("wrong item size ({a}), should be {}", b as i32),
            );
        }
    }
}

/// # Safety
/// `ptr` must point to `len` readable bytes (UTF-8 error message for `siemsg_bytes`).
#[unsafe(export_name = "reovim_upcall_l0_siemsg_bytes")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_siemsg_bytes(ptr: *const u8, len: usize) {
    // SAFETY: caller guarantees `ptr` addresses `len` readable bytes.
    unsafe {
        let bytes = core::slice::from_raw_parts(ptr, len);
        crate::message::siemsg_bytes(bytes);
    }
}

/// # Safety
/// `name` must point to a NUL-terminated Vim variable name.
#[unsafe(export_name = "reovim_upcall_l0_get_var_value")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_get_var_value(name: *const u8) -> *mut u8 {
    // SAFETY: forwards to internal `get_var_value` entry point.
    unsafe { crate::value::expression::evaluator::vars::retired::entry_get_var_value(name) }
}

/// # Safety
/// Returns a pointer to the static `transchar` buffer for character `c`.
#[unsafe(export_name = "reovim_upcall_l0_transchar")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_transchar(c: i32) -> *const u8 {
    // SAFETY: forwards to internal `transchar` entry point.
    unsafe { crate::value::expression::text::retired::entry_transchar(c).cast_const() }
}

/// # Safety
/// `p1`/`p2` point to UTF-8 sequences; `state` is optional composition state.
#[unsafe(export_name = "reovim_upcall_l0_utf_composinglike")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_utf_composinglike(
    p1: *const u8,
    p2: *const u8,
    state: *mut i32,
) -> bool {
    // SAFETY: forwards to internal `utf_composinglike` entry point.
    unsafe { crate::value::mbyte::retired::utf_composinglike(p1, p2, state) }
}

/// # Safety
/// Returns the current process ID.
#[unsafe(export_name = "reovim_upcall_l0_os_get_pid")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_os_get_pid() -> i64 {
    crate::environment::reovim_os_get_pid()
}

/// # Safety
/// Forwards `reovim_log_path_init` for `reovim-base::logging_records`.
#[unsafe(export_name = "reovim_upcall_l0_log_path_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_log_path_init(
    path: *mut core::ffi::c_char,
    capacity: usize,
    state_home: core::ffi::c_int,
    warn: unsafe extern "C" fn(*const core::ffi::c_char, core::ffi::c_int),
) {
    // SAFETY: caller upholds `reovim_log_path_init` buffer and callback contract.
    unsafe { crate::logging::reovim_log_path_init(path, capacity, state_home, warn) }
}

/// # Safety
/// Forwards `reovim_os_exepath` for `reovim-base::logging_trace`.
#[unsafe(export_name = "reovim_upcall_l0_os_exepath")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_os_exepath(buf: *mut u8, size: *mut usize) -> i32 {
    // SAFETY: caller upholds `reovim_os_exepath` buffer and size contract.
    unsafe { crate::filesystem::operations::reovim_os_exepath(buf, size) }
}

/// # Safety
/// Forwards `reovim_os_getenv_noalloc` for `reovim-base::environment_users`.
#[unsafe(export_name = "reovim_upcall_l0_os_getenv_noalloc")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_os_getenv_noalloc(name: *const u8) -> *const u8 {
    // SAFETY: caller upholds NUL-terminated `name` pointer contract.
    unsafe { crate::environment::access::reovim_os_getenv_noalloc(name) }
}

/// # Safety
/// `ptr` must point to `len` readable bytes (UTF-8 error message for `semsg_bytes`).
#[unsafe(export_name = "reovim_upcall_l0_semsg_bytes")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_semsg_bytes(ptr: *const u8, len: usize) {
    // SAFETY: caller guarantees `ptr` addresses `len` readable bytes.
    unsafe {
        let bytes = core::slice::from_raw_parts(ptr, len);
        crate::message::semsg_bytes(bytes);
    }
}

/// # Safety
/// Forwards `utf16_to_utf8` for `reovim-base::environment_{identity,users}` on Windows.
#[cfg(windows)]
#[unsafe(export_name = "reovim_upcall_l0_utf16_to_utf8")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_utf16_to_utf8(
    input: *const u16,
    length: i32,
    output: *mut *mut u8,
) -> i32 {
    // SAFETY: caller upholds `utf16_to_utf8` buffer contract.
    unsafe { crate::value::mbyte::utf16_to_utf8(input, length, output) }
}

/// # Safety
/// `text` and `esc_chars` must be valid NUL-terminated strings.
#[unsafe(export_name = "reovim_upcall_l0_escape_text")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_escape_text(
    text: *const u8,
    esc_chars: *const u8,
    cc: core::ffi::c_char,
    bsl: bool,
) -> *mut u8 {
    unsafe extern "C" fn alloc(size: usize) -> *mut u8 {
        // SAFETY: forwards to editor allocator.
        unsafe { crate::allocation::xmalloc(size).cast() }
    }
    unsafe extern "C" fn escape_rem_backslash(p: *const u8) -> bool {
        // SAFETY: `p` is a valid pointer inside the NUL-terminated buffer being escaped.
        unsafe {
            crate::value::expression::text::reovim_rem_backslash(
                &raw const crate::value::expression::text::retired::reovim_text_host,
                p,
            )
        }
    }
    // SAFETY: caller guarantees `text` and `esc_chars` are NUL-terminated and the message host is live.
    unsafe {
        let msg = &crate::decoration_provider::reovim_message_core_host;
        crate::text_unicode::reovim_text_escape(
            text,
            esc_chars,
            cc,
            bsl,
            escape_rem_backslash,
            msg.breaks(),
            *msg.arabic() != 0 && *msg.bidi() == 0,
            alloc,
        )
    }
}
