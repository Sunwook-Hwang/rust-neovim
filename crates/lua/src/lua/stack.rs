//! Typed `LuaStack` FFI boundary wrapper.
use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicPtr, Ordering};
use reovim_base::cstr_arg::CStrArg;
use reovim_base::late_error;

mod native;

use super::converter::State;
use native::{
    Collect, lua_call, lua_checkstack, lua_close, lua_concat, lua_createtable, lua_dump, lua_equal,
    lua_error, lua_gc, lua_getfenv, lua_getfield, lua_getinfo, lua_getmetatable, lua_getstack,
    lua_gettable, lua_gettop, lua_insert, lua_isnumber, lua_newuserdata, lua_next, lua_objlen,
    lua_pcall, lua_pushboolean, lua_pushcclosure, lua_pushinteger, lua_pushlightuserdata,
    lua_pushlstring, lua_pushnil, lua_pushnumber, lua_pushvalue, lua_rawequal, lua_rawget,
    lua_rawgeti, lua_rawset, lua_rawseti, lua_remove, lua_replace, lua_setfenv, lua_setfield,
    lua_sethook, lua_setmetatable, lua_settable, lua_settop, lua_toboolean, lua_tocfunction,
    lua_tointeger, lua_tolstring, lua_tonumber, lua_topointer, lua_touserdata, lua_type,
    luaL_argerror, luaL_checkinteger, luaL_checklstring, luaL_checknumber, luaL_checktype,
    luaL_checkudata, luaL_getmetafield, luaL_loadbuffer, luaL_newmetatable, luaL_newstate,
    luaL_openlibs, luaL_ref, luaL_unref, luaL_where,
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
pub(super) fn unprotected_error(message: &[u8]) -> ! {
    print_error(&[
        b"PANIC: unprotected error in call to Lua API (",
        message,
        b")",
    ]);
    std::process::exit(1);
}

/// Writes `parts` as one line to stderr. The text of an error in Lua may be no UTF-8.
pub(super) fn print_error(parts: &[&[u8]]) {
    use std::io::Write as _;
    let mut line = parts.concat();
    line.push(b'\n');
    // Without a stderr there is nobody to tell.
    let _ = std::io::stderr().write_all(&line);
}

/// Whether an error waits for the function of the editor that Lua called last to return, which raises
/// it: each one that can run code of the user is an [`entry!`], or a function of the API with the same
/// two steps ([`LuaStack::begin_entry`], [`LuaStack::end_entry`]).
#[inline]
pub(super) fn late_error_waits() -> bool {
    late_error::waits() && super::converter::executor::on_main_thread()
}

/// The function that Lua calls for one of the editor's: an error that waits when it ends is raised
/// there, and by no later one.
macro_rules! entry {
    ($function:path) => {{
        extern "C-unwind" fn entry(lua: $crate::lua::stack::LuaStack<'_>) -> i32 {
            lua.begin_entry();
            let results = $function(lua);
            lua.end_entry(results)
        }
        entry as $crate::lua::stack::SafeLuaFn
    }};
}
/// The functions of a table for Lua, each one an [`entry!`].
macro_rules! entries {
    ($(($name:literal, $function:path)),* $(,)?) => {
        [$(($name, $crate::lua::stack::entry!($function))),*]
    };
}
pub(crate) use {entries, entry};

/// A live `lua_State*`. `'l` ends when the C function that Lua called returns, or with the
/// [`OwnedLuaState`].
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct LuaStack<'l>(NonNull<State>, PhantomData<&'l State>);

/// How many values are on the stack above the frame of the caller. Never negative.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct Height(i32);

/// A value on the stack, counted from the first one of the frame, or one that is not on it, as the
/// registry. LuaJIT reads nil from a slot above the top, so that every slot can be read at any time.
/// An index that counts from the top has no such answer: below the frame are the values of others.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slot(i32);

/// The index of a checked read, as it was given. LuaJIT counts an index from the top again when it
/// writes "bad argument #n", with the name of the wrong type on the stack by then, so the same value has
/// another number there than its [`Slot`].
#[repr(transparent)]
#[derive(Clone, Copy)]
struct Argument(i32);

impl Slot {
    pub(crate) const REGISTRY: Self = Self(-10000);
    pub(crate) const GLOBALS: Self = Self(-10002);

    /// The slot `count` above this one.
    #[inline]
    pub(crate) const fn above(self, count: u16) -> Self {
        let at = self.0.saturating_add(count as i32);
        Self(if at > 0 { at } else { 1 })
    }

    /// The slot `count` below this one, or the first.
    #[inline]
    pub(crate) const fn below(self, count: u16) -> Self {
        let at = self.0.saturating_sub(count as i32);
        Self(if at > 0 { at } else { 1 })
    }
}

/// What names a value of the stack: a [`Slot`], or an index as in C, which costs a look at the height
/// when it is negative.
pub(crate) trait At: Copy {
    fn slot(self, lua: LuaStack<'_>) -> Slot;
    /// The index for a function whose caller answers for what is in the slot.
    fn index(self) -> i32;
}

impl At for Slot {
    #[inline]
    fn slot(self, _: LuaStack<'_>) -> Slot {
        self
    }

