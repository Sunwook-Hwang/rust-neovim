//! Lua invocation and reference ownership, without Rust destructors across Lua errors.
use super::*;
use crate::api::incoming::{
    reovim_api_direct_api_clear_error, reovim_api_direct_ns_initialized,
    reovim_api_indirect_reovim_lua_argument_conversion_error,
    reovim_api_indirect_reovim_lua_context, reovim_api_indirect_reovim_lua_invalid_channel,
    reovim_api_indirect_reovim_lua_runtime_error, reovim_api_indirect_reovim_lua_try_enter,
    reovim_api_indirect_reovim_lua_try_leave,
};
use crate::ffi::luajit::{
    lua_call, lua_close, lua_concat, lua_error, lua_getfield, lua_getinfo, lua_getstack,
    lua_gettable, lua_insert, lua_iscfunction, lua_isnumber, lua_isstring, lua_newuserdata,
    lua_pcall, lua_pushcclosure, lua_pushlightuserdata, lua_remove, lua_replace, lua_setfenv,
    lua_setfield, lua_setmetatable, lua_tocfunction, lua_tointeger, lua_touserdata,
    luaL_checkinteger, luaL_checklstring, luaL_checknumber, luaL_checktype, luaL_error,
    luaL_getmetafield, luaL_loadbuffer, luaL_newstate, luaL_openlibs, luaL_ref, luaL_unref,
    luaL_where,
};
use crate::filesystem::buffered::{entry_file_close, entry_file_open_stdin, entry_file_read};
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
const REGISTRY: i32 = -10000;
const GLOBALS: i32 = -10002;

#[cfg(all(feature = "steel", not(test)))]
use crate::script::lua_abi::{DEFERRED_LUA_ARG0, DEFERRED_LUA_ARGC, DEFERRED_LUA_ARGV};

