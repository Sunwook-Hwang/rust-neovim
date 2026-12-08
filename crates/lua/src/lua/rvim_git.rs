//! Lua bindings to the existing native Git diff worker.
use super::converter::State;
use super::stack::LuaStack;
use reovim_ui::primitives::git::{
    GitMarks, compute_git_marks, index_stamp, parse_blame, parse_status,
};
use std::ptr;

/// Install the Lua-only primitive entries on the vim table at the top of the stack.
pub(super) unsafe fn register(state: *mut State) {
    // SAFETY: The caller supplies a live Lua state with the vim table on top.
    let lua = unsafe { LuaStack::from_raw(state) };
    lua.register_rvim_safe_subtable(
        c"git",
        &[
            (c"marks", marks),
            (c"parse_status", status),
            (c"parse_blame", blame),
            (c"index_stamp", stamp),
        ],
    );
    lua.get_field(-1, c"rvim");
    lua.push_cclosure(set_diag_extmarks, 0);
    lua.set_field(-2, c"set_diag_extmarks");
    lua.pop(1);
}

extern "C-unwind" fn set_diag_extmarks(lua: LuaStack) -> i32 {
    const LUA_TNIL: i32 = 0;
    const LUA_TNUMBER: i32 = 3;
    const LUA_TTABLE: i32 = 5;
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(3) != LUA_TTABLE
    {
        lua.push_bool(false);
        return 1;
    }
    let bufnr = lua.check_integer(1) as i32;
    let ns_id = lua.check_integer(2) as i64;
    let count = lua.obj_len(3);
    let mut items = Vec::with_capacity(count);
    for i in 1..=count {
        lua.raw_geti(3, i as i32);
        if lua.type_at(-1) != LUA_TTABLE {
            lua.pop(1);
            lua.push_bool(false);
            return 1;
        }
        lua.get_field(-1, c"lnum");
        if lua.type_at(-1) != LUA_TNUMBER {
            lua.pop(2);
            lua.push_bool(false);
            return 1;
        }
        let lnum = lua.to_number(-1) as i32;
        lua.pop(1);

        lua.get_field(-1, c"col");
        let col = match lua.type_at(-1) {
            LUA_TNUMBER => lua.to_number(-1) as i32,
            LUA_TNIL => 0,
            _ => {
                lua.pop(2);
                lua.push_bool(false);
                return 1;
            }
        };
        lua.pop(1);

        lua.get_field(-1, c"end_lnum");
        let end_lnum = match lua.type_at(-1) {
            LUA_TNUMBER => Some(lua.to_number(-1) as i32),
            LUA_TNIL => None,
            _ => {
                lua.pop(2);
                lua.push_bool(false);
                return 1;
            }
        };
        lua.pop(1);

        lua.get_field(-1, c"end_col");
        let end_col = match lua.type_at(-1) {
            LUA_TNUMBER => Some(lua.to_number(-1) as i32),
            LUA_TNIL => None,
            _ => {
                lua.pop(2);
                lua.push_bool(false);
                return 1;
            }
        };
        lua.pop(2);

        items.push((lnum, col, end_lnum, end_col));
    }

    let mut ids = Vec::with_capacity(count);
    // SAFETY: `set_diag_location_extmarks` is called on the main editor thread with valid slices.
    let ok = unsafe {
        reovim_ui::api::extmark::set_diag_location_extmarks(bufnr, ns_id, &items, &mut ids)
    };
    if !ok {
        lua.push_bool(false);
        return 1;
    }
    for (idx, &id) in ids.iter().enumerate() {
        lua.raw_geti(3, (idx + 1) as i32);
        lua.push_integer(id as isize);
        lua.set_field(-2, c"_extmark_id");
        lua.pop(1);
    }
    lua.push_bool(true);
    1
}

extern "C-unwind" fn marks(lua: LuaStack) -> i32 {
    let base = lua.check_lstring(1);
    let current = lua.check_lstring(2);
    let count = lua.check_integer(3);
    if count < 0 {
        lua.raise_error("line count must not be negative");
    }
    let dos = lua.to_bool(4);
    let bom = lua.to_bool(5);
    let Ok(mut result) = compute_git_marks(base, current, count as usize, dos, bom) else {
        lua.push_bool(false);
        return 1;
    };
    lua.push_cclosure(push_marks, 0);
    // The protected call keeps Lua allocation errors from jumping over the
    // Rust-owned result. The callback only borrows it during this call.
    lua.push_lightuserdata(ptr::from_mut(&mut result).cast());
    let code = lua.pcall(1, 1, 0);
    drop(result);
    if code != 0 {
        return lua.rethrow_error();
    }
    1
}

