//! API/RPC builtin control keeps Native dispatch but owns argument and caller-scope lifetime.
use super::*;
use crate::{
    allocation::{self, AllocationHost, Arena, Block},
    decoration::{ApiArray, ApiError, ApiObject},
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handler {
    name: *const u8,
    call: unsafe extern "C" fn(u64, ApiArray, *mut Arena, *mut ApiError) -> ApiObject,
    fast: bool,
    return_allocated: bool,
}
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    provider: *const provider::ProviderHost,
    allocation: *const AllocationHost,
    to_object: unsafe extern "C" fn(*mut Value, *mut Arena, bool) -> ApiObject,
    to_value: unsafe extern "C" fn(ApiObject, *mut Value, *mut ApiError),
    take_value: unsafe extern "C" fn(*mut ApiObject, *mut Value, bool, *mut ApiError),
    metadata: unsafe extern "C" fn() -> ApiObject,
    free_object: unsafe extern "C" fn(ApiObject),
    clear_error: unsafe extern "C" fn(*mut ApiError),
    invalid: unsafe extern "C" fn(*const u8),
    api_error: unsafe extern "C" fn(*const u8),
    event: unsafe extern "C" fn(u64, *const u8, ApiArray) -> bool,
    request:
        unsafe extern "C" fn(u64, *const u8, ApiArray, *mut *mut Block, *mut ApiError) -> ApiObject,
    find_channel: unsafe extern "C" fn(u64) -> *mut c_void,
    client_name: unsafe extern "C" fn(*mut c_void, *const u8) -> *const u8,
    rpc_error: unsafe extern "C" fn(*const u8, u64, *const u8, *const u8),
    internal_id: u64,
}
unsafe fn values(h: &Host) -> *const ValueHost {
    unsafe { (*(*h.evaluator).expression).value }
}
unsafe fn string(h: &Host, value: *const Value, buffer: *mut u8) -> *const u8 {
    unsafe {
        let v = values(h);
        let text = crate::value::reovim_tv_get_string_buf_chk(v, value, buffer);
        if text.is_null() { (*v).empty } else { text }
    }
}
unsafe fn convert_arguments(
    h: &Host,
    args: *mut Value,
    arena: *mut Arena,
    storage: *mut ApiObject,
    reuse: bool,
) -> ApiArray {
    unsafe {
        let mut count = 0;
        let mut arg = args;
        while (*arg).kind != UNKNOWN {
            ptr::write(storage.add(count), (h.to_object)(arg, arena, reuse));
            count += 1;
            arg = arg.add(1);
        }
        ApiArray {
            size: count,
            capacity: 20,
            items: storage,
        }
    }
}
unsafe fn finish(h: &Host, arena: *mut Arena) {
    unsafe {
        let memory = allocation::reovim_arena_finish(arena, h.allocation);
        allocation::reovim_arena_mem_free(memory, h.allocation);
    }
}
/// # Safety
/// Handler is the current Native API descriptor; arguments contain at most MAX_FUNC_ARGS.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_api(
    args: *mut Value,
    result: *mut Value,
    handler: *const Handler,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        if (*h.evaluator).secure() {
            return;
        }
        let handler = *handler;
        let mut storage = [core::mem::MaybeUninit::<ApiObject>::uninit(); 20];
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let array = convert_arguments(h, args, &mut arena, storage.as_mut_ptr().cast(), false);
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let mut object = (handler.call)(h.internal_id, array, &mut arena, &mut error);
        if error.kind != -1 {
            (h.api_error)(error.message);
        } else {
            (h.take_value)(&mut object, result, true, &mut error);
        }
        if handler.return_allocated {
            (h.free_object)(object);
        }
        finish(h, &mut arena);
        (h.clear_error)(&mut error);
    }
}
/// # Safety
/// Return value follows Native object_to_vim's metadata ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_api_info(result: *mut Value, host: *const Host) {
    unsafe {
        let h = &*host;
        (h.to_value)((h.metadata)(), result, ptr::null_mut());
    }
}
/// # Safety
/// Notification arguments contain live values through the Native send operation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_notify(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        if (*h.evaluator).secure() {
            return;
        }
        if (*args).kind != NUMBER || (*args).data.number < 0 {
            (h.invalid)(c"Channel id must be a positive integer".as_ptr().cast());
            return;
        }
        if (*args.add(1)).kind != STRING {
            (h.invalid)(c"Event type must be a string".as_ptr().cast());
            return;
        }
        let mut storage = [core::mem::MaybeUninit::<ApiObject>::uninit(); 20];
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let array = convert_arguments(
            h,
            args.add(2),
            &mut arena,
            storage.as_mut_ptr().cast(),
            true,
        );
        let mut buffer = [0u8; 65];
        let name = string(h, args.add(1), buffer.as_mut_ptr());
        let ok = (h.event)((*args).data.number as u64, name, array);
        finish(h, &mut arena);
        if !ok {
            (h.invalid)(c"Channel doesn't exist".as_ptr().cast());
            return;
        }
        (*result).data.number = 1;
    }
}
/// # Safety
/// Request may reenter Vimscript; only raw Native state pointers and saved POD values span it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_request(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let p = &*h.provider;
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        let nesting = *p.nesting;
        if (*h.evaluator).secure() {
            return;
        }
        if (*args).kind != NUMBER || (*args).data.number <= 0 {
            (h.invalid)(c"Channel id must be a positive integer".as_ptr().cast());
            return;
        }
        if (*args.add(1)).kind != STRING {
            (h.invalid)(c"Method name must be a string".as_ptr().cast());
            return;
        }
        let mut storage = [core::mem::MaybeUninit::<ApiObject>::uninit(); 20];
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let array = convert_arguments(
            h,
            args.add(2),
            &mut arena,
            storage.as_mut_ptr().cast(),
            true,
        );
        let mut script = core::mem::MaybeUninit::<parser::ScriptContext>::uninit();
        let mut filename = ptr::null_mut();
        let mut pattern = ptr::null_mut();
        let mut full = false;
        let mut buffer_number = 0;
        let mut entry = core::mem::MaybeUninit::<userfunc::SavedCall>::uninit();
        if nesting != 0 {
            script.write(*p.script);
            filename = *p.filename;
            pattern = *p.pattern;
            full = *p.full;
            buffer_number = *p.buffer;
            userfunc::reovim_user_save_funccal(p.user, entry.as_mut_ptr());
            *p.script.cast_mut() = (*p.scope).script;
            let stack = p.stack.cast_mut();
            garray::reovim_ga_grow((*values(h)).array, stack, 1);
            *(*stack)
                .data
                .cast::<provider::StackEntry>()
                .add((*stack).len as usize) = (*p.scope).entry;
            (*stack).len += 1;
            *p.filename.cast_mut() = (*p.scope).filename;
            *p.pattern.cast_mut() = (*p.scope).pattern;
            *p.full.cast_mut() = (*p.scope).full;
            *p.buffer.cast_mut() = (*p.scope).buffer;
            userfunc::reovim_user_set_current_funccal(p.user, (*p.scope).call.cast());
        }
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let channel = (*args).data.number as u64;
        let mut buffer = [0u8; 65];
        let method = string(h, args.add(1), buffer.as_mut_ptr());
        let mut memory = ptr::null_mut();
        let object = (h.request)(channel, method, array, &mut memory, &mut error);
        finish(h, &mut arena);
        if nesting != 0 {
            *p.script.cast_mut() = script.assume_init();
            (*p.stack.cast_mut()).len -= 1;
            *p.filename.cast_mut() = filename;
            *p.pattern.cast_mut() = pattern;
            *p.full.cast_mut() = full;
            *p.buffer.cast_mut() = buffer_number;
            userfunc::reovim_user_restore_funccal(p.user);
        }
        if error.kind != -1 {
            let channel_ptr = (h.find_channel)(channel);
            let name = if channel_ptr.is_null() {
                ptr::null()
            } else {
                (h.client_name)(channel_ptr, c"name".as_ptr().cast())
            };
            (h.rpc_error)(method, channel, name, error.message);
        } else {
            (h.to_value)(object, result, &mut error);
        }
        allocation::reovim_arena_mem_free(memory, h.allocation);
        (h.clear_error)(&mut error);
    }
}

