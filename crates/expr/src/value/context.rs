//! Editor context stack and function snapshots share Native value ownership.
use super::*;
use crate::allocation::{self, Arena};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::options::{OptionData, OptionString, OptionValue};
use crate::value::expression::evaluator::{parser, userfunc};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Context {
    regs: ApiString,
    jumps: ApiString,
    bufs: ApiString,
    gvars: ApiString,
    funcs: ApiArray,
}
#[repr(C)]
pub struct ContextVec {
    size: usize,
    capacity: usize,
    items: *mut Context,
}
#[allow(non_upper_case_globals)]
pub static mut kCtxAll: i32 = 63;

static mut CTX_STACK: ContextVec = ContextVec {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};

const OPT_SHADA: i32 = 254;
const OPT_GLOBAL: i32 = 1;
const SHADA_READ_FLAGS: i32 = 5;
const NO_ERROR: i32 = -1;
const EXCEPTION_ERROR: i32 = 0;

use crate::foundations::memory_retired::reovim_allocation_host;
use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd;
use crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host;
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
use crate::value::typval_retired::reovim_value_host;

use crate::options::option_retired::c_get_option_value as get_option_value;
use crate::options::option_retired::c_optval_free as optval_free;
use crate::options::option_retired::c_set_option_value as set_option_value;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_buflist as shada_encode_buflist;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_gvars as shada_encode_gvars;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_jumps as shada_encode_jumps;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_encode_regs as shada_encode_regs;
use crate::upcalls_l8_l9::reovim_upcall_l8_shada_read_string as shada_read_string;

unsafe fn ctx_command(cmd: *const u8) -> i32 {
    unsafe { do_cmdline_cmd(cmd.cast()) }
}

unsafe fn ctx_get_shada() -> OptionValue {
    unsafe { get_option_value(OPT_SHADA, OPT_GLOBAL) }
}
unsafe fn ctx_set_shada(value: OptionValue) {
    unsafe {
        set_option_value(OPT_SHADA, value, OPT_GLOBAL);
    }
}
unsafe fn ctx_read_shada(text: ApiString, flags: i32) {
    unsafe {
        shada_read_string(text, flags);
    }
}
unsafe fn ctx_free_string(value: ApiString) {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_string(value) }
}
unsafe fn ctx_free_array(value: ApiArray) {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(value) }
}
unsafe fn ctx_execute(command: ApiString, error: *mut ApiError) -> ApiString {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_execute(
            command, error,
        )
    }
}
unsafe fn ctx_clear_error(error: *mut ApiError) {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(error) }
}
unsafe fn ctx_object_to_vim(obj: ApiObject, tv: *mut Value, err: *mut ApiError) {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_object_to_vim_native(obj, tv, err)
    }
}
unsafe fn ctx_error(error: *mut ApiError, kind: i32, text: *const u8) {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_ctx_error(
            error, kind, text,
        )
    }
}
unsafe fn ctx_string_to_array(text: ApiString, keep_empty: bool, arena: *mut Arena) -> ApiArray {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_string_to_array_native(
            text, keep_empty, arena,
        )
    }
}
unsafe fn ctx_copy_array(array: ApiArray, arena: *mut Arena) -> ApiArray {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_copy_array_native(array, arena) }
}
unsafe fn ctx_copy_object(object: ApiObject, arena: *mut Arena) -> ApiObject {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_copy_object_native(object, arena) }
}

