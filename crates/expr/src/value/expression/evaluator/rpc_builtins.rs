//! API/RPC builtin control keeps Native dispatch but owns argument and caller-scope lifetime.
#[allow(unused_imports)]
use self::rpc_builtins_funcs_retired::*;
use super::*;
use crate::{
    allocation::{self, Arena},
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
const INTERNAL_ID: u64 = VIML_INTERNAL_CALL;
use reovim_features::safe_facade::tv_string_or_empty as string;
unsafe fn convert_arguments(
    args: *mut Value,
    arena: &mut Arena,
    storage: &mut [ApiObject; 20],
    reuse: bool,
) -> ApiArray {
    // SAFETY: `args` is a UNKNOWN-terminated Vimscript arg array with at most 20 elements.
    unsafe {
        let mut count = 0;
        let mut arg = args;
        while (*arg).kind != UNKNOWN {
            storage[count] =
                funcs_retired::native::reovim_api_vim_to_object_native(arg, arena, reuse);
            count += 1;
            arg = arg.add(1);
        }
        ApiArray {
            size: count,
            capacity: 20,
            items: storage.as_mut_ptr(),
        }
    }
}

fn finish(arena: &mut Arena) {
    // SAFETY: `arena` is an initialized local `Arena` whose backing blocks are freed once.
    unsafe {
        let memory = allocation::reovim_arena_finish(arena);
        allocation::reovim_arena_mem_free(memory);
    }
}

pub(crate) unsafe fn reovim_rpc_api(args: *mut Value, result: *mut Value, handler: *const Handler) {
    // SAFETY: Caller supplies valid Vimscript `args`, `result`, and `handler` descriptor.
    unsafe {
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        let handler = *handler;
        let mut storage = [empty_api_object(); 20];
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let array = convert_arguments(args, &mut arena, &mut storage, false);
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let mut object = (handler.call)(INTERNAL_ID, array, &mut arena, &mut error);
        if error.kind != -1 {
            rpc_builtins_funcs_retired::rpc_api_error(core::ffi::CStr::from_ptr(
                error.message.cast(),
            ));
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
        finish(&mut arena);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
    }
}

pub(crate) fn reovim_rpc_api_info(result: &mut Value) {
    // SAFETY: `result` is a valid writable `Value` on the editor thread.
    unsafe {
        funcs_retired::native::reovim_api_object_to_vim_native(
            funcs_retired::native::reovim_api_api_metadata_native(),
            result,
            ptr::null_mut(),
        );
    }
}

pub(crate) unsafe fn reovim_rpc_notify(args: *mut Value, result: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `result` pointers on the editor thread.
    unsafe {
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        if (*args).kind != NUMBER || (*args).data.number < 0 {
            rpc_builtins_funcs_retired::rpc_invalid(
                c"Channel id must be a positive integer".as_ptr().cast(),
            );
            return;
        }
        if (*args.add(1)).kind != STRING {
            rpc_builtins_funcs_retired::rpc_invalid(c"Event type must be a string".as_ptr().cast());
            return;
        }
        let mut storage = [empty_api_object(); 20];
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let array = convert_arguments(args.add(2), &mut arena, &mut storage, true);
        let mut buffer = [0u8; 65];
        let name = string(args.add(1), buffer.as_mut_ptr());
        let ok = funcs_retired::native::rpc_send_event((*args).data.number as u64, name, array);
        finish(&mut arena);
        if !ok {
            rpc_builtins_funcs_retired::rpc_invalid(c"Channel doesn't exist".as_ptr().cast());
            return;
        }
        (*result).data.number = 1;
    }
}

pub(crate) unsafe fn reovim_rpc_request(args: *mut Value, result: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `result` pointers on the editor thread.
    unsafe {
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        let nesting = reovim_base::editor_globals::provider_call_nesting();
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        if (*args).kind != NUMBER || (*args).data.number <= 0 {
            rpc_builtins_funcs_retired::rpc_invalid(
                c"Channel id must be a positive integer".as_ptr().cast(),
            );
            return;
        }
        if (*args.add(1)).kind != STRING {
            rpc_builtins_funcs_retired::rpc_invalid(
                c"Method name must be a string".as_ptr().cast(),
            );
            return;
        }
        let mut storage = [empty_api_object(); 20];
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let array = convert_arguments(args.add(2), &mut arena, &mut storage, true);
        let mut script = empty_script_context();
        let mut filename = ptr::null_mut();
        let mut pattern = ptr::null_mut();
        let mut full = false;
        let mut buffer_number = 0;
        let mut entry = empty_saved_call();
        let scope = super::retired::hosts::provider_caller_scope
            .get()
            .cast::<provider::CallerScope>();
        let current_script = super::retired::hosts::current_sctx
            .get()
            .cast::<parser::ScriptContext>();
        let stack = super::retired::hosts::exestack.get().cast::<GArray>();
        if nesting != 0 {
            script = *current_script;
            filename = *super::retired::hosts::autocmd_fname_ptr();
            pattern = *super::retired::hosts::autocmd_match_ptr();
            full = reovim_base::editor_globals::autocmd_fname_full() != 0;
            buffer_number = reovim_base::editor_globals::autocmd_bufnr();
            userfunc::reovim_user_save_funccal(&mut entry);
            *current_script = (*scope).script;
            garray::reovim_ga_grow(stack, 1);
            *(*stack)
                .data
                .cast::<provider::StackEntry>()
                .add((*stack).len as usize) = (*scope).entry;
            (*stack).len += 1;
            *super::retired::hosts::autocmd_fname_ptr() = (*scope).filename;
            *super::retired::hosts::autocmd_match_ptr() = (*scope).pattern;
            reovim_base::editor_globals::set_autocmd_fname_full(i32::from((*scope).full));
            reovim_base::editor_globals::set_autocmd_bufnr((*scope).buffer);
            userfunc::reovim_user_set_current_funccal((*scope).call.cast());
        }
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let channel = (*args).data.number as u64;
        let mut buffer = [0u8; 65];
        let method = string(args.add(1), buffer.as_mut_ptr());
        let mut memory = ptr::null_mut();
        let object =
            funcs_retired::native::rpc_send_call(channel, method, array, &mut memory, &mut error);
        finish(&mut arena);
        if nesting != 0 {
            *current_script = script;
            (*stack).len -= 1;
            *super::retired::hosts::autocmd_fname_ptr() = filename;
            *super::retired::hosts::autocmd_match_ptr() = pattern;
            reovim_base::editor_globals::set_autocmd_fname_full(i32::from(full));
            reovim_base::editor_globals::set_autocmd_bufnr(buffer_number);
            userfunc::reovim_user_restore_funccal();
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
        allocation::reovim_arena_mem_free(memory);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
    }
}

pub(crate) unsafe fn reovim_rpc_serverlist(args: *mut Value, result: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `result` pointers on the editor thread.
    unsafe {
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
        )
        .cast::<ApiObject>();
        let list = crate::value::reovim_tv_list_alloc_ret(result, count as isize);
        for i in 0..count {
            let address = *addresses.add(i);
            crate::value::reovim_tv_list_append_allocated_string(list, address);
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
            && crate::value::reovim_tv_dict_get_bool((*args).data.dict, c"peer".as_ptr().cast(), 0)
                != 0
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
                rpc_builtins_funcs_retired::server_peers(arguments, &mut arena, &mut error);
            if error.kind != -1 {
                rpc_builtins_funcs_retired::server_log_error(core::ffi::CStr::from_ptr(
                    error.message.cast(),
                ));
            } else {
                let array = object.data.array;
                for i in 0..array.size {
                    crate::value::reovim_tv_list_append_string(
                        list,
                        (*array.items.add(i)).data.string.data,
                        -1,
                    );
                }
            }
            // Native does not clear this error here; preserve its existing cleanup ownership.
        }
        crate::allocation::xfree(addresses.cast());
        finish(&mut arena);
    }
}
pub(crate) fn reovim_rpc_windowsversion(result: &mut Value, version: &core::ffi::CStr) {
    let bytes = version.to_bytes();
    result.kind = STRING;
    // SAFETY: `bytes` is a valid slice on the editor main thread; `duplicate` copies `bytes.len()` bytes with NUL.
    result.data.string = unsafe { duplicate(bytes.as_ptr(), bytes.len()) };
}

#[path = "rpc_builtins_funcs_retired.rs"]
pub(crate) mod rpc_builtins_funcs_retired;
