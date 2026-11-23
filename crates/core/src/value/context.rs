//! Editor context stack and function snapshots share Native value ownership.
use super::*;
use crate::allocation::{self, AllocationHost, Arena};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::options::{OptionData, OptionString, OptionValue};
use crate::value::expression::evaluator::{
    EvaluatorHost, parser,
    userfunc::{self, UserFunctionHost},
};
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
#[repr(C)]
pub struct ContextHost {
    stack: *mut ContextVec,
    allocator: *const AllocationHost,
    values: *const ValueHost,
    evaluator: *const EvaluatorHost,
    user: *const UserFunctionHost,
    encode_regs: unsafe extern "C" fn() -> ApiString,
    encode_jumps: unsafe extern "C" fn() -> ApiString,
    encode_bufs: unsafe extern "C" fn() -> ApiString,
    encode_gvars: unsafe extern "C" fn() -> ApiString,
    read: unsafe extern "C" fn(ApiString, i32),
    read_flags: i32,
    get_shada: unsafe extern "C" fn() -> OptionValue,
    set_shada: unsafe extern "C" fn(OptionValue),
    free_option: unsafe extern "C" fn(OptionValue),
    free_string: unsafe extern "C" fn(ApiString),
    free_array: unsafe extern "C" fn(ApiArray),
    execute: unsafe extern "C" fn(ApiString, *mut ApiError) -> ApiString,
    command: unsafe extern "C" fn(*const u8) -> i32,
    clear_error: unsafe extern "C" fn(*mut ApiError),
    object_to_vim: unsafe extern "C" fn(ApiObject, *mut Value, *mut ApiError),
    error: unsafe extern "C" fn(*mut ApiError, i32, *const u8),
    no_error: i32,
    exception: i32,
    string_to_array: unsafe extern "C" fn(ApiString, bool, *mut Arena) -> ApiArray,
    copy_array: unsafe extern "C" fn(ApiArray, *mut Arena) -> ApiArray,
    copy_object: unsafe extern "C" fn(ApiObject, *mut Arena) -> ApiObject,
}
unsafe impl Sync for ContextHost {}

#[unsafe(no_mangle)]
pub static mut kCtxAll: i32 = 63;

static mut CTX_STACK: ContextVec = ContextVec {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};

const OPT_SHADA: i32 = 254;
const OPT_GLOBAL: i32 = 1;
const SHADA_READ_FLAGS: i32 = 5;

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_value_host: ValueHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_user_function_host: UserFunctionHost;
    fn shada_encode_regs() -> ApiString;
    fn shada_encode_jumps() -> ApiString;
    fn shada_encode_buflist() -> ApiString;
    fn shada_encode_gvars() -> ApiString;
    fn shada_read_string(text: ApiString, flags: i32) -> i32;
    fn get_option_value(opt_idx: i32, opt_flags: i32) -> OptionValue;
    fn set_option_value(opt_idx: i32, value: OptionValue, opt_flags: i32) -> *const u8;
    fn optval_free(value: OptionValue);
    fn do_cmdline_cmd(cmd: *const core::ffi::c_char) -> i32;
}

unsafe extern "C" fn ctx_command(cmd: *const u8) -> i32 {
    unsafe { do_cmdline_cmd(cmd.cast()) }
}

