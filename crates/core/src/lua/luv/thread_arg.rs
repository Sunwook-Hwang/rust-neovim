//! Cross-thread Lua argument marshaling shared by `async_handle`, `work`, and `thread`.
//!
//! Mirrors C `luv`'s `luv_thread_arg_t` (`LUV_THREAD_MAXNUM_ARG = 9`) for `nil`,
//! `boolean`, `number`, `string`, `lightuserdata`, and full `userdata` (`uv_async`,
//! `uv_sem`, etc.) passed between Lua states across threads.

use core::ffi::c_void;
use core::ptr;

use crate::ffi::luajit;
use crate::lua::converter::State;

use super::{LuaRef, REGISTRY};

/// Maximum number of arguments marshaled per call, matching C `luv`'s `LUV_THREAD_MAXNUM_ARG`.
pub(super) const MAX_ARGS: usize = 9;

/// Owned, `Send`-safe snapshot of a Lua value passed across threads.
pub(super) enum ThreadArg {
    Nil,
    Bool(bool),
    Number(f64),
    Bytes(Vec<u8>),
    LightUserdata(*mut c_void),
    /// Full userdata byte copy + optional registry metatable name (`__name`).
    Userdata {
        bytes: Vec<u8>,
        metaname: Option<Vec<u8>>,
    },
}

// SAFETY: `LightUserdata` and `Userdata` carry opaque handles whose cross-thread lifetime
// is anchored by the parent VM's registry until the child/callback completes.
unsafe impl Send for ThreadArg {}

/// Captured arguments plus any parent-side registry refs rooting full userdata values.
pub(super) struct CapturedArgs {
    pub(super) args: Vec<ThreadArg>,
    pub(super) parent_refs: Vec<LuaRef>,
}

/// Read the `__name` field from the metatable of the value at `idx`, if present.
///
/// # Safety
/// `l` must be a valid Lua state.
unsafe fn get_metatable_name(l: *mut State, idx: i32) -> Option<Vec<u8>> {
    // SAFETY: Caller guarantees `l` is valid; pushes at most 2 slots and pops both.
    unsafe {
        if luajit::lua_getmetatable(l, idx) == 0 {
            return None;
        }
        luajit::lua_getfield(l, -1, c"__name".as_ptr().cast());
        let name = if luajit::lua_type(l, -1) == 4 {
            let mut len = 0usize;
            let ptr = luajit::lua_tolstring(l, -1, &mut len);
            if ptr.is_null() {
                None
            } else {
                let mut v = Vec::with_capacity(len + 1);
                v.extend_from_slice(core::slice::from_raw_parts(ptr, len));
                v.push(0);
                Some(v)
            }
        } else {
            None
        };
        luajit::lua_settop(l, -3);
        name
    }
}

/// Capture up to `MAX_ARGS` (9) Lua stack indices `first..=last` into owned `ThreadArg`s.
///
/// On an unsupported type, returns `Err((lua_type, pos_1based))` (matching C `luv`'s
/// `luv_thread_arg_set` / `luv_thread_arg_error`) and releases any temporary parent refs.
///
/// # Safety
/// `l` must be a valid Lua state.
#[inline(never)]
pub(super) unsafe fn capture_args(
    l: *mut State,
    first: i32,
    last: i32,
    root_userdata: bool,
) -> Result<CapturedArgs, (i32, i32)> {
    if last < first {
        return Ok(CapturedArgs {
            args: Vec::new(),
            parent_refs: Vec::new(),
        });
    }
    let count = ((last - first + 1) as usize).min(MAX_ARGS);
    let mut args = Vec::with_capacity(count);
    let mut parent_refs = Vec::new();
    // SAFETY: `l` is a valid Lua state; every index in `first..first+count` is read via Lua C API.
    unsafe {
        for offset in 0..count {
            let idx = first + offset as i32;
            let ty = luajit::lua_type(l, idx);
            match ty {
                0 | -1 => args.push(ThreadArg::Nil),
                1 => args.push(ThreadArg::Bool(luajit::lua_toboolean(l, idx) != 0)),
                3 => args.push(ThreadArg::Number(luajit::lua_tonumber(l, idx))),
                4 => {
                    let mut len = 0usize;
                    let ptr = luajit::lua_tolstring(l, idx, &mut len);
                    let bytes = if ptr.is_null() {
                        Vec::new()
                    } else {
                        core::slice::from_raw_parts(ptr, len).to_vec()
                    };
                    args.push(ThreadArg::Bytes(bytes));
                }
                7 => {
                    let ptr = luajit::lua_touserdata(l, idx);
                    let size = luajit::lua_objlen(l, idx);
                    if size == 0 || ptr.is_null() {
                        args.push(ThreadArg::LightUserdata(ptr));
                    } else {
                        let bytes = core::slice::from_raw_parts(ptr.cast::<u8>(), size).to_vec();
                        let metaname = get_metatable_name(l, idx);
                        if root_userdata {
                            luajit::lua_pushvalue(l, idx);
                            parent_refs.push(luajit::luaL_ref(l, REGISTRY));
                        }
                        args.push(ThreadArg::Userdata { bytes, metaname });
                    }
                }
                _ => {
                    for r in parent_refs {
                        luajit::luaL_unref(l, REGISTRY, r);
                    }
                    return Err((ty, (offset + 1) as i32));
                }
            }
        }
    }
    Ok(CapturedArgs { args, parent_refs })
}

