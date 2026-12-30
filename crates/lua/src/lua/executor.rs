//! Lua invocation and reference ownership, without Rust destructors across Lua errors.
use super::*;
use crate::api::incoming::{
    reovim_api_direct_ns_initialized, reovim_api_indirect_reovim_lua_context,
};
use crate::builtin_definitions::{DEFINITIONS, find};
use crate::filesystem::buffered::BufferedFile;
use crate::lua::stack::{At, LuaStack, OwnedLuaState, entries, entry, late_error_waits};
use crate::script::{Call, Keep, api_build::Slots, api_own::set_error, api_value::truncate_at_nul};
use crate::value::TypedPayload;
use crate::value::ex_command::ExCommand;
use crate::value::expression::evaluator::builtin_table::call_function;
use crate::value::expression::evaluator::userfunc::FuncCallError;
use core::ffi::CStr;
use core::sync::atomic::Ordering;
use reovim_base::{expand::Expand, found_names::FoundNames, late_error, own_work::Script};
use std::{ffi::CString, io::Write as _};
const REGISTRY: i32 = -10000;
const GLOBALS: i32 = -10002;

/// The state in `slot`, which is null until Lua starts.
fn state_of(slot: &'static core::sync::atomic::AtomicPtr<State>) -> Option<LuaStack<'static>> {
    let state = slot.load(Ordering::Acquire);
    // SAFETY: Lua entry points run on the main thread, which owns the slots; what is in them is null or
    // a live state.
    (!state.is_null()).then(|| unsafe { LuaStack::from_raw(state) })
}

/// The state of the editor; `None` until Lua starts.
#[inline]
pub(super) fn global_lua_stack() -> Option<LuaStack<'static>> {
    state_of(&retired::global_lstate)
}

/// The state that runs: that of the editor or a coroutine.
fn active_lua_stack() -> Option<LuaStack<'static>> {
    state_of(&retired::active_lstate)
}

/// How many references to values of the main state the editor holds.
static REFERENCES: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);

/// Holds the value at `index` of the main state until [`release`].
pub(crate) fn hold(lua: LuaStack, index: impl At) -> i32 {
    lua.push_value(index);
    let reference = lua.ref_registry(REGISTRY);
    if reference > 0 {
        REFERENCES.fetch_add(1, Ordering::Relaxed);
    }
    reference
}
/// Pushes the value that [`hold`] kept and lets go of it.
pub(crate) fn push_released(lua: LuaStack, reference: i32) {
    lua.push_ref(reference);
    release(lua, reference);
}
fn release(lua: LuaStack, reference: i32) {
    if reference > 0 {
        REFERENCES.fetch_sub(1, Ordering::Relaxed);
        lua.unref_registry(REGISTRY, reference);
    }
}

/// The global Lua state; the callers hold a reference to one of its values or run Lua code, which
/// only exist between its start and its end.
fn running_lua() -> LuaStack<'static> {
    global_lua_stack().expect("Lua is not running")
}

/// Whether this is the thread of the editor.
#[cold]
pub(crate) fn on_main_thread() -> bool {
    retired::reovim_lua_main_thread_current()
}

