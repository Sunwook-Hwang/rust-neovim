//! The editor owns script IDs for its lifetime. Names belong to their script items.
use super::script_items;
use crate::{
    allocation::{xcalloc, xfree},
    garray::{ga_clear, ga_grow},
    options::{field, load},
    value::abi_types::ScriptContext,
};
use core::{
    ffi::c_void,
    sync::atomic::{AtomicI32, Ordering},
};

#[repr(C)]
pub(super) struct Layout {
    pub(super) size: usize,
    pub(super) lua: usize,
    pub(super) profiling: usize,
    pub(super) variables: usize,
    pub(super) profile_lines: usize,
    pub(super) io: *mut u8,
    pub(super) io_size: usize,
    pub(super) message: fn(i32) -> *mut u8,
}

use crate::ffi::libc_ext::snprintf;
#[cfg(windows)]
use crate::value::window::direct::slash_adjust;

pub(super) fn script(id: i32) -> *mut c_void {
    // SAFETY: Caller passes an in-bounds 1-based script ID into `script_items` on the main thread.
    unsafe {
        *(*script_items.get())
            .data
            .cast::<*mut c_void>()
            .add(id as usize - 1)
    }
}

pub(super) fn name(id: i32) -> *mut u8 {
    // SAFETY: `script(id)` points to a live script item with a valid `script_name` field.
    unsafe { load(script(id), super::retired::stack_fields().script_name) }
}

pub(crate) unsafe fn reovim_new_script_item(filename: *mut u8, sid_out: *mut i32) -> *mut c_void {
    static LAST_ID: AtomicI32 = AtomicI32::new(0);
    let id = LAST_ID.fetch_add(1, Ordering::Relaxed) + 1;
    // SAFETY: Main-thread mutation of `script_items`; `sid_out` is null or valid.
    unsafe {
        if !sid_out.is_null() {
            sid_out.write(id);
        }
        ga_grow(script_items.get(), id - (*script_items.get()).len);
        let layout = super::retired::script_layout();
        while (*script_items.get()).len < id {
            let item = xcalloc(1, layout.size);
            (*script_items.get())
                .data
                .cast::<*mut c_void>()
                .add((*script_items.get()).len as usize)
                .write(item);
            (*script_items.get()).len += 1;
            reovim_expr::value::expression::evaluator::vars::reovim_vars_new_script(
                (*script_items.get()).len,
            );
            field::<bool>(item, layout.profiling).write(false);
        }
        let item = script(id);
        field::<*mut u8>(item, super::retired::stack_fields().script_name).write(filename);
        item
    }
}

pub(crate) fn reovim_script_is_lua(id: i32) -> bool {
    // SAFETY: Main-thread read of `script_items`.
    unsafe {
        id == -8
            || ((1..=(*script_items.get()).len).contains(&id)
                && load(script(id), super::retired::script_layout().lua))
    }
}

pub(crate) unsafe fn reovim_find_script_by_name(filename: *const u8) -> i32 {
    // SAFETY: `filename` is a NUL-terminated C string; `script_items` is read on the main thread.
    unsafe {
        (1..=(*script_items.get()).len)
            .rev()
            .find(|&id| {
                let candidate = name(id);
                !candidate.is_null() && crate::paths::native::fnamecmp(candidate, filename) == 0
            })
            .unwrap_or(-1)
    }
}

#[cfg(windows)]
unsafe extern "C" fn reovim_scriptnames_slash_adjust() {
    unsafe {
        for id in 1..=(*script_items.get()).len {
            let path = name(id);
            if !path.is_null() {
                slash_adjust(path);
            }
        }
    }
}

pub(crate) unsafe fn reovim_get_scriptname(
    context: ScriptContext,
    should_free: *mut bool,
) -> *mut u8 {
    // SAFETY: `should_free` is null or valid; `script_items` and `IOBUFF` are accessed on the main thread.
    unsafe {
        if !should_free.is_null() {
            should_free.write(false);
        }
        let layout = super::retired::script_layout();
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

pub fn reovim_free_scriptnames() {
    // SAFETY: Main-thread shutdown freeing `script_items` and all owned script metadata.
    unsafe {
        crate::upcalls_features::reovim_upcall_feat_prof_reset();
        let layout = super::retired::script_layout();
        for id in 1..=(*script_items.get()).len {
            let item = script(id);
            xfree(load(item, layout.variables));
            xfree(name(id).cast());
            ga_clear(field(item, layout.profile_lines));
            xfree(item);
        }
        ga_clear(script_items.get());
    }
}
