// Float configuration shares borrowed window state with lifecycle controllers.
const _: () = {
    use crate::value::abi_types::Config;
    assert!(core::mem::size_of::<Config>() == crate::value::window::CONFIG_SIZE);
    assert!(core::mem::offset_of!(Config, window) == super::CONFIG_WINDOW);
    assert!(core::mem::offset_of!(Config, bufpos) == super::CONFIG_BUFPOS);
    assert!(core::mem::offset_of!(Config, height) == crate::value::window::CONFIG_HEIGHT);
    assert!(core::mem::offset_of!(Config, width) == crate::value::window::CONFIG_WIDTH);
    assert!(core::mem::offset_of!(Config, row) == crate::value::window::CONFIG_ROW);
    assert!(core::mem::offset_of!(Config, col) == crate::value::window::CONFIG_COL);
    assert!(core::mem::offset_of!(Config, anchor) == crate::value::window::CONFIG_ANCHOR);
    assert!(core::mem::offset_of!(Config, relative) == super::CONFIG_RELATIVE);
    assert!(core::mem::offset_of!(Config, external) == super::CONFIG_EXTERNAL);
    assert!(core::mem::offset_of!(Config, focusable) == super::CONFIG_FOCUSABLE);
    assert!(core::mem::offset_of!(Config, mouse) == crate::value::window::CONFIG_MOUSE);
    assert!(core::mem::offset_of!(Config, zindex) == super::CONFIG_ZINDEX);
    assert!(core::mem::offset_of!(Config, style) == super::CONFIG_STYLE);
    assert!(core::mem::offset_of!(Config, border) == crate::value::window::CONFIG_BORDER);
    assert!(
        core::mem::offset_of!(Config, border_chars) == crate::value::window::CONFIG_BORDER_CHARS
    );
    assert!(core::mem::offset_of!(Config, border_hl_ids) == crate::value::window::CONFIG_BORDER_HL);
    assert!(core::mem::offset_of!(Config, noautocmd) == super::CONFIG_NOAUTOCMD);
    assert!(core::mem::offset_of!(Config, hide) == super::CONFIG_HIDE);
};

/// Pure Safe Rust predicate for whether a floating window displays its statusline.
#[inline]
fn should_show_float_statusline(has_statusline: bool, last_status: i64) -> bool {
    has_statusline && (last_status == 1 || last_status == 2)
}

/// Pure Safe Rust predicate for whether `'signcolumn'` needs to be reset to `"auto"` in minimal style.
#[inline]
fn should_replace_signcolumn(sign: &[u8]) -> bool {
    sign.first() != Some(&b'a') || sign.len() >= 8
}

/// Pure Safe Rust border adjustment calculation for `[top, right, bottom, left]`.
/// Returns `(new_adjust, changed)`.
#[inline]
fn compute_border_adjust(
    has_border: bool,
    border_chars: &[[u8; 32]; 8],
    current: [i32; 4],
) -> ([i32; 4], bool) {
    let mut next = current;
    let mut changed = false;
    for i in 0..4 {
        let side = i32::from(has_border && border_chars[2 * i + 1][0] != 0);
        if side != next[i] {
            changed = true;
            next[i] = side;
        }
    }
    (next, changed)
}

/// Pure Safe Rust non-multigrid float dimension clamping against screen rows/columns and border/cmdline.
#[inline]
fn clamp_float_dimensions(
    height: i32,
    width: i32,
    rows: i32,
    columns: i32,
    adjust: [i32; 4],
    zindex: i32,
    cmdheight: i32,
) -> (i32, i32) {
    let above = if zindex < super::MESSAGES_ZINDEX {
        cmdheight
    } else {
        0
    };
    let clamped_h = height.min(rows - adjust[0] - adjust[2] - above);
    let clamped_w = width.min(columns - adjust[1] - adjust[3]);
    (clamped_h, clamped_w)
}

/// Pure Safe Rust descending zindex comparator for floating windows.
#[inline]
fn compare_zindex_desc(za: i32, zb: i32) -> core::cmp::Ordering {
    zb.cmp(&za)
}

/// Pure Safe Rust option append formatting: omits the leading separator byte when `existing` is empty.
#[inline]
fn format_appended_option(existing: &[u8], suffix: &[u8]) -> Vec<u8> {
    let tail = if existing.is_empty() {
        suffix.get(1..).unwrap_or(suffix)
    } else {
        suffix
    };
    let mut out = Vec::with_capacity(existing.len() + tail.len());
    out.extend_from_slice(existing);
    out.extend_from_slice(tail);
    out
}

