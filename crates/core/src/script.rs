//! Engine-neutral script callbacks: one handle type for Lua, Steel and Rust-native
//! functions, plus the owned value type passed through them.
//!
//! Rust subsystems (LSP, treesitter, diagnostic) store [`ScriptFn`] and never name an
//! engine's own value type. Native closures live in [`native`]; Steel refs live in
//! `crate::steel` (feature `steel`). This module compiles without the `steel` feature.

#![allow(dead_code)]

pub mod api_object;
pub mod lua_abi;
pub mod native;
pub mod steel_hooks;

use core::fmt;

#[cfg_attr(test, allow(unused_imports))]
use crate::upcalls as lua;
#[allow(unused_imports)]
pub use native::{
    AutocmdEvent, BufUpdateEvent, NativeAttach, NativeEvent, NativeRef, NativeResult,
};

/// Which engine owns the function behind a [`ScriptFn`] or an editor callback slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ScriptEngine {
    Lua = 0,
    Steel = 1,
    Native = 2,
}

/// `Callback.kind` values for script callbacks (0-2 are Vimscript kinds).
pub const CALLBACK_LUA: i32 = 3;
pub const CALLBACK_STEEL: i32 = 4;
pub const CALLBACK_NATIVE: i32 = 5;

impl ScriptEngine {
    /// The engine of a script `Callback` kind (3, 4, 5).
    pub fn from_callback_kind(kind: i32) -> Option<Self> {
        match kind {
            CALLBACK_LUA => Some(Self::Lua),
            CALLBACK_STEEL => Some(Self::Steel),
            CALLBACK_NATIVE => Some(Self::Native),
            _ => None,
        }
    }

    pub fn callback_kind(self) -> i32 {
        match self {
            Self::Lua => CALLBACK_LUA,
            Self::Steel => CALLBACK_STEEL,
            Self::Native => CALLBACK_NATIVE,
        }
    }

    /// Message prefix for errors raised by callbacks of this engine.
    pub fn callback_prefix(self) -> &'static str {
        match self {
            Self::Lua => "Lua callback",
            Self::Steel => "Steel callback",
            Self::Native => "Native callback",
        }
    }

    /// `"<Steel 3>"`-style label, as `<Lua 3>` for Lua refs.
    pub fn label(self, id: i32) -> String {
        match self {
            Self::Lua => format!("<Lua {id}>"),
            Self::Steel => format!("<Steel {id}>"),
            Self::Native => format!("<native {id}>"),
        }
    }
}

/// Call an editor callback slot and report an error with the engine's callback prefix
/// (native panics are reported by the trampoline). `None` after an error.
pub fn call_reported(engine: ScriptEngine, id: i32, args: &[Object]) -> Option<Object> {
    if engine == ScriptEngine::Native {
        return match native::call(NativeRef(id), &NativeEvent::Call(args)) {
            NativeResult::Value(value) => Some(value),
            NativeResult::Keep => Some(Object::Nil),
            NativeResult::Detach => Some(Object::Bool(true)),
            NativeResult::Error(err) => {
                report_error(engine.callback_prefix(), &err.message);
                None
            }
            NativeResult::Panicked(_) => None,
        };
    }
    match call_ref(engine, id, args) {
        Ok(value) => Some(value),
        Err(err) => {
            report_error(engine.callback_prefix(), &err.message);
            None
        }
    }
}

/// Call a script ref whose result the host reads only as a flag or a scalar, or ignores.
/// A Steel result that is not a scalar is not converted (it reads as `Bool(true)`), so a
/// Scheme function whose last expression is a pair or a box cannot raise into the caller.
pub fn call_scalar(engine: ScriptEngine, id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    match engine {
        #[cfg(feature = "steel")]
        ScriptEngine::Steel => crate::script::steel_hooks::call_ref_scalar(id, args),
        _ => call_ref(engine, id, args),
    }
}

