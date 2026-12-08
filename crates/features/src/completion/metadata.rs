//! API metadata for user commands, with Native arena and Lua-reference ownership.
use super::registry::Command;
use super::user::reovim_get_command_complete;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::decoration::{ApiData, ApiDict, ApiObject, ApiPair, ApiString};
fn borrowed_cstr(value: &core::ffi::CStr) -> ApiString {
    ApiString {
        data: value.as_ptr().cast_mut().cast(),
        size: value.to_bytes().len(),
    }
}
fn borrowed_cstr_object(value: &core::ffi::CStr) -> ApiObject {
    string(borrowed_cstr(value))
}
unsafe fn borrowed(value: *const u8) -> ApiString {
    // SAFETY: Caller passes a valid NUL-terminated byte string.
    unsafe {
        ApiString {
            data: value.cast_mut(),
            size: bytes(value).len(),
        }
    }
}
fn put_key(dictionary: &mut ApiDict, key: ApiString, value: ApiObject) {
    // SAFETY: Caller ensures `dictionary.items` has capacity for `dictionary.size + 1` entries.
    unsafe {
        ptr::write(
            dictionary.items.add(dictionary.size),
            ApiPair { key, value },
        );
        dictionary.size += 1;
    }
}
fn put(dictionary: &mut ApiDict, key: &core::ffi::CStr, value: ApiObject) {
    put_key(dictionary, borrowed_cstr(key), value);
}
fn nil() -> ApiObject {
    ApiObject {
        kind: retired::OBJECT_KINDS[0],
        data: ApiData { integer: 0 },
    }
}
fn string(value: ApiString) -> ApiObject {
    ApiObject {
        kind: retired::OBJECT_KINDS[3],
        data: ApiData { string: value },
    }
}
unsafe fn borrowed_object(value: *const u8) -> ApiObject {
    // SAFETY: Caller passes a valid NUL-terminated byte string.
    unsafe { string(borrowed(value)) }
}
/// A new reference to a stored `complete`/`preview` Lua function.
fn function_reference(slot: i32) -> ApiObject {
    ApiObject {
        kind: retired::OBJECT_KINDS[5],
        data: ApiData {
            // SAFETY: `slot` is a live Lua registry ref owned by the command; `api_new_luaref`
            // only copies it on the main thread.
            lua_ref: unsafe { retired::api_new_luaref(slot) },
        },
    }
}
fn copy_number(arena: *mut c_void, value: i64) -> ApiString {
    // Count/range calls reach here only for a nonnegative Native default.
    let mut buffer = [0u8; 20];
    let mut end = buffer.len();
    let mut value = value as u64;
    loop {
        end -= 1;
        buffer[end] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    retired::reovim_api_indirect_reovim_metadata_string(
        arena,
        ApiString {
            data: buffer[end..].as_mut_ptr(),
            size: buffer.len() - end,
        },
    )
}
pub(crate) fn reovim_commands_array(buffer: *mut c_void, arena: *mut c_void) -> ApiDict {
    // SAFETY: Buffer/command storage, arena and Lua-ref services obey commands_array's Native contract.
    unsafe {
        let array: *mut crate::garray::GArray = if buffer.is_null() {
            retired::ucmds_ptr()
        } else {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::USER_COMMANDS)
                .cast()
        };
        let mut result = retired::reovim_api_indirect_reovim_metadata_dictionary(
            arena.cast(),
            (*array).len as usize,
        );
        for index in 0..(*array).len {
            let cmd = (*array).data.cast::<Command>().offset(index as isize);
            let mut item =
                retired::reovim_api_indirect_reovim_metadata_dictionary(arena.cast(), 16);
            put(&mut item, c"name", borrowed_object((*cmd).name));
            put(
                &mut item,
                c"definition",
                borrowed_object((*cmd).replacement),
            );
            put(
                &mut item,
                c"script_id",
                ApiObject {
                    kind: retired::OBJECT_KINDS[2],
                    data: ApiData {
                        integer: (*cmd).context.id as i64,
                    },
                },
            );
            for (key, mask) in [
                (c"bang", 0),
                (c"bar", 3),
                (c"register", 1),
                (c"keepscript", 2),
            ] {
                put(
                    &mut item,
                    key,
                    ApiObject {
                        kind: retired::OBJECT_KINDS[1],
                        data: ApiData {
                            boolean: (*cmd).flags & retired::ATTRIBUTE_MASKS[mask] != 0,
                        },
                    },
                );
            }
            if (*cmd).preview_reference != retired::LUA_NOREF {
                put(
                    &mut item,
                    c"preview",
                    function_reference((*cmd).preview_reference),
                );
            }
            if (*cmd).native_reference != 0 {
                use crate::script::{self, ScriptEngine, api_object::script_ref_object};

                let engine = ScriptEngine::Native;
                let reference = script::copy_ref(engine, (*cmd).native_reference);
                put(&mut item, c"callback", script_ref_object(engine, reference));
            } else if (*cmd).lua_reference != retired::LUA_NOREF {
                let reference = retired::api_new_luaref((*cmd).lua_reference);
                put(
                    &mut item,
                    c"callback",
                    ApiObject {
                        kind: retired::OBJECT_KINDS[5],
                        data: ApiData { lua_ref: reference },
                    },
                );
            }
            let flags = (*cmd).flags;
            let extra = retired::ATTRIBUTE_MASKS[4];
            let single = retired::ATTRIBUTE_MASKS[5];
            let required = retired::ATTRIBUTE_MASKS[6];
            let arguments = flags & (extra | single | required);
            let nargs = if arguments == 0 {
                b'0'
            } else if arguments == extra {
                b'*'
            } else if arguments == extra | single {
                b'?'
            } else if arguments == extra | required {
                b'+'
            } else if arguments == extra | single | required {
                b'1'
            } else {
                0
            };
            let mut arg = [nargs, 0];
            let copied = retired::reovim_api_indirect_reovim_metadata_string(
                arena,
                ApiString {
                    data: arg.as_mut_ptr(),
                    size: usize::from(nargs != 0),
                },
            );
            put(&mut item, c"nargs", string(copied));
            let completion = if (*cmd).completion_reference != retired::LUA_NOREF {
                function_reference((*cmd).completion_reference)
            } else {
                let name = reovim_get_command_complete((*cmd).completion);
                if name.is_null() {
                    nil()
                } else {
                    borrowed_object(name)
                }
            };
            put(&mut item, c"complete", completion);
            let completion_argument = (*cmd).completion_argument;
            put(
                &mut item,
                c"complete_arg",
                if completion_argument.is_null() {
                    nil()
                } else {
                    borrowed_object(completion_argument)
                },
            );
            let count = if flags & retired::ATTRIBUTE_MASKS[10] == 0 {
                nil()
            } else if (*cmd).default >= 0 {
                string(copy_number(arena, (*cmd).default))
            } else {
                borrowed_cstr_object(c"0")
            };
            put(&mut item, c"count", count);
            let range = if flags & retired::ATTRIBUTE_MASKS[7] == 0 {
                nil()
            } else if flags & retired::ATTRIBUTE_MASKS[8] != 0 {
                borrowed_cstr_object(c"%")
            } else if (*cmd).default >= 0 {
                string(copy_number(arena, (*cmd).default))
            } else {
                borrowed_cstr_object(c".")
            };
            put(&mut item, c"range", range);
            let mut address = nil();
            for j in 0..super::attributes::ADDRESS_COUNT {
                let candidate = &retired::addr_type_complete.0[j];
                if candidate.kind != retired::ATTRIBUTE_CONTEXTS[1]
                    && candidate.kind == (*cmd).address
                {
                    address = borrowed_object(candidate.name);
                    break;
                }
            }
            put(&mut item, c"addr", address);
            put_key(
                &mut result,
                borrowed((*cmd).name),
                ApiObject {
                    kind: retired::OBJECT_KINDS[4],
                    data: ApiData { dict: item },
                },
            );
        }
        result
    }
}

