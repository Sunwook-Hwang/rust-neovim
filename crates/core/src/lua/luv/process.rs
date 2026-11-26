//! Lua process arguments, stream inheritance, and child exit notifications.

use super::{
    CallbackSlot, HandleKind, RawHandle, check_callable, context, error, handle,
    register_functions, result, signal, stream,
};
use crate::{
    ffi::luajit as lua,
    lua::converter::State,
    runtime_rs::uv::{luv_handle, luv_process as uv},
};
use core::{
    ffi::{CStr, c_char},
    ptr,
};

const KIND: HandleKind = HandleKind::Process;
const NIL: i32 = 0;
const NUMBER: i32 = 3;
const STRING: i32 = 4;
const TABLE: i32 = 5;
const USERDATA: i32 = 7;

unsafe extern "C-unwind" fn exit_cb(h: RawHandle, status: i64, signal: i32) {
    // SAFETY: libuv calls this on the process loop with its still-rooted Lua userdata.
    unsafe {
        let data = handle::data(h);
        let l = (*(*data).ctx).state;
        lua::lua_pushinteger(l, status as isize);
        lua::lua_pushinteger(l, signal as isize);
        handle::call_callback(data, CallbackSlot::Event, 2);
    }
}

unsafe extern "C-unwind" fn spawn_failed(h: RawHandle) {
    // SAFETY: uv_close has finished with the preregistered process after a failed uv_spawn.
    unsafe {
        let data = handle::data(h);
        handle::unref_handle((*(*data).ctx).state, data);
    }
}

unsafe fn string_array(
    l: *mut State,
    source: i32,
    first: Option<*const c_char>,
) -> *const *const c_char {
    // SAFETY: Lua owns the terminated pointer array and an anchor table for converted values.
    // Both stay on the stack until spawn finishes, even if a later option getter collects garbage.
    unsafe {
        let count = if lua::lua_type(l, source) == TABLE {
            lua::lua_objlen(l, source)
        } else {
            0
        };
        let offset = usize::from(first.is_some());
        let slots = count + offset + 1;
        let Some(bytes) = slots.checked_mul(size_of::<*const c_char>()) else {
            let message = if first.is_some() {
                c"Problem allocating args"
            } else {
                c"Problem allocating env"
            };
            lua::luaL_error(l, message.as_ptr().cast());
            return ptr::null();
        };
        let strings = lua::lua_newuserdata(l, bytes).cast::<*const c_char>();
        if let Some(first) = first {
            strings.write(first);
        }
        lua::lua_createtable(l, count as i32, 0);
        for row in 0..count {
            lua::lua_rawgeti(l, source, (row + 1) as i32);
            if first.is_none() && lua::lua_isstring(l, -1) == 0 {
                lua::luaL_argerror(l, 2, c"env table entries must be strings".as_ptr().cast());
            }
            // A non-string args entry becomes NULL in luv, terminating argv at that entry.
            let bytes = lua::lua_tolstring(l, -1, ptr::null_mut());
            strings.add(row + offset).write(bytes.cast());
            lua::lua_rawseti(l, -2, (row + 1) as i32);
        }
        strings.add(slots - 1).write(ptr::null());
        strings
    }
}

unsafe fn sparse_len(l: *mut State, table: i32) -> usize {
    // SAFETY: table is a positive index for a real table; lua_next consumes the previous key.
    unsafe {
        let mut max = 0;
        lua::lua_pushnil(l);
        while lua::lua_next(l, table) != 0 {
            let index = lua::lua_tonumber(l, -2) as i32;
            if lua::lua_type(l, -2) != NUMBER || index < 1 {
                lua::lua_settop(l, -3);
                return lua::lua_objlen(l, table);
            }
            max = max.max(index);
            lua::lua_settop(l, -2);
        }
        max as usize
    }
}

