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
    lua_insert, lua_iscfunction, lua_isnumber, lua_isstring, lua_newuserdata, lua_pcall,
    lua_pushcclosure, lua_pushlightuserdata, lua_remove, lua_setfield, lua_setmetatable,
    lua_tocfunction, lua_tointeger, luaL_checkinteger, luaL_checklstring, luaL_checknumber,
    luaL_checktype, luaL_error, luaL_getmetafield, luaL_loadbuffer, luaL_newstate, luaL_openlibs,
    luaL_where,
};
use crate::filesystem::buffered::{entry_file_close, entry_file_open_stdin, entry_file_read};
use crate::lua::stack::{LuaStack, SafeLuaFn};
use core::sync::atomic::Ordering;
const REGISTRY: i32 = -10000;
const GLOBALS: i32 = -10002;

/// Returns the global Lua state.
unsafe fn ensure_global_lstate() -> *mut State {
    // SAFETY: Lua entry points run on the main thread, where `global_lstate` is owned.
    unsafe {
        *crate::lua::converter::executor::retired::global_lstate
            .get()
            .cast::<*mut crate::lua::converter::State>()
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
/// `NLUA_TRACK_REFS` (AddressSanitizer builds only) is unset.
const TRACK_REFS: *mut bool = ptr::null_mut();
/// `EXITFREE` is unset.
const EXIT_FREE: bool = false;
macro_rules! runtime {
    ($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
        /// # Safety
        /// Native pointers, Lua state, host layouts and callbacks must remain valid.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
            #[allow(unused_variables)]
            let $h: &u8 = &0;
            // SAFETY: Native pointers, Lua state, host layouts and callbacks are validated by caller.
            unsafe {$body}
        }
    };
}
/// Resolves the error object at the top of `lua` via `__tostring` (if callable) and returns
/// its string bytes, or `None` when the resulting error object is not string-convertible.
fn get_error_bytes(lua: &LuaStack) -> Option<&[u8]> {
    if lua.get_metafield(-1, c"__tostring") {
        if lua.type_at(-1) == 6 {
            // C calls `luaL_callmeta` unprotected here; an error inside `__tostring`
            // reaches LuaJIT's panic handler, which prints this line and exits 1.
            // Run it protected so the error never unwinds through Rust frames, then
            // end the process the same way.
            lua.push_value(-2);
            if lua.pcall(1, 1, 0) != 0 {
                let msg = if lua.is_string(-1) {
                    String::from_utf8_lossy(lua.bytes_at(-1)).into_owned()
                } else {
                    String::from("error object is not a string")
                };
                eprintln!("PANIC: unprotected error in call to Lua API ({msg})");
                std::process::exit(1);
            }
            lua.replace(-2);
        } else {
            lua.pop(1);
        }
    }
    if lua.is_string(-1) {
        Some(lua.bytes_at(-1))
    } else {
        None
    }
}

unsafe fn report(state: *mut State, message: *const u8) {
    // SAFETY: `state` is a live `lua_State*` and `message` is a valid format string with `%.*s`.
    unsafe {
        let lua = LuaStack::from_raw(state);
        let (text, length) = match get_error_bytes(&lua) {
            Some(bytes) => (bytes.as_ptr(), bytes.len()),
            None => (ptr::null(), 0),
        };
        if *crate::lua::converter::executor::retired::in_script
            .get()
            .cast::<bool>()
        {
            retired::fprintf(retired::stderr, message, length as i32, text);
            retired::fprintf(retired::stderr, retired::s(c"\n"));
        } else {
            crate::message::semsg_multiline_fmt(
                retired::s(c"lua_error"),
                message,
                &[
                    crate::message::FormatArg::Signed(length as i64),
                    crate::message::FormatArg::Str(text),
                ],
            );
        }
        lua.pop(1);
    }
}
use crate::script::lua_abi::ON_KEY_LUA_ROUNDTRIPS;
pub use crate::script::lua_abi::dump_lua_hotpath_stats;
static ON_KEY_LOOKUP_STATE: std::sync::atomic::AtomicPtr<State> =
    std::sync::atomic::AtomicPtr::new(ptr::null_mut());
static ON_KEY_LOOKUP_REF: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

#[inline]
fn push_cached_cfunc(
    lua: LuaStack,
    cached_state: &std::sync::atomic::AtomicPtr<State>,
    cached_ref: &std::sync::atomic::AtomicI32,
    func: SafeLuaFn,
) {
    let state = lua.as_ptr();
    let owner = cached_state.load(Ordering::Acquire);
    if owner == state {
        let ref_id = cached_ref.load(Ordering::Relaxed);
        if ref_id > 0 {
            lua.raw_geti(REGISTRY, ref_id);
            return;
        }
    }
    lua.push_cclosure(func, 0);
    if owner.is_null() {
        lua.push_value(-1);
        let ref_id = lua.ref_registry(REGISTRY);
        if ref_id > 0 {
            cached_ref.store(ref_id, Ordering::Relaxed);
            cached_state.store(state, Ordering::Release);
        }
    }
}

fn pcall_lua(lua: LuaStack, nargs: i32, mut nresults: i32) -> i32 {
    // Match upstream `nlua_pcall`: look up `debug.traceback` at entry directly so
    // non-table `_G.debug` or a throwing `__index` metamethod raises the exact Lua error.
    lua.get_field(GLOBALS, c"debug");
    lua.get_field(-1, c"traceback");
    lua.remove(-2);
    lua.insert(-2 - nargs);
    let before = lua.get_top();
    let status = lua.pcall(nargs, nresults, -2 - nargs);
    if status != 0 {
        lua.remove(-2);
    } else {
        if nresults == -1 {
            nresults = lua.get_top() - (before - nargs - 1);
        }
        lua.remove(-1 - nresults);
    }
    status
}

fn reference(lua: LuaStack, refs: &mut RefState, index: i32) -> i32 {
    lua.push_value(index);
    let reference = lua.ref_registry(REGISTRY);
    if reference > 0 {
        refs.count = refs.count.wrapping_add(1);
        retired::reovim_lua_track_ref(refs, reference, true);
    }
    reference
}
fn unreference(lua: LuaStack, refs: &mut RefState, reference: i32) {
    if reference > 0 {
        refs.count = refs.count.wrapping_sub(1);
        retired::reovim_lua_track_ref(refs, reference, false);
        lua.unref_registry(REGISTRY, reference);
    }
}
/// Duplicates an optional Lua error byte slice into an owned NUL-terminated `CString` pointer
/// for deferred delivery to `reovim_lua_luv_error_event`.
fn dup_error_cstring(bytes: Option<&[u8]>) -> *mut c_void {
    let Some(bytes) = bytes else {
        return ptr::null_mut();
    };
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::ffi::CString::new(&bytes[..end])
        .expect("prefix before first NUL cannot contain NUL")
        .into_raw()
        .cast()
}

unsafe fn fast_call(state: *mut State, nargs: i32, mut nresults: i32, flags: i32) -> i32 {
    // SAFETY: `state` is a live `lua_State*` on the main editor thread.
    unsafe {
        let lua = LuaStack::from_raw(state);
        crate::lua::converter::executor::retired::in_fast_callback
            .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let before = lua.get_top();
        let status = pcall_lua(lua, nargs, nresults);
        let result = if status != 0 {
            if status == crate::lua::converter::executor::retired::LUA_ERRMEM
                && flags & crate::lua::converter::executor::retired::LUVF_CALLBACK_NOEXIT == 0
            {
                retired::preserve_exit(retired::s(retired::E_OUTOFMEM).cast());
            }
            let text = dup_error_cstring(get_error_bytes(&lua));
            retired::queue(false, retired::nlua_luv_error_event, text, ptr::null_mut());
            lua.pop(1);
            -status
        } else {
            if nresults == -1 {
                nresults = lua.get_top() - before + nargs + 1;
            }
            nresults
        };
        crate::lua::converter::executor::retired::in_fast_callback
            .fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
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
    // SAFETY: `state` is a live worker-thread `lua_State*`.
    unsafe {
        let lua = LuaStack::from_raw(state);
        let before = lua.get_top();
        let status = lua.pcall(nargs, nresults, 0);
        if status != 0 {
            if status == crate::lua::converter::executor::retired::LUA_ERRMEM
                && flags & crate::lua::converter::executor::retired::LUVF_CALLBACK_NOEXIT == 0
            {
                {
                    retired::fprintf(
                        retired::stderr,
                        retired::s(c"%s\n"),
                        retired::s(retired::E_OUTOFMEM),
                    );
                    retired::lua_close(state);
                    retired::pthread_exit(ptr::null_mut());
                }
            }
            let err_bytes = if lua.is_string(-1) {
                Some(lua.bytes_at(-1))
            } else {
                None
            };
            retired::queue(
                true,
                retired::nlua_luv_error_event,
                dup_error_cstring(err_bytes),
                (if callback { 2 } else { 1 }) as isize as *mut c_void,
            );
            lua.pop(1);
            -status
        } else {
            if nresults == -1 {
                nresults = lua.get_top() - before + nargs + 1;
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
                encode::reovim_lua_push_value(state, argument, i32::from(special));
            }
        }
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
) {
    // SAFETY: `text` is valid for `length` bytes, `args` has `count` entries, `result` is null or
    // writable; called on the main editor thread.
    unsafe {
        if retired::check_secure() {
            if !result.is_null() {
                (*result).kind = 1;
                (*result).data.number = 0;
            }
            return;
        }
        let state = ensure_global_lstate();
        if luaL_loadbuffer(state, text, length, name) != 0 {
            report(
                state,
                retired::reovim_lua_translate(c"E5107: Lua: %.*s".as_ptr().cast()),
            );
            return;
        }
        push_values(state, args, count, special);
        let status = pcall_lua(
            LuaStack::from_raw(state),
            count,
            i32::from(!result.is_null()),
        );
        if status != 0 {
            report(
                state,
                retired::reovim_lua_translate(c"E5108: Lua: %.*s".as_ptr().cast()),
            );
            return;
        }
        if !result.is_null() {
            reovim_lua_pop_value(state, result);
        }
    }
}
/// Concatenates `prefix`, `text`, and `suffix` into an owned buffer for Lua evaluation.
fn build_command(text: &[u8], prefix: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(prefix.len() + text.len() + suffix.len());
    output.extend_from_slice(prefix);
    output.extend_from_slice(text);
    output.extend_from_slice(suffix);
    output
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
            LuaStack::from_raw(state).pop(1);
            return nil_object();
        }
        let mut dummy = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let error = if error.is_null() { &mut dummy } else { error };
        match mode {
            0 => pop_object(state, false, arena, error),
            1 => {
                let truth = lua_toboolean(state, -1) != 0;
                LuaStack::from_raw(state).pop(1);
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: truth },
                }
            }
            2 => {
                let reference = reference(
                    LuaStack::from_raw(state),
                    &mut **crate::startup::globals_retired::nlua_global_refs
                        .get()
                        .cast::<*mut crate::lua::converter::executor::RefState>(),
                    -1,
                );
                LuaStack::from_raw(state).pop(1);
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
                )
                .cast::<ApiObject>();
                for index in (0..count).rev() {
                    ptr::write(items.add(index), pop_object(state, false, arena, error));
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
    let lua = LuaStack::from_raw(state);
    match get_error_bytes(&lua) {
        Some(bytes) => {
            if !length.is_null() {
                *length = bytes.len();
            }
            bytes.as_ptr()
        }
        None => {
            if !length.is_null() {
                *length = 0;
            }
            ptr::null()
        }
    }
});
runtime!(reovim_lua_error,(_h,state:*mut State,message:*const u8)->(),{
    report(state, message)
});
runtime!(reovim_lua_pcall,(h,state:*mut State,nargs:i32,nresults:i32)->i32,{
    entry_trace::record("nlua_pcall", None);
    let _ = h;
    pcall_lua(LuaStack::from_raw(state), nargs, nresults)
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
    reference(LuaStack::from_raw(state), &mut *refs, index)
});
runtime!(reovim_lua_ref_global,(_h,state:*mut State,index:i32)->i32,{
    reference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), index)
});
runtime!(reovim_lua_unref,(_h,state:*mut State,refs:*mut RefState,ref_:i32)->(),{
    unreference(LuaStack::from_raw(state), &mut *refs, ref_)
});
runtime!(reovim_lua_unref_global,(_h,state:*mut State,ref_:i32)->(),{
    unreference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), ref_)
});
runtime!(reovim_lua_free_ref,(_h,ref_:i32)->(),{
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return;
    }
    unreference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), ref_)
});
runtime!(reovim_lua_push_ref,(h,state:*mut State,ref_:i32)->(),{
    let _ = h;
    lua_rawgeti(state, REGISTRY, ref_)
});
runtime!(reovim_lua_copy_ref,(_h,original:i32)->i32,{
    if original == -2 {
        return -2;
    }
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return -2;
    }
    lua_rawgeti(state, REGISTRY, original);
    let copy = reference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), -1);
    LuaStack::from_raw(state).pop(1);
    copy
});
runtime!(reovim_lua_new_ref_state,(_h,state:*mut State,thread:bool)->*mut RefState,{
    let refs = lua_newuserdata(state, size_of::<RefState>()).cast::<RefState>();
    ptr::write_bytes(refs.cast::<u8>(), 0, size_of::<RefState>());
    (*refs).nil = -2;
    (*refs).empty_dict = -2;
    if !thread {
        *crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>() = refs;
    }
    refs
});
fn ref_state(lua: LuaStack) -> *mut RefState {
    lua.get_field(REGISTRY, c"nlua.ref_state");
    let refs = lua.to_userdata(-1).cast();
    lua.pop(1);
    refs
}
runtime!(reovim_lua_get_ref_state,(h,state:*mut State)->*mut RefState,{
    let _ = h;
    ref_state(LuaStack::from_raw(state))
});
runtime!(reovim_lua_get_nil_ref,(h,state:*mut State)->i32,{
    let _ = h;
    (*ref_state(LuaStack::from_raw(state))).nil
});
runtime!(reovim_lua_get_empty_dict_ref,(h,state:*mut State)->i32,{
    let _ = h;
    (*ref_state(LuaStack::from_raw(state))).empty_dict
});
runtime!(reovim_lua_ref_count,(_h)->i32,{
    (**crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>()).count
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
    lua_pushboolean(state, i32::from(crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) > 0));
    1
});
pub extern "C-unwind" fn reovim_lua_deferred_safe() -> bool {
    crate::lua::converter::executor::retired::in_fast_callback
        .load(core::sync::atomic::Ordering::Relaxed)
        == 0
}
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
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return ptr::null_mut();
    }
    let top = lua_gettop(state);
    lua_rawgeti(state, REGISTRY, ref_);
    if lua_getmetatable(state, -1) == 0 {
        LuaStack::from_raw(state).pop(1);
        debug_assert_eq!(top, lua_gettop(state));
        return ptr::null_mut();
    }
    lua_getfield(state, -1, c"__call".as_ptr().cast());
    if lua_type(state, -1) != 6 {
        LuaStack::from_raw(state).pop(3);
        debug_assert_eq!(top, lua_gettop(state));
        return ptr::null_mut();
    }
    LuaStack::from_raw(state).pop(2);
    let ref_ = reference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), -1);
    let name = userfunc::reovim_user_register_luafunc(ref_);
    LuaStack::from_raw(state).pop(1);
    debug_assert_eq!(top, lua_gettop(state));
    name
});
runtime!(reovim_lua_ref_is_function,(_h,ref_:i32)->bool,{
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return false;
    }
    lua_rawgeti(state, REGISTRY, ref_);
    let result = lua_type(state, -1) == 6;
    LuaStack::from_raw(state).pop(1);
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
    exec_values(text, length, name, args, count, special, result)
});
runtime!(reovim_lua_typval_eval,(_h,text:ApiString,arg:*mut Value,result:*mut Value)->(),{
    entry_trace::record_slice("nlua_typval_eval", text.data, text.size);
    let src = if text.size == 0 || text.data.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(text.data, text.size)
    };
    let output = build_command(src, b"local _A=select(1,...) return (", b")");
    exec_values(
        output.as_ptr(),
        output.len(),
        c"luaeval()".as_ptr().cast(),
        arg,
        1,
        true,
        result,
    );
});
runtime!(reovim_lua_typval_call,(_h,text:*const u8,length:usize,args:*mut Value,count:i32,result:*mut Value)->(),{
    entry_trace::record_slice("nlua_typval_call", text, length);
    let src = if length == 0 || text.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(text, length)
    };
    let output = build_command(src, b"return ", b"(...)");
    exec_values(
        output.as_ptr(),
        output.len(),
        c"v:lua".as_ptr().cast(),
        args,
        count,
        false,
        result,
    );
});
runtime!(reovim_lua_typval_callable,(_h,ref_:i32,count:i32,args:*mut Value,result:*mut Value)->i32,{
    entry_trace::record("nlua_typval_callable", None);
    let state = ensure_global_lstate();
    lua_rawgeti(state, REGISTRY, ref_);
    push_values(state, args, count, false);
    if pcall_lua(LuaStack::from_raw(state), count, 1) != 0 {
        report(
            state,
            retired::reovim_lua_translate(c"Lua callback: %.*s".as_ptr().cast()),
        );
        return crate::lua::converter::executor::retired::FCERR_OTHER;
    }
    reovim_lua_pop_value(state, result);
    crate::lua::converter::executor::retired::FCERR_NONE
});
runtime!(reovim_lua_pop_retval,(_h,state:*mut State,mode:i32,arena:*mut Arena,before:i32,error:*mut ApiError)->ApiObject,{
    pop_result(state, mode, arena, before, error)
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
    if luaL_loadbuffer(state, text.data, text.size, name) != 0 {
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_VALIDATION, length, text);
        return nil_object();
    }
    for index in 0..args.size {
        push_object(state, args.items.add(index), 0);
    }
    if pcall_lua(LuaStack::from_raw(state), args.size as i32, 1) != 0 {
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_EXCEPTION, length, text);
        return nil_object();
    }
    pop_result(state, mode, arena, top, error)
});
runtime!(reovim_lua_call_ref_ctx,(_h,fast:bool,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    entry_trace::record_cstr(if fast { "nlua_call_ref_ctx" } else { "nlua_call_ref" }, name);
    let state = ensure_global_lstate();
    let top = lua_gettop(state);
    lua_rawgeti(state, REGISTRY, ref_);
    let mut nargs = args.size as i32;
    if !name.is_null() {
        lua_pushstring(state, name);
        nargs += 1;
    }
    for index in 0..args.size {
        push_object(state, args.items.add(index), 0);
    }
    let _diag_hook_guard = if args.size == 1
        && name.is_null()
        && (*args.items).kind == 6
        && crate::lua::diagnostic_store::has_diag_changed_hook()
    {
        crate::lua::diagnostic_store::maybe_inject_diag_changed_data(
            LuaStack::from_raw(state),
            lua_gettop(state),
        );
        Some(crate::lua::diagnostic_store::suspend_diag_changed_hook())
    } else {
        None
    };
    let nresults = if mode == 3 { -1 } else { 1 };
    if fast {
        if fast_call(state, nargs, nresults, -1) < 0 {
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, super::ERROR_EXCEPTION, c"fast context failure".as_ptr().cast());
            return nil_object();
        }
    } else if pcall_lua(LuaStack::from_raw(state), nargs, nresults) != 0 {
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
    reovim_lua_call_ref_ctx(false, ref_, name, args, mode, arena, error)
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
    let callback = reference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), 1);
    retired::queue(false, retired::nlua_schedule_event, callback as isize as *mut c_void, (*crate::startup::globals_retired::ui_event_ns_id.get().cast_const().cast::<u32>()) as isize as *mut c_void);
    lua_pushnil(state);
    2
});
runtime!(reovim_lua_schedule_event,(_h,args:*mut *mut c_void)->(),{
    entry_trace::record("nlua_schedule_event", None);
    let callback = *args as isize as i32;
    let namespace = *args.add(1) as usize as u32;
    let state = ensure_global_lstate();
    lua_rawgeti(state, REGISTRY, callback);
    unreference(LuaStack::from_raw(state), &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), callback);
    let expression = reovim_base::editor_globals::expr_map_lock();
    let textlock = *crate::startup::globals_retired::textlock.get().cast::<i32>();
    if namespace > 0 {
        reovim_base::editor_globals::set_expr_map_lock(0);
        *crate::startup::globals_retired::textlock.get().cast::<i32>() = 0;
    }
    if pcall_lua(LuaStack::from_raw(state), 0, 0) != 0 {
        report(
            state,
            retired::reovim_lua_translate(c"vim.schedule callback: %.*s".as_ptr().cast()),
        );
        retired::ui_remove_cb(namespace, true);
    }
    reovim_base::editor_globals::set_expr_map_lock(expression);
    *crate::startup::globals_retired::textlock.get().cast::<i32>() = textlock;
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
        if *crate::startup::globals_retired::nlua_disable_preload.get().cast_const().cast::<bool>()
            && !standalone
            && std::ffi::CStr::from_ptr(module.name.cast()).to_bytes() == b"vim.inspect"
        {
            break;
        }
    }
    LuaStack::from_raw(state).pop(2);
    lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
    lua_pushstring(state, c"vim._init_packages".as_ptr().cast());
    if pcall_lua(LuaStack::from_raw(state), 1, 0) != 0 {
        retired::fprintf(retired::stderr, retired::s(c"%s\n"), lua_tolstring(state, -1, ptr::null_mut()));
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
    *status = pcall_lua(LuaStack::from_raw(state), 0, -1);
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
    if crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) != 0 {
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
            LuaStack::from_raw(state).pop(1);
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
    let timer = reovim_base::allocation::ops::malloc(crate::lua::converter::executor::retired::TIME_WATCHER_SIZE);
    retired::time_watcher_init(retired::main_loop_at(0), timer, ptr::null_mut());
    *timer.byte_add(crate::lua::converter::executor::retired::TIME_WATCHER_EVENTS).cast::<*mut c_void>() = ptr::null_mut();
    retired::time_watcher_start(timer, core::mem::transmute::<retired::TimeCallback, crate::event::watchers::TimeCallback>(retired::dummy_timer_due_cb), interval as u64, interval as u64);
    let mut status = 0;
    let mut callback = false;
    let mut results = 0;
    retired::ui_flush();
    let mut remaining = timeout;
    let mut before = if remaining > 0 { retired::os_hrtime() } else { 0 };
    while !(*crate::startup::globals_retired::got_int.get().cast::<bool>()
        || (callable
            && reovim_lua_wait_condition(state, &mut status, &mut callback, &mut results)))
    {
        if !events.is_null() && !retired::multiqueue_empty(events.cast()) {
            retired::multiqueue_process_events(events.cast());
        } else {
            let _ = retired::loop_poll_events(retired::main_loop_at(0), remaining);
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
    retired::time_watcher_close(timer, Some(core::mem::transmute::<retired::TimeCallback, crate::event::watchers::TimeCallback>(retired::dummy_timer_close_cb)));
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
    if *crate::startup::globals_retired::got_int.get().cast::<bool>() {
        *crate::startup::globals_retired::got_int.get().cast::<bool>() = false;
        retired::vgetc();
        lua_pushinteger(state, -2);
    } else {
        lua_pushinteger(state, -1);
    }
    2
});
runtime!(reovim_lua_timer_close,(_h,timer:*mut c_void,_data:*mut c_void)->(),{
    reovim_base::allocation::ops::free(timer);
});
runtime!(reovim_lua_timer_due,(_h,timer:*mut c_void,_data:*mut c_void)->(),{
    if *retired::main_loop_at(retired::LOOP_CLOSING).cast::<bool>() {
        retired::time_watcher_stop(timer);
        retired::time_watcher_close(timer, Some(core::mem::transmute::<retired::TimeCallback, crate::event::watchers::TimeCallback>(retired::dummy_timer_close_cb)));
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
    let items = allocation::reovim_xrealloc(
        ptr::null_mut(),
        8 * core::mem::size_of::<PrintChunk>(),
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
    { let nil: ApiObject = core::mem::zeroed(); crate::message::reovim_msg_multihl(nil, ptr::read((&mut message as *mut PrintMessage).cast()), retired::s(c"lua_print"), true, false, ptr::null_mut(), &mut clear); }
});
runtime!(reovim_lua_print,(h,state:*mut State)->i32,{
    let count = lua_gettop(state);
    lua_getfield(state, GLOBALS, c"tostring".as_ptr().cast());
    let mut error = ptr::null();
    let mut error_length = 0;
    let mut message = core::mem::MaybeUninit::<crate::garray::GArray>::uninit();
    crate::garray::reovim_ga_init(message.as_mut_ptr(), 1, 80);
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
        crate::garray::reovim_ga_concat_len(message, text, length);
        if index < count {
            crate::garray::reovim_ga_append(message, b' ');
        }
        LuaStack::from_raw(state).pop(1);
        index += 1;
    }
    if index <= count {
        crate::garray::reovim_ga_clear(message);
        let buffer = allocation::reovim_xmalloc(crate::lua::converter::executor::retired::IOSIZE).cast::<u8>();
        let length = { let __sl = if error.is_null() || error_length == 0 { String::new() } else { String::from_utf8_lossy(core::slice::from_raw_parts(error, error_length)).into_owned() }; let __m = format!("E5114: Converting print argument #{index}: {__sl}"); crate::message::copy_bytes_to_buf(buffer, crate::lua::converter::executor::retired::IOSIZE, __m.as_bytes()) };
        lua_pushlstring(state, buffer, length);
        reovim_base::allocation::ops::free(buffer.cast());
        return lua_error(state);
    }
    crate::garray::reovim_ga_append(message, 0);
    lua_getfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    let thread = lua_toboolean(state, -1) != 0;
    LuaStack::from_raw(state).pop(1);
    if thread || crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) != 0 {
        retired::queue(thread, retired::nlua_print_event, (*message).data.cast(), (*message).len as isize as *mut c_void);
    } else {
        let mut args = [
            (*message).data.cast(),
            (*message).len as isize as *mut c_void,
        ];
        reovim_lua_print_event(args.as_mut_ptr());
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
    LuaStack::from_raw(state).pop(2);
    reovim_lua_push_ref(state, *crate::lua::converter::executor::retired::require_ref.get().cast::<i32>());
    lua_insert(state, 1);
    if (*crate::startup::globals_retired::time_fd.get().cast_const().cast::<*mut core::ffi::c_void>()).is_null() {
        lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
        if lua_iscfunction(state, -1) != 0
            && lua_tocfunction(state, -1).map(|function| function as usize)
                == Some(retired::nlua_require as *const () as usize)
        {
            lua_pushvalue(state, 1);
            lua_setfield(state, GLOBALS, c"require".as_ptr().cast());
        }
        LuaStack::from_raw(state).pop(1);
        lua_call(state, 1, 1);
        return 1;
    }
    let mut relative = 0;
    let mut start = 0;
    retired::time_push(&mut relative, &mut start);
    let status = lua_pcall(state, 1, 1, 0);
    if status == 0 {
        { let __buf = crate::startup::globals_retired::IObuff.get().cast::<u8>(); crate::message::format_to_buf(__buf, retired::IOSIZE, retired::s(c"require('%s')"), &[crate::message::FormatArg::Str(name)]); retired::time_msg(__buf, &start); }
    }
    retired::time_pop(relative);
    if status == 0 { 1 } else { lua_error(state) }
});

mod embedded_stdlib {
    include!(concat!(env!("OUT_DIR"), "/embedded_stdlib.rs"));
}

/// Pure Safe Rust relative-path resolver for embedded Lua stdlib files under `$VIMRUNTIME`.
pub fn embedded_stdlib_rel_path<'a>(vimruntime: &str, path: &'a str) -> Option<&'a str> {
    let rt_str = vimruntime.trim_end_matches('/');
    if rt_str.is_empty() || !path.starts_with(rt_str) {
        return None;
    }
    let rest = &path[rt_str.len()..];
    if !rest.starts_with('/') {
        return None;
    }
    Some(rest.trim_start_matches('/'))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn try_load_embedded_stdlib(lua: LuaStack, path_bytes: &[u8]) -> bool {
    if embedded_stdlib::EMBEDDED_STDLIB.is_empty() {
        return false;
    }
    // SAFETY: `nlua_disable_preload` is a live process-wide bool global.
    let preload_disabled = unsafe {
        *crate::startup::globals_retired::nlua_disable_preload
            .get()
            .cast_const()
            .cast::<bool>()
    };
    if preload_disabled {
        return false;
    }
    let Ok(path_str) = core::str::from_utf8(path_bytes) else {
        return false;
    };
    let Ok(rt_raw) = std::env::var("VIMRUNTIME") else {
        return false;
    };
    let Some(rel) = embedded_stdlib_rel_path(&rt_raw, path_str) else {
        return false;
    };
    let Ok(idx) = embedded_stdlib::EMBEDDED_STDLIB.binary_search_by_key(&rel, |e| e.rel_path)
    else {
        return false;
    };
    let entry = &embedded_stdlib::EMBEDDED_STDLIB[idx];
    // v0.4.1 #21: Read disk file and verify exact length + FNV-1a 64-bit hash so both
    // same-length local edits and unreadable (chmod 0000) files fall back to standard loadfile.
    let Ok(disk_bytes) = std::fs::read(path_str) else {
        return false;
    };
    if disk_bytes.len() != entry.src_len || fnv1a_64(&disk_bytes) != entry.src_hash {
        return false;
    }
    let mut chunk_name = Vec::with_capacity(path_bytes.len() + 2);
    chunk_name.push(b'@');
    chunk_name.extend_from_slice(path_bytes);
    let Ok(chunk_cstr) = std::ffi::CString::new(chunk_name) else {
        return false;
    };
    if lua.load_buffer(entry.bytecode, &chunk_cstr) != 0 {
        lua.pop(1);
        return false;
    }
    true
}

extern "C-unwind" fn rvim_load_embedded_stdlib(lua: LuaStack) -> i32 {
    let path_bytes = lua.bytes_at(1).to_vec();
    if path_bytes.is_empty() {
        return 0;
    }
    i32::from(try_load_embedded_stdlib(lua, &path_bytes))
}

#[repr(C, align(16))]
struct StreamStorage([core::mem::MaybeUninit<u8>; 256]);
runtime!(reovim_lua_exec_file,(h,path:*const u8)->bool,{
    entry_trace::record_cstr("nlua_exec_file", path);
    let state = ensure_global_lstate();
    let path_bytes = std::ffi::CStr::from_ptr(path.cast()).to_bytes();
    if path_bytes != b"-" && try_load_embedded_stdlib(LuaStack::from_raw(state), path_bytes) {
        if pcall_lua(LuaStack::from_raw(state), 0, 0) != 0 {
            reovim_lua_error(
                state,
                retired::reovim_lua_translate(c"E5113: Lua chunk: %.*s".as_ptr().cast()));
            return false;
        }
        return true;
    }
    if path_bytes != b"-" {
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
            allocation::reovim_xrealloc(ptr::null_mut(), capacity).cast::<u8>();
        loop {
            if *crate::startup::globals_retired::got_int.get().cast::<bool>() {
                entry_file_close(file, false);
                reovim_base::allocation::ops::free(data.cast());
                return false;
            }
            let read = entry_file_read(file, crate::startup::globals_retired::IObuff.get().cast::<u8>(), 64);
            if read < 0 {
                entry_file_close(file, false);
                reovim_base::allocation::ops::free(data.cast());
                return false;
            }
            if read > 0 {
                let read = read as usize;
                if length + read > capacity {
                    capacity = (length + read).next_power_of_two();
                    data = allocation::reovim_xrealloc(data.cast(), capacity).cast();
                }
                ptr::copy_nonoverlapping(crate::startup::globals_retired::IObuff.get().cast::<u8>(), data.add(length), read);
                length += read;
            }
            if read < 64 {
                break;
            }
        }
        if length == capacity {
            capacity *= 2;
            data = allocation::reovim_xrealloc(data.cast(), capacity).cast();
        }
        *data.add(length) = 0;
        entry_file_close(file, false);
        lua_getfield(state, GLOBALS, c"loadstring".as_ptr().cast());
        lua_pushstring(state, data);
        reovim_base::allocation::ops::free(data.cast());
    }
    if pcall_lua(LuaStack::from_raw(state), 1, 2) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5111: Lua: %.*s".as_ptr().cast()));
        return false;
    }
    if lua_type(state, -2) == NIL {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5112: Lua chunk: %.*s".as_ptr().cast()));
        LuaStack::from_raw(state).pop(1);
        return false;
    }
    LuaStack::from_raw(state).pop(1);
    if pcall_lua(LuaStack::from_raw(state), 0, 0) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5113: Lua chunk: %.*s".as_ptr().cast()));
        return false;
    }
    true
});
runtime!(reovim_lua_exec_ga,(h,array:*mut crate::garray::GArray,name:*const u8)->(),{
    entry_trace::record_cstr("nlua_exec_ga", name);
    let code = crate::garray::reovim_ga_concat_strings(array, c"\n".as_ptr().cast());
    reovim_lua_typval_exec(
        code,
        crate::garray::string_len(code),
        name,
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut());
    reovim_base::allocation::ops::free(code.cast());
});
runtime!(reovim_lua_ex_lua,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    entry_trace::record_cstr("ex_lua", (*command).arg);
    if *(*command).arg == 0 {
        if (*command).address_count > 0 {
            retired::cmd_source_buffer(command.cast(), true);
        } else {
            retired::emsg((&raw const crate::startup::globals_retired::e_argreq).cast());
        }
        return;
    }
    let mut length = 0;
    let mut code = retired::script_get(command.cast(), &mut length);
    if (*command).skip != 0 || code.is_null() {
        reovim_base::allocation::ops::free(code.cast());
        return;
    }
    if (*command).index == crate::lua::converter::executor::retired::CMD_equal || *code == b'=' {
        let off = usize::from((*command).index != crate::lua::converter::executor::retired::CMD_equal);
        length += c"vim._print(true, )".to_bytes().len() - off;
        let replacement = allocation::reovim_xmallocz(length).cast::<u8>();
        crate::message::format_to_buf(replacement, length + 1, retired::s(c"vim._print(true, %s)"), &[crate::message::FormatArg::Str(code.add(off))]);
        reovim_base::allocation::ops::free(code.cast());
        code = replacement;
    }
    reovim_lua_typval_exec(
        code,
        length,
        c":lua".as_ptr().cast(),
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut());
    reovim_base::allocation::ops::free(code.cast());
});
runtime!(reovim_lua_ex_luafile,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    reovim_lua_exec_file((*command).arg);
});
runtime!(reovim_lua_user_expand,(h,expansion:*mut c_void,result:*mut Value)->(),{
    entry_trace::record("nlua_user_expand", None);
    let state = ensure_global_lstate();
    reovim_lua_push_ref(state, *expansion.byte_add(crate::lua::converter::executor::retired::XP_LUAREF).cast::<i32>());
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
    if pcall_lua(LuaStack::from_raw(state), 3, 1) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5108: Lua function: %.*s".as_ptr().cast()));
        return;
    }
    reovim_lua_pop_value(state, result);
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
    if pcall_lua(LuaStack::from_raw(state), 1, 2) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"vim._expand_pat: %.*s".as_ptr().cast()));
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
    let prefix = converter_retired::entry_nlua_pop_integer(state, &mut arena, &mut error) as isize;
    let mut success = false;
    if error.kind == super::ERROR_NONE && prefix <= length {
        let completions = reovim_lua_pop_array(state, &mut arena, &mut error);
        if error.kind == super::ERROR_NONE {
            crate::garray::reovim_ga_clear(crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>());
            crate::garray::reovim_ga_init(
                crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>(),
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
                    allocation::reovim_xmallocz(text.size).cast::<u8>();
                ptr::copy_nonoverlapping(text.data, allocation, text.size);
                crate::garray::reovim_ga_grow(crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>(), 1);
                let array = &mut *crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>();
                *array.data.cast::<*mut u8>().add(array.len as usize) = allocation;
                array.len += 1;
            }
            if success {
                *pattern = (*pattern).offset(prefix);
            }
        }
        let memory = allocation::reovim_arena_finish(&mut arena);
        allocation::reovim_arena_mem_free(memory);
    }
    if !success {
        crate::garray::reovim_ga_clear(crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>());
    }
});
runtime!(reovim_lua_expand_get_matches,(_h,count:*mut i32,results:*mut *mut *mut u8)->i32,{
    *results = (*crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>()).data.cast();
    *count = (*crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>()).len;
    ptr::write(
        crate::lua::converter::executor::retired::expand_result_array.get().cast::<crate::garray::GArray>(),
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
            )
            .cast()
        },
    };
    for index in 0..count {
        lua_pushvalue(state, index + 3);
        let value = reovim_lua_pop_object(state, false, &mut arena, &mut error);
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
                reovim_lua_push_object(state, &mut result, 0);
                allocation::reovim_arena_mem_free(memory);
            }
        } else if !retired::rpc_send_event(channel, name, args) {
            reovim_api_indirect_reovim_lua_invalid_channel(&mut error, channel);
        }
    }
    let memory = allocation::reovim_arena_finish(&mut arena);
    allocation::reovim_arena_mem_free(memory);
    if error.kind != super::ERROR_NONE {
        lua_pushstring(state, error.message);
        reovim_api_direct_api_clear_error(&mut error);
        return lua_error(state);
    }
    i32::from(request)
});
runtime!(reovim_lua_rpcnotify,(h,state:*mut State)->i32,{
    reovim_lua_rpc(state, false)
});
runtime!(reovim_lua_rpcrequest,(h,state:*mut State)->i32,{
    if !reovim_lua_deferred_safe() {
        return luaL_error(state, retired::E_FAST_API_DISABLED.as_ptr().cast(), c"rpcrequest".as_ptr());
    }
    reovim_lua_rpc(state, true)
});
/// Pushes `vim._on_key`; raises a Lua error if it is missing or not a function.
///
/// # Safety
/// Only called by `lua_pcall`, which passes a valid `LuaStack`.
extern "C-unwind" fn on_key_lookup(lua: LuaStack) -> i32 {
    lua.get_field(GLOBALS, c"vim");
    lua.get_field(-1, c"_on_key");
    lua.check_type(-1, 6);
    1
}
runtime!(reovim_lua_execute_on_key,(h,key:i32,typed:*mut u8)->bool,{
    if *crate::lua::converter::executor::retired::reovim_lua_key_recursive.get().cast::<bool>() {
        return false;
    }
    entry_trace::record("nlua_execute_on_key", None);
    ON_KEY_LUA_ROUNDTRIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *crate::lua::converter::executor::retired::reovim_lua_key_recursive.get().cast::<bool>() = true;
    let mut buffer = [0u8; 67];
    let length = retired::special_to_buf(key, reovim_base::editor_globals::mod_mask(), false, buffer.as_mut_ptr()) as usize;
    retired::vim_unescape_ks(typed);
    let state = ensure_global_lstate();
    // Look `_G.vim` up on every key, as upstream: a plugin may replace `_G.vim`.
    // Cache the static lookup closure in the registry to avoid a GC closure alloc per key.
    push_cached_cfunc(
        LuaStack::from_raw(state),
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
    let interrupted = *crate::startup::globals_retired::got_int.get().cast::<bool>();
    *crate::startup::globals_retired::got_int.get().cast::<bool>() = false;
    let mut discard = false;
    if lua_pcall(state, 2, 1, 0) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"vim.on_key() callbacks: %.*s".as_ptr().cast()));
    } else {
        if lua_type(state, -1) == BOOLEAN {
            discard = lua_toboolean(state, -1) != 0;
        }
        LuaStack::from_raw(state).pop(1);
    }
    *crate::startup::globals_retired::got_int.get().cast::<bool>() |= interrupted;
    *crate::lua::converter::executor::retired::reovim_lua_key_recursive.get().cast::<bool>() = false;
    discard
});
runtime!(reovim_lua_init_defaults,(_h)->(),{
    entry_trace::record("nlua_init_defaults", None);
    let state = ensure_global_lstate();
    lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
    lua_pushstring(state, c"vim._core.defaults".as_ptr().cast());
    if pcall_lua(LuaStack::from_raw(state), 1, 0) != 0 {
        retired::fprintf(retired::stderr, retired::s(c"%s\n"), lua_tolstring(state, -1, ptr::null_mut()));
    }
});

