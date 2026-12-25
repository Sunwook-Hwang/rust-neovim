//! Lua invocation and reference ownership, without Rust destructors across Lua errors.
use super::*;
use crate::api::incoming::{
    reovim_api_direct_api_clear_error, reovim_api_direct_ns_initialized,
    reovim_api_indirect_reovim_lua_argument_conversion_error,
    reovim_api_indirect_reovim_lua_context, reovim_api_indirect_reovim_lua_invalid_channel,
    reovim_api_indirect_reovim_lua_runtime_error, reovim_api_indirect_reovim_lua_try_enter,
    reovim_api_indirect_reovim_lua_try_leave,
};
use crate::builtin_definitions::{DEFINITIONS, find};
use crate::ffi::luajit::{lua_getinfo, lua_getstack, lua_iscfunction, lua_tocfunction};
use crate::filesystem::buffered::{entry_file_close, entry_file_open_stdin, entry_file_read};
use crate::lua::stack::{LuaStack, OwnedLuaState};
use crate::value::TypedPayload;
use crate::value::expression::evaluator::builtin_table::call_function;
use crate::value::expression::evaluator::userfunc::FuncCallError;
use core::ffi::CStr;
use core::sync::atomic::Ordering;
use reovim_base::{expand::Expand, found_names::FoundNames, own_work::Script};
use std::{ffi::CString, io::Write as _};
const REGISTRY: i32 = -10000;
const GLOBALS: i32 = -10002;

/// Returns the live main-thread `LuaStack` if Lua has been initialized.
pub(super) fn global_lua_stack() -> Option<LuaStack> {
    // SAFETY: Lua entry points run on the main thread, where `global_lstate` is owned;
    // a non-null `global_lstate` is always a live main-thread `lua_State*`.
    unsafe {
        let state = *crate::lua::converter::executor::retired::global_lstate
            .get()
            .cast::<*mut crate::lua::converter::State>();
        (!state.is_null()).then(|| LuaStack::from_raw(state))
    }
}

