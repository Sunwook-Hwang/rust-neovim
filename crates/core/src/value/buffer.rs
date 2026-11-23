//! Buffer queries and context switching borrow editor objects without copying them.
use super::*;
mod retired;
#[repr(C)]
pub struct BufferHost {
    pub values: *const ValueHost,
    pub current_buf: *mut *mut c_void,
    pub first_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub current_tab: *mut *mut c_void,
    pub first_tab: *mut *mut c_void,
    pub command_buf: *mut *mut c_void,
    pub visual_active: *mut bool,
    pub swap_action: *mut i32,
    pub emsg_off: *mut i32,
    pub did_emsg: *mut i32,
    pub buf_next: usize,
    pub buf_name: usize,
    pub buf_fullname: usize,
    pub buf_number: usize,
    pub buf_loaded: usize,
    pub buf_lines: usize,
    pub buf_listed: usize,
    pub buf_changed: usize,
    pub buf_nwindows: usize,
    pub buf_vars: usize,
    pub buf_last_used: usize,
    pub buf_wininfo_len: usize,
    pub buf_wininfo_data: usize,
    pub wininfo_window: usize,
    pub win_buffer: usize,
    pub win_next: usize,
    pub win_handle: usize,
    pub win_cursor_line: usize,
    pub tab_next: usize,
    pub tab_firstwin: usize,
    pub first_win: *mut *mut c_void,
    pub cob_window: usize,
    pub cob_aco: usize,
    pub cob_using: usize,
    pub cob_visual: usize,
    pub ref_buffer: usize,
    pub cob_size: usize,
    pub find_nr: unsafe extern "C" fn(i32) -> *mut c_void,
    pub find_name: unsafe extern "C" fn(*const u8) -> *mut c_void,
    pub url: unsafe extern "C" fn(*const u8) -> bool,
    pub nofilename: unsafe extern "C" fn(*mut c_void) -> bool,
    pub prep: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub restore: unsafe extern "C" fn(*mut c_void),
    pub buf_arg: unsafe extern "C" fn(*mut Value) -> *mut c_void,
    pub get_buf: unsafe extern "C" fn(*mut Value, bool) -> *mut c_void,
    pub get_arg: unsafe extern "C" fn(*mut Value) -> *mut c_void,
    pub check_arg: unsafe extern "C" fn(*const Value) -> bool,
    pub new_buf: unsafe extern "C" fn(*const u8) -> *mut c_void,
    pub ensure_loaded: unsafe extern "C" fn(*mut c_void),
    pub has_winnr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool,
    pub find_lnum: unsafe extern "C" fn(*mut c_void) -> i32,
    pub changed: unsafe extern "C" fn(*mut c_void) -> bool,
    pub changedtick: unsafe extern "C" fn(*mut c_void) -> i64,
    pub has_signs: unsafe extern "C" fn(*mut c_void) -> bool,
    pub signs: unsafe extern "C" fn(*mut c_void) -> *mut List,
    pub line: unsafe extern "C" fn(*mut c_void, i32) -> *const u8,
    pub line_len: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub lnum_buf: unsafe extern "C" fn(*mut Value, *mut c_void) -> i32,
    pub lnum: unsafe extern "C" fn(*mut Value) -> i32,
    pub unblock: unsafe extern "C" fn(),
    pub ref_valid: unsafe extern "C" fn(*mut c_void) -> bool,
    pub cursor: *const crate::cursor::CursorHost,
    pub sync_once: *mut i32,
    pub undo_sync: unsafe extern "C" fn(bool),
    pub undo_save: unsafe extern "C" fn(i32, i32) -> i32,
    pub delete_line: unsafe extern "C" fn(i32),
    pub deleted: unsafe extern "C" fn(i32, i32),
    pub evaluator: *const expression::evaluator::EvaluatorHost,
    pub expression: *const expression::ExpressionHost,
    pub secure: unsafe extern "C" fn() -> bool,
    pub undo_sub: unsafe extern "C" fn(i32) -> i32,
    pub replace: unsafe extern "C" fn(i32, *const u8, bool) -> i32,
    pub append: unsafe extern "C" fn(i32, *const u8, i32, bool) -> i32,
    pub inserted: unsafe extern "C" fn(i32, i32, i32, i32),
    pub appended: unsafe extern "C" fn(i32, i32),