unsafe fn stdio(l: *mut State, source: i32, opts: &mut uv::SpawnOptions) {
    // SAFETY: aligned Lua userdata owns the descriptor array through spawn. Each entry is filled
    // by the native backend using the concrete stream pointer returned by the membership check.
    unsafe {
        let count = sparse_len(l, source);
        let Some(bytes) = count.checked_mul(size_of::<uv::Stdio>()) else {
            lua::luaL_error(l, c"Problem allocating stdio".as_ptr().cast());
            return;
        };
        let entries = lua::lua_newuserdata(l, bytes).cast::<uv::Stdio>();
        lua::lua_createtable(l, 0, 0);
        for i in 0..count {
            lua::lua_rawgeti(l, source, (i + 1) as i32);
            let desc = match lua::lua_type(l, -1) {
                NIL => uv::Stdio::ignored(),
                NUMBER => uv::Stdio::inherited_fd(lua::lua_tointeger(l, -1) as i32),
                USERDATA => uv::Stdio::from_stream(i, stream::check(l, -1)),
                _ => {
                    lua::luaL_argerror(
                        l,
                        2,
                        c"stdio table entries must be nil, uv_stream_t, or integer"
                            .as_ptr()
                            .cast(),
                    );
                    return;
                }
            };
            entries.add(i).write(desc);
            lua::lua_rawseti(l, -2, (i + 1) as i32);
        }
        opts.stdio_count = count as i32;
        opts.stdio = entries;
    }
}

unsafe fn options(l: *mut State, file: *const c_char) -> uv::SpawnOptions {
    // SAFETY: option field reads follow luv's order. Temporary arrays, converted strings,
    // inherited streams and the working directory all stay on the Lua stack until uv_spawn returns.
    unsafe {
        let mut opts = uv::SpawnOptions::for_lua(file, exit_cb);
        lua::lua_getfield(l, 2, c"args".as_ptr().cast());
        if !matches!(lua::lua_type(l, -1), NIL | TABLE) {
            lua::luaL_argerror(l, 3, c"args option must be table".as_ptr().cast());
        }
        opts.args = string_array(l, lua::lua_gettop(l), Some(file));

        lua::lua_getfield(l, 2, c"stdio".as_ptr().cast());
        match lua::lua_type(l, -1) {
            NIL => (),
            TABLE => stdio(l, lua::lua_gettop(l), &mut opts),
            _ => {
                lua::luaL_argerror(l, 2, c"stdio option must be table".as_ptr().cast());
            }
        }
        lua::lua_getfield(l, 2, c"env".as_ptr().cast());
        match lua::lua_type(l, -1) {
            NIL => (),
            TABLE => opts.env = string_array(l, lua::lua_gettop(l), None),
            _ => {
                lua::luaL_argerror(l, 2, c"env option must be table".as_ptr().cast());
            }
        }
        lua::lua_getfield(l, 2, c"cwd".as_ptr().cast());
        match lua::lua_type(l, -1) {
            NIL => (),
            STRING => opts.cwd = lua::lua_tolstring(l, -1, ptr::null_mut()).cast(),
            _ => {
                lua::luaL_argerror(l, 2, c"cwd option must be string".as_ptr().cast());
            }
        }

        for (key, flag, message) in [
            (c"uid", 1, c"uid option must be number"),
            (c"gid", 2, c"gid option must be number"),
        ] {
            lua::lua_getfield(l, 2, key.as_ptr().cast());
            match lua::lua_type(l, -1) {
                NIL => (),
                NUMBER => {
                    let id = lua::lua_tointeger(l, -1) as _;
                    if flag == 1 {
                        opts.uid = id;
                    } else {
                        opts.gid = id;
                    }
                    opts.flags |= flag;
                }
                _ => {
                    lua::luaL_argerror(l, 2, message.as_ptr().cast());
                }
            }
            lua::lua_settop(l, -2);
        }
        for (key, flag) in [
            (c"verbatim", 4),
            (c"detached", 8),
            (c"hide", 16),
            (c"hide_console", 32),
            (c"hide_gui", 64),
        ] {
            lua::lua_getfield(l, 2, key.as_ptr().cast());
            if lua::lua_toboolean(l, -1) != 0 {
                opts.flags |= flag;
            }
            lua::lua_settop(l, -2);
        }
        opts
    }
}

