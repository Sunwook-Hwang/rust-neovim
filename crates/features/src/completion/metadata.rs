//! API metadata for user commands, with Native arena and Lua-reference ownership.
use super::attributes::address_name;
use super::listing::nargs;
use super::registry::{Callback, Command, Table};
use super::user::completion_name;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::decoration::{ApiData, ApiDict, ApiObject, ApiPair, ApiString};
fn borrowed_bytes(value: &[u8]) -> ApiString {
    ApiString {
        data: value.as_ptr().cast_mut(),
        size: value.len(),
    }
}
fn borrowed_cstr(value: &core::ffi::CStr) -> ApiString {
    borrowed_bytes(value.to_bytes())
}
fn borrowed_cstr_object(value: &core::ffi::CStr) -> ApiObject {
    string(borrowed_cstr(value))
}
fn put_key(dictionary: &mut ApiDict, key: ApiString, value: ApiObject) {
    assert!(
        dictionary.size < dictionary.capacity,
        "ApiDict capacity exceeded"
    );
    // SAFETY: `dictionary.items` is arena-allocated for `dictionary.capacity` entries, and
    // `dictionary.size < dictionary.capacity` was just checked above.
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
/// A new reference to a stored `complete`/`preview` Lua function.
fn function_reference(slot: i32) -> ApiObject {
    ApiObject {
        kind: retired::OBJECT_KINDS[5],
        data: ApiData {
            lua_ref: retired::api_new_luaref(slot),
        },
    }
}
fn copy_number(arena: Option<&mut crate::allocation::Arena>, value: i64) -> ApiString {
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
/// `text`, copied into the arena: the command it is from can be deleted before the result is used.
fn copied(arena: Option<&mut crate::allocation::Arena>, text: &CStr) -> ApiString {
    retired::reovim_api_indirect_reovim_metadata_string(arena, borrowed_cstr(text))
}

/// The commands of `table` for `nvim_get_commands()`. A new reference to a Lua function can run a
/// finalizer that defines or deletes commands: what is shown are the commands of now.
pub fn commands_array(table: Table, mut arena: Option<&mut crate::allocation::Arena>) -> ApiDict {
    let commands = table.read(<[_]>::to_vec);
    let mut result = retired::reovim_api_indirect_reovim_metadata_dictionary(
        arena.as_deref_mut(),
        commands.len(),
    );
    for command in &commands {
        let name = copied(arena.as_deref_mut(), &command.name);
        let item = ApiObject {
            kind: retired::OBJECT_KINDS[4],
            data: ApiData {
                dict: command_dictionary(command, name, arena.as_deref_mut()),
            },
        };
        put_key(&mut result, name, item);
    }
    result
}

fn command_dictionary(
    command: &Command,
    name: ApiString,
    mut arena: Option<&mut crate::allocation::Arena>,
) -> ApiDict {
    let definition = &command.definition;
    let has = |mask: usize| definition.flags & retired::ATTRIBUTE_MASKS[mask] != 0;
    let mut item =
        retired::reovim_api_indirect_reovim_metadata_dictionary(arena.as_deref_mut(), 16);
    put(&mut item, c"name", string(name));
    let replacement = copied(arena.as_deref_mut(), &command.replacement);
    put(&mut item, c"definition", string(replacement));
    put(
        &mut item,
        c"script_id",
        ApiObject {
            kind: retired::OBJECT_KINDS[2],
            data: ApiData {
                integer: i64::from(command.context.id),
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
                data: ApiData { boolean: has(mask) },
            },
        );
    }
    if let Some(preview) = &definition.preview {
        put(
            &mut item,
            c"preview",
            function_reference(preview.reference()),
        );
    }
    match &definition.callback {
        Some(Callback::Native(callback)) => {
            use crate::script::{self, ScriptEngine, api_object::script_ref_object};

            let engine = ScriptEngine::Native;
            let reference = script::copy_ref(engine, callback.reference());
            put(&mut item, c"callback", script_ref_object(engine, reference));
        }
        Some(Callback::Lua(callback)) => put(
            &mut item,
            c"callback",
            function_reference(callback.reference()),
        ),
        None => {}
    }
    let nargs = nargs(definition.flags);
    let nargs = retired::reovim_api_indirect_reovim_metadata_string(
        arena.as_deref_mut(),
        borrowed_bytes(nargs.as_slice()),
    );
    put(&mut item, c"nargs", string(nargs));
    let completion = match &definition.completion_callback {
        Some(callback) => function_reference(callback.reference()),
        None => completion_name(definition.completion).map_or_else(nil, borrowed_cstr_object),
    };
    put(&mut item, c"complete", completion);
    let argument = match &definition.completion_argument {
        Some(argument) => string(copied(arena.as_deref_mut(), argument)),
        None => nil(),
    };
    put(&mut item, c"complete_arg", argument);
    let count = if !has(10) {
        nil()
    } else if definition.default >= 0 {
        string(copy_number(arena.as_deref_mut(), definition.default))
    } else {
        borrowed_cstr_object(c"0")
    };
    put(&mut item, c"count", count);
    let range = if !has(7) {
        nil()
    } else if has(8) {
        borrowed_cstr_object(c"%")
    } else if definition.default >= 0 {
        string(copy_number(arena, definition.default))
    } else {
        borrowed_cstr_object(c".")
    };
    put(&mut item, c"range", range);
    let address = address_name(definition.address);
    put(
        &mut item,
        c"addr",
        address.map_or_else(nil, |address| borrowed_cstr_object(address.name)),
    );
    item
}

/// What `nvim_get_commands()` shows of a command in the `range` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    None,
    /// `%`
    WholeBuffer,
    /// `.`
    CurrentLine,
    Count(i64),
}

/// One command as Lua gets it, without the API objects in between.
pub struct CommandView<'a> {
    pub command: &'a Command,
    pub bang: bool,
    pub bar: bool,
    pub register: bool,
    pub keepscript: bool,
    pub nargs: Option<u8>,
    /// The kind of completion, unless a Lua function completes.
    pub complete_name: Option<&'static CStr>,
    /// Given for a command with a count; without a default it is 0.
    pub count: Option<i64>,
    pub range: Range,
    pub address: Option<&'static CStr>,
}

/// Calls `f` for each command of `table`. `f` allocates Lua objects, and a finalizer may add or
/// delete a command: the table is asked again in every round, and the command in hand is held.
pub fn for_each_command(table: Table, mut f: impl FnMut(&CommandView<'_>)) {
    let mut index = 0;
    while let Some(command) = table.get(index) {
        index += 1;
        let definition = &command.definition;
        let has = |mask: usize| definition.flags & retired::ATTRIBUTE_MASKS[mask] != 0;
        let without_callback = definition.completion_callback.is_none();
        f(&CommandView {
            command: &command,
            bang: has(0),
            bar: has(3),
            register: has(1),
            keepscript: has(2),
            nargs: nargs(definition.flags),
            complete_name: without_callback
                .then(|| completion_name(definition.completion))
                .flatten(),
            count: has(10).then_some(definition.default.max(0)),
            range: if !has(7) {
                Range::None
            } else if has(8) {
                Range::WholeBuffer
            } else if definition.default >= 0 {
                Range::Count(definition.default)
            } else {
                Range::CurrentLine
            },
            address: address_name(definition.address).map(|address| address.name),
        });
    }
}
