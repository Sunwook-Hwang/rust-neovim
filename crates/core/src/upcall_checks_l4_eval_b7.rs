//! Compile-time signature checks for L4 downcalls defined in `reovim_eval::upcall_exports` (B7).
use core::ffi::c_void;
type N = i32;
type V = *mut c_void;
type U = *const u8;

macro_rules! c {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_eval::upcall_exports::$n;
    };
}

c!(reovim_upcall_l4e_put_eol, (V) -> N);
c!(reovim_upcall_l4e_put_line, (V, U) -> N);
