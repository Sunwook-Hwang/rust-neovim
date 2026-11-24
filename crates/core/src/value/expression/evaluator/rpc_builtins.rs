//! API/RPC builtin control keeps Native dispatch but owns argument and caller-scope lifetime.
use super::*;
use crate::{
    allocation::{self, AllocationHost, Arena},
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
    _h: &Host,
    args: *mut Value,
    arena: *mut Arena,
    storage: *mut ApiObject,
    reuse: bool,
) -> ApiArray {
    unsafe {
        let mut count = 0;
        let mut arg = args;
        while (*arg).kind != UNKNOWN {
            ptr::write(
                storage.add(count),
                funcs_retired::native::reovim_api_vim_to_object_native(arg, arena, reuse),
            );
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
            rpc_builtins_funcs_retired::reovim_rpc_api_error(error.message);
        } else {
            funcs_retired::native::reovim_api_object_to_vim_take_luaref_native(
                &mut object,
                result,
                true,
                &mut error,
            );
        }
        if handler.return_allocated {
            funcs_retired::native::reovim_api_api_free_object_native(object);
        }
        finish(h, &mut arena);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
    }
}
/// # Safety
/// Return value follows Native object_to_vim's metadata ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_api_info(result: *mut Value, _host: *const Host) {
    unsafe {
        funcs_retired::native::reovim_api_object_to_vim_native(
            funcs_retired::native::reovim_api_api_metadata_native(),
            result,
            ptr::null_mut(),
        );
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
            rpc_builtins_funcs_retired::reovim_rpc_invalid(
                c"Channel id must be a positive integer".as_ptr().cast(),
            );
            return;
        }
        if (*args.add(1)).kind != STRING {
            rpc_builtins_funcs_retired::reovim_rpc_invalid(
                c"Event type must be a string".as_ptr().cast(),
            );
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
        let ok = funcs_retired::native::rpc_send_event((*args).data.number as u64, name, array);
        finish(h, &mut arena);
        if !ok {
            rpc_builtins_funcs_retired::reovim_rpc_invalid(
                c"Channel doesn't exist".as_ptr().cast(),
            );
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
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        let nesting = *super::retired::hosts::provider_call_nesting_ptr();
        if (*h.evaluator).secure() {
            return;
        }
        if (*args).kind != NUMBER || (*args).data.number <= 0 {
            rpc_builtins_funcs_retired::reovim_rpc_invalid(
                c"Channel id must be a positive integer".as_ptr().cast(),
            );
            return;
        }
        if (*args.add(1)).kind != STRING {
            rpc_builtins_funcs_retired::reovim_rpc_invalid(
                c"Method name must be a string".as_ptr().cast(),
            );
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
        let user = (&raw const super::retired::hosts::reovim_user_function_host)
            .cast::<userfunc::UserFunctionHost>();
        let scope =
            (&raw mut super::retired::hosts::provider_caller_scope).cast::<provider::CallerScope>();
        let current_script =
            (&raw mut super::retired::hosts::current_sctx).cast::<parser::ScriptContext>();
        let stack = (&raw mut super::retired::hosts::exestack).cast::<GArray>();
        if nesting != 0 {
            script.write(*current_script);
            filename = *super::retired::hosts::autocmd_fname_ptr();
            pattern = *super::retired::hosts::autocmd_match_ptr();
            full = *super::retired::hosts::autocmd_fname_full_ptr();
            buffer_number = *super::retired::hosts::autocmd_bufnr_ptr();
            userfunc::reovim_user_save_funccal(user, entry.as_mut_ptr());
            *current_script = (*scope).script;
            garray::reovim_ga_grow((*values(h)).array, stack, 1);
            *(*stack)
                .data
                .cast::<provider::StackEntry>()
                .add((*stack).len as usize) = (*scope).entry;
            (*stack).len += 1;
            *super::retired::hosts::autocmd_fname_ptr() = (*scope).filename;
            *super::retired::hosts::autocmd_match_ptr() = (*scope).pattern;
            *super::retired::hosts::autocmd_fname_full_ptr() = (*scope).full;
            *super::retired::hosts::autocmd_bufnr_ptr() = (*scope).buffer;
            userfunc::reovim_user_set_current_funccal(user, (*scope).call.cast());
        }
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let channel = (*args).data.number as u64;
        let mut buffer = [0u8; 65];
        let method = string(h, args.add(1), buffer.as_mut_ptr());
        let mut memory = ptr::null_mut();
        let object =
            funcs_retired::native::rpc_send_call(channel, method, array, &mut memory, &mut error);
        finish(h, &mut arena);
        if nesting != 0 {
            *current_script = script.assume_init();
            (*stack).len -= 1;
            *super::retired::hosts::autocmd_fname_ptr() = filename;
            *super::retired::hosts::autocmd_match_ptr() = pattern;
            *super::retired::hosts::autocmd_fname_full_ptr() = full;
            *super::retired::hosts::autocmd_bufnr_ptr() = buffer_number;
            userfunc::reovim_user_restore_funccal(user);
        }
        if error.kind != -1 {
            let channel_ptr = funcs_retired::native::reovim_channel_find_native(channel);
            let name = if channel_ptr.is_null() {
                ptr::null()
            } else {
                funcs_retired::native::get_client_info(channel_ptr, c"name".as_ptr().cast())
            };
            rpc_builtins_funcs_retired::reovim_rpc_error(method, channel, name, error.message);
        } else {
            funcs_retired::native::reovim_api_object_to_vim_native(object, result, &mut error);
        }
        allocation::reovim_arena_mem_free(memory, h.allocation);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
    }
}

#[repr(C)]
pub struct ServerHost {
    rpc: *const Host,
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
        let addresses = funcs_retired::native::server_address_list(&mut count);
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
            let object =
                rpc_builtins_funcs_retired::reovim_server_peers(arguments, &mut arena, &mut error);
            if error.kind != -1 {
                rpc_builtins_funcs_retired::reovim_server_log_error(error.message);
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
        internal_id
    }
);

crate::foundations::layout!(reovim_final_layout_25, ServerHost { rpc });

#[path = "rpc_builtins_funcs_retired.rs"]
pub(crate) mod rpc_builtins_funcs_retired;
