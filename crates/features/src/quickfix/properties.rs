//! Quickfix dictionary queries preserve key order, partial insertion and value owners.
use super::{Entry, List, Stack, control, retired};
use crate::safe_facade::{DictRef, TypvalRef};
use crate::value::{self, Dict, List as Values, Value, window};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_state::typed_refs::LiveWindow;

pub(super) fn ll_window(w: LiveWindow<'_>) -> bool {
    retired::shows_qf_buf(w) && !retired::win_ll_ref(w).is_null()
}

/// The stack a window's list commands act on: its referenced location list when `w` is a
/// location-list window, otherwise its own location list.
pub(super) fn window_stack(w: LiveWindow<'_>) -> *mut Stack {
    if ll_window(w) {
        retired::win_ll_ref(w)
    } else {
        retired::win_ll(w)
    }
}

pub(super) fn stack_for_window(w: Option<LiveWindow<'_>>) -> *mut Stack {
    w.map_or_else(retired::global_stack_ptr, window_stack)
}

pub fn reovim_qf_is_window(w: LiveWindow<'_>, s: *const Stack) -> i32 {
    let b = retired::win_buffer(w);
    if window::reovim_buf_valid(b) && retired::shows_qf_buf(w) {
        let r = retired::win_ll_ref(w) as *const Stack;
        let kind = retired::stack_ref(s).map_or(-1, |st| st.kind);
        if (kind == 0 && r.is_null()) || (kind == 1 && r == s) {
            return 1;
        }
    }
    0
}

pub(super) fn find_window_live<'a>(s: *const Stack) -> Option<LiveWindow<'a>> {
    window::host::windows_live_iter().find(|&w| reovim_qf_is_window(w, s) != 0)
}

pub(super) fn find_file_window_live<'a>(s: *const Stack) -> Option<LiveWindow<'a>> {
    window::host::windows_live_iter()
        .find(|&w| ptr::eq(retired::win_ll(w), s) && !retired::shows_qf_buf(w))
}

pub fn reovim_qf_find_window(s: *const Stack) -> *mut c_void {
    find_window_live(s).map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

pub(crate) fn reovim_qf_find_file_window(s: *const Stack) -> *mut c_void {
    find_file_window_live(s).map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

fn winid(s: Option<&Stack>) -> i32 {
    s.and_then(|stack| find_window_live(stack))
        .map_or(0, LiveWindow::handle)
}

fn buffer_number_val(s: Option<&Stack>) -> i32 {
    let Some(stack) = s else {
        return 0;
    };
    if !window::reovim_buflist_findnr(stack.buffer).is_null() {
        stack.buffer
    } else {
        0
    }
}

fn filewinid_val(w: Option<LiveWindow<'_>>, s: &Stack) -> i32 {
    if w.is_some_and(ll_window) {
        find_file_window_live(s).map_or(0, LiveWindow::handle)
    } else {
        0
    }
}

fn entry(ent: &Entry, list: &mut Values) -> i32 {
    // SAFETY: `ent` is a valid `qfline_T` and `list` is a valid `list_T*`.
    unsafe {
        let mut n = ent.buffer;
        if n != 0 && window::reovim_buflist_findnr(n).is_null() {
            n = 0;
        }
        let text = |text: *const u8| match text.is_null() {
            true => c"",
            false => CStr::from_ptr(text.cast()),
        };
        let d = Dict::alloc_new(0);
        let complete = d.add_number(b"bufnr", i64::from(n))
            && d.add_number(b"lnum", i64::from(ent.line))
            && d.add_number(b"end_lnum", i64::from(ent.end_line))
            && d.add_number(b"col", i64::from(ent.column))
            && d.add_number(b"end_col", i64::from(ent.end_column))
            && d.add_number(b"vcol", ent.visual as i64)
            && d.add_number(b"nr", i64::from(ent.number))
            && d.add_text(b"module", Some(text(ent.module)))
            && d.add_text(b"pattern", Some(text(ent.pattern)))
            && d.add_text(b"text", Some(text(ent.text)))
            && d.add_bytes(b"type", &[ent.kind as u8])
            && (ent.user.kind == 0 || d.add_copy(b"user_data", &ent.user))
            && d.add_number(b"valid", ent.valid as i64);
        if !complete {
            std::process::abort();
        }
        list.append_dict(d);
        1
    }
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
        index = stack.current;
    }
    if index < 0 || index >= stack.count {
        return 0;
    }
    let Some(l) = stack.get(index as usize) else {
        return 0;
    };
    if l.count <= 0 {
        return 0;
    }
    if selected > l.count {
        return 1;
    }
    if selected > l.count / 2 {
        let mut cur = super::adjacent::EntryNode::list_nodes(l).last;
        for i in (selected..=l.count).rev() {
            let Some(node) = cur else {
                break;
            };
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if i == selected {
                return entry(node.as_ref(), list);
            }
            cur = node.prev();
        }
        return 1;
    }
    let mut cur = super::adjacent::EntryNode::list_nodes(l).first;
    let mut i = 1;
    while !reovim_base::editor_globals::got_int() && i <= l.count {
        let Some(node) = cur else {
            break;
        };
        if selected > 0 {
            if selected == i {
                return entry(node.as_ref(), list);
            }
        } else if entry(node.as_ref(), list) == 0 {
            return 0;
        }
        i += 1;
        cur = node.next();
    }
    1
}

fn lines(what: DictRef<'_>, given: TypvalRef<'_>, out: &mut Dict) -> i32 {
    // SAFETY: `given` is a value of `what`; the scratch stack belongs to this function.
    unsafe {
        if given.as_list_ptr().is_none() {
            return 0;
        }
        let errorformat = reovim_base::option_values::ERRORFORMAT.read();
        let mut format = errorformat.as_ptr().cast_mut().cast::<u8>();
        if let Some(efm) = what.find("efm") {
            let Some(ptr) = efm.as_str_ptr() else {
                return 0;
            };
            format = ptr.cast_mut();
        }
        let list = value::reovim_tv_list_alloc(-3);
        let mut s = Stack::new_scratch();
        if control::reovim_qf_initialize(
            &mut s,
            0,
            ptr::null(),
            ptr::null_mut(),
            ptr::from_ref(given.as_raw()).cast_mut(),
            format,
            true,
            0,
            0,
            ptr::null(),
            ptr::null_mut(),
        ) > 0
        {
            reovim_qf_export_errors(&s, 0, 0, &mut *list);
        }
        s.clear_lists();
        out.add_list(b"items", &mut *list);
        1
    }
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
                2 => Values::alloc_new(-3).is_some_and(|list| out.add_list(key, list)),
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
        if l.count <= 0 { 0 } else { l.index }
    } else {
        selected
    };
    i32::from(out.add_number(b"idx", idx as i64))
}

