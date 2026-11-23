//! `decoration_provider.c` is not compiled under REOVIM_RUST_CORE: its C entry points, the
//! `decor_providers` vector, the `reovim_decor_provider_host` and
//! `reovim_decoration_diagnostic_host` tables and their two static callbacks live here.
//!
//! Non-pointer Host values are the C expressions of the retired initializers, written as
//! numbers with the expression in a comment; `tests/deco_retired_extmark_provider_verify.py`
//! checks every field against the C headers.
use crate::api::incoming;
use crate::decoration::{
    self, ApiArray, ApiError, ApiObject, DecorState, Provider, ProviderHost, ProviderVec,
};
use core::ffi::{CStr, c_void};

#[repr(transparent)]
pub struct SyncHost<T>(pub T);
// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects that
// are only used from the editor thread.
unsafe impl<T> Sync for SyncHost<T> {}

// The one extern block of both retired files: the C objects named by
// `reovim_decor_provider_host`, `reovim_decoration_diagnostic_host` and (via `pub(crate)`)
// `reovim_extmark_host` in `crate::extmark::native`.
unsafe extern "C" {
    static reovim_allocation_host: u8;
    static reovim_message_core_host: u8;
    pub(crate) static reovim_decoration_host: u8;
    static reovim_highlight_core_host: u8;
    pub(crate) static reovim_marktree_host: u8;
    pub(crate) static reovim_decoration_lifecycle_host: u8;
    pub(crate) static mut curbuf: *mut c_void;
    pub(crate) static mut curbuf_splice_pending: u8;
    static mut textlock: i32;
    static display_tick: u64;
    static mut decor_state: DecorState;
    static mut ns_hl_active: i32;
}

// The C initializer named these `C-unwind` Rust callbacks through `extern` declarations with the
// host's plain C function types; the transmutes are that same reinterpretation.
type ToBool = unsafe extern "C" fn(ApiObject, bool, *mut ApiError) -> bool;
type FreeObject = unsafe extern "C" fn(ApiObject);
type FreeArray = unsafe extern "C" fn(ApiArray);
const TO_BOOL: ToBool = unsafe {
    core::mem::transmute::<
        unsafe extern "C-unwind" fn(ApiObject, bool, *mut ApiError) -> bool,
        ToBool,
    >(incoming::reovim_api_indirect_reovim_provider_bool)
};
const FREE_OBJECT: FreeObject = unsafe {
    core::mem::transmute::<unsafe extern "C-unwind" fn(ApiObject), FreeObject>(
        incoming::reovim_api_direct_api_free_object,
    )
};
const FREE_ARRAY: FreeArray = unsafe {
    core::mem::transmute::<unsafe extern "C-unwind" fn(ApiArray), FreeArray>(
        incoming::reovim_api_direct_api_free_array,
    )
};

/// `static kvec_t(DecorProvider) decor_providers = KV_INITIAL_VALUE;`
static mut DECOR_PROVIDERS: ProviderVec = ProviderVec {
    size: 0,
    capacity: 0,
    items: core::ptr::null_mut(),
};

/// `ELOG("%s", text)` of the retired `reovim_provider_log` (decoration_provider.c:40).
unsafe extern "C" fn reovim_provider_log(text: *const u8) {
    unsafe {
        crate::logging::log_cstr(
            4, // LOGLVL_ERR
            core::ptr::null(),
            c"reovim_provider_log",
            40,
            true,
            CStr::from_ptr(text.cast()),
        );
    }
}

/// `&kv_a(decor_providers, index)` of the retired `reovim_provider_reserve`.
unsafe extern "C" fn reovim_provider_reserve(index: usize) -> *mut Provider {
    unsafe {
        let v = &raw mut DECOR_PROVIDERS;
        if (*v).capacity <= index {
            (*v).size = index + 1;
            // kv_roundup32
            let mut capacity = index;
            capacity |= capacity >> 1;
            capacity |= capacity >> 2;
            capacity |= capacity >> 4;
            capacity |= capacity >> 8;
            capacity |= capacity >> 16;
            capacity += 1;
            (*v).capacity = capacity;
            (*v).items =
                crate::allocation::xrealloc((*v).items.cast(), size_of::<Provider>() * capacity)
                    .cast();
        } else if (*v).size <= index {
            (*v).size = index + 1;
        }
        (*v).items.add(index)
    }
}

