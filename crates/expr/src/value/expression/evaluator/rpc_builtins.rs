//! API/RPC builtin control keeps Native dispatch but owns argument and caller-scope lifetime.
#[allow(unused_imports)]
use self::rpc_builtins_funcs_retired::*;
use super::*;
use crate::{
    allocation::{self, Arena},
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    script::api_object::{self, ApiArena},
    value::expression::safe_tv,
};
use reovim_features::safe_facade::TypvalRef;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handler {
    name: *const u8,
    call: unsafe extern "C" fn(u64, ApiArray, *mut allocation::Arena, *mut ApiError) -> ApiObject,
    fast: bool,
    return_allocated: bool,
}
const INTERNAL_ID: u64 = VIML_INTERNAL_CALL;
const API_OBJECT_ARRAY: i32 = 5;
const API_OBJECT_STRING: i32 = 4;

fn parse_rpc_channel(args: &[Value], allow_zero: bool) -> Option<u64> {
    let min = i64::from(!allow_zero);
    args.first()
        .and_then(|v| TypvalRef::from_ref(v).as_number())
        .filter(|&n| n >= min)
        .map(|n| n as u64)
}

fn should_include_peers(args: &[Value]) -> bool {
    args.first()
        .and_then(safe_tv::dict_ref)
        .and_then(|d| d.find_value(b"peer"))
        .is_some_and(|v| v.get_number(None) != 0)
}

fn convert_arguments(
    args: &mut [Value],
    arena: &mut ApiArena,
    storage: &mut [ApiObject; 20],
    reuse: bool,
) -> ApiArray {
    let mut count = 0;
    for (arg, slot) in args
        .iter_mut()
        .take_while(|arg| arg.kind != UNKNOWN)
        .zip(storage.iter_mut())
    {
        // SAFETY: `arg` and `arena` are valid mutable references on the editor main thread.
        *slot = unsafe {
            funcs_retired::native::reovim_api_vim_to_object_native(arg, arena.as_mut_ptr(), reuse)
        };
        count += 1;
    }
    ApiArray {
        size: count,
        capacity: storage.len(),
        items: storage.as_mut_ptr(),
    }
}