fn empty_string() -> ApiString {
    ApiString {
        data: ptr::null_mut(),
        size: 0,
    }
}
fn empty_array() -> ApiArray {
    ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
fn empty_context() -> Context {
    Context {
        regs: empty_string(),
        jumps: empty_string(),
        bufs: empty_string(),
        gvars: empty_string(),
        funcs: empty_array(),
    }
}
unsafe fn free(ctx: *mut Context) {
    unsafe {
        ctx_free_string((*ctx).regs);
        ctx_free_string((*ctx).jumps);
        ctx_free_string((*ctx).bufs);
        ctx_free_string((*ctx).gvars);
        ctx_free_array((*ctx).funcs);
    }
}
unsafe fn save_functions(ctx: *mut Context, script_only: bool) {
    unsafe {
        let allocator = &raw const reovim_allocation_host;
        (*ctx).funcs = empty_array();
        let table = userfunc::reovim_user_func_tbl_get(&raw const reovim_user_function_host);
        let mut todo = (*table).used;
        let mut slot = (*table).array;
        let mut error = ApiError {
            kind: NO_ERROR,
            message: ptr::null_mut(),
        };
        while todo > 0 {
            let key = (*slot).key;
            if !key.is_null() && key != reovim_value_host.removed() {
                todo -= 1;
                let length = garray::string_len(key);
                let lambda = length >= 8 && core::slice::from_raw_parts(key, 8) == b"<lambda>";
                let script = *key == 128;
                if !lambda && (!script_only || script) {
                    let cmd = allocation::reovim_xmalloc(length + 7, allocator).cast::<u8>();
                    ptr::copy_nonoverlapping(b"func! ".as_ptr(), cmd, 6);
                    ptr::copy_nonoverlapping(key, cmd.add(6), length + 1);
                    let text = ctx_execute(
                        ApiString {
                            data: cmd,
                            size: length + 6,
                        },
                        &mut error,
                    );
                    reovim_allocation_host.free(cmd.cast());
                    if error.kind == NO_ERROR {
                        let array = ptr::addr_of_mut!((*ctx).funcs);
                        if (*array).size == (*array).capacity {
                            let capacity = if (*array).capacity == 0 {
                                8
                            } else {
                                (*array).capacity * 2
                            };
                            (*array).items = allocation::reovim_xrealloc(
                                (*array).items.cast(),
                                capacity * core::mem::size_of::<ApiObject>(),
                                allocator,
                            )
                            .cast();
                            (*array).capacity = capacity;
                        }
                        ptr::write(
                            (*array).items.add((*array).size),
                            ApiObject {
                                kind: 4,
                                data: ApiData { string: text },
                            },
                        );
                        (*array).size += 1;
                    }
                    ctx_clear_error(&mut error);
                }
            }
            slot = slot.add(1);
        }
    }
}
unsafe fn restore_functions(ctx: *mut Context) {
    unsafe {
        let mut index = 0;
        while index < (*ctx).funcs.size {
            ctx_command((*(*ctx).funcs.items.add(index)).data.string.data);
            index += 1;
        }
    }
}
unsafe fn array_string(array: ApiArray, error: *mut ApiError) -> ApiString {
    unsafe {
        let mut output = empty_string();
        let mut value = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        ctx_object_to_vim(
            ApiObject {
                kind: 5,
                data: ApiData { array },
            },
            &mut value,
            error,
        );
        if value.kind != 4
            || !parser::reovim_encode_vim_list_to_buf(
                &raw const reovim_evaluator_host,
                value.data.list,
                &mut output.size,
                &mut output.data,
            )
        {
            ctx_error(
                error,
                EXCEPTION_ERROR,
                c"E474: Failed to convert list to msgpack string buffer"
                    .as_ptr()
                    .cast(),
            );
        }
        crate::value::typval_retired::entry_tv_clear(&mut value);
        output
    }
}
/// # Safety
/// Direct C entry point for `ctx_free_all`.
pub unsafe extern "C" fn ctx_free_all() {
    unsafe {
        let stack = &raw mut CTX_STACK;
        for index in 0..(*stack).size {
            free((*stack).items.add(index));
        }
        reovim_allocation_host.free((*stack).items.cast());
    }
}

/// # Safety
/// Direct C entry point for `ctx_size`.
pub unsafe extern "C" fn ctx_size() -> usize {
    unsafe { CTX_STACK.size }
}

/// # Safety
/// Direct C entry point for `ctx_get`.
pub unsafe extern "C" fn ctx_get(index: usize) -> *mut Context {
    unsafe {
        let stack = &raw mut CTX_STACK;
        if index < (*stack).size {
            (*stack).items.add((*stack).size - index - 1)
        } else {
            ptr::null_mut()
        }
    }
}

/// # Safety
/// Direct C entry point for `ctx_free`.
pub unsafe extern "C" fn ctx_free(ctx: *mut Context) {
    unsafe { free(ctx) }
}

/// # Safety
/// Direct C entry point for `ctx_save`.
pub unsafe extern "C" fn ctx_save(ctx: *mut Context, flags: i32) {
    unsafe {
        let ctx = if ctx.is_null() {
            let stack = &raw mut CTX_STACK;
            if (*stack).size == (*stack).capacity {
                let capacity = if (*stack).capacity == 0 {
                    8
                } else {
                    (*stack).capacity * 2
                };
                (*stack).items = allocation::reovim_xrealloc(
                    (*stack).items.cast(),
                    capacity * core::mem::size_of::<Context>(),
                    &raw const reovim_allocation_host,
                )
                .cast();
                (*stack).capacity = capacity;
            }
            let ctx = (*stack).items.add((*stack).size);
            (*stack).size += 1;
            ptr::write(ctx, empty_context());
            ctx
        } else {
            ctx
        };
        if flags & 1 != 0 {
            (*ctx).regs = shada_encode_regs();
        }
        if flags & 2 != 0 {
            (*ctx).jumps = shada_encode_jumps();
        }
        if flags & 4 != 0 {
            (*ctx).bufs = shada_encode_buflist();
        }
        if flags & 8 != 0 {
            (*ctx).gvars = shada_encode_gvars();
        }
        if flags & 32 != 0 {
            save_functions(ctx, false);
        } else if flags & 16 != 0 {
            save_functions(ctx, true);
        }
    }
}

/// # Safety
/// Direct C entry point for `ctx_restore`.
pub unsafe extern "C" fn ctx_restore(ctx: *mut Context, flags: i32) -> bool {
    unsafe {
        let stack = &raw mut CTX_STACK;
        let free_after = ctx.is_null();
        let ctx = if free_after {
            if (*stack).size == 0 {
                return false;
            }
            (*stack).size -= 1;
            (*stack).items.add((*stack).size)
        } else {
            ctx
        };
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
        if flags & 1 != 0 {
            ctx_read_shada((*ctx).regs, SHADA_READ_FLAGS);
        }
        if flags & 2 != 0 {
            ctx_read_shada((*ctx).jumps, SHADA_READ_FLAGS);
        }
        if flags & 4 != 0 {
            ctx_read_shada((*ctx).bufs, SHADA_READ_FLAGS);
        }
        if flags & 8 != 0 {
            ctx_read_shada((*ctx).gvars, SHADA_READ_FLAGS);
        }
        if flags & 32 != 0 {
            restore_functions(ctx);
        }
        if free_after {
            free(ctx);
        }
        ctx_set_shada(saved);
        optval_free(saved);
        true
    }
}

/// # Safety
/// Direct C entry point for `ctx_to_dict`.
pub unsafe extern "C" fn ctx_to_dict(ctx: *mut Context, arena: *mut Arena) -> ApiDict {
    unsafe {
        let items = allocation::reovim_arena_alloc(
            arena,
            5 * core::mem::size_of::<ApiPair>(),
            true,
            &raw const reovim_allocation_host,
        )
        .cast::<ApiPair>();
        let fields = [
            (c"regs", (*ctx).regs),
            (c"jumps", (*ctx).jumps),
            (c"bufs", (*ctx).bufs),
            (c"gvars", (*ctx).gvars),
        ];
        for (index, (key, text)) in fields.iter().enumerate() {
            ptr::write(
                items.add(index),
                ApiPair {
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
                },
            );
        }
        ptr::write(
            items.add(4),
            ApiPair {
                key: ApiString {
                    data: c"funcs".as_ptr().cast_mut().cast(),
                    size: 5,
                },
                value: ApiObject {
                    kind: 5,
                    data: ApiData {
                        array: ctx_copy_array((*ctx).funcs, arena),
                    },
                },
            },
        );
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
    unsafe {
        let mut flags = 0;
        let mut index = 0;
        while index < dict.size && (*error).kind == NO_ERROR {
            let item = *dict.items.add(index);
            index += 1;
            if item.value.kind != 5 {
                continue;
            }
            let key = core::ffi::CStr::from_ptr(item.key.data.cast()).to_bytes();
            match key {
                b"regs" => {
                    flags |= 1;
                    (*ctx).regs = array_string(item.value.data.array, error);
                }
                b"jumps" => {
                    flags |= 2;
                    (*ctx).jumps = array_string(item.value.data.array, error);
                }
                b"bufs" => {
                    flags |= 4;
                    (*ctx).bufs = array_string(item.value.data.array, error);
                }
                b"gvars" => {
                    flags |= 8;
                    (*ctx).gvars = array_string(item.value.data.array, error);
                }
                b"funcs" => {
                    flags |= 32;
                    (*ctx).funcs = ctx_copy_object(item.value, ptr::null_mut()).data.array;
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