/// Raise C `luv`'s exact `Error: thread arg not support type '<type>' at <pos>` Lua error.
///
/// # Safety
/// `l` must be a valid Lua state.
pub(super) unsafe fn raise_arg_error(l: *mut State, lua_type: i32, pos: i32) -> i32 {
    // SAFETY: `l` is a valid Lua state; `lua_typename` returns a static NUL-terminated string.
    unsafe {
        let tname = luajit::lua_typename(l, lua_type);
        luajit::luaL_error(
            l,
            c"Error: thread arg not support type '%s' at %d"
                .as_ptr()
                .cast(),
            tname,
            pos,
        )
    }
}

/// Push captured `ThreadArg`s onto `l`, returning `(count_pushed, cloned_userdata_refs)`.
///
/// Callers MUST pass `cloned_userdata_refs` to [`clear_pushed_userdata`] on the same `l`
/// before `l` closes so cloned userdata objects do not invoke custom `__gc` finalizers.
///
/// # Safety
/// `l` must be a valid Lua state.
#[inline(never)]
pub(super) unsafe fn push_args(l: *mut State, args: &[ThreadArg]) -> (i32, Vec<LuaRef>) {
    let mut ud_refs = Vec::new();
    // SAFETY: `l` is a valid Lua state; `lua_checkstack` ensures space for `args.len() + 2`.
    unsafe {
        if !args.is_empty() {
            luajit::lua_checkstack(l, (args.len() + 2) as i32);
        }
        for arg in args {
            match arg {
                ThreadArg::Nil => luajit::lua_pushnil(l),
                ThreadArg::Bool(b) => luajit::lua_pushboolean(l, i32::from(*b)),
                ThreadArg::Number(n) => luajit::lua_pushnumber(l, *n),
                ThreadArg::Bytes(b) => luajit::lua_pushlstring(l, b.as_ptr(), b.len()),
                ThreadArg::LightUserdata(p) => luajit::lua_pushlightuserdata(l, *p),
                ThreadArg::Userdata { bytes, metaname } => {
                    let ud = luajit::lua_newuserdata(l, bytes.len());
                    ptr::copy_nonoverlapping(bytes.as_ptr(), ud.cast::<u8>(), bytes.len());
                    if let Some(name) = metaname {
                        luajit::lua_getfield(l, REGISTRY, name.as_ptr().cast());
                        if luajit::lua_type(l, -1) == 5 {
                            luajit::lua_setmetatable(l, -2);
                        } else {
                            luajit::lua_settop(l, -2);
                        }
                    }
                    luajit::lua_pushvalue(l, -1);
                    ud_refs.push(luajit::luaL_ref(l, REGISTRY));
                }
            }
        }
    }
    (args.len() as i32, ud_refs)
}

/// Strip metatables from cloned userdata pushed into a child/target VM and release their refs.
///
/// Matches C `luv`'s `luv_thread_arg_clear` (`side != set`): prevents double-free / `__gc`
/// on handles owned by the sender VM.
///
/// # Safety
/// `l` must be the same live Lua state passed to [`push_args`].
#[inline(never)]
pub(super) unsafe fn clear_pushed_userdata(l: *mut State, refs: &[LuaRef]) {
    // SAFETY: Each `r` is a valid registry ref for a cloned full userdata in `l`.
    unsafe {
        for &r in refs {
            luajit::lua_rawgeti(l, REGISTRY, r);
            if luajit::lua_type(l, -1) == 7 {
                luajit::lua_pushnil(l);
                luajit::lua_setmetatable(l, -2);
            }
            luajit::lua_settop(l, -2);
            luajit::luaL_unref(l, REGISTRY, r);
        }
    }
}

/// Release parent-side registry refs captured in [`CapturedArgs::parent_refs`].
///
/// # Safety
/// `l` must be the parent Lua state that created `refs`.
#[inline(never)]
pub(super) unsafe fn release_parent_refs(l: *mut State, refs: &[LuaRef]) {
    // SAFETY: Each `r` is a valid registry ref in `l`.
    unsafe {
        for &r in refs {
            luajit::luaL_unref(l, REGISTRY, r);
        }
    }
}