unsafe extern "C" fn ctx_get_shada() -> OptionValue {
    unsafe { get_option_value(OPT_SHADA, OPT_GLOBAL) }
}
unsafe extern "C" fn ctx_set_shada(value: OptionValue) {
    unsafe {
        set_option_value(OPT_SHADA, value, OPT_GLOBAL);
    }
}
unsafe extern "C" fn ctx_read_shada(text: ApiString, flags: i32) {
    unsafe {
        shada_read_string(text, flags);
    }
}
unsafe extern "C" fn ctx_free_string(value: ApiString) {
    unsafe { crate::api::incoming::reovim_api_direct_api_free_string(value) }
}
unsafe extern "C" fn ctx_free_array(value: ApiArray) {
    unsafe { crate::api::incoming::reovim_api_direct_api_free_array(value) }
}
unsafe extern "C" fn ctx_execute(command: ApiString, error: *mut ApiError) -> ApiString {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_ctx_execute(command, error) }
}
unsafe extern "C" fn ctx_clear_error(error: *mut ApiError) {
    unsafe { crate::api::helpers::reovim_api_api_clear_error_native(error) }
}
unsafe extern "C" fn ctx_object_to_vim(obj: ApiObject, tv: *mut Value, err: *mut ApiError) {
    unsafe { crate::api::converter::reovim_api_object_to_vim_native(obj, tv, err) }
}
unsafe extern "C" fn ctx_error(error: *mut ApiError, kind: i32, text: *const u8) {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_ctx_error(error, kind, text) }
}
unsafe extern "C" fn ctx_string_to_array(
    text: ApiString,
    keep_empty: bool,
    arena: *mut Arena,
) -> ApiArray {
    unsafe { crate::api::helpers::reovim_api_string_to_array_native(text, keep_empty, arena) }
}
unsafe extern "C" fn ctx_copy_array(array: ApiArray, arena: *mut Arena) -> ApiArray {
    unsafe { crate::api::helpers::reovim_api_copy_array_native(array, arena) }
}
unsafe extern "C" fn ctx_copy_object(object: ApiObject, arena: *mut Arena) -> ApiObject {
    unsafe { crate::api::helpers::reovim_api_copy_object_native(object, arena) }
}