#[repr(C)]
pub struct ServerHost {
    rpc: *const Host,
    addresses: unsafe extern "C" fn(*mut usize) -> *mut *mut u8,
    peers: unsafe extern "C" fn(ApiArray, *mut Arena, *mut ApiError) -> ApiObject,
    log_error: unsafe extern "C" fn(*const u8),
}
/// # Safety
/// Native address strings transfer to the return list; peer results are arena-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_serverlist(
    args: *mut Value,
    result: *mut Value,
    host: *const ServerHost,
) {
    unsafe {
        let s = &*host;
        let h = &*s.rpc;
        let v = values(h);
        let mut count = 0;
        let addresses = (s.addresses)(&mut count);
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let items = allocation::reovim_arena_alloc(
            &mut arena,
            count.wrapping_mul(core::mem::size_of::<ApiObject>()),
            true,
            h.allocation,
        )
        .cast::<ApiObject>();
        let list = crate::value::reovim_tv_list_alloc_ret(v, result, count as isize);
        for i in 0..count {
            let address = *addresses.add(i);
            crate::value::reovim_tv_list_append_allocated_string(v, list, address);
            ptr::write(
                items.add(i),
                ApiObject {
                    kind: 4,
                    data: crate::decoration::ApiData {
                        string: crate::decoration::ApiString {
                            data: address,
                            size: garray::string_len(address),
                        },
                    },
                },
            );
        }
        if (*args).kind == DICT
            && crate::value::reovim_tv_dict_get_bool(
                v,
                (*args).data.dict,
                c"peer".as_ptr().cast(),
                0,
            ) != 0
        {
            let mut arg = ApiObject {
                kind: 5,
                data: crate::decoration::ApiData {
                    array: ApiArray {
                        size: count,
                        capacity: count,
                        items,
                    },
                },
            };
            let arguments = ApiArray {
                size: 1,
                capacity: 1,
                items: &mut arg,
            };
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let object = (s.peers)(arguments, &mut arena, &mut error);
            if error.kind != -1 {
                (s.log_error)(error.message);
            } else {
                let array = object.data.array;
                for i in 0..array.size {
                    crate::value::reovim_tv_list_append_string(
                        v,
                        list,
                        (*array.items.add(i)).data.string.data,
                        -1,
                    );
                }
            }
            // Native does not clear this error here; preserve its existing cleanup ownership.
        }
        ((*v).free)(addresses.cast());
        finish(h, &mut arena);
    }
}
/// # Safety
/// Version is a live Native NUL-terminated platform string and the return value owns its copy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_windowsversion(
    result: *mut Value,
    version: *const u8,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        (*result).kind = STRING;
        (*result).data.string = duplicate(&*values(h), version, garray::string_len(version));
    }
}

crate::foundations::layout!(
    reovim_final_layout_16,
    Host {
        evaluator,
        provider,
        allocation,
        to_object,
        to_value,
        take_value,
        metadata,
        free_object,
        clear_error,
        invalid,
        api_error,
        event,
        request,
        find_channel,
        client_name,
        rpc_error,
        internal_id
    }
);

crate::foundations::layout!(
    reovim_final_layout_25,
    ServerHost {
        rpc,
        addresses,
        peers,
        log_error
    }
);

#[path = "rpc_builtins_funcs_retired.rs"]
pub(crate) mod rpc_builtins_funcs_retired;
