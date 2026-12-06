// Float configuration shares borrowed window state with lifecycle controllers.
unsafe fn append_float_option(slot: *mut *mut u8, suffix: &[u8]) {
    unsafe {
        let old = *slot;
        let text = CStr::from_ptr(old.cast()).to_bytes();
        let tail = if text.is_empty() {
            &suffix[1..]
        } else {
            suffix
        };
        let new = crate::allocation::xmalloc(text.len() + tail.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text.as_ptr(), new, text.len());
        ptr::copy_nonoverlapping(tail.as_ptr(), new.add(text.len()), tail.len());
        *new.add(text.len() + tail.len()) = 0;
        super::host::free_string_option(old);
        *slot = new;
    }
}
unsafe fn replace_float_option(slot: *mut *mut u8, text: &[u8]) {
    unsafe {
        super::host::free_string_option(*slot);
        let new = crate::allocation::xmalloc(text.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text.as_ptr(), new, text.len());
        *new.add(text.len()) = 0;
        *slot = new;
    }
}
unsafe fn win_set_minimal_style(window: *mut c_void) {
    unsafe {
        for offset in [
            crate::value::window::WIN_NUMBER,
            crate::value::window::WIN_RELATIVENUMBER,
            crate::value::window::WIN_CURSORLINE,
            crate::value::window::WIN_CURSORCOLUMN,
            super::WIN_SPELL,
            crate::value::window::WIN_LIST,
        ] {
            *field::<i32>(window, offset) = 0;
        }
        if load::<u32>(window, super::WIN_FILL_EOB) != u32::from(b' ') {
            append_float_option(field(window, super::WIN_FILLCHARS), b",eob: ");
        }
        append_float_option(field(window, super::WIN_HIGHLIGHTS), b",EndOfBuffer:");
        super::host::parse_highlights(window);
        let sign = load::<*mut u8>(window, super::WIN_SIGNCOLUMN);
        if *sign != b'a' || CStr::from_ptr(sign.cast()).to_bytes().len() >= 8 {
            replace_float_option(field(window, super::WIN_SIGNCOLUMN), b"auto");
        }
        if *load::<*mut u8>(window, crate::value::window::WIN_FOLDCOLUMN) != b'0' {
            replace_float_option(field(window, crate::value::window::WIN_FOLDCOLUMN), b"0");
        }
        let color = load::<*mut u8>(window, super::WIN_COLORCOLUMN);
        if !color.is_null() && *color != 0 {
            replace_float_option(field(window, super::WIN_COLORCOLUMN), b"");
        }
        let statuscol = load::<*mut u8>(window, crate::value::window::WIN_STATUSCOLUMN);
        if !statuscol.is_null() && *statuscol != 0 {
            super::host::free_string_option(statuscol);
            *field::<*mut u8>(window, crate::value::window::WIN_STATUSCOLUMN) = super::host::empty_option();
        }
        let status = load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE);
        if load::<bool>(window, crate::value::window::WIN_FLOATING) && !status.is_null() && *status != 0 {
            super::host::free_string_option(status);
            *field::<*mut u8>(window, crate::value::window::WIN_STATUSLINE) = super::host::empty_option();
            if load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) > 0 {
                configure_float_copy(window, field(window, crate::value::window::WIN_CONFIG));
            }
        }
    }
}
export!(entry "win_set_minimal_style", entry_win_set_minimal_style, reovim_win_set_minimal_style, win_set_minimal_style, (window: *mut c_void) -> ());