runtime!(reovim_lua_viml_fast,(_h,name:*const u8)->bool,{
    let definition = retired::find_internal_func(name);
    !definition.is_null() && *definition.byte_add(crate::lua::converter::executor::retired::EVAL_FUNC_FAST).cast::<bool>()
});
#[repr(C, align(16))]
struct TryStorage([core::mem::MaybeUninit<u8>; 128]);
runtime!(reovim_lua_call,(h,state:*mut State)->i32,{
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut length = 0;
    let name = luaL_checklstring(state, 1, &mut length);
    if crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) != 0
        && !reovim_lua_viml_fast(name)
    {
        let capacity = crate::garray::string_len(name).min(100)
            + c"Vimscript function \"\"".to_bytes().len()
            + 1;
        crate::message::format_to_buf(crate::startup::globals_retired::IObuff.get().cast::<u8>(), capacity, retired::s(c"Vimscript function \"%s\""), &[crate::message::FormatArg::Str(name)]);
        return luaL_error(state, retired::E_FAST_API_DISABLED.as_ptr().cast(), crate::startup::globals_retired::IObuff.get().cast::<u8>());
    }
    let count = lua_gettop(state) - 1;
    if count == 0 && length == 6 && core::slice::from_raw_parts(name, 6) == b"getcwd" {
        let mut cwd = core::mem::MaybeUninit::<[u8; 4096]>::uninit();
        let (ptr, len) = crate::value::fs::getcwd_current(cwd.as_mut_ptr().cast(), 4096);
        lua_pushlstring(state, ptr, len);
        return 1;
    }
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
                    if !reovim_lua_pop_value(state, dst) {
                        reovim_api_indirect_reovim_lua_argument_conversion_error(&mut error, converted + 1);
                        break;
                    }
                }
            }
            _ => {
                lua_pushvalue(state, slot);
                if !reovim_lua_pop_value(state, dst) {
                    reovim_api_indirect_reovim_lua_argument_conversion_error(&mut error, converted + 1);
                    break;
                }
            }
        }
        converted += 1;
    }
    if error.kind == super::ERROR_NONE {
        *crate::startup::globals_retired::force_abort.get().cast::<bool>() = false;
        *crate::startup::globals_retired::suppress_errthrow.get().cast::<bool>() = false;
        *crate::startup::globals_retired::did_throw.get().cast::<bool>() = false;
        *crate::startup::globals_retired::did_emsg.get().cast::<i32>() = 0;
        let mut result = Value {
            kind: 1,
            lock: 0,
            data: crate::value::Payload { number: 0 },
        };
        let saved = reovim_api_indirect_reovim_lua_context();
        let mut tried = TryStorage([core::mem::MaybeUninit::uninit(); 128]);
        reovim_api_indirect_reovim_lua_try_enter(tried.0.as_mut_ptr().cast());
        struct CallCleanup {
            tried: *mut c_void,
            error: *mut ApiError,
            saved: crate::value::expression::evaluator::parser::ScriptContext,
            armed: bool,
        }
        impl Drop for CallCleanup {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                // SAFETY: Unwind-only cleanup popping the stack-allocated `TryStorage` and restoring `current_sctx`.
                unsafe {
                    reovim_api_indirect_reovim_lua_try_leave(self.tried, self.error);
                    ptr::write(
                        crate::startup::globals_retired::current_sctx.get()
                            .cast::<crate::value::expression::evaluator::parser::ScriptContext>(),
                        self.saved,
                    );
                }
            }
        }
        let mut call_cleanup = CallCleanup {
            tried: tried.0.as_mut_ptr().cast(),
            error: &mut error,
            saved,
            armed: true,
        };
        let direct_ok = length > 0
            && (*name).is_ascii_lowercase()
            && crate::value::expression::evaluator::reovim_call_internal_func(
                name,
                count,
                args,
                &mut result,
            ) == 5;
        if !direct_ok {
            let mut execution = crate::value::expression::evaluator::FuncExec::evaluated();
            execution.firstline = *(*crate::startup::globals_retired::curwin.get().cast_const().cast::<*mut c_void>()).cast::<u8>().add(retired::WIN_CURSOR_LNUM).cast::<i32>();
            execution.lastline = execution.firstline;
            userfunc::reovim_user_call_func(
                name,
                length as i32,
                &mut result,
                count,
                args,
                &mut execution,
            );
        }
        call_cleanup.armed = false;
        reovim_api_indirect_reovim_lua_try_leave(tried.0.as_mut_ptr().cast(), &mut error);
        ptr::write(
            crate::startup::globals_retired::current_sctx.get()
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
                    encode::reovim_lua_push_value(state, &mut result, 0);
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
    let lua = LuaStack::from_raw(state);
    crate::lua::rvim_git::register(lua);
    crate::lua::diagnostic_store::register(lua);
    let refs = reovim_lua_new_ref_state(state, thread);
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
    (*refs).nil = reference(lua, &mut *refs, -1);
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
    (*refs).empty_dict = reference(lua, &mut *refs, -1);
    lua_pushvalue(state, -1);
    lua_setfield(state, REGISTRY, c"mpack.empty_dict".as_ptr().cast());
    lua_setfield(state, -2, c"_empty_dict_mt".as_ptr().cast());
    if !standalone {
        if thread {
            retired::luv_set_callback(lua, Some(retired::nlua_luv_thread_cb_cfpcall));
            retired::luv_set_thread(lua, Some(retired::nlua_luv_thread_cfpcall));
            retired::luv_set_cthread(lua, Some(retired::nlua_luv_thread_cfcpcall));
        } else {
            retired::luv_set_loop(lua, retired::main_loop_at(retired::LOOP_UV));
            retired::luv_set_callback(lua, Some(retired::nlua_fast_cfpcall));
        }
    }
    retired::luaopen_luv(lua);
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"uv".as_ptr().cast());
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"loop".as_ptr().cast());
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"luv".as_ptr().cast());
    LuaStack::from_raw(state).pop(3);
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
    LuaStack::from_raw(state).pop(1);
    if cfg!(windows) {
        lua_getfield(state, GLOBALS, c"os".as_ptr().cast());
        register_function(state, -2, c"getenv".as_ptr().cast(), retired::reovim_lua_getenv_callback);
        LuaStack::from_raw(state).pop(1);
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
    reovim_lua_common_vim_init(state, false, false);
    if !(*crate::startup::globals_retired::time_fd.get().cast_const().cast::<*mut core::ffi::c_void>()).is_null() {
        lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
        *crate::lua::converter::executor::retired::require_ref.get().cast::<i32>() = reovim_lua_ref_global(state, -1);
        LuaStack::from_raw(state).pop(1);
        register_function(
            state,
            GLOBALS,
            c"require".as_ptr().cast(),
            retired::nlua_require,
        );
    }
    retired::nlua_treesitter_init(state);
    super::stdlib::reovim_lua_std_add_stdlib(state, false);
    #[cfg(feature = "selftest")]
    register_function(state, -2, c"_rvi_selftest".as_ptr().cast(), crate::api::selftest::nlua_rvi_selftest);
    let lua = LuaStack::from_raw(state);
    crate::lua::rvim_explorer::register_on_vim(lua);
    crate::lua::rvim_whichkey::register_on_vim(lua);
    super::treesitter::highlight::register_on_vim(lua);
    let lua = LuaStack::from_raw(state);
    lua.get_field(-1, c"rvim");
    if lua.type_at(-1) == TABLE {
        lua.push_cclosure(rvim_load_embedded_stdlib, 0);
        lua.set_field(-2, c"load_embedded_stdlib");
    }
    lua.pop(1);
    lua_setfield(state, GLOBALS, c"vim".as_ptr().cast());
    reovim_lua_init_packages(state, false)
});
runtime!(reovim_lua_init_state,(h,thread:bool)->*mut State,{
    if !*crate::lua::converter::executor::retired::in_script.get().cast::<bool>() && retired::reovim_lua_main_thread_current() {
        crate::runtime::reovim_runtime_search_path_validate();
    }
    let state = luaL_newstate();
    luaL_openlibs(state);
    if !*crate::lua::converter::executor::retired::in_script.get().cast::<bool>() {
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
    reovim_lua_common_vim_init(state, thread, *crate::lua::converter::executor::retired::in_script.get().cast::<bool>());
    super::stdlib::reovim_lua_std_add_stdlib(state, true);
    if !*crate::lua::converter::executor::retired::in_script.get().cast::<bool>() {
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
    reovim_lua_init_packages(state, *crate::lua::converter::executor::retired::in_script.get().cast::<bool>());
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
    lua_setfield(state, -2, c"vim".as_ptr().cast());
    LuaStack::from_raw(state).pop(2);
    state
});
runtime!(reovim_lua_thread_acquire_vm,(h)->*mut State,{
    reovim_lua_init_state(true)
});
runtime!(reovim_lua_common_free_all_mem,(h,state:*mut State)->(),{
    let lua = LuaStack::from_raw(state);
    let refs = reovim_lua_get_ref_state(state);
    unreference(lua, &mut *refs, (*refs).nil);
    unreference(lua, &mut *refs, (*refs).empty_dict);
    if !TRACK_REFS.is_null() {
        if (*refs).count != 0 {
            retired::fprintf(retired::stderr, retired::s(c"%d lua references were leaked!"), (*refs).count);
        }
        if *TRACK_REFS {
            retired::reovim_lua_finish_ref_tracking(refs);
        }
    }
    lua_close(state);
});
runtime!(reovim_lua_free_all_mem,(h)->(),{
    if (*crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>()).is_null() {
        return;
    }
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    reovim_lua_unref_global(state, *crate::lua::converter::executor::retired::require_ref.get().cast::<i32>());
    reovim_lua_common_free_all_mem(state);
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
        retired::fputs(
            retired::reovim_lua_translate(
                c"E970: Failed to initialize Lua interpreter\n"
                    .as_ptr()
                    .cast(),
            ),
            retired::stderr,
        );
        retired::os_exit(1);
    }
    luaL_openlibs(state);
    if !reovim_lua_state_init(state) {
        retired::fputs(
            retired::reovim_lua_translate(
                c"E970: Failed to initialize builtin Lua modules\n"
                    .as_ptr()
                    .cast(),
            ),
            retired::stderr,
        );
        if EXIT_FREE {
            reovim_lua_common_free_all_mem(state);
        }
        retired::os_exit(1);
    }
    retired::reovim_lua_set_thread_callbacks();
    *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>() = state;
    *crate::lua::converter::executor::retired::active_lstate.get().cast::<*mut crate::lua::converter::State>() = state;
    retired::reovim_lua_record_main_thread();
    reovim_lua_init_argv(state, args, count, arg0);
});

runtime!(reovim_lua_set_sctx,(_h,current:*mut crate::value::expression::evaluator::parser::ScriptContext)->(),{
    if !retired::script_is_lua((*current).id) {
        return;
    }
    (*current).line = 0;
    if *crate::startup::globals_retired::p_verbose.get().cast_const().cast::<i64>() <= 0 {
        return;
    }
    let state = *crate::lua::converter::executor::retired::active_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return;
    }
    let info = allocation::reovim_xmalloc(crate::lua::converter::executor::retired::LUA_DEBUG_SIZE);
    let mut level = 1;
    loop {
        if lua_getstack(state, level, info) != 1
            || lua_getinfo(state, c"nSl".as_ptr().cast(), info) == 0
        {
            reovim_base::allocation::ops::free(info);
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
        reovim_base::allocation::ops::free(path.cast());
    } else {
        let script = retired::new_script_item(path, &mut id);
        *script.byte_add(crate::lua::converter::executor::retired::SCRIPT_LUA).cast::<bool>() = true;
    }
    (*current).id = id;
    (*current).sequence = -1;
    (*current).line = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_LINE).cast::<i32>();
    reovim_base::allocation::ops::free(info);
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
            reovim_base::editor_globals::set_ui_refresh_cmdheight(enabled);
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
        LuaStack::from_raw(state).pop(1);
    }
    if !any {
        return luaL_error(
            state,
            c"opts table must contain at least one 'true' ext_widget"
                .as_ptr()
                .cast(),
        );
    }
    let callback = reovim_lua_ref_global(state, 3);
    retired::ui_add_cb(namespace, callback, widgets.as_mut_ptr());
    reovim_base::editor_globals::set_ui_refresh_cmdheight(true);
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
    LuaStack::from_raw(state).pop(2);
    luaL_checktype(state, -1, BOOLEAN);
    let all = lua_toboolean(state, -1) != 0;
    LuaStack::from_raw(state).pop(1);
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let pattern = reovim_lua_pop_array(state, ptr::null_mut(), &mut error);
    if error.kind != super::ERROR_NONE {
        luaL_where(state, 1);
        lua_pushstring(state, error.message);
        reovim_api_direct_api_clear_error(&mut error);
        lua_concat(state, 2);
        return lua_error(state);
    }
    let result = crate::runtime::named::reovim_runtime_get_named_thread(is_lua, pattern, all);
    reovim_lua_push_array(state, result, 1);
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
        crate::message::semsg_multiline_fmt(retired::s(c"lua_error"), format.as_ptr().cast(), &[crate::message::FormatArg::Str(text)]);
    }
    if !text.is_null() {
        drop(std::ffi::CString::from_raw(text.cast()));
    }
});
runtime!(reovim_lua_run_script,(h,args:*mut *mut u8,count:i32,arg0:i32)->!,{
    *crate::lua::converter::executor::retired::in_script.get().cast::<bool>() = true;
    *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>() = reovim_lua_init_state(false);
    retired::reovim_lua_set_thread_callbacks();
    reovim_lua_init_argv(*crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>(), args, count, arg0);
    let success = reovim_lua_exec_file(*args.offset(arg0 as isize - 1));
    if EXIT_FREE {
        reovim_lua_free_all_mem();
    }
    retired::exit(if success { 0 } else { 1 })
});
runtime!(reovim_lua_func_exists,(h,name:*const u8)->bool,{
    let length = crate::garray::string_len(name) + 8;
    let source = allocation::reovim_xmalloc(length).cast::<u8>();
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
        &mut error);
    reovim_base::allocation::ops::free(source.cast());
    reovim_api_direct_api_clear_error(&mut error);
    result.kind == 1 && result.data.boolean
});