/// A Lua module that is part of the editor; its text ends with a NUL.
pub struct Module {
    name: &'static CStr,
    data: &'static [u8],
}
/// Resolves the error object at the top of `lua` via `__tostring` (if callable) and returns
/// its string bytes, or `None` when the resulting error object is not string-convertible.
///
/// C calls `__tostring` unprotected. An error in it goes to the `pcall` around the function of the
/// editor that Lua called ([`LuaStack::raise_late`]); without one LuaJIT ends the process.
fn get_error_bytes<'a>(lua: &'a LuaStack<'_>) -> Option<&'a [u8]> {
    if lua.get_metafield(-1, c"__tostring") {
        if lua.type_at(-1) == 6 {
            lua.push_value(-2);
            if lua.pcall(1, 1, 0) != 0 {
                lua.push_value(-1);
                if !lua.raise_late() {
                    crate::lua::stack::unprotected_error(if lua.is_string(-1) {
                        lua.bytes_at(-1)
                    } else {
                        b"error object is not a string"
                    });
                }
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

/// Shows the error at the top of the stack in `message` and takes it off.
pub(super) fn report(lua: LuaStack, message: &CStr) {
    let text = get_error_bytes(&lua);
    let in_script = retired::in_script.load(Ordering::Relaxed);
    if late_error_waits() && reovim_base::editor_globals::trylevel() == 0 {
        // Nobody sees this error. Inside of an API function it is an exception, which ends the script.
    } else if in_script {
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
    let waited = late_error::waits();
    let script = Script::runs();
    let mut status = lua.pcall(nargs, nresults, -2 - nargs);
    drop(script);
    if late_error_waits() && !waited {
        // It passed a function that does not look for it.
        lua.set_top(before - nargs - 1);
        push_released(lua, late_error::take());
        status = 2;
    }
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

/// The text of an error up to its first NUL, which outlives the Lua stack.
fn owned_error(text: Option<&[u8]>) -> Option<CString> {
    CString::new(truncate_at_nul(text?)).ok()
}

fn fast_call(lua: LuaStack, nargs: i32, mut nresults: i32, flags: i32) -> i32 {
    retired::in_fast_callback.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let before = lua.get_top();
    let status = pcall_lua(lua, nargs, nresults);
    let result = if status != 0 {
        if status == retired::LUA_ERRMEM && flags & retired::LUVF_CALLBACK_NOEXIT == 0 {
            retired::exit_out_of_memory();
        }
        let text = owned_error(get_error_bytes(&lua));
        crate::event::loop_state::queue(move || {
            show_luv_error(LuvPlace::Callback, text.as_deref())
        });
        lua.pop(1);
        -status
    } else {
        if nresults == -1 {
            nresults = lua.get_top() - before + nargs + 1;
        }
        nresults
    };
    retired::in_fast_callback.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
    result
}
fn thread_call(lua: LuaStack, nargs: i32, nresults: i32, flags: i32, place: LuvPlace) -> i32 {
    let before = lua.get_top();
    let status = lua.pcall(nargs, nresults, 0);
    if status == 0 {
        if matches!(place, LuvPlace::Thread) && crate::lua::luv::is_thread_ended() {
            crate::lua::luv::clear_thread_ended(lua);
        }
        return if nresults == -1 {
            lua.get_top() - before + nargs + 1
        } else {
            nresults
        };
    }
    if crate::lua::luv::is_thread_ended() {
        if matches!(place, LuvPlace::Thread) {
            crate::lua::luv::clear_thread_ended(lua);
        }
        lua.pop(1);
        return -retired::LUA_ERRMEM;
    }
    if status == retired::LUA_ERRMEM && flags & retired::LUVF_CALLBACK_NOEXIT == 0 {
        eprintln!("{}", reovim_base::errors::E_OUTOFMEM.to_string_lossy());
        if !matches!(place, LuvPlace::Thread) {
            crate::lua::luv::mark_thread_ended(lua);
        }
        lua.pop(1);
        return -status;
    }
    let text = owned_error(lua.is_string(-1).then(|| lua.bytes_at(-1)));
    crate::event::loop_state::defer(move || show_luv_error(place, text.as_deref()));
    lua.pop(1);
    -status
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
    let count = lua.set_up_call(push_args);
    if pcall_lua(lua, count, i32::from(want_result)) != 0 {
        report(lua, c"E5108: Lua: %.*s");
        return None;
    }
    want_result.then(|| popped_value(lua))
}
/// Takes the value at the top of the stack.
fn popped_value(lua: LuaStack) -> Value {
    let mut out = Value::new(TypedPayload::Unknown);
    reovim_lua_pop_value(lua, &mut out);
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
fn pop_result(
    lua: LuaStack,
    keep: Keep,
    mut arena: Option<&mut Arena>,
    before: i32,
    error: &mut ApiError,
) -> ApiObject {
    if keep != Keep::All && lua.type_at(-1) == NIL {
        lua.pop(1);
        return nil_object();
    }
    match keep {
        Keep::First => pop_object(lua, false, arena, error),
        Keep::Truth => {
            let truth = lua.to_bool(-1);
            lua.pop(1);
            crate::script::api_object::boolean(truth)
        }
        Keep::Reference => {
            let reference = hold(lua, -1);
            lua.pop(1);
            ApiObject {
                kind: 7,
                data: ApiData { lua_ref: reference },
            }
        }
        Keep::All => {
            let first = before + 1;
            let count = lua.get_top() - before;
            let mut items = Slots::objects(arena.as_deref_mut(), count as usize);
            for index in 0..count {
                lua.push_value(first + index);
                items.push(pop_object(lua, false, arena.as_deref_mut(), error));
                if error.kind != super::ERROR_NONE {
                    break;
                }
            }
            lua.pop(count);
            if error.kind != super::ERROR_NONE {
                return nil_object();
            }
            crate::script::api_build::array(items.into_array())
        }
    }
}
/// The luv hook of the main VM for its event callbacks.
pub(crate) extern "C-unwind" fn reovim_lua_fast_call(
    lua: LuaStack,
    nargs: i32,
    nresults: i32,
    flags: i32,
) -> i32 {
    entry_trace::record("nlua_fast_call", None);
    fast_call(lua, nargs, nresults, flags)
}
/// The luv hook of a worker VM for its main function.
pub(crate) extern "C-unwind" fn reovim_lua_thread_call(
    lua: LuaStack,
    nargs: i32,
    nresults: i32,
    flags: i32,
) -> i32 {
    thread_call(lua, nargs, nresults, flags, LuvPlace::Thread)
}
/// The luv hook of a worker VM for its event callbacks.
pub(crate) extern "C-unwind" fn reovim_lua_thread_callback_call(
    lua: LuaStack,
    nargs: i32,
    nresults: i32,
    flags: i32,
) -> i32 {
    thread_call(lua, nargs, nresults, flags, LuvPlace::ThreadCallback)
}
/// The luv hook of a worker VM for a native function.
pub(crate) extern "C-unwind" fn reovim_lua_thread_c_call(
    lua: LuaStack,
    function: crate::lua::stack::SafeLuaFn,
    data: *mut c_void,
    flags: i32,
) -> i32 {
    lua.push_cclosure(function, 0);
    lua.push_lightuserdata(data);
    thread_call(lua, 1, 0, flags, LuvPlace::Thread)
}
/// Ends what [`hold`] began; nothing is left to end when Lua does not run.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_free_ref(reference: i32) {
    if let Some(lua) = global_lua_stack() {
        release(lua, reference);
    }
}
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_copy_ref(original: i32) -> i32 {
    match global_lua_stack() {
        Some(lua) if original != -2 => {
            lua.push_ref(original);
            let copy = hold(lua, -1);
            lua.pop(1);
            copy
        }
        _ => -2,
    }
}
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_ref_count() -> i32 {
    REFERENCES.load(Ordering::Relaxed)
}
/// `_G.arg`: the script or option that Lua got from the command line and what follows it.
fn init_argv(lua: LuaStack, args: &[&CStr]) {
    lua.create_table(0, 0);
    for (arg, index) in args.iter().zip(0..) {
        lua.push_cstr(arg);
        lua.raw_seti(-2, index);
    }
    lua.set_field(GLOBALS, c"arg");
}
/// `vim.in_fast_event()`.
extern "C-unwind" fn nlua_in_fast_event(lua: LuaStack) -> i32 {
    lua.push_bool(!reovim_lua_deferred_safe());
    1
}
pub extern "C-unwind" fn reovim_lua_deferred_safe() -> bool {
    retired::in_fast_callback.load(core::sync::atomic::Ordering::Relaxed) == 0
}
/// `vim.is_thread()`.
extern "C-unwind" fn nlua_is_thread(lua: LuaStack) -> i32 {
    lua.get_field(REGISTRY, c"nvim.thread");
    1
}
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
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_is_table(value: &Value) -> bool {
    lua_table_ref(value).is_some()
}
/// The name of a new function that calls the Lua table of `value`; none if it cannot be called.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_table_callable(value: &Value) -> Option<std::ffi::CString> {
    let (Some(table), Some(lua)) = (lua_table_ref(value), global_lua_stack()) else {
        return None;
    };
    lua.push_ref(table);
    let callable = lua.get_metatable(-1) && {
        lua.get_field(-1, c"__call");
        let callable = lua.type_at(-1) == 6;
        lua.pop(2);
        callable
    };
    // The new function owns the reference.
    let name = callable
        .then(|| userfunc::register_script_ref(crate::script::ScriptEngine::Lua, hold(lua, -1)));
    lua.pop(1);
    name
}
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_ref_is_function(reference: i32) -> bool {
    global_lua_stack().is_some_and(|lua| {
        lua.push_ref(reference);
        let result = lua.type_at(-1) == 6;
        lua.pop(1);
        result
    })
}
extern "C-unwind" fn nlua_nil_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"vim.NIL");
    1
}
extern "C-unwind" fn nlua_empty_dict_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"vim.empty_dict()");
    1
}
extern "C-unwind" fn nlua_nil_index(lua: LuaStack) -> i32 {
    lua.raise_error("attempt to index vim.NIL")
}
/// `luaeval()`; `result` keeps its value after an error.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_typval_eval(text: &[u8], arg: &mut Value, result: &mut Value) {
    entry_trace::record_bytes("nlua_typval_eval", Some(text));
    let code = build_command(text, b"local _A=select(1,...) return (", b")");
    call_with_values(
        &code,
        c"luaeval()",
        core::slice::from_mut(arg),
        true,
        result,
    );
}
/// Calls the function that `v:lua` names; `result` keeps its value after an error.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_typval_call(name: &[u8], args: &mut [Value], result: &mut Value) {
    entry_trace::record_bytes("nlua_typval_call", Some(name));
    let code = build_command(name, b"return ", b"(...)");
    call_with_values(&code, c"v:lua", args, false, result);
}

