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
fn buf_valid_in_list(target: BufHandle, mut current: Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> bool {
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
unsafe fn bufref_valid(reference: *mut BufferRef) -> bool {
    // SAFETY: Caller passes a valid `BufferRef` pointer on the main thread.
    unsafe {
        if (*reference).free_count
            == *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count()
        {
            return true;
        }
        buf_valid((*reference).buffer)
            && reovim_base::typed_refs::LiveBuffer::from_raw((*reference).buffer)
                .is_some_and(|b| b.number() == (*reference).number)
    }
}
export!(reovim_bufref_valid,bufref_valid,(reference:*mut BufferRef)->bool);
unsafe fn curbuf_reusable() -> bool {
    let Some(buf) = super::host::curbuf_live() else {
        return false;
    };
    let ptr = buf.as_ptr();
    let has_full_name = !buf.read(reovim_base::typed_refs::buf::FULL_NAME).is_null();
    let window_count = buf.read(reovim_base::typed_refs::buf::WINDOWS);
    let has_terminal = !buf.read(reovim_base::typed_refs::buf::TERMINAL).is_null();
    if !should_reuse_buffer(has_full_name, window_count, has_terminal, true, false, false) {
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
            super::host::buffer_type(ptr, false),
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
export!(reovim_curbuf_reusable,curbuf_reusable,()->bool);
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
unsafe fn buflist_nr2name(number: i32, full: i32, help: i32) -> *mut u8 {
    // SAFETY: Looks up live buffer by number and formats its filename on the main thread.
    unsafe {
        let Some(buf) = BufHandle::from_raw(buflist_findnr(number)) else {
            return ptr::null_mut();
        };
        let buffer = buf.as_ptr();
        eval_retired::reovim_buffer_replace_home(
            if help != 0 { buffer } else { ptr::null_mut() },
            load(
                buffer,
                if full != 0 {
                    crate::value::window::BUFFER_FULL_NAME
                } else {
                    crate::value::window::BUF_FNAME
                },
            ),
        )
    }
}
export!(reovim_buflist_nr2name,buflist_nr2name,(number:i32,full:i32,help:i32)->*mut u8);
/// Pure Safe Rust check whether a `wininfo` entry represents a diff window in another tabpage.
fn wininfo_other_tab_diff_live(diff: i32, win: Option<WindowRef>) -> bool {
    diff != 0
        && !super::host::curtab_live()
            .zip(win)
            .is_some_and(|(ct, w)| tabpage_win_valid_live(ct, w))
}
unsafe fn find_wininfo(buffer: *mut c_void, options: bool, skip_diff: bool) -> *mut c_void {
    use reovim_base::typed_refs::{LiveBuffer, LiveWindow, buf};
    // SAFETY: Caller guarantees `buffer` is a live `buf_T` with initialized `b_wininfo` list.
    unsafe {
        let Some(live_buf) = LiveBuffer::from_raw(buffer) else {
            return ptr::null_mut();
        };
        let count = live_buf.read(buf::INFOS_SIZE);
        let items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
        let infos = if count == 0 || items.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(items, count)
        };
        let cur_win = super::host::curwin_live().map(LiveWindow::raw);
        for &info in infos {
            let win_ref = WindowRef::from_raw(load(info, super::INFO_WINDOW));
            let same_window = win_ref == cur_win && cur_win.is_some();
            let other_tab_diff = same_window
                && skip_diff
                && wininfo_other_tab_diff_live(load::<i32>(info, super::INFO_DIFF), win_ref);
            let optset = options && load::<bool>(info, super::INFO_OPTSET);
            if matches_wininfo_primary(same_window, skip_diff, other_tab_diff, options, optset) {
                return info;
            }
        }
        if skip_diff {
            for &info in infos {
                let window = load::<*mut c_void>(info, super::INFO_WINDOW);
                let other_tab_diff = wininfo_other_tab_diff_live(
                    load::<i32>(info, super::INFO_DIFF),
                    WindowRef::from_raw(window),
                );
                let optset = options && load::<bool>(info, super::INFO_OPTSET);
                let same_buffer = LiveWindow::from_raw(window)
                    .and_then(LiveWindow::buffer)
                    .is_some_and(|b| b == live_buf);
                if matches_wininfo_fallback(other_tab_diff, options, optset, same_buffer) {
                    return info;
                }
            }
        } else if let Some(&info) = infos.first() {
            return info;
        }
        ptr::null_mut()
    }
}
export!(reovim_find_wininfo,find_wininfo,(buffer:*mut c_void,options:bool,skip_diff:bool)->*mut c_void);
unsafe fn buflist_findfmark(buffer: *mut c_void) -> *mut c_void {
    // SAFETY: Caller guarantees `buffer` is a live `buf_T`.
    unsafe {
        let info = find_wininfo(buffer, false, false);
        if info.is_null() {
            super::host::default_fmark()
        } else {
            field(info, super::INFO_MARK)
        }
    }
}
export!(reovim_buflist_findfmark,buflist_findfmark,(buffer:*mut c_void)->*mut c_void);
unsafe fn buflist_name_nr(number: i32, name: *mut *mut u8, line: *mut i32) -> i32 {
    // SAFETY: Caller passes writable `name`/`line` out-pointers on the main thread.
    unsafe {
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buflist_findnr(number))
        else {
            return 0;
        };
        let fname = live_buf.read(reovim_base::typed_refs::buf::FNAME);
        if fname.is_null() {
            return 0;
        }
        *name = fname;
        let mark = buflist_findfmark(live_buf.as_ptr());
        *line = load::<crate::value::mbyte::Position>(mark, crate::value::window::FMARK_POSITION).line;
        1
    }
}
export!(reovim_buflist_name_nr,buflist_name_nr,(number:i32,name:*mut *mut u8,line:*mut i32)->i32);
unsafe fn getaltfname(message: bool) -> *mut u8 {
    // SAFETY: Queries alternate buffer filename on the main thread.
    unsafe {
        let mut filename = ptr::null_mut();
        let mut line = 0;
        if buflist_name_nr(0, &mut filename, &mut line) == 0 {
            if message {
                super::host::window_command_error(0, 0);
            }
            ptr::null_mut()
        } else {
            filename
        }
    }
}
export!(reovim_getaltfname,getaltfname,(message:bool)->*mut u8);
unsafe fn buflist_getfpos() {
    use reovim_base::typed_refs::win;
    let (Some(cur_buf), Some(mut cur_win)) =
        (super::host::curbuf_live(), super::host::curwin_live_mut())
    else {
        return;
    };
    // SAFETY: `cur_buf` and `cur_win` are live on the editor main thread.
    unsafe {
        let mark = buflist_findfmark(cur_buf.as_ptr());
        let position =
            load::<crate::value::mbyte::Position>(mark, crate::value::window::FMARK_POSITION);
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
export!(reovim_buflist_getfpos,buflist_getfpos,()->());
unsafe fn buf_hide(buffer: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `buffer` is null or a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer) else {
            return false;
        };
        let bh_first = live_buf
            .read_cstr_bytes(reovim_base::typed_refs::buf::HIDDEN)
            .first()
            .copied()
            .unwrap_or(0);
        should_hide_buffer(
            bh_first,
            *super::HIDDEN_OPTION != 0,
            *super::COMMAND_FLAGS & super::HIDE_FLAG != 0,
        )
    }
}
export!(reovim_buf_hide,buf_hide,(buffer:*mut c_void)->bool);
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
unsafe fn clear_wininfo(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let count = load::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE);
        let items = load::<*mut *mut c_void>(buffer, crate::value::window::BUFFER_INFOS_ITEMS);
        for index in 0..count {
            free_wininfo(*items.add(index), buffer);
        }
        *field::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE) = 0;
    }
}
export!(reovim_clear_wininfo,clear_wininfo,(buffer:*mut c_void)->());
unsafe fn buflist_setfpos(buffer: *mut c_void,
    window: *mut c_void,
    mut line: i32,
    col: i32,
    copy_options: bool,
) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let count = load::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE);
        let items = load::<*mut *mut c_void>(buffer, crate::value::window::BUFFER_INFOS_ITEMS);
        let found = (0..count)
            .find(|&index| load::<*mut c_void>(*items.add(index), super::INFO_WINDOW) == window);
        let info = if let Some(index) = found {
            let info = *items.add(index);
            ptr::copy(items.add(index + 1), items.add(index), count - index - 1);
            *field::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE) = count - 1;
            if copy_options && load::<bool>(info, super::INFO_OPTSET) {
                super::host::clear_options(field::<u8>(info, super::INFO_OPTIONS).cast());
                super::host::delete_folds(buffer, field::<u8>(info, super::INFO_FOLDS).cast());
            }
            info
        } else {
            let info = crate::allocation::xmalloc(super::INFO_SIZE);
            ptr::write_bytes(info.cast::<u8>(), 0, super::INFO_SIZE);
            *field::<*mut c_void>(info, super::INFO_WINDOW) = window;
            if line == 0 {
                line = 1;
            }
            info
        };
        if line != 0 {
            let position = field::<crate::value::mbyte::Position>(
                field::<u8>(info, super::INFO_MARK).cast(),
                crate::value::window::FMARK_POSITION,
            );
            (*position).line = line;
            (*position).col = col;
            if !window.is_null() {
                eval_retired::reovim_buffer_history_view(info, window);
            }
        }
        if !window.is_null() {
            *field::<i32>(info, super::INFO_CHANGE) = load(window, super::WIN_CHANGELIST_INDEX);
            if copy_options {
                super::host::copy_options_raw(
                    field::<u8>(window, crate::value::window::WIN_ONEBUF_OPTIONS).cast(),
                    field::<u8>(info, super::INFO_OPTIONS).cast(),
                );
                *field::<bool>(info, super::INFO_MANUAL) = load(window, super::WINDOW_MANUAL);
                super::host::clone_folds(
                    field::<u8>(window, super::WINDOW_FOLDS).cast(),
                    field::<u8>(info, super::INFO_FOLDS).cast(),
                );
                *field::<bool>(info, super::INFO_OPTSET) = true;
            }
        }
        eval_retired::reovim_buffer_history_push(buffer);
        let items = load::<*mut *mut c_void>(buffer, crate::value::window::BUFFER_INFOS_ITEMS);
        let count = load::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE);
        ptr::copy(items, items.add(1), count - 1);
        *items = info;
    }
}
export!(reovim_buflist_setfpos,buflist_setfpos,(buffer:*mut c_void,window:*mut c_void,line:i32,col:i32,copy_options:bool)->());
unsafe fn get_winopts(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let window = *super::host::current_win();
        let options = field::<u8>(window, crate::value::window::WIN_ONEBUF_OPTIONS).cast();
        super::host::clear_options(options);
        super::host::clear_folds(window);
        let info = find_wininfo(buffer, true, true);
        let other = if info.is_null() {
            ptr::null_mut()
        } else {
            load::<*mut c_void>(info, super::INFO_WINDOW)
        };
        let other_minimal = !other.is_null()
            && load::<i32>(field::<u8>(other, crate::value::window::WIN_CONFIG).cast(), super::CONFIG_STYLE)
                == super::MINIMAL_STYLE;
        let source = if !info.is_null()
            && other != window
            && !other.is_null()
            && load::<*mut c_void>(other, crate::value::window::WIN_BUFFER) == buffer
            && !other_minimal
        {
            Some((
                field::<u8>(other, crate::value::window::WIN_ONEBUF_OPTIONS).cast(),
                load::<bool>(other, super::WINDOW_MANUAL),
                field::<u8>(other, super::WINDOW_FOLDS).cast(),
            ))
        } else if !info.is_null()
            && load::<bool>(info, super::INFO_OPTSET)
            && (other.is_null() || other == window || !other_minimal)
        {
            Some((
                field::<u8>(info, super::INFO_OPTIONS).cast(),
                load::<bool>(info, super::INFO_MANUAL),
                field::<u8>(info, super::INFO_FOLDS).cast(),
            ))
        } else {
            None
        };
        if let Some((source, manual, folds)) = source {
            super::host::copy_options_raw(source, options);
            *field::<bool>(window, super::WINDOW_MANUAL) = manual;
            *field::<bool>(window, super::WINDOW_FOLDINVALID) = true;
            super::host::clone_folds(folds, field::<u8>(window, super::WINDOW_FOLDS).cast());
        } else {
            super::host::copy_options_raw(field::<u8>(window, super::WIN_ALLBUF_OPTIONS).cast(), options);
        }
        if !info.is_null() {
            *field::<i32>(window, super::WIN_CHANGELIST_INDEX) = load(info, super::INFO_CHANGE);
        }
        if load::<i32>(field::<u8>(window, crate::value::window::WIN_CONFIG).cast(), super::CONFIG_STYLE) == super::MINIMAL_STYLE
        {
            crate::value::window::eval_retired::reovim_buffer_didset_options(window, false);
            win_set_minimal_style(window);
        }
        if *super::FOLDLEVEL_START >= 0 {
            *field::<i64>(window, crate::value::window::WINDOW_FOLDLEVEL) = *super::FOLDLEVEL_START;
        }
        crate::value::window::eval_retired::reovim_buffer_didset_options(window, false);
    }
}
export!(reovim_get_winopts,get_winopts,(buffer:*mut c_void)->());
fn bt_nofilename_live(live_buf: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    let bt = live_buf.read_cstr_bytes(reovim_base::typed_refs::buf::BUFTYPE);
    let has_terminal = !live_buf.read(reovim_base::typed_refs::buf::TERMINAL).is_null();
    buftype_has_no_filename(bt, has_terminal)
}

fn bt_dontwrite_live(live_buf: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    let bt = live_buf.read_cstr_bytes(reovim_base::typed_refs::buf::BUFTYPE);
    let has_terminal = !live_buf.read(reovim_base::typed_refs::buf::TERMINAL).is_null();
    buftype_is_dontwrite(bt, has_terminal)
}

pub unsafe fn bt_nofilename(buffer: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `buffer` is null or a live `buf_T` on the main thread.
    unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(buffer) }.is_some_and(bt_nofilename_live)
}
export!(reovim_bt_nofilename,bt_nofilename,(buffer:*mut c_void)->bool);
unsafe fn bt_dontwrite(buffer: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `buffer` is null or a live `buf_T` on the main thread.
    unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(buffer) }.is_some_and(bt_dontwrite_live)
}
export!(reovim_bt_dontwrite,bt_dontwrite,(buffer:*mut c_void)->bool);
unsafe fn bt_dontwrite_msg(buffer: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `buffer` is null or a live `buf_T` on the main thread.
    if unsafe { bt_dontwrite(buffer) } {
        super::host::buffer_write_error();
        true
    } else {
        false
    }
}
export!(reovim_bt_dontwrite_msg,bt_dontwrite_msg,(buffer:*mut c_void)->bool);
unsafe fn buf_spname(buffer: *mut c_void) -> *mut u8 {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_buf) = LiveBuffer::from_raw(buffer) else {
            return ptr::null_mut();
        };
        let kind = load::<*const u8>(buffer, super::BUFFER_BUFTYPE);
        let bt_first = *kind;
        if bt_first == b'q' {
            return super::host::buffer_label(i32::from(
                live_buf.number() != crate::upcalls_features::reovim_upcall_feat_qf_stack_get_bufnr(),
            ));
        }
        let name = live_buf.read(buf::FNAME);
        if bt_nofilename(buffer) {
            if !name.is_null() {
                return name;
            }
            return super::host::buffer_label(special_buffer_label_id(
                buffer == *super::host::cmdwin_buffer(),
                bt_first,
            ));
        }
        if name.is_null() {
            reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
                .map_or_else(super::host::no_name, buf_get_fname_live)
        } else {
            ptr::null_mut()
        }
    }
}
export!(reovim_buf_spname,buf_spname,(buffer:*mut c_void)->*mut u8);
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
unsafe fn value_change(text: *mut u8, last: *mut *mut u8) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let old = *last;
        if text.is_null() != old.is_null()
            || (!text.is_null()
                && !old.is_null()
                && CStr::from_ptr(text.cast()).to_bytes() != CStr::from_ptr(old.cast()).to_bytes())
        {
            crate::allocation::xfree(old.cast());
            if text.is_null() {
                *last = ptr::null_mut();
                super::host::reset_title();
            } else {
                let bytes = CStr::from_ptr(text.cast()).to_bytes_with_nul();
                let copy = crate::allocation::xmalloc(bytes.len()).cast::<u8>();
                ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len());
                *last = copy;
                return true;
            }
        }
        false
    }
}
export!(reovim_value_change,value_change,(text:*mut u8,last:*mut *mut u8)->bool);
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct BufferFileId {
    inode: u64,
    device: u64,
}
unsafe fn buf_set_file_id(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let name = load::<*mut u8>(buffer, crate::value::window::BUF_FNAME);
        let mut id = core::mem::MaybeUninit::<BufferFileId>::uninit();
        let valid = !name.is_null() && super::host::file_id(name, id.as_mut_ptr().cast());
        *field::<bool>(buffer, super::BUFFER_FILE_ID_VALID) = valid;
        if valid {
            *field::<BufferFileId>(buffer, super::BUFFER_FILE_ID) = id.assume_init();
        }
    }
}
export!(reovim_buf_set_file_id,buf_set_file_id,(buffer:*mut c_void)->());
fn buf_same_file_id_live(valid: bool, buf_id: BufferFileId, id: &BufferFileId) -> bool {
    valid && buf_id == *id
}
unsafe fn otherfile_buf(buffer: *mut c_void,
    filename: *mut u8,
    mut id: *mut c_void,
    mut valid: bool,
) -> bool {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    // SAFETY: Caller passes a live `buf_T*`, nullable `filename`, and optional `BufferFileId*`.
    unsafe {
        let Some(b) = LiveBuffer::from_raw(buffer) else {
            return true;
        };
        let full = b.read(buf::FULL_NAME);
        if filename.is_null() || *filename == 0 || full.is_null() {
            return true;
        }
        if super::host::compare_filename(filename, full) == 0 {
            return false;
        }
        let mut local = core::mem::MaybeUninit::<BufferFileId>::uninit();
        if id.is_null() {
            id = local.as_mut_ptr().cast();
            valid = super::host::file_id(filename, id.cast());
        }
        if !valid {
            return true;
        }
        let target_id = &*id.cast::<BufferFileId>();
        let read_buf_id = |buf_ref: LiveBuffer<'_>| -> BufferFileId {
            *buf_ref.field_ptr(buf::FILE_ID).cast::<BufferFileId>()
        };
        if buf_same_file_id_live(b.read(buf::FILE_ID_VALID), read_buf_id(b), target_id) {
            buf_set_file_id(b.as_ptr());
            if buf_same_file_id_live(b.read(buf::FILE_ID_VALID), read_buf_id(b), target_id) {
                return false;
            }
        }
        true
    }
}
export!(reovim_otherfile_buf,otherfile_buf,(buffer:*mut c_void,filename:*mut u8,id:*mut c_void,valid:bool)->bool);
unsafe fn buflist_findname_file_id(
    filename: *mut u8,
    id: *mut c_void,
    valid: bool,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut cur = super::host::lastbuf_live();
        while let Some(buf) = cur {
            let ptr = buf.as_ptr();
            if buf.read(reovim_base::typed_refs::buf::FLAGS) & crate::value::window::DUMMY_BUFFER_FLAG == 0
                && !otherfile_buf(ptr, filename, id, valid)
            {
                return ptr;
            }
            cur = buf.prev();
        }
        ptr::null_mut()
    }
}
export!(reovim_buflist_findname_file_id,buflist_findname_file_id,(filename:*mut u8,id:*mut c_void,valid:bool)->*mut c_void);
unsafe fn buflist_findname(filename: *mut u8) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut id = core::mem::MaybeUninit::<BufferFileId>::uninit();
        let valid = super::host::file_id(filename, id.as_mut_ptr().cast());
        buflist_findname_file_id(filename, id.as_mut_ptr().cast(), valid)
    }
}
export!(reovim_buflist_findname,buflist_findname,(filename:*mut u8)->*mut c_void);
unsafe fn buflist_findname_exp(filename: *mut u8) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let full = super::host::full_name(filename);
        if full.is_null() {
            return ptr::null_mut();
        }
        let buffer = buflist_findname(full);
        crate::allocation::xfree(full.cast());
        buffer
    }
}
export!(reovim_buflist_findname_exp,buflist_findname_exp,(filename:*mut u8)->*mut c_void);