    pub add_buffer: unsafe extern "C" fn(*const u8, i32) -> i32,
    pub prompt: unsafe extern "C" fn(*mut c_void) -> bool,
    pub block: unsafe extern "C" fn(),
    pub set_ref: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub prompt_new_line: usize,
    pub prompt_line: usize,
    pub prompt_callback: usize,
    pub prompt_interrupt: usize,
    pub prompt_text: usize,
    pub prompt_column: usize,
    pub win_cursor_column: usize,
    pub prompt_string: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub replace_buffer: unsafe extern "C" fn(*mut c_void, i32, *const u8, bool, bool) -> i32,
    pub splice_columns: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32),
    pub changed_lines: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, bool),
    pub clear_undo: unsafe extern "C" fn(*mut c_void),
}
macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments and borrowed editor objects satisfy the pinned C operation's contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol($($arg: $ty,)* host: *const BufferHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
        }
    };
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}
unsafe fn equal(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
unsafe fn find_buffer(h: &BufferHost, arg: *mut Value) -> *mut c_void {
    unsafe {
        if (*arg).kind == NUMBER {
            return (h.find_nr)((*arg).data.number as i32);
        }
        if (*arg).kind != STRING || (*arg).data.string.is_null() {
            return ptr::null_mut();
        }
        let name = (*arg).data.string;
        let found = (h.find_name)(name);
        if !found.is_null() {
            return found;
        }
        let mut b = *h.first_buf;
        while !b.is_null() {
            let s: *const u8 = load(b, h.buf_name);
            if !s.is_null() && ((h.url)(s) || (h.nofilename)(b)) && equal(s, name) {
                return b;
            }
            b = load(b, h.buf_next);
        }
        ptr::null_mut()
    }
}
export!(reovim_find_buffer, find_buffer, (arg: *mut Value) -> *mut c_void);
unsafe fn find_win_for_curbuf(h: &BufferHost) {
    unsafe {
        let b = *h.current_buf;
        let n: usize = load(b, h.buf_wininfo_len);
        let items: *const *mut c_void = load(b, h.buf_wininfo_data);
        for i in 0..n {
            let w: *mut c_void = load(*items.add(i), h.wininfo_window);
            if !w.is_null() && load::<*mut c_void>(w, h.win_buffer) == b {
                *h.current_win = w;
                break;
            }
        }
    }
}
export!(reovim_find_win_for_curbuf, find_win_for_curbuf, () -> ());
unsafe fn change_other_buffer_prepare(h: &BufferHost, cob: *mut c_void, b: *mut c_void) {
    unsafe {
        ptr::write_bytes(cob.cast::<u8>(), 0, h.cob_size);
        *field::<i32>(cob, h.cob_visual) = i32::from(*h.visual_active);
        *h.visual_active = false;
        *field::<*mut c_void>(cob, h.cob_window) = *h.current_win;
        *h.current_buf = b;
        find_win_for_curbuf(h);
        if load::<*mut c_void>(*h.current_win, h.win_buffer) != b {
            *h.current_buf = load(*h.current_win, h.win_buffer);
            (h.prep)(field::<u8>(cob, h.cob_aco).cast(), b);
            *field::<i32>(cob, h.cob_using) = 1;
        }
    }
}
export!(reovim_change_other_buffer_prepare, change_other_buffer_prepare, (cob: *mut c_void, b: *mut c_void) -> ());
unsafe fn change_other_buffer_restore(h: &BufferHost, cob: *mut c_void) {
    unsafe {
        if load::<i32>(cob, h.cob_using) != 0 {
            (h.restore)(field::<u8>(cob, h.cob_aco).cast());
        } else {
            *h.current_win = load(cob, h.cob_window);
            *h.current_buf = load(*h.current_win, h.win_buffer);
        }
        *h.visual_active = load::<i32>(cob, h.cob_visual) != 0;
    }
}
export!(reovim_change_other_buffer_restore, change_other_buffer_restore, (cob: *mut c_void) -> ());
unsafe fn f_bufload(h: &BufferHost, a: *mut Value, _ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let b = (h.get_arg)(a);
        if !b.is_null() {
            if *h.swap_action != 4 {
                *h.swap_action = 0;
            }
            (h.ensure_loaded)(b);
        }
    }
}
export!(reovim_f_bufload,f_bufload,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn f_bufname(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let b = if (*a).kind == UNKNOWN {
            *h.current_buf
        } else {
            (h.buf_arg)(a)
        };
        if !b.is_null() {
            let s: *const u8 = load(b, h.buf_name);
            if !s.is_null() {
                (*ret).data.string = duplicate(&*h.values, s, garray::string_len(s));
            }
        }
    }
}
export!(reovim_f_bufname,f_bufname,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn f_bufnr(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        (*ret).data.number = -1;
        let mut b;
        if (*a).kind == UNKNOWN {
            b = *h.current_buf;
        } else {
            if !(h.check_arg)(a) {
                return;
            }
            *h.emsg_off += 1;
            b = (h.get_buf)(a, false);
            *h.emsg_off -= 1;
        }
        let mut error = false;
        if b.is_null()
            && (*a.add(1)).kind != UNKNOWN
            && value_number(&*h.values, a.add(1), &mut error) != 0
            && !error
        {
            let mut buf = [0u8; 65];
            let s = value_string(&*h.values, a, buf.as_mut_ptr());
            if !s.is_null() {
                b = (h.new_buf)(s);
            }
        }
        if !b.is_null() {
            (*ret).data.number = i64::from(load::<i32>(b, h.buf_number));
        }
    }
}
export!(reovim_f_bufnr,f_bufnr,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn buf_win_common(h: &BufferHost, a: *mut Value, ret: *mut Value, get_nr: bool) {
    unsafe {
        let b = (h.buf_arg)(a);
        (*ret).data.number = -1;
        if b.is_null() {
            return;
        }
        let tab = *h.current_tab;
        let mut w = *h.first_win;
        let mut nr = 0;
        while !w.is_null() {
            let eligible = !get_nr || (h.has_winnr)(w, tab);
            if get_nr && eligible {
                nr += 1;
            }
            if eligible && load::<*mut c_void>(w, h.win_buffer) == b {
                (*ret).data.number = i64::from(if get_nr {
                    nr
                } else {
                    load::<i32>(w, h.win_handle)
                });
                break;
            }
            w = load(w, h.win_next);
        }
    }
}
export!(reovim_buf_win_common,buf_win_common,(a: *mut Value,ret: *mut Value,get_nr: bool) -> ());
unsafe fn all_windows(h: &BufferHost, mut visit: impl FnMut(*mut c_void)) {
    unsafe {
        let mut t = *h.first_tab;
        while !t.is_null() {
            let mut w = if t == *h.current_tab {
                *h.first_win
            } else {
                load::<*mut c_void>(t, h.tab_firstwin)
            };
            while !w.is_null() {
                visit(w);
                w = load(w, h.win_next);
            }
            t = load(t, h.tab_next);
        }
    }
}
unsafe fn get_buffer_info(h: &BufferHost, b: *mut c_void) -> *mut Dict {
    unsafe { get_buffer_info_windows(h, b, None) }
}
unsafe fn get_buffer_info_windows(
    h: &BufferHost,
    b: *mut c_void,
    snapshot: Option<&[(usize, usize, i32)]>,
) -> *mut Dict {
    unsafe {
        let v = &*h.values;
        let d = dict_alloc(v);
        let nr = |key: &[u8], n: i64| {
            dict_add_nr(v, d, key.as_ptr(), key.len(), n);
        };
        nr(b"bufnr", i64::from(load::<i32>(b, h.buf_number)));
        let name: *const u8 = load(b, h.buf_fullname);
        dict_add_str_len(
            v,
            d,
            b"name".as_ptr(),
            4,
            if name.is_null() { v.empty } else { name },
            -1,
        );
        nr(
            b"lnum",
            i64::from(if b == *h.current_buf {
                load::<i32>(*h.current_win, h.win_cursor_line)
            } else {
                (h.find_lnum)(b)
            }),
        );
        nr(b"linecount", i64::from(load::<i32>(b, h.buf_lines)));
        let loaded = !load::<*mut c_void>(b, h.buf_loaded).is_null();
        nr(b"loaded", i64::from(loaded));
        nr(b"listed", i64::from(load::<i32>(b, h.buf_listed)));
        nr(b"changed", i64::from((h.changed)(b)));
        nr(b"changedtick", (h.changedtick)(b));
        nr(
            b"hidden",
            i64::from(loaded && load::<i32>(b, h.buf_nwindows) == 0),
        );
        nr(b"command", i64::from(b == *h.command_buf));
        dict_add_dict(v, d, b"variables".as_ptr(), 9, load(b, h.buf_vars));
        let windows = list_alloc(v, -3);
        if let Some(items) = snapshot {
            let key = b as usize;
            let first = items.partition_point(|&(buffer, _, _)| buffer < key);
            for &(buffer, _, handle) in &items[first..] {
                if buffer != key {
                    break;
                }
                list_append_number(v, windows, i64::from(handle));
            }
        } else {
            all_windows(h, |w| {
                if load::<*mut c_void>(w, h.win_buffer) == b {
                    list_append_number(v, windows, i64::from(load::<i32>(w, h.win_handle)));
                }
            });
        }
        dict_add_list(v, d, b"windows".as_ptr(), 7, windows);
        if (h.has_signs)(b) {
            dict_add_list(v, d, b"signs".as_ptr(), 5, (h.signs)(b));
        }
        nr(b"lastused", load::<i64>(b, h.buf_last_used));
        d
    }
}
export!(reovim_get_buffer_info,get_buffer_info,(b: *mut c_void) -> *mut Dict);
unsafe fn f_getbufinfo(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let v = &*h.values;
        let l = list_alloc_ret(v, ret, -3);
        let mut selected = ptr::null_mut();
        let mut flags = [false; 3];
        if (*a).kind == DICT {
            let d = (*a).data.dict;
            if !d.is_null() {
                for (i, key) in [b"buflisted".as_slice(), b"bufloaded", b"bufmodified"]
                    .iter()
                    .enumerate()
                {
                    let di = dict_find(v, d, key.as_ptr(), key.len() as isize);
                    flags[i] = !di.is_null()
                        && value_number(v, &raw const (*di).value, ptr::null_mut()) != 0;
                }
            }
        } else if (*a).kind != UNKNOWN {
            selected = (h.buf_arg)(a);
            if selected.is_null() {
                return;
            }
        }
        if !selected.is_null() {
            list_append_dict(v, l, get_buffer_info(h, selected));
            return;
        }
        // Snapshot only handles and buffer identities within this non-callback query.
        // The ordinal preserves Native tab/window order after grouping by buffer.
        let mut snapshot = Vec::new();
        let first = *h.first_buf;
        let multiple = !first.is_null() && !load::<*mut c_void>(first, h.buf_next).is_null();
        if multiple {
            all_windows(h, |w| {
                snapshot.push((
                    load::<*mut c_void>(w, h.win_buffer) as usize,
                    snapshot.len(),
                    load::<i32>(w, h.win_handle),
                ));
            });
            snapshot.sort_unstable_by_key(|&(buffer, ordinal, _)| (buffer, ordinal));
        }
        let mut b = *h.first_buf;
        while !b.is_null() {
            if !(flags[0] && load::<i32>(b, h.buf_listed) == 0
                || flags[1] && load::<*mut c_void>(b, h.buf_loaded).is_null()
                || flags[2] && load::<i32>(b, h.buf_changed) == 0)
            {
                list_append_dict(
                    v,
                    l,
                    get_buffer_info_windows(h, b, multiple.then_some(snapshot.as_slice())),
                );
            }
            b = load(b, h.buf_next);
        }
    }
}
export!(reovim_f_getbufinfo,f_getbufinfo,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn get_buffer_lines(
    h: &BufferHost,
    b: *mut c_void,
    mut start: i32,
    mut end: i32,
    retlist: bool,
    ret: *mut Value,
) {
    unsafe {
        let v = &*h.values;
        (*ret).kind = if retlist { LIST } else { STRING };
        (*ret).data.string = ptr::null_mut();
        if b.is_null() || load::<*mut c_void>(b, h.buf_loaded).is_null() || start < 0 || end < start
        {
            if retlist {
                list_alloc_ret(v, ret, 0);
            }
            return;
        }
        let count: i32 = load(b, h.buf_lines);
        if retlist {
            start = start.max(1);
            end = end.min(count);
            let l = list_alloc_ret(v, ret, (end - start + 1) as isize);
            while start <= end {
                let s = (h.line)(b, start);
                list_append_string(v, l, s, (h.line_len)(b, start) as isize);
                start += 1;
            }
        } else if start >= 1 && start <= count {
            let s = (h.line)(b, start);
            (*ret).data.string = duplicate(v, s, (h.line_len)(b, start) as usize);
        }
    }
}
export!(reovim_get_buffer_lines,get_buffer_lines,(b: *mut c_void,start: i32,end: i32,retlist: bool,ret: *mut Value) -> ());
unsafe fn getbufline(h: &BufferHost, a: *mut Value, ret: *mut Value, retlist: bool) {
    unsafe {
        let before = *h.did_emsg;
        let b = (h.buf_arg)(a);
        let start = (h.lnum_buf)(a.add(1), b);
        if *h.did_emsg > before {
            return;
        }
        let end = if (*a.add(2)).kind == UNKNOWN {
            start
        } else {
            (h.lnum_buf)(a.add(2), b)
        };
        get_buffer_lines(h, b, start, end, retlist, ret);
    }
}
export!(reovim_getbufline,getbufline,(a: *mut Value,ret: *mut Value,retlist: bool) -> ());
unsafe fn f_getline(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let start = (h.lnum)(a);
        let retlist = (*a.add(1)).kind != UNKNOWN;
        let end = if retlist { (h.lnum)(a.add(1)) } else { start };
        get_buffer_lines(h, *h.current_buf, start, end, retlist, ret);
    }
}
export!(reovim_f_getline,f_getline,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn restore_buffer(h: &BufferHost, save: *mut c_void) {
    unsafe {
        (h.unblock)();
        if (h.ref_valid)(save) {
            *field::<i32>(*h.current_buf, h.buf_nwindows) -= 1;
            let b: *mut c_void = load(save, h.ref_buffer);
            *field::<*mut c_void>(*h.current_win, h.win_buffer) = b;
            *h.current_buf = b;
            *field::<i32>(b, h.buf_nwindows) += 1;
        }
    }
}
export!(reovim_restore_buffer,restore_buffer,(save: *mut c_void) -> ());

/// # Safety
/// Output is writable for capacity usize values, or is null for a size query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<BufferHost>(),
        core::mem::align_of::<BufferHost>(),
        core::mem::offset_of!(BufferHost, values),
        core::mem::offset_of!(BufferHost, current_buf),
        core::mem::offset_of!(BufferHost, first_buf),
        core::mem::offset_of!(BufferHost, current_win),
        core::mem::offset_of!(BufferHost, current_tab),
        core::mem::offset_of!(BufferHost, first_tab),
        core::mem::offset_of!(BufferHost, command_buf),
        core::mem::offset_of!(BufferHost, visual_active),
        core::mem::offset_of!(BufferHost, swap_action),
        core::mem::offset_of!(BufferHost, emsg_off),
        core::mem::offset_of!(BufferHost, did_emsg),
        core::mem::offset_of!(BufferHost, buf_next),
        core::mem::offset_of!(BufferHost, buf_name),
        core::mem::offset_of!(BufferHost, buf_fullname),
        core::mem::offset_of!(BufferHost, buf_number),
        core::mem::offset_of!(BufferHost, buf_loaded),
        core::mem::offset_of!(BufferHost, buf_lines),
        core::mem::offset_of!(BufferHost, buf_listed),
        core::mem::offset_of!(BufferHost, buf_changed),
        core::mem::offset_of!(BufferHost, buf_nwindows),
        core::mem::offset_of!(BufferHost, buf_vars),
        core::mem::offset_of!(BufferHost, buf_last_used),
        core::mem::offset_of!(BufferHost, buf_wininfo_len),
        core::mem::offset_of!(BufferHost, buf_wininfo_data),
        core::mem::offset_of!(BufferHost, wininfo_window),
        core::mem::offset_of!(BufferHost, win_buffer),
        core::mem::offset_of!(BufferHost, win_next),
        core::mem::offset_of!(BufferHost, win_handle),
        core::mem::offset_of!(BufferHost, win_cursor_line),
        core::mem::offset_of!(BufferHost, tab_next),
        core::mem::offset_of!(BufferHost, tab_firstwin),
        core::mem::offset_of!(BufferHost, first_win),
        core::mem::offset_of!(BufferHost, cob_window),
        core::mem::offset_of!(BufferHost, cob_aco),
        core::mem::offset_of!(BufferHost, cob_using),
        core::mem::offset_of!(BufferHost, cob_visual),
        core::mem::offset_of!(BufferHost, ref_buffer),
        core::mem::offset_of!(BufferHost, cob_size),
        core::mem::offset_of!(BufferHost, find_nr),
        core::mem::offset_of!(BufferHost, find_name),
        core::mem::offset_of!(BufferHost, url),
        core::mem::offset_of!(BufferHost, nofilename),
        core::mem::offset_of!(BufferHost, prep),
        core::mem::offset_of!(BufferHost, restore),
        core::mem::offset_of!(BufferHost, buf_arg),
        core::mem::offset_of!(BufferHost, get_buf),
        core::mem::offset_of!(BufferHost, get_arg),
        core::mem::offset_of!(BufferHost, check_arg),
        core::mem::offset_of!(BufferHost, new_buf),
        core::mem::offset_of!(BufferHost, ensure_loaded),
        core::mem::offset_of!(BufferHost, has_winnr),
        core::mem::offset_of!(BufferHost, find_lnum),
        core::mem::offset_of!(BufferHost, changed),
        core::mem::offset_of!(BufferHost, changedtick),
        core::mem::offset_of!(BufferHost, has_signs),
        core::mem::offset_of!(BufferHost, signs),
        core::mem::offset_of!(BufferHost, line),
        core::mem::offset_of!(BufferHost, line_len),
        core::mem::offset_of!(BufferHost, lnum_buf),
        core::mem::offset_of!(BufferHost, lnum),
        core::mem::offset_of!(BufferHost, unblock),
        core::mem::offset_of!(BufferHost, ref_valid),
        core::mem::offset_of!(BufferHost, cursor),
        core::mem::offset_of!(BufferHost, sync_once),
        core::mem::offset_of!(BufferHost, undo_sync),
        core::mem::offset_of!(BufferHost, undo_save),
        core::mem::offset_of!(BufferHost, delete_line),
        core::mem::offset_of!(BufferHost, deleted),
        core::mem::offset_of!(BufferHost, evaluator),
        core::mem::offset_of!(BufferHost, expression),
        core::mem::offset_of!(BufferHost, secure),
        core::mem::offset_of!(BufferHost, undo_sub),
        core::mem::offset_of!(BufferHost, replace),
        core::mem::offset_of!(BufferHost, append),
        core::mem::offset_of!(BufferHost, inserted),
        core::mem::offset_of!(BufferHost, appended),
        core::mem::offset_of!(BufferHost, add_buffer),
        core::mem::offset_of!(BufferHost, prompt),
        core::mem::offset_of!(BufferHost, block),
        core::mem::offset_of!(BufferHost, set_ref),
        core::mem::offset_of!(BufferHost, prompt_new_line),
        core::mem::offset_of!(BufferHost, prompt_line),
        core::mem::offset_of!(BufferHost, prompt_callback),
        core::mem::offset_of!(BufferHost, prompt_interrupt),
        core::mem::offset_of!(BufferHost, prompt_text),
        core::mem::offset_of!(BufferHost, prompt_column),
        core::mem::offset_of!(BufferHost, win_cursor_column),
        core::mem::offset_of!(BufferHost, prompt_string),
        core::mem::offset_of!(BufferHost, replace_buffer),
        core::mem::offset_of!(BufferHost, splice_columns),
        core::mem::offset_of!(BufferHost, changed_lines),
        core::mem::offset_of!(BufferHost, clear_undo),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}