fn call_with_values(
    code: &[u8],
    name: &CStr,
    args: &mut [Value],
    special: bool,
    result: &mut Value,
) {
    let push = |lua: LuaStack<'_>| {
        push_values(lua, args, special);
        args.len() as i32
    };
    if let Some(value) = exec_values(code, Some(name), push, true) {
        *result = value;
    }
}
/// Calls the Lua function `reference`; false after an error, which is shown.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_typval_callable(
    reference: i32,
    args: &mut [Value],
    result: &mut Value,
) -> bool {
    entry_trace::record("nlua_typval_callable", None);
    let lua = running_lua();
    lua.push_ref(reference);
    lua.set_up_call(|lua| push_values(lua, args, false));
    if pcall_lua(lua, args.len() as i32, 1) != 0 {
        report(lua, c"Lua callback: %.*s");
        return false;
    }
    reovim_lua_pop_value(lua, result);
    true
}
/// The error value at the top of the stack as an API error.
fn write_error(lua: LuaStack, error: &mut ApiError, kind: i32) {
    let text = truncate_at_nul(lua.bytes_at(-1));
    set_error(error, kind, &[b"Lua: ", text].concat());
}
fn push_arguments(lua: LuaStack, arguments: &[ApiObject]) {
    lua.set_up_call(|lua| {
        for mut item in arguments.iter().copied() {
            push_object(lua, &mut item, 0);
        }
    });
}
/// Runs `code`, whose arguments are `...`.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_exec(
    code: &[u8],
    call: &Call<'_>,
    arena: Option<&mut Arena>,
    error: &mut ApiError,
) -> ApiObject {
    entry_trace::record_bytes("nlua_exec", Some(code));
    let lua = running_lua();
    let top = lua.get_top();
    let name = call
        .name
        .filter(|name| !name.is_empty())
        .unwrap_or(c"<nvim>");
    if lua.load_buffer(code, name) != 0 {
        write_error(lua, error, super::ERROR_VALIDATION);
        return nil_object();
    }
    push_arguments(lua, call.args);
    if pcall_lua(lua, call.args.len() as i32, 1) != 0 {
        write_error(lua, error, super::ERROR_EXCEPTION);
        return nil_object();
    }
    pop_result(lua, call.keep, arena, top, error)
}
/// Calls the function `reference` with the name and the arguments of `call`.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_call_ref(
    reference: i32,
    call: &Call<'_>,
    arena: Option<&mut Arena>,
    error: Option<&mut ApiError>,
) -> ApiObject {
    entry_trace::record_cstr(
        if call.fast {
            "nlua_call_ref_ctx"
        } else {
            "nlua_call_ref"
        },
        call.name,
    );
    let lua = running_lua();
    let top = lua.get_top();
    lua.raw_geti(REGISTRY, reference);
    let mut nargs = call.args.len() as i32;
    if let Some(name) = call.name {
        lua.push_cstr(name);
        nargs += 1;
    }
    push_arguments(lua, call.args);
    let _diag_hook_guard = if let (None, [ApiObject { kind: 6, .. }]) = (call.name, call.args)
        && crate::lua::diagnostic_store::has_diag_changed_hook()
    {
        crate::lua::diagnostic_store::maybe_inject_diag_changed_data(lua, lua.get_top());
        Some(crate::lua::diagnostic_store::suspend_diag_changed_hook())
    } else {
        None
    };
    let nresults = if call.keep == Keep::All { -1 } else { 1 };
    let mut unread = ApiError::NONE;
    if call.fast {
        if fast_call(lua, nargs, nresults, -1) < 0 {
            let error = error.unwrap_or(&mut unread);
            set_error(error, super::ERROR_EXCEPTION, b"fast context failure");
            return nil_object();
        }
    } else if pcall_lua(lua, nargs, nresults) != 0 {
        match error {
            Some(error) => write_error(lua, error, super::ERROR_EXCEPTION),
            None => report(lua, c"Lua callback: %.*s"),
        }
        return nil_object();
    }
    pop_result(lua, call.keep, arena, top, error.unwrap_or(&mut unread))
}
/// `vim.schedule()`.
extern "C-unwind" fn nlua_schedule(lua: LuaStack) -> i32 {
    if lua.type_at(1) != 6 {
        // nvim gives this one without the place of the caller.
        lua.push_cstr(c"vim.schedule: expected function");
        return lua.rethrow_error();
    }
    lua.push_nil();
    if crate::event::loop_state::main_loop_is_closing() {
        lua.push_cstr(c"main loop is closing");
        return 2;
    }
    let callback = hold(lua, 1);
    let namespace = reovim_base::editor_globals::ui_event_ns_id();
    crate::event::loop_state::queue(move || run_scheduled(callback, namespace));
    lua.push_nil();
    2
}
/// Runs what `vim.schedule` took; `namespace` is that of the UI callback that scheduled it, or 0.
fn run_scheduled(callback: i32, namespace: u32) {
    entry_trace::record("nlua_schedule_event", None);
    let lua = running_lua();
    push_released(lua, callback);
    let locks = reovim_base::live_state::SavedLocks::enter(namespace > 0);
    if pcall_lua(lua, 0, 0) != 0 {
        report(lua, c"vim.schedule callback: %.*s");
        retired::ui_remove_cb(namespace, true);
    }
    drop(locks);
}
/// Runs the built-in module whose place in the table is the upvalue.
extern "C-unwind" fn nlua_module_preloader(lua: LuaStack) -> i32 {
    let module = &retired::builtin_modules()[lua.to_integer(GLOBALS - 1) as usize];
    if lua.load_buffer_opt(module.data.strip_suffix(b"\0").unwrap_or_default(), None) != 0 {
        lua.rethrow_error();
    }
    lua.call(0, 1);
    1
}
/// Tells Lua where the built-in modules are.
fn init_packages(lua: LuaStack, standalone: bool) -> bool {
    lua.get_field(GLOBALS, c"package");
    lua.get_field(-1, c"preload");
    for (index, module) in retired::builtin_modules().iter().enumerate() {
        lua.push_integer(index as isize);
        lua.push_cclosure(nlua_module_preloader, 1);
        lua.set_field(-2, module.name);
        if reovim_base::editor_globals::nlua_disable_preload()
            && !standalone
            && module.name == c"vim.inspect"
        {
            break;
        }
    }
    lua.pop(2);
    lua.get_field(GLOBALS, c"require");
    lua.push_cstr(c"vim._init_packages");
    pcall_or_print(lua, 1)
}

/// Calls the function below `nargs` arguments; an error goes to stderr.
fn pcall_or_print(lua: LuaStack, nargs: i32) -> bool {
    if pcall_lua(lua, nargs, 0) == 0 {
        return true;
    }
    let _ = std::io::stderr().write_all(&[printed(&lua, -1), b"\n"].concat());
    false
}

/// What `%s` prints for `lua_tostring()`: the text up to a NUL, and "(null)" for a value that is
/// none.
pub(super) fn printed<'a>(lua: &'a LuaStack<'_>, at: i32) -> &'a [u8] {
    if lua.is_string(at) {
        truncate_at_nul(lua.bytes_at(at))
    } else {
        b"(null)"
    }
}
/// `os.getenv()` where the one of the C library does not see the changes of the editor.
extern "C-unwind" fn nlua_getenv(lua: LuaStack) -> i32 {
    lua.check_lstring(1);
    match crate::environment::access::getenv_bytes(lua.cstr_at(1)) {
        Some(value) => lua.push_bytes(&value),
        None => lua.push_nil(),
    }
    1
}
/// What a turn of `vim.wait` got from the condition.
enum Condition {
    /// Not yet.
    Unmet,
    /// Its error is at the top of the stack.
    Failed,
    /// So many values after the first are at the top of the stack.
    Met(i32),
}

fn wait_condition(lua: LuaStack) -> Condition {
    let top = lua.get_top();
    lua.push_value(2);
    if pcall_lua(lua, 0, -1) != 0 {
        return Condition::Failed;
    }
    let results = lua.get_top() - top;
    if results == 0 {
        return Condition::Unmet;
    }
    if !lua.to_bool(top + 1) {
        lua.set_top(top);
        return Condition::Unmet;
    }
    lua.remove(top + 1);
    Condition::Met(results - 1)
}
/// When `vim.wait()` looks at its condition again although no event came.
struct Wake {
    interval: u64,
    /// In nanoseconds; none after the only turn of an interval of zero, as with a timer of libuv.
    next: Option<u64>,
}

impl Wake {
    fn every(interval: u64) -> Self {
        let next = retired::os_hrtime().saturating_add(interval.saturating_mul(1_000_000));
        Self {
            interval,
            next: Some(next),
        }
    }

