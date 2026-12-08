//! Quickfix dictionary queries preserve key order, partial insertion and value owners.
use super::{Entry, List, Stack, control, retired};
use crate::safe_facade::{DictMut, DictRef};
use crate::value::{self, Dict, DictItem, List as Values, Value, window};
use core::{ffi::c_void, ptr};

pub(super) unsafe fn ll_window(w: *const c_void) -> bool {
    // SAFETY: Caller passes a valid `win_T*` on the editor main thread.
    unsafe {
        let b = *w
            .cast::<u8>()
            .add(crate::value::window::WIN_BUFFER)
            .cast::<*mut c_void>();
        crate::storage::buffer::reovim_buffer_type(b, 2)
            && !(*w
                .cast::<u8>()
                .add(crate::quickfix::OFF_WIN_LL_REF)
                .cast::<*mut Stack>())
            .is_null()
    }
}

unsafe fn stack(w: *const c_void) -> *mut Stack {
    // SAFETY: Caller passes NULL or a valid `win_T*`; global quickfix stack is initialized.
    unsafe {
        if w.is_null() {
            *super::global()
        } else {
            *w.cast::<u8>()
                .add(if ll_window(w) {
                    crate::quickfix::OFF_WIN_LL_REF
                } else {
                    crate::quickfix::OFF_WIN_LL
                })
                .cast::<*mut Stack>()
        }
    }
}

unsafe fn is_window(w: *const c_void, s: *const Stack) -> i32 {
    // SAFETY: Caller passes valid `win_T*` and `qf_info_T*` pointers on the main thread.
    unsafe {
        let b = *w
            .cast::<u8>()
            .add(crate::value::window::WIN_BUFFER)
            .cast::<*mut c_void>();
        if window::reovim_buf_valid(b) && crate::storage::buffer::reovim_buffer_type(b, 2) {
            let r = *w
                .cast::<u8>()
                .add(crate::quickfix::OFF_WIN_LL_REF)
                .cast::<*const Stack>();
            if ((*s).kind == 0 && r.is_null()) || ((*s).kind == 1 && r == s) {
                return 1;
            }
        }
        0
    }
}

unsafe fn find_window(s: *const Stack) -> *mut c_void {
    // SAFETY: `firstwin` list and `s` remain valid across this read-only walk.
    unsafe {
        let mut w = *crate::value::window::host::first_win();
        while !w.is_null() {
            if is_window(w, s) != 0 {
                return w;
            }
            w = *w
                .cast::<u8>()
                .add(crate::value::window::WIN_NEXT)
                .cast::<*mut c_void>();
        }
        ptr::null_mut()
    }
}

unsafe fn find_file_window(s: *const Stack) -> *mut c_void {
    // SAFETY: `firstwin` list and `s` remain valid across this read-only walk.
    unsafe {
        let mut w = *crate::value::window::host::first_win();
        while !w.is_null() {
            if *w
                .cast::<u8>()
                .add(crate::quickfix::OFF_WIN_LL)
                .cast::<*const Stack>()
                == s
                && !crate::storage::buffer::reovim_buffer_type(
                    *w.cast::<u8>()
                        .add(crate::value::window::WIN_BUFFER)
                        .cast::<*mut c_void>(),
                    2,
                )
            {
                return w;
            }
            w = *w
                .cast::<u8>()
                .add(crate::value::window::WIN_NEXT)
                .cast::<*mut c_void>();
        }
        ptr::null_mut()
    }
}

unsafe fn winid(s: *const Stack) -> i32 {
    if s.is_null() {
        return 0;
    }
    // SAFETY: `s` is non-null; `find_window` returns NULL or a valid `win_T*`.
    unsafe {
        let w = find_window(s);
        if w.is_null() {
            0
        } else {
            *w.cast::<u8>()
                .add(crate::value::window::WIN_HANDLE)
                .cast::<i32>()
        }
    }
}

unsafe fn buffer_number_val(s: *const Stack) -> i32 {
    // SAFETY: If `s` is non-null, `(*s).buffer` is a valid buffer number to query.
    unsafe {
        if !s.is_null() && !window::reovim_buflist_findnr((*s).buffer).is_null() {
            (*s).buffer
        } else {
            0
        }
    }
}

unsafe fn filewinid_val(w: *const c_void, s: *const Stack) -> i32 {
    // SAFETY: `w` and `s` are valid main-thread pointers when non-null.
    unsafe {
        if !w.is_null() && ll_window(w) {
            let other = find_file_window(s);
            if !other.is_null() {
                return *other
                    .cast::<u8>()
                    .add(crate::value::window::WIN_HANDLE)
                    .cast::<i32>();
            }
        }
        0
    }
}