/// Returns the global Lua state, lazily booting LuaJIT on first use if
/// Steel-mode startup deferred `nlua_init`.
unsafe fn ensure_global_lstate() -> *mut State {
    // SAFETY: Lua entry points run on the main thread, where `global_lstate` is
    // owned. When Steel startup deferred `nlua_init`, `DEFERRED_LUA_ARGV` holds
    // the process `argv` valid for the entire lifetime of `main`.
    unsafe {
        let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate)
            .cast::<*mut crate::lua::converter::State>();
        #[cfg(all(feature = "steel", not(test)))]
        if state.is_null() {
            let argv = DEFERRED_LUA_ARGV.load(Ordering::Acquire);
            let argc = DEFERRED_LUA_ARGC.load(Ordering::Acquire);
            let arg0 = DEFERRED_LUA_ARG0.load(Ordering::Acquire);
            reovim_lua_init(argv, argc, arg0, crate::host_tables::lua_runtime());
            return *(&raw mut crate::lua::converter::executor::retired::global_lstate)
                .cast::<*mut crate::lua::converter::State>();
        }
        state
    }
}
#[repr(C)]
pub struct RefState {
    nil: i32,
    empty_dict: i32,
    count: i32,
}
#[repr(C)]
pub struct Module {
    name: *const u8,
    data: *const u8,
    size: usize,
}
pub use crate::script::lua_abi::RuntimeHost;
/// `NLUA_TRACK_REFS` (AddressSanitizer builds only) is unset.
const TRACK_REFS: *mut bool = ptr::null_mut();
/// `EXITFREE` is unset.
const EXIT_FREE: bool = false;
macro_rules! runtime {
    ($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
        /// # Safety
        /// Native pointers, Lua state, host layouts and callbacks must remain valid.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty,)* host:*const RuntimeHost)->$ret{
            unsafe {let $h=&*host;$body}
        }
    };
}
unsafe fn get_error(state: *mut State, length: *mut usize) -> *const u8 {
    unsafe {
        if luaL_getmetafield(state, -1, c"__tostring".as_ptr().cast()) != 0 {
            if lua_type(state, -1) == 6 {
                // C calls `luaL_callmeta` unprotected here; an error inside `__tostring`
                // reaches LuaJIT's panic handler, which prints this line and exits 1.
                // Run it protected so the error never unwinds through Rust frames, then
                // end the process the same way.
                lua_pushvalue(state, -2);
                if lua_pcall(state, 1, 1, 0) != 0 {
                    retired::reovim_lua_panic_exit(lua_tolstring(state, -1, ptr::null_mut()));
                }
                lua_replace(state, -2);
            } else {
                pop(state, 1);
            }
        }
        lua_tolstring(state, -1, length)
    }
}
unsafe fn report(state: *mut State, message: *const u8) {
    unsafe {
        let mut length = 0;
        let text = get_error(state, &mut length);
        retired::reovim_lua_runtime_message(
            message,
            length,
            text,
            *(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>(),
        );
        pop(state, 1);
    }
}
pub use crate::script::lua_abi::dump_lua_hotpath_stats;
use crate::script::lua_abi::{ON_KEY_LUA_ROUNDTRIPS, PCALL_DEBUG_LOOKUPS};
static PCALL_HANDLER_STATE: std::sync::atomic::AtomicPtr<State> =
    std::sync::atomic::AtomicPtr::new(ptr::null_mut());
static PCALL_HANDLER_REF: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static ON_KEY_LOOKUP_STATE: std::sync::atomic::AtomicPtr<State> =
    std::sync::atomic::AtomicPtr::new(ptr::null_mut());
static ON_KEY_LOOKUP_REF: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Error-only `lua_pcall` message handler that resolves `_G.debug.traceback`
/// lazily so the success path avoids two hashed global table lookups per call.
///
/// # Safety
/// Invoked only by `lua_pcall` on error with the error object at stack index 1.
unsafe extern "C-unwind" fn pcall_traceback_handler(state: *mut State) -> i32 {
    PCALL_DEBUG_LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: `state` is the live Lua state from `lua_pcall`; stack index 1 holds the error.
    unsafe {
        lua_getfield(state, GLOBALS, c"debug".as_ptr().cast());
        if lua_type(state, -1) == TABLE {
            lua_getfield(state, -1, c"traceback".as_ptr().cast());
            if lua_type(state, -1) == 6 {
                lua_pushvalue(state, 1);
                lua_pushinteger(state, 2);
                lua_call(state, 2, 1);
                return 1;
            }
        }
        lua_pushvalue(state, 1);
        1
    }
}

#[inline]
unsafe fn push_cached_cfunc(
    state: *mut State,
    cached_state: &std::sync::atomic::AtomicPtr<State>,
    cached_ref: &std::sync::atomic::AtomicI32,
    func: unsafe extern "C-unwind" fn(*mut State) -> i32,
) {
    // SAFETY: `state` is a live Lua state; registry refs belong only to `cached_state`.
    unsafe {
        let owner = cached_state.load(Ordering::Acquire);
        if owner == state {
            let ref_id = cached_ref.load(Ordering::Relaxed);
            if ref_id > 0 {
                lua_rawgeti(state, REGISTRY, ref_id);
                return;
            }
        }
        lua_pushcclosure(state, func, 0);
        if owner.is_null() {
            lua_pushvalue(state, -1);
            let ref_id = luaL_ref(state, REGISTRY);
            if ref_id > 0 {
                cached_ref.store(ref_id, Ordering::Relaxed);
                cached_state.store(state, Ordering::Release);
            }
        }
    }
}

unsafe fn pcall(state: *mut State, nargs: i32, mut nresults: i32) -> i32 {
    // SAFETY: caller guarantees `state` is live with `1 + nargs` values on top of stack.
    unsafe {
        push_cached_cfunc(
            state,
            &PCALL_HANDLER_STATE,
            &PCALL_HANDLER_REF,
            pcall_traceback_handler,
        );
        lua_insert(state, -2 - nargs);
        let before = lua_gettop(state);
        let status = lua_pcall(state, nargs, nresults, -2 - nargs);
        if status != 0 {
            lua_remove(state, -2);
        } else {
            if nresults == -1 {
                nresults = lua_gettop(state) - (before - nargs - 1);
            }
            lua_remove(state, -1 - nresults);
        }
        status
    }
}
unsafe fn reference(state: *mut State, refs: *mut RefState, index: i32) -> i32 {
    unsafe {
        lua_pushvalue(state, index);
        let reference = luaL_ref(state, REGISTRY);
        if reference > 0 {
            (*refs).count = (*refs).count.wrapping_add(1);
            retired::reovim_lua_track_ref(refs, reference, true);
        }
        reference
    }
}
unsafe fn unreference(state: *mut State, refs: *mut RefState, reference: i32) {
    unsafe {
        if reference > 0 {
            (*refs).count = (*refs).count.wrapping_sub(1);
            retired::reovim_lua_track_ref(refs, reference, false);
            luaL_unref(state, REGISTRY, reference);
        }
    }
}
unsafe fn duplicate_error(text: *const u8) -> *mut u8 {
    unsafe {
        if text.is_null() {
            return ptr::null_mut();
        }
        let allocator = super::allocator_host();
        let length = crate::garray::string_len(text);
        let copy = allocation::reovim_xmalloc(length + 1, allocator).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, length + 1);
        copy
    }
}
unsafe fn fast_call(state: *mut State, nargs: i32, mut nresults: i32, flags: i32) -> i32 {
    unsafe {
        *(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() =
            (*(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>())
                .wrapping_add(1);
        let before = lua_gettop(state);
        let status = pcall(state, nargs, nresults);
        let result = if status != 0 {
            if status == crate::lua::converter::executor::retired::LUA_ERRMEM
                && flags & crate::lua::converter::executor::retired::LUVF_CALLBACK_NOEXIT == 0
            {
                retired::reovim_lua_out_of_memory();
            }
            let mut length = 0;
            let text = get_error(state, &mut length);
            retired::reovim_lua_queue_error(duplicate_error(text), 0, false);
            pop(state, 1);
            -status
        } else {
            if nresults == -1 {
                nresults = lua_gettop(state) - before + nargs + 1;
            }
            nresults
        };
        *(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() =
            (*(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>())
                .wrapping_sub(1);
        result
    }
}
unsafe fn thread_call(
    state: *mut State,
    nargs: i32,
    mut nresults: i32,
    flags: i32,
    callback: bool,
) -> i32 {
    unsafe {
        let before = lua_gettop(state);
        let status = lua_pcall(state, nargs, nresults, 0);
        if status != 0 {
            if status == crate::lua::converter::executor::retired::LUA_ERRMEM
                && flags & crate::lua::converter::executor::retired::LUVF_CALLBACK_NOEXIT == 0
            {
                retired::reovim_lua_thread_out_of_memory(state);
            }
            let text = lua_tolstring(state, -1, ptr::null_mut());
            retired::reovim_lua_queue_error(
                duplicate_error(text),
                if callback { 2 } else { 1 },
                true,
            );
            pop(state, 1);
            -status
        } else {
            if nresults == -1 {
                nresults = lua_gettop(state) - before + nargs + 1;
            }
            nresults
        }
    }
}
unsafe fn push_values(state: *mut State, args: *mut Value, count: i32, special: bool) {
    unsafe {
        for index in 0..count {
            let argument = args.add(index as usize);
            if (*argument).kind == 0 {
                lua_pushnil(state);
            } else {
                encode::reovim_lua_push_value(state, argument, i32::from(special), (&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>());
            }
        }
    }
}
/// Compiled-chunk cache for `luaeval()` and `v:lua` (see docs/optimization/t2-vlua-chunk-cache.md).
///
/// Registry reference of a plain table mapping chunk text to the function `luaL_loadbuffer`
/// produced for it, or 0 before the first use. Only the main Lua state uses it.
static CHUNK_CACHE: AtomicI32 = AtomicI32::new(0);
/// Number of entries in the `CHUNK_CACHE` table.
static CHUNK_CACHE_LEN: AtomicU32 = AtomicU32::new(0);
/// Entry bound: on overflow the whole table is replaced by an empty one.
pub(crate) const CHUNK_CACHE_MAX_ENTRIES: u32 = 256;
/// Longer chunks are compiled every time and never cached.
pub(crate) const CHUNK_CACHE_MAX_BYTES: usize = 1024;
/// `luaL_loadbuffer`, reusing a previous compile of the same `text` when `cache` is set.
///
/// Leaves the function (status 0) or the error message (nonzero status) on the stack, like
/// `luaL_loadbuffer`. A chunk's compile depends only on its bytes and chunk name. The two
/// callers use fixed chunk names and disjoint text shapes (`luaeval()` chunks start with
/// `local _A=`, `v:lua` chunks with `return `), so the text alone is the key. Failed compiles are never
/// cached, so the error is reported again on every call. A fresh load gets the current globals
/// as its environment; a cached function gets them again before each call, which undoes any
/// `setfenv(1, ...)` from an earlier run.
unsafe fn load_chunk(
    state: *mut State,
    text: *const u8,
    length: usize,
    name: *const u8,
    cache: bool,
) -> i32 {
    unsafe {
        if !cache || length > CHUNK_CACHE_MAX_BYTES {
            return luaL_loadbuffer(state, text, length, name);
        }
        let mut table = CHUNK_CACHE.load(Ordering::Relaxed);
        if table == 0 {
            lua_createtable(state, 0, 0);
            table = luaL_ref(state, REGISTRY);
            CHUNK_CACHE.store(table, Ordering::Relaxed);
            CHUNK_CACHE_LEN.store(0, Ordering::Relaxed);
        }
        lua_rawgeti(state, REGISTRY, table); // [cache]
        lua_pushlstring(state, text, length); // [cache key]
        // The cache table has no metatable, so this is a raw lookup.
        lua_gettable(state, -2); // [cache value]
        if lua_type(state, -1) == 6 {
            // LUA_TFUNCTION
            lua_remove(state, -2); // [function]
            lua_pushvalue(state, GLOBALS);
            lua_setfenv(state, -2);
            return 0;
        }
        pop(state, 1); // [cache]
        let status = luaL_loadbuffer(state, text, length, name); // [cache function|error]
        if status != 0 {
            lua_remove(state, -2);
            return status;
        }
        if CHUNK_CACHE_LEN.load(Ordering::Relaxed) >= CHUNK_CACHE_MAX_ENTRIES {
            lua_remove(state, -2); // [function]
            lua_createtable(state, 0, 0); // [function cache]
            lua_pushvalue(state, -1);
            lua_rawseti(state, REGISTRY, table);
            lua_insert(state, -2); // [cache function]
            CHUNK_CACHE_LEN.store(0, Ordering::Relaxed);
        }
        lua_pushlstring(state, text, length); // [cache function key]
        lua_pushvalue(state, -2); // [cache function key function]
        lua_rawset(state, -4); // [cache function]
        CHUNK_CACHE_LEN.fetch_add(1, Ordering::Relaxed);
        lua_remove(state, -2); // [function]
        0
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn exec_values(
    text: *const u8,
    length: usize,
    name: *const u8,
    args: *mut Value,
    count: i32,
    special: bool,
    result: *mut Value,
    cache: bool,
) {
    unsafe {
        if retired::check_secure() {
            if !result.is_null() {
                (*result).kind = 1;
                (*result).data.number = 0;
            }
            return;
        }
        let state = ensure_global_lstate();
        if load_chunk(state, text, length, name, cache) != 0 {
            report(
                state,
                retired::reovim_lua_translate(c"E5107: Lua: %.*s".as_ptr().cast()),
            );
            return;
        }
        push_values(state, args, count, special);
        if pcall(state, count, i32::from(!result.is_null())) != 0 {
            report(
                state,
                retired::reovim_lua_translate(c"E5108: Lua: %.*s".as_ptr().cast()),
            );
            return;
        }
        if !result.is_null() {
            reovim_lua_pop_value(
                state,
                result,
                (&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host)
                    .cast::<crate::lua::converter::ConverterHost>(),
            );
        }
    }
}
unsafe fn command(
    text: *const u8,
    length: usize,
    prefix: &[u8],
    suffix: &[u8],
) -> (*mut u8, usize) {
    unsafe {
        let total = prefix.len() + length + suffix.len();
        let output = if total < crate::lua::converter::executor::retired::IOSIZE {
            (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
        } else {
            allocation::reovim_xmalloc(total, super::allocator_host()).cast()
        };
        ptr::copy_nonoverlapping(prefix.as_ptr(), output, prefix.len());
        if length != 0 {
            ptr::copy_nonoverlapping(text, output.add(prefix.len()), length);
        }
        ptr::copy_nonoverlapping(
            suffix.as_ptr(),
            output.add(prefix.len() + length),
            suffix.len(),
        );
        (output, total)
    }
}
unsafe fn pop_result(
    state: *mut State,
    mode: i32,
    arena: *mut Arena,
    before: i32,
    error: *mut ApiError,
) -> ApiObject {
    unsafe {
        if mode != 3 && lua_type(state, -1) == NIL {
            pop(state, 1);
            return nil_object();
        }
        let c = &*(&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host)
            .cast::<crate::lua::converter::ConverterHost>();
        let mut dummy = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let error = if error.is_null() { &mut dummy } else { error };
        match mode {
            0 => pop_object(state, false, arena, error, c),
            1 => {
                let truth = lua_toboolean(state, -1) != 0;
                pop(state, 1);
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: truth },
                }
            }
            2 => {
                let reference = reference(
                    state,
                    *(&raw mut crate::startup::globals_retired::nlua_global_refs)
                        .cast::<*mut crate::lua::converter::executor::RefState>(),
                    -1,
                );
                pop(state, 1);
                ApiObject {
                    kind: 7,
                    data: ApiData { lua_ref: reference },
                }
            }
            3 => {
                let count = (lua_gettop(state) - before) as usize;
                let items = allocation::reovim_arena_alloc(
                    arena,
                    count * core::mem::size_of::<ApiObject>(),
                    true,
                    super::allocator_host(),
                )
                .cast::<ApiObject>();
                for index in (0..count).rev() {
                    ptr::write(items.add(index), pop_object(state, false, arena, error, c));
                    if (*error).kind != super::ERROR_NONE {
                        return nil_object();
                    }
                }
                ApiObject {
                    kind: ARRAY_OBJECT,
                    data: ApiData {
                        array: ApiArray {
                            size: count,
                            capacity: count,
                            items,
                        },
                    },
                }
            }
            _ => std::process::abort(),
        }
    }
}
runtime!(reovim_lua_get_global,(_h)->*mut State,{
    ensure_global_lstate()
});
runtime!(reovim_lua_get_error,(h,state:*mut State,length:*mut usize)->*const u8,{
    let _ = h;
    get_error(state, length)
});
runtime!(reovim_lua_error,(_h,state:*mut State,message:*const u8)->(),{
    report(state, message)
});
runtime!(reovim_lua_pcall,(h,state:*mut State,nargs:i32,nresults:i32)->i32,{
    entry_trace::record("nlua_pcall", None);
    let _ = h;
    pcall(state, nargs, nresults)
});
runtime!(reovim_lua_fast_call,(_h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    entry_trace::record("nlua_fast_call", None);
    fast_call(state, nargs, nresults, flags)
});
runtime!(reovim_lua_thread_common_call,(_h,state:*mut State,nargs:i32,nresults:i32,flags:i32,callback:bool)->i32,{
    thread_call(state, nargs, nresults, flags, callback)
});
runtime!(reovim_lua_thread_call,(_h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    thread_call(state, nargs, nresults, flags, false)
});
runtime!(reovim_lua_thread_callback_call,(_h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    thread_call(state, nargs, nresults, flags, true)
});
runtime!(reovim_lua_thread_c_call,(_h,state:*mut State,function:unsafe extern "C-unwind" fn(*mut State)->i32,data:*mut c_void,flags:i32)->i32,{
    lua_pushcclosure(state, function, 0);
    lua_pushlightuserdata(state, data);
    thread_call(state, 1, 0, flags, false)
});
runtime!(reovim_lua_ref,(_h,state:*mut State,refs:*mut RefState,index:i32)->i32,{
    reference(state, refs, index)
});
runtime!(reovim_lua_ref_global,(_h,state:*mut State,index:i32)->i32,{
    reference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), index)
});
runtime!(reovim_lua_unref,(_h,state:*mut State,refs:*mut RefState,ref_:i32)->(),{
    unreference(state, refs, ref_)
});
runtime!(reovim_lua_unref_global,(_h,state:*mut State,ref_:i32)->(),{
    unreference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), ref_)
});
runtime!(reovim_lua_free_ref,(_h,ref_:i32)->(),{
    #[cfg(feature = "steel")]
    if let Some(id) = crate::script::steel_keymap_ref(ref_) {
        crate::script::steel_hooks::free_ref(id);
        return;
    }
    let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return;
    }
    unreference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), ref_)
});
runtime!(reovim_lua_push_ref,(h,state:*mut State,ref_:i32)->(),{
    let _ = h;
    lua_rawgeti(state, REGISTRY, ref_)
});
runtime!(reovim_lua_copy_ref,(_h,original:i32)->i32,{
    if original == -2 {
        return -2;
    }
    #[cfg(feature = "steel")]
    if let Some(id) = crate::script::steel_keymap_ref(original) {
        let copy = crate::script::steel_hooks::copy_ref(id);
        if copy <= 0 {
            return -2;
        }
        return crate::script::steel_keymap_slot(copy).unwrap_or_else(|| {
            crate::script::steel_hooks::free_ref(copy);
            -2
        });
    }
    let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return -2;
    }
    lua_rawgeti(state, REGISTRY, original);
    let copy = reference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), -1);
    pop(state, 1);
    copy
});
runtime!(reovim_lua_new_ref_state,(_h,state:*mut State,thread:bool)->*mut RefState,{
    let refs = lua_newuserdata(state, size_of::<RefState>()).cast::<RefState>();
    ptr::write_bytes(refs.cast::<u8>(), 0, size_of::<RefState>());
    (*refs).nil = -2;
    (*refs).empty_dict = -2;
    if !thread {
        *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>() = refs;
    }
    refs
});
unsafe fn ref_state(state: *mut State) -> *mut RefState {
    unsafe {
        lua_getfield(state, REGISTRY, c"nlua.ref_state".as_ptr().cast());
        let refs = lua_touserdata(state, -1).cast();
        pop(state, 1);
        refs
    }
}
runtime!(reovim_lua_get_ref_state,(h,state:*mut State)->*mut RefState,{
    let _ = h;
    ref_state(state)
});
runtime!(reovim_lua_get_nil_ref,(h,state:*mut State)->i32,{
    let _ = h;
    (*ref_state(state)).nil
});
runtime!(reovim_lua_get_empty_dict_ref,(h,state:*mut State)->i32,{
    let _ = h;
    (*ref_state(state)).empty_dict
});
runtime!(reovim_lua_ref_count,(_h)->i32,{
    (**(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>()).count
});
runtime!(reovim_lua_init_argv,(h,state:*mut State,argv:*mut *mut u8,argc:i32,start:i32)->i32,{
    let _ = h;
    let mut count = 0;
    lua_createtable(state, 0, 0);
    if start > 0 {
        lua_pushstring(state, *argv.add((start - 1) as usize));
        lua_rawseti(state, -2, 0);
        while count + start < argc {
            lua_pushstring(state, *argv.add((count + start) as usize));
            lua_rawseti(state, -2, count + 1);
            count += 1;
        }
    }
    lua_setfield(state, GLOBALS, c"arg".as_ptr().cast());
    count
});
runtime!(reovim_lua_in_fast_event,(_h,state:*mut State)->i32,{
    lua_pushboolean(state, i32::from(*(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() > 0));
    1
});
runtime!(reovim_lua_deferred_safe,(_h)->bool,{
    *(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() == 0
});
runtime!(reovim_lua_is_thread,(h,state:*mut State)->i32,{
    let _ = h;
    lua_getfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    1
});
runtime!(reovim_lua_is_table,(h,value:*const Value)->bool,{
    let _ = h;
    match (*value).kind {
        4 => (*(*value).data.list).lua_ref != -2,
        5 => (*(*value).data.dict).lua_ref != -2,
        _ => false,
    }
});
runtime!(reovim_lua_table_callable,(_h,value:*const Value)->*mut u8,{
    let ref_ = match (*value).kind {
        4 => (*(*value).data.list).lua_ref,
        5 => (*(*value).data.dict).lua_ref,
        _ => -2,
    };
    if ref_ == -2 {
        return ptr::null_mut();
    }
    let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return ptr::null_mut();
    }
    let top = lua_gettop(state);
    lua_rawgeti(state, REGISTRY, ref_);
    if lua_getmetatable(state, -1) == 0 {
        pop(state, 1);
        debug_assert_eq!(top, lua_gettop(state));
        return ptr::null_mut();
    }
    lua_getfield(state, -1, c"__call".as_ptr().cast());
    if lua_type(state, -1) != 6 {
        pop(state, 3);
        debug_assert_eq!(top, lua_gettop(state));
        return ptr::null_mut();
    }
    pop(state, 2);
    let ref_ = reference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), -1);
    let name = userfunc::reovim_user_register_luafunc(super::user_host(), ref_);
    pop(state, 1);
    debug_assert_eq!(top, lua_gettop(state));
    name
});
runtime!(reovim_lua_ref_is_function,(_h,ref_:i32)->bool,{
    #[cfg(feature = "steel")]
    if let Some(id) = crate::script::steel_keymap_ref(ref_) {
        return crate::script::steel_hooks::ref_is_function(id);
    }
    let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return false;
    }
    lua_rawgeti(state, REGISTRY, ref_);
    let result = lua_type(state, -1) == 6;
    pop(state, 1);
    result
});
runtime!(reovim_lua_nil_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    lua_pushstring(state, c"vim.NIL".as_ptr().cast());
    1
});
runtime!(reovim_lua_empty_dict_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    lua_pushstring(state, c"vim.empty_dict()".as_ptr().cast());
    1
});
runtime!(reovim_lua_nil_index,(h,state:*mut State)->i32,{
    let _ = h;
    luaL_error(state, c"attempt to index vim.NIL".as_ptr().cast())
});
runtime!(reovim_lua_typval_exec,(_h,text:*const u8,length:usize,name:*const u8,args:*mut Value,count:i32,special:bool,result:*mut Value)->(),{
    exec_values(text, length, name, args, count, special, result, false)
});
runtime!(reovim_lua_typval_eval,(_h,text:ApiString,arg:*mut Value,result:*mut Value)->(),{
    entry_trace::record_slice("nlua_typval_eval", text.data, text.size);
    let (output, length) = command(
        text.data,
        text.size,
        b"local _A=select(1,...) return (",
        b")",
    );
    exec_values(
        output,
        length,
        c"luaeval()".as_ptr().cast(),
        arg,
        1,
        true,
        result,
        true,
    );
    if output != (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>() {
        (*super::allocator_host()).free(output.cast());
    }
});
runtime!(reovim_lua_typval_call,(_h,text:*const u8,length:usize,args:*mut Value,count:i32,result:*mut Value)->(),{
    entry_trace::record_slice("nlua_typval_call", text, length);
    let (output, length) = command(text, length, b"return ", b"(...)");
    exec_values(
        output,
        length,
        c"v:lua".as_ptr().cast(),
        args,
        count,
        false,
        result,
        true,
    );
    if output != (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>() {
        (*super::allocator_host()).free(output.cast());
    }
});
runtime!(reovim_lua_typval_callable,(_h,ref_:i32,count:i32,args:*mut Value,result:*mut Value)->i32,{
    entry_trace::record("nlua_typval_callable", None);
    let state = ensure_global_lstate();
    lua_rawgeti(state, REGISTRY, ref_);
    push_values(state, args, count, false);
    if pcall(state, count, 1) != 0 {
        report(
            state,
            retired::reovim_lua_translate(c"Lua callback: %.*s".as_ptr().cast()),
        );
        return crate::lua::converter::executor::retired::FCERR_OTHER;
    }
    reovim_lua_pop_value(state, result, (&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>());
    crate::lua::converter::executor::retired::FCERR_NONE
});
runtime!(reovim_lua_pop_retval,(_h,state:*mut State,mode:i32,arena:*mut Arena,before:i32,error:*mut ApiError)->ApiObject,{
    pop_result(state, mode, arena, before, error)
});
runtime!(reovim_lua_mode_ret,(h,mode:i32)->i32,{
    let _ = h;
    if mode == 3 { -1 } else { 1 }
});
runtime!(reovim_lua_exec,(_h,text:ApiString,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    entry_trace::record_slice("nlua_exec", text.data, text.size);
    let state = ensure_global_lstate();
    let top = lua_gettop(state);
    let name = if name.is_null() || *name == 0 {
        c"<nvim>".as_ptr().cast()
    } else {
        name
    };
    let c = &*(&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>();
    if luaL_loadbuffer(state, text.data, text.size, name) != 0 {
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_VALIDATION, length, text);
        return nil_object();
    }
    for index in 0..args.size {
        push_object(state, args.items.add(index), 0, c);
    }
    if pcall(state, args.size as i32, 1) != 0 {
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_EXCEPTION, length, text);
        return nil_object();
    }
    pop_result(state, mode, arena, top, error)
});
runtime!(reovim_lua_call_ref_ctx,(_h,fast:bool,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    #[cfg(feature = "steel")]
    if let Some(id) = crate::script::steel_keymap_ref(ref_) {
        return crate::script::steel_hooks::call_lua_ref_compat(fast, id, name, args, mode, arena, error);
    }
    entry_trace::record_cstr(if fast { "nlua_call_ref_ctx" } else { "nlua_call_ref" }, name);
    let state = ensure_global_lstate();
    let top = lua_gettop(state);
    lua_rawgeti(state, REGISTRY, ref_);
    let mut nargs = args.size as i32;
    if !name.is_null() {
        lua_pushstring(state, name);
        nargs += 1;
    }
    let c = &*(&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>();
    for index in 0..args.size {
        push_object(state, args.items.add(index), 0, c);
    }
    let nresults = if mode == 3 { -1 } else { 1 };
    if fast {
        if fast_call(state, nargs, nresults, -1) < 0 {
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, super::ERROR_EXCEPTION, c"fast context failure".as_ptr().cast());
            return nil_object();
        }
    } else if pcall(state, nargs, nresults) != 0 {
        if !error.is_null() {
            let mut length = 0;
            let text = lua_tolstring(state, -1, &mut length);
            reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_EXCEPTION, length, text);
        } else {
            report(
                state,
                retired::reovim_lua_translate(c"Lua callback: %.*s".as_ptr().cast()),
            );
        }
        return nil_object();
    }
    pop_result(state, mode, arena, top, error)
});
runtime!(reovim_lua_call_ref,(h,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    reovim_lua_call_ref_ctx(false, ref_, name, args, mode, arena, error, h)
});
runtime!(reovim_lua_schedule,(_h,state:*mut State)->i32,{
    if lua_type(state, 1) != 6 {
        lua_pushstring(state, c"vim.schedule: expected function".as_ptr().cast());
        return lua_error(state);
    }
    lua_pushnil(state);
    if *retired::main_loop_at(retired::LOOP_CLOSING).cast::<bool>() {
        lua_pushstring(state, c"main loop is closing".as_ptr().cast());
        return 2;
    }
    let callback = reference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), 1);
    retired::reovim_lua_queue_schedule(callback, *(&raw const crate::startup::globals_retired::ui_event_ns_id).cast::<u32>());
    lua_pushnil(state);
    2
});
runtime!(reovim_lua_schedule_event,(_h,args:*mut *mut c_void)->(),{
    entry_trace::record("nlua_schedule_event", None);
    let callback = *args as isize as i32;
    let namespace = *args.add(1) as usize as u32;
    let state = ensure_global_lstate();
    lua_rawgeti(state, REGISTRY, callback);
    unreference(state, *(&raw mut crate::startup::globals_retired::nlua_global_refs).cast::<*mut crate::lua::converter::executor::RefState>(), callback);
    let expression = *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>();
    let textlock = *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>();
    if namespace > 0 {
        *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>() = 0;
        *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() = 0;
    }
    if pcall(state, 0, 0) != 0 {
        report(
            state,
            retired::reovim_lua_translate(c"vim.schedule callback: %.*s".as_ptr().cast()),
        );
        retired::ui_remove_cb(namespace, true);
    }
    *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>() = expression;
    *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() = textlock;
});
crate::foundations::layout!(
    reovim_lua_runtime_layout,
    RefState {
        nil,
        empty_dict,
        count
    }
);