unsafe fn buflist_slash_adjust() {
    let mut cur = super::host::firstbuf_live();
    while let Some(buf) = cur {
        for name in [
            buf.read(reovim_base::typed_refs::buf::FULL_NAME),
            buf.read(reovim_base::typed_refs::buf::SFNAME),
        ] {
            if !name.is_null() {
                // SAFETY: `name` is a live NUL-terminated buffer filename owned by `buf`.
                unsafe {
                    super::host::slash_adjust(name);
                }
            }
        }
        cur = buf.next();
    }
}
export!(reovim_buflist_slash_adjust,buflist_slash_adjust,()->());
unsafe fn can_unload_buffer(buffer: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer) else {
            return true;
        };
        let target_buf = Some(live_buf.raw());
        let mut can_unload = live_buf.read(reovim_base::typed_refs::buf::LOCKED) == 0;
        if can_unload
            && reovim_base::editor_globals::updating_screen()
            && super::host::windows_iter()
                .any(|w| w.as_live().buffer().map(|b| b.raw()) == target_buf)
        {
            can_unload = false;
        }
        if can_unload && live_buf.read(reovim_base::typed_refs::buf::SAVING) {
            can_unload = false;
        }
        if !can_unload {
            let mut name = live_buf.read(reovim_base::typed_refs::buf::FNAME);
            if name.is_null() {
                name = live_buf.read(reovim_base::typed_refs::buf::FULL_NAME);
            }
            let name_str = if name.is_null() {
                "[No Name]"
            } else {
                CStr::from_ptr(name.cast()).to_str().unwrap_or("")
            };
            super::host::buffer_in_use_error(name_str);
        }
        can_unload
    }
}
export!(reovim_can_unload_buffer,can_unload_buffer,(buffer:*mut c_void)->bool);
unsafe fn buf_close_terminal(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(mut live_buf) = reovim_base::typed_refs::LiveBufferMut::from_raw(buffer) else {
            return;
        };
        debug_assert!(!live_buf.read(reovim_base::typed_refs::buf::TERMINAL).is_null());
        let locked = live_buf.read(reovim_base::typed_refs::buf::LOCKED);
        live_buf.write(reovim_base::typed_refs::buf::LOCKED, locked + 1);
        eval_retired::reovim_buffer_terminal_close(field(buffer, crate::value::window::BUF_TERMINAL));
        let locked = live_buf.read(reovim_base::typed_refs::buf::LOCKED);
        live_buf.write(reovim_base::typed_refs::buf::LOCKED, locked - 1);
    }
}
export!(reovim_buf_close_terminal,buf_close_terminal,(buffer:*mut c_void)->());
unsafe fn buf_clear_file(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(mut live_buf) = reovim_base::typed_refs::LiveBufferMut::from_raw(buffer) else {
            return;
        };
        live_buf.write(reovim_base::typed_refs::buf::LINES, 1);
        super::host::unchanged_buffer(buffer);
        live_buf.write(reovim_base::typed_refs::buf::EOF, 0);
        *field::<i32>(buffer, crate::value::window::BUFFER_START_EOF) = 0;
        live_buf.write(reovim_base::typed_refs::buf::BOM, 0);
        *field::<i32>(buffer, crate::value::window::BUFFER_START_BOM) = 0;
        live_buf.write(reovim_base::typed_refs::buf::EOL, 1);
        *field::<i32>(buffer, crate::value::window::BUFFER_START_EOL) = 1;
        live_buf.write(reovim_base::typed_refs::buf::MEMFILE, ptr::null_mut());
        live_buf.write(
            reovim_base::typed_refs::buf::MLFLAGS,
            crate::value::window::EMPTY_ML_FLAG,
        );
    }
}
export!(reovim_buf_clear_file,buf_clear_file,(buffer:*mut c_void)->());
unsafe fn buf_clear() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let count = load::<i32>(*super::host::current_buf(), crate::value::window::BUF_LINES);
        super::host::free_extmarks(*super::host::current_buf());
        while load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_MLFLAGS) & crate::value::window::EMPTY_ML_FLAG == 0 {
            super::host::delete_first_line();
        }
        super::host::deleted_lines(count);
    }
}
export!(reovim_buf_clear,buf_clear,()->());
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
    line != end
        || (!is_binary && fixeol)
        || (line != noeol_line && (line != line_count || eol))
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

