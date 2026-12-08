//! Lua process arguments, stream inheritance, and child exit notifications.

use super::{
    CallbackSlot, HandleKind, LuvStack, RawHandle, SafeMethod, context, handle, signal, stream,
};
use crate::{
    ffi::luajit as lua,
    lua::converter::State,
    runtime_rs::uv::{luv_handle, luv_process as uv},
};
use core::{ffi::c_char, ptr};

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

fn sparse_len(s: LuvStack, table: i32) -> usize {
    let mut max = 0;
    s.push_nil();
    while s.next(table) {
        let index = s.to_number(-2) as i32;
        if s.type_at(-2) != NUMBER || index < 1 {
            s.set_top(-3);
            return s.obj_len(table);
        }
        max = max.max(index);
        s.set_top(-2);
    }
    max as usize
}

unsafe fn stdio(l: *mut State, source: i32, opts: &mut uv::SpawnOptions) {
    // SAFETY: aligned Lua userdata owns the descriptor array through spawn. Each entry is filled
    // by the native backend using the concrete stream pointer returned by the membership check.
    unsafe {
        let count = sparse_len(LuvStack::from_raw(l), source);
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
                USERDATA => uv::Stdio::from_stream(i, stream::check(LuvStack::from_raw(l), -1)),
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

fn spawn(s: LuvStack) -> i32 {
    s.check_type(2, TABLE);
    if s.get_top() < 3 {
        s.set_top(3);
    }
    let has_cb = s.type_at(3) != NIL;
    // SAFETY: options use Lua-owned POD storage. The handle has its metatable, callback and
    // registry root before uv_spawn; synchronous failure retains them until libuv's close callback.
    unsafe {
        let ctx = context(s.raw());
        let file = lua::luaL_checklstring(s.raw(), 1, ptr::null_mut()).cast();
        let opts = options(s.raw(), file);
        if has_cb {
            s.check_callable(3);
        }
        let process = handle::alloc(s.raw(), KIND);
        uv::prepare(process);
        let data = handle::setup(s.raw(), ctx, process, KIND);
        if has_cb {
            handle::set_callback(s.raw(), data, CallbackSlot::Event, 3);
        }
        let status = uv::spawn((*ctx).loop_, process, &opts);
        if status < 0 {
            luv_handle::close(process, spawn_failed);
            return s.push_error(status);
        }
        s.push_integer(uv::pid(process) as isize);
    }
    2
}

pub(super) fn parse_signal(s: LuvStack, index: i32) -> i32 {
    if s.is_number(index) {
        s.to_number(index) as i32
    } else if s.is_string(index) {
        signal::signal_number_bytes(s.bytes_at(index)).unwrap_or(0)
    } else {
        15
    }
}

fn kill_process(s: LuvStack) -> i32 {
    let sig = parse_signal(s, 2);
    // SAFETY: `handle::check_kind` validates the live process handle.
    let status = unsafe { uv::kill_process(handle::check_kind(s, 1, KIND), sig) };
    s.push_result(status)
}

fn kill(s: LuvStack) -> i32 {
    let pid = s.check_integer(1) as i32;
    let sig = parse_signal(s, 2);
    s.push_result(uv::kill(pid, sig))
}

fn get_pid(s: LuvStack) -> i32 {
    // SAFETY: check_kind validates that the userdata contains a process handle.
    let pid = unsafe { uv::pid(handle::check_kind(s, 1, KIND)) };
    s.push_integer(pid as isize);
    1
}

fn disable_inheritance(_: LuvStack) -> i32 {
    uv::disable_stdio_inheritance();
    0
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"disable_stdio_inheritance", disable_inheritance),
    (c"spawn", spawn),
    (c"process_kill", kill_process),
    (c"process_get_pid", get_pid),
    (c"kill", kill),
];
pub(super) const METHODS: &[SafeMethod] = &[(c"kill", kill_process), (c"get_pid", get_pid)];

#[cfg(all(test, unix))]
mod tests;
