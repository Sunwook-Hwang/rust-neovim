//! Buffer queries and context switching borrow editor objects without copying them.
use super::*;
pub mod retired;
pub const BUF_VARS: usize = 11160;
#[inline(always)]
fn current_buf() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline(always)]
fn current_win() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
}
#[inline(always)]
fn current_tab() -> *mut *mut c_void {
    crate::startup::globals_retired::curtab.get().cast()
}
#[inline(always)]
fn command_buf() -> *mut *mut c_void {
    crate::startup::globals_retired::cmdwin_buf.get().cast()
}
#[inline(always)]
fn visual_active() -> *mut bool {
    crate::startup::globals_retired::VIsual_active.get().cast()
}
#[inline(always)]
fn did_emsg() -> *mut i32 {
    crate::startup::globals_retired::did_emsg.get().cast()
}
#[inline(always)]
fn buf_wininfo_len() -> usize {
    288
}
#[inline(always)]
fn buf_wininfo_data() -> usize {
    304
}
#[inline(always)]
fn wininfo_window() -> usize {
    0
}
#[inline(always)]
fn win_buffer() -> usize {
    8
}
#[inline(always)]
fn win_cursor_line() -> usize {
    136
}
#[inline(always)]
fn cob_window() -> usize {
    0
}
#[inline(always)]
fn cob_aco() -> usize {
    8
}
#[inline(always)]
fn cob_using() -> usize {
    64
}
#[inline(always)]
fn cob_visual() -> usize {
    68
}
#[inline(always)]
fn cob_size() -> usize {
    retired::COB_SIZE
}
#[inline(always)]
fn prompt_new_line() -> usize {
    11216
}
#[inline(always)]
fn prompt_line() -> usize {
    11224
}
#[inline(always)]
fn prompt_callback_off() -> usize {
    11184
}
#[inline(always)]
fn prompt_interrupt() -> usize {
    11200
}
#[inline(always)]
fn prompt_text() -> usize {
    11176
}
#[inline(always)]
fn prompt_column() -> usize {
    11228
}
#[inline(always)]
fn win_cursor_column() -> usize {
    140
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    // SAFETY: Caller guarantees `p` is valid and `offset` lies within the pointed-to object.
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    // SAFETY: Caller guarantees `p` at `offset` is a readable, properly aligned `T`.
    unsafe { ptr::read(field(p, offset)) }
}
#[inline]
fn live_buf_is_loaded(buf: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    !buf.read(reovim_base::typed_refs::buf::MEMFILE).is_null()
}

#[inline]
fn live_buf_lines(buf: reovim_base::typed_refs::LiveBuffer<'_>) -> i32 {
    buf.read(reovim_base::typed_refs::buf::LINES)
}