    /// The milliseconds to wait for an event when `remaining` are left; below zero is without end.
    fn wait_at_most(&mut self, remaining: i64) -> i64 {
        let Some(next) = self.next else {
            return remaining;
        };
        let now = retired::os_hrtime();
        let wait = next.saturating_sub(now).div_ceil(1_000_000);
        if wait == 0 {
            let interval = self.interval.saturating_mul(1_000_000);
            self.next = (interval > 0).then(|| now.saturating_add(interval));
        }
        let wait = i64::try_from(wait).unwrap_or(i64::MAX);
        if remaining < 0 {
            wait
        } else {
            wait.min(remaining)
        }
    }
}

/// `vim.wait()`.
extern "C-unwind" fn nlua_wait(lua: LuaStack) -> i32 {
    if !reovim_lua_deferred_safe() {
        lua.raise_fast_api_disabled(b"vim.wait");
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
    let mut wake = Wake::every(interval as u64);
    let mut condition = Condition::Unmet;
    if reovim_base::redraw_coalesce::has_deferred()
        && !reovim_base::editor_globals::updating_screen()
        && !reovim_base::live_state::command_preview()
        && reovim_base::live_state::textlock() == 0
        && reovim_base::editor_globals::redrawing_disabled() == 0
        && (reovim_base::live_state::mode_state() & 0x08) == 0
    {
        if reovim_base::editor_globals::must_redraw() != 0 {
            let _ = crate::screen::reovim_update_screen();
        }
        crate::screen::reovim_setcursor();
    }
    retired::ui_flush();
    let mut remaining = timeout;
    let mut before = if remaining > 0 {
        retired::os_hrtime()
    } else {
        0
    };
    while !(reovim_base::editor_globals::got_int()
        || late_error_waits()
        || (callable && {
            condition = wait_condition(lua);
            !matches!(condition, Condition::Unmet)
        }))
    {
        let longest = wake.wait_at_most(remaining);
        if fast_only {
            crate::event::loop_state::run_fast_or_poll(longest);
        } else {
            crate::event::loop_state::run_or_poll(longest);
        }
        if remaining == 0 {
            break;
        }
        if remaining > 0 {
            let now = retired::os_hrtime();
            let elapsed_ms = (now.wrapping_sub(before) / 1_000_000) as i64;
            if elapsed_ms > 0 {
                remaining = remaining.wrapping_sub(elapsed_ms);
                before = before.wrapping_add((elapsed_ms as u64) * 1_000_000);
                if remaining <= 0 {
                    break;
                }
            }
        }
    }
    match condition {
        Condition::Unmet => {}
        Condition::Failed => return lua.rethrow_error(),
        Condition::Met(0) => {
            lua.push_bool(true);
            lua.push_nil();
            return 2;
        }
        Condition::Met(results) => {
            lua.push_bool(true);
            lua.insert(-1 - results);
            return results + 1;
        }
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
}

/// Shows a text of `print()`.
fn show_print(text: &[u8]) {
    crate::message::show_lua_print(text);
}

/// `print()`.
extern "C-unwind" fn nlua_print(lua: LuaStack) -> i32 {
    let count = lua.get_top();
    lua.get_field(REGISTRY, c"nvim.thread");
    let thread = lua.to_bool(-1);
    lua.get_field(GLOBALS, c"tostring");
    // Nothing raises while this lives.
    let mut message = Vec::new();
    for index in 1..=count {
        lua.push_value(-1);
        lua.push_value(index);
        let status = lua.pcall(1, 1, 0);
        if status != 0 || !lua.is_string(-1) {
            drop(message);
            return print_failed(lua, index, status != 0);
        }
        if index > 1 {
            message.push(b' ');
        }
        message.extend_from_slice(lua.bytes_at(-1));
        lua.pop(1);
    }
    if thread {
        crate::event::loop_state::defer(move || show_print(&message));
    } else if !reovim_lua_deferred_safe() {
        crate::event::loop_state::queue(move || show_print(&message));
    } else {
        show_print(&message);
    }
    0
}

/// Raises why argument `index` of `print()` has no text.
#[cold]
fn print_failed(lua: LuaStack, index: i32, raised: bool) -> i32 {
    let error: &[u8] = if !raised {
        b"<Unknown error: lua_tolstring returned NULL for tostring result>"
    } else if lua.is_string(-1) {
        lua.bytes_at(-1)
    } else {
        b"[NULL]"
    };
    let mut message = format!("E5114: Converting print argument #{index}: ").into_bytes();
    message.extend_from_slice(error);
    message.truncate(retired::IOSIZE - 1);
    lua.push_bytes(&message);
    drop(message);
    lua.rethrow_error()
}

/// The `require()` that `--startuptime` puts in place of Lua's.
extern "C-unwind" fn nlua_require(lua: LuaStack) -> i32 {
    lua.check_lstring(1);
    lua.set_top(1);
    lua.get_field(REGISTRY, c"_LOADED");
    lua.get_field(2, lua.cstr_at(1));
    if lua.to_bool(-1) {
        return 1;
    }
    lua.pop(2);
    lua.push_ref(retired::require_ref.load(Ordering::Relaxed));
    lua.insert(1);
    if !retired::StartupStep::is_timed() {
        lua.get_field(GLOBALS, c"require");
        if lua.is_native(-1, nlua_require) {
            lua.push_value(1);
            lua.set_field(GLOBALS, c"require");
        }
        lua.pop(1);
        lua.call(1, 1);
        return 1;
    }
    let name = lua.cstr_at(2).to_owned();
    let step = retired::StartupStep::begin();
    let status = lua.pcall(1, 1, 0);
    step.end((status == 0).then_some(name));
    if status == 0 { 1 } else { lua.rethrow_error() }
}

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

/// All of stdin; `None` after an error or an interrupt.
fn read_stdin() -> Option<Vec<u8>> {
    let mut file = BufferedFile::stdin();
    let mut data = Vec::new();
    let whole = loop {
        let mut part = [0u8; 64];
        if reovim_base::editor_globals::got_int() {
            break false;
        }
        let Ok(read) = usize::try_from(file.read_into(&mut part)) else {
            break false;
        };
        data.extend_from_slice(&part[..read]);
        if read < part.len() {
            break true;
        }
    };
    file.close(false);
    whole.then_some(data)
}

/// Whether `loadfile` is LuaJIT's. A wrapper of the user gets every file, and so does the one of
/// `vim.loader`, which asks for the embedded files itself.
fn has_own_loadfile(lua: LuaStack) -> bool {
    lua.get_field(GLOBALS, c"loadfile");
    let own = lua.is_c_function(-1);
    lua.pop(1);
    own
}

/// Runs a file, `-` for stdin; false after an error, which is shown.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_exec_file(path_cstr: &CStr) -> bool {
    entry_trace::record_cstr("nlua_exec_file", Some(path_cstr));
    let lua = running_lua();
    let path_bytes = path_cstr.to_bytes();
    if path_bytes != b"-" && has_own_loadfile(lua) && try_load_embedded_stdlib(lua, path_bytes) {
        if pcall_lua(lua, 0, 0) != 0 {
            report(lua, c"E5113: Lua chunk: %.*s");
            return false;
        }
        return true;
    }
    if path_bytes != b"-" {
        lua.get_field(GLOBALS, c"loadfile");
        lua.set_up_call(|lua| lua.push_cstr(path_cstr));
    } else {
        let Some(data) = read_stdin() else {
            return false;
        };
        lua.get_field(GLOBALS, c"loadstring");
        lua.set_up_call(|lua| lua.push_bytes(&data));
    }
    if pcall_lua(lua, 1, 2) != 0 {
        report(lua, c"E5111: Lua: %.*s");
        return false;
    }
    if lua.type_at(-2) == NIL {
        report(lua, c"E5112: Lua chunk: %.*s");
        lua.pop(1);
        return false;
    }
    lua.pop(1);
    if pcall_lua(lua, 0, 0) != 0 {
        report(lua, c"E5113: Lua chunk: %.*s");
        return false;
    }
    true
}
/// Runs the lines of a script `name`.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_exec_lines(code: &[u8], name: &CStr) {
    entry_trace::record_cstr("nlua_exec_ga", Some(name));
    exec_values(code, Some(name), |_| 0, false);
}
/// `:lua` and `:=`.
pub fn ex_lua(command: &mut ExCommand<'_>) {
    if entry_trace::is_enabled() {
        entry_trace::record_cstr("ex_lua", Some(command.arg_cstr()));
    }
    if command.arg().is_empty() {
        if command.addr_count > 0 {
            retired::cmd_source_buffer(command, true);
        } else {
            crate::message::emsg_cstr(reovim_base::errors::E_ARGREQ);
        }
        return;
    }
    let Some(script) = retired::script_get(command) else {
        return;
    };
    let printed = if command.cmdidx == retired::CMD_equal {
        Some(&script[..])
    } else {
        script.strip_prefix(b"=")
    };
    let script = match printed {
        Some(printed) => build_command(printed, b"vim._print(true, ", b")"),
        None => script,
    };
    exec_values(&script, Some(c":lua"), |_| 0, false);
}
/// `:luafile`.
pub fn ex_luafile(command: &crate::value::abi_types::Exarg) {
    // SAFETY: The path ends in a NUL.
    reovim_lua_exec_file(command.argument());
}
#[unsafe(no_mangle)]
pub fn reovim_lua_user_expand(xp: &Expand, result: &mut Value) {
    entry_trace::record("nlua_user_expand", None);
    let Some(lua) = global_lua_stack() else {
        return;
    };
    lua.raw_geti(REGISTRY, xp.lua_ref.get());
    let (pattern, line) = (xp.pattern(), xp.text());
    let line = line.as_deref().map(std::ffi::CString::as_c_str);
    lua.set_up_call(|lua| {
        for text in [pattern.as_deref(), line] {
            match text {
                Some(text) => lua.push_cstr(text),
                None => lua.push_nil(),
            }
        }
    });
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
    let text = &pattern.to_bytes()[..length.min(pattern.count_bytes())];
    lua.set_up_call(|lua| lua.push_bytes(text));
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

fn rpc(lua: LuaStack, request: bool) -> i32 {
    let channel = lua.check_integer(1) as u64;
    let name = lua.check_cstr(2);
    let count = lua.get_top() - 2;
    let mut error = crate::script::api_own::OwnedError::default();
    let mut arena = Arena::new();
    let mut args = Slots::objects(Some(&mut arena), count as usize);
    for index in 0..count {
        lua.push_value(index + 3);
        args.push(reovim_lua_pop_object(
            lua,
            false,
            Some(&mut arena),
            error.slot(),
        ));
        if error.has_error() {
            break;
        }
    }
    if error.has_error() {
    } else if request {
        let mut memory = Arena::new();
        let mut result = retired::rpc_send_call(
            channel,
            Some(name),
            args.as_mut_slice(),
            &mut memory,
            error.slot(),
        );
        if !error.has_error() {
            reovim_lua_push_object(lua, &mut result, 0);
        }
    } else if !retired::rpc_send_event(channel, Some(name), args.as_mut_slice()) {
        set_error(
            error.slot(),
            super::ERROR_VALIDATION,
            format!("Invalid channel: {channel}").as_bytes(),
        );
    }
    drop(arena);
    if error.has_error() {
        return raise(lua, error);
    }
    i32::from(request)
}

/// Raises the message of `error` without the place of the caller.
fn raise(lua: LuaStack, error: crate::script::api_own::OwnedError) -> i32 {
    match error.message() {
        Some(message) => lua.push_cstr(message),
        None => lua.push_nil(),
    }
    drop(error);
    lua.rethrow_error()
}
/// `vim.rpcnotify()`.
extern "C-unwind" fn nlua_rpcnotify(lua: LuaStack) -> i32 {
    rpc(lua, false)
}
/// `vim.rpcrequest()`.
extern "C-unwind" fn nlua_rpcrequest(lua: LuaStack) -> i32 {
    if !reovim_lua_deferred_safe() {
        lua.raise_fast_api_disabled(b"rpcrequest");
    }
    rpc(lua, true)
}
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
/// Gives a key to the callbacks of `vim.on_key()`; true if one of them discards it. `typed` holds the
/// typed keys up to a NUL, with their special bytes escaped.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_execute_on_key(key: i32, typed: &mut [u8]) -> bool {
    if retired::reovim_lua_key_recursive.load(Ordering::Relaxed) {
        return false;
    }
    entry_trace::record("nlua_execute_on_key", None);
    ON_KEY_LUA_ROUNDTRIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    retired::reovim_lua_key_recursive.store(true, Ordering::Relaxed);
    let mut buffer = [0u8; 67];
    let length = reovim_base::keycodes::special_to_buf_slice(
        key,
        reovim_base::editor_globals::mod_mask(),
        false,
        &mut buffer,
    );
    let end = typed
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(typed.len());
    let end = reovim_base::text_unicode::unescape_keys_bytes(&mut typed[..end], 128, 254, 88);
    let typed = &typed[..end];
    let lua = running_lua();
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
        retired::reovim_lua_key_recursive.store(false, Ordering::Relaxed);
        return false;
    }
    let _script = Script::runs();
    lua.push_bytes(&buffer[..length]);
    lua.push_bytes(typed);
    let interrupted = reovim_base::editor_globals::got_int();
    reovim_base::editor_globals::set_got_int(false);
    let mut discard = false;
    if lua.pcall(2, 1, 0) != 0 {
        report(lua, c"vim.on_key() callbacks: %.*s");
    } else {
        if lua.type_at(-1) == BOOLEAN {
            discard = lua.to_bool(-1);
        }
        lua.pop(1);
    }
    reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | interrupted);
    retired::reovim_lua_key_recursive.store(false, Ordering::Relaxed);
    discard
}
/// Sets the default mappings and autocommands.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_init_defaults() {
    entry_trace::record("nlua_init_defaults", None);
    reovim_lua_require(c"vim._core.defaults");
}

