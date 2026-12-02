//! Expression-evaluator data types that lower layers (state) read or build.
//! The evaluator itself is in `reovim_expr::value::expression`.
#![allow(non_upper_case_globals)]
use crate::value::*;
use core::ffi::c_void;
use core::ptr;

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
    pub item: *mut ListItem,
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalArg {
    pub flags: i32,
    pub getline: Option<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
    pub cookie: *mut c_void,
    pub tofree: *mut u8,
}

impl EvalArg {
    pub const fn parsing() -> Self {
        Self {
            flags: 0,
            getline: None,
            cookie: ptr::null_mut(),
            tofree: ptr::null_mut(),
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

#[repr(C)]
pub struct Partial {
    pub refs: i32,
    pub copy_id: i32,
    pub name: *mut u8,
    pub func: *mut c_void,
    pub auto: bool,
    pub argc: i32,
    pub argv: *mut Value,
    pub dict: *mut Dict,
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

#[repr(C)]
pub struct Function {
    pub varargs: i32,
    pub flags: i32,
    pub calls: i32,
    pub cleared: bool,
    pub args: GArray,
    pub defaults: GArray,
    pub lines: GArray,
    pub profiling: i32,
    pub profile_initialized: i32,
    pub lua_ref: i32,
    pub time_count: i32,
    pub time_total: u64,
    pub time_self: u64,
    pub time_children: u64,
    pub line_count: *mut i32,
    pub line_total: *mut u64,
    pub line_self: *mut u64,
    pub line_start: u64,
    pub line_children: u64,
    pub line_wait: u64,
    pub line_index: i32,
    pub line_executed: i32,
    pub script: crate::value::abi_types::ScriptContext,
    pub refs: i32,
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
    pub line: i32,
    pub returned: i32,
    pub fixed: [FixedItem<21>; 12],
    pub locals: Dict,
    pub local_scope: FixedItem<1>,
    pub args: Dict,
    pub arg_scope: FixedItem<1>,
    pub varargs: List,
    pub arg_items: [ListItem; 20],
    pub result: *mut Value,
    pub breakpoint: i32,
    pub debug_tick: i32,
    pub level: i32,
    pub defer: GArray,
    pub profile_child: u64,
    pub caller: *mut Call,
    pub refs: i32,
    pub copy_id: i32,
    pub functions: GArray,
}

pub const FC_STEEL_REF: i32 = 0x1000;

pub const FC_NATIVE_REF: i32 = 0x2000;

impl Function {
    pub fn script_ref(&self) -> Option<(crate::script::ScriptEngine, i32)> {
        use crate::script::ScriptEngine;
        let engine = match self.flags & (FC_STEEL_REF | FC_NATIVE_REF) {
            FC_STEEL_REF => ScriptEngine::Steel,
            FC_NATIVE_REF => ScriptEngine::Native,
            _ => return None,
        };
        Some((engine, self.lua_ref))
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