crate::foundations::layout!(reovim_lua_module_layout, Module { name, data, size });
runtime!(reovim_lua_module_preloader,(_h,state:*mut State)->i32,{
    let index = lua_tointeger(state, GLOBALS - 1) as usize;
    let module = &retired::builtin_modules()[index];
    if luaL_loadbuffer(state, module.data, module.size - 1, ptr::null()) != 0 {
        return lua_error(state);
    }
    lua_call(state, 0, 1);
    1
});
runtime!(reovim_lua_init_packages,(_h,state:*mut State,standalone:bool)->bool,{
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"preload".as_ptr().cast());
    for index in 0..retired::builtin_modules().len() {
        let module = &retired::builtin_modules()[index];
        lua_pushinteger(state, index as isize);
        lua_pushcclosure(state, retired::nlua_module_preloader, 1);
        lua_setfield(state, -2, module.name);
        if *(&raw const crate::startup::globals_retired::nlua_disable_preload).cast::<bool>()
            && !standalone
            && std::ffi::CStr::from_ptr(module.name.cast()).to_bytes() == b"vim.inspect"
        {
            break;
        }
    }
    pop(state, 2);
    lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
    lua_pushstring(state, c"vim._init_packages".as_ptr().cast());
    if pcall(state, 1, 0) != 0 {
        retired::reovim_lua_stderr_error(lua_tolstring(state, -1, ptr::null_mut()));
        return false;
    }
    true
});
runtime!(reovim_lua_getenv,(_h,state:*mut State)->i32,{
    let name = luaL_checklstring(state, 1, ptr::null_mut());
    lua_pushstring(state, retired::os_getenv_noalloc(name));
    1
});
runtime!(reovim_lua_wait_condition,(h,state:*mut State,status:*mut i32,result:*mut bool,results:*mut i32)->bool,{
    let _ = h;
    let top = lua_gettop(state);
    lua_pushvalue(state, 2);
    *status = pcall(state, 0, -1);
    if *status != 0 {
        return true;
    }
    *results = lua_gettop(state) - top;
    if *results == 0 {
        *result = false;
        return false;
    }
    *result = lua_toboolean(state, top + 1) != 0;
    if !*result {
        lua_settop(state, top);
        return false;
    }
    lua_remove(state, top + 1);
    *results -= 1;
    true
});
runtime!(reovim_lua_wait,(h,state:*mut State)->i32,{
    if *(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() != 0 {
        return luaL_error(state, retired::E_FAST_API_DISABLED.as_ptr().cast(), c"vim.wait".as_ptr());
    }
    let number = luaL_checknumber(state, 1);
    if number < 0.0 {
        return luaL_error(state, c"timeout must be >= 0".as_ptr().cast());
    }
    let timeout = if number.is_nan() || number > i64::MAX as f64 {
        i64::MAX
    } else {
        number as i64
    };
    let top = lua_gettop(state);
    let mut callable = false;
    if top >= 2 && lua_type(state, 2) != NIL {
        callable = lua_type(state, 2) == 6;
        if !callable && luaL_getmetafield(state, 2, c"__call".as_ptr().cast()) != 0 {
            callable = lua_type(state, -1) == 6;
            pop(state, 1);
        }
        if !callable {
            lua_pushstring(
                state,
                c"vim.wait: callback must be callable".as_ptr().cast(),
            );
            return lua_error(state);
        }
    }
    let mut interval = 200isize;
    if top >= 3 && lua_type(state, 3) != NIL {
        interval = luaL_checkinteger(state, 3);
        if interval < 0 {
            return luaL_error(state, c"interval must be >= 0".as_ptr().cast());
        }
    }
    let fast_only = top >= 4 && lua_toboolean(state, 4) != 0;
    let events = if fast_only { *retired::main_loop_at(retired::LOOP_FAST_EVENTS).cast::<*mut c_void>() } else { *retired::main_loop_at(retired::LOOP_EVENTS).cast::<*mut c_void>() };
    let allocator = super::allocator_host();
    let timer = (*allocator).malloc(crate::lua::converter::executor::retired::TIME_WATCHER_SIZE);
    retired::reovim_lua_timer_init(timer);
    *timer.byte_add(crate::lua::converter::executor::retired::TIME_WATCHER_EVENTS).cast::<*mut c_void>() = ptr::null_mut();
    retired::reovim_lua_timer_start(timer, interval as u64);
    let mut status = 0;
    let mut callback = false;
    let mut results = 0;
    retired::ui_flush();
    let mut remaining = timeout;
    let mut before = if remaining > 0 { retired::os_hrtime() } else { 0 };
    while !(*(&raw mut crate::startup::globals_retired::got_int).cast::<bool>()
        || (callable
            && reovim_lua_wait_condition(state, &mut status, &mut callback, &mut results, h)))
    {
        if !events.is_null() && !retired::multiqueue_empty(events.cast()) {
            retired::multiqueue_process_events(events.cast());
        } else {
            retired::reovim_lua_poll_events(remaining);
        }
        if remaining == 0 {
            break;
        }
        if remaining > 0 {
            let now = retired::os_hrtime();
            remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
            before = now;
            if remaining <= 0 {
                break;
            }
        }
    }
    retired::time_watcher_stop(timer);
    retired::reovim_lua_timer_close_service(timer);
    if status != 0 {
        return lua_error(state);
    }
    if callback {
        lua_pushboolean(state, 1);
        if results == 0 {
            lua_pushnil(state);
            results = 1;
        } else {
            lua_insert(state, -1 - results);
        }
        return results + 1;
    }
    lua_pushboolean(state, 0);
    if *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() {
        *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() = false;
        retired::vgetc();
        lua_pushinteger(state, -2);
    } else {
        lua_pushinteger(state, -1);
    }
    2
});
runtime!(reovim_lua_timer_close,(_h,timer:*mut c_void,_data:*mut c_void)->(),{
    (*super::allocator_host()).free(timer);
});
runtime!(reovim_lua_timer_due,(_h,timer:*mut c_void,_data:*mut c_void)->(),{
    if *retired::main_loop_at(retired::LOOP_CLOSING).cast::<bool>() {
        retired::time_watcher_stop(timer);
        retired::reovim_lua_timer_close_service(timer);
    }
});

#[repr(C)]
pub struct PrintChunk {
    text: ApiString,
    highlight: i32,
}
#[repr(C)]
pub struct PrintMessage {
    size: usize,
    capacity: usize,
    items: *mut PrintChunk,
}
crate::foundations::layout!(
    reovim_lua_print_layout,
    PrintMessage {
        size,
        capacity,
        items
    },
    PrintChunk { text, highlight }
);
runtime!(reovim_lua_print_event,(_h,args:*mut *mut c_void)->(),{
    let allocator = super::allocator_host();
    let items = allocation::reovim_xrealloc(
        ptr::null_mut(),
        8 * core::mem::size_of::<PrintChunk>(),
        allocator,
    )
    .cast::<PrintChunk>();
    ptr::write(
        items,
        PrintChunk {
            text: ApiString {
                data: *args as *mut u8,
                size: (*args.add(1) as usize).wrapping_sub(1),
            },
            highlight: 0,
        },
    );
    let mut message = PrintMessage {
        size: 1,
        capacity: 8,
        items,
    };
    let mut clear = false;
    retired::reovim_lua_display_print(&mut message, &mut clear);
});
runtime!(reovim_lua_print,(h,state:*mut State)->i32,{
    let count = lua_gettop(state);
    lua_getfield(state, GLOBALS, c"tostring".as_ptr().cast());
    let mut error = ptr::null();
    let mut error_length = 0;
    let mut message = core::mem::MaybeUninit::<crate::garray::GArray>::uninit();
    crate::garray::reovim_ga_init((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), message.as_mut_ptr(), 1, 80);
    let message = message.as_mut_ptr();
    let mut index = 1;
    while index <= count {
        lua_pushvalue(state, -1);
        lua_pushvalue(state, index);
        if lua_pcall(state, 1, 1, 0) != 0 {
            error = lua_tolstring(state, -1, &mut error_length);
            break;
        }
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        if text.is_null() {
            let literal = c"<Unknown error: lua_tolstring returned NULL for tostring result>";
            error = literal.as_ptr().cast();
            error_length = literal.to_bytes().len();
            break;
        }
        crate::garray::reovim_ga_concat_len((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), message, text, length);
        if index < count {
            crate::garray::reovim_ga_append((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), message, b' ');
        }
        pop(state, 1);
        index += 1;
    }
    if index <= count {
        crate::garray::reovim_ga_clear((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), message);
        let allocator = super::allocator_host();
        let buffer = allocation::reovim_xmalloc(crate::lua::converter::executor::retired::IOSIZE, allocator).cast::<u8>();
        let length = retired::reovim_lua_format_print_error(buffer, crate::lua::converter::executor::retired::IOSIZE, index, error_length, error);
        lua_pushlstring(state, buffer, length);
        (*allocator).free(buffer.cast());
        return lua_error(state);
    }
    crate::garray::reovim_ga_append((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), message, 0);
    lua_getfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    let thread = lua_toboolean(state, -1) != 0;
    pop(state, 1);
    if thread || *(&raw mut crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() != 0 {
        retired::reovim_lua_queue_print((*message).data, (*message).len, thread);
    } else {
        let mut args = [
            (*message).data.cast(),
            (*message).len as isize as *mut c_void,
        ];
        reovim_lua_print_event(args.as_mut_ptr(), h);
    }
    0
});
runtime!(reovim_lua_require,(h,state:*mut State)->i32,{
    let name = luaL_checklstring(state, 1, ptr::null_mut());
    lua_settop(state, 1);
    lua_getfield(state, REGISTRY, c"_LOADED".as_ptr().cast());
    lua_getfield(state, 2, name);
    if lua_toboolean(state, -1) != 0 {
        return 1;
    }
    pop(state, 2);
    reovim_lua_push_ref(state, *(&raw mut crate::lua::converter::executor::retired::require_ref).cast::<i32>(), h);
    lua_insert(state, 1);
    if (*(&raw const crate::startup::globals_retired::time_fd).cast::<*mut core::ffi::c_void>()).is_null() {
        lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
        if lua_iscfunction(state, -1) != 0
            && lua_tocfunction(state, -1).map(|function| function as usize)
                == Some(retired::nlua_require as *const () as usize)
        {
            lua_pushvalue(state, 1);
            lua_setfield(state, GLOBALS, c"require".as_ptr().cast());
        }
        pop(state, 1);
        lua_call(state, 1, 1);
        return 1;
    }
    let mut relative = 0;
    let mut start = 0;
    retired::time_push(&mut relative, &mut start);
    let status = lua_pcall(state, 1, 1, 0);
    if status == 0 {
        retired::reovim_lua_require_message(name, &start);
    }
    retired::time_pop(relative);
    if status == 0 { 1 } else { lua_error(state) }
});

#[repr(C, align(16))]
struct StreamStorage([core::mem::MaybeUninit<u8>; 256]);
runtime!(reovim_lua_exec_file,(h,path:*const u8)->bool,{
    entry_trace::record_cstr("nlua_exec_file", path);
    let state = ensure_global_lstate();
    let allocator = super::allocator_host();
    if std::ffi::CStr::from_ptr(path.cast()).to_bytes() != b"-" {
        lua_getfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        lua_pushstring(state, path);
    } else {
        let mut stream = StreamStorage([core::mem::MaybeUninit::uninit(); 256]);
        let file = stream.0.as_mut_ptr().cast();
        if entry_file_open_stdin(file) != 0 {
            return false;
        }
        let mut capacity = 64;
        let mut length = 0;
        let mut data =
            allocation::reovim_xrealloc(ptr::null_mut(), capacity, allocator).cast::<u8>();
        loop {
            if *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() {
                entry_file_close(file, false);
                (*allocator).free(data.cast());
                return false;
            }
            let read = entry_file_read(file, (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(), 64);
            if read < 0 {
                entry_file_close(file, false);
                (*allocator).free(data.cast());
                return false;
            }
            if read > 0 {
                let read = read as usize;
                if length + read > capacity {
                    capacity = (length + read).next_power_of_two();
                    data = allocation::reovim_xrealloc(data.cast(), capacity, allocator).cast();
                }
                ptr::copy_nonoverlapping((&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(), data.add(length), read);
                length += read;
            }
            if read < 64 {
                break;
            }
        }
        if length == capacity {
            capacity *= 2;
            data = allocation::reovim_xrealloc(data.cast(), capacity, allocator).cast();
        }
        *data.add(length) = 0;
        entry_file_close(file, false);
        lua_getfield(state, GLOBALS, c"loadstring".as_ptr().cast());
        lua_pushstring(state, data);
        (*allocator).free(data.cast());
    }
    if pcall(state, 1, 2) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5111: Lua: %.*s".as_ptr().cast()), h);
        return false;
    }
    if lua_type(state, -2) == NIL {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5112: Lua chunk: %.*s".as_ptr().cast()),
            h,
        );
        pop(state, 1);
        return false;
    }
    pop(state, 1);
    if pcall(state, 0, 0) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5113: Lua chunk: %.*s".as_ptr().cast()),
            h,
        );
        return false;
    }
    true
});
runtime!(reovim_lua_exec_ga,(h,array:*mut crate::garray::GArray,name:*const u8)->(),{
    entry_trace::record_cstr("nlua_exec_ga", name);
    let code = crate::garray::reovim_ga_concat_strings((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), array, c"\n".as_ptr().cast());
    reovim_lua_typval_exec(
        code,
        crate::garray::string_len(code),
        name,
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut(),
        h,
    );
    (*super::allocator_host()).free(code.cast());
});
runtime!(reovim_lua_ex_lua,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    entry_trace::record_cstr("ex_lua", (*command).arg);
    let allocator = super::allocator_host();
    if *(*command).arg == 0 {
        if (*command).address_count > 0 {
            retired::cmd_source_buffer(command.cast(), true);
        } else {
            retired::reovim_lua_argument_required();
        }
        return;
    }
    let mut length = 0;
    let mut code = retired::script_get(command.cast(), &mut length);
    if (*command).skip != 0 || code.is_null() {
        (*allocator).free(code.cast());
        return;
    }
    if (*command).index == crate::lua::converter::executor::retired::CMD_equal || *code == b'=' {
        let off = usize::from((*command).index != crate::lua::converter::executor::retired::CMD_equal);
        length += c"vim._print(true, )".to_bytes().len() - off;
        let replacement = allocation::reovim_xmallocz(length, allocator).cast::<u8>();
        retired::reovim_lua_format_print_expression(replacement, length + 1, code.add(off));
        (*allocator).free(code.cast());
        code = replacement;
    }
    reovim_lua_typval_exec(
        code,
        length,
        c":lua".as_ptr().cast(),
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut(),
        h,
    );
    (*allocator).free(code.cast());
});
runtime!(reovim_lua_ex_luafile,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    reovim_lua_exec_file((*command).arg, h);
});
runtime!(reovim_lua_user_expand,(h,expansion:*mut c_void,result:*mut Value)->(),{
    entry_trace::record("nlua_user_expand", None);
    let state = ensure_global_lstate();
    reovim_lua_push_ref(state, *expansion.byte_add(crate::lua::converter::executor::retired::XP_LUAREF).cast::<i32>(), h);
    lua_pushstring(
        state,
        *expansion.byte_add(crate::lua::converter::executor::retired::XP_PATTERN).cast::<*const u8>(),
    );
    lua_pushstring(
        state,
        *expansion.byte_add(crate::lua::converter::executor::retired::XP_LINE).cast::<*const u8>(),
    );
    lua_pushinteger(
        state,
        *expansion.byte_add(crate::lua::converter::executor::retired::XP_COL).cast::<i32>() as isize,
    );
    if pcall(state, 3, 1) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5108: Lua function: %.*s".as_ptr().cast()),
            h,
        );
        return;
    }
    reovim_lua_pop_value(state, result, (&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>());
});
runtime!(reovim_lua_expand_pat,(h,expansion:*mut c_void)->(),{
    entry_trace::record("nlua_expand_pat", None);
    let state = ensure_global_lstate();
    lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
    lua_getfield(state, -1, c"_expand_pat".as_ptr().cast());
    luaL_checktype(state, -1, 6);
    let pattern = expansion.byte_add(crate::lua::converter::executor::retired::XP_PATTERN).cast::<*mut u8>();
    let line = *expansion.byte_add(crate::lua::converter::executor::retired::XP_LINE).cast::<*mut u8>();
    let column = *expansion.byte_add(crate::lua::converter::executor::retired::XP_COL).cast::<i32>();
    let length = line.offset(column as isize).offset_from(*pattern);
    lua_pushlstring(state, *pattern, length as usize);
    if pcall(state, 1, 2) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"vim._expand_pat: %.*s".as_ptr().cast()),
            h,
        );
        return;
    }
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    let prefix = reovim_lua_pop_integer(state, &mut arena, &mut error, (&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>()) as isize;
    let mut success = false;
    if error.kind == super::ERROR_NONE && prefix <= length {
        let completions = reovim_lua_pop_array(state, &mut arena, &mut error, (&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>());
        if error.kind == super::ERROR_NONE {
            crate::garray::reovim_ga_clear((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), (&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>());
            crate::garray::reovim_ga_init(
                (&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(),
                (&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>(),
                core::mem::size_of::<*mut u8>() as i32,
                80,
            );
            success = true;
            for index in 0..completions.size {
                let value = *completions.items.add(index);
                if value.kind != 4 {
                    success = false;
                    break;
                }
                let text = value.data.string;
                let allocation =
                    allocation::reovim_xmallocz(text.size, super::allocator_host()).cast::<u8>();
                ptr::copy_nonoverlapping(text.data, allocation, text.size);
                crate::garray::reovim_ga_grow((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), (&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>(), 1);
                let array = &mut *(&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>();
                *array.data.cast::<*mut u8>().add(array.len as usize) = allocation;
                array.len += 1;
            }
            if success {
                *pattern = (*pattern).offset(prefix);
            }
        }
        let allocator = super::allocator_host();
        let memory = allocation::reovim_arena_finish(&mut arena, allocator);
        allocation::reovim_arena_mem_free(memory, allocator);
    }
    if !success {
        crate::garray::reovim_ga_clear((&raw const crate::foundations::garray_retired::reovim_array_host).cast::<crate::garray::ArrayHost>(), (&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>());
    }
});
runtime!(reovim_lua_expand_get_matches,(_h,count:*mut i32,results:*mut *mut *mut u8)->i32,{
    *results = (*(&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>()).data.cast();
    *count = (*(&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>()).len;
    ptr::write(
        (&raw mut crate::lua::converter::executor::retired::expand_result_array).cast::<crate::garray::GArray>(),
        crate::garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        },
    );
    i32::from(*count > 0)
});

runtime!(reovim_lua_rpc,(_h,state:*mut State,request:bool)->i32,{
    let channel = luaL_checkinteger(state, 1) as u64;
    let mut length = 0;
    let name = luaL_checklstring(state, 2, &mut length);
    let count = lua_gettop(state) - 2;
    let converter = &*(&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host).cast::<crate::lua::converter::ConverterHost>();
    let allocator = super::allocator_host();
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    let mut args = ApiArray {
        size: 0,
        capacity: count as usize,
        items: if count == 0 {
            ptr::null_mut()
        } else {
            allocation::reovim_arena_alloc(
                &mut arena,
                count as usize * core::mem::size_of::<ApiObject>(),
                true,
                allocator,
            )
            .cast()
        },
    };
    for index in 0..count {
        lua_pushvalue(state, index + 3);
        let value = reovim_lua_pop_object(state, false, &mut arena, &mut error, converter);
        ptr::write(args.items.add(args.size), value);
        args.size += 1;
        if error.kind != super::ERROR_NONE {
            break;
        }
    }
    if error.kind == super::ERROR_NONE {
        if request {
            let mut memory = ptr::null_mut();
            let mut result = retired::rpc_send_call(channel, name, args, &mut memory, &mut error);
            if error.kind == super::ERROR_NONE {
                reovim_lua_push_object(state, &mut result, 0, converter);
                allocation::reovim_arena_mem_free(memory, allocator);
            }
        } else if !retired::rpc_send_event(channel, name, args) {
            reovim_api_indirect_reovim_lua_invalid_channel(&mut error, channel);
        }
    }
    let memory = allocation::reovim_arena_finish(&mut arena, allocator);
    allocation::reovim_arena_mem_free(memory, allocator);
    if error.kind != super::ERROR_NONE {
        lua_pushstring(state, error.message);
        reovim_api_direct_api_clear_error(&mut error);
        return lua_error(state);
    }
    i32::from(request)
});
runtime!(reovim_lua_rpcnotify,(h,state:*mut State)->i32,{
    reovim_lua_rpc(state, false, h)
});
runtime!(reovim_lua_rpcrequest,(h,state:*mut State)->i32,{
    if !reovim_lua_deferred_safe(h) {
        return luaL_error(state, retired::E_FAST_API_DISABLED.as_ptr().cast(), c"rpcrequest".as_ptr());
    }
    reovim_lua_rpc(state, true, h)
});
/// Whether `vim.on_key` currently holds at least one Lua callback.
static LUA_ON_KEY_CALLBACKS: AtomicBool = AtomicBool::new(false);

unsafe extern "C-unwind" fn set_lua_on_key_count(state: *mut State) -> i32 {
    // SAFETY: called from Lua with the live main state.
    let count = unsafe { lua_tointeger(state, 1) };
    LUA_ON_KEY_CALLBACKS.store(count > 0, Ordering::Release);
    0
}

/// Wraps `vim.on_key` so every registration or removal (including the removal
/// `vim._on_key` does after a callback error) refreshes [`LUA_ON_KEY_CALLBACKS`].
///
/// # Safety
/// `state` must be the main Lua state after `vim._init_packages` loaded.
unsafe fn track_lua_on_key_callbacks(state: *mut State) {
    const CHUNK: &[u8] = b"local set = ... \
local on_key = vim.on_key \
vim.on_key = function(...) local id = on_key(...) set(on_key()) return id end";
    // SAFETY: `state` is live; the chunk only touches `vim.on_key`.
    unsafe {
        if luaL_loadbuffer(
            state,
            CHUNK.as_ptr(),
            CHUNK.len(),
            c"=rvi.on_key".as_ptr().cast(),
        ) != 0
        {
            pop(state, 1);
            return;
        }
        lua_pushcclosure(state, set_lua_on_key_count, 0);
        if pcall(state, 1, 0) != 0 {
            pop(state, 1);
        }
    }
}

/// Lua C callback returning the active native Tree-sitter highlight language for `bufnr`, or `nil`.
///
/// # Safety
/// Invoked by LuaJIT with a live `State`.
#[cfg(feature = "steel")]
unsafe extern "C-unwind" fn native_ts_active_lang(state: *mut State) -> i32 {
    // SAFETY: `state` is live; `lua_tointeger` reads arg 1 and `lua_pushlstring`/`lua_pushnil` push 1 value.
    unsafe {
        let bufnr = lua_tointeger(state, 1) as i32;
        match crate::upcalls_l8_l9::ts_active_highlight_lang(bufnr) {
            Some(lang) => {
                lua_pushlstring(state, lang.as_ptr(), lang.len());
            }
            None => {
                lua_pushnil(state);
            }
        }
        1
    }
}

/// Lua C callback stopping the native Tree-sitter highlighter for `bufnr`.
///
/// # Safety
/// Invoked by LuaJIT with a live `State`.
#[cfg(feature = "steel")]
unsafe extern "C-unwind" fn native_ts_stop(state: *mut State) -> i32 {
    // SAFETY: `state` is live; `lua_tointeger` reads arg 1 on the main editor thread.
    unsafe {
        let bufnr = lua_tointeger(state, 1) as i32;
        crate::upcalls_l8_l9::ts_stop_in_editor(bufnr);
        0
    }
}

/// Lazily wraps `package.preload['vim.treesitter.highlighter']` so that when Lua code reads
/// `vim.treesitter.highlighter.active[buf]`, buffers highlighted by the native Steel-mode
/// Tree-sitter highlighter appear as `TSHighlighter`-compatible tables (matching Neovim 0.12.6)
/// without eagerly booting LuaJIT or loading `vim.treesitter.highlighter`.
///
/// # Safety
/// `state` is a live main Lua state with `package.preload` initialized.
#[cfg(feature = "steel")]
unsafe fn bridge_native_ts_highlighter_active(state: *mut State) {
    const CHUNK: &[u8] = br#"local native_lang, native_stop = ...
local loaders = package.loaders or package.searchers
if type(loaders) ~= 'table' then return end
package.preload['vim.treesitter.highlighter'] = function(modname)
  package.preload[modname] = nil
  local loader
  for i = 2, #loaders do
    local f = loaders[i](modname)
    if type(f) == 'function' then
      loader = f
      break
    end
  end
  local M = loader and loader(modname)
  if type(M) == 'table' and type(M.active) == 'table' then
    local proxies = {}
    -- The stock provider must not draw through a proxy: native buffers read as unhighlighted
    -- while its window/range callbacks run. `on_start` still sees the proxy, so its parse keeps
    -- `proxy.tree` current for `get_captures_at_pos` and friends.
    local in_stock_provider = false
    local function leave(ok, ...)
      in_stock_provider = false
      if not ok then error((...), 0) end
      return ...
    end
    local function stock(f)
      return function(...)
        in_stock_provider = true
        return leave(pcall(f, ...))
      end
    end
    vim.api.nvim_set_decoration_provider(vim.api.nvim_create_namespace('nvim.treesitter.highlighter'), {
      on_win = stock(M._on_win),
      on_start = M._on_start,
      on_range = stock(M._on_range),
      _on_spell_nav = stock(M._on_spell_nav),
      _on_conceal_line = stock(M._on_conceal_line),
    })
    setmetatable(M.active, {
      __index = function(_, bufnr)
        if in_stock_provider or type(bufnr) ~= 'number' then return nil end
        local lang = native_lang(bufnr)
        if not lang then
          proxies[bufnr] = nil
          return nil
        end
        local entry = proxies[bufnr]
        if entry and entry.lang == lang then
          return entry.proxy
        end
        local proxy = setmetatable({
          bufnr = bufnr,
          parsing = false,
          _queries = {},
        }, {
          __index = function(self, k)
            if k == 'tree' then
              local ok, parser = pcall(vim.treesitter.get_parser, bufnr, lang)
              local tree = ok and parser or nil
              rawset(self, 'tree', tree)
              return tree
            end
            if k == 'destroy' then
              return function()
                native_stop(bufnr)
                proxies[bufnr] = nil
                rawset(self, 'tree', nil)
              end
            end
            return M[k]
          end,
        })
        proxies[bufnr] = { lang = lang, proxy = proxy }
        return proxy
      end,
    })
  end
  return M
end"#;
    // SAFETY: `state` is live; the chunk only wraps `package.preload['vim.treesitter.highlighter']`.
    unsafe {
        if luaL_loadbuffer(
            state,
            CHUNK.as_ptr(),
            CHUNK.len(),
            c"=rvi.ts_hl_active".as_ptr().cast(),
        ) != 0
        {
            pop(state, 1);
            return;
        }
        lua_pushcclosure(state, native_ts_active_lang, 0);
        lua_pushcclosure(state, native_ts_stop, 0);
        if pcall(state, 2, 0) != 0 {
            pop(state, 1);
        }
    }
}

/// Pushes `vim._on_key`; raises a Lua error if it is missing or not a function.
///
/// # Safety
/// Only called by `lua_pcall`, which passes a valid `State`.
unsafe extern "C-unwind" fn on_key_lookup(state: *mut State) -> i32 {
    // SAFETY: `state` is the live Lua state from `lua_pcall` and `GLOBALS` is a valid
    // pseudo-index. A `lua_getfield`/`luaL_checktype` error unwinds through this
    // `C-unwind` frame to that `lua_pcall`, never into Rust code that cannot unwind.
    unsafe {
        lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
        lua_getfield(state, -1, c"_on_key".as_ptr().cast());
        luaL_checktype(state, -1, 6);
        1
    }
}
runtime!(reovim_lua_execute_on_key,(h,key:i32,typed:*mut u8)->bool,{
    if *(&raw mut crate::lua::converter::executor::retired::reovim_lua_key_recursive).cast::<bool>() {
        return false;
    }
    // Skip the Lua round trip in both LuaJIT and Steel modes while no Lua `vim.on_key`
    // callback is registered; `track_lua_on_key_callbacks` updates this flag in both modes.
    if !LUA_ON_KEY_CALLBACKS.load(Ordering::Acquire) {
        retired::vim_unescape_ks(typed);
        return false;
    }
    entry_trace::record("nlua_execute_on_key", None);
    ON_KEY_LUA_ROUNDTRIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *(&raw mut crate::lua::converter::executor::retired::reovim_lua_key_recursive).cast::<bool>() = true;
    let mut buffer = [0u8; 67];
    let length = retired::special_to_buf(key, *(&raw const crate::startup::globals_retired::mod_mask).cast::<i32>(), false, buffer.as_mut_ptr()) as usize;
    retired::vim_unescape_ks(typed);
    let state = ensure_global_lstate();
    // Look `_G.vim` up on every key, as upstream: a plugin may replace `_G.vim`.
    // Cache the static lookup closure in the registry to avoid a GC closure alloc per key.
    push_cached_cfunc(
        state,
        &ON_KEY_LOOKUP_STATE,
        &ON_KEY_LOOKUP_REF,
        on_key_lookup,
    );
    if lua_pcall(state, 0, 1, 0) != 0 {
        report(state, c"E5108: Lua: %.*s".as_ptr().cast());
        return false;
    }
    lua_pushlstring(state, buffer.as_ptr(), length);
    lua_pushstring(state, typed);
    let interrupted = *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>();
    *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() = false;
    let mut discard = false;
    if lua_pcall(state, 2, 1, 0) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"vim.on_key() callbacks: %.*s".as_ptr().cast()),
            h,
        );
    } else {
        if lua_type(state, -1) == BOOLEAN {
            discard = lua_toboolean(state, -1) != 0;
        }
        pop(state, 1);
    }
    *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() |= interrupted;
    *(&raw mut crate::lua::converter::executor::retired::reovim_lua_key_recursive).cast::<bool>() = false;
    discard
});
runtime!(reovim_lua_init_defaults,(_h)->(),{
    entry_trace::record("nlua_init_defaults", None);
    let state = ensure_global_lstate();
    lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
    lua_pushstring(state, c"vim._core.defaults".as_ptr().cast());
    if pcall(state, 1, 0) != 0 {
        retired::reovim_lua_stderr_error(lua_tolstring(state, -1, ptr::null_mut()));
    }
});

runtime!(reovim_lua_viml_fast,(_h,name:*const u8)->bool,{
    let definition = retired::find_internal_func(name);
    !definition.is_null() && *definition.byte_add(crate::lua::converter::executor::retired::EVAL_FUNC_FAST).cast::<bool>()
});
#[repr(C, align(16))]
struct TryStorage([core::mem::MaybeUninit<u8>; 128]);
runtime!(reovim_lua_call,(h,state:*mut State)->i32,{
    let c = &*(&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host)
        .cast::<crate::lua::converter::ConverterHost>();
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut length = 0;
    let name = luaL_checklstring(state, 1, &mut length);
    if *(&raw const crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() != 0
        && !reovim_lua_viml_fast(name, h)
    {
        let capacity = crate::garray::string_len(name).min(100)
            + c"Vimscript function \"\"".to_bytes().len()
            + 1;
        retired::reovim_lua_format_function_name((&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(), capacity, name);
        return luaL_error(state, retired::E_FAST_API_DISABLED.as_ptr().cast(), (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>());
    }
    let count = lua_gettop(state) - 1;
    if count > 20 {
        return luaL_error(
            state,
            c"Function called with too many arguments".as_ptr().cast(),
        );
    }
    let mut args = core::mem::MaybeUninit::<[Value; 21]>::uninit();
    let args = args.as_mut_ptr().cast::<Value>();
    // Mutable stack scratch for short NUL-free string arguments: Vimscript builtins
    // (e.g. `f_mkdir`) may mutate `argv[i].vval.v_string` in-place, so we must never
    // hand out a pointer into LuaJIT's interned string table.
    let mut str_buf = [0u8; 512];
    let mut str_pos: usize = 0;
    let mut converted = 0;
    let mut borrowed_mask: u32 = 0;
    while converted < count {
        let slot = converted + 2;
        let dst = args.add(converted as usize);
        match lua_type(state, slot) {
            0 => {
                // LUA_TNIL -> VAR_SPECIAL (v:null)
                ptr::write(
                    dst,
                    Value {
                        kind: 8,
                        lock: 0,
                        data: crate::value::Payload { small: 0 },
                    },
                );
            }
            1 => {
                // LUA_TBOOLEAN -> VAR_BOOL
                ptr::write(
                    dst,
                    Value {
                        kind: 7,
                        lock: 0,
                        data: crate::value::Payload {
                            small: i32::from(lua_toboolean(state, slot) != 0),
                        },
                    },
                );
            }
            3 => {
                // LUA_TNUMBER -> VAR_NUMBER or VAR_FLOAT
                let number = lua_tonumber(state, slot);
                if number > i64::MAX as f64
                    || number < (i64::MIN as f64)
                    || (number as i64) as f64 != number
                {
                    ptr::write(
                        dst,
                        Value {
                            kind: 6,
                            lock: 0,
                            data: crate::value::Payload { float: number },
                        },
                    );
                } else {
                    ptr::write(
                        dst,
                        Value {
                            kind: 1,
                            lock: 0,
                            data: crate::value::Payload {
                                number: number as i64,
                            },
                        },
                    );
                }
            }
            4 => {
                // LUA_TSTRING -> copy short NUL-free strings into the mutable stack scratch
                // buffer (zero xmalloc/xfree without aliasing LuaJIT's interned string table);
                // fall back to pop_value for embedded NULs (Blobs) or strings exceeding scratch.
                let mut slen = 0;
                let text = lua_tolstring(state, slot, &mut slen);
                if slen < str_buf.len() - str_pos
                    && !core::slice::from_raw_parts(text, slen).contains(&0)
                {
                    let dst_ptr = str_buf.as_mut_ptr().add(str_pos);
                    // INVARIANT: Never hand Lua-owned memory to code that may write it
                    // (e.g. Vimscript builtins like `f_mkdir` mutate `argv[i].vval.v_string`
                    // in-place). `dst_ptr` must always point into our mutable stack scratch.
                    debug_assert_ne!(
                        dst_ptr.cast_const(),
                        text,
                        "reovim_lua_call must never alias Lua-owned string memory into a mutable Value"
                    );
                    ptr::copy_nonoverlapping(text, dst_ptr, slen);
                    *dst_ptr.add(slen) = 0;
                    str_pos += slen + 1;
                    ptr::write(
                        dst,
                        Value {
                            kind: 2,
                            lock: 0,
                            data: crate::value::Payload { string: dst_ptr },
                        },
                    );
                    borrowed_mask |= 1u32 << converted;
                } else {
                    lua_pushvalue(state, slot);
                    if !reovim_lua_pop_value(state, dst, c) {
                        reovim_api_indirect_reovim_lua_argument_conversion_error(&mut error, converted + 1);
                        break;
                    }
                }
            }
            _ => {
                lua_pushvalue(state, slot);
                if !reovim_lua_pop_value(state, dst, c) {
                    reovim_api_indirect_reovim_lua_argument_conversion_error(&mut error, converted + 1);
                    break;
                }
            }
        }
        converted += 1;
    }
    if error.kind == super::ERROR_NONE {
        *(&raw mut crate::startup::globals_retired::force_abort).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::suppress_errthrow).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::did_throw).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>() = 0;
        let mut result = Value {
            kind: 1,
            lock: 0,
            data: crate::value::Payload { number: 0 },
        };
        let saved = reovim_api_indirect_reovim_lua_context();
        let mut tried = TryStorage([core::mem::MaybeUninit::uninit(); 128]);
        reovim_api_indirect_reovim_lua_try_enter(tried.0.as_mut_ptr().cast());
        let direct_ok = length > 0
            && (*name).is_ascii_lowercase()
            && crate::value::expression::evaluator::reovim_call_internal_func(
                super::evaluator_host(),
                name,
                count,
                args,
                &mut result,
            ) == 5;
        if !direct_ok {
            let mut execution = crate::value::expression::evaluator::FuncExec::evaluated();
            execution.firstline = retired::reovim_lua_cursor_line();
            execution.lastline = execution.firstline;
            userfunc::reovim_user_call_func(
                super::user_host(),
                name,
                length as i32,
                &mut result,
                count,
                args,
                &mut execution,
            );
        }
        reovim_api_indirect_reovim_lua_try_leave(tried.0.as_mut_ptr().cast(), &mut error);
        ptr::write(
            (&raw mut crate::startup::globals_retired::current_sctx)
                .cast::<crate::value::expression::evaluator::parser::ScriptContext>(),
            saved,
        );
        if error.kind == super::ERROR_NONE {
            match result.kind {
                1 => lua_pushnumber(state, result.data.number as f64),
                2 => {
                    let s = result.data.string;
                    if s.is_null() {
                        lua_pushlstring(state, c"".as_ptr().cast(), 0);
                    } else {
                        lua_pushstring(state, s);
                        crate::allocation::xfree(s.cast());
                    }
                }
                6 => lua_pushnumber(state, result.data.float),
                7 if matches!(result.data.small, 0 | 1) => {
                    lua_pushboolean(state, i32::from(result.data.small == 1))
                }
                _ => {
                    encode::reovim_lua_push_value(state, &mut result, 0, c);
                    crate::value::typval_retired::entry_tv_clear(&mut result);
                }
            }
        } else {
            crate::value::typval_retired::entry_tv_clear(&mut result);
        }
    }
    while converted > 0 {
        converted -= 1;
        if (borrowed_mask & (1u32 << converted)) == 0 {
            crate::value::typval_retired::entry_tv_clear(args.add(converted as usize));
        }
    }
    if error.kind != super::ERROR_NONE {
        lua_pushstring(state, error.message);
        reovim_api_direct_api_clear_error(&mut error);
        return lua_error(state);
    }
    1
});

unsafe fn register_function(
    state: *mut State,
    index: i32,
    name: *const u8,
    function: unsafe extern "C-unwind" fn(*mut State) -> i32,
) {
    unsafe {
        lua_pushcclosure(state, function, 0);
        lua_setfield(state, index, name);
    }
}
runtime!(reovim_lua_common_vim_init,(h,state:*mut State,thread:bool,standalone:bool)->(),{
    crate::lua::rvim_git::register(state);
    let refs = reovim_lua_new_ref_state(state, thread, h);
    lua_setfield(state, REGISTRY, c"nlua.ref_state".as_ptr().cast());
    lua_pushboolean(state, i32::from(thread));
    lua_setfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    register_function(
        state,
        -2,
        c"is_thread".as_ptr().cast(),
        retired::nlua_is_thread,
    );
    lua_newuserdata(state, 0);
    lua_createtable(state, 0, 0);
    register_function(
        state,
        -2,
        c"__tostring".as_ptr().cast(),
        retired::nlua_nil_tostring,
    );
    register_function(state, -2, c"__index".as_ptr().cast(), retired::nlua_nil_index);
    register_function(
        state,
        -2,
        c"__newindex".as_ptr().cast(),
        retired::nlua_nil_index,
    );
    lua_setmetatable(state, -2);
    (*refs).nil = reference(state, refs, -1);
    lua_pushvalue(state, -1);
    lua_setfield(state, REGISTRY, c"mpack.NIL".as_ptr().cast());
    lua_setfield(state, -2, c"NIL".as_ptr().cast());
    lua_createtable(state, 0, 0);
    register_function(
        state,
        -2,
        c"__tostring".as_ptr().cast(),
        retired::nlua_empty_dict_tostring,
    );
    (*refs).empty_dict = reference(state, refs, -1);
    lua_pushvalue(state, -1);
    lua_setfield(state, REGISTRY, c"mpack.empty_dict".as_ptr().cast());
    lua_setfield(state, -2, c"_empty_dict_mt".as_ptr().cast());
    if !standalone {
        if thread {
            retired::reovim_lua_luv_thread(state);
        } else {
            retired::reovim_lua_luv_main(state);
        }
    }
    retired::luaopen_luv(state);
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"uv".as_ptr().cast());
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"loop".as_ptr().cast());
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"luv".as_ptr().cast());
    pop(state, 3);
});
runtime!(reovim_lua_state_init,(h,state:*mut State)->bool,{
    register_function(
        state,
        GLOBALS,
        c"print".as_ptr().cast(),
        retired::nlua_print,
    );
    lua_getfield(state, GLOBALS, c"debug".as_ptr().cast());
    register_function(state, -2, c"debug".as_ptr().cast(), retired::nlua_debug);
    pop(state, 1);
    if cfg!(windows) {
        lua_getfield(state, GLOBALS, c"os".as_ptr().cast());
        register_function(state, -2, c"getenv".as_ptr().cast(), retired::reovim_lua_getenv_callback);
        pop(state, 1);
    }
    lua_createtable(state, 0, 0);
    retired::nlua_add_api_functions(state);
    retired::nlua_init_types(state);
    let functions: [(&core::ffi::CStr, unsafe extern "C-unwind" fn(*mut State) -> i32); 8] = [
        (c"schedule", retired::nlua_schedule),
        (c"in_fast_event", retired::nlua_in_fast_event),
        (c"call", retired::nlua_call),
        (c"rpcrequest", retired::nlua_rpcrequest),
        (c"rpcnotify", retired::nlua_rpcnotify),
        (c"wait", retired::nlua_wait),
        (c"ui_attach", retired::nlua_ui_attach),
        (c"ui_detach", retired::nlua_ui_detach),
    ];
    for (name, function) in functions {
        register_function(state, -2, name.as_ptr().cast(), function);
    }
    reovim_lua_common_vim_init(state, false, false, h);
    if !(*(&raw const crate::startup::globals_retired::time_fd).cast::<*mut core::ffi::c_void>()).is_null() {
        lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
        *(&raw mut crate::lua::converter::executor::retired::require_ref).cast::<i32>() = reovim_lua_ref_global(state, -1, h);
        pop(state, 1);
        register_function(
            state,
            GLOBALS,
            c"require".as_ptr().cast(),
            retired::nlua_require,
        );
    }
    retired::nlua_treesitter_init(state);
    super::stdlib::reovim_lua_std_add_stdlib(state, false, (&raw const crate::lua::converter::stdlib::retired::reovim_lua_stdlib_host).cast::<crate::lua::converter::stdlib::StdlibHost>());
    #[cfg(feature = "selftest")]
    register_function(state, -2, c"_rvi_selftest".as_ptr().cast(), crate::api::selftest::nlua_rvi_selftest);
    crate::lua::rvim_explorer::register_on_vim(state);
    crate::lua::rvim_whichkey::register_on_vim(state);
    lua_setfield(state, GLOBALS, c"vim".as_ptr().cast());
    if !reovim_lua_init_packages(state, false, h) {
        return false;
    }
    track_lua_on_key_callbacks(state);
    // The native highlighter runs only in the Steel binary; Lua-only builds keep stock `highlighter.active`.
    #[cfg(feature = "steel")]
    bridge_native_ts_highlighter_active(state);
    true
});
runtime!(reovim_lua_init_state,(h,thread:bool)->*mut State,{
    if !*(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>() && retired::reovim_lua_main_thread_current() {
        crate::runtime::reovim_runtime_search_path_validate();
    }
    let state = luaL_newstate();
    luaL_openlibs(state);
    if !*(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>() {
        register_function(
            state,
            GLOBALS,
            c"print".as_ptr().cast(),
            retired::nlua_print,
        );
    }
    lua_pushinteger(state, 0);
    lua_setfield(state, REGISTRY, c"nlua.refcount".as_ptr().cast());
    lua_createtable(state, 0, 0);
    reovim_lua_common_vim_init(state, thread, *(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>(), h);
    super::stdlib::reovim_lua_std_add_stdlib(state, true, (&raw const crate::lua::converter::stdlib::retired::reovim_lua_stdlib_host).cast::<crate::lua::converter::stdlib::StdlibHost>());
    if !*(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>() {
        lua_createtable(state, 0, 0);
        register_function(
            state,
            -2,
            c"nvim__get_runtime".as_ptr().cast(),
            retired::nlua_thr_api_nvim__get_runtime,
        );
        lua_setfield(state, -2, c"api".as_ptr().cast());
    }
    lua_setfield(state, GLOBALS, c"vim".as_ptr().cast());
    reovim_lua_init_packages(state, *(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>(), h);
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
    lua_setfield(state, -2, c"vim".as_ptr().cast());
    pop(state, 2);
    state
});
runtime!(reovim_lua_thread_acquire_vm,(h)->*mut State,{
    reovim_lua_init_state(true, h)
});
runtime!(reovim_lua_common_free_all_mem,(h,state:*mut State)->(),{
    let refs = reovim_lua_get_ref_state(state, h);
    unreference(state, refs, (*refs).nil);
    unreference(state, refs, (*refs).empty_dict);
    if !TRACK_REFS.is_null() {
        if (*refs).count != 0 {
            retired::reovim_lua_warn_ref_leaks((*refs).count);
        }
        if *TRACK_REFS {
            retired::reovim_lua_finish_ref_tracking(refs);
        }
    }
    lua_close(state);
});
runtime!(reovim_lua_free_all_mem,(h)->(),{
    if (*(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>()).is_null() {
        return;
    }
    let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>();
    reovim_lua_unref_global(state, *(&raw mut crate::lua::converter::executor::retired::require_ref).cast::<i32>(), h);
    reovim_lua_common_free_all_mem(state, h);
    retired::nlua_treesitter_free();
});
runtime!(reovim_lua_init,(h,args:*mut *mut u8,count:i32,arg0:i32)->(),{
    entry_trace::record("nlua_init", None);
    if !TRACK_REFS.is_null() && retired::os_env_exists(c"NVIM_LUA_NOTRACK".as_ptr().cast(), true)
    {
        *TRACK_REFS = true;
    }
    let state = luaL_newstate();
    if state.is_null() {
        retired::reovim_lua_stderr_write(retired::reovim_lua_translate(
            c"E970: Failed to initialize Lua interpreter\n"
                .as_ptr()
                .cast(),
        ));
        retired::os_exit(1);
    }
    luaL_openlibs(state);
    if !reovim_lua_state_init(state, h) {
        retired::reovim_lua_stderr_write(retired::reovim_lua_translate(
            c"E970: Failed to initialize builtin Lua modules\n"
                .as_ptr()
                .cast(),
        ));
        if EXIT_FREE {
            reovim_lua_common_free_all_mem(state, h);
        }
        retired::os_exit(1);
    }
    retired::reovim_lua_set_thread_callbacks();
    *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>() = state;
    *(&raw mut crate::lua::converter::executor::retired::active_lstate).cast::<*mut crate::lua::converter::State>() = state;
    retired::reovim_lua_record_main_thread();
    crate::api::paste::remember_stock_lua_paste(state);
    reovim_lua_init_argv(state, args, count, arg0, h);
});

runtime!(reovim_lua_set_sctx,(_h,current:*mut crate::value::expression::evaluator::parser::ScriptContext)->(),{
    if !retired::script_is_lua((*current).id) {
        return;
    }
    (*current).line = 0;
    if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() <= 0 {
        return;
    }
    let state = *(&raw mut crate::lua::converter::executor::retired::active_lstate).cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return;
    }
    let allocator = super::allocator_host();
    let info = allocation::reovim_xmalloc(crate::lua::converter::executor::retired::LUA_DEBUG_SIZE, allocator);
    let mut level = 1;
    loop {
        if lua_getstack(state, level, info) != 1
            || lua_getinfo(state, c"nSl".as_ptr().cast(), info) == 0
        {
            (*allocator).free(info);
            return;
        }
        let what = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_WHAT).cast::<*const u8>();
        let source = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_SOURCE).cast::<*const u8>();
        if *what != b'C' && *source == b'@' {
            break;
        }
        level += 1;
    }
    let source = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_SOURCE).cast::<*const u8>();
    let path = retired::fix_fname(source.add(1));
    let mut id = retired::find_script_by_name(path);
    if id > 0 {
        (*allocator).free(path.cast());
    } else {
        let script = retired::new_script_item(path, &mut id);
        *script.byte_add(crate::lua::converter::executor::retired::SCRIPT_LUA).cast::<bool>() = true;
    }
    (*current).id = id;
    (*current).sequence = -1;
    (*current).line = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_LINE).cast::<i32>();
    (*allocator).free(info);
});
runtime!(reovim_lua_ui_attach,(h,state:*mut State)->i32,{
    let namespace = luaL_checkinteger(state, 1) as u32;
    if !reovim_api_direct_ns_initialized(namespace) {
        return luaL_error(state, c"invalid ns_id".as_ptr().cast());
    }
    if lua_type(state, 2) != TABLE {
        return luaL_error(state, c"opts must be a table".as_ptr().cast());
    }
    if lua_type(state, 3) != 6 {
        return luaL_error(state, c"callback must be a Lua function".as_ptr().cast());
    }
    let mut widgets = [false; 5];
    let mut any = false;
    lua_pushvalue(state, 2);
    lua_pushnil(state);
    while lua_next(state, -2) != 0 {
        let mut length = 0;
        let key = lua_tolstring(state, -2, &mut length);
        let enabled = lua_toboolean(state, -1) != 0;
        let bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
        let mut found = false;
        if bytes == b"set_cmdheight" {
            *(&raw mut crate::startup::globals_retired::ui_refresh_cmdheight).cast::<bool>() = enabled;
            found = true;
        } else {
            for (index, widget) in widgets.iter_mut().enumerate() {
                if bytes == std::ffi::CStr::from_ptr((*(&raw const crate::startup::globals_retired::ui_ext_names).cast::<*const u8>().add(index)).cast()).to_bytes()
                {
                    if enabled {
                        any = true;
                    }
                    *widget = enabled;
                    found = true;
                    break;
                }
            }
        }
        if !found {
            return luaL_error(state, c"Unexpected key: %s".as_ptr().cast(), key);
        }
        pop(state, 1);
    }
    if !any {
        return luaL_error(
            state,
            c"opts table must contain at least one 'true' ext_widget"
                .as_ptr()
                .cast(),
        );
    }
    let callback = reovim_lua_ref_global(state, 3, h);
    retired::ui_add_cb(namespace, callback, widgets.as_mut_ptr());
    *(&raw mut crate::startup::globals_retired::ui_refresh_cmdheight).cast::<bool>() = true;
    0
});
runtime!(reovim_lua_ui_detach,(_h,state:*mut State)->i32,{
    let namespace = luaL_checkinteger(state, 1) as u32;
    if !reovim_api_direct_ns_initialized(namespace) {
        return luaL_error(state, c"invalid ns_id".as_ptr().cast());
    }
    retired::ui_remove_cb(namespace, false);
    0
});
runtime!(reovim_lua_thread_runtime,(_h,state:*mut State)->i32,{
    if lua_gettop(state) != 3 {
        return luaL_error(state, c"Expected 3 arguments".as_ptr().cast());
    }
    luaL_checktype(state, -1, TABLE);
    lua_getfield(state, -1, c"is_lua".as_ptr().cast());
    if lua_type(state, -1) != BOOLEAN {
        return luaL_error(state, c"is_lua is not a boolean".as_ptr().cast());
    }
    let is_lua = lua_toboolean(state, -1) != 0;
    pop(state, 2);
    luaL_checktype(state, -1, BOOLEAN);
    let all = lua_toboolean(state, -1) != 0;
    pop(state, 1);
    let c = &*(&raw const crate::lua::converter::converter_retired::reovim_lua_converter_host)
        .cast::<crate::lua::converter::ConverterHost>();
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let pattern = reovim_lua_pop_array(state, ptr::null_mut(), &mut error, c);
    if error.kind != super::ERROR_NONE {
        luaL_where(state, 1);
        lua_pushstring(state, error.message);
        reovim_api_direct_api_clear_error(&mut error);
        lua_concat(state, 2);
        return lua_error(state);
    }
    let result = crate::runtime::named::reovim_runtime_get_named_thread(is_lua, pattern, all);
    reovim_lua_push_array(state, result, 1, c);
    crate::api::incoming::reovim_api_direct_api_free_array(result);
    crate::api::incoming::reovim_api_direct_api_free_array(pattern);
    1
});

runtime!(reovim_lua_luv_error_event,(_h,args:*mut *mut c_void)->(),{
    let text = (*args).cast::<u8>();
    let kind = *args.add(1) as isize;
    let format = match kind {
        0 => Some(c"Lua callback:\n%s"),
        1 => Some(c"Luv thread:\n%s"),
        2 => Some(c"Luv callback, thread:\n%s"),
        _ => None,
    };
    if let Some(format) = format {
        retired::reovim_lua_plain_error(format.as_ptr().cast(), text);
    }
    (*super::allocator_host()).free(text.cast());
});
runtime!(reovim_lua_run_script,(h,args:*mut *mut u8,count:i32,arg0:i32)->!,{
    *(&raw mut crate::lua::converter::executor::retired::in_script).cast::<bool>() = true;
    *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>() = reovim_lua_init_state(false, h);
    retired::reovim_lua_set_thread_callbacks();
    reovim_lua_init_argv(*(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>(), args, count, arg0, h);
    let success = reovim_lua_exec_file(*args.offset(arg0 as isize - 1), h);
    if EXIT_FREE {
        reovim_lua_free_all_mem(h);
    }
    retired::exit(if success { 0 } else { 1 })
});
runtime!(reovim_lua_func_exists,(h,name:*const u8)->bool,{
    let allocator = super::allocator_host();
    let length = crate::garray::string_len(name) + 8;
    let source = allocation::reovim_xmalloc(length, allocator).cast::<u8>();
    ptr::copy_nonoverlapping(b"return ".as_ptr(), source, 7);
    ptr::copy_nonoverlapping(name, source.add(7), length - 7);
    let mut value = ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: source,
                size: length - 1,
            },
        },
    };
    let args = ApiArray {
        size: 1,
        capacity: 1,
        items: &mut value,
    };
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let code = c"return type(loadstring(...)()) == 'function'";
    let result = reovim_lua_exec(
        ApiString {
            data: code.as_ptr().cast_mut().cast(),
            size: code.to_bytes().len(),
        },
        ptr::null(),
        args,
        1,
        ptr::null_mut(),
        &mut error,
        h,
    );
    (*allocator).free(source.cast());
    reovim_api_direct_api_clear_error(&mut error);
    result.kind == 1 && result.data.boolean
});

#[repr(C, align(16))]
struct DebugStorage([core::mem::MaybeUninit<u8>; 512]);
runtime!(reovim_lua_funcref_str,(h,reference:i32,arena:*mut Arena)->*mut u8,{
    let state = *(&raw mut crate::lua::converter::executor::retired::global_lstate).cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return retired::reovim_lua_plain_function_ref(arena, reference);
    }
    if lua_checkstack(state, 1) != 0 {
        reovim_lua_push_ref(state, reference, h);
        if lua_type(state, -1) != 6 {
            pop(state, 1);
        } else {
            let mut storage = DebugStorage([core::mem::MaybeUninit::uninit(); 512]);
            let info = storage.0.as_mut_ptr().cast::<c_void>();
            if lua_getinfo(state, c">S".as_ptr().cast(), info) != 0 {
                let source = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_SOURCE).cast::<*const u8>();
                let line = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_DEFINED).cast::<i32>();
                if *source == b'@' && line >= 0 {
                    let source = retired::reovim_lua_home_path(source.add(1));
                    let result = retired::reovim_lua_source_function_ref(arena, reference, source, line);
                    (*super::allocator_host()).free(source.cast());
                    return result;
                }
            }
        }
    }
    retired::reovim_lua_plain_function_ref(arena, reference)
});

