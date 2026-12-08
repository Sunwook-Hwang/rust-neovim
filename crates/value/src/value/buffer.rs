//! Buffer queries and context switching borrow editor objects without copying them.
use super::*;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf, win};
pub mod retired;
pub const BUF_VARS: usize = reovim_base::typed_refs::buf::VARS.offset();
#[inline(always)]
fn current_buf() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline(always)]
fn current_win() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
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

/// 8-byte-aligned 56-byte autocmd save storage embedded in `CobState`.
#[repr(C)]
pub(super) struct CobAco([u64; 7]);

/// Typed layout matching C `cob_T` (`sizeof(cob_T) == 72`).
#[repr(C)]
struct CobState {
    window: *mut c_void,
    aco: CobAco,
    using: i32,
    visual: i32,
}

const _: () = {
    assert!(core::mem::size_of::<CobState>() == retired::COB_SIZE);
    assert!(core::mem::offset_of!(CobState, window) == 0);
    assert!(core::mem::offset_of!(CobState, aco) == 8);
    assert!(core::mem::offset_of!(CobState, using) == 64);
    assert!(core::mem::offset_of!(CobState, visual) == 68);
};

fn find_buffer_live<'a>(arg: Option<ValueRef<'_>>) -> Option<LiveBuffer<'a>> {
    let arg = arg?;
    if let Some(ScalarSnapshot::Number(n)) = arg.scalar_snapshot() {
        // SAFETY: `native_find_nr` returns null or a live `buf_T` on the editor main thread.
        return unsafe { LiveBuffer::from_raw(retired::native_find_nr(n as i32)) };
    }
    if arg.kind() != STRING {
        return None;
    }
    // SAFETY: `arg` is a live `STRING` `Value` on the editor main thread.
    unsafe {
        let name = (*arg.as_ptr()).data.string;
        if name.is_null() {
            return None;
        }
        let name_cstr = core::ffi::CStr::from_ptr(name.cast());
        if let Some(found) = LiveBuffer::from_raw(retired::native_find_name(name_cstr)) {
            return Some(found);
        }
        let target_bytes = name_cstr.to_bytes();
        let mut cur = crate::value::window::host::firstbuf_live();
        while let Some(buf) = cur {
            let s: *const u8 = buf.read(buf::SFNAME).cast_const();
            if !s.is_null() {
                let s_cstr = core::ffi::CStr::from_ptr(s.cast());
                if (retired::native_url(s_cstr) || retired::native_nofilename(buf))
                    && s_cstr.to_bytes() == target_bytes
                {
                    return Some(buf);
                }
            }
            cur = buf.next();
        }
        None
    }
}