unsafe fn trigger_undo_ftplugin(buffer: *mut c_void, window: *mut c_void) {
    use reovim_base::typed_refs::{LiveBufferMut, LiveWindowMut, buf, win};
    // SAFETY: Caller passes live writable `buf_T*` and `win_T*` on the editor main thread.
    unsafe {
        let (Some(mut b), Some(mut w)) = (
            LiveBufferMut::from_raw(buffer),
            LiveWindowMut::from_raw(window),
        ) else {
            return;
        };
        let was_locked = w.read(win::LOCKED);
        *retired::reovim_window_split_lock() += 1;
        *retired::reovim_window_close_lock() += 1;
        b.write(buf::LOCKED, b.read(buf::LOCKED) + 1);
        w.write(win::LOCKED, true);
        super::host::command(
            c"if exists('b:undo_ftplugin') | exe b:undo_ftplugin | endif"
                .as_ptr()
                .cast(),
        );
        b.write(buf::LOCKED, b.read(buf::LOCKED) - 1);
        w.write(win::LOCKED, was_locked);
        *retired::reovim_window_split_lock() -= 1;
        *retired::reovim_window_close_lock() -= 1;
    }
}
export!(reovim_trigger_undo_ftplugin,trigger_undo_ftplugin,(buffer:*mut c_void,window:*mut c_void)->());
unsafe fn buf_ensure_loaded(buffer: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe {
        if reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
            .is_some_and(reovim_base::typed_refs::LiveBuffer::is_loaded)
        {
            return true;
        }
        let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        let context = context.as_mut_ptr().cast();
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(context, buffer);
        let status = open_buffer(false, ptr::null_mut(), 0);
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(context);
        status != 0
    }
}
export!(reovim_buf_ensure_loaded,buf_ensure_loaded,(buffer:*mut c_void)->bool);
unsafe fn do_autochdir() {
    use reovim_base::typed_refs::buf;
    // SAFETY: Main-thread autochdir check against `curbuf->b_ffname`.
    unsafe {
        if *super::AUTO_CHDIR_OPTION != 0
            && *super::STARTING == 0
            && let Some(cur_buf) = super::host::curbuf_live()
        {
            let name = cur_buf.read(buf::FULL_NAME);
            if !name.is_null() && eval_retired::reovim_buffer_chdir_file(name) == 1 {
                *super::LAST_CHDIR_REASON = c"autochdir".as_ptr().cast_mut().cast();
                eval_retired::reovim_window_shorten_names();
            }
        }
    }
}
export!(reovim_do_autochdir,do_autochdir,()->());
unsafe fn buf_name_changed(buffer: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer) else {
            return;
        };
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
        super::host::memline_timestamp(live_buf.as_ptr());
    }
}
export!(reovim_buf_name_changed,buf_name_changed,(buffer:*mut c_void)->());
unsafe fn fname_expand(_buffer: *mut c_void,
    full: *mut *mut u8,
    short: *mut *mut u8,
) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if (*full).is_null() {
            return;
        }
        if (*short).is_null() {
            *short = *full;
        }
        *full = eval_retired::fix_fname(*full);
        #[cfg(target_os = "windows")]
        if load::<i32>(_buffer, crate::value::window::BUFFER_BINARY) == 0 {
            let resolved = eval_retired::reovim_buffer_resolve_shortcut(*full);
            if !resolved.is_null() {
                ((*h.values).free)((*full).cast());
                *full = resolved;
                *short = resolved;
            }
        }
    }
}
export!(reovim_fname_expand,fname_expand,(buffer:*mut c_void,full:*mut *mut u8,short:*mut *mut u8)->());
unsafe fn buf_set_name(number: i32, name: *mut u8) {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    // SAFETY: Caller passes a valid NUL-terminated `name` on the editor main thread.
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
        let bytes = CStr::from_ptr(name.cast()).to_bytes_with_nul();
        let copy = crate::allocation::xmalloc(bytes.len()).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len());
        b.write(buf::FULL_NAME, copy);
        b.write(buf::SFNAME, ptr::null_mut());
        fname_expand(
            b.as_ptr(),
            b.field_ptr(buf::FULL_NAME),
            b.field_ptr(buf::SFNAME),
        );
        let updated_short = b.read(buf::SFNAME);
        b.write(buf::FNAME, updated_short);
    }
}
export!(reovim_buf_set_name,buf_set_name,(number:i32,name:*mut u8)->());
unsafe fn buf_open_scratch(number: i32, name: *mut u8) -> i32 {
    use reovim_base::typed_refs::win;
    // SAFETY: Main-thread scratch buffer open and option initialization.
    unsafe {
        if super::host::edit_scratch(number) == 0 {
            return 0;
        }
        if !name.is_null() {
            super::host::autocmd(super::EVENT_FILEPRE);
            setfname(*super::host::current_buf(), name, ptr::null_mut(), true);
            super::host::autocmd(super::EVENT_FILEPOST);
        }
        super::host::scratch_options();
        if let Some(mut cw) = super::host::curwin_live_mut() {
            cw.write(win::SCROLLBIND, 0);
            cw.write(win::CURSORBIND, 0);
        }
        1
    }
}
export!(reovim_buf_open_scratch,buf_open_scratch,(number:i32,name:*mut u8)->i32);
unsafe fn buf_set_changedtick(buffer: *mut c_void, tick: i64) {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    // SAFETY: Caller passes a live writable `buf_T*` on the editor main thread.
    unsafe {
        let Some(mut b) = LiveBufferMut::from_raw(buffer) else {
            return;
        };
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
export!(reovim_buf_set_changedtick,buf_set_changedtick,(buffer:*mut c_void,tick:i64)->());
unsafe fn read_buffer_into(buffer: *mut c_void,
    start: i32,
    end: i32,
    builder: *mut c_void,
) {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    // SAFETY: Caller passes a live `buf_T*` and writable string builder on the main thread.
    unsafe {
        let Some(b) = LiveBuffer::from_raw(buffer) else {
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
                let output =
                    core::slice::from_raw_parts_mut(output, len + usize::from(append_nl));
                encode_buffer_line_bytes(input, output, append_nl);
            }
            line = line.wrapping_add(1);
            if line > end {
                break;
            }
        }
    }
}
export!(reovim_read_buffer_into,read_buffer_into,(buffer:*mut c_void,start:i32,end:i32,builder:*mut c_void)->());

unsafe fn clear_buffer_string(buffer: *mut c_void, offset: usize) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let slot = field::<*mut u8>(buffer, offset);
        super::host::free_string_option(*slot);
        *slot = super::host::empty_option();
    }
}
unsafe fn free_buf_options(buffer: *mut c_void, free_file: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if free_file {
            clear_buffer_string(buffer, super::CLEANUP_B_P_FENC);
            clear_buffer_string(buffer, super::CLEANUP_B_P_FF);
            clear_buffer_string(buffer, super::CLEANUP_B_P_BH);
            clear_buffer_string(buffer, crate::value::window::CLEANUP_B_P_BT);
        }
        clear_buffer_string(buffer, super::CLEANUP_B_P_DEF);
        clear_buffer_string(buffer, super::CLEANUP_B_P_INC);
        clear_buffer_string(buffer, super::CLEANUP_B_P_INEX);
        clear_buffer_string(buffer, super::CLEANUP_B_P_INDE);
        clear_buffer_string(buffer, super::CLEANUP_B_P_INDK);
        clear_buffer_string(buffer, super::CLEANUP_B_P_FP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_FEX);
        clear_buffer_string(buffer, super::CLEANUP_B_P_KP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_MPS);
        clear_buffer_string(buffer, super::CLEANUP_B_P_FO);
        clear_buffer_string(buffer, super::CLEANUP_B_P_FLP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_ISK);
        clear_buffer_string(buffer, super::CLEANUP_B_P_VSTS);
        let slot = field::<*mut c_void>(buffer, super::CLEANUP_B_P_VSTS_NOPASTE);
        crate::allocation::xfree(*slot);
        *slot = ptr::null_mut();
        let slot = field::<*mut c_void>(buffer, super::CLEANUP_B_P_VSTS_ARRAY);
        crate::allocation::xfree(*slot);
        *slot = ptr::null_mut();
        clear_buffer_string(buffer, super::CLEANUP_B_P_VTS);
        let slot = field::<*mut c_void>(buffer, super::CLEANUP_B_P_VTS_ARRAY);
        crate::allocation::xfree(*slot);
        *slot = ptr::null_mut();
        clear_buffer_string(buffer, super::CLEANUP_B_P_KEYMAP);
        super::host::clear_keymap(field::<u8>(buffer, super::CLEANUP_B_KMAP_GA).cast());
        crate::garray::reovim_ga_clear(field(buffer, super::CLEANUP_B_KMAP_GA));
        clear_buffer_string(buffer, super::CLEANUP_B_P_COM);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CMS);
        clear_buffer_string(buffer, super::CLEANUP_B_P_NF);
        clear_buffer_string(buffer, super::CLEANUP_B_P_SYN);
        clear_buffer_string(buffer, super::CLEANUP_B_S_B_SYN_ISK);
        clear_buffer_string(buffer, super::CLEANUP_B_S_B_P_SPC);
        clear_buffer_string(buffer, super::CLEANUP_B_S_B_P_SPF);
        super::host::free_regex(load(buffer, super::CLEANUP_B_S_B_CAP_PROG));
        *field::<*mut c_void>(buffer, super::CLEANUP_B_S_B_CAP_PROG) = ptr::null_mut();
        clear_buffer_string(buffer, super::CLEANUP_B_S_B_P_SPL);
        clear_buffer_string(buffer, super::CLEANUP_B_S_B_P_SPO);
        clear_buffer_string(buffer, crate::value::window::CLEANUP_B_P_SUA);
        clear_buffer_string(buffer, super::CLEANUP_B_P_FT);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CINK);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CINO);
        clear_buffer_string(buffer, super::CLEANUP_B_P_LOP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CINSD);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CINW);
        clear_buffer_string(buffer, super::CLEANUP_B_P_COT);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CPT);
        clear_buffer_string(buffer, super::CLEANUP_B_P_CFU);
        super::host::free_callback(field::<u8>(buffer, super::CLEANUP_B_CFU_CB).cast());
        clear_buffer_string(buffer, super::CLEANUP_B_P_OFU);
        super::host::free_callback(field::<u8>(buffer, super::CLEANUP_B_OFU_CB).cast());
        clear_buffer_string(buffer, super::CLEANUP_B_P_TSRFU);
        super::host::free_callback(field::<u8>(buffer, super::CLEANUP_B_TSRFU_CB).cast());
        super::host::clear_complete_callbacks(
            field::<u8>(buffer, super::CLEANUP_B_P_CPT_CB).cast(),
            load(buffer, super::CLEANUP_B_P_CPT_COUNT),
        );
        *field::<i32>(buffer, super::CLEANUP_B_P_CPT_COUNT) = 0;
        clear_buffer_string(buffer, super::CLEANUP_B_P_GEFM);
        clear_buffer_string(buffer, super::CLEANUP_B_P_GP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_MP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_EFM);
        clear_buffer_string(buffer, super::CLEANUP_B_P_EP);
        clear_buffer_string(buffer, super::CLEANUP_B_P_PATH);
        clear_buffer_string(buffer, super::CLEANUP_B_P_TAGS);
        clear_buffer_string(buffer, super::CLEANUP_B_P_TC);
        clear_buffer_string(buffer, super::CLEANUP_B_P_TFU);
        super::host::free_callback(field::<u8>(buffer, super::CLEANUP_B_TFU_CB).cast());
        clear_buffer_string(buffer, super::CLEANUP_B_P_FFU);
        super::host::free_callback(field::<u8>(buffer, super::CLEANUP_B_FFU_CB).cast());
        clear_buffer_string(buffer, super::CLEANUP_B_P_DICT);
        clear_buffer_string(buffer, super::CLEANUP_B_P_DIA);
        clear_buffer_string(buffer, super::CLEANUP_B_P_TSR);
        clear_buffer_string(buffer, super::CLEANUP_B_P_QE);
        *field::<i32>(buffer, super::CLEANUP_B_P_AC) = -1;
        *field::<i32>(buffer, crate::value::window::CLEANUP_B_P_AR) = -1;
        *field::<i32>(buffer, super::CLEANUP_B_P_FS) = -1;
        *field::<i64>(buffer, super::CLEANUP_B_P_UL) = super::NO_LOCAL_UNDO;
        clear_buffer_string(buffer, super::CLEANUP_B_P_LW);
        clear_buffer_string(buffer, super::CLEANUP_B_P_BKC);
        clear_buffer_string(buffer, super::CLEANUP_B_P_MENC);
    }
}
export!(reovim_free_buf_options,free_buf_options,(buffer:*mut c_void,free_file:bool)->());
unsafe fn free_buffer_stuff(buffer: *mut c_void, flags: i32) {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    // SAFETY: Caller passes a live writable `buf_T*` on the editor main thread.
    unsafe {
        let Some(mut b) = LiveBufferMut::from_raw(buffer) else {
            return;
        };
        if flags & 1 != 0 {
            clear_wininfo(b.as_ptr());
            free_buf_options(b.as_ptr(), true);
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
        super::host::clear_buffer_mappings(b.as_ptr(), false);
        super::host::clear_buffer_mappings(b.as_ptr(), true);
        let encoding = b.read(buf::START_ENCODING);
        crate::allocation::xfree(encoding.cast());
        b.write(buf::START_ENCODING, ptr::null_mut());
        super::host::free_buffer_callbacks(b.as_ptr());
    }
}
export!(reovim_free_buffer_stuff,free_buffer_stuff,(buffer:*mut c_void,flags:i32)->());
unsafe fn wipe_buffer(buffer: *mut c_void, autocommands: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !autocommands {
            crate::value::window::eval_retired::reovim_window_block(true);
        }
        close_buffer(ptr::null_mut(), buffer, super::WIPE_ACTION, false, true);
        if !autocommands {
            crate::value::window::eval_retired::reovim_window_block(false);
        }
    }
}
export!(reovim_wipe_buffer,wipe_buffer,(buffer:*mut c_void,autocommands:bool)->());
unsafe fn no_write_message_buf(buffer: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    let (running, num) = unsafe {
        let Some(b) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer) else {
            return;
        };
        let running = b
            .terminal_channel()
            .is_some_and(|ch| super::host::job_running(ch));
        (running, b.number())
    };
    super::host::modified_buffer_error(running, Some(num));
}
export!(reovim_no_write_message_buf,no_write_message_buf,(buffer:*mut c_void)->());
unsafe fn read_buffer(stdin: bool, args: *mut c_void, flags: i32) -> i32 {
    use reovim_base::typed_refs::{buf, win};
    let Some(cur_buf) = super::host::curbuf_live() else {
        return 0;
    };
    // SAFETY: Main-thread read into `curbuf` via `reovim_buffer_read_file`.
    unsafe {
        let silent = super::host::fileinfo_silent();
        let mut count = cur_buf.line_count();
        let mut status = eval_retired::reovim_buffer_read_file(
            if stdin {
                ptr::null_mut()
            } else {
                cur_buf.read(buf::FULL_NAME)
            },
            if stdin {
                ptr::null_mut()
            } else {
                cur_buf.read(buf::FNAME)
            },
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
            while super::host::curbuf_live()
                .is_some_and(|b| b.line_count() > count)
            {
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
export!(reovim_read_buffer,read_buffer,(stdin:bool,args:*mut c_void,flags:i32)->i32);
static MODELINE_ENTERED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
unsafe fn do_modelines(flags: i32) {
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
        line = super::host::curbuf_live().map_or(0, reovim_base::typed_refs::LiveBuffer::line_count);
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
export!(reovim_do_modelines,do_modelines,(flags:i32)->());
unsafe fn chk_modeline(line_number: i32, flags: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let line = eval_retired::reovim_buffer_get_line(*super::host::current_buf(), line_number);
        let line_len = eval_retired::reovim_buffer_get_line_len(*super::host::current_buf(), line_number) as usize;
        let text = CStr::from_ptr(line.cast()).to_bytes();
        let mut previous = None;
        let mut marker = None;
        for (index, &byte) in text.iter().enumerate() {
            if previous.is_none_or(|value| matches!(value, 9..=13 | b' ')) {
                let tail = &text[index..];
                if (previous.is_some() && tail.starts_with(b"ex:")) || tail.starts_with(b"vi:") {
                    marker = Some(index);
                    break;
                }
                if tail.starts_with(b"vim") || tail.starts_with(b"Vim") {
                    let relation = tail.get(3).copied().unwrap_or(0);
                    let mut cursor = line.add(
                        index
                            + if matches!(relation, b'<' | b'=' | b'>') {
                                4
                            } else {
                                3
                            },
                    );
                    let (version, consumed, ok) = reovim_base::text::try_getdigits_bytes(
                        core::ffi::CStr::from_ptr(cursor.cast()).to_bytes(),
                    );
                    if !ok {
                        continue;
                    }
                    cursor = cursor.add(consumed);
                    let minimum = i64::from(super::host::vim_version());
                    let colon = *cursor == b':';
                    let uppercase_set = if byte == b'V' && colon {
                        let mut after = cursor.add(1);
                        while matches!(*after, b' ' | b'\t') {
                            after = after.add(1);
                        }
                        CStr::from_ptr(after.cast()).to_bytes().starts_with(b"set")
                    } else {
                        true
                    };
                    if colon
                        && uppercase_set
                        && (relation == b':'
                            || (minimum >= version && relation.is_ascii_digit())
                            || (minimum < version && relation == b'<')
                            || (minimum > version && relation == b'>')
                            || (minimum == version && relation == b'='))
                    {
                        marker = Some(index);
                        break;
                    }
                }
            }
            previous = Some(byte);
        }
        let Some(mut start) = marker else {
            return 1;
        };
        loop {
            start += 1;
            if *line.add(start - 1) == b':' {
                break;
            }
        }
        let length = line_len - start;
        let copy = crate::allocation::xmalloc(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(line.add(start), copy, length);
        *copy.add(length) = 0;
        // No memline reference survives option callbacks; only this owned copy does.
        let depth = super::host::modeline_push(line_number);
        let mut end = copy.add(length);
        let mut cursor = copy;
        let mut status = 1;
        let mut done = false;
        while !done {
            while matches!(*cursor, b' ' | b'\t') {
                cursor = cursor.add(1);
            }
            if *cursor == 0 {
                break;
            }
            let mut boundary = cursor;
            while !matches!(*boundary, 0 | b':') {
                if *boundary == b'\\' && *boundary.add(1) == b':' {
                    ptr::copy(
                        boundary.add(1),
                        boundary,
                        end.offset_from(boundary.add(1)) as usize + 1,
                    );
                    end = end.sub(1);
                }
                boundary = boundary.add(1);
            }
            if *boundary == 0 {
                done = true;
            }
            let set = CStr::from_ptr(cursor.cast()).to_bytes();
            if set.starts_with(b"set ") || set.starts_with(b"se ") {
                if *boundary != b':' {
                    break;
                }
                done = true;
                cursor = cursor.add(if *cursor.add(2) == b' ' { 3 } else { 4 });
            }
            *boundary = 0;
            if *cursor != 0 {
                let secure = *super::MODELINE_SECURE;
                let context = *super::MODELINE_CONTEXT;
                *field::<i32>(super::MODELINE_CONTEXT.cast(), super::CONTEXT_ID) = super::MODELINE_SID;
                *field::<i32>(super::MODELINE_CONTEXT.cast(), super::CONTEXT_SEQUENCE) = 0;
                *field::<i32>(super::MODELINE_CONTEXT.cast(), super::CONTEXT_LINE) = line_number;
                *super::MODELINE_SECURE = 1;
                status = super::host::modeline_do_set(cursor, super::MODELINE_SET_FLAGS | flags);
                *super::MODELINE_SECURE = secure;
                *super::MODELINE_CONTEXT = context;
                if status == 0 {
                    break;
                }
            }
            cursor = if boundary == end {
                boundary
            } else {
                boundary.add(1)
            };
        }
        super::host::modeline_pop(depth);
        crate::allocation::xfree(copy.cast());
        status
    }
}
export!(reovim_chk_modeline,chk_modeline,(line_number:i32,flags:i32)->i32);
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
    let mut above = top.wrapping_sub(1).wrapping_add(win_fill.wrapping_sub(fill));
    if top == 1 && fill >= 1 {
        above = 0;
    }
    let below = line_count.wrapping_sub(botline).wrapping_add(1);
    (above, below)
}

unsafe fn get_rel_pos(window: *mut c_void, buffer: *mut u8, capacity: i32) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveWindow, win};
    // SAFETY: Caller passes a live `win_T*` and writable `buffer[..capacity]` on the main thread.
    unsafe {
        if capacity < 3 {
            return 0;
        }
        let Some(w) = LiveWindow::from_raw(window) else {
            return 0;
        };
        let top = w.read(win::TOPLINE);
        let fill = w.read(win::TOPFILL);
        let win_fill = super::host::get_window_fill(w.as_ptr(), top);
        let line_count = w.buffer().map_or(0, LiveBuffer::line_count);
        let (above, below) =
            compute_rel_pos_counts(top, fill, win_fill, line_count, w.read(win::BOTLINE));
        let (kind, percentage) =
            RelativePosition::from_counts(above, below, calc_percentage).to_kind_and_percent();
        let out = if capacity <= 0 || buffer.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(buffer, capacity as usize)
        };
        super::host::format_relative_position(out, kind, percentage)
    }
}
export!(reovim_get_rel_pos,get_rel_pos,(window:*mut c_void,buffer:*mut u8,capacity:i32)->i32);
unsafe fn fname_match(regex: *mut c_void,
    name: *mut u8,
    ignore_case: bool,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if name.is_null() || load::<*mut c_void>(regex, super::MATCH_PROGRAM).is_null() {
            return ptr::null_mut();
        }
        *field::<bool>(regex, super::MATCH_IGNORE_CASE) = *super::host::file_ignore_case() != 0 || ignore_case;
        if super::host::regex_execute(regex, name) {
            return name;
        }
        if !load::<*mut c_void>(regex, super::MATCH_PROGRAM).is_null() {
            let home = eval_retired::reovim_buffer_replace_home(ptr::null_mut(), name);
            let matches = super::host::regex_execute(regex, home);
            crate::allocation::xfree(home.cast());
            if matches {
                return name;
            }
        }
        ptr::null_mut()
    }
}
export!(reovim_fname_match,fname_match,(regex:*mut c_void,name:*mut u8,ignore_case:bool)->*mut u8);
unsafe fn buflist_match(regex: *mut c_void,
    buffer: *mut c_void,
    ignore_case: bool,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut name = fname_match(regex, load(buffer, crate::value::window::BUF_SFNAME), ignore_case);
        if name.is_null() && !load::<*mut c_void>(regex, super::MATCH_PROGRAM).is_null() {
            name = fname_match(regex, load(buffer, crate::value::window::BUFFER_FULL_NAME), ignore_case);
        }
        name
    }
}
export!(reovim_buflist_match,buflist_match,(regex:*mut c_void,buffer:*mut c_void,ignore_case:bool)->*mut u8);
unsafe fn buflist_findpat(pattern: *const u8,
    pattern_end: *const u8,
    unlisted: bool,
    diffmode: bool,
    current_tab_only: bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut found = -1;
        if pattern_end == pattern.add(1) && matches!(*pattern, b'%' | b'#') {
            found = if *pattern == b'%' {
                load(*super::host::current_buf(), crate::value::window::BUF_NUMBER)
            } else {
                load(*super::host::current_win(), super::WIN_ALT_FNUM)
            };
            let buffer = buflist_findnr(found);
            if diffmode && (buffer.is_null() || !super::host::buffer_diffmode(buffer)) {
                found = -1;
            }
        } else {
            let converted = eval_retired::reovim_buffer_file_pattern(pattern, pattern_end);
            if converted.is_null() {
                return -1;
            }
            let length = CStr::from_ptr(converted.cast()).to_bytes().len();
            let end = converted.wrapping_add(length.wrapping_sub(1));
            let toggle_dollar = length > 1 && *end == b'$';
            let mut listed = 1;
            loop {
                for attempt in 0..4 {
                    if toggle_dollar {
                        *end = if attempt < 2 { 0 } else { b'$' };
                    }
                    let begin = if *converted == b'^' && attempt & 1 == 0 {
                        converted.add(1)
                    } else {
                        converted
                    };
                    let mut storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
                    let regex = storage.as_mut_ptr().cast::<c_void>();
                    *field::<*mut c_void>(regex, super::MATCH_PROGRAM) = super::host::regex_compile(begin);
                    let mut buffer = *super::LAST_BUFFER;
                    while !buffer.is_null() {
                        if load::<*mut c_void>(regex, super::MATCH_PROGRAM).is_null() {
                            crate::allocation::xfree(converted.cast());
                            return -1;
                        }
                        if load::<i32>(buffer, crate::value::window::BUF_LISTED) == listed
                            && (!diffmode || super::host::buffer_diffmode(buffer))
                            && !buflist_match(regex, buffer, false).is_null()
                        {
                            let mut visible = !current_tab_only;
                            if current_tab_only {
                                let mut window = *super::host::first_win();
                                while !window.is_null() {
                                    if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                                        visible = true;
                                        break;
                                    }
                                    window = load(window, crate::value::window::WIN_NEXT);
                                }
                            }
                            if visible {
                                if found >= 0 {
                                    found = -2;
                                    break;
                                }
                                found = load(buffer, crate::value::window::BUF_NUMBER);
                            }
                        }
                        buffer = load(buffer, super::BUFFER_PREV);
                    }
                    super::host::free_regex(load(regex, super::MATCH_PROGRAM));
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
            let pat_str = if pattern.is_null() {
                ""
            } else {
                CStr::from_ptr(pattern.cast()).to_str().unwrap_or("")
            };
            super::host::pattern_error(found, pat_str);
        }
        found
    }
}
export!(reovim_buflist_findpat,buflist_findpat,(pattern:*const u8,pattern_end:*const u8,unlisted:bool,diffmode:bool,current_tab_only:bool)->i32);
unsafe fn buflist_getfile(number: i32,
    mut line: i32,
    options: i32,
    force: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let buffer = buflist_findnr(number);
        if buffer.is_null() {
            super::host::window_command_error(
                i32::from(options & super::GETFILE_ALT == 0 || number != 0),
                number,
            );
            return 0;
        }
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
            mark = buflist_findfmark(buffer);
            let position = load::<crate::value::mbyte::Position>(mark, crate::value::window::FMARK_POSITION);
            line = position.line;
            col = position.col;
        }
        if options & super::GETFILE_SWITCH != 0
            && swbuf_goto_win_with_buf(buffer).is_null()
            && *super::host::switchbuf_flags() & (super::SWITCHBUF_SPLIT | crate::value::window::SWITCHBUF_VSPLIT | crate::value::window::SWITCHBUF_NEWTAB)
                != 0
            && !super::host::buffer_empty(*super::host::current_buf())
        {
            if *super::host::switchbuf_flags() & crate::value::window::SWITCHBUF_NEWTAB != 0 {
                super::host::new_tab_command();
            } else if win_split(0,
                if *super::host::switchbuf_flags() & crate::value::window::SWITCHBUF_VSPLIT != 0 {
                    crate::value::window::SPLIT_VERTICAL
                } else {
                    0
                },
            ) == 0
            {
                return 0;
            }
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_SCROLLBIND) = 0;
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_CURSORBIND) = 0;
        }
        *super::host::redrawing_disabled() += 1;
        let success = super::host::get_file(
            load(buffer, crate::value::window::BUF_NUMBER),
            options & super::GETFILE_SETMARK,
            line,
            force,
        ) <= 0;
        *super::host::redrawing_disabled() -= 1;
        if !success {
            return 0;
        }
        if *super::host::start_of_line() == 0 && col != 0 {
            (*field::<crate::value::mbyte::Position>(*super::host::current_win(), super::host::win_cursor())).col = col;
            super::host::check_cursor_col(*super::host::current_win());
            (*field::<crate::value::mbyte::Position>(*super::host::current_win(), super::host::win_cursor())).extra = 0;
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_SET_CURSWANT) = 1;
        }
        if *super::JUMP_OPTIONS & super::JUMP_VIEW != 0 && restore_view {
            super::host::restore_mark_view(mark);
        }
        1
    }
}
export!(reovim_buflist_getfile,buflist_getfile,(number:i32,line:i32,options:i32,force:i32)->i32);
unsafe fn buf_freeall(buffer: *mut c_void, flags: i32) {
    use reovim_base::typed_refs::{LiveBufferMut, buf, win};
    // SAFETY: Caller passes a live writable `buf_T` on the main thread.
    unsafe {
        let Some(mut buf_mut) = LiveBufferMut::from_raw(buffer) else {
            return;
        };
        let was_current = buffer == *super::host::current_buf();
        let old_window = *super::host::current_win();
        let old_tab = *super::host::current_tab();
        let was_window =
            super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER) == buffer);
        let locked = buf_mut.read(buf::LOCKED);
        buf_mut.write(buf::LOCKED, locked + 1);
        let split_lock = buf_mut.read(buf::SPLIT_LOCK);
        buf_mut.write(buf::SPLIT_LOCK, split_lock + 1);
        let mut reference = BufferRef {
            buffer,
            number: buf_mut.as_ref().number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if !buf_mut.read(buf::TERMINAL).is_null() {
            buf_close_terminal(buffer);
        }
        super::host::notify_buffer_unload(buffer);
        if !buf_mut.read(buf::MEMFILE).is_null()
            && crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFUNLOAD,
                buf_mut.read(buf::FNAME),
                buffer,
            )
            && !bufref_valid(&mut reference)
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
            && !bufref_valid(&mut reference)
        {
            return;
        }
        if flags & 2 != 0
            && crate::value::window::eval_retired::reovim_buffer_apply_event(
                super::EVENT_BUFWIPEOUT,
                buf_mut.read(buf::FNAME),
                buffer,
            )
            && !bufref_valid(&mut reference)
        {
            return;
        }
        let locked = buf_mut.read(buf::LOCKED);
        buf_mut.write(buf::LOCKED, locked - 1);
        let split_lock = buf_mut.read(buf::SPLIT_LOCK);
        buf_mut.write(buf::SPLIT_LOCK, split_lock - 1);
        if was_window && *super::host::current_win() != old_window && win_valid_any_tab(old_window) {
            crate::value::window::eval_retired::reovim_window_block(true);
            goto_tabpage_win(old_tab, old_window);
            crate::value::window::eval_retired::reovim_window_block(false);
        }
        if flags & 8 == 0 && super::host::script_aborting() {
            return;
        }
        if buffer == *super::host::current_buf() && !was_current {
            return;
        }
        super::host::delete_buffer_diff(buffer);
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
            buf_close_terminal(buffer);
            crate::value::window::eval_retired::reovim_window_block(false);
        }
        let count = buf_mut.read(buf::LINES);
        super::host::close_memline(buffer);
        buf_mut.write(buf::LINES, 0);
        if bt_nofilename(buffer) && !*super::EXITING {
            super::host::adjust_cleared_marks(buffer, count);
        }
        if flags & 4 == 0 {
            super::host::clear_buffer_undo(buffer);
        }
        super::host::clear_buffer_syntax(buffer);
        let bflags = buf_mut.read(buf::FLAGS);
        buf_mut.write(buf::FLAGS, bflags & !super::READ_ERROR_FLAG);
    }
}
export!(reovim_buf_freeall,buf_freeall,(buffer:*mut c_void,flags:i32)->());
unsafe fn free_buffer(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        eval_retired::reovim_buffer_unregister(load(buffer, crate::value::window::BUF_NUMBER));
        let epoch = crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count();
        *epoch = (*epoch).wrapping_add(1);
        free_buffer_stuff(buffer, 1);
        let dictionary = load::<*mut Dict>(buffer, crate::value::window::BUFFER_VARS);
        if (*dictionary).refs > super::DICT_KEEP_THRESHOLD {
            let copy =
                reovim_tv_dict_item_copy(field::<DictItem>(buffer, crate::value::window::BUFFER_TICK_VALUE));
            reovim_tv_dict_add(dictionary, copy);
        }
        super::host::unref_var_dict(dictionary);
        eval_retired::reovim_buffer_remove_local_autocommands(buffer);
        for offset in [
            crate::value::window::BUFFER_ADDITIONAL,
            super::BUFFER_PROMPT_TEXT,
            crate::value::window::BUFFER_INFOS_ITEMS,
        ] {
            crate::allocation::xfree(load(buffer, offset));
        }
        *field::<*mut c_void>(buffer, crate::value::window::BUFFER_INFOS_ITEMS) = ptr::null_mut();
        *field::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE) = 0;
        *field::<usize>(buffer, super::BUFFER_INFOS_CAPACITY) = 0;
        for offset in [super::BUFFER_PROMPT_CALLBACK, super::BUFFER_PROMPT_INTERRUPT] {
            super::host::free_callback(field::<u8>(buffer, offset).cast());
        }
        for offset in [
            crate::value::window::BUFFER_LAST_CURSOR,
            super::BUFFER_LAST_INSERT,
            super::BUFFER_LAST_CHANGE,
            super::BUFFER_PROMPT_START,
        ] {
            super::host::clear_buffer_mark(field::<u8>(buffer, offset).cast());
        }
        for (offset, count) in [
            (super::BUFFER_NAMED_MARKS, super::NAMED_MARKS_COUNT),
            (
                crate::value::window::BUFFER_CHANGE_MARKS,
                load::<i32>(buffer, crate::value::window::BUFFER_CHANGE_COUNT) as usize,
            ),
        ] {
            for index in 0..count {
                let mark = field::<u8>(buffer, offset).add(index * super::FMARK_SIZE).cast();
                crate::allocation::xfree(load(mark, super::FMARK_ADDITIONAL));
            }
        }
        if reovim_base::editor_globals::autocmd_busy() != 0 {
            ptr::write_bytes(
                field::<u8>(buffer, super::BUFFER_NAMED_MARKS),
                0,
                super::NAMED_MARKS_COUNT * super::FMARK_SIZE,
            );
            ptr::write_bytes(
                field::<u8>(buffer, crate::value::window::BUFFER_CHANGE_MARKS),
                0,
                super::CHANGE_MARKS_BYTES,
            );
            *field::<*mut c_void>(buffer, crate::value::window::BUFFER_NEXT) = *super::PENDING_FREE_BUFFER;
            *super::PENDING_FREE_BUFFER = buffer;
        } else {
            crate::allocation::xfree(buffer);
            if *super::host::current_buf() == buffer {
                *super::host::current_buf() = ptr::null_mut();
            }
        }
    }
}
export!(reovim_free_buffer,free_buffer,(buffer:*mut c_void)->());
unsafe fn empty_curbuf(close_others: bool, force: i32, action: i32) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, buf, win};
    // SAFETY: Called on the main thread with a live current buffer and window.
    unsafe {
        let cur_buf = super::host::curbuf_live().expect("live curbuf");
        let buffer = cur_buf.as_ptr();
        if action == super::UNLOAD_BUFFER {
            super::host::empty_buffer_error();
            return 0;
        }
        let mut reference = BufferRef {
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
            close_windows(buffer, keep_current);
        }
        super::host::set_jumpmark();
        let status = super::host::empty_edit(force, *super::host::current_win());
        if buffer != *super::host::current_buf()
            && bufref_valid(&mut reference)
            && LiveBuffer::from_raw(buffer).is_some_and(|b| b.read(buf::WINDOWS) == 0)
        {
            close_buffer(ptr::null_mut(), buffer, action, false, false);
        }
        if !close_others {
            reovim_base::editor_globals::set_need_fileinfo(false);
        }
        status
    }
}
export!(reovim_empty_curbuf,empty_curbuf,(close_others:bool,force:i32,action:i32)->i32);
unsafe fn setaltfname(full: *mut u8, short: *mut u8, line: i32) -> *mut c_void {
    use reovim_base::typed_refs::{LiveBuffer, win};
    // SAFETY: Caller passes valid NUL-terminated names on the main thread.
    unsafe {
        let buffer = buflist_new(full, short, line, 0);
        if let Some(buf_ref) = LiveBuffer::from_raw(buffer)
            && *super::COMMAND_FLAGS & super::KEEP_ALT_FLAG == 0
            && let Some(mut cur_win) = super::host::curwin_live_mut()
        {
            cur_win.write(win::ALT_FNUM, buf_ref.number());
        }
        buffer
    }
}
export!(reovim_setaltfname,setaltfname,(full:*mut u8,short:*mut u8,line:i32)->*mut c_void);
unsafe fn append_arg_number(window: *mut c_void,
    buffer: *mut u8,
    capacity: usize,
) -> i32 {
    use reovim_base::typed_refs::{LiveWindow, win};
    // SAFETY: Caller passes a live `win_T*` and writable `buffer[..capacity]` on the main thread.
    unsafe {
        let Some(cw) = super::host::curwin_live() else {
            return 0;
        };
        let count = load::<i32>(cw.read(win::ALIST), super::ARGUMENT_COUNT);
        if count <= 1 {
            return 0;
        }
        let Some(w) = LiveWindow::from_raw(window) else {
            return 0;
        };
        let out = if capacity == 0 || buffer.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(buffer, capacity)
        };
        super::host::format_arguments(
            out,
            w.read(win::ARG_IDX_INVALID) != 0,
            w.read(win::ARG_INDEX).wrapping_add(1),
            count,
        )
    }
}
export!(reovim_append_arg_number,append_arg_number,(window:*mut c_void,buffer:*mut u8,capacity:usize)->i32);
unsafe fn setfname(buffer: *mut c_void,
    mut full: *mut u8,
    mut short: *mut u8,
    message: bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut id = core::mem::MaybeUninit::<BufferFileId>::uninit();
        let mut valid = false;
        if full.is_null() || *full == 0 {
            let previous_short = load::<*mut u8>(buffer, crate::value::window::BUF_SFNAME);
            let previous_full = load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME);
            if previous_short != previous_full {
                crate::allocation::xfree(previous_short.cast());
            }
            *field::<*mut u8>(buffer, crate::value::window::BUF_SFNAME) = ptr::null_mut();
            crate::allocation::xfree(previous_full.cast());
            *field::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME) = ptr::null_mut();
        } else {
            fname_expand(buffer, &mut full, &mut short);
            if full.is_null() {
                return 0;
            }
            valid = super::host::file_id(full, id.as_mut_ptr().cast());
            let other = if load::<i32>(buffer, crate::value::window::BUFFER_FLAGS) & crate::value::window::DUMMY_BUFFER_FLAG == 0 {
                buflist_findname_file_id(full, id.as_mut_ptr().cast(), valid)
            } else {
                ptr::null_mut()
            };
            if !other.is_null() && other != buffer {
                let mut in_use = false;
                let mut tab = *super::host::first_tab();
                while !tab.is_null() {
                    let mut window = reovim_base::typed_refs::LiveTabpage::from_raw(tab)
                .and_then(first_win_of_tab)
                .map_or(ptr::null_mut(), |w| w.as_ptr());
                    while !window.is_null() {
                        if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == other {
                            in_use = true;
                        }
                        window = load(window, crate::value::window::WIN_NEXT);
                    }
                    tab = load(tab, crate::value::window::TAB_NEXT);
                }
                if !load::<*mut c_void>(other, crate::value::window::BUFFER_MEMFILE).is_null() || in_use {
                    if message {
                        super::host::duplicate_buffer_name_error();
                    }
                    crate::allocation::xfree(full.cast());
                    return 0;
                }
                close_buffer(ptr::null_mut(), other, super::WIPE_ACTION, false, false);
            }
            let bytes = CStr::from_ptr(short.cast()).to_bytes_with_nul();
            let copied = crate::allocation::xmalloc(bytes.len()).cast::<u8>();
            ptr::copy_nonoverlapping(bytes.as_ptr(), copied, bytes.len());
            eval_retired::reovim_buffer_fix_filename_case(copied);
            let previous_short = load::<*mut u8>(buffer, crate::value::window::BUF_SFNAME);
            let previous_full = load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME);
            if previous_short != previous_full {
                crate::allocation::xfree(previous_short.cast());
            }
            crate::allocation::xfree(previous_full.cast());
            *field::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME) = full;
            *field::<*mut u8>(buffer, crate::value::window::BUF_SFNAME) = copied;
        }
        *field::<*mut u8>(buffer, crate::value::window::BUF_FNAME) = load(buffer, crate::value::window::BUF_SFNAME);
        *field::<bool>(buffer, super::BUFFER_FILE_ID_VALID) = valid;
        if valid {
            *field::<BufferFileId>(buffer, super::BUFFER_FILE_ID) = id.assume_init();
        }
        buf_name_changed(buffer);
        1
    }
}
export!(reovim_setfname,setfname,(buffer:*mut c_void,full:*mut u8,short:*mut u8,message:bool)->i32);
unsafe fn enter_buffer(buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *super::host::visual_active() && eval_retired::reovim_buffer_may_end_visual() {
            crate::value::window::eval_retired::end_visual_mode();
        }
        *field::<*mut c_void>(*super::host::current_win(), crate::value::window::WIN_BUFFER) = buffer;
        *super::host::current_buf() = buffer;
        *field::<i32>(*super::host::current_buf(), crate::value::window::BUF_WINDOWS) += 1;
        super::host::copy_buffer_options(buffer);
        if !load::<bool>(buffer, crate::value::window::BUFFER_HELP) {
            get_winopts(buffer);
        } else {
            super::host::clear_folds(*super::host::current_win());
        }
        super::host::update_all_folds(*super::host::current_win());
        if load::<i32>(*super::host::current_win(), crate::value::window::WIN_DIFF) != 0 {
            super::host::add_buffer_diff(*super::host::current_buf());
        }
        *field::<*mut c_void>(*super::host::current_win(), super::WIN_SYNTAX) =
            field::<u8>(*super::host::current_buf(), super::BUF_SYNTAX).cast();
        *field::<crate::value::mbyte::Position>(*super::host::current_win(), super::host::win_cursor()) =
            crate::value::mbyte::Position {
                line: 1,
                col: 0,
                extra: 0,
            };
        *field::<i32>(*super::host::current_win(), crate::value::window::WIN_SET_CURSWANT) = 1;
        *field::<u8>(*super::host::current_win(), super::WINDOW_TOPLINE_WAS_SET) = 0;
        *field::<i32>(*super::host::current_win(), crate::value::window::WIN_VALID) = 0;
        if load::<*mut c_void>(*super::host::current_buf(), crate::value::window::BUFFER_MEMFILE).is_null() {
            if *load::<*mut u8>(*super::host::current_buf(), crate::value::window::BUFFER_FILETYPE) == 0 {
                *field::<bool>(*super::host::current_buf(), super::BUFFER_DID_FILETYPE) = false;
            }
            open_buffer(false, ptr::null_mut(), 0);
        } else {
            if reovim_base::editor_globals::msg_silent() == 0 && !super::host::fileinfo_silent() {
                reovim_base::editor_globals::set_need_fileinfo(true);
            }
            eval_retired::reovim_buffer_check_timestamp(*super::host::current_buf());
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_TOPLINE) = 1;
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_TOPFILL) = 0;
            super::host::autocmd(super::EVENT_BUFENTER);
            super::host::autocmd(super::EVENT_BUFWINENTER);
        }
        if (*field::<crate::value::mbyte::Position>(*super::host::current_win(), super::host::win_cursor())).line == 1
            && super::host::in_indent(0)
        {
            buflist_getfpos();
        }
        eval_retired::reovim_buffer_check_arg_index(*super::host::current_win());
        maketitle();
        if load::<i32>(*super::host::current_win(), crate::value::window::WIN_TOPLINE) == 1
            && load::<u8>(*super::host::current_win(), super::WINDOW_TOPLINE_WAS_SET) == 0
        {
            super::host::scroll_halfway(*super::host::current_win());
        }
        do_autochdir();
        if load::<i16>(*super::host::current_buf(), super::BUFFER_KEYMAP_STATE) & super::KEYMAP_INIT_FLAG != 0 {
            eval_retired::reovim_buffer_keymap_init();
        }
        if !load::<bool>(*super::host::current_buf(), crate::value::window::BUFFER_HELP)
            && load::<i32>(*super::host::current_win(), super::WIN_SPELL) != 0
            && *load::<*mut u8>(load(*super::host::current_win(), super::WIN_SYNTAX), super::SYNTAX_SPELL_LANGUAGE) != 0
        {
            eval_retired::reovim_buffer_parse_spell_language(*super::host::current_win());
        }
        *field::<i64>(*super::host::current_buf(), crate::value::window::BUFFER_LAST_USED) = crate::value::window::eval_retired::reovim_buffer_current_time();
        let terminal = load::<*mut c_void>(*super::host::current_buf(), crate::value::window::BUF_TERMINAL);
        if !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        super::host::redraw(*super::host::current_win());
    }
}
export!(reovim_enter_buffer,enter_buffer,(buffer:*mut c_void)->());
unsafe fn set_curbuf(buffer: *mut c_void, action: i32, update_jumplist: bool) {
    use reovim_base::typed_refs::{LiveBuffer, buf, win};
    // SAFETY: Caller passes a live `buf_T` on the main thread.
    unsafe {
        let unload = action == super::UNLOAD_BUFFER
            || action == super::DELETE_BUFFER_ACTION
            || action == super::WIPE_ACTION;
        let old_width = super::host::curbuf_live()
            .expect("live curbuf")
            .read(buf::TEXTWIDTH);
        let last_id = *retired::reovim_window_last_win_id();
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
            *super::host::current_buf(),
            *super::host::current_win(),
            cursor.line,
            cursor.col,
            true,
        );
        reovim_base::editor_globals::set_visual_reselect(0);
        let prev_live = super::host::curbuf_live().expect("live curbuf");
        let previous = prev_live.as_ptr();
        let mut previous_ref = BufferRef {
            buffer: previous,
            number: prev_live.number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        let target_live = LiveBuffer::from_raw(buffer).expect("live target buf");
        let mut new_ref = BufferRef {
            buffer,
            number: target_live.number(),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        let previous_windows = prev_live.read(buf::WINDOWS);
        if !crate::value::window::eval_retired::reovim_buffer_apply_event(
            super::EVENT_BUFLEAVE,
            ptr::null_mut(),
            *super::host::current_buf(),
        ) || (bufref_valid(&mut previous_ref)
            && bufref_valid(&mut new_ref)
            && !super::host::script_aborting())
        {
            if super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER) == previous) {
                super::host::reset_syntax(*super::host::current_win());
            }
            if unload
                || (previous_windows <= 1
                    && last_id != *retired::reovim_window_last_win_id()
                    && action == super::GOTO_BUFFER_ACTION
                    && !buf_hide(previous))
            {
                close_windows(previous, false);
            }
            if bufref_valid(&mut previous_ref) && !super::host::script_aborting() {
                let previous_window = *super::host::current_win();
                if previous == *super::host::current_buf()
                    && (*super::STATE & super::INSERT_MODE == 0
                        || super::host::curbuf_live()
                            .is_some_and(|b| b.read(buf::WINDOWS) <= 1))
                {
                    super::host::sync_undo();
                }
                let close_action = if unload {
                    action
                } else if action == super::GOTO_BUFFER_ACTION
                    && !buf_hide(previous)
                    && !crate::value::window::eval_retired::reovim_window_buffer_changed(previous)
                {
                    super::UNLOAD_BUFFER
                } else {
                    0
                };
                let close_win =
                    if super::host::curwin_live().is_some_and(|w| w.read(win::BUFFER) == previous) {
                        *super::host::current_win()
                    } else {
                        ptr::null_mut()
                    };
                close_buffer(close_win, previous, close_action, false, false);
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
            enter_buffer(if valid { buffer } else { *super::LAST_BUFFER });
            if let Some(cur_buf) = super::host::curbuf_live()
                && old_width != cur_buf.read(buf::TEXTWIDTH)
            {
                check_colorcolumn(ptr::null(), *super::host::current_win());
            }
        }
        if bufref_valid(&mut previous_ref)
            && let Some(prev_buf) = LiveBuffer::from_raw(previous)
        {
            let terminal = prev_buf.read(buf::TERMINAL);
            if !terminal.is_null() {
                crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
            }
        }
    }
}
export!(reovim_set_curbuf,set_curbuf,(buffer:*mut c_void,action:i32,update_jumplist:bool)->());
unsafe fn handle_swap_exists(old_buffer: *mut BufferRef) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let old_width = load::<i64>(*super::host::current_buf(), super::BUF_TEXTWIDTH);
        let mut cleanup = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        let cleanup = cleanup.as_mut_ptr().cast();
        if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT {
            super::host::cleanup_enter(cleanup);
            reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
            reovim_base::editor_globals::set_swap_exists_did_quit(true);
            close_buffer(*super::host::current_win(),
                *super::host::current_buf(),
                super::UNLOAD_BUFFER,
                false,
                false,
            );
            let buffer = if old_buffer.is_null()
                || !bufref_valid(old_buffer)
                || (*old_buffer).buffer == *super::host::current_buf()
            {
                crate::value::window::eval_retired::reovim_window_block(true);
                let buffer = buflist_new(ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    super::CURRENT_LISTED_FLAGS,
                );
                crate::value::window::eval_retired::reovim_window_block(false);
                buffer
            } else {
                (*old_buffer).buffer
            };
            if !buffer.is_null() {
                enter_buffer(buffer);
                if old_width != load::<i64>(*super::host::current_buf(), super::BUF_TEXTWIDTH) {
                    check_colorcolumn(ptr::null(), *super::host::current_win());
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
export!(reovim_handle_swap_exists,handle_swap_exists,(old_buffer:*mut BufferRef)->());
unsafe fn goto_buffer(args: *mut c_void, start: i32, direction: i32, count: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let previous_action = reovim_base::editor_globals::swap_exists_action();
        let command = load::<i32>(args, super::EX_COMMAND_ID);
        let skip_help = core::slice::from_raw_parts(super::SKIP_HELP_COMMANDS, 6).contains(&command);
        let mut reference = BufferRef {
            buffer: *super::host::current_buf(),
            number: load(*super::host::current_buf(), crate::value::window::BUF_NUMBER),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if reovim_base::editor_globals::swap_exists_action() == super::SWAP_NONE {
            reovim_base::editor_globals::set_swap_exists_action(super::SWAP_DIALOG);
        }
        let split = *load::<*mut u8>(args, super::EX_COMMAND_NAME) == b's';
        let flags = if load::<i32>(args, super::EX_COMMAND_FORCE) != 0 {
            crate::value::window::FORCE_BUFFER_FLAG
        } else {
            0
        } | if skip_help { super::SKIP_HELP_FLAG } else { 0 };
        do_buffer_ext(if split {
                super::SPLIT_BUFFER_ACTION
            } else {
                super::GOTO_BUFFER_ACTION
            },
            start,
            direction,
            count,
            flags,
        );
        if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT && *load::<*mut u8>(args, super::EX_COMMAND_NAME) == b's' {
            let mut cleanup = core::mem::MaybeUninit::<[usize; 16]>::uninit();
            let cleanup = cleanup.as_mut_ptr().cast();
            super::host::cleanup_enter(cleanup);
            win_close(*super::host::current_win(), true, false);
            reovim_base::editor_globals::set_swap_exists_action(previous_action);
            reovim_base::editor_globals::set_swap_exists_did_quit(true);
            super::host::cleanup_leave(cleanup);
        } else {
            handle_swap_exists(&mut reference);
        }
    }
}
export!(reovim_goto_buffer,goto_buffer,(args:*mut c_void,start:i32,direction:i32,count:i32)->());
// Constructor forwarding is support code and does not increase the migration count.
unsafe fn buflist_add(filename: *mut u8, flags: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let buffer = buflist_new(filename, ptr::null_mut(), 0, flags);
        if buffer.is_null() {
            0
        } else {
            load(buffer, crate::value::window::BUF_NUMBER)
        }
    }
}
export!(reovim_buflist_add,buflist_add,(filename:*mut u8,flags:i32)->i32);
unsafe fn buf_contents_changed(buffer: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let new_buffer = buflist_new(ptr::null_mut(),
            ptr::null_mut(),
            1,
            crate::value::window::DUMMY_CREATION_FLAGS,
        );
        if new_buffer.is_null() {
            return true;
        }
        let mut args = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        let args: *mut c_void = args.as_mut_ptr().cast();
        eval_retired::reovim_buffer_prepare_read_arguments(args.cast(), buffer);
        let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        let context = context.as_mut_ptr().cast();
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(context, new_buffer);
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut different = true;
        if eval_retired::reovim_buffer_open_memline(*super::host::current_buf()) == 1
            && super::host::read_comparison_file(
                load(buffer, crate::value::window::BUFFER_FULL_NAME),
                load(buffer, crate::value::window::BUF_FNAME),
                args,
            ) == 1
            && load::<i32>(buffer, crate::value::window::BUF_LINES) == load::<i32>(*super::host::current_buf(), crate::value::window::BUF_LINES)
        {
            different = false;
            let mut line = 1;
            while line <= load::<i32>(*super::host::current_buf(), crate::value::window::BUF_LINES) {
                let original = eval_retired::reovim_buffer_get_line(buffer, line);
                let current = eval_retired::reovim_buffer_get_line(*super::host::current_buf(), line);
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
        crate::allocation::xfree(load(args, super::EX_COMMAND_NAME));
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(context);
        if *super::host::current_buf() != new_buffer {
            wipe_buffer(new_buffer, false);
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        different
    }
}
export!(reovim_buf_contents_changed,buf_contents_changed,(buffer:*mut c_void)->bool);

// The native polling callback can set the interruption flag.
#[allow(clippy::while_immutable_condition)]
unsafe fn do_bufdel(command: i32,
    mut argument: *mut u8,
    address_count: i32,
    first_number: i32,
    last_number: i32,
    force: i32,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let flags = if force != 0 { crate::value::window::FORCE_BUFFER_FLAG } else { 0 };
        if address_count == 0 {
            do_buffer_ext(command,
                super::BUFFER_CURRENT_START,
                super::BUFFER_FORWARD,
                0,
                flags,
            );
            return ptr::null_mut();
        }
        let mut number = if address_count == 2 {
            if *argument != 0 {
                return super::host::buffer_trailing_error(argument);
            }
            first_number
        } else {
            last_number
        };
        let mut current_last = 0;
        let mut deleted = 0;
        while !*super::host::buffer_interrupt() {
            // Deleting the current buffer first could load the next one only to delete it again.
            if number == load::<i32>(*super::host::current_buf(), crate::value::window::BUF_NUMBER) {
                current_last = number;
            } else if do_buffer_ext(command,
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
                while matches!(*argument, b' ' | b'\t') {
                    argument = argument.add(1);
                }
                if *argument == 0 {
                    break;
                }
                if !(*argument).is_ascii_digit() {
                    let end = crate::text::reovim_text_skip_escaped(argument);
                    number =
                        buflist_findpat(argument, end, command == super::WIPE_ACTION, false, false);
                    if number < 0 {
                        break;
                    }
                    argument = end;
                } else {
                    let (val, consumed) = reovim_base::text::getdigits_i32_bytes(
                        core::ffi::CStr::from_ptr(argument.cast()).to_bytes(),
                        false,
                        0,
                    );
                    number = val;
                    argument = argument.add(consumed);
                }
            }
            super::host::buffer_poll();
        }
        if !*super::host::buffer_interrupt()
            && current_last != 0
            && do_buffer_ext(command,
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
export!(reovim_do_bufdel,do_bufdel,(command:i32,argument:*mut u8,address_count:i32,first_number:i32,last_number:i32,force:i32)->*mut u8);

unsafe fn open_buffer(stdin: bool, args: *mut c_void, mut flags: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut status = 1;
        let old_width = load::<i64>(*super::host::current_buf(), super::BUF_TEXTWIDTH);
        let silent = super::host::fileinfo_silent();
        if reovim_base::editor_globals::readonlymode()
            && !load::<*mut u8>(*super::host::current_buf(), crate::value::window::BUFFER_FULL_NAME).is_null()
            && load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_FLAGS) & super::BUFFER_NEVERLOADED_FLAG != 0
        {
            *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_READONLY) = 1;
        }
        if eval_retired::reovim_buffer_open_memline(*super::host::current_buf()) == 0 {
            close_buffer(ptr::null_mut(), *super::host::current_buf(), 0, false, false);
            *super::host::current_buf() = ptr::null_mut();
            let mut buffer = *super::host::first_buffer();
            while !buffer.is_null() {
                if !load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null() {
                    *super::host::current_buf() = buffer;
                    break;
                }
                buffer = load(buffer, crate::value::window::BUFFER_NEXT);
            }
            if (*super::host::current_buf()).is_null() {
                eval_retired::reovim_buffer_allocation_error(true);
            }
            eval_retired::reovim_buffer_allocation_error(false);
            enter_buffer(*super::host::current_buf());
            if old_width != load::<i64>(*super::host::current_buf(), super::BUF_TEXTWIDTH) {
                check_colorcolumn(ptr::null_mut(), *super::host::current_win());
            }
            return 0;
        }
        let memfile = load::<*mut c_void>(*super::host::current_buf(), crate::value::window::BUFFER_MEMFILE);
        if !memfile.is_null() {
            *field::<i32>(memfile, super::MEMFILE_DIRTY) = crate::value::window::MEMFILE_DIRTY_NOSYNC;
        }
        let mut reference = BufferRef {
            buffer: *super::host::current_buf(),
            number: load(*super::host::current_buf(), crate::value::window::BUF_NUMBER),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        *field::<bool>(*super::host::current_buf(), crate::value::window::BUFFER_MODIFIED_SET) = false;
        *field::<i32>(*super::host::current_win(), crate::value::window::WIN_VALID) = 0;
        let cur_buf = *super::host::current_buf();
        let cur_bt = if cur_buf.is_null() {
            &[][..]
        } else {
            let kind = load::<*const u8>(cur_buf, super::BUFFER_BUFTYPE);
            if kind.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(kind.cast()).to_bytes()
            }
        };
        if buftype_has_no_fileread(cur_bt) {
            flags |= crate::value::window::BUFFER_READ_NOFILE;
        }
        let mut fifo = false;
        if !load::<*mut u8>(*super::host::current_buf(), crate::value::window::BUFFER_FULL_NAME).is_null() {
            #[cfg(unix)]
            let saved_binary = load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_BINARY);
            #[cfg(unix)]
            {
                fifo = super::host::buffer_is_fifo(load(*super::host::current_buf(), crate::value::window::BUFFER_FULL_NAME));
                if fifo {
                    *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_BINARY) = 1;
                }
            }
            status = super::host::read_open_file(
                load(*super::host::current_buf(), crate::value::window::BUFFER_FULL_NAME),
                load(*super::host::current_buf(), crate::value::window::BUF_FNAME),
                args,
                flags | super::BUFFER_READ_NEW | if fifo { super::BUFFER_READ_FIFO } else { 0 },
                silent,
            );
            #[cfg(unix)]
            if fifo {
                *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_BINARY) = saved_binary;
                if status == 1 {
                    status = read_buffer(false, args, flags);
                }
            }
            if load::<bool>(*super::host::current_buf(), crate::value::window::BUFFER_HELP) {
                eval_retired::get_local_additions();
            }
        } else if stdin {
            let saved_binary = load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_BINARY);
            *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_BINARY) = 1;
            status = super::host::read_open_file(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                flags | (super::BUFFER_READ_NEW + super::BUFFER_READ_STDIN),
                silent,
            );
            *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_BINARY) = saved_binary;
            if status == 1 {
                status = read_buffer(true, args, flags);
            }
        }
        let memfile = load::<*mut c_void>(*super::host::current_buf(), crate::value::window::BUFFER_MEMFILE);
        if !memfile.is_null() && load::<i32>(memfile, super::MEMFILE_DIRTY) == crate::value::window::MEMFILE_DIRTY_NOSYNC {
            *field::<i32>(memfile, super::MEMFILE_DIRTY) = crate::value::window::MEMFILE_DIRTY_YES;
        }
        if load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_FLAGS) & super::BUFFER_NEVERLOADED_FLAG != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*super::host::current_buf(),
                false,
            );
            super::host::buffer_parse_cino(*super::host::current_buf());
        }
        if (*super::host::buffer_interrupt()
            && core::ffi::CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                .to_bytes()
                .contains(&b'i'))
            || load::<bool>(*super::host::current_buf(), crate::value::window::BUFFER_MODIFIED_SET)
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
        let tick = (*field::<Value>(*super::host::current_buf(), crate::value::window::BUFFER_TICK_VALUE))
            .data
            .number;
        *field::<i64>(*super::host::current_buf(), crate::value::window::BUFFER_LAST_TICK) = tick;
        *field::<i64>(*super::host::current_buf(), crate::value::window::BUFFER_LAST_INSERT_TICK) = tick;
        *field::<i64>(*super::host::current_buf(), super::BUFFER_LAST_POPUP_TICK) = tick;
        if super::host::script_aborting() {
            *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_FLAGS) |= super::READ_ERROR_FLAG;
        }
        super::host::update_all_folds(*super::host::current_win());
        if load::<i32>(*super::host::current_win(), crate::value::window::WIN_VALID) & super::BUFFER_VALID_TOPLINE == 0 {
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_TOPLINE) = 1;
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_TOPFILL) = 0;
        }
        super::host::buffer_event_retval(super::EVENT_BUFENTER, *super::host::current_buf(), &mut status);
        if status == 0 {
            return status;
        }
        if bufref_valid(&mut reference)
            && !load::<*mut c_void>(reference.buffer, crate::value::window::BUFFER_MEMFILE).is_null()
        {
            let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
            crate::value::window::eval_retired::reovim_buffer_prep_buffer(context.as_mut_ptr().cast(), reference.buffer);
            do_modelines(0);
            *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_FLAGS) &=
                !(crate::value::window::BUFFER_CHECK_READONLY_FLAG | super::BUFFER_NEVERLOADED_FLAG);
            if flags & super::BUFFER_READ_NOWINENTER == 0 {
                super::host::buffer_event_retval(super::EVENT_BUFWINENTER, *super::host::current_buf(), &mut status);
            }
            crate::value::window::eval_retired::reovim_buffer_restore_buffer(context.as_mut_ptr().cast());
        }
        status
    }
}
export!(reovim_open_buffer,open_buffer,(stdin:bool,args:*mut c_void,flags:i32)->i32);