/// Borrowed view of one user command for zero-Arena direct-to-Lua table construction.
pub struct CommandView {
    pub name: *const u8,
    pub definition: *const u8,
    pub script_id: i64,
    pub bang: bool,
    pub bar: bool,
    pub register: bool,
    pub keepscript: bool,
    pub preview_ref: i32,
    pub lua_ref: i32,
    pub native_ref: i32,
    /// 0 => "", otherwise single ASCII byte (`b'0'`, `b'*'`, `b'?'`, `b'+'`, `b'1'`)
    pub nargs: u8,
    pub completion_ref: i32,
    pub complete_name: *const u8,
    pub complete_arg: *const u8,
    /// `None` if no count; `Some(-1)` for `"0"`, `Some(n >= 0)` for decimal `n`
    pub count: Option<i64>,
    /// 0 => None, 1 => "%", 2 => ".", 3 => decimal `range_num`
    pub range_kind: u8,
    pub range_num: i64,
    pub addr: *const u8,
}

/// # Safety
/// Caller passes null or a valid `buf_T*` on the main thread.
pub unsafe fn commands_count(buffer: *mut c_void) -> usize {
    // SAFETY: Caller passes null or a valid `buf_T*` on the main thread.
    unsafe {
        let array: *mut crate::garray::GArray = if buffer.is_null() {
            retired::ucmds_ptr()
        } else {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::USER_COMMANDS)
                .cast()
        };
        (*array).len as usize
    }
}

