//! `vim.rvim.live`: the files whose changes from outside go to their buffers.
#![forbid(unsafe_code)]
use super::stack::LuaStack;
use reovim_base::buffer_store::BufferNumber;
use reovim_ui::live_files::{self, Choice};

pub(super) fn register(lua: LuaStack) {
    lua.register_rvim_safe_subtable(
        c"live",
        &super::stack::entries![(c"status", status), (c"resolve", resolve)],
    );
}

fn buffer(lua: LuaStack) -> BufferNumber {
    const LUA_TNUMBER: i32 = 3;
    let number = if lua.type_at(1) == LUA_TNUMBER {
        lua.check_integer(1) as i32
    } else {
        0
    };
    if number == 0 {
        BufferNumber::of_opt(reovim_base::live_state::current_buffer())
    } else {
        number.into()
    }
}

/// `status({buf})`: a table, or nil when the changes of that file are left to `:checktime`.
extern "C-unwind" fn status(lua: LuaStack) -> i32 {
    let Some(status) = live_files::status(buffer(lua)) else {
        lua.push_nil();
        return 1;
    };
    lua.create_table(0, 9);
    if let Some(shown) = live_files::shown_name(status.shown) {
        lua.push_bytes(shown.as_bytes());
        lua.set_field(-2, c"shown");
    }
    lua.push_bool(status.is_settled);
    lua.set_field(-2, c"settled");
    lua.push_bool(status.has_base);
    lua.set_field(-2, c"can_merge");
    if let Some(version) = status.version {
        lua.push_bytes(version.as_bytes());
        lua.set_field(-2, c"version");
    }
    let counts = status.counts;
    for (name, value) in [
        (c"applied", u64::from(counts.applied)),
        (c"reloaded", u64::from(counts.reloaded)),
        (c"conflicts", u64::from(counts.conflicts)),
        (c"repaired", u64::from(counts.repaired)),
        (c"last_us", counts.last_us),
    ] {
        lua.push_number(value as f64);
        lua.set_field(-2, name);
    }
    1
}

/// `resolve({buf}, {choice})`: the number of places that a merge left to the user, or nil and what is wrong.
extern "C-unwind" fn resolve(lua: LuaStack) -> i32 {
    let choice = match lua.bytes_at(2) {
        b"mine" => Some(Choice::Mine),
        b"file" => Some(Choice::File),
        b"merge" => Some(Choice::Merge),
        _ => None,
    };
    let result = match choice {
        Some(choice) => live_files::resolve(buffer(lua), choice),
        None => Err("Expected \"mine\", \"file\" or \"merge\""),
    };
    match result {
        Ok(places) => {
            lua.push_number(places as f64);
            1
        }
        Err(problem) => {
            lua.push_nil();
            lua.push_bytes(problem.as_bytes());
            2
        }
    }
}