/// [`call_scalar`] with errors reported like [`call_reported`].
pub fn call_scalar_reported(engine: ScriptEngine, id: i32, args: &[Object]) -> Option<Object> {
    if engine == ScriptEngine::Native {
        return call_reported(engine, id, args);
    }
    call_scalar(engine, id, args)
        .map_err(|err| report_error(engine.callback_prefix(), &err.message))
        .ok()
}

impl Object {
    /// Lua truthiness (`LUARET_TRUTHY`): everything but `nil` and `false`.
    pub fn is_truthy(&self) -> bool {
        !matches!(self, Self::Nil | Self::Bool(false))
    }
}

/// An owned value crossing a script boundary.
///
/// `Dict` keeps insertion order and stays distinct from an empty `Array`. `Nil` is an
/// explicit null; an absent key is simply not in the `Dict`.
#[derive(Clone, Debug, PartialEq)]
pub enum Object {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Object>),
    Dict(Vec<(String, Object)>),
    Fn(ScriptFn),
}

/// An error raised by a script function, or a panic caught in a native one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    pub message: String,
}

impl ScriptError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// An owned reference to a callable in some engine.
///
/// `Clone` takes a new engine reference (`api_new_luaref`, a new native slot, a new
/// rooted Steel slot); `Drop` releases it. Errors and panics come back as `Err`.
#[derive(Debug, PartialEq, Eq)]
pub struct ScriptFn {
    engine: ScriptEngine,
    id: i32,
}

impl ScriptFn {
    /// Take ownership of a Lua registry reference (as returned by `nlua_ref_global`).
    pub fn from_lua_ref(id: i32) -> Self {
        Self {
            engine: ScriptEngine::Lua,
            id,
        }
    }

    /// Take ownership of a native closure handle.
    pub fn native(r: NativeRef) -> Self {
        Self {
            engine: ScriptEngine::Native,
            id: r.0,
        }
    }

    /// Take ownership of a Steel ref (from `crate::steel::register_ref`).
    pub fn from_steel_ref(id: i32) -> Self {
        Self {
            engine: ScriptEngine::Steel,
            id,
        }
    }

    /// Wrap a Rust closure called with positional arguments.
    pub fn from_closure(f: impl Fn(&[Object]) -> Result<Object, ScriptError> + 'static) -> Self {
        Self::native(native::register(move |event| match event {
            NativeEvent::Call(args) => match f(args) {
                Ok(value) => NativeResult::Value(value),
                Err(err) => NativeResult::Error(err),
            },
            _ => NativeResult::Keep,
        }))
    }

    pub fn engine(&self) -> ScriptEngine {
        self.engine
    }

    /// The engine-local reference id. The `ScriptFn` keeps ownership.
    pub fn id(&self) -> i32 {
        self.id
    }

    /// Give up ownership: the caller stores `(engine, id)` in an editor slot and frees
    /// it with [`free_ref`].
    pub fn into_raw(self) -> (ScriptEngine, i32) {
        let raw = (self.engine, self.id);
        core::mem::forget(self);
        raw
    }

    /// Call the function. Never unwinds: script errors and Rust panics are `Err`.
    pub fn call(&self, args: &[Object]) -> Result<Object, ScriptError> {
        call_ref(self.engine, self.id, args)
    }

    /// [`call_scalar`] for this function: use when the result is ignored or only a scalar.
    pub fn call_scalar(&self, args: &[Object]) -> Result<Object, ScriptError> {
        call_scalar(self.engine, self.id, args)
    }
}

impl Clone for ScriptFn {
    fn clone(&self) -> Self {
        Self {
            engine: self.engine,
            id: copy_ref(self.engine, self.id),
        }
    }
}

impl Drop for ScriptFn {
    fn drop(&mut self) {
        free_ref(self.engine, self.id);
    }
}