/// Returns the global Lua state.
fn ensure_global_lstate() -> *mut State {
    global_lua_stack().map_or(ptr::null_mut(), LuaStack::as_ptr)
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

/// Formats a Lua error template (substituting the first `%.*s` placeholder with `text`, which
/// ends at a NUL as in C) and appends a trailing newline for `-l` script stderr output.
fn format_lua_error_line(fmt: &[u8], text: &[u8]) -> Vec<u8> {
    const PLACEHOLDER: &[u8] = b"%.*s";
    let text = text.split(|&byte| byte == 0).next().unwrap_or(text);
    let mut out = Vec::with_capacity(fmt.len() + text.len() + 1);
    if let Some(pos) = fmt
        .windows(PLACEHOLDER.len())
        .position(|window| window == PLACEHOLDER)
    {
        out.extend_from_slice(&fmt[..pos]);
        out.extend_from_slice(text);
        out.extend_from_slice(&fmt[pos + PLACEHOLDER.len()..]);
    } else {
        out.extend_from_slice(fmt);
    }
    out.push(b'\n');
    out
}

pub(super) fn report(lua: LuaStack, message: &CStr) {
    let text = get_error_bytes(&lua);
    let in_script = crate::lua::converter::executor::retired::in_script.load(Ordering::Relaxed);
    if in_script {
        let line = format_lua_error_line(message.to_bytes(), text.unwrap_or(&[]));
        let _ = std::io::stderr().write_all(&line);
    } else {
        crate::message::semsg_multiline_fmt(
            reovim_base::message_kind::MessageKind::LuaError,
            message,
            &[
                crate::message::FormatArg::Signed(text.map_or(0, <[u8]>::len) as i64),
                text.map_or(
                    crate::message::FormatArg::Null,
                    crate::message::FormatArg::Bytes,
                ),
            ],
        );
    }
    lua.pop(1);
}
use crate::script::lua_abi::ON_KEY_LUA_ROUNDTRIPS;
pub use crate::script::lua_abi::dump_lua_hotpath_stats;
static ON_KEY_LOOKUP_STATE: std::sync::atomic::AtomicPtr<State> =
    std::sync::atomic::AtomicPtr::new(ptr::null_mut());
static ON_KEY_LOOKUP_REF: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Pushes the value that `push` made for this Lua state the first time.
#[inline]
fn push_cached(
    lua: LuaStack,
    cached_state: &std::sync::atomic::AtomicPtr<State>,
    cached_ref: &std::sync::atomic::AtomicI32,
    push: impl FnOnce(LuaStack),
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
    push(lua);
    if owner.is_null() {
        lua.push_value(-1);
        let ref_id = lua.ref_registry(REGISTRY);
        if ref_id > 0 {
            cached_ref.store(ref_id, Ordering::Relaxed);
            cached_state.store(state, Ordering::Release);
        }
    }
}

pub(super) fn pcall_lua(lua: LuaStack, nargs: i32, mut nresults: i32) -> i32 {
    // Match upstream `nlua_pcall`: look up `debug.traceback` at entry directly so
    // non-table `_G.debug` or a throwing `__index` metamethod raises the exact Lua error.
    lua.get_field(GLOBALS, c"debug");
    lua.get_field(-1, c"traceback");
    lua.remove(-2);
    lua.insert(-2 - nargs);
    let before = lua.get_top();
    let script = Script::runs();
    let status = lua.pcall(nargs, nresults, -2 - nargs);
    drop(script);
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

fn fast_call(lua: LuaStack, nargs: i32, mut nresults: i32, flags: i32) -> i32 {
    crate::lua::converter::executor::retired::in_fast_callback
        .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let before = lua.get_top();
    let status = pcall_lua(lua, nargs, nresults);
    let result = if status != 0 {
        // SAFETY: Main-thread fast callback error delivery uses static OOM message and owned CString payload.
        unsafe {
            if status == crate::lua::converter::executor::retired::LUA_ERRMEM
                && flags & crate::lua::converter::executor::retired::LUVF_CALLBACK_NOEXIT == 0
            {
                retired::preserve_exit(retired::s(reovim_base::errors::E_OUTOFMEM).cast());
            }
            let text = dup_error_cstring(get_error_bytes(&lua));
            retired::queue(false, retired::nlua_luv_error_event, text, ptr::null_mut());
        }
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
                        retired::s(reovim_base::errors::E_OUTOFMEM),
                    );
                    drop(OwnedLuaState::from_stack(lua));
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
fn push_values(lua: LuaStack, args: &mut [Value], special: bool) {
    for argument in args {
        if argument.kind == 0 {
            lua.push_nil();
        } else {
            encode::push_value(lua, argument, i32::from(special));
        }
    }
}
fn exec_values(
    text: &[u8],
    chunk_name: Option<&CStr>,
    push_args: impl FnOnce(LuaStack) -> i32,
    want_result: bool,
) -> Option<Value> {
    if retired::check_secure() {
        return want_result.then(|| Value::new(TypedPayload::Number(0)));
    }
    let lua = global_lua_stack()?;
    if lua.load_buffer_opt(text, chunk_name) != 0 {
        report(lua, c"E5107: Lua: %.*s");
        return None;
    }
    let count = push_args(lua);
    if pcall_lua(lua, count, i32::from(want_result)) != 0 {
        report(lua, c"E5108: Lua: %.*s");
        return None;
    }
    want_result.then(|| popped_value(lua))
}
/// Takes the value at the top of the stack.
fn popped_value(lua: LuaStack) -> Value {
    let mut out = Value::new(TypedPayload::Unknown);
    // SAFETY: `lua` is a live `LuaStack` and `out` is a valid stack-owned `Value`.
    unsafe {
        reovim_lua_pop_value(lua, &mut out);
    }
    out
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
    lua: LuaStack,
    mode: i32,
    arena: *mut Arena,
    before: i32,
    error: *mut ApiError,
) -> ApiObject {
    // SAFETY: Caller supplies a live `lua` stack, optional `arena`, and optional `error`.
    unsafe {
        if mode != 3 && lua.type_at(-1) == NIL {
            lua.pop(1);
            return nil_object();
        }
        let mut dummy = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let error = if error.is_null() { &mut dummy } else { error };
        match mode {
            0 => pop_object(lua, false, arena, error),
            1 => {
                let truth = lua.to_bool(-1);
                lua.pop(1);
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: truth },
                }
            }
            2 => {
                let reference = reference(
                    lua,
                    &mut **crate::startup::globals_retired::nlua_global_refs
                        .get()
                        .cast::<*mut crate::lua::converter::executor::RefState>(),
                    -1,
                );
                lua.pop(1);
                ApiObject {
                    kind: 7,
                    data: ApiData { lua_ref: reference },
                }
            }
            3 => {
                let count = (lua.get_top() - before) as usize;
                let items = allocation::reovim_arena_alloc(
                    arena,
                    count * core::mem::size_of::<ApiObject>(),
                    true,
                )
                .cast::<ApiObject>();
                for index in (0..count).rev() {
                    ptr::write(items.add(index), pop_object(lua, false, arena, error));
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
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_lua_get_global() -> *mut State {
    ensure_global_lstate()
}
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
    report(LuaStack::from_raw(state), CStr::from_ptr(message.cast()))
});
runtime!(reovim_lua_pcall,(h,state:*mut State,nargs:i32,nresults:i32)->i32,{
    entry_trace::record("nlua_pcall", None);
    let _ = h;
    pcall_lua(LuaStack::from_raw(state), nargs, nresults)
});
runtime!(reovim_lua_fast_call,(_h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    entry_trace::record("nlua_fast_call", None);
    fast_call(LuaStack::from_raw(state), nargs, nresults, flags)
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
    let lua = LuaStack::from_raw(state);
    lua.push_raw_cclosure(function, 0);
    lua.push_lightuserdata(data);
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
    LuaStack::from_raw(state).raw_geti(REGISTRY, ref_);
});
runtime!(reovim_lua_copy_ref,(_h,original:i32)->i32,{
    if original == -2 {
        return -2;
    }
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return -2;
    }
    let lua = LuaStack::from_raw(state);
    lua.raw_geti(REGISTRY, original);
    let copy = reference(lua, &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), -1);
    lua.pop(1);
    copy
});
runtime!(reovim_lua_new_ref_state,(_h,state:*mut State,thread:bool)->*mut RefState,{
    let lua = LuaStack::from_raw(state);
    let refs = lua.new_userdata(size_of::<RefState>()).cast::<RefState>();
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
    let lua = LuaStack::from_raw(state);
    let mut count = 0;
    lua.create_table(0, 0);
    if start > 0 {
        lua.push_cstr(core::ffi::CStr::from_ptr((*argv.add((start - 1) as usize)).cast()));
        lua.raw_seti(-2, 0);
        while count + start < argc {
            lua.push_cstr(core::ffi::CStr::from_ptr((*argv.add((count + start) as usize)).cast()));
            lua.raw_seti(-2, count + 1);
            count += 1;
        }
    }
    lua.set_field(GLOBALS, c"arg");
    count
});
runtime!(reovim_lua_in_fast_event,(_h,state:*mut State)->i32,{
    LuaStack::from_raw(state).push_bool(crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) > 0);
    1
});
pub extern "C-unwind" fn reovim_lua_deferred_safe() -> bool {
    crate::lua::converter::executor::retired::in_fast_callback
        .load(core::sync::atomic::Ordering::Relaxed)
        == 0
}
runtime!(reovim_lua_is_thread,(h,state:*mut State)->i32,{
    let _ = h;
    LuaStack::from_raw(state).get_field(REGISTRY, c"nvim.thread");
    1
});
/// The Lua table a List/Dict value was converted from; `None` for other kinds, for
/// containers not made from a Lua table, and for NULL containers (`v:_null_list`/`_dict`).
fn lua_table_ref(value: &Value) -> Option<i32> {
    let r = match (value.as_list(), value.as_dict()) {
        (Some(list), _) => list.lua_ref,
        (_, Some(dict)) => dict.lua_ref,
        _ => return None,
    };
    (r != -2).then_some(r)
}
runtime!(reovim_lua_is_table,(h,value:*const Value)->bool,{
    let _ = h;
    lua_table_ref(&*value).is_some()
});
runtime!(reovim_lua_table_callable,(_h,value:*const Value)->*mut u8,{
    let Some(ref_) = lua_table_ref(&*value) else {
        return ptr::null_mut();
    };
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return ptr::null_mut();
    }
    let lua = LuaStack::from_raw(state);
    let top = lua.get_top();
    lua.raw_geti(REGISTRY, ref_);
    if !lua.get_metatable(-1) {
        lua.pop(1);
        debug_assert_eq!(top, lua.get_top());
        return ptr::null_mut();
    }
    lua.get_field(-1, c"__call");
    if lua.type_at(-1) != 6 {
        lua.pop(3);
        debug_assert_eq!(top, lua.get_top());
        return ptr::null_mut();
    }
    lua.pop(2);
    let ref_ = reference(lua, &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), -1);
    let name = userfunc::reovim_user_register_luafunc(ref_);
    lua.pop(1);
    debug_assert_eq!(top, lua.get_top());
    name
});
runtime!(reovim_lua_ref_is_function,(_h,ref_:i32)->bool,{
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return false;
    }
    let lua = LuaStack::from_raw(state);
    lua.raw_geti(REGISTRY, ref_);
    let result = lua.type_at(-1) == 6;
    lua.pop(1);
    result
});
runtime!(reovim_lua_nil_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    LuaStack::from_raw(state).push_cstr(c"vim.NIL");
    1
});
runtime!(reovim_lua_empty_dict_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    LuaStack::from_raw(state).push_cstr(c"vim.empty_dict()");
    1
});
runtime!(reovim_lua_nil_index,(h,state:*mut State)->i32,{
    let _ = h;
    LuaStack::from_raw(state).raise_error("attempt to index vim.NIL")
});
runtime!(reovim_lua_typval_exec,(_h,text:*const u8,length:usize,name:*const u8,args:*mut Value,count:i32,special:bool,result:*mut Value)->(),{
    let text_bytes = if text.is_null() || length == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(text, length)
    };
    let chunk_name = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
    let args_slice = if args.is_null() || count <= 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(args, count as usize)
    };
    if let Some(val) = exec_values(
        text_bytes,
        chunk_name,
        |lua| {
            let nargs = args_slice.len() as i32;
            push_values(lua, args_slice, special);
            nargs
        },
        !result.is_null(),
    ) {
        *result = val;
    }
});
runtime!(reovim_lua_typval_eval,(_h,text:ApiString,arg:*mut Value,result:*mut Value)->(),{
    let src = if text.size == 0 || text.data.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(text.data, text.size)
    };
    entry_trace::record_bytes("nlua_typval_eval", Some(src));
    let output = build_command(src, b"local _A=select(1,...) return (", b")");
    let args_slice = if arg.is_null() {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(arg, 1)
    };
    if let Some(val) = exec_values(
        &output,
        Some(c"luaeval()"),
        |lua| {
            let nargs = args_slice.len() as i32;
            push_values(lua, args_slice, true);
            nargs
        },
        !result.is_null(),
    ) {
        *result = val;
    }
});
runtime!(reovim_lua_typval_call,(_h,text:*const u8,length:usize,args:*mut Value,count:i32,result:*mut Value)->(),{
    let src = if length == 0 || text.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(text, length)
    };
    entry_trace::record_bytes("nlua_typval_call", Some(src));
    let output = build_command(src, b"return ", b"(...)");
    let args_slice = if args.is_null() || count <= 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(args, count as usize)
    };
    if let Some(val) = exec_values(
        &output,
        Some(c"v:lua"),
        |lua| {
            let nargs = args_slice.len() as i32;
            push_values(lua, args_slice, false);
            nargs
        },
        !result.is_null(),
    ) {
        *result = val;
    }
});
runtime!(reovim_lua_typval_callable,(_h,ref_:i32,count:i32,args:*mut Value,result:*mut Value)->i32,{
    entry_trace::record("nlua_typval_callable", None);
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    lua.raw_geti(REGISTRY, ref_);
    let args_slice = if args.is_null() || count <= 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(args, count as usize)
    };
    push_values(lua, args_slice, false);
    if pcall_lua(lua, count, 1) != 0 {
        report(lua, c"Lua callback: %.*s");
        return crate::lua::converter::executor::retired::FCERR_OTHER;
    }
    reovim_lua_pop_value(lua, result);
    crate::lua::converter::executor::retired::FCERR_NONE
});
runtime!(reovim_lua_pop_retval,(_h,state:*mut State,mode:i32,arena:*mut Arena,before:i32,error:*mut ApiError)->ApiObject,{
    pop_result(LuaStack::from_raw(state), mode, arena, before, error)
});
runtime!(reovim_lua_exec,(_h,text:ApiString,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    let text_bytes = if text.data.is_null() || text.size == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(text.data, text.size)
    };
    entry_trace::record_bytes("nlua_exec", Some(text_bytes));
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    let top = lua.get_top();
    let chunk_name = if name.is_null() || *name == 0 {
        c"<nvim>"
    } else {
        core::ffi::CStr::from_ptr(name.cast())
    };
    if lua.load_buffer(text_bytes, chunk_name) != 0 {
        let err = lua.bytes_at(-1);
        reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_VALIDATION, err.len(), err.as_ptr());
        return nil_object();
    }
    for index in 0..args.size {
        push_object(lua, args.items.add(index), 0);
    }
    if pcall_lua(lua, args.size as i32, 1) != 0 {
        let err = lua.bytes_at(-1);
        reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_EXCEPTION, err.len(), err.as_ptr());
        return nil_object();
    }
    pop_result(lua, mode, arena, top, error)
});
runtime!(reovim_lua_call_ref_ctx,(_h,fast:bool,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    let name_cstr = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
    entry_trace::record_cstr(if fast { "nlua_call_ref_ctx" } else { "nlua_call_ref" }, name_cstr);
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    let top = lua.get_top();
    lua.raw_geti(REGISTRY, ref_);
    let mut nargs = args.size as i32;
    if let Some(name_cstr) = name_cstr {
        lua.push_cstr(name_cstr);
        nargs += 1;
    }
    for index in 0..args.size {
        push_object(lua, args.items.add(index), 0);
    }
    let _diag_hook_guard = if args.size == 1
        && name.is_null()
        && (*args.items).kind == 6
        && crate::lua::diagnostic_store::has_diag_changed_hook()
    {
        crate::lua::diagnostic_store::maybe_inject_diag_changed_data(lua, lua.get_top());
        Some(crate::lua::diagnostic_store::suspend_diag_changed_hook())
    } else {
        None
    };
    let nresults = if mode == 3 { -1 } else { 1 };
    if fast {
        if fast_call(lua, nargs, nresults, -1) < 0 {
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, super::ERROR_EXCEPTION, c"fast context failure".as_ptr().cast());
            return nil_object();
        }
    } else if pcall_lua(lua, nargs, nresults) != 0 {
        if !error.is_null() {
            let err = lua.bytes_at(-1);
            reovim_api_indirect_reovim_lua_runtime_error(error, super::ERROR_EXCEPTION, err.len(), err.as_ptr());
        } else {
            report(lua, c"Lua callback: %.*s");
        }
        return nil_object();
    }
    pop_result(lua, mode, arena, top, error)
});
runtime!(reovim_lua_call_ref,(h,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    reovim_lua_call_ref_ctx(false, ref_, name, args, mode, arena, error)
});
runtime!(reovim_lua_schedule,(_h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    if lua.type_at(1) != 6 {
        // nvim gives this one without the place of the caller.
        lua.push_cstr(c"vim.schedule: expected function");
        return lua.rethrow_error();
    }
    lua.push_nil();
    if *retired::main_loop_at(retired::LOOP_CLOSING).cast::<bool>() {
        lua.push_cstr(c"main loop is closing");
        return 2;
    }
    let callback = reference(lua, &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), 1);
    retired::queue(false, retired::nlua_schedule_event, callback as isize as *mut c_void, reovim_base::editor_globals::ui_event_ns_id() as isize as *mut c_void);
    lua.push_nil();
    2
});
runtime!(reovim_lua_schedule_event,(_h,args:*mut *mut c_void)->(),{
    entry_trace::record("nlua_schedule_event", None);
    let callback = *args as isize as i32;
    let namespace = *args.add(1) as usize as u32;
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    lua.raw_geti(REGISTRY, callback);
    unreference(lua, &mut **crate::startup::globals_retired::nlua_global_refs.get().cast::<*mut crate::lua::converter::executor::RefState>(), callback);
    let expression = reovim_base::editor_globals::expr_map_lock();
    let textlock = *crate::startup::globals_retired::textlock.get().cast::<i32>();
    if namespace > 0 {
        reovim_base::editor_globals::set_expr_map_lock(0);
        *crate::startup::globals_retired::textlock.get().cast::<i32>() = 0;
    }
    if pcall_lua(lua, 0, 0) != 0 {
        report(lua, c"vim.schedule callback: %.*s");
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
    let lua = LuaStack::from_raw(state);
    let index = lua.to_integer(GLOBALS - 1) as usize;
    let module = &retired::builtin_modules()[index];
    let module_bytes = if module.data.is_null() || module.size <= 1 {
        &[]
    } else {
        core::slice::from_raw_parts(module.data, module.size - 1)
    };
    if lua.load_buffer_opt(module_bytes, None) != 0 {
        lua.rethrow_error();
    }
    lua.call(0, 1);
    1
});
runtime!(reovim_lua_init_packages,(_h,state:*mut State,standalone:bool)->bool,{
    let lua = LuaStack::from_raw(state);
    lua.get_field(GLOBALS, c"package");
    lua.get_field(-1, c"preload");
    for index in 0..retired::builtin_modules().len() {
        let module = &retired::builtin_modules()[index];
        let name = core::ffi::CStr::from_ptr(module.name.cast());
        lua.push_integer(index as isize);
        lua.push_raw_cclosure(retired::nlua_module_preloader, 1);
        lua.set_field(-2, name);
        if reovim_base::editor_globals::nlua_disable_preload()
            && !standalone
            && name.to_bytes() == b"vim.inspect"
        {
            break;
        }
    }
    lua.pop(2);
    lua.get_field(GLOBALS, c"require");
    lua.push_cstr(c"vim._init_packages");
    if pcall_lua(lua, 1, 0) != 0 {
        let err = if lua.is_string(-1) {
            lua.bytes_at(-1).as_ptr()
        } else {
            ptr::null()
        };
        retired::fprintf(retired::stderr, retired::s(c"%s\n"), err);
        return false;
    }
    true
});
runtime!(reovim_lua_getenv,(_h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let name = lua.check_lstring(1).as_ptr();
    let val = retired::os_getenv_noalloc(name);
    if val.is_null() {
        lua.push_nil();
    } else {
        lua.push_cstr(core::ffi::CStr::from_ptr(val.cast()));
    }
    1
});
runtime!(reovim_lua_wait_condition,(h,state:*mut State,status:*mut i32,result:*mut bool,results:*mut i32)->bool,{
    let _ = h;
    let lua = LuaStack::from_raw(state);
    let top = lua.get_top();
    lua.push_value(2);
    *status = pcall_lua(lua, 0, -1);
    if *status != 0 {
        return true;
    }
    *results = lua.get_top() - top;
    if *results == 0 {
        *result = false;
        return false;
    }
    *result = lua.to_bool(top + 1);
    if !*result {
        lua.set_top(top);
        return false;
    }
    lua.remove(top + 1);
    *results -= 1;
    true
});
runtime!(reovim_lua_wait,(h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    if crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) != 0 {
        lua.raise_fast_api_disabled("vim.wait");
    }
    let number = lua.check_number(1);
    if number < 0.0 {
        lua.raise_error("timeout must be >= 0");
    }
    let timeout = if number.is_nan() || number > i64::MAX as f64 {
        i64::MAX
    } else {
        number as i64
    };
    let top = lua.get_top();
    let mut callable = false;
    if top >= 2 && lua.type_at(2) != NIL {
        callable = lua.type_at(2) == 6;
        if !callable && lua.get_metafield(2, c"__call") {
            callable = lua.type_at(-1) == 6;
            lua.pop(1);
        }
        if !callable {
            // nvim gives this one without the place of the caller.
            lua.push_cstr(c"vim.wait: callback must be callable");
            return lua.rethrow_error();
        }
    }
    let mut interval = 200isize;
    if top >= 3 && lua.type_at(3) != NIL {
        interval = lua.check_integer(3);
        if interval < 0 {
            lua.raise_error("interval must be >= 0");
        }
    }
    let fast_only = top >= 4 && lua.to_bool(4);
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
    while !(reovim_base::editor_globals::got_int()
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
        lua.rethrow_error();
    }
    if callback {
        lua.push_bool(true);
        if results == 0 {
            lua.push_nil();
            results = 1;
        } else {
            lua.insert(-1 - results);
        }
        return results + 1;
    }
    lua.push_bool(false);
    if reovim_base::editor_globals::got_int() {
        reovim_base::editor_globals::set_got_int(false);
        retired::vgetc();
        lua.push_integer(-2);
    } else {
        lua.push_integer(-1);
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
    crate::message::reovim_msg_multihl(
        super::nil_object(),
        ptr::read((&mut message as *mut PrintMessage).cast()),
        Some(reovim_base::message_kind::MessageKind::LuaPrint.into()),
        true,
        false,
        ptr::null_mut(),
        &mut clear,
    );
});
runtime!(reovim_lua_print,(h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let count = lua.get_top();
    lua.get_field(GLOBALS, c"tostring");
    let mut error = ptr::null();
    let mut error_length = 0;
    let mut message = crate::garray::GArray {
        len: 0,
        maxlen: 0,
        itemsize: 1,
        growsize: 80,
        data: ptr::null_mut(),
    };
    let message = &mut message as *mut crate::garray::GArray;
    let mut index = 1;
    while index <= count {
        lua.push_value(-1);
        lua.push_value(index);
        if lua.pcall(1, 1, 0) != 0 {
            if lua.is_string(-1) {
                let err = lua.bytes_at(-1);
                error = err.as_ptr();
                error_length = err.len();
            }
            break;
        }
        if !lua.is_string(-1) {
            let literal = c"<Unknown error: lua_tolstring returned NULL for tostring result>";
            error = literal.as_ptr().cast();
            error_length = literal.to_bytes().len();
            break;
        }
        let text = lua.bytes_at(-1);
        crate::garray::reovim_ga_concat_len(message, text.as_ptr(), text.len());
        if index < count {
            crate::garray::reovim_ga_append(message, b' ');
        }
        lua.pop(1);
        index += 1;
    }
    if index <= count {
        crate::garray::reovim_ga_clear(message);
        let err_bytes = if error.is_null() || error_length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(error, error_length)
        };
        let mut msg = format!("E5114: Converting print argument #{index}: ").into_bytes();
        msg.extend_from_slice(err_bytes);
        let max_len = crate::lua::converter::executor::retired::IOSIZE.saturating_sub(1);
        lua.push_bytes(&msg[..msg.len().min(max_len)]);
        lua.rethrow_error();
    }
    crate::garray::reovim_ga_append(message, 0);
    lua.get_field(REGISTRY, c"nvim.thread");
    let thread = lua.to_bool(-1);
    lua.pop(1);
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
    let lua = LuaStack::from_raw(state);
    let name = lua.check_lstring(1).as_ptr();
    lua.set_top(1);
    lua.get_field(REGISTRY, c"_LOADED");
    lua.get_field(2, core::ffi::CStr::from_ptr(name.cast()));
    if lua.to_bool(-1) {
        return 1;
    }
    lua.pop(2);
    reovim_lua_push_ref(state, crate::lua::converter::executor::retired::require_ref.load(Ordering::Relaxed));
    lua.insert(1);
    if (*crate::startup::globals_retired::time_fd.get().cast_const().cast::<*mut core::ffi::c_void>()).is_null() {
        lua.get_field(GLOBALS, c"require");
        if lua_iscfunction(state, -1) != 0
            && lua_tocfunction(state, -1).map(|function| function as usize)
                == Some(retired::nlua_require as *const () as usize)
        {
            lua.push_value(1);
            lua.set_field(GLOBALS, c"require");
        }
        lua.pop(1);
        lua.call(1, 1);
        return 1;
    }
    let mut relative = 0;
    let mut start = 0;
    retired::time_push(&mut relative, &mut start);
    let status = lua.pcall(1, 1, 0);
    if status == 0 {
        { let __buf = crate::startup::globals_retired::IObuff.get().cast::<u8>(); crate::message::format_to_buf(core::slice::from_raw_parts_mut(__buf, retired::IOSIZE),c"require('%s')", &[crate::message::FormatArg::from_ptr(name)]); retired::time_msg(__buf, &start); }
    }
    retired::time_pop(relative);
    if status == 0 { 1 } else { lua.rethrow_error() }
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
    if reovim_base::editor_globals::nlua_disable_preload() {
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
    let Some(bytecode) = bytecode_with_chunk_name(entry.bytecode, chunk_cstr.as_bytes()) else {
        return false;
    };
    if lua.load_buffer(&bytecode, &chunk_cstr) != 0 {
        lua.pop(1);
        return false;
    }
    true
}

/// Splits the ULEB128 number at the start of `bytes` from what follows it.
fn split_uleb128(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let end = bytes.iter().position(|b| b & 0x80 == 0)?;
    let value = bytes[..=end].iter().rev().try_fold(0usize, |value, b| {
        Some(value.checked_mul(128)? | usize::from(b & 0x7f))
    })?;
    Some((value, &bytes[end + 1..]))
}

/// `dump`, an unstripped LuaJIT dump, with its chunk name replaced by `name`.
///
/// LuaJIT takes the chunk name from such a dump and not from the loader's argument, and the build
/// does not know where the runtime will be installed.
fn bytecode_with_chunk_name(dump: &[u8], name: &[u8]) -> Option<Vec<u8>> {
    const STRIPPED: usize = 0x02;
    // ESC "LJ", version, flags, name length, name, prototypes.
    let (flags, rest) = split_uleb128(dump.strip_prefix(b"\x1bLJ")?.get(1..)?)?;
    if flags & STRIPPED != 0 {
        return None;
    }
    let head = &dump[..dump.len() - rest.len()];
    let (old_len, rest) = split_uleb128(rest)?;
    let prototypes = rest.get(old_len..)?;

    let mut out = Vec::with_capacity(dump.len() + name.len() + 2);
    out.extend_from_slice(head);
    let mut len = name.len();
    while len >= 0x80 {
        out.push(len as u8 | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(name);
    out.extend_from_slice(prototypes);
    Some(out)
}

extern "C-unwind" fn rvim_load_embedded_stdlib(lua: LuaStack) -> i32 {
    let path_bytes = lua.bytes_at(1).to_vec();
    if path_bytes.is_empty() {
        return 0;
    }
    i32::from(try_load_embedded_stdlib(lua, &path_bytes))
}

#[repr(C, align(16))]
struct StreamStorage([u8; 256]);
runtime!(reovim_lua_exec_file,(h,path:*const u8)->bool,{
    let path_cstr = CStr::from_ptr(path.cast());
    entry_trace::record_cstr("nlua_exec_file", Some(path_cstr));
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    let path_bytes = path_cstr.to_bytes();
    if path_bytes != b"-" && try_load_embedded_stdlib(lua, path_bytes) {
        if pcall_lua(lua, 0, 0) != 0 {
            reovim_lua_error(
                state,
                retired::reovim_lua_translate(c"E5113: Lua chunk: %.*s".as_ptr().cast()));
            return false;
        }
        return true;
    }
    if path_bytes != b"-" {
        lua.get_field(GLOBALS, c"loadfile");
        lua.push_cstr(path_cstr);
    } else {
        let mut stream = StreamStorage([0u8; 256]);
        let file = stream.0.as_mut_ptr().cast();
        if entry_file_open_stdin(file) != 0 {
            return false;
        }
        let mut data = Vec::with_capacity(64);
        loop {
            if reovim_base::editor_globals::got_int() {
                entry_file_close(file, false);
                return false;
            }
            let read = entry_file_read(file, crate::startup::globals_retired::IObuff.get().cast::<u8>(), 64);
            if read < 0 {
                entry_file_close(file, false);
                return false;
            }
            if read > 0 {
                data.extend_from_slice(core::slice::from_raw_parts(
                    crate::startup::globals_retired::IObuff.get().cast::<u8>(),
                    read as usize,
                ));
            }
            if read < 64 {
                break;
            }
        }
        entry_file_close(file, false);
        lua.get_field(GLOBALS, c"loadstring");
        lua.push_bytes(&data);
    }
    if pcall_lua(lua, 1, 2) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5111: Lua: %.*s".as_ptr().cast()));
        return false;
    }
    if lua.type_at(-2) == NIL {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5112: Lua chunk: %.*s".as_ptr().cast()));
        lua.pop(1);
        return false;
    }
    lua.pop(1);
    if pcall_lua(lua, 0, 0) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"E5113: Lua chunk: %.*s".as_ptr().cast()));
        return false;
    }
    true
});
runtime!(reovim_lua_exec_ga,(h,array:*mut crate::garray::GArray,name:*const u8)->(),{
    if entry_trace::is_enabled() {
        let name_cstr = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
        entry_trace::record_cstr("nlua_exec_ga", name_cstr);
    }
    let code = crate::lua::OwnedCAlloc::from_xmalloc(
        crate::garray::reovim_ga_concat_strings(array, c"\n".as_ptr().cast()),
    );
    reovim_lua_typval_exec(
        code.as_ptr(),
        crate::garray::string_len(code.as_ptr()),
        name,
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut());
});
runtime!(reovim_lua_ex_lua,(h,command:*mut crate::value::abi_types::Exarg)->(),{
    let command = command.cast::<crate::value::expression::evaluator::userfunc::ExCommand>();
    if entry_trace::is_enabled() {
        let arg = (*command).arg;
        let arg_cstr = (!arg.is_null()).then(|| CStr::from_ptr(arg.cast()));
        entry_trace::record_cstr("ex_lua", arg_cstr);
    }
    if *(*command).arg == 0 {
        if (*command).address_count > 0 {
            retired::cmd_source_buffer(command.cast(), true);
        } else {
            crate::message::emsg_cstr(reovim_base::errors::E_ARGREQ);
        }
        return;
    }
    let mut length = 0;
    let code = crate::lua::OwnedCAlloc::from_xmalloc(retired::script_get(command.cast(), &mut length));
    if (*command).skip != 0 || code.is_null() {
        return;
    }
    let wrapped = if (*command).index == crate::lua::converter::executor::retired::CMD_equal
        || *code.as_ptr() == b'='
    {
        let off =
            usize::from((*command).index != crate::lua::converter::executor::retired::CMD_equal);
        let code_slice = core::slice::from_raw_parts(code.as_ptr().add(off), length.saturating_sub(off));
        Some(build_command(code_slice, b"vim._print(true, ", b")"))
    } else {
        None
    };
    let (exec_ptr, exec_len) = match wrapped.as_deref() {
        Some(buf) => (buf.as_ptr(), buf.len()),
        None => (code.as_ptr(), length),
    };
    reovim_lua_typval_exec(
        exec_ptr,
        exec_len,
        c":lua".as_ptr().cast(),
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut(),
    );
});
runtime!(reovim_lua_ex_luafile,(h,command:*mut crate::value::abi_types::Exarg)->(),{
    let command = command.cast::<crate::value::expression::evaluator::userfunc::ExCommand>();
    reovim_lua_exec_file((*command).arg);
});
#[unsafe(no_mangle)]
pub fn reovim_lua_user_expand(xp: &Expand, result: &mut Value) {
    entry_trace::record("nlua_user_expand", None);
    let Some(lua) = global_lua_stack() else {
        return;
    };
    lua.raw_geti(REGISTRY, xp.lua_ref.get());
    let (pattern, line) = (xp.pattern(), xp.text());
    let line = line.as_deref().map(std::ffi::CString::as_c_str);
    for text in [pattern.as_deref(), line] {
        match text {
            Some(text) => lua.push_cstr(text),
            None => lua.push_nil(),
        }
    }
    lua.push_integer(xp.column.get() as isize);
    if pcall_lua(lua, 3, 1) != 0 {
        report(lua, c"E5108: Lua function: %.*s");
        return;
    }
    *result = popped_value(lua);
}
const LUA_NUMBER: i32 = 3;
const LUA_STRING: i32 = 4;
const LUA_TABLE: i32 = 5;
const LUA_FUNCTION: i32 = 6;
/// The strings of the list at the top of the stack; `None` when something else is in it.
fn listed_names(lua: LuaStack) -> Option<FoundNames> {
    if lua.type_at(-1) != LUA_TABLE {
        return None;
    }
    let count = lua.obj_len(-1);
    let mut names = FoundNames::default();
    for index in 1..=i32::try_from(count).ok()? {
        lua.raw_geti(-1, index);
        let string = lua.type_at(-1) == LUA_STRING;
        if string {
            // The names are C strings: one ends at its first NUL.
            let name = lua.bytes_at(-1);
            names.push(name.split(|&byte| byte == 0).next().unwrap_or_default());
        }
        lua.pop(1);
        if !string {
            return None;
        }
    }
    let mut entries = 0;
    lua.push_nil();
    while lua.next(-2) {
        lua.pop(1);
        entries += 1;
    }
    (entries == count).then_some(names)
}
/// What `vim._expand_pat` gives for the text before the cursor: the names, and the bytes that
/// come before the part they complete.
fn expanded_pattern(lua: LuaStack, xp: &Expand) -> Option<FoundNames> {
    lua.get_field(GLOBALS, c"vim");
    lua.get_field(-1, c"_expand_pat");
    lua.check_type(-1, LUA_FUNCTION);
    let pattern = xp.pattern()?;
    let length = xp.column.get() as usize - xp.start().unwrap_or(0);
    lua.push_bytes(&pattern.to_bytes()[..length.min(pattern.count_bytes())]);
    if pcall_lua(lua, 1, 2) != 0 {
        report(lua, c"vim._expand_pat: %.*s");
        return None;
    }
    let prefix = lua.to_number(-1);
    if lua.type_at(-1) != LUA_NUMBER || prefix.fract() != 0.0 || prefix > length as f64 {
        return None;
    }
    lua.pop(1);
    let names = listed_names(lua)?;
    // A negative prefix takes text before the pattern back into it, as in nvim.
    xp.move_pattern(prefix as isize);
    Some(names)
}
#[unsafe(no_mangle)]
pub fn reovim_lua_expand_pat(xp: &Expand) {
    entry_trace::record("nlua_expand_pat", None);
    let Some(lua) = global_lua_stack() else {
        return;
    };
    let top = lua.get_top();
    let names = expanded_pattern(lua, xp).unwrap_or_default();
    lua.set_top(top);
    retired::EXPANDED_NAMES.set(names);
}
/// The names the last `reovim_lua_expand_pat` found; `None` when there are none.
#[unsafe(no_mangle)]
pub fn reovim_lua_expand_get_matches() -> Option<FoundNames> {
    let names = retired::EXPANDED_NAMES.take();
    (!names.is_empty()).then_some(names)
}