unsafe fn f_deletebufline(
    h: &BufferHost,
    a: *mut Value,
    ret: *mut Value,
    _data: *mut c_void,
    context: *mut c_void,
) {
    unsafe {
        let before = *h.did_emsg;
        (*ret).data.number = 1;
        let b = (h.get_buf)(a, false);
        if b.is_null() {
            return;
        }
        let first = (h.lnum_buf)(a.add(1), b);
        if *h.did_emsg > before {
            return;
        }
        let mut last = if (*a.add(2)).kind != UNKNOWN {
            (h.lnum_buf)(a.add(2), b)
        } else {
            first
        };
        if load::<*mut c_void>(b, h.buf_loaded).is_null()
            || first < 1
            || first > load::<i32>(b, h.buf_lines)
            || last < first
        {
            return;
        }
        let current = b == *h.current_buf;
        if !current {
            change_other_buffer_prepare(h, context, b);
        }
        last = last.min(load::<i32>(*h.current_buf, h.buf_lines));
        let count = last - first + 1;
        if *h.sync_once == 2 {
            *h.sync_once = 1;
            (h.undo_sync)(true);
        }
        if (h.undo_save)(first - 1, last + 1) != 0 {
            for _ in first..=last {
                (h.delete_line)(first);
            }
            all_windows(h, |w| {
                let wb = load::<*mut c_void>(w, h.win_buffer);
                if wb == b {
                    let line = field::<i32>(w, h.win_cursor_line);
                    if *line > last {
                        *line -= count;
                    } else if *line > first {
                        *line = first;
                    }
                    if *line > load::<i32>(wb, h.buf_lines) {
                        *line = load(wb, h.buf_lines);
                    }
                }
            });
            crate::cursor::reovim_check_cursor_col(*h.current_win, h.cursor);
            (h.deleted)(first, count);
            (*ret).data.number = 0;
        }
        if !current {
            change_other_buffer_restore(h, context);
        }
    }
}
export!(reovim_f_deletebufline,f_deletebufline,(a:*mut Value,ret:*mut Value,data:*mut c_void,context:*mut c_void) -> ());

