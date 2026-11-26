//! Rust LPeg matcher for the existing editor LuaJIT state.

mod api;
mod capture;
mod compile;
mod constant;
mod tree;
mod vm;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use mlua::{Function, LightUserData, Lua, MultiValue, Table, Value};
use mlua_sys as ffi;

/// Address of this static identifies the error sentinel.
static SENTINEL: u8 = 0;

/// Errors raised by the library.
pub(crate) enum LpErr {
    /// A `luaL_error` message (position of the caller added).
    Msg(String),
    /// A `luaL_argerror` for argument `n` (1-based).
    Arg(u32, String),
    /// A Lua error value, propagated unchanged.
    Raw(Value),
    /// An internal `mlua` failure.
    Lua(mlua::Error),
}

impl From<mlua::Error> for LpErr {
    fn from(e: mlua::Error) -> Self {
        LpErr::Lua(e)
    }
}

/// Shared state of one Lua state's `lpeg`.
pub(crate) struct State {
    /// The original `pcall`, used to call Lua functions so that their
    /// error values survive unchanged.
    pub pcall: Function,
    /// `function(t, k) return t[k] end`, for query captures on tables
    /// with metatables.
    pub index: Function,
    equality: Function,
    pub constants: Table,
    /// Value set by `lpeg.setmaxstack`.
    pub max_stack: Cell<usize>,
    /// Reusable match buffers.
    pub pool: RefCell<Vec<vm::Buffers>>,
}

impl State {
    fn equal(&self, left: Value, right: Value) -> Result<bool, LpErr> {
        if left == right {
            return Ok(true);
        }
        // LuaJIT also applies equality metamethods to non-identical objects.
        if !matches!(
            (&left, &right),
            (Value::Table(_), Value::Table(_))
                | (Value::UserData(_), Value::UserData(_))
                | (Value::Other(_), _)
                | (_, Value::Other(_))
        ) {
            return Ok(false);
        }
        let args = MultiValue::from_vec(vec![left, right]);
        let result = call_function(&self.pcall, &Value::Function(self.equality.clone()), args)?;
        Ok(matches!(result.front(), Some(Value::Boolean(true))))
    }

    fn index(&self, table: Value, key: Value) -> Result<Value, LpErr> {
        if let Value::Table(table) = &table
            && table.metatable().is_none()
        {
            return Ok(table.raw_get(key)?);
        }
        let args = MultiValue::from_vec(vec![table, key]);
        let result = call_function(&self.pcall, &Value::Function(self.index.clone()), args)?;
        Ok(result.into_iter().next().unwrap_or(Value::Nil))
    }

    /// A sentinel lets the C entry point raise the error after Rust drops its values.
    fn error_values(lua: &Lua, error: LpErr) -> mlua::Result<MultiValue> {
        let (value, kind) = match error {
            LpErr::Msg(message) => (Value::String(lua.create_string(message)?), 1),
            LpErr::Arg(index, message) => {
                (Value::String(lua.create_string(message)?), -(index as i64))
            }
            LpErr::Raw(value) => (value, 0),
            LpErr::Lua(error) => (Value::String(lua.create_string(mlua_message(&error))?), 1),
        };
        Ok(MultiValue::from_vec(vec![
            sentinel(),
            value,
            Value::Integer(kind),
        ]))
    }
}

fn sentinel() -> Value {
    Value::LightUserData(LightUserData((&raw const SENTINEL).cast_mut().cast()))
}

/// The message of an `mlua` error without its decorations.
fn mlua_message(e: &mlua::Error) -> String {
    match e {
        mlua::Error::RuntimeError(s) | mlua::Error::SyntaxError { message: s, .. } => s.clone(),
        mlua::Error::MemoryError(s) => s.clone(),
        mlua::Error::CallbackError { cause, .. } => mlua_message(cause),
        other => other.to_string(),
    }
}

/// `luaL_typename`.
pub(crate) fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Nil => "nil",
        Value::Boolean(_) => "boolean",
        Value::Integer(_) | Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Table(_) => "table",
        Value::Function(_) => "function",
        Value::Thread(_) => "thread",
        Value::Other(_) => "cdata",
        _ => "userdata",
    }
}

fn number_string(lua: &Lua, v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_string_lossy()),
        Value::Integer(_) | Value::Number(_) => lua
            .coerce_string(v.clone())
            .ok()
            .flatten()
            .map(|s| s.to_string_lossy()),
        _ => None,
    }
}

/// Display form of a grammar rule key in error messages.
pub(crate) fn rule_name(lua: &Lua, v: &Value) -> String {
    number_string(lua, v).unwrap_or_else(|| format!("(a {})", type_name(v)))
}

/// Display form of a group key in error messages.
pub(crate) fn key_name(lua: &Lua, v: &Value) -> String {
    number_string(lua, v).unwrap_or_else(|| "(null)".into())
}

thread_local! {
    /// Stack address at the outermost library call on this thread.
    static STACK_BASE: Cell<usize> = const { Cell::new(0) };
}

/// Stack space the recursive algorithms (analyses, code generation,
/// capture evaluation) may use, measured from the outermost library call.
/// Deeper patterns raise "pattern too complex" instead of overflowing.
const STACK_BUDGET: usize = 1 << 20;

