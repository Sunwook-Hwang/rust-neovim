//! Small-buffer-optimized work stack and typed `LuaStack` FFI boundary wrapper.
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};
use reovim_base::late_error;

/// Small-buffer-optimized work stack (up to 8 inline elements before spilling to `Vec<T>`).
/// Pure Safe Rust with automatic heap cleanup on drop.
pub(super) enum Stack<T: Copy> {
    Inline { data: [Option<T>; 8], len: usize },
    Heap(Vec<T>),
}

impl<T: Copy> Stack<T> {
    pub(super) fn new() -> Self {
        Self::Inline {
            data: [None; 8],
            len: 0,
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } => *len,
            Self::Heap(v) => v.len(),
        }
    }

    pub(super) fn item(&self, index: usize) -> T {
        match self {
            Self::Inline { data, len } => {
                debug_assert!(index < *len);
                data[index].expect("initialized inline stack slot")
            }
            Self::Heap(v) => v[index],
        }
    }

    pub(super) fn push(&mut self, value: T) {
        match self {
            Self::Inline { data, len } => {
                if *len < data.len() {
                    data[*len] = Some(value);
                    *len += 1;
                } else {
                    let mut heap = Vec::with_capacity(16);
                    for slot in data.iter() {
                        heap.push(slot.expect("initialized inline stack slot"));
                    }
                    heap.push(value);
                    *self = Self::Heap(heap);
                }
            }
            Self::Heap(v) => v.push(value),
        }
    }

    pub(super) fn pop(&mut self) -> T {
        match self {
            Self::Inline { data, len } => {
                debug_assert!(*len > 0);
                *len -= 1;
                data[*len].take().expect("initialized inline stack slot")
            }
            Self::Heap(v) => v.pop().expect("non-empty heap stack"),
        }
    }
}

use super::converter::State;
use crate::ffi::luajit::{
    lua_call, lua_checkstack, lua_close, lua_concat, lua_createtable, lua_dump, lua_error,
    lua_getfenv, lua_getfield, lua_getinfo, lua_getmetatable, lua_getstack, lua_gettable,
    lua_gettop, lua_insert, lua_isnumber, lua_newuserdata, lua_next, lua_objlen, lua_pcall,
    lua_pushboolean, lua_pushcclosure, lua_pushinteger, lua_pushlightuserdata, lua_pushlstring,
    lua_pushnil, lua_pushnumber, lua_pushvalue, lua_rawequal, lua_rawget, lua_rawgeti, lua_rawset,
    lua_rawseti, lua_remove, lua_replace, lua_setfenv, lua_setfield, lua_setmetatable,
    lua_settable, lua_settop, lua_toboolean, lua_tointeger, lua_tolstring, lua_tonumber,
    lua_topointer, lua_touserdata, lua_type, luaL_argerror, luaL_checkinteger, luaL_checklstring,
    luaL_checknumber, luaL_checktype, luaL_checkudata, luaL_getmetafield, luaL_loadbuffer,
    luaL_newmetatable, luaL_newstate, luaL_openlibs, luaL_ref, luaL_unref, luaL_where,
};

/// `LJ_MAX_STR`: LuaJIT makes no string of this length or above.
const LONGEST_STRING: usize = 0x7fff_ff00;

/// The Lua state on which the editor sets up a call of its own (`LuaStack::set_up_call`), or null.
static SETTING_UP: AtomicPtr<State> = AtomicPtr::new(core::ptr::null_mut());

/// The value of `SETTING_UP` for a scope.
struct SetUpScope(*mut State);

impl SetUpScope {
    #[inline]
    fn enter(state: *mut State) -> Self {
        let outer = SETTING_UP.load(Ordering::Relaxed);
        SETTING_UP.store(state, Ordering::Relaxed);
        Self(outer)
    }
}

impl Drop for SetUpScope {
    #[inline]
    fn drop(&mut self) {
        SETTING_UP.store(self.0, Ordering::Relaxed);
    }
}

/// Ends the editor as LuaJIT does for an error with no `pcall` around it. The error itself must
/// not be raised there: it would unwind into the `extern "C"` frames below, which abort.
#[cold]
pub(super) fn unprotected_error(message: &str) -> ! {
    eprintln!("PANIC: unprotected error in call to Lua API ({message})");
    std::process::exit(1);
}

/// Whether an error waits for the function of the editor that Lua called last to return. Each one that
/// can run code of the user looks at this and ends with [`LuaStack::rethrow_error`], which raises it.
#[inline]
pub(super) fn late_error_waits() -> bool {
    late_error::waits() && super::converter::executor::on_main_thread()
}

/// Typed boundary wrapper around a live `lua_State*` for the duration of a Lua C callback.
/// Isolates all Lua C API FFI calls to 1-line boundary methods so callers run in Safe Rust.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct LuaStack(*mut State);

/// Safe Lua C callback signature; ABI-identical to `unsafe extern "C-unwind" fn(*mut State) -> i32`
/// because `LuaStack` is `#[repr(transparent)]` over `*mut State`.
pub(crate) type SafeLuaFn = extern "C-unwind" fn(LuaStack) -> i32;