#[unsafe(no_mangle)]
pub static reovim_context_host: ContextHost = ContextHost {
    stack: &raw mut CTX_STACK,
    allocator: &raw const reovim_allocation_host,
    values: &raw const reovim_value_host,
    evaluator: &raw const reovim_evaluator_host,
    user: &raw const reovim_user_function_host,
    encode_regs: shada_encode_regs,
    encode_jumps: shada_encode_jumps,
    encode_bufs: shada_encode_buflist,
    encode_gvars: shada_encode_gvars,
    read: ctx_read_shada,
    read_flags: SHADA_READ_FLAGS,
    get_shada: ctx_get_shada,
    set_shada: ctx_set_shada,
    free_option: optval_free,
    free_string: ctx_free_string,
    free_array: ctx_free_array,
    execute: ctx_execute,
    command: ctx_command,
    clear_error: ctx_clear_error,
    object_to_vim: ctx_object_to_vim,
    error: ctx_error,
    no_error: -1,
    exception: 0,
    string_to_array: ctx_string_to_array,
    copy_array: ctx_copy_array,
    copy_object: ctx_copy_object,
};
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
unsafe fn free(ctx: *mut Context, h: &ContextHost) {
    unsafe {
        (h.free_string)((*ctx).regs);
        (h.free_string)((*ctx).jumps);
        (h.free_string)((*ctx).bufs);
        (h.free_string)((*ctx).gvars);
        (h.free_array)((*ctx).funcs);
    }
}
unsafe fn save_functions(ctx: *mut Context, script_only: bool, h: &ContextHost) {
    unsafe {
        (*ctx).funcs = empty_array();
        let table = userfunc::reovim_user_func_tbl_get(h.user);
        let mut todo = (*table).used;
        let mut slot = (*table).array;
        let mut error = ApiError {
            kind: h.no_error,
            message: ptr::null_mut(),
        };
        while todo > 0 {
            let key = (*slot).key;
            if !key.is_null() && key != (*h.values).removed {
                todo -= 1;
                let length = garray::string_len(key);
                let lambda = length >= 8 && core::slice::from_raw_parts(key, 8) == b"<lambda>";
                let script = *key == 128;
                if !lambda && (!script_only || script) {
                    let cmd = allocation::reovim_xmalloc(length + 7, h.allocator).cast::<u8>();
                    ptr::copy_nonoverlapping(b"func! ".as_ptr(), cmd, 6);
                    ptr::copy_nonoverlapping(key, cmd.add(6), length + 1);
                    let text = (h.execute)(
                        ApiString {
                            data: cmd,
                            size: length + 6,
                        },
                        &mut error,
                    );
                    ((*h.allocator).free)(cmd.cast());
                    if error.kind == h.no_error {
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
                                h.allocator,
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
                    (h.clear_error)(&mut error);
                }
            }
            slot = slot.add(1);
        }
    }
}
unsafe fn restore_functions(ctx: *mut Context, h: &ContextHost) {
    unsafe {
        let mut index = 0;
        while index < (*ctx).funcs.size {
            (h.command)((*(*ctx).funcs.items.add(index)).data.string.data);
            index += 1;
        }
    }
}
unsafe fn array_string(array: ApiArray, error: *mut ApiError, h: &ContextHost) -> ApiString {
    unsafe {
        let mut output = empty_string();
        let mut value = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        (h.object_to_vim)(
            ApiObject {
                kind: 5,
                data: ApiData { array },
            },
            &mut value,
            error,
        );
        if value.kind != 4
            || !parser::reovim_encode_vim_list_to_buf(
                h.evaluator,
                value.data.list,
                &mut output.size,
                &mut output.data,
            )
        {
            (h.error)(
                error,
                h.exception,
                c"E474: Failed to convert list to msgpack string buffer"
                    .as_ptr()
                    .cast(),
            );
        }
        ((*h.values).clear)(&mut value);
        output
    }
}
macro_rules! context{($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Native context/value/host pointers and allocator callbacks must remain live.
 pub(crate) unsafe fn $name($($arg:$ty,)*host:*const ContextHost)->$ret{unsafe{let $h=&*host;$body}}
};}
context!(reovim_ctx_free,(h,ctx:*mut Context)->(),{
    free(ctx, h)
});
context!(reovim_ctx_free_all,(h)->(),{
    for index in 0..(*h.stack).size {
        free((*h.stack).items.add(index), h);
    }
    ((*h.allocator).free)((*h.stack).items.cast());
});
context!(reovim_ctx_size,(h)->usize,{
    (*h.stack).size
});
context!(reovim_ctx_get,(h,index:usize)->*mut Context,{
    if index < (*h.stack).size {
        (*h.stack).items.add((*h.stack).size - index - 1)
    } else {
        ptr::null_mut()
    }
});
context!(reovim_ctx_save,(h,ctx:*mut Context,flags:i32)->(),{
    let ctx = if ctx.is_null() {
        let stack = h.stack;
        if (*stack).size == (*stack).capacity {
            let capacity = if (*stack).capacity == 0 {
                8
            } else {
                (*stack).capacity * 2
            };
            (*stack).items = allocation::reovim_xrealloc(
                (*stack).items.cast(),
                capacity * core::mem::size_of::<Context>(),
                h.allocator,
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
        (*ctx).regs = (h.encode_regs)();
    }
    if flags & 2 != 0 {
        (*ctx).jumps = (h.encode_jumps)();
    }
    if flags & 4 != 0 {
        (*ctx).bufs = (h.encode_bufs)();
    }
    if flags & 8 != 0 {
        (*ctx).gvars = (h.encode_gvars)();
    }
    if flags & 32 != 0 {
        save_functions(ctx, false, h);
    } else if flags & 16 != 0 {
        save_functions(ctx, true, h);
    }
});
context!(reovim_ctx_restore,(h,ctx:*mut Context,flags:i32)->bool,{
    let free_after = ctx.is_null();
    let ctx = if free_after {
        if (*h.stack).size == 0 {
            return false;
        }
        (*h.stack).size -= 1;
        (*h.stack).items.add((*h.stack).size)
    } else {
        ctx
    };
    let saved = (h.get_shada)();
    (h.set_shada)(OptionValue {
        kind: 2,
        data: OptionData {
            string: OptionString {
                data: c"!,'100,%".as_ptr().cast_mut().cast(),
                size: 8,
            },
        },
    });
    if flags & 1 != 0 {
        (h.read)((*ctx).regs, h.read_flags);
    }
    if flags & 2 != 0 {
        (h.read)((*ctx).jumps, h.read_flags);
    }
    if flags & 4 != 0 {
        (h.read)((*ctx).bufs, h.read_flags);
    }
    if flags & 8 != 0 {
        (h.read)((*ctx).gvars, h.read_flags);
    }
    if flags & 32 != 0 {
        restore_functions(ctx, h);
    }
    if free_after {
        free(ctx, h);
    }
    (h.set_shada)(saved);
    (h.free_option)(saved);
    true
});
context!(reovim_ctx_to_dict,(h,ctx:*mut Context,arena:*mut Arena)->ApiDict,{
    let items = allocation::reovim_arena_alloc(
        arena,
        5 * core::mem::size_of::<ApiPair>(),
        true,
        h.allocator,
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
                        array: (h.string_to_array)(*text, false, arena),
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
                    array: (h.copy_array)((*ctx).funcs, arena),
                },
            },
        },
    );
    ApiDict {
        size: 5,
        capacity: 5,
        items,
    }
});
context!(reovim_ctx_from_dict,(h,dict:ApiDict,ctx:*mut Context,error:*mut ApiError)->i32,{
    let mut flags = 0;
    let mut index = 0;
    while index < dict.size && (*error).kind == h.no_error {
        let item = *dict.items.add(index);
        index += 1;
        if item.value.kind != 5 {
            continue;
        }
        let key = core::ffi::CStr::from_ptr(item.key.data.cast()).to_bytes();
        match key {
            b"regs" => {
                flags |= 1;
                (*ctx).regs = array_string(item.value.data.array, error, h);
            }
            b"jumps" => {
                flags |= 2;
                (*ctx).jumps = array_string(item.value.data.array, error, h);
            }
            b"bufs" => {
                flags |= 4;
                (*ctx).bufs = array_string(item.value.data.array, error, h);
            }
            b"gvars" => {
                flags |= 8;
                (*ctx).gvars = array_string(item.value.data.array, error, h);
            }
            b"funcs" => {
                flags |= 32;
                (*ctx).funcs = (h.copy_object)(item.value, ptr::null_mut()).data.array;
            }
            _ => {}
        }
    }
    flags
});

