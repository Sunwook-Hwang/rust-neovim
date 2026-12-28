//! Quickfix dictionary queries preserve key order, partial insertion and value owners.
use super::{Entry, List, Stack, StackKind, control, input::Source, retired, stacks};
use crate::safe_facade::{DictRef, TypvalRef};
use crate::value::{self, Dict, List as Values, window};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::buffer_store::BufferNumber;
use reovim_state::typed_refs::LiveWindow;
use std::{ffi::CString, rc::Rc};

pub(super) fn ll_window(w: LiveWindow<'_>) -> bool {
    retired::shows_qf_buf(w) && stacks::shown_in(w) != 0
}

/// The location stack that the window shows or has.
pub(super) fn window_stack(w: LiveWindow<'_>) -> Option<Rc<Stack>> {
    stacks::location(if ll_window(w) {
        stacks::shown_in(w)
    } else {
        stacks::of_window(w)
    })
}

pub(super) fn stack_for_window(w: Option<LiveWindow<'_>>) -> Option<Rc<Stack>> {
    w.map_or_else(|| Some(stacks::global()), window_stack)
}

/// Whether `w` is the quickfix window of `s`.
pub(super) fn reovim_qf_is_window(w: LiveWindow<'_>, s: &Stack) -> bool {
    s.kind != StackKind::Scratch && retired::shows_qf_buf(w) && stacks::shown_in(w) == s.number
}

/// The quickfix window of `s` in the current tab page.
pub(super) fn find_window<'a>(s: &Stack) -> Option<LiveWindow<'a>> {
    window::host::windows_live_iter().find(|&w| reovim_qf_is_window(w, s))
}

/// The window in the current tab page that has the location stack `s` and shows a file.
pub(super) fn find_file_window<'a>(s: &Stack) -> Option<LiveWindow<'a>> {
    window::host::windows_live_iter().find(|&w| {
        s.kind == StackKind::Location
            && stacks::of_window(w) == s.number
            && !retired::shows_qf_buf(w)
    })
}

fn winid(s: Option<&Stack>) -> i32 {
    s.and_then(find_window).map_or(0, LiveWindow::handle)
}

fn buffer_number_val(s: Option<&Stack>) -> i32 {
    let Some(stack) = s else {
        return 0;
    };
    Some(stack.buffer.get())
        .filter(|&buffer| BufferNumber::from(buffer).is_live())
        .unwrap_or(0)
}

fn filewinid_val(w: Option<LiveWindow<'_>>, s: &Stack) -> i32 {
    if w.is_some_and(ll_window) {
        find_file_window(s).map_or(0, LiveWindow::handle)
    } else {
        0
    }
}

/// Appends the dictionary that describes `ent` to `list`.
fn entry(ent: &Entry, list: &mut Values) {
    let buffer = if BufferNumber::from(ent.buffer).is_live() {
        ent.buffer
    } else {
        0
    };
    let d = Dict::alloc_new(0);
    let complete = d.add_number(b"bufnr", i64::from(buffer))
        && d.add_number(b"lnum", i64::from(ent.line))
        && d.add_number(b"end_lnum", i64::from(ent.end_line))
        && d.add_number(b"col", i64::from(ent.column))
        && d.add_number(b"end_col", i64::from(ent.end_column))
        && d.add_number(b"vcol", i64::from(ent.visual))
        && d.add_number(b"nr", i64::from(ent.number))
        && d.add_text(b"module", Some(ent.module.as_deref().unwrap_or(c"")))
        && d.add_text(b"pattern", Some(ent.pattern.as_deref().unwrap_or(c"")))
        && d.add_text(b"text", Some(&ent.text))
        && d.add_bytes(b"type", &[ent.kind as u8])
        && (ent.user.kind == 0 || d.add_copy(b"user_data", &ent.user))
        && d.add_number(b"valid", i64::from(ent.valid));
    if !complete {
        std::process::abort();
    }
    list.append_dict(d);
}

