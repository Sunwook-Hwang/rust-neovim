//! Vimscript sourcing and function frames share the editor execution stack.
pub(crate) mod autoload;
pub(crate) use autoload::reovim_autoload_name;
pub use autoload::reovim_free_autoload_scriptnames;
mod build;
pub mod cache;
pub mod commands;
pub(crate) mod complete;
pub(crate) mod defaults;
pub(crate) mod engine;
pub mod lines;
pub(crate) mod reader;
mod script_bytes;
pub(crate) use commands::reovim_do_source_str;
pub use defaults::reovim_get_lib_dir;
mod insert;
pub mod named;
pub mod pack;
pub(crate) mod script_info;
pub(crate) mod scripts;
pub use scripts::reovim_free_scriptnames;
pub mod retired;
pub(crate) mod search;
pub(crate) mod source;
use crate::{
    allocation::{xmemdupz, xstrdup},
    garray::ga_grow,
    options::{field, load},
    value::{
        self, List, TypedPayload, Value,
        {abi_types::ScriptContext, expr_types::StackEntry},
    },
};
pub use cache::reovim_runtime_search_path_validate;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use retired::{exestack, script_items};
pub(crate) use source::reovim_do_in_runtimepath;
#[repr(C)]
pub(super) struct Fields {
    pub(super) name: usize,
    pub(super) expanded: usize,
    pub(super) name_length: usize,
    pub(super) function_context: usize,
    pub(super) autocmd_context: usize,
    pub(super) script_name: usize,
}
/// `&IObuff`
const IOBUFF: *mut u8 = crate::startup::globals_retired::IObuff.get().cast();
/// `&NameBuff`
const NAMEBUFF: *mut u8 = crate::startup::globals_retired::NameBuff.get().cast();
/// `&cmdmod`
const CMDMOD: *const [u64; 16] = crate::startup::globals_retired::cmdmod
    .get()
    .cast_const()
    .cast();

fn push(kind: i32, name: *mut u8, line: i32, reserve: i32) -> *mut StackEntry {
    // SAFETY: Main-thread mutation of global `exestack`.
    unsafe {
        ga_grow(exestack.get(), reserve);
        let slot = (*exestack.get())
            .data
            .cast::<StackEntry>()
            .add((*exestack.get()).len as usize);
        slot.write(StackEntry {
            line,
            name,
            kind,
            info: ptr::null_mut(),
        });
        (*exestack.get()).len += 1;
        slot
    }
}
pub(crate) fn reovim_estack_init() {
    push(0, ptr::null_mut(), 0, 10);
}
pub(crate) fn reovim_estack_push(kind: i32, name: *mut u8, line: i32) -> *mut StackEntry {
    push(kind, name, line, 1)
}
pub(crate) fn reovim_estack_push_ufunc(function: *mut c_void, line: i32) {
    // SAFETY: `function` points to a valid `ufunc_T` on the main thread.
    unsafe {
        let h = retired::stack_fields();
        let expanded = load::<*mut u8>(function, h.expanded);
        let entry = push(
            2,
            if expanded.is_null() {
                field(function, h.name)
            } else {
                expanded
            },
            line,
            1,
        );
        (*entry).info = function;
    }
}
pub(crate) fn reovim_estack_pop() {
    // SAFETY: Main-thread pop from global `exestack`.
    unsafe {
        if (*exestack.get()).len > 1 {
            (*exestack.get()).len -= 1;
        }
    }
}

fn context(entry: StackEntry) -> ScriptContext {
    let h = retired::stack_fields();
    // SAFETY: `entry.info` points to a valid `ufunc_T` or `ActiveCommand` for kinds 2 and 3.
    unsafe {
        load(
            entry.info,
            if entry.kind == 2 {
                h.function_context
            } else {
                h.autocmd_context
            },
        )
    }
}