fn append_window_option(
    win: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
    opt: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::WindowTag, *mut u8>,
    suffix: &[u8],
) {
    let combined = format_appended_option(win.read_cstr_bytes(opt), suffix);
    replace_window_option(win, opt, &combined);
}

fn replace_window_option(
    win: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
    opt: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::WindowTag, *mut u8>,
    text: &[u8],
) {
    super::host::replace_string_option(win, opt, Some(text));
}

fn clear_window_option_if_nonempty(
    win: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
    opt: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::WindowTag, *mut u8>,
) -> bool {
    if win.read_cstr_bytes(opt).is_empty() {
        return false;
    }
    super::host::replace_string_option(win, opt, None);
    true
}

fn win_set_minimal_style_live(w: &mut reovim_base::typed_refs::LiveWindowMut<'_>) {
    use reovim_base::typed_refs::win;
    for opt in [
        win::NUMBER,
        win::RELATIVENUMBER,
        win::CURSORLINE,
        win::CURSORCOLUMN,
        win::SPELL,
        win::LIST,
    ] {
        w.write(opt, 0);
    }
    if w.read(win::FILL_EOB) != u32::from(b' ') {
        append_window_option(w, win::FILLCHARS, b",eob: ");
    }
    append_window_option(w, win::HIGHLIGHTS, b",EndOfBuffer:");
    super::host::parse_highlights(w.as_ref());
    if should_replace_signcolumn(w.read_cstr_bytes(win::SIGN_OPTION)) {
        replace_window_option(w, win::SIGN_OPTION, b"auto");
    }
    if w.read_cstr_bytes(win::FOLDCOLUMN).first() != Some(&b'0') {
        replace_window_option(w, win::FOLDCOLUMN, b"0");
    }
    if !w.read_cstr_bytes(win::COLORCOLUMN).is_empty() {
        replace_window_option(w, win::COLORCOLUMN, b"");
    }
    clear_window_option_if_nonempty(w, win::STATUSCOLUMN);
    if w.read(win::FLOATING)
        && clear_window_option_if_nonempty(w, win::STATUSLINE)
        && w.read(win::STATUS_HEIGHT) > 0
    {
        let cfg = w.read(WIN_CONFIG_TYPED);
        configure_float_copy_live(w, &cfg);
    }
}

export!(
    entry_custom "win_set_minimal_style",
    entry_win_set_minimal_style,
    (window: *mut c_void) -> (),
    {
        // SAFETY: Caller guarantees `window` is a live writable `win_T*` on the main thread.
        if let Some(mut w) = unsafe { reovim_base::typed_refs::LiveWindowMut::from_raw(window) } {
            win_set_minimal_style_live(&mut w);
        }
    }
);
pub use entry_win_set_minimal_style as reovim_win_set_minimal_style;

fn configure_float_copy_live(
    w: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
    source: &crate::value::abi_types::Config,
) {
    let mut config = *source;
    win_config_float_live(w, &mut config);
}

/// # Safety
/// Caller passes null or a live writable `win_T*` and initialized `Config*` on the main thread.
pub unsafe fn configure_float_copy(window: *mut c_void, source: *mut c_void) {
    // SAFETY: Caller passes null or a live writable `win_T*` and initialized `Config*` on the main thread.
    let (Some(mut w), Some(config)) = (unsafe {
        (
            reovim_base::typed_refs::LiveWindowMut::from_raw(window),
            source.cast::<crate::value::abi_types::Config>().as_ref(),
        )
    }) else {
        return;
    };
    configure_float_copy_live(&mut w, config);
}

#[inline]
fn validate_cursor_live(win: reovim_base::typed_refs::LiveWindow<'_>) {
    // SAFETY: `win` is a live `win_T` on the editor main thread.
    unsafe {
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win.as_ptr());
    }
}

#[inline]
fn mouse_find_win_live<'a>(
    grid: &mut i32,
    row: &mut i32,
    col: &mut i32,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    // SAFETY: `grid`, `row`, and `col` are valid writable scalars and the upcall returns null or a live `win_T*`.
    unsafe {
        reovim_base::typed_refs::LiveWindow::from_raw(
            crate::upcalls_l5_cursor::reovim_upcall_l5c_mouse_find_win_inner(grid, row, col),
        )
    }
}

