//! Lua bindings to the existing native Git diff worker.
use super::converter::State;
use crate::ffi::luajit::{
    lua_createtable, lua_error, lua_getfield, lua_objlen, lua_pcall, lua_pushboolean,
    lua_pushcclosure, lua_pushinteger, lua_pushlightuserdata, lua_pushlstring, lua_pushnil,
    lua_rawgeti, lua_rawseti, lua_setfield, lua_settop, lua_toboolean, lua_tonumber,
    lua_touserdata, lua_type, luaL_checkinteger, luaL_checklstring, luaL_error,
};
use reovim_ui::primitives::git::{
    GitMarks, compute_git_marks, index_stamp, parse_blame, parse_status,
};
use std::{ptr, slice};

/// Install the Lua-only primitive entries on the vim table at the top of the stack.
pub(super) unsafe fn register(state: *mut State) {
    // SAFETY: The caller supplies a live Lua state with the vim table on top.
    // All pushes below are balanced before returning.
    unsafe {
        lua_getfield(state, -1, c"rvim".as_ptr().cast());
        const LUA_TTABLE: i32 = 5;
        if lua_type(state, -1) != LUA_TTABLE {
            lua_settop(state, -2);
            lua_createtable(state, 0, 4);
            crate::ffi::luajit::lua_pushvalue(state, -1);
            lua_setfield(state, -3, c"rvim".as_ptr().cast());
        }
        lua_createtable(state, 0, 4);
        lua_pushcclosure(state, marks, 0);
        lua_setfield(state, -2, c"marks".as_ptr().cast());
        lua_pushcclosure(state, status, 0);
        lua_setfield(state, -2, c"parse_status".as_ptr().cast());
        lua_pushcclosure(state, blame, 0);
        lua_setfield(state, -2, c"parse_blame".as_ptr().cast());
        lua_pushcclosure(state, stamp, 0);
        lua_setfield(state, -2, c"index_stamp".as_ptr().cast());
        lua_setfield(state, -2, c"git".as_ptr().cast());
        lua_pushcclosure(state, set_diag_extmarks, 0);
        lua_setfield(state, -2, c"set_diag_extmarks".as_ptr().cast());
        lua_settop(state, -2);
    }
}

unsafe extern "C-unwind" fn set_diag_extmarks(state: *mut State) -> i32 {
    const LUA_TNIL: i32 = 0;
    const LUA_TNUMBER: i32 = 3;
    const LUA_TTABLE: i32 = 5;
    // SAFETY: Lua supplies a live call frame with `(bufnr, ns_id, diagnostics)`.
    // Every pushed stack slot is balanced before returning.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 3) != LUA_TTABLE
        {
            lua_pushboolean(state, 0);
            return 1;
        }
        let bufnr = luaL_checkinteger(state, 1) as i32;
        let ns_id = luaL_checkinteger(state, 2) as i64;
        let count = lua_objlen(state, 3);
        let mut items = Vec::with_capacity(count);
        for i in 1..=count {
            lua_rawgeti(state, 3, i as i32);
            if lua_type(state, -1) != LUA_TTABLE {
                lua_settop(state, -2);
                lua_pushboolean(state, 0);
                return 1;
            }
            lua_getfield(state, -1, c"lnum".as_ptr().cast());
            if lua_type(state, -1) != LUA_TNUMBER {
                lua_settop(state, -3);
                lua_pushboolean(state, 0);
                return 1;
            }
            let lnum = lua_tonumber(state, -1) as i32;
            lua_settop(state, -2);

            lua_getfield(state, -1, c"col".as_ptr().cast());
            let col = match lua_type(state, -1) {
                LUA_TNUMBER => lua_tonumber(state, -1) as i32,
                LUA_TNIL => 0,
                _ => {
                    lua_settop(state, -3);
                    lua_pushboolean(state, 0);
                    return 1;
                }
            };
            lua_settop(state, -2);

            lua_getfield(state, -1, c"end_lnum".as_ptr().cast());
            let end_lnum = match lua_type(state, -1) {
                LUA_TNUMBER => Some(lua_tonumber(state, -1) as i32),
                LUA_TNIL => None,
                _ => {
                    lua_settop(state, -3);
                    lua_pushboolean(state, 0);
                    return 1;
                }
            };
            lua_settop(state, -2);

            lua_getfield(state, -1, c"end_col".as_ptr().cast());
            let end_col = match lua_type(state, -1) {
                LUA_TNUMBER => Some(lua_tonumber(state, -1) as i32),
                LUA_TNIL => None,
                _ => {
                    lua_settop(state, -3);
                    lua_pushboolean(state, 0);
                    return 1;
                }
            };
            lua_settop(state, -3);

            items.push((lnum, col, end_lnum, end_col));
        }

        let mut ids = Vec::with_capacity(count);
        if !reovim_ui::api::extmark::set_diag_location_extmarks(bufnr, ns_id, &items, &mut ids) {
            lua_pushboolean(state, 0);
            return 1;
        }
        for (idx, &id) in ids.iter().enumerate() {
            lua_rawgeti(state, 3, (idx + 1) as i32);
            lua_pushinteger(state, id as isize);
            lua_setfield(state, -2, c"_extmark_id".as_ptr().cast());
            lua_settop(state, -2);
        }
        lua_pushboolean(state, 1);
        1
    }
}