/// # Safety
/// Caller passes null or a valid `buf_T*` on the main thread.
pub unsafe fn for_each_command(buffer: *mut c_void, mut f: impl FnMut(&CommandView)) {
    // SAFETY: Caller passes null or a valid `buf_T*` on the main thread.
    unsafe {
        let array: *mut crate::garray::GArray = if buffer.is_null() {
            retired::ucmds_ptr()
        } else {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::USER_COMMANDS)
                .cast()
        };
        let extra = retired::ATTRIBUTE_MASKS[4];
        let single = retired::ATTRIBUTE_MASKS[5];
        let required = retired::ATTRIBUTE_MASKS[6];
        for index in 0..(*array).len {
            let cmd = (*array).data.cast::<Command>().offset(index as isize);
            let flags = (*cmd).flags;
            let arguments = flags & (extra | single | required);
            let nargs = if arguments == 0 {
                b'0'
            } else if arguments == extra {
                b'*'
            } else if arguments == extra | single {
                b'?'
            } else if arguments == extra | required {
                b'+'
            } else if arguments == extra | single | required {
                b'1'
            } else {
                0
            };
            let complete_name = if (*cmd).completion_reference != retired::LUA_NOREF {
                ptr::null()
            } else {
                reovim_get_command_complete((*cmd).completion)
            };
            let count = if flags & retired::ATTRIBUTE_MASKS[10] == 0 {
                None
            } else if (*cmd).default >= 0 {
                Some((*cmd).default)
            } else {
                Some(-1)
            };
            let (range_kind, range_num) = if flags & retired::ATTRIBUTE_MASKS[7] == 0 {
                (0, 0)
            } else if flags & retired::ATTRIBUTE_MASKS[8] != 0 {
                (1, 0)
            } else if (*cmd).default >= 0 {
                (3, (*cmd).default)
            } else {
                (2, 0)
            };
            let mut addr = ptr::null();
            for j in 0..super::attributes::ADDRESS_COUNT {
                let candidate = &retired::addr_type_complete.0[j];
                if candidate.kind != retired::ATTRIBUTE_CONTEXTS[1]
                    && candidate.kind == (*cmd).address
                {
                    addr = candidate.name;
                    break;
                }
            }
            let view = CommandView {
                name: (*cmd).name,
                definition: (*cmd).replacement,
                script_id: (*cmd).context.id as i64,
                bang: flags & retired::ATTRIBUTE_MASKS[0] != 0,
                bar: flags & retired::ATTRIBUTE_MASKS[3] != 0,
                register: flags & retired::ATTRIBUTE_MASKS[1] != 0,
                keepscript: flags & retired::ATTRIBUTE_MASKS[2] != 0,
                preview_ref: (*cmd).preview_reference,
                lua_ref: (*cmd).lua_reference,
                native_ref: (*cmd).native_reference,
                nargs,
                completion_ref: (*cmd).completion_reference,
                complete_name,
                complete_arg: (*cmd).completion_argument,
                count,
                range_kind,
                range_num,
                addr,
            };
            f(&view);
        }
    }
}