// The keymap input protocol carries signed LuaRefs; Lua uses positive ids and
// reserves -1/-2 for its sentinels. Steel refs use the remaining negative values.
pub fn steel_keymap_slot(id: i32) -> Option<i32> {
    (id > 0).then(|| (-2i32).checked_sub(id)).flatten()
}

pub fn steel_keymap_ref(slot: i32) -> Option<i32> {
    (slot < -2).then(|| -2 - slot)
}

/// Take a new reference to the same function.
pub fn copy_ref(engine: ScriptEngine, id: i32) -> i32 {
    match engine {
        ScriptEngine::Lua => lua_refs::copy(id),
        ScriptEngine::Native => native::copy(NativeRef(id)).0,
        ScriptEngine::Steel => steel_copy_ref(id),
    }
}

/// Release one reference. Unknown ids are ignored.
pub fn free_ref(engine: ScriptEngine, id: i32) {
    match engine {
        ScriptEngine::Lua => lua_refs::free(id),
        ScriptEngine::Native => native::free(NativeRef(id)),
        ScriptEngine::Steel => steel_free_ref(id),
    }
}

/// Call `(engine, id)` with positional arguments.
pub fn call_ref(engine: ScriptEngine, id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    match engine {
        ScriptEngine::Lua => lua_refs::call(id, args),
        ScriptEngine::Native => match native::call(NativeRef(id), &NativeEvent::Call(args)) {
            NativeResult::Value(value) => Ok(value),
            NativeResult::Error(err) => Err(err),
            NativeResult::Keep => Ok(Object::Nil),
            NativeResult::Detach => Ok(Object::Bool(true)),
            NativeResult::Panicked(message) => Err(ScriptError::new(message)),
        },
        ScriptEngine::Steel => steel_call_ref(id, args),
    }
}

/// Lua registry refs. Unit tests cannot link the Lua runtime, so they get stubs.
#[cfg(not(test))]
mod lua_refs {
    use super::{Object, ScriptError, lua};

    pub fn copy(id: i32) -> i32 {
        // SAFETY: Lua refs are registry indices of the editor's global state; copying
        // pushes and re-references the same value.
        unsafe { lua::api_new_luaref(id) }
    }

    pub fn free(id: i32) {
        // SAFETY: as `copy`; `luaL_unref` ignores the `LUA_NOREF`/`LUA_REFNIL` sentinels.
        unsafe { lua::api_free_luaref(id) }
    }

    pub fn call(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
        super::api_object::call_lua(id, args)
    }
}

#[cfg(test)]
mod lua_refs {
    use super::{Object, ScriptError};

    pub fn copy(id: i32) -> i32 {
        id
    }

    pub fn free(_id: i32) {}

    pub fn call(_id: i32, _args: &[Object]) -> Result<Object, ScriptError> {
        Err(ScriptError::new("Lua is not available in unit tests"))
    }
}

#[cfg(feature = "steel")]
fn steel_copy_ref(id: i32) -> i32 {
    crate::script::steel_hooks::copy_ref(id)
}
#[cfg(not(feature = "steel"))]
fn steel_copy_ref(_id: i32) -> i32 {
    -2
}
#[cfg(feature = "steel")]
fn steel_free_ref(id: i32) {
    crate::script::steel_hooks::free_ref(id)
}
#[cfg(not(feature = "steel"))]
fn steel_free_ref(_id: i32) {}
#[cfg(feature = "steel")]
fn steel_call_ref(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    crate::script::steel_hooks::call_ref_object(id, args)
}
#[cfg(not(feature = "steel"))]
fn steel_call_ref(_id: i32, _args: &[Object]) -> Result<Object, ScriptError> {
    Err(ScriptError::new("Steel support is not built in"))
}

/// Whether deferred-unsafe work may run now: false inside any fast callback (Lua luv,
/// Steel uv, native uv). Same rule as `vim.in_fast_event()`.
pub fn is_deferred_safe() -> bool {
    // SAFETY: the counter is a main-thread global only touched through `FastCallbackGuard`
    // and Lua's own `fast_call`.
    unsafe { (&raw const lua_abi::in_fast_callback).read() == 0 }
}

