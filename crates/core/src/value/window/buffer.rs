// Buffer identities and window history use borrowed native storage.
use reovim_base::typed_refs::BufferRef as BufHandle;

fn resolve_buf_lookup_number(number: i32, alt_fnum: i32) -> i32 {
    if number == 0 { alt_fnum } else { number }
}

fn should_reuse_buffer(
    has_full_name: bool,
    window_count: i32,
    has_terminal: bool,
    empty_or_unloaded: bool,
    is_special_bt: bool,
    is_changed: bool,
) -> bool {
    !has_full_name
        && window_count <= 1
        && !has_terminal
        && empty_or_unloaded
        && !is_special_bt
        && !is_changed
}

fn matches_wininfo_primary(
    same_window: bool,
    skip_diff: bool,
    other_tab_diff: bool,
    options: bool,
    optset: bool,
) -> bool {
    same_window && (!skip_diff || !other_tab_diff) && (!options || optset)
}

fn matches_wininfo_fallback(
    other_tab_diff: bool,
    options: bool,
    optset: bool,
    same_buffer: bool,
) -> bool {
    !other_tab_diff && (!options || optset || same_buffer)
}

/// Pure Safe Rust backward membership check in the intrusive buffer list.
fn buf_valid_in_list(
    target: BufHandle,
    mut current: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
) -> bool {
    while let Some(buf) = current {
        if buf.raw() == target {
            return true;
        }
        current = buf.prev();
    }
    false
}

/// Pure Safe Rust `'bufhidden'` decision given the first byte of `b_p_bh` and global/command flags.
#[inline]
fn should_hide_buffer(bh_first: u8, global_hidden: bool, cmd_hide: bool) -> bool {
    match bh_first {
        b'u' | b'w' | b'd' => false,
        b'h' => true,
        _ => global_hidden || cmd_hide,
    }
}

/// Pure Safe Rust `'buftype'` predicate for buffers without a filename (`nofile`, `acwrite`, `prompt`, or terminal).
#[inline]
fn buftype_has_no_filename(bt: &[u8], has_terminal: bool) -> bool {
    has_terminal
        || matches!(bt.first(), Some(b'a' | b'p'))
        || (bt.first() == Some(&b'n') && bt.get(2) == Some(&b'f'))
}

/// Pure Safe Rust `'buftype'` predicate for buffers that cannot be read from a file.
#[inline]
fn buftype_has_no_fileread(bt: &[u8]) -> bool {
    matches!(bt.first(), Some(b't' | b'q' | b'p'))
        || (bt.first() == Some(&b'n') && bt.get(2) == Some(&b'f'))
}

/// Pure Safe Rust `'buftype'` predicate for buffers that cannot be written.
#[inline]
fn buftype_is_dontwrite(bt: &[u8], has_terminal: bool) -> bool {
    has_terminal || matches!(bt.first(), Some(b'n' | b'p'))
}

fn buf_valid(buffer: *mut c_void) -> bool {
    let Some(target) = BufHandle::from_raw(buffer) else {
        return false;
    };
    buf_valid_in_list(target, super::host::lastbuf_live())
}
pub fn reovim_buf_valid(buffer: *mut c_void) -> bool {
    buf_valid(buffer)
}
fn bufref_valid(reference: &BufferRef) -> bool {
    // SAFETY: `reference` is a valid `BufferRef` on the editor main thread.
    unsafe {
        if reference.free_count == *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count()
        {
            return true;
        }
        buf_valid(reference.buffer)
            && reovim_base::typed_refs::LiveBuffer::from_raw(reference.buffer)
                .is_some_and(|b| b.number() == reference.number)
    }
}
fn bufref_valid_opt(reference: Option<&BufferRef>) -> bool {
    reference.is_some_and(bufref_valid)
}
export!(bufref_opt reovim_bufref_valid, bufref_valid_opt, () -> bool);
fn curbuf_reusable() -> bool {
    let Some(buf) = super::host::curbuf_live() else {
        return false;
    };
    let ptr = buf.as_ptr();
    let has_full_name = !buf.read(reovim_base::typed_refs::buf::FULL_NAME).is_null();
    let window_count = buf.read(reovim_base::typed_refs::buf::WINDOWS);
    let has_terminal = !buf.read(reovim_base::typed_refs::buf::TERMINAL).is_null();
    if !should_reuse_buffer(
        has_full_name,
        window_count,
        has_terminal,
        true,
        false,
        false,
    ) {
        return false;
    }
    let unloaded = buf.read(reovim_base::typed_refs::buf::MEMFILE).is_null();
    // SAFETY: `ptr` is the live `curbuf` obtained from `curbuf_live()` on the main thread.
    let (empty_or_unloaded, is_special_bt, is_changed) = unsafe {
        let empty = unloaded || super::host::buffer_empty(ptr);
        if !empty {
            return false;
        }
        (
            empty,
            super::host::buffer_type_live(buf, false),
            crate::value::window::eval_retired::reovim_window_buffer_changed(ptr),
        )
    };
    should_reuse_buffer(
        has_full_name,
        window_count,
        has_terminal,
        empty_or_unloaded,
        is_special_bt,
        is_changed,
    )
}
export!(safe reovim_curbuf_reusable,curbuf_reusable,()->bool);
fn buflist_findnr(number: i32) -> *mut c_void {
    let alt_fnum = if number == 0 {
        super::host::curwin_live().map_or(0, |w| w.read(reovim_base::typed_refs::win::ALT_FNUM))
    } else {
        0
    };
    let lookup = resolve_buf_lookup_number(number, alt_fnum);
    eval_retired::reovim_buffer_lookup(lookup)
}
pub fn reovim_buflist_findnr(number: i32) -> *mut c_void {
    buflist_findnr(number)
}
fn buflist_nr2name(number: i32, full: i32, help: i32) -> *mut u8 {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    // SAFETY: Looks up live buffer by number and formats its filename on the main thread.
    unsafe {
        let Some(live_buf) = LiveBuffer::from_raw(buflist_findnr(number)) else {
            return ptr::null_mut();
        };
        let name = if full != 0 {
            live_buf.read(buf::FULL_NAME)
        } else {
            live_buf.read(buf::FNAME)
        };
        eval_retired::reovim_buffer_replace_home(
            if help != 0 {
                live_buf.as_ptr()
            } else {
                ptr::null_mut()
            },
            name,
        )
    }
}
export!(safe reovim_buflist_nr2name,buflist_nr2name,(number:i32,full:i32,help:i32)->*mut u8);
/// Pure Safe Rust check whether a `wininfo` entry represents a diff window in another tabpage.
fn wininfo_other_tab_diff_live(diff: i32, win: Option<WindowRef>) -> bool {
    diff != 0
        && !super::host::curtab_live()
            .zip(win)
            .is_some_and(|(ct, w)| tabpage_win_valid_live(ct, w))
}
fn find_wininfo(
    live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    options: bool,
    skip_diff: bool,
) -> *mut c_void {
    use reovim_base::typed_refs::{LiveWinInfo, wininfo};
    use reovim_base::typed_refs::{LiveWindow, buf};
    let Some(live_buf) = live_buf else {
        return ptr::null_mut();
    };
    // SAFETY: `live_buf` is a live `buf_T` with initialized `b_wininfo` list on the main thread.
    unsafe {
        let count = live_buf.read(buf::INFOS_SIZE);
        let items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
        let infos = if count == 0 || items.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(items, count)
        };
        let cur_win = super::host::curwin_live().map(LiveWindow::raw);
        for &raw_info in infos {
            let Some(info) = LiveWinInfo::from_raw(raw_info) else {
                continue;
            };
            let win_ref = WindowRef::from_raw(info.read(wininfo::WINDOW));
            let same_window = win_ref == cur_win && cur_win.is_some();
            let other_tab_diff = same_window
                && skip_diff
                && wininfo_other_tab_diff_live(info.read(wininfo::DIFF), win_ref);
            let optset = options && info.read(wininfo::OPTSET);
            if matches_wininfo_primary(same_window, skip_diff, other_tab_diff, options, optset) {
                return raw_info;
            }
        }
        if skip_diff {
            for &raw_info in infos {
                let Some(info) = LiveWinInfo::from_raw(raw_info) else {
                    continue;
                };
                let window = info.read(wininfo::WINDOW);
                let other_tab_diff = wininfo_other_tab_diff_live(
                    info.read(wininfo::DIFF),
                    WindowRef::from_raw(window),
                );
                let optset = options && info.read(wininfo::OPTSET);
                let same_buffer = LiveWindow::from_raw(window)
                    .and_then(LiveWindow::buffer)
                    .is_some_and(|b| b == live_buf);
                if matches_wininfo_fallback(other_tab_diff, options, optset, same_buffer) {
                    return raw_info;
                }
            }
        } else if let Some(&info) = infos.first() {
            return info;
        }
        ptr::null_mut()
    }
}
export!(live_buf reovim_find_wininfo,find_wininfo,(options:bool,skip_diff:bool)->*mut c_void);
fn buflist_findfmark(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> *mut c_void {
    use reovim_base::typed_refs::{LiveWinInfo, wininfo};
    // SAFETY: `find_wininfo` returns null or a live `wininfo_T*` owned by `live_buf`.
    match unsafe { LiveWinInfo::from_raw(find_wininfo(live_buf, false, false)) } {
        None => super::host::default_fmark(),
        Some(info) => info.field_ptr(wininfo::MARK),
    }
}
export!(live_buf reovim_buflist_findfmark,buflist_findfmark,()->*mut c_void);
fn buflist_name_nr(number: i32, name: Option<&mut *mut u8>, line: Option<&mut i32>) -> i32 {
    use reovim_base::typed_refs::{LiveFMark, fmark};
    // SAFETY: Queries live buffer and fmark on the editor main thread.
    unsafe {
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buflist_findnr(number))
        else {
            return 0;
        };
        let fname = live_buf.read(reovim_base::typed_refs::buf::FNAME);
        if fname.is_null() {
            return 0;
        }
        if let Some(name_slot) = name {
            *name_slot = fname;
        }
        let mark = LiveFMark::from_raw(buflist_findfmark(Some(live_buf))).expect("live fmark");
        if let Some(line_slot) = line {
            *line_slot = mark.read(fmark::POSITION).line;
        }
        1
    }
}
export!(buflist_name_nr reovim_buflist_name_nr, buflist_name_nr);
fn getaltfname(message: bool) -> *mut u8 {
    let mut filename = ptr::null_mut();
    let mut line = 0;
    if buflist_name_nr(0, Some(&mut filename), Some(&mut line)) == 0 {
        if message {
            super::host::window_command_error(0, 0);
        }
        ptr::null_mut()
    } else {
        filename
    }
}
export!(safe reovim_getaltfname,getaltfname,(message:bool)->*mut u8);
fn buflist_getfpos() {
    use reovim_base::typed_refs::win;
    use reovim_base::typed_refs::{LiveFMark, fmark};
    let (Some(cur_buf), Some(mut cur_win)) =
        (super::host::curbuf_live(), super::host::curwin_live_mut())
    else {
        return;
    };
    // SAFETY: `cur_buf` and `cur_win` are live on the editor main thread.
    unsafe {
        let mark = LiveFMark::from_raw(buflist_findfmark(Some(cur_buf))).expect("live fmark");
        let position = mark.read(fmark::POSITION);
        let mut cursor = cur_win.read(win::CURSOR);
        cursor.line = position.line;
        cur_win.write(win::CURSOR, cursor);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(cur_win.as_ptr());
        if *super::host::start_of_line() != 0 {
            let mut cursor = cur_win.read(win::CURSOR);
            cursor.col = 0;
            cur_win.write(win::CURSOR, cursor);
        } else {
            let mut cursor = cur_win.read(win::CURSOR);
            cursor.col = position.col;
            cur_win.write(win::CURSOR, cursor);
            super::host::check_cursor_col(cur_win.as_ptr());
            let mut cursor = cur_win.read(win::CURSOR);
            cursor.extra = 0;
            cur_win.write(win::CURSOR, cursor);
            cur_win.write(win::SET_CURSWANT, 1);
        }
        if *super::JUMP_OPTIONS & super::JUMP_VIEW != 0 {
            super::host::restore_mark_view(mark);
        }
    }
}
export!(safe reovim_buflist_getfpos,buflist_getfpos,()->());
fn buf_hide(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    let Some(live_buf) = live_buf else {
        return false;
    };
    let bh_first = live_buf
        .read_cstr_bytes(reovim_base::typed_refs::buf::HIDDEN)
        .first()
        .copied()
        .unwrap_or(0);
    // SAFETY: Reads main-thread `p_hid` and `cmdmod.cmod_flags` globals.
    let (hidden_opt, hide_flag) = unsafe {
        (
            *super::HIDDEN_OPTION != 0,
            *super::COMMAND_FLAGS & super::HIDE_FLAG != 0,
        )
    };
    should_hide_buffer(bh_first, hidden_opt, hide_flag)
}
export!(live_buf reovim_buf_hide,buf_hide,()->bool);
fn calc_percentage(part: i64, whole: i64) -> i32 {
    (if part > 1_000_000 {
        part / (whole / 100)
    } else {
        part.wrapping_mul(100) / whole
    }) as i32
}
pub fn reovim_calc_percentage(part: i64, whole: i64) -> i32 {
    calc_percentage(part, whole)
}
/// Pure Safe Rust label selector for special buffers without a filename.
#[inline]
fn special_buffer_label_id(is_cmdwin: bool, bt_first: u8) -> i32 {
    if is_cmdwin {
        2
    } else if bt_first == b'p' {
        3
    } else {
        4
    }
}

fn buf_get_fname_live(buf: reovim_base::typed_refs::LiveBuffer<'_>) -> *mut u8 {
    let name = buf.read(reovim_base::typed_refs::buf::FNAME);
    if name.is_null() {
        super::host::no_name()
    } else {
        name
    }
}
fn clear_wininfo(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>) {
    use reovim_base::typed_refs::buf;
    let Some(mut live_buf) = live_buf else {
        return;
    };
    let count = live_buf.read(buf::INFOS_SIZE);
    let items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
    if count > 0 && !items.is_null() {
        // SAFETY: `items` points to `count` live `wininfo_T*` entries owned by `live_buf`.
        unsafe {
            for &info in core::slice::from_raw_parts(items, count) {
                free_wininfo(
                    reovim_base::typed_refs::LiveWinInfoMut::from_raw(info),
                    Some(live_buf.as_ref()),
                );
            }
        }
    }
    live_buf.write(buf::INFOS_SIZE, 0);
}
export!(live_buf_mut reovim_clear_wininfo,clear_wininfo,()->());
fn buflist_setfpos(
    live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>,
    live_win: Option<reovim_base::typed_refs::LiveWindowMut<'_>>,
    mut line: i32,
    col: i32,
    copy_options: bool,
) {
    use reovim_base::typed_refs::{
        LiveFMarkMut, LiveWinInfo, LiveWinInfoMut, buf, fmark, win, wininfo,
    };
    let Some(mut live_buf) = live_buf else {
        return;
    };
    let live_win_ref = live_win.as_ref().map(|w| w.as_ref());
    let window = live_win_ref.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveWindow::as_ptr);
    // SAFETY: `live_buf` and optional `live_win` are live pointers on the editor main thread.
    unsafe {
        let count = live_buf.read(buf::INFOS_SIZE);
        let items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
        let found = if count > 0 && !items.is_null() {
            core::slice::from_raw_parts(items, count)
                .iter()
                .position(|&raw| {
                    LiveWinInfo::from_raw(raw).is_some_and(|wi| wi.read(wininfo::WINDOW) == window)
                })
        } else {
            None
        };
        let mut info = if let Some(index) = found {
            let infos = core::slice::from_raw_parts_mut(items, count);
            let raw_info = infos[index];
            infos.copy_within((index + 1)..count, index);
            live_buf.write(buf::INFOS_SIZE, count - 1);
            let wi = LiveWinInfoMut::from_raw(raw_info).expect("live wininfo");
            if copy_options && wi.read(wininfo::OPTSET) {
                super::host::clear_options(wi.field_ptr(wininfo::OPTIONS));
                super::host::delete_folds(live_buf.as_ptr(), wi.field_ptr(wininfo::FOLDS).cast());
            }
            wi
        } else {
            let raw_info = crate::allocation::xcalloc(1, super::INFO_SIZE);
            let mut wi = LiveWinInfoMut::from_raw(raw_info).expect("allocated wininfo");
            wi.write(wininfo::WINDOW, window);
            if line == 0 {
                line = 1;
            }
            wi
        };
        if line != 0 {
            let mut mark =
                LiveFMarkMut::from_raw(info.field_ptr(wininfo::MARK)).expect("live fmark");
            let mut pos = mark.read(fmark::POSITION);
            pos.line = line;
            pos.col = col;
            mark.write(fmark::POSITION, pos);
            if let Some(lw) = live_win_ref {
                eval_retired::reovim_buffer_history_view(&mut info, lw);
            }
        }
        if let Some(live_win) = live_win_ref {
            info.write(wininfo::CHANGE, live_win.read(win::CHANGELIST_INDEX));
            if copy_options {
                super::host::copy_options_raw(
                    live_win.field_ptr(win::OPTIONS),
                    info.field_ptr(wininfo::OPTIONS),
                );
                info.write(wininfo::MANUAL, live_win.read(win::FOLD_MANUAL));
                super::host::clone_folds(live_win, win::FOLDS, &mut info, wininfo::FOLDS);
                info.write(wininfo::OPTSET, true);
            }
        }
        eval_retired::reovim_buffer_history_push(&mut live_buf);
        let items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
        let count = live_buf.read(buf::INFOS_SIZE);
        let infos = core::slice::from_raw_parts_mut(items, count);
        infos.copy_within(0..(count - 1), 1);
        infos[0] = info.as_ptr();
    }
}
export!(live_buf_mut_win reovim_buflist_setfpos, buflist_setfpos, (line: i32, col: i32, copy_options: bool) -> ());
fn get_winopts(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) {
    use reovim_base::typed_refs::{LiveWinInfo, wininfo};
    use reovim_base::typed_refs::{LiveWindow, win};
    let buffer = live_buf.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `live_buf` is a live `buf_T` with an active `curwin` on the editor main thread.
    unsafe {
        let mut live_win = super::host::curwin_live_mut().expect("live curwin");
        let options = live_win.field_ptr(win::OPTIONS);
        super::host::clear_options(options);
        super::host::clear_folds(live_win.as_ptr());
        let info = LiveWinInfo::from_raw(find_wininfo(live_buf, true, true));
        let other = info.and_then(|wi| LiveWindow::from_raw(wi.read(wininfo::WINDOW)));
        let other_minimal =
            other.is_some_and(|w| w.read(win::CONFIG_STYLE) == super::MINIMAL_STYLE);
        if let Some(other_win) = other
            && other_win.as_ptr() != live_win.as_ptr()
            && other_win.read(win::BUFFER) == buffer
            && !other_minimal
        {
            super::host::copy_options_raw(other_win.field_ptr(win::OPTIONS), options);
            live_win.write(win::FOLD_MANUAL, other_win.read(win::FOLD_MANUAL));
            live_win.write(win::FOLDINVALID, true);
            super::host::clone_folds(other_win, win::FOLDS, &mut live_win, win::FOLDS);
        } else if let Some(wi) = info
            && wi.read(wininfo::OPTSET)
            && (other.is_none()
                || other.is_some_and(|w| w.as_ptr() == live_win.as_ptr())
                || !other_minimal)
        {
            super::host::copy_options_raw(wi.field_ptr(wininfo::OPTIONS), options);
            live_win.write(win::FOLD_MANUAL, wi.read(wininfo::MANUAL));
            live_win.write(win::FOLDINVALID, true);
            super::host::clone_folds(wi, wininfo::FOLDS, &mut live_win, win::FOLDS);
        } else {
            super::host::copy_options_raw(live_win.field_ptr(win::ALL_OPTIONS), options);
        }
        if let Some(wi) = info {
            live_win.write(win::CHANGELIST_INDEX, wi.read(wininfo::CHANGE));
        }
        if live_win.read(win::CONFIG_STYLE) == super::MINIMAL_STYLE {
            crate::value::window::eval_retired::reovim_buffer_didset_options(
                live_win.as_ptr(),
                false,
            );
            win_set_minimal_style_live(&mut live_win);
        }
        if *super::FOLDLEVEL_START >= 0 {
            live_win.write(win::FOLDLEVEL, *super::FOLDLEVEL_START);
        }
        crate::value::window::eval_retired::reovim_buffer_didset_options(live_win.as_ptr(), false);
    }
}
export!(live_buf reovim_get_winopts,get_winopts,()->());
fn bt_nofilename_live(live_buf: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    let bt = live_buf.read_cstr_bytes(reovim_base::typed_refs::buf::BUFTYPE);
    let has_terminal = !live_buf
        .read(reovim_base::typed_refs::buf::TERMINAL)
        .is_null();
    buftype_has_no_filename(bt, has_terminal)
}

fn bt_dontwrite_live(live_buf: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    let bt = live_buf.read_cstr_bytes(reovim_base::typed_refs::buf::BUFTYPE);
    let has_terminal = !live_buf
        .read(reovim_base::typed_refs::buf::TERMINAL)
        .is_null();
    buftype_is_dontwrite(bt, has_terminal)
}