#[repr(C, align(16))]
struct DebugStorage([core::mem::MaybeUninit<u8>; 512]);
runtime!(reovim_lua_funcref_str,(h,reference:i32,arena:*mut Arena)->*mut u8,{
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return crate::format::output::arena_push_fmt(arena, format_args!("<Lua {reference}>")).data;
    }
    if lua_checkstack(state, 1) != 0 {
        reovim_lua_push_ref(state, reference);
        if lua_type(state, -1) != 6 {
            LuaStack::from_raw(state).pop(1);
        } else {
            let mut storage = DebugStorage([core::mem::MaybeUninit::uninit(); 512]);
            let info = storage.0.as_mut_ptr().cast::<c_void>();
            if lua_getinfo(state, c">S".as_ptr().cast(), info) != 0 {
                let source = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_SOURCE).cast::<*const u8>();
                let line = *info.byte_add(crate::lua::converter::executor::retired::LUA_DEBUG_DEFINED).cast::<i32>();
                if *source == b'@' && line >= 0 {
                    let source = retired::home_replace_save(ptr::null_mut(), source.add(1));
                    let result = { let __src = crate::logging::cstr_lossy(source); crate::format::output::arena_push_fmt(arena, format_args!("<Lua {reference}: {__src}:{line}>")).data };
                    reovim_base::allocation::ops::free(source.cast());
                    return result;
                }
            }
        }
    }
    crate::format::output::arena_push_fmt(arena, format_args!("<Lua {reference}>")).data
});