unsafe fn buflist_new(mut full: *mut u8,
    mut short: *mut u8,
    line: i32,
    flags: i32,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        fname_expand(*super::host::current_buf(), &mut full, &mut short);
        let mut id = core::mem::MaybeUninit::<BufferFileId>::uninit();
        let valid = !short.is_null() && super::host::file_id(short, id.as_mut_ptr().cast());
        if !full.is_null() && flags & (crate::value::window::DUMMY_BUFFER_CREATION_FLAG | super::NEW_BUFFER_FLAG) == 0 {
            let buffer = buflist_findname_file_id(full, id.as_mut_ptr().cast(), valid);
            if !buffer.is_null() {
                crate::allocation::xfree(full.cast());
                if line != 0 {
                    buflist_setfpos(buffer,
                        if flags & super::NO_WINDOW_CREATION_FLAG != 0 {
                            ptr::null_mut()
                        } else {
                            *super::host::current_win()
                        },
                        line,
                        0,
                        false,
                    );
                }
                if flags & super::NO_OPTIONS_CREATION_FLAG == 0 {
                    super::host::copy_buffer_options_flags(buffer, 0);
                }
                if flags & super::LISTED_BUFFER_CREATION_FLAG != 0
                    && load::<i32>(buffer, crate::value::window::BUF_LISTED) == 0
                {
                    *field::<i32>(buffer, crate::value::window::BUF_LISTED) = 1;
                    let mut reference = BufferRef {
                        buffer,
                        number: load(buffer, crate::value::window::BUF_NUMBER),
                        free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
                    };
                    if flags & crate::value::window::DUMMY_BUFFER_CREATION_FLAG == 0
                        && crate::value::window::eval_retired::reovim_buffer_apply_event(super::EVENT_BUFADD, ptr::null_mut(), buffer)
                        && !bufref_valid(&mut reference)
                    {
                        return ptr::null_mut();
                    }
                }
                return buffer;
            }
        }
        let mut buffer = ptr::null_mut();
        if flags & super::CURRENT_BUFFER_CREATION_FLAG != 0 && curbuf_reusable() {
            buffer = *super::host::current_buf();
            let mut reference = BufferRef {
                buffer,
                number: load(buffer, crate::value::window::BUF_NUMBER),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            };
            trigger_undo_ftplugin(buffer, *super::host::current_win());
            buf_freeall(buffer, 3);
            if super::host::script_aborting() {
                crate::allocation::xfree(full.cast());
                return ptr::null_mut();
            }
            if !bufref_valid(&mut reference) {
                buffer = ptr::null_mut();
            }
        }
        if buffer != *super::host::current_buf() || (*super::host::current_buf()).is_null() {
            buffer = crate::allocation::xcalloc(1, super::BUFFER_OBJECT_SIZE);
            let variables = reovim_tv_dict_alloc();
            *field::<*mut Dict>(buffer, crate::value::window::BUFFER_VARS) = variables;
            super::host::init_vars(
                variables,
                field::<u8>(buffer, super::BUFFER_SCOPE_VARIABLE).cast(),
            );
            super::host::init_changedtick(buffer);
        }
        if !full.is_null() {
            *field::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME) = full;
            let bytes = CStr::from_ptr(short.cast()).to_bytes_with_nul();
            let copied = crate::allocation::xmalloc(bytes.len()).cast::<u8>();
            ptr::copy_nonoverlapping(bytes.as_ptr(), copied, bytes.len());
            *field::<*mut u8>(buffer, crate::value::window::BUF_SFNAME) = copied;
        }
        clear_wininfo(buffer);
        let info = crate::allocation::xcalloc(1, super::INFO_SIZE);
        eval_retired::reovim_buffer_history_push(buffer);
        *load::<*mut *mut c_void>(buffer, crate::value::window::BUFFER_INFOS_ITEMS) = info;
        if buffer == *super::host::current_buf() {
            free_buffer_stuff(buffer, 2);
            *field::<bool>(buffer, crate::value::window::BUFFER_OPTIONS_INITIALIZED) = false;
            super::host::copy_buffer_options_flags(buffer, super::COPY_OPTIONS_ENTER_FLAG);
            *field::<i16>(*super::host::current_buf(), super::BUFFER_KEYMAP_STATE) |= super::KEYMAP_INIT_FLAG;
        } else {
            *field::<*mut c_void>(buffer, crate::value::window::BUFFER_NEXT) = ptr::null_mut();
            if (*super::host::first_buffer()).is_null() {
                *field::<*mut c_void>(buffer, super::BUFFER_PREV) = ptr::null_mut();
                *super::host::first_buffer() = buffer;
            } else {
                *field::<*mut c_void>(*super::LAST_BUFFER, crate::value::window::BUFFER_NEXT) = buffer;
                *field::<*mut c_void>(buffer, super::BUFFER_PREV) = *super::LAST_BUFFER;
            }
            *super::LAST_BUFFER = buffer;
            let next = crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_next_number();
            let number = *next;
            *field::<i32>(buffer, crate::value::window::BUF_NUMBER) = number;
            *next = number.wrapping_add(1);
            crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_register(buffer, number);
            if *next < 0 {
                super::host::buffer_number_overflow();
                *next = 1;
            }
            super::host::copy_buffer_options_flags(buffer, super::COPY_OPTIONS_ALWAYS_FLAG);
        }
        let mark = field::<u8>(info, super::INFO_MARK);
        ptr::copy_nonoverlapping(super::host::default_fmark().cast::<u8>(), mark, super::FMARK_SIZE);
        *field::<crate::value::mbyte::Position>(mark.cast(), crate::value::window::FMARK_POSITION) =
            crate::value::mbyte::Position {
                line,
                col: 0,
                extra: 0,
            };
        *field::<*mut c_void>(info, super::INFO_WINDOW) = *super::host::current_win();
        crate::hashtab::reovim_hash_init(field(buffer, super::BUFFER_KEYWORDS));
        crate::hashtab::reovim_hash_init(field(buffer, super::BUFFER_KEYWORDS_IGNORE_CASE));
        *field::<*mut u8>(buffer, crate::value::window::BUF_FNAME) = load(buffer, crate::value::window::BUF_SFNAME);
        *field::<bool>(buffer, super::BUFFER_FILE_ID_VALID) = valid;
        if valid {
            *field::<BufferFileId>(buffer, super::BUFFER_FILE_ID) = id.assume_init();
        }
        *field::<bool>(buffer, super::BUFFER_UNDO_SYNCED) = true;
        *field::<i32>(buffer, crate::value::window::BUFFER_FLAGS) =
            crate::value::window::BUFFER_CHECK_READONLY_FLAG | super::BUFFER_NEVERLOADED_FLAG;
        if flags & crate::value::window::DUMMY_BUFFER_CREATION_FLAG != 0 {
            *field::<i32>(buffer, crate::value::window::BUFFER_FLAGS) |= crate::value::window::DUMMY_BUFFER_FLAG;
        }
        buf_clear_file(buffer);
        super::host::clear_all_buffer_marks(buffer);
        super::host::check_mark_names(buffer);
        *field::<i32>(buffer, crate::value::window::BUF_LISTED) = i32::from(flags & super::LISTED_BUFFER_CREATION_FLAG != 0);
        for (items, size, capacity) in [
            (
                super::BUFFER_UPDATE_CHANNELS_ITEMS,
                super::BUFFER_UPDATE_CHANNELS_SIZE,
                super::BUFFER_UPDATE_CHANNELS_CAPACITY,
            ),
            (
                super::BUFFER_UPDATE_CALLBACKS_ITEMS,
                super::BUFFER_UPDATE_CALLBACKS_SIZE,
                super::BUFFER_UPDATE_CALLBACKS_CAPACITY,
            ),
        ] {
            crate::allocation::xfree(load(buffer, items));
            *field::<*mut c_void>(buffer, items) = ptr::null_mut();
            *field::<usize>(buffer, size) = 0;
            *field::<usize>(buffer, capacity) = 0;
        }
        if flags & crate::value::window::DUMMY_BUFFER_CREATION_FLAG == 0 {
            let mut reference = BufferRef {
                buffer,
                number: load(buffer, crate::value::window::BUF_NUMBER),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            };
            if crate::value::window::eval_retired::reovim_buffer_apply_event(super::EVENT_BUFNEW, ptr::null_mut(), buffer)
                && !bufref_valid(&mut reference)
            {
                return ptr::null_mut();
            }
            if flags & super::LISTED_BUFFER_CREATION_FLAG != 0
                && crate::value::window::eval_retired::reovim_buffer_apply_event(super::EVENT_BUFADD, ptr::null_mut(), buffer)
                && !bufref_valid(&mut reference)
            {
                return ptr::null_mut();
            }
            if super::host::script_aborting() {
                return ptr::null_mut();
            }
        }
        (*field::<Callback>(buffer, super::BUFFER_PROMPT_CALLBACK)).kind = super::CALLBACK_NONE_KIND;
        (*field::<Callback>(buffer, super::BUFFER_PROMPT_INTERRUPT)).kind = super::CALLBACK_NONE_KIND;
        *field::<*mut u8>(buffer, super::BUFFER_PROMPT_TEXT) = ptr::null_mut();
        let mark = field::<u8>(buffer, super::BUFFER_PROMPT_START);
        ptr::copy_nonoverlapping(super::host::default_fmark().cast::<u8>(), mark, super::FMARK_SIZE);
        *field::<crate::value::mbyte::Position>(mark.cast(), crate::value::window::FMARK_POSITION) =
            crate::value::mbyte::Position {
                line: 0,
                col: 2,
                extra: 0,
            };
        *field::<bool>(buffer, super::BUFFER_PROMPT_APPEND) = true;
        buffer
    }
}
export!(reovim_buflist_new,buflist_new,(full:*mut u8,short:*mut u8,line:i32,flags:i32)->*mut c_void);