#[inline]
fn find_api_window_live<'a>(handle: i32) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    // SAFETY: Main-thread upcall returns null or a live `win_T*` for `handle`.
    unsafe {
        reovim_base::typed_refs::LiveWindow::from_raw(
            eval_retired::reovim_api_indirect_reovim_window_find_api_window(handle),
        )
    }
}

#[inline]
fn set_must_redraw_live(kind: i32) {
    // SAFETY: Sets `must_redraw` on the editor main thread.
    unsafe {
        super::host::must_redraw(kind);
    }
}

fn win_config_float_live(
    w: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
    cfg: &mut crate::value::abi_types::Config,
) {
    use reovim_base::typed_refs::{ScreenGridTag, win};
    let show_status = should_show_float_statusline(
        !w.read_cstr_bytes(win::STATUSLINE).is_empty(),
        super::host::last_status_val(),
    );
    let status_height = w.read(win::STATUS_HEIGHT);
    if status_height != 0 && !show_status {
        win_remove_status_line_live(w, false);
    } else if status_height == 0 && show_status {
        w.write(win::STATUS_HEIGHT, 1);
    }
    w.write(win::WIDTH, cfg.width.max(1));
    w.write(win::HEIGHT, cfg.height.max(1));
    if cfg.relative == super::RELATIVE_CURSOR {
        if let Some(cw) = super::host::curwin_live() {
            validate_cursor_live(cw);
            cfg.relative = super::RELATIVE_WINDOW;
            cfg.row += f64::from(cw.read(win::WROW));
            cfg.col += f64::from(cw.read(win::WCOL));
            cfg.window = cw.handle();
        }
    } else if cfg.relative == super::RELATIVE_MOUSE {
        let (mut grid, mut row, mut col) = (
            reovim_base::editor_globals::mouse_grid(),
            reovim_base::editor_globals::mouse_row(),
            reovim_base::editor_globals::mouse_col(),
        );
        if let Some(mouse) = mouse_find_win_live(&mut grid, &mut row, &mut col) {
            cfg.relative = super::RELATIVE_WINDOW;
            cfg.row += f64::from(row);
            cfg.col += f64::from(col);
            cfg.window = mouse.handle();
        }
    }
    let mut dest = w.read(WIN_CONFIG_TYPED);
    let external_changed = cfg.external != dest.external;
    let mut border_changed =
        cfg.border != dest.border || dest.border_hl_ids != cfg.border_hl_ids;
    merge_win_config(&mut dest, cfg);
    w.write(WIN_CONFIG_TYPED, dest);
    let has_border = w.read(win::FLOATING) && dest.border;
    let (adjust, adj_changed) =
        compute_border_adjust(has_border, &dest.border_chars, w.read(win::BORDER_ADJ));
    if adj_changed {
        border_changed = true;
        w.write(win::BORDER_ADJ, adjust);
    }
    if !super::host::multigrid() {
        let (h, wd) = clamp_float_dimensions(
            w.read(win::HEIGHT),
            w.read(win::WIDTH),
            super::host::rows_val(),
            super::host::columns_val(),
            adjust,
            dest.zindex,
            super::host::command_height_val() as i32,
        );
        w.write(win::HEIGHT, h);
        w.write(win::WIDTH, wd);
    }
    super::host::win_set_inner_size_live(w, true);
    set_must_redraw_live(super::UPDATE_VALID);
    w.write(win::REDR_STATUS, w.read(win::STATUS_HEIGHT) != 0);
    w.write(win::POS_CHANGED, true);
    if external_changed || border_changed {
        w.write(win::HIGHLIGHT_UPDATE, 1);
        redraw_level_live(Some(w.as_ref()), crate::value::window::UPDATE_INVALID);
    }
    let mut row = dest.row as i32;
    let mut col = dest.col as i32;
    if dest.relative == super::RELATIVE_WINDOW
        && let Some(parent) = find_api_window_live(dest.window)
    {
        row += parent.read(win::ROW);
        col += parent.read(win::COL);
        let grid = parent.sub_ref::<ScreenGridTag, c_void>(win::GRIDVIEW);
        super::host::adjust_grid(grid, &mut row, &mut col);
        if dest.bufpos.line >= 0 {
            let max_line = parent
                .buffer()
                .map_or(0, reovim_base::typed_refs::LiveBuffer::line_count);
            let mut position = crate::value::mbyte::Position {
                line: (dest.bufpos.line + 1).min(max_line),
                col: dest.bufpos.col,
                extra: 0,
            };
            let (mut text_row, mut text_col) = (0, 0);
            text_screenpos(parent, &mut position, &mut text_row, &mut text_col);
            row += text_row - 1;
            col += text_col - 1;
        }
    }
    w.write(win::ROW, row);
    w.write(win::COL, col);
    if cfg.border {
        w.write(win::BORDER_REDRAW, true);
        redraw_level_live(Some(w.as_ref()), super::UPDATE_VALID);
    }
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe fn reovim_win_config_float(window: *mut c_void, config: *mut c_void) {
    // SAFETY: Caller passes a live writable `win_T*` and initialized `Config*` on the main thread.
    let (Some(mut w), Some(mut cfg)) = (unsafe {
        (
            reovim_base::typed_refs::LiveWindowMut::from_raw(window),
            config
                .cast::<crate::value::abi_types::Config>()
                .as_ref()
                .copied(),
        )
    }) else {
        return;
    };
    win_config_float_live(&mut w, &mut cfg);
}

fn win_float_remove(bang: bool, mut count: i32) {
    use reovim_base::typed_refs::{WinConfigTag, win, win_config};
    let mut windows = Vec::<(WindowRef, i32)>::new();
    let mut cur = super::host::lastwin_live();
    while let Some(win) = cur {
        if !win.is_floating() {
            break;
        }
        let zindex = win
            .sub_ref::<WinConfigTag, _>(win::CONFIG)
            .read(win_config::ZINDEX);
        windows.push((win.raw(), zindex));
        cur = win.prev();
    }
    if !windows.is_empty() {
        windows.sort_by(|a, b| compare_zindex_desc(a.1, b.1));
        for (wref, _) in windows {
            if let Some(live_win) =
                super::host::curtab_live().and_then(|tab| find_tabpage_win_live(tab, wref))
                && win_close(Some(live_win), false, false) == 0
            {
                break;
            }
            if !bang {
                count -= 1;
                if count == 0 {
                    break;
                }
            }
        }
    }
}
export!(
    entry_custom "win_float_remove",
    entry_win_float_remove,
    (bang: bool, count: i32) -> (),
    { win_float_remove(bang, count) }
);

fn win_check_anchored_floats_live(anchor_win: reovim_base::typed_refs::LiveWindow<'_>) {
    let handle = anchor_win.handle();
    let mut cur = super::host::lastwin_live_mut();
    while let Some(mut win) = cur {
        if !win.read(reovim_base::typed_refs::win::FLOATING) {
            break;
        }
        if win.read(reovim_base::typed_refs::win::RELATIVE) == super::RELATIVE_WINDOW
            && win.read(reovim_base::typed_refs::win::CONFIG_WINDOW) == handle
        {
            win.write(reovim_base::typed_refs::win::POS_CHANGED, true);
        }
        cur = win.into_prev();
    }
}

export!(
    entry_custom "win_check_anchored_floats",
    entry_win_check_anchored_floats,
    (anchor: *mut c_void) -> (),
    {
        // SAFETY: Caller guarantees `anchor` is a live `win_T*` for the duration of this call.
        if let Some(anchor_win) = unsafe { reovim_base::typed_refs::LiveWindow::from_raw(anchor) } {
            win_check_anchored_floats_live(anchor_win);
        }
    }
);
pub use entry_win_check_anchored_floats as reovim_win_check_anchored_floats;

fn reconfig_float_list(windows: &[WindowRef]) {
    for &wref in windows {
        // SAFETY: Each `WindowRef` was collected from the live floating window list on the main thread.
        let mut live_win = unsafe { wref.as_live_mut() };
        let cfg = live_win.read(WIN_CONFIG_TYPED);
        configure_float_copy_live(&mut live_win, &cfg);
    }
}

fn win_float_update_statusline() {
    let last_status = super::host::last_status_val();
    let mut cur = super::host::lastwin_live();
    let mut to_reconfig = Vec::<WindowRef>::new();
    while let Some(win) = cur {
        if !win.is_floating() {
            break;
        }
        let has_stl = !win
            .read_cstr_bytes(reovim_base::typed_refs::win::STATUSLINE)
            .is_empty();
        let show = should_show_float_statusline(has_stl, last_status);
        if show != (win.status_height() > 0) {
            to_reconfig.push(win.raw());
        }
        cur = win.prev();
    }
    reconfig_float_list(&to_reconfig);
}
export!(
    entry_custom "win_float_update_statusline",
    entry_win_float_update_statusline,
    () -> (),
    { win_float_update_statusline() }
);
pub use entry_win_float_update_statusline as reovim_win_float_update_statusline;

fn win_float_anchor_laststatus() {
    let mut cur = super::host::firstwin_live_mut();
    while let Some(mut win) = cur {
        if win.read(reovim_base::typed_refs::win::RELATIVE) == super::RELATIVE_LASTSTATUS {
            win.write(reovim_base::typed_refs::win::POS_CHANGED, true);
        }
        cur = win.into_next();
    }
}
export!(
    entry_custom "win_float_anchor_laststatus",
    entry_win_float_anchor_laststatus,
    () -> (),
    { win_float_anchor_laststatus() }
);

fn win_reconfig_floats() {
    let mut cur = super::host::lastwin_live();
    let mut to_reconfig = Vec::<WindowRef>::new();
    while let Some(win) = cur {
        if !win.is_floating() {
            break;
        }
        to_reconfig.push(win.raw());
        cur = win.prev();
    }
    reconfig_float_list(&to_reconfig);
}
export!(
    entry_custom "win_reconfig_floats",
    entry_win_reconfig_floats,
    () -> (),
    { win_reconfig_floats() }
);

fn win_float_valid_ref(target: WindowRef) -> bool {
    let mut cur = super::host::firstwin_live();
    while let Some(win) = cur {
        if win.raw() == target {
            return win.is_floating();
        }
        cur = win.next();
    }
    false
}

fn win_float_find_preview() -> *mut c_void {
    let mut cur = super::host::lastwin_live();
    while let Some(win) = cur {
        if !win.is_floating() {
            break;
        }
        if win.read(reovim_base::typed_refs::win::FLOAT_INFO) {
            return win.as_ptr();
        }
        cur = win.prev();
    }
    ptr::null_mut()
}
export!(
    entry_custom "win_float_find_preview",
    entry_win_float_find_preview,
    () -> *mut c_void,
    { win_float_find_preview() }
);
pub use entry_win_float_find_preview as reovim_win_float_find_preview;

fn win_float_find_altwin_live(
    target_ref: Option<WindowRef>,
    explicit_tab: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) -> Option<WindowRef> {
    let (alternate, fallback, check_tab) = match explicit_tab {
        None => (
            super::host::prevwin_live(),
            super::host::firstwin_live(),
            super::host::curtab_live(),
        ),
        Some(tp) => {
            debug_assert!(super::host::curtab_live().is_none_or(|cur| cur.raw() != tp.raw()));
            let first = tp.first_win();
            let previous = tp.prev_win();
            let alt = previous
                .filter(|prev| tabpage_win_valid_live(tp, prev.raw()))
                .or(first);
            (alt, first, Some(tp))
        }
    };
    if let (Some(alt), Some(tp)) = (alternate, check_tab)
        && tabpage_win_valid_live(tp, alt.raw())
        && Some(alt.raw()) != target_ref
        && alt.is_focusable()
        && !alt.is_hidden()
    {
        Some(alt.raw())
    } else {
        fallback.map(reovim_base::typed_refs::LiveWindow::raw)
    }
}

export!(
    entry_custom "win_float_find_altwin",
    entry_win_float_find_altwin,
    (win: *const c_void, tp: *const c_void) -> *mut c_void,
    {
        // SAFETY: When non-null, caller guarantees `tp` is a live `tabpage_T*`.
        let explicit_tab = unsafe { reovim_base::typed_refs::LiveTabpage::from_raw(tp.cast_mut()) };
        win_float_find_altwin_live(WindowRef::from_raw(win.cast_mut()), explicit_tab)
            .map_or(ptr::null_mut(), WindowRef::as_ptr)
    }
);
pub use entry_win_float_find_altwin as reovim_win_float_find_altwin;

fn handle_error_and_cleanup(
    window: Option<LiveWindowMut<'_>>,
    error: &mut ApiError,
) -> *mut c_void {
    if error.kind != super::ERROR_NONE {
        super::host::show_api_error_ref(error);
    }
    if let Some(mut live_win) = window {
        win_remove(Some(&mut live_win), None);
        win_free(Some(live_win), None);
    }
    crate::value::window::eval_retired::reovim_window_block(false);
    ptr::null_mut()
}

#[inline]
fn create_preview_buffer_live(error: &mut ApiError) -> i32 {
    // SAFETY: `error` is a valid writable `ApiError` on the editor main thread.
    unsafe {
        eval_retired::reovim_api_indirect_reovim_window_create_preview_buffer(
            ptr::from_mut(error).cast(),
        )
    }
}

#[inline]
fn find_preview_buffer_live<'a>(
    number: i32,
    error: &mut ApiError,
) -> Option<reovim_base::typed_refs::LiveBufferMut<'a>> {
    // SAFETY: `error` is writable and the upcall returns null or a live writable `buf_T*`.
    unsafe {
        reovim_base::typed_refs::LiveBufferMut::from_raw(
            eval_retired::reovim_api_indirect_reovim_window_find_preview_buffer(
                number,
                ptr::from_mut(error).cast(),
            ),
        )
    }
}