#[repr(C, align(16))]
struct ChangeContext([core::mem::MaybeUninit<u8>; 256]);
unsafe fn set_buffer_lines(
    h: &BufferHost,
    buffer: *mut c_void,
    number: i32,
    append: bool,
    lines: *mut Value,
    result: *mut Value,
) {
    unsafe {
        let mut line_number = number.wrapping_add(i32::from(append));
        let mut added = 0;
        let current = buffer == *h.current_buf;
        if buffer.is_null()
            || (!current && load::<*mut c_void>(buffer, h.buf_loaded).is_null())
            || line_number < 1
        {
            (*result).data.number = 1;
            return;
        }
        let mut context = core::mem::MaybeUninit::<ChangeContext>::uninit();
        let context = context.as_mut_ptr().cast();
        if !current {
            change_other_buffer_prepare(h, context, buffer);
        }
        let append_number = if append {
            line_number - 1
        } else {
            load::<i32>(*h.current_buf, h.buf_lines)
        };
        let mut list = ptr::null_mut::<List>();
        let mut item = ptr::null_mut::<ListItem>();
        let mut line = ptr::null_mut::<u8>();
        let mut empty = false;
        if (*lines).kind == LIST {
            list = (*lines).data.list;
            if list.is_null() || (*list).len == 0 {
                empty = true;
            } else {
                item = (*list).first;
            }
        } else {
            line = expression::evaluator::parser::reovim_typval_tostring(h.evaluator, lines, false);
        }
        if !empty {
            loop {
                if (*lines).kind == LIST {
                    if item.is_null() {
                        break;
                    }
                    ((*h.values).free)(line.cast());
                    line = expression::evaluator::parser::reovim_typval_tostring(
                        h.evaluator,
                        ptr::addr_of_mut!((*item).value),
                        false,
                    );
                    item = (*item).next;
                }
                (*result).data.number = 1;
                if line.is_null()
                    || line_number > load::<i32>(*h.current_buf, h.buf_lines).wrapping_add(1)
                {
                    break;
                }
                if *h.sync_once == 2 {
                    *h.sync_once = 1;
                    (h.undo_sync)(true);
                }
                if !append && line_number <= load::<i32>(*h.current_buf, h.buf_lines) {
                    let old = (h.line)(*h.current_buf, line_number);
                    let old_length = garray::string_len(old) as i32;
                    if (h.undo_sub)(line_number) != 0 && (h.replace)(line_number, line, true) != 0 {
                        (h.inserted)(line_number, 0, old_length, garray::string_len(line) as i32);
                        if current && line_number == load::<i32>(*h.current_win, h.win_cursor_line)
                        {
                            crate::cursor::reovim_check_cursor_col(*h.current_win, h.cursor);
                        }
                        (*result).data.number = 0;
                    }
                } else if added > 0 || (h.undo_save)(line_number - 1, line_number) != 0 {
                    added += 1;
                    if (h.append)(line_number - 1, line, 0, false) != 0 {
                        (*result).data.number = 0;
                    }
                }
                if list.is_null() {
                    break;
                }
                line_number = line_number.wrapping_add(1);
            }
            ((*h.values).free)(line.cast());
            if added > 0 {
                (h.appended)(append_number, added);
                all_windows(h, |window| {
                    let wb = load::<*mut c_void>(window, h.win_buffer);
                    let cursor = field::<i32>(window, h.win_cursor_line);
                    if wb == buffer
                        && (wb != *h.current_buf || window == *h.current_win)
                        && *cursor > append_number
                    {
                        *cursor = (*cursor).wrapping_add(added);
                    }
                });
                crate::cursor::reovim_check_cursor_col(*h.current_win, h.cursor);
                h.topline(*h.current_win);
            }
        }
        if !current {
            change_other_buffer_restore(h, context);
        }
    }
}
export!(reovim_set_buffer_lines,set_buffer_lines,(buffer:*mut c_void,number:i32,append:bool,lines:*mut Value,result:*mut Value)->());
unsafe fn buf_set_append_line(h: &BufferHost, args: *mut Value, result: *mut Value, append: bool) {
    unsafe {
        let before = *h.did_emsg;
        let buffer = (h.get_buf)(args, false);
        if buffer.is_null() {
            (*result).data.number = 1;
        } else {
            let number = (h.lnum_buf)(args.add(1), buffer);
            if *h.did_emsg == before {
                set_buffer_lines(h, buffer, number, append, args.add(2), result);
            }
        }
    }
}
export!(reovim_buf_set_append_line,buf_set_append_line,(args:*mut Value,result:*mut Value,append:bool)->());
unsafe fn f_append(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *h.did_emsg;
        let number = (h.lnum)(args);
        if *h.did_emsg == before {
            set_buffer_lines(h, *h.current_buf, number, true, args.add(1), result);
        }
    }
}
export!(reovim_f_append,f_append,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_setline(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *h.did_emsg;
        let number = (h.lnum)(args);
        if *h.did_emsg == before {
            set_buffer_lines(h, *h.current_buf, number, false, args.add(1), result);
        }
    }
}
export!(reovim_f_setline,f_setline,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_appendbufline(
    h: &BufferHost,
    args: *mut Value,
    result: *mut Value,
    _data: *mut c_void,
) {
    unsafe { buf_set_append_line(h, args, result, true) }
}
export!(reovim_f_appendbufline,f_appendbufline,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_setbufline(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_set_append_line(h, args, result, false) }
}
export!(reovim_f_setbufline,f_setbufline,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufexists(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        (*result).data.number = i64::from(!find_buffer(h, args).is_null());
    }
}
export!(reovim_f_bufexists,f_bufexists,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_buflisted(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let buffer = find_buffer(h, args);
        (*result).data.number =
            i64::from(!buffer.is_null() && load::<i32>(buffer, h.buf_listed) != 0);
    }
}
export!(reovim_f_buflisted,f_buflisted,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufloaded(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let buffer = find_buffer(h, args);
        (*result).data.number =
            i64::from(!buffer.is_null() && !load::<*mut c_void>(buffer, h.buf_loaded).is_null());
    }
}
export!(reovim_f_bufloaded,f_bufloaded,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufadd(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let mut buffer = [0u8; 65];
        let name = ((*h.values).string)(args, buffer.as_mut_ptr(), false);
        (*result).data.number = i64::from((h.add_buffer)(
            if *name == 0 { ptr::null() } else { name },
            0,
        ));
    }
}
export!(reovim_f_bufadd,f_bufadd,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_getbufline(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { getbufline(h, args, result, true) }
}
export!(reovim_f_getbufline,f_getbufline,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_getbufoneline(
    h: &BufferHost,
    args: *mut Value,
    result: *mut Value,
    _data: *mut c_void,
) {
    unsafe { getbufline(h, args, result, false) }
}
export!(reovim_f_getbufoneline,f_getbufoneline,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufwinid(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_win_common(h, args, result, false) }
}
export!(reovim_f_bufwinid,f_bufwinid,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufwinnr(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_win_common(h, args, result, true) }
}
export!(reovim_f_bufwinnr,f_bufwinnr,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn switch_buffer(h: &BufferHost, save: *mut c_void, buffer: *mut c_void) {
    unsafe {
        (h.block)();
        (h.set_ref)(save, *h.current_buf);
        let old = field::<i32>(*h.current_buf, h.buf_nwindows);
        *old = (*old).wrapping_sub(1);
        *h.current_buf = buffer;
        *field::<*mut c_void>(*h.current_win, h.win_buffer) = buffer;
        let count = field::<i32>(buffer, h.buf_nwindows);
        *count = (*count).wrapping_add(1);
    }
}
export!(reovim_switch_buffer,switch_buffer,(save:*mut c_void,buffer:*mut c_void)->());
unsafe fn prompt_callback(h: &BufferHost, args: *mut Value, offset: usize) {
    unsafe {
        if (h.secure)() {
            return;
        }
        let buffer = (h.get_buf)(args, false);
        if buffer.is_null() {
            return;
        }
        let mut callback = Callback {
            kind: 0,
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
        };
        if !expression::evaluator::reovim_callback_from_typval(
            h.evaluator,
            &mut callback,
            args.add(1),
        ) {
            return;
        }
        let output = field::<Callback>(buffer, offset);
        expression::reovim_callback_free(h.expression, output);
        ptr::write(output, callback);
    }
}
unsafe fn f_prompt_setcallback(
    h: &BufferHost,
    args: *mut Value,
    _result: *mut Value,
    _data: *mut c_void,
) {
    unsafe { prompt_callback(h, args, h.prompt_callback) }
}
export!(reovim_f_prompt_setcallback,f_prompt_setcallback,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_prompt_setinterrupt(
    h: &BufferHost,
    args: *mut Value,
    _result: *mut Value,
    _data: *mut c_void,
) {
    unsafe { prompt_callback(h, args, h.prompt_interrupt) }
}
export!(reovim_f_prompt_setinterrupt,f_prompt_setinterrupt,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn concatenate(h: &BufferHost, left: *const u8, right: *const u8) -> *mut u8 {
    unsafe {
        let a = garray::string_len(left);
        let b = garray::string_len(right);
        let output = ((*h.values).malloc)(a + b + 1).cast::<u8>();
        ptr::copy_nonoverlapping(left, output, a);
        ptr::copy_nonoverlapping(right, output.add(a), b + 1);
        output
    }
}
unsafe fn f_prompt_appendbuf(
    h: &BufferHost,
    args: *mut Value,
    result: *mut Value,
    _data: *mut c_void,
) {
    unsafe {
        let before = *h.did_emsg;
        (*result).kind = NUMBER;
        (*result).data.number = 1;
        let buffer = (h.buf_arg)(args);
        if buffer.is_null() || !(h.prompt)(buffer) {
            return;
        }
        let number = load::<i32>(buffer, h.prompt_line).wrapping_sub(1).max(0);
        let lines = args.add(1);
        let mut concatenated = false;
        if !load::<bool>(buffer, h.prompt_new_line) {
            let text = if number > 0 {
                (h.line)(buffer, number)
            } else {
                c"".as_ptr().cast()
            };
            let target = if (*lines).kind == LIST {
                let list = (*lines).data.list;
                if !list.is_null() && (*list).len > 0 {
                    concatenated = true;
                    ptr::addr_of_mut!((*(*list).first).value)
                } else {
                    ptr::null_mut()
                }
            } else if (*lines).kind == STRING {
                lines
            } else {
                ptr::null_mut()
            };
            if !target.is_null() {
                let mut nbuf = [0u8; 65];
                let str_ = ((*h.values).string)(target, nbuf.as_mut_ptr(), false);
                let new = concatenate(h, text, str_);
                ((*h.values).clear)(target);
                (*target).kind = STRING;
                (*target).data.string = new;
            }
        }
        if *h.did_emsg == before {
            if concatenated && (*(*lines).data.list).len > 1 {
                let list = (*lines).data.list;
                let item = (*list).first;
                set_buffer_lines(
                    h,
                    buffer,
                    number,
                    false,
                    ptr::addr_of_mut!((*item).value),
                    result,
                );
                if (*result).data.number == 0 {
                    reovim_tv_list_item_remove(h.values, list, item);
                    set_buffer_lines(h, buffer, number, true, lines, result);
                }
            } else {
                set_buffer_lines(
                    h,
                    buffer,
                    number,
                    load(buffer, h.prompt_new_line),
                    lines,
                    result,
                );
            }
        }
        if (*result).data.number == 0 {
            *field::<bool>(buffer, h.prompt_new_line) = false;
            let target = if (*lines).kind == LIST {
                let list = (*lines).data.list;
                if !list.is_null() && (*list).len > 0 {
                    ptr::addr_of_mut!((*(*list).last).value)
                } else {
                    ptr::null_mut()
                }
            } else if (*lines).kind == STRING {
                lines
            } else {
                ptr::null_mut()
            };
            if !target.is_null() {
                let mut nbuf = [0u8; 65];
                let text = ((*h.values).string)(target, nbuf.as_mut_ptr(), false);
                let length = garray::string_len(text);
                if length > 0 && *text.add(length - 1) == b'\n' {
                    *field::<bool>(buffer, h.prompt_new_line) = true;
                }
            }
        }
    }
}
export!(reovim_f_prompt_appendbuf,f_prompt_appendbuf,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_prompt_setprompt(
    h: &BufferHost,
    args: *mut Value,
    _result: *mut Value,
    _data: *mut c_void,
) {
    unsafe {
        if (h.secure)() {
            return;
        }
        let buffer = (h.get_buf)(args, false);
        if buffer.is_null() {
            return;
        }
        let mut nbuf = [0u8; 65];
        let prompt = ((*h.values).string)(args.add(1), nbuf.as_mut_ptr(), false);
        let length = garray::string_len(prompt) as i32;
        if (h.prompt)(buffer) && !load::<*mut c_void>(buffer, h.buf_loaded).is_null() {
            let start = field::<i32>(buffer, h.prompt_line);
            if *start < 1 || *start > load::<i32>(*h.current_buf, h.buf_lines) {
                *start = (*start).min(load::<i32>(buffer, h.buf_lines)).max(1);
                *field::<bool>(*h.current_buf, h.prompt_new_line) = true;
            }
            let number = *start;
            let old_prompt = (h.prompt_string)(buffer);
            let old_line = (h.line)(buffer, number);
            let old_length = (h.line_len)(buffer, number);
            let old_prompt_length = garray::string_len(old_prompt) as i32;
            let mut column = load::<i32>(*h.current_win, h.win_cursor_column);
            let old_column = load::<i32>(buffer, h.prompt_column);
            let matches = old_column >= old_prompt_length && old_column <= old_length && {
                let mut same = true;
                for index in 0..old_prompt_length as usize {
                    if *old_prompt.add(index)
                        != *old_line.add((old_column - old_prompt_length) as usize + index)
                    {
                        same = false;
                        break;
                    }
                    if *old_prompt.add(index) == 0 {
                        break;
                    }
                }
                same
            };
            if !matches {
                (h.replace_buffer)(buffer, number, prompt, true, false);
                (h.splice_columns)(buffer, number - 1, 0, old_length, length);
                column = length;
            } else {
                let new_line = concatenate(h, prompt, old_line.add(old_column as usize));
                if (h.replace_buffer)(buffer, number, new_line, false, false) == 0 {
                    ((*h.values).free)(new_line.cast());
                }
                (h.splice_columns)(buffer, number - 1, 0, old_column, length);
                column = column.wrapping_add(length.wrapping_sub(old_column));
            }
            if load::<*mut c_void>(*h.current_win, h.win_buffer) == buffer
                && load::<i32>(*h.current_win, h.win_cursor_line) == number
            {
                *field::<i32>(*h.current_win, h.win_cursor_column) = column;
                crate::cursor::reovim_check_cursor_col(*h.current_win, h.cursor);
            }
            (h.changed_lines)(buffer, number, 0, number.wrapping_add(1), 0, true);
            (h.clear_undo)(buffer);
        }
        ((*h.values).free)(load::<*mut c_void>(buffer, h.prompt_text));
        let copy = ((*h.values).malloc)(length as usize + 1).cast::<u8>();
        ptr::copy_nonoverlapping(prompt, copy, length as usize + 1);
        *field::<*mut u8>(buffer, h.prompt_text) = copy;
        *field::<i32>(buffer, h.prompt_column) = length;
    }
}
export!(reovim_f_prompt_setprompt,f_prompt_setprompt,(args:*mut Value,result:*mut Value,data:*mut c_void)->());

impl BufferHost {
    #[inline]
    pub(crate) unsafe fn topline(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::scroll::reovim_update_topline(
                a0,
                (*(*(*self.cursor).mbyte).viewport).scroll,
            )
        }
    }
}