fn bt_nofilename_opt(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    live_buf.is_some_and(bt_nofilename_live)
}
export!(live_buf reovim_bt_nofilename, bt_nofilename_opt, () -> bool);
pub use reovim_bt_nofilename as bt_nofilename;
fn bt_dontwrite(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    live_buf.is_some_and(bt_dontwrite_live)
}
export!(live_buf reovim_bt_dontwrite,bt_dontwrite,()->bool);
fn bt_dontwrite_msg_live(live_buf: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    if bt_dontwrite_live(live_buf) {
        super::host::buffer_write_error();
        true
    } else {
        false
    }
}
fn bt_dontwrite_msg(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    live_buf.is_some_and(bt_dontwrite_msg_live)
}
export!(live_buf reovim_bt_dontwrite_msg,bt_dontwrite_msg,()->bool);
fn buf_spname(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> *mut u8 {
    use reovim_base::typed_refs::buf;
    let Some(live_buf) = live_buf else {
        return ptr::null_mut();
    };
    let bt_first = live_buf
        .read_cstr_bytes(buf::BUFTYPE)
        .first()
        .copied()
        .unwrap_or(0);
    // SAFETY: `live_buf` is a live `buf_T` on the editor main thread.
    unsafe {
        if bt_first == b'q' {
            return super::host::buffer_label(i32::from(
                live_buf.number()
                    != crate::upcalls_features::reovim_upcall_feat_qf_stack_get_bufnr(),
            ));
        }
        let name = live_buf.read(buf::FNAME);
        if bt_nofilename_live(live_buf) {
            if !name.is_null() {
                return name;
            }
            return super::host::buffer_label(special_buffer_label_id(
                live_buf.as_ptr() == *super::host::cmdwin_buffer(),
                bt_first,
            ));
        }
        if name.is_null() {
            buf_get_fname_live(live_buf)
        } else {
            ptr::null_mut()
        }
    }
}
export!(live_buf reovim_buf_spname,buf_spname,()->*mut u8);
fn set_buflisted(on: i32) {
    use reovim_base::typed_refs::buf;
    let Some(mut live_buf) = super::host::curbuf_live_mut() else {
        return;
    };
    if on == live_buf.read(buf::LISTED) {
        return;
    }
    live_buf.write(buf::LISTED, on);
    super::host::autocmd(if on != 0 {
        super::EVENT_BUFADD
    } else {
        super::EVENT_BUFDELETE
    });
}
pub fn reovim_set_buflisted(on: i32) {
    set_buflisted(on);
}
fn value_change(text: Option<&CStr>, last: Option<&mut *mut u8>) -> bool {
    let Some(last) = last else {
        return false;
    };
    let old = *last;
    // SAFETY: `old` is null or an `xstrdup`-allocated NUL-terminated string on the main thread.
    unsafe {
        let differs = match text {
            None => !old.is_null(),
            Some(t) => old.is_null() || t.to_bytes() != CStr::from_ptr(old.cast()).to_bytes(),
        };
        if differs {
            crate::allocation::xfree(old.cast());
            match text {
                None => {
                    *last = ptr::null_mut();
                    super::host::reset_title();
                }
                Some(t) => {
                    *last = crate::allocation::reovim_xstrdup(t.as_ptr().cast());
                    return true;
                }
            }
        }
        false
    }
}
export!(cstr_opt_out_ptr reovim_value_change, value_change);
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct BufferFileId {
    inode: u64,
    device: u64,
}
fn buf_set_file_id(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>) {
    use reovim_base::typed_refs::buf;
    let Some(mut live_buf) = live_buf else {
        return;
    };
    let name = live_buf.read(buf::FNAME);
    let mut id = BufferFileId::default();
    // SAFETY: `name` is null or a NUL-terminated path owned by `live_buf`, and `b_file_id` is a `BufferFileId` field.
    unsafe {
        let valid =
            !name.is_null() && super::host::file_id(name, (&mut id as *mut BufferFileId).cast());
        live_buf.write(buf::FILE_ID_VALID, valid);
        if valid {
            *live_buf.field_ptr(buf::FILE_ID).cast::<BufferFileId>() = id;
        }
    }
}
export!(live_buf_mut reovim_buf_set_file_id,buf_set_file_id,()->());
fn buf_same_file_id_live(valid: bool, buf_id: BufferFileId, id: &BufferFileId) -> bool {
    valid && buf_id == *id
}
fn otherfile_buf(
    b: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    filename: Option<&CStr>,
    id: Option<&BufferFileId>,
    mut valid: bool,
) -> bool {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    let (Some(b), Some(fname)) = (b, filename) else {
        return true;
    };
    if fname.to_bytes().is_empty() {
        return true;
    }
    let full = b.read(buf::FULL_NAME);
    if full.is_null() {
        return true;
    }
    let filename_ptr = fname.as_ptr().cast_mut().cast();
    // SAFETY: `b` is a live `buf_T`, `fname` is NUL-terminated, and `full` is a live buffer path.
    unsafe {
        if super::host::compare_filename(filename_ptr, full) == 0 {
            return false;
        }
        let mut local = BufferFileId::default();
        let target_id = match id {
            Some(existing) => existing,
            None => {
                valid =
                    super::host::file_id(filename_ptr, (&mut local as *mut BufferFileId).cast());
                &local
            }
        };
        if !valid {
            return true;
        }
        let read_buf_id = |buf_ref: LiveBuffer<'_>| -> BufferFileId {
            *buf_ref.field_ptr(buf::FILE_ID).cast::<BufferFileId>()
        };
        if buf_same_file_id_live(b.read(buf::FILE_ID_VALID), read_buf_id(b), target_id) {
            buf_set_file_id(reovim_base::typed_refs::LiveBufferMut::from_raw(b.as_ptr()));
            if buf_same_file_id_live(b.read(buf::FILE_ID_VALID), read_buf_id(b), target_id) {
                return false;
            }
        }
        true
    }
}
export!(otherfile_buf reovim_otherfile_buf, otherfile_buf);
fn buflist_findname_file_id(
    filename: Option<&CStr>,
    id: Option<&BufferFileId>,
    valid: bool,
) -> *mut c_void {
    let mut cur = super::host::lastbuf_live();
    while let Some(buf) = cur {
        if buf.read(reovim_base::typed_refs::buf::FLAGS) & crate::value::window::DUMMY_BUFFER_FLAG
            == 0
            && !otherfile_buf(Some(buf), filename, id, valid)
        {
            return buf.as_ptr();
        }
        cur = buf.prev();
    }
    ptr::null_mut()
}
export!(findname_file_id reovim_buflist_findname_file_id, buflist_findname_file_id);
fn buflist_findname(filename: Option<&CStr>) -> *mut c_void {
    let raw = filename.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `raw` is null or a valid NUL-terminated path C string on the editor main thread.
    let (id, valid) = unsafe {
        let mut id = BufferFileId::default();
        let valid = super::host::file_id(raw, (&mut id as *mut BufferFileId).cast());
        (id, valid)
    };
    buflist_findname_file_id(filename, Some(&id), valid)
}
export!(cstr_opt reovim_buflist_findname, buflist_findname, () -> *mut c_void);
pub(super) fn buflist_findname_exp(filename: Option<&CStr>) -> *mut c_void {
    let Some(name) = filename else {
        return ptr::null_mut();
    };
    let full = super::host::full_name(name);
    if full.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `full` is a newly allocated NUL-terminated path returned by `full_name`.
    unsafe {
        let buffer = buflist_findname(Some(CStr::from_ptr(full.cast())));
        crate::allocation::xfree(full.cast());
        buffer
    }
}
export!(cstr_opt reovim_buflist_findname_exp, buflist_findname_exp, () -> *mut c_void);

fn buflist_slash_adjust() {
    let mut cur = super::host::firstbuf_live();
    while let Some(buf) = cur {
        for name in [
            buf.read(reovim_base::typed_refs::buf::FULL_NAME),
            buf.read(reovim_base::typed_refs::buf::SFNAME),
        ] {
            if !name.is_null() {
                // SAFETY: `name` is a live NUL-terminated buffer filename owned by `buf`.
                let slice = unsafe {
                    let len = CStr::from_ptr(name.cast()).to_bytes_with_nul().len();
                    core::slice::from_raw_parts_mut(name, len)
                };
                super::host::slash_adjust(slice);
            }
        }
        cur = buf.next();
    }
}
export!(safe reovim_buflist_slash_adjust,buflist_slash_adjust,()->());
fn can_unload_buffer(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    let Some(live_buf) = live_buf else {
        return true;
    };
    let target_buf = Some(live_buf.raw());
    let mut can_unload = live_buf.read(reovim_base::typed_refs::buf::LOCKED) == 0;
    if can_unload
        && reovim_base::editor_globals::updating_screen()
        // SAFETY: Iterates live windows in `curtab` on the editor main thread.
        && unsafe {
            super::host::windows_iter()
                .any(|w| w.as_live().buffer().map(|b| b.raw()) == target_buf)
        }
    {
        can_unload = false;
    }
    if can_unload && live_buf.read(reovim_base::typed_refs::buf::SAVING) {
        can_unload = false;
    }
    if !can_unload {
        let fname = live_buf.read_cstr_bytes(reovim_base::typed_refs::buf::FNAME);
        let name_bytes = if !live_buf.read(reovim_base::typed_refs::buf::FNAME).is_null() {
            fname
        } else {
            live_buf.read_cstr_bytes(reovim_base::typed_refs::buf::FULL_NAME)
        };
        let name_str = if live_buf.read(reovim_base::typed_refs::buf::FNAME).is_null()
            && live_buf
                .read(reovim_base::typed_refs::buf::FULL_NAME)
                .is_null()
        {
            "[No Name]"
        } else {
            core::str::from_utf8(name_bytes).unwrap_or("")
        };
        super::host::buffer_in_use_error(name_str);
    }
    can_unload
}
export!(live_buf reovim_can_unload_buffer,can_unload_buffer,()->bool);
fn buf_close_terminal(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>) {
    let Some(mut live_buf) = live_buf else {
        return;
    };
    debug_assert!(
        !live_buf
            .read(reovim_base::typed_refs::buf::TERMINAL)
            .is_null()
    );
    let locked = live_buf.read(reovim_base::typed_refs::buf::LOCKED);
    live_buf.write(reovim_base::typed_refs::buf::LOCKED, locked + 1);
    eval_retired::reovim_buffer_terminal_close(&mut live_buf);
    let locked = live_buf.read(reovim_base::typed_refs::buf::LOCKED);
    live_buf.write(reovim_base::typed_refs::buf::LOCKED, locked - 1);
}
export!(live_buf_mut reovim_buf_close_terminal,buf_close_terminal,()->());
fn buf_clear_file(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>) {
    use reovim_base::typed_refs::buf;
    let Some(mut live_buf) = live_buf else {
        return;
    };
    live_buf.write(buf::LINES, 1);
    super::host::unchanged_buffer(live_buf.as_ref());
    live_buf.write(buf::EOF, 0);
    live_buf.write(buf::START_EOF, 0);
    live_buf.write(buf::BOM, 0);
    live_buf.write(buf::START_BOM, 0);
    live_buf.write(buf::EOL, 1);
    live_buf.write(buf::START_EOL, 1);
    live_buf.write(buf::MEMFILE, ptr::null_mut());
    live_buf.write(buf::MLFLAGS, crate::value::window::EMPTY_ML_FLAG);
}
export!(live_buf_mut reovim_buf_clear_file,buf_clear_file,()->());
fn buf_clear() {
    use reovim_base::typed_refs::buf;
    // SAFETY: Clears the live current buffer on the editor main thread.
    unsafe {
        let Some(cur_buf) = super::host::curbuf_live() else {
            return;
        };
        let count = cur_buf.line_count();
        super::host::free_extmarks(cur_buf.as_ptr());
        while super::host::curbuf_live()
            .is_some_and(|b| b.read(buf::MLFLAGS) & crate::value::window::EMPTY_ML_FLAG == 0)
        {
            super::host::delete_first_line();
        }
        super::host::deleted_lines(count);
    }
}
export!(safe reovim_buf_clear,buf_clear,()->());
/// Pure Safe Rust decision whether `read_buffer_into` appends a trailing `\n` for `line`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn should_append_line_newline(
    line: i32,
    end: i32,
    is_binary: bool,
    fixeol: bool,
    noeol_line: i32,
    line_count: i32,
    eol: bool,
) -> bool {
    line != end || (!is_binary && fixeol) || (line != noeol_line && (line != line_count || eol))
}

/// Pure Safe Rust buffer-line encoding: maps internal `\n` (representing NUL) back to `0` and
/// optionally appends a trailing `\n`.
#[inline]
fn encode_buffer_line_bytes(input: &[u8], output: &mut [u8], append_nl: bool) {
    for (destination, &byte) in output[..input.len()].iter_mut().zip(input) {
        *destination = if byte == b'\n' { 0 } else { byte };
    }
    if append_nl {
        output[input.len()] = b'\n';
    }
}

fn trigger_undo_ftplugin(
    live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>,
    live_win: Option<reovim_base::typed_refs::LiveWindowMut<'_>>,
) {
    use reovim_base::typed_refs::{buf, win};
    let (Some(mut b), Some(mut w)) = (live_buf, live_win) else {
        return;
    };
    let was_locked = w.read(win::LOCKED);
    retired::reovim_window_split_lock().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    retired::reovim_window_close_lock().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    b.write(buf::LOCKED, b.read(buf::LOCKED) + 1);
    w.write(win::LOCKED, true);
    // SAFETY: Executes `b:undo_ftplugin` Ex command on the editor main thread while buffer/window are locked.
    unsafe {
        super::host::command(
            c"if exists('b:undo_ftplugin') | exe b:undo_ftplugin | endif"
                .as_ptr()
                .cast(),
        );
    }
    b.write(buf::LOCKED, b.read(buf::LOCKED) - 1);
    w.write(win::LOCKED, was_locked);
    retired::reovim_window_split_lock().fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
    retired::reovim_window_close_lock().fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
}
export!(live_buf_mut_win reovim_trigger_undo_ftplugin, trigger_undo_ftplugin, () -> ());
fn buf_ensure_loaded(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    let Some(live_buf) = live_buf else {
        return false;
    };
    if live_buf.is_loaded() {
        return true;
    }
    let mut context = [0usize; 16];
    let context = context.as_mut_ptr().cast();
    // SAFETY: `live_buf` is a live `buf_T` and `context` is an aligned `aco_save_T` buffer on the main thread.
    unsafe {
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(context, live_buf.as_ptr());
        let status = open_buffer(false, None, 0);
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(context);
        status != 0
    }
}
export!(live_buf reovim_buf_ensure_loaded,buf_ensure_loaded,()->bool);
fn do_autochdir() {
    use reovim_base::typed_refs::buf;
    // SAFETY: Main-thread autochdir check against `curbuf->b_ffname`.
    unsafe {
        if *super::AUTO_CHDIR_OPTION != 0
            && *super::STARTING == 0
            && let Some(cur_buf) = super::host::curbuf_live()
        {
            let name = cur_buf.read(buf::FULL_NAME);
            if !name.is_null()
                && eval_retired::reovim_buffer_chdir_file(CStr::from_ptr(name.cast())) == 1
            {
                *super::LAST_CHDIR_REASON = c"autochdir".as_ptr().cast_mut().cast();
                eval_retired::reovim_window_shorten_names();
            }
        }
    }
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_do_autochdir() {
    do_autochdir();
}
fn buf_name_changed(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) {
    let Some(live_buf) = live_buf else {
        return;
    };
    // SAFETY: `live_buf` is a live `buf_T` on the editor main thread.
    unsafe {
        if live_buf.is_loaded() {
            super::host::memline_setname(live_buf.as_ptr());
        }
        if let Some(cw) = super::host::curwin_live()
            && cw.buffer() == Some(live_buf)
        {
            eval_retired::reovim_buffer_check_arg_index(cw.as_ptr());
        }
        maketitle();
        super::host::status_redraw_all();
        super::host::check_mark_names(live_buf.as_ptr());
    }
    super::host::memline_timestamp(live_buf);
}
export!(live_buf reovim_buf_name_changed,buf_name_changed,()->());
fn fname_expand(
    _buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    full: Option<&mut *mut u8>,
    short: Option<&mut *mut u8>,
) {
    let (Some(full), Some(short)) = (full, short) else {
        return;
    };
    if (*full).is_null() {
        return;
    }
    if (*short).is_null() {
        *short = *full;
    }
    // SAFETY: `*full` is a live NUL-terminated filename string on the editor main thread.
    unsafe {
        *full = eval_retired::fix_fname(*full);
        #[cfg(target_os = "windows")]
        if _buffer.is_some_and(|b| b.read(reovim_base::typed_refs::buf::BINARY) == 0) {
            let resolved =
                eval_retired::reovim_buffer_resolve_shortcut(CStr::from_ptr((*full).cast()));
            if !resolved.is_null() {
                crate::allocation::xfree((*full).cast());
                *full = resolved;
                *short = resolved;
            }
        }
    }
}
export!(live_buf_ptr_pair reovim_fname_expand, fname_expand);
fn buf_set_name(number: i32, name: Option<&CStr>) {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    let name_ptr = name.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `name_ptr` is null or a valid NUL-terminated path C string on the editor main thread.
    unsafe {
        let Some(mut b) = LiveBufferMut::from_raw(buflist_findnr(number)) else {
            return;
        };
        let short = b.read(buf::SFNAME);
        let full = b.read(buf::FULL_NAME);
        if short != full {
            crate::allocation::xfree(short.cast());
        }
        crate::allocation::xfree(full.cast());
        let copy = crate::allocation::reovim_xstrdup(name_ptr);
        b.write(buf::FULL_NAME, copy);
        b.write(buf::SFNAME, ptr::null_mut());
        fname_expand(
            Some(b.as_ref()),
            Some(&mut *b.field_ptr(buf::FULL_NAME)),
            Some(&mut *b.field_ptr(buf::SFNAME)),
        );
        let updated_short = b.read(buf::SFNAME);
        b.write(buf::FNAME, updated_short);
    }
}
export!(i32_cstr_opt reovim_buf_set_name, buf_set_name, () -> ());
fn buf_open_scratch(number: i32, name: Option<&CStr>) -> i32 {
    use reovim_base::typed_refs::win;
    if super::host::edit_scratch(number) == 0 {
        return 0;
    }
    if let Some(name) = name {
        super::host::autocmd(super::EVENT_FILEPRE);
        setfname(super::host::curbuf_live_mut(), Some(name), None, true);
        super::host::autocmd(super::EVENT_FILEPOST);
    }
    super::host::scratch_options();
    if let Some(mut cw) = super::host::curwin_live_mut() {
        cw.write(win::SCROLLBIND, 0);
        cw.write(win::CURSORBIND, 0);
    }
    1
}
export!(i32_cstr_opt reovim_buf_open_scratch, buf_open_scratch, () -> i32);
fn buf_set_changedtick(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>, tick: i64) {
    use reovim_base::typed_refs::buf;
    let Some(mut b) = live_buf else {
        return;
    };
    // SAFETY: `b` is a live writable `buf_T` with initialized `b_vars` and `changedtick_di` on the main thread.
    unsafe {
        let value = b.field_ptr(buf::TICK_VALUE).cast::<Value>();
        let mut old = *value;
        (*value).data.number = tick;
        let dictionary = b.read(buf::VARS).cast::<Dict>();
        let queue = ptr::addr_of_mut!((*dictionary).watchers);
        if (*queue).next != queue {
            b.write(buf::LOCKED, b.read(buf::LOCKED) + 1);
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_notify(
                dictionary,
                b.field_ptr(buf::TICK_KEY),
                value,
                &mut old,
            );
            b.write(buf::LOCKED, b.read(buf::LOCKED) - 1);
        }
    }
}
export!(live_buf_mut reovim_buf_set_changedtick,buf_set_changedtick,(tick:i64)->());
fn read_buffer_into(
    live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    start: i32,
    end: i32,
    builder: Option<&mut eval_retired::StringBuilder>,
) {
    use reovim_base::typed_refs::buf;
    let (Some(b), Some(builder)) = (live_buf, builder) else {
        return;
    };
    if b.read(buf::MLFLAGS) & crate::value::window::EMPTY_ML_FLAG != 0 {
        return;
    }
    let is_binary = b.read(buf::BINARY) != 0;
    let fixeol = b.read(buf::FIXEOL) != 0;
    let noeol_line = b.read(buf::NOEOL_LINE);
    let line_count = b.line_count();
    let eol = b.read(buf::EOL) != 0;
    let mut line = start;
    // SAFETY: `b` is a live `buf_T` whose memline lines are readable on the editor main thread.
    unsafe {
        loop {
            let text = eval_retired::reovim_buffer_get_line(b.as_ptr(), line);
            let len = eval_retired::reovim_buffer_get_line_len(b.as_ptr(), line) as usize;
            let append_nl = should_append_line_newline(
                line, end, is_binary, fixeol, noeol_line, line_count, eol,
            );
            if len > 0 || append_nl {
                // Native allocation affects only the builder; the memline stays borrowed.
                let output = eval_retired::reovim_buffer_builder_extend(
                    builder,
                    len + usize::from(append_nl),
                );
                let input = core::slice::from_raw_parts(text, len);
                encode_buffer_line_bytes(input, output, append_nl);
            }
            line = line.wrapping_add(1);
            if line > end {
                break;
            }
        }
    }
}
export!(read_buffer_into reovim_read_buffer_into, read_buffer_into);

fn clear_buffer_string(
    live_buf: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    offset: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::BufferTag, *mut u8>,
) {
    let prev = live_buf.read(offset);
    // SAFETY: `prev` is an owned option string slot on a live `buf_T` on the main thread.
    unsafe {
        super::host::free_string_option(prev);
        live_buf.write(offset, super::host::empty_option());
    }
}
fn free_buf_options(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>, free_file: bool) {
    use reovim_base::typed_refs::{BufferTag, FieldOffset};
    const FILE_STR_OPTS: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_P_FENC),
        FieldOffset::new(super::CLEANUP_B_P_FF),
        FieldOffset::new(super::CLEANUP_B_P_BH),
        FieldOffset::new(crate::value::window::CLEANUP_B_P_BT),
    ];
    const BUF_STR_OPTS_HEAD: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_P_DEF),
        FieldOffset::new(super::CLEANUP_B_P_INC),
        FieldOffset::new(super::CLEANUP_B_P_INEX),
        FieldOffset::new(super::CLEANUP_B_P_INDE),
        FieldOffset::new(super::CLEANUP_B_P_INDK),
        FieldOffset::new(super::CLEANUP_B_P_FP),
        FieldOffset::new(super::CLEANUP_B_P_FEX),
        FieldOffset::new(super::CLEANUP_B_P_KP),
        FieldOffset::new(super::CLEANUP_B_P_MPS),
        FieldOffset::new(super::CLEANUP_B_P_FO),
        FieldOffset::new(super::CLEANUP_B_P_FLP),
        FieldOffset::new(super::CLEANUP_B_P_ISK),
        FieldOffset::new(super::CLEANUP_B_P_VSTS),
    ];
    const BUF_STR_OPTS_SYN: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_P_COM),
        FieldOffset::new(super::CLEANUP_B_P_CMS),
        FieldOffset::new(super::CLEANUP_B_P_NF),
        FieldOffset::new(super::CLEANUP_B_P_SYN),
        FieldOffset::new(super::CLEANUP_B_S_B_SYN_ISK),
        FieldOffset::new(super::CLEANUP_B_S_B_P_SPC),
        FieldOffset::new(super::CLEANUP_B_S_B_P_SPF),
    ];
    const BUF_STR_OPTS_MID: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_S_B_P_SPL),
        FieldOffset::new(super::CLEANUP_B_S_B_P_SPO),
        FieldOffset::new(crate::value::window::CLEANUP_B_P_SUA),
        FieldOffset::new(super::CLEANUP_B_P_FT),
        FieldOffset::new(super::CLEANUP_B_P_CINK),
        FieldOffset::new(super::CLEANUP_B_P_CINO),
        FieldOffset::new(super::CLEANUP_B_P_LOP),
        FieldOffset::new(super::CLEANUP_B_P_CINSD),
        FieldOffset::new(super::CLEANUP_B_P_CINW),
        FieldOffset::new(super::CLEANUP_B_P_COT),
        FieldOffset::new(super::CLEANUP_B_P_CPT),
    ];
    const BUF_STR_OPTS_GREP: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_P_GEFM),
        FieldOffset::new(super::CLEANUP_B_P_GP),
        FieldOffset::new(super::CLEANUP_B_P_MP),
        FieldOffset::new(super::CLEANUP_B_P_EFM),
        FieldOffset::new(super::CLEANUP_B_P_EP),
        FieldOffset::new(super::CLEANUP_B_P_PATH),
        FieldOffset::new(super::CLEANUP_B_P_TAGS),
        FieldOffset::new(super::CLEANUP_B_P_TC),
    ];
    const BUF_STR_OPTS_TAIL: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_P_DICT),
        FieldOffset::new(super::CLEANUP_B_P_DIA),
        FieldOffset::new(super::CLEANUP_B_P_TSR),
        FieldOffset::new(super::CLEANUP_B_P_QE),
    ];
    const BUF_STR_OPTS_END: &[FieldOffset<BufferTag, *mut u8>] = &[
        FieldOffset::new(super::CLEANUP_B_P_LW),
        FieldOffset::new(super::CLEANUP_B_P_BKC),
        FieldOffset::new(super::CLEANUP_B_P_MENC),
    ];
    const B_P_VSTS_NOPASTE: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(super::CLEANUP_B_P_VSTS_NOPASTE);
    const B_P_VSTS_ARRAY: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(super::CLEANUP_B_P_VSTS_ARRAY);
    const B_P_VTS: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(super::CLEANUP_B_P_VTS);
    const B_P_VTS_ARRAY: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(super::CLEANUP_B_P_VTS_ARRAY);
    const B_P_KEYMAP: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(super::CLEANUP_B_P_KEYMAP);
    const B_KMAP_GA: FieldOffset<BufferTag, c_void> = FieldOffset::new(super::CLEANUP_B_KMAP_GA);
    const B_S_CAP_PROG: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(super::CLEANUP_B_S_B_CAP_PROG);
    const B_P_CPT_CB: FieldOffset<BufferTag, c_void> = FieldOffset::new(super::CLEANUP_B_P_CPT_CB);
    const B_P_CPT_COUNT: FieldOffset<BufferTag, i32> =
        FieldOffset::new(super::CLEANUP_B_P_CPT_COUNT);
    const B_P_AC: FieldOffset<BufferTag, i32> = FieldOffset::new(super::CLEANUP_B_P_AC);
    const B_P_AR: FieldOffset<BufferTag, i32> =
        FieldOffset::new(crate::value::window::CLEANUP_B_P_AR);
    const B_P_FS: FieldOffset<BufferTag, i32> = FieldOffset::new(super::CLEANUP_B_P_FS);
    const B_P_UL: FieldOffset<BufferTag, i64> = FieldOffset::new(super::CLEANUP_B_P_UL);
    type CallbackOptionPair = (
        FieldOffset<BufferTag, *mut u8>,
        FieldOffset<BufferTag, c_void>,
    );
    const CALLBACK_PAIRS: &[CallbackOptionPair] = &[
        (
            FieldOffset::new(super::CLEANUP_B_P_CFU),
            FieldOffset::new(super::CLEANUP_B_CFU_CB),
        ),
        (
            FieldOffset::new(super::CLEANUP_B_P_OFU),
            FieldOffset::new(super::CLEANUP_B_OFU_CB),
        ),
        (
            FieldOffset::new(super::CLEANUP_B_P_TSRFU),
            FieldOffset::new(super::CLEANUP_B_TSRFU_CB),
        ),
    ];
    const TAG_FIND_CALLBACK_PAIRS: &[CallbackOptionPair] = &[
        (
            FieldOffset::new(super::CLEANUP_B_P_TFU),
            FieldOffset::new(super::CLEANUP_B_TFU_CB),
        ),
        (
            FieldOffset::new(super::CLEANUP_B_P_FFU),
            FieldOffset::new(super::CLEANUP_B_FFU_CB),
        ),
    ];
    let Some(mut live_buf) = live_buf else {
        return;
    };
    // SAFETY: `live_buf` is a live writable `buf_T` on the editor main thread.
    unsafe {
        if free_file {
            for &opt in FILE_STR_OPTS {
                clear_buffer_string(&mut live_buf, opt);
            }
        }
        for &opt in BUF_STR_OPTS_HEAD {
            clear_buffer_string(&mut live_buf, opt);
        }
        for ptr_field in [B_P_VSTS_NOPASTE, B_P_VSTS_ARRAY] {
            crate::allocation::xfree(live_buf.read(ptr_field));
            live_buf.write(ptr_field, ptr::null_mut());
        }
        clear_buffer_string(&mut live_buf, B_P_VTS);
        crate::allocation::xfree(live_buf.read(B_P_VTS_ARRAY));
        live_buf.write(B_P_VTS_ARRAY, ptr::null_mut());
        clear_buffer_string(&mut live_buf, B_P_KEYMAP);
        super::host::clear_keymap(&mut live_buf, B_KMAP_GA);
        crate::garray::reovim_ga_clear(live_buf.field_ptr(B_KMAP_GA).cast());
        for &opt in BUF_STR_OPTS_SYN {
            clear_buffer_string(&mut live_buf, opt);
        }
        super::host::free_regex(&mut live_buf, B_S_CAP_PROG);
        for &opt in BUF_STR_OPTS_MID {
            clear_buffer_string(&mut live_buf, opt);
        }
        for &(str_opt, cb_opt) in CALLBACK_PAIRS {
            clear_buffer_string(&mut live_buf, str_opt);
            super::host::free_callback(&mut live_buf, cb_opt);
        }
        super::host::clear_complete_callbacks(
            live_buf.field_ptr(B_P_CPT_CB),
            live_buf.read(B_P_CPT_COUNT),
        );
        live_buf.write(B_P_CPT_COUNT, 0);
        for &opt in BUF_STR_OPTS_GREP {
            clear_buffer_string(&mut live_buf, opt);
        }
        for &(str_opt, cb_opt) in TAG_FIND_CALLBACK_PAIRS {
            clear_buffer_string(&mut live_buf, str_opt);
            super::host::free_callback(&mut live_buf, cb_opt);
        }
        for &opt in BUF_STR_OPTS_TAIL {
            clear_buffer_string(&mut live_buf, opt);
        }
        live_buf.write(B_P_AC, -1);
        live_buf.write(B_P_AR, -1);
        live_buf.write(B_P_FS, -1);
        live_buf.write(B_P_UL, super::NO_LOCAL_UNDO);
        for &opt in BUF_STR_OPTS_END {
            clear_buffer_string(&mut live_buf, opt);
        }
    }
}
export!(live_buf_mut reovim_free_buf_options,free_buf_options,(free_file:bool)->());
fn free_buffer_stuff(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>, flags: i32) {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    let Some(mut b) = live_buf else {
        return;
    };
    // SAFETY: `b` is a live writable `buf_T` being torn down on the editor main thread.
    unsafe {
        if flags & 1 != 0 {
            clear_wininfo(LiveBufferMut::from_raw(b.as_ptr()));
            free_buf_options(LiveBufferMut::from_raw(b.as_ptr()), true);
            crate::garray::reovim_ga_clear(b.field_ptr(buf::LANGUAGES).cast());
        }
        let dictionary = b.read(buf::VARS).cast::<Dict>();
        let table = ptr::addr_of_mut!((*dictionary).table);
        let tick = crate::hashtab::reovim_hash_find(
            (*table).array,
            (*table).mask,
            c"changedtick".as_ptr().cast(),
            crate::value::host::removed(),
        );
        debug_assert!(!tick.is_null());
        crate::foundations::hashtab_retired::entry_hash_remove(table, tick);
        super::host::vars_clear(table);
        crate::hashtab::reovim_hash_init(table);
        if flags & 2 != 0 {
            super::host::init_changedtick(b.as_ptr());
        }
        super::host::clear_user_commands(b.field_ptr(buf::USER_COMMANDS).cast());
        super::host::free_extmarks(b.as_ptr());
        super::host::clear_buffer_mappings(b.as_ref(), false);
        super::host::clear_buffer_mappings(b.as_ref(), true);
        let encoding = b.read(buf::START_ENCODING);
        crate::allocation::xfree(encoding.cast());
        b.write(buf::START_ENCODING, ptr::null_mut());
        super::host::free_buffer_callbacks(b.as_ptr());
    }
}
export!(live_buf_mut reovim_free_buffer_stuff,free_buffer_stuff,(flags:i32)->());
fn wipe_buffer(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>, autocommands: bool) {
    let Some(live_buf) = live_buf else {
        return;
    };
    if !autocommands {
        crate::value::window::eval_retired::reovim_window_block(true);
    }
    close_buffer(None, Some(live_buf), super::WIPE_ACTION, false, true);
    if !autocommands {
        crate::value::window::eval_retired::reovim_window_block(false);
    }
}
export!(live_buf_mut reovim_wipe_buffer,wipe_buffer,(autocommands:bool)->());
fn no_write_message_buf(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) {
    let Some(b) = live_buf else {
        return;
    };
    let running = b.terminal_channel().is_some_and(|ch| {
        // SAFETY: `ch` is a live terminal channel ID belonging to `b` on the main thread.
        unsafe { super::host::job_running(ch) }
    });
    super::host::modified_buffer_error(running, Some(b.number()));
}
export!(live_buf reovim_no_write_message_buf,no_write_message_buf,()->());
fn read_buffer(
    stdin: bool,
    args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    flags: i32,
) -> i32 {
    use reovim_base::typed_refs::{buf, win};
    let Some(cur_buf) = super::host::curbuf_live() else {
        return 0;
    };
    // SAFETY: Main-thread read into `curbuf` via `reovim_buffer_read_file`.
    unsafe {
        let silent = super::host::fileinfo_silent();
        let mut count = cur_buf.line_count();
        let full_ptr = if stdin {
            ptr::null_mut()
        } else {
            cur_buf.read(buf::FULL_NAME)
        };
        let fname_ptr = if stdin {
            ptr::null_mut()
        } else {
            cur_buf.read(buf::FNAME)
        };
        let mut status = eval_retired::reovim_buffer_read_file(
            (!full_ptr.is_null()).then(|| CStr::from_ptr(full_ptr.cast())),
            (!fname_ptr.is_null()).then(|| CStr::from_ptr(fname_ptr.cast())),
            count,
            args,
            flags,
            silent,
        );
        if status == 1 {
            loop {
                count -= 1;
                if count < 0 {
                    break;
                }
                super::host::delete_buffer_line(1);
            }
        } else {
            while super::host::curbuf_live().is_some_and(|b| b.line_count() > count) {
                super::host::delete_buffer_line(count);
            }
        }
        if let Some(mut cw) = super::host::curwin_live_mut() {
            let mut cursor = cw.read(win::CURSOR);
            cursor.line = 1;
            cursor.col = 0;
            cw.write(win::CURSOR, cursor);
        }
        if stdin {
            let cur_ptr = *super::host::current_buf();
            if !reovim_base::editor_globals::readonlymode() && !super::host::buffer_empty(cur_ptr) {
                super::host::mark_buffer_changed(cur_ptr);
            } else if status != 0 {
                super::host::unchanged_buffer_full(cur_ptr, false, true);
            }
            super::host::stdin_post(&mut status);
        }
        status
    }
}
export!(bool_live_exarg reovim_read_buffer, read_buffer);
static MODELINE_ENTERED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
fn do_modelines(flags: i32) {
    use reovim_base::typed_refs::buf;
    // SAFETY: Main-thread modeline scan over `curbuf` lines.
    unsafe {
        let mut limit = *super::MODELINE_LINES as i32;
        if super::host::curbuf_live().is_none_or(|b| b.read(buf::MODELINE) == 0) || limit == 0 {
            return;
        }
        if MODELINE_ENTERED.swap(true, core::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut line = 1;
        while super::host::curbuf_live()
            .is_some_and(|b| b.read(buf::MODELINE) != 0 && line <= b.line_count())
            && line <= limit
        {
            if chk_modeline(line, flags) == 0 {
                limit = 0;
            }
            line += 1;
        }
        line =
            super::host::curbuf_live().map_or(0, reovim_base::typed_refs::LiveBuffer::line_count);
        while super::host::curbuf_live()
            .is_some_and(|b| b.read(buf::MODELINE) != 0 && line > b.line_count() - limit)
            && line > 0
            && line > limit
        {
            if chk_modeline(line, flags) == 0 {
                limit = 0;
            }
            line -= 1;
        }
        MODELINE_ENTERED.store(false, core::sync::atomic::Ordering::Relaxed);
    }
}
export!(safe reovim_do_modelines,do_modelines,(flags:i32)->());
/// Pure Safe Rust modeline marker scanner: returns the byte index immediately after the marker's `:`.
fn find_modeline_start(text: &[u8], vim_version: i64) -> Option<usize> {
    let mut previous = None;
    for (index, &byte) in text.iter().enumerate() {
        if previous.is_none_or(|value| matches!(value, 9..=13 | b' ')) {
            let tail = &text[index..];
            if (previous.is_some() && tail.starts_with(b"ex:")) || tail.starts_with(b"vi:") {
                return Some(index + 3);
            }
            if tail.starts_with(b"vim") || tail.starts_with(b"Vim") {
                let relation = tail.get(3).copied().unwrap_or(0);
                let num_start = index
                    + if matches!(relation, b'<' | b'=' | b'>') {
                        4
                    } else {
                        3
                    };
                let (version, consumed, ok) =
                    reovim_base::text::try_getdigits_bytes(&text[num_start..]);
                if !ok {
                    previous = Some(byte);
                    continue;
                }
                let colon_idx = num_start + consumed;
                let colon = text.get(colon_idx) == Some(&b':');
                let uppercase_set = if byte == b'V' && colon {
                    let after = &text[colon_idx + 1..];
                    let trimmed = after
                        .iter()
                        .position(|&b| !matches!(b, b' ' | b'\t'))
                        .map_or(&[][..], |pos| &after[pos..]);
                    trimmed.starts_with(b"set")
                } else {
                    true
                };
                if colon
                    && uppercase_set
                    && (relation == b':'
                        || (vim_version >= version && relation.is_ascii_digit())
                        || (vim_version < version && relation == b'<')
                        || (vim_version > version && relation == b'>')
                        || (vim_version == version && relation == b'='))
                {
                    return Some(colon_idx + 1);
                }
            }
        }
        previous = Some(byte);
    }
    None
}

/// Pure Safe Rust modeline option splitter: unescapes `\:` and extracts NUL-terminated `:set` arguments.
fn extract_modeline_commands(tail: &[u8]) -> Vec<Vec<u8>> {
    let mut commands = Vec::new();
    let mut pos = 0;
    let mut done = false;
    while !done && pos < tail.len() {
        while pos < tail.len() && matches!(tail[pos], b' ' | b'\t') {
            pos += 1;
        }
        if pos >= tail.len() || tail[pos] == 0 {
            break;
        }
        let mut segment = Vec::new();
        let mut ended_at_colon = false;
        while pos < tail.len() && tail[pos] != 0 {
            if tail[pos] == b':' {
                ended_at_colon = true;
                pos += 1;
                break;
            }
            if tail[pos] == b'\\' && tail.get(pos + 1) == Some(&b':') {
                segment.push(b':');
                pos += 2;
            } else {
                segment.push(tail[pos]);
                pos += 1;
            }
        }
        if !ended_at_colon {
            done = true;
        }
        let cmd = if segment.starts_with(b"set ") || segment.starts_with(b"se ") {
            if !ended_at_colon {
                break;
            }
            done = true;
            let skip = if segment[2] == b' ' { 3 } else { 4 };
            &segment[skip..]
        } else {
            &segment[..]
        };
        if !cmd.is_empty() {
            let mut nul_terminated = Vec::with_capacity(cmd.len() + 1);
            nul_terminated.extend_from_slice(cmd);
            nul_terminated.push(0);
            commands.push(nul_terminated);
        }
    }
    commands
}

fn chk_modeline(line_number: i32, flags: i32) -> i32 {
    // SAFETY: Reads a live `curbuf` line and executes modeline `:set` commands on the main thread.
    unsafe {
        let Some(cur_buf) = super::host::curbuf_live() else {
            return 1;
        };
        let line = eval_retired::reovim_buffer_get_line(cur_buf.as_ptr(), line_number);
        let line_len =
            eval_retired::reovim_buffer_get_line_len(cur_buf.as_ptr(), line_number) as usize;
        let text = CStr::from_ptr(line.cast()).to_bytes();
        let Some(start) = find_modeline_start(text, i64::from(super::host::vim_version())) else {
            return 1;
        };
        // Copy owned commands before option callbacks can invalidate memline pointers.
        let full_line = core::slice::from_raw_parts(line, line_len);
        let tail = &full_line[start..];
        let commands = extract_modeline_commands(tail);
        let depth = super::host::modeline_push(line_number);
        let mut status = 1;
        for mut cmd in commands {
            let secure = *super::MODELINE_SECURE;
            let context = *super::MODELINE_CONTEXT;
            (*super::MODELINE_CONTEXT).id = super::MODELINE_SID;
            (*super::MODELINE_CONTEXT).sequence = 0;
            (*super::MODELINE_CONTEXT).line = line_number;
            *super::MODELINE_SECURE = 1;
            status =
                super::host::modeline_do_set(cmd.as_mut_ptr(), super::MODELINE_SET_FLAGS | flags);
            *super::MODELINE_SECURE = secure;
            *super::MODELINE_CONTEXT = context;
            if status == 0 {
                break;
            }
        }
        super::host::modeline_pop(depth);
        status
    }
}
export!(safe reovim_chk_modeline,chk_modeline,(line_number:i32,flags:i32)->i32);
fn col_print_slice(dst: &mut [u8], col: i32, virtual_col: i32) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let first = WindowDecimal::new(i64::from(col));
    let second = WindowDecimal::new(i64::from(virtual_col));
    let columns_differ = col != virtual_col;
    let max_len = dst.len() - 1;
    let mut length = 0usize;
    for &byte in first
        .digits()
        .iter()
        .chain(if columns_differ {
            b"-".as_slice()
        } else {
            b"".as_slice()
        })
        .chain(if columns_differ {
            second.digits()
        } else {
            b"".as_slice()
        })
    {
        if length == max_len {
            break;
        }
        dst[length] = byte;
        length += 1;
    }
    dst[length] = 0;
    length
}