unsafe fn find_buffer(arg: *mut Value) -> *mut c_void {
    // SAFETY: Caller passes a valid `Value` on the editor main thread.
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
        let target_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let mut cur = crate::value::window::host::firstbuf_live();
        while let Some(buf) = cur {
            let s: *const u8 = buf.read(reovim_base::typed_refs::buf::SFNAME).cast_const();
            let b = buf.as_ptr();
            if !s.is_null()
                && (retired::native_url(s) || retired::native_nofilename(b))
                && core::ffi::CStr::from_ptr(s.cast()).to_bytes() == target_bytes
            {
                return b;
            }
            cur = buf.next();
        }
        ptr::null_mut()
    }
}
unsafe fn find_win_for_curbuf() {
    unsafe {
        let b = *current_buf();
        let n: usize = load(b, buf_wininfo_len());
        let items: *const *mut c_void = load(b, buf_wininfo_data());
        for i in 0..n {
            let w: *mut c_void = load(*items.add(i), wininfo_window());
            if !w.is_null() && load::<*mut c_void>(w, win_buffer()) == b {
                *current_win() = w;
                break;
            }
        }
    }
}
unsafe fn change_other_buffer_prepare(cob: *mut c_void, b: *mut c_void) {
    unsafe {
        ptr::write_bytes(cob.cast::<u8>(), 0, cob_size());
        *field::<i32>(cob, cob_visual()) = i32::from(*visual_active());
        *visual_active() = false;
        *field::<*mut c_void>(cob, cob_window()) = *current_win();
        *current_buf() = b;
        find_win_for_curbuf();
        if load::<*mut c_void>(*current_win(), win_buffer()) != b {
            *current_buf() = load(*current_win(), win_buffer());
            retired::native_prep(field::<u8>(cob, cob_aco()).cast(), b);
            *field::<i32>(cob, cob_using()) = 1;
        }
    }
}
unsafe fn change_other_buffer_restore(cob: *mut c_void) {
    unsafe {
        if load::<i32>(cob, cob_using()) != 0 {
            retired::native_restore(field::<u8>(cob, cob_aco()).cast());
        } else {
            *current_win() = load(cob, cob_window());
            *current_buf() = load(*current_win(), win_buffer());
        }
        *visual_active() = load::<i32>(cob, cob_visual()) != 0;
    }
}
unsafe fn f_bufload(a: *mut Value, _ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let b = retired::native_get_arg(a);
        if !b.is_null() {
            if reovim_base::editor_globals::swap_exists_action() != 4 {
                reovim_base::editor_globals::set_swap_exists_action(0);
            }
            retired::native_ensure_loaded(b);
        }
    }
}
unsafe fn f_bufname(a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller passes valid `Value` args and return slot on the editor main thread.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let b = if (*a).kind == UNKNOWN {
            *current_buf()
        } else {
            retired::native_buf_arg(a)
        };
        if let Some(buf) = reovim_base::typed_refs::LiveBuffer::from_raw(b) {
            let s: *const u8 = buf.read(reovim_base::typed_refs::buf::FNAME).cast_const();
            if !s.is_null() {
                (*ret).data.string = duplicate(s, garray::string_len(s));
            }
        }
    }
}
unsafe fn f_bufnr(a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller passes valid `Value` args and return slot on the editor main thread.
    unsafe {
        (*ret).data.number = -1;
        let mut b;
        if (*a).kind == UNKNOWN {
            b = *current_buf();
        } else {
            if !retired::native_check_arg(a) {
                return;
            }
            reovim_base::editor_globals::add_emsg_off(1);
            b = retired::native_get_buf(a, false);
            reovim_base::editor_globals::add_emsg_off(-1);
        }
        let mut error = false;
        if b.is_null()
            && (*a.add(1)).kind != UNKNOWN
            && value_number(a.add(1), &mut error) != 0
            && !error
        {
            let mut buf = [0u8; 65];
            let s = value_string(a, buf.as_mut_ptr());
            if !s.is_null() {
                b = retired::native_new_buf(s);
            }
        }
        if let Some(buf) = reovim_base::typed_refs::LiveBuffer::from_raw(b) {
            (*ret).data.number = i64::from(buf.number());
        }
    }
}
unsafe fn buf_win_common(a: *mut Value, ret: *mut Value, get_nr: bool) {
    unsafe {
        let b = retired::native_buf_arg(a);
        (*ret).data.number = -1;
        if b.is_null() {
            return;
        }
        let tab = *current_tab();
        let mut cur = crate::value::window::host::firstwin_live();
        let mut nr = 0;
        while let Some(win) = cur {
            let w = win.as_ptr();
            let eligible = !get_nr || retired::native_has_winnr(w, tab);
            if get_nr && eligible {
                nr += 1;
            }
            if eligible && win.buffer().is_some_and(|wb| wb.as_ptr() == b) {
                (*ret).data.number = i64::from(if get_nr { nr } else { win.handle() });
                break;
            }
            cur = win.next();
        }
    }
}
fn all_windows(mut visit: impl FnMut(reovim_base::typed_refs::LiveWindow<'_>)) {
    let cur_tab = crate::value::window::host::curtab_live();
    let mut tab = crate::value::window::host::firsttab_live();
    while let Some(live_tab) = tab {
        let mut win = if Some(live_tab) == cur_tab {
            crate::value::window::host::firstwin_live()
        } else {
            live_tab.first_win()
        };
        while let Some(live_win) = win {
            visit(live_win);
            win = live_win.next();
        }
        tab = live_tab.next();
    }
}
unsafe fn get_buffer_info(b: *mut c_void) -> *mut Dict {
    unsafe { get_buffer_info_windows(b, None) }
}
unsafe fn get_buffer_info_windows(
    b: *mut c_void,
    snapshot: Option<&[(usize, usize, i32)]>,
) -> *mut Dict {
    // SAFETY: Caller passes a valid live `buf_T` pointer on the editor main thread.
    unsafe {
        use reovim_base::typed_refs::{LiveBuffer, buf};
        let d = dict_alloc();
        let Some(live_buf) = LiveBuffer::from_raw(b) else {
            return d;
        };
        let nr = |key: &[u8], n: i64| {
            dict_add_nr(d, key.as_ptr(), key.len(), n);
        };
        nr(b"bufnr", i64::from(live_buf.number()));
        let name: *const u8 = live_buf.read(buf::FULL_NAME).cast_const();
        dict_add_str_len(
            d,
            b"name".as_ptr(),
            4,
            if name.is_null() {
                crate::value::host::empty()
            } else {
                name
            },
            -1,
        );
        nr(
            b"lnum",
            i64::from(if b == *current_buf() {
                load::<i32>(*current_win(), win_cursor_line())
            } else {
                retired::native_find_lnum(b)
            }),
        );
        nr(b"linecount", i64::from(live_buf_lines(live_buf)));
        let loaded = live_buf_is_loaded(live_buf);
        nr(b"loaded", i64::from(loaded));
        nr(b"listed", i64::from(live_buf.read(buf::LISTED)));
        nr(b"changed", i64::from(retired::native_changed(b)));
        nr(b"changedtick", retired::native_changedtick(b));
        nr(
            b"hidden",
            i64::from(loaded && live_buf.read(buf::WINDOWS) == 0),
        );
        nr(b"command", i64::from(b == *command_buf()));
        dict_add_dict(d, b"variables".as_ptr(), 9, live_buf.read(buf::VARS).cast());
        let windows = list_alloc(-3);
        if let Some(items) = snapshot {
            let key = b as usize;
            let first = items.partition_point(|&(buffer, _, _)| buffer < key);
            for &(buffer, _, handle) in &items[first..] {
                if buffer != key {
                    break;
                }
                list_append_number(windows, i64::from(handle));
            }
        } else {
            all_windows(|w| {
                if w.buffer().is_some_and(|wb| wb.as_ptr() == b) {
                    list_append_number(windows, i64::from(w.handle()));
                }
            });
        }
        dict_add_list(d, b"windows".as_ptr(), 7, windows);
        if retired::native_has_signs(b) {
            dict_add_list(d, b"signs".as_ptr(), 5, retired::native_signs(b));
        }
        nr(b"lastused", live_buf.read(buf::LAST_USED));
        d
    }
}
unsafe fn f_getbufinfo(a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let l = list_alloc_ret(ret, -3);
        let mut selected = ptr::null_mut();
        let mut flags = [false; 3];
        if (*a).kind == DICT {
            let d = (*a).data.dict;
            if !d.is_null() {
                for (i, key) in [b"buflisted".as_slice(), b"bufloaded", b"bufmodified"]
                    .iter()
                    .enumerate()
                {
                    let di = dict_find(d, key.as_ptr(), key.len() as isize);
                    flags[i] =
                        !di.is_null() && value_number(&raw const (*di).value, ptr::null_mut()) != 0;
                }
            }
        } else if (*a).kind != UNKNOWN {
            selected = retired::native_buf_arg(a);
            if selected.is_null() {
                return;
            }
        }
        if !selected.is_null() {
            list_append_dict(l, get_buffer_info(selected));
            return;
        }
        // Snapshot only handles and buffer identities within this non-callback query.
        // The ordinal preserves Native tab/window order after grouping by buffer.
        let mut snapshot = Vec::new();
        let first = crate::value::window::host::firstbuf_live();
        let multiple = first
            .and_then(reovim_base::typed_refs::LiveBuffer::next)
            .is_some();
        if multiple {
            all_windows(|w| {
                let buf_addr = w.buffer().map_or(0usize, |wb| wb.as_ptr() as usize);
                snapshot.push((buf_addr, snapshot.len(), w.handle()));
            });
            snapshot.sort_unstable_by_key(|&(buffer, ordinal, _)| (buffer, ordinal));
        }
        let filter = BufInfoFilter {
            listed: flags[0],
            loaded: flags[1],
            modified: flags[2],
        };
        let mut cur = first;
        while let Some(buf) = cur {
            let is_listed = buf.read(reovim_base::typed_refs::buf::LISTED) != 0;
            let is_loaded = !buf.read(reovim_base::typed_refs::buf::MEMFILE).is_null();
            let is_changed = buf.read(reovim_base::typed_refs::buf::CHANGED) != 0;
            if filter.matches(is_listed, is_loaded, is_changed) {
                list_append_dict(
                    l,
                    get_buffer_info_windows(buf.as_ptr(), multiple.then_some(snapshot.as_slice())),
                );
            }
            cur = buf.next();
        }
    }
}
unsafe fn get_buffer_lines(b: *mut c_void, start: i32, end: i32, retlist: bool, ret: *mut Value) {
    // SAFETY: Caller passes a nullable live `buf_T` and writable `ret` on the main thread.
    unsafe {
        (*ret).kind = if retlist { LIST } else { STRING };
        (*ret).data.string = ptr::null_mut();
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(b) else {
            if retlist {
                list_alloc_ret(ret, 0);
            }
            return;
        };
        if !live_buf_is_loaded(live_buf) || start < 0 || end < start {
            if retlist {
                list_alloc_ret(ret, 0);
            }
            return;
        }
        let count = live_buf_lines(live_buf);
        if retlist {
            let (mut s_line, e_line) = clamp_buf_line_range(start, end, count);
            let l = list_alloc_ret(ret, (e_line - s_line + 1) as isize);
            while s_line <= e_line {
                let s = retired::native_line(b, s_line);
                list_append_string(l, s, retired::native_line_len(b, s_line) as isize);
                s_line += 1;
            }
        } else if start >= 1 && start <= count {
            let s = retired::native_line(b, start);
            (*ret).data.string = duplicate(s, retired::native_line_len(b, start) as usize);
        }
    }
}
unsafe fn getbufline(a: *mut Value, ret: *mut Value, retlist: bool) {
    unsafe {
        let before = *did_emsg();
        let b = retired::native_buf_arg(a);
        let start = retired::native_lnum_buf(a.add(1), b);
        if *did_emsg() > before {
            return;
        }
        let end = if (*a.add(2)).kind == UNKNOWN {
            start
        } else {
            retired::native_lnum_buf(a.add(2), b)
        };
        get_buffer_lines(b, start, end, retlist, ret);
    }
}
unsafe fn f_getline(a: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let start = retired::native_lnum(a);
        let retlist = (*a.add(1)).kind != UNKNOWN;
        let end = if retlist {
            retired::native_lnum(a.add(1))
        } else {
            start
        };
        get_buffer_lines(*current_buf(), start, end, retlist, ret);
    }
}
unsafe fn f_deletebufline(
    a: *mut Value,
    ret: *mut Value,
    _data: *mut c_void,
    context: *mut c_void,
) {
    // SAFETY: Caller passes valid `Value` args, return slot, and scratch context on the main thread.
    unsafe {
        let before = *did_emsg();
        (*ret).data.number = 1;
        let b = retired::native_get_buf(a, false);
        let Some(live_b) = reovim_base::typed_refs::LiveBuffer::from_raw(b) else {
            return;
        };
        let first = retired::native_lnum_buf(a.add(1), b);
        if *did_emsg() > before {
            return;
        }
        let mut last = if (*a.add(2)).kind != UNKNOWN {
            retired::native_lnum_buf(a.add(2), b)
        } else {
            first
        };
        if !live_buf_is_loaded(live_b)
            || first < 1
            || first > live_buf_lines(live_b)
            || last < first
        {
            return;
        }
        let current = b == *current_buf();
        if !current {
            change_other_buffer_prepare(context, b);
        }
        let cur_lines =
            reovim_base::typed_refs::LiveBuffer::from_raw(*current_buf()).map_or(0, live_buf_lines);
        last = last.min(cur_lines);
        let count = last - first + 1;
        if reovim_base::editor_globals::u_sync_once() == 2 {
            reovim_base::editor_globals::set_u_sync_once(1);
            retired::u_sync(true);
        }
        if retired::u_save(first - 1, last + 1) != 0 {
            for _ in first..=last {
                retired::native_delete_line(first);
            }
            all_windows(|w| {
                if let Some(wb) = w.buffer()
                    && wb.as_ptr() == b
                {
                    let line = field::<i32>(w.as_ptr(), win_cursor_line());
                    *line =
                        adjust_cursor_after_delete(*line, first, last, count, live_buf_lines(wb));
                }
            });
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(*current_win());
            retired::deleted_lines_mark(first, count);
            (*ret).data.number = 0;
        }
        if !current {
            change_other_buffer_restore(context);
        }
    }
}