runtime!(reovim_lua_rpc,(_h,state:*mut State,request:bool)->i32,{
    let lua = LuaStack::from_raw(state);
    let channel = lua.check_integer(1) as u64;
    let name = lua.check_lstring(2).as_ptr();
    let count = lua.get_top() - 2;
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
        lua.push_value(index + 3);
        let value = reovim_lua_pop_object(lua, false, &mut arena, &mut error);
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
                reovim_lua_push_object(lua, &mut result, 0);
                allocation::reovim_arena_mem_free(memory);
            }
        } else if !retired::rpc_send_event(channel, name, args) {
            reovim_api_indirect_reovim_lua_invalid_channel(&mut error, channel);
        }
    }
    let memory = allocation::reovim_arena_finish(&mut arena);
    allocation::reovim_arena_mem_free(memory);
    if error.kind != super::ERROR_NONE {
        if error.message.is_null() {
            lua.push_nil();
        } else {
            lua.push_cstr(core::ffi::CStr::from_ptr(error.message.cast()));
        }
        reovim_api_direct_api_clear_error(&mut error);
        lua.rethrow_error();
    }
    i32::from(request)
});
runtime!(reovim_lua_rpcnotify,(h,state:*mut State)->i32,{
    reovim_lua_rpc(state, false)
});
runtime!(reovim_lua_rpcrequest,(h,state:*mut State)->i32,{
    if !reovim_lua_deferred_safe() {
        LuaStack::from_raw(state).raise_fast_api_disabled("rpcrequest");
    }
    reovim_lua_rpc(state, true)
});
/// Pushes `vim._on_key`, or nil when it is the one of the runtime and has no callback to call; raises a Lua error if it
/// is missing or not a function.
///
/// Its upvalue holds, weakly, the last function that was found there, and the table of callbacks if it is the runtime's.
///
/// # Safety
/// Only called by `lua_pcall`, which passes a valid `LuaStack`.
extern "C-unwind" fn on_key_lookup(lua: LuaStack) -> i32 {
    const SEEN: i32 = GLOBALS - 1;
    const FUNCTION: i32 = 2;
    lua.get_field(GLOBALS, c"vim");
    lua.get_field(-1, c"_on_key");
    lua.check_type(-1, 6);
    lua.raw_geti(SEEN, 1);
    if !lua.raw_equal(-1, FUNCTION) {
        push_on_key_callbacks(lua, FUNCTION);
        lua.raw_seti(SEEN, 2);
        lua.push_value(FUNCTION);
        lua.raw_seti(SEEN, 1);
    }
    lua.raw_geti(SEEN, 2);
    if lua.type_at(-1) == LUA_TABLE {
        lua.push_nil();
        if !lua.next(-2) {
            lua.push_nil();
            return 1;
        }
    }
    lua.push_value(FUNCTION);
    1
}