/// # Safety
/// Caller supplies a writable `buffer` of at least `capacity` bytes.
pub unsafe extern "C" fn reovim_col_print(
    buffer: *mut u8,
    capacity: usize,
    col: i32,
    virtual_col: i32,
) -> i32 {
    if capacity == 0 {
        return 0;
    }
    // SAFETY: Caller supplies a writable `buffer` of at least `capacity` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(buffer, capacity) };
    col_print_slice(dst, col, virtual_col) as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RelativePosition {
    All,
    Bottom,
    Top,
    Percent(i32),
}

impl RelativePosition {
    fn from_counts(above: i32, below: i32, pct: impl FnOnce(i64, i64) -> i32) -> Self {
        if below <= 0 {
            if above != 0 { Self::Bottom } else { Self::All }
        } else if above <= 0 {
            Self::Top
        } else {
            Self::Percent(pct(i64::from(above), i64::from(above.wrapping_add(below))))
        }
    }

    fn to_kind_and_percent(self) -> (i32, i32) {
        match self {
            Self::All => (0, 0),
            Self::Bottom => (1, 0),
            Self::Top => (2, 0),
            Self::Percent(pct) => (3, pct),
        }
    }
}

/// Pure Safe Rust `(above, below)` line counts for `get_rel_pos`.
#[inline]
fn compute_rel_pos_counts(
    top: i32,
    fill: i32,
    win_fill: i32,
    line_count: i32,
    botline: i32,
) -> (i32, i32) {
    let mut above = top
        .wrapping_sub(1)
        .wrapping_add(win_fill.wrapping_sub(fill));
    if top == 1 && fill >= 1 {
        above = 0;
    }
    let below = line_count.wrapping_sub(botline).wrapping_add(1);
    (above, below)
}

fn get_rel_pos(live_win: Option<LiveWindow<'_>>, out: &mut [u8]) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, win};
    if out.len() < 3 {
        return 0;
    }
    let Some(w) = live_win else {
        return 0;
    };
    let top = w.read(win::TOPLINE);
    let fill = w.read(win::TOPFILL);
    // SAFETY: `w` is a live `win_T` on the editor main thread.
    let win_fill = unsafe { super::host::get_window_fill(w.as_ptr(), top) };
    let line_count = w.buffer().map_or(0, LiveBuffer::line_count);
    let (above, below) =
        compute_rel_pos_counts(top, fill, win_fill, line_count, w.read(win::BOTLINE));
    let (kind, percentage) =
        RelativePosition::from_counts(above, below, calc_percentage).to_kind_and_percent();
    super::host::format_relative_position(out, kind, percentage)
}
export!(live_win_buf_cap reovim_get_rel_pos, get_rel_pos, i32);
fn fname_match(
    rm: Option<&mut reovim_base::typed_refs::LiveRegMatchMut<'_>>,
    name_cstr: Option<&CStr>,
    ignore_case: bool,
) -> *mut u8 {
    use reovim_base::typed_refs::regmatch;
    let (Some(rm), Some(name_cstr)) = (rm, name_cstr) else {
        return ptr::null_mut();
    };
    if rm.read(regmatch::PROGRAM).is_null() {
        return ptr::null_mut();
    }
    let name = name_cstr.as_ptr().cast_mut().cast();
    // SAFETY: `rm` is a live writable `regmatch_T` and `name_cstr` is a valid NUL-terminated path.
    unsafe {
        rm.write(
            regmatch::IGNORE_CASE,
            *super::host::file_ignore_case() != 0 || ignore_case,
        );
        if super::host::regex_execute(rm, name_cstr) {
            return name;
        }
        if !rm.read(regmatch::PROGRAM).is_null() {
            let home = eval_retired::reovim_buffer_replace_home(ptr::null_mut(), name);
            let matches =
                !home.is_null() && super::host::regex_execute(rm, CStr::from_ptr(home.cast()));
            crate::allocation::xfree(home.cast());
            if matches {
                return name;
            }
        }
        ptr::null_mut()
    }
}
export!(live_regmatch_cstr reovim_fname_match, fname_match);
fn buflist_match(
    rm: Option<&mut reovim_base::typed_refs::LiveRegMatchMut<'_>>,
    live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ignore_case: bool,
) -> *mut u8 {
    use reovim_base::typed_refs::{buf, regmatch};
    let (Some(rm), Some(live_buf)) = (rm, live_buf) else {
        return ptr::null_mut();
    };
    let sfname = live_buf.read(buf::SFNAME);
    let full_name = live_buf.read(buf::FULL_NAME);
    // SAFETY: `sfname` and `full_name` are null or NUL-terminated strings owned by `live_buf`.
    let (sf_cstr, full_cstr) = unsafe {
        (
            (!sfname.is_null()).then(|| CStr::from_ptr(sfname.cast())),
            (!full_name.is_null()).then(|| CStr::from_ptr(full_name.cast())),
        )
    };
    let mut name = fname_match(Some(rm), sf_cstr, ignore_case);
    if name.is_null() && !rm.read(regmatch::PROGRAM).is_null() {
        name = fname_match(Some(rm), full_cstr, ignore_case);
    }
    name
}
export!(live_regmatch_buf reovim_buflist_match, buflist_match);
fn buflist_findpat(
    pat_bytes: &[u8],
    unlisted: bool,
    diffmode: bool,
    current_tab_only: bool,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, buf, win};
    use reovim_base::typed_refs::{LiveRegMatchMut, regmatch};
    // SAFETY: Compiles and matches `pat_bytes` against live buffers on the editor main thread.
    unsafe {
        let mut found = -1;
        if matches!(pat_bytes, [b'%'] | [b'#']) {
            found = if pat_bytes[0] == b'%' {
                super::host::curbuf_live().map_or(-1, LiveBuffer::number)
            } else {
                super::host::curwin_live().map_or(-1, |w| w.read(win::ALT_FNUM))
            };
            let buffer = buflist_findnr(found);
            if diffmode && (buffer.is_null() || !super::host::buffer_diffmode(buffer)) {
                found = -1;
            }
        } else {
            let converted = eval_retired::reovim_buffer_file_pattern(pat_bytes);
            if converted.is_null() {
                return -1;
            }
            let length = CStr::from_ptr(converted.cast()).to_bytes().len();
            let converted_bytes = core::slice::from_raw_parts_mut(converted, length + 1);
            let toggle_dollar = length > 1 && converted_bytes[length - 1] == b'$';
            let mut listed = 1;
            loop {
                for attempt in 0..4 {
                    if toggle_dollar {
                        converted_bytes[length - 1] = if attempt < 2 { 0 } else { b'$' };
                    }
                    let begin = if converted_bytes[0] == b'^' && attempt & 1 == 0 {
                        converted_bytes[1..].as_mut_ptr()
                    } else {
                        converted_bytes.as_mut_ptr()
                    };
                    let mut storage = [0usize; 64];
                    let mut rm = LiveRegMatchMut::from_raw(storage.as_mut_ptr().cast::<c_void>())
                        .expect("stack regmatch");
                    rm.write(
                        regmatch::PROGRAM,
                        super::host::regex_compile(CStr::from_ptr(begin.cast())),
                    );
                    let mut buffer = LiveBuffer::from_raw(*super::LAST_BUFFER);
                    while let Some(live_buf) = buffer {
                        if rm.read(regmatch::PROGRAM).is_null() {
                            crate::allocation::xfree(converted.cast());
                            return -1;
                        }
                        if live_buf.read(buf::LISTED) == listed
                            && (!diffmode || super::host::buffer_diffmode(live_buf.as_ptr()))
                            && !buflist_match(Some(&mut rm), Some(live_buf), false).is_null()
                        {
                            let mut visible = !current_tab_only;
                            if current_tab_only {
                                let mut window = super::host::firstwin_live();
                                while let Some(live_win) = window {
                                    if live_win.read(win::BUFFER) == live_buf.as_ptr() {
                                        visible = true;
                                        break;
                                    }
                                    window = live_win.next();
                                }
                            }
                            if visible {
                                if found >= 0 {
                                    found = -2;
                                    break;
                                }
                                found = live_buf.number();
                            }
                        }
                        buffer = live_buf.read_linked(buf::PREV);
                    }
                    super::host::free_regex(&mut rm, regmatch::PROGRAM);
                    if found >= 0 {
                        break;
                    }
                }
                if !unlisted || listed == 0 || found != -1 {
                    break;
                }
                listed = 0;
            }
            crate::allocation::xfree(converted.cast());
        }
        if found < 0 {
            let pat_str = core::str::from_utf8(pat_bytes).unwrap_or("");
            super::host::pattern_error(found, pat_str);
        }
        found
    }
}
export!(byte_range_pat reovim_buflist_findpat, buflist_findpat);
pub(super) fn buflist_getfile(number: i32, mut line: i32, options: i32, force: i32) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, win};
    // SAFETY: Called on the editor main thread with valid buffer list and current window.
    unsafe {
        let Some(buf_ref) = LiveBuffer::from_raw(buflist_findnr(number)) else {
            super::host::window_command_error(
                i32::from(options & super::GETFILE_ALT == 0 || number != 0),
                number,
            );
            return 0;
        };
        let buffer = buf_ref.as_ptr();
        if buffer == *super::host::current_buf() {
            return 1;
        }
        if super::host::text_or_buffer_locked() {
            return 0;
        }
        let mut mark = ptr::null_mut();
        let mut col = 0;
        let restore_view = line == 0;
        if restore_view {
            mark = buflist_findfmark(reovim_base::typed_refs::LiveBuffer::from_raw(buffer));
            if let Some(live_mark) = reovim_base::typed_refs::LiveFMark::from_raw(mark) {
                let position = live_mark.read(reovim_base::typed_refs::fmark::POSITION);
                line = position.line;
                col = position.col;
            }
        }
        if options & super::GETFILE_SWITCH != 0
            && swbuf_goto_win_with_buf(buffer).is_null()
            && *super::host::switchbuf_flags()
                & (super::SWITCHBUF_SPLIT
                    | crate::value::window::SWITCHBUF_VSPLIT
                    | crate::value::window::SWITCHBUF_NEWTAB)
                != 0
            && !super::host::buffer_empty(*super::host::current_buf())
        {
            if *super::host::switchbuf_flags() & crate::value::window::SWITCHBUF_NEWTAB != 0 {
                super::host::new_tab_command();
            } else if win_split(
                0,
                if *super::host::switchbuf_flags() & crate::value::window::SWITCHBUF_VSPLIT != 0 {
                    crate::value::window::SPLIT_VERTICAL
                } else {
                    0
                },
            ) == 0
            {
                return 0;
            }
            if let Some(mut cur_win) = super::host::curwin_live_mut() {
                cur_win.write(win::SCROLLBIND, 0);
                cur_win.write(win::CURSORBIND, 0);
            }
        }
        *super::host::redrawing_disabled() += 1;
        let success = super::host::get_file(
            buf_ref.number(),
            options & super::GETFILE_SETMARK,
            line,
            force,
        ) <= 0;
        *super::host::redrawing_disabled() -= 1;
        if !success {
            return 0;
        }
        if *super::host::start_of_line() == 0 && col != 0 {
            if let Some(mut cur_win) = super::host::curwin_live_mut() {
                let mut pos = cur_win.read(win::CURSOR);
                pos.col = col;
                cur_win.write(win::CURSOR, pos);
            }
            super::host::check_cursor_col(*super::host::current_win());
            if let Some(mut cur_win) = super::host::curwin_live_mut() {
                let mut pos = cur_win.read(win::CURSOR);
                pos.extra = 0;
                cur_win.write(win::CURSOR, pos);
                cur_win.write(win::SET_CURSWANT, 1);
            }
        }
        if *super::JUMP_OPTIONS & super::JUMP_VIEW != 0
            && restore_view
            && let Some(live_mark) = reovim_base::typed_refs::LiveFMark::from_raw(mark)
        {
            super::host::restore_mark_view(live_mark);
        }
        1
    }
}
export!(safe reovim_buflist_getfile,buflist_getfile,(number:i32,line:i32,options:i32,force:i32)->i32);
fn buf_freeall(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>, flags: i32) {
    use reovim_base::typed_refs::{buf, win};
    let Some(mut buf_mut) = live_buf else {
        return;
    };
    let buffer = buf_mut.as_ptr();
    // SAFETY: `buf_mut` is a live writable `buf_T` on the editor main thread.
    unsafe {
        let was_current = buffer == *super::host::current_buf();
        let old_window = *super::host::current_win();
        let old_tab = *super::host::current_tab();
        let was_window = super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER) == buffer);
        let locked = buf_mut.read(buf::LOCKED);
        buf_mut.write(buf::LOCKED, locked + 1);
        let split_lock = buf_mut.read(buf::SPLIT_LOCK);
        buf_mut.write(buf::SPLIT_LOCK, split_lock + 1);
        let reference = BufferRef {
            buffer,
            number: buf_mut.as_ref().number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if !buf_mut.read(buf::TERMINAL).is_null() {
            buf_close_terminal(reovim_base::typed_refs::LiveBufferMut::from_raw(buffer));
        }
        super::host::notify_buffer_unload(buf_mut.as_ref());
        if !buf_mut.read(buf::MEMFILE).is_null()
            && crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFUNLOAD,
                buf_mut.read(buf::FNAME),
                buffer,
            )
            && !bufref_valid(&reference)
        {
            return;
        }
        if flags & 1 != 0
            && buf_mut.read(buf::LISTED) != 0
            && crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFDELETE,
                buf_mut.read(buf::FNAME),
                buffer,
            )
            && !bufref_valid(&reference)
        {
            return;
        }
        if flags & 2 != 0
            && crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFWIPEOUT,
                buf_mut.read(buf::FNAME),
                buffer,
            )
            && !bufref_valid(&reference)
        {
            return;
        }
        let locked = buf_mut.read(buf::LOCKED);
        buf_mut.write(buf::LOCKED, locked - 1);
        let split_lock = buf_mut.read(buf::SPLIT_LOCK);
        buf_mut.write(buf::SPLIT_LOCK, split_lock - 1);
        if was_window && *super::host::current_win() != old_window && win_valid_any_tab(old_window)
        {
            crate::value::window::eval_retired::reovim_window_block(true);
            goto_tabpage_win(
                reovim_base::typed_refs::LiveTabpage::from_raw(old_tab),
                old_window,
            );
            crate::value::window::eval_retired::reovim_window_block(false);
        }
        if flags & 8 == 0 && super::host::script_aborting() {
            return;
        }
        if buffer == *super::host::current_buf() && !was_current {
            return;
        }
        super::host::delete_buffer_diff(buf_mut.as_ref());
        if let Some(cw) = super::host::curwin_live()
            && cw.read(win::BUFFER) == buffer
        {
            super::host::reset_syntax(cw.as_ptr());
        }
        let mut tab = super::host::firsttab_live();
        while let Some(tp) = tab {
            let mut window = first_win_of_tab(tp);
            while let Some(w) = window {
                if w.read(win::BUFFER) == buffer {
                    super::host::clear_folds(w.as_ptr());
                }
                window = w.next();
            }
            tab = tp.next();
        }
        if !buf_mut.read(buf::TERMINAL).is_null() {
            crate::value::window::eval_retired::reovim_window_block(true);
            buf_close_terminal(reovim_base::typed_refs::LiveBufferMut::from_raw(buffer));
            crate::value::window::eval_retired::reovim_window_block(false);
        }
        let count = buf_mut.read(buf::LINES);
        super::host::close_memline(buf_mut.as_ref());
        buf_mut.write(buf::LINES, 0);
        if bt_nofilename(buffer) && !*super::EXITING {
            super::host::adjust_cleared_marks(buf_mut.as_ref(), count);
        }
        if flags & 4 == 0 {
            super::host::clear_buffer_undo(buffer);
        }
        super::host::clear_buffer_syntax(buf_mut.as_ref());
        let bflags = buf_mut.read(buf::FLAGS);
        buf_mut.write(buf::FLAGS, bflags & !super::READ_ERROR_FLAG);
    }
}
export!(live_buf_mut reovim_buf_freeall,buf_freeall,(flags:i32)->());
fn free_buffer(live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>) {
    use reovim_base::typed_refs::{BufferTag, FieldOffset, buf};
    const B_ADDITIONAL_PTR: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(crate::value::window::BUFFER_ADDITIONAL);
    let Some(mut live_buf) = live_buf else {
        return;
    };
    // SAFETY: Caller transfers ownership of a live `buf_T` being torn down on the main thread.
    unsafe {
        eval_retired::reovim_buffer_unregister(live_buf.read(buf::NUMBER));
        let epoch = crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count();
        *epoch = (*epoch).wrapping_add(1);
        free_buffer_stuff(
            reovim_base::typed_refs::LiveBufferMut::from_raw(live_buf.as_ptr()),
            1,
        );
        let dictionary = live_buf.read(buf::VARS).cast::<Dict>();
        if (*dictionary).refs > super::DICT_KEEP_THRESHOLD {
            let copy = reovim_tv_dict_item_copy(live_buf.field_ptr(buf::TICK_VALUE).cast());
            reovim_tv_dict_add(dictionary, copy);
        }
        super::host::unref_var_dict(dictionary);
        eval_retired::reovim_buffer_remove_local_autocommands(live_buf.as_ptr());
        crate::allocation::xfree(live_buf.read(B_ADDITIONAL_PTR));
        crate::allocation::xfree(live_buf.read(buf::PROMPT_TEXT).cast());
        crate::allocation::xfree(live_buf.read(buf::INFOS_ITEMS));
        live_buf.write(buf::INFOS_ITEMS, ptr::null_mut());
        live_buf.write(buf::INFOS_SIZE, 0);
        live_buf.write(buf::INFOS_CAPACITY, 0);
        for cb_field in [buf::PROMPT_CALLBACK, buf::PROMPT_INTERRUPT] {
            super::host::free_callback(&mut live_buf, cb_field);
        }
        for mark_field in [
            buf::LAST_CURSOR,
            buf::LAST_INSERT,
            buf::LAST_CHANGE,
            buf::PROMPT_MARK,
        ] {
            if let Some(live_mark) =
                reovim_base::typed_refs::LiveFMarkMut::from_raw(live_buf.field_ptr(mark_field))
            {
                super::host::clear_buffer_mark(live_mark);
            }
        }
        for (marks_field, count) in [
            (buf::NAMED_MARKS, super::NAMED_MARKS_COUNT),
            (buf::CHANGE_MARKS, live_buf.read(buf::CHANGE_COUNT) as usize),
        ] {
            let marks = core::slice::from_raw_parts(
                live_buf
                    .field_ptr(marks_field)
                    .cast::<crate::value::abi_types::Mark>(),
                count,
            );
            for mark in marks {
                crate::allocation::xfree(mark.additional);
            }
        }
        if reovim_base::editor_globals::autocmd_busy() != 0 {
            let zero_mark = super::host::zero_fmark_value();
            core::slice::from_raw_parts_mut(
                live_buf
                    .field_ptr(buf::NAMED_MARKS)
                    .cast::<crate::value::abi_types::Mark>(),
                super::NAMED_MARKS_COUNT,
            )
            .fill(zero_mark);
            core::slice::from_raw_parts_mut(
                live_buf
                    .field_ptr(buf::CHANGE_MARKS)
                    .cast::<crate::value::abi_types::Mark>(),
                super::CHANGE_MARKS_BYTES / core::mem::size_of::<crate::value::abi_types::Mark>(),
            )
            .fill(zero_mark);
            live_buf.write(buf::NEXT, *super::PENDING_FREE_BUFFER);
            *super::PENDING_FREE_BUFFER = live_buf.as_ptr();
        } else {
            let raw_buf = live_buf.as_ptr();
            crate::allocation::xfree(raw_buf);
            if *super::host::current_buf() == raw_buf {
                *super::host::current_buf() = ptr::null_mut();
            }
        }
    }
}
export!(live_buf_mut reovim_free_buffer,free_buffer,()->());
fn empty_curbuf(close_others: bool, force: i32, action: i32) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, buf, win};
    // SAFETY: Called on the main thread with a live current buffer and window.
    unsafe {
        let cur_buf = super::host::curbuf_live().expect("live curbuf");
        let buffer = cur_buf.as_ptr();
        if action == super::UNLOAD_BUFFER {
            super::host::empty_buffer_error();
            return 0;
        }
        let reference = BufferRef {
            buffer,
            number: cur_buf.number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if close_others {
            let mut keep_current = true;
            if super::host::curwin_live().is_some_and(|w| w.is_floating()) {
                keep_current = false;
                let mut window = super::host::firstwin_live();
                while let Some(w) = window
                    && !w.is_floating()
                {
                    if w.read(win::BUFFER) != buffer {
                        keep_current = true;
                        break;
                    }
                    window = w.next();
                }
            }
            close_windows(LiveBuffer::from_raw(buffer), keep_current);
        }
        super::host::set_jumpmark();
        let status = super::host::curwin_live().map_or(0, |cw| super::host::empty_edit(force, cw));
        if buffer != *super::host::current_buf()
            && bufref_valid(&reference)
            && LiveBuffer::from_raw(buffer).is_some_and(|b| b.read(buf::WINDOWS) == 0)
        {
            close_buffer(
                None,
                reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
                action,
                false,
                false,
            );
        }
        if !close_others {
            reovim_base::editor_globals::set_need_fileinfo(false);
        }
        status
    }
}
export!(safe reovim_empty_curbuf,empty_curbuf,(close_others:bool,force:i32,action:i32)->i32);
fn setaltfname(full: Option<&CStr>, short: Option<&CStr>, line: i32) -> *mut c_void {
    use reovim_base::typed_refs::{LiveBuffer, win};
    let buffer = buflist_new(full, short, line, 0);
    // SAFETY: `buffer` is null or a live `buf_T*` returned by `buflist_new` on the main thread.
    unsafe {
        if let Some(buf_ref) = LiveBuffer::from_raw(buffer)
            && *super::COMMAND_FLAGS & super::KEEP_ALT_FLAG == 0
            && let Some(mut cur_win) = super::host::curwin_live_mut()
        {
            cur_win.write(win::ALT_FNUM, buf_ref.number());
        }
    }
    buffer
}
export!(cstr_pair reovim_setaltfname, setaltfname, (line: i32) -> *mut c_void);
fn append_arg_number(live_win: Option<LiveWindow<'_>>, out: &mut [u8]) -> i32 {
    use reovim_base::typed_refs::win;
    let Some(cw) = super::host::curwin_live() else {
        return 0;
    };
    // SAFETY: `cw` is a live `win_T` whose `w_alist` is null or a live `alist_T`.
    let count = unsafe { reovim_base::typed_refs::LiveAlist::from_raw(cw.read(win::ALIST)) }
        .map_or(0, |a| a.read(reovim_base::typed_refs::alist::COUNT));
    if count <= 1 {
        return 0;
    }
    let Some(w) = live_win else {
        return 0;
    };
    super::host::format_arguments(
        out,
        w.read(win::ARG_IDX_INVALID) != 0,
        w.read(win::ARG_INDEX).wrapping_add(1),
        count,
    )
}
export!(live_win_buf_cap reovim_append_arg_number, append_arg_number, usize);
fn setfname(
    live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>,
    full_cstr: Option<&CStr>,
    short_cstr: Option<&CStr>,
    message: bool,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveTabpage, buf, win};
    let Some(mut live_buf) = live_buf else {
        return 0;
    };
    let mut full: *mut u8 = full_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let mut short: *mut u8 = short_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `live_buf` is a live writable `buf_T` and `full`/`short` are null or NUL-terminated on the main thread.
    unsafe {
        let mut id = BufferFileId::default();
        let mut valid = false;
        if full.is_null() || *full == 0 {
            let previous_short = live_buf.read(buf::SFNAME);
            let previous_full = live_buf.read(buf::FULL_NAME);
            if previous_short != previous_full {
                crate::allocation::xfree(previous_short.cast());
            }
            live_buf.write(buf::SFNAME, ptr::null_mut());
            crate::allocation::xfree(previous_full.cast());
            live_buf.write(buf::FULL_NAME, ptr::null_mut());
        } else {
            fname_expand(Some(live_buf.as_ref()), Some(&mut full), Some(&mut short));
            if full.is_null() {
                return 0;
            }
            let id_ptr: *mut c_void = (&mut id as *mut BufferFileId).cast();
            valid = super::host::file_id(full, id_ptr.cast());
            let other = if live_buf.read(buf::FLAGS) & crate::value::window::DUMMY_BUFFER_FLAG == 0
            {
                buflist_findname_file_id(Some(CStr::from_ptr(full.cast())), Some(&id), valid)
            } else {
                ptr::null_mut()
            };
            if let Some(other_buf) = LiveBuffer::from_raw(other)
                && other != live_buf.as_ptr()
            {
                let mut in_use = false;
                let mut tab = LiveTabpage::from_raw(*super::host::first_tab());
                while let Some(live_tab) = tab {
                    let mut window = first_win_of_tab(live_tab);
                    while let Some(live_win) = window {
                        if live_win.read(win::BUFFER) == other {
                            in_use = true;
                        }
                        window = live_win.next();
                    }
                    tab = live_tab.next();
                }
                if !other_buf.read(buf::MEMFILE).is_null() || in_use {
                    if message {
                        super::host::duplicate_buffer_name_error();
                    }
                    crate::allocation::xfree(full.cast());
                    return 0;
                }
                close_buffer(
                    None,
                    LiveBufferMut::from_raw(other),
                    super::WIPE_ACTION,
                    false,
                    false,
                );
            }
            let copied = crate::allocation::reovim_xstrdup(short);
            let copied_len = CStr::from_ptr(copied.cast()).to_bytes_with_nul().len();
            eval_retired::reovim_buffer_fix_filename_case(core::slice::from_raw_parts_mut(
                copied, copied_len,
            ));
            let previous_short = live_buf.read(buf::SFNAME);
            let previous_full = live_buf.read(buf::FULL_NAME);
            if previous_short != previous_full {
                crate::allocation::xfree(previous_short.cast());
            }
            crate::allocation::xfree(previous_full.cast());
            live_buf.write(buf::FULL_NAME, full);
            live_buf.write(buf::SFNAME, copied);
        }
        let sfname = live_buf.read(buf::SFNAME);
        live_buf.write(buf::FNAME, sfname);
        live_buf.write(buf::FILE_ID_VALID, valid);
        if valid {
            *live_buf.field_ptr(buf::FILE_ID).cast::<BufferFileId>() = id;
        }
        buf_name_changed(Some(live_buf.as_ref()));
        1
    }
}
export!(live_buf_mut_cstr_pair reovim_setfname, setfname);
fn enter_buffer(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) {
    use reovim_base::typed_refs::{buf, win};
    let buffer = live_buf.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `live_buf` is a live `buf_T` on the editor main thread.
    unsafe {
        if *super::host::visual_active() && eval_retired::reovim_buffer_may_end_visual() {
            crate::value::window::eval_retired::end_visual_mode();
        }
        if let Some(mut cur_win) = super::host::curwin_live_mut() {
            cur_win.write(win::BUFFER, buffer);
        }
        *super::host::current_buf() = buffer;
        if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
            let nw = cur_buf.read(buf::WINDOWS);
            cur_buf.write(buf::WINDOWS, nw + 1);
        }
        if let Some(live_b) = live_buf {
            super::host::copy_buffer_options(live_b);
            if !live_b.read(buf::HELP) {
                get_winopts(Some(live_b));
            } else {
                super::host::clear_folds(*super::host::current_win());
            }
        } else {
            get_winopts(None);
        }
        super::host::update_all_folds(*super::host::current_win());
        if super::host::curwin_live().is_some_and(|w| w.read(win::DIFF) != 0) {
            super::host::add_buffer_diff(*super::host::current_buf());
        }
        if let (Some(mut cur_win), Some(cur_buf)) =
            (super::host::curwin_live_mut(), super::host::curbuf_live())
        {
            cur_win.write(win::SYNTAX, cur_buf.field_ptr(buf::SYNBLOCK));
            cur_win.write(
                win::CURSOR,
                reovim_base::Position {
                    line: 1,
                    col: 0,
                    extra: 0,
                },
            );
            cur_win.write(win::SET_CURSWANT, 1);
            cur_win.write(win::TOPLINE_WAS_SET, 0);
            cur_win.write(win::VALID, 0);
        }
        if super::host::curbuf_live().is_some_and(|b| b.read(buf::MEMFILE).is_null()) {
            if let Some(mut cur_buf) = super::host::curbuf_live_mut()
                && cur_buf.read_cstr_bytes(buf::FILETYPE).is_empty()
            {
                cur_buf.write(buf::DID_FILETYPE, false);
            }
            open_buffer(false, None, 0);
        } else {
            if reovim_base::editor_globals::msg_silent() == 0 && !super::host::fileinfo_silent() {
                reovim_base::editor_globals::set_need_fileinfo(true);
            }
            eval_retired::reovim_buffer_check_timestamp(*super::host::current_buf());
            if let Some(mut cur_win) = super::host::curwin_live_mut() {
                cur_win.write(win::TOPLINE, 1);
                cur_win.write(win::TOPFILL, 0);
            }
            super::host::autocmd(super::EVENT_BUFENTER);
            super::host::autocmd(super::EVENT_BUFWINENTER);
        }
        if super::host::curwin_live().is_some_and(|w| w.read(win::CURSOR).line == 1)
            && super::host::in_indent(0)
        {
            buflist_getfpos();
        }
        eval_retired::reovim_buffer_check_arg_index(*super::host::current_win());
        maketitle();
        if let Some(cur_win) = super::host::curwin_live()
            && cur_win.read(win::TOPLINE) == 1
            && cur_win.read(win::TOPLINE_WAS_SET) == 0
        {
            super::host::scroll_halfway(cur_win);
        }
        do_autochdir();
        if super::host::curbuf_live()
            .is_some_and(|b| b.read(buf::KEYMAP_STATE) & super::KEYMAP_INIT_FLAG != 0)
        {
            eval_retired::reovim_buffer_keymap_init();
        }
        if let (Some(cur_buf), Some(cur_win)) =
            (super::host::curbuf_live(), super::host::curwin_live())
            && !cur_buf.read(buf::HELP)
            && cur_win.read(win::SPELL) != 0
            && reovim_base::typed_refs::LiveSynBlock::from_raw(cur_win.read(win::SYNTAX))
                .is_some_and(|sb| {
                    let lang = sb.read(reovim_base::typed_refs::synblock::SPELL_LANGUAGE);
                    !lang.is_null() && *lang != 0
                })
        {
            eval_retired::reovim_buffer_parse_spell_language(cur_win.as_ptr());
        }
        if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
            cur_buf.write(
                buf::LAST_USED,
                crate::value::window::eval_retired::reovim_buffer_current_time(),
            );
            let terminal = cur_buf.read(buf::TERMINAL);
            if !terminal.is_null() {
                crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
            }
        }
        super::host::redraw_live(super::host::curwin_live());
    }
}
export!(live_buf reovim_enter_buffer,enter_buffer,()->());
fn set_curbuf(
    live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    action: i32,
    update_jumplist: bool,
) {
    use reovim_base::typed_refs::{LiveBuffer, buf, win};
    let target_live = live_buf.expect("live target buf");
    let buffer = target_live.as_ptr();
    // SAFETY: `target_live` is a live `buf_T` on the editor main thread.
    unsafe {
        let unload = action == super::UNLOAD_BUFFER
            || action == super::DELETE_BUFFER_ACTION
            || action == super::WIPE_ACTION;
        let old_width = super::host::curbuf_live()
            .expect("live curbuf")
            .read(buf::TEXTWIDTH);
        let last_id =
            retired::reovim_window_last_win_id().load(core::sync::atomic::Ordering::Relaxed);
        if update_jumplist {
            super::host::set_jumpmark();
        }
        if *super::COMMAND_FLAGS & super::KEEP_ALT_FLAG == 0
            && let (Some(mut cur_win), Some(cur_buf)) =
                (super::host::curwin_live_mut(), super::host::curbuf_live())
        {
            cur_win.write(win::ALT_FNUM, cur_buf.number());
        }
        let cursor = super::host::curwin_live()
            .expect("live curwin")
            .read(win::CURSOR);
        buflist_setfpos(
            reovim_base::typed_refs::LiveBufferMut::from_raw(*super::host::current_buf()),
            reovim_base::typed_refs::LiveWindowMut::from_raw(*super::host::current_win()),
            cursor.line,
            cursor.col,
            true,
        );
        reovim_base::editor_globals::set_visual_reselect(0);
        let prev_live = super::host::curbuf_live().expect("live curbuf");
        let previous = prev_live.as_ptr();
        let previous_ref = BufferRef {
            buffer: previous,
            number: prev_live.number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        let new_ref = BufferRef {
            buffer,
            number: target_live.number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        let previous_windows = prev_live.read(buf::WINDOWS);
        if !crate::value::window::eval_retired::reovim_buffer_apply_event(
            super::EVENT_BUFLEAVE,
            ptr::null_mut(),
            *super::host::current_buf(),
        ) || (bufref_valid(&previous_ref)
            && bufref_valid(&new_ref)
            && !super::host::script_aborting())
        {
            if super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER) == previous) {
                super::host::reset_syntax(*super::host::current_win());
            }
            if unload
                || (previous_windows <= 1
                    && last_id
                        != retired::reovim_window_last_win_id()
                            .load(core::sync::atomic::Ordering::Relaxed)
                    && action == super::GOTO_BUFFER_ACTION
                    && !buf_hide(reovim_base::typed_refs::LiveBuffer::from_raw(previous)))
            {
                close_windows(LiveBuffer::from_raw(previous), false);
            }
            if bufref_valid(&previous_ref) && !super::host::script_aborting() {
                let previous_window = *super::host::current_win();
                if previous == *super::host::current_buf()
                    && (*super::STATE & super::INSERT_MODE == 0
                        || super::host::curbuf_live().is_some_and(|b| b.read(buf::WINDOWS) <= 1))
                {
                    super::host::sync_undo();
                }
                let close_action = if unload {
                    action
                } else if action == super::GOTO_BUFFER_ACTION
                    && !buf_hide(reovim_base::typed_refs::LiveBuffer::from_raw(previous))
                    && !crate::value::window::eval_retired::reovim_window_buffer_changed(previous)
                {
                    super::UNLOAD_BUFFER
                } else {
                    0
                };
                let close_win = if super::host::curwin_live()
                    .is_some_and(|w| w.read(win::BUFFER) == previous)
                {
                    *super::host::current_win()
                } else {
                    ptr::null_mut()
                };
                close_buffer(
                    LiveWindow::from_raw(close_win),
                    reovim_base::typed_refs::LiveBufferMut::from_raw(previous),
                    close_action,
                    false,
                    false,
                );
                if *super::host::current_win() != previous_window
                    && tabpage_win_valid(*super::host::current_tab(), previous_window)
                {
                    *super::host::current_win() = previous_window;
                }
            }
        }
        let valid = buf_valid(buffer);
        if (valid && buffer != *super::host::current_buf() && !super::host::script_aborting())
            || super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER).is_null())
        {
            if let Some(mut cur_buf) = super::host::curbuf_live_mut()
                && previous != cur_buf.as_ptr()
            {
                let nw = cur_buf.read(buf::WINDOWS);
                cur_buf.write(buf::WINDOWS, nw - 1);
            }
            enter_buffer(LiveBuffer::from_raw(if valid {
                buffer
            } else {
                *super::LAST_BUFFER
            }));
            if let Some(cur_buf) = super::host::curbuf_live()
                && old_width != cur_buf.read(buf::TEXTWIDTH)
            {
                check_colorcolumn(None, LiveWindowMut::from_raw(*super::host::current_win()));
            }
        }
        if bufref_valid(&previous_ref)
            && let Some(prev_buf) = LiveBuffer::from_raw(previous)
        {
            let terminal = prev_buf.read(buf::TERMINAL);
            if !terminal.is_null() {
                crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
            }
        }
    }
}
export!(live_buf reovim_set_curbuf,set_curbuf,(action:i32,update_jumplist:bool)->());
fn handle_swap_exists(old_buffer: Option<&BufferRef>) {
    use reovim_base::typed_refs::buf;
    // SAFETY: `old_buffer` is an optional valid `BufferRef` on the editor main thread.
    unsafe {
        let old_width = super::host::curbuf_live().map_or(0, |b| b.read(buf::TEXTWIDTH));
        let mut cleanup = [0usize; 16];
        let cleanup = cleanup.as_mut_ptr().cast();
        if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT {
            super::host::cleanup_enter(cleanup);
            reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
            reovim_base::editor_globals::set_swap_exists_did_quit(true);
            close_buffer(
                super::host::curwin_live(),
                super::host::curbuf_live_mut(),
                super::UNLOAD_BUFFER,
                false,
                false,
            );
            let buffer = if old_buffer
                .is_none_or(|r| !bufref_valid(r) || r.buffer == *super::host::current_buf())
            {
                crate::value::window::eval_retired::reovim_window_block(true);
                let buffer = buflist_new(None, None, 1, super::CURRENT_LISTED_FLAGS);
                crate::value::window::eval_retired::reovim_window_block(false);
                buffer
            } else {
                old_buffer.map_or(ptr::null_mut(), |r| r.buffer)
            };
            if !buffer.is_null() {
                enter_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(buffer));
                if old_width != super::host::curbuf_live().map_or(0, |b| b.read(buf::TEXTWIDTH)) {
                    check_colorcolumn(None, LiveWindowMut::from_raw(*super::host::current_win()));
                }
            }
            super::host::cleanup_leave(cleanup);
        } else if reovim_base::editor_globals::swap_exists_action() == super::SWAP_RECOVER {
            super::host::cleanup_enter(cleanup);
            reovim_base::editor_globals::set_msg_scroll(1);
            eval_retired::reovim_buffer_recover();
            crate::value::window::eval_retired::msg_puts(c"\n".as_ptr().cast());
            *super::host::cmdline_row() = *super::host::message_row();
            do_modelines(0);
            super::host::cleanup_leave(cleanup);
        }
        reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
    }
}
export!(bufref_opt reovim_handle_swap_exists, handle_swap_exists, () -> ());
fn goto_buffer(
    eap: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    start: i32,
    direction: i32,
    count: i32,
) {
    use reovim_base::typed_refs::{LiveBuffer, exarg};
    let Some(eap) = eap else {
        return;
    };
    // SAFETY: `eap` is a live `exarg_T` on the editor main thread.
    unsafe {
        let previous_action = reovim_base::editor_globals::swap_exists_action();
        let command = eap.read(exarg::COMMAND_ID);
        let skip_help =
            core::slice::from_raw_parts(super::SKIP_HELP_COMMANDS, 6).contains(&command);
        let cur_buf = super::host::curbuf_live();
        let reference = BufferRef {
            buffer: cur_buf.map_or(ptr::null_mut(), LiveBuffer::as_ptr),
            number: cur_buf.map_or(0, LiveBuffer::number),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if reovim_base::editor_globals::swap_exists_action() == super::SWAP_NONE {
            reovim_base::editor_globals::set_swap_exists_action(super::SWAP_DIALOG);
        }
        let split = *eap.read(exarg::COMMAND_NAME) == b's';
        let flags = if eap.read(exarg::COMMAND_FORCE) != 0 {
            crate::value::window::FORCE_BUFFER_FLAG
        } else {
            0
        } | if skip_help { super::SKIP_HELP_FLAG } else { 0 };
        do_buffer_ext(
            if split {
                super::SPLIT_BUFFER_ACTION
            } else {
                super::GOTO_BUFFER_ACTION
            },
            start,
            direction,
            count,
            flags,
        );
        if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT
            && *eap.read(exarg::COMMAND_NAME) == b's'
        {
            let mut cleanup = [0usize; 16];
            let cleanup = cleanup.as_mut_ptr().cast();
            super::host::cleanup_enter(cleanup);
            win_close(super::host::curwin_live(), true, false);
            reovim_base::editor_globals::set_swap_exists_action(previous_action);
            reovim_base::editor_globals::set_swap_exists_did_quit(true);
            super::host::cleanup_leave(cleanup);
        } else {
            handle_swap_exists(Some(&reference));
        }
    }
}
export!(live_exarg reovim_goto_buffer,goto_buffer,(start:i32,direction:i32,count:i32)->());
// Constructor forwarding is support code and does not increase the migration count.
fn buflist_add(filename: Option<&CStr>, flags: i32) -> i32 {
    use reovim_base::typed_refs::LiveBuffer;
    let buf = buflist_new(filename, None, 0, flags);
    // SAFETY: `buf` is null or a live `buf_T*` returned by `buflist_new` on the main thread.
    unsafe { LiveBuffer::from_raw(buf) }.map_or(0, LiveBuffer::number)
}
export!(cstr_opt reovim_buflist_add, buflist_add, (flags: i32) -> i32);
fn buf_contents_changed(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
    use reovim_base::typed_refs::{LiveExarg, buf, exarg};
    let Some(live_buf) = live_buf else {
        return true;
    };
    // SAFETY: `live_buf` is a live `buf_T` on the editor main thread.
    unsafe {
        let new_buffer = buflist_new(None, None, 1, crate::value::window::DUMMY_CREATION_FLAGS);
        if new_buffer.is_null() {
            return true;
        }
        let mut args = [0usize; 128];
        let args: *mut c_void = args.as_mut_ptr().cast();
        eval_retired::reovim_buffer_prepare_read_arguments(args.cast(), live_buf.as_ptr());
        let mut context = [0usize; 16];
        let context = context.as_mut_ptr().cast();
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(context, new_buffer);
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut different = true;
        let full_ptr = live_buf.read(buf::FULL_NAME);
        let fname_ptr = live_buf.read(buf::FNAME);
        if eval_retired::reovim_buffer_open_memline(*super::host::current_buf()) == 1
            && super::host::read_comparison_file(
                (!full_ptr.is_null()).then(|| CStr::from_ptr(full_ptr.cast())),
                (!fname_ptr.is_null()).then(|| CStr::from_ptr(fname_ptr.cast())),
                LiveExarg::from_raw(args),
            ) == 1
            && super::host::curbuf_live()
                .is_some_and(|cur| live_buf.line_count() == cur.line_count())
        {
            different = false;
            let mut line = 1;
            while super::host::curbuf_live().is_some_and(|cur| line <= cur.line_count()) {
                let original = eval_retired::reovim_buffer_get_line(live_buf.as_ptr(), line);
                let current =
                    eval_retired::reovim_buffer_get_line(*super::host::current_buf(), line);
                // Both native pointers are obtained before creating borrowed views.
                if CStr::from_ptr(original.cast()).to_bytes()
                    != CStr::from_ptr(current.cast()).to_bytes()
                {
                    different = true;
                    break;
                }
                line += 1;
            }
        }
        if let Some(eap) = LiveExarg::from_raw(args) {
            crate::allocation::xfree(eap.read(exarg::COMMAND_NAME).cast());
        }
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(context);
        if *super::host::current_buf() != new_buffer {
            wipe_buffer(
                reovim_base::typed_refs::LiveBufferMut::from_raw(new_buffer),
                false,
            );
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        different
    }
}
export!(live_buf reovim_buf_contents_changed,buf_contents_changed,()->bool);

// The native polling callback can set the interruption flag.
#[allow(clippy::while_immutable_condition)]
fn do_bufdel(
    command: i32,
    argument: Option<&CStr>,
    address_count: i32,
    first_number: i32,
    last_number: i32,
    force: i32,
) -> *mut u8 {
    // SAFETY: Runs buffer deletion loop against editor globals on the editor main thread.
    unsafe {
        let flags = if force != 0 {
            crate::value::window::FORCE_BUFFER_FLAG
        } else {
            0
        };
        if address_count == 0 {
            do_buffer_ext(
                command,
                super::BUFFER_CURRENT_START,
                super::BUFFER_FORWARD,
                0,
                flags,
            );
            return ptr::null_mut();
        }
        let arg_cstr = argument.unwrap_or(c"");
        let mut number = if address_count == 2 {
            if !arg_cstr.to_bytes().is_empty() {
                return super::host::buffer_trailing_error(arg_cstr);
            }
            first_number
        } else {
            last_number
        };
        let mut arg_bytes = arg_cstr.to_bytes_with_nul();
        let mut current_last = 0;
        let mut deleted = 0;
        while !*super::host::buffer_interrupt() {
            // Deleting the current buffer first could load the next one only to delete it again.
            if super::host::curbuf_live().is_some_and(|b| number == b.number()) {
                current_last = number;
            } else if do_buffer_ext(
                command,
                super::BUFFER_FIRST_START,
                super::BUFFER_FORWARD,
                number,
                flags,
            ) == 1
            {
                deleted += 1;
            }
            if address_count == 2 {
                number += 1;
                if number > last_number {
                    break;
                }
            } else {
                let ws = arg_bytes
                    .iter()
                    .take_while(|&&b| matches!(b, b' ' | b'\t'))
                    .count();
                arg_bytes = &arg_bytes[ws..];
                if arg_bytes[0] == 0 {
                    break;
                }
                if !arg_bytes[0].is_ascii_digit() {
                    let arg_ptr = arg_bytes.as_ptr().cast_mut();
                    let end = crate::text::reovim_text_skip_escaped(arg_ptr);
                    let consumed = (end as usize).saturating_sub(arg_ptr as usize);
                    number = buflist_findpat(
                        &arg_bytes[..consumed],
                        command == super::WIPE_ACTION,
                        false,
                        false,
                    );
                    if number < 0 {
                        break;
                    }
                    arg_bytes = &arg_bytes[consumed..];
                } else {
                    let (val, consumed) = reovim_base::text::getdigits_i32_bytes(
                        &arg_bytes[..arg_bytes.len() - 1],
                        false,
                        0,
                    );
                    number = val;
                    arg_bytes = &arg_bytes[consumed..];
                }
            }
            super::host::buffer_poll();
        }
        if !*super::host::buffer_interrupt()
            && current_last != 0
            && do_buffer_ext(
                command,
                super::BUFFER_FIRST_START,
                super::BUFFER_FORWARD,
                current_last,
                flags,
            ) == 1
        {
            deleted += 1;
        }
        if deleted == 0 {
            super::host::buffer_delete_error(
                core::slice::from_raw_parts_mut(super::IO_BUFFER, 1024),
                command,
            );
            super::IO_BUFFER
        } else {
            if i64::from(deleted) >= *super::BUFFER_REPORT {
                super::host::buffer_delete_report(command, deleted);
            }
            ptr::null_mut()
        }
    }
}
export!(do_bufdel reovim_do_bufdel, do_bufdel);

fn open_buffer(
    stdin: bool,
    live_args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    mut flags: i32,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveMemfileMut, buf, memfile, win};
    // SAFETY: Opens `curbuf` on the editor main thread with valid `live_args`.
    unsafe {
        let mut status = 1;
        let old_width = super::host::curbuf_live().map_or(0, |b| b.read(buf::TEXTWIDTH));
        let silent = super::host::fileinfo_silent();
        if let Some(mut cur_buf) = super::host::curbuf_live_mut()
            && reovim_base::editor_globals::readonlymode()
            && !cur_buf.read(buf::FULL_NAME).is_null()
            && cur_buf.read(buf::FLAGS) & super::BUFFER_NEVERLOADED_FLAG != 0
        {
            cur_buf.write(buf::READONLY, 1);
        }
        if eval_retired::reovim_buffer_open_memline(*super::host::current_buf()) == 0 {
            close_buffer(None, super::host::curbuf_live_mut(), 0, false, false);
            *super::host::current_buf() = ptr::null_mut();
            let mut buffer = LiveBuffer::from_raw(*super::host::first_buffer());
            while let Some(live_buf) = buffer {
                if !live_buf.read(buf::MEMFILE).is_null() {
                    *super::host::current_buf() = live_buf.as_ptr();
                    break;
                }
                buffer = live_buf.next();
            }
            if (*super::host::current_buf()).is_null() {
                eval_retired::reovim_buffer_allocation_error(true);
            }
            eval_retired::reovim_buffer_allocation_error(false);
            enter_buffer(super::host::curbuf_live());
            if old_width != super::host::curbuf_live().map_or(0, |b| b.read(buf::TEXTWIDTH)) {
                check_colorcolumn(None, LiveWindowMut::from_raw(*super::host::current_win()));
            }
            return 0;
        }
        if let Some(mut mf) =
            super::host::curbuf_live().and_then(|b| LiveMemfileMut::from_raw(b.read(buf::MEMFILE)))
        {
            mf.write(memfile::DIRTY, crate::value::window::MEMFILE_DIRTY_NOSYNC);
        }
        let reference = {
            let cur_buf = super::host::curbuf_live().expect("live curbuf");
            BufferRef {
                buffer: cur_buf.as_ptr(),
                number: cur_buf.number(),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            }
        };
        if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
            cur_buf.write(buf::MODIFIED_WAS_SET, false);
        }
        if let Some(mut cur_win) = super::host::curwin_live_mut() {
            cur_win.write(win::VALID, 0);
        }
        let cur_bt =
            super::host::curbuf_live().map_or(&[][..], |b| b.read_cstr_bytes(buf::BUFTYPE));
        if buftype_has_no_fileread(cur_bt) {
            flags |= crate::value::window::BUFFER_READ_NOFILE;
        }
        let mut fifo = false;
        let cur_full_name =
            super::host::curbuf_live().map_or(ptr::null_mut(), |b| b.read(buf::FULL_NAME));
        if !cur_full_name.is_null() {
            #[cfg(unix)]
            let saved_binary = super::host::curbuf_live().map_or(0, |b| b.read(buf::BINARY));
            #[cfg(unix)]
            {
                fifo = super::host::buffer_is_fifo(Some(CStr::from_ptr(cur_full_name.cast())));
                if fifo && let Some(mut cur_buf) = super::host::curbuf_live_mut() {
                    cur_buf.write(buf::BINARY, 1);
                }
            }
            let cur_fname =
                super::host::curbuf_live().map_or(ptr::null_mut(), |b| b.read(buf::FNAME));
            status = super::host::read_open_file(
                Some(CStr::from_ptr(cur_full_name.cast())),
                (!cur_fname.is_null()).then(|| CStr::from_ptr(cur_fname.cast())),
                live_args,
                flags | super::BUFFER_READ_NEW | if fifo { super::BUFFER_READ_FIFO } else { 0 },
                silent,
            );
            #[cfg(unix)]
            if fifo {
                if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
                    cur_buf.write(buf::BINARY, saved_binary);
                }
                if status == 1 {
                    status = read_buffer(false, live_args, flags);
                }
            }
            if super::host::curbuf_live().is_some_and(|b| b.read(buf::HELP)) {
                eval_retired::get_local_additions();
            }
        } else if stdin {
            let saved_binary = super::host::curbuf_live().map_or(0, |b| b.read(buf::BINARY));
            if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
                cur_buf.write(buf::BINARY, 1);
            }
            status = super::host::read_open_file(
                None,
                None,
                None,
                flags | (super::BUFFER_READ_NEW + super::BUFFER_READ_STDIN),
                silent,
            );
            if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
                cur_buf.write(buf::BINARY, saved_binary);
            }
            if status == 1 {
                status = read_buffer(true, live_args, flags);
            }
        }
        if let Some(mut mf) =
            super::host::curbuf_live().and_then(|b| LiveMemfileMut::from_raw(b.read(buf::MEMFILE)))
            && mf.read(memfile::DIRTY) == crate::value::window::MEMFILE_DIRTY_NOSYNC
        {
            mf.write(memfile::DIRTY, crate::value::window::MEMFILE_DIRTY_YES);
        }
        if super::host::curbuf_live()
            .is_some_and(|b| b.read(buf::FLAGS) & super::BUFFER_NEVERLOADED_FLAG != 0)
        {
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(
                *super::host::current_buf(),
                false,
            );
            super::host::buffer_parse_cino(*super::host::current_buf());
        }
        if (*super::host::buffer_interrupt()
            && core::ffi::CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                .to_bytes()
                .contains(&b'i'))
            || super::host::curbuf_live().is_some_and(|b| b.read(buf::MODIFIED_WAS_SET))
            || (super::host::script_aborting()
                && core::ffi::CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'i'))
        {
            super::host::mark_buffer_changed(*super::host::current_buf());
        } else if status != 0 && !stdin && !fifo {
            super::host::unchanged_buffer_full(*super::host::current_buf(), false, true);
        }
        super::host::buffer_save_ff(*super::host::current_buf());
        if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
            let tick = (*cur_buf.field_ptr(buf::TICK_VALUE).cast::<Value>())
                .data
                .number;
            cur_buf.write(buf::LAST_TICK, tick);
            cur_buf.write(buf::LAST_INSERT_TICK, tick);
            cur_buf.write(buf::LAST_POPUP_TICK, tick);
            if super::host::script_aborting() {
                let bflags = cur_buf.read(buf::FLAGS);
                cur_buf.write(buf::FLAGS, bflags | super::READ_ERROR_FLAG);
            }
        }
        super::host::update_all_folds(*super::host::current_win());
        if let Some(mut cur_win) = super::host::curwin_live_mut()
            && cur_win.read(win::VALID) & super::BUFFER_VALID_TOPLINE == 0
        {
            cur_win.write(win::TOPLINE, 1);
            cur_win.write(win::TOPFILL, 0);
        }
        if let Some(cb) = super::host::curbuf_live() {
            super::host::buffer_event_retval(super::EVENT_BUFENTER, cb, &mut status);
        }
        if status == 0 {
            return status;
        }
        if bufref_valid(&reference)
            && LiveBuffer::from_raw(reference.buffer)
                .is_some_and(|b| !b.read(buf::MEMFILE).is_null())
        {
            let mut context = [0usize; 16];
            crate::value::window::eval_retired::reovim_buffer_prep_buffer(
                context.as_mut_ptr().cast(),
                reference.buffer,
            );
            do_modelines(0);
            if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
                let bflags = cur_buf.read(buf::FLAGS);
                cur_buf.write(
                    buf::FLAGS,
                    bflags
                        & !(crate::value::window::BUFFER_CHECK_READONLY_FLAG
                            | super::BUFFER_NEVERLOADED_FLAG),
                );
            }
            if flags & super::BUFFER_READ_NOWINENTER == 0
                && let Some(cb) = super::host::curbuf_live()
            {
                super::host::buffer_event_retval(super::EVENT_BUFWINENTER, cb, &mut status);
            }
            crate::value::window::eval_retired::reovim_buffer_restore_buffer(
                context.as_mut_ptr().cast(),
            );
        }
        status
    }
}
export!(bool_live_exarg reovim_open_buffer, open_buffer);