#[unsafe(export_name = "reovim_decoration_diagnostic_host")]
pub static REOVIM_DECORATION_DIAGNOSTIC_HOST: SyncHost<crate::decoration_diagnostic::Host> =
    SyncHost(crate::decoration_diagnostic::Host {
        allocation: (&raw const reovim_allocation_host).cast(),
        describe: crate::api::extmark::reovim_api_describe_ns_native,
        log: reovim_provider_log,
        messages: (&raw const reovim_message_core_host).cast(),
    });

#[unsafe(export_name = "reovim_decor_provider_host")]
pub static REOVIM_DECOR_PROVIDER_HOST: SyncHost<ProviderHost> = SyncHost(ProviderHost {
    providers: &raw mut DECOR_PROVIDERS,
    textlock: &raw mut textlock,
    display_tick: &raw const display_tick,
    running: unsafe { &raw mut decor_state.running_provider },
    current_end: unsafe { &raw const decor_state.current_end },
    future_begin: unsafe { &raw const decor_state.future_begin },
    ranges_size: unsafe { &raw const decor_state.indices.size },
    active_namespace: &raw mut ns_hl_active,
    // LUA_NOREF
    no_ref: -2,
    // offsetof(win_T, handle / w_buffer / w_topline / w_botline)
    win_handle: 0,
    win_buffer: 8,
    win_topline: 364,
    win_botline: 608,
    // offsetof(buf_T, handle / b_ml.ml_line_count / b_marktree), offsetof(MarkTree, n_keys)
    buf_handle: 0,
    buf_lines: 8,
    buf_marktree: 12504,
    tree_keys: 32,
    to_bool: TO_BOOL,
    diagnostics: &raw const REOVIM_DECORATION_DIAGNOSTIC_HOST.0,
    free_object: FREE_OBJECT,
    free_array: FREE_ARRAY,
    reserve: reovim_provider_reserve,
    decorations: (&raw const reovim_decoration_host).cast(),
    highlight: (&raw const reovim_highlight_core_host).cast(),
});
const H: *const ProviderHost = &raw const REOVIM_DECOR_PROVIDER_HOST.0;

/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_spell(
    wp: *mut c_void,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    unsafe {
        decoration::reovim_decor_providers_invoke_spell(
            wp, start_row, start_col, end_row, end_col, H,
        )
    }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_conceal_line(wp: *mut c_void, row: i32) -> bool {
    unsafe { decoration::reovim_decor_providers_invoke_conceal_line(wp, row, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_start() {
    unsafe { decoration::reovim_decor_providers_start(H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_win(wp: *mut c_void) {
    unsafe { decoration::reovim_decor_providers_invoke_win(wp, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_line(wp: *mut c_void, row: i32) {
    unsafe { decoration::reovim_decor_providers_invoke_line(wp, row, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_range(
    wp: *mut c_void,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    unsafe {
        decoration::reovim_decor_providers_invoke_range(
            wp, start_row, start_col, end_row, end_col, H,
        )
    }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_buf(buf: *mut c_void) {
    unsafe { decoration::reovim_decor_providers_invoke_buf(buf, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_providers_invoke_end() {
    unsafe { decoration::reovim_decor_providers_invoke_end(H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_provider_invalidate_hl() {
    unsafe { decoration::reovim_decor_provider_invalidate_hl(H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_decor_provider(ns_id: i32, force: bool) -> *mut Provider {
    unsafe { decoration::reovim_get_decor_provider(ns_id, force, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_provider_clear(p: *mut Provider) {
    unsafe { decoration::reovim_decor_provider_clear(p, H) }
}
/// # Safety
/// Same contract as the retired `decoration_provider.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn decor_free_all_mem() {
    unsafe { decoration::reovim_decor_free_all_mem(H) }
}