fn find_win_for_curbuf() {
    let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let n = cur_buf.read(buf::INFOS_SIZE);
    let items = cur_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
    if n == 0 || items.is_null() {
        return;
    }
    // SAFETY: `b_wininfo` holds `n` initialized `wininfo_T*` entries whose first field is `wi_win`.
    unsafe {
        for &info in core::slice::from_raw_parts(items, n) {
            let w = *info.cast::<*mut c_void>();
            if LiveWindow::from_raw(w).and_then(LiveWindow::buffer) == Some(cur_buf) {
                *current_win() = w;
                break;
            }
        }
    }
}
fn change_other_buffer_prepare(cob: &mut CobState, target: LiveBuffer<'_>) {
    // SAFETY: Runs on the editor main thread with valid `curwin`/`curbuf`/`VIsual_active`.
    unsafe {
        *cob = CobState {
            window: *current_win(),
            aco: CobAco([0; 7]),
            using: 0,
            visual: i32::from(*visual_active()),
        };
        *visual_active() = false;
        *current_buf() = target.as_ptr();
        find_win_for_curbuf();
        if let Some(cw) = crate::value::window::host::curwin_live()
            && cw.buffer() != Some(target)
        {
            if let Some(wb) = cw.buffer() {
                *current_buf() = wb.as_ptr();
            }
            retired::native_prep(&mut cob.aco, target);
            cob.using = 1;
        }
    }
}
fn change_other_buffer_restore(cob: &mut CobState) {
    // SAFETY: Restores state previously saved by `change_other_buffer_prepare`.
    unsafe {
        if cob.using != 0 {
            retired::native_restore(&mut cob.aco);
        } else {
            *current_win() = cob.window;
            if let Some(wb) = crate::value::window::host::curwin_live().and_then(LiveWindow::buffer)
            {
                *current_buf() = wb.as_ptr();
            }
        }
        *visual_active() = cob.visual != 0;
    }
}
fn f_bufload(args: EvalArgs<'_>, _ret: &mut ValueMut<'_>) {
    let Some(arg) = args.get(0) else {
        return;
    };
    // SAFETY: `arg` is a live builtin argument on the editor main thread.
    unsafe {
        if let Some(live_b) = LiveBuffer::from_raw(retired::native_get_arg(arg)) {
            if reovim_base::editor_globals::swap_exists_action() != 4 {
                reovim_base::editor_globals::set_swap_exists_action(0);
            }
            retired::native_ensure_loaded(live_b);
        }
    }
}
fn f_bufname(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_empty_string();
    let live_buf = match args.get(0) {
        None => crate::value::window::host::curbuf_live(),
        Some(arg) => {
            // SAFETY: `arg` is a live builtin argument on the editor main thread.
            unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(retired::native_buf_arg(arg)) }
        }
    };
    if let Some(buf) = live_buf {
        let bytes = buf.read_cstr_bytes(buf::FNAME);
        if !buf.read(buf::FNAME).is_null() {
            ret.set_bytes(bytes);
        }
    }
}
fn f_bufnr(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(-1);
    let mut live_buf = match args.get(0) {
        None => crate::value::window::host::curbuf_live(),
        Some(arg) => {
            // SAFETY: `arg` is a live builtin argument on the editor main thread.
            unsafe {
                if !retired::native_check_arg(arg) {
                    return;
                }
                reovim_base::editor_globals::add_emsg_off(1);
                let b = retired::native_get_buf(arg, false);
                reovim_base::editor_globals::add_emsg_off(-1);
                reovim_base::typed_refs::LiveBuffer::from_raw(b)
            }
        }
    };
    if live_buf.is_none()
        && args
            .get(1)
            .and_then(ValueRef::number_checked)
            .is_some_and(|n| n != 0)
        && let Some(arg0) = args.get(0)
    {
        let mut buf = [0u8; 65];
        // SAFETY: `arg0` is a valid `Value` and `buf` is a 65-byte scratch buffer on the main thread.
        unsafe {
            let s = value_string(arg0.as_ptr(), buf.as_mut_ptr());
            if !s.is_null() {
                live_buf = reovim_base::typed_refs::LiveBuffer::from_raw(retired::native_new_buf(
                    core::ffi::CStr::from_ptr(s.cast()),
                ));
            }
        }
    }
    if let Some(buf) = live_buf {
        ret.set_number(i64::from(buf.number()));
    }
}
fn buf_win_common(args: EvalArgs<'_>, ret: &mut ValueMut<'_>, get_nr: bool) {
    ret.set_number(-1);
    let Some(arg0) = args.get(0) else {
        return;
    };
    let b = retired::native_buf_arg(arg0);
    if b.is_null() {
        return;
    }
    let Some(tab) = crate::value::window::host::curtab_live() else {
        return;
    };
    let mut cur = crate::value::window::host::firstwin_live();
    let mut nr = 0;
    while let Some(win) = cur {
        let eligible = !get_nr || crate::value::window::win_has_winnr_live(win, tab);
        if get_nr && eligible {
            nr += 1;
        }
        if eligible && win.buffer().is_some_and(|wb| wb.as_ptr() == b) {
            ret.set_number(i64::from(if get_nr { nr } else { win.handle() }));
            break;
        }
        cur = win.next();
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
fn get_buffer_info_windows_live(
    live_buf: LiveBuffer<'_>,
    snapshot: Option<&[(usize, usize, i32)]>,
) -> Option<DictMut<'static>> {
    let mut d = DictMut::alloc()?;
    let b = live_buf.as_ptr();
    d.add_number(b"bufnr", i64::from(live_buf.number()));
    let name: *const u8 = live_buf.read(buf::FULL_NAME).cast_const();
    let is_curbuf = crate::value::window::host::curbuf_live() == Some(live_buf);
    let curwin_lnum =
        crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::CURSOR).line);
    // SAFETY: `live_buf` and `d` are live editor structs on the main thread.
    let (lnum, changed, is_command) = unsafe {
        dict_add_str_len(
            d.as_ptr(),
            b"name".as_ptr(),
            4,
            if name.is_null() {
                crate::value::host::empty()
            } else {
                name
            },
            -1,
        );
        let lnum = if is_curbuf {
            curwin_lnum
        } else {
            retired::native_find_lnum(live_buf)
        };
        (lnum, retired::native_changed(live_buf), b == *command_buf())
    };
    d.add_number(b"lnum", i64::from(lnum));
    d.add_number(b"linecount", i64::from(live_buf.line_count()));
    let loaded = live_buf.is_loaded();
    d.add_number(b"loaded", i64::from(loaded));
    d.add_number(b"listed", i64::from(live_buf.read(buf::LISTED)));
    d.add_number(b"changed", i64::from(changed));
    d.add_number(b"changedtick", live_buf.changedtick());
    d.add_number(
        b"hidden",
        i64::from(loaded && live_buf.read(buf::WINDOWS) == 0),
    );
    d.add_number(b"command", i64::from(is_command));
    d.add_vars(b"variables", live_buf);
    d.add_new_list(b"windows", -3, |windows| {
        if let Some(items) = snapshot {
            let key = b as usize;
            let first = items.partition_point(|&(buffer, _, _)| buffer < key);
            for &(buffer, _, handle) in &items[first..] {
                if buffer != key {
                    break;
                }
                windows.append_number(i64::from(handle));
            }
        } else {
            all_windows(|w| {
                if w.buffer() == Some(live_buf) {
                    windows.append_number(i64::from(w.handle()));
                }
            });
        }
    });
    // SAFETY: `live_buf` and `d` are live editor structs on the main thread.
    unsafe {
        if retired::native_has_signs(live_buf) {
            dict_add_list(
                d.as_ptr(),
                b"signs".as_ptr(),
                5,
                retired::native_signs(live_buf),
            );
        }
    }
    d.add_number(b"lastused", live_buf.read(buf::LAST_USED));
    Some(d)
}

