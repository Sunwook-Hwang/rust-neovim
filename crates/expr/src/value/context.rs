//! Editor context stack and function snapshots share Native value ownership.
use super::*;
use crate::allocation::{self, Arena};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::options::{OptionData, OptionString, OptionValue};
use crate::value::expression::evaluator::{parser, userfunc};
use reovim_features::safe_facade::{TypvalMut, TypvalRef};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Context {
    pub(crate) regs: ApiString,
    pub(crate) jumps: ApiString,
    pub(crate) bufs: ApiString,
    pub(crate) gvars: ApiString,
    pub(crate) funcs: ApiArray,
}
#[repr(C)]
pub struct ContextVec {
    size: usize,
    capacity: usize,
    items: *mut Context,
}
#[allow(non_upper_case_globals)]
pub static kCtxAll: i32 = 63;

thread_local! {
    static CTX_STACK: core::cell::RefCell<Vec<Context>> = const { core::cell::RefCell::new(Vec::new()) };
}

const OPT_SHADA: i32 = crate::options::ids::K_OPT_SHADA;
const OPT_GLOBAL: i32 = 1;
const SHADA_READ_FLAGS: i32 = 5;
const NO_ERROR: i32 = -1;
const EXCEPTION_ERROR: i32 = 0;

use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd;

use crate::options::option_retired::c_get_option_value as get_option_value;
use crate::options::option_retired::c_optval_free as optval_free;
use crate::options::option_retired::c_set_option_value as set_option_value;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_buflist as shada_encode_buflist;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_gvars as shada_encode_gvars;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_jumps as shada_encode_jumps;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_regs as shada_encode_regs;

use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_api_clear_error_native as ctx_clear_error,
    reovim_upcall_l6a_reovim_api_copy_array_native as ctx_copy_array,
    reovim_upcall_l6a_reovim_api_copy_object_native as ctx_copy_object,
    reovim_upcall_l6a_reovim_api_direct_api_free_array as ctx_free_array,
    reovim_upcall_l6a_reovim_api_direct_api_free_string as ctx_free_string,
    reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_error as ctx_error,
    reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_execute as ctx_execute,
    reovim_upcall_l6a_reovim_api_object_to_vim_native as ctx_object_to_vim,
    reovim_upcall_l6a_reovim_api_string_to_array_native as ctx_string_to_array,
};
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_read_string as ctx_read_shada;

fn ctx_command(cmd: &core::ffi::CStr) -> i32 {
    // SAFETY: `cmd` is a valid NUL-terminated Vim Ex command string.
    unsafe { do_cmdline_cmd(cmd.as_ptr().cast()) }
}

fn ctx_get_shada() -> OptionValue {
    // SAFETY: `OPT_SHADA` and `OPT_GLOBAL` are valid option indices.
    unsafe { get_option_value(OPT_SHADA, OPT_GLOBAL) }
}
fn ctx_set_shada(value: OptionValue) {
    // SAFETY: `OPT_SHADA` and `OPT_GLOBAL` are valid option indices.
    unsafe {
        set_option_value(OPT_SHADA, value, OPT_GLOBAL);
    }
}