unsafe fn close_buffer(window: *mut c_void,
    buffer: *mut c_void,
    action: i32,
    abort_if_last: bool,
    ignore_abort: bool,
) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut unload = action != 0;
        let mut delete = action == super::DELETE_BUFFER_ACTION || action == super::WIPE_ACTION;
        let mut wipe = action == super::WIPE_ACTION;
        let was_current_window = !(*super::host::current_win()).is_null()
            && load::<*mut c_void>(*super::host::current_win(), crate::value::window::WIN_BUFFER) == buffer;
        let original_window = *super::host::current_win();
        let original_tab = *super::host::current_tab();
        crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_check_current();
        if load::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL).is_null() {
            match *load::<*mut u8>(buffer, crate::value::window::BUFFER_HIDDEN) {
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
        if (delete || wipe) && !can_unload_buffer(buffer) {
            return false;
        }
        if !window.is_null() && win_valid_any_tab(window) {
            if load::<i32>(buffer, crate::value::window::BUF_WINDOWS) == 1 {
                super::host::buffer_set_last_cursor(window);
            }
            let cursor = load::<crate::value::mbyte::Position>(window, super::host::win_cursor());
            buflist_setfpos(buffer,
                window,
                if cursor.line == 1 { 0 } else { cursor.line },
                cursor.col,
                true,
            );
        }
        let mut reference = BufferRef {
            buffer,
            number: load(buffer, crate::value::window::BUF_NUMBER),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        if load::<i32>(buffer, crate::value::window::BUF_WINDOWS) == 1 {
            *field::<i32>(buffer, crate::value::window::BUFFER_LOCKED) += 1;
            *field::<i32>(buffer, super::BUFFER_SPLIT_LOCK) += 1;
            if crate::value::window::eval_retired::reovim_buffer_apply_event(super::EVENT_BUFWINLEAVE, load(buffer, crate::value::window::BUF_FNAME), buffer)
                && !bufref_valid(&mut reference)
            {
                super::host::buffer_autocommand_abort();
                return false;
            }
            *field::<i32>(buffer, crate::value::window::BUFFER_LOCKED) -= 1;
            *field::<i32>(buffer, super::BUFFER_SPLIT_LOCK) -= 1;
            if abort_if_last && !window.is_null() && one_window(window, ptr::null_mut()) {
                super::host::buffer_autocommand_abort();
                return false;
            }
            if !unload {
                *field::<i32>(buffer, crate::value::window::BUFFER_LOCKED) += 1;
                *field::<i32>(buffer, super::BUFFER_SPLIT_LOCK) += 1;
                if crate::value::window::eval_retired::reovim_buffer_apply_event(super::EVENT_BUFHIDDEN, load(buffer, crate::value::window::BUF_FNAME), buffer)
                    && !bufref_valid(&mut reference)
                {
                    super::host::buffer_autocommand_abort();
                    return false;
                }
                *field::<i32>(buffer, crate::value::window::BUFFER_LOCKED) -= 1;
                *field::<i32>(buffer, super::BUFFER_SPLIT_LOCK) -= 1;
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
            goto_tabpage_win(original_tab, original_window);
            crate::value::window::eval_retired::reovim_window_block(false);
        }
        let original_windows = load::<i32>(buffer, crate::value::window::BUF_WINDOWS);
        if original_windows > 0 {
            *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) -= 1;
        }
        if eval_retired::diffopt_hiddenoff() && !unload && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) == 0 {
            super::host::delete_buffer_diff(buffer);
        }
        if load::<i32>(buffer, crate::value::window::BUF_WINDOWS) > 0 || !unload {
            return true;
        }
        if load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME).is_null() {
            delete = true;
        }
        let was_current_buffer = buffer == *super::host::current_buf();
        if was_current_buffer && *super::host::visual_active() && eval_retired::reovim_buffer_may_end_visual() {
            crate::value::window::eval_retired::end_visual_mode();
        }
        *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) = original_windows;
        buf_freeall(buffer,
            i32::from(delete) + 2 * i32::from(wipe) + 8 * i32::from(ignore_abort),
        );
        if !bufref_valid(&mut reference) || (!ignore_abort && super::host::script_aborting()) {
            return false;
        }
        if buffer == *super::host::current_buf() && !was_current_buffer {
            return false;
        }
        let clear_window_buffer = !window.is_null()
            && win_valid_any_tab(window)
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer;
        if original_windows > 0 && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) > 0 {
            *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) -= 1;
        }
        if wipe
            && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) <= 0
            && (!load::<*mut c_void>(buffer, super::BUFFER_PREV).is_null()
                || !load::<*mut c_void>(buffer, crate::value::window::BUFFER_NEXT).is_null()
                || !eval_retired::reovim_buffer_may_end_visual())
        {
            if clear_window_buffer {
                *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER) = ptr::null_mut();
            }
            let mut tab = *super::host::first_tab();
            while !tab.is_null() {
                let mut other_window = reovim_base::typed_refs::LiveTabpage::from_raw(tab)
                .and_then(first_win_of_tab)
                .map_or(ptr::null_mut(), |w| w.as_ptr());
                while !other_window.is_null() {
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_forget_file(other_window,
                        load(buffer, crate::value::window::BUF_NUMBER));
                    other_window = load(other_window, crate::value::window::WIN_NEXT);
                }
                tab = load(tab, crate::value::window::TAB_NEXT);
            }
            let short = load::<*mut u8>(buffer, crate::value::window::BUF_SFNAME);
            let full = load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME);
            if short != full {
                crate::allocation::xfree(short.cast());
            }
            *field::<*mut u8>(buffer, crate::value::window::BUF_SFNAME) = ptr::null_mut();
            crate::allocation::xfree(full.cast());
            *field::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME) = ptr::null_mut();
            let previous = load::<*mut c_void>(buffer, super::BUFFER_PREV);
            let next = load::<*mut c_void>(buffer, crate::value::window::BUFFER_NEXT);
            if previous.is_null() {
                *super::host::first_buffer() = next;
            } else {
                *field::<*mut c_void>(previous, crate::value::window::BUFFER_NEXT) = next;
            }
            if next.is_null() {
                *super::LAST_BUFFER = previous;
            } else {
                *field::<*mut c_void>(next, super::BUFFER_PREV) = previous;
            }
            free_buffer(buffer);
        } else {
            if delete {
                free_buffer_stuff(buffer, 3);
                *field::<i32>(buffer, crate::value::window::BUFFER_FLAGS) =
                    crate::value::window::BUFFER_CHECK_READONLY_FLAG | super::BUFFER_NEVERLOADED_FLAG;
                *field::<bool>(buffer, crate::value::window::BUFFER_OPTIONS_INITIALIZED) = false;
            }
            buf_clear_file(buffer);
            if clear_window_buffer {
                *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER) = ptr::null_mut();
            }
            if delete {
                *field::<i32>(buffer, crate::value::window::BUF_LISTED) = 0;
            }
        }
        true
    }
}
export!(reovim_close_buffer,close_buffer,(window:*mut c_void,buffer:*mut c_void,action:i32,abort_if_last:bool,ignore_abort:bool)->bool);