/// Runs a module of the runtime at startup; an error goes to stderr.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_require(module: &CStr) {
    let lua = running_lua();
    lua.get_field(GLOBALS, c"require");
    lua.push_cstr(module);
    pcall_or_print(lua, 1);
}

#[cold]
fn conversion_error(error: &mut ApiError, argument: i32) {
    let text = format!("error converting argument {argument}");
    set_error(error, super::ERROR_EXCEPTION, text.as_bytes());
}

/// `vim.call()`, which is behind `vim.fn`.
pub(crate) extern "C-unwind" fn nlua_call(lua: LuaStack) -> i32 {
    let name_slice = lua.check_lstring(1);
    let length = name_slice.len();
    if !reovim_lua_deferred_safe()
        && !find(truncate_at_nul(name_slice)).is_some_and(|place| DEFINITIONS[place].fast)
    {
        // nvim cuts the text, not the name: a name of more than 100 bytes loses the last quote.
        let name = truncate_at_nul(name_slice);
        let mut label = [b"Vimscript function \"", name, b"\""].concat();
        label.truncate(name.len().min(100) + b"Vimscript function \"\"".len());
        lua.raise_fast_api_disabled(label);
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
    let mut error = crate::script::api_own::OwnedError::default();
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
                args[idx] = Value::new(
                    crate::lua::converter::lua_number_to_i64(number)
                        .map_or(TypedPayload::Float(number), TypedPayload::Number),
                );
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
                        conversion_error(error.slot(), converted + 1);
                        break;
                    }
                }
            }
            _ => {
                lua.push_value(slot);
                if !reovim_lua_pop_value(lua, &mut args[idx]) {
                    conversion_error(error.slot(), converted + 1);
                    break;
                }
            }
        }
        converted += 1;
    }
    if !error.has_error() {
        reovim_base::editor_globals::set_force_abort(false);
        reovim_base::editor_globals::set_suppress_errthrow(false);
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_did_emsg(0);
        let mut result = Value::new(TypedPayload::Number(0));
        let saved = reovim_api_indirect_reovim_lua_context();
        crate::api::helpers::with_errors_caught(error.slot(), || {
            let _script = crate::script::RestoredScript::of(saved);
            let name = truncate_at_nul(name_slice);
            let known = name.first().is_some_and(u8::is_ascii_lowercase)
                && call_function(name, &mut args[..=count as usize], &mut result)
                    == FuncCallError::Ok;
            if !known {
                userfunc::call_evaluated(name_slice, &mut args, count as usize, &mut result);
            }
        });
        if !error.has_error() {
            match result.payload() {
                TypedPayload::Number(number) => lua.push_number(number as f64),
                TypedPayload::Text(_) => {
                    lua.push_cstr(result.as_text().unwrap_or_default());
                    result.clear();
                }
                TypedPayload::Float(float) => lua.push_number(float),
                TypedPayload::Bool(small @ (0 | 1)) => lua.push_bool(small == 1),
                _ => {
                    encode::push_value(lua, &result, 0);
                    result.clear();
                }
            }
        } else {
            result.clear();
        }
    }
    while converted > 0 {
        converted -= 1;
        if (borrowed_mask & (1u32 << converted)) == 0 {
            args[converted as usize].clear();
        }
    }
    if error.has_error() {
        return raise(lua, error);
    }
    1
}