/// # Safety
/// Direct C entry point for `ctx_free_all`.
#[unsafe(export_name = "ctx_free_all")]
pub unsafe extern "C" fn ctx_free_all() {
    unsafe { reovim_ctx_free_all(&raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_size`.
#[unsafe(export_name = "ctx_size")]
pub unsafe extern "C" fn ctx_size() -> usize {
    unsafe { reovim_ctx_size(&raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_get`.
#[unsafe(export_name = "ctx_get")]
pub unsafe extern "C" fn ctx_get(index: usize) -> *mut Context {
    unsafe { reovim_ctx_get(index, &raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_free`.
#[unsafe(export_name = "ctx_free")]
pub unsafe extern "C" fn ctx_free(ctx: *mut Context) {
    unsafe { reovim_ctx_free(ctx, &raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_save`.
#[unsafe(export_name = "ctx_save")]
pub unsafe extern "C" fn ctx_save(ctx: *mut Context, flags: i32) {
    unsafe { reovim_ctx_save(ctx, flags, &raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_restore`.
#[unsafe(export_name = "ctx_restore")]
pub unsafe extern "C" fn ctx_restore(ctx: *mut Context, flags: i32) -> bool {
    unsafe { reovim_ctx_restore(ctx, flags, &raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_to_dict`.
#[unsafe(export_name = "ctx_to_dict")]
pub unsafe extern "C" fn ctx_to_dict(ctx: *mut Context, arena: *mut Arena) -> ApiDict {
    unsafe { reovim_ctx_to_dict(ctx, arena, &raw const reovim_context_host) }
}

/// # Safety
/// Direct C entry point for `ctx_from_dict`.
#[unsafe(export_name = "ctx_from_dict")]
pub unsafe extern "C" fn ctx_from_dict(
    dict: ApiDict,
    ctx: *mut Context,
    error: *mut ApiError,
) -> i32 {
    unsafe { reovim_ctx_from_dict(dict, ctx, error, &raw const reovim_context_host) }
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
    },
    ContextHost {
        stack,
        allocator,
        values,
        evaluator,
        user,
        encode_regs,
        encode_jumps,
        encode_bufs,
        encode_gvars,
        read,
        read_flags,
        get_shada,
        set_shada,
        free_option,
        free_string,
        free_array,
        execute,
        command,
        clear_error,
        object_to_vim,
        error,
        no_error,
        exception,
        string_to_array,
        copy_array,
        copy_object
    }
);