/// Marks a fast (uv) callback for its lifetime: raises the counter Lua's `fast_call`
/// raises, so `vim.in_fast_event()` and [`is_deferred_safe`] see it for every engine.
pub struct FastCallbackGuard {
    _not_send: core::marker::PhantomData<*mut ()>,
}

impl FastCallbackGuard {
    pub fn enter() -> Self {
        // SAFETY: main-thread global; paired with the decrement in `drop`.
        unsafe {
            let counter = &raw mut lua_abi::in_fast_callback;
            *counter = (*counter).wrapping_add(1);
        }
        Self {
            _not_send: core::marker::PhantomData,
        }
    }
}

impl Drop for FastCallbackGuard {
    fn drop(&mut self) {
        // SAFETY: undoes the increment of `enter`.
        unsafe {
            let counter = &raw mut lua_abi::in_fast_callback;
            *counter = (*counter).wrapping_sub(1);
        }
    }
}

/// Run `f`, turning a panic into `Err(message)`. While inside, the panic hook stays
/// quiet (the caller reports the message through the editor); panics elsewhere still
/// reach the previous hook.
pub fn catch_panic<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if CATCHING.get() == 0 {
                previous(info);
            }
        }));
    });
    CATCHING.set(CATCHING.get() + 1);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    CATCHING.set(CATCHING.get() - 1);
    result.map_err(|payload| native::panic_message(payload.as_ref()))
}

