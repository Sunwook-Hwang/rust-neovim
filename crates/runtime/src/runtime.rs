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
        self, List, Payload, Value,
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
/// `&p_enc`
const P_ENC: *const *mut u8 = crate::startup::globals_retired::p_enc
    .get()
    .cast_const()
    .cast();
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
    // SAFETY: `list` is valid and `reovim_tv_dict_*` / `reovim_tv_list_append_tv` operate on main-thread `Dict`/`List`.
    unsafe {
        let d = value::reovim_tv_dict_alloc_lock(2);
        if let Some(name) = function_name {
            value::reovim_tv_dict_add_func(
                d,
                c"funcref".as_ptr().cast(),
                7,
                name.as_ptr(),
                name.len(),
            );
        }
        if let Some(event) = event {
            value::reovim_tv_dict_add_str_len(
                d,
                c"event".as_ptr().cast(),
                5,
                event.as_ptr().cast(),
                -1,
            );
        }
        value::reovim_tv_dict_add_nr(d, c"lnum".as_ptr().cast(), 4, i64::from(line));
        value::reovim_tv_dict_add_str_len(
            d,
            c"filepath".as_ptr().cast(),
            8,
            file.map_or(ptr::null(), |s| s.as_ptr().cast()),
            -1,
        );
        let tv = Value {
            kind: 5,
            lock: 1,
            data: Payload { dict: d },
        };
        value::reovim_tv_list_append_tv(list, &tv);
    }
}

pub(crate) fn reovim_stacktrace_create() -> *mut List {
    // SAFETY: `exestack` is valid on the main thread.
    unsafe {
        let list = value::reovim_tv_list_alloc((*exestack.get()).len as isize);
        let mut idx = 0;
        while idx < (*exestack.get()).len {
            let entry = *(*exestack.get())
                .data
                .cast::<StackEntry>()
                .add(idx as usize);
            match entry.kind {
                1 => reovim_stacktrace_push_item(
                    &mut *list,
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
                        &mut *list,
                        function_name,
                        event,
                        entry.line + ctx.line,
                        path,
                    );
                }
                _ => {}
            }
            idx += 1;
        }
        list
    }
}
pub(super) fn reovim_f_getstacktrace(result: &mut Value) {
    // SAFETY: `result` points to a valid output `Value`.
    unsafe {
        value::headers::reovim_header_list_result(result, reovim_stacktrace_create());
    }
}