unsafe extern "C-unwind" fn spawn(l: *mut State) -> i32 {
    // SAFETY: options use Lua-owned POD storage. The handle has its metatable, callback and
    // registry root before uv_spawn; synchronous failure retains them until libuv's close callback.
    unsafe {
        let ctx = context(l);
        let file = lua::luaL_checklstring(l, 1, ptr::null_mut()).cast();
        lua::luaL_checktype(l, 2, TABLE);
        if lua::lua_gettop(l) < 3 {
            lua::lua_settop(l, 3);
        }
        let opts = options(l, file);
        let has_cb = lua::lua_type(l, 3) != NIL;
        if has_cb {
            check_callable(l, 3);
        }
        let process = handle::alloc(l, KIND);
        uv::prepare(process);
        let data = handle::setup(l, ctx, process, KIND);
        if has_cb {
            handle::set_callback(l, data, CallbackSlot::Event, 3);
        }
        let status = uv::spawn((*ctx).loop_, process, &opts);
        if status < 0 {
            luv_handle::close(process, spawn_failed);
            return error(l, status);
        }
        lua::lua_pushinteger(l, uv::pid(process) as isize);
        2
    }
}

pub(super) unsafe fn parse_signal(l: *mut State, index: i32) -> i32 {
    // SAFETY: lua_isnumber accepts numeric strings, and Lua owns the terminated string.
    unsafe {
        if lua::lua_isnumber(l, index) != 0 {
            lua::lua_tonumber(l, index) as i32
        } else if lua::lua_isstring(l, index) != 0 {
            let name = CStr::from_ptr(lua::lua_tolstring(l, index, ptr::null_mut()).cast());
            let number = signal::signal_number(name).unwrap_or(0);
            if cfg!(reovim_libuv_1_53) && number == 0 {
                return lua::luaL_argerror(l, index, c"Invalid Signal name".as_ptr().cast());
            }
            number
        } else {
            15
        }
    }
}

unsafe extern "C-unwind" fn kill_process(l: *mut State) -> i32 {
    // SAFETY: both the process handle and signal are decoded on the caller's stack.
    unsafe {
        result(
            l,
            uv::kill_process(handle::check_kind(l, 1, KIND), parse_signal(l, 2)),
        )
    }
}

unsafe extern "C-unwind" fn kill(l: *mut State) -> i32 {
    // SAFETY: the pid and signal are scalar libuv inputs.
    unsafe {
        result(
            l,
            uv::kill(lua::luaL_checkinteger(l, 1) as i32, parse_signal(l, 2)),
        )
    }
}

unsafe extern "C-unwind" fn get_pid(l: *mut State) -> i32 {
    // SAFETY: check_kind validates that the userdata contains a process handle.
    unsafe { lua::lua_pushinteger(l, uv::pid(handle::check_kind(l, 1, KIND)) as isize) };
    1
}

unsafe extern "C-unwind" fn disable_inheritance(_: *mut State) -> i32 {
    uv::disable_stdio_inheritance();
    0
}

pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: the caller has pushed the module table and initialized its handle membership table.
    unsafe {
        register_functions(
            l,
            &[
                (c"disable_stdio_inheritance", disable_inheritance),
                (c"spawn", spawn),
                (c"process_kill", kill_process),
                (c"process_get_pid", get_pid),
                (c"kill", kill),
            ],
        );
        handle::register_metatable(l, KIND, &[(c"kill", kill_process), (c"get_pid", get_pid)]);
    }
}

#[cfg(all(test, unix))]
mod tests;