thread_local! {
    static CATCHING: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// Report a callback error now, through the same message path as Lua errors
/// (`lua_error` namespace, multi-line). `prefix` is e.g. `"Steel callback"`.
pub fn report_error(prefix: &str, message: &str) {
    emit_error(format!("{prefix}: {message}"));
}

/// Report a callback error on the next main-loop turn. Use from fast callbacks, where
/// messages must not be emitted synchronously (mirrors Lua's queued luv errors).
pub fn queue_error(prefix: &str, message: &str) {
    queue_main(format!("{prefix}: {message}"));
}

#[cfg(not(test))]
fn emit_error(text: String) {
    // SAFETY: the message core copies `text` into its own buffer before returning.
    unsafe {
        crate::message::semsg_multiline_bytes(c"lua_error".as_ptr().cast(), text.as_bytes());
    }
}

// Unit tests cannot link the message core; they collect reports instead.
#[cfg(test)]
fn emit_error(text: String) {
    tests::REPORTS.with_borrow_mut(|r| r.push(text));
}

#[cfg(test)]
fn queue_main(text: String) {
    emit_error(text);
}

#[cfg(not(test))]
fn queue_main(text: String) {
    let text = Box::new(text);
    let mut argv = [core::ptr::null_mut::<core::ffi::c_void>(); 10];
    argv[0] = Box::into_raw(text).cast();
    let event = crate::event::multiqueue::Event {
        handler: Some(queued_error_event),
        argv,
    };
    // SAFETY: `main_loop.events` is the main queue, initialised before any callback can
    // run; the event owns the boxed text and `queued_error_event` frees it.
    unsafe {
        let events = *(&raw const crate::startup::globals_retired::main_loop)
            .cast::<u8>()
            .add(crate::event::runtime::LOOP_EVENTS)
            .cast::<*mut crate::event::multiqueue::Queue>();
        crate::event::multiqueue::entry_multiqueue_put_event(events, event);
    }
}

#[cfg(not(test))]
unsafe extern "C" fn queued_error_event(argv: *mut *mut core::ffi::c_void) {
    // SAFETY: argv[0] is the `Box<String>` leaked by `queue_error`; it is taken once.
    let text = unsafe { Box::from_raw((*argv).cast::<String>()) };
    // SAFETY: as `report_error`.
    unsafe {
        crate::message::semsg_multiline_bytes(c"lua_error".as_ptr().cast(), text.as_bytes());
    }
}

/// Serializes unit tests that read or mutate the process-global `in_fast_callback` counter.
#[doc(hidden)]
pub static FAST_CALLBACK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        pub static REPORTS: core::cell::RefCell<Vec<String>> =
            const { core::cell::RefCell::new(Vec::new()) };
    }

    fn take_reports() -> Vec<String> {
        REPORTS.with_borrow_mut(core::mem::take)
    }

    #[test]
    fn native_script_fn_calls_clones_and_frees() {
        let before = native::live_count();
        let add = ScriptFn::from_closure(|args| match args {
            [Object::Int(a), Object::Int(b)] => Ok(Object::Int(a + b)),
            _ => Err(ScriptError::new("expected two integers")),
        });
        assert_eq!(
            add.call(&[Object::Int(2), Object::Int(3)]),
            Ok(Object::Int(5))
        );
        assert_eq!(
            add.call(&[Object::Nil]),
            Err(ScriptError::new("expected two integers"))
        );
        let copy = add.clone();
        assert_ne!(copy.id(), add.id());
        drop(add);
        assert_eq!(
            copy.call(&[Object::Int(1), Object::Int(1)]),
            Ok(Object::Int(2))
        );
        drop(copy);
        assert_eq!(native::live_count(), before);
    }

    #[test]
    fn native_panic_is_caught_reported_and_poisons_the_handle() {
        take_reports();
        let calls = std::rc::Rc::new(core::cell::Cell::new(0));
        let seen = calls.clone();
        let r = native::register(move |_| {
            seen.set(seen.get() + 1);
            panic!("listener exploded")
        });
        let event = BufUpdateEvent::Detach { buf: 1 };
        let result = native::call(r, &NativeEvent::Buf(&event));
        assert_eq!(result, NativeResult::Panicked("listener exploded".into()));
        assert!(result.detaches());
        assert_eq!(
            take_reports(),
            vec!["Native callback: panic: listener exploded".to_owned()]
        );
        // Poisoned: never called again, the slot stays reserved until freed.
        assert_eq!(
            native::call(r, &NativeEvent::Buf(&event)),
            NativeResult::Detach
        );
        assert_eq!(calls.get(), 1);
        assert!(!native::is_live(r));
        native::free(r);
        assert!(take_reports().is_empty());
    }

    #[test]
    fn native_callbacks_are_reentrant() {
        let inner = native::register(|e| match e {
            NativeEvent::Call(args) => NativeResult::Value(Object::Int(args.len() as i64)),
            _ => NativeResult::Keep,
        });
        let outer = ScriptFn::from_closure(move |args| {
            // Re-enter the table: register, call and free while a call is running.
            let nested = ScriptFn::native(native::copy(inner));
            nested.call(args)
        });
        assert_eq!(outer.call(&[Object::Nil, Object::Nil]), Ok(Object::Int(2)));
        native::free(inner);
    }

    #[test]
    fn freed_handles_are_reused_but_stale_ones_detach() {
        let a = native::register(|_| NativeResult::Keep);
        native::free(a);
        native::free(a); // idempotent
        let b = native::register(|_| NativeResult::Detach);
        assert_eq!(a, b, "slot reused");
        assert_eq!(
            native::call(b, &NativeEvent::Call(&[])),
            NativeResult::Detach
        );
        native::free(b);
        assert_eq!(
            native::call(NativeRef(9999), &NativeEvent::Call(&[])),
            NativeResult::Detach
        );
    }

    #[test]
    fn fast_callback_guard_nests() {
        let _lock = FAST_CALLBACK_LOCK.lock().unwrap();
        assert!(is_deferred_safe());
        {
            let _a = FastCallbackGuard::enter();
            let _b = FastCallbackGuard::enter();
            assert!(!is_deferred_safe());
        }
        assert!(is_deferred_safe());
    }
}