/// Pushes the table of callbacks of the function at `function` if that is `vim._on_key` of the runtime, else false.
fn push_on_key_callbacks(lua: LuaStack, function: i32) {
    let top = lua.get_top();
    lua.get_field(GLOBALS, c"debug");
    if lua.type_at(-1) == LUA_TABLE {
        lua.get_field(top + 1, c"getinfo");
        lua.get_field(top + 1, c"getupvalue");
        if lua.type_at(-1) == 6 && lua.type_at(-2) == 6 {
            lua.push_value(top + 2);
            lua.push_value(function);
            lua.push_cstr(c"S");
            lua.call(2, 1);
            lua.get_field(-1, c"source");
            let is_runtime = lua.bytes_at(-1) == b"vim/_core/editor";
            for index in 1..=if is_runtime { 60 } else { 0 } {
                lua.set_top(top + 3);
                lua.push_value(-1);
                lua.push_value(function);
                lua.push_integer(index);
                lua.call(2, 2);
                if lua.type_at(-2) != 4 {
                    break;
                }
                if lua.bytes_at(-2) == b"on_key_cbs" && lua.type_at(-1) == LUA_TABLE {
                    lua.replace(top + 1);
                    lua.set_top(top + 1);
                    return;
                }
            }
        }
    }
    lua.set_top(top);
    lua.push_bool(false);
}

