//! The editor owns script IDs for its lifetime. Names belong to their script items.
use super::{IOBUFF, retired, script_items};
use crate::{
    allocation::{xcalloc, xfree},
    garray::{ga_clear, ga_grow},
    value::abi_types::{ScriptContext, ScriptItem},
};
use core::{
    ffi::CStr,
    fmt, ptr,
    sync::atomic::{AtomicI32, Ordering},
};
use std::ffi::CString;

/// `snprintf` into `buf`: the text is cut to fit and always ends in a NUL.
fn write_fmt_cstr(buf: &mut [u8], args: fmt::Arguments<'_>) {
    let Some(limit) = buf.len().checked_sub(1) else {
        return;
    };
    let mut rest = &mut buf[..limit];
    // Text that does not fit is dropped, so a full buffer is not an error here.
    let _ = std::io::Write::write_fmt(&mut rest, args);
    let end = limit - rest.len();
    buf[end] = 0;
}

fn format_channel_scriptname(buf: &mut [u8], channel: u64) {
    write_fmt_cstr(buf, format_args!("API client (channel id {channel})"));
}

fn format_anonymous_scriptname(buf: &mut [u8], id: i32) {
    write_fmt_cstr(buf, format_args!("anonymous :source (script id {id})"));
}

/// Runs `work` on the script `id`, which exists.
pub(super) fn with_script<R>(id: i32, work: impl FnOnce(&mut ScriptItem) -> R) -> Option<R> {
    // SAFETY: the table holds scripts, which live as long as the editor; `work` starts no other code.
    unsafe {
        let ga = &*script_items.get();
        if !(1..=ga.len).contains(&id) || ga.data.is_null() {
            return None;
        }
        let item = *ga.data.cast::<*mut ScriptItem>().add(id as usize - 1);
        item.as_mut().map(work)
    }
}

pub(super) fn name(id: i32) -> *mut u8 {
    with_script(id, |script| script.name).unwrap_or(ptr::null_mut())
}

/// The name of the script `id`, none for a text that has no file.
pub(super) fn name_text(id: i32) -> Option<CString> {
    let name = name(id);
    // SAFETY: a name that is not null ends in a NUL and stays as long as the editor.
    (!name.is_null()).then(|| unsafe { CStr::from_ptr(name.cast()) }.to_owned())
}

pub(crate) fn reovim_new_script_item(filename: *mut u8, sid_out: *mut i32) -> *mut ScriptItem {
    static LAST_ID: AtomicI32 = AtomicI32::new(0);
    let id = LAST_ID.fetch_add(1, Ordering::Relaxed) + 1;
    // SAFETY: Main-thread mutation of `script_items`; `sid_out` is null or valid.
    unsafe {
        if !sid_out.is_null() {
            sid_out.write(id);
        }
        ga_grow(
            script_items.get(),
            (id - (*script_items.get()).len).max(0) as usize,
        );
        while (*script_items.get()).len < id {
            let item = xcalloc(1, size_of::<ScriptItem>()).cast();
            (*script_items.get())
                .data
                .cast::<*mut ScriptItem>()
                .add((*script_items.get()).len as usize)
                .write(item);
            (*script_items.get()).len += 1;
            reovim_expr::value::expression::evaluator::vars::reovim_vars_new_script(
                (*script_items.get()).len,
            );
        }
        let item = *(*script_items.get())
            .data
            .cast::<*mut ScriptItem>()
            .add(id as usize - 1);
        (*item).name = filename;
        item
    }
}

pub(crate) fn reovim_script_is_lua(id: i32) -> bool {
    id == -8 || with_script(id, |script| script.lua) == Some(true)
}

pub(crate) fn reovim_find_script_by_name(filename: *const u8) -> i32 {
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

pub(crate) fn reovim_get_scriptname(context: ScriptContext, should_free: *mut bool) -> *mut u8 {
    // SAFETY: `should_free` is null or valid; `script_items` and `IOBUFF` are accessed on the main thread.
    unsafe {
        if !should_free.is_null() {
            should_free.write(false);
        }
        match context.id {
            -10 | -8 | -7 | -5..=-1 => retired::script_message(-context.id),
            -9 => {
                format_channel_scriptname(
                    core::slice::from_raw_parts_mut(IOBUFF, retired::IOBUFF_SIZE),
                    context.channel,
                );
                IOBUFF
            }
            id => {
                let path = name(id);
                if path.is_null() {
                    format_anonymous_scriptname(
                        core::slice::from_raw_parts_mut(IOBUFF, retired::IOBUFF_SIZE),
                        id,
                    );
                    IOBUFF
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
        for id in 1..=(*script_items.get()).len {
            let item = *(*script_items.get())
                .data
                .cast::<*mut ScriptItem>()
                .add(id as usize - 1);
            xfree((*item).variables.cast());
            xfree((*item).name.cast());
            ga_clear(&raw mut (*item).lines);
            xfree(item.cast());
        }
        ga_clear(script_items.get());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cstr_prefix(buf: &[u8]) -> &[u8] {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        &buf[..end]
    }

    #[test]
    fn format_scriptname_variants_and_truncation() {
        let mut buf = [0xffu8; 64];
        format_channel_scriptname(&mut buf, 42);
        assert_eq!(cstr_prefix(&buf), b"API client (channel id 42)");

        format_anonymous_scriptname(&mut buf, 7);
        assert_eq!(cstr_prefix(&buf), b"anonymous :source (script id 7)");

        let mut small = [0xffu8; 11];
        format_channel_scriptname(&mut small, 9);
        assert_eq!(small[10], 0);
        assert_eq!(cstr_prefix(&small), b"API client");

        let mut tiny = [0xffu8; 1];
        format_anonymous_scriptname(&mut tiny, 1);
        assert_eq!(tiny, [0]);

        let mut empty = [];
        format_anonymous_scriptname(&mut empty, 1);
    }
}