unsafe fn maketitle() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !super::host::title_redrawing() {
            reovim_base::editor_globals::set_need_maketitle(1);
            return;
        }
        reovim_base::editor_globals::set_need_maketitle(0);
        let previous_title = crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_last_title_value(false);
        let previous_icon = crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_last_title_value(true);
        if *super::TITLE_ENABLED == 0
            && *super::ICON_ENABLED == 0
            && (*previous_title).is_null()
            && (*previous_icon).is_null()
        {
            return;
        }
        let mut buffer = core::mem::MaybeUninit::<[u8; 1025]>::uninit();
        let output = buffer.as_mut_ptr().cast::<u8>();
        let mut title = ptr::null_mut();
        if *super::TITLE_ENABLED != 0 {
            let width = if *super::TITLE_LENGTH > 0 {
                ((*super::TITLE_LENGTH * i64::from(*super::host::columns()) / 100) as i32).max(10)
            } else {
                0
            };
            let format = *super::TITLE_FORMAT;
            if *format != 0 {
                if reovim_base::editor_globals::stl_syntax() & super::STATUSLINE_IN_TITLE != 0 {
                    super::host::build_title(*super::host::current_win(), output, 1025, format, false, width);
                    title = output;
                } else {
                    title = format;
                }
            } else {
                super::host::build_title(
                    *super::host::current_win(),
                    output,
                    1025,
                    c"%t%( %M%)%( (%{expand('%:p:~:h')})%)%a - Nvim"
                        .as_ptr()
                        .cast_mut()
                        .cast(),
                    false,
                    width,
                );
                title = output;
            }
        }
        let mut must_set = value_change(title, previous_title);
        let mut icon = ptr::null_mut();
        if *super::ICON_ENABLED != 0 {
            icon = output;
            let format = *super::ICON_FORMAT;
            if *format != 0 {
                if reovim_base::editor_globals::stl_syntax() & super::STATUSLINE_IN_ICON != 0 {
                    super::host::build_title(*super::host::current_win(), output, 1025, format, true, 0);
                } else {
                    icon = format;
                }
            } else {
                let mut name = buf_spname(*super::host::current_buf());
                if name.is_null() {
                    name = super::host::title_path_tail(load(*super::host::current_buf(), crate::value::window::BUFFER_FULL_NAME));
                }
                let length = CStr::from_ptr(name.cast()).to_bytes().len();
                if length > 100 {
                    let offset = length - 100;
                    let end = crate::text_unicode::reovim_text_cp_bounds(
                        name,
                        name.add(offset),
                        i32::MAX,
                    )
                    .end_off;
                    name = name.add(offset + end as usize);
                }
                let bytes = CStr::from_ptr(name.cast()).to_bytes_with_nul();
                ptr::copy_nonoverlapping(bytes.as_ptr(), output, bytes.len());
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_trans_characters(output, 1025);
            }
        }
        must_set |= value_change(icon, previous_icon);
        if must_set {
            super::host::reset_title();
        }
    }
}
export!(reovim_maketitle,maketitle,()->());