#[repr(C, align(16))]
struct ChangeContext([core::mem::MaybeUninit<u8>; 256]);
unsafe fn set_buffer_lines(
    buffer: *mut c_void,
    number: i32,
    append: bool,
    lines: *mut Value,
    result: *mut Value,
) {
    // SAFETY: Caller passes valid `buf_T`, `Value` args, and return slot on the editor main thread.
    unsafe {
        let mut line_number = number.wrapping_add(i32::from(append));
        let mut added = 0;
        let current = buffer == *current_buf();
        let Some(live_target) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer) else {
            (*result).data.number = 1;
            return;
        };
        if (!current && !live_buf_is_loaded(live_target)) || line_number < 1 {
            (*result).data.number = 1;
            return;
        }
        let mut context = core::mem::MaybeUninit::<ChangeContext>::uninit();
        let context = context.as_mut_ptr().cast();
        if !current {
            change_other_buffer_prepare(context, buffer);
        }
        let curbuf_lines = || {
            reovim_base::typed_refs::LiveBuffer::from_raw(*current_buf()).map_or(0, live_buf_lines)
        };
        let append_number = if append {
            line_number - 1
        } else {
            curbuf_lines()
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
            line = crate::upcalls_l4_eval::reovim_upcall_l4e_p_tv_tostring(lines, false);
        }
        if !empty {
            loop {
                if (*lines).kind == LIST {
                    if item.is_null() {
                        break;
                    }
                    crate::allocation::xfree(line.cast());
                    line = crate::upcalls_l4_eval::reovim_upcall_l4e_p_tv_tostring(
                        ptr::addr_of_mut!((*item).value),
                        false,
                    );
                    item = (*item).next;
                }
                (*result).data.number = 1;
                if line.is_null() || line_number > curbuf_lines().wrapping_add(1) {
                    break;
                }
                if reovim_base::editor_globals::u_sync_once() == 2 {
                    reovim_base::editor_globals::set_u_sync_once(1);
                    retired::u_sync(true);
                }
                if !append && line_number <= curbuf_lines() {
                    let old = retired::native_line(*current_buf(), line_number);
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
                        if current && line_number == load::<i32>(*current_win(), win_cursor_line())
                        {
                            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(
                                *current_win(),
                            );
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
                all_windows(|window| {
                    if let Some(wb) = window.buffer()
                        && wb.as_ptr() == buffer
                        && (wb.as_ptr() != *current_buf() || window.as_ptr() == *current_win())
                    {
                        let cursor = field::<i32>(window.as_ptr(), win_cursor_line());
                        *cursor = adjust_cursor_after_append(*cursor, append_number, added);
                    }
                });
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(*current_win());
                crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*current_win());
            }
        }
        if !current {
            change_other_buffer_restore(context);
        }
    }
}
unsafe fn buf_set_append_line(args: *mut Value, result: *mut Value, append: bool) {
    unsafe {
        let before = *did_emsg();
        let buffer = retired::native_get_buf(args, false);
        if buffer.is_null() {
            (*result).data.number = 1;
        } else {
            let number = retired::native_lnum_buf(args.add(1), buffer);
            if *did_emsg() == before {
                set_buffer_lines(buffer, number, append, args.add(2), result);
            }
        }
    }
}
unsafe fn f_append(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *did_emsg();
        let number = retired::native_lnum(args);
        if *did_emsg() == before {
            set_buffer_lines(*current_buf(), number, true, args.add(1), result);
        }
    }
}
unsafe fn f_setline(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *did_emsg();
        let number = retired::native_lnum(args);
        if *did_emsg() == before {
            set_buffer_lines(*current_buf(), number, false, args.add(1), result);
        }
    }
}
unsafe fn f_appendbufline(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_set_append_line(args, result, true) }
}
unsafe fn f_setbufline(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_set_append_line(args, result, false) }
}
unsafe fn f_bufexists(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        (*result).data.number = i64::from(!find_buffer(args).is_null());
    }
}
unsafe fn f_buflisted(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller passes valid `Value` args and return slot on the editor main thread.
    unsafe {
        let listed = reovim_base::typed_refs::LiveBuffer::from_raw(find_buffer(args))
            .is_some_and(|b| b.read(reovim_base::typed_refs::buf::LISTED) != 0);
        (*result).data.number = i64::from(listed);
    }
}
unsafe fn f_bufloaded(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller passes valid `Value` args and return slot on the editor main thread.
    unsafe {
        let loaded = reovim_base::typed_refs::LiveBuffer::from_raw(find_buffer(args))
            .is_some_and(live_buf_is_loaded);
        (*result).data.number = i64::from(loaded);
    }
}
unsafe fn f_bufadd(args: *mut Value, result: *mut Value, _data: *mut c_void) {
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
unsafe fn f_getbufline(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { getbufline(args, result, true) }
}
unsafe fn f_getbufoneline(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { getbufline(args, result, false) }
}
unsafe fn f_bufwinid(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_win_common(args, result, false) }
}
unsafe fn f_bufwinnr(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe { buf_win_common(args, result, true) }
}
unsafe fn prompt_callback(args: *mut Value, offset: usize) {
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
        if !crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(&mut callback, args.add(1)) {
            return;
        }
        let output = field::<Callback>(buffer, offset);
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(output);
        ptr::write(output, callback);
    }
}
unsafe fn f_prompt_setcallback(args: *mut Value, _result: *mut Value, _data: *mut c_void) {
    unsafe { prompt_callback(args, prompt_callback_off()) }
}
unsafe fn f_prompt_setinterrupt(args: *mut Value, _result: *mut Value, _data: *mut c_void) {
    unsafe { prompt_callback(args, prompt_interrupt()) }
}
unsafe fn concatenate(left: *const u8, right: *const u8) -> *mut u8 {
    unsafe {
        let a = garray::string_len(left);
        let b = garray::string_len(right);
        let output = crate::allocation::xmalloc(a + b + 1).cast::<u8>();
        ptr::copy_nonoverlapping(left, output, a);
        ptr::copy_nonoverlapping(right, output.add(a), b + 1);
        output
    }
}
unsafe fn f_prompt_appendbuf(args: *mut Value, result: *mut Value, _data: *mut c_void) {
    unsafe {
        let before = *did_emsg();
        (*result).kind = NUMBER;
        (*result).data.number = 1;
        let buffer = retired::native_buf_arg(args);
        if buffer.is_null() || !retired::native_prompt(buffer) {
            return;
        }
        let number = load::<i32>(buffer, prompt_line()).wrapping_sub(1).max(0);
        let lines = args.add(1);
        let mut concatenated = false;
        if !load::<bool>(buffer, prompt_new_line()) {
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
                let new = concatenate(text, str_);
                crate::value::typval_retired::entry_tv_clear(target);
                (*target).kind = STRING;
                (*target).data.string = new;
            }
        }
        if *did_emsg() == before {
            if concatenated && (*(*lines).data.list).len > 1 {
                let list = (*lines).data.list;
                let item = (*list).first;
                set_buffer_lines(
                    buffer,
                    number,
                    false,
                    ptr::addr_of_mut!((*item).value),
                    result,
                );
                if (*result).data.number == 0 {
                    reovim_tv_list_item_remove(list, item);
                    set_buffer_lines(buffer, number, true, lines, result);
                }
            } else {
                set_buffer_lines(
                    buffer,
                    number,
                    load(buffer, prompt_new_line()),
                    lines,
                    result,
                );
            }
        }
        if (*result).data.number == 0 {
            *field::<bool>(buffer, prompt_new_line()) = false;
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
                    *field::<bool>(buffer, prompt_new_line()) = true;
                }
            }
        }
    }
}
unsafe fn f_prompt_setprompt(args: *mut Value, _result: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller passes valid `Value` args on the editor main thread.
    unsafe {
        if retired::check_secure() {
            return;
        }
        let buffer = retired::native_get_buf(args, false);
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer) else {
            return;
        };
        let mut nbuf = [0u8; 65];
        let prompt = crate::value::typval_retired::reovim_value_string(
            args.add(1),
            nbuf.as_mut_ptr(),
            false,
        );
        let length = garray::string_len(prompt) as i32;
        if retired::native_prompt(buffer) && live_buf_is_loaded(live_buf) {
            let start = field::<i32>(buffer, prompt_line());
            let cur_lines = reovim_base::typed_refs::LiveBuffer::from_raw(*current_buf())
                .map_or(0, live_buf_lines);
            if *start < 1 || *start > cur_lines {
                *start = (*start).min(live_buf_lines(live_buf)).max(1);
                *field::<bool>(*current_buf(), prompt_new_line()) = true;
            }
            let number = *start;
            let old_prompt = retired::native_prompt_string(buffer);
            let old_line = retired::native_line(buffer, number);
            let old_length = retired::native_line_len(buffer, number);
            let old_prompt_slice =
                core::slice::from_raw_parts(old_prompt, garray::string_len(old_prompt));
            let old_line_slice = core::slice::from_raw_parts(old_line, old_length.max(0) as usize);
            let cur_col = load::<i32>(*current_win(), win_cursor_column());
            let old_column = load::<i32>(buffer, prompt_column());
            let column = match plan_prompt_update(
                old_line_slice,
                old_prompt_slice,
                length,
                old_column,
                cur_col,
            ) {
                PromptUpdatePlan::ReplaceWholeLine {
                    splice_old_len,
                    new_col,
                } => {
                    retired::native_replace_buf(buffer, number, prompt, true, false);
                    retired::native_splice(buffer, number - 1, 0, splice_old_len, length);
                    new_col
                }
                PromptUpdatePlan::ReplacePrefix {
                    splice_old_len,
                    new_col,
                } => {
                    let new_line = concatenate(prompt, old_line.add(old_column as usize));
                    if retired::native_replace_buf(buffer, number, new_line, false, false) == 0 {
                        crate::allocation::xfree(new_line.cast());
                    }
                    retired::native_splice(buffer, number - 1, 0, splice_old_len, length);
                    new_col
                }
            };
            if load::<*mut c_void>(*current_win(), win_buffer()) == buffer
                && load::<i32>(*current_win(), win_cursor_line()) == number
            {
                *field::<i32>(*current_win(), win_cursor_column()) = column;
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(*current_win());
            }
            retired::native_changed_lines(buffer, number, 0, number.wrapping_add(1), 0, true);
            retired::native_clear_undo(buffer);
        }
        crate::allocation::xfree(load::<*mut c_void>(buffer, prompt_text()));
        let copy = crate::allocation::xmalloc(length as usize + 1).cast::<u8>();
        ptr::copy_nonoverlapping(prompt, copy, length as usize + 1);
        *field::<*mut u8>(buffer, prompt_text()) = copy;
        *field::<i32>(buffer, prompt_column()) = length;
    }
}