/// Pushes a new closure of `on_key_lookup`.
fn push_on_key_lookup(lua: LuaStack) {
    lua.create_table(2, 0);
    lua.create_table(0, 1);
    lua.push_cstr(c"v");
    lua.set_field(-2, c"__mode");
    lua.set_metatable(-2);
    lua.push_cclosure(on_key_lookup, 1);
}
runtime!(reovim_lua_execute_on_key,(h,key:i32,typed:*mut u8)->bool,{
    if crate::lua::converter::executor::retired::reovim_lua_key_recursive.load(Ordering::Relaxed) {
        return false;
    }
    entry_trace::record("nlua_execute_on_key", None);
    ON_KEY_LUA_ROUNDTRIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::lua::converter::executor::retired::reovim_lua_key_recursive.store(true, Ordering::Relaxed);
    let mut buffer = [0u8; 67];
    let length = retired::special_to_buf(key, reovim_base::editor_globals::mod_mask(), false, buffer.as_mut_ptr()) as usize;
    retired::vim_unescape_ks(typed);
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    // Look `_G.vim` up on every key, as upstream: a plugin may replace `_G.vim`.
    // Cache the static lookup closure in the registry to avoid a GC closure alloc per key.
    push_cached(
        lua,
        &ON_KEY_LOOKUP_STATE,
        &ON_KEY_LOOKUP_REF,
        push_on_key_lookup,
    );
    if lua.pcall(0, 1, 0) != 0 {
        report(lua, c"E5108: Lua: %.*s");
        return false;
    }
    if lua.type_at(-1) == 0 {
        lua.pop(1);
        crate::lua::converter::executor::retired::reovim_lua_key_recursive.store(false, Ordering::Relaxed);
        return false;
    }
    let _script = Script::runs();
    lua.push_bytes(&buffer[..length]);
    lua.push_cstr(core::ffi::CStr::from_ptr(typed.cast()));
    let interrupted = reovim_base::editor_globals::got_int();
    reovim_base::editor_globals::set_got_int(false);
    let mut discard = false;
    if lua.pcall(2, 1, 0) != 0 {
        reovim_lua_error(
            state,
            retired::reovim_lua_translate(c"vim.on_key() callbacks: %.*s".as_ptr().cast()));
    } else {
        if lua.type_at(-1) == BOOLEAN {
            discard = lua.to_bool(-1);
        }
        lua.pop(1);
    }
    reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | interrupted);
    crate::lua::converter::executor::retired::reovim_lua_key_recursive.store(false, Ordering::Relaxed);
    discard
});
runtime!(reovim_lua_init_defaults,(_h)->(),{
    entry_trace::record("nlua_init_defaults", None);
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    lua.get_field(GLOBALS, c"require");
    lua.push_cstr(c"vim._core.defaults");
    if pcall_lua(lua, 1, 0) != 0 {
        let err = if lua.is_string(-1) {
            lua.bytes_at(-1).as_ptr()
        } else {
            ptr::null()
        };
        retired::fprintf(retired::stderr, retired::s(c"%s\n"), err);
    }
});