unsafe fn ex_buffer_all(args: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut split_status = 1;
        let mut open_windows = 0;
        let had_tab = *super::host::tab_modifier();
        let count = if load::<i32>(args, super::EX_ADDRESS_COUNT) == 0 {
            9999
        } else {
            load(args, super::EX_LAST_LINE)
        };
        let command = load::<i32>(args, super::EX_COMMAND_ID);
        let all = command != super::UNHIDE_COMMAND && command != super::SPLIT_UNHIDE_COMMAND;
        crate::value::window::eval_retired::reset_VIsual_and_resel();
        super::host::set_jumpmark();
        if had_tab > 0 {
            goto_tabpage_tp(*super::host::first_tab(), true, true);
        }
        loop {
            let mut next_tab = load::<*mut c_void>(*super::host::current_tab(), crate::value::window::TAB_NEXT);
            let mut window = if load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING) {
                *super::host::last_win()
            } else {
                *super::host::first_win()
            };
            while !window.is_null() {
                let mut next_window = if load::<bool>(window, crate::value::window::WIN_FLOATING) {
                    let previous = load::<*mut c_void>(window, crate::value::window::WIN_PREV);
                    if load::<bool>(previous, crate::value::window::WIN_FLOATING) {
                        previous
                    } else {
                        *super::host::first_win()
                    }
                } else {
                    let next = load::<*mut c_void>(window, crate::value::window::WIN_NEXT);
                    if next.is_null() || load::<bool>(next, crate::value::window::WIN_FLOATING) {
                        ptr::null_mut()
                    } else {
                        next
                    }
                };
                let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
                let incomplete = if *super::host::split_modifiers() & crate::value::window::SPLIT_VERTICAL != 0 {
                    i64::from(
                        load::<i32>(window, crate::value::window::WIN_HEIGHT)
                            + load::<i32>(window, crate::value::window::WIN_HSEP)
                            + load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT),
                    ) < i64::from(*super::host::rows())
                        - *super::host::command_height()
                        - i64::from(tabline_height())
                        - i64::from(global_stl_height())
                } else {
                    load::<i32>(window, crate::value::window::WIN_WIDTH) != *super::host::columns()
                };
                if (load::<i32>(buffer, crate::value::window::BUF_WINDOWS) > 1
                    || load::<bool>(window, crate::value::window::WIN_FLOATING)
                    || incomplete
                    || (had_tab > 0 && window != *super::host::first_win()))
                    && *super::host::first_win() != *super::host::last_win()
                    && !load::<bool>(window, crate::value::window::WIN_LOCKED)
                    && load::<i32>(buffer, crate::value::window::BUFFER_LOCKED) <= 0
                    && !crate::value::window::eval_retired::reovim_window_aucmd(window)
                {
                    if win_close(window, false, false) == 0 {
                        break;
                    }
                    next_window = if load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING) {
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
            goto_tabpage_tp(next_tab, true, true);
        }
        reovim_base::editor_globals::add_autocmd_no_enter(1);
        win_enter_ext(lastwin_nofloating(ptr::null_mut()),
            crate::value::window::ENTER_AUTOCMD | crate::value::window::LEAVE_AUTOCMD,
        );
        reovim_base::editor_globals::add_autocmd_no_leave(1);
        let mut buffer = *super::host::first_buffer();
        while !buffer.is_null() && open_windows < count {
            if (!all && load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null())
                || load::<i32>(buffer, crate::value::window::BUF_LISTED) == 0
            {
                buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                continue;
            }
            let window = if had_tab != 0 {
                if load::<i32>(buffer, crate::value::window::BUF_WINDOWS) > 0 {
                    *super::host::last_win()
                } else {
                    ptr::null_mut()
                }
            } else {
                let mut window = *super::host::first_win();
                while !window.is_null() {
                    if !load::<bool>(window, crate::value::window::WIN_FLOATING)
                        && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer
                    {
                        break;
                    }
                    window = load(window, crate::value::window::WIN_NEXT);
                }
                if !window.is_null() {
                    win_move_after(window, *super::host::current_win());
                }
                window
            };
            if window.is_null() && split_status == 1 {
                let mut reference = BufferRef {
                    buffer,
                    number: load(buffer, crate::value::window::BUF_NUMBER),
                    free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
                };
                let saved_equal = *super::host::equal_always() != 0;
                *super::host::equal_always().cast_mut() = 1;
                split_status = win_split(0, super::SPLIT_ROOM | super::SPLIT_BELOW_FLAG);
                open_windows += 1;
                *super::host::equal_always().cast_mut() = i32::from(saved_equal);
                if split_status == 0 {
                    buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                    continue;
                }
                reovim_base::editor_globals::set_swap_exists_action(super::SWAP_DIALOG);
                set_curbuf(buffer,
                    super::GOTO_BUFFER_ACTION,
                    *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG == 0,
                );
                if !bufref_valid(&mut reference) {
                    reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
                    break;
                }
                if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT {
                    let mut cleanup = core::mem::MaybeUninit::<[usize; 16]>::uninit();
                    super::host::cleanup_enter(cleanup.as_mut_ptr().cast());
                    win_close(*super::host::current_win(), true, false);
                    open_windows -= 1;
                    reovim_base::editor_globals::set_swap_exists_action(super::SWAP_NONE);
                    reovim_base::editor_globals::set_swap_exists_did_quit(true);
                    super::host::cleanup_leave(cleanup.as_mut_ptr().cast());
                } else {
                    handle_swap_exists(ptr::null_mut());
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
            buffer = load(buffer, crate::value::window::BUFFER_NEXT);
        }
        reovim_base::editor_globals::add_autocmd_no_enter(-1);
        win_enter_ext(*super::host::first_win(), crate::value::window::ENTER_AUTOCMD | crate::value::window::LEAVE_AUTOCMD);
        reovim_base::editor_globals::add_autocmd_no_leave(-1);
        let mut window = *super::host::last_win();
        while open_windows > count {
            let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
            let close = (buf_hide(buffer)
                || !crate::value::window::eval_retired::reovim_window_buffer_changed(buffer)
                || eval_retired::reovim_buffer_autowrite(buffer) == 1)
                && !crate::value::window::eval_retired::reovim_window_aucmd(window);
            if !tabpage_win_valid(*super::host::current_tab(), window) {
                window = *super::host::last_win();
            } else if close {
                win_close(window, !buf_hide(load(window, crate::value::window::WIN_BUFFER)), false);
                open_windows -= 1;
                window = *super::host::last_win();
            } else {
                window = load(window, crate::value::window::WIN_PREV);
                if window.is_null() {
                    break;
                }
            }
        }
    }
}
export!(reovim_ex_buffer_all,ex_buffer_all,(args:*mut c_void)->());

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
unsafe fn fileinfo(full: i32, short_help: i32, dont_truncate: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let output = crate::allocation::xmalloc(1025).cast::<u8>();
        let out_slice = core::slice::from_raw_parts_mut(output, 1025);
        let mut length = 0;
        if full > 1 {
            length += fileinfo_append(out_slice, b"buf ");
            let number = WindowDecimal::new(i64::from(load::<i32>(*super::host::current_buf(), crate::value::window::BUF_NUMBER)));
            length += fileinfo_append(&mut out_slice[length..], number.digits());
            length += fileinfo_append(&mut out_slice[length..], b": ");
        }
        out_slice[length] = b'"';
        length += 1;
        let name = buf_spname(*super::host::current_buf());
        if !name.is_null() {
            length += fileinfo_append(
                &mut out_slice[length..],
                CStr::from_ptr(name.cast()).to_bytes(),
            );
        } else {
            let name = if full == 0 && !load::<*mut u8>(*super::host::current_buf(), crate::value::window::BUF_FNAME).is_null() {
                load(*super::host::current_buf(), crate::value::window::BUF_FNAME)
            } else {
                load(*super::host::current_buf(), crate::value::window::BUFFER_FULL_NAME)
            };
            super::host::buffer_home_replace(
                if short_help != 0 {
                    *super::host::current_buf()
                } else {
                    ptr::null_mut()
                },
                name,
                output.add(length),
                1025 - length,
            );
            length += CStr::from_ptr(output.add(length).cast()).to_bytes().len();
        }
        let dont_write = bt_dontwrite(*super::host::current_buf());
        length += fileinfo_append(&mut out_slice[length..], b"\"");
        let modified = if crate::value::window::eval_retired::reovim_window_buffer_changed(*super::host::current_buf()) {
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
        for (flag, text) in [
            (super::BUFFER_NOTEDITED_FLAG, c"[Not edited]"),
            (crate::value::window::BUFFER_NEW_FLAG, c"[New]"),
            (super::READ_ERROR_FLAG, c"[Read errors]"),
        ] {
            if load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_FLAGS) & flag != 0
                && (flag == super::READ_ERROR_FLAG || !dont_write)
            {
                let text = crate::value::typval_retired::reovim_value_translate(text.as_ptr().cast());
                length += fileinfo_append(
                    &mut out_slice[length..],
                    CStr::from_ptr(text.cast()).to_bytes(),
                );
            }
        }
        if load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_READONLY) != 0 {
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
        if crate::value::window::eval_retired::reovim_window_buffer_changed(*super::host::current_buf())
            || load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_FLAGS) & super::BUFFER_WRITE_MASK != 0
            || load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_READONLY) != 0
        {
            length += fileinfo_append(&mut out_slice[length..], b" ");
        }
        if load::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_MLFLAGS) & crate::value::window::EMPTY_ML_FLAG != 0 {
            let text = crate::value::typval_retired::reovim_value_translate(c"--No lines in buffer--".as_ptr().cast());
            length += fileinfo_append(
                &mut out_slice[length..],
                CStr::from_ptr(text.cast()).to_bytes(),
            );
        } else {
            let cursor = load::<crate::value::mbyte::Position>(*super::host::current_win(), super::host::win_cursor());
            let count = load::<i32>(*super::host::current_buf(), crate::value::window::BUF_LINES);
            let ruler = *super::host::ruler() != 0;
            length += super::host::fileinfo_lines(
                &mut out_slice[length..],
                i64::from(cursor.line),
                i64::from(count),
                calc_percentage(cursor.line as i64, count as i64),
                ruler,
            );
            if !ruler {
                super::host::validate_virtual_column(*super::host::current_win());
                let cursor = load::<crate::value::mbyte::Position>(*super::host::current_win(), super::host::win_cursor());
                length += reovim_col_print(output.add(length),
                    1025 - length,
                    cursor.col + 1,
                    load::<i32>(*super::host::current_win(), crate::value::window::WINDOW_VIRTUAL_COLUMN) + 1,
                ) as usize;
            }
        }
        append_arg_number(*super::host::current_win(), output.add(length), 1025 - length);
        if dont_truncate {
            eval_retired::msg_start();
            let saved_scroll = reovim_base::editor_globals::msg_scroll();
            reovim_base::editor_globals::set_msg_scroll(1);
            super::host::fileinfo_message(CStr::from_ptr(output.cast()));
            reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        } else {
            let message = super::host::fileinfo_truncate(output);
            if reovim_base::editor_globals::restart_edit() != 0 || (*super::host::msg_scrolled() != 0 && !*super::host::message_wait_return()) {
                super::host::fileinfo_keep_message(message);
            }
        }
        crate::allocation::xfree(output.cast());
    }
}
export!(reovim_fileinfo,fileinfo,(full:i32,short_help:i32,dont_truncate:bool)->());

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
fn pad_list_entry_to_col40(buf: &mut [u8], mut length: usize, text_width: i32, max_len: usize) -> usize {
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

unsafe fn buflist_list(args: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        super::host::list_message_kind();
        let time_order = CStr::from_ptr(load::<*mut u8>(args, super::EX_ARGUMENT).cast())
            .to_bytes()
            .contains(&b't');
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
                .map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
        }
        let mut index = 0;
        while let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
            && !*super::host::buffer_interrupt()
        {
            // Read command options anew each iteration; polling may change editor state.
            let argument = CStr::from_ptr(load::<*mut u8>(args, super::EX_ARGUMENT).cast()).to_bytes();
            let force = load::<i32>(args, super::EX_COMMAND_FORCE) != 0;
            let term_ptr = live_buf.read(reovim_base::typed_refs::buf::TERMINAL);
            let terminal = (!term_ptr.is_null())
                .then(|| crate::value::window::eval_retired::reovim_buffer_terminal_running(term_ptr));
            let is_current = buffer == *super::host::current_buf();
            let alt_fnum = super::host::curwin_live()
                .map_or(0, |w| w.read(reovim_base::typed_refs::win::ALT_FNUM));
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
                let name = buf_spname(buffer);
                if !name.is_null() {
                    fileinfo_append(
                        core::slice::from_raw_parts_mut(
                            super::LIST_NAME_BUFFER,
                            super::LIST_NAME_CAPACITY,
                        ),
                        CStr::from_ptr(name.cast()).to_bytes(),
                    );
                } else {
                    super::host::buffer_home_replace(
                        buffer,
                        live_buf.read(reovim_base::typed_refs::buf::FNAME),
                        super::LIST_NAME_BUFFER,
                        super::LIST_NAME_CAPACITY,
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
                    length = pad_list_entry_to_col40(
                        core::slice::from_raw_parts_mut(super::IO_BUFFER, 1007),
                        length,
                        width,
                        1007,
                    );
                    let argument = load::<*mut u8>(args, super::EX_ARGUMENT);
                    let used = live_buf.read(reovim_base::typed_refs::buf::LAST_USED);
                    if CStr::from_ptr(argument.cast()).to_bytes().contains(&b't') && used != 0 {
                        eval_retired::reovim_buffer_list_format_time(
                            super::IO_BUFFER.add(length),
                            1025 - length,
                            used,
                        );
                    } else {
                        let line = if is_current {
                            load::<crate::value::mbyte::Position>(
                                *super::host::current_win(),
                                super::host::win_cursor(),
                            )
                            .line
                        } else {
                            (*field::<crate::value::mbyte::Position>(
                                buflist_findfmark(buffer),
                                crate::value::window::FMARK_POSITION,
                            ))
                            .line
                        };
                        super::host::list_format_line(
                            core::slice::from_raw_parts_mut(
                                super::IO_BUFFER.add(length),
                                1025 - length,
                            ),
                            i64::from(line),
                        );
                    }
                    super::host::list_message_output(super::IO_BUFFER);
                    super::host::list_poll();
                }
            }
            if time_order {
                index += 1;
                buffer = sorted
                    .get(index)
                    .copied()
                    .map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
            } else {
                buffer = load(buffer, crate::value::window::BUFFER_NEXT);
            }
        }
    }
}
export!(reovim_buflist_list,buflist_list,(args:*mut c_void)->());

