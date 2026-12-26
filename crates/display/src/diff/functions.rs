//! Vimscript access to diff filler counts and highlight IDs.
use super::{
    inline::reovim_diff_find_change,
    status::{line_state, reovim_diff_check_with_linestatus},
};
use crate::value::{Value, control::reovim_value_number};
use reovim_base::diff_store::DiffLine;
use reovim_base::live_state::current_window;
use reovim_base::typed_refs::LiveBuffer;
use std::sync::Mutex;

#[repr(C)]
pub(super) struct Highlights {
    pub(super) added: i32,
    pub(super) changed: i32,
    pub(super) text: i32,
    pub(super) added_text: i32,
}

#[derive(Clone, Copy)]
struct Cache {
    line: i32,
    tick: i64,
    buffer: i32,
    flags: i32,
    start: i32,
    end: i32,
    id: i32,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache {
    line: 0,
    tick: 0,
    buffer: 0,
    flags: 0,
    start: 0,
    end: 0,
    id: 0,
});

/// The filler lines above `line` in the current window, with the block of the line lined up.
fn filler_lines(line: i32) -> i32 {
    if reovim_base::diff_state::diff_flags() & 1 == 0 {
        return 0;
    }
    current_window().map_or(0, |win| line_state(win, line, false).settled_fill)
}

/// nvim's `MAX` asks its whole question twice: the answer is from after the first one lined the
/// block up, and an argument that is no line number is reported twice.
pub(super) fn reovim_f_diff_filler(args: *const Value, ret: *mut Value) {
    // SAFETY: Caller passes valid eval `args` and writable `ret` on the main thread.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args);
        let line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args);
        (*ret).set_number(i64::from(filler_lines(line)));
    }
}

pub(super) fn reovim_f_diff_hl_id(args: *const Value, ret: *mut Value, hl: &Highlights) {
    // SAFETY: Caller passes valid eval `args`, writable `ret`.
    unsafe {
        let flags = reovim_base::diff_state::diff_flags();
        let cached = flags & (0x8000 | 0x10000) == 0;
        let line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args).max(0);
        let mut result = DiffLine::default();
        let mut c = *CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cur_buf = crate::value::window::host::curbuf_live();
        let cur_tick = cur_buf.map_or(0, LiveBuffer::changedtick);
        let cur_num = cur_buf.map_or(0, LiveBuffer::number);
        if !cached
            || line != c.line
            || cur_tick != c.tick
            || cur_num != c.buffer
            || flags != c.flags
        {
            let mut status = 0;
            reovim_diff_check_with_linestatus(
                reovim_base::live_state::current_window_ptr(),
                line,
                &mut status,
            );
            c.id = match status {
                -1 => {
                    c.start = i32::MAX;
                    c.end = -1;
                    if let Some(win) = crate::value::window::host::curwin_live() {
                        result = reovim_diff_find_change(win, line);
                    }
                    if result.added {
                        hl.added
                    } else {
                        if cached && let Some(change) = result.changes().first() {
                            c.start = change.start[result.slot];
                            c.end = change.end[result.slot];
                        }
                        hl.changed
                    }
                }
                n if n < 0 => hl.added,
                _ => 0,
            };
            if cached {
                c.line = line;
                c.tick = cur_tick;
                c.buffer = cur_num;
                c.flags = flags;
            }
        }
        if c.id == hl.changed || c.id == hl.text {
            let col = (reovim_value_number(args.add(1)) as i32).wrapping_sub(1);
            if cached {
                c.id = if col >= c.start && col < c.end {
                    hl.text
                } else {
                    hl.changed
                };
            } else {
                c.id = hl.changed;
                for change in result.changes() {
                    let bounds = result.bounds(change);
                    c.start = bounds.start;
                    c.end = bounds.end;
                    if col >= c.start && col < c.end {
                        c.id = if bounds.added { hl.added_text } else { hl.text };
                        break;
                    }
                    if col < c.start {
                        break;
                    }
                }
            }
        }
        *CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = c;
        (*ret).set_number(i64::from(c.id));
    }
}