fn write_context(l: &List, out: &mut Dict) -> i32 {
    if l.context.is_null() {
        return i32::from(out.add_bytes(b"context", b""));
    }
    // SAFETY: `l.context` is a non-null owned `Value`.
    let ctx = unsafe { &*l.context };
    i32::from(out.add_copy(b"context", ctx))
}

fn write_callback(l: &mut List, out: &mut Dict) -> i32 {
    if l.callback.is_none() {
        return i32::from(out.add_bytes(b"quickfixtextfunc", b""));
    }
    // SAFETY: `l.callback` is active; `v` is initialized by `cb_put` before `add_tv` and `clear_value`.
    unsafe {
        let mut v = retired::empty_value();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_put(&raw mut l.callback, &raw mut v);
        let ok = out.add_copy(b"quickfixtextfunc", &v);
        value::clear_value(&raw mut v);
        i32::from(ok)
    }
}

/// Queries quickfix/location-list properties requested in `what_ref` into `out`.
pub(crate) fn reovim_qf_query_properties(
    w: Option<LiveWindow<'_>>,
    what_ref: DictRef<'_>,
    out: &mut Dict,
) -> i32 {
    // SAFETY: Global/window quickfix stacks and optional `w` are live on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        if let Some(given) = what_ref.find("lines") {
            return lines(what_ref, given, out);
        }
        if w.is_some() {
            s = stack_for_window(w);
        }
        let local = w.is_some();
        let mask = query_flags(what_ref, local);
        let mut selected = -1;
        if !s.is_null() && (*s).count > 0 {
            selected = resolve_query_index((*s).current, (*s).count, what_ref, |id| {
                (*s).id_index(id).map_or(-1, |i| i as i32)
            });
        }
        if s.is_null() || (*s).count <= 0 || selected == -1 {
            let s_ref = s.as_ref();
            return write_defaults(
                mask,
                local,
                out,
                || winid(s_ref),
                || buffer_number_val(s_ref),
            );
        }
        let stack_mut = &mut *s;
        let selected_idx = selected as usize;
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
                    8 => i32::from(out.add_number(b"winid", winid(Some(stack_mut)) as i64)),
                    2 => {
                        let list = value::reovim_tv_list_alloc(-3);
                        reovim_qf_export_errors(stack_mut, selected, eidx, &mut *list);
                        out.add_list(b"items", &mut *list);
                        1
                    }
                    512 => {
                        i32::from(out.add_number(b"filewinid", filewinid_val(w, stack_mut) as i64))
                    }
                    1024 => i32::from(
                        out.add_number(b"qfbufnr", buffer_number_val(Some(stack_mut)) as i64),
                    ),
                    _ => {
                        let Some(l) = stack_mut.slot_mut(selected_idx) else {
                            break;
                        };
                        match bit {
                            1 => {
                                let title =
                                    (!l.title.is_null()).then(|| CStr::from_ptr(l.title.cast()));
                                i32::from(out.add_text(b"title", title))
                            }
                            16 => write_context(l, out),
                            32 => i32::from(out.add_number(b"id", l.id as i64)),
                            64 => write_entry_index(l, eidx, out),
                            128 => i32::from(out.add_number(b"size", l.count as i64)),
                            256 => i32::from(out.add_number(b"changedtick", l.changed as i64)),
                            2048 => write_callback(l, out),
                            _ => unreachable!(),
                        }
                    }
                };
            }
        }
        status
    }
}