pub(super) fn buflist_new(
    full_cstr: Option<&CStr>,
    short_cstr: Option<&CStr>,
    line: i32,
    flags: i32,
) -> *mut c_void {
    use reovim_base::typed_refs::{LiveBufferMut, LiveWinInfoMut, buf, wininfo};
    let mut full: *mut u8 = full_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let mut short: *mut u8 = short_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: Creates or finds a `buf_T*` on the editor main thread.
    unsafe {
        fname_expand(
            super::host::curbuf_live(),
            Some(&mut full),
            Some(&mut short),
        );
        let mut id = BufferFileId::default();
        let id_ptr: *mut c_void = (&mut id as *mut BufferFileId).cast();
        let valid = !short.is_null() && super::host::file_id(short, id_ptr.cast());
        if !full.is_null()
            && flags & (crate::value::window::DUMMY_BUFFER_CREATION_FLAG | super::NEW_BUFFER_FLAG)
                == 0
            && let Some(mut existing) = LiveBufferMut::from_raw(buflist_findname_file_id(
                Some(CStr::from_ptr(full.cast())),
                Some(&id),
                valid,
            ))
        {
            crate::allocation::xfree(full.cast());
            if line != 0 {
                let win_mut = if flags & super::NO_WINDOW_CREATION_FLAG != 0 {
                    None
                } else {
                    LiveWindowMut::from_raw(*super::host::current_win())
                };
                buflist_setfpos(
                    LiveBufferMut::from_raw(existing.as_ptr()),
                    win_mut,
                    line,
                    0,
                    false,
                );
            }
            if flags & super::NO_OPTIONS_CREATION_FLAG == 0 {
                super::host::copy_buffer_options_flags(existing.as_ptr(), 0);
            }
            if flags & super::LISTED_BUFFER_CREATION_FLAG != 0 && existing.read(buf::LISTED) == 0 {
                existing.write(buf::LISTED, 1);
                let reference = BufferRef {
                    buffer: existing.as_ptr(),
                    number: existing.read(buf::NUMBER),
                    free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
                };
                if flags & crate::value::window::DUMMY_BUFFER_CREATION_FLAG == 0
                    && crate::value::window::eval_retired::reovim_buffer_apply_event(
                        super::EVENT_BUFADD,
                        ptr::null_mut(),
                        existing.as_ptr(),
                    )
                    && !bufref_valid(&reference)
                {
                    return ptr::null_mut();
                }
            }
            return existing.as_ptr();
        }
        let mut buffer = ptr::null_mut();
        if flags & super::CURRENT_BUFFER_CREATION_FLAG != 0 && curbuf_reusable() {
            let cur_buf = super::host::curbuf_live().expect("reusable curbuf");
            buffer = cur_buf.as_ptr();
            let reference = BufferRef {
                buffer,
                number: cur_buf.number(),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            };
            trigger_undo_ftplugin(
                LiveBufferMut::from_raw(buffer),
                LiveWindowMut::from_raw(*super::host::current_win()),
            );
            buf_freeall(LiveBufferMut::from_raw(buffer), 3);
            if super::host::script_aborting() {
                crate::allocation::xfree(full.cast());
                return ptr::null_mut();
            }
            if !bufref_valid(&reference) {
                buffer = ptr::null_mut();
            }
        }
        if buffer != *super::host::current_buf() || (*super::host::current_buf()).is_null() {
            buffer = crate::allocation::xcalloc(1, super::BUFFER_OBJECT_SIZE);
            let mut new_buf = LiveBufferMut::from_raw(buffer).expect("allocated buffer");
            let variables = reovim_tv_dict_alloc();
            new_buf.write(buf::VARS, variables.cast());
            super::host::init_vars(&mut *variables, &mut new_buf, buf::SCOPE_VARIABLE);
            super::host::init_changedtick(new_buf.as_ptr());
        }
        let mut live_buf = LiveBufferMut::from_raw(buffer).expect("live buffer");
        if !full.is_null() {
            live_buf.write(buf::FULL_NAME, full);
            live_buf.write(buf::SFNAME, crate::allocation::reovim_xstrdup(short));
        }
        clear_wininfo(reovim_base::typed_refs::LiveBufferMut::from_raw(
            live_buf.as_ptr(),
        ));
        let raw_info = crate::allocation::xcalloc(1, super::INFO_SIZE);
        let mut info = LiveWinInfoMut::from_raw(raw_info).expect("allocated wininfo");
        eval_retired::reovim_buffer_history_push(&mut live_buf);
        *live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>() = info.as_ptr();
        if live_buf.as_ptr() == *super::host::current_buf() {
            free_buffer_stuff(
                reovim_base::typed_refs::LiveBufferMut::from_raw(live_buf.as_ptr()),
                2,
            );
            live_buf.write(buf::OPTIONS_INITIALIZED, false);
            super::host::copy_buffer_options_flags(
                live_buf.as_ptr(),
                super::COPY_OPTIONS_ENTER_FLAG,
            );
            let km = live_buf.read(buf::KEYMAP_STATE);
            live_buf.write(buf::KEYMAP_STATE, km | super::KEYMAP_INIT_FLAG);
        } else {
            live_buf.write(buf::NEXT, ptr::null_mut());
            if (*super::host::first_buffer()).is_null() {
                live_buf.write(buf::PREV, ptr::null_mut());
                *super::host::first_buffer() = live_buf.as_ptr();
            } else {
                if let Some(mut last_buf) = LiveBufferMut::from_raw(*super::LAST_BUFFER) {
                    last_buf.write(buf::NEXT, live_buf.as_ptr());
                }
                live_buf.write(buf::PREV, *super::LAST_BUFFER);
            }
            *super::LAST_BUFFER = live_buf.as_ptr();
            let next = crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_next_number();
            let number = *next;
            live_buf.write(buf::NUMBER, number);
            *next = number.wrapping_add(1);
            crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_register(live_buf.as_ptr(), number);
            if *next < 0 {
                super::host::buffer_number_overflow();
                *next = 1;
            }
            super::host::copy_buffer_options_flags(
                live_buf.as_ptr(),
                super::COPY_OPTIONS_ALWAYS_FLAG,
            );
        }
        let mut info_mark = super::host::default_fmark_value();
        info_mark.position.line = line;
        *info
            .field_ptr(wininfo::MARK)
            .cast::<crate::value::abi_types::Mark>() = info_mark;
        info.write(wininfo::WINDOW, *super::host::current_win());
        crate::hashtab::reovim_hash_init(live_buf.field_ptr(buf::KEYWORDS).cast());
        crate::hashtab::reovim_hash_init(live_buf.field_ptr(buf::KEYWORDS_IGNORE_CASE).cast());
        let sfname = live_buf.read(buf::SFNAME);
        live_buf.write(buf::FNAME, sfname);
        live_buf.write(buf::FILE_ID_VALID, valid);
        if valid {
            *live_buf.field_ptr(buf::FILE_ID).cast::<BufferFileId>() = id;
        }
        live_buf.write(buf::UNDO_SYNCED, true);
        let mut bflags =
            crate::value::window::BUFFER_CHECK_READONLY_FLAG | super::BUFFER_NEVERLOADED_FLAG;
        if flags & crate::value::window::DUMMY_BUFFER_CREATION_FLAG != 0 {
            bflags |= crate::value::window::DUMMY_BUFFER_FLAG;
        }
        live_buf.write(buf::FLAGS, bflags);
        buf_clear_file(reovim_base::typed_refs::LiveBufferMut::from_raw(
            live_buf.as_ptr(),
        ));
        super::host::clear_all_buffer_marks(live_buf.as_ref());
        super::host::check_mark_names(live_buf.as_ptr());
        live_buf.write(
            buf::LISTED,
            i32::from(flags & super::LISTED_BUFFER_CREATION_FLAG != 0),
        );
        for (items_f, size_f, cap_f) in [
            (
                buf::UPDATE_CHANNELS_ITEMS,
                buf::UPDATE_CHANNELS_SIZE,
                buf::UPDATE_CHANNELS_CAPACITY,
            ),
            (
                buf::UPDATE_CALLBACKS_ITEMS,
                buf::UPDATE_CALLBACKS_SIZE,
                buf::UPDATE_CALLBACKS_CAPACITY,
            ),
        ] {
            crate::allocation::xfree(live_buf.read(items_f));
            live_buf.write(items_f, ptr::null_mut());
            live_buf.write(size_f, 0);
            live_buf.write(cap_f, 0);
        }
        if flags & crate::value::window::DUMMY_BUFFER_CREATION_FLAG == 0 {
            let reference = BufferRef {
                buffer: live_buf.as_ptr(),
                number: live_buf.read(buf::NUMBER),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            };
            if crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFNEW,
                ptr::null_mut(),
                live_buf.as_ptr(),
            ) && !bufref_valid(&reference)
            {
                return ptr::null_mut();
            }
            if flags & super::LISTED_BUFFER_CREATION_FLAG != 0
                && crate::value::window::eval_retired::reovim_buffer_apply_event(
                    super::EVENT_BUFADD,
                    ptr::null_mut(),
                    live_buf.as_ptr(),
                )
                && !bufref_valid(&reference)
            {
                return ptr::null_mut();
            }
            if super::host::script_aborting() {
                return ptr::null_mut();
            }
        }
        (*live_buf.field_ptr(buf::PROMPT_CALLBACK).cast::<Callback>()).kind =
            super::CALLBACK_NONE_KIND;
        (*live_buf.field_ptr(buf::PROMPT_INTERRUPT).cast::<Callback>()).kind =
            super::CALLBACK_NONE_KIND;
        live_buf.write(buf::PROMPT_TEXT, ptr::null_mut());
        let mut prompt_mark = super::host::default_fmark_value();
        prompt_mark.position.line = 0;
        prompt_mark.position.col = 2;
        *live_buf
            .field_ptr(buf::PROMPT_MARK)
            .cast::<crate::value::abi_types::Mark>() = prompt_mark;
        live_buf.write(buf::PROMPT_APPEND, true);
        live_buf.as_ptr()
    }
}
export!(cstr_pair reovim_buflist_new, buflist_new, (line: i32, flags: i32) -> *mut c_void);