/// Where a Lua function is defined and which line of it runs.
pub(crate) struct Place {
    /// It is a function of the editor or of LuaJIT.
    pub(crate) native: bool,
    pub(crate) source: Vec<u8>,
    pub(crate) line: i32,
    pub(crate) defined: i32,
}

/// `lua_Debug`.
#[repr(C)]
struct DebugInfo {
    event: i32,
    name: *const core::ffi::c_char,
    kind: *const core::ffi::c_char,
    what: *const core::ffi::c_char,
    source: *const core::ffi::c_char,
    current_line: i32,
    upvalues: i32,
    defined: i32,
    last_line: i32,
    short_source: [u8; 60],
    call: i32,
}
const _: () = assert!(size_of::<DebugInfo>() == 120);

impl DebugInfo {
    const EMPTY: Self = Self {
        event: 0,
        name: ptr::null(),
        kind: ptr::null(),
        what: ptr::null(),
        source: ptr::null(),
        current_line: -1,
        upvalues: 0,
        defined: -1,
        last_line: -1,
        short_source: [0; 60],
        call: 0,
    };

    /// # Safety
    /// `lua_getinfo` filled `self` with `S`, and Lua did not run since.
    unsafe fn place(&self) -> Place {
        // SAFETY: Both texts end with a NUL and live as long as the function.
        let (what, source) = unsafe {
            (
                core::ffi::CStr::from_ptr(self.what),
                core::ffi::CStr::from_ptr(self.source),
            )
        };
        Place {
            native: what.to_bytes().starts_with(b"C"),
            source: source.to_bytes().to_vec(),
            line: self.current_line,
            defined: self.defined,
        }
    }
}

const REGISTRY: i32 = -10000;

impl LuaStack {
    /// # Safety
    /// `state` must be a valid, live `lua_State*` for the duration of the enclosing C callback.
    #[inline]
    pub(crate) unsafe fn from_raw(state: *mut State) -> Self {
        Self(state)
    }

    #[inline]
    pub(crate) fn as_ptr(self) -> *mut State {
        self.0
    }