fn f_getbufinfo(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(mut list) = ret.alloc_list(-3) else {
        return;
    };
    let mut selected = None;
    let mut flags = [false; 3];
    if let Some(arg0) = args.get(0) {
        if arg0.kind() == DICT {
            // SAFETY: `arg0` has `kind == DICT` on the editor main thread.
            if let Some(dict) = unsafe { DictRef::from_raw((*arg0.as_ptr()).data.dict) } {
                for (i, key) in [b"buflisted".as_slice(), b"bufloaded", b"bufmodified"]
                    .iter()
                    .enumerate()
                {
                    flags[i] = dict.find_value(key).is_some_and(|v| v.number_strict() != 0);
                }
            }
        } else {
            // SAFETY: `arg0` is a live builtin argument on the editor main thread.
            let found = unsafe {
                reovim_base::typed_refs::LiveBuffer::from_raw(retired::native_buf_arg(arg0))
            };
            if found.is_none() {
                return;
            }
            selected = found;
        }
    }
    if let Some(buf) = selected {
        if let Some(d) = get_buffer_info_windows_live(buf, None) {
            list.append_dict(d);
        }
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
        let is_listed = buf.read(buf::LISTED) != 0;
        let is_loaded = buf.is_loaded();
        let is_changed = buf.read(buf::CHANGED) != 0;
        if filter.matches(is_listed, is_loaded, is_changed)
            && let Some(d) =
                get_buffer_info_windows_live(buf, multiple.then_some(snapshot.as_slice()))
        {
            list.append_dict(d);
        }
        cur = buf.next();
    }
}
fn get_buffer_lines_live(
    live_buf: Option<LiveBuffer<'_>>,
    start: i32,
    end: i32,
    retlist: bool,
    ret: &mut ValueMut<'_>,
) {
    if !retlist {
        ret.set_empty_string();
    }
    let Some(live_buf) = live_buf else {
        if retlist {
            let _ = ret.alloc_list(0);
        }
        return;
    };
    if !live_buf.is_loaded() || start < 0 || end < start {
        if retlist {
            let _ = ret.alloc_list(0);
        }
        return;
    }
    let count = live_buf.line_count();
    if retlist {
        let (mut s_line, e_line) = clamp_buf_line_range(start, end, count);
        let Some(mut list) = ret.alloc_list((e_line - s_line + 1) as isize) else {
            return;
        };
        // SAFETY: `live_buf` is loaded and `s_line..=e_line` is clamped to `1..=count`.
        unsafe {
            while s_line <= e_line {
                let s = retired::native_line(live_buf, s_line);
                list_append_string(
                    list.as_ptr(),
                    s,
                    retired::native_line_len(live_buf, s_line) as isize,
                );
                s_line += 1;
            }
        }
    } else if start >= 1 && start <= count {
        // SAFETY: `live_buf` is loaded and `1 <= start <= count`.
        let bytes = unsafe {
            let s = retired::native_line(live_buf, start);
            let len = retired::native_line_len(live_buf, start).max(0) as usize;
            core::slice::from_raw_parts(s, len)
        };
        ret.set_bytes(bytes);
    }
}
fn getbufline(args: EvalArgs<'_>, ret: &mut ValueMut<'_>, retlist: bool) {
    let (Some(arg0), Some(arg1)) = (args.get(0), args.get(1)) else {
        return;
    };
    let arg2 = args.get(2);
    // SAFETY: `args` are valid builtin slots on the editor main thread.
    let (live_buf, start, end) = unsafe {
        let before = *did_emsg();
        let live_buf = LiveBuffer::from_raw(retired::native_buf_arg(arg0));
        let start = retired::native_lnum_buf(arg1, live_buf);
        if *did_emsg() > before {
            return;
        }
        let end = match arg2 {
            None => start,
            Some(a2) => retired::native_lnum_buf(a2, live_buf),
        };
        (live_buf, start, end)
    };
    get_buffer_lines_live(live_buf, start, end, retlist, ret);
}
fn f_getline(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(arg0) = args.get(0) else {
        return;
    };
    let arg1 = args.get(1);
    let retlist = arg1.is_some();
    let start = retired::native_lnum(arg0);
    let end = match arg1 {
        Some(a1) => retired::native_lnum(a1),
        None => start,
    };
    get_buffer_lines_live(
        crate::value::window::host::curbuf_live(),
        start,
        end,
        retlist,
        ret,
    );
}
fn f_deletebufline(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    ret.set_number(1);
    let (Some(arg0), Some(arg1)) = (args.get(0), args.get(1)) else {
        return;
    };
    let arg2 = args.get(2);
    let mut cob = CobState {
        window: ptr::null_mut(),
        aco: CobAco([0; 7]),
        using: 0,
        visual: 0,
    };
    // SAFETY: `args` are valid builtin arguments on the editor main thread.
    unsafe {
        let before = *did_emsg();
        let b = retired::native_get_buf(arg0, false);
        let Some(live_b) = LiveBuffer::from_raw(b) else {
            return;
        };
        let first = retired::native_lnum_buf(arg1, Some(live_b));
        if *did_emsg() > before {
            return;
        }
        let mut last = match arg2 {
            Some(a2) => retired::native_lnum_buf(a2, Some(live_b)),
            None => first,
        };
        if !live_b.is_loaded() || first < 1 || first > live_b.line_count() || last < first {
            return;
        }
        let current = crate::value::window::host::curbuf_live() == Some(live_b);
        if !current {
            change_other_buffer_prepare(&mut cob, live_b);
        }
        let cur_lines = crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::line_count);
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
                    && wb == live_b
                    && let Some(mut wm) = LiveWindowMut::from_raw(w.as_ptr())
                {
                    let mut cursor = wm.read(win::CURSOR);
                    cursor.line = adjust_cursor_after_delete(
                        cursor.line,
                        first,
                        last,
                        count,
                        wb.line_count(),
                    );
                    wm.write(win::CURSOR, cursor);
                }
            });
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(*current_win());
            retired::deleted_lines_mark(first, count);
            ret.set_number(0);
        }
        if !current {
            change_other_buffer_restore(&mut cob);
        }
    }
}