runtime!(reovim_lua_ex_luado,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    if retired::u_save(
        (*command).firstline.wrapping_sub(1),
        (*command).lastline.wrapping_add(1),
    ) == 0
    {
        retired::emsg(retired::s(c"cannot save undo information"));
        return;
    }
    let code = (*command).arg;
    let command_length = crate::garray::string_len(code);
    let begin = b"return function(line, linenr) ";
    let end = b" end";
    let length = command_length + begin.len() + end.len();
    let output = if length < crate::lua::converter::executor::retired::IOSIZE {
        crate::startup::globals_retired::IObuff.get().cast::<u8>()
    } else {
        allocation::reovim_xmalloc(length + 1).cast::<u8>()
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
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5109: Lua: %.*s".as_ptr().cast()));
        if length >= crate::lua::converter::executor::retired::IOSIZE {
            reovim_base::allocation::ops::free(output.cast());
        }
        return;
    }
    if length >= crate::lua::converter::executor::retired::IOSIZE {
        reovim_base::allocation::ops::free(output.cast());
    }
    if pcall_lua(LuaStack::from_raw(state), 0, 1) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5110: Lua: %.*s".as_ptr().cast()));
        return;
    }
    let previous = *crate::startup::globals_retired::curbuf.get().cast::<*mut core::ffi::c_void>();
    let mut line = (*command).firstline;
    while line <= (*command).lastline {
        let buffer = *crate::startup::globals_retired::curbuf.get().cast::<*mut core::ffi::c_void>();
        if line > *buffer.byte_add(crate::lua::converter::executor::retired::BUFFER_LINE_COUNT).cast::<i32>() {
            break;
        }
        lua_pushvalue(state, -1);
        let old = retired::ml_get_buf(buffer, line);
        let old_length = retired::ml_get_buf_len(buffer, line);
        lua_pushstring(state, old);
        lua_pushnumber(state, f64::from(line));
        if pcall_lua(LuaStack::from_raw(state), 2, 1) != 0 {
            reovim_lua_error(state, retired::reovim_lua_translate(c"E5111: Lua: %.*s".as_ptr().cast()));
            break;
        }
        let buffer = *crate::startup::globals_retired::curbuf.get().cast::<*mut core::ffi::c_void>();
        if buffer != previous || line > *buffer.byte_add(crate::lua::converter::executor::retired::BUFFER_LINE_COUNT).cast::<i32>() {
            break;
        }
        if lua_isstring(state, -1) != 0 {
            let mut new_length = 0;
            let new = lua_tolstring(state, -1, &mut new_length);
            let transformed = allocation::reovim_xmallocz(new_length).cast::<u8>();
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
        LuaStack::from_raw(state).pop(1);
        line = line.wrapping_add(1);
    }
    LuaStack::from_raw(state).pop(1);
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
        retired::get_user_input(args.as_ptr(), input.as_mut_ptr(), false, false);
        let input = input.as_mut_ptr();
        if retired::ui_has(retired::UI_CMDLINE) {
            { let __buf = crate::startup::globals_retired::IObuff.get().cast::<u8>(); let __out = core::slice::from_raw_parts_mut(__buf, retired::IOSIZE); let __tb = core::ffi::CStr::from_ptr((*input).data.string.cast()).to_bytes(); retired::format_lua_debug_line_into(__out, __tb); retired::ui_ext_cmdline_block_append(0, __buf); }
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
            if retired::ui_has(retired::UI_CMDLINE) {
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
                retired::reovim_lua_translate(c"E5115: Loading Lua debug string: %.*s".as_ptr().cast()));
        } else if pcall_lua(LuaStack::from_raw(state), 0, 0) != 0 {
            reovim_lua_error(
                state,
                retired::reovim_lua_translate(c"E5116: Calling Lua debug string: %.*s".as_ptr().cast()));
        }
        crate::value::typval_retired::entry_tv_clear(input);
    }
});
unsafe fn modifier(index: usize) -> i32 {
    unsafe {
        *crate::startup::globals_retired::cmdmod
            .get()
            .cast::<core::ffi::c_void>()
            .byte_add(crate::lua::converter::executor::retired::CMDMOD_OFFSETS[index])
            .cast::<i32>()
    }
}
runtime!(reovim_lua_do_ucmd,(h,user:*mut c_void,command:*mut crate::value::expression::evaluator::userfunc::ExCommand,preview:bool)->i32,{
    entry_trace::record("nlua_do_ucmd", None);
    let state = ensure_global_lstate();
    let reference = *user
        .byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[if preview { 3 } else { 4 }])
        .cast::<i32>();
    reovim_lua_push_ref(state, reference);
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
            LuaStack::from_raw(state).pop(1);
        }
    } else if (*command).args.is_null() {
        LuaStack::from_raw(state).pop(1);
        let length = crate::garray::string_len((*command).arg);
        let mut end = 0;
        let mut size = 0;
        let buffer = allocation::reovim_xcalloc(length, 1).cast::<u8>();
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
        reovim_base::allocation::ops::free(buffer.cast());
    } else {
        LuaStack::from_raw(state).pop(1);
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
    retired::uc_mods(buffer.as_mut_ptr(), crate::startup::globals_retired::cmdmod.get().cast_const().cast(), false);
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
    if pcall_lua(
        LuaStack::from_raw(state),
        if preview { 3 } else { 1 },
        if preview { 1 } else { 0 },
    ) != 0
    {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"Lua :command callback: %.*s".as_ptr().cast()));
        return 0;
    }
    let mut result = 0;
    if preview
        && lua_isnumber(state, -1) != 0 {
            result = lua_tointeger(state, -1) as i32;
            if (0..=2).contains(&result) {
                LuaStack::from_raw(state).pop(1);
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
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        )
    }
}

