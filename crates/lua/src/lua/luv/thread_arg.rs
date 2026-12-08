//! Cross-thread Lua argument marshaling shared by `async_handle`, `work`, and `thread`.
//!
//! Mirrors C `luv`'s `luv_thread_arg_t` (`LUV_THREAD_MAXNUM_ARG = 9`) for `nil`,
//! `boolean`, `number`, `string`, `lightuserdata`, and full `userdata` (`uv_async`,
//! `uv_sem`, etc.) passed between Lua states across threads.

use core::ffi::c_void;
use core::ptr;

use super::{LuaRef, LuvStack, REGISTRY};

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
fn get_metatable_name(s: LuvStack, idx: i32) -> Option<Vec<u8>> {
    let lua = s.inner();
    if !lua.get_metatable(idx) {
        return None;
    }
    lua.get_field(-1, c"__name");
    let name = if lua.type_at(-1) == 4 {
        let bytes = lua.bytes_at(-1);
        let mut v = Vec::with_capacity(bytes.len() + 1);
        v.extend_from_slice(bytes);
        v.push(0);
        Some(v)
    } else {
        None
    };
    lua.pop(2);
    name
}

/// Capture up to `MAX_ARGS` (9) Lua stack indices `first..=last` into owned `ThreadArg`s.
///
/// On an unsupported type, returns `Err((lua_type, pos_1based))` (matching C `luv`'s
/// `luv_thread_arg_set` / `luv_thread_arg_error`) and releases any temporary parent refs.
///
/// # Safety
/// `l` must be a valid Lua state.
#[inline(never)]
pub(super) fn capture_args(
    s: LuvStack,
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
    for offset in 0..count {
        let idx = first + offset as i32;
        let ty = s.type_at(idx);
        match ty {
            0 | -1 => args.push(ThreadArg::Nil),
            1 => args.push(ThreadArg::Bool(s.to_bool(idx))),
            3 => args.push(ThreadArg::Number(s.to_number(idx))),
            4 => args.push(ThreadArg::Bytes(s.bytes_at(idx).to_vec())),
            7 => {
                let ptr = s.inner().to_userdata(idx);
                let size = s.obj_len(idx);
                if size == 0 || ptr.is_null() {
                    args.push(ThreadArg::LightUserdata(ptr));
                } else {
                    // SAFETY: `s.inner().to_userdata(idx)` is a live full userdata of `size` bytes.
                    let bytes =
                        unsafe { core::slice::from_raw_parts(ptr.cast::<u8>(), size) }.to_vec();
                    let metaname = get_metatable_name(s, idx);
                    if root_userdata {
                        s.push_value(idx);
                        parent_refs.push(s.ref_registry());
                    }
                    args.push(ThreadArg::Userdata { bytes, metaname });
                }
            }
            _ => {
                release_parent_refs(s, &parent_refs);
                return Err((ty, (offset + 1) as i32));
            }
        }
    }
    Ok(CapturedArgs { args, parent_refs })
}

/// Raise C `luv`'s exact `Error: thread arg not support type '<type>' at <pos>` Lua error.
pub(super) fn raise_arg_error(s: LuvStack, lua_type: i32, pos: i32) -> ! {
    let tname = super::lua_type_name(lua_type);
    s.raise_error(&format!(
        "Error: thread arg not support type '{tname}' at {pos}"
    ))
}

/// Push captured `ThreadArg`s onto `s`, returning `(count_pushed, cloned_userdata_refs)`.
///
/// Callers MUST pass `cloned_userdata_refs` to [`clear_pushed_userdata`] on the same `s`
/// before the VM closes so cloned userdata objects do not invoke custom `__gc` finalizers.
#[inline(never)]
pub(super) fn push_args(s: LuvStack, args: &[ThreadArg]) -> (i32, Vec<LuaRef>) {
    let mut ud_refs = Vec::new();
    let lua = s.inner();
    if !args.is_empty() {
        let _ = lua.check_stack((args.len() + 2) as i32);
    }
    for arg in args {
        match arg {
            ThreadArg::Nil => s.push_nil(),
            ThreadArg::Bool(b) => s.push_bool(*b),
            ThreadArg::Number(n) => s.push_number(*n),
            ThreadArg::Bytes(b) => s.push_bytes(b),
            ThreadArg::LightUserdata(p) => lua.push_lightuserdata(*p),
            ThreadArg::Userdata { bytes, metaname } => {
                let ud = lua.new_userdata(bytes.len());
                // SAFETY: `ud` was just allocated by `new_userdata` with `bytes.len()` writable bytes.
                unsafe {
                    ptr::copy_nonoverlapping(bytes.as_ptr(), ud.cast::<u8>(), bytes.len());
                }
                if let Some(name) = metaname
                    && let Ok(cname) = core::ffi::CStr::from_bytes_until_nul(name)
                {
                    s.get_registry_field(cname);
                    if s.type_at(-1) == 5 {
                        s.set_metatable(-2);
                    } else {
                        s.pop(1);
                    }
                }
                s.push_value(-1);
                ud_refs.push(s.ref_registry());
            }
        }
    }
    (args.len() as i32, ud_refs)
}

/// Strip metatables from cloned userdata pushed into a child/target VM and release their refs.
///
/// Matches C `luv`'s `luv_thread_arg_clear` (`side != set`): prevents double-free / `__gc`
/// on handles owned by the sender VM.
#[inline(never)]
pub(super) fn clear_pushed_userdata(s: LuvStack, refs: &[LuaRef]) {
    let lua = s.inner();
    for &r in refs {
        lua.raw_geti(REGISTRY, r);
        if lua.type_at(-1) == 7 {
            lua.push_nil();
            lua.set_metatable(-2);
        }
        lua.pop(1);
        lua.unref_registry(REGISTRY, r);
    }
}

/// Release parent-side registry refs captured in [`CapturedArgs::parent_refs`].
#[inline(never)]
pub(super) fn release_parent_refs(s: LuvStack, refs: &[LuaRef]) {
    let lua = s.inner();
    for &r in refs {
        lua.unref_registry(REGISTRY, r);
    }
}