    #[inline]
    pub(crate) fn get_top(self) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_gettop(self.0) }
    }

    #[inline]
    pub(crate) fn set_top(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_settop(self.0, idx) };
    }

    #[inline]
    pub(crate) fn type_at(self, idx: i32) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_type(self.0, idx) }
    }

    #[inline]
    pub(crate) fn to_number(self, idx: i32) -> f64 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_tonumber(self.0, idx) }
    }

    /// The number at `idx` when it is exactly an `i32`; `None` for any other number or type.
    #[inline]
    pub(crate) fn exact_i32(self, idx: i32) -> Option<i32> {
        const LUA_TNUMBER: i32 = 3;
        let number = (self.type_at(idx) == LUA_TNUMBER).then(|| self.to_number(idx))?;
        let integer = number as i32;
        (f64::from(integer) == number).then_some(integer)
    }

    #[inline]
    pub(crate) fn to_integer(self, idx: i32) -> isize {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_tointeger(self.0, idx) }
    }

    #[inline]
    pub(crate) fn to_bool(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_toboolean(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn bytes_at(&self, idx: i32) -> &[u8] {
        static EMPTY_NUL: [u8; 1] = [0];
        let mut len = 0usize;
        // SAFETY: `self.0` is a live `lua_State*`; LuaJIT strings are always NUL-terminated
        // and valid for `len` bytes (including `len == 0`), tied to `&self`.
        unsafe {
            let ptr = lua_tolstring(self.0, idx, &mut len);
            if ptr.is_null() {
                &EMPTY_NUL[..0]
            } else {
                core::slice::from_raw_parts(ptr, len)
            }
        }
    }

    #[inline]
    pub(crate) fn check_lstring(&self, idx: i32) -> &[u8] {
        static EMPTY_NUL: [u8; 1] = [0];
        let mut len = 0usize;
        // SAFETY: `self.0` is a live `lua_State*`; LuaJIT strings are always NUL-terminated
        // and valid for `len` bytes (including `len == 0`), tied to `&self`.
        unsafe {
            let ptr = luaL_checklstring(self.0, idx, &mut len);
            if ptr.is_null() {
                &EMPTY_NUL[..0]
            } else {
                core::slice::from_raw_parts(ptr, len)
            }
        }
    }

    #[inline]
    pub(crate) fn check_type(self, idx: i32, ty: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_checktype(self.0, idx, ty) };
    }

    #[inline]
    pub(crate) fn check_stack(self, extra: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_checkstack(self.0, extra) != 0 }
    }

    #[inline]
    pub(crate) fn push_nil(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushnil(self.0) };
    }

    #[inline]
    pub(crate) fn push_bool(self, v: bool) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushboolean(self.0, i32::from(v)) };
    }

    #[inline]
    pub(crate) fn push_number(self, n: f64) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushnumber(self.0, n) };
    }

    #[inline]
    pub(crate) fn push_integer(self, n: isize) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushinteger(self.0, n) };
    }

    /// LuaJIT raises an error for a string this long. A `pcall` gets it, but not while the editor sets
    /// up a call: the editor ends then.
    #[cold]
    #[inline(never)]
    fn refuse_long_string(self) {
        if SETTING_UP.load(Ordering::Relaxed) == self.0 {
            unprotected_error("string length overflow");
        }
    }

    #[inline]
    pub(crate) fn push_bytes(self, bytes: &[u8]) {
        if bytes.len() >= LONGEST_STRING {
            self.refuse_long_string();
        }
        // SAFETY: `self.0` is a live `lua_State*` and `bytes` is valid for `bytes.len()`.
        unsafe { lua_pushlstring(self.0, bytes.as_ptr(), bytes.len()) };
    }

    #[inline]
    pub(crate) fn push_value(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushvalue(self.0, idx) };
    }

    #[inline]
    pub(crate) fn pop(self, n: i32) {
        self.set_top(-n - 1);
    }

    #[inline]
    pub(crate) fn next(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_next(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn raw_geti(self, idx: i32, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawgeti(self.0, idx, n) };
    }

    #[inline]
    pub(crate) fn raw_seti(self, idx: i32, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawseti(self.0, idx, n) };
    }

    #[inline]
    pub(crate) fn raw_set(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawset(self.0, idx) };
    }

    #[inline]
    pub(crate) fn get_table(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_gettable(self.0, idx) };
    }

    #[inline]
    pub(crate) fn get_field(self, idx: i32, name: &core::ffi::CStr) {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { lua_getfield(self.0, idx, name.as_ptr().cast()) };
    }

    #[inline]
    pub(crate) fn create_table(self, narr: i32, nrec: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_createtable(self.0, narr, nrec) };
    }

    #[inline]
    pub(crate) fn get_metatable(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_getmetatable(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn set_metatable(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            lua_setmetatable(self.0, idx);
        }
    }

    #[inline]
    pub(crate) fn get_metafield(self, idx: i32, name: &core::ffi::CStr) -> bool {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { luaL_getmetafield(self.0, idx, name.as_ptr().cast()) != 0 }
    }

    #[inline]
    pub(crate) fn raw_equal(self, a: i32, b: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawequal(self.0, a, b) != 0 }
    }

    #[inline]
    pub(crate) fn obj_len(self, idx: i32) -> usize {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_objlen(self.0, idx) }
    }

    #[inline]
    pub(crate) fn call(self, nargs: i32, nresults: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_call(self.0, nargs, nresults) };
    }

    #[inline]
    pub(crate) fn ref_registry(self, table_idx: i32) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_ref(self.0, table_idx) }
    }

    #[inline]
    pub(crate) fn unref_registry(self, table_idx: i32, r: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_unref(self.0, table_idx, r) };
    }

    /// Pushes the value that `reference` of the registry stands for.
    #[inline]
    pub(crate) fn push_ref(self, reference: i32) {
        self.raw_geti(REGISTRY, reference);
    }

    /// A counted reference of the global state to the value on the top of the stack.
    #[inline]
    pub(crate) fn global_ref_of_top(self) -> i32 {
        super::converter::executor::hold(self, -1)
    }

    /// Pops the value on the top of the stack into a counted reference of the global state.
    #[inline]
    pub(crate) fn pop_global_ref(self) -> i32 {
        let reference = self.global_ref_of_top();
        self.pop(1);
        reference
    }

    /// Gives the table at the top the metatable of `vim.empty_dict()`.
    #[inline]
    pub(crate) fn push_empty_dict_ref(self) {
        self.get_field(REGISTRY, c"mpack.empty_dict");
    }

    /// Pushes `vim.NIL`.
    #[inline]
    pub(crate) fn push_nil_ref(self) {
        self.get_field(REGISTRY, c"mpack.NIL");
    }

    /// Raises `msg` with the place of the caller in front. Give an owned message by value: it is
    /// dropped here, before Lua unwinds. A frame that still owns something is one more stop of the
    /// unwinding, which costs as much as half of the whole error. Always inlined for the same
    /// reason: a frame of its own is one more to unwind.
    #[inline(always)]
    pub(crate) fn raise_error(self, msg: impl AsRef<[u8]>) -> ! {
        self.push_where(1);
        self.push_bytes(msg.as_ref());
        drop(msg);
        self.concat(2);
        self.rethrow_error();
        unreachable!("lua_error never returns")
    }

    #[inline]
    pub(crate) fn insert(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_insert(self.0, idx) };
    }

    #[inline]
    pub(crate) fn remove(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_remove(self.0, idx) };
    }

    #[inline]
    pub(crate) fn replace(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_replace(self.0, idx) };
    }

    #[inline]
    pub(crate) fn raw_get(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawget(self.0, idx) };
    }

    #[inline]
    pub(crate) fn set_table(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_settable(self.0, idx) };
    }

    #[inline]
    pub(crate) fn set_field(self, idx: i32, name: &core::ffi::CStr) {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { lua_setfield(self.0, idx, name.as_ptr().cast()) };
    }

    #[inline]
    pub(crate) fn is_number(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_isnumber(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn is_string(self, idx: i32) -> bool {
        matches!(self.type_at(idx), 3 | 4)
    }

    #[inline]
    pub(crate) fn push_cstr(self, s: &core::ffi::CStr) {
        self.push_bytes(s.to_bytes());
    }

    #[inline]
    pub(crate) fn push_cclosure(self, f: SafeLuaFn, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`; `LuaStack` is `#[repr(transparent)]` over `*mut State`.
        unsafe {
            let raw: unsafe extern "C-unwind" fn(*mut State) -> i32 = core::mem::transmute(f);
            lua_pushcclosure(self.0, raw, n);
        }
    }

    /// Puts `f` as `name` into the table at the top.
    pub(crate) fn register_fn(self, name: &core::ffi::CStr, f: SafeLuaFn) {
        self.push_cclosure(f, 0);
        self.set_field(-2, name);
    }

    pub(crate) fn register_global(self, name: &core::ffi::CStr, f: SafeLuaFn) {
        const GLOBALS: i32 = -10002;
        self.push_cclosure(f, 0);
        self.set_field(GLOBALS, name);
    }

    /// Whether the value at `idx` is the function `f` of the editor.
    pub(crate) fn is_native(self, idx: i32, f: SafeLuaFn) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        let native = unsafe { crate::ffi::luajit::lua_tocfunction(self.0, idx) };
        native.is_some_and(|native| native as usize == f as usize)
    }

    /// The String at `idx` up to its first NUL.
    pub(crate) fn cstr_at(&self, idx: i32) -> &core::ffi::CStr {
        assert_eq!(self.type_at(idx), 4, "a String");
        // SAFETY: Lua ends every String with a NUL, and the value stays on the stack.
        unsafe { core::ffi::CStr::from_ptr(self.bytes_at(idx).as_ptr().cast()) }
    }

    /// The function that runs `level` calls up, 0 for the one that asks.
    pub(crate) fn running(self, level: i32) -> Option<Place> {
        let mut info = DebugInfo::EMPTY;
        // SAFETY: `info` has the layout of `lua_Debug`, and the call that Lua found is still running.
        unsafe {
            let raw = (&raw mut info).cast();
            if lua_getstack(self.0, level, raw) != 1
                || lua_getinfo(self.0, c"nSl".as_ptr().cast(), raw) == 0
            {
                return None;
            }
            Some(info.place())
        }
    }

    /// Takes the function off the top and tells where it is defined.
    pub(crate) fn pop_definition(self) -> Option<Place> {
        assert_eq!(self.type_at(-1), 6, "a function");
        let mut info = DebugInfo::EMPTY;
        // SAFETY: `info` has the layout of `lua_Debug`; the text it gets is read before Lua runs again.
        unsafe {
            let raw = (&raw mut info).cast();
            (lua_getinfo(self.0, c">S".as_ptr().cast(), raw) != 0).then(|| info.place())
        }
    }

    #[inline]
    pub(crate) fn push_raw_cclosure(
        self,
        f: unsafe extern "C-unwind" fn(*mut State) -> i32,
        n: i32,
    ) {
        // SAFETY: `self.0` is a live `lua_State*`; `f` is a valid Lua C-unwind function.
        unsafe { lua_pushcclosure(self.0, f, n) };
    }

    #[inline]
    pub(crate) fn register_raw_fn(
        self,
        idx: i32,
        name: &core::ffi::CStr,
        f: unsafe extern "C-unwind" fn(*mut State) -> i32,
    ) {
        self.push_raw_cclosure(f, 0);
        self.set_field(idx, name);
    }

    #[inline]
    pub(crate) fn pcall(self, nargs: i32, nresults: i32, errfunc: i32) -> i32 {
        if late_error_waits() {
            return self.pcall_apart(nargs, nresults, errfunc);
        }
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pcall(self.0, nargs, nresults, errfunc) }
    }

    /// Calls while an error waits, which is not for the functions that are called now.
    #[cold]
    #[inline(never)]
    fn pcall_apart(self, nargs: i32, nresults: i32, errfunc: i32) -> i32 {
        let waiting = late_error::take();
        let status = self.pcall(nargs, nresults, errfunc);
        late_error::set(waiting);
        status
    }

    /// Takes the error off the top. The `pcall` around the function of the editor that Lua called
    /// last gets it when that function returns; false if no Lua function runs.
    pub(super) fn raise_late(self) -> bool {
        if self.running(0).is_none() {
            return false;
        }
        if late_error_waits() {
            self.pop(1);
        } else {
            late_error::set(self.pop_global_ref());
        }
        true
    }

    /// Pushes what a call by the editor needs, before its `pcall`. The frames of the editor are
    /// below, also when Lua called the editor: an error raised here has no way out.
    #[inline]
    pub(super) fn set_up_call<R>(self, push: impl FnOnce(Self) -> R) -> R {
        let _scope = SetUpScope::enter(self.0);
        push(self)
    }

    #[inline]
    pub(crate) fn check_number(self, idx: i32) -> f64 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_checknumber(self.0, idx) }
    }

    #[inline]
    pub(crate) fn check_integer(self, idx: i32) -> isize {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_checkinteger(self.0, idx) }
    }

    #[inline]
    pub(crate) fn push_lightuserdata(self, ptr: *mut core::ffi::c_void) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushlightuserdata(self.0, ptr) };
    }

    #[inline]
    pub(crate) fn rethrow_error(self) -> i32 {
        if late_error_waits() {
            super::converter::executor::push_released(self, late_error::take());
        }
        // SAFETY: `self.0` is a live `lua_State*` with an error object on top of stack.
        unsafe { lua_error(self.0) }
    }

    #[inline]
    pub(crate) fn gc_step(self, kib: i32) {
        const LUA_GCSTEP: i32 = 5;
        // SAFETY: `self.0` is a live `lua_State*`; `LUA_GCSTEP` advances incremental GC by `kib` KiB.
        unsafe {
            crate::ffi::luajit::lua_gc(self.0, LUA_GCSTEP, kib);
        }
    }

    #[inline]
    pub(crate) fn arg_error(self, narg: i32, msg: &core::ffi::CStr) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*` and `msg` is NUL-terminated.
        unsafe { luaL_argerror(self.0, narg, msg.as_ptr().cast()) }
    }

    #[inline]
    pub(crate) fn new_metatable(self, name: &core::ffi::CStr) -> bool {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { luaL_newmetatable(self.0, name.as_ptr().cast()) != 0 }
    }

    #[inline]
    pub(crate) fn new_userdata(self, size: usize) -> *mut core::ffi::c_void {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_newuserdata(self.0, size) }
    }

    #[inline]
    pub(crate) fn check_udata(self, idx: i32, name: &core::ffi::CStr) -> *mut core::ffi::c_void {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { luaL_checkudata(self.0, idx, name.as_ptr().cast()) }
    }

    #[inline]
    pub(crate) fn to_userdata(self, idx: i32) -> *mut core::ffi::c_void {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_touserdata(self.0, idx) }
    }

    #[inline]
    pub(crate) fn to_pointer(self, idx: i32) -> *const core::ffi::c_void {
        // SAFETY: `self.0` is a live `lua_State*`; `lua_topointer` never errors.
        unsafe { lua_topointer(self.0, idx) }
    }

    #[inline]
    pub(crate) fn push_where(self, level: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_where(self.0, level) };
    }

    #[inline]
    pub(crate) fn concat(self, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*` with at least `n` values on top of stack.
        unsafe { lua_concat(self.0, n) };
    }

    /// Dumps the Lua function at `index` into bytecode bytes via `lua_dump`.
    pub(crate) fn dump_function(self, index: i32) -> Result<Vec<u8>, ()> {
        unsafe extern "C" fn dump_writer(
            _l: *mut State,
            p: *const core::ffi::c_void,
            sz: usize,
            ud: *mut core::ffi::c_void,
        ) -> i32 {
            // SAFETY: `ud` is `&mut Vec<u8>` owned by `dump_function`; `p` is valid for `sz` bytes.
            unsafe {
                let buf = &mut *ud.cast::<Vec<u8>>();
                if sz > 0 && !p.is_null() {
                    buf.extend_from_slice(core::slice::from_raw_parts(p.cast::<u8>(), sz));
                }
            }
            0
        }
        self.push_value(index);
        let mut bytes = Vec::new();
        // SAFETY: `self.0` is a live `lua_State*` with the function to dump on top of the stack.
        let ret = unsafe { lua_dump(self.0, dump_writer, (&raw mut bytes).cast()) };
        self.pop(1);
        if ret != 0 { Err(()) } else { Ok(bytes) }
    }

    /// Borrows the raw byte slice of a full Lua userdata at `idx`, or `None` if null or empty.
    #[inline]
    pub(crate) fn userdata_bytes(&self, idx: i32) -> Option<&[u8]> {
        let ptr = self.to_userdata(idx);
        let len = self.obj_len(idx);
        if ptr.is_null() || len == 0 {
            return None;
        }
        // SAFETY: `to_userdata(idx)` is a live full userdata of `len` bytes rooted on the Lua stack.
        Some(unsafe { core::slice::from_raw_parts(ptr.cast::<u8>(), len) })
    }

    /// Allocates a full Lua userdata of `bytes.len()` bytes and copies `bytes` into it.
    #[inline]
    pub(crate) fn push_userdata_bytes(self, bytes: &[u8]) {
        let ud = self.new_userdata(bytes.len());
        if !bytes.is_empty() {
            // SAFETY: `ud` was just allocated by `lua_newuserdata` with `bytes.len()` writable bytes.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), ud.cast::<u8>(), bytes.len()) };
        }
    }

    /// Allocates a full Lua userdata storing a `Copy` value `val` and returns its slot pointer.
    #[inline]
    pub(crate) fn push_copy_userdata<T: Copy>(self, val: T) -> *mut T {
        let slot = self.new_userdata(core::mem::size_of::<T>()).cast::<T>();
        // SAFETY: `slot` was just allocated by `lua_newuserdata` with `size_of::<T>()` writable bytes.
        unsafe { slot.write_unaligned(val) };
        slot
    }

    /// Copies the Lua function/userdata environment (`fenv`) from `from_idx` onto `to_idx`.
    #[inline]
    pub(crate) fn copy_fenv(self, from_idx: i32, to_idx: i32) {
        self.get_fenv(from_idx);
        // SAFETY: `self.0` is a live `lua_State*` with the environment `get_fenv` pushed on top.
        unsafe { lua_setfenv(self.0, to_idx) };
    }

    /// Pushes the environment of the value at `idx`; nil when it has none.
    pub(crate) fn get_fenv(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_getfenv(self.0, idx) };
    }

    /// Reads a `Copy` value from a full Lua userdata at `idx` when non-null and exact `size_of::<T>()`.
    #[inline]
    pub(crate) fn write_copy_userdata<T: Copy>(self, idx: i32, val: T) -> bool {
        let slot = self.to_userdata(idx).cast::<T>();
        if slot.is_null() || self.obj_len(idx) != core::mem::size_of::<T>() {
            return false;
        }
        // SAFETY: `slot` is a full userdata of exactly `size_of::<T>()` bytes, on the stack.
        unsafe { slot.write_unaligned(val) };
        true
    }

    pub(crate) fn read_copy_userdata<T: Copy>(self, idx: i32) -> Option<T> {
        let slot = self.to_userdata(idx).cast::<T>();
        if slot.is_null() || self.obj_len(idx) != core::mem::size_of::<T>() {
            return None;
        }
        // SAFETY: `slot` is a non-null full userdata of exact size `size_of::<T>()` rooted on the stack.
        Some(unsafe { slot.read_unaligned() })
    }

    /// Allocates a Lua userdata holding a `Box<T>` pointer and attaches registry metatable `meta`.
    /// The metatable is attached before storing the pointer so a Lua error cannot leak `val`.
    pub(crate) fn push_boxed<T>(self, val: T, meta: &core::ffi::CStr) {
        self.push_copy_userdata(Box::into_raw(Box::new(val)));
        self.get_field(-10000, meta);
        self.set_metatable(-2);
    }

    /// Takes ownership of a `Box<T>` stored in userdata `idx` (validated against `meta`),
    /// nulling the userdata slot to prevent double-free on subsequent `__gc` or method calls.
    pub(crate) fn take_boxed<T>(self, idx: i32, meta: &core::ffi::CStr) -> Option<Box<T>> {
        let ud = self.check_udata(idx, meta).cast::<*mut T>();
        // SAFETY: `check_udata` guarantees `ud` points to a userdata created by `push_boxed::<T>`
        // with matching metatable `meta`; when non-null it owns a `Box<T>`.
        unsafe {
            let ptr = *ud;
            if ptr.is_null() {
                None
            } else {
                *ud = ptr::null_mut();
                Some(Box::from_raw(ptr))
            }
        }
    }

    /// Runs `f(self, value)` inside a protected Lua call (`lua_pcall`) so Rust-owned values
    /// held by the caller can be cleanly dropped before rethrowing any Lua allocation error.
    pub(crate) fn protected_with<T: ?Sized>(self, value: &T, f: fn(LuaStack, &T) -> i32) -> i32 {
        struct CallCtx<'a, T: ?Sized> {
            value: &'a T,
            f: fn(LuaStack, &T) -> i32,
        }
        extern "C-unwind" fn trampoline<T: ?Sized>(lua: LuaStack) -> i32 {
            // SAFETY: Only `protected_with` invokes this trampoline with a live stack-owned `CallCtx<T>`.
            let ctx = unsafe { &*lua.to_userdata(1).cast::<CallCtx<'_, T>>() };
            (ctx.f)(lua, ctx.value)
        }
        let ctx = CallCtx { value, f };
        self.push_cclosure(trampoline::<T>, 0);
        self.push_lightuserdata(ptr::from_ref(&ctx).cast_mut().cast());
        self.pcall(1, 1, 0)
    }

    /// Borrows a shared `&T` stored in userdata `idx` (validated against `meta`) for the duration of `f`.
    /// Returns `None` if the userdata has already been finalized/taken.
    pub(crate) fn with_boxed_ref<T, R>(
        self,
        idx: i32,
        meta: &core::ffi::CStr,
        f: impl FnOnce(&T) -> R,
    ) -> Option<R> {
        self.with_boxed_mut(idx, meta, |val| f(val))
    }

    /// Borrows the `T` stored in userdata `idx` (validated against `meta`) for the duration of `f`.
    /// Returns `None` if the userdata has already been finalized/taken.
    pub(crate) fn with_boxed_mut<T, R>(
        self,
        idx: i32,
        meta: &core::ffi::CStr,
        f: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        let ud = self.check_udata(idx, meta).cast::<*mut T>();
        // SAFETY: `check_udata` guarantees `ud` points to a userdata created by `push_boxed::<T>`
        // with matching metatable `meta`; when non-null the `Box<T>` is live for this call.
        let val = unsafe {
            let ptr = *ud;
            if ptr.is_null() {
                return None;
            }
            &mut *ptr
        };
        Some(f(val))
    }

    #[inline]
    pub(crate) fn load_buffer_opt(self, buf: &[u8], name: Option<&core::ffi::CStr>) -> i32 {
        let name_ptr = name.map_or(ptr::null(), |n| n.as_ptr().cast());
        // SAFETY: `self.0` is a live `lua_State*`, `buf` is valid for `buf.len()`, and `name_ptr` is null or NUL-terminated.
        unsafe { luaL_loadbuffer(self.0, buf.as_ptr().cast(), buf.len(), name_ptr) }
    }

    #[inline]
    pub(crate) fn load_buffer(self, buf: &[u8], name: &core::ffi::CStr) -> i32 {
        self.load_buffer_opt(buf, Some(name))
    }

    /// Formats and raises Neovim's `E5560` fast-event context error via `lua_error`.
    #[cold]
    #[inline(never)]
    pub(crate) fn raise_fast_api_disabled(self, name: &str) -> ! {
        let msg = format_fast_api_disabled(name);
        self.raise_error(msg);
    }

    /// Registers safe `LuaStack` functions onto the table at top of stack.
    #[inline]
    pub(crate) fn register_fns(self, funcs: &[(&core::ffi::CStr, SafeLuaFn)]) {
        for &(name, func) in funcs {
            self.push_cclosure(func, 0);
            self.set_field(-2, name);
        }
    }

    #[inline]
    pub(crate) fn ty(self, idx: i32) -> i32 {
        self.type_at(idx)
    }

    #[inline]
    pub(crate) fn int(self, idx: i32) -> i64 {
        self.to_integer(idx) as i64
    }

    #[inline]
    pub(crate) fn bool(self, idx: i32) -> bool {
        self.to_bool(idx)
    }

    pub(crate) fn bytes(self, idx: i32) -> Option<Vec<u8>> {
        if self.type_at(idx) != 4 {
            return None;
        }
        Some(self.bytes_at(idx).to_vec())
    }

    pub(crate) fn str(self, idx: i32) -> Option<String> {
        self.bytes(idx)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    #[inline]
    pub(crate) fn push_str(self, s: &str) {
        self.push_bytes(s.as_bytes());
    }

    #[inline]
    pub(crate) fn push_int(self, n: i64) {
        self.push_integer(n as isize);
    }

    pub(crate) fn table_str(self, idx: i32, key: &core::ffi::CStr) -> Option<String> {
        self.get_field(idx, key);
        let val = self.str(-1);
        self.pop(1);
        val
    }

    pub(crate) fn table_bool(self, idx: i32, key: &core::ffi::CStr, default: bool) -> bool {
        self.get_field(idx, key);
        let val = if self.type_at(-1) == 1 {
            self.to_bool(-1)
        } else {
            default
        };
        self.pop(1);
        val
    }

    pub(crate) fn table_int(self, idx: i32, key: &core::ffi::CStr) -> Option<i64> {
        self.get_field(idx, key);
        let val = if self.type_at(-1) == 3 {
            Some(self.int(-1))
        } else {
            None
        };
        self.pop(1);
        val
    }

    pub(crate) fn set_bytes_field(self, key: &core::ffi::CStr, val: &[u8]) {
        self.push_bytes(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_str_field(self, key: &core::ffi::CStr, val: &str) {
        self.push_str(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_int_field(self, key: &core::ffi::CStr, val: i64) {
        self.push_int(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_bool_field(self, key: &core::ffi::CStr, val: bool) {
        self.push_bool(val);
        self.set_field(-2, key);
    }

    /// Registers a subtable `vim.rvim.<subtable>` with safe `SafeLuaFn` callbacks
    /// on the `vim` table at the top of the Lua stack.
    pub(crate) fn register_rvim_safe_subtable(
        self,
        subtable: &core::ffi::CStr,
        fns: &[(&core::ffi::CStr, SafeLuaFn)],
    ) {
        self.get_field(-1, c"rvim");
        if self.type_at(-1) != 5 {
            self.pop(1);
            self.create_table(0, 4);
            self.set_field(-2, c"rvim");
            self.get_field(-1, c"rvim");
        }
        self.create_table(0, fns.len() as i32);
        for &(name, func) in fns {
            self.push_cclosure(func, 0);
            self.set_field(-2, name);
        }
        self.set_field(-2, subtable);
        self.pop(1);
    }
}

/// RAII owner of an isolated LuaJIT state (`lua_State*`), closing it automatically on drop.
pub(crate) struct OwnedLuaState(LuaStack);

impl OwnedLuaState {
    pub(crate) fn try_new() -> Option<Self> {
        // SAFETY: `luaL_newstate` allocates a fresh independent LuaJIT VM or returns null on OOM;
        // wrapping it in `LuaStack` establishes the non-null live-state invariant at construction.
        unsafe {
            let state = luaL_newstate();
            if state.is_null() {
                None
            } else {
                Some(Self(LuaStack::from_raw(state)))
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::try_new().expect("luaL_newstate failed")
    }

    pub(crate) fn open_libs(&self) {
        // SAFETY: `self.0` is a live owned `lua_State*`.
        unsafe { luaL_openlibs(self.0.as_ptr()) };
    }

    pub(crate) fn stack(&self) -> LuaStack {
        self.0
    }

    /// Takes ownership of an already-live `LuaStack` so `Drop` will close it via `lua_close`.
    pub(crate) fn from_stack(lua: LuaStack) -> Self {
        Self(lua)
    }

    /// Transfers ownership of the raw `lua_State*` to a C/FFI caller without closing it.
    pub(crate) fn into_raw(self) -> *mut State {
        let this = core::mem::ManuallyDrop::new(self);
        this.0.as_ptr()
    }

    /// Loads and runs a Lua chunk in protected mode, returning any load or runtime error message.
    #[cfg(test)]
    pub(crate) fn eval(&self, chunk: &[u8], name: &core::ffi::CStr) -> Result<(), String> {
        let s = self.stack();
        if s.load_buffer(chunk, name) != 0 {
            let msg = String::from_utf8_lossy(s.bytes_at(-1)).into_owned();
            s.pop(1);
            return Err(format!("Lua load error: {msg}"));
        }
        if s.pcall(0, 0, 0) != 0 {
            let msg = String::from_utf8_lossy(s.bytes_at(-1)).into_owned();
            s.pop(1);
            return Err(format!("Lua runtime error: {msg}"));
        }
        Ok(())
    }
}

impl Drop for OwnedLuaState {
    fn drop(&mut self) {
        // SAFETY: `self.0` is uniquely owned by this `OwnedLuaState` and non-null.
        unsafe { lua_close(self.0.as_ptr()) };
    }
}

/// Pure Safe Rust formatter for Neovim's `E5560` fast-event error message.
pub(crate) fn format_fast_api_disabled(name: &str) -> String {
    format!("E5560: {name} must not be called in a fast event context")
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, size_of};

    #[test]
    fn format_fast_api_disabled_matches_upstream_message() {
        assert_eq!(
            format_fast_api_disabled("vim.wait"),
            "E5560: vim.wait must not be called in a fast event context"
        );
        assert_eq!(
            format_fast_api_disabled("rpcrequest"),
            "E5560: rpcrequest must not be called in a fast event context"
        );
    }

    #[test]
    fn lua_stack_is_pointer_sized_transparent_abi() {
        assert_eq!(size_of::<LuaStack>(), size_of::<*mut State>());
        assert_eq!(align_of::<LuaStack>(), align_of::<*mut State>());
    }

    #[test]
    fn small_stack_handles_inline_spill_and_pop() {
        let mut s = Stack::<i32>::new();
        assert_eq!(s.len(), 0);
        for i in 0..8 {
            s.push(i * 10);
        }
        assert_eq!(s.len(), 8);
        assert_eq!(s.item(3), 30);
        // 9th push spills to heap while preserving all 8 inline entries.
        s.push(80);
        s.push(90);
        assert_eq!(s.len(), 10);
        assert_eq!(s.item(3), 30);
        assert_eq!(s.pop(), 90);
        assert_eq!(s.pop(), 80);
        for i in (0..8).rev() {
            assert_eq!(s.pop(), i * 10);
        }
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn userdata_bytes_and_copy_userdata_roundtrip_and_size_check() {
        let vm = OwnedLuaState::new();
        let lua = vm.stack();

        lua.push_userdata_bytes(b"hello-ud");
        assert_eq!(lua.userdata_bytes(-1), Some(&b"hello-ud"[..]));
        // Size mismatch must return None rather than reading out-of-bounds.
        assert_eq!(lua.read_copy_userdata::<u32>(-1), None);
        assert_eq!(lua.read_copy_userdata::<[u8; 8]>(-1), Some(*b"hello-ud"));

        lua.push_userdata_bytes(b"");
        assert_eq!(lua.userdata_bytes(-1), None);

        let _ = lua.push_copy_userdata(0x1234_5678u64);
        assert_eq!(lua.read_copy_userdata::<u64>(-1), Some(0x1234_5678u64));
        assert_eq!(lua.read_copy_userdata::<u32>(-1), None);

        lua.push_nil();
        assert_eq!(lua.userdata_bytes(-1), None);
        assert_eq!(lua.read_copy_userdata::<u64>(-1), None);
    }
}