runtime!(reovim_lua_ex_luado,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    if retired::u_save(
        (*command).firstline.wrapping_sub(1),
        (*command).lastline.wrapping_add(1),
    ) == 0
    {
        retired::reovim_lua_undo_failure();
        return;
    }
    let code = (*command).arg;
    let command_length = crate::garray::string_len(code);
    let begin = b"return function(line, linenr) ";
    let end = b" end";
    let length = command_length + begin.len() + end.len();
    let allocator = super::allocator_host();
    let output = if length < crate::lua::converter::executor::retired::IOSIZE {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    } else {
        allocation::reovim_xmalloc(length + 1, allocator).cast::<u8>()
    };
    ptr::copy_nonoverlapping(begin.as_ptr(), output, begin.len());
    ptr::copy_nonoverlapping(code, output.add(begin.len()), command_length);
    ptr::copy_nonoverlapping(
        end.as_ptr(),
        output.add(begin.len() + command_length),
        end.len(),
    );
    let state = ensure_global_lstate();
    if luaL_loadbuffer(state, output, length, c":luado".as_ptr().cast()) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5109: Lua: %.*s".as_ptr().cast()), h);
        if length >= crate::lua::converter::executor::retired::IOSIZE {
            (*allocator).free(output.cast());
        }
        return;
    }
    if length >= crate::lua::converter::executor::retired::IOSIZE {
        (*allocator).free(output.cast());
    }
    if pcall(state, 0, 1) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5110: Lua: %.*s".as_ptr().cast()), h);
        return;
    }
    let previous = *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut core::ffi::c_void>();
    let mut line = (*command).firstline;
    while line <= (*command).lastline {
        let buffer = *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut core::ffi::c_void>();
        if line > *buffer.byte_add(crate::lua::converter::executor::retired::BUFFER_LINE_COUNT).cast::<i32>() {
            break;
        }
        lua_pushvalue(state, -1);
        let old = retired::ml_get_buf(buffer, line);
        let old_length = retired::ml_get_buf_len(buffer, line);
        lua_pushstring(state, old);
        lua_pushnumber(state, f64::from(line));
        if pcall(state, 2, 1) != 0 {
            reovim_lua_error(state, retired::reovim_lua_translate(c"E5111: Lua: %.*s".as_ptr().cast()), h);
            break;
        }
        let buffer = *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut core::ffi::c_void>();
        if buffer != previous || line > *buffer.byte_add(crate::lua::converter::executor::retired::BUFFER_LINE_COUNT).cast::<i32>() {
            break;
        }
        if lua_isstring(state, -1) != 0 {
            let mut new_length = 0;
            let new = lua_tolstring(state, -1, &mut new_length);
            let transformed = allocation::reovim_xmallocz(new_length, allocator).cast::<u8>();
            if new_length > 0 {
                ptr::copy_nonoverlapping(new, transformed, new_length);
            }
            for index in 0..new_length {
                if *transformed.add(index) == 0 {
                    *transformed.add(index) = b'\n';
                }
            }
            retired::ml_replace(line, transformed, false);
            crate::storage::change::retired::inserted_bytes(line, 0, old_length, new_length as i32);
        }
        pop(state, 1);
        line = line.wrapping_add(1);
    }
    pop(state, 1);
    check_cursor();
    retired::redraw_curbuf_later(crate::lua::converter::executor::retired::UPD_NOT_VALID);
});
runtime!(reovim_lua_debug,(h,state:*mut State)->i32,{
    let args = [
        Value {
            kind: 2,
            lock: 2,
            data: Payload {
                string: c"lua_debug> ".as_ptr().cast_mut().cast(),
            },
        },
        Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        },
    ];
    loop {
        lua_settop(state, 0);
        let mut input = core::mem::MaybeUninit::<Value>::uninit();
        retired::reovim_lua_user_input(args.as_ptr(), input.as_mut_ptr());
        let input = input.as_mut_ptr();
        if retired::reovim_lua_command_ui() {
            retired::reovim_lua_debug_input_line((*input).data.string);
        } else {
            retired::msg_putchar(10);
        }
        let text = (*input).data.string;
        if (*input).kind != 2
            || text.is_null()
            || *text == 0
            || std::ffi::CStr::from_ptr(text.cast()).to_bytes() == b"cont"
        {
            crate::value::typval_retired::entry_tv_clear(input);
            if retired::reovim_lua_command_ui() {
                retired::ui_ext_cmdline_block_leave();
            }
            return 0;
        }
        if luaL_loadbuffer(
            state,
            text,
            crate::garray::string_len(text),
            c"=(debug command)".as_ptr().cast(),
        ) != 0
        {
            reovim_lua_error(
                state,
                retired::reovim_lua_translate(c"E5115: Loading Lua debug string: %.*s".as_ptr().cast()),
                h,
            );
        } else if pcall(state, 0, 0) != 0 {
            reovim_lua_error(
                state,
                retired::reovim_lua_translate(c"E5116: Calling Lua debug string: %.*s".as_ptr().cast()),
                h,
            );
        }
        crate::value::typval_retired::entry_tv_clear(input);
    }
});
unsafe fn modifier(index: usize) -> i32 {
    unsafe {
        *(&raw mut crate::startup::globals_retired::cmdmod)
            .cast::<core::ffi::c_void>()
            .byte_add(crate::lua::converter::executor::retired::CMDMOD_OFFSETS[index])
            .cast::<i32>()
    }
}
runtime!(reovim_lua_do_ucmd,(h,user:*mut c_void,command:*mut crate::value::expression::evaluator::userfunc::ExCommand,preview:bool)->i32,{
    entry_trace::record("nlua_do_ucmd", None);
    let state = ensure_global_lstate();
    let allocator = super::allocator_host();
    let reference = *user
        .byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[if preview { 3 } else { 4 }])
        .cast::<i32>();
    reovim_lua_push_ref(state, reference, h);
    lua_createtable(state, 0, 0);
    lua_pushstring(
        state,
        *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[0]).cast::<*const u8>(),
    );
    lua_setfield(state, -2, c"name".as_ptr().cast());
    lua_pushboolean(state, i32::from((*command).force == 1));
    lua_setfield(state, -2, c"bang".as_ptr().cast());
    lua_pushinteger(state, (*command).firstline as isize);
    lua_setfield(state, -2, c"line1".as_ptr().cast());
    lua_pushinteger(state, (*command).lastline as isize);
    lua_setfield(state, -2, c"line2".as_ptr().cast());
    lua_createtable(state, 0, 0);
    lua_pushstring(state, (*command).arg);
    lua_pushvalue(state, -1);
    lua_setfield(state, -4, c"args".as_ptr().cast());
    let flags = *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[1]).cast::<u32>();
    if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[0] != 0 {
        if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[1] != 0 || crate::garray::string_len((*command).arg) != 0 {
            lua_rawseti(state, -2, 1);
        } else {
            pop(state, 1);
        }
    } else if (*command).args.is_null() {
        pop(state, 1);
        let length = crate::garray::string_len((*command).arg);
        let mut end = 0;
        let mut size = 0;
        let buffer = allocation::reovim_xcalloc(length, 1, allocator).cast::<u8>();
        let mut done = false;
        let mut index = 1;
        while !done {
            done = retired::uc_split_args_iter((*command).arg, length, &mut end, buffer, &mut size);
            if size > 0 {
                lua_pushlstring(state, buffer, size);
                lua_rawseti(state, -2, index);
                index += 1;
            }
        }
        (*allocator).free(buffer.cast());
    } else {
        pop(state, 1);
        for index in 0..(*command).argc {
            lua_pushlstring(
                state,
                *(*command).args.add(index),
                *(*command).arg_lengths.add(index),
            );
            lua_rawseti(state, -2, index as i32 + 1);
        }
    }
    lua_setfield(state, -2, c"fargs".as_ptr().cast());
    let reg = [(*command).register as u8, 0];
    lua_pushstring(state, reg.as_ptr());
    lua_setfield(state, -2, c"reg".as_ptr().cast());
    lua_pushinteger(state, (*command).address_count as isize);
    lua_setfield(state, -2, c"range".as_ptr().cast());
    lua_pushinteger(
        state,
        if (*command).address_count > 0 {
            (*command).lastline as isize
        } else {
            *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[2]).cast::<i64>() as isize
        },
    );
    lua_setfield(state, -2, c"count".as_ptr().cast());
    let flags = *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[1]).cast::<u32>();
    let nargs = if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[2] != 0 {
        if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[0] != 0 {
            if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[1] != 0 {
                b'1'
            } else {
                b'?'
            }
        } else if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[1] != 0 {
            b'+'
        } else {
            b'*'
        }
    } else {
        b'0'
    };
    lua_pushstring(state, [nargs, 0].as_ptr());
    lua_setfield(state, -2, c"nargs".as_ptr().cast());
    let mut buffer = [0u8; 200];
    retired::reovim_lua_format_modifiers(buffer.as_mut_ptr());
    lua_pushstring(state, buffer.as_ptr());
    lua_setfield(state, -2, c"mods".as_ptr().cast());
    lua_createtable(state, 0, 0);
    lua_pushinteger(state, modifier( 2).wrapping_sub(1) as isize);
    lua_setfield(state, -2, c"tab".as_ptr().cast());
    lua_pushinteger(state, modifier( 3).wrapping_sub(1) as isize);
    lua_setfield(state, -2, c"verbose".as_ptr().cast());
    let split = modifier( 1);
    let names = [c"aboveleft", c"belowright", c"topleft", c"botright"];
    let mut name = c"";
    for (index, candidate) in names.into_iter().enumerate() {
        if split & crate::lua::converter::executor::retired::SPLIT_FLAGS[index] != 0 {
            name = candidate;
            break;
        }
    }
    lua_pushstring(state, name.as_ptr().cast());
    lua_setfield(state, -2, c"split".as_ptr().cast());
    for (index, name) in [c"vertical", c"horizontal"].into_iter().enumerate() {
        lua_pushboolean(state, modifier( 1) & crate::lua::converter::executor::retired::SPLIT_FLAGS[index + 4]);
        lua_setfield(state, -2, name.as_ptr().cast());
    }
    let names = [
        c"silent",
        c"emsg_silent",
        c"unsilent",
        c"sandbox",
        c"noautocmd",
        c"browse",
        c"confirm",
        c"hide",
        c"keepalt",
        c"keepjumps",
        c"keepmarks",
        c"keeppatterns",
        c"lockmarks",
        c"noswapfile",
    ];
    for (index, name) in names.into_iter().enumerate() {
        lua_pushboolean(state, modifier( 0) & crate::lua::converter::executor::retired::MODIFIER_FLAGS[index]);
        lua_setfield(state, -2, name.as_ptr().cast());
    }
    lua_setfield(state, -2, c"smods".as_ptr().cast());
    if preview {
        lua_pushinteger(state, retired::cmdpreview_get_ns() as isize);
        let buffer = retired::cmdpreview_get_bufnr();
        if buffer != 0 {
            lua_pushinteger(state, buffer as isize);
        } else {
            lua_pushnil(state);
        }
    }
    if pcall(
        state,
        if preview { 3 } else { 1 },
        if preview { 1 } else { 0 },
    ) != 0
    {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"Lua :command callback: %.*s".as_ptr().cast()),
            h,
        );
        return 0;
    }
    let mut result = 0;
    if preview
        && lua_isnumber(state, -1) != 0 {
            result = lua_tointeger(state, -1) as i32;
            if (0..=2).contains(&result) {
                pop(state, 1);
            } else {
                result = 0;
            }
        }
    result
});

#[inline]
pub(crate) unsafe fn check_cursor() {
    unsafe {
        crate::cursor::reovim_check_cursor(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            (&raw const crate::cursor::retired::reovim_cursor_host)
                .cast::<crate::cursor::CursorHost>(),
        )
    }
}

#[path = "entry_trace.rs"]
pub(crate) mod entry_trace;
#[path = "executor_retired.rs"]
pub(crate) mod retired;

#[cfg(test)]
mod tests {
    #[test]
    fn ts_highlighter_active_bridge_wired_lazily() {
        let src = include_str!("executor.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("bridge_native_ts_highlighter_active("),
            "executor.rs must lazily bridge native ACTIVE_HIGHLIGHT_BUFS into vim.treesitter.highlighter.active"
        );
    }
}