    #[inline]
    fn index(self) -> i32 {
        self.0
    }
}

impl At for i32 {
    #[inline]
    fn slot(self, lua: LuaStack<'_>) -> Slot {
        if self > 0 || self <= Slot::REGISTRY.0 {
            return Slot(self);
        }
        let free = lua_gettop(lua).0 + 1;
        // An index below the frame names the free slot, which reads as nil.
        Slot(if free + self > 0 { free + self } else { free })
    }

    #[inline]
    fn index(self) -> i32 {
        self
    }
}

const NIL: i32 = 0;
const TABLE: i32 = 5;
/// `LUA_MULTRET`
const ALL_RESULTS: i32 = -1;
/// What stands for a value that is no text. It ends with a NUL, as the texts of Lua do.
const NO_TEXT: &[u8] = &[0];

/// Safe Lua C callback signature; ABI-identical to `unsafe extern "C-unwind" fn(*mut State) -> i32`
/// because `LuaStack` is `#[repr(transparent)]` over `*mut State`.
pub(crate) type SafeLuaFn = extern "C-unwind" fn(LuaStack<'_>) -> i32;

/// Where a Lua function is defined and which line of it runs.
pub(crate) struct Place {
    /// It is a function of the editor or of LuaJIT.
    pub(crate) native: bool,
    pub(crate) source: Vec<u8>,
    pub(crate) line: i32,
    pub(crate) defined: i32,
}

/// `lua_Debug`. The texts live as long as the function that they tell of.
#[repr(C)]
struct DebugInfo<'l> {
    event: i32,
    name: Option<CStrArg<'l>>,
    kind: Option<CStrArg<'l>>,
    what: Option<CStrArg<'l>>,
    source: Option<CStrArg<'l>>,
    current_line: i32,
    upvalues: i32,
    defined: i32,
    last_line: i32,
    short_source: [u8; 60],
    call: i32,
}
const _: () = assert!(size_of::<DebugInfo<'_>>() == 120);

/// Opaque `lua_Debug` passed to a Lua debug hook (LuaJIT only initializes `event`, `currentline`,
/// and `i_ci` before invoking the hook).
#[repr(C)]
pub(crate) struct HookDebug([core::mem::MaybeUninit<u8>; size_of::<DebugInfo<'static>>()]);

impl DebugInfo<'_> {
    const EMPTY: Self = Self {
        event: 0,
        name: None,
        kind: None,
        what: None,
        source: None,
        current_line: -1,
        upvalues: 0,
        defined: -1,
        last_line: -1,
        short_source: [0; 60],
        call: 0,
    };

    fn place(&self) -> Place {
        fn text(text: Option<CStrArg<'_>>) -> &[u8] {
            CStrArg::text_or_empty(text).to_bytes()
        }
        Place {
            native: text(self.what).starts_with(b"C"),
            source: text(self.source).to_vec(),
            line: self.current_line,
            defined: self.defined,
        }
    }
}

impl<'l> LuaStack<'l> {
    /// # Safety
    /// `state` is a live `lua_State*`, and stays so for `'l`.
    #[inline]
    pub(crate) unsafe fn from_raw(state: *mut State) -> Self {
        // SAFETY: A live state is not at null.
        Self(unsafe { NonNull::new_unchecked(state) }, PhantomData)
    }

    #[inline]
    pub(crate) fn as_ptr(self) -> *mut State {
        self.0.as_ptr()
    }

    /// The slot of the value on the top.
    #[inline]
    pub(crate) fn top_slot(self) -> Slot {
        Slot(lua_gettop(self).0.max(1))
    }

    /// Takes the value in `at` and all above it off the stack.
    #[inline]
    pub(crate) fn cut(self, at: Slot) {
        lua_settop(self, Height((at.0 - 1).max(0)));
    }

    /// `at` for a checked read. An index below the frame becomes the free slot, as everywhere.
    #[inline]
    fn argument(self, at: impl At) -> Argument {
        let index = at.index();
        let counted = index < 0 && index > Slot::REGISTRY.0;
        Argument(if counted && -index <= self.get_top() {
            index
        } else {
            at.slot(self).0
        })
    }

    /// `at` as the slot of a value that the frame holds.
    #[inline]
    fn held_slot(self, at: impl At) -> Slot {
        let (height, at) = (self.get_top(), at.index());
        let at = if at < 0 { height + 1 + at } else { at };
        assert!(0 < at && at <= height, "a value of the frame");
        Slot(at)
    }

    /// Checks that the frame holds `count` values.
    #[inline]
    fn assert_holds(self, count: i32) {
        assert!(0 <= count && count <= self.get_top(), "values of the frame");
    }

    /// Checks that the frame holds a function with `count` arguments.
    #[inline]
    fn assert_callable(self, count: i32) {
        assert!(
            0 <= count && count < self.get_top(),
            "a function and its arguments"
        );
    }

    /// `at` as a slot with a table.
    #[inline]
    fn table_slot(self, at: impl At) -> Slot {
        let at = at.slot(self);
        assert!(at == Slot::REGISTRY || self.type_at(at) == TABLE, "a table");
        at
    }

    #[inline]
    pub(crate) fn get_top(self) -> i32 {
        lua_gettop(self).0
    }

    #[inline]
    pub(crate) fn set_top(self, height: i32) {
        let height = if height < 0 {
            lua_gettop(self).0 + height + 1
        } else {
            height
        };
        lua_settop(self, Height(height.max(0)));
    }

    #[inline]
    pub(crate) fn type_at(self, at: impl At) -> i32 {
        lua_type(self, at.slot(self))
    }

    #[inline]
    pub(crate) fn to_number(self, at: impl At) -> f64 {
        lua_tonumber(self, at.slot(self))
    }

    /// The number at `at` when it is exactly an `i32`; `None` for any other number or type.
    #[inline]
    pub(crate) fn exact_i32(self, at: impl At) -> Option<i32> {
        const LUA_TNUMBER: i32 = 3;
        let at = at.slot(self);
        let number = (self.type_at(at) == LUA_TNUMBER).then(|| self.to_number(at))?;
        let integer = number as i32;
        (f64::from(integer) == number).then_some(integer)
    }

    /// The priority of a decoration at `at`, or `None` for what the API refuses as one: then the
    /// caller leaves the drawing to the code in Lua, which gets the error of the API.
    #[inline]
    pub(crate) fn priority(self, at: impl At) -> Option<u16> {
        u16::try_from(self.exact_i32(at)?).ok()
    }

    #[inline]
    pub(crate) fn to_integer(self, at: impl At) -> isize {
        lua_tointeger(self, at.slot(self))
    }

    #[inline]
    pub(crate) fn to_bool(self, at: impl At) -> bool {
        lua_toboolean(self, at.slot(self)) != 0
    }

    #[inline]
    pub(crate) fn bytes_at(&self, at: impl At) -> &[u8] {
        match self.text_at(at.slot(*self)) {
            Some([text @ .., _]) => text,
            _ => &NO_TEXT[..0],
        }
    }

    /// The String or the number at `at` with the NUL that Lua puts behind it; `None` for another type.
    #[inline]
    fn text_at(&self, at: Slot) -> Option<&[u8]> {
        let mut len = 0;
        let text = lua_tolstring(*self, at, &mut len);
        // SAFETY: A String of Lua is valid for `len` bytes and one NUL more, and lives as long as
        // its value is on the stack.
        (!text.is_null()).then(|| unsafe { core::slice::from_raw_parts(text, len + 1) })
    }

    #[inline]
    pub(crate) fn check_lstring(&self, at: impl At) -> &[u8] {
        if let Some([text @ .., _]) = self.text_at(at.slot(*self)) {
            return text;
        }
        // Not a text: raises the error of the argument.
        luaL_checklstring(*self, self.argument(at), &mut 0);
        &NO_TEXT[..0]
    }

    /// The string or number argument at `at`, up to its first NUL.
    #[inline]
    pub(crate) fn check_cstr(&self, at: impl At) -> &core::ffi::CStr {
        if let Some(bytes) = self.text_at(at.slot(*self)) {
            return core::ffi::CStr::from_bytes_until_nul(bytes).unwrap_or(c"");
        }
        luaL_checklstring(*self, self.argument(at), &mut 0);
        c""
    }

    #[inline]
    pub(crate) fn check_type(self, at: impl At, ty: i32) {
        luaL_checktype(self, self.argument(at), ty);
    }

    #[inline]
    pub(crate) fn check_stack(self, extra: i32) -> bool {
        lua_checkstack(self, extra) != 0
    }

    #[inline]
    pub(crate) fn push_nil(self) {
        lua_pushnil(self);
    }

    #[inline]
    pub(crate) fn push_bool(self, v: bool) {
        lua_pushboolean(self, i32::from(v));
    }

    #[inline]
    pub(crate) fn push_number(self, n: f64) {
        lua_pushnumber(self, n);
    }

    #[inline]
    pub(crate) fn push_integer(self, n: isize) {
        lua_pushinteger(self, n);
    }

    /// LuaJIT raises an error for a string this long. A `pcall` gets it, but not while the editor sets
    /// up a call: the editor ends then.
    #[cold]
    #[inline(never)]
    fn refuse_long_string(self) {
        if SETTING_UP.load(Ordering::Relaxed) == self.as_ptr() {
            unprotected_error(b"string length overflow");
        }
    }

    #[inline]
    pub(crate) fn push_bytes(self, bytes: &[u8]) {
        if bytes.len() >= LONGEST_STRING {
            self.refuse_long_string();
        }
        // SAFETY: `bytes` is valid for `bytes.len()`, and Lua copies it.
        unsafe { lua_pushlstring(self, bytes.as_ptr(), bytes.len()) };
    }

    #[inline]
    pub(crate) fn push_value(self, at: impl At) {
        lua_pushvalue(self, at.slot(self));
    }

    #[inline]
    pub(crate) fn pop(self, n: i32) {
        debug_assert!(n >= 0);
        self.set_top(lua_gettop(self).0.saturating_sub(n).max(0));
    }

    #[inline]
    pub(crate) fn next(self, table: impl At) -> bool {
        debug_assert_eq!(self.type_at(table), TABLE);
        // SAFETY: The caller has pushed what the call needs: a table is in the slot and a key on the top.
        unsafe { lua_next(self, table.index()) != 0 }
    }

    #[inline]
    pub(crate) fn raw_geti(self, table: impl At, n: i32) {
        debug_assert_eq!(self.type_at(table), TABLE);
        // SAFETY: The caller has pushed what the call needs: a table is in the slot.
        unsafe { lua_rawgeti(self, table.index(), n) };
    }

    #[inline]
    pub(crate) fn raw_seti(self, table: impl At, n: i32) {
        debug_assert_eq!(self.type_at(table), TABLE);
        // SAFETY: The caller has pushed what the call needs: a table is in the slot and a value on the top.
        unsafe { lua_rawseti(self, table.index(), n) };
    }

    #[inline]
    pub(crate) fn raw_set(self, table: impl At) {
        debug_assert_eq!(self.type_at(table), TABLE);
        // SAFETY: The caller has pushed what the call needs: a table is in the slot and a key and a value on the top.
        unsafe { lua_rawset(self, table.index()) };
    }

    #[inline]
    pub(crate) fn get_table(self, at: impl At) {
        debug_assert!(self.get_top() >= 1);
        // SAFETY: The caller has pushed the key. Any value may be in the slot: Lua raises an error.
        unsafe { lua_gettable(self, at.index()) };
    }

    #[inline]
    pub(crate) fn get_field(self, at: impl At, name: &CStr) {
        lua_getfield(self, at.slot(self), name.into());
    }

    #[inline]
    pub(crate) fn create_table(self, narr: i32, nrec: i32) {
        lua_createtable(self, narr, nrec);
    }

    #[inline]
    pub(crate) fn get_metatable(self, at: impl At) -> bool {
        lua_getmetatable(self, at.slot(self)) != 0
    }

    #[inline]
    pub(crate) fn set_metatable(self, at: impl At) {
        let at = at.slot(self);
        let top = self.held_slot(-1);
        assert!(matches!(self.type_at(top), NIL | TABLE), "a metatable");
        // SAFETY: A table or nil is on the top.
        unsafe { lua_setmetatable(self, at) };
    }

    #[inline]
    pub(crate) fn get_metafield(self, at: impl At, name: &CStr) -> bool {
        luaL_getmetafield(self, at.slot(self), name.into()) != 0
    }

    /// Whether the values are equal, with their metamethod, whose error goes to the caller.
    #[inline]
    pub(crate) fn equal(self, a: impl At, b: impl At) -> bool {
        lua_equal(self, a.slot(self), b.slot(self)) != 0
    }

    #[inline]
    pub(crate) fn raw_equal(self, a: impl At, b: impl At) -> bool {
        lua_rawequal(self, a.slot(self), b.slot(self)) != 0
    }

    #[inline]
    pub(crate) fn obj_len(self, at: impl At) -> usize {
        lua_objlen(self, at.slot(self))
    }

    #[inline]
    pub(crate) fn call(self, nargs: i32, nresults: i32) {
        self.assert_callable(nargs);
        // SAFETY: The frame holds the function and its arguments.
        unsafe { lua_call(self, nargs, nresults.max(ALL_RESULTS)) };
    }

    #[inline]
    pub(crate) fn ref_registry(self, table: impl At) -> i32 {
        let table = self.table_slot(table);
        self.assert_holds(1);
        // SAFETY: A table is in the slot and the value on the top.
        unsafe { luaL_ref(self, table) }
    }

    #[inline]
    pub(crate) fn unref_registry(self, table: impl At, r: i32) {
        // `LUA_NOREF` and `LUA_REFNIL` stand for nothing, whatever is in the slot.
        if r < 0 {
            return;
        }
        let table = self.table_slot(table);
        // SAFETY: A table is in the slot.
        unsafe { luaL_unref(self, table, r) };
    }

    /// Pushes the value that `reference` of the registry stands for.
    #[inline]
    pub(crate) fn push_ref(self, reference: i32) {
        self.raw_geti(Slot::REGISTRY, reference);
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
        self.get_field(Slot::REGISTRY, c"mpack.empty_dict");
    }

    /// Pushes `vim.NIL`.
    #[inline]
    pub(crate) fn push_nil_ref(self) {
        self.get_field(Slot::REGISTRY, c"mpack.NIL");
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
    pub(crate) fn insert(self, at: impl At) {
        let at = self.held_slot(at);
        // SAFETY: The slot is in the frame, which holds a value then.
        unsafe { lua_insert(self, at) };
    }

    #[inline]
    pub(crate) fn remove(self, at: impl At) {
        let at = self.held_slot(at);
        // SAFETY: The slot is in the frame, which holds a value then.
        unsafe { lua_remove(self, at) };
    }

    #[inline]
    pub(crate) fn replace(self, at: impl At) {
        let at = self.held_slot(at);
        // SAFETY: The slot is in the frame, which holds a value then.
        unsafe { lua_replace(self, at) };
    }

    #[inline]
    pub(crate) fn raw_get(self, table: impl At) {
        debug_assert_eq!(self.type_at(table), TABLE);
        // SAFETY: The caller has pushed what the call needs: a table is in the slot and a key on the top.
        unsafe { lua_rawget(self, table.index()) };
    }

    #[inline]
    pub(crate) fn set_table(self, at: impl At) {
        debug_assert!(self.get_top() >= 2);
        // SAFETY: The caller has pushed the key and the value. Any value may be in the slot.
        unsafe { lua_settable(self, at.index()) };
    }

    #[inline]
    pub(crate) fn set_field(self, at: impl At, name: &CStr) {
        debug_assert!(self.get_top() >= 1);
        // SAFETY: The caller has pushed the value. Any value may be in the slot.
        unsafe { lua_setfield(self, at.index(), name.into()) };
    }

    #[inline]
    pub(crate) fn is_number(self, at: impl At) -> bool {
        lua_isnumber(self, at.slot(self)) != 0
    }

    #[inline]
    pub(crate) fn is_string(self, at: impl At) -> bool {
        matches!(self.type_at(at), 3 | 4)
    }

    #[inline]
    pub(crate) fn push_cstr(self, s: &CStr) {
        self.push_bytes(s.to_bytes());
    }

    #[inline]
    pub(crate) fn push_cclosure(self, f: SafeLuaFn, n: i32) {
        if n != 0 {
            self.assert_holds(n);
        }
        // SAFETY: The frame holds the `n` values that the function keeps.
        unsafe { lua_pushcclosure(self, f, n) };
    }

    /// Puts `f` as `name` into the table at the top.
    pub(crate) fn register_fn(self, name: &CStr, f: SafeLuaFn) {
        self.push_cclosure(f, 0);
        self.set_field(-2, name);
    }

    pub(crate) fn register_global(self, name: &CStr, f: SafeLuaFn) {
        self.push_cclosure(f, 0);
        self.set_field(Slot::GLOBALS, name);
    }

    /// Whether the value at `at` is the function `f` of the editor.
    pub(crate) fn is_native(self, at: impl At, f: SafeLuaFn) -> bool {
        lua_tocfunction(self, at.slot(self)).is_some_and(|native| native as usize == f as usize)
    }

    /// Whether the value at `at` is a function that is not written in Lua.
    pub(crate) fn is_c_function(self, at: impl At) -> bool {
        lua_tocfunction(self, at.slot(self)).is_some()
    }

    /// The String at `at` up to its first NUL.
    pub(crate) fn cstr_at(&self, at: impl At) -> &CStr {
        let at = at.slot(*self);
        assert_eq!(self.type_at(at), 4, "a String");
        let text = self.text_at(at).unwrap_or(NO_TEXT);
        CStr::from_bytes_until_nul(text).unwrap_or_default()
    }

    /// The function that runs `level` calls up, 0 for the one that asks.
    pub(crate) fn running(self, level: i32) -> Option<Place> {
        let mut info = DebugInfo::EMPTY;
        if lua_getstack(self, level, &mut info) != 1 {
            return None;
        }
        // SAFETY: `lua_getstack` has just filled `info`: the call that it found still runs.
        let known = unsafe { lua_getinfo(self, c"nSl".into(), &mut info) };
        (known != 0).then(|| info.place())
    }

    /// Takes the function off the top and tells where it is defined.
    pub(crate) fn pop_definition(self) -> Option<Place> {
        assert_eq!(self.type_at(-1), 6, "a function");
        let mut info = DebugInfo::EMPTY;
        // SAFETY: A function is on the top.
        let known = unsafe { lua_getinfo(self, c">S".into(), &mut info) };
        (known != 0).then(|| info.place())
    }

    #[inline]
    pub(crate) fn pcall(self, nargs: i32, nresults: i32, errfunc: i32) -> i32 {
        if late_error_waits() {
            return self.pcall_apart(nargs, nresults, errfunc);
        }
        self.assert_callable(nargs);
        let handler = if errfunc == 0 {
            0
        } else {
            self.held_slot(errfunc).0
        };
        // SAFETY: The frame holds the function, its arguments and the handler.
        unsafe { lua_pcall(self, nargs, nresults.max(ALL_RESULTS), handler) }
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

    /// No error waits here: the one before has raised its own. What a function that is no entry left, as one
    /// that was called by LuaJIT's `ffi`, is not for this one.
    #[inline]
    pub(crate) fn begin_entry(self) {
        if late_error_waits() {
            self.forget_late();
        }
    }

    #[cold]
    #[inline(never)]
    fn forget_late(self) {
        debug_assert!(false, "an error of an earlier call waits");
        super::converter::executor::push_released(self, late_error::take());
        self.pop(1);
    }

    /// The `results` of a function of the editor, or the error that waits for its end.
    #[inline]
    pub(crate) fn end_entry(self, results: i32) -> i32 {
        if late_error_waits() {
            return self.rethrow_error();
        }
        results
    }

    /// Pushes what a call by the editor needs, before its `pcall`. The frames of the editor are
    /// below, also when Lua called the editor: an error raised here has no way out.
    #[inline]
    pub(super) fn set_up_call<R>(self, push: impl FnOnce(Self) -> R) -> R {
        let _scope = SetUpScope::enter(self.as_ptr());
        push(self)
    }

    #[inline]
    pub(crate) fn check_number(self, at: impl At) -> f64 {
        luaL_checknumber(self, self.argument(at))
    }

    #[inline]
    pub(crate) fn check_integer(self, at: impl At) -> isize {
        luaL_checkinteger(self, self.argument(at))
    }

    #[inline]
    pub(crate) fn push_lightuserdata(self, ptr: *mut core::ffi::c_void) {
        lua_pushlightuserdata(self, ptr);
    }

    #[inline]
    pub(crate) fn rethrow_error(self) -> i32 {
        if late_error_waits() {
            super::converter::executor::push_released(self, late_error::take());
        }
        self.assert_holds(1);
        // SAFETY: The error is on the top.
        unsafe { lua_error(self) }
    }

    /// Installs a Lua debug hook (`lua_sethook`) on every instruction, call, return, and line.
    pub(crate) fn set_abort_hook(self, hook: extern "C-unwind" fn(LuaStack<'_>, &HookDebug)) {
        // LUA_MASKCALL (1) | LUA_MASKRET (2) | LUA_MASKLINE (4) | LUA_MASKCOUNT (8)
        const ALL_EVENTS: i32 = 1 | 2 | 4 | 8;
        lua_sethook(self, Some(hook), ALL_EVENTS, 1);
    }

    /// Removes any active Lua debug hook (`lua_sethook(L, NULL, 0, 0)`).
    pub(crate) fn clear_hook(self) {
        lua_sethook(self, None, 0, 0);
    }

    #[inline]
    pub(crate) fn gc_step(self, kib: i32) {
        lua_gc(self, Collect::Step, kib);
    }

    #[inline]
    pub(crate) fn arg_error(self, narg: i32, msg: &CStr) -> i32 {
        luaL_argerror(self, narg, msg.into())
    }

    #[inline]
    pub(crate) fn new_metatable(self, name: &CStr) -> bool {
        luaL_newmetatable(self, name.into()) != 0
    }

    #[inline]
    pub(crate) fn new_userdata(self, size: usize) -> *mut core::ffi::c_void {
        lua_newuserdata(self, size)
    }

    #[inline]
    pub(crate) fn check_udata(self, at: impl At, name: &CStr) -> *mut core::ffi::c_void {
        luaL_checkudata(self, self.argument(at), name.into())
    }

    #[inline]
    pub(crate) fn to_userdata(self, at: impl At) -> *mut core::ffi::c_void {
        lua_touserdata(self, at.slot(self))
    }

    #[inline]
    pub(crate) fn to_pointer(self, at: impl At) -> *const core::ffi::c_void {
        lua_topointer(self, at.slot(self))
    }

    #[inline]
    pub(crate) fn push_where(self, level: i32) {
        luaL_where(self, level);
    }

    #[inline]
    pub(crate) fn concat(self, n: i32) {
        self.assert_holds(n);
        // SAFETY: The frame holds `n` values.
        unsafe { lua_concat(self, n) };
    }

    /// Dumps the Lua function at `index` into bytecode bytes via `lua_dump`.
    pub(crate) fn dump_function(self, index: impl At) -> Result<Vec<u8>, ()> {
        unsafe extern "C" fn dump_writer(
            _: LuaStack<'_>,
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
        // SAFETY: The function to dump is on the top, and `dump_writer` gets the vector back.
        let ret = unsafe { lua_dump(self, dump_writer, (&raw mut bytes).cast()) };
        self.pop(1);
        if ret != 0 { Err(()) } else { Ok(bytes) }
    }

    /// Borrows the raw byte slice of a full Lua userdata at `at`, or `None` if null or empty.
    #[inline]
    pub(crate) fn userdata_bytes(&self, at: impl At) -> Option<&[u8]> {
        let at = at.slot(*self);
        let ptr = self.to_userdata(at);
        let len = self.obj_len(at);
        if ptr.is_null() || len == 0 {
            return None;
        }
        // SAFETY: `ptr` is a live full userdata of `len` bytes: a light one has the length 0.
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
    pub(crate) fn copy_fenv(self, from: impl At, to: impl At) {
        self.get_fenv(from);
        self.pop_fenv(to);
    }

    /// Takes the table off the top and makes it the environment of the value at `at`.
    pub(crate) fn pop_fenv(self, at: impl At) {
        let at = at.slot(self);
        assert_eq!(self.type_at(-1), TABLE, "an environment");
        // SAFETY: A table is on the top.
        unsafe { lua_setfenv(self, at) };
    }

    /// Pushes the environment of the value at `at`; nil when it has none.
    pub(crate) fn get_fenv(self, at: impl At) {
        lua_getfenv(self, at.slot(self));
    }

    /// The address of the full userdata of exactly `size_of::<T>()` bytes at `at`.
    #[inline]
    fn sized_userdata<T: Copy>(self, at: impl At) -> Option<NonNull<T>> {
        let at = at.slot(self);
        let place = NonNull::new(self.to_userdata(at).cast::<T>())?;
        (self.obj_len(at) == size_of::<T>()).then_some(place)
    }

    /// Writes `val` into the userdata at `at`; false when it has another size.
    #[inline]
    pub(crate) fn write_copy_userdata<T: Copy>(self, at: impl At, val: T) -> bool {
        let Some(place) = self.sized_userdata(at) else {
            return false;
        };
        // SAFETY: `place` is a full userdata of exactly `size_of::<T>()` bytes, on the stack.
        unsafe { place.write_unaligned(val) };
        true
    }

    /// Reads a `Copy` value from the userdata at `at`; `None` when it has another size.
    #[inline]
    pub(crate) fn read_copy_userdata<T: Copy>(self, at: impl At) -> Option<T> {
        let place = self.sized_userdata::<T>(at)?;
        // SAFETY: `place` is a full userdata of exactly `size_of::<T>()` bytes, on the stack.
        Some(unsafe { place.read_unaligned() })
    }

    /// Allocates a Lua userdata holding a `Box<T>` pointer and attaches registry metatable `meta`.
    /// The metatable is attached before storing the pointer so a Lua error cannot leak `val`.
    pub(crate) fn push_boxed<T>(self, val: T, meta: &CStr) {
        self.push_copy_userdata(Box::into_raw(Box::new(val)));
        self.get_field(Slot::REGISTRY, meta);
        self.set_metatable(-2);
    }

    /// Takes ownership of a `Box<T>` stored in userdata `at` (validated against `meta`),
    /// nulling the userdata slot to prevent double-free on subsequent `__gc` or method calls.
    pub(crate) fn take_boxed<T>(self, at: impl At, meta: &CStr) -> Option<Box<T>> {
        let ud = self.check_udata(at, meta).cast::<*mut T>();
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

    /// Borrows a shared `&T` stored in userdata `at` (validated against `meta`) for the duration of `f`.
    /// Returns `None` if the userdata has already been finalized/taken.
    pub(crate) fn with_boxed_ref<T, R>(
        self,
        at: impl At,
        meta: &CStr,
        f: impl FnOnce(&T) -> R,
    ) -> Option<R> {
        self.with_boxed_mut(at, meta, |val| f(val))
    }

    /// Borrows the `T` stored in userdata `at` (validated against `meta`) for the duration of `f`.
    /// Returns `None` if the userdata has already been finalized/taken.
    pub(crate) fn with_boxed_mut<T, R>(
        self,
        at: impl At,
        meta: &CStr,
        f: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        let ud = self.check_udata(at, meta).cast::<*mut T>();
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
    pub(crate) fn load_buffer_opt(self, buf: &[u8], name: Option<&CStr>) -> i32 {
        // SAFETY: `buf` is valid for `buf.len()` during the call.
        unsafe { luaL_loadbuffer(self, buf.as_ptr(), buf.len(), name.map(Into::into)) }
    }

    #[inline]
    pub(crate) fn load_buffer(self, buf: &[u8], name: &CStr) -> i32 {
        self.load_buffer_opt(buf, Some(name))
    }

    /// Formats and raises Neovim's `E5560` fast-event context error via `lua_error`.
    #[cold]
    #[inline(never)]
    pub(crate) fn raise_fast_api_disabled(self, name: impl AsRef<[u8]>) -> ! {
        let msg = format_fast_api_disabled(name.as_ref());
        drop(name);
        self.raise_error(msg);
    }

    /// Registers safe `LuaStack` functions onto the table at top of stack.
    #[inline]
    pub(crate) fn register_fns(self, funcs: &[(&CStr, SafeLuaFn)]) {
        for &(name, func) in funcs {
            self.push_cclosure(func, 0);
            self.set_field(-2, name);
        }
    }

    #[inline]
    pub(crate) fn ty(self, at: impl At) -> i32 {
        self.type_at(at)
    }

    #[inline]
    pub(crate) fn int(self, at: impl At) -> i64 {
        self.to_integer(at) as i64
    }

    #[inline]
    pub(crate) fn bool(self, at: impl At) -> bool {
        self.to_bool(at)
    }

    pub(crate) fn bytes(self, at: impl At) -> Option<Vec<u8>> {
        let at = at.slot(self);
        if self.type_at(at) != 4 {
            return None;
        }
        Some(self.bytes_at(at).to_vec())
    }

    pub(crate) fn str(self, at: impl At) -> Option<String> {
        self.bytes(at)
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

    pub(crate) fn table_str(self, at: impl At, key: &CStr) -> Option<String> {
        self.get_field(at, key);
        let val = self.str(-1);
        self.pop(1);
        val
    }

    pub(crate) fn table_bool(self, at: impl At, key: &CStr, default: bool) -> bool {
        self.get_field(at, key);
        let val = if self.type_at(-1) == 1 {
            self.to_bool(-1)
        } else {
            default
        };
        self.pop(1);
        val
    }

    pub(crate) fn table_int(self, at: impl At, key: &CStr) -> Option<i64> {
        self.get_field(at, key);
        let val = if self.type_at(-1) == 3 {
            Some(self.int(-1))
        } else {
            None
        };
        self.pop(1);
        val
    }

    pub(crate) fn set_bytes_field(self, key: &CStr, val: &[u8]) {
        self.push_bytes(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_str_field(self, key: &CStr, val: &str) {
        self.push_str(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_int_field(self, key: &CStr, val: i64) {
        self.push_int(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_bool_field(self, key: &CStr, val: bool) {
        self.push_bool(val);
        self.set_field(-2, key);
    }

    /// Registers a subtable `vim.rvim.<subtable>` with safe `SafeLuaFn` callbacks
    /// on the `vim` table at the top of the Lua stack.
    pub(crate) fn register_rvim_safe_subtable(self, subtable: &CStr, fns: &[(&CStr, SafeLuaFn)]) {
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

/// Linear FFI token for a LuaJIT state owned by [`OwnedLuaState`]; passed to `lua_close` once.
#[repr(transparent)]
pub(super) struct ClosingLuaState(LuaStack<'static>);

const _: () = assert!(size_of::<Option<ClosingLuaState>>() == size_of::<*mut State>());

/// A LuaJIT state of its own. It is closed with its owner, and no [`LuaStack`] outlives it.
pub(crate) struct OwnedLuaState(Option<ClosingLuaState>);

impl OwnedLuaState {
    /// `None` when there is no memory.
    pub(crate) fn try_new() -> Option<Self> {
        luaL_newstate().map(|state| Self(Some(state)))
    }

    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::try_new().expect("luaL_newstate failed")
    }

    pub(crate) fn open_libs(&self) {
        luaL_openlibs(self.stack());
    }

    pub(crate) fn stack(&self) -> LuaStack<'_> {
        self.0.as_ref().expect("live OwnedLuaState").0
    }

    /// The state for an owner in C. Nobody closes it here.
    pub(crate) fn into_raw(mut self) -> *mut State {
        self.0.take().expect("live OwnedLuaState").0.as_ptr()
    }

    /// Loads and runs a Lua chunk in protected mode, returning any load or runtime error message.
    #[cfg(test)]
    pub(crate) fn eval(&self, chunk: &[u8], name: &CStr) -> Result<(), String> {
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
        if let Some(state) = self.0.take() {
            lua_close(state);
        }
    }
}

/// Pure Safe Rust formatter for Neovim's `E5560` fast-event error message.
pub(crate) fn format_fast_api_disabled(name: &[u8]) -> Vec<u8> {
    [
        b"E5560: ",
        name,
        b" must not be called in a fast event context",
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, size_of};

    #[test]
    fn format_fast_api_disabled_matches_upstream_message() {
        assert_eq!(
            format_fast_api_disabled(b"vim.wait"),
            b"E5560: vim.wait must not be called in a fast event context"
        );
        assert_eq!(
            format_fast_api_disabled(b"rpc\xffrequest"),
            b"E5560: rpc\xffrequest must not be called in a fast event context"
        );
    }

    #[test]
    fn lua_stack_is_pointer_sized_transparent_abi() {
        assert_eq!(size_of::<LuaStack>(), size_of::<*mut State>());
        assert_eq!(align_of::<LuaStack>(), align_of::<*mut State>());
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

    #[test]
    fn an_index_below_the_frame_reads_nil() {
        let vm = OwnedLuaState::new();
        let lua = vm.stack();
        assert_eq!(lua.type_at(-1), NIL);
        assert_eq!(lua.type_at(0), NIL);
        lua.pop(1);
        assert_eq!(lua.get_top(), 0);
        lua.push_integer(7);
        lua.push_cstr(c"x");
        assert_eq!((lua.to_integer(-2), lua.bytes_at(-1)), (7, &b"x"[..]));
        assert_eq!(lua.type_at(-3), NIL);
        assert_eq!(lua.type_at(3), NIL);
        let top = lua.top_slot();
        assert_eq!(top, Slot(2));
        assert_eq!(
            (top.below(1), top.below(9), top.above(1)),
            (Slot(1), Slot(1), Slot(3))
        );
        assert_eq!(Slot::REGISTRY.above(10000), Slot(1));
        lua.set_top(-2);
        assert_eq!(lua.get_top(), 1);
        lua.cut(Slot(1));
        assert_eq!(lua.get_top(), 0);
    }

    #[test]
    fn no_reference_is_let_go_without_a_table() {
        let vm = OwnedLuaState::new();
        vm.stack().push_nil();
        vm.stack().unref_registry(-1, -2);
        assert_eq!(vm.stack().get_top(), 1);
    }

    #[test]
    #[should_panic(expected = "a function and its arguments")]
    fn a_call_needs_its_arguments_on_the_stack() {
        let vm = OwnedLuaState::new();
        vm.stack().push_nil();
        vm.stack().call(1, 0);
    }
}