/// Pure Safe Rust resolution of `(unload, delete, wipe)` flags for `close_buffer`.
#[inline]
fn resolve_close_buffer_actions(
    action: i32,
    has_terminal: bool,
    bufhidden_first: u8,
) -> (bool, bool, bool) {
    let mut unload = action != 0;
    let mut delete = action == super::DELETE_BUFFER_ACTION || action == super::WIPE_ACTION;
    let mut wipe = action == super::WIPE_ACTION;
    if !has_terminal {
        match bufhidden_first {
            b'd' => {
                delete = true;
                unload = true;
            }
            b'w' => {
                delete = true;
                unload = true;
                wipe = true;
            }
            b'u' => {
                unload = true;
            }
            _ => {}
        }
    } else if unload || delete || wipe {
        unload = true;
        delete = true;
        wipe = true;
    }
    (unload, delete, wipe)
}

fn close_buffer(
    live_win_arg: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    live_buf: Option<reovim_base::typed_refs::LiveBufferMut<'_>>,
    action: i32,
    abort_if_last: bool,
    ignore_abort: bool,
) -> bool {
    use reovim_base::typed_refs::{
        LiveBufferMut, LiveTabpage, LiveWindow, LiveWindowMut, buf, win,
    };
    let Some(mut live_buf) = live_buf else {
        return false;
    };
    let window = live_win_arg.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    // SAFETY: `live_buf` and optional `live_win_arg` are live pointers on the editor main thread.
    unsafe {
        let was_current_window =
            super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER) == live_buf.as_ptr());
        let original_window = *super::host::current_win();
        let original_tab = *super::host::current_tab();
        crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_check_current();
        let has_terminal = !live_buf.read(buf::TERMINAL).is_null();
        let bufhidden_first = *live_buf.read(buf::HIDDEN);
        let (unload, mut delete, wipe) =
            resolve_close_buffer_actions(action, has_terminal, bufhidden_first);
        if (delete || wipe) && !can_unload_buffer(Some(live_buf.as_ref())) {
            return false;
        }
        if let Some(live_win) = LiveWindow::from_raw(window)
            && win_valid_any_tab(window)
        {
            if live_buf.read(buf::WINDOWS) == 1 {
                super::host::buffer_set_last_cursor(window);
            }
            let cursor = live_win.read(win::CURSOR);
            buflist_setfpos(
                LiveBufferMut::from_raw(live_buf.as_ptr()),
                LiveWindowMut::from_raw(window),
                if cursor.line == 1 { 0 } else { cursor.line },
                cursor.col,
                true,
            );
        }
        let reference = BufferRef {
            buffer: live_buf.as_ptr(),
            number: live_buf.read(buf::NUMBER),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if live_buf.read(buf::WINDOWS) == 1 {
            live_buf.write(buf::LOCKED, live_buf.read(buf::LOCKED) + 1);
            live_buf.write(buf::SPLIT_LOCK, live_buf.read(buf::SPLIT_LOCK) + 1);
            if crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFWINLEAVE,
                live_buf.read(buf::FNAME),
                live_buf.as_ptr(),
            ) && !bufref_valid(&reference)
            {
                super::host::buffer_autocommand_abort();
                return false;
            }
            live_buf.write(buf::LOCKED, live_buf.read(buf::LOCKED) - 1);
            live_buf.write(buf::SPLIT_LOCK, live_buf.read(buf::SPLIT_LOCK) - 1);
            if abort_if_last && !window.is_null() && one_window(window, ptr::null_mut()) {
                super::host::buffer_autocommand_abort();
                return false;
            }
            if !unload {
                live_buf.write(buf::LOCKED, live_buf.read(buf::LOCKED) + 1);
                live_buf.write(buf::SPLIT_LOCK, live_buf.read(buf::SPLIT_LOCK) + 1);
                if crate::value::window::eval_retired::reovim_buffer_apply_event(
                    super::EVENT_BUFHIDDEN,
                    live_buf.read(buf::FNAME),
                    live_buf.as_ptr(),
                ) && !bufref_valid(&reference)
                {
                    super::host::buffer_autocommand_abort();
                    return false;
                }
                live_buf.write(buf::LOCKED, live_buf.read(buf::LOCKED) - 1);
                live_buf.write(buf::SPLIT_LOCK, live_buf.read(buf::SPLIT_LOCK) - 1);
                if abort_if_last && !window.is_null() && one_window(window, ptr::null_mut()) {
                    super::host::buffer_autocommand_abort();
                    return false;
                }
            }
            if !ignore_abort && super::host::script_aborting() {
                return false;
            }
        }
        if was_current_window
            && *super::host::current_win() != original_window
            && win_valid_any_tab(original_window)
        {
            crate::value::window::eval_retired::reovim_window_block(true);
            goto_tabpage_win(LiveTabpage::from_raw(original_tab), original_window);
            crate::value::window::eval_retired::reovim_window_block(false);
        }
        let original_windows = live_buf.read(buf::WINDOWS);
        if original_windows > 0 {
            live_buf.write(buf::WINDOWS, original_windows - 1);
        }
        if eval_retired::diffopt_hiddenoff() && !unload && live_buf.read(buf::WINDOWS) == 0 {
            super::host::delete_buffer_diff(live_buf.as_ref());
        }
        if live_buf.read(buf::WINDOWS) > 0 || !unload {
            return true;
        }
        if live_buf.read(buf::FULL_NAME).is_null() {
            delete = true;
        }
        let was_current_buffer = live_buf.as_ptr() == *super::host::current_buf();
        if was_current_buffer
            && *super::host::visual_active()
            && eval_retired::reovim_buffer_may_end_visual()
        {
            crate::value::window::eval_retired::end_visual_mode();
        }
        live_buf.write(buf::WINDOWS, original_windows);
        buf_freeall(
            LiveBufferMut::from_raw(live_buf.as_ptr()),
            i32::from(delete) + 2 * i32::from(wipe) + 8 * i32::from(ignore_abort),
        );
        if !bufref_valid(&reference) || (!ignore_abort && super::host::script_aborting()) {
            return false;
        }
        if live_buf.as_ptr() == *super::host::current_buf() && !was_current_buffer {
            return false;
        }
        let clear_window_buffer = LiveWindow::from_raw(window)
            .is_some_and(|w| win_valid_any_tab(window) && w.read(win::BUFFER) == live_buf.as_ptr());
        let cur_windows = live_buf.read(buf::WINDOWS);
        if original_windows > 0 && cur_windows > 0 {
            live_buf.write(buf::WINDOWS, cur_windows - 1);
        }
        if wipe
            && live_buf.read(buf::WINDOWS) <= 0
            && (!live_buf.read(buf::PREV).is_null()
                || !live_buf.read(buf::NEXT).is_null()
                || !eval_retired::reovim_buffer_may_end_visual())
        {
            if clear_window_buffer && let Some(mut w) = LiveWindowMut::from_raw(window) {
                w.write(win::BUFFER, ptr::null_mut());
            }
            let buf_nr = live_buf.read(buf::NUMBER);
            let mut tab = LiveTabpage::from_raw(*super::host::first_tab());
            while let Some(live_tab) = tab {
                let mut other_window = first_win_of_tab(live_tab);
                while let Some(ow) = other_window {
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_forget_file(ow.as_ptr(), buf_nr);
                    other_window = ow.next();
                }
                tab = live_tab.next();
            }
            let short = live_buf.read(buf::SFNAME);
            let full = live_buf.read(buf::FULL_NAME);
            if short != full {
                crate::allocation::xfree(short.cast());
            }
            live_buf.write(buf::SFNAME, ptr::null_mut());
            crate::allocation::xfree(full.cast());
            live_buf.write(buf::FULL_NAME, ptr::null_mut());
            let previous = live_buf.read(buf::PREV);
            let next = live_buf.read(buf::NEXT);
            if let Some(mut prev_buf) = LiveBufferMut::from_raw(previous) {
                prev_buf.write(buf::NEXT, next);
            } else {
                *super::host::first_buffer() = next;
            }
            if let Some(mut next_buf) = LiveBufferMut::from_raw(next) {
                next_buf.write(buf::PREV, previous);
            } else {
                *super::LAST_BUFFER = previous;
            }
            free_buffer(Some(live_buf));
        } else {
            if delete {
                free_buffer_stuff(
                    reovim_base::typed_refs::LiveBufferMut::from_raw(live_buf.as_ptr()),
                    3,
                );
                live_buf.write(
                    buf::FLAGS,
                    crate::value::window::BUFFER_CHECK_READONLY_FLAG
                        | super::BUFFER_NEVERLOADED_FLAG,
                );
                live_buf.write(buf::OPTIONS_INITIALIZED, false);
            }
            buf_clear_file(reovim_base::typed_refs::LiveBufferMut::from_raw(
                live_buf.as_ptr(),
            ));
            if clear_window_buffer && let Some(mut w) = LiveWindowMut::from_raw(window) {
                w.write(win::BUFFER, ptr::null_mut());
            }
            if delete {
                live_buf.write(buf::LISTED, 0);
            }
        }
        true
    }
}
export!(live_win_buf_mut reovim_close_buffer, close_buffer, (action: i32, abort_if_last: bool, ignore_abort: bool) -> bool);