pub(crate) fn reovim_rpc_api(args: &mut [Value; 21], result: &mut Value, handler: &Handler) {
    if safe_tv::is_secure() {
        return;
    }
    let handler = *handler;
    let mut storage = [empty_api_object(); 20];
    let mut arena = ApiArena::new();
    let array = convert_arguments(args, &mut arena, &mut storage, false);
    let mut error = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `array`, `arena`, `result`, and `handler.call` are valid on the editor main thread.
    unsafe {
        let mut object = (handler.call)(INTERNAL_ID, array, arena.as_mut_ptr(), &mut error);
        if error.kind != -1 {
            let msg = if error.message.is_null() {
                c""
            } else {
                core::ffi::CStr::from_ptr(error.message.cast())
            };
            rpc_builtins_funcs_retired::rpc_api_error(msg);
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

pub(crate) fn reovim_rpc_notify(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(0);
    if safe_tv::is_secure() {
        return;
    }
    let Some(chan_id) = parse_rpc_channel(args, true) else {
        rpc_builtins_funcs_retired::rpc_invalid(c"Channel id must be a positive integer");
        return;
    };
    if args.get(1).is_none_or(|v| v.kind != STRING) {
        rpc_builtins_funcs_retired::rpc_invalid(c"Event type must be a string");
        return;
    }
    let (head, tail) = args.split_at_mut(2);
    let mut buffer = [0u8; 65];
    let name = safe_tv::get_string_buf(&head[1], &mut buffer).unwrap_or(c"");
    let mut storage = [empty_api_object(); 20];
    let mut arena = ApiArena::new();
    let array = convert_arguments(tail, &mut arena, &mut storage, true);
    // SAFETY: `chan_id`, `name`, and `array` are valid on the editor main thread.
    let ok = unsafe { funcs_retired::native::rpc_send_event(chan_id, name.as_ptr().cast(), array) };
    drop(arena);
    if !ok {
        rpc_builtins_funcs_retired::rpc_invalid(c"Channel doesn't exist");
        return;
    }
    ValueMut::from_value(result).set_number(1);
}

pub(crate) fn reovim_rpc_request(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(0);
    let nesting = reovim_base::editor_globals::provider_call_nesting();
    if safe_tv::is_secure() {
        return;
    }
    let Some(channel) = parse_rpc_channel(args, false) else {
        rpc_builtins_funcs_retired::rpc_invalid(c"Channel id must be a positive integer");
        return;
    };
    if args.get(1).is_none_or(|v| v.kind != STRING) {
        rpc_builtins_funcs_retired::rpc_invalid(c"Method name must be a string");
        return;
    }
    let (head, tail) = args.split_at_mut(2);
    let mut buffer = [0u8; 65];
    let method = safe_tv::get_string_buf(&head[1], &mut buffer).unwrap_or(c"");
    let mut storage = [empty_api_object(); 20];
    let mut arena = ApiArena::new();
    let array = convert_arguments(tail, &mut arena, &mut storage, true);
    let mut error = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    let mut memory = ptr::null_mut();
    let mut saved_script = empty_script_context();
    let mut saved_filename = ptr::null_mut();
    let mut saved_pattern = ptr::null_mut();
    let mut saved_full = false;
    let mut saved_buffer_number = 0;
    let mut saved_entry = empty_saved_call();
    // SAFETY: `method`, `array`, `result`, and global caller-scope state are valid on the editor main thread.
    unsafe {
        let scope = super::retired::hosts::provider_caller_scope
            .get()
            .cast::<provider::CallerScope>();
        let current_script = super::retired::hosts::current_sctx
            .get()
            .cast::<parser::ScriptContext>();
        let stack = super::retired::hosts::exestack.get().cast::<GArray>();
        if nesting != 0 {
            saved_script = *current_script;
            saved_filename = *super::retired::hosts::autocmd_fname_ptr();
            saved_pattern = *super::retired::hosts::autocmd_match_ptr();
            saved_full = reovim_base::editor_globals::autocmd_fname_full() != 0;
            saved_buffer_number = reovim_base::editor_globals::autocmd_bufnr();
            userfunc::reovim_user_save_funccal(&mut saved_entry);
            *current_script = (*scope).script;
            garray::reovim_ga_grow(stack, 1);
            let stack_ref = &mut *stack;
            let slot = usize::try_from(stack_ref.len).unwrap_or(0);
            stack_ref
                .data
                .cast::<provider::StackEntry>()
                .add(slot)
                .write((*scope).entry);
            stack_ref.len += 1;
            *super::retired::hosts::autocmd_fname_ptr() = (*scope).filename;
            *super::retired::hosts::autocmd_match_ptr() = (*scope).pattern;
            reovim_base::editor_globals::set_autocmd_fname_full(i32::from((*scope).full));
            reovim_base::editor_globals::set_autocmd_bufnr((*scope).buffer);
            userfunc::reovim_user_set_current_funccal((*scope).call.cast());
        }
        let object = funcs_retired::native::rpc_send_call(
            channel,
            method.as_ptr().cast(),
            array,
            &mut memory,
            &mut error,
        );
        drop(arena);
        if nesting != 0 {
            *current_script = saved_script;
            (*stack).len -= 1;
            *super::retired::hosts::autocmd_fname_ptr() = saved_filename;
            *super::retired::hosts::autocmd_match_ptr() = saved_pattern;
            reovim_base::editor_globals::set_autocmd_fname_full(i32::from(saved_full));
            reovim_base::editor_globals::set_autocmd_bufnr(saved_buffer_number);
            userfunc::reovim_user_restore_funccal();
        }
        if error.kind != -1 {
            let channel_ptr = funcs_retired::native::reovim_channel_find_native(channel);
            let name = if channel_ptr.is_null() {
                ptr::null()
            } else {
                funcs_retired::native::get_client_info(channel_ptr, c"name".as_ptr().cast())
            };
            rpc_builtins_funcs_retired::reovim_rpc_error(
                method.as_ptr().cast(),
                channel,
                name,
                error.message,
            );
        } else {
            funcs_retired::native::reovim_api_object_to_vim_native(object, result, &mut error);
        }
        allocation::reovim_arena_mem_free(memory);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
    }
}

pub(crate) fn reovim_rpc_serverlist(args: &mut [Value], result: &mut Value) {
    let include_peers = should_include_peers(args);
    let mut api_items: Vec<ApiObject> = Vec::new();
    // SAFETY: `addresses`, `list`, and `server_peers` satisfy main-thread FFI contracts.
    unsafe {
        let mut count = 0;
        let addresses = funcs_retired::native::server_address_list(&mut count);
        let mut list = result.alloc_list(count as isize);
        let address_slice = if addresses.is_null() || count == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(addresses, count)
        };
        if include_peers {
            api_items.reserve(address_slice.len());
        }
        for &address in address_slice {
            if let Some(list_mut) = list.as_mut() {
                crate::value::reovim_tv_list_append_allocated_string(list_mut.as_ptr(), address);
                if include_peers {
                    let size = if address.is_null() {
                        0
                    } else {
                        core::ffi::CStr::from_ptr(address.cast()).count_bytes()
                    };
                    api_items.push(api_object::string(ApiString {
                        data: address,
                        size,
                    }));
                }
            } else {
                allocation::xfree(address.cast());
            }
        }
        allocation::xfree(addresses.cast());
        if include_peers && let Some(list_mut) = list.as_mut() {
            let mut arg = ApiObject {
                kind: API_OBJECT_ARRAY,
                data: ApiData {
                    array: ApiArray {
                        size: api_items.len(),
                        capacity: api_items.capacity(),
                        items: if api_items.is_empty() {
                            ptr::null_mut()
                        } else {
                            api_items.as_mut_ptr()
                        },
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
            let mut arena = ApiArena::new();
            let object = rpc_builtins_funcs_retired::server_peers(
                arguments,
                &mut *arena.as_mut_ptr(),
                &mut error,
            );
            if error.kind != -1 {
                let msg = if error.message.is_null() {
                    c""
                } else {
                    core::ffi::CStr::from_ptr(error.message.cast())
                };
                rpc_builtins_funcs_retired::server_log_error(msg);
            } else if object.kind == API_OBJECT_ARRAY {
                let array = object.data.array;
                if !array.items.is_null() && array.size > 0 {
                    for item in core::slice::from_raw_parts(array.items, array.size) {
                        if item.kind == API_OBJECT_STRING {
                            let s = item.data.string;
                            let bytes = if s.data.is_null() || s.size == 0 {
                                &[][..]
                            } else {
                                let raw = core::slice::from_raw_parts(s.data, s.size);
                                raw.split(|&b| b == 0).next().unwrap_or(raw)
                            };
                            list_mut.append_bytes(bytes);
                        }
                    }
                }
            }
            // Native does not clear this error here; preserve its existing cleanup ownership.
        }
    }
}
pub(crate) fn reovim_rpc_windowsversion(result: &mut Value, version: &core::ffi::CStr) {
    ValueMut::from_value(result).set_bytes(version.to_bytes());
}

#[path = "rpc_builtins_funcs_retired.rs"]
pub(crate) mod rpc_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{parse_rpc_channel, should_include_peers};
    use crate::value::{ScalarSnapshot, Value};

    #[test]
    fn parse_rpc_channel_validates_bounds_and_types() {
        assert_eq!(parse_rpc_channel(&[], true), None);
        assert_eq!(parse_rpc_channel(&[], false), None);

        let zero = [Value::from_scalar(ScalarSnapshot::Number(0), 0)];
        assert_eq!(parse_rpc_channel(&zero, true), Some(0));
        assert_eq!(parse_rpc_channel(&zero, false), None);

        let neg = [Value::from_scalar(ScalarSnapshot::Number(-3), 0)];
        assert_eq!(parse_rpc_channel(&neg, true), None);
        assert_eq!(parse_rpc_channel(&neg, false), None);

        let pos = [Value::from_scalar(ScalarSnapshot::Number(7), 0)];
        assert_eq!(parse_rpc_channel(&pos, true), Some(7));
        assert_eq!(parse_rpc_channel(&pos, false), Some(7));

        let non_num = [Value::from_scalar(
            ScalarSnapshot::NullContainer(crate::value::DICT),
            0,
        )];
        assert_eq!(parse_rpc_channel(&non_num, true), None);
    }

    #[test]
    fn should_include_peers_rejects_missing_and_non_dict_args() {
        assert!(!should_include_peers(&[]));
        let num = [Value::from_scalar(ScalarSnapshot::Number(1), 0)];
        assert!(!should_include_peers(&num));
        let null_dict = [Value::from_scalar(
            ScalarSnapshot::NullContainer(crate::value::DICT),
            0,
        )];
        assert!(!should_include_peers(&null_dict));
    }
}
