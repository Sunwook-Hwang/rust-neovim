//! Buffer queries and context switching borrow editor objects without copying them.
use super::*;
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
            nr += i32::from((h.has_winnr)(w, tab));
            if load::<*mut c_void>(w, h.win_buffer) == b && (!get_nr || (h.has_winnr)(w, tab)) {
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
        all_windows(h, |w| {
            if load::<*mut c_void>(w, h.win_buffer) == b {
                list_append_number(v, windows, i64::from(load::<i32>(w, h.win_handle)));
            }
        });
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
        let mut b = *h.first_buf;
        while !b.is_null() {
            if (selected.is_null() || selected == b)
                && !(flags[0] && load::<i32>(b, h.buf_listed) == 0
                    || flags[1] && load::<*mut c_void>(b, h.buf_loaded).is_null()
                    || flags[2] && load::<i32>(b, h.buf_changed) == 0)
            {
                list_append_dict(v, l, get_buffer_info(h, b));
                if !selected.is_null() {
                    return;
                }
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