/// As nvim, which refers to `vim.NIL` and `vim._empty_dict_mt` by number: the numbers of the later
/// references, which the user can see, depend on it. Worker states are not counted.
fn hold_forever(lua: LuaStack, thread: bool) {
    if thread {
        lua.push_value(-1);
        lua.ref_registry(REGISTRY);
    } else {
        hold(lua, -1);
    }
}

/// Fills `vim`, the table at the top of the stack, with what every state has.
fn common_vim_init(lua: LuaStack, thread: bool, standalone: bool) {
    crate::lua::rvim_git::register(lua);
    crate::lua::rvim_live::register(lua);
    crate::lua::diagnostic_store::register(lua);
    lua.push_bool(thread);
    lua.set_field(REGISTRY, c"nvim.thread");
    lua.register_fn(c"is_thread", nlua_is_thread);
    lua.new_userdata(0);
    lua.create_table(0, 0);
    lua.register_fn(c"__tostring", nlua_nil_tostring);
    lua.register_fn(c"__index", nlua_nil_index);
    lua.register_fn(c"__newindex", nlua_nil_index);
    lua.set_metatable(-2);
    hold_forever(lua, thread);
    lua.push_value(-1);
    lua.set_field(REGISTRY, c"mpack.NIL");
    lua.set_field(-2, c"NIL");
    lua.create_table(0, 0);
    lua.register_fn(c"__tostring", nlua_empty_dict_tostring);
    hold_forever(lua, thread);
    lua.push_value(-1);
    lua.set_field(REGISTRY, c"mpack.empty_dict");
    lua.set_field(-2, c"_empty_dict_mt");
    if !standalone {
        if thread {
            retired::luv_set_callback(lua, Some(reovim_lua_thread_callback_call));
            retired::luv_set_thread(lua, Some(reovim_lua_thread_call));
            retired::luv_set_cthread(lua, Some(reovim_lua_thread_c_call));
        } else {
            retired::luv_set_loop(lua, crate::lua::luv::Loop::main());
            retired::luv_set_callback(lua, Some(reovim_lua_fast_call));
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
}
/// The functions of `vim` that a quick way does the work of. It asks for `vim.rvim.original[name]` whether
/// `name` is still the function that the runtime made, before any code of the user ran. What is made in
/// Lua adds itself where it is made.
const ORIGINAL_API: [(&CStr, &CStr); 7] = [
    (
        c"nvim_buf_clear_namespace",
        c"vim.api.nvim_buf_clear_namespace",
    ),
    (c"nvim_buf_get_lines", c"vim.api.nvim_buf_get_lines"),
    (c"nvim_buf_line_count", c"vim.api.nvim_buf_line_count"),
    (c"nvim_buf_set_extmark", c"vim.api.nvim_buf_set_extmark"),
    (c"nvim_exec_autocmds", c"vim.api.nvim_exec_autocmds"),
    (c"nvim_get_autocmds", c"vim.api.nvim_get_autocmds"),
    (c"nvim_get_option_value", c"vim.api.nvim_get_option_value"),
];
/// Makes `vim.rvim.original`; `vim.rvim` is on top of the stack, and `vim` below it.
fn keep_original_functions(lua: LuaStack) {
    lua.create_table(0, 16);
    let original = lua.get_top();
    lua.get_field(original - 2, c"api");
    for (name, path) in ORIGINAL_API {
        lua.get_field(original + 1, name);
        lua.set_field(original, path);
    }
    lua.set_top(original);
    lua.set_field(-2, c"original");
}
/// Fills the state of the editor; false after an error of a built-in module.
fn state_init(lua: LuaStack) -> bool {
    lua.register_global(c"print", entry!(nlua_print));
    lua.get_field(GLOBALS, c"debug");
    lua.register_fn(c"debug", nlua_debug);
    lua.pop(1);
    if cfg!(windows) {
        lua.get_field(GLOBALS, c"os");
        lua.register_fn(c"getenv", nlua_getenv);
        lua.pop(1);
    }
    lua.create_table(0, 0);
    retired::nlua_add_api_functions(lua);
    super::init_types(lua);
    lua.register_fns(&entries![
        (c"schedule", nlua_schedule),
        (c"in_fast_event", nlua_in_fast_event),
        (c"call", nlua_call),
        (c"rpcrequest", nlua_rpcrequest),
        (c"rpcnotify", nlua_rpcnotify),
        (c"wait", nlua_wait),
        (c"ui_attach", nlua_ui_attach),
        (c"ui_detach", nlua_ui_detach),
    ]);
    common_vim_init(lua, false, false);
    if retired::StartupStep::is_timed() {
        lua.get_field(GLOBALS, c"require");
        retired::require_ref.store(hold(lua, -1), Ordering::Relaxed);
        lua.pop(1);
        lua.register_global(c"require", nlua_require);
    }
    retired::nlua_treesitter_init(lua);
    super::stdlib::add_stdlib(lua, false);
    #[cfg(feature = "selftest")]
    {
        extern "C-unwind" fn nlua_rvi_selftest(lua: LuaStack) -> i32 {
            let cmd = String::from_utf8_lossy(lua.bytes_at(1)).into_owned();
            let (ok, text) = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::api::selftest::run_command(&cmd)
            })) {
                Ok(Ok(text)) => (true, text),
                Ok(Err(text)) => (false, text),
                Err(_) => (false, "selftest panicked".to_owned()),
            };
            drop(cmd);
            lua.push_bytes(text.as_bytes());
            drop(text);
            if ok { 1 } else { lua.rethrow_error() }
        }
        lua.register_fn(c"_rvi_selftest", nlua_rvi_selftest);
    }
    crate::lua::rvim_explorer::register_on_vim(lua);
    crate::lua::rvim_whichkey::register_on_vim(lua);
    crate::lua::rvim_review::register_on_vim(lua);
    super::treesitter::highlight::register_on_vim(lua);
    lua.get_field(-1, c"rvim");
    if lua.type_at(-1) == TABLE {
        lua.push_cclosure(rvim_load_embedded_stdlib, 0);
        lua.set_field(-2, c"load_embedded_stdlib");
        keep_original_functions(lua);
    }
    lua.pop(1);
    lua.set_field(GLOBALS, c"vim");
    init_packages(lua, false)
}
/// A new state for a worker thread, or for `-l`.
fn init_state(thread: bool) -> Option<OwnedLuaState> {
    let in_script = retired::in_script.load(Ordering::Relaxed);
    if !in_script && retired::reovim_lua_main_thread_current() {
        crate::runtime::reovim_runtime_search_path_validate();
    }
    let vm = OwnedLuaState::try_new()?;
    vm.open_libs();
    let lua = vm.stack();
    if !in_script {
        lua.register_global(c"print", nlua_print);
    }
    lua.push_integer(0);
    lua.set_field(REGISTRY, c"nlua.refcount");
    lua.create_table(0, 0);
    common_vim_init(lua, thread, in_script);
    super::stdlib::add_stdlib(lua, true);
    if !in_script {
        lua.create_table(0, 0);
        lua.register_fn(c"nvim__get_runtime", thread_runtime);
        lua.set_field(-2, c"api");
    }
    lua.set_field(GLOBALS, c"vim");
    init_packages(lua, in_script);
    lua.get_field(GLOBALS, c"package");
    lua.get_field(-1, c"loaded");
    lua.get_field(GLOBALS, c"vim");
    lua.set_field(-2, c"vim");
    lua.pop(2);
    Some(vm)
}
/// The state of a new worker thread.
fn acquire_worker() -> Option<OwnedLuaState> {
    init_state(true)
}
/// Starts Lua; `args` is for `_G.arg`.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_init(args: &[&CStr]) {
    entry_trace::record("nlua_init", None);
    let Some(vm) = OwnedLuaState::try_new() else {
        return no_lua("interpreter");
    };
    vm.open_libs();
    if !state_init(vm.stack()) {
        return no_lua("builtin Lua modules");
    }
    crate::lua::luv::luv_set_thread_vm(acquire_worker);
    set_global_state(vm);
    retired::reovim_lua_record_main_thread();
    init_argv(running_lua(), args);
}

