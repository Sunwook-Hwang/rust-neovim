//! Buffer queries and context switching borrow editor objects without copying them.
use super::*;
pub(crate) mod retired;
pub const BUF_VARS: usize = 11160;
pub type BufferHost = u8;
trait BufferOps {
    fn values(&self) -> *const ValueHost;
    fn current_buf(&self) -> *mut *mut c_void;
    fn first_buf(&self) -> *mut *mut c_void;
    fn current_win(&self) -> *mut *mut c_void;
    fn current_tab(&self) -> *mut *mut c_void;
    fn first_tab(&self) -> *mut *mut c_void;
    fn command_buf(&self) -> *mut *mut c_void;
    fn visual_active(&self) -> *mut bool;
    fn swap_action(&self) -> *mut i32;
    fn emsg_off(&self) -> *mut i32;
    fn did_emsg(&self) -> *mut i32;
    fn buf_next(&self) -> usize;
    fn buf_name(&self) -> usize;
    fn buf_fullname(&self) -> usize;
    fn buf_number(&self) -> usize;
    fn buf_loaded(&self) -> usize;
    fn buf_lines(&self) -> usize;
    fn buf_listed(&self) -> usize;
    fn buf_changed(&self) -> usize;
    fn buf_nwindows(&self) -> usize;
    fn buf_vars(&self) -> usize;
    fn buf_last_used(&self) -> usize;
    fn buf_wininfo_len(&self) -> usize;
    fn buf_wininfo_data(&self) -> usize;
    fn wininfo_window(&self) -> usize;
    fn win_buffer(&self) -> usize;
    fn win_next(&self) -> usize;
    fn win_handle(&self) -> usize;
    fn win_cursor_line(&self) -> usize;
    fn tab_next(&self) -> usize;
    fn tab_firstwin(&self) -> usize;
    fn first_win(&self) -> *mut *mut c_void;
    fn cob_window(&self) -> usize;
    fn cob_aco(&self) -> usize;
    fn cob_using(&self) -> usize;
    fn cob_visual(&self) -> usize;
    fn ref_buffer(&self) -> usize;
    fn cob_size(&self) -> usize;
    fn cursor(&self) -> *const crate::cursor::CursorHost;
    fn sync_once(&self) -> *mut i32;
    fn evaluator(&self) -> *const expression::evaluator::EvaluatorHost;
    fn expression(&self) -> *const expression::ExpressionHost;
    fn prompt_new_line(&self) -> usize;
    fn prompt_line(&self) -> usize;
    fn prompt_callback(&self) -> usize;
    fn prompt_interrupt(&self) -> usize;
    fn prompt_text(&self) -> usize;
    fn prompt_column(&self) -> usize;
    fn win_cursor_column(&self) -> usize;
    unsafe fn topline(&self, a0: *mut c_void);
}
impl BufferOps for BufferHost {
    #[inline(always)]
    fn values(&self) -> *const ValueHost {
        (&raw const crate::value::typval_retired::reovim_value_host).cast::<ValueHost>()
    }
    #[inline(always)]
    fn current_buf(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curbuf).cast()
    }
    #[inline(always)]
    fn first_buf(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::firstbuf).cast()
    }
    #[inline(always)]
    fn current_win(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curwin).cast()
    }
    #[inline(always)]
    fn current_tab(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curtab).cast()
    }
    #[inline(always)]
    fn first_tab(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::first_tabpage).cast()
    }
    #[inline(always)]
    fn command_buf(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::cmdwin_buf).cast()
    }
    #[inline(always)]
    fn visual_active(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::VIsual_active).cast()
    }
    #[inline(always)]
    fn swap_action(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::swap_exists_action).cast()
    }
    #[inline(always)]
    fn emsg_off(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast()
    }
    #[inline(always)]
    fn did_emsg(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::did_emsg).cast()
    }
    #[inline(always)]
    fn buf_next(&self) -> usize {
        120
    }
    #[inline(always)]
    fn buf_name(&self) -> usize {
        176
    }
    #[inline(always)]
    fn buf_fullname(&self) -> usize {
        160
    }
    #[inline(always)]
    fn buf_number(&self) -> usize {
        0
    }
    #[inline(always)]
    fn buf_loaded(&self) -> usize {
        16
    }
    #[inline(always)]
    fn buf_lines(&self) -> usize {
        8
    }
    #[inline(always)]
    fn buf_listed(&self) -> usize {
        10172
    }
    #[inline(always)]
    fn buf_changed(&self) -> usize {
        208
    }
    #[inline(always)]
    fn buf_nwindows(&self) -> usize {
        136
    }
    #[inline(always)]
    fn buf_vars(&self) -> usize {
        BUF_VARS
    }
    #[inline(always)]
    fn buf_last_used(&self) -> usize {
        376
    }
    #[inline(always)]
    fn buf_wininfo_len(&self) -> usize {
        288
    }
    #[inline(always)]
    fn buf_wininfo_data(&self) -> usize {
        304
    }
    #[inline(always)]
    fn wininfo_window(&self) -> usize {
        0
    }
    #[inline(always)]
    fn win_buffer(&self) -> usize {
        8
    }
    #[inline(always)]
    fn win_next(&self) -> usize {
        112
    }
    #[inline(always)]
    fn win_handle(&self) -> usize {
        0
    }
    #[inline(always)]
    fn win_cursor_line(&self) -> usize {
        136
    }
    #[inline(always)]
    fn tab_next(&self) -> usize {
        8
    }
    #[inline(always)]
    fn tab_firstwin(&self) -> usize {
        40
    }
    #[inline(always)]
    fn first_win(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::firstwin).cast()
    }
    #[inline(always)]
    fn cob_window(&self) -> usize {
        0
    }
    #[inline(always)]
    fn cob_aco(&self) -> usize {
        8
    }
    #[inline(always)]
    fn cob_using(&self) -> usize {
        64
    }
    #[inline(always)]
    fn cob_visual(&self) -> usize {
        68
    }
    #[inline(always)]
    fn ref_buffer(&self) -> usize {
        0
    }
    #[inline(always)]
    fn cob_size(&self) -> usize {
        retired::COB_SIZE
    }
    #[inline(always)]
    fn cursor(&self) -> *const crate::cursor::CursorHost {
        (&raw const crate::cursor::retired::reovim_cursor_host).cast()
    }
    #[inline(always)]
    fn sync_once(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::u_sync_once).cast()
    }
    #[inline(always)]
    fn evaluator(&self) -> *const expression::evaluator::EvaluatorHost {
        (&raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host)
            .cast()
    }
    #[inline(always)]
    fn expression(&self) -> *const expression::ExpressionHost {
        (&raw const crate::value::expression::evaluator::retired::hosts::reovim_expression_host)
            .cast()
    }
    #[inline(always)]
    fn prompt_new_line(&self) -> usize {
        11216
    }
    #[inline(always)]
    fn prompt_line(&self) -> usize {
        11224
    }
    #[inline(always)]
    fn prompt_callback(&self) -> usize {
        11184
    }
    #[inline(always)]
    fn prompt_interrupt(&self) -> usize {
        11200
    }
    #[inline(always)]
    fn prompt_text(&self) -> usize {
        11176
    }
    #[inline(always)]
    fn prompt_column(&self) -> usize {
        11228
    }
    #[inline(always)]
    fn win_cursor_column(&self) -> usize {
        140
    }
    #[inline]
    unsafe fn topline(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::scroll::reovim_update_topline(
                a0,
                crate::cursor::viewport::retired::reovim_viewport_host.scroll,
            )
        }
    }
}
macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments and borrowed editor objects satisfy the pinned C operation's contract.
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
            return retired::native_find_nr((*arg).data.number as i32);
        }
        if (*arg).kind != STRING || (*arg).data.string.is_null() {
            return ptr::null_mut();
        }
        let name = (*arg).data.string;
        let found = retired::native_find_name(name);
        if !found.is_null() {
            return found;
        }
        let mut b = *h.first_buf();
        while !b.is_null() {
            let s: *const u8 = load(b, h.buf_name());
            if !s.is_null()
                && (retired::native_url(s) || retired::native_nofilename(b))
                && equal(s, name)
            {
                return b;
            }
            b = load(b, h.buf_next());
        }
        ptr::null_mut()
    }
}
export!(reovim_find_buffer, find_buffer, (arg: *mut Value) -> *mut c_void);
unsafe fn find_win_for_curbuf(h: &BufferHost) {
    unsafe {
        let b = *h.current_buf();
        let n: usize = load(b, h.buf_wininfo_len());
        let items: *const *mut c_void = load(b, h.buf_wininfo_data());
        for i in 0..n {
            let w: *mut c_void = load(*items.add(i), h.wininfo_window());
            if !w.is_null() && load::<*mut c_void>(w, h.win_buffer()) == b {
                *h.current_win() = w;
                break;
            }
        }
    }
}
export!(reovim_find_win_for_curbuf, find_win_for_curbuf, () -> ());
unsafe fn change_other_buffer_prepare(h: &BufferHost, cob: *mut c_void, b: *mut c_void) {
    unsafe {
        ptr::write_bytes(cob.cast::<u8>(), 0, h.cob_size());
        *field::<i32>(cob, h.cob_visual()) = i32::from(*h.visual_active());
        *h.visual_active() = false;
        *field::<*mut c_void>(cob, h.cob_window()) = *h.current_win();
        *h.current_buf() = b;
        find_win_for_curbuf(h);
        if load::<*mut c_void>(*h.current_win(), h.win_buffer()) != b {
            *h.current_buf() = load(*h.current_win(), h.win_buffer());
            retired::native_prep(field::<u8>(cob, h.cob_aco()).cast(), b);
            *field::<i32>(cob, h.cob_using()) = 1;
        }
    }
}
export!(reovim_change_other_buffer_prepare, change_other_buffer_prepare, (cob: *mut c_void, b: *mut c_void) -> ());
unsafe fn change_other_buffer_restore(h: &BufferHost, cob: *mut c_void) {
    unsafe {
        if load::<i32>(cob, h.cob_using()) != 0 {
            retired::native_restore(field::<u8>(cob, h.cob_aco()).cast());
        } else {
            *h.current_win() = load(cob, h.cob_window());
            *h.current_buf() = load(*h.current_win(), h.win_buffer());
        }
        *h.visual_active() = load::<i32>(cob, h.cob_visual()) != 0;
    }
}
export!(reovim_change_other_buffer_restore, change_other_buffer_restore, (cob: *mut c_void) -> ());
unsafe fn f_bufload(h: &BufferHost, a: *mut Value, _ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let b = retired::native_get_arg(a);
        if !b.is_null() {
            if *h.swap_action() != 4 {
                *h.swap_action() = 0;
            }
            retired::native_ensure_loaded(b);
        }
    }
}
export!(reovim_f_bufload,f_bufload,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn f_bufname(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let b = if (*a).kind == UNKNOWN {
            *h.current_buf()
        } else {
            retired::native_buf_arg(a)
        };
        if !b.is_null() {
            let s: *const u8 = load(b, h.buf_name());
            if !s.is_null() {
                (*ret).data.string = duplicate(&*h.values(), s, garray::string_len(s));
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
            b = *h.current_buf();
        } else {
            if !retired::native_check_arg(a) {
                return;
            }
            *h.emsg_off() += 1;
            b = retired::native_get_buf(a, false);
            *h.emsg_off() -= 1;
        }
        let mut error = false;
        if b.is_null()
            && (*a.add(1)).kind != UNKNOWN
            && value_number(&*h.values(), a.add(1), &mut error) != 0
            && !error
        {
            let mut buf = [0u8; 65];
            let s = value_string(&*h.values(), a, buf.as_mut_ptr());
            if !s.is_null() {
                b = retired::native_new_buf(s);
            }
        }
        if !b.is_null() {
            (*ret).data.number = i64::from(load::<i32>(b, h.buf_number()));
        }
    }
}
export!(reovim_f_bufnr,f_bufnr,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn buf_win_common(h: &BufferHost, a: *mut Value, ret: *mut Value, get_nr: bool) {
    unsafe {
        let b = retired::native_buf_arg(a);
        (*ret).data.number = -1;
        if b.is_null() {
            return;
        }
        let tab = *h.current_tab();
        let mut w = *h.first_win();
        let mut nr = 0;
        while !w.is_null() {
            let eligible = !get_nr || retired::native_has_winnr(w, tab);
            if get_nr && eligible {
                nr += 1;
            }
            if eligible && load::<*mut c_void>(w, h.win_buffer()) == b {
                (*ret).data.number = i64::from(if get_nr {
                    nr
                } else {
                    load::<i32>(w, h.win_handle())
                });
                break;
            }
            w = load(w, h.win_next());
        }
    }
}
export!(reovim_buf_win_common,buf_win_common,(a: *mut Value,ret: *mut Value,get_nr: bool) -> ());
unsafe fn all_windows(h: &BufferHost, mut visit: impl FnMut(*mut c_void)) {
    unsafe {
        let mut t = *h.first_tab();
        while !t.is_null() {
            let mut w = if t == *h.current_tab() {
                *h.first_win()
            } else {
                load::<*mut c_void>(t, h.tab_firstwin())
            };
            while !w.is_null() {
                visit(w);
                w = load(w, h.win_next());
            }
            t = load(t, h.tab_next());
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
        let v = &*h.values();
        let d = dict_alloc(v);
        let nr = |key: &[u8], n: i64| {
            dict_add_nr(v, d, key.as_ptr(), key.len(), n);
        };
        nr(b"bufnr", i64::from(load::<i32>(b, h.buf_number())));
        let name: *const u8 = load(b, h.buf_fullname());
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
            i64::from(if b == *h.current_buf() {
                load::<i32>(*h.current_win(), h.win_cursor_line())
            } else {
                retired::native_find_lnum(b)
            }),
        );
        nr(b"linecount", i64::from(load::<i32>(b, h.buf_lines())));
        let loaded = !load::<*mut c_void>(b, h.buf_loaded()).is_null();
        nr(b"loaded", i64::from(loaded));
        nr(b"listed", i64::from(load::<i32>(b, h.buf_listed())));
        nr(b"changed", i64::from(retired::native_changed(b)));
        nr(b"changedtick", retired::native_changedtick(b));
        nr(
            b"hidden",
            i64::from(loaded && load::<i32>(b, h.buf_nwindows()) == 0),
        );
        nr(b"command", i64::from(b == *h.command_buf()));
        dict_add_dict(v, d, b"variables".as_ptr(), 9, load(b, h.buf_vars()));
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
                if load::<*mut c_void>(w, h.win_buffer()) == b {
                    list_append_number(v, windows, i64::from(load::<i32>(w, h.win_handle())));
                }
            });
        }
        dict_add_list(v, d, b"windows".as_ptr(), 7, windows);
        if retired::native_has_signs(b) {
            dict_add_list(v, d, b"signs".as_ptr(), 5, retired::native_signs(b));
        }
        nr(b"lastused", load::<i64>(b, h.buf_last_used()));
        d
    }
}
export!(reovim_get_buffer_info,get_buffer_info,(b: *mut c_void) -> *mut Dict);
unsafe fn f_getbufinfo(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let v = &*h.values();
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
            selected = retired::native_buf_arg(a);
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
        let first = *h.first_buf();
        let multiple = !first.is_null() && !load::<*mut c_void>(first, h.buf_next()).is_null();
        if multiple {
            all_windows(h, |w| {
                snapshot.push((
                    load::<*mut c_void>(w, h.win_buffer()) as usize,
                    snapshot.len(),
                    load::<i32>(w, h.win_handle()),
                ));
            });
            snapshot.sort_unstable_by_key(|&(buffer, ordinal, _)| (buffer, ordinal));
        }
        let mut b = *h.first_buf();
        while !b.is_null() {
            if !(flags[0] && load::<i32>(b, h.buf_listed()) == 0
                || flags[1] && load::<*mut c_void>(b, h.buf_loaded()).is_null()
                || flags[2] && load::<i32>(b, h.buf_changed()) == 0)
            {
                list_append_dict(
                    v,
                    l,
                    get_buffer_info_windows(h, b, multiple.then_some(snapshot.as_slice())),
                );
            }
            b = load(b, h.buf_next());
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
        let v = &*h.values();
        (*ret).kind = if retlist { LIST } else { STRING };
        (*ret).data.string = ptr::null_mut();
        if b.is_null()
            || load::<*mut c_void>(b, h.buf_loaded()).is_null()
            || start < 0
            || end < start
        {
            if retlist {
                list_alloc_ret(v, ret, 0);
            }
            return;
        }
        let count: i32 = load(b, h.buf_lines());
        if retlist {
            start = start.max(1);
            end = end.min(count);
            let l = list_alloc_ret(v, ret, (end - start + 1) as isize);
            while start <= end {
                let s = retired::native_line(b, start);
                list_append_string(v, l, s, retired::native_line_len(b, start) as isize);
                start += 1;
            }
        } else if start >= 1 && start <= count {
            let s = retired::native_line(b, start);
            (*ret).data.string = duplicate(v, s, retired::native_line_len(b, start) as usize);
        }
    }
}
export!(reovim_get_buffer_lines,get_buffer_lines,(b: *mut c_void,start: i32,end: i32,retlist: bool,ret: *mut Value) -> ());
unsafe fn getbufline(h: &BufferHost, a: *mut Value, ret: *mut Value, retlist: bool) {
    unsafe {
        let before = *h.did_emsg();
        let b = retired::native_buf_arg(a);
        let start = retired::native_lnum_buf(a.add(1), b);
        if *h.did_emsg() > before {
            return;
        }
        let end = if (*a.add(2)).kind == UNKNOWN {
            start
        } else {
            retired::native_lnum_buf(a.add(2), b)
        };
        get_buffer_lines(h, b, start, end, retlist, ret);
    }
}
export!(reovim_getbufline,getbufline,(a: *mut Value,ret: *mut Value,retlist: bool) -> ());
unsafe fn f_getline(h: &BufferHost, a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let start = retired::native_lnum(a);
        let retlist = (*a.add(1)).kind != UNKNOWN;
        let end = if retlist {
            retired::native_lnum(a.add(1))
        } else {
            start
        };
        get_buffer_lines(h, *h.current_buf(), start, end, retlist, ret);
    }
}
export!(reovim_f_getline,f_getline,(a: *mut Value,ret: *mut Value,data: *mut c_void) -> ());
unsafe fn restore_buffer(h: &BufferHost, save: *mut c_void) {
    unsafe {
        retired::native_unblock();
        if retired::native_ref_valid(save) {
            *field::<i32>(*h.current_buf(), h.buf_nwindows()) -= 1;
            let b: *mut c_void = load(save, h.ref_buffer());
            *field::<*mut c_void>(*h.current_win(), h.win_buffer()) = b;
            *h.current_buf() = b;
            *field::<i32>(b, h.buf_nwindows()) += 1;
        }
    }
}
export!(reovim_restore_buffer,restore_buffer,(save: *mut c_void) -> ());