fn win_float_create_preview(enter: bool, new_buffer: bool) -> *mut c_void {
    use crate::value::abi_types::Config;
    use reovim_base::typed_refs::{buf, win};
    let (wcol, wrow) =
        super::host::curwin_live().map_or((0, 0), |cw| (cw.read(win::WCOL), cw.read(win::WROW)));
    let cfg = Config {
        col: f64::from(wcol),
        row: f64::from(wrow),
        relative: super::RELATIVE_EDITOR,
        focusable: false,
        mouse: true,
        anchor: 0,
        noautocmd: true,
        hide: true,
        style: super::MINIMAL_STYLE,
        ..Config::default()
    };
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    crate::value::window::eval_retired::reovim_window_block(true);
    let Some(mut live_win) = win_new_float_live(None, false, &cfg, &mut error) else {
        return handle_error_and_cleanup(None, &mut error);
    };
    if new_buffer {
        let number = create_preview_buffer_live(&mut error);
        if number == 0 {
            return handle_error_and_cleanup(Some(live_win), &mut error);
        }
        let Some(mut live_buf) = find_preview_buffer_live(number, &mut error) else {
            return handle_error_and_cleanup(Some(live_win), &mut error);
        };
        live_buf.write(buf::LISTED, 0);
        super::host::preview_buffer_wipe(live_buf.as_ref());
        win_set_buf(
            Some(live_win.as_ref()),
            Some(live_buf.as_ref()),
            Some(&mut error),
        );
        if error.kind != super::ERROR_NONE {
            return handle_error_and_cleanup(Some(live_win), &mut error);
        }
    }
    crate::value::window::eval_retired::reovim_window_block(false);
    live_win.write(win::DIFF, 0);
    live_win.write(win::FLOAT_INFO, true);
    live_win.write(win::WRAP, 1);
    live_win.write(win::SCROLLOFF, 0);
    if enter {
        enter_window(Some(live_win.as_ref()), false);
    }
    live_win.as_ptr()
}
export!(
    entry_custom "win_float_create_preview",
    entry_win_float_create_preview,
    (enter: bool, new_buffer: bool) -> *mut c_void,
    { win_float_create_preview(enter, new_buffer) }
);
pub use entry_win_float_create_preview as reovim_win_float_create_preview;