unsafe extern "C-unwind" fn marks(state: *mut State) -> i32 {
    // SAFETY: Lua supplies a live call frame. Checked strings stay rooted as
    // arguments while Rust borrows their bytes. The output is pushed under pcall.
    unsafe {
        let mut base_len = 0;
        let mut current_len = 0;
        let base = luaL_checklstring(state, 1, &mut base_len);
        let current = luaL_checklstring(state, 2, &mut current_len);
        let count = luaL_checkinteger(state, 3);
        if count < 0 {
            return luaL_error(state, c"line count must not be negative".as_ptr().cast());
        }
        let dos = lua_toboolean(state, 4) != 0;
        let bom = lua_toboolean(state, 5) != 0;
        lua_pushcclosure(state, push_marks, 0);
        let Ok(mut result) = compute_git_marks(
            slice::from_raw_parts(base, base_len),
            slice::from_raw_parts(current, current_len),
            count as usize,
            dos,
            bom,
        ) else {
            lua_pushboolean(state, 0);
            return 1;
        };
        // The protected call keeps Lua allocation errors from jumping over the
        // Rust-owned result. The callback only borrows it during this call.
        lua_pushlightuserdata(state, ptr::from_mut(&mut result).cast());
        let code = lua_pcall(state, 1, 1, 0);
        drop(result);
        if code != 0 {
            return lua_error(state);
        }
    }
    1
}

unsafe extern "C-unwind" fn push_marks(state: *mut State) -> i32 {
    // SAFETY: Only marks calls this closure, passing a live GitMarks pointer.
    // It outlives the protected call and is borrowed only here.
    unsafe {
        let result = &*lua_touserdata(state, 1).cast::<GitMarks>();
        lua_createtable(state, 0, 2);
        lua_createtable(state, result.marks.len() as i32, 0);
        for (i, &(row, text, highlight)) in result.marks.iter().enumerate() {
            lua_createtable(state, 3, 0);
            lua_pushinteger(state, row as isize);
            lua_rawseti(state, -2, 1);
            lua_pushlstring(state, text.as_ptr(), text.len());
            lua_rawseti(state, -2, 2);
            lua_pushlstring(state, highlight.as_ptr(), highlight.len());
            lua_rawseti(state, -2, 3);
            lua_rawseti(state, -2, i as i32 + 1);
        }
        lua_setfield(state, -2, c"marks".as_ptr().cast());
        lua_createtable(state, result.hunks.len() as i32, 0);
        for (i, hunk) in result.hunks.iter().enumerate() {
            lua_createtable(state, 4, 0);
            for (j, &coordinate) in hunk.iter().enumerate() {
                lua_pushinteger(state, coordinate as isize);
                lua_rawseti(state, -2, j as i32 + 1);
            }
            lua_rawseti(state, -2, i as i32 + 1);
        }
        lua_setfield(state, -2, c"hunks".as_ptr().cast());
    }
    1
}