fn stack_addr() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

/// Whether the stack budget still allows recursion.
pub(crate) fn stack_ok() -> bool {
    let here = stack_addr();
    STACK_BASE.with(|b| {
        let base = b.get();
        base == 0 || base.abs_diff(here) < STACK_BUDGET
    })
}

/// Marks the outermost library call on this thread.
struct StackScope(bool);

impl StackScope {
    fn enter() -> StackScope {
        STACK_BASE.with(|b| {
            if b.get() == 0 {
                b.set(stack_addr());
                StackScope(true)
            } else {
                StackScope(false)
            }
        })
    }
}

impl Drop for StackScope {
    fn drop(&mut self) {
        if self.0 {
            STACK_BASE.with(|b| b.set(0));
        }
    }
}

/// Calls a Lua function through `pcall`, keeping its error value.
pub(crate) fn call_function(
    pcall: &Function,
    f: &Value,
    mut args: MultiValue,
) -> Result<MultiValue, LpErr> {
    args.push_front(f.clone());
    let mut r: MultiValue = pcall.call(args)?;
    match r.pop_front() {
        Some(Value::Boolean(true)) => Ok(r),
        _ => Err(LpErr::Raw(r.pop_front().unwrap_or(Value::Nil))),
    }
}

/// Pushes the LPeg module onto an existing LuaJIT state's stack.
///
/// # Safety
/// The caller must pass a live LuaJIT state with room for one stack entry.
pub unsafe extern "C-unwind" fn open(state: *mut std::ffi::c_void) -> i32 {
    // mlua's entry point requires a Lua C frame. The stdlib calls this from Rust.
    unsafe {
        let state = state.cast();
        ffi::lua_pushcfunction(state, initialize);
        ffi::lua_call(state, 0, 1);
    }
    1
}

unsafe extern "C-unwind" fn initialize(state: *mut ffi::lua_State) -> i32 {
    unsafe { Lua::entrypoint1(state, module) }
}

#[cfg(feature = "codegen-module")]
/// Loads LPeg from the CMake code generator's LuaJIT C function frame.
///
/// # Safety
/// LuaJIT must call this as a Lua C function with a live state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn luaopen_rvi_lpeg(state: *mut ffi::lua_State) -> i32 {
    unsafe { initialize(state) }
}

fn module(lua: &Lua) -> mlua::Result<Table> {
    let pcall: Function = lua.globals().get("pcall")?;
    let index: Function = lua
        .load("local t, k = ... return t[k]")
        .set_name("=lpeg")
        .into_function()?;
    let equality = lua
        .load("local a, b = ... return a == b")
        .set_name("=lpeg")
        .into_function()?;
    let constants = lua.create_table()?;
    let weak_values = lua.create_table()?;
    weak_values.raw_set("__mode", "v")?;
    constants.set_metatable(Some(weak_values))?;
    let st = Rc::new(State {
        pcall,
        index,
        equality,
        constants,
        max_stack: Cell::new(vm::MIN_STACK),
        pool: RefCell::new(Vec::new()),
    });
    let lpeg = lua.create_table()?;
    let mt = lua.create_table()?;
    for (name, function) in api::functions() {
        let st = st.clone();
        let rust = lua.create_function(move |lua, arguments: MultiValue| {
            let _scope = StackScope::enter();
            match function(lua, &st, arguments) {
                Ok(values) => Ok(values),
                Err(error) => State::error_values(lua, error),
            }
        })?;
        // The closure upvalue is the protected Rust function. The visible entry
        // point uses the same LuaJIT error helpers as the original module.
        let entry: Function =
            unsafe { lua.exec_raw(rust, |state| ffi::lua_pushcclosure(state, invoke, 1))? };
        if name.starts_with("__") {
            mt.raw_set(name, entry)?;
        } else {
            lpeg.raw_set(name, entry)?;
        }
    }
    lpeg.raw_set("version", "LPeg 1.1.0")?;
    mt.raw_set("__index", &lpeg)?;
    lua.set_named_registry_value("lpeg-pattern", mt)?;
    lua.globals().raw_set("lpeg", &lpeg)?;
    Ok(lpeg)
}

unsafe extern "C-unwind" fn invoke(state: *mut ffi::lua_State) -> i32 {
    // No Rust values with destructors may be live across these LuaJIT calls.
    unsafe {
        let nargs = ffi::lua_gettop(state);
        ffi::lua_pushvalue(state, ffi::lua_upvalueindex(1));
        ffi::lua_insert(state, 1);
        ffi::lua_call(state, nargs, ffi::LUA_MULTRET);
        let nresults = ffi::lua_gettop(state);
        if nresults != 3
            || ffi::lua_touserdata(state, 1).cast_const().cast::<u8>() != &raw const SENTINEL
        {
            return nresults;
        }

        let kind = ffi::lua_tointeger(state, 3);
        if kind == 0 {
            ffi::lua_settop(state, 2);
            ffi::lua_error(state);
        }
        let message = ffi::lua_tostring(state, 2);
        if kind < 0 {
            ffi::luaL_argerror(state, -kind as i32, message)
        } else {
            ffi::luaL_error(state, c"%s".as_ptr(), message)
        }
    }
}