export!(
    entry_custom "win_border_height",
    entry_win_border_height,
    (window: *mut c_void) -> i32,
    {
        // SAFETY: C caller guarantees `window` is a live `win_T*` for the duration of this call.
        unsafe { reovim_base::typed_refs::LiveWindow::from_raw(window) }
            .map_or(0, reovim_base::typed_refs::LiveWindow::border_height)
    }
);
export!(
    entry_custom "win_border_width",
    entry_win_border_width,
    (window: *mut c_void) -> i32,
    {
        // SAFETY: C caller guarantees `window` is a live `win_T*` for the duration of this call.
        unsafe { reovim_base::typed_refs::LiveWindow::from_raw(window) }
            .map_or(0, reovim_base::typed_refs::LiveWindow::border_width)
    }
);

export!(
    entry_custom "win_new_float",
    entry_win_new_float,
    (wp: *mut c_void, last: bool, fconfig: crate::value::abi_types::Config, err: *mut ApiError) -> *mut c_void,
    {
        // SAFETY: C caller passes valid `wp` (or null) and writable `ApiError*` on the main thread.
        let (live_wp, Some(err_ref)) = (unsafe {
            (
                reovim_base::typed_refs::LiveWindowMut::from_raw(wp),
                err.as_mut(),
            )
        }) else {
            return ptr::null_mut();
        };
        win_new_float_live(live_wp, last, &fconfig, err_ref)
            .map_or(ptr::null_mut(), |w| w.as_ptr())
    }
);
export!(
    entry_custom "win_config_float",
    entry_win_config_float,
    (wp: *mut c_void, fconfig: crate::value::abi_types::Config) -> (),
    {
        let mut fconfig = fconfig;
        // SAFETY: C caller passes a live writable `win_T*` and initialized `Config`.
        if let Some(mut w) = unsafe { reovim_base::typed_refs::LiveWindowMut::from_raw(wp) } {
            win_config_float_live(&mut w, &mut fconfig);
        }
    }
);
export!(
    entry_custom "win_float_valid",
    entry_win_float_valid,
    (win: *const c_void) -> bool,
    { WindowRef::from_raw(win.cast_mut()).is_some_and(win_float_valid_ref) }
);

