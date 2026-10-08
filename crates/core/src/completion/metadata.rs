//! API metadata for user commands, with Native arena and Lua-reference ownership.
use super::registry::{Command, RegistryHost};
use super::user::reovim_get_command_complete;
use super::*;
use crate::decoration::{ApiData, ApiDict, ApiObject, ApiPair, ApiString};
#[repr(C)]
pub struct MetadataHost {
    pub registry: *const RegistryHost,
    pub dictionary: unsafe extern "C" fn(*mut c_void, usize) -> ApiDict,
    pub string: unsafe extern "C" fn(*mut c_void, ApiString) -> ApiString,
    pub number: unsafe extern "C" fn(*mut c_void, i64) -> ApiString,
    pub duplicate_reference: unsafe extern "C-unwind" fn(i32) -> i32,
    pub kinds: [i32; 6],
}
unsafe fn borrowed(value: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: value.cast_mut(),
            size: bytes(value).len(),
        }
    }
}
unsafe fn put(dictionary: &mut ApiDict, key: *const u8, value: ApiObject) {
    unsafe {
        ptr::write(
            dictionary.items.add(dictionary.size),
            ApiPair {
                key: borrowed(key),
                value,
            },
        );
        dictionary.size += 1;
    }
}
fn nil(h: &MetadataHost) -> ApiObject {
    ApiObject {
        kind: h.kinds[0],
        data: ApiData { integer: 0 },
    }
}
fn string(h: &MetadataHost, value: ApiString) -> ApiObject {
    ApiObject {
        kind: h.kinds[3],
        data: ApiData { string: value },
    }
}
unsafe fn borrowed_object(h: &MetadataHost, value: *const u8) -> ApiObject {
    unsafe { string(h, borrowed(value)) }
}
unsafe fn copy_number(h: &MetadataHost, arena: *mut c_void, value: i64) -> ApiString {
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
    unsafe {
        (h.string)(
            arena,
            ApiString {
                data: buffer.as_mut_ptr().add(end),
                size: buffer.len() - end,
            },
        )
    }
}
/// # Safety
/// Buffer/command storage, arena and Lua-ref services obey commands_array's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_commands_array(
    buffer: *mut c_void,
    arena: *mut c_void,
    host: *const MetadataHost,
) -> ApiDict {
    unsafe {
        let h = &*host;
        let registry = &*h.registry;
        let attributes = &*registry.attributes;
        let array = if buffer.is_null() {
            registry.global
        } else {
            field(buffer, registry.buffer_commands)
        };
        let mut result = (h.dictionary)(arena, (*array).len as usize);
        for index in 0..(*array).len {
            let cmd = (*array).data.cast::<Command>().offset(index as isize);
            let mut item = (h.dictionary)(arena, 16);
            put(
                &mut item,
                c"name".as_ptr().cast(),
                borrowed_object(h, (*cmd).name),
            );
            put(
                &mut item,
                c"definition".as_ptr().cast(),
                borrowed_object(h, (*cmd).replacement),
            );
            put(
                &mut item,
                c"script_id".as_ptr().cast(),
                ApiObject {
                    kind: h.kinds[2],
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
                    key.as_ptr().cast(),
                    ApiObject {
                        kind: h.kinds[1],
                        data: ApiData {
                            boolean: (*cmd).flags & attributes.masks[mask] != 0,
                        },
                    },
                );
            }
            if (*cmd).preview_reference != registry.no_reference {
                let reference = (h.duplicate_reference)((*cmd).preview_reference);
                put(
                    &mut item,
                    c"preview".as_ptr().cast(),
                    ApiObject {
                        kind: h.kinds[5],
                        data: ApiData { lua_ref: reference },
                    },
                );
            }
            if (*cmd).lua_reference != registry.no_reference {
                let reference = (h.duplicate_reference)((*cmd).lua_reference);
                put(
                    &mut item,
                    c"callback".as_ptr().cast(),
                    ApiObject {
                        kind: h.kinds[5],
                        data: ApiData { lua_ref: reference },
                    },
                );
            }
            let flags = (*cmd).flags;
            let extra = attributes.masks[4];
            let single = attributes.masks[5];
            let required = attributes.masks[6];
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
            let copied = (h.string)(
                arena,
                ApiString {
                    data: arg.as_mut_ptr(),
                    size: usize::from(nargs != 0),
                },
            );
            put(&mut item, c"nargs".as_ptr().cast(), string(h, copied));
            let completion = if (*cmd).completion_reference != registry.no_reference {
                ApiObject {
                    kind: h.kinds[5],
                    data: ApiData {
                        lua_ref: (h.duplicate_reference)((*cmd).completion_reference),
                    },
                }
            } else {
                let name = reovim_get_command_complete((*cmd).completion, attributes.user);
                if name.is_null() {
                    nil(h)
                } else {
                    borrowed_object(h, name)
                }
            };
            put(&mut item, c"complete".as_ptr().cast(), completion);
            let completion_argument = (*cmd).completion_argument;
            put(
                &mut item,
                c"complete_arg".as_ptr().cast(),
                if completion_argument.is_null() {
                    nil(h)
                } else {
                    borrowed_object(h, completion_argument)
                },
            );
            let count = if flags & attributes.masks[10] == 0 {
                nil(h)
            } else if (*cmd).default >= 0 {
                string(h, copy_number(h, arena, (*cmd).default))
            } else {
                borrowed_object(h, c"0".as_ptr().cast())
            };
            put(&mut item, c"count".as_ptr().cast(), count);
            let range = if flags & attributes.masks[7] == 0 {
                nil(h)
            } else if flags & attributes.masks[8] != 0 {
                borrowed_object(h, c"%".as_ptr().cast())
            } else if (*cmd).default >= 0 {
                string(h, copy_number(h, arena, (*cmd).default))
            } else {
                borrowed_object(h, c".".as_ptr().cast())
            };
            put(&mut item, c"range".as_ptr().cast(), range);
            let mut address = nil(h);
            for j in 0..attributes.address_count {
                let candidate = &*attributes.addresses.add(j);
                if candidate.kind != attributes.contexts[1] && candidate.kind == (*cmd).address {
                    address = borrowed_object(h, candidate.name);
                    break;
                }
            }
            put(&mut item, c"addr".as_ptr().cast(), address);
            put(
                &mut result,
                (*cmd).name,
                ApiObject {
                    kind: h.kinds[4],
                    data: ApiData { dict: item },
                },
            );
        }
        result
    }
}
crate::foundations::layout!(
    reovim_metadata_host_layout,
    MetadataHost {
        registry,
        dictionary,
        string,
        number,
        duplicate_reference,
        kinds
    }
);
