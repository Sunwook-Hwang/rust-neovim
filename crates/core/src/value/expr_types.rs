//! Expression-evaluator data types that lower layers (state) read or build.
//! The evaluator itself is in `reovim_expr::value::expression`.
#![allow(non_upper_case_globals)]
use crate::value::function::PartialFunction;
use crate::value::*;
use core::cell::Cell;
use core::ffi::{CStr, c_void};
use core::ptr;
use std::ffi::CString;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConversionDict {
    pub dict: *mut Dict,
    pub location: *mut *mut Dict,
    pub slot: *mut HashItem,
    pub todo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConversionList {
    pub list: *mut List,
    /// The index of the next value.
    pub at: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConversionPartial {
    pub stage: i32,
    pub partial: *mut Partial,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConversionArguments {
    pub argument: *mut Value,
    pub argv: *mut Value,
    pub todo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union ConversionPayload {
    pub dict: ConversionDict,
    pub list: ConversionList,
    pub partial: ConversionPartial,
    pub arguments: ConversionArguments,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConversionValue {
    pub kind: i32,
    pub value: *mut Value,
    pub copy_id: i32,
    pub data: ConversionPayload,
}

/// How an expression is read. A command is complete when its expression is: nothing asks for more
/// lines.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalArg {
    /// 1: evaluate it, 0: only parse it.
    pub flags: i32,
}

impl EvalArg {
    pub const fn parsing() -> Self {
        Self { flags: 0 }
    }

    /// For the expression of a command, which is only parsed when the command is skipped.
    pub const fn for_command(skip: bool) -> Self {
        Self {
            flags: !skip as i32,
        }
    }
}

#[repr(C)]
pub struct FuncExec {
    pub argv_func: Option<unsafe extern "C" fn(i32, *mut Value, i32, *mut c_void) -> i32>,
    pub firstline: i32,
    pub lastline: i32,
    pub doesrange: *mut bool,
    pub evaluate: bool,
    pub partial: *mut Partial,
    pub selfdict: *mut Dict,
    pub basetv: *mut Value,
    pub found_var: bool,
}

impl FuncExec {
    pub const fn evaluated() -> Self {
        Self {
            argv_func: None,
            firstline: 0,
            lastline: 0,
            doesrange: ptr::null_mut(),
            evaluate: true,
            partial: ptr::null_mut(),
            selfdict: ptr::null_mut(),
            basetv: ptr::null_mut(),
            found_var: false,
        }
    }
}

/// A function with the arguments and the dictionary that a call of it gets.
#[repr(C)]
pub struct Partial {
    pub refs: Cell<i32>,
    pub copy_id: Cell<i32>,
    pub function: PartialFunction,
    /// The dictionary was bound when the function was read from it, not by the script.
    pub auto: bool,
    /// What a call has before its own arguments.
    pub args: Vec<Value>,
    pub dict: Option<owned::OwnedDict>,
}

impl Partial {
    /// A partial with one reference that binds nothing yet.
    pub const fn new(function: PartialFunction) -> Self {
        Self {
            refs: Cell::new(1),
            copy_id: Cell::new(0),
            function,
            auto: false,
            args: Vec::new(),
            dict: None,
        }
    }

    /// The name of the function that this calls.
    pub fn name(&self) -> &CStr {
        match &self.function {
            PartialFunction::Named(name) => name.as_cstr(),
            PartialFunction::Bound(function) => function.name(),
        }
    }
}

impl owned::Counted for Partial {
    #[inline]
    fn count(&mut self) -> &Cell<i32> {
        &self.refs
    }

    #[inline]
    fn dispose(&'static mut self) {
        // SAFETY: every partial is made as a box, and nothing refers to this one any more.
        drop(unsafe { Box::from_raw(self) });
    }
}

impl owned::Container for Partial {
    #[inline]
    fn payload(container: *mut Self) -> TypedPayload {
        TypedPayload::Partial(container)
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        self.args.iter_mut().for_each(Value::clear);
        self.dict = None;
    }
}

impl From<Partial> for Value {
    /// The value has the one reference to the partial.
    fn from(partial: Partial) -> Self {
        Self::new(TypedPayload::Partial(Box::into_raw(Box::new(partial))))
    }
}

#[repr(C)]
pub struct DictWatcher {
    pub callback: Callback,
    pub pattern: *mut u8,
    pub len: usize,
    pub node: Queue,
    pub busy: bool,
    pub needs_free: bool,
}

#[derive(Clone, Copy, Default)]
pub struct LineProfile {
    pub count: i32,
    pub total: u64,
    /// The time without that of the functions called from the line.
    pub own: u64,
}

#[repr(C)]
pub struct Function {
    pub varargs: i32,
    pub flags: i32,
    pub calls: i32,
    pub cleared: bool,
    pub args: Vec<CString>,
    /// The expressions of the last arguments, which a call can leave out.
    pub defaults: Vec<CString>,
    /// The body. A line that took in the ones that continue it has a `None` for each of them.
    pub lines: Vec<Option<CString>>,
    pub profiling: i32,
    pub profile_initialized: i32,
    pub lua_ref: i32,
    pub time_count: i32,
    pub time_total: u64,
    pub time_self: u64,
    pub time_children: u64,
    /// What the profiler counted for each line. Empty in a function that it does not follow.
    pub line_profile: Vec<LineProfile>,
    pub line_start: u64,
    pub line_children: u64,
    pub line_wait: u64,
    pub line_index: i32,
    pub line_executed: i32,
    pub script: crate::value::abi_types::ScriptContext,
    pub refs: Cell<i32>,
    pub scoped: *mut Call,
    pub expanded_name: *mut u8,
    pub name_len: usize,
    pub name: [u8; 0],
}

#[repr(C)]
pub struct FixedItem<const N: usize> {
    pub value: Value,
    pub flags: u8,
    pub key: [u8; N],
}

#[repr(C)]
pub struct Call {
    pub function: *mut Function,
    pub fixed: [FixedItem<21>; 12],
    pub locals: Dict,
    pub local_scope: FixedItem<1>,
    pub args: Dict,
    pub arg_scope: FixedItem<1>,
    pub varargs: List,
    pub result: *mut Value,
    pub state: reovim_base::line_source::BodyState,
    pub defer: Vec<Deferred>,
    pub profile_child: u64,
    pub caller: *mut Call,
    pub refs: i32,
    pub copy_id: i32,
    /// The closures whose `scoped` is this call. They count in `refs`.
    pub functions: Vec<*mut Function>,
}

/// What `:defer` runs at the end of a call.
pub struct Deferred {
    pub name: CString,
    /// The first `count` are set; a builtin function writes an end mark behind them.
    pub args: [Value; 21],
    pub count: i32,
}

pub const FC_NATIVE_REF: i32 = 0x2000;

impl Function {
    pub fn script_ref(&self) -> Option<(crate::script::ScriptEngine, i32)> {
        use crate::script::ScriptEngine;
        (self.flags & FC_NATIVE_REF != 0).then_some((ScriptEngine::Native, self.lua_ref))
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StackEntry {
    pub line: i32,
    pub name: *mut u8,
    pub kind: i32,
    pub info: *mut c_void,
}

pub struct Event {
    pub kind: i32,
    pub value: *mut Value,
    pub bytes: *const u8,
    pub length: usize,
    pub number: i64,
    pub unsigned_number: u64,
    pub floating: f64,
    pub container: *const c_void,
    pub container_kind: i32,
    pub prefix: *const u8,
}

impl Event {
    pub fn new(kind: i32, value: *mut Value) -> Self {
        Self {
            kind,
            value,
            bytes: ptr::null(),
            length: 0,
            number: 0,
            unsigned_number: 0,
            floating: 0.,
            container: ptr::null(),
            container_kind: 0,
            prefix: c"".as_ptr().cast(),
        }
    }
}

#[repr(C)]
pub struct SavedCall {
    pub top: *mut Call,
    pub next: *mut SavedCall,
}