fn maketitle() {
    // SAFETY: Formats and updates the editor window title/icon using live globals on the main thread.
    unsafe {
        if !super::host::title_redrawing() {
            reovim_base::editor_globals::set_need_maketitle(1);
            return;
        }
        reovim_base::editor_globals::set_need_maketitle(0);
        let previous_title =
            crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_last_title_value(false);
        let previous_icon =
            crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_last_title_value(true);
        if *super::TITLE_ENABLED == 0
            && *super::ICON_ENABLED == 0
            && (*previous_title).is_null()
            && (*previous_icon).is_null()
        {
            return;
        }
        let mut buffer = [0u8; 1025];
        let output = buffer.as_mut_ptr();
        let mut title = ptr::null_mut();
        if *super::TITLE_ENABLED != 0 {
            let width = if *super::TITLE_LENGTH > 0 {
                ((*super::TITLE_LENGTH * i64::from(*super::host::columns()) / 100) as i32).max(10)
            } else {
                0
            };
            let format = *super::TITLE_FORMAT;
            let output_slice = core::slice::from_raw_parts_mut(output, 1025);
            if *format != 0 {
                if reovim_base::editor_globals::stl_syntax() & super::STATUSLINE_IN_TITLE != 0 {
                    if let Some(cur_win) = super::host::curwin_live() {
                        super::host::build_title(
                            cur_win,
                            output_slice,
                            CStr::from_ptr(format.cast()),
                            false,
                            width,
                        );
                    }
                    title = output;
                } else {
                    title = format;
                }
            } else {
                if let Some(cur_win) = super::host::curwin_live() {
                    super::host::build_title(
                        cur_win,
                        output_slice,
                        c"%t%( %M%)%( (%{expand('%:p:~:h')})%)%a - Nvim",
                        false,
                        width,
                    );
                }
                title = output;
            }
        }
        let title_cstr = (!title.is_null()).then(|| CStr::from_ptr(title.cast()));
        let mut must_set = value_change(title_cstr, previous_title.as_mut());
        let mut icon = ptr::null_mut();
        if *super::ICON_ENABLED != 0 {
            icon = output;
            let format = *super::ICON_FORMAT;
            if *format != 0 {
                if reovim_base::editor_globals::stl_syntax() & super::STATUSLINE_IN_ICON != 0 {
                    if let Some(cur_win) = super::host::curwin_live() {
                        let output_slice = core::slice::from_raw_parts_mut(output, 1025);
                        super::host::build_title(
                            cur_win,
                            output_slice,
                            CStr::from_ptr(format.cast()),
                            true,
                            0,
                        );
                    }
                } else {
                    icon = format;
                }
            } else {
                let mut name = buf_spname(super::host::curbuf_live());
                if name.is_null() {
                    let full = super::host::curbuf_live().map_or(ptr::null_mut(), |b| {
                        b.read(reovim_base::typed_refs::buf::FULL_NAME)
                    });
                    name = super::host::title_path_tail(full);
                }
                let name_bytes = CStr::from_ptr(name.cast()).to_bytes_with_nul();
                let length = name_bytes.len() - 1;
                let tail_bytes = if length > 100 {
                    let offset = length - 100;
                    let end = crate::text_unicode::reovim_text_cp_bounds(
                        name_bytes.as_ptr(),
                        name_bytes[offset..].as_ptr(),
                        i32::MAX,
                    )
                    .end_off;
                    &name_bytes[offset + end as usize..]
                } else {
                    name_bytes
                };
                core::slice::from_raw_parts_mut(output, tail_bytes.len())
                    .copy_from_slice(tail_bytes);
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_trans_characters(output, 1025);
            }
        }
        let icon_cstr = (!icon.is_null()).then(|| CStr::from_ptr(icon.cast()));
        must_set |= value_change(icon_cstr, previous_icon.as_mut());
        if must_set {
            super::host::reset_title();
        }
    }
}
export!(safe reovim_maketitle,maketitle,()->());

fn ex_buffer_all(eap: Option<reovim_base::typed_refs::LiveExarg<'_>>) {
    use reovim_base::typed_refs::{LiveWindow, buf, exarg, win};
    let Some(eap) = eap else {
        return;
    };
    // SAFETY: `eap` is a live `exarg_T` on the editor main thread.
    unsafe {
        let mut split_status = 1;
        let mut open_windows = 0;
        let had_tab = *super::host::tab_modifier();
        let count = if eap.read(exarg::ADDRESS_COUNT) == 0 {
            9999
        } else {
            eap.read(exarg::LAST_LINE)
        };
        let command = eap.read(exarg::COMMAND_ID);
        let all = command != super::UNHIDE_COMMAND && command != super::SPLIT_UNHIDE_COMMAND;
        crate::value::window::eval_retired::reset_VIsual_and_resel();
        super::host::set_jumpmark();
        if had_tab > 0 {
            goto_tabpage_tp(super::host::firsttab_live(), true, true);
        }
        loop {
            let mut next_tab = super::host::curtab_live()
                .and_then(|t| t.next())
                .map_or(ptr::null_mut(), |t| t.as_ptr());
            let mut window = if LiveWindow::from_raw(*super::host::last_win())
                .is_some_and(LiveWindow::is_floating)
            {
                *super::host::last_win()
            } else {
                *super::host::first_win()
            };
            while let Some(live_win) = LiveWindow::from_raw(window) {
                let mut next_window = if live_win.is_floating() {
                    let previous = live_win.prev();
                    if previous.is_some_and(LiveWindow::is_floating) {
                        previous.map_or(ptr::null_mut(), LiveWindow::as_ptr)
                    } else {
                        *super::host::first_win()
                    }
                } else {
                    match live_win.next() {
                        Some(next) if !next.is_floating() => next.as_ptr(),
                        _ => ptr::null_mut(),
                    }
                };
                let live_buf = live_win.buffer().expect("window buffer");
                let incomplete = if *super::host::split_modifiers()
                    & crate::value::window::SPLIT_VERTICAL
                    != 0
                {
                    i64::from(
                        live_win.read(win::HEIGHT)
                            + live_win.read(win::HSEP)
                            + live_win.read(win::STATUS_HEIGHT),
                    ) < i64::from(*super::host::rows())
                        - *super::host::command_height()
                        - i64::from(tabline_height())
                        - i64::from(global_stl_height())
                } else {
                    live_win.read(win::WIDTH) != *super::host::columns()
                };
                if (live_buf.read(buf::WINDOWS) > 1
                    || live_win.is_floating()
                    || incomplete
                    || (had_tab > 0 && window != *super::host::first_win()))
                    && *super::host::first_win() != *super::host::last_win()
                    && !live_win.read(win::LOCKED)
                    && live_buf.read(buf::LOCKED) <= 0
                    && !crate::value::window::eval_retired::reovim_window_aucmd(window)
                {
                    if win_close(Some(live_win), false, false) == 0 {
                        break;
                    }
                    next_window = if LiveWindow::from_raw(*super::host::last_win())
                        .is_some_and(LiveWindow::is_floating)
                    {
                        *super::host::last_win()
                    } else {
                        *super::host::first_win()
                    };
                    next_tab = *super::host::first_tab();
                    open_windows = 0;
                } else {
                    open_windows += 1;
                }
                window = next_window;
            }
            if had_tab == 0 || next_tab.is_null() {
                break;
            }
            goto_tabpage_tp(
                reovim_base::typed_refs::LiveTabpage::from_raw(next_tab),
                true,
                true,
            );
        }
        reovim_base::editor_globals::add_autocmd_no_enter(1);
        win_enter_ext(
            LiveWindow::from_raw(lastwin_nofloating(ptr::null_mut())),
            crate::value::window::ENTER_AUTOCMD | crate::value::window::LEAVE_AUTOCMD,
        );
        reovim_base::editor_globals::add_autocmd_no_leave(1);
        let mut buffer = super::host::firstbuf_live();
        while let Some(live_buf) = buffer
            && open_windows < count
        {
            if (!all && live_buf.read(buf::MEMFILE).is_null()) || live_buf.read(buf::LISTED) == 0 {
                buffer = live_buf.next();
                continue;
            }
            let window = if had_tab != 0 {
                if live_buf.read(buf::WINDOWS) > 0 {
                    *super::host::last_win()
                } else {
                    ptr::null_mut()
                }
            } else {
                let mut w_cur = super::host::firstwin_live();
                let mut found_win = ptr::null_mut();
                while let Some(live_win) = w_cur {
                    if !live_win.is_floating() && live_win.read(win::BUFFER) == live_buf.as_ptr() {
                        found_win = live_win.as_ptr();
                        break;
                    }
                    w_cur = live_win.next();
                }
                if !found_win.is_null() {
                    win_move_after(
                        LiveWindowMut::from_raw(found_win),
                        super::host::curwin_live(),
                    );
                }
                found_win
            };
            if window.is_null() && split_status == 1 {
                let reference = BufferRef {
                    buffer: live_buf.as_ptr(),
                    number: live_buf.number(),
                    free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
                };
                let saved_equal = *super::host::equal_always() != 0;
                *super::host::equal_always().cast_mut() = 1;
                split_status = win_split(0, super::SPLIT_ROOM | super::SPLIT_BELOW_FLAG);
                open_windows += 1;
                *super::host::equal_always().cast_mut() = i32::from(saved_equal);
                if split_status == 0 {
                    buffer = live_buf.next();
                    continue;
                }
                reovim_base::editor_globals::set_swap_exists_action(super::SWAP_DIALOG);
                set_curbuf(
                    Some(live_buf),
                    super::GOTO_BUFFER_ACTION,
                    *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG == 0,
                );
                if !bufref_valid(&reference) {
                    reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
                    break;
                }
                if reovim_base::editor_globals::swap_exists_action()
                    == crate::value::window::SWAP_QUIT
                {
                    let mut cleanup = [0usize; 16];
                    super::host::cleanup_enter(cleanup.as_mut_ptr().cast());
                    win_close(super::host::curwin_live(), true, false);
                    open_windows -= 1;
                    reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
                    reovim_base::editor_globals::set_swap_exists_did_quit(true);
                    super::host::cleanup_leave(cleanup.as_mut_ptr().cast());
                } else {
                    handle_swap_exists(None);
                }
            }
            super::host::buffer_poll();
            if *super::host::buffer_interrupt() {
                super::host::buffer_read_key();
                break;
            }
            if super::host::script_aborting() {
                break;
            }
            if had_tab > 0 && i64::from(tabpage_index(ptr::null_mut())) <= *super::host::tab_max() {
                *super::host::tab_modifier() = 9999;
            }
            buffer = live_buf.next();
        }
        reovim_base::editor_globals::add_autocmd_no_enter(-1);
        win_enter_ext(
            super::host::firstwin_live(),
            crate::value::window::ENTER_AUTOCMD | crate::value::window::LEAVE_AUTOCMD,
        );
        reovim_base::editor_globals::add_autocmd_no_leave(-1);
        let mut window = LiveWindow::from_raw(*super::host::last_win());
        while open_windows > count
            && let Some(live_win) = window
        {
            let buf_ptr = live_win.read(win::BUFFER);
            let close = (buf_hide(reovim_base::typed_refs::LiveBuffer::from_raw(buf_ptr))
                || !crate::value::window::eval_retired::reovim_window_buffer_changed(buf_ptr)
                || eval_retired::reovim_buffer_autowrite(buf_ptr) == 1)
                && !crate::value::window::eval_retired::reovim_window_aucmd(live_win.as_ptr());
            if !tabpage_win_valid(*super::host::current_tab(), live_win.as_ptr()) {
                window = LiveWindow::from_raw(*super::host::last_win());
            } else if close {
                let win_buf = live_win.read(win::BUFFER);
                win_close(
                    Some(live_win),
                    !buf_hide(reovim_base::typed_refs::LiveBuffer::from_raw(win_buf)),
                    false,
                );
                open_windows -= 1;
                window = LiveWindow::from_raw(*super::host::last_win());
            } else {
                window = live_win.prev();
                if window.is_none() {
                    break;
                }
            }
        }
    }
}
export!(live_exarg reovim_ex_buffer_all,ex_buffer_all,()->());

