//! Vimscript sourcing and function frames share the editor execution stack.
mod autoload;
pub(crate) use autoload::{reovim_autoload_name, reovim_free_autoload_scriptnames};
mod build;
pub(crate) mod cache;
pub(crate) mod commands;
mod complete;
mod defaults;
pub(crate) mod engine;
pub(crate) mod lines;
pub(crate) mod reader;
pub(crate) use commands::reovim_do_source_str;
pub(crate) use defaults::reovim_get_lib_dir;
mod insert;
pub(crate) mod named;
pub(crate) mod pack;
mod script_info;
mod scripts;
pub(crate) use scripts::reovim_free_scriptnames;
pub(crate) mod retired;
mod search;
mod source;
pub(crate) mod steel_loader;
use crate::value::typval_retired::reovim_value_host;
use crate::{
    allocation::{xmemdupz, xstrdup},
    garray::ga_grow,
    options::{field, load},
    value::{
        self, List, Payload, Value,
        expression::evaluator::{parser::ScriptContext, provider::StackEntry},
    },
};
pub(crate) use cache::reovim_runtime_search_path_validate;
pub(crate) use commands::input_buffer_host;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
pub(crate) use pack::startup_host;
pub(crate) use reader::os_input_host;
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
pub(crate) use crate::ffi::libc_ext::{fdopen, fgets};
/// `&IObuff`
const IOBUFF: *mut u8 = (&raw mut crate::startup::globals_retired::IObuff).cast();
/// `&NameBuff`
const NAMEBUFF: *mut u8 = (&raw mut crate::startup::globals_retired::NameBuff).cast();
/// `&p_enc`
const P_ENC: *const *mut u8 = (&raw const crate::startup::globals_retired::p_enc).cast();
/// `&cmdmod`
const CMDMOD: *const [u64; 16] = (&raw const crate::startup::globals_retired::cmdmod).cast();
unsafe fn add_win_cmd_modifiers(
    buf: *mut u8,
    cmod: *const crate::command::dispatch::NativeModifiers,
    multi_mods: *mut bool,
) -> usize {
    unsafe {
        crate::completion::user_context::usercmd_retired::add_win_cmd_modifiers(
            buf,
            cmod.cast(),
            multi_mods,
        )
    }
}
unsafe fn time_msg(mesg: *const u8, start: *const c_void) {
    unsafe { crate::profile_retired::time_msg(mesg, start.cast()) }
}

unsafe fn push(kind: i32, name: *mut u8, line: i32, reserve: i32) -> *mut StackEntry {
    unsafe {
        ga_grow(&raw mut exestack, reserve);
        let slot = exestack
            .data
            .cast::<StackEntry>()
            .add(exestack.len as usize);
        slot.write(StackEntry {
            line,
            name,
            kind,
            info: ptr::null_mut(),
        });
        exestack.len += 1;
        slot
    }
}
unsafe extern "C" fn reovim_estack_init() {
    unsafe {
        push(0, ptr::null_mut(), 0, 10);
    }
}
pub(crate) unsafe extern "C" fn reovim_estack_push(
    kind: i32,
    name: *mut u8,
    line: i32,
) -> *mut StackEntry {
    unsafe { push(kind, name, line, 1) }
}
unsafe extern "C" fn reovim_estack_push_ufunc(function: *mut c_void, line: i32) {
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
pub(crate) unsafe extern "C" fn reovim_estack_pop() {
    unsafe {
        if exestack.len > 1 {
            exestack.len -= 1;
        }
    }
}

unsafe fn context(entry: StackEntry) -> ScriptContext {
    let h = retired::stack_fields();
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

unsafe extern "C" fn reovim_estack_sfile(which: i32) -> *mut u8 {
    unsafe {
        let entries =
            core::slice::from_raw_parts(exestack.data.cast::<StackEntry>(), exestack.len as usize);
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
                        let script = *script_items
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

unsafe extern "C" fn reovim_stacktrace_push_item(
    list: *mut List,
    function: *mut c_void,
    event: *const u8,
    line: i32,
    file: *const u8,
) {
    unsafe {
        let v = &raw const reovim_value_host;
        let d = value::reovim_tv_dict_alloc_lock(v, 2);
        if !function.is_null() {
            let h = retired::stack_fields();
            value::reovim_tv_dict_add_func(
                v,
                d,
                c"funcref".as_ptr().cast(),
                7,
                field(function, h.name),
                load(function, h.name_length),
            );
        }
        if !event.is_null() {
            value::reovim_tv_dict_add_str_len(v, d, c"event".as_ptr().cast(), 5, event, -1);
        }
        value::reovim_tv_dict_add_nr(v, d, c"lnum".as_ptr().cast(), 4, i64::from(line));
        value::reovim_tv_dict_add_str_len(v, d, c"filepath".as_ptr().cast(), 8, file, -1);
        let tv = Value {
            kind: 5,
            lock: 1,
            data: Payload { dict: d },
        };
        value::reovim_tv_list_append_tv(v, list, &tv);
    }
}

unsafe extern "C" fn reovim_stacktrace_create() -> *mut List {
    unsafe {
        let list = value::reovim_tv_list_alloc(&raw const reovim_value_host, exestack.len as isize);
        let mut idx = 0;
        while idx < exestack.len {
            let entry = *exestack.data.cast::<StackEntry>().add(idx as usize);
            match entry.kind {
                1 => reovim_stacktrace_push_item(
                    list,
                    ptr::null_mut(),
                    ptr::null(),
                    entry.line,
                    entry.name,
                ),
                2 | 3 => {
                    let ctx = context(entry);
                    let path = if ctx.id > 0 {
                        scripts::reovim_get_scriptname(ctx, ptr::null_mut())
                    } else {
                        c"".as_ptr().cast_mut().cast()
                    };
                    let (function, event) = if entry.kind == 2 {
                        (entry.info, ptr::null_mut())
                    } else {
                        (ptr::null_mut(), entry.name)
                    };
                    reovim_stacktrace_push_item(list, function, event, entry.line + ctx.line, path);
                }
                _ => {}
            }
            idx += 1;
        }
        list
    }
}
unsafe extern "C" fn reovim_f_getstacktrace(result: *mut Value) {
    unsafe {
        value::headers::reovim_header_list_result(result, reovim_stacktrace_create());
    }
}

pub(crate) unsafe fn estack_init() {
    unsafe { reovim_estack_init() }
}

pub(crate) unsafe fn estack_pop() {
    unsafe { reovim_estack_pop() }
}

pub(crate) unsafe fn estack_push(kind: i32, name: *mut u8, line: i32) -> *mut StackEntry {
    unsafe { reovim_estack_push(kind, name, line) }
}
