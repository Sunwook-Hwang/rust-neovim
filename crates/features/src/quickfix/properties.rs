//! Quickfix dictionary queries preserve key order, partial insertion and value owners.
use super::{Entry, List, Stack, control, retired};
use crate::safe_facade::{DictMut, DictRef};
use crate::value::{self, Dict, DictItem, List as Values, Value, window};
use core::{ffi::c_void, ptr};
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

fn stack(w: Option<LiveWindow<'_>>) -> *mut Stack {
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

fn entry(ent: &Entry, list: *mut Values) -> i32 {
    // SAFETY: `ent` is a valid `qfline_T` and `list` is a valid `list_T*`.
    unsafe {
        let mut n = ent.buffer;
        if n != 0 && window::reovim_buflist_findnr(n).is_null() {
            n = 0;
        }
        let d_ptr = value::reovim_tv_dict_alloc();
        value::reovim_tv_list_append_dict(list, d_ptr);
        let mut out = DictMut::from_mut_ptr(d_ptr).expect("tv_dict_alloc returned NULL");
        for (key, val) in [
            ("bufnr", n),
            ("lnum", ent.line),
            ("end_lnum", ent.end_line),
            ("col", ent.column),
            ("end_col", ent.end_column),
            ("vcol", ent.visual as i32),
            ("nr", ent.number),
        ] {
            if !out.add_number(key, val as i64) {
                std::process::abort();
            }
        }
        for (key, p) in [
            ("module", ent.module),
            ("pattern", ent.pattern),
            ("text", ent.text),
        ] {
            let ok = if p.is_null() {
                out.add_empty_str(key)
            } else {
                out.add_cstr_ptr(key, p)
            };
            if !ok {
                std::process::abort();
            }
        }
        if !out.add_single_byte_str("type", ent.kind as u8) {
            std::process::abort();
        }
        if ent.user.kind != 0 && !out.add_tv("user_data", &ent.user) {
            std::process::abort();
        }
        if !out.add_number("valid", ent.valid as i64) {
            std::process::abort();
        }
        1
    }
}

pub(crate) fn reovim_qf_export_errors(
    mut s: *mut Stack,
    w: Option<LiveWindow<'_>>,
    mut index: i32,
    selected: i32,
    list: *mut Values,
) -> i32 {
    if s.is_null() {
        s = stack(w);
        if s.is_null() {
            return 0;
        }
    }
    if selected < 0 {
        return 1;
    }
    // SAFETY: `s` is a non-null live `Stack` on the editor main thread.
    let stack_mut = unsafe { &mut *s };
    if index == -1 {
        index = stack_mut.current;
    }
    if index < 0 || index >= stack_mut.count {
        return 0;
    }
    let Some(l) = stack_mut.get_mut(index as usize) else {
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

fn lines(what: DictRef<'_>, di: *mut DictItem, out: &mut DictMut<'_>) -> i32 {
    // SAFETY: `di` is a valid `DictItem*` owned by `what`; `p_efm_ptr` is initialized.
    unsafe {
        let di_ref = crate::safe_facade::TypvalRef::from_ref(&(*di).value);
        if di_ref.as_list_ptr().is_none() {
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
        let s = super::reovim_qf_alloc_stack(2, 1);
        if control::reovim_qf_initialize(
            s,
            0,
            ptr::null(),
            ptr::null_mut(),
            &raw mut (*di).value,
            format,
            true,
            0,
            0,
            ptr::null(),
            ptr::null_mut(),
        ) > 0
        {
            reovim_qf_export_errors(s, None, 0, 0, list);
            super::reovim_qf_free_list((*s).list_ptr_mut(0));
        }
        super::reovim_qf_free_stack(s);
        out.add_list_ptr("items", list);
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

/// Pure Safe Rust default-value population into `DictMut`.
fn write_defaults(
    flags: i32,
    local: bool,
    out: &mut DictMut<'_>,
    mut get_winid: impl FnMut() -> i32,
    mut get_bufnr: impl FnMut() -> i32,
) -> i32 {
    let mut ok = true;
    for &(key, bit) in &DEFAULT_KEYS {
        if ok && (flags & bit) != 0 && (bit != 512 || local) {
            ok = match bit {
                1 | 16 | 2048 => out.add_empty_str(key),
                2 => out.add_empty_list(key),
                8 => out.add_number(key, get_winid() as i64),
                1024 => out.add_number(key, get_bufnr() as i64),
                _ => out.add_number(key, 0),
            };
        }
    }
    i32::from(ok)
}

/// Pure Safe Rust quickfix entry index calculation and insertion.
fn write_entry_index(l: &List, selected: i32, out: &mut DictMut<'_>) -> i32 {
    let idx = if selected == 0 {
        if l.count <= 0 { 0 } else { l.index }
    } else {
        selected
    };
    i32::from(out.add_number("idx", idx as i64))
}

fn write_context(l: &List, out: &mut DictMut<'_>) -> i32 {
    if l.context.is_null() {
        return i32::from(out.add_empty_str("context"));
    }
    // SAFETY: `l.context` is a non-null owned `Value`.
    let ctx = unsafe { &*l.context };
    i32::from(out.add_tv("context", ctx))
}

fn write_callback(l: &mut List, out: &mut DictMut<'_>) -> i32 {
    if l.callback.is_none() {
        return i32::from(out.add_empty_str("quickfixtextfunc"));
    }
    // SAFETY: `l.callback` is active; `v` is initialized by `cb_put` before `add_tv` and `clear_value`.
    unsafe {
        let mut v = retired::empty_value();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_put(&raw mut l.callback, &raw mut v);
        let ok = out.add_tv("quickfixtextfunc", &v);
        value::clear_value(&raw mut v);
        i32::from(ok)
    }
}

/// # Safety
/// Borrowed Native state and arguments retain the original Quickfix query contract.
pub(crate) unsafe fn reovim_qf_query_properties(
    w: Option<LiveWindow<'_>>,
    what: *mut Dict,
    out_ptr: *mut Dict,
) -> i32 {
    // SAFETY: `what`, `out_ptr`, and optional `w` obey Neovim quickfix query contracts.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        let what_ref = DictRef::from_ptr(what).expect("what dict is non-null");
        let mut out = DictMut::from_mut_ptr(out_ptr).expect("out dict is non-null");
        if let Some(di) = what_ref.find_item_ptr("lines") {
            return lines(what_ref, di, &mut out);
        }
        if w.is_some() {
            s = stack(w);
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
                &mut out,
                || winid(s_ref),
                || buffer_number_val(s_ref),
            );
        }
        let l = &mut *(*s).list_ptr_mut(selected);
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
                    1 => i32::from(out.add_cstr_ptr("title", l.title)),
                    4 => i32::from(out.add_number("nr", selected.wrapping_add(1) as i64)),
                    8 => i32::from(out.add_number("winid", winid(Some(&*s)) as i64)),
                    2 => {
                        let list = value::reovim_tv_list_alloc(-3);
                        reovim_qf_export_errors(s, None, selected, eidx, list);
                        out.add_list_ptr("items", list);
                        1
                    }
                    16 => write_context(l, &mut out),
                    32 => i32::from(out.add_number("id", l.id as i64)),
                    64 => write_entry_index(l, eidx, &mut out),
                    128 => i32::from(out.add_number("size", l.count as i64)),
                    256 => i32::from(out.add_number("changedtick", l.changed as i64)),
                    512 => i32::from(out.add_number("filewinid", filewinid_val(w, &*s) as i64)),
                    1024 => {
                        i32::from(out.add_number("qfbufnr", buffer_number_val(Some(&*s)) as i64))
                    }
                    2048 => write_callback(l, &mut out),
                    _ => unreachable!(),
                };
            }
        }
        status
    }
}