// snprintf("%s")'s bounded byte copy, with the same returned stored length.
fn fileinfo_append(output: &mut [u8], bytes: &[u8]) -> usize {
    if output.is_empty() {
        return 0;
    }
    let length = bytes.len().min(output.len() - 1);
    output[..length].copy_from_slice(&bytes[..length]);
    output[length] = 0;
    length
}
fn fileinfo(full: i32, short_help: i32, dont_truncate: bool) {
    use reovim_base::typed_refs::{buf, win};
    // SAFETY: Called on the editor main thread with a live current buffer and window.
    unsafe {
        let cur_buf = super::host::curbuf_live().expect("live curbuf");
        let mut out_buf = [0u8; 1025];
        let out_slice = &mut out_buf[..];
        let mut length = 0;
        if full > 1 {
            length += fileinfo_append(out_slice, b"buf ");
            let number = WindowDecimal::new(i64::from(cur_buf.number()));
            length += fileinfo_append(&mut out_slice[length..], number.digits());
            length += fileinfo_append(&mut out_slice[length..], b": ");
        }
        out_slice[length] = b'"';
        length += 1;
        let name = buf_spname(Some(cur_buf));
        if !name.is_null() {
            length += fileinfo_append(
                &mut out_slice[length..],
                CStr::from_ptr(name.cast()).to_bytes(),
            );
        } else {
            let fname = cur_buf.read(buf::FNAME);
            let name = if full == 0 && !fname.is_null() {
                fname
            } else {
                cur_buf.read(buf::FULL_NAME)
            };
            super::host::buffer_home_replace(
                (short_help != 0).then_some(cur_buf),
                (!name.is_null()).then(|| CStr::from_ptr(name.cast())),
                &mut out_slice[length..],
            );
            length += CStr::from_ptr(out_slice[length..].as_ptr().cast())
                .to_bytes()
                .len();
        }
        let dont_write = bt_dontwrite_live(cur_buf);
        length += fileinfo_append(&mut out_slice[length..], b"\"");
        let is_changed =
            crate::value::window::eval_retired::reovim_window_buffer_changed(cur_buf.as_ptr());
        let modified = if is_changed {
            if super::host::shortmessage_modified() {
                c" [+]".as_ptr().cast()
            } else {
                crate::value::typval_retired::reovim_value_translate(c" [Modified]".as_ptr().cast())
            }
        } else {
            c" ".as_ptr().cast()
        };
        length += fileinfo_append(
            &mut out_slice[length..],
            CStr::from_ptr(modified.cast()).to_bytes(),
        );
        let bflags = cur_buf.read(buf::FLAGS);
        for (flag, text) in [
            (super::BUFFER_NOTEDITED_FLAG, c"[Not edited]"),
            (crate::value::window::BUFFER_NEW_FLAG, c"[New]"),
            (super::READ_ERROR_FLAG, c"[Read errors]"),
        ] {
            if bflags & flag != 0 && (flag == super::READ_ERROR_FLAG || !dont_write) {
                let text =
                    crate::value::typval_retired::reovim_value_translate(text.as_ptr().cast());
                length += fileinfo_append(
                    &mut out_slice[length..],
                    CStr::from_ptr(text.cast()).to_bytes(),
                );
            }
        }
        let is_readonly = cur_buf.read(buf::READONLY) != 0;
        if is_readonly {
            let text = crate::value::typval_retired::reovim_value_translate(
                if super::host::shortmessage_readonly() {
                    c"[RO]"
                } else {
                    c"[readonly]"
                }
                .as_ptr()
                .cast(),
            );
            length += fileinfo_append(
                &mut out_slice[length..],
                CStr::from_ptr(text.cast()).to_bytes(),
            );
        }
        if is_changed || bflags & super::BUFFER_WRITE_MASK != 0 || is_readonly {
            length += fileinfo_append(&mut out_slice[length..], b" ");
        }
        if cur_buf.read(buf::MLFLAGS) & crate::value::window::EMPTY_ML_FLAG != 0 {
            let text = crate::value::typval_retired::reovim_value_translate(
                c"--No lines in buffer--".as_ptr().cast(),
            );
            length += fileinfo_append(
                &mut out_slice[length..],
                CStr::from_ptr(text.cast()).to_bytes(),
            );
        } else {
            let cur_win = super::host::curwin_live().expect("live curwin");
            let cursor = cur_win.read(win::CURSOR);
            let count = cur_buf.read(buf::LINES);
            let ruler = *super::host::ruler() != 0;
            length += super::host::fileinfo_lines(
                &mut out_slice[length..],
                i64::from(cursor.line),
                i64::from(count),
                calc_percentage(cursor.line as i64, count as i64),
                ruler,
            );
            if !ruler {
                super::host::validate_virtual_column(cur_win.as_ptr());
                let cur_win = super::host::curwin_live().expect("live curwin");
                let cursor = cur_win.read(win::CURSOR);
                length += reovim_col_print(
                    out_slice[length..].as_mut_ptr(),
                    1025 - length,
                    cursor.col + 1,
                    cur_win.read(win::VIRTUAL_COLUMN) + 1,
                ) as usize;
            }
        }
        append_arg_number(super::host::curwin_live(), &mut out_slice[length..1025]);
        if dont_truncate {
            eval_retired::msg_start();
            let saved_scroll = reovim_base::editor_globals::msg_scroll();
            reovim_base::editor_globals::set_msg_scroll(1);
            super::host::fileinfo_message(CStr::from_ptr(out_slice.as_ptr().cast()));
            reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        } else {
            let message = super::host::fileinfo_truncate(CStr::from_ptr(out_slice.as_ptr().cast()));
            if (reovim_base::editor_globals::restart_edit() != 0
                || (*super::host::msg_scrolled() != 0 && !*super::host::message_wait_return()))
                && !message.is_null()
            {
                super::host::fileinfo_keep_message(CStr::from_ptr(message.cast()));
            }
        }
    }
}
export!(safe reovim_fileinfo,fileinfo,(full:i32,short_help:i32,dont_truncate:bool)->());

/// Pure Safe Rust snapshot of buffer properties used by `:ls` / `:buffers`.
#[derive(Debug, Clone, Copy, Default)]
struct BufListEntryState {
    listed: bool,
    is_current: bool,
    is_alternate: bool,
    is_loaded: bool,
    window_count: i32,
    modifiable: bool,
    readonly: bool,
    read_error: bool,
    changed: bool,
    /// `None` = non-terminal, `Some(true)` = running terminal, `Some(false)` = finished terminal.
    terminal: Option<bool>,
}

impl BufListEntryState {
    fn from_live_buffer(
        buf: reovim_base::typed_refs::LiveBuffer<'_>,
        is_current: bool,
        is_alternate: bool,
        changed: bool,
        terminal: Option<bool>,
    ) -> Self {
        use reovim_base::typed_refs::buf as b;
        Self {
            listed: buf.read(b::LISTED) != 0,
            is_current,
            is_alternate,
            is_loaded: !buf.read(b::MEMFILE).is_null(),
            window_count: buf.read(b::WINDOWS),
            modifiable: buf.read(b::MODIFIABLE) != 0,
            readonly: buf.read(b::READONLY) != 0,
            read_error: buf.read(b::FLAGS) & super::READ_ERROR_FLAG != 0,
            changed,
            terminal,
        }
    }

    /// Pure Safe Rust `:ls` filter predicate (returns `true` if the buffer should be listed).
    fn matches_ls_filter(self, arg: &[u8], force: bool) -> bool {
        let has = |byte| arg.contains(&byte);
        let skip = (!self.listed && !force && !has(b'u'))
            || (has(b'u') && self.listed)
            || (has(b'+') && (self.read_error || !self.changed))
            || (has(b'a') && (!self.is_loaded || self.window_count == 0))
            || (has(b'h') && (!self.is_loaded || self.window_count != 0))
            || (has(b'R') && self.terminal != Some(true))
            || (has(b'F') && self.terminal != Some(false))
            || (has(b'-') && self.modifiable)
            || (has(b'=') && !self.readonly)
            || (has(b'x') && !self.read_error)
            || (has(b'%') && !self.is_current)
            || (has(b'#') && (self.is_current || !self.is_alternate));
        !skip
    }

    /// Pure Safe Rust 5-column `:ls` indicator bytes: `[listed, selected, active, ro/term, changed]`.
    fn indicator_chars(self) -> [u8; 5] {
        let listed = if self.listed { b' ' } else { b'u' };
        let selected = if self.is_current {
            b'%'
        } else if self.is_alternate {
            b'#'
        } else {
            b' '
        };
        let active = if !self.is_loaded {
            b' '
        } else if self.window_count == 0 {
            b'h'
        } else {
            b'a'
        };
        let readonly = match self.terminal {
            Some(true) => b'R',
            Some(false) => b'F',
            None if !self.modifiable => b'-',
            None if self.readonly => b'=',
            None => b' ',
        };
        let changed = if self.read_error {
            b'x'
        } else if self.changed {
            b'+'
        } else {
            b' '
        };
        [listed, selected, active, readonly, changed]
    }
}

/// Pure Safe Rust space-padder for `:ls` entries up to column 40 (always at least 1 space, bounded by `max_len`).
fn pad_list_entry_to_col40(
    buf: &mut [u8],
    mut length: usize,
    text_width: i32,
    max_len: usize,
) -> usize {
    let limit = max_len.min(buf.len());
    let mut spaces = 40 - text_width;
    while length < limit {
        buf[length] = b' ';
        length += 1;
        spaces -= 1;
        if spaces <= 0 {
            break;
        }
    }
    length
}

fn buflist_list(eap: Option<reovim_base::typed_refs::LiveExarg<'_>>) {
    use reovim_base::typed_refs::{LiveBuffer, LiveFMark, buf, exarg, fmark, win};
    let Some(eap) = eap else {
        return;
    };
    // SAFETY: `eap` is a live `exarg_T` on the editor main thread.
    unsafe {
        super::host::list_message_kind();
        let time_order = eap.read_cstr_bytes(exarg::ARGUMENT).contains(&b't');
        let mut sorted = Vec::new();
        let mut buffer = *super::host::first_buffer();
        if time_order {
            let mut cur = super::host::firstbuf_live();
            while let Some(live_buf) = cur {
                sorted.push(live_buf);
                cur = live_buf.next();
            }
            super::host::sort_buffer_list(&mut sorted);
            buffer = sorted
                .first()
                .copied()
                .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
        }
        let mut index = 0;
        while let Some(live_buf) = LiveBuffer::from_raw(buffer)
            && !*super::host::buffer_interrupt()
        {
            // Read command options anew each iteration; polling may change editor state.
            let argument = eap.read_cstr_bytes(exarg::ARGUMENT);
            let force = eap.read(exarg::COMMAND_FORCE) != 0;
            let term_ptr = live_buf.read(buf::TERMINAL);
            let terminal = (!term_ptr.is_null()).then(|| {
                crate::value::window::eval_retired::reovim_buffer_terminal_running(term_ptr)
            });
            let is_current = buffer == *super::host::current_buf();
            let alt_fnum = super::host::curwin_live().map_or(0, |w| w.read(win::ALT_FNUM));
            let is_alternate = alt_fnum == live_buf.number();
            let changed = crate::value::window::eval_retired::reovim_window_buffer_changed(buffer);
            let state = BufListEntryState::from_live_buffer(
                live_buf,
                is_current,
                is_alternate,
                changed,
                terminal,
            );
            if state.matches_ls_filter(argument, force) {
                let name = buf_spname(Some(live_buf));
                if !name.is_null() {
                    fileinfo_append(
                        core::slice::from_raw_parts_mut(
                            super::LIST_NAME_BUFFER,
                            super::LIST_NAME_CAPACITY,
                        ),
                        CStr::from_ptr(name.cast()).to_bytes(),
                    );
                } else {
                    let fname = live_buf.read(buf::FNAME);
                    super::host::buffer_home_replace(
                        Some(live_buf),
                        (!fname.is_null()).then(|| CStr::from_ptr(fname.cast())),
                        core::slice::from_raw_parts_mut(
                            super::LIST_NAME_BUFFER,
                            super::LIST_NAME_CAPACITY,
                        ),
                    );
                }
                if !super::host::list_message_filtered(super::LIST_NAME_BUFFER) {
                    if !eval_retired::reovim_buffer_messages_ui()
                        || reovim_base::editor_globals::msg_col() > 0
                    {
                        super::host::list_message_newline();
                    }
                    let number = live_buf.number();
                    let [listed_ch, selected_ch, active_ch, readonly_ch, changed_ch] =
                        state.indicator_chars();
                    let list_name = if super::LIST_NAME_BUFFER.is_null() {
                        ""
                    } else {
                        CStr::from_ptr(super::LIST_NAME_BUFFER.cast())
                            .to_str()
                            .unwrap_or("")
                    };
                    let mut length = super::host::list_format_entry(
                        core::slice::from_raw_parts_mut(super::IO_BUFFER, 1005),
                        number,
                        i32::from(listed_ch),
                        i32::from(selected_ch),
                        i32::from(active_ch),
                        i32::from(readonly_ch),
                        i32::from(changed_ch),
                        list_name,
                    )
                    .min(1005);
                    let width = super::host::list_text_width(super::IO_BUFFER);
                    let io_buf = core::slice::from_raw_parts_mut(super::IO_BUFFER, 1025);
                    length = pad_list_entry_to_col40(&mut io_buf[..1007], length, width, 1007);
                    let used = live_buf.read(buf::LAST_USED);
                    if eap.read_cstr_bytes(exarg::ARGUMENT).contains(&b't') && used != 0 {
                        eval_retired::reovim_buffer_list_format_time(&mut io_buf[length..], used);
                    } else {
                        let line = if is_current {
                            super::host::curwin_live().map_or(0, |w| w.read(win::CURSOR).line)
                        } else {
                            LiveFMark::from_raw(buflist_findfmark(Some(live_buf)))
                                .map_or(0, |m| m.read(fmark::POSITION).line)
                        };
                        super::host::list_format_line(&mut io_buf[length..], i64::from(line));
                    }
                    super::host::list_message_output(CStr::from_ptr(super::IO_BUFFER.cast()));
                    super::host::list_poll();
                }
            }
            if time_order {
                index += 1;
                buffer = sorted
                    .get(index)
                    .copied()
                    .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            } else {
                buffer = live_buf.next().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            }
        }
    }
}
export!(live_exarg reovim_buflist_list,buflist_list,()->());

pub(super) fn do_buffer_ext(
    action: i32,
    start: i32,
    direction: i32,
    mut count: i32,
    flags: i32,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveTabpage, LiveXfMark, buf, win, xfmark};
    // SAFETY: Executes buffer navigation/unload/delete/wipe on the editor main thread.
    unsafe {
        let mut update_jumplist = true;
        let unload = action == super::UNLOAD_BUFFER_ACTION
            || action == super::DELETE_BUFFER_ACTION
            || action == super::WIPE_ACTION;
        let mut buffer = if start == super::BUFFER_FIRST_START {
            *super::host::first_buffer()
        } else if start == super::BUFFER_LAST_START {
            *super::LAST_BUFFER
        } else {
            *super::host::current_buf()
        };
        let mut fallback: *mut c_void;
        if start == super::BUFFER_MODIFIED_START {
            while count > 0 {
                count -= 1;
                loop {
                    buffer = LiveBuffer::from_raw(buffer)
                        .and_then(LiveBuffer::next)
                        .map_or(*super::host::first_buffer(), LiveBuffer::as_ptr);
                    if buffer == *super::host::current_buf()
                        || crate::value::window::eval_retired::reovim_window_buffer_changed(buffer)
                    {
                        break;
                    }
                }
            }
            if !crate::value::window::eval_retired::reovim_window_buffer_changed(buffer) {
                super::host::switch_buffer_error(0, 0, 0, "");
                return 0;
            }
        } else if start == super::BUFFER_FIRST_START && count != 0 {
            while let Some(live_buf) = LiveBuffer::from_raw(buffer)
                && live_buf.number() != count
            {
                buffer = live_buf.next().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            }
        } else {
            let help_only = flags & super::SKIP_HELP_FLAG != 0
                && LiveBuffer::from_raw(buffer).is_some_and(|b| b.read(buf::HELP));
            let mut previous = ptr::null_mut();
            while count > 0
                || (previous != buffer
                    && !unload
                    && LiveBuffer::from_raw(buffer).is_some_and(|b| {
                        if help_only {
                            !b.read(buf::HELP)
                        } else {
                            b.read(buf::LISTED) == 0
                        }
                    }))
            {
                if previous.is_null() {
                    previous = buffer;
                }
                if direction == super::BUFFER_FORWARD {
                    buffer = LiveBuffer::from_raw(buffer)
                        .and_then(LiveBuffer::next)
                        .map_or(*super::host::first_buffer(), LiveBuffer::as_ptr);
                } else {
                    buffer = LiveBuffer::from_raw(buffer)
                        .and_then(|b| {
                            b.read_linked::<reovim_base::typed_refs::BufferTag>(buf::PREV)
                        })
                        .map_or(*super::LAST_BUFFER, LiveBuffer::as_ptr);
                }
                if unload
                    || LiveBuffer::from_raw(buffer).is_some_and(|b| {
                        if help_only {
                            b.read(buf::HELP)
                        } else {
                            b.read(buf::LISTED) != 0
                                && (flags & super::SKIP_HELP_FLAG == 0 || !b.read(buf::HELP))
                        }
                    })
                {
                    count -= 1;
                    previous = ptr::null_mut();
                }
                if previous == buffer {
                    super::host::switch_buffer_error(1, 0, 0, "");
                    return 0;
                }
            }
        }
        let Some(target_buf) = LiveBuffer::from_raw(buffer) else {
            if start == super::BUFFER_FIRST_START {
                if !unload {
                    super::host::switch_buffer_error(2, count, 0, "");
                }
            } else {
                super::host::switch_buffer_error(
                    if direction == super::BUFFER_FORWARD {
                        3
                    } else {
                        4
                    },
                    0,
                    0,
                    "",
                );
            }
            return 0;
        };
        let force = flags & crate::value::window::FORCE_BUFFER_FLAG != 0;
        if action == super::GOTO_BUFFER_ACTION
            && buffer != *super::host::current_buf()
            && !check_can_set_curbuf_forceit(i32::from(force))
        {
            return 0;
        }
        if (action == super::GOTO_BUFFER_ACTION || action == super::SPLIT_BUFFER_ACTION)
            && target_buf.read(buf::FLAGS) & crate::value::window::DUMMY_BUFFER_FLAG != 0
        {
            super::host::switch_buffer_error(2, count, 0, "");
            return 0;
        }
        if unload {
            if !can_unload_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(buffer)) {
                return 0;
            }
            let reference = BufferRef {
                buffer,
                number: target_buf.number(),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            };
            if action != super::WIPE_ACTION
                && target_buf.read(buf::MEMFILE).is_null()
                && target_buf.read(buf::LISTED) == 0
            {
                return 0;
            }
            if !force && crate::value::window::eval_retired::reovim_window_buffer_changed(buffer) {
                if (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0)
                    && *super::WRITE_ENABLED != 0
                {
                    if let Some(live_b) = LiveBuffer::from_raw(buffer) {
                        super::host::dialog_changed(live_b);
                    }
                    if !bufref_valid(&reference)
                        || crate::value::window::eval_retired::reovim_window_buffer_changed(buffer)
                    {
                        return 0;
                    }
                } else {
                    super::host::switch_buffer_error(5, 0, target_buf.number(), "");
                    return 0;
                }
            }
            let terminal = target_buf.read(buf::TERMINAL);
            if !force
                && !terminal.is_null()
                && crate::value::window::eval_retired::reovim_buffer_terminal_running(terminal)
            {
                if *super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0 {
                    if !super::host::close_terminal_dialog(buffer) {
                        return 0;
                    }
                } else {
                    let fname_str =
                        core::str::from_utf8(target_buf.read_cstr_bytes(buf::FNAME)).unwrap_or("");
                    super::host::switch_buffer_error(6, 0, 0, fname_str);
                    return 0;
                }
            }
            let number = target_buf.number();
            if buffer == *super::host::current_buf() && *super::host::visual_active() {
                crate::value::window::eval_retired::end_visual_mode();
            }
            let mut listed = super::host::firstbuf_live();
            while let Some(cand) = listed {
                if cand.read(buf::LISTED) != 0 && cand.as_ptr() != buffer {
                    break;
                }
                listed = cand.next();
            }
            if listed.is_none() && buffer == *super::host::current_buf() {
                return empty_curbuf(
                    true,
                    flags & crate::value::window::FORCE_BUFFER_FLAG,
                    action,
                );
            }
            while buffer == *super::host::current_buf()
                && super::host::curwin_live().is_some_and(|cw| {
                    !cw.read(win::LOCKED)
                        && cw.buffer().is_some_and(|b| b.read(buf::LOCKED) <= 0)
                        && (crate::value::window::eval_retired::reovim_window_aucmd(
                            *super::host::last_win(),
                        ) || !(one_window(cw.as_ptr(), ptr::null_mut())
                            && LiveTabpage::from_raw(*super::host::first_tab())
                                .is_none_or(|t| t.next().is_none())))
                })
            {
                if win_close(super::host::curwin_live(), false, false) == 0 {
                    break;
                }
            }
            if buffer != *super::host::current_buf() {
                if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_jumplist_forget_file(
                        *super::host::current_win(),
                        number,
                    );
                }
                close_windows(LiveBuffer::from_raw(buffer), false);
                if buffer != *super::host::current_buf()
                    && bufref_valid(&reference)
                    && LiveBuffer::from_raw(buffer).is_some_and(|b| b.read(buf::WINDOWS) <= 0)
                {
                    close_buffer(
                        None,
                        reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
                        action,
                        false,
                        false,
                    );
                }
                return 1;
            }
            buffer = ptr::null_mut();
            fallback = ptr::null_mut();
            let preferred = super::AUTOCOMMAND_NEW_BUFFER.cast::<BufferRef>();
            if !(*preferred).buffer.is_null()
                && bufref_valid(&*preferred)
                && LiveBuffer::from_raw((*preferred).buffer)
                    .is_some_and(|b| b.read(buf::SPLIT_LOCK) == 0)
            {
                buffer = (*preferred).buffer;
            } else if super::host::curwin_live().is_some_and(|w| w.read(win::JUMPLIST_LEN) > 0) {
                if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_jumplist_forget_file(
                        *super::host::current_win(),
                        number,
                    );
                }
                if let Some(mut cw) = super::host::curwin_live_mut()
                    && cw.read(win::JUMPLIST_LEN) > 0
                {
                    let mut index = cw.read(win::JUMPLIST_IDX);
                    let jl_len = cw.read(win::JUMPLIST_LEN);
                    if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                        if index == jl_len {
                            index = jl_len - 1;
                            cw.write(win::JUMPLIST_IDX, index);
                        }
                    } else {
                        index -= 1;
                        if index < 0 {
                            index = jl_len - 1;
                        }
                    }
                    let initial_index = index;
                    let jumplist = core::slice::from_raw_parts(
                        cw.field_ptr(win::JUMPLIST).cast::<RawXfMark>(),
                        jl_len as usize,
                    );
                    while *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0
                        || index != cw.read(win::JUMPLIST_IDX)
                    {
                        let fnum = LiveXfMark::from_raw(
                            ptr::from_ref(&jumplist[index as usize]).cast_mut().cast(),
                        )
                        .map_or(0, |m| m.read(xfmark::NUMBER));
                        buffer = buflist_findnr(fnum);
                        if let Some(cand) = LiveBuffer::from_raw(buffer) {
                            if buffer == *super::host::current_buf()
                                || cand.read(buf::LISTED) == 0
                                || super::host::buffer_type_live(cand, false)
                                || cand.read(buf::SPLIT_LOCK) != 0
                            {
                                buffer = ptr::null_mut();
                            } else if cand.read(buf::MEMFILE).is_null() {
                                if fallback.is_null() {
                                    fallback = buffer;
                                }
                                buffer = ptr::null_mut();
                            }
                        }
                        if !buffer.is_null() {
                            if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                                cw.write(win::JUMPLIST_IDX, index);
                                update_jumplist = false;
                            }
                            break;
                        }
                        if index == 0 && cw.read(win::JUMPLIST_IDX) == cw.read(win::JUMPLIST_LEN) {
                            break;
                        }
                        index -= 1;
                        if index < 0 {
                            index = cw.read(win::JUMPLIST_LEN) - 1;
                        }
                        if index == initial_index {
                            break;
                        }
                    }
                }
            }
            if buffer.is_null() {
                let cur_help = super::host::curbuf_live().is_some_and(|b| b.read(buf::HELP));
                let mut forward = true;
                let mut cand = super::host::curbuf_live().and_then(LiveBuffer::next);
                loop {
                    let Some(live_cand) = cand else {
                        if !forward {
                            break;
                        }
                        cand = super::host::curbuf_live().and_then(|b| {
                            b.read_linked::<reovim_base::typed_refs::BufferTag>(buf::PREV)
                        });
                        forward = false;
                        continue;
                    };
                    if live_cand.read(buf::HELP) == cur_help
                        && live_cand.read(buf::LISTED) != 0
                        && !super::host::buffer_type_live(live_cand, false)
                        && live_cand.read(buf::SPLIT_LOCK) == 0
                    {
                        if !live_cand.read(buf::MEMFILE).is_null() {
                            buffer = live_cand.as_ptr();
                            break;
                        }
                        if fallback.is_null() {
                            fallback = live_cand.as_ptr();
                        }
                    }
                    cand = if forward {
                        live_cand.next()
                    } else {
                        live_cand.read_linked::<reovim_base::typed_refs::BufferTag>(buf::PREV)
                    };
                }
            }
            if buffer.is_null() {
                buffer = fallback;
            }
            if buffer.is_null() {
                let mut candidate = super::host::firstbuf_live();
                while let Some(cand) = candidate {
                    if cand.read(buf::LISTED) != 0
                        && cand.as_ptr() != *super::host::current_buf()
                        && !super::host::buffer_type_live(cand, false)
                        && cand.read(buf::SPLIT_LOCK) == 0
                    {
                        buffer = cand.as_ptr();
                        break;
                    }
                    candidate = cand.next();
                }
            }
            if buffer.is_null() {
                let cur_buf = super::host::curbuf_live();
                let next_or_prev = cur_buf.and_then(|b| {
                    b.next()
                        .or_else(|| b.read_linked::<reovim_base::typed_refs::BufferTag>(buf::PREV))
                });
                buffer = next_or_prev.map_or(ptr::null_mut(), LiveBuffer::as_ptr);
                if next_or_prev.is_some_and(|b| {
                    super::host::buffer_type_live(b, false)
                        || (b.as_ptr() != *super::host::current_buf()
                            && b.read(buf::SPLIT_LOCK) != 0)
                }) {
                    buffer = ptr::null_mut();
                }
            }
        }
        let Some(chosen_buf) = LiveBuffer::from_raw(buffer) else {
            return empty_curbuf(
                false,
                flags & crate::value::window::FORCE_BUFFER_FLAG,
                action,
            );
        };
        if action == super::SPLIT_BUFFER_ACTION && !swbuf_goto_win_with_buf(buffer).is_null() {
            return 1;
        }
        if buffer != *super::host::current_buf() && chosen_buf.read(buf::SPLIT_LOCK) != 0 {
            super::host::switch_buffer_error(7, 0, 0, "");
            return 0;
        }
        if action == super::SPLIT_BUFFER_ACTION && win_split(0, 0) == 0 {
            return 0;
        }
        if buffer == *super::host::current_buf() {
            return 1;
        }
        if action == super::GOTO_BUFFER_ACTION
            && !super::host::can_abandon(*super::host::current_buf(), force)
        {
            if (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0)
                && *super::WRITE_ENABLED != 0
            {
                let reference = BufferRef {
                    buffer,
                    number: chosen_buf.number(),
                    free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
                };
                if let Some(cb) = super::host::curbuf_live() {
                    super::host::dialog_changed(cb);
                }
                if !bufref_valid(&reference) {
                    return 0;
                }
            }
            if crate::value::window::eval_retired::reovim_window_buffer_changed(
                *super::host::current_buf(),
            ) {
                let running = super::host::curbuf_live().is_some_and(|cur| {
                    !cur.read(buf::TERMINAL).is_null()
                        && super::host::job_running(cur.read(buf::CHANNEL) as u64)
                });
                super::host::modified_buffer_error(running, None);
                return 0;
            }
        }
        set_curbuf(LiveBuffer::from_raw(buffer), action, update_jumplist);
        if action == super::SPLIT_BUFFER_ACTION
            && let Some(mut cw) = super::host::curwin_live_mut()
        {
            cw.write(win::SCROLLBIND, 0);
            cw.write(win::CURSORBIND, 0);
        }
        i32::from(!super::host::script_aborting())
    }
}
export!(safe reovim_do_buffer_ext,do_buffer_ext,(action:i32,start:i32,direction:i32,count:i32,flags:i32)->i32);

