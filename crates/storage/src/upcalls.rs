//! Link-time downcalls from L2 `reovim-storage` to higher layers (`R1b`).
//!
//! Every symbol here is already exported with `#[unsafe(no_mangle)]` by `reovim-core`, so
//! linking resolves a direct call with zero `nm -gU` diff. Exact signatures are verified at
//! compile time in `reovim-core`'s `upcall_checks.rs`.

use reovim_base::array_host::GArray;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    /// `ga_init(gap, itemsize, growsize)` of `foundations/garray_retired.rs`.
    pub fn ga_init(gap: *mut GArray, itemsize: i32, growsize: i32);
    /// `ga_concat_len(gap, s, len)` of `foundations/garray_retired.rs`.
    pub fn ga_concat_len(gap: *mut GArray, s: *const u8, len: usize);
}