unsafe fn do_buffer_ext(action: i32,
    start: i32,
    direction: i32,
    mut count: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
                    buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                    if buffer.is_null() {
                        buffer = *super::host::first_buffer();
                    }
                    if buffer == *super::host::current_buf() || crate::value::window::eval_retired::reovim_window_buffer_changed(buffer) {
                        break;
                    }
                }
            }
            if !crate::value::window::eval_retired::reovim_window_buffer_changed(buffer) {
                super::host::switch_buffer_error(0, 0, 0, "");
                return 0;
            }
        } else if start == super::BUFFER_FIRST_START && count != 0 {
            while !buffer.is_null() && load::<i32>(buffer, crate::value::window::BUF_NUMBER) != count {
                buffer = load(buffer, crate::value::window::BUFFER_NEXT);
            }
        } else {
            let help_only = flags & super::SKIP_HELP_FLAG != 0 && load::<bool>(buffer, crate::value::window::BUFFER_HELP);
            let mut previous = ptr::null_mut();
            while count > 0
                || (previous != buffer
                    && !unload
                    && if help_only {
                        !load::<bool>(buffer, crate::value::window::BUFFER_HELP)
                    } else {
                        load::<i32>(buffer, crate::value::window::BUF_LISTED) == 0
                    })
            {
                if previous.is_null() {
                    previous = buffer;
                }
                if direction == super::BUFFER_FORWARD {
                    buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                    if buffer.is_null() {
                        buffer = *super::host::first_buffer();
                    }
                } else {
                    buffer = load(buffer, super::BUFFER_PREV);
                    if buffer.is_null() {
                        buffer = *super::LAST_BUFFER;
                    }
                }
                if unload
                    || if help_only {
                        load::<bool>(buffer, crate::value::window::BUFFER_HELP)
                    } else {
                        load::<i32>(buffer, crate::value::window::BUF_LISTED) != 0
                            && (flags & super::SKIP_HELP_FLAG == 0
                                || !load::<bool>(buffer, crate::value::window::BUFFER_HELP))
                    }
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
        if buffer.is_null() {
            if start == super::BUFFER_FIRST_START {
                if !unload {
                    super::host::switch_buffer_error(2, count, 0, "");
                }
            } else {
                super::host::switch_buffer_error(
                    if direction == super::BUFFER_FORWARD { 3 } else { 4 },
                    0,
                    0,
                    "",
                );
            }
            return 0;
        }
        let force = flags & crate::value::window::FORCE_BUFFER_FLAG != 0;
        if action == super::GOTO_BUFFER_ACTION
            && buffer != *super::host::current_buf()
            && !check_can_set_curbuf_forceit(i32::from(force))
        {
            return 0;
        }
        if (action == super::GOTO_BUFFER_ACTION || action == super::SPLIT_BUFFER_ACTION)
            && load::<i32>(buffer, crate::value::window::BUFFER_FLAGS) & crate::value::window::DUMMY_BUFFER_FLAG != 0
        {
            super::host::switch_buffer_error(2, count, 0, "");
            return 0;
        }
        if unload {
            if !can_unload_buffer(buffer) {
                return 0;
            }
            let mut reference = BufferRef {
                buffer,
                number: load(buffer, crate::value::window::BUF_NUMBER),
                free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
            };
            if action != super::WIPE_ACTION
                && load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null()
                && load::<i32>(buffer, crate::value::window::BUF_LISTED) == 0
            {
                return 0;
            }
            if !force && crate::value::window::eval_retired::reovim_window_buffer_changed(buffer) {
                if (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0)
                    && *super::WRITE_ENABLED != 0
                {
                    super::host::dialog_changed(buffer);
                    if !bufref_valid(&mut reference) || crate::value::window::eval_retired::reovim_window_buffer_changed(buffer) {
                        return 0;
                    }
                } else {
                    super::host::switch_buffer_error(
                        5,
                        0,
                        load::<i32>(buffer, crate::value::window::BUF_NUMBER),
                        "",
                    );
                    return 0;
                }
            }
            let terminal = load::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL);
            if !force && !terminal.is_null() && crate::value::window::eval_retired::reovim_buffer_terminal_running(terminal) {
                if *super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0 {
                    if !super::host::close_terminal_dialog(buffer) {
                        return 0;
                    }
                } else {
                    let fname = load::<*const u8>(buffer, crate::value::window::BUF_FNAME);
                    let fname_str = if fname.is_null() {
                        ""
                    } else {
                        CStr::from_ptr(fname.cast()).to_str().unwrap_or("")
                    };
                    super::host::switch_buffer_error(6, 0, 0, fname_str);
                    return 0;
                }
            }
            let number = load::<i32>(buffer, crate::value::window::BUF_NUMBER);
            if buffer == *super::host::current_buf() && *super::host::visual_active() {
                crate::value::window::eval_retired::end_visual_mode();
            }
            let mut listed = *super::host::first_buffer();
            while !listed.is_null() {
                if load::<i32>(listed, crate::value::window::BUF_LISTED) != 0 && listed != buffer {
                    break;
                }
                listed = load(listed, crate::value::window::BUFFER_NEXT);
            }
            if listed.is_null() && buffer == *super::host::current_buf() {
                return empty_curbuf(true, flags & crate::value::window::FORCE_BUFFER_FLAG, action);
            }
            while buffer == *super::host::current_buf()
                && !load::<bool>(*super::host::current_win(), crate::value::window::WIN_LOCKED)
                && load::<i32>(
                    load::<*mut c_void>(*super::host::current_win(), crate::value::window::WIN_BUFFER),
                    crate::value::window::BUFFER_LOCKED,
                ) <= 0
                && (crate::value::window::eval_retired::reovim_window_aucmd(*super::host::last_win())
                    || !(one_window(*super::host::current_win(), ptr::null_mut())
                        && load::<*mut c_void>(*super::host::first_tab(), crate::value::window::TAB_NEXT).is_null()))
            {
                if win_close(*super::host::current_win(), false, false) == 0 {
                    break;
                }
            }
            if buffer != *super::host::current_buf() {
                if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_jumplist_forget_file(*super::host::current_win(), number);
                }
                close_windows(buffer, false);
                if buffer != *super::host::current_buf()
                    && bufref_valid(&mut reference)
                    && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) <= 0
                {
                    close_buffer(ptr::null_mut(), buffer, action, false, false);
                }
                return 1;
            }
            buffer = ptr::null_mut();
            fallback = ptr::null_mut();
            let preferred = super::AUTOCOMMAND_NEW_BUFFER.cast::<BufferRef>();
            if !(*preferred).buffer.is_null()
                && bufref_valid(preferred)
                && load::<i32>((*preferred).buffer, super::BUFFER_SPLIT_LOCK) == 0
            {
                buffer = (*preferred).buffer;
            } else if load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN) > 0 {
                if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_jumplist_forget_file(*super::host::current_win(), number);
                }
                if load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN) > 0 {
                    let mut index = load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_IDX);
                    if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                        if index == load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN) {
                            index = load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN) - 1;
                            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_IDX) = index;
                        }
                    } else {
                        index -= 1;
                        if index < 0 {
                            index = load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN) - 1;
                        }
                    }
                    let initial_index = index;
                    while *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0
                        || index != load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_IDX)
                    {
                        let jump = field::<u8>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST)
                            .add(index as usize * super::EXTENDED_MARK_SIZE);
                        buffer = buflist_findnr(load(jump.cast(), super::EXTENDED_MARK_NUMBER));
                        if !buffer.is_null() {
                            if buffer == *super::host::current_buf()
                                || load::<i32>(buffer, crate::value::window::BUF_LISTED) == 0
                                || super::host::buffer_type(buffer, false)
                                || load::<i32>(buffer, super::BUFFER_SPLIT_LOCK) != 0
                            {
                                buffer = ptr::null_mut();
                            } else if load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null() {
                                if fallback.is_null() {
                                    fallback = buffer;
                                }
                                buffer = ptr::null_mut();
                            }
                        }
                        if !buffer.is_null() {
                            if *super::JUMP_OPTIONS & super::JUMP_CLEAN_FLAG != 0 {
                                *field::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_IDX) = index;
                                update_jumplist = false;
                            }
                            break;
                        }
                        if index == 0
                            && load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_IDX)
                                == load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN)
                        {
                            break;
                        }
                        index -= 1;
                        if index < 0 {
                            index = load::<i32>(*super::host::current_win(), crate::value::window::WIN_JUMPLIST_LEN) - 1;
                        }
                        if index == initial_index {
                            break;
                        }
                    }
                }
            }
            if buffer.is_null() {
                let mut forward = true;
                buffer = load(*super::host::current_buf(), crate::value::window::BUFFER_NEXT);
                loop {
                    if buffer.is_null() {
                        if !forward {
                            break;
                        }
                        buffer = load(*super::host::current_buf(), super::BUFFER_PREV);
                        forward = false;
                        continue;
                    }
                    if load::<bool>(buffer, crate::value::window::BUFFER_HELP)
                        == load::<bool>(*super::host::current_buf(), crate::value::window::BUFFER_HELP)
                        && load::<i32>(buffer, crate::value::window::BUF_LISTED) != 0
                        && !super::host::buffer_type(buffer, false)
                        && load::<i32>(buffer, super::BUFFER_SPLIT_LOCK) == 0
                    {
                        if !load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null() {
                            break;
                        }
                        if fallback.is_null() {
                            fallback = buffer;
                        }
                    }
                    buffer = load(
                        buffer,
                        if forward {
                            crate::value::window::BUFFER_NEXT
                        } else {
                            super::BUFFER_PREV
                        },
                    );
                }
            }
            if buffer.is_null() {
                buffer = fallback;
            }
            if buffer.is_null() {
                let mut candidate = *super::host::first_buffer();
                while !candidate.is_null() {
                    if load::<i32>(candidate, crate::value::window::BUF_LISTED) != 0
                        && candidate != *super::host::current_buf()
                        && !super::host::buffer_type(candidate, false)
                        && load::<i32>(candidate, super::BUFFER_SPLIT_LOCK) == 0
                    {
                        buffer = candidate;
                        break;
                    }
                    candidate = load(candidate, crate::value::window::BUFFER_NEXT);
                }
            }
            if buffer.is_null() {
                buffer = load(*super::host::current_buf(), crate::value::window::BUFFER_NEXT);
                if buffer.is_null() {
                    buffer = load(*super::host::current_buf(), super::BUFFER_PREV);
                }
                if super::host::buffer_type(buffer, false)
                    || (!buffer.is_null()
                        && buffer != *super::host::current_buf()
                        && load::<i32>(buffer, super::BUFFER_SPLIT_LOCK) != 0)
                {
                    buffer = ptr::null_mut();
                }
            }
        }
        if buffer.is_null() {
            return empty_curbuf(false, flags & crate::value::window::FORCE_BUFFER_FLAG, action);
        }
        if action == super::SPLIT_BUFFER_ACTION && !swbuf_goto_win_with_buf(buffer).is_null() {
            return 1;
        }
        if buffer != *super::host::current_buf() && load::<i32>(buffer, super::BUFFER_SPLIT_LOCK) != 0 {
            super::host::switch_buffer_error(7, 0, 0, "");
            return 0;
        }
        if action == super::SPLIT_BUFFER_ACTION && win_split(0, 0) == 0 {
            return 0;
        }
        if buffer == *super::host::current_buf() {
            return 1;
        }
        if action == super::GOTO_BUFFER_ACTION && !super::host::can_abandon(*super::host::current_buf(), force) {
            if (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0) && *super::WRITE_ENABLED != 0
            {
                let mut reference = BufferRef {
                    buffer,
                    number: load(buffer, crate::value::window::BUF_NUMBER),
                    free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
                };
                super::host::dialog_changed(*super::host::current_buf());
                if !bufref_valid(&mut reference) {
                    return 0;
                }
            }
            if crate::value::window::eval_retired::reovim_window_buffer_changed(*super::host::current_buf()) {
                let cur = *super::host::current_buf();
                let running = !load::<*mut c_void>(cur, crate::value::window::BUF_TERMINAL).is_null()
                    && super::host::job_running(load::<i64>(cur, super::BUFFER_CHANNEL) as u64);
                super::host::modified_buffer_error(running, None);
                return 0;
            }
        }
        set_curbuf(buffer, action, update_jumplist);
        if action == super::SPLIT_BUFFER_ACTION {
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_SCROLLBIND) = 0;
            *field::<i32>(*super::host::current_win(), crate::value::window::WIN_CURSORBIND) = 0;
        }
        i32::from(!super::host::script_aborting())
    }
}
export!(reovim_do_buffer_ext,do_buffer_ext,(action:i32,start:i32,direction:i32,count:i32,flags:i32)->i32);

#[repr(C)]
struct FuzzyBufferCompletion {
    index: i32,
    name: *mut u8,
    score: i32,
}
#[allow(non_snake_case)]
unsafe fn ExpandBufnames(pattern: *mut u8,
    count_out: *mut i32,
    files: *mut *mut *mut u8,
    options: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *count_out = 0;
        *files = ptr::null_mut();
        if options & super::COMPLETION_DIFF_FILTER != 0 && load::<i32>(*super::host::current_win(), crate::value::window::WIN_DIFF) == 0 {
            return 0;
        }
        let fuzzy = super::host::completion_fuzzy(pattern);
        let mut owned_pattern = false;
        let mut converted = ptr::null_mut();
        let mut storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
        let regex = storage.as_mut_ptr().cast::<c_void>();
        if !fuzzy {
            converted = if *pattern == b'^' && *pattern.add(1) != 0 {
                let bytes = CStr::from_ptr(pattern.add(1).cast()).to_bytes_with_nul();
                let copy = crate::allocation::xmalloc(bytes.len()).cast::<u8>();
                ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len());
                owned_pattern = true;
                copy
            } else if *pattern == b'^' {
                c"".as_ptr().cast_mut().cast()
            } else {
                pattern
            };
            *field::<*mut c_void>(regex, super::MATCH_PROGRAM) = super::host::regex_compile(converted);
        }
        let mut completions: Option<Vec<(reovim_base::typed_refs::LiveBuffer<'_>, *mut u8)>> = None;
        let mut fuzzy_completions = ptr::null_mut::<FuzzyBufferCompletion>();
        let mut count = 0;
        for round in 1..=2 {
            count = 0;
            let mut buffer = *super::host::first_buffer();
            while !buffer.is_null() {
                if load::<i32>(buffer, crate::value::window::BUF_LISTED) == 0
                    || (options & super::COMPLETION_DIFF_FILTER != 0
                        && (buffer == *super::host::current_buf() || !super::host::buffer_diffmode(buffer)))
                {
                    buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                    continue;
                }
                let mut name;
                let mut score = 0;
                if !fuzzy {
                    if load::<*mut c_void>(regex, super::MATCH_PROGRAM).is_null() {
                        if owned_pattern {
                            crate::allocation::xfree(converted.cast());
                        }
                        return 0;
                    }
                    name = buflist_match(regex, buffer, *super::COMPLETION_IGNORE_CASE != 0);
                } else {
                    name = ptr::null_mut();
                    score = super::host::completion_fuzzy_match(load(buffer, crate::value::window::BUF_SFNAME), pattern);
                    if score != super::COMPLETION_FUZZY_NONE {
                        name = load(buffer, crate::value::window::BUF_SFNAME);
                    }
                    if name.is_null() {
                        score =
                            super::host::completion_fuzzy_match(load(buffer, crate::value::window::BUFFER_FULL_NAME), pattern);
                        if score != super::COMPLETION_FUZZY_NONE {
                            name = load(buffer, crate::value::window::BUFFER_FULL_NAME);
                        }
                    }
                }
                if name.is_null() {
                    buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                    continue;
                }
                if round == 1 {
                    count += 1;
                    buffer = load(buffer, crate::value::window::BUFFER_NEXT);
                    continue;
                }
                let copied = if options & super::COMPLETION_HOME_REPLACE != 0 {
                    eval_retired::reovim_buffer_replace_home(buffer, name)
                } else {
                    let bytes = CStr::from_ptr(name.cast()).to_bytes_with_nul();
                    let copy = crate::allocation::xmalloc(bytes.len()).cast::<u8>();
                    ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len());
                    copy
                };
                if !fuzzy {
                    if let Some(ref mut list) = completions {
                        if let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
                        {
                            list.push((live_buf, copied));
                        }
                    } else {
                        *(*files).add(count as usize) = copied;
                    }
                } else {
                    fuzzy_completions
                        .add(count as usize)
                        .write(FuzzyBufferCompletion {
                            index: count,
                            name: copied,
                            score,
                        });
                }
                count += 1;
                buffer = load(buffer, crate::value::window::BUFFER_NEXT);
            }
            if count == 0 {
                break;
            }
            if round == 1 {
                if !fuzzy {
                    *files = crate::allocation::xmalloc(count as usize * core::mem::size_of::<*mut u8>())
                        .cast();
                    if options & super::COMPLETION_LAST_USED != 0 {
                        completions = Some(Vec::with_capacity(count as usize));
                    }
                } else {
                    fuzzy_completions = crate::allocation::xmalloc(
                        count as usize * core::mem::size_of::<FuzzyBufferCompletion>(),
                    )
                    .cast();
                }
            }
        }
        if !fuzzy {
            super::host::free_regex(load(regex, super::MATCH_PROGRAM));
            if owned_pattern {
                crate::allocation::xfree(converted.cast());
            }
            if let Some(mut list) = completions {
                if list.len() > 1 {
                    super::host::sort_buffer_completions(&mut list);
                }
                if !list.is_empty() && list[0].0.as_ptr() == *super::host::current_buf() {
                    for (index, &(_, name)) in list.iter().enumerate().skip(1) {
                        *(*files).add(index - 1) = name;
                    }
                    *(*files).add(list.len() - 1) = list[0].1;
                } else {
                    for (index, &(_, name)) in list.iter().enumerate() {
                        *(*files).add(index) = name;
                    }
                }
            }
        } else {
            super::host::completion_fuzzy_strings(fuzzy_completions.cast(), files, count);
        }
        *count_out = count;
        i32::from(count != 0)
    }
}
export!(reovim_ExpandBufnames,ExpandBufnames,(pattern:*mut u8,count_out:*mut i32,files:*mut *mut *mut u8,options:i32)->i32);

/// Retired `tests/window_layout.c`: `bufmatch_T` of `buffer.c` and `fuzmatch_str_T`.
#[cfg(test)]
mod buffer_layout_tests {
    use super::{
        FuzzyBufferCompletion, compute_rel_pos_counts, encode_buffer_line_bytes,
        should_append_line_newline,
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
        assert_eq!(RelativePosition::from_counts(0, 0, pct), RelativePosition::All);
        assert_eq!(
            RelativePosition::from_counts(10, 0, pct),
            RelativePosition::Bottom
        );
        assert_eq!(RelativePosition::from_counts(0, 10, pct), RelativePosition::Top);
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
}