#[repr(C)]
struct FuzzyBufferCompletion {
    index: i32,
    name: *mut u8,
    score: i32,
}
#[allow(non_snake_case)]
fn ExpandBufnames(
    pattern_cstr: Option<&CStr>,
    count_out: Option<&mut i32>,
    files: Option<&mut *mut *mut u8>,
    options: i32,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveRegMatchMut, buf, regmatch, win};
    let (Some(count_out), Some(files)) = (count_out, files) else {
        return 0;
    };
    *count_out = 0;
    *files = ptr::null_mut();
    if options & super::COMPLETION_DIFF_FILTER != 0
        && super::host::curwin_live().is_none_or(|w| w.read(win::DIFF) == 0)
    {
        return 0;
    }
    let pat_cstr = pattern_cstr.unwrap_or(c"");
    let pattern = pat_cstr.as_ptr().cast_mut().cast();
    // SAFETY: `pat_cstr` is a valid NUL-terminated pattern string and editor globals are accessed on the main thread.
    unsafe {
        let fuzzy = super::host::completion_fuzzy(pattern);
        let mut _owned_pattern: Option<Vec<u8>> = None;
        let mut storage = [0usize; 64];
        let mut rm = LiveRegMatchMut::from_raw(storage.as_mut_ptr().cast::<c_void>())
            .expect("stack regmatch");
        if !fuzzy {
            let pat_bytes = pat_cstr.to_bytes_with_nul();
            let converted = if pat_bytes.len() > 2 && pat_bytes[0] == b'^' {
                let owned = pat_bytes[1..].to_vec();
                let ptr = owned.as_ptr().cast_mut();
                _owned_pattern = Some(owned);
                ptr
            } else if pat_bytes[0] == b'^' {
                c"".as_ptr().cast_mut().cast()
            } else {
                pattern
            };
            rm.write(
                regmatch::PROGRAM,
                super::host::regex_compile(CStr::from_ptr(converted.cast())),
            );
        }
        let mut completions: Option<Vec<(LiveBuffer<'_>, *mut u8)>> = None;
        let mut fuzzy_completions = ptr::null_mut::<FuzzyBufferCompletion>();
        let mut allocated_cap = 0usize;
        let mut count = 0;
        for round in 1..=2 {
            count = 0;
            let mut buffer = super::host::firstbuf_live();
            while let Some(live_buf) = buffer {
                if live_buf.read(buf::LISTED) == 0
                    || (options & super::COMPLETION_DIFF_FILTER != 0
                        && (live_buf.as_ptr() == *super::host::current_buf()
                            || !super::host::buffer_diffmode(live_buf.as_ptr())))
                {
                    buffer = live_buf.next();
                    continue;
                }
                let mut name;
                let mut score = 0;
                if !fuzzy {
                    if rm.read(regmatch::PROGRAM).is_null() {
                        return 0;
                    }
                    name = buflist_match(
                        Some(&mut rm),
                        Some(live_buf),
                        *super::COMPLETION_IGNORE_CASE != 0,
                    );
                } else {
                    name = ptr::null_mut();
                    let sfname = live_buf.read(buf::SFNAME);
                    score = super::host::completion_fuzzy_match(sfname, pattern);
                    if score != super::COMPLETION_FUZZY_NONE {
                        name = sfname;
                    }
                    if name.is_null() {
                        let ffname = live_buf.read(buf::FULL_NAME);
                        score = super::host::completion_fuzzy_match(ffname, pattern);
                        if score != super::COMPLETION_FUZZY_NONE {
                            name = ffname;
                        }
                    }
                }
                if name.is_null() {
                    buffer = live_buf.next();
                    continue;
                }
                if round == 1 {
                    count += 1;
                    buffer = live_buf.next();
                    continue;
                }
                let copied = if options & super::COMPLETION_HOME_REPLACE != 0 {
                    eval_retired::reovim_buffer_replace_home(live_buf.as_ptr(), name)
                } else {
                    crate::allocation::reovim_xstrdup(name)
                };
                if !fuzzy {
                    if let Some(ref mut list) = completions {
                        list.push((live_buf, copied));
                    } else {
                        let out_files = core::slice::from_raw_parts_mut(*files, allocated_cap);
                        out_files[count as usize] = copied;
                    }
                } else {
                    let out_fuzzy =
                        core::slice::from_raw_parts_mut(fuzzy_completions, allocated_cap);
                    out_fuzzy[count as usize] = FuzzyBufferCompletion {
                        index: count,
                        name: copied,
                        score,
                    };
                }
                count += 1;
                buffer = live_buf.next();
            }
            if count == 0 {
                break;
            }
            if round == 1 {
                allocated_cap = count as usize;
                if !fuzzy {
                    *files =
                        crate::allocation::xmalloc(allocated_cap * core::mem::size_of::<*mut u8>())
                            .cast();
                    if options & super::COMPLETION_LAST_USED != 0 {
                        completions = Some(Vec::with_capacity(allocated_cap));
                    }
                } else {
                    fuzzy_completions = crate::allocation::xmalloc(
                        allocated_cap * core::mem::size_of::<FuzzyBufferCompletion>(),
                    )
                    .cast();
                }
            }
        }
        if !fuzzy {
            super::host::free_regex(&mut rm, regmatch::PROGRAM);
            if let Some(mut list) = completions {
                if list.len() > 1 {
                    super::host::sort_buffer_completions(&mut list);
                }
                let out_files = core::slice::from_raw_parts_mut(*files, list.len());
                let move_first_to_end =
                    !list.is_empty() && list[0].0.as_ptr() == *super::host::current_buf();
                let names: Vec<*mut u8> = list.iter().map(|&(_, name)| name).collect();
                reorder_buffer_completions(&names, move_first_to_end, out_files);
            }
        } else {
            let fuzzy_slice = if count <= 0 || fuzzy_completions.is_null() {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(fuzzy_completions, count as usize)
            };
            super::host::completion_fuzzy_strings(fuzzy_slice, files);
        }
        *count_out = count;
        i32::from(count != 0)
    }
}
export!(expand_bufnames reovim_ExpandBufnames, ExpandBufnames);

/// Retired `tests/window_layout.c`: `bufmatch_T` of `buffer.c` and `fuzmatch_str_T`.
/// Opaque ABI-aligned slot for `xfmark_T` inside `win_T::w_jumplist`.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct RawXfMark([u8; super::EXTENDED_MARK_SIZE]);

/// Pure Safe Rust ordering helper for buffer completions:
/// copies `items` into `out`, rotating the first entry to the end when `move_first_to_end` is true.
fn reorder_buffer_completions<T: Copy>(items: &[T], move_first_to_end: bool, out: &mut [T]) {
    if items.is_empty() || out.len() < items.len() {
        return;
    }
    if move_first_to_end {
        out[..items.len() - 1].copy_from_slice(&items[1..]);
        out[items.len() - 1] = items[0];
    } else {
        out[..items.len()].copy_from_slice(items);
    }
}

#[cfg(test)]
mod buffer_layout_tests {
    use super::{
        FuzzyBufferCompletion, RawXfMark, compute_rel_pos_counts, encode_buffer_line_bytes,
        extract_modeline_commands, find_modeline_start, reorder_buffer_completions,
        resolve_close_buffer_actions, should_append_line_newline,
    };
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn native_completion_layouts() {
        assert_eq!(
            [
                size_of::<FuzzyBufferCompletion>(),
                align_of::<FuzzyBufferCompletion>(),
                offset_of!(FuzzyBufferCompletion, index),
                offset_of!(FuzzyBufferCompletion, name),
                offset_of!(FuzzyBufferCompletion, score)
            ],
            [24, 8, 0, 8, 16]
        );
    }

    #[test]
    fn window_config_and_ref_defaults_match_abi_invariants() {
        let cfg = crate::value::abi_types::Config::default();
        assert_eq!(size_of::<crate::value::abi_types::Config>(), 480);
        assert_eq!(cfg.bufpos.line, -1);
        assert_eq!(cfg.bufpos.col, 0);
        assert!(cfg.focusable);
        assert!(cfg.mouse);
        assert_eq!(cfg.zindex, 50);
        assert_eq!(cfg.cmdline_offset, i32::MAX);
        assert!(!cfg.external);
        assert!(!cfg.border);

        let br = super::BufferRef::default();
        assert!(br.buffer.is_null());
        assert_eq!((br.number, br.free_count), (0, 0));

        let sw = super::SwitchWin::default();
        assert!(sw.window.is_null());
        assert!(sw.tab.is_null());
        assert!(!sw.same && !sw.visual);

        let fid = super::BufferFileId::default();
        assert_eq!((fid.inode, fid.device), (0, 0));

        assert_eq!(
            size_of::<crate::value::abi_types::Mark>(),
            super::super::FMARK_SIZE
        );
        assert_eq!(
            super::super::CHANGE_MARKS_BYTES % size_of::<crate::value::abi_types::Mark>(),
            0
        );
        let dm = super::super::host::default_fmark_value();
        assert_eq!(
            (dm.position.line, dm.position.col, dm.position.extra),
            (1, 0, 0)
        );
        assert!(dm.additional.is_null());
        let zm = super::super::host::zero_fmark_value();
        assert_eq!(
            (zm.position.line, zm.position.col, zm.position.extra),
            (0, 0, 0)
        );
        assert!(zm.additional.is_null());
    }

    #[test]
    fn buffer_lookup_reuse_and_wininfo_predicates() {
        use super::{
            matches_wininfo_fallback, matches_wininfo_primary, resolve_buf_lookup_number,
            should_reuse_buffer,
        };

        assert_eq!(resolve_buf_lookup_number(0, 7), 7);
        assert_eq!(resolve_buf_lookup_number(3, 7), 3);

        assert!(should_reuse_buffer(false, 1, false, true, false, false));
        assert!(!should_reuse_buffer(true, 1, false, true, false, false));
        assert!(!should_reuse_buffer(false, 2, false, true, false, false));
        assert!(!should_reuse_buffer(false, 1, true, true, false, false));
        assert!(!should_reuse_buffer(false, 1, false, false, false, false));
        assert!(!should_reuse_buffer(false, 1, false, true, true, false));
        assert!(!should_reuse_buffer(false, 1, false, true, false, true));

        assert!(matches_wininfo_primary(true, false, true, false, false));
        assert!(!matches_wininfo_primary(true, true, true, false, false));
        assert!(!matches_wininfo_primary(true, false, false, true, false));
        assert!(matches_wininfo_primary(true, true, false, true, true));

        assert!(matches_wininfo_fallback(false, true, true, false));
        assert!(matches_wininfo_fallback(false, true, false, true));
        assert!(!matches_wininfo_fallback(false, true, false, false));
        assert!(!matches_wininfo_fallback(true, false, true, true));
    }

    #[test]
    fn col_print_slice_and_relative_position_handle_boundaries() {
        use super::{RelativePosition, col_print_slice};
        let mut buf = [0xffu8; 16];
        assert_eq!(col_print_slice(&mut buf, 5, 5), 1);
        assert_eq!(&buf[..2], b"5\0");

        assert_eq!(col_print_slice(&mut buf, 5, 12), 4);
        assert_eq!(&buf[..5], b"5-12\0");

        let mut tiny = [0xffu8; 3];
        assert_eq!(col_print_slice(&mut tiny, 10, 20), 2);
        assert_eq!(&tiny, b"10\0");
        assert_eq!(col_print_slice(&mut [], 1, 2), 0);

        let pct = |a: i64, t: i64| ((a * 100) / t) as i32;
        assert_eq!(
            RelativePosition::from_counts(0, 0, pct),
            RelativePosition::All
        );
        assert_eq!(
            RelativePosition::from_counts(10, 0, pct),
            RelativePosition::Bottom
        );
        assert_eq!(
            RelativePosition::from_counts(0, 10, pct),
            RelativePosition::Top
        );
        assert_eq!(
            RelativePosition::from_counts(1, 1, pct),
            RelativePosition::Percent(50)
        );
    }

    #[test]
    fn buftype_and_bufhidden_safe_predicates() {
        use super::{
            buftype_has_no_filename, buftype_has_no_fileread, buftype_is_dontwrite,
            calc_percentage, should_hide_buffer,
        };

        assert!(!should_hide_buffer(b'u', true, true));
        assert!(!should_hide_buffer(b'w', true, true));
        assert!(!should_hide_buffer(b'd', true, true));
        assert!(should_hide_buffer(b'h', false, false));
        assert!(should_hide_buffer(0, true, false));
        assert!(should_hide_buffer(0, false, true));
        assert!(!should_hide_buffer(0, false, false));

        assert!(buftype_has_no_filename(b"nofile", false));
        assert!(buftype_has_no_filename(b"acwrite", false));
        assert!(buftype_has_no_filename(b"prompt", false));
        assert!(buftype_has_no_filename(b"", true));
        assert!(!buftype_has_no_filename(b"nowrite", false));
        assert!(!buftype_has_no_filename(b"quickfix", false));

        assert!(buftype_has_no_fileread(b"nofile"));
        assert!(buftype_has_no_fileread(b"terminal"));
        assert!(buftype_has_no_fileread(b"quickfix"));
        assert!(buftype_has_no_fileread(b"prompt"));
        assert!(!buftype_has_no_fileread(b"nowrite"));
        assert!(!buftype_has_no_fileread(b""));

        assert!(buftype_is_dontwrite(b"nofile", false));
        assert!(buftype_is_dontwrite(b"nowrite", false));
        assert!(buftype_is_dontwrite(b"prompt", false));
        assert!(buftype_is_dontwrite(b"", true));
        assert!(!buftype_is_dontwrite(b"acwrite", false));

        assert_eq!(calc_percentage(50, 100), 50);
        assert_eq!(calc_percentage(2_000_000, 4_000_000), 50);

        assert_eq!(super::special_buffer_label_id(true, b'p'), 2);
        assert_eq!(super::special_buffer_label_id(false, b'p'), 3);
        assert_eq!(super::special_buffer_label_id(false, b'n'), 4);
    }

    #[test]
    fn buflist_entry_state_filters_indicators_and_padding() {
        use super::{BufListEntryState, pad_list_entry_to_col40};

        let listed_active = BufListEntryState {
            listed: true,
            is_current: true,
            is_loaded: true,
            window_count: 1,
            modifiable: true,
            changed: true,
            ..Default::default()
        };
        assert!(listed_active.matches_ls_filter(b"", false));
        assert!(listed_active.matches_ls_filter(b"%a+", false));
        assert!(!listed_active.matches_ls_filter(b"u", false));
        assert!(!listed_active.matches_ls_filter(b"h", false));
        assert!(!listed_active.matches_ls_filter(b"#", false));
        assert_eq!(listed_active.indicator_chars(), *b" %a +");

        let unlisted_hidden_term = BufListEntryState {
            listed: false,
            is_alternate: true,
            is_loaded: true,
            window_count: 0,
            modifiable: false,
            readonly: true,
            read_error: true,
            terminal: Some(true),
            ..Default::default()
        };
        assert!(!unlisted_hidden_term.matches_ls_filter(b"", false));
        assert!(unlisted_hidden_term.matches_ls_filter(b"", true));
        assert!(unlisted_hidden_term.matches_ls_filter(b"uhR#x-=", false));
        assert!(!unlisted_hidden_term.matches_ls_filter(b"F", true));
        assert!(!unlisted_hidden_term.matches_ls_filter(b"+", true));
        assert_eq!(unlisted_hidden_term.indicator_chars(), *b"u#hRx");

        let finished_term = BufListEntryState {
            listed: true,
            terminal: Some(false),
            modifiable: true,
            ..Default::default()
        };
        assert!(finished_term.matches_ls_filter(b"F", false));
        assert!(!finished_term.matches_ls_filter(b"R", false));
        assert_eq!(finished_term.indicator_chars(), *b"   F ");

        let mut buf = [0u8; 32];
        let end = pad_list_entry_to_col40(&mut buf, 10, 35, 32);
        assert_eq!(end, 15);
        assert_eq!(&buf[10..15], b"     ");
        // Width >= 40 still pads at least 1 space.
        let end2 = pad_list_entry_to_col40(&mut buf, 10, 45, 32);
        assert_eq!(end2, 11);
        assert_eq!(buf[10], b' ');
    }

    #[test]
    fn buffer_line_encoding_newline_and_rel_pos_counts() {
        assert!(should_append_line_newline(1, 5, true, false, 0, 5, false));
        assert!(should_append_line_newline(5, 5, false, true, 5, 5, false));
        assert!(!should_append_line_newline(5, 5, true, true, 0, 5, false));
        assert!(should_append_line_newline(5, 5, true, false, 0, 5, true));
        assert!(!should_append_line_newline(5, 5, true, false, 5, 5, true));

        let mut out = [0xAAu8; 6];
        encode_buffer_line_bytes(b"a\nb\nc", &mut out, true);
        assert_eq!(&out, b"a\0b\0c\n");
        let mut out2 = [0xAAu8; 3];
        encode_buffer_line_bytes(b"x\ny", &mut out2, false);
        assert_eq!(&out2, b"x\0y");

        assert_eq!(compute_rel_pos_counts(1, 2, 2, 50, 20), (0, 31));
        assert_eq!(compute_rel_pos_counts(10, 0, 0, 50, 30), (9, 21));
    }

    #[test]
    fn modeline_marker_and_command_extraction() {
        assert_eq!(find_modeline_start(b"// vi:ts=4:sw=4", 800), Some(6));
        assert_eq!(find_modeline_start(b"vi:ts=4", 800), Some(3));
        assert_eq!(find_modeline_start(b"ex:ts=4", 800), None);
        assert_eq!(find_modeline_start(b"/* ex:ts=4 */", 800), Some(6));
        assert_eq!(find_modeline_start(b"# vim: set ts=4:", 800), Some(6));
        assert_eq!(find_modeline_start(b"# vim700:ts=4", 800), Some(9));
        assert_eq!(find_modeline_start(b"# vim900:ts=4", 800), None);
        assert_eq!(find_modeline_start(b"# vim<900:ts=4", 800), Some(10));
        assert_eq!(find_modeline_start(b"# vim>700:ts=4", 800), Some(10));
        assert_eq!(find_modeline_start(b"# vim=800:ts=4", 800), Some(10));
        assert_eq!(find_modeline_start(b"# Vim: set ts=4:", 800), Some(6));
        assert_eq!(find_modeline_start(b"# Vim: ts=4", 800), None);

        assert_eq!(
            extract_modeline_commands(b"ts=4:sw=4:et"),
            vec![b"ts=4\0".to_vec(), b"sw=4\0".to_vec(), b"et\0".to_vec()]
        );
        assert_eq!(
            extract_modeline_commands(b" set ts=4 sw=4: ignored"),
            vec![b"ts=4 sw=4\0".to_vec()]
        );
        assert_eq!(
            extract_modeline_commands(b" se fmr=\\:,\\:: ignored"),
            vec![b"fmr=:,:\0".to_vec()]
        );
        // `set ` without terminating `:` stops without emitting.
        assert!(extract_modeline_commands(b" set ts=4").is_empty());
    }

    #[test]
    fn close_buffer_action_resolution() {
        assert_eq!(
            resolve_close_buffer_actions(0, false, b' '),
            (false, false, false)
        );
        assert_eq!(
            resolve_close_buffer_actions(0, false, b'u'),
            (true, false, false)
        );
        assert_eq!(
            resolve_close_buffer_actions(0, false, b'd'),
            (true, true, false)
        );
        assert_eq!(
            resolve_close_buffer_actions(0, false, b'w'),
            (true, true, true)
        );
        assert_eq!(
            resolve_close_buffer_actions(super::super::DELETE_BUFFER_ACTION, false, b' '),
            (true, true, false)
        );
        assert_eq!(
            resolve_close_buffer_actions(super::super::WIPE_ACTION, false, b' '),
            (true, true, true)
        );
        // Terminal buffers escalate any non-zero action to wipe, while hide stays untouched.
        assert_eq!(
            resolve_close_buffer_actions(0, true, b'w'),
            (false, false, false)
        );
        assert_eq!(
            resolve_close_buffer_actions(1, true, b' '),
            (true, true, true)
        );
    }

    #[test]
    fn raw_xfmark_layout_and_completion_reordering_invariants() {
        assert_eq!(
            core::mem::size_of::<RawXfMark>(),
            super::super::EXTENDED_MARK_SIZE
        );
        let mut out = [0u32; 4];
        reorder_buffer_completions(&[10, 20, 30, 40], true, &mut out);
        assert_eq!(out, [20, 30, 40, 10]);

        reorder_buffer_completions(&[10, 20, 30, 40], false, &mut out);
        assert_eq!(out, [10, 20, 30, 40]);

        let mut single = [0u32; 1];
        reorder_buffer_completions(&[99], true, &mut single);
        assert_eq!(single, [99]);

        let mut empty: [u32; 0] = [];
        reorder_buffer_completions(&[], true, &mut empty);
    }
}