/// Ends an editor that cannot start Lua.
fn no_lua(what: &str) {
    eprintln!("E970: Failed to initialize {what}");
    retired::os_exit(1);
}

/// Makes `vm` the state of the editor, which lives until the process ends.
fn set_global_state(vm: OwnedLuaState) {
    let state = vm.into_raw();
    retired::global_lstate.store(state, Ordering::Release);
    retired::active_lstate.store(state, Ordering::Release);
}

/// Gives `context` the place of the Lua script that runs, if one does.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_set_sctx(context: &mut crate::value::abi_types::ScriptContext) {
    if !crate::value::script_table::is_lua(context.id) {
        return;
    }
    context.line = 0;
    if reovim_base::option_values::VERBOSE.get() <= 0 {
        return;
    }
    let Some(lua) = active_lua_stack() else {
        return;
    };
    let script = (1..)
        .map_while(|level| lua.running(level))
        .find(|place| !place.native && place.source.first() == Some(&b'@'));
    let Some(place) = script else {
        return;
    };
    context.id = retired::script_of_lua(&place.source[1..]);
    context.sequence = -1;
    context.line = place.line;
}
/// `vim.ui_attach()`.
extern "C-unwind" fn nlua_ui_attach(lua: LuaStack) -> i32 {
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
            for (widget, name) in widgets
                .iter_mut()
                .zip(reovim_base::editor_globals::UI_EXT_NAMES)
            {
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
    let callback = hold(lua, 3);
    retired::ui_add_cb(namespace, callback, widgets);
    reovim_base::editor_globals::set_ui_refresh_cmdheight(true);
    0
}
/// `vim.ui_detach()`.
extern "C-unwind" fn nlua_ui_detach(lua: LuaStack) -> i32 {
    let namespace = lua.check_integer(1) as u32;
    if !reovim_api_direct_ns_initialized(namespace) {
        lua.raise_error("invalid ns_id");
    }
    retired::ui_remove_cb(namespace, false);
    0
}
/// `vim.api.nvim__get_runtime()` of a worker thread.
extern "C-unwind" fn thread_runtime(lua: LuaStack) -> i32 {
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
    let mut arena = Arena::new();
    let mut error = crate::script::api_own::OwnedError::default();
    let pattern = reovim_lua_pop_array(lua, Some(&mut arena), error.slot());
    if error.has_error() {
        lua.push_where(1);
        lua.push_cstr(error.message().unwrap_or_default());
        drop(error);
        drop(arena);
        lua.concat(2);
        return lua.rethrow_error();
    }
    let result = crate::runtime::named::reovim_runtime_get_named_thread(
        is_lua,
        &pattern,
        all,
        Some(&mut arena),
    );
    reovim_lua_push_array(lua, result, 1);
    drop(arena);
    1
}

/// Where a callback of `vim.uv` failed.
#[derive(Clone, Copy)]
enum LuvPlace {
    Callback,
    Thread,
    ThreadCallback,
}

fn show_luv_error(place: LuvPlace, text: Option<&CStr>) {
    let format = match place {
        LuvPlace::Callback => c"Lua callback:\n%s",
        LuvPlace::Thread => c"Luv thread:\n%s",
        LuvPlace::ThreadCallback => c"Luv callback, thread:\n%s",
    };
    crate::message::semsg_multiline_fmt(
        reovim_base::message_kind::MessageKind::LuaError,
        format,
        &[text.map_or(
            crate::message::FormatArg::Null,
            crate::message::FormatArg::Str,
        )],
    );
}
/// `-l` before every other option: runs the script `args[0]` without an editor.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_run_script(args: &[&CStr]) -> ! {
    retired::in_script.store(true, Ordering::Relaxed);
    set_global_state(init_state(false).expect("Lua starts"));
    crate::lua::luv::luv_set_thread_vm(acquire_worker);
    init_argv(running_lua(), args);
    std::process::exit(i32::from(!reovim_lua_exec_file(args[0])))
}
/// Whether `v:lua.{name}` is a function.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_func_exists(name: &CStr) -> bool {
    let source = build_command(name.to_bytes(), b"return ", b"");
    let mut error = crate::script::api_own::OwnedError::default();
    Call::new(
        &[crate::script::api_object::string(
            crate::script::api_object::lent(&source),
        )],
        Keep::Truth,
    )
    .chunk(
        b"return type(loadstring(...)()) == 'function'",
        error.slot(),
    )
    .is_true()
}