fn set_buffer_lines(
    live_target: LiveBuffer<'_>,
    number: i32,
    append: bool,
    lines: ValueRef<'_>,
    result: &mut ValueMut<'_>,
) {
    let mut line_number = number.wrapping_add(i32::from(append));
    let mut added = 0;
    let current = crate::value::window::host::curbuf_live() == Some(live_target);
    if (!current && !live_target.is_loaded()) || line_number < 1 {
        result.set_number(1);
        return;
    }
    let lines_ptr = lines.as_ptr();
    // SAFETY: `live_target`, `lines`, and `result` are live editor values on the main thread.
    unsafe {
        let mut cob = CobState {
            window: ptr::null_mut(),
            aco: CobAco([0; 7]),
            using: 0,
            visual: 0,
        };
        if !current {
            change_other_buffer_prepare(&mut cob, live_target);
        }
        let curbuf_lines =
            || crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::line_count);
        let append_number = if append {
            line_number - 1
        } else {
            curbuf_lines()
        };
        let mut list = ptr::null_mut::<List>();
        let mut item = ptr::null_mut::<ListItem>();
        let mut line = ptr::null_mut::<u8>();
        let mut empty = false;
        if (*lines_ptr).kind == LIST {
            list = (*lines_ptr).data.list;
            if list.is_null() || (*list).len == 0 {
                empty = true;
            } else {
                item = (*list).first;
            }
        } else {
            line = crate::upcalls_l4_eval::reovim_upcall_l4e_p_tv_tostring(lines_ptr, false);
        }
        if !empty {
            loop {
                if (*lines_ptr).kind == LIST {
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
                result.set_number(1);
                if line.is_null() || line_number > curbuf_lines().wrapping_add(1) {
                    break;
                }
                if reovim_base::editor_globals::u_sync_once() == 2 {
                    reovim_base::editor_globals::set_u_sync_once(1);
                    retired::u_sync(true);
                }
                if !append && line_number <= curbuf_lines() {
                    let old = crate::value::window::host::curbuf_live()
                        .map_or(ptr::null(), |cb| retired::native_line(cb, line_number));
                    let old_length = garray::string_len(old) as i32;
                    if retired::u_savesub(line_number) != 0
                        && retired::native_replace(
                            line_number,
                            core::ffi::CStr::from_ptr(line.cast()),
                            true,
                        ) != 0
                    {
                        retired::inserted_bytes(
                            line_number,
                            0,
                            old_length,
                            garray::string_len(line) as i32,
                        );
                        if current
                            && crate::value::window::host::curwin_live()
                                .is_some_and(|w| w.read(win::CURSOR).line == line_number)
                        {
                            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(
                                *current_win(),
                            );
                        }
                        result.set_number(0);
                    }
                } else if added > 0 || retired::u_save(line_number - 1, line_number) != 0 {
                    added += 1;
                    if retired::native_append(
                        line_number - 1,
                        core::ffi::CStr::from_ptr(line.cast()),
                        0,
                        false,
                    ) != 0
                    {
                        result.set_number(0);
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
                let cur_b = crate::value::window::host::curbuf_live();
                let cur_w = crate::value::window::host::curwin_live();
                all_windows(|window| {
                    if let Some(wb) = window.buffer()
                        && wb == live_target
                        && (Some(wb) != cur_b || Some(window) == cur_w)
                        && let Some(mut wm) = LiveWindowMut::from_raw(window.as_ptr())
                    {
                        let mut cursor = wm.read(win::CURSOR);
                        cursor.line = adjust_cursor_after_append(cursor.line, append_number, added);
                        wm.write(win::CURSOR, cursor);
                    }
                });
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(*current_win());
                crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*current_win());
            }
        }
        if !current {
            change_other_buffer_restore(&mut cob);
        }
    }
}
fn buf_set_append_line(args: EvalArgs<'_>, result: &mut ValueMut<'_>, append: bool) {
    let (Some(arg0), Some(arg1), Some(arg2)) = (args.get(0), args.get(1), args.get(2)) else {
        result.set_number(1);
        return;
    };
    // SAFETY: `args` and `result` are valid builtin slots on the editor main thread.
    unsafe {
        let before = *did_emsg();
        let Some(live_buf) = LiveBuffer::from_raw(retired::native_get_buf(arg0, false)) else {
            result.set_number(1);
            return;
        };
        let number = retired::native_lnum_buf(arg1, Some(live_buf));
        if *did_emsg() == before {
            set_buffer_lines(live_buf, number, append, arg2, result);
        }
    }
}
fn curbuf_set_append_line(args: EvalArgs<'_>, result: &mut ValueMut<'_>, append: bool) {
    let (Some(arg0), Some(arg1)) = (args.get(0), args.get(1)) else {
        return;
    };
    // SAFETY: `args` and `result` are valid builtin slots on the editor main thread.
    unsafe {
        let before = *did_emsg();
        let number = retired::native_lnum(arg0);
        if *did_emsg() == before {
            if let Some(cur) = crate::value::window::host::curbuf_live() {
                set_buffer_lines(cur, number, append, arg1, result);
            } else {
                result.set_number(1);
            }
        }
    }
}
fn f_append(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    curbuf_set_append_line(args, result, true);
}
fn f_setline(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    curbuf_set_append_line(args, result, false);
}
fn f_appendbufline(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    buf_set_append_line(args, result, true);
}
fn f_setbufline(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    buf_set_append_line(args, result, false);
}
fn f_bufexists(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    result.set_number(i64::from(find_buffer_live(args.get(0)).is_some()));
}
fn f_buflisted(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    let listed = find_buffer_live(args.get(0)).is_some_and(|b| b.read(buf::LISTED) != 0);
    result.set_number(i64::from(listed));
}
fn f_bufloaded(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    let loaded = find_buffer_live(args.get(0)).is_some_and(LiveBuffer::is_loaded);
    result.set_number(i64::from(loaded));
}
fn f_bufadd(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    let Some(arg0) = args.get(0) else {
        return;
    };
    let mut buffer = [0u8; 65];
    // SAFETY: `arg0` is a valid `Value` and `buffer` is a 65-byte scratch buffer on the main thread.
    let fnum = unsafe {
        let name = crate::value::typval_retired::reovim_value_string(
            arg0.as_ptr(),
            buffer.as_mut_ptr(),
            false,
        );
        let name_opt = if *name == 0 {
            None
        } else {
            Some(core::ffi::CStr::from_ptr(name.cast()))
        };
        retired::native_add(name_opt, 0)
    };
    result.set_number(i64::from(fnum));
}
fn f_getbufline(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    getbufline(args, result, true);
}
fn f_getbufoneline(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    getbufline(args, result, false);
}
fn f_bufwinid(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    buf_win_common(args, result, false);
}
fn f_bufwinnr(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    buf_win_common(args, result, true);
}
fn prompt_callback(
    args: EvalArgs<'_>,
    offset: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::BufferTag, c_void>,
) {
    let (Some(arg0), Some(arg1)) = (args.get(0), args.get(1)) else {
        return;
    };
    // SAFETY: `args` are valid builtin arguments on the editor main thread; `offset` is a typed `Callback` field in `buf_T`.
    unsafe {
        if retired::check_secure() {
            return;
        }
        let Some(live_buf) = LiveBufferMut::from_raw(retired::native_get_buf(arg0, false)) else {
            return;
        };
        let mut callback = Callback {
            kind: 0,
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
        };
        if !crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(&mut callback, arg1.as_ptr()) {
            return;
        }
        let output = live_buf.field_ptr(offset).cast::<Callback>();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(output);
        ptr::write(output, callback);
    }
}
fn f_prompt_setcallback(args: EvalArgs<'_>, _result: &mut ValueMut<'_>) {
    prompt_callback(args, buf::PROMPT_CALLBACK);
}
fn f_prompt_setinterrupt(args: EvalArgs<'_>, _result: &mut ValueMut<'_>) {
    prompt_callback(args, buf::PROMPT_INTERRUPT);
}
fn concatenate_bytes(left: &[u8], right: &[u8]) -> *mut u8 {
    let mut combined = Vec::with_capacity(left.len() + right.len());
    combined.extend_from_slice(left);
    combined.extend_from_slice(right);
    crate::value::duplicate_bytes(&combined)
}
fn f_prompt_appendbuf(args: EvalArgs<'_>, result: &mut ValueMut<'_>) {
    result.set_number(1);
    let (Some(arg0), Some(arg1)) = (args.get(0), args.get(1)) else {
        return;
    };
    let lines = arg1.as_ptr();
    // SAFETY: `args` are valid builtin arguments on the editor main thread.
    unsafe {
        let before = *did_emsg();
        let buffer = retired::native_buf_arg(arg0);
        let Some(mut live_buf) = LiveBufferMut::from_raw(buffer) else {
            return;
        };
        if !retired::native_prompt(live_buf.as_ref()) {
            return;
        }
        let number = live_buf.read(buf::PROMPT_START_LINE).wrapping_sub(1).max(0);
        let mut concatenated = false;
        if !live_buf.read(buf::PROMPT_APPEND) {
            let text_ptr = if number > 0 {
                retired::native_line(live_buf.as_ref(), number)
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
                let left = core::ffi::CStr::from_ptr(text_ptr.cast()).to_bytes();
                let right = core::ffi::CStr::from_ptr(str_.cast()).to_bytes();
                let new = concatenate_bytes(left, right);
                crate::value::typval_retired::entry_tv_clear(target);
                (*target).kind = STRING;
                (*target).data.string = new;
            }
        }
        if *did_emsg() == before
            && let Some(live_ro) = LiveBuffer::from_raw(buffer)
        {
            if concatenated && (*(*lines).data.list).len > 1 {
                let list = (*lines).data.list;
                let item = (*list).first;
                if let Some(first_val) = ValueRef::from_raw(ptr::addr_of_mut!((*item).value)) {
                    set_buffer_lines(live_ro, number, false, first_val, result);
                }
                if (*result.as_ptr()).data.number == 0 {
                    reovim_tv_list_item_remove(list, item);
                    set_buffer_lines(live_ro, number, true, arg1, result);
                }
            } else {
                set_buffer_lines(
                    live_ro,
                    number,
                    live_buf.read(buf::PROMPT_APPEND),
                    arg1,
                    result,
                );
            }
        }
        if (*result.as_ptr()).data.number == 0 {
            live_buf.write(buf::PROMPT_APPEND, false);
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
                let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                if bytes.last() == Some(&b'\n') {
                    live_buf.write(buf::PROMPT_APPEND, true);
                }
            }
        }
    }
}
fn f_prompt_setprompt(args: EvalArgs<'_>, _result: &mut ValueMut<'_>) {
    let (Some(arg0), Some(arg1)) = (args.get(0), args.get(1)) else {
        return;
    };
    // SAFETY: `args` are valid builtin arguments on the editor main thread.
    unsafe {
        if retired::check_secure() {
            return;
        }
        let buffer = retired::native_get_buf(arg0, false);
        let Some(mut live_buf) = LiveBufferMut::from_raw(buffer) else {
            return;
        };
        let mut nbuf = [0u8; 65];
        let prompt = crate::value::typval_retired::reovim_value_string(
            arg1.as_ptr(),
            nbuf.as_mut_ptr(),
            false,
        );
        let prompt_bytes = core::ffi::CStr::from_ptr(prompt.cast()).to_bytes();
        let length = prompt_bytes.len() as i32;
        if retired::native_prompt(live_buf.as_ref()) && live_buf.as_ref().is_loaded() {
            let mut number = live_buf.read(buf::PROMPT_START_LINE);
            let cur_lines =
                crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::line_count);
            if number < 1 || number > cur_lines {
                number = number.min(live_buf.as_ref().line_count()).max(1);
                live_buf.write(buf::PROMPT_START_LINE, number);
                if let Some(mut cur_b) = crate::value::window::host::curbuf_live_mut() {
                    cur_b.write(buf::PROMPT_APPEND, true);
                }
            }
            let old_prompt = retired::native_prompt_string(live_buf.as_ref());
            let old_line = retired::native_line(live_buf.as_ref(), number);
            let old_length = retired::native_line_len(live_buf.as_ref(), number);
            let old_prompt_slice = core::ffi::CStr::from_ptr(old_prompt.cast()).to_bytes();
            let old_line_slice = core::slice::from_raw_parts(old_line, old_length.max(0) as usize);
            let cur_col =
                crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::CURSOR).col);
            let old_column = live_buf.read(buf::PROMPT_START_COL);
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
                    retired::native_replace_buf(
                        live_buf.as_ref(),
                        number,
                        core::ffi::CStr::from_ptr(prompt.cast()),
                        true,
                        false,
                    );
                    retired::native_splice(
                        live_buf.as_ref(),
                        number - 1,
                        0,
                        splice_old_len,
                        length,
                    );
                    new_col
                }
                PromptUpdatePlan::ReplacePrefix {
                    splice_old_len,
                    new_col,
                } => {
                    let tail = core::ffi::CStr::from_ptr(old_line.add(old_column as usize).cast())
                        .to_bytes();
                    let new_line = concatenate_bytes(prompt_bytes, tail);
                    if retired::native_replace_buf(
                        live_buf.as_ref(),
                        number,
                        core::ffi::CStr::from_ptr(new_line.cast()),
                        false,
                        false,
                    ) == 0
                    {
                        crate::allocation::xfree(new_line.cast());
                    }
                    retired::native_splice(
                        live_buf.as_ref(),
                        number - 1,
                        0,
                        splice_old_len,
                        length,
                    );
                    new_col
                }
            };
            if let Some(mut cw) = crate::value::window::host::curwin_live_mut()
                && cw.as_ref().buffer() == Some(live_buf.as_ref())
                && cw.read(win::CURSOR).line == number
            {
                let mut cursor = cw.read(win::CURSOR);
                cursor.col = column;
                cw.write(win::CURSOR, cursor);
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col(cw.as_ptr());
            }
            retired::native_changed_lines(
                live_buf.as_ref(),
                number,
                0,
                number.wrapping_add(1),
                0,
                true,
            );
            retired::native_clear_undo(live_buf.as_ref());
        }
        crate::allocation::xfree(live_buf.read(buf::PROMPT_TEXT).cast());
        live_buf.write(
            buf::PROMPT_TEXT,
            duplicate(prompt_bytes.as_ptr(), prompt_bytes.len()),
        );
        live_buf.write(buf::PROMPT_START_COL, length);
    }
}

pub unsafe fn buf_arg(arg: *mut Value) -> *mut c_void {
    // SAFETY: Caller passes a valid `Value*` on the editor main thread.
    unsafe { super::ValueRef::from_raw(arg) }.map_or(ptr::null_mut(), retired::native_buf_arg)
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