extern "C-unwind" fn push_marks(lua: LuaStack) -> i32 {
    // SAFETY: Only `marks` calls this closure, passing a live `GitMarks` pointer
    // that outlives the protected call and is borrowed only here.
    let result = unsafe { &*lua.to_userdata(1).cast::<GitMarks>() };
    lua.create_table(0, 2);
    lua.create_table(result.marks.len() as i32, 0);
    for (i, &(row, text, highlight)) in result.marks.iter().enumerate() {
        lua.create_table(3, 0);
        lua.push_integer(row as isize);
        lua.raw_seti(-2, 1);
        lua.push_bytes(text.as_bytes());
        lua.raw_seti(-2, 2);
        lua.push_bytes(highlight.as_bytes());
        lua.raw_seti(-2, 3);
        lua.raw_seti(-2, i as i32 + 1);
    }
    lua.set_field(-2, c"marks");
    lua.create_table(result.hunks.len() as i32, 0);
    for (i, hunk) in result.hunks.iter().enumerate() {
        lua.create_table(4, 0);
        for (j, &coordinate) in hunk.iter().enumerate() {
            lua.push_integer(coordinate as isize);
            lua.raw_seti(-2, j as i32 + 1);
        }
        lua.raw_seti(-2, i as i32 + 1);
    }
    lua.set_field(-2, c"hunks");
    1
}

fn push_opt_bytes_field(lua: LuaStack, key: &std::ffi::CStr, bytes: Option<&[u8]>) {
    if let Some(bytes) = bytes {
        lua.set_bytes_field(key, bytes);
    }
}

extern "C-unwind" fn status(lua: LuaStack) -> i32 {
    let parsed = parse_status(lua.check_lstring(1));
    lua.create_table(0, 3);
    push_opt_bytes_field(lua, c"branch", parsed.branch);
    push_opt_bytes_field(lua, c"oid", parsed.oid);
    push_opt_bytes_field(lua, c"xy", parsed.xy);
    1
}

extern "C-unwind" fn blame(lua: LuaStack) -> i32 {
    let parsed = parse_blame(lua.check_lstring(1));
    lua.create_table(0, 5);
    push_opt_bytes_field(lua, c"hash", Some(parsed.hash));
    push_opt_bytes_field(lua, c"author", parsed.author);
    push_opt_bytes_field(lua, c"summary", parsed.summary);
    if let Some(timestamp) = parsed.timestamp {
        lua.push_number(timestamp as f64);
        lua.set_field(-2, c"timestamp");
    }
    lua.set_bool_field(c"uncommitted", parsed.uncommitted());
    1
}

fn os_path(bytes: &[u8]) -> Option<&std::ffi::OsStr> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Some(std::ffi::OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes).ok().map(std::ffi::OsStr::new)
    }
}

extern "C-unwind" fn stamp(lua: LuaStack) -> i32 {
    let root = os_path(lua.check_lstring(1));
    let override_file = if lua.type_at(2) > 0 {
        let Some(file) = os_path(lua.check_lstring(2)) else {
            lua.push_nil();
            return 1;
        };
        Some(file)
    } else {
        None
    };
    let Some(mut result) = root.and_then(|root| index_stamp(root.as_ref(), override_file)) else {
        lua.push_nil();
        return 1;
    };
    lua.push_cclosure(push_stamp, 0);
    lua.push_lightuserdata(ptr::from_mut(&mut result).cast());
    let code = lua.pcall(1, 1, 0);
    drop(result);
    if code != 0 {
        return lua.rethrow_error();
    }
    1
}

extern "C-unwind" fn push_stamp(lua: LuaStack) -> i32 {
    // SAFETY: Only `stamp` calls this closure, passing a live `Vec<u8>` pointer.
    // Lua copies the byte slice before the protected call returns.
    let stamp = unsafe { &*lua.to_userdata(1).cast::<Vec<u8>>() };
    lua.push_bytes(stamp);
    1
}
