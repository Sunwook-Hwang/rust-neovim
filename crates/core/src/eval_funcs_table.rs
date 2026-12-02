//! The builtin function table `build.rs` generates from `funcs.generated.h` (`eval/funcs.c`).
//! It lives in reovim-state because the build script that writes it runs here; the lookup
//! and call entry points are in `reovim_expr` (`value::expression::evaluator::funcs_retired`).
#![allow(non_upper_case_globals)]
use crate::value::Value;
use core::ffi::{CStr, c_void};
use core::ptr;

/// `EvalFuncData`: a union of pointers, passed by value to every builtin.
pub use crate::value::abi_types::EvalFuncData as Data;

/// `VimLFunc`.
pub type Function = unsafe extern "C" fn(*mut Value, *mut Value, Data);

/// `EvalFuncDef` (`eval/funcs.h`); `function` is NULL only in the sentinel entry.
#[repr(C)]
pub struct Def {
    pub name: *const u8,
    pub min_argc: u8,
    pub max_argc: u8,
    pub base_arg: u8,
    pub fast: bool,
    pub function: Option<Function>,
    pub data: Data,
}

#[repr(transparent)]
pub struct Functions<const N: usize>([Def; N]);
// SAFETY: the table and the strings and functions it names are never written.
unsafe impl<const N: usize> Sync for Functions<N> {}

pub const MAX_FUNC_ARGS: u8 = 20;
pub const NULL_DATA: Data = Data { null: ptr::null() };
pub const SENTINEL: Def = Def {
    name: ptr::null(),
    min_argc: 0,
    max_argc: 0,
    base_arg: 0,
    fast: false,
    function: None,
    data: NULL_DATA,
};

// Without `REOVIM_EVAL_FUNCS` (plain `cargo`), the generated table is only the sentinel.
#[allow(dead_code, unused_mut, clippy::let_and_return)]
pub mod table {
    use super::*;
    /// `MsgpackRpcRequestHandler` (`api/private/dispatch.h`); only its size is used, to address
    /// `method_handlers[i]`.
    #[repr(C)]
    struct RequestHandler {
        name: *const u8,
        function: *const c_void,
        fast: bool,
        ret_alloc: bool,
    }

    const fn def(name: &CStr, min: u8, max: u8, base: u8, fast: bool, f: Function, d: Data) -> Def {
        Def {
            name: name.as_ptr().cast(),
            min_argc: min,
            max_argc: max,
            base_arg: base,
            fast,
            function: Some(f),
            data: d,
        }
    }
    /// `{ .api_handler = &method_handlers[index] }`.
    const fn api(index: usize) -> Data {
        Data {
            api_handler: (&raw const method_handlers)
                .cast::<RequestHandler>()
                .wrapping_add(index)
                .cast(),
        }
    }
    include!(concat!(env!("OUT_DIR"), "/eval_funcs.rs"));
    /// `functions`, the table itself.
    pub const fn functions() -> *const c_void {
        (&raw const FUNCTIONS).cast()
    }
    pub fn positions() -> &'static [u8] {
        &POSITIONS
    }
    pub fn ranges() -> *const u16 {
        RANGES.as_ptr().cast()
    }
    /// Link stub for `cargo test -p reovim-state`: the real table lives in `reovim-ui`.
    #[cfg(test)]
    #[unsafe(export_name = "method_handlers")]
    static METHOD_HANDLERS_TEST_STUB: [usize; 1] = [0];
    // Link stubs for `cargo test -p reovim-state`: these table entries now live in upper crates.
    #[cfg(test)]
    mod link_test_stubs {
        #[allow(unused_imports)]
        use super::*;
        crate::upcall_link_test_stubs! {
            f_argc(*mut Value, *mut Value, Data);
            f_argidx(*mut Value, *mut Value, Data);
            f_arglistid(*mut Value, *mut Value, Data);
            f_argv(*mut Value, *mut Value, Data);
            f_assert_beeps(*mut Value, *mut Value, Data);
            f_assert_equal(*mut Value, *mut Value, Data);
            f_assert_equalfile(*mut Value, *mut Value, Data);
            f_assert_exception(*mut Value, *mut Value, Data);
            f_assert_fails(*mut Value, *mut Value, Data);
            f_assert_false(*mut Value, *mut Value, Data);
            f_assert_inrange(*mut Value, *mut Value, Data);
            f_assert_match(*mut Value, *mut Value, Data);
            f_assert_nobeep(*mut Value, *mut Value, Data);
            f_assert_notequal(*mut Value, *mut Value, Data);
            f_assert_notmatch(*mut Value, *mut Value, Data);
            f_assert_report(*mut Value, *mut Value, Data);
            f_assert_true(*mut Value, *mut Value, Data);
            f_cindent(*mut Value, *mut Value, Data);
            f_complete(*mut Value, *mut Value, Data);
            f_complete_add(*mut Value, *mut Value, Data);
            f_complete_check(*mut Value, *mut Value, Data);
            f_complete_info(*mut Value, *mut Value, Data);
            f_digraph_get(*mut Value, *mut Value, Data);
            f_digraph_getlist(*mut Value, *mut Value, Data);
            f_digraph_set(*mut Value, *mut Value, Data);
            f_digraph_setlist(*mut Value, *mut Value, Data);
            f_fullcommand(*mut Value, *mut Value, Data);
            f_getchar(*mut Value, *mut Value, Data);
            f_getcharmod(*mut Value, *mut Value, Data);
            f_getcharstr(*mut Value, *mut Value, Data);
            f_getloclist(*mut Value, *mut Value, Data);
            f_getqflist(*mut Value, *mut Value, Data);
            f_setloclist(*mut Value, *mut Value, Data);
            f_setqflist(*mut Value, *mut Value, Data);
            f_getmousepos(*mut Value, *mut Value, Data);
            f_hasmapto(*mut Value, *mut Value, Data);
            f_histadd(*mut Value, *mut Value, Data);
            f_histdel(*mut Value, *mut Value, Data);
            f_histget(*mut Value, *mut Value, Data);
            f_histnr(*mut Value, *mut Value, Data);
            f_indent(*mut Value, *mut Value, Data);
            f_last_buffer_nr(*mut Value, *mut Value, Data);
            f_lispindent(*mut Value, *mut Value, Data);
            f_maparg(*mut Value, *mut Value, Data);
            f_mapcheck(*mut Value, *mut Value, Data);
            f_maplist(*mut Value, *mut Value, Data);
            f_mapset(*mut Value, *mut Value, Data);
            f_preinserted(*mut Value, *mut Value, Data);
            f_rpcstart(*mut Value, *mut Value, Data);
            f_rpcstop(*mut Value, *mut Value, Data);
            f_screenpos(*mut Value, *mut Value, Data);
            f_termopen(*mut Value, *mut Value, Data);
            f_test_garbagecollect_now(*mut Value, *mut Value, Data);
            f_test_write_list_log(*mut Value, *mut Value, Data);
            f_virtcol2col(*mut Value, *mut Value, Data);
        }
    }
}