pub unsafe fn buf_arg(arg: *mut Value) -> *mut c_void {
    unsafe { retired::native_buf_arg(arg) }
}

/// Filter flags for `getbufinfo({buflisted, bufloaded, bufmodified})`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BufInfoFilter {
    listed: bool,
    loaded: bool,
    modified: bool,
}

impl BufInfoFilter {
    const fn matches(self, is_listed: bool, is_loaded: bool, is_changed: bool) -> bool {
        (!self.listed || is_listed) && (!self.loaded || is_loaded) && (!self.modified || is_changed)
    }
}

/// Clamps a 1-based `[start, end]` buffer line range against `line_count`.
const fn clamp_buf_line_range(start: i32, end: i32, line_count: i32) -> (i32, i32) {
    let clamped_start = if start < 1 { 1 } else { start };
    let clamped_end = if end > line_count { line_count } else { end };
    (clamped_start, clamped_end)
}

/// Pure Safe Rust cursor line adjustment after deleting `[first..=last]` (`count` lines).
const fn adjust_cursor_after_delete(
    line: i32,
    first: i32,
    last: i32,
    count: i32,
    line_count: i32,
) -> i32 {
    let adjusted = if line > last {
        line - count
    } else if line > first {
        first
    } else {
        line
    };
    if adjusted > line_count {
        line_count
    } else {
        adjusted
    }
}