#[cfg(test)]
mod float_tests {
    use super::{
        clamp_float_dimensions, compare_zindex_desc, compute_border_adjust, format_appended_option,
        should_replace_signcolumn, should_show_float_statusline,
    };

    #[test]
    fn format_appended_option_strips_leading_comma_when_empty() {
        assert_eq!(format_appended_option(b"", b",eob: "), b"eob: ");
        assert_eq!(
            format_appended_option(b"fold: ", b",eob: "),
            b"fold: ,eob: "
        );
        assert_eq!(
            format_appended_option(b"", b",EndOfBuffer:"),
            b"EndOfBuffer:"
        );
        assert_eq!(
            format_appended_option(b"Normal:FloatNormal", b",EndOfBuffer:"),
            b"Normal:FloatNormal,EndOfBuffer:"
        );
    }

    #[test]
    fn float_statusline_and_signcolumn_predicates() {
        assert!(!should_show_float_statusline(false, 2));
        assert!(!should_show_float_statusline(true, 0));
        assert!(should_show_float_statusline(true, 1));
        assert!(should_show_float_statusline(true, 2));
        assert!(!should_show_float_statusline(true, 3));

        assert!(!should_replace_signcolumn(b"auto"));
        assert!(!should_replace_signcolumn(b"auto:2"));
        assert!(should_replace_signcolumn(b"yes"));
        assert!(should_replace_signcolumn(b""));
        assert!(should_replace_signcolumn(b"auto:123"));
    }