pub(crate) fn reovim_estack_sfile(which: i32) -> *mut u8 {
    // SAFETY: `exestack` is initialized with at least one entry on the main thread.
    unsafe {
        let entries = core::slice::from_raw_parts(
            (*exestack.get()).data.cast::<StackEntry>(),
            (*exestack.get()).len as usize,
        );
        let last = entries.last().unwrap();
        if which == 1 && last.kind != 2 {
            return if last.name.is_null() {
                ptr::null_mut()
            } else {
                xstrdup(last.name)
            };
        }
        if which == 3 {
            for &entry in entries.iter().rev() {
                let name = match entry.kind {
                    2 | 3 => {
                        let sid = context(entry).id;
                        if sid <= 0 {
                            return ptr::null_mut();
                        }
                        let script = *(*script_items.get())
                            .data
                            .cast::<*mut c_void>()
                            .add(sid as usize - 1);
                        load(script, retired::stack_fields().script_name)
                    }
                    1 => entry.name,
                    _ => continue,
                };
                return xstrdup(name);
            }
            return ptr::null_mut();
        }
        let mut text = Vec::new();
        let mut previous = 1;
        let mut named = false;
        for (i, entry) in entries.iter().enumerate() {
            if entry.name.is_null() {
                continue;
            }
            named = true;
            if previous != entry.kind {
                match entry.kind {
                    1 => text.extend_from_slice(b"script "),
                    2 => text.extend_from_slice(b"function "),
                    _ => {}
                }
                previous = entry.kind;
            }
            text.extend_from_slice(CStr::from_ptr(entry.name.cast()).to_bytes());
            let bottom = i + 1 == entries.len();
            if (!bottom || which == 2) && entry.line != 0 {
                text.extend_from_slice(format!("[{}]", entry.line).as_bytes());
            }
            if !bottom {
                text.extend_from_slice(b"..");
            }
        }
        if !named {
            return ptr::null_mut();
        }
        xmemdupz(text.as_ptr().cast(), text.len()).cast()
    }
}

fn reovim_stacktrace_push_item(
    list: &mut List,
    function_name: Option<&[u8]>,
    event: Option<&CStr>,
    line: i32,
    file: Option<&CStr>,
) {
    let Some(d) = value::Dict::alloc_with_lock(2) else {
        return;
    };
    if let Some(name) = function_name {
        let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let name = &name[..end];
        if d.add_owned(
            b"funcref",
            Value::new(TypedPayload::Func(value::duplicate_bytes(name))),
        ) != 0
            && let Ok(cstr) = std::ffi::CString::new(name)
        {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_ref(&cstr);
        }
    }
    if let Some(event) = event {
        d.add_allocated_string(b"event", value::duplicate_bytes(event.to_bytes()));
    }
    d.add_number(b"lnum", i64::from(line));
    d.add_allocated_string(
        b"filepath",
        file.map_or(ptr::null_mut(), |s| value::duplicate_bytes(s.to_bytes())),
    );
    let tv = Value::with_lock(TypedPayload::Dict(d), 1);
    list.append_clone(&tv);
}

fn build_stacktrace() -> Option<&'static mut List> {
    // SAFETY: `exestack` is valid on the main thread.
    unsafe {
        let entries = core::slice::from_raw_parts(
            (*exestack.get()).data.cast::<StackEntry>(),
            (*exestack.get()).len as usize,
        );
        let list = List::alloc_new(entries.len() as isize)?;
        for &entry in entries {
            match entry.kind {
                1 => reovim_stacktrace_push_item(
                    list,
                    None,
                    None,
                    entry.line,
                    (!entry.name.is_null()).then(|| CStr::from_ptr(entry.name.cast())),
                ),
                2 | 3 => {
                    let ctx = context(entry);
                    let path = if ctx.id > 0 {
                        let p = scripts::reovim_get_scriptname(ctx, ptr::null_mut());
                        (!p.is_null()).then(|| CStr::from_ptr(p.cast()))
                    } else {
                        Some(c"")
                    };
                    let (function_name, event) = if entry.kind == 2 {
                        let h = retired::stack_fields();
                        (
                            Some(core::slice::from_raw_parts(
                                field(entry.info, h.name),
                                load(entry.info, h.name_length),
                            )),
                            None,
                        )
                    } else {
                        (
                            None,
                            (!entry.name.is_null()).then(|| CStr::from_ptr(entry.name.cast())),
                        )
                    };
                    reovim_stacktrace_push_item(
                        list,
                        function_name,
                        event,
                        entry.line + ctx.line,
                        path,
                    );
                }
                _ => {}
            }
        }
        Some(list)
    }
}

pub(crate) fn reovim_stacktrace_create() -> *mut List {
    build_stacktrace().map_or(ptr::null_mut(), |list| list)
}

pub fn reovim_f_getstacktrace(result: &mut Value) {
    if let Some(list) = build_stacktrace() {
        list.refs = list.refs.wrapping_add(1);
        result.set_payload(TypedPayload::List(list));
    }
}