/// Pure Safe Rust cursor line adjustment after appending `added` lines after `append_number`.
const fn adjust_cursor_after_append(cursor_line: i32, append_number: i32, added: i32) -> i32 {
    if cursor_line > append_number {
        cursor_line.wrapping_add(added)
    } else {
        cursor_line
    }
}

/// Plan for updating a prompt buffer's active prompt line in `prompt_setprompt()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PromptUpdatePlan {
    ReplaceWholeLine { splice_old_len: i32, new_col: i32 },
    ReplacePrefix { splice_old_len: i32, new_col: i32 },
}

/// Pure Safe Rust check whether `old_line` ends its prompt prefix at `old_column` with `old_prompt`.
fn prompt_prefix_matches(old_line: &[u8], old_prompt: &[u8], old_column: i32) -> bool {
    let Ok(col) = usize::try_from(old_column) else {
        return false;
    };
    if col < old_prompt.len() || col > old_line.len() {
        return false;
    }
    let start = col - old_prompt.len();
    old_line[start..col] == *old_prompt
}

/// Pure Safe Rust prompt replacement planner for `prompt_setprompt()`.
fn plan_prompt_update(
    old_line: &[u8],
    old_prompt: &[u8],
    new_prompt_len: i32,
    old_column: i32,
    cur_col: i32,
) -> PromptUpdatePlan {
    if prompt_prefix_matches(old_line, old_prompt, old_column) {
        PromptUpdatePlan::ReplacePrefix {
            splice_old_len: old_column,
            new_col: cur_col.wrapping_add(new_prompt_len.wrapping_sub(old_column)),
        }
    } else {
        PromptUpdatePlan::ReplaceWholeLine {
            splice_old_len: old_line.len() as i32,
            new_col: new_prompt_len,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BufInfoFilter, PromptUpdatePlan, adjust_cursor_after_append, adjust_cursor_after_delete,
        clamp_buf_line_range, plan_prompt_update, prompt_prefix_matches,
    };

    #[test]
    fn buf_info_filter_matches_all_flag_combinations() {
        let none = BufInfoFilter::default();
        assert!(none.matches(false, false, false));
        assert!(none.matches(true, true, true));

        let listed_only = BufInfoFilter {
            listed: true,
            ..Default::default()
        };
        assert!(!listed_only.matches(false, true, true));
        assert!(listed_only.matches(true, false, false));

        let loaded_and_mod = BufInfoFilter {
            listed: false,
            loaded: true,
            modified: true,
        };
        assert!(!loaded_and_mod.matches(true, true, false));
        assert!(!loaded_and_mod.matches(true, false, true));
        assert!(loaded_and_mod.matches(false, true, true));
    }

    #[test]
    fn clamp_buf_line_range_clamps_bounds_to_buffer_lines() {
        assert_eq!(clamp_buf_line_range(0, 10, 5), (1, 5));
        assert_eq!(clamp_buf_line_range(2, 4, 10), (2, 4));
        assert_eq!(clamp_buf_line_range(6, 8, 5), (6, 5));
        assert_eq!(clamp_buf_line_range(1, 0, 5), (1, 0));
    }

    #[test]
    fn cursor_adjustments_handle_delete_and_append_boundaries() {
        // Delete lines 3..=5 (count=3) leaving 7 lines total.
        assert_eq!(adjust_cursor_after_delete(2, 3, 5, 3, 7), 2);
        assert_eq!(adjust_cursor_after_delete(3, 3, 5, 3, 7), 3);
        assert_eq!(adjust_cursor_after_delete(5, 3, 5, 3, 7), 3);
        assert_eq!(adjust_cursor_after_delete(8, 3, 5, 3, 7), 5);
        // Deleting tail clamps cursor to remaining line_count.
        assert_eq!(adjust_cursor_after_delete(5, 4, 6, 3, 3), 3);

        assert_eq!(adjust_cursor_after_append(3, 3, 4), 3);
        assert_eq!(adjust_cursor_after_append(4, 3, 4), 8);
    }

    #[test]
    fn prompt_prefix_and_update_plan_handle_match_and_mismatch() {
        assert!(prompt_prefix_matches(b">>> hello", b">>> ", 4));
        assert!(!prompt_prefix_matches(b">>> hello", b"$ ", 4));
        assert!(!prompt_prefix_matches(b">>", b">>> ", 2));
        assert!(!prompt_prefix_matches(b">>>", b">>>", -1));

        assert_eq!(
            plan_prompt_update(b">>> hello", b">>> ", 2, 4, 7),
            PromptUpdatePlan::ReplacePrefix {
                splice_old_len: 4,
                new_col: 5,
            }
        );
        assert_eq!(
            plan_prompt_update(b"edited", b">>> ", 2, 4, 3),
            PromptUpdatePlan::ReplaceWholeLine {
                splice_old_len: 6,
                new_col: 2,
            }
        );
    }
}
