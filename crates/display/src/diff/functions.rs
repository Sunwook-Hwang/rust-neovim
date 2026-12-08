//! Vimscript access to diff filler counts and highlight IDs.
use super::{
    inline::reovim_diff_find_change,
    retired::diff_tabs,
    status::{
        Change, DiffLine, reovim_diff_change_parse, reovim_diff_check_fill,
        reovim_diff_check_with_linestatus,
    },
};
use crate::{
    options::{field, load},
    value::{Value, control::reovim_value_number},
};
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

#[repr(C)]
pub(super) struct Highlights {
    pub(super) added: i32,
    pub(super) changed: i32,
    pub(super) text: i32,
    pub(super) added_text: i32,
}

struct Cache {
    line: i32,
    tick: i64,
    buffer: i32,
    flags: i32,
    start: i32,
    end: i32,
    id: i32,
}

// Neovim evaluates these builtins on the editor thread. Access fields only
// between calls into the editor, since a callback can invoke the builtin again.
static CACHE: SyncCell<Cache> = SyncCell::new(Cache {
    line: 0,
    tick: 0,
    buffer: 0,
    flags: 0,
    start: 0,
    end: 0,
    id: 0,
});

unsafe fn tick(buf: *mut c_void) -> i64 {
    unsafe {
        (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
            .field(reovim_state::typed_refs::buf::TICK_VALUE)
            .cast::<Value>())
        .data
        .number
    }
}

pub(super) unsafe fn reovim_f_diff_filler(args: *const Value, ret: *mut Value) {
    unsafe {
        let line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args);
        (*ret).data.number = i64::from(
            reovim_diff_check_fill(*crate::value::window::host::current_win(), line).max(0),
        );
    }
}

pub(super) unsafe fn reovim_f_diff_hl_id(
    args: *const Value,
    ret: *mut Value,
    hl: &Highlights,
    simple: *mut Change,
) {
    unsafe {
        let cached = super::retired::diff_flags() & (0x8000 | 0x10000) == 0;
        let line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args).max(0);
        let mut result: DiffLine = core::mem::zeroed();
        let c = CACHE.get();
        if !cached
            || line != (*c).line
            || tick(*crate::value::window::host::current_buf()) != (*c).tick
            || reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::NUMBER)
                != (*c).buffer
            || super::retired::diff_flags() != (*c).flags
        {
            let mut status = 0;
            reovim_diff_check_with_linestatus(
                *crate::value::window::host::current_win(),
                line,
                &mut status,
            );
            (*c).id = match status {
                -1 => {
                    (*c).start = i32::MAX;
                    (*c).end = -1;
                    if reovim_diff_find_change(
                        *crate::value::window::host::current_win(),
                        line,
                        &mut result,
                        simple,
                    ) {
                        hl.added
                    } else {
                        if cached && result.count > 0 {
                            (*c).start = (*result.changes).start[result.slot as usize];
                            (*c).end = (*result.changes).end[result.slot as usize];
                        }
                        hl.changed
                    }
                }
                n if n < 0 => hl.added,
                _ => 0,
            };
            if cached {
                (*c).line = line;
                (*c).tick = tick(*crate::value::window::host::current_buf());
                (*c).buffer = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .read(reovim_state::typed_refs::buf::NUMBER);
                (*c).flags = super::retired::diff_flags();
            }
        }
        if (*c).id == hl.changed || (*c).id == hl.text {
            let col = (reovim_value_number(args.add(1)) as i32).wrapping_sub(1);
            if cached {
                (*c).id = if col >= (*c).start && col < (*c).end {
                    hl.text
                } else {
                    hl.changed
                };
            } else {
                (*c).id = hl.changed;
                for i in 0..result.count as usize {
                    let change = &*result.changes.add(i);
                    let added = reovim_diff_change_parse(
                        &result,
                        change,
                        &raw mut (*c).start,
                        &raw mut (*c).end,
                        ptr::eq(change, simple),
                    );
                    if col >= (*c).start && col < (*c).end {
                        (*c).id = if added { hl.added_text } else { hl.text };
                        break;
                    }
                    if col < (*c).start {
                        break;
                    }
                }
            }
        }
        (*ret).data.number = i64::from((*c).id);
    }
}