pub(crate) fn reovim_qf_export_errors(
    stack: &Stack,
    mut index: i32,
    selected: i32,
    list: &mut Values,
) -> i32 {
    if selected < 0 {
        return 1;
    }
    if index == -1 {
        index = stack.current.get();
    }
    if index >= stack.count.get() {
        return 0;
    }
    stack
        .with_list(index, |l| export_entries(l, selected, list))
        .unwrap_or(0)
}

/// Adds entry `selected` of `l` to `list`, or with 0 all of them.
fn export_entries(l: &List, selected: i32, list: &mut Values) -> i32 {
    if l.is_empty() {
        return 0;
    }
    if selected > 0 {
        if let Some(e) = l.entries().get(selected as usize - 1)
            && !reovim_base::editor_globals::got_int()
        {
            entry(e, list);
        }
        return 1;
    }
    for e in l.entries() {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        entry(e, list);
    }
    1
}

fn lines(what: DictRef<'_>, given: TypvalRef<'_>, out: &mut Dict) -> i32 {
    if given.as_list_ptr().is_none() {
        return 0;
    }
    let format = match what.find("efm") {
        Some(format) => match format.as_str_ptr().and(format.as_str_bytes()) {
            Some(format) => Some(CString::new(format).unwrap_or_default()),
            None => return 0,
        },
        None => None,
    };
    let list = value::List::alloc_new(-3);
    let s = Stack::new_scratch();
    if control::reovim_qf_initialize(
        &s,
        0,
        true,
        &control::Intake {
            source: Source::Value(given.as_raw()),
            format: format.as_deref(),
            title: None,
            encoding: None,
        },
    ) > 0
    {
        reovim_qf_export_errors(&s, 0, 0, list);
    }
    s.clear_lists();
    out.add_list(b"items", list);
    1
}

const KEYS: [(&str, i32); 12] = [
    ("title", 1),
    ("nr", 4),
    ("winid", 8),
    ("context", 16),
    ("id", 32),
    ("items", 2),
    ("idx", 64),
    ("size", 128),
    ("changedtick", 256),
    ("filewinid", 512),
    ("qfbufnr", 1024),
    ("quickfixtextfunc", 2048),
];

const DEFAULT_KEYS: [(&str, i32); 12] = [
    ("title", 1),
    ("items", 2),
    ("nr", 4),
    ("winid", 8),
    ("context", 16),
    ("id", 32),
    ("idx", 64),
    ("size", 128),
    ("changedtick", 256),
    ("filewinid", 512),
    ("qfbufnr", 1024),
    ("quickfixtextfunc", 2048),
];

/// Pure Safe Rust query flag computation over `DictRef`.
fn query_flags(what: DictRef<'_>, local: bool) -> i32 {
    let mut flags = if what.contains("all") {
        if local { 4095 } else { 4095 & !512 }
    } else {
        0
    };
    for &(key, flag) in &KEYS {
        if (flag != 512 || local) && what.contains(key) {
            flags |= flag;
        }
    }
    flags
}

/// Pure Safe Rust resolution of requested quickfix list index (`nr` / `id`) from `DictRef`.
fn resolve_query_index(
    current: i32,
    count: i32,
    what: DictRef<'_>,
    lookup_id: impl FnOnce(u32) -> i32,
) -> i32 {
    let mut result = current;
    if let Some(nr) = what.find("nr") {
        if let Some(v) = nr.as_number() {
            if v != 0 {
                result = (v as i32).wrapping_sub(1);
                if result < 0 || result >= count {
                    result = -1;
                }
            }
        } else if nr.is_dollar_string() {
            result = count.wrapping_sub(1);
        } else {
            result = -1;
        }
    }
    if let Some(id) = what.find("id") {
        if let Some(v) = id.as_number() {
            if v != 0 {
                result = lookup_id(v as u32);
            }
        } else {
            result = -1;
        }
    }
    result
}

/// Pure Safe Rust default-value population into `Dict`.
fn write_defaults(
    flags: i32,
    local: bool,
    out: &mut Dict,
    mut get_winid: impl FnMut() -> i32,
    mut get_bufnr: impl FnMut() -> i32,
) -> i32 {
    let mut ok = true;
    for &(key, bit) in &DEFAULT_KEYS {
        let key = key.as_bytes();
        if ok && (flags & bit) != 0 && (bit != 512 || local) {
            ok = match bit {
                1 | 16 | 2048 => out.add_bytes(key, b""),
                2 => out.add_list(key, Values::alloc_new(-3)),
                8 => out.add_number(key, get_winid() as i64),
                1024 => out.add_number(key, get_bufnr() as i64),
                _ => out.add_number(key, 0),
            };
        }
    }
    i32::from(ok)
}

