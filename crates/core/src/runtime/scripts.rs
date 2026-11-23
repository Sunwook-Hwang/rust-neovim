//! The editor owns script IDs for its lifetime. Names belong to their script items.
use super::{reovim_allocation_host, reovim_array_host, reovim_runtime_stack_fields, script_items};
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
    garray::{reovim_ga_clear, reovim_ga_grow},
    options::{field, load},
    value::expression::evaluator::{parser::ScriptContext, vars},
};
use core::ffi::c_void;

#[repr(C)]
struct Layout {
    size: usize,
    lua: usize,
    profiling: usize,
    variables: usize,
    profile_lines: usize,
    io: *mut u8,
    io_size: usize,
    message: unsafe extern "C" fn(i32) -> *mut u8,
}

unsafe extern "C" {
    static reovim_runtime_script_layout: Layout;
    static reovim_var_runtime_host: vars::VarRuntimeHost;
    fn profile_reset();
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    #[cfg(windows)]
    fn slash_adjust(name: *mut u8);
}

pub(super) unsafe fn script(id: i32) -> *mut c_void {
    unsafe { *script_items.data.cast::<*mut c_void>().add(id as usize - 1) }
}

pub(super) unsafe fn name(id: i32) -> *mut u8 {
    unsafe { load(script(id), reovim_runtime_stack_fields.script_name) }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_new_script_item(
    filename: *mut u8,
    sid_out: *mut i32,
) -> *mut c_void {
    static mut LAST_ID: i32 = 0;
    unsafe {
        LAST_ID += 1;
        let id = LAST_ID;
        if !sid_out.is_null() {
            sid_out.write(id);
        }
        reovim_ga_grow(
            &raw const reovim_array_host,
            &raw mut script_items,
            id - script_items.len,
        );
        let layout = &reovim_runtime_script_layout;
        while script_items.len < id {
            let item = reovim_xcalloc(1, layout.size, &raw const reovim_allocation_host);
            script_items
                .data
                .cast::<*mut c_void>()
                .add(script_items.len as usize)
                .write(item);
            script_items.len += 1;
            vars::reovim_vars_new_script(script_items.len, &raw const reovim_var_runtime_host);
            field::<bool>(item, layout.profiling).write(false);
        }
        let item = script(id);
        field::<*mut u8>(item, reovim_runtime_stack_fields.script_name).write(filename);
        item
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_script_is_lua(id: i32) -> bool {
    unsafe {
        id == -8
            || ((1..=script_items.len).contains(&id)
                && load(script(id), reovim_runtime_script_layout.lua))
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_find_script_by_name(filename: *const u8) -> i32 {
    unsafe {
        (1..=script_items.len)
            .rev()
            .find(|&id| {
                let candidate = name(id);
                !candidate.is_null()
                    && super::search::native_paths().fnamecmp(candidate, filename) == 0
            })
            .unwrap_or(-1)
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_scriptnames_slash_adjust() {
    unsafe {
        for id in 1..=script_items.len {
            let path = name(id);
            if !path.is_null() {
                slash_adjust(path);
            }
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_get_scriptname(
    context: ScriptContext,
    should_free: *mut bool,
) -> *mut u8 {
    unsafe {
        if !should_free.is_null() {
            should_free.write(false);
        }
        let layout = &reovim_runtime_script_layout;
        match context.id {
            -10 | -8 | -7 | -5..=-1 => (layout.message)(-context.id),
            -9 => {
                snprintf(
                    layout.io,
                    layout.io_size,
                    (layout.message)(9),
                    context.channel,
                );
                layout.io
            }
            id => {
                let path = name(id);
                if path.is_null() {
                    snprintf(layout.io, layout.io_size, (layout.message)(0), id);
                    layout.io
                } else if should_free.is_null() {
                    path
                } else {
                    should_free.write(true);
                    crate::environment::reovim_home_replace_save(false, path)
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_free_scriptnames() {
    unsafe {
        profile_reset();
        let layout = &reovim_runtime_script_layout;
        for id in 1..=script_items.len {
            let item = script(id);
            reovim_xfree(
                load(item, layout.variables),
                &raw const reovim_allocation_host,
            );
            reovim_xfree(name(id).cast(), &raw const reovim_allocation_host);
            reovim_ga_clear(
                &raw const reovim_array_host,
                field(item, layout.profile_lines),
            );
            reovim_xfree(item, &raw const reovim_allocation_host);
        }
        reovim_ga_clear(&raw const reovim_array_host, &raw mut script_items);
    }
}