pub unsafe fn configure_float_copy(window: *mut c_void, source: *mut c_void) {
    unsafe {
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        let config = storage.as_mut_ptr().cast::<c_void>();
        ptr::copy_nonoverlapping(source.cast::<u8>(), config.cast(), crate::value::window::CONFIG_SIZE);
        win_config_float(window, config);
    }
}
unsafe fn win_config_float(window: *mut c_void, config: *mut c_void) {
    unsafe {
        let status = load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE);
        let show_status = *status != 0 && (*super::host::last_status() == 1 || *super::host::last_status() == 2);
        if load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) != 0 && !show_status {
            win_remove_status_line(window, false);
        } else if load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) == 0 && show_status {
            *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) = 1;
        }
        *field::<i32>(window, crate::value::window::WIN_WIDTH) = load::<i32>(config, crate::value::window::CONFIG_WIDTH).max(1);
        *field::<i32>(window, crate::value::window::WIN_HEIGHT) = load::<i32>(config, crate::value::window::CONFIG_HEIGHT).max(1);
        let relative = load::<i32>(config, super::CONFIG_RELATIVE);
        if relative == super::RELATIVE_CURSOR {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*super::host::current_win());
            *field::<i32>(config, super::CONFIG_RELATIVE) = super::RELATIVE_WINDOW;
            *field::<f64>(config, crate::value::window::CONFIG_ROW) +=
                f64::from(load::<i32>(*super::host::current_win(), crate::value::window::WIN_WROW));
            *field::<f64>(config, crate::value::window::CONFIG_COL) +=
                f64::from(load::<i32>(*super::host::current_win(), crate::value::window::WIN_WCOL));
            *field::<i32>(config, super::CONFIG_WINDOW) = load(*super::host::current_win(), crate::value::window::WIN_HANDLE);
        } else if relative == super::RELATIVE_MOUSE {
            let (mut grid, mut row, mut col) = (
                reovim_base::editor_globals::mouse_grid(),
                reovim_base::editor_globals::mouse_row(),
                reovim_base::editor_globals::mouse_col(),
            );
            let mouse = crate::upcalls_l5_cursor::reovim_upcall_l5c_mouse_find_win_inner(&mut grid, &mut row, &mut col);
            if !mouse.is_null() {
                *field::<i32>(config, super::CONFIG_RELATIVE) = super::RELATIVE_WINDOW;
                *field::<f64>(config, crate::value::window::CONFIG_ROW) += f64::from(row);
                *field::<f64>(config, crate::value::window::CONFIG_COL) += f64::from(col);
                *field::<i32>(config, super::CONFIG_WINDOW) = load(mouse, crate::value::window::WIN_HANDLE);
            }
        }
        let destination = field::<c_void>(window, crate::value::window::WIN_CONFIG);
        let external_changed =
            load::<bool>(config, super::CONFIG_EXTERNAL) != load::<bool>(destination, super::CONFIG_EXTERNAL);
        let old_hl = core::slice::from_raw_parts(
            field::<u8>(destination, crate::value::window::CONFIG_BORDER_HL),
            super::CONFIG_BORDER_HL_SIZE,
        );
        let new_hl = core::slice::from_raw_parts(
            field::<u8>(config, crate::value::window::CONFIG_BORDER_HL),
            super::CONFIG_BORDER_HL_SIZE,
        );
        let mut border_changed = load::<bool>(config, crate::value::window::CONFIG_BORDER)
            != load::<bool>(destination, crate::value::window::CONFIG_BORDER)
            || old_hl != new_hl;
        merge_win_config(destination, config);
        let border =
            load::<bool>(window, crate::value::window::WIN_FLOATING) && load::<bool>(destination, crate::value::window::CONFIG_BORDER);
        let adjust = field::<i32>(window, crate::value::window::WIN_BORDER_ADJ);
        for i in 0..4 {
            let new = i32::from(
                border
                    && *field::<u8>(destination, crate::value::window::CONFIG_BORDER_CHARS)
                        .add((2 * i + 1) * crate::value::window::CONFIG_BORDER_CHAR_SIZE)
                        != 0,
            );
            if new != *adjust.add(i) {
                border_changed = true;
                *adjust.add(i) = new;
            }
        }
        if !super::host::multigrid() {
            let above = if load::<i32>(destination, super::CONFIG_ZINDEX) < super::MESSAGES_ZINDEX {
                *super::host::command_height() as i32
            } else {
                0
            };
            *field::<i32>(window, crate::value::window::WIN_HEIGHT) =
                load::<i32>(window, crate::value::window::WIN_HEIGHT).min(*super::host::rows() - *adjust - *adjust.add(2) - above);
            *field::<i32>(window, crate::value::window::WIN_WIDTH) =
                load::<i32>(window, crate::value::window::WIN_WIDTH).min(*super::host::columns() - *adjust.add(1) - *adjust.add(3));
        }
        crate::value::window::frame::reovim_win_set_inner_size(window, true);
        super::host::must_redraw(super::UPDATE_VALID);
        *field::<bool>(window, crate::value::window::WIN_REDR_STATUS) = load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) != 0;
        *field::<bool>(window, super::WIN_POS_CHANGED) = true;
        if external_changed || border_changed {
            *field::<i32>(window, super::WIN_HIGHLIGHT_UPDATE) = 1;
            crate::value::window::eval_retired::reovim_window_redraw_level(window, crate::value::window::UPDATE_INVALID);
        }
        let mut row = load::<f64>(destination, crate::value::window::CONFIG_ROW) as i32;
        let mut col = load::<f64>(destination, crate::value::window::CONFIG_COL) as i32;
        if load::<i32>(destination, super::CONFIG_RELATIVE) == super::RELATIVE_WINDOW {
            let parent = eval_retired::reovim_api_indirect_reovim_window_find_api_window(load(destination, super::CONFIG_WINDOW));
            if !parent.is_null() {
                row += load::<i32>(parent, crate::value::window::WIN_ROW);
                col += load::<i32>(parent, crate::value::window::WIN_COL);
                super::host::adjust_grid(field(parent, crate::value::window::WIN_GRIDVIEW), &mut row, &mut col);
                let pos = load::<[i32; 2]>(destination, super::CONFIG_BUFPOS);
                if pos[0] >= 0 {
                    let mut position = crate::value::mbyte::Position {
                        line: (pos[0] + 1)
                            .min(load::<i32>(load(parent, crate::value::window::WIN_BUFFER), crate::value::window::BUF_LINES)),
                        col: pos[1],
                        extra: 0,
                    };
                    let (mut text_row, mut text_col) = (0, 0);
                    text_screenpos(parent, &mut position, &mut text_row, &mut text_col);
                    row += text_row - 1;
                    col += text_col - 1;
                }
            }
        }
        *field::<i32>(window, crate::value::window::WIN_ROW) = row;
        *field::<i32>(window, crate::value::window::WIN_COL) = col;
        if load::<bool>(config, crate::value::window::CONFIG_BORDER) {
            *field::<bool>(window, super::WIN_BORDER_REDRAW) = true;
            crate::value::window::eval_retired::reovim_window_redraw_level(window, super::UPDATE_VALID);
        }
    }
}
export!(internal reovim_win_config_float, win_config_float, (window: *mut c_void, config: *mut c_void) -> ());
unsafe extern "C" fn float_zindex_cmp(a: *const c_void, b: *const c_void) -> i32 {
    unsafe {
        let za = load::<i32>(
            field::<c_void>(*a.cast::<*mut c_void>(), crate::value::window::WIN_CONFIG),
            super::CONFIG_ZINDEX,
        );
        let zb = load::<i32>(
            field::<c_void>(*b.cast::<*mut c_void>(), crate::value::window::WIN_CONFIG),
            super::CONFIG_ZINDEX,
        );
        if za == zb {
            0
        } else if za < zb {
            1
        } else {
            -1
        }
    }
}
unsafe fn win_float_remove(bang: bool, mut count: i32) {
    unsafe {
        let mut windows = Vec::<*mut c_void>::new();
        let mut window = *super::host::last_win();
        while !window.is_null() && load::<bool>(window, crate::value::window::WIN_FLOATING) {
            windows.push(window);
            window = load(window, crate::value::window::WIN_PREV);
        }
        // Keep libc qsort's tie order: WinClosed hooks can observe removal order.
        if !windows.is_empty() {
            super::host::sort_floats(windows.as_mut_ptr(), windows.len());
        }
        for window in windows {
            if tabpage_win_valid(*super::host::current_tab(), window)
                && win_close(window, false, false) == 0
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
export!(entry "win_float_remove", entry_win_float_remove, win_float_remove, (bang: bool, count: i32) -> ());
unsafe fn win_check_anchored_floats(anchor: *mut c_void) {
    unsafe {
        let handle = load::<i32>(anchor, crate::value::window::WIN_HANDLE);
        let mut window = *super::host::last_win();
        while !window.is_null() && load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let config = field::<c_void>(window, crate::value::window::WIN_CONFIG);
            if load::<i32>(config, super::CONFIG_RELATIVE) == super::RELATIVE_WINDOW
                && load::<i32>(config, super::CONFIG_WINDOW) == handle
            {
                *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            }
            window = load(window, crate::value::window::WIN_PREV);
        }
    }
}
export!(entry "win_check_anchored_floats", entry_win_check_anchored_floats, reovim_win_check_anchored_floats, win_check_anchored_floats, (anchor: *mut c_void) -> ());
unsafe fn win_float_update_statusline() {
    unsafe {
        let mut window = *super::host::last_win();
        while !window.is_null() && load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let show = *load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE) != 0
                && (*super::host::last_status() == 1 || *super::host::last_status() == 2);
            if show != (load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) > 0) {
                configure_float_copy(window, field(window, crate::value::window::WIN_CONFIG));
            }
            window = load(window, crate::value::window::WIN_PREV);
        }
    }
}
export!(entry "win_float_update_statusline", entry_win_float_update_statusline, reovim_win_float_update_statusline, win_float_update_statusline, () -> ());
unsafe fn win_float_anchor_laststatus() {
    unsafe {
        let mut window = first(*super::host::current_tab());
        while !window.is_null() {
            if load::<i32>(field::<c_void>(window, crate::value::window::WIN_CONFIG), super::CONFIG_RELATIVE)
                == super::RELATIVE_LASTSTATUS
            {
                *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
export!(entry "win_float_anchor_laststatus", entry_win_float_anchor_laststatus, win_float_anchor_laststatus, () -> ());
unsafe fn win_reconfig_floats() {
    unsafe {
        let mut window = *super::host::last_win();
        while !window.is_null() && load::<bool>(window, crate::value::window::WIN_FLOATING) {
            configure_float_copy(window, field(window, crate::value::window::WIN_CONFIG));
            window = load(window, crate::value::window::WIN_PREV);
        }
    }
}
export!(entry "win_reconfig_floats", entry_win_reconfig_floats, win_reconfig_floats, () -> ());
unsafe fn win_float_valid(window: *mut c_void) -> bool {
    unsafe { tabpage_win_valid(*super::host::current_tab(), window) && load::<bool>(window, crate::value::window::WIN_FLOATING) }
}
unsafe fn win_float_find_preview() -> *mut c_void {
    unsafe {
        let mut window = *super::host::last_win();
        while !window.is_null() && load::<bool>(window, crate::value::window::WIN_FLOATING) {
            if load::<bool>(window, crate::value::window::WIN_FLOAT_INFO) {
                return window;
            }
            window = load(window, crate::value::window::WIN_PREV);
        }
        ptr::null_mut()
    }
}
export!(entry "win_float_find_preview", entry_win_float_find_preview, reovim_win_float_find_preview, win_float_find_preview, () -> *mut c_void);
unsafe fn win_float_find_altwin(window: *mut c_void,
    tab: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (alternate, fallback) = if tab.is_null() {
            (*super::host::prev_win(), *super::host::first_win())
        } else {
            debug_assert_ne!(tab, *super::host::current_tab());
            let first = load(tab, crate::value::window::TAB_FIRST);
            let previous = load(tab, crate::value::window::TAB_PREV);
            (
                if tabpage_win_valid(tab, previous) {
                    previous
                } else {
                    first
                },
                first,
            )
        };
        if tabpage_win_valid(if tab.is_null() { *super::host::current_tab() } else { tab },
            alternate,
        ) && alternate != window
            && load::<bool>(alternate, crate::value::window::WIN_FOCUSABLE)
            && !load::<bool>(alternate, crate::value::window::WIN_HIDE)
        {
            alternate
        } else {
            fallback
        }
    }
}
export!(internal reovim_win_float_find_altwin, win_float_find_altwin, (window: *mut c_void, tab: *mut c_void) -> *mut c_void);
unsafe fn handle_error_and_cleanup(window: *mut c_void,
    error: *mut ApiError,
) -> *mut c_void {
    unsafe {
        if (*error).kind != super::ERROR_NONE {
            super::host::show_api_error(error.cast());
        }
        if !window.is_null() {
            win_remove(window, ptr::null_mut());
            win_free(window, ptr::null_mut());
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        ptr::null_mut()
    }
}
unsafe fn win_float_create_preview(enter: bool, new_buffer: bool) -> *mut c_void {
    unsafe {
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        let config = storage.as_mut_ptr().cast::<c_void>();
        crate::value::window::eval_retired::reovim_window_init_config(config);
        *field::<f64>(config, crate::value::window::CONFIG_COL) = f64::from(load::<i32>(*super::host::current_win(), crate::value::window::WIN_WCOL));
        *field::<f64>(config, crate::value::window::CONFIG_ROW) = f64::from(load::<i32>(*super::host::current_win(), crate::value::window::WIN_WROW));
        *field::<i32>(config, super::CONFIG_RELATIVE) = super::RELATIVE_EDITOR;
        *field::<bool>(config, super::CONFIG_FOCUSABLE) = false;
        *field::<bool>(config, crate::value::window::CONFIG_MOUSE) = true;
        *field::<i32>(config, crate::value::window::CONFIG_ANCHOR) = 0;
        *field::<bool>(config, super::CONFIG_NOAUTOCMD) = true;
        *field::<bool>(config, crate::value::window::CONFIG_HIDE) = true;
        *field::<i32>(config, super::CONFIG_STYLE) = super::MINIMAL_STYLE;
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        crate::value::window::eval_retired::reovim_window_block(true);
        let window = win_new_float(ptr::null_mut(), false, config, &mut error);
        if window.is_null() {
            return handle_error_and_cleanup(window, &mut error);
        }
        if new_buffer {
            let number = eval_retired::reovim_api_indirect_reovim_window_create_preview_buffer((&mut error as *mut ApiError).cast());
            if number == 0 {
                return handle_error_and_cleanup(window, &mut error);
            }
            let buffer = eval_retired::reovim_api_indirect_reovim_window_find_preview_buffer(number, (&mut error as *mut ApiError).cast());
            if buffer.is_null() {
                return handle_error_and_cleanup(window, &mut error);
            }
            *field::<i32>(buffer, crate::value::window::BUF_LISTED) = 0;
            super::host::preview_buffer_wipe(buffer);
            win_set_buf(window, buffer, &mut error);
            if error.kind != super::ERROR_NONE {
                return handle_error_and_cleanup(window, &mut error);
            }
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        *field::<i32>(window, crate::value::window::WIN_DIFF) = 0;
        *field::<bool>(window, crate::value::window::WIN_FLOAT_INFO) = true;
        *field::<i32>(window, crate::value::window::WIN_WRAP) = 1;
        *field::<i64>(window, crate::value::window::WIN_SCROLLOFF) = 0;
        if enter {
            enter_window(window, false);
        }
        window
    }
}
export!(entry "win_float_create_preview", entry_win_float_create_preview, reovim_win_float_create_preview, win_float_create_preview, (enter: bool, new_buffer: bool) -> *mut c_void);

unsafe fn win_border_height(window: *mut c_void) -> i32 {
    unsafe { let border = field::<i32>(window, crate::value::window::WIN_BORDER_ADJ); *border + *border.add(2) }
}
unsafe fn win_border_width(window: *mut c_void) -> i32 {
    unsafe { let border = field::<i32>(window, crate::value::window::WIN_BORDER_ADJ); *border.add(1) + *border.add(3) }
}
export!(entry "win_border_height", entry_win_border_height, win_border_height, (window: *mut c_void) -> i32);
export!(entry "win_border_width", entry_win_border_width, win_border_width, (window: *mut c_void) -> i32);

use float_zindex_cmp as float_zindex_cmp_native;

/// # Safety
/// Sorts `items[..count]` using libc `qsort` to preserve tie-breaking order.
pub unsafe extern "C" fn reovim_window_sort_floats(items: *mut *mut c_void, count: usize) {
    unsafe {
        qsort(
            items.cast(),
            count,
            core::mem::size_of::<*mut c_void>(),
            float_zindex_cmp_native,
        );
    }
}

export!(
    entry_custom "win_new_float",
    entry_win_new_float,
    (wp: *mut c_void, last: bool, fconfig: crate::value::abi_types::Config, err: *mut ApiError) -> *mut c_void,
    {
        let mut fconfig = fconfig;
        win_new_float(wp, last, (&raw mut fconfig).cast(), err)
    }
);
export!(
    entry_custom "win_config_float",
    entry_win_config_float,
    (wp: *mut c_void, fconfig: crate::value::abi_types::Config) -> (),
    {
        let mut fconfig = fconfig;
        win_config_float(wp, (&raw mut fconfig).cast())
    }
);
export!(
    entry_custom "win_float_valid",
    entry_win_float_valid,
    (win: *const c_void) -> bool,
    { win_float_valid(win.cast_mut()) }
);
export!(
    entry_custom "win_float_find_altwin",
    entry_win_float_find_altwin,
    (win: *const c_void, tp: *const c_void) -> *mut c_void,
    { win_float_find_altwin(win.cast_mut(), tp.cast_mut()) }
);
