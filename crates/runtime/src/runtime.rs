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
pub mod retired;
pub mod script_info;
pub(crate) mod search;
pub mod source;
use crate::value::{
    self, List, TypedPayload, Value,
    abi_types::ScriptContext,
    execution_stack::{self, Kind, SourceName},
    script_table,
};
pub use cache::reovim_runtime_search_path_validate;
use core::ffi::CStr;
pub(crate) use source::reovim_do_in_runtimepath;
use std::ffi::CString;
/// `&IObuff`
const IOBUFF: *mut u8 = crate::startup::globals_retired::IObuff.get().cast();
/// `&NameBuff`
const NAMEBUFF: *mut u8 = crate::startup::globals_retired::NameBuff.get().cast();
/// `&cmdmod`
const CMDMOD: *const [u64; 16] = crate::startup::globals_retired::cmdmod
    .get()
    .cast_const()
    .cast();

/// `estack_sfile()`.
pub(crate) fn reovim_estack_sfile(which: SourceName) -> Option<CString> {
    let entries = execution_stack::frames();
    let last = entries.last()?;
    if which == SourceName::File && last.kind != Kind::Function {
        return last.name.as_deref().map(CStr::to_owned);
    }
    if which == SourceName::Script {
        return entries.iter().rev().find_map(|entry| match entry.kind {
            Kind::Function | Kind::Autocmd => {
                Some(script_table::name(entry.definition().id).map(|name| (*name).to_owned()))
            }
            Kind::Script => Some(entry.name.as_deref().map(CStr::to_owned)),
            _ => None,
        })?;
    }
    let mut text = Vec::new();
    let mut previous = Kind::Script;
    for (i, entry) in entries.iter().enumerate() {
        let Some(name) = &entry.name else {
            continue;
        };
        if previous != entry.kind {
            match entry.kind {
                Kind::Script => text.extend_from_slice(b"script "),
                Kind::Function => text.extend_from_slice(b"function "),
                _ => {}
            }
            previous = entry.kind;
        }
        text.extend_from_slice(name.to_bytes());
        let bottom = i + 1 == entries.len();
        if (!bottom || which == SourceName::Stack) && entry.line() != 0 {
            text.extend_from_slice(format!("[{}]", entry.line()).as_bytes());
        }
        if !bottom {
            text.extend_from_slice(b"..");
        }
    }
    if entries.iter().all(|entry| entry.name.is_none()) {
        return None;
    }
    // Names have no NUL.
    CString::new(text).ok()
}

fn reovim_stacktrace_push_item(
    list: &mut List,
    function_name: Option<&[u8]>,
    event: Option<&CStr>,
    line: i32,
    file: Option<&CStr>,
) {
    let d = value::Dict::alloc_with_lock(2);
    if let Some(name) = function_name {
        let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let name = &name[..end];
        if let Ok(name) = std::ffi::CString::new(name) {
            d.insert(b"funcref", value::function::FunctionName::new(&name).into());
        }
    }
    if let Some(event) = event {
        d.add_text(b"event", Some(event));
    }
    d.add_number(b"lnum", i64::from(line));
    d.add_text(b"filepath", file);
    let tv = Value::with_lock(TypedPayload::Dict(d), 1);
    list.append_clone(&tv);
}

/// The running scripts and functions.
pub(crate) fn stacktrace() -> value::owned::OwnedList {
    let entries = execution_stack::frames();
    let list = List::alloc_new(entries.len() as isize);
    for entry in &entries {
        match entry.kind {
            Kind::Script => {
                reovim_stacktrace_push_item(list, None, None, entry.line(), entry.name.as_deref())
            }
            Kind::Function | Kind::Autocmd => {
                let ctx = entry.definition();
                let path = if ctx.id > 0 {
                    script_table::name(ctx.id).map(|name| (*name).to_owned())
                } else {
                    Some(CString::default())
                };
                let function = entry.function().map(|function| function.name.to_bytes());
                let event = match function {
                    Some(_) => None,
                    None => entry.name.as_deref(),
                };
                reovim_stacktrace_push_item(
                    list,
                    function,
                    event,
                    entry.line() + ctx.line,
                    path.as_deref(),
                );
            }
            _ => {}
        }
    }
    value::owned::OwnedList::share(list)
}

pub fn reovim_f_getstacktrace(result: &mut Value) {
    *result = stacktrace().into();
}
