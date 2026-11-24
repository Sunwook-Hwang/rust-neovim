//! Retired `msgpack_rpc/packer.c` (REOVIM_RUST_CORE): its exported C entry points and
//! the `reovim_packer_host` table now live here. Every entry point calls the Rust
//! packer kernel with the table directly; every scalar of the table is the value of the
//! original C initializer and every pointer names the same object or function (checked
//! by `tests/evalrpc_retired_msgpack_verify.py`).
use super::packer::{
    Buffer, Host, reovim_rpc_mpack_bin, reovim_rpc_mpack_check_buffer, reovim_rpc_mpack_ext,
    reovim_rpc_mpack_float8, reovim_rpc_mpack_handle, reovim_rpc_mpack_integer,
    reovim_rpc_mpack_object, reovim_rpc_mpack_object_array, reovim_rpc_mpack_object_inner,
    reovim_rpc_mpack_raw, reovim_rpc_mpack_str, reovim_rpc_mpack_uint64,
    reovim_rpc_packer_string_buffer, reovim_rpc_packer_take_string,
};
use crate::decoration::{ApiArray as Array, ApiObject as Object, ApiString as String};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

/// Test-only `api_free_luaref` callback override used by the standalone C/Rust MessagePack
/// packer comparison tests (`tests/rpc_*`, `tests/event_packer_compare.py`).
#[unsafe(no_mangle)]
pub static REOVIM_RPC_PACKER_FREE_LUAREF_HOOK: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

pub(super) unsafe fn api_free_luaref(reference: i32) {
    let hook = REOVIM_RPC_PACKER_FREE_LUAREF_HOOK.load(Ordering::Acquire);
    if !hook.is_null() {
        let cb: unsafe extern "C" fn(i32) = unsafe { core::mem::transmute(hook) };
        unsafe { cb(reference) };
        return;
    }
    unsafe {
        crate::lua::converter::executor::reovim_lua_free_ref(
            reference,
            crate::host_tables::lua_runtime(),
        );
    }
}

/// `LUA_NOREF` (lauxlib.h).
pub(super) const LUA_NOREF: i32 = -2;
/// `EXT_OBJECT_TYPE_SHIFT` = `kObjectTypeBuffer`.
pub(super) const EXT_OBJECT_TYPE_SHIFT: i32 = 8;

/// `reovim_packer_host` of the retired `packer.c` (retired zero-state token).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_packer_host: Host = 0;

fn host() -> *const Host {
    &raw const reovim_packer_host
}

/// # Safety
/// `packer` is a live `PackerBuffer` (original C contract).
#[unsafe(export_name = "mpack_check_buffer")]
pub unsafe extern "C" fn mpack_check_buffer(buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_check_buffer(buffer, host()) }
}

/// # Safety
/// `*ptr` has room for 9 bytes.
#[unsafe(export_name = "mpack_uint64")]
pub unsafe extern "C" fn mpack_uint64(out: *mut *mut u8, value: u64) {
    unsafe { reovim_rpc_mpack_uint64(out, value, host()) }
}

/// # Safety
/// `*ptr` has room for 9 bytes.
#[unsafe(export_name = "mpack_integer")]
pub unsafe extern "C" fn mpack_integer(out: *mut *mut u8, value: i64) {
    unsafe { reovim_rpc_mpack_integer(out, value, host()) }
}

/// # Safety
/// `*ptr` has room for 9 bytes.
#[unsafe(export_name = "mpack_float8")]
pub unsafe extern "C" fn mpack_float8(out: *mut *mut u8, value: f64) {
    unsafe { reovim_rpc_mpack_float8(out, value, host()) }
}

/// # Safety
/// `value` is readable, `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_str")]
pub unsafe extern "C" fn mpack_str(value: String, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_str(value, buffer, host()) }
}

/// # Safety
/// `value` is readable, `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_bin")]
pub unsafe extern "C" fn mpack_bin(value: String, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_bin(value, buffer, host()) }
}

/// # Safety
/// `data[..len]` is readable, `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_raw")]
pub unsafe extern "C" fn mpack_raw(data: *const u8, len: usize, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_raw(data, len, buffer, host()) }
}

/// # Safety
/// `data[..len]` is readable, `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_ext")]
pub unsafe extern "C" fn mpack_ext(data: *mut u8, len: usize, kind: i8, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_ext(data, len, kind, buffer, host()) }
}

/// # Safety
/// `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_handle")]
pub unsafe extern "C" fn mpack_handle(kind: i32, value: i32, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_handle(kind, value, buffer, host()) }
}

/// # Safety
/// `value` is a valid `Object`, `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_object")]
pub unsafe extern "C" fn mpack_object(value: *mut Object, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_object(value, buffer, host()) }
}

/// # Safety
/// `value` holds valid `Object`s, `buffer` is a live `PackerBuffer`.
#[unsafe(export_name = "mpack_object_array")]
pub unsafe extern "C" fn mpack_object_array(value: Array, buffer: *mut Buffer) {
    unsafe { reovim_rpc_mpack_object_array(value, buffer, host()) }
}

/// # Safety
/// Same contract as the C `mpack_object_inner` (`current` and `buffer` non-null).
#[unsafe(export_name = "mpack_object_inner")]
pub unsafe extern "C" fn mpack_object_inner(
    current: *mut Object,
    container: *mut Object,
    index: usize,
    buffer: *mut Buffer,
) {
    unsafe { reovim_rpc_mpack_object_inner(current, container, index, buffer, host()) }
}

/// # Safety
/// The returned buffer is released through `packer_take_string`.
#[unsafe(export_name = "packer_string_buffer")]
pub unsafe extern "C" fn packer_string_buffer() -> Buffer {
    unsafe { reovim_rpc_packer_string_buffer(host()) }
}

/// # Safety
/// `buffer` comes from `packer_string_buffer`.
#[unsafe(export_name = "packer_take_string")]
pub unsafe extern "C" fn packer_take_string(buffer: *mut Buffer) -> String {
    unsafe { reovim_rpc_packer_take_string(buffer, host()) }
}