#[path = "entry_trace.rs"]
pub(crate) mod entry_trace;
#[path = "executor_retired.rs"]
pub(crate) mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_64_matches_standard_vectors() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn embedded_stdlib_rel_path_extracts_lua_relative_path() {
        assert_eq!(
            embedded_stdlib_rel_path(
                "/usr/share/nvim/runtime",
                "/usr/share/nvim/runtime/lua/vim/fs.lua"
            ),
            Some("lua/vim/fs.lua")
        );
        assert_eq!(
            embedded_stdlib_rel_path(
                "/usr/share/nvim/runtime/",
                "/usr/share/nvim/runtime/lua/vim/fs.lua"
            ),
            Some("lua/vim/fs.lua")
        );
        assert_eq!(
            embedded_stdlib_rel_path("/usr/share/nvim/runtime", "/other/lua/vim/fs.lua"),
            None
        );
    }

    #[test]
    fn build_command_and_get_error_bytes_work_safely() {
        assert_eq!(
            build_command(b"1 + 2", b"local _A=select(1,...) return (", b")"),
            b"local _A=select(1,...) return (1 + 2)"
        );
        assert_eq!(build_command(b"", b"return ", b"(...)"), b"return (...)");

        let vm = crate::lua::stack::OwnedLuaState::new();
        let lua = vm.stack();
        lua.push_bytes(b"boom");
        assert_eq!(get_error_bytes(&lua), Some(&b"boom"[..]));
        lua.pop(1);

        lua.create_table(0, 0);
        assert_eq!(get_error_bytes(&lua), None);
        lua.pop(1);
    }
}