/// # Safety
/// Output is writable for capacity usize values, or is null for a size query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[];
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
        let before = *h.did_emsg();
        (*ret).data.number = 1;
        let b = retired::native_get_buf(a, false);
        if b.is_null() {
            return;
        }
        let first = retired::native_lnum_buf(a.add(1), b);
        if *h.did_emsg() > before {
            return;
        }
        let mut last = if (*a.add(2)).kind != UNKNOWN {
            retired::native_lnum_buf(a.add(2), b)
        } else {
            first
        };
        if load::<*mut c_void>(b, h.buf_loaded()).is_null()
            || first < 1
            || first > load::<i32>(b, h.buf_lines())
            || last < first
        {
            return;
        }
        let current = b == *h.current_buf();
        if !current {
            change_other_buffer_prepare(h, context, b);
        }
        last = last.min(load::<i32>(*h.current_buf(), h.buf_lines()));
        let count = last - first + 1;
        if *h.sync_once() == 2 {
            *h.sync_once() = 1;
            retired::u_sync(true);
        }
        if retired::u_save(first - 1, last + 1) != 0 {
            for _ in first..=last {
                retired::native_delete_line(first);
            }
            all_windows(h, |w| {
                let wb = load::<*mut c_void>(w, h.win_buffer());
                if wb == b {
                    let line = field::<i32>(w, h.win_cursor_line());
                    if *line > last {
                        *line -= count;
                    } else if *line > first {
                        *line = first;
                    }
                    if *line > load::<i32>(wb, h.buf_lines()) {
                        *line = load(wb, h.buf_lines());
                    }
                }
            });
            crate::cursor::reovim_check_cursor_col(*h.current_win(), h.cursor());
            retired::deleted_lines_mark(first, count);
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
        let current = buffer == *h.current_buf();
        if buffer.is_null()
            || (!current && load::<*mut c_void>(buffer, h.buf_loaded()).is_null())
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
            load::<i32>(*h.current_buf(), h.buf_lines())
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
            line =
                expression::evaluator::parser::reovim_typval_tostring(h.evaluator(), lines, false);
        }
        if !empty {
            loop {
                if (*lines).kind == LIST {
                    if item.is_null() {
                        break;
                    }
                    crate::allocation::xfree(line.cast());
                    line = expression::evaluator::parser::reovim_typval_tostring(
                        h.evaluator(),
                        ptr::addr_of_mut!((*item).value),
                        false,
                    );
                    item = (*item).next;
                }
                (*result).data.number = 1;
                if line.is_null()
                    || line_number > load::<i32>(*h.current_buf(), h.buf_lines()).wrapping_add(1)
                {
                    break;
                }
                if *h.sync_once() == 2 {
                    *h.sync_once() = 1;
                    retired::u_sync(true);
                }
                if !append && line_number <= load::<i32>(*h.current_buf(), h.buf_lines()) {
                    let old = retired::native_line(*h.current_buf(), line_number);
                    let old_length = garray::string_len(old) as i32;
                    if retired::u_savesub(line_number) != 0
                        && retired::native_replace(line_number, line, true) != 0
                    {
                        retired::inserted_bytes(
                            line_number,
                            0,
                            old_length,
                            garray::string_len(line) as i32,
                        );
                        if current
                            && line_number == load::<i32>(*h.current_win(), h.win_cursor_line())
                        {
                            crate::cursor::reovim_check_cursor_col(*h.current_win(), h.cursor());
                        }
                        (*result).data.number = 0;
                    }
                } else if added > 0 || retired::u_save(line_number - 1, line_number) != 0 {
                    added += 1;
                    if retired::native_append(line_number - 1, line, 0, false) != 0 {
                        (*result).data.number = 0;
                    }
                }
                if list.is_null() {
                    break;
                }
                line_number = line_number.wrapping_add(1);
            }
            crate::allocation::xfree(line.cast());
            if added > 0 {
                retired::appended_lines_mark(append_number, added);
                all_windows(h, |window| {
                    let wb = load::<*mut c_void>(window, h.win_buffer());
                    let cursor = field::<i32>(window, h.win_cursor_line());
                    if wb == buffer
                        && (wb != *h.current_buf() || window == *h.current_win())
                        && *cursor > append_number
                    {
                        *cursor = (*cursor).wrapping_add(added);
                    }
                });
                crate::cursor::reovim_check_cursor_col(*h.current_win(), h.cursor());
                h.topline(*h.current_win());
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
        let before = *h.did_emsg();
        let buffer = retired::native_get_buf(args, false);
        if buffer.is_null() {
            (*result).data.number = 1;
        } else {
            let number = retired::native_lnum_buf(args.add(1), buffer);
            if *h.did_emsg() == before {
                set_buffer_lines(h, buffer, number, append, args.add(2), result);
            }
        }
    }
}
export!(reovim_buf_set_append_line,buf_set_append_line,(args:*mut Value,result:*mut Value,append:bool)->());
unsafe fn f_append(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *h.did_emsg();
        let number = retired::native_lnum(args);
        if *h.did_emsg() == before {
            set_buffer_lines(h, *h.current_buf(), number, true, args.add(1), result);
        }
    }
}
export!(reovim_f_append,f_append,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_setline(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *h.did_emsg();
        let number = retired::native_lnum(args);
        if *h.did_emsg() == before {
            set_buffer_lines(h, *h.current_buf(), number, false, args.add(1), result);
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
            i64::from(!buffer.is_null() && load::<i32>(buffer, h.buf_listed()) != 0);
    }
}
export!(reovim_f_buflisted,f_buflisted,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufloaded(h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let buffer = find_buffer(h, args);
        (*result).data.number =
            i64::from(!buffer.is_null() && !load::<*mut c_void>(buffer, h.buf_loaded()).is_null());
    }
}
export!(reovim_f_bufloaded,f_bufloaded,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_bufadd(_h: &BufferHost, args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let mut buffer = [0u8; 65];
        let name =
            crate::value::typval_retired::reovim_value_string(args, buffer.as_mut_ptr(), false);
        (*result).data.number = i64::from(retired::native_add(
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
        retired::block_autocmds();
        retired::native_set_ref(save, *h.current_buf());
        let old = field::<i32>(*h.current_buf(), h.buf_nwindows());
        *old = (*old).wrapping_sub(1);
        *h.current_buf() = buffer;
        *field::<*mut c_void>(*h.current_win(), h.win_buffer()) = buffer;
        let count = field::<i32>(buffer, h.buf_nwindows());
        *count = (*count).wrapping_add(1);
    }
}
export!(reovim_switch_buffer,switch_buffer,(save:*mut c_void,buffer:*mut c_void)->());
unsafe fn prompt_callback(h: &BufferHost, args: *mut Value, offset: usize) {
    unsafe {
        if retired::check_secure() {
            return;
        }
        let buffer = retired::native_get_buf(args, false);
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
            h.evaluator(),
            &mut callback,
            args.add(1),
        ) {
            return;
        }
        let output = field::<Callback>(buffer, offset);
        expression::reovim_callback_free(h.expression(), output);
        ptr::write(output, callback);
    }
}
unsafe fn f_prompt_setcallback(
    h: &BufferHost,
    args: *mut Value,
    _result: *mut Value,
    _data: *mut c_void,
) {
    unsafe { prompt_callback(h, args, h.prompt_callback()) }
}
export!(reovim_f_prompt_setcallback,f_prompt_setcallback,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn f_prompt_setinterrupt(
    h: &BufferHost,
    args: *mut Value,
    _result: *mut Value,
    _data: *mut c_void,
) {
    unsafe { prompt_callback(h, args, h.prompt_interrupt()) }
}
export!(reovim_f_prompt_setinterrupt,f_prompt_setinterrupt,(args:*mut Value,result:*mut Value,data:*mut c_void)->());
unsafe fn concatenate(_h: &BufferHost, left: *const u8, right: *const u8) -> *mut u8 {
    unsafe {
        let a = garray::string_len(left);
        let b = garray::string_len(right);
        let output = crate::allocation::xmalloc(a + b + 1).cast::<u8>();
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
        let before = *h.did_emsg();
        (*result).kind = NUMBER;
        (*result).data.number = 1;
        let buffer = retired::native_buf_arg(args);
        if buffer.is_null() || !retired::native_prompt(buffer) {
            return;
        }
        let number = load::<i32>(buffer, h.prompt_line()).wrapping_sub(1).max(0);
        let lines = args.add(1);
        let mut concatenated = false;
        if !load::<bool>(buffer, h.prompt_new_line()) {
            let text = if number > 0 {
                retired::native_line(buffer, number)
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
                let str_ = crate::value::typval_retired::reovim_value_string(
                    target,
                    nbuf.as_mut_ptr(),
                    false,
                );
                let new = concatenate(h, text, str_);
                crate::value::typval_retired::entry_tv_clear(target);
                (*target).kind = STRING;
                (*target).data.string = new;
            }
        }
        if *h.did_emsg() == before {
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
                    reovim_tv_list_item_remove(h.values(), list, item);
                    set_buffer_lines(h, buffer, number, true, lines, result);
                }
            } else {
                set_buffer_lines(
                    h,
                    buffer,
                    number,
                    load(buffer, h.prompt_new_line()),
                    lines,
                    result,
                );
            }
        }
        if (*result).data.number == 0 {
            *field::<bool>(buffer, h.prompt_new_line()) = false;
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
                let text = crate::value::typval_retired::reovim_value_string(
                    target,
                    nbuf.as_mut_ptr(),
                    false,
                );
                let length = garray::string_len(text);
                if length > 0 && *text.add(length - 1) == b'\n' {
                    *field::<bool>(buffer, h.prompt_new_line()) = true;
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
        if retired::check_secure() {
            return;
        }
        let buffer = retired::native_get_buf(args, false);
        if buffer.is_null() {
            return;
        }
        let mut nbuf = [0u8; 65];
        let prompt = crate::value::typval_retired::reovim_value_string(
            args.add(1),
            nbuf.as_mut_ptr(),
            false,
        );
        let length = garray::string_len(prompt) as i32;
        if retired::native_prompt(buffer) && !load::<*mut c_void>(buffer, h.buf_loaded()).is_null()
        {
            let start = field::<i32>(buffer, h.prompt_line());
            if *start < 1 || *start > load::<i32>(*h.current_buf(), h.buf_lines()) {
                *start = (*start).min(load::<i32>(buffer, h.buf_lines())).max(1);
                *field::<bool>(*h.current_buf(), h.prompt_new_line()) = true;
            }
            let number = *start;
            let old_prompt = retired::native_prompt_string(buffer);
            let old_line = retired::native_line(buffer, number);
            let old_length = retired::native_line_len(buffer, number);
            let old_prompt_length = garray::string_len(old_prompt) as i32;
            let mut column = load::<i32>(*h.current_win(), h.win_cursor_column());
            let old_column = load::<i32>(buffer, h.prompt_column());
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
                retired::native_replace_buf(buffer, number, prompt, true, false);
                retired::native_splice(buffer, number - 1, 0, old_length, length);
                column = length;
            } else {
                let new_line = concatenate(h, prompt, old_line.add(old_column as usize));
                if retired::native_replace_buf(buffer, number, new_line, false, false) == 0 {
                    crate::allocation::xfree(new_line.cast());
                }
                retired::native_splice(buffer, number - 1, 0, old_column, length);
                column = column.wrapping_add(length.wrapping_sub(old_column));
            }
            if load::<*mut c_void>(*h.current_win(), h.win_buffer()) == buffer
                && load::<i32>(*h.current_win(), h.win_cursor_line()) == number
            {
                *field::<i32>(*h.current_win(), h.win_cursor_column()) = column;
                crate::cursor::reovim_check_cursor_col(*h.current_win(), h.cursor());
            }
            retired::native_changed_lines(buffer, number, 0, number.wrapping_add(1), 0, true);
            retired::native_clear_undo(buffer);
        }
        crate::allocation::xfree(load::<*mut c_void>(buffer, h.prompt_text()));
        let copy = crate::allocation::xmalloc(length as usize + 1).cast::<u8>();
        ptr::copy_nonoverlapping(prompt, copy, length as usize + 1);
        *field::<*mut u8>(buffer, h.prompt_text()) = copy;
        *field::<i32>(buffer, h.prompt_column()) = length;
    }
}
export!(reovim_f_prompt_setprompt,f_prompt_setprompt,(args:*mut Value,result:*mut Value,data:*mut c_void)->());

pub(crate) unsafe fn buf_arg(arg: *mut Value) -> *mut c_void {
    unsafe { retired::native_buf_arg(arg) }
}
