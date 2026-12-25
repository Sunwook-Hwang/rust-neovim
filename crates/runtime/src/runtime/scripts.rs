//! The editor owns script IDs for its lifetime. Names belong to their script items.
use super::{IOBUFF, retired, script_items};
use crate::{
    allocation::{xcalloc, xfree},
    garray::{ga_clear, ga_grow},
    options::{field, load},
    value::abi_types::ScriptContext,
};
use core::{
    ffi::c_void,
    fmt,
    mem::offset_of,
    ptr,
    sync::atomic::{AtomicI32, Ordering},
};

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

/// Layout-verified header prefix of C `scriptitem_T` (bytes `0..72` before `sn_prl_ga`).
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct ScriptHeader {
    _vars: *mut c_void,
    pub(super) name: *mut u8,
    pub(super) lua: bool,
    pub(super) prof_on: bool,
    _pr_force: bool,
    _pad: [core::mem::MaybeUninit<u8>; 17],
    _pr_count: i32,
    pub(super) pr_total: u64,
    pub(super) pr_self: u64,
    pub(super) pr_start: u64,
    pub(super) pr_children: u64,
}

const _: () = {
    assert!(offset_of!(ScriptHeader, _vars) == retired::SCRIPTITEM_SN_VARS_OFF);
    assert!(offset_of!(ScriptHeader, name) == 8);
    assert!(offset_of!(ScriptHeader, lua) == retired::SCRIPTITEM_SN_LUA_OFF);
    assert!(offset_of!(ScriptHeader, prof_on) == retired::SCRIPTITEM_SN_PROF_ON_OFF);
    assert!(offset_of!(ScriptHeader, _pr_force) == retired::SCRIPTITEM_SN_PR_FORCE_OFF);
    assert!(offset_of!(ScriptHeader, _pr_count) == retired::SCRIPTITEM_SN_PR_COUNT_OFF);
    assert!(offset_of!(ScriptHeader, pr_total) == retired::SCRIPTITEM_SN_PR_TOTAL_OFF);
    assert!(offset_of!(ScriptHeader, pr_self) == retired::SCRIPTITEM_SN_PR_SELF_OFF);
    assert!(offset_of!(ScriptHeader, pr_start) == retired::SCRIPTITEM_SN_PR_START_OFF);
    assert!(offset_of!(ScriptHeader, pr_children) == retired::SCRIPTITEM_SN_PR_CHILDREN_OFF);
    assert!(size_of::<ScriptHeader>() == retired::SCRIPTITEM_SN_PRL_GA_OFF);
};

pub(super) fn script(id: i32) -> *mut c_void {
    // SAFETY: Caller passes an in-bounds 1-based script ID into `script_items` on the main thread.
    unsafe {
        *(*script_items.get())
            .data
            .cast::<*mut c_void>()
            .add(id as usize - 1)
    }
}

/// Bounds-checked by-value snapshot of a `scriptitem_T` header; holds no borrow across calls.
pub(super) fn read_header(id: i32) -> Option<ScriptHeader> {
    // SAFETY: Main-thread bounds-checked read of `script_items` slot `id - 1`.
    unsafe {
        let ga = &*script_items.get();
        if !(1..=ga.len).contains(&id) || ga.data.is_null() {
            return None;
        }
        let item = *ga.data.cast::<*const ScriptHeader>().add(id as usize - 1);
        (!item.is_null()).then(|| item.read())
    }
}

/// Bounds-checked update of a script item's profiling timers (`pr_start`, `pr_total`, `pr_self`).
pub(super) fn write_profile_timers(id: i32, start: u64, total: u64, own: u64) {
    // SAFETY: Main-thread bounds-checked write to `script_items` slot `id - 1`.
    unsafe {
        let ga = &*script_items.get();
        if !(1..=ga.len).contains(&id) || ga.data.is_null() {
            return;
        }
        let item = *ga.data.cast::<*mut ScriptHeader>().add(id as usize - 1);
        if !item.is_null() {
            (&raw mut (*item).pr_start).write(start);
            (&raw mut (*item).pr_total).write(total);
            (&raw mut (*item).pr_self).write(own);
        }
    }
}

pub(super) fn name(id: i32) -> *mut u8 {
    read_header(id).map_or(ptr::null_mut(), |h| h.name)
}

pub(crate) fn reovim_new_script_item(filename: *mut u8, sid_out: *mut i32) -> *mut c_void {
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
            let item = xcalloc(1, retired::SCRIPTITEM_SIZE);
            (*script_items.get())
                .data
                .cast::<*mut c_void>()
                .add((*script_items.get()).len as usize)
                .write(item);
            (*script_items.get()).len += 1;
            reovim_expr::value::expression::evaluator::vars::reovim_vars_new_script(
                (*script_items.get()).len,
            );
            field::<bool>(item, retired::SCRIPTITEM_SN_PROF_ON_OFF).write(false);
        }
        let item = script(id);
        field::<*mut u8>(item, retired::stack_fields().script_name).write(filename);
        item
    }
}

pub(crate) fn reovim_script_is_lua(id: i32) -> bool {
    id == -8 || read_header(id).is_some_and(|h| h.lua)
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
            let item = script(id);
            xfree(load(item, retired::SCRIPTITEM_SN_VARS_OFF));
            xfree(name(id).cast());
            ga_clear(field(item, retired::SCRIPTITEM_SN_PRL_GA_OFF));
            xfree(item);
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
