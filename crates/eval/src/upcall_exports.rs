//! L4 link-time downcall shims defined in `reovim-eval` (decls in `reovim_state::upcalls_l4_eval`).
use core::ffi::c_void;
type N = i32;
type V = *mut c_void;
type U = *const u8;
macro_rules! e {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L4 ex_session ABI contract.
            unsafe { $b }
        }
    };
}
e!(reovim_upcall_l4e_put_eol, (a: V) -> N, crate::ex_session::reovim_put_eol(a));
e!(reovim_upcall_l4e_put_line, (a: V, b: U) -> N, crate::ex_session::reovim_put_line(a, b));