/// Pure Safe Rust quickfix entry index calculation and insertion.
fn write_entry_index(l: &List, selected: i32, out: &mut Dict) -> i32 {
    let idx = if selected == 0 {
        if l.is_empty() { 0 } else { l.index }
    } else {
        selected
    };
    i32::from(out.add_number(b"idx", idx as i64))
}

fn write_context(l: &List, out: &mut Dict) -> i32 {
    let Some(context) = &l.context else {
        return i32::from(out.add_bytes(b"context", b""));
    };
    i32::from(out.add_copy(b"context", context))
}

fn write_callback(l: &mut List, out: &mut Dict) -> i32 {
    if l.callback.is_none() {
        return i32::from(out.add_bytes(b"quickfixtextfunc", b""));
    }
    // SAFETY: `l.callback` is active; `v` is initialized by `cb_put` before `add_tv`.
    unsafe {
        let mut v = retired::empty_value();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_put(&raw mut l.callback, &raw mut v);
        let ok = out.add_copy(b"quickfixtextfunc", &v);
        v.clear();
        i32::from(ok)
    }
}

/// Queries quickfix/location-list properties requested in `what_ref` into `out`.
pub(crate) fn reovim_qf_query_properties(
    w: Option<LiveWindow<'_>>,
    what_ref: DictRef<'_>,
    out: &mut Dict,
) -> i32 {
    if let Some(given) = what_ref.find("lines") {
        return lines(what_ref, given, out);
    }
    let s = stack_for_window(w);
    let local = w.is_some();
    let mask = query_flags(what_ref, local);
    let mut selected = -1;
    let filled = s.as_deref().filter(|s| !s.is_empty());
    if let Some(s) = filled {
        selected = resolve_query_index(s.current.get(), s.count.get(), what_ref, |id| {
            s.index_of_id(id).unwrap_or(-1)
        });
    }
    let Some(stack) = filled.filter(|_| selected != -1) else {
        return write_defaults(
            mask,
            local,
            out,
            || winid(s.as_deref()),
            || buffer_number_val(s.as_deref()),
        );
    };
    let mut eidx = 0;
    if let Some(idx_val) = what_ref.find("idx") {
        let Some(n) = idx_val.as_number() else {
            return 0;
        };
        eidx = n as i32;
    }
    let mut status = 1;
    for bit in [1, 4, 8, 2, 16, 32, 64, 128, 256, 512, 1024, 2048] {
        if status == 1 && (mask & bit) != 0 && (bit != 512 || local) {
            status = match bit {
                4 => i32::from(out.add_number(b"nr", selected.wrapping_add(1) as i64)),
                8 => i32::from(out.add_number(b"winid", winid(Some(stack)) as i64)),
                2 => {
                    let list = value::List::alloc_new(-3);
                    reovim_qf_export_errors(stack, selected, eidx, list);
                    out.add_list(b"items", list);
                    1
                }
                512 => i32::from(out.add_number(b"filewinid", filewinid_val(w, stack) as i64)),
                1024 => {
                    i32::from(out.add_number(b"qfbufnr", buffer_number_val(Some(stack)) as i64))
                }
                _ => {
                    let written = stack.with_list(selected, |l| match bit {
                        1 => i32::from(out.add_text(b"title", l.title())),
                        16 => write_context(l, out),
                        32 => i32::from(out.add_number(b"id", l.id as i64)),
                        64 => write_entry_index(l, eidx, out),
                        128 => i32::from(out.add_number(b"size", i64::from(l.count()))),
                        256 => i32::from(out.add_number(b"changedtick", l.changed as i64)),
                        2048 => write_callback(l, out),
                        _ => unreachable!(),
                    });
                    let Some(written) = written else {
                        break;
                    };
                    written
                }
            };
        }
    }
    status
}