/// The version of LuaJIT, or of Lua if there is no `jit`. Raw reads: `_G` may have a metatable.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_version() -> CString {
    let Some(lua) = global_lua_stack() else {
        return CString::default();
    };
    let top = lua.get_top();
    lua.push_cstr(c"jit");
    lua.raw_get(GLOBALS);
    if lua.type_at(-1) == TABLE {
        lua.push_cstr(c"version");
        lua.raw_get(-2);
    }
    if lua.type_at(-1) != 4 {
        lua.push_cstr(c"_VERSION");
        lua.raw_get(GLOBALS);
    }
    let version = CString::new(lua.bytes_at(-1)).unwrap_or_default();
    lua.set_top(top);
    version
}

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
    let lua = global_lua_stack().filter(|lua| lua.check_stack(1))?;
    lua.push_ref(reference);
    if lua.type_at(-1) != 6 {
        lua.pop(1);
        return None;
    }
    let place = lua.pop_definition()?;
    let path = place.source.strip_prefix(b"@")?;
    if place.defined < 0 {
        return None;
    }
    let mut text = Vec::with_capacity(path.len() + 40);
    let _ = write!(text, "<Lua {reference}: ");
    text.extend_from_slice(&retired::path_from_home(path));
    let _ = write!(text, ":{}>", place.defined);
    Some(text)
}

/// `:luado`.
pub fn ex_luado(command: &crate::value::abi_types::Exarg) {
    let (first, last) = (command.line1, command.line2);
    if retired::u_save(first.wrapping_sub(1), last.wrapping_add(1)) == 0 {
        crate::message::emsg_cstr(c"cannot save undo information");
        return;
    }
    let output = build_command(
        command.argument().to_bytes(),
        b"return function(line, linenr) ",
        b" end",
    );
    let lua = running_lua();
    if lua.load_buffer(&output, c":luado") != 0 {
        report(lua, c"E5109: Lua: %.*s");
        return;
    }
    if pcall_lua(lua, 0, 1) != 0 {
        report(lua, c"E5110: Lua: %.*s");
        return;
    }
    let previous =
        crate::value::window::host::curbuf_live().map(reovim_base::typed_refs::LiveBuffer::raw);
    let mut line = first;
    while line <= last {
        let Some(live_buf) = crate::value::window::host::curbuf_live() else {
            break;
        };
        if line > live_buf.line_count() {
            break;
        }
        lua.push_value(-1);
        let (old, old_length) = crate::storage::memline::with_stored_line(live_buf, line, |raw| {
            (
                crate::storage::memline::line_text(raw).to_vec(),
                raw.len() as i32,
            )
        });
        lua.set_up_call(|lua| lua.push_bytes(&old));
        lua.push_number(f64::from(line));
        if pcall_lua(lua, 2, 1) != 0 {
            report(lua, c"E5111: Lua: %.*s");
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
            let new_length = new.len() as i32;
            let new: Vec<u8> = new
                .iter()
                .map(|&byte| if byte == 0 { b'\n' } else { byte })
                .collect();
            crate::storage::memline::replace_current_line(line, &new);
            crate::storage::change::inserted_bytes(line, 0, old_length, new_length);
        }
        lua.pop(1);
        line = line.wrapping_add(1);
    }
    lua.pop(1);
    crate::cursor::check_cursor(
        crate::value::window::host::curwin_live().expect("there is a current window"),
    );
    retired::redraw_curbuf_later(retired::UPD_NOT_VALID);
}
/// `debug.debug()`: asks for Lua commands until `cont` or an empty one.
extern "C-unwind" fn nlua_debug(lua: LuaStack) -> i32 {
    loop {
        lua.set_top(0);
        let input = retired::ask_debug_command();
        let command = input.as_deref().unwrap_or_default().to_bytes();
        if command.is_empty() || command == b"cont" {
            if retired::ui_has(retired::UI_CMDLINE) {
                retired::ui_ext_cmdline_block_leave();
            }
            return 0;
        }
        if lua.load_buffer(command, c"=(debug command)") != 0 {
            report(lua, c"E5115: Loading Lua debug string: %.*s");
        } else if pcall_lua(lua, 0, 0) != 0 {
            report(lua, c"E5116: Calling Lua debug string: %.*s");
        }
    }
}
fn modifier(index: usize) -> i32 {
    match index {
        0 => reovim_base::cmdmod::flags(),
        1 => reovim_base::cmdmod::split(),
        2 => reovim_base::cmdmod::tab(),
        _ => reovim_base::cmdmod::verbose(),
    }
}
/// Calls the Lua function of a user command, or the one that previews it.
#[unsafe(no_mangle)]
pub extern "Rust" fn reovim_lua_do_ucmd(
    user: &crate::script::LuaCommand<'_>,
    command: &crate::value::abi_types::Exarg,
    preview: bool,
) -> i32 {
    entry_trace::record("nlua_do_ucmd", None);
    let lua = running_lua();
    lua.push_ref(user.reference);
    lua.create_table(0, 0);
    lua.push_cstr(user.name);
    lua.set_field(-2, c"name");
    lua.push_bool(command.forceit == 1);
    lua.set_field(-2, c"bang");
    lua.push_integer(command.line1 as isize);
    lua.set_field(-2, c"line1");
    lua.push_integer(command.line2 as isize);
    lua.set_field(-2, c"line2");
    lua.create_table(0, 0);
    let text = command.argument();
    lua.set_up_call(|lua| lua.push_cstr(text));
    lua.push_value(-1);
    lua.set_field(-4, c"args");
    let flags = user.flags;
    if flags & retired::ARGUMENT_FLAGS[0] != 0 {
        if flags & retired::ARGUMENT_FLAGS[1] != 0 || !text.is_empty() {
            lua.raw_seti(-2, 1);
        } else {
            lua.pop(1);
        }
    } else if !command.has_words() {
        lua.pop(1);
        for (word, index) in retired::split_command_words(text).iter().zip(1..) {
            lua.set_up_call(|lua| lua.push_bytes(word));
            lua.raw_seti(-2, index);
        }
    } else {
        lua.pop(1);
        for (word, index) in command.words().into_iter().flatten().zip(1..) {
            lua.set_up_call(|lua| lua.push_bytes(word));
            lua.raw_seti(-2, index);
        }
    }
    lua.set_field(-2, c"fargs");
    let reg = [command.regname as u8];
    lua.push_bytes(if reg[0] == 0 { &[] } else { &reg });
    lua.set_field(-2, c"reg");
    lua.push_integer(command.addr_count as isize);
    lua.set_field(-2, c"range");
    lua.push_integer(if command.addr_count > 0 {
        command.line2 as isize
    } else {
        user.default as isize
    });
    lua.set_field(-2, c"count");
    let flags = user.flags;
    let nargs = if flags & retired::ARGUMENT_FLAGS[2] != 0 {
        if flags & retired::ARGUMENT_FLAGS[0] != 0 {
            if flags & retired::ARGUMENT_FLAGS[1] != 0 {
                b'1'
            } else {
                b'?'
            }
        } else if flags & retired::ARGUMENT_FLAGS[1] != 0 {
            b'+'
        } else {
            b'*'
        }
    } else {
        b'0'
    };
    lua.push_bytes(&[nargs]);
    lua.set_field(-2, c"nargs");
    lua.push_bytes(&retired::current_modifiers_text());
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
        if split & retired::SPLIT_FLAGS[index] != 0 {
            name = candidate;
            break;
        }
    }
    lua.push_cstr(name);
    lua.set_field(-2, c"split");
    for (index, name) in [c"vertical", c"horizontal"].into_iter().enumerate() {
        lua.push_bool(modifier(1) & retired::SPLIT_FLAGS[index + 4] != 0);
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
        lua.push_bool(modifier(0) & retired::MODIFIER_FLAGS[index] != 0);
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
        report(lua, c"Lua :command callback: %.*s");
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