unsafe fn field(state: *mut State, key: &std::ffi::CStr, bytes: Option<&[u8]>) {
    if let Some(bytes) = bytes {
        // SAFETY: The caller provides a live state with the result table on
        // top. Lua copies the readable byte slice during lua_pushlstring.
        unsafe {
            lua_pushlstring(state, bytes.as_ptr(), bytes.len());
            lua_setfield(state, -2, key.as_ptr().cast());
        }
    }
}

unsafe extern "C-unwind" fn status(state: *mut State) -> i32 {
    // SAFETY: Lua supplies a live call frame. The argument remains rooted
    // while parsing and pushing fields from its checked string slice.
    unsafe {
        let mut len = 0;
        let bytes = luaL_checklstring(state, 1, &mut len);
        let parsed = parse_status(slice::from_raw_parts(bytes, len));
        lua_createtable(state, 0, 3);
        field(state, c"branch", parsed.branch);
        field(state, c"oid", parsed.oid);
        field(state, c"xy", parsed.xy);
    }
    1
}

unsafe extern "C-unwind" fn blame(state: *mut State) -> i32 {
    // SAFETY: Lua supplies a live call frame. The argument remains rooted
    // while parsing and pushing fields from its checked string slice.
    unsafe {
        let mut len = 0;
        let bytes = luaL_checklstring(state, 1, &mut len);
        let parsed = parse_blame(slice::from_raw_parts(bytes, len));
        lua_createtable(state, 0, 5);
        field(state, c"hash", Some(parsed.hash));
        field(state, c"author", parsed.author);
        field(state, c"summary", parsed.summary);
        if let Some(timestamp) = parsed.timestamp {
            crate::ffi::luajit::lua_pushnumber(state, timestamp as f64);
            lua_setfield(state, -2, c"timestamp".as_ptr().cast());
        }
        lua_pushboolean(state, i32::from(parsed.uncommitted()));
        lua_setfield(state, -2, c"uncommitted".as_ptr().cast());
    }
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

unsafe extern "C-unwind" fn stamp(state: *mut State) -> i32 {
    // SAFETY: Lua supplies a live call frame and roots both checked strings
    // while Rust borrows the paths. The output is pushed under pcall.
    unsafe {
        let mut len = 0;
        let root = luaL_checklstring(state, 1, &mut len);
        let root = os_path(slice::from_raw_parts(root, len));
        let override_file = if lua_type(state, 2) > 0 {
            let file = luaL_checklstring(state, 2, &mut len);
            let Some(file) = os_path(slice::from_raw_parts(file, len)) else {
                lua_pushnil(state);
                return 1;
            };
            Some(file)
        } else {
            None
        };
        lua_pushcclosure(state, push_stamp, 0);
        let Some(mut result) = root.and_then(|root| index_stamp(root.as_ref(), override_file))
        else {
            lua_pushnil(state);
            return 1;
        };
        lua_pushlightuserdata(state, ptr::from_mut(&mut result).cast());
        let code = lua_pcall(state, 1, 1, 0);
        drop(result);
        if code != 0 {
            return lua_error(state);
        }
    }
    1
}

unsafe extern "C-unwind" fn push_stamp(state: *mut State) -> i32 {
    // SAFETY: Only stamp calls this closure, passing a live Vec<u8> pointer.
    // Lua copies the byte slice before the protected call returns.
    unsafe {
        let stamp = &*lua_touserdata(state, 1).cast::<Vec<u8>>();
        lua_pushlstring(state, stamp.as_ptr(), stamp.len());
    }
    1
}