const fn empty_string() -> ApiString {
    ApiString {
        data: ptr::null_mut(),
        size: 0,
    }
}
const fn empty_array() -> ApiArray {
    ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
const fn empty_context() -> Context {
    Context {
        regs: empty_string(),
        jumps: empty_string(),
        bufs: empty_string(),
        gvars: empty_string(),
        funcs: empty_array(),
    }
}

fn is_saveable_func_name(name: &[u8], script_only: bool) -> bool {
    let lambda = name.starts_with(b"<lambda>");
    let script = name.first() == Some(&128);
    !lambda && (!script_only || script)
}

fn free_context_fields(ctx: &mut Context) {
    // SAFETY: Each `Context` field owns its encoded API string or function array.
    unsafe {
        ctx_free_string(ctx.regs);
        ctx_free_string(ctx.jumps);
        ctx_free_string(ctx.bufs);
        ctx_free_string(ctx.gvars);
        ctx_free_array(ctx.funcs);
    }
}

/// # Safety
/// `ctx` must point to a valid, exclusively accessible `Context` with owned API payloads.
pub unsafe extern "C" fn free(ctx: *mut Context) {
    // SAFETY: When non-null, caller guarantees `ctx` is a valid mutable `Context` pointer.
    if let Some(ctx_ref) = unsafe { ctx.as_mut() } {
        free_context_fields(ctx_ref);
    }
}

fn save_functions(ctx: &mut Context, script_only: bool) {
    ctx.funcs = empty_array();
    let table = userfunc::reovim_user_func_tbl_get();
    let mut error = ApiError {
        kind: NO_ERROR,
        message: ptr::null_mut(),
    };
    let mut cmd = Vec::new();
    // SAFETY: Runs on the editor main thread; `table` is the live userfunc hashtab with `mask + 1` slots.
    unsafe {
        if table.is_null() || (*table).array.is_null() {
            return;
        }
        let removed = crate::value::host::removed();
        let slots = core::slice::from_raw_parts((*table).array, (*table).mask + 1);
        for slot in slots {
            if !slot.is_live(removed) {
                continue;
            }
            let key_bytes = core::ffi::CStr::from_ptr(slot.key.cast()).to_bytes();
            if !is_saveable_func_name(key_bytes, script_only) {
                continue;
            }
            cmd.clear();
            cmd.extend_from_slice(b"func! ");
            cmd.extend_from_slice(key_bytes);
            cmd.push(0);
            let text = ctx_execute(
                ApiString {
                    data: cmd.as_mut_ptr(),
                    size: key_bytes.len() + 6,
                },
                &mut error,
            );
            if error.kind == NO_ERROR {
                let array = &mut ctx.funcs;
                if array.size == array.capacity {
                    let capacity = if array.capacity == 0 {
                        8
                    } else {
                        array.capacity * 2
                    };
                    array.items = allocation::reovim_xrealloc(
                        array.items.cast(),
                        capacity * core::mem::size_of::<ApiObject>(),
                    )
                    .cast();
                    array.capacity = capacity;
                }
                let out_slots = core::slice::from_raw_parts_mut(array.items, array.capacity);
                out_slots[array.size] = ApiObject {
                    kind: 4,
                    data: ApiData { string: text },
                };
                array.size += 1;
            }
            ctx_clear_error(&mut error);
        }
    }
}

fn restore_functions(ctx: &Context) {
    if ctx.funcs.items.is_null() || ctx.funcs.size == 0 {
        return;
    }
    // SAFETY: `ctx.funcs.items` holds `ctx.funcs.size` initialized NUL-terminated `ApiObject` strings.
    unsafe {
        let items = core::slice::from_raw_parts(ctx.funcs.items, ctx.funcs.size);
        for item in items {
            ctx_command(core::ffi::CStr::from_ptr(item.data.string.data.cast()));
        }
    }
}

fn array_string(array: ApiArray, error: &mut ApiError) -> ApiString {
    let mut output = empty_string();
    let mut value = Value::unknown();
    // SAFETY: `array` is a valid `ApiArray` and `error` is a valid mutable `ApiError`.
    unsafe {
        ctx_object_to_vim(
            ApiObject {
                kind: 5,
                data: ApiData { array },
            },
            &mut value,
            error,
        );
    }
    let list_ptr = TypvalRef::from_ref(&value).as_list_ptr();
    // SAFETY: `list_ptr`, when `Some`, is a live `List` owned by `value`; `error` is writable.
    unsafe {
        let encoded = list_ptr.is_some_and(|list| {
            parser::reovim_encode_vim_list_to_buf(list, &mut output.size, &mut output.data)
        });
        if !encoded {
            ctx_error(
                error,
                EXCEPTION_ERROR,
                c"E474: Failed to convert list to msgpack string buffer"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    TypvalMut::from_mut(&mut value).clear();
    output
}

/// # Safety
/// Direct C entry point for `ctx_free_all`.
pub unsafe extern "C" fn ctx_free_all() {
    let drained: Vec<Context> = CTX_STACK.with_borrow_mut(core::mem::take);
    for mut ctx in drained {
        free_context_fields(&mut ctx);
    }
}

pub extern "C" fn ctx_size() -> usize {
    CTX_STACK.with_borrow(Vec::len)
}

pub extern "C" fn ctx_get(index: usize) -> *mut Context {
    CTX_STACK.with_borrow_mut(|stack| {
        if index < stack.len() {
            let pos = stack.len() - index - 1;
            &raw mut stack[pos]
        } else {
            ptr::null_mut()
        }
    })
}

/// # Safety
/// Direct C entry point for `ctx_free`.
pub use free as ctx_free;

fn save_context_fields(target: &mut Context, flags: i32) {
    // SAFETY: ShaDa encoder upcalls run on the editor main thread and return owned `ApiString`s.
    unsafe {
        if flags & 1 != 0 {
            target.regs = shada_encode_regs();
        }
        if flags & 2 != 0 {
            target.jumps = shada_encode_jumps();
        }
        if flags & 4 != 0 {
            target.bufs = shada_encode_buflist();
        }
        if flags & 8 != 0 {
            target.gvars = shada_encode_gvars();
        }
    }
    if flags & 32 != 0 {
        save_functions(target, false);
    } else if flags & 16 != 0 {
        save_functions(target, true);
    }
}

/// Saves editor state selected by `flags` onto the thread-local context stack.
pub(crate) fn ctx_push(flags: i32) {
    let mut local = empty_context();
    save_context_fields(&mut local, flags);
    CTX_STACK.with_borrow_mut(|stack| stack.push(local));
}

fn restore_context_fields(target: &Context, flags: i32) {
    let saved = ctx_get_shada();
    ctx_set_shada(OptionValue {
        kind: 2,
        data: OptionData {
            string: OptionString {
                data: c"!,'100,%".as_ptr().cast_mut().cast(),
                size: 8,
            },
        },
    });
    // SAFETY: ShaDa reader upcalls run on the editor main thread over valid `ApiString` payloads.
    unsafe {
        if flags & 1 != 0 {
            ctx_read_shada(target.regs, SHADA_READ_FLAGS);
        }
        if flags & 2 != 0 {
            ctx_read_shada(target.jumps, SHADA_READ_FLAGS);
        }
        if flags & 4 != 0 {
            ctx_read_shada(target.bufs, SHADA_READ_FLAGS);
        }
        if flags & 8 != 0 {
            ctx_read_shada(target.gvars, SHADA_READ_FLAGS);
        }
    }
    if flags & 32 != 0 {
        restore_functions(target);
    }
    ctx_set_shada(saved);
    // SAFETY: `saved` was returned by `ctx_get_shada()` and is owned here.
    unsafe {
        optval_free(saved);
    }
}

/// Pops and restores the top entry from the thread-local context stack; returns `false` if empty.
pub(crate) fn ctx_pop(flags: i32) -> bool {
    let Some(mut popped) = CTX_STACK.with_borrow_mut(Vec::pop) else {
        return false;
    };
    restore_context_fields(&popped, flags);
    free_context_fields(&mut popped);
    true
}

/// # Safety
/// Direct C entry point for `ctx_save`.
pub unsafe extern "C" fn ctx_save(ctx: *mut Context, flags: i32) {
    // SAFETY: When non-null, caller guarantees `ctx` points to a valid writable `Context`.
    if let Some(target) = unsafe { ctx.as_mut() } {
        save_context_fields(target, flags);
    } else {
        ctx_push(flags);
    }
}

/// # Safety
/// Direct C entry point for `ctx_restore`.
pub unsafe extern "C" fn ctx_restore(ctx: *mut Context, flags: i32) -> bool {
    // SAFETY: When non-null, caller guarantees `ctx` points to a valid `Context`.
    if let Some(target) = unsafe { ctx.as_ref() } {
        restore_context_fields(target, flags);
        true
    } else {
        ctx_pop(flags)
    }
}

/// # Safety
/// Direct C entry point for `ctx_to_dict`.
pub unsafe extern "C" fn ctx_to_dict(ctx: *mut Context, arena: *mut Arena) -> ApiDict {
    // SAFETY: Caller guarantees `ctx` is valid and `arena` is valid or null on the editor main thread.
    unsafe {
        let items =
            allocation::reovim_arena_alloc(arena, 5 * core::mem::size_of::<ApiPair>(), true)
                .cast::<ApiPair>();
        let pairs = core::slice::from_raw_parts_mut(items, 5);
        let ctx_ref = &*ctx;
        let fields = [
            (c"regs", ctx_ref.regs),
            (c"jumps", ctx_ref.jumps),
            (c"bufs", ctx_ref.bufs),
            (c"gvars", ctx_ref.gvars),
        ];
        for (index, (key, text)) in fields.iter().enumerate() {
            pairs[index] = ApiPair {
                key: ApiString {
                    data: key.as_ptr().cast_mut().cast(),
                    size: key.count_bytes(),
                },
                value: ApiObject {
                    kind: 5,
                    data: ApiData {
                        array: ctx_string_to_array(*text, false, arena),
                    },
                },
            };
        }
        pairs[4] = ApiPair {
            key: ApiString {
                data: c"funcs".as_ptr().cast_mut().cast(),
                size: 5,
            },
            value: ApiObject {
                kind: 5,
                data: ApiData {
                    array: ctx_copy_array(ctx_ref.funcs, arena),
                },
            },
        };
        ApiDict {
            size: 5,
            capacity: 5,
            items,
        }
    }
}

/// # Safety
/// Direct C entry point for `ctx_from_dict`.
pub unsafe extern "C" fn ctx_from_dict(
    dict: ApiDict,
    ctx: *mut Context,
    error: *mut ApiError,
) -> i32 {
    if dict.items.is_null() || dict.size == 0 {
        return 0;
    }
    // SAFETY: Caller guarantees `dict.items` holds `dict.size` initialized `ApiPair`s and `ctx`/`error` are valid.
    unsafe {
        let mut flags = 0;
        let items = core::slice::from_raw_parts(dict.items, dict.size);
        let ctx_ref = &mut *ctx;
        let err_ref = &mut *error;
        for &item in items {
            if err_ref.kind != NO_ERROR {
                break;
            }
            if item.value.kind != 5 || item.key.data.is_null() {
                continue;
            }
            let key = core::ffi::CStr::from_ptr(item.key.data.cast()).to_bytes();
            match key {
                b"regs" => {
                    flags |= 1;
                    ctx_ref.regs = array_string(item.value.data.array, err_ref);
                }
                b"jumps" => {
                    flags |= 2;
                    ctx_ref.jumps = array_string(item.value.data.array, err_ref);
                }
                b"bufs" => {
                    flags |= 4;
                    ctx_ref.bufs = array_string(item.value.data.array, err_ref);
                }
                b"gvars" => {
                    flags |= 8;
                    ctx_ref.gvars = array_string(item.value.data.array, err_ref);
                }
                b"funcs" => {
                    flags |= 32;
                    ctx_ref.funcs = ctx_copy_object(item.value, ptr::null_mut()).data.array;
                }
                _ => {}
            }
        }
        flags
    }
}
crate::foundations::layout!(
    reovim_context_layout,
    Context {
        regs,
        jumps,
        bufs,
        gvars,
        funcs
    },
    ContextVec {
        size,
        capacity,
        items
    }
);

#[cfg(test)]
mod tests {
    use super::is_saveable_func_name;

    #[test]
    fn is_saveable_func_name_filters_lambdas_and_script_locals() {
        assert!(is_saveable_func_name(b"MyGlobalFunc", false));
        assert!(!is_saveable_func_name(b"MyGlobalFunc", true));
        assert!(is_saveable_func_name(b"\x80SNR_1_helper", false));
        assert!(is_saveable_func_name(b"\x80SNR_1_helper", true));
        assert!(!is_saveable_func_name(b"<lambda>42", false));
        assert!(!is_saveable_func_name(b"<lambda>42", true));
    }
}