runtime!(reovim_lua_viml_fast,(_h,name:*const u8)->bool,{
    find(CStr::from_ptr(name.cast()).to_bytes()).is_some_and(|place| DEFINITIONS[place].fast)
});
#[repr(C, align(16))]
struct TryStorage([u8; 128]);
runtime!(reovim_lua_call,(h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let name_slice = lua.check_lstring(1);
    let (name, length) = (name_slice.as_ptr(), name_slice.len());
    if crate::lua::converter::executor::retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) != 0
        && !reovim_lua_viml_fast(name)
    {
        let truncated = &name_slice[..name_slice.len().min(100)];
        let label = format!("Vimscript function \"{}\"", String::from_utf8_lossy(truncated));
        lua.raise_fast_api_disabled(&label);
    }
    let count = lua.get_top() - 1;
    if count == 0 && length == 6 && name_slice == b"getcwd" {
        let mut cwd = [0u8; 4096];
        lua.push_bytes(crate::value::fs::getcwd_current(&mut cwd));
        return 1;
    }
    if count > 20 {
        lua.raise_error("Function called with too many arguments");
    }
    const EMPTY_VALUE: Value = Value::new(TypedPayload::Unknown);
    let mut args = [EMPTY_VALUE; 21];
    // Mutable stack scratch for short NUL-free string arguments: Vimscript builtins
    // (e.g. `f_mkdir`) may mutate `argv[i].vval.v_string` in-place, so we must never
    // hand out a pointer into LuaJIT's interned string table.
    let mut str_buf = [0u8; 512];
    let mut str_pos: usize = 0;
    let mut converted = 0;
    let mut borrowed_mask: u32 = 0;
    while converted < count {
        let slot = converted + 2;
        let idx = converted as usize;
        match lua.type_at(slot) {
            0 => {
                // LUA_TNIL -> VAR_SPECIAL (v:null)
                args[idx] = Value::new(TypedPayload::Special(0));
            }
            1 => {
                // LUA_TBOOLEAN -> VAR_BOOL
                args[idx] = Value::new(TypedPayload::Bool(i32::from(lua.to_bool(slot))));
            }
            3 => {
                // LUA_TNUMBER -> VAR_NUMBER or VAR_FLOAT
                let number = lua.to_number(slot);
                if number > i64::MAX as f64
                    || number < (i64::MIN as f64)
                    || (number as i64) as f64 != number
                {
                    args[idx] = Value::new(TypedPayload::Float(number));
                } else {
                    args[idx] = Value::new(TypedPayload::Number(number as i64));
                }
            }
            4 => {
                // LUA_TSTRING -> copy short NUL-free strings into the mutable stack scratch
                // buffer (zero xmalloc/xfree without aliasing LuaJIT's interned string table);
                // fall back to pop_value for embedded NULs (Blobs) or strings exceeding scratch.
                let text = lua.bytes_at(slot);
                let slen = text.len();
                if slen < str_buf.len() - str_pos && !text.contains(&0) {
                    str_buf[str_pos..str_pos + slen].copy_from_slice(text);
                    str_buf[str_pos + slen] = 0;
                    let dst_ptr = str_buf[str_pos..].as_mut_ptr();
                    // INVARIANT: Never hand Lua-owned memory to code that may write it
                    // (e.g. Vimscript builtins like `f_mkdir` mutate `argv[i].vval.v_string`
                    // in-place). `dst_ptr` must always point into our mutable stack scratch.
                    debug_assert_ne!(
                        dst_ptr.cast_const(),
                        text.as_ptr(),
                        "reovim_lua_call must never alias Lua-owned string memory into a mutable Value"
                    );
                    str_pos += slen + 1;
                    args[idx] = Value::new(TypedPayload::Text(dst_ptr));
                    borrowed_mask |= 1u32 << converted;
                } else {
                    lua.push_value(slot);
                    if !reovim_lua_pop_value(lua, &mut args[idx]) {
                        reovim_api_indirect_reovim_lua_argument_conversion_error(&mut error, converted + 1);
                        break;
                    }
                }
            }
            _ => {
                lua.push_value(slot);
                if !reovim_lua_pop_value(lua, &mut args[idx]) {
                    reovim_api_indirect_reovim_lua_argument_conversion_error(&mut error, converted + 1);
                    break;
                }
            }
        }
        converted += 1;
    }
    if error.kind == super::ERROR_NONE {
        reovim_base::editor_globals::set_force_abort(false);
        reovim_base::editor_globals::set_suppress_errthrow(false);
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_did_emsg(0);
        let mut result = Value::new(TypedPayload::Number(0));
        let saved = reovim_api_indirect_reovim_lua_context();
        let mut tried = TryStorage([0u8; 128]);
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
            && call_function(
                CStr::from_ptr(name.cast()).to_bytes(),
                &mut args[..=count as usize],
                &mut result,
            ) == FuncCallError::Ok;
        if !direct_ok {
            let mut execution = crate::value::expression::evaluator::FuncExec::evaluated();
            execution.firstline = crate::value::window::host::curwin_live()
                .expect("live curwin")
                .read(reovim_base::typed_refs::win::CURSOR)
                .line;
            execution.lastline = execution.firstline;
            userfunc::reovim_user_call_func(
                name,
                length as i32,
                &mut result,
                count,
                args.as_mut_ptr(),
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
            match result.payload() {
                TypedPayload::Number(number) => lua.push_number(number as f64),
                TypedPayload::Text(_) => {
                    let s = crate::lua::OwnedCAlloc::from_xmalloc(result.text_ptr());
                    if s.is_null() {
                        lua.push_bytes(&[]);
                    } else {
                        lua.push_cstr(core::ffi::CStr::from_ptr(s.as_ptr().cast()));
                    }
                }
                TypedPayload::Float(float) => lua.push_number(float),
                TypedPayload::Bool(small @ (0 | 1)) => lua.push_bool(small == 1),
                _ => {
                    encode::push_value(lua, &mut result, 0);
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
            crate::value::typval_retired::entry_tv_clear(&mut args[converted as usize]);
        }
    }
    if error.kind != super::ERROR_NONE {
        lua.push_cstr(core::ffi::CStr::from_ptr(error.message.cast()));
        reovim_api_direct_api_clear_error(&mut error);
        lua.rethrow_error();
    }
    1
});

runtime!(reovim_lua_common_vim_init,(h,state:*mut State,thread:bool,standalone:bool)->(),{
    let lua = LuaStack::from_raw(state);
    crate::lua::rvim_git::register(lua);
    crate::lua::diagnostic_store::register(lua);
    let refs = reovim_lua_new_ref_state(state, thread);
    lua.set_field(REGISTRY, c"nlua.ref_state");
    lua.push_bool(thread);
    lua.set_field(REGISTRY, c"nvim.thread");
    lua.register_raw_fn(-2, c"is_thread", retired::nlua_is_thread);
    lua.new_userdata(0);
    lua.create_table(0, 0);
    lua.register_raw_fn(-2, c"__tostring", retired::nlua_nil_tostring);
    lua.register_raw_fn(-2, c"__index", retired::nlua_nil_index);
    lua.register_raw_fn(-2, c"__newindex", retired::nlua_nil_index);
    lua.set_metatable(-2);
    (*refs).nil = reference(lua, &mut *refs, -1);
    lua.push_value(-1);
    lua.set_field(REGISTRY, c"mpack.NIL");
    lua.set_field(-2, c"NIL");
    lua.create_table(0, 0);
    lua.register_raw_fn(-2, c"__tostring", retired::nlua_empty_dict_tostring);
    (*refs).empty_dict = reference(lua, &mut *refs, -1);
    lua.push_value(-1);
    lua.set_field(REGISTRY, c"mpack.empty_dict");
    lua.set_field(-2, c"_empty_dict_mt");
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
    lua.push_value(-1);
    lua.set_field(-3, c"uv");
    lua.push_value(-1);
    lua.set_field(-3, c"loop");
    lua.get_field(GLOBALS, c"package");
    lua.get_field(-1, c"loaded");
    lua.push_value(-3);
    lua.set_field(-2, c"luv");
    lua.pop(3);
});
runtime!(reovim_lua_state_init,(h,state:*mut State)->bool,{
    let lua = LuaStack::from_raw(state);
    lua.register_raw_fn(GLOBALS, c"print", retired::nlua_print);
    lua.get_field(GLOBALS, c"debug");
    lua.register_raw_fn(-2, c"debug", retired::nlua_debug);
    lua.pop(1);
    if cfg!(windows) {
        lua.get_field(GLOBALS, c"os");
        lua.register_raw_fn(-2, c"getenv", retired::reovim_lua_getenv_callback);
        lua.pop(1);
    }
    lua.create_table(0, 0);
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
        lua.register_raw_fn(-2, name, function);
    }
    reovim_lua_common_vim_init(state, false, false);
    if !(*crate::startup::globals_retired::time_fd.get().cast_const().cast::<*mut core::ffi::c_void>()).is_null() {
        lua.get_field(GLOBALS, c"require");
        crate::lua::converter::executor::retired::require_ref.store(reovim_lua_ref_global(state, -1), Ordering::Relaxed);
        lua.pop(1);
        lua.register_raw_fn(GLOBALS, c"require", retired::nlua_require);
    }
    retired::nlua_treesitter_init(lua);
    super::stdlib::reovim_lua_std_add_stdlib(state, false);
    #[cfg(feature = "selftest")]
    register_function(state, -2, c"_rvi_selftest".as_ptr().cast(), crate::api::selftest::nlua_rvi_selftest);
    crate::lua::rvim_explorer::register_on_vim(lua);
    crate::lua::rvim_whichkey::register_on_vim(lua);
    super::treesitter::highlight::register_on_vim(lua);
    lua.get_field(-1, c"rvim");
    if lua.type_at(-1) == TABLE {
        lua.push_cclosure(rvim_load_embedded_stdlib, 0);
        lua.set_field(-2, c"load_embedded_stdlib");
    }
    lua.pop(1);
    lua.set_field(GLOBALS, c"vim");
    reovim_lua_init_packages(state, false)
});
runtime!(reovim_lua_init_state,(h,thread:bool)->*mut State,{
    let in_script = crate::lua::converter::executor::retired::in_script.load(Ordering::Relaxed);
    if !in_script && retired::reovim_lua_main_thread_current() {
        crate::runtime::reovim_runtime_search_path_validate();
    }
    let Some(vm) = OwnedLuaState::try_new() else {
        return ptr::null_mut();
    };
    vm.open_libs();
    let lua = vm.stack();
    let state = lua.as_ptr();
    if !in_script {
        lua.register_raw_fn(GLOBALS, c"print", retired::nlua_print);
    }
    lua.push_integer(0);
    lua.set_field(REGISTRY, c"nlua.refcount");
    lua.create_table(0, 0);
    reovim_lua_common_vim_init(state, thread, in_script);
    super::stdlib::reovim_lua_std_add_stdlib(state, true);
    if !in_script {
        lua.create_table(0, 0);
        lua.register_raw_fn(-2, c"nvim__get_runtime", retired::nlua_thr_api_nvim__get_runtime);
        lua.set_field(-2, c"api");
    }
    lua.set_field(GLOBALS, c"vim");
    reovim_lua_init_packages(state, in_script);
    lua.get_field(GLOBALS, c"package");
    lua.get_field(-1, c"loaded");
    lua.get_field(GLOBALS, c"vim");
    lua.set_field(-2, c"vim");
    lua.pop(2);
    vm.into_raw()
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
    drop(OwnedLuaState::from_stack(lua));
});
runtime!(reovim_lua_free_all_mem,(h)->(),{
    if (*crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>()).is_null() {
        return;
    }
    let state = *crate::lua::converter::executor::retired::global_lstate.get().cast::<*mut crate::lua::converter::State>();
    reovim_lua_unref_global(state, crate::lua::converter::executor::retired::require_ref.load(Ordering::Relaxed));
    reovim_lua_common_free_all_mem(state);
    retired::nlua_treesitter_free();
});
runtime!(reovim_lua_init,(h,args:*mut *mut u8,count:i32,arg0:i32)->(),{
    entry_trace::record("nlua_init", None);
    if !TRACK_REFS.is_null() && retired::os_env_exists(c"NVIM_LUA_NOTRACK".as_ptr().cast(), true)
    {
        *TRACK_REFS = true;
    }
    let Some(vm) = OwnedLuaState::try_new() else {
        retired::fputs(
            retired::reovim_lua_translate(
                c"E970: Failed to initialize Lua interpreter\n"
                    .as_ptr()
                    .cast(),
            ),
            retired::stderr,
        );
        retired::os_exit(1);
    };
    vm.open_libs();
    let state = vm.into_raw();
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
    if reovim_base::option_values::VERBOSE.get() <= 0 {
        return;
    }
    let state = *crate::lua::converter::executor::retired::active_lstate.get().cast::<*mut crate::lua::converter::State>();
    if state.is_null() {
        return;
    }
    let mut storage = DebugStorage([0u8; 512]);
    let info = storage.0.as_mut_ptr().cast::<c_void>();
    let mut level = 1;
    loop {
        if lua_getstack(state, level, info) != 1
            || lua_getinfo(state, c"nSl".as_ptr().cast(), info) == 0
        {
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
});
runtime!(reovim_lua_ui_attach,(h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let namespace = lua.check_integer(1) as u32;
    if !reovim_api_direct_ns_initialized(namespace) {
        lua.raise_error("invalid ns_id");
    }
    if lua.type_at(2) != TABLE {
        lua.raise_error("opts must be a table");
    }
    if lua.type_at(3) != 6 {
        lua.raise_error("callback must be a Lua function");
    }
    let mut widgets = [false; 5];
    let mut any = false;
    lua.push_value(2);
    lua.push_nil();
    while lua.next(-2) {
        let bytes = lua.bytes_at(-2);
        let enabled = lua.to_bool(-1);
        let mut found = false;
        if bytes == b"set_cmdheight" {
            reovim_base::editor_globals::set_ui_refresh_cmdheight(enabled);
            found = true;
        } else {
            for (widget, name) in widgets.iter_mut().zip(reovim_base::editor_globals::UI_EXT_NAMES) {
                if bytes == name.to_bytes() {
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
            lua.raise_error([b"Unexpected key: ", bytes].concat());
        }
        lua.pop(1);
    }
    if !any {
        lua.raise_error("opts table must contain at least one 'true' ext_widget");
    }
    let callback = reovim_lua_ref_global(state, 3);
    retired::ui_add_cb(namespace, callback, widgets.as_mut_ptr());
    reovim_base::editor_globals::set_ui_refresh_cmdheight(true);
    0
});
runtime!(reovim_lua_ui_detach,(_h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let namespace = lua.check_integer(1) as u32;
    if !reovim_api_direct_ns_initialized(namespace) {
        lua.raise_error("invalid ns_id");
    }
    retired::ui_remove_cb(namespace, false);
    0
});
runtime!(reovim_lua_thread_runtime,(_h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    if lua.get_top() != 3 {
        lua.raise_error("Expected 3 arguments");
    }
    lua.check_type(-1, TABLE);
    lua.get_field(-1, c"is_lua");
    if lua.type_at(-1) != BOOLEAN {
        lua.raise_error("is_lua is not a boolean");
    }
    let is_lua = lua.to_bool(-1);
    lua.pop(2);
    lua.check_type(-1, BOOLEAN);
    let all = lua.to_bool(-1);
    lua.pop(1);
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let pattern = reovim_lua_pop_array(lua, ptr::null_mut(), &mut error);
    if error.kind != super::ERROR_NONE {
        lua.push_where(1);
        lua.push_cstr(core::ffi::CStr::from_ptr(error.message.cast()));
        reovim_api_direct_api_clear_error(&mut error);
        lua.concat(2);
        lua.rethrow_error();
    }
    let result = crate::runtime::named::reovim_runtime_get_named_thread(is_lua, pattern, all);
    reovim_lua_push_array(lua, result, 1);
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
        crate::message::semsg_multiline_fmt(reovim_base::message_kind::MessageKind::LuaError,format, &[crate::message::FormatArg::from_ptr(text)]);
    }
    if !text.is_null() {
        drop(std::ffi::CString::from_raw(text.cast()));
    }
});
runtime!(reovim_lua_run_script,(h,args:*mut *mut u8,count:i32,arg0:i32)->!,{
    crate::lua::converter::executor::retired::in_script.store(true, Ordering::Relaxed);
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
    let name_len = crate::garray::string_len(name);
    let name_bytes = if name_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(name, name_len)
    };
    let mut source = build_command(name_bytes, b"return ", b"");
    let mut value = ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: source.as_mut_ptr(),
                size: source.len(),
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
    reovim_api_direct_api_clear_error(&mut error);
    result.kind == 1 && result.data.boolean
});

#[repr(C, align(16))]
struct DebugStorage([u8; 512]);
const _: () = assert!(
    core::mem::size_of::<DebugStorage>()
        >= crate::lua::converter::executor::retired::LUA_DEBUG_SIZE
);
/// What the editor shows for the Lua function `reference`: where its definition is, if known.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_funcref_text(reference: i32) -> CString {
    let text = lua_definition(reference).unwrap_or_else(|| {
        crate::script::ScriptEngine::Lua
            .label(reference)
            .into_bytes()
    });
    CString::new(text).unwrap_or_default()
}

/// `<Lua 3: ~/file.lua:12>`, when the function `reference` comes from a file.
fn lua_definition(reference: i32) -> Option<Vec<u8>> {
    use crate::lua::converter::executor::retired::{LUA_DEBUG_DEFINED, LUA_DEBUG_SOURCE};
    // SAFETY: the editor calls this on the main thread, whose Lua state is live or null.
    // `lua_getinfo` pops the function and fills `info`; its source text lives as long as the
    // function, which the registry holds.
    unsafe {
        let state = ensure_global_lstate();
        if state.is_null() {
            return None;
        }
        let lua = LuaStack::from_raw(state);
        if !lua.check_stack(1) {
            return None;
        }
        reovim_lua_push_ref(state, reference);
        if lua.type_at(-1) != 6 {
            lua.pop(1);
            return None;
        }
        let mut storage = DebugStorage([0u8; 512]);
        let info = storage.0.as_mut_ptr().cast::<c_void>();
        if lua_getinfo(state, c">S".as_ptr().cast(), info) == 0 {
            return None;
        }
        let source = *info.byte_add(LUA_DEBUG_SOURCE).cast::<*const u8>();
        let line = *info.byte_add(LUA_DEBUG_DEFINED).cast::<i32>();
        if *source != b'@' || line < 0 {
            return None;
        }
        let source = crate::lua::OwnedCAlloc::from_xmalloc(retired::home_replace_save(
            ptr::null_mut(),
            source.add(1),
        ));
        let source = CStr::from_ptr(source.as_ptr().cast()).to_bytes();
        let mut text = Vec::with_capacity(source.len() + 40);
        let _ = write!(text, "<Lua {reference}: ");
        text.extend_from_slice(source);
        let _ = write!(text, ":{line}>");
        Some(text)
    }
}

runtime!(reovim_lua_ex_luado,(h,command:*mut crate::value::abi_types::Exarg)->(),{
    let command = command.cast::<crate::value::expression::evaluator::userfunc::ExCommand>();
    if retired::u_save(
        (*command).firstline.wrapping_sub(1),
        (*command).lastline.wrapping_add(1),
    ) == 0
    {
        crate::message::emsg_cstr(c"cannot save undo information");
        return;
    }
    let code = (*command).arg;
    let command_length = crate::garray::string_len(code);
    let code_slice = if command_length == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(code, command_length)
    };
    let output = build_command(code_slice, b"return function(line, linenr) ", b" end");
    let state = ensure_global_lstate();
    let lua = LuaStack::from_raw(state);
    if lua.load_buffer(&output, c":luado") != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5109: Lua: %.*s".as_ptr().cast()));
        return;
    }
    if pcall_lua(lua, 0, 1) != 0 {
        reovim_lua_error(state, retired::reovim_lua_translate(c"E5110: Lua: %.*s".as_ptr().cast()));
        return;
    }
    let previous = crate::value::window::host::curbuf_live().map(reovim_base::typed_refs::LiveBuffer::raw);
    let mut line = (*command).firstline;
    while line <= (*command).lastline {
        let Some(live_buf) = crate::value::window::host::curbuf_live() else {
            break;
        };
        if line > live_buf.line_count() {
            break;
        }
        let buffer = live_buf.as_ptr();
        lua.push_value(-1);
        let old = retired::ml_get_buf(buffer, line);
        let old_length = retired::ml_get_buf_len(buffer, line);
        lua.push_cstr(core::ffi::CStr::from_ptr(old.cast()));
        lua.push_number(f64::from(line));
        if pcall_lua(lua, 2, 1) != 0 {
            reovim_lua_error(state, retired::reovim_lua_translate(c"E5111: Lua: %.*s".as_ptr().cast()));
            break;
        }
        let Some(live_buf_after) = crate::value::window::host::curbuf_live() else {
            break;
        };
        if Some(live_buf_after.raw()) != previous || line > live_buf_after.line_count() {
            break;
        }
        if lua.is_string(-1) {
            let new = lua.bytes_at(-1);
            let new_length = new.len();
            let transformed = allocation::reovim_xmallocz(new_length).cast::<u8>();
            if new_length > 0 {
                ptr::copy_nonoverlapping(new.as_ptr(), transformed, new_length);
            }
            for index in 0..new_length {
                if *transformed.add(index) == 0 {
                    *transformed.add(index) = b'\n';
                }
            }
            retired::ml_replace(line, transformed, false);
            crate::storage::change::inserted_bytes(line, 0, old_length, new_length as i32);
        }
        lua.pop(1);
        line = line.wrapping_add(1);
    }
    lua.pop(1);
    crate::cursor::check_cursor(
        crate::value::window::host::curwin_live().expect("there is a current window"),
    );
    retired::redraw_curbuf_later(crate::lua::converter::executor::retired::UPD_NOT_VALID);
});
runtime!(reovim_lua_debug,(h,state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let args = [
        Value::with_lock(TypedPayload::Text(c"lua_debug> ".as_ptr().cast_mut().cast()), 2),
        Value::new(TypedPayload::Unknown),
    ];
    loop {
        lua.set_top(0);
        let mut input = Value::new(TypedPayload::Unknown);
        retired::get_user_input(args.as_ptr(), &mut input, false, false);
        let input = &mut input as *mut Value;
        if retired::ui_has(retired::UI_CMDLINE) {
            { let __buf = crate::startup::globals_retired::IObuff.get().cast::<u8>(); let __out = core::slice::from_raw_parts_mut(__buf, retired::IOSIZE); let __tb = core::ffi::CStr::from_ptr((*input).text_ptr().cast()).to_bytes(); retired::format_lua_debug_line_into(__out, __tb); retired::ui_ext_cmdline_block_append(0, __buf); }
        } else {
            retired::msg_putchar(10);
        }
        let text = (*input).text_ptr();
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
        let text_bytes = core::slice::from_raw_parts(text, crate::garray::string_len(text));
        if lua.load_buffer(text_bytes, c"=(debug command)") != 0 {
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
fn modifier(index: usize) -> i32 {
    // SAFETY: `CMDMOD_OFFSETS[index]` is bounds-checked and indexes a valid `i32` field of main-thread `cmdmod`.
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
    let lua = LuaStack::from_raw(state);
    let reference = *user
        .byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[if preview { 3 } else { 4 }])
        .cast::<i32>();
    reovim_lua_push_ref(state, reference);
    lua.create_table(0, 0);
    let ucmd_name = *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[0]).cast::<*const u8>();
    lua.push_cstr(core::ffi::CStr::from_ptr(ucmd_name.cast()));
    lua.set_field(-2, c"name");
    lua.push_bool((*command).force == 1);
    lua.set_field(-2, c"bang");
    lua.push_integer((*command).firstline as isize);
    lua.set_field(-2, c"line1");
    lua.push_integer((*command).lastline as isize);
    lua.set_field(-2, c"line2");
    lua.create_table(0, 0);
    lua.push_cstr(core::ffi::CStr::from_ptr((*command).arg.cast()));
    lua.push_value(-1);
    lua.set_field(-4, c"args");
    let flags = *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[1]).cast::<u32>();
    if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[0] != 0 {
        if flags & crate::lua::converter::executor::retired::ARGUMENT_FLAGS[1] != 0 || crate::garray::string_len((*command).arg) != 0 {
            lua.raw_seti(-2, 1);
        } else {
            lua.pop(1);
        }
    } else if (*command).args.is_null() {
        lua.pop(1);
        let length = crate::garray::string_len((*command).arg);
        let mut end = 0;
        let mut size = 0;
        let mut buffer = vec![0u8; length];
        let mut done = false;
        let mut index = 1;
        while !done {
            done = retired::uc_split_args_iter((*command).arg, length, &mut end, buffer.as_mut_ptr(), &mut size);
            if size > 0 {
                lua.push_bytes(&buffer[..size]);
                lua.raw_seti(-2, index);
                index += 1;
            }
        }
    } else {
        lua.pop(1);
        for index in 0..(*command).argc {
            let arg_ptr = *(*command).args.add(index);
            let arg_len = *(*command).arg_lengths.add(index);
            let slice = if arg_ptr.is_null() || arg_len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(arg_ptr, arg_len)
            };
            lua.push_bytes(slice);
            lua.raw_seti(-2, index as i32 + 1);
        }
    }
    lua.set_field(-2, c"fargs");
    let reg = [(*command).register as u8];
    lua.push_bytes(if reg[0] == 0 { &[] } else { &reg });
    lua.set_field(-2, c"reg");
    lua.push_integer((*command).address_count as isize);
    lua.set_field(-2, c"range");
    lua.push_integer(
        if (*command).address_count > 0 {
            (*command).lastline as isize
        } else {
            *user.byte_add(crate::lua::converter::executor::retired::UCMD_OFFSETS[2]).cast::<i64>() as isize
        },
    );
    lua.set_field(-2, c"count");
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
    lua.push_bytes(&[nargs]);
    lua.set_field(-2, c"nargs");
    let mut buffer = [0u8; 200];
    retired::uc_mods(&mut buffer, crate::startup::globals_retired::cmdmod.get().cast_const().cast(), false);
    lua.push_cstr(core::ffi::CStr::from_ptr(buffer.as_ptr().cast()));
    lua.set_field(-2, c"mods");
    lua.create_table(0, 0);
    lua.push_integer(modifier(2).wrapping_sub(1) as isize);
    lua.set_field(-2, c"tab");
    lua.push_integer(modifier(3).wrapping_sub(1) as isize);
    lua.set_field(-2, c"verbose");
    let split = modifier(1);
    let names = [c"aboveleft", c"belowright", c"topleft", c"botright"];
    let mut name = c"";
    for (index, candidate) in names.into_iter().enumerate() {
        if split & crate::lua::converter::executor::retired::SPLIT_FLAGS[index] != 0 {
            name = candidate;
            break;
        }
    }
    lua.push_cstr(name);
    lua.set_field(-2, c"split");
    for (index, name) in [c"vertical", c"horizontal"].into_iter().enumerate() {
        lua.push_bool(modifier(1) & crate::lua::converter::executor::retired::SPLIT_FLAGS[index + 4] != 0);
        lua.set_field(-2, name);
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
        lua.push_bool(modifier(0) & crate::lua::converter::executor::retired::MODIFIER_FLAGS[index] != 0);
        lua.set_field(-2, name);
    }
    lua.set_field(-2, c"smods");
    if preview {
        lua.push_integer(retired::cmdpreview_get_ns() as isize);
        let buffer = retired::cmdpreview_get_bufnr();
        if buffer != 0 {
            lua.push_integer(buffer as isize);
        } else {
            lua.push_nil();
        }
    }
    if pcall_lua(
        lua,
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
    if preview && lua.is_number(-1) {
        result = lua.to_integer(-1) as i32;
        if (0..=2).contains(&result) {
            lua.pop(1);
        } else {
            result = 0;
        }
    }
    result
});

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

    #[test]
    fn format_lua_error_line_substitutes_placeholder_and_appends_newline() {
        assert_eq!(
            format_lua_error_line(b"E5108: Lua: %.*s", b"bad arg"),
            b"E5108: Lua: bad arg\n"
        );
        assert_eq!(
            format_lua_error_line(b"E5108: Lua: %.*s", b"a\0b"),
            b"E5108: Lua: a\n"
        );
        assert_eq!(
            format_lua_error_line(b"prefix %.*s suffix", b""),
            b"prefix  suffix\n"
        );
        assert_eq!(
            format_lua_error_line(b"plain message", b"ignored"),
            b"plain message\n"
        );
    }
}