unsafe fn entry(e: *mut Entry, list: *mut Values) -> i32 {
    // SAFETY: `e` is a valid `qfline_T*` and `list` is a valid `list_T*`.
    unsafe {
        let ent = &*e;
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

unsafe fn errors(
    mut s: *mut Stack,
    w: *mut c_void,
    mut index: i32,
    selected: i32,
    list: *mut Values,
) -> i32 {
    // SAFETY: `s`/`w` and `list` obey Neovim quickfix main-thread contracts.
    unsafe {
        if s.is_null() {
            s = stack(w);
            if s.is_null() {
                return 0;
            }
        }
        if selected < 0 {
            return 1;
        }
        if index == -1 {
            index = (*s).current;
        }
        if index < 0 || index >= (*s).count {
            return 0;
        }
        let Some(l) = (*s).get_mut(index as usize) else {
            return 0;
        };
        if l.count <= 0 {
            return 0;
        }
        let l: *mut List = l;
        if selected > (*l).count {
            return 1;
        }
        if selected > (*l).count / 2 {
            let mut e = (*l).last;
            for i in (selected..=(*l).count).rev() {
                if ptr::read_volatile(retired::got_int_ptr()) || e.is_null() {
                    break;
                }
                if i == selected {
                    return entry(e, list);
                }
                e = (*e).previous;
            }
            return 1;
        }
        let mut e = (*l).first;
        let mut i = 1;
        while !ptr::read_volatile(retired::got_int_ptr()) && i <= (*l).count && !e.is_null() {
            if selected > 0 {
                if selected == i {
                    return entry(e, list);
                }
            } else if entry(e, list) == 0 {
                return 0;
            }
            i += 1;
            e = (*e).next;
        }
        1
    }
}

unsafe fn lines(what: DictRef<'_>, di: *mut DictItem, out: &mut DictMut<'_>) -> i32 {
    // SAFETY: `di` is a valid `DictItem*` owned by `what`; `p_efm_ptr` is initialized.
    unsafe {
        let di_ref = crate::safe_facade::TypvalRef::from_ref(&(*di).value);
        if di_ref.as_list_ptr().is_none() {
            return 0;
        }
        let mut format = *retired::p_efm_ptr();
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
            errors(s, ptr::null_mut(), 0, 0, list);
            super::reovim_qf_free_list((*s).lists);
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

unsafe fn write_context(l: &List, out: &mut DictMut<'_>) -> i32 {
    if l.context.is_null() {
        return i32::from(out.add_empty_str("context"));
    }
    // SAFETY: `l.context` is a non-null owned `Value`; `out` is a valid mutable `Dict`.
    unsafe {
        let di = value::reovim_tv_dict_item_alloc_len(c"context".as_ptr().cast(), 7);
        value::reovim_tv_copy(l.context, &raw mut (*di).value);
        let status = value::reovim_tv_dict_add(out.as_mut_ptr(), di);
        if status == 0 {
            value::reovim_tv_dict_item_free(di);
        }
        status
    }
}

unsafe fn write_callback(l: &mut List, out: &mut DictMut<'_>) -> i32 {
    if l.callback.kind == 0 {
        return i32::from(out.add_empty_str("quickfixtextfunc"));
    }
    // SAFETY: `l.callback` is active; `v` is initialized by `cb_put` before `add_tv` and `clear_value`.
    unsafe {
        let mut v = core::mem::MaybeUninit::<Value>::uninit();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_put(&raw mut l.callback, v.as_mut_ptr());
        let val = v.assume_init_ref();
        let ok = out.add_tv("quickfixtextfunc", val);
        value::clear_value(v.as_mut_ptr());
        i32::from(ok)
    }
}

unsafe fn properties(w: *mut c_void, what: *mut Dict, out_ptr: *mut Dict) -> i32 {
    // SAFETY: `what`, `out_ptr`, and optional `w` obey Neovim quickfix query contracts.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        let what_ref = DictRef::from_ptr(what).expect("what dict is non-null");
        let mut out = DictMut::from_mut_ptr(out_ptr).expect("out dict is non-null");
        if let Some(di) = what_ref.find_item_ptr("lines") {
            return lines(what_ref, di, &mut out);
        }
        if !w.is_null() {
            s = stack(w);
        }
        let local = !w.is_null();
        let mask = query_flags(what_ref, local);
        let mut selected = -1;
        if !s.is_null() && (*s).count > 0 {
            selected = resolve_query_index((*s).current, (*s).count, what_ref, |id| {
                (*s).id_index(id).map_or(-1, |i| i as i32)
            });
        }
        if s.is_null() || (*s).count <= 0 || selected == -1 {
            return write_defaults(mask, local, &mut out, || winid(s), || buffer_number_val(s));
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
                    8 => i32::from(out.add_number("winid", winid(s) as i64)),
                    2 => {
                        let list = value::reovim_tv_list_alloc(-3);
                        errors(s, ptr::null_mut(), selected, eidx, list);
                        out.add_list_ptr("items", list);
                        1
                    }
                    16 => write_context(l, &mut out),
                    32 => i32::from(out.add_number("id", l.id as i64)),
                    64 => write_entry_index(l, eidx, &mut out),
                    128 => i32::from(out.add_number("size", l.count as i64)),
                    256 => i32::from(out.add_number("changedtick", l.changed as i64)),
                    512 => i32::from(out.add_number("filewinid", filewinid_val(w, s) as i64)),
                    1024 => i32::from(out.add_number("qfbufnr", buffer_number_val(s) as i64)),
                    2048 => write_callback(l, &mut out),
                    _ => unreachable!(),
                };
            }
        }
        status
    }
}

macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed Native state and arguments retain the original Quickfix query contract.
        pub unsafe extern "C" fn $symbol($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys the Quickfix query FFI contract.
            unsafe { $kernel($($arg),*) }
        }
    };
}
export!(reovim_qf_export_errors, errors, (s: *mut Stack, w: *mut c_void, index: i32, selected: i32, list: *mut Values) -> i32);
export!(reovim_qf_query_properties, properties, (w: *mut c_void, what: *mut Dict, out: *mut Dict) -> i32);
export!(reovim_qf_is_window, is_window, (w: *const c_void, s: *const Stack) -> i32);
export!(reovim_qf_find_window, find_window, (s: *const Stack) -> *mut c_void);
export!(reovim_qf_find_file_window, find_file_window, (s: *const Stack) -> *mut c_void);