    #[test]
    fn border_adjust_tracks_each_side_and_changes() {
        let mut chars = [[0u8; 32]; 8];
        chars[1][0] = b'-'; // top
        chars[5][0] = b'-'; // bottom
        let (adj, changed) = compute_border_adjust(true, &chars, [0, 0, 0, 0]);
        assert_eq!(adj, [1, 0, 1, 0]);
        assert!(changed);

        let (adj2, changed2) = compute_border_adjust(true, &chars, adj);
        assert_eq!(adj2, [1, 0, 1, 0]);
        assert!(!changed2);

        let (adj3, changed3) = compute_border_adjust(false, &chars, adj);
        assert_eq!(adj3, [0, 0, 0, 0]);
        assert!(changed3);
    }

    #[test]
    fn clamp_float_dimensions_respects_borders_and_cmdline_zindex() {
        // Below MESSAGES_ZINDEX: cmdheight is subtracted from rows.
        assert_eq!(
            clamp_float_dimensions(50, 100, 24, 80, [1, 1, 1, 1], 50, 2),
            (20, 78)
        );
        // At/above MESSAGES_ZINDEX: cmdheight is not subtracted.
        assert_eq!(
            clamp_float_dimensions(50, 100, 24, 80, [1, 1, 1, 1], super::MESSAGES_ZINDEX, 2),
            (22, 78)
        );
        // Smaller than screen: preserved.
        assert_eq!(
            clamp_float_dimensions(10, 30, 24, 80, [1, 1, 1, 1], 50, 1),
            (10, 30)
        );
    }

    #[test]
    fn compare_zindex_desc_orders_highest_first() {
        assert_eq!(compare_zindex_desc(50, 50), core::cmp::Ordering::Equal);
        assert_eq!(compare_zindex_desc(40, 50), core::cmp::Ordering::Greater);
        assert_eq!(compare_zindex_desc(60, 50), core::cmp::Ordering::Less);
    }
}
