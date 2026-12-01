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
