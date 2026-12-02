//! L4 `eval` link-time downcall shims (C6b). The ones into `command`/`arglist` are in
//! `reovim_command::upcall_exports`, the ones into `value::expression` in
//! `reovim_expr::upcall_exports::c6b`.
#![allow(clippy::too_many_arguments, unused_unsafe, dead_code)]
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;
type Clock = unsafe extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;
const OPT: *const crate::options::OptionHost =
    (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast();

macro_rules! e {
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: L4 eval link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

e!(reovim_upcall_l4e_menu_is_separator, (a: U) -> B, crate::upcalls_l6_ui::reovim_upcall_l6u_menu_is_separator(a));
