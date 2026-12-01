//! Compile-time signature verification for `L8`/`L9` link-time upcalls (`R1b`).

#![allow(improper_ctypes, improper_ctypes_definitions)]

use crate::runtime_rs::upcall_exports_l8 as l8;
use crate::upcalls_l8_l9;
#[cfg(feature = "steel")]
use crate::value::Value;

macro_rules! check_upcall {
    ($name:ident, $def:path, $ty:ty) => {
        const _: () = {
            let _: $ty = upcalls_l8_l9::$name;
            let _: $ty = $def;
        };
    };
}

check_upcall!(
    reovim_upcall_l8_flush_deferred_insert_shows,
    l8::reovim_upcall_l8_flush_deferred_insert_shows,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_run_checkhealth,
    l8::reovim_upcall_l8_run_checkhealth,
    unsafe extern "C-unwind" fn(*const u8, usize, *const u8, usize)
);
check_upcall!(
    reovim_upcall_l8_health_complete_names,
    l8::reovim_upcall_l8_health_complete_names,
    unsafe extern "C-unwind" fn(*mut Vec<String>)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l8_try_call_native_man_fn,
    l8::reovim_upcall_l8_try_call_native_man_fn,
    unsafe extern "C-unwind" fn(*const u8, usize, *mut Value, i32, *mut Value) -> bool
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l8_dump_filetype_stats,
    l8::reovim_upcall_l8_dump_filetype_stats,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_matchparen_load_native,
    l8::reovim_upcall_l8_matchparen_load_native,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_discard_processes,
    l8::reovim_upcall_l8_discard_processes,
    unsafe extern "C-unwind" fn()
);
