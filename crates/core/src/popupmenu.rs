//! Popup state is Native-owned; placement and lifecycle run in Rust.
use crate::{compositor::Grid, input::complete::PopupItem};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct State {
    pub array: *mut PopupItem,
    pub size: i32,
    pub selected: i32,
    pub first: i32,
    pub height: i32,
    pub width: i32,
    pub base_width: i32,
    pub kind_width: i32,
    pub extra_width: i32,
    pub scrollbar: i32,
    pub rightleft: bool,
    pub anchor_grid: i32,
    pub row: i32,
    pub col: i32,
    pub window_row_offset: i32,
    pub window_col_offset: i32,
    pub left_col: i32,
    pub right_col: i32,
    pub above: bool,
    pub visible: bool,
    pub drawn: bool,
    pub external: bool,
    pub invalid: bool,
}
#[repr(C)]
pub struct Want {
    pub active: bool,
    pub item: i32,
    pub insert: bool,
    pub finish: bool,
}
#[repr(C)]
pub struct Host {
    pub mouse: *const crate::cursor::mouse::Host,
    pub state: *mut State,
    pub menu_execution: *const c_void,
    pub completion: *const crate::input::complete::CompleteHost,
    pub command: *const crate::completion::boundary::BoundaryHost,
    pub fuzzy: *const crate::fuzzy::FuzzyHost,
    pub text_highlights: [i32; 4],
    pub decompose: crate::text_unicode::Decompose,
    pub want: *mut Want,
    pub grid: *mut Grid,
    pub grids: *const crate::grid::controller::Host,
    pub ui: *const crate::ui::UiHost,
    pub compositor: *const crate::compositor::CompositorHost,
    pub rows: *const i32,
    pub mouse_grid: *const i32,
    pub mouse_row: *const i32,
    pub mouse_col: *const i32,
    pub maximum_height: *const i64,
    pub minimum_width: *const i64,
    pub maximum_width: *const i64,
    pub mode: *const i32,
    pub command_row: *const i32,
    pub columns: *const i32,
    pub window_cline: [usize; 2],

    pub border_names: *const *const u8,
    pub alignment: *const u32,
    pub redraw: *mut bool,
    pub close_grid: unsafe extern "C" fn(i64),
    pub destroy_grid: unsafe extern "C" fn(i64),

    pub screen: *const crate::screen::ScreenHost,
    pub command_window: *const *mut c_void,

    pub popup_zindex: [i32; 2],
    pub preview_buffer: [usize; 2],
    pub textlock: *mut i32,
    pub preview_width_offsets: [usize; 3],
    pub no_undo_sync: *mut i32,
    pub visual_select: *const bool,
    pub finish_operator: *const bool,
    pub mouse_events: *const i32,
    pub keys: [i32; 11],
    pub storage_buffer: *const crate::storage::buffer::Host,
    pub file_edit: *const crate::command::file_edit::FileEditHost,
    pub preview_flags: [u32; 2],
    pub tag_preview: *mut i32,
    pub preview_height: *const i64,
    pub printing: *const crate::command::printing::PrintingHost,
    pub scratch_options: [i32; 5],
    pub render_highlights: [i32; 9],
    pub truncation: [usize; 2],
    pub popup_blend: *const i64,
    pub text_alloc: crate::text::Alloc,
}
const EXARG_SIZE: usize = 192;
const FUZZY_FLAG: u32 = 128;
const CASE_FOLD: i32 = 1 << 10;
const COMMAND_MODE: i32 = 8;
const WINDOW_FIXED_BUFFER: usize = 984;
const REDRAW_NOT_VALID: i32 = 40;
const LOCAL_OPTION: i32 = 2;
const REDRAW_SOME_VALID: i32 = 35;
const BORDER_SHADOW: usize = 65;
const BORDER_ATTRIBUTES: usize = 356;
unsafe fn load<T: Copy>(w: *mut c_void, offset: usize) -> T {
    unsafe { w.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn string_width_with_options(
    text: *const u8,
    h: &Host,
    widths: &crate::unicode::WidthOptions,
) -> i32 {
    unsafe {
        let grid = &*h.grids;
        let options = &*grid.options;
        crate::text::reovim_text_screen_size(
            text,
            i32::MAX,
            widths,
            options.unicode_property,
            (*grid.regex).grapheme_break,
            *grid.arabic != 0 && *grid.bidi == 0,
        )
    }
}
unsafe fn string_width(text: *const u8, h: &Host) -> i32 {
    unsafe {
        let widths = ((*(*h.grids).options).unicode_width_options)();
        string_width_with_options(text, h, &widths)
    }
}
unsafe fn compute_size(h: &Host) {
    unsafe {
        let state = h.state;
        (*state).base_width = 0;
        (*state).kind_width = 0;
        (*state).extra_width = 0;
        if (*state).size <= 0 {
            return;
        }
        // Width/property/grapheme callbacks only inspect tables; no editor callbacks
        // run in this scan, so options and item storage remain stable until it ends.
        let widths = ((*(*h.grids).options).unicode_width_options)();
        let items = core::slice::from_raw_parts((*state).array, (*state).size as usize);
        let (mut base, mut kind, mut extra) = (0, 0, 0);
        for item in items {
            if !item.text.is_null() {
                base = base.max(string_width_with_options(item.text, h, &widths));
            }
            if !item.kind.is_null() {
                kind = kind.max(string_width_with_options(item.kind, h, &widths) + 1);
            }
            if !item.extra.is_null() {
                extra = extra.max(string_width_with_options(item.extra, h, &widths) + 1);
            }
        }
        (*state).base_width = base;
        (*state).kind_width = kind;
        (*state).extra_width = extra;
    }
}

unsafe fn vertical(
    h: &Host,
    size: i32,
    target: *mut c_void,
    cursor: i32,
    above: i32,
    below: i32,
    border: i32,
) {
    unsafe {
        let s = h.state;
        (*s).height = size.min(10);
        if *h.maximum_height > 0 && (*s).height as i64 > *h.maximum_height {
            (*s).height = *h.maximum_height as i32;
        }
        if cursor + 2 + border >= below - (*s).height && cursor - above > (below - above) / 2 {
            (*s).above = true;
            let context = if *h.mode & COMMAND_MODE != 0 && target.is_null() {
                0
            } else {
                2.min(
                    load::<i32>(target, crate::value::window::WIN_WROW)
                        - load::<i32>(target, h.window_cline[0]),
                )
            };
            if cursor >= size + context {
                (*s).row = cursor - size - context;
                (*s).height = size;
            } else {
                (*s).row = 0;
                (*s).height = cursor - context;
            }
            if *h.maximum_height > 0 && (*s).height as i64 > *h.maximum_height {
                (*s).row += (*s).height - *h.maximum_height as i32;
                (*s).height = *h.maximum_height as i32;
            }
            if border > 0 && border + (*s).row + (*s).height >= cursor {
                if (*s).row < 2 {
                    (*s).height -= border;
                } else {
                    (*s).row -= border;
                }
            }
        } else {
            (*s).above = false;
            let context = if *h.mode & COMMAND_MODE != 0 && target.is_null() {
                0
            } else {
                // The callback may change editor state; borrow only after it returns.
                h.validate_height(target);
                3.min(
                    load::<i32>(target, h.window_cline[0]) + load::<i32>(target, h.window_cline[1])
                        - load::<i32>(target, crate::value::window::WIN_WROW),
                )
            };
            (*s).row = cursor + context;
            (*s).height = (below - (*s).row).min(size);
            if *h.maximum_height > 0 && (*s).height as i64 > *h.maximum_height {
                (*s).height = *h.maximum_height as i32;
            }
            if (*s).row + (*s).height + border >= *h.command_row {
                (*s).height -= border;
            }
        }
        if above > 0 && (*s).row < above && (*s).height > above {
            (*s).row = above;
            (*s).height = cursor - above;
        }
    }
}
unsafe fn aligned_width(h: &Host, mut width: i32, available: i32) -> bool {
    unsafe {
        let mut padding = true;
        if (width as i64) < *h.minimum_width {
            width = *h.minimum_width as i32;
            padding = false;
        }
        if *h.maximum_width > 0 && width as i64 > *h.maximum_width {
            width = *h.maximum_width as i32;
            padding = false;
        }
        (*h.state).width = width + i32::from(padding && width as i64 >= *h.minimum_width);
        available >= (*h.state).width
    }
}
unsafe fn horizontal(h: &Host, target: *mut c_void, cursor: i32, border: i32) {
    unsafe {
        let s = h.state;
        let max = (*h.columns).max(if target.is_null() {
            0
        } else {
            load::<i32>(target, crate::value::window::WIN_COL)
                + load::<i32>(target, crate::value::window::WIN_VIEW_WIDTH)
        });
        let desired = (*s).base_width + (*s).kind_width + (*s).extra_width;
        let mut available = if (*s).rightleft {
            cursor - (*s).scrollbar + 1 - border
        } else {
            max - cursor - (*s).scrollbar - border
        };
        (*s).col = cursor;
        if aligned_width(h, desired, available) {
            return;
        }
        if available as i64 > *h.minimum_width {
            (*s).width = available;
            return;
        }
        if (*s).rightleft {
            available = max - (*s).scrollbar - border;
        } else {
            available += cursor;
        }
        if available as i64 > *h.minimum_width {
            (*s).width = *h.minimum_width as i32 + 1;
            (*s).col = if (*s).rightleft {
                (*s).width + (*s).scrollbar + border
            } else {
                max - (*s).width - (*s).scrollbar - border
            };
            return;
        }
        (*s).col = if (*s).rightleft { max - 1 } else { 0 };
        (*s).width = max - (*s).scrollbar - border;
    }
}
unsafe fn equal(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        while *a == *b {
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
        false
    }
}
unsafe fn border_width(h: &Host) -> i32 {
    unsafe {
        let value = *(*(*h.grids).options).popup_border;
        if *value == 0 || equal(value, *h.border_names.add(7)) {
            0
        } else if equal(value, *h.border_names.add(3)) {
            1
        } else {
            2
        }
    }
}
unsafe fn window_attribute(h: &Host, kind: i32) -> i32 {
    unsafe {
        let core = &*(*h.grids).highlight;
        let window = *(*(*h.grids).windows).current_win;
        let local = load::<*mut i32>(window, core.window_offsets[2]);
        let attrs = if !local.is_null() && *core.ns_fast < 0 {
            local
        } else {
            *core.active_attributes
        };
        *attrs.offset(kind as isize)
    }
}
unsafe fn combine(h: &Host, low: i32, high: i32) -> i32 {
    unsafe { crate::highlight::core::hl_combine_attr(low, high, &*(*h.grids).highlight) }
}
unsafe fn text_attrs(h: &Host, text: *mut u8, kind: i32, user: i32) -> *mut i32 {
    unsafe {
        let [selected, normal, selected_match, normal_match] = h.text_highlights;
        if *text == 0
            || (kind != selected && kind != normal)
            || (window_attribute(h, selected_match) == window_attribute(h, selected)
                && window_attribute(h, normal_match) == window_attribute(h, normal))
        {
            return ptr::null_mut();
        }
        let command = *h.mode & COMMAND_MODE != 0;
        let leader = if command {
            crate::completion::boundary::reovim_cmdline_compl_pattern(h.command)
        } else {
            crate::input::complete::tail::reovim_ins_compl_leader(h.completion)
        };
        if leader.is_null() || *leader == 0 {
            return ptr::null_mut();
        }
        let attrs = crate::allocation::reovim_xmalloc(
            core::mem::size_of::<i32>() * string_width(text, h) as usize,
            (*h.grids).allocation,
        )
        .cast::<i32>();
        let in_fuzzy = if *h.mode & COMMAND_MODE != 0 {
            crate::completion::boundary::reovim_cmdline_compl_is_fuzzy(h.command)
        } else {
            crate::input::complete::tail::reovim_get_cot_flags(h.completion) & FUZZY_FLAG != 0
        };
        let leader_length = crate::garray::string_len(leader);
        let mut matches = ptr::null_mut();
        let mut matched_length = -1;
        if in_fuzzy {
            matches = crate::fuzzy::reovim_fuzzy_match_str_with_pos(text, leader, h.fuzzy);
            if matches.is_null() {
                crate::allocation::reovim_xfree(attrs.cast(), (*h.grids).allocation);
                return ptr::null_mut();
            }
        }
        let mut position = text.cast_const();
        let mut cell_index = 0;
        let mut character_position = 0u32;
        let is_selected = kind == selected;
        while *position != 0 {
            let mut attr = window_attribute(h, kind);
            if !matches.is_null() {
                for i in 0..(*matches).len {
                    if character_position == *(*matches).data.cast::<u32>().add(i as usize) {
                        attr = window_attribute(
                            h,
                            if is_selected {
                                selected_match
                            } else {
                                normal_match
                            },
                        );
                        attr = combine(h, window_attribute(h, normal_match), attr);
                        attr = combine(h, window_attribute(h, kind), attr);
                        break;
                    }
                }
            } else {
                if matched_length < 0
                    && crate::text_unicode::reovim_text_utf_compare(
                        position,
                        leader,
                        leader_length,
                        leader_length,
                        CASE_FOLD,
                        h.decompose,
                    ) == 0
                {
                    matched_length = leader_length as i32;
                }
                if matched_length > 0 {
                    attr = window_attribute(
                        h,
                        if is_selected {
                            selected_match
                        } else {
                            normal_match
                        },
                    );
                    attr = combine(h, window_attribute(h, normal_match), attr);
                    attr = combine(h, window_attribute(h, kind), attr);
                    matched_length -= 1;
                }
            }
            attr = combine(h, window_attribute(h, normal), attr);
            if user > 0 {
                attr = combine(h, attr, user);
            }
            let grid = &*h.grids;
            let options = &*grid.options;
            let widths = (options.unicode_width_options)();
            let cells = crate::unicode::reovim_unicode_ptr2cells(
                position,
                &widths,
                options.unicode_property,
            );
            for i in 0..cells {
                *attrs.add((cell_index + i) as usize) = attr;
            }
            cell_index += cells;
            position = position.add(crate::grapheme::reovim_cluster_len(
                position,
                0,
                false,
                (*grid.regex).grapheme_break,
                *grid.arabic != 0 && *grid.bidi == 0,
            ) as usize);
            character_position = character_position.wrapping_add(1);
        }
        if !matches.is_null() {
            crate::garray::reovim_ga_clear((*h.fuzzy).arrays(), matches);
            crate::allocation::reovim_xfree(matches.cast(), (*h.grids).allocation);
        }
        attrs
    }
}
unsafe fn grid_puts_with_attrs(
    h: &Host,
    mut col: i32,
    cells: i32,
    text: *const u8,
    limit: i32,
    attrs: *const i32,
) {
    unsafe {
        let start = col;
        let mut position = text;
        while *position != 0 && (limit < 0 || position < text.add(limit as usize)) {
            let grid = &*h.grids;
            let length = crate::grapheme::reovim_cluster_len(
                position,
                0,
                false,
                (*grid.regex).grapheme_break,
                *grid.arabic != 0 && *grid.bidi == 0,
            );
            let index = if (*h.state).rightleft {
                start + cells - col - 1
            } else {
                col - start
            };
            crate::grid::controller::abi::reovim_grid_grid_line_puts(
                col,
                position,
                length,
                *attrs.offset(index as isize),
                h.grids,
            );
            let options = &*grid.options;
            let widths = (options.unicode_width_options)();
            col += crate::unicode::reovim_unicode_ptr2cells(
                position,
                &widths,
                options.unicode_property,
            );
            position = position.add(length as usize);
        }
    }
}
unsafe fn align_order(h: &Host, order: *mut i32) {
    unsafe {
        let flags = *h.alignment;
        *order = if flags == 0 { 0 } else { (flags / 100) as i32 };
        *order.add(1) = if flags == 0 {
            1
        } else {
            ((flags / 10) % 10) as i32
        };
        *order.add(2) = if flags == 0 { 2 } else { (flags % 10) as i32 };
    }
}
unsafe fn get_item(h: &Host, index: i32, kind: i32) -> *mut u8 {
    unsafe {
        if !(0..=2).contains(&kind) {
            return ptr::null_mut();
        }
        let item = &*(*h.state).array.add(index as usize);
        match kind {
            0 => item.text,
            1 => item.kind,
            _ => item.extra,
        }
    }
}
unsafe fn user_attribute(h: &Host, index: i32, kind: i32, attr: i32) -> i32 {
    unsafe {
        let item = &*(*h.state).array.add(index as usize);
        let attrs = [item.abbreviation_highlight, item.kind_highlight];
        let user = attrs[kind as usize];
        if user > 0 {
            crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                attr,
                user,
                (*h.grids).highlight,
            )
        } else {
            attr
        }
    }
}
unsafe fn check_clear(h: &Host) {
    unsafe {
        let s = h.state;
        if !(*s).visible && (*s).drawn {
            if (*s).external {
                crate::ui::retired::ui_call_popupmenu_hide();
            } else {
                crate::compositor::reovim_ui_comp_remove_grid(h.grid, h.compositor);
                if *(*h.ui).extensions.add(6) {
                    crate::ui::retired::ui_call_win_close((*h.grid).handle as i64);
                    crate::ui::retired::ui_call_grid_destroy((*h.grid).handle as i64);
                }
                crate::grid::controller::abi::reovim_grid_grid_free(h.grid, h.grids);
            }
            (*s).drawn = false;
            (*s).external = false;
            let windows = (*h.grids).windows;
            let preview = crate::value::window::reovim_win_float_find_preview(windows);
            if !preview.is_null() {
                crate::value::window::reovim_win_close(preview, false, false, windows);
            }
        }
    }
}
unsafe fn undisplay(h: &Host, immediate: bool) {
    unsafe {
        (*h.state).visible = false;
        (*h.state).array = ptr::null_mut();
        *h.redraw = false;
        if immediate {
            check_clear(h);
        }
    }
}
unsafe fn ext_select(h: &Host, item: i32, insert: bool, finish: bool) {
    unsafe {
        if !(*h.state).visible || item < -1 || item >= (*h.state).size {
            return;
        }
        (*h.want).active = true;
        (*h.want).item = item;
        (*h.want).insert = insert;
        (*h.want).finish = finish;
    }
}
unsafe fn height(h: &Host) -> i32 {
    unsafe {
        if (*h.state).external {
            let height = crate::ui::reovim_ui_pum_get_height(h.ui);
            if height != 0 {
                return height;
            }
        }
        (*h.state).height
    }
}
unsafe fn position_at_mouse(h: &Host, minimum_width: i32) {
    unsafe {
        let s = h.state;
        let (mut max_row, mut max_col) = (*h.rows, *h.columns);
        let (mut grid, mut row, mut col) = (*h.mouse_grid, *h.mouse_row, *h.mouse_col);
        (*s).window_row_offset = 0;
        (*s).window_col_offset = 0;
        if *(*h.ui).extensions.add(6) && grid == 0 {
            crate::cursor::mouse::reovim_mouse_find_win_outer(
                &mut grid, &mut row, &mut col, h.mouse,
            );
        }
        if grid > 1 {
            let window = crate::grid::controller::get_win_by_grid_handle(grid, &*h.grids);
            if !window.is_null() {
                let wr = load::<i32>(window, crate::value::window::WIN_ROW);
                let wc = load::<i32>(window, crate::value::window::WIN_COL);
                row += wr;
                col += wc;
                (*s).window_row_offset = wr;
                (*s).window_col_offset = wc;
                let height = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT);
                let width = load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH);
                if height > 0 || width > 0 {
                    max_row = (*h.rows - wr).max(wr + height);
                    max_col = (*h.columns - wc).max(wc + width);
                }
            }
        }
        if (*h.grid).handle != 0 && grid == (*h.grid).handle {
            row += (*s).row;
            col += (*s).left_col;
        } else {
            (*s).anchor_grid = grid;
        }
        let border = border_width(h);
        if max_row - row > (*s).size + border || max_row - row > row {
            (*s).above = false;
            (*s).row = row + 1;
            if (*s).height + border > max_row - (*s).row {
                (*s).height = max_row - (*s).row - border;
            }
        } else {
            (*s).above = true;
            (*s).row = row - (*s).size - border;
            if (*s).row < 0 {
                (*s).height += (*s).row;
                (*s).row = 0;
            }
        }
        let wanted = ((*s).base_width + border).min(minimum_width + border);
        if (*s).rightleft {
            (*s).col = if col + 1 >= (*s).base_width + border || col + 1 > minimum_width + border {
                col
            } else {
                wanted - 1
            };
            (*s).width = (*s).col + 1 - border;
        } else {
            (*s).col = if max_col - col >= (*s).base_width + border
                || max_col - col > minimum_width + border
            {
                col
            } else {
                max_col - wanted
            };
            (*s).width = max_col - (*s).col - border;
        }
        (*s).width = (*s).width.min((*s).base_width + 1);
    }
}
unsafe fn select_mouse(h: &Host) {
    unsafe {
        let s = h.state;
        let (mut grid, mut row, mut col) = (*h.mouse_grid, *h.mouse_row, *h.mouse_col);
        if grid == 0 {
            crate::cursor::mouse::reovim_mouse_find_win_outer(
                &mut grid, &mut row, &mut col, h.mouse,
            );
        }
        if grid == (*h.grid).handle {
            let item = row - i32::from(border_width(h) == 2);
            (*s).selected = if item >= 0 && item < (*s).height {
                item
            } else {
                -1
            };
            return;
        }
        if grid != (*s).anchor_grid
            || col < (*s).left_col - (*s).window_col_offset
            || col >= (*s).right_col - (*s).window_col_offset
        {
            (*s).selected = -1;
            return;
        }
        let index = row - ((*s).row - (*s).window_row_offset);
        if index < 0 || index >= (*s).height {
            (*s).selected = -1;
        } else if *(*(*s).array.add(index as usize)).text != 0 {
            (*s).selected = index;
        }
    }
}
unsafe fn ui_flush(h: &Host) {
    unsafe {
        let s = h.state;
        let grid = h.grid;
        if *(*h.ui).extensions.add(6)
            && (*s).drawn
            && !(*s).external
            && (*grid).handle != 0
            && (*grid).pending_comp_index_update
        {
            let anchor = if (*s).above { c"SW" } else { c"NW" };
            let offset = if (*s).above { -(*s).height } else { 0 };
            pum_float_position(
                (*grid).handle as i64,
                -1,
                crate::decoration::ApiString {
                    data: anchor.as_ptr().cast_mut().cast(),
                    size: 2,
                },
                (*s).anchor_grid as i64,
                ((*s).row - offset - (*s).window_row_offset) as f64,
                ((*s).left_col - (*s).window_col_offset) as f64,
                false,
                (*grid).zindex as i64,
                (*grid).comp_index as i32 as i64,
                (*grid).comp_row as i64,
                (*grid).comp_col as i64,
            );
            (*grid).pending_comp_index_update = false;
        }
    }
}
unsafe fn event_info(h: &Host, dictionary: *mut crate::value::Dict) {
    unsafe {
        let s = h.state;
        if !(*s).visible {
            return;
        }
        let (mut width, mut height, mut row, mut col) = (0.0, 0.0, 0.0, 0.0);
        if !crate::ui::reovim_ui_pum_get_pos(&mut width, &mut height, &mut row, &mut col, h.ui) {
            width = (*s).width as f64;
            height = (*s).height as f64;
            row = (*s).row as f64;
            col = (*s).col as f64;
        }
        let values = (*(*h.grids).windows).values;
        crate::value::reovim_tv_dict_add_float(
            values,
            dictionary,
            c"height".as_ptr().cast(),
            6,
            height,
        );
        crate::value::reovim_tv_dict_add_float(
            values,
            dictionary,
            c"width".as_ptr().cast(),
            5,
            width,
        );
        crate::value::reovim_tv_dict_add_float(values, dictionary, c"row".as_ptr().cast(), 3, row);
        crate::value::reovim_tv_dict_add_float(values, dictionary, c"col".as_ptr().cast(), 3, col);
        crate::value::reovim_tv_dict_add_nr(
            values,
            dictionary,
            c"size".as_ptr().cast(),
            4,
            (*s).size as i64,
        );
        crate::value::reovim_tv_dict_add_bool(
            values,
            dictionary,
            c"scrollbar".as_ptr().cast(),
            9,
            i32::from((*s).scrollbar != 0),
        );
    }
}
unsafe fn execute_menu(
    h: &Host,
    menu: *mut crate::menu::ownership::Menu,
    mode: i32,
    eap: *mut c_void,
    saved: *mut c_void,
) {
    unsafe {
        let mut index = 0;
        let mut entry = (*menu).children;
        while !entry.is_null() {
            if (*entry).modes & (*entry).enabled & mode != 0 {
                let current = index;
                index += 1;
                if current == (*h.state).selected {
                    ptr::write_bytes(eap.cast::<u8>(), 0, EXARG_SIZE);
                    crate::menu::execution::reovim_execute_menu(eap, entry, -1, saved);
                    break;
                }
            }
            entry = (*entry).next;
        }
    }
}
unsafe fn show_external(
    h: &Host,
    array: *mut PopupItem,
    size: i32,
    selected: i32,
    row: i32,
    col: i32,
) {
    use crate::decoration::{ApiData, ApiObject, ApiString};
    unsafe {
        let options = &*(*h.grids).options;
        let mut arena = crate::ui::Arena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut items = options.cmdline_arena_array(&mut arena, size as usize);
        for i in 0..size {
            let entry = &*array.add(i as usize);
            let mut fields = options.cmdline_arena_array(&mut arena, 4);
            for (j, text) in [entry.text, entry.kind, entry.extra, entry.info]
                .into_iter()
                .enumerate()
            {
                let length = if text.is_null() {
                    0
                } else {
                    core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()
                };
                fields.items.add(j).write(ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: ApiString {
                            data: text.cast(),
                            size: length,
                        },
                    },
                });
            }
            fields.size = 4;
            items.items.add(i as usize).write(ApiObject {
                kind: 5,
                data: ApiData { array: fields },
            });
        }
        items.size = size as usize;
        crate::ui::retired::ui_call_popupmenu_show(
            items,
            selected as i64,
            row as i64,
            col as i64,
            (*h.state).anchor_grid as i64,
        );
        let memory = options.cmdline_arena_finish(&mut arena);
        options.cmdline_arena_free(memory);
    }
}
unsafe fn display(
    h: &Host,
    array: *mut PopupItem,
    size: i32,
    selected: i32,
    changed: bool,
    start: i32,
    scratch: *mut c_void,
) {
    unsafe {
        let state = h.state;
        let grids = &*h.grids;
        let w = &*grids.windows;
        if !(*state).visible {
            (*state).external = *(*h.ui).extensions.add(1)
                || (*h.mode & COMMAND_MODE != 0 && *(*h.ui).extensions.add(3));
        }
        (*state).rightleft = *h.mode & COMMAND_MODE == 0
            && load::<i32>(*w.current_win, (*h.screen).win_rightleft) != 0;
        let border = border_width(h);
        let mut repeat = 0;
        loop {
            (*state).visible = true;
            (*state).drawn = true;
            h.validate_column(*w.current_win);
            let current = *w.current_win;
            let command = *h.mode & COMMAND_MODE != 0;
            let mut above = 0;
            let mut below = (*h.command_row).max(
                load::<i32>(current, crate::value::window::WIN_ROW)
                    + load::<i32>(current, crate::value::window::WIN_VIEW_HEIGHT),
            );
            if command {
                below = *h.command_row;
            }
            let target = if command { *h.command_window } else { current };
            (*state).window_row_offset = 0;
            (*state).window_col_offset = 0;
            let mut row;
            let mut col;
            if command {
                let command_window = *h.command_window;
                let external_command = *(*h.ui).extensions;
                row = if !command_window.is_null() {
                    load(command_window, crate::value::window::WIN_WROW)
                } else if external_command {
                    0
                } else {
                    *h.command_row
                };
                col = (if command_window.is_null() {
                    0
                } else {
                    load::<i32>(
                        command_window,
                        crate::value::window::WIN_CONFIG
                            + crate::value::window::CONFIG_CMDLINE_OFFSET,
                    )
                }) + start;
                col %= if command_window.is_null() {
                    *h.columns
                } else {
                    load::<i32>(command_window, crate::value::window::WIN_VIEW_WIDTH)
                };
                (*state).anchor_grid = if external_command { -1 } else { 1 };
            } else {
                row = load(current, crate::value::window::WIN_WROW);
                col = if (*state).rightleft {
                    load::<i32>(current, crate::value::window::WIN_VIEW_WIDTH)
                        - load::<i32>(current, crate::value::window::WIN_WCOL)
                        - 1
                } else {
                    load(current, crate::value::window::WIN_WCOL)
                };
            }
            if !target.is_null() {
                let view = target
                    .cast::<u8>()
                    .add(crate::value::window::WIN_GRIDVIEW)
                    .cast::<crate::grid::controller::View>();
                (*state).anchor_grid = (*(*view).target).handle;
                row += (*view).row;
                col += (*view).col;
                if (*view).target != grids.default {
                    row += load::<i32>(target, crate::value::window::WIN_ROW);
                    col += load::<i32>(target, crate::value::window::WIN_COL);
                    if !*(*h.ui).extensions.add(6) {
                        (*state).anchor_grid = 1;
                    } else {
                        (*state).window_row_offset = load(target, crate::value::window::WIN_ROW);
                        (*state).window_col_offset = load(target, crate::value::window::WIN_COL);
                    }
                }
            }
            if (*state).external {
                if changed {
                    show_external(
                        h,
                        array,
                        size,
                        selected,
                        row - (*state).window_row_offset,
                        col - (*state).window_col_offset,
                    );
                } else {
                    crate::ui::retired::ui_call_popupmenu_select(selected as i64);
                    return;
                }
            }
            // Read tab/window links after UI callbacks, which may reenter the editor.
            let mut preview = *w.first_win;
            while !preview.is_null() && load::<i32>(preview, crate::value::window::WIN_PREVIEW) == 0
            {
                preview = load(preview, crate::value::window::WIN_NEXT);
            }
            if !preview.is_null() {
                let current = *w.current_win;
                let preview_row = load::<i32>(preview, crate::value::window::WIN_ROW);
                let current_row = load::<i32>(current, crate::value::window::WIN_ROW);
                if preview_row < current_row {
                    above = preview_row + load::<i32>(preview, crate::value::window::WIN_HEIGHT);
                } else if preview_row
                    > current_row + load::<i32>(current, crate::value::window::WIN_HEIGHT)
                {
                    below = preview_row;
                }
            }
            vertical(h, size, target, row, above, below, border);
            if border == 0 && ((*state).height < 1 || ((*state).height == 1 && size > 1)) {
                return;
            }
            (*state).array = array;
            (*state).size = size;
            if (*state).external {
                return;
            }
            compute_size(h);
            (*state).scrollbar = i32::from((*state).height < size);
            horizontal(h, target, col, border);
            if !set_selected(h, selected, repeat, scratch) {
                break;
            }
            repeat += 1;
            if repeat > 2 {
                break;
            }
        }
        (*h.grid).zindex = h.popup_zindex[usize::from(*h.mode & COMMAND_MODE != 0)];
        redraw(h, scratch);
    }
}
// preview_text sets wrap=false and uses lnum=0, so init_charsize_arg always
// selects the fast path with no virtual-text iterator or wrapping services.
unsafe fn preview_line_width(h: &Host, window: *mut c_void, text: *mut u8) -> i32 {
    unsafe {
        let g = &*h.grids;
        let w = &*g.windows;
        let options = &*g.options;
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        let widths = (options.unicode_width_options)();
        let line = crate::render::LineOptions {
            use_tabstop: load::<i32>(window, crate::value::window::WIN_LIST) == 0
                || load::<u32>(window, h.preview_width_offsets[2]) != 0,
            wrap: false,
            emoji: widths.emoji,
            width1: 0,
            width2: 0,
            tabstop: load(buffer, h.preview_width_offsets[0]),
            vartabs: load(buffer, h.preview_width_offsets[1]),
            chartab: (*w.text_host).chartab,
        };
        crate::render::reovim_linesize_unicode(
            text,
            0,
            i32::MAX,
            &line,
            &widths,
            options.unicode_property,
            (*g.regex).grapheme_break,
            *g.arabic != 0 && *g.bidi == 0,
        )
    }
}
unsafe fn preview_text(
    h: &Host,
    window: *mut c_void,
    info: *mut u8,
    line: *mut i32,
    max_width: *mut i32,
) {
    use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
    unsafe {
        let options = &*(*h.grids).options;
        let allocation = &*(*h.grids).allocation;
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        let modifiable = buffer.cast::<u8>().add(h.preview_buffer[0]).cast::<i32>();
        modifiable.write(1);
        let mut replacement = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let mut current = info;
        while !current.is_null() {
            let mut next = current;
            while *next != 0 && *next != b'\n' {
                next = next.add(1);
            }
            let has_next = *next == b'\n';
            if has_next {
                *next = 0;
            }
            if *current == 0 && !has_next {
                break;
            }
            let wrap = window
                .cast::<u8>()
                .add(crate::value::window::WIN_WRAP)
                .cast::<i32>();
            let saved_wrap = wrap.read();
            wrap.write(0);
            let width = preview_line_width(h, window, current);
            wrap.write(saved_wrap);
            *max_width = (*max_width).max(width);
            if replacement.size == replacement.capacity {
                replacement.capacity = if replacement.capacity == 0 {
                    4
                } else {
                    replacement.capacity * 2
                };
                replacement.items = (allocation.realloc)(
                    replacement.items.cast(),
                    replacement.capacity * core::mem::size_of::<ApiObject>(),
                )
                .cast();
            }
            let length = next.offset_from(current) as usize;
            let copy = (allocation.malloc)(length + 1).cast::<u8>();
            ptr::copy_nonoverlapping(current, copy, length + 1);
            replacement.items.add(replacement.size).write(ApiObject {
                kind: 4,
                data: ApiData {
                    string: ApiString {
                        data: copy,
                        size: length,
                    },
                },
            });
            replacement.size += 1;
            *line += 1;
            if has_next {
                *next = b'\n';
                current = next.add(1);
            } else {
                current = ptr::null_mut();
            }
        }
        let mut arena = crate::ui::Arena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let saved_lock = *h.textlock;
        *h.textlock = 0;
        pum_buffer_set_lines(
            0,
            load(buffer, h.preview_buffer[1]),
            0,
            -1,
            false,
            replacement,
            &mut arena,
            &mut error,
        );
        *h.textlock = saved_lock;
        if error.kind != -1 {
            crate::message::reovim_emsg(error.message, (*h.screen).messages);
            options.clear_error(&mut error);
        }
        let memory = options.cmdline_arena_finish(&mut arena);
        options.cmdline_arena_free(memory);
        crate::api::incoming::reovim_api_direct_api_free_array(replacement);
        modifiable.write(0);
    }
}
unsafe fn set_info(h: &Host, selected: i32, info: *mut u8, scratch: *mut c_void) -> *mut c_void {
    unsafe {
        if !(*h.state).visible
            || !crate::input::complete::reovim_compl_match_curr_select(selected, h.completion)
        {
            return ptr::null_mut();
        }
        let w = &*(*h.grids).windows;
        crate::autocmd::retired::block_autocmds();
        *w.redrawing_disabled += 1;
        *h.no_undo_sync += 1;
        let mut window = crate::value::window::reovim_win_float_find_preview(w);
        if window.is_null() {
            window = crate::value::window::reovim_win_float_create_preview(false, true, w);
            // Preserve the Native failure path, including its existing suppression counters.
            if window.is_null() {
                return ptr::null_mut();
            }
            window
                .cast::<u8>()
                .add(crate::value::window::WIN_TOPLINE)
                .cast::<i32>()
                .write(1);
            window
                .cast::<u8>()
                .add(WINDOW_FIXED_BUFFER)
                .cast::<i32>()
                .write(1);
        }
        let mut line = 0;
        let mut width = 0;
        preview_text(h, window, info, &mut line, &mut width);
        *h.no_undo_sync -= 1;
        *w.redrawing_disabled -= 1;
        crate::screen::reovim_redraw_later(window, REDRAW_NOT_VALID, h.screen);
        if !adjust_info(h, window, width, scratch) {
            window = ptr::null_mut();
        }
        crate::autocmd::retired::unblock_autocmds();
        window
    }
}
unsafe fn mouse_event_option(_h: &Host, enabled: bool) {
    use crate::decoration::{ApiData, ApiObject, ApiString};
    unsafe {
        crate::ui::retired::ui_call_option_set(
            ApiString {
                data: c"mousemoveevent".as_ptr().cast_mut().cast(),
                size: 14,
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: enabled },
            },
        );
    }
}
unsafe fn show_menu(
    h: &Host,
    menu: *mut crate::menu::ownership::Menu,
    eap: *mut c_void,
    saved: *mut c_void,
    config: *mut c_void,
) {
    unsafe {
        undisplay(h, true);
        let state = h.state;
        (*state).size = 0;
        let mode = crate::menu::execution::reovim_get_menu_mode_flag(
            *h.mode,
            *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>(),
            *h.visual_select,
            *h.finish_operator,
        );
        let mut entry = (*menu).children;
        while !entry.is_null() {
            if crate::menu::reovim_menu_is_separator((*entry).displayed)
                || (*entry).modes & (*entry).enabled & mode != 0
            {
                (*state).size += 1;
            }
            entry = (*entry).next;
        }
        if (*state).size <= 0 {
            crate::menu::retired::reovim_menu_native_tree_error(1, ptr::null());
            return;
        }
        let allocation = &*(*h.grids).allocation;
        let array = (allocation.calloc)((*state).size as usize, core::mem::size_of::<PopupItem>())
            .cast::<PopupItem>();
        let mut index = 0;
        entry = (*menu).children;
        while !entry.is_null() {
            let text = if crate::menu::reovim_menu_is_separator((*entry).displayed) {
                c"".as_ptr().cast()
            } else if (*entry).modes & (*entry).enabled & mode != 0 {
                (*entry).displayed
            } else {
                ptr::null_mut()
            };
            if !text.is_null() {
                (*array.add(index)).text =
                    crate::allocation::reovim_xstrdup(text, (*h.grids).allocation);
                index += 1;
            }
            entry = (*entry).next;
        }
        (*state).array = array;
        compute_size(h);
        (*state).scrollbar = 0;
        (*state).height = (*state).size;
        let w = &*(*h.grids).windows;
        (*state).rightleft = load::<i32>(*w.current_win, (*h.screen).win_rightleft) != 0;
        position_at_mouse(h, 20);
        (*state).selected = -1;
        (*state).first = 0;
        if *h.mouse_events == 0 {
            mouse_event_option(h, true);
        }
        loop {
            (*state).visible = true;
            (*state).drawn = true;
            (*h.grid).zindex = h.popup_zindex[1];
            redraw(h, config);
            crate::screen::reovim_setcursor_mayforce(*w.current_win, true, h.screen);
            let key = crate::input::buffer::reovim_vgetc((*h.completion).buffers);
            if key == 27 || key == 3 || (*state).array.is_null() {
                break;
            }
            if key == 13 || key == 10 {
                execute_menu(h, menu, mode, eap, saved);
                break;
            }
            if key == b'k' as i32 || key == h.keys[0] || key == h.keys[1] {
                while (*state).selected > 0 {
                    (*state).selected -= 1;
                    if *(*array.add((*state).selected as usize)).text != 0 {
                        break;
                    }
                }
            } else if key == b'j' as i32 || key == h.keys[2] || key == h.keys[3] {
                while (*state).selected < (*state).size - 1 {
                    (*state).selected += 1;
                    if *(*array.add((*state).selected as usize)).text != 0 {
                        break;
                    }
                }
            } else if key == h.keys[4] {
                crate::input::buffer::reovim_vungetc(key, (*h.completion).buffers);
                break;
            } else if key == h.keys[5] || key == h.keys[6] || key == h.keys[7] {
                select_mouse(h);
            } else if key == h.keys[8] || key == h.keys[9] || key == h.keys[10] {
                select_mouse(h);
                if (*state).selected >= 0 {
                    execute_menu(h, menu, mode, eap, saved);
                    break;
                }
                if key == h.keys[8] || key == h.keys[9] {
                    break;
                }
            }
        }
        for i in 0..(*state).size {
            (allocation.free)((*array.add(i as usize)).text.cast());
        }
        (allocation.free)(array.cast());
        undisplay(h, true);
        if *h.mouse_events == 0 {
            mouse_event_option(h, false);
        }
    }
}
unsafe fn make_popup(
    h: &Host,
    path: *const u8,
    mouse: i32,
    eap: *mut c_void,
    saved: *mut c_void,
    config: *mut c_void,
) {
    unsafe {
        let w = &*(*h.grids).windows;
        if mouse == 0 {
            let window = *w.current_win;
            let view = window
                .cast::<u8>()
                .add(crate::value::window::WIN_GRIDVIEW)
                .cast::<crate::grid::controller::View>();
            *h.mouse_row.cast_mut() =
                (*view).row + load::<i32>(window, crate::value::window::WIN_WROW);
            *h.mouse_col.cast_mut() = (*view).col
                + if load::<i32>(window, (*h.screen).win_rightleft) != 0 {
                    load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH)
                        - load::<i32>(window, crate::value::window::WIN_WCOL)
                        - 1
                } else {
                    load::<i32>(window, crate::value::window::WIN_WCOL)
                };
            if *(*h.ui).extensions.add(6) {
                *h.mouse_grid.cast_mut() = (*(*view).target).handle;
            } else if (*view).target != (*h.grids).default {
                *h.mouse_grid.cast_mut() = 0;
                *h.mouse_row.cast_mut() += load::<i32>(window, crate::value::window::WIN_ROW);
                *h.mouse_col.cast_mut() += load::<i32>(window, crate::value::window::WIN_COL);
            }
        }
        let menu = crate::menu::tree::reovim_menu_find(path);
        if !menu.is_null() {
            show_menu(h, menu, eap, saved, config);
        }
    }
}
unsafe fn enter_window(h: &Host, window: *mut c_void, undo: bool) {
    unsafe {
        let w = &*(*h.grids).windows;
        crate::value::window::reovim_win_enter_ext(
            window,
            crate::value::window::ENTER_AUTOCMD
                | crate::value::window::LEAVE_AUTOCMD
                | if undo {
                    crate::value::window::ENTER_UNDO
                } else {
                    0
                },
            w,
        );
    }
}
unsafe fn valid_window(h: &Host, window: *mut c_void) -> bool {
    unsafe {
        let w = &*(*h.grids).windows;
        crate::value::window::reovim_tabpage_win_valid(*w.current_tab, window, w)
    }
}
unsafe fn set_selected(h: &Host, selected: i32, repeat: i32, scratch: *mut c_void) -> bool {
    unsafe {
        let s = h.state;
        let w = &*(*h.grids).windows;
        let options = &*(*h.grids).options;
        let mut resized = false;
        let context = ((*s).height / 2).min(3);
        let previous = (*s).selected;
        (*s).selected = selected;
        let scroll = selected - (*s).height;
        let flags = crate::input::complete::tail::reovim_get_cot_flags(h.completion);
        let floating = flags & h.preview_flags[1] != 0;
        if floating && (selected < 0 || (*(*s).array.add(selected as usize)).info.is_null()) {
            let window = crate::value::window::reovim_win_float_find_preview(w);
            if !window.is_null() {
                let config = window.cast::<u8>().add(crate::value::window::WIN_CONFIG);
                config
                    .add(crate::value::window::CONFIG_HIDE)
                    .cast::<bool>()
                    .write(true);
                ptr::copy_nonoverlapping(
                    config,
                    scratch.cast::<u8>(),
                    crate::value::window::CONFIG_SIZE,
                );
                crate::value::window::reovim_win_config_float(window, scratch, w);
            }
        }
        let selected = (*s).selected;
        if selected >= 0 && selected < (*s).size {
            if (*s).first > selected - 4 {
                if (*s).first > selected - 2 {
                    (*s).first -= (*s).height - 2;
                    if (*s).first < 0 {
                        (*s).first = 0;
                    } else if (*s).first > selected {
                        (*s).first = selected;
                    }
                } else {
                    (*s).first = selected;
                }
            } else if (*s).first < scroll + 5 {
                (*s).first = if (*s).first < scroll + 3 {
                    ((*s).first + (*s).height - 2).max(scroll + 1)
                } else {
                    scroll + 1
                };
            }
            if (*s).height > 2 {
                if (*s).first > selected - context {
                    (*s).first = (selected - context).max(0);
                } else if (*s).first < selected + context - (*s).height + 1 {
                    (*s).first = selected + context - (*s).height + 1;
                }
            }
            (*s).first = (*s).first.min((*s).size - (*s).height);
            if !(*(*s).array.add((*s).selected as usize)).info.is_null()
                && *h.rows > 10
                && repeat <= 1
                && flags & (h.preview_flags[0] | h.preview_flags[1]) != 0
                && !(flags & h.preview_flags[0] != 0 && *w.cmdwin_type != 0)
            {
                let saved_window = *w.current_win;
                let saved_tab = *w.current_tab;
                if floating {
                    crate::autocmd::retired::block_autocmds();
                }
                *h.tag_preview = 3;
                if *h.preview_height > 0 && *h.preview_height < *h.tag_preview as i64 {
                    *h.tag_preview = *h.preview_height as i32;
                }
                *w.redrawing_disabled += 1;
                *h.no_undo_sync += 1;
                if !floating {
                    resized =
                        crate::command::printing::reovim_tag_prepare_preview(false, h.printing);
                } else {
                    let window = crate::value::window::reovim_win_float_find_preview(w);
                    if !window.is_null() {
                        enter_window(h, window, false);
                    } else if !crate::value::window::reovim_win_float_create_preview(true, true, w)
                        .is_null()
                    {
                        resized = true;
                    }
                }
                *h.no_undo_sync -= 1;
                *w.redrawing_disabled -= 1;
                *h.tag_preview = 0;
                if load::<i32>(*w.current_win, crate::value::window::WIN_PREVIEW) != 0
                    || load::<bool>(*w.current_win, crate::value::window::WIN_FLOAT_INFO)
                {
                    let mut result = 1;
                    let buffer = *w.current_buf;
                    if !resized
                        && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) == 1
                        && load::<*mut u8>(buffer, crate::value::window::BUF_FNAME).is_null()
                        && crate::storage::buffer::reovim_buffer_type(buffer, 5, h.storage_buffer)
                        && *load::<*mut u8>(buffer, crate::value::window::BUFFER_HIDDEN) == b'w'
                    {
                        crate::value::window::reovim_buf_clear(w);
                    } else {
                        *h.no_undo_sync += 1;
                        result = crate::command::file_edit::reovim_do_ecmd(
                            0,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            1,
                            0,
                            ptr::null_mut(),
                            h.file_edit,
                        );
                        *h.no_undo_sync -= 1;
                        if result == 1 {
                            use crate::options::{OptionData, OptionString, OptionValue};
                            for (index, text) in h.scratch_options.into_iter().zip([
                                None,
                                None,
                                Some(c"nofile"),
                                Some(c"wipe"),
                                None,
                            ]) {
                                let value = if let Some(text) = text {
                                    OptionValue {
                                        kind: 2,
                                        data: OptionData {
                                            string: OptionString {
                                                data: text.as_ptr().cast_mut().cast(),
                                                size: text.to_bytes().len(),
                                            },
                                        },
                                    }
                                } else {
                                    OptionValue {
                                        kind: 0,
                                        data: OptionData { boolean: 0 },
                                    }
                                };
                                crate::options::reovim_set_option_value_give_err(
                                    index,
                                    value,
                                    LOCAL_OPTION,
                                    options,
                                );
                            }
                        }
                    }
                    if result == 1 {
                        let mut line = 0;
                        let mut width = 0;
                        preview_text(
                            h,
                            *w.current_win,
                            (*(*s).array.add((*s).selected as usize)).info,
                            &mut line,
                            &mut width,
                        );
                        if repeat == 0 && !floating {
                            line = line.min(*h.preview_height as i32);
                            if load::<i32>(*w.current_win, crate::value::window::WIN_HEIGHT) < line
                            {
                                crate::value::window::reovim_win_setheight_win(
                                    line,
                                    *w.current_win,
                                    w,
                                );
                                resized = true;
                            }
                        }
                        let buffer = *w.current_buf;
                        buffer
                            .cast::<u8>()
                            .add(crate::value::window::BUFFER_CHANGED_FLAG)
                            .cast::<bool>()
                            .write(false);
                        buffer
                            .cast::<u8>()
                            .add(h.preview_buffer[0])
                            .cast::<i32>()
                            .write(0);
                        let window = *w.current_win;
                        let top = window
                            .cast::<u8>()
                            .add(crate::value::window::WIN_TOPLINE)
                            .cast::<i32>();
                        if (*s).selected != previous {
                            top.write(1);
                        } else if top.read() > load::<i32>(buffer, crate::value::window::BUF_LINES)
                        {
                            top.write(load(buffer, crate::value::window::BUF_LINES));
                        }
                        let cursor = window
                            .cast::<u8>()
                            .add(w.win_cursor)
                            .cast::<crate::value::mbyte::Position>();
                        (*cursor).line = 1;
                        (*cursor).col = 0;
                        if floating
                            && !adjust_info(h, *w.current_win, width, scratch)
                            && valid_window(h, saved_window)
                        {
                            enter_window(h, saved_window, false);
                        }
                        if (*w.current_win != saved_window && valid_window(h, saved_window))
                            || (*w.current_tab != saved_tab
                                && crate::value::window::reovim_valid_tabpage(saved_tab, w))
                        {
                            if *w.current_tab != saved_tab
                                && crate::value::window::reovim_valid_tabpage(saved_tab, w)
                            {
                                crate::value::window::reovim_goto_tabpage_tp(
                                    saved_tab, false, false, w,
                                );
                            }
                            if crate::input::complete::tail::reovim_ins_compl_active(h.completion)
                                && !resized
                            {
                                (*w.current_win)
                                    .cast::<u8>()
                                    .add(crate::value::window::WIN_REDR_STATUS)
                                    .cast::<bool>()
                                    .write(false);
                            }
                            crate::cursor::viewport::reovim_validate_cursor(
                                *w.current_win,
                                (*w.mouse).viewport,
                            );
                            crate::screen::reovim_redraw_later(
                                *w.current_win,
                                REDRAW_SOME_VALID,
                                h.screen,
                            );
                            if resized && valid_window(h, saved_window) {
                                *h.no_undo_sync += 1;
                                enter_window(h, saved_window, true);
                                *h.no_undo_sync -= 1;
                                (*h.screen).update_topline(*w.current_win);
                            }
                            (*s).visible = false;
                            crate::screen::reovim_update_screen(h.screen);
                            (*s).visible = true;
                            if !resized && valid_window(h, saved_window) {
                                *h.no_undo_sync += 1;
                                enter_window(h, saved_window, true);
                                *h.no_undo_sync -= 1;
                            }
                            (*s).visible = false;
                            crate::screen::reovim_update_screen(h.screen);
                            (*s).visible = true;
                        }
                    }
                }
                if floating {
                    crate::autocmd::retired::unblock_autocmds();
                }
            }
        }
        resized
    }
}
unsafe fn advance(h: &Host, text: *const u8) -> usize {
    unsafe {
        if *text != 0 && *text < 128 && *text.add(1) < 128 {
            return 1;
        }
        let g = &*h.grids;
        crate::grapheme::reovim_cluster_len(
            text,
            0,
            false,
            (*g.regex).grapheme_break,
            *g.arabic != 0 && *g.bidi == 0,
        ) as usize
    }
}
unsafe fn pointer_cells(h: &Host, text: *const u8, utf_only: bool) -> i32 {
    unsafe {
        if *text < 128 {
            return if utf_only {
                1
            } else {
                (*(*(*h.grids).windows).text_host)
                    .chartab
                    .add(*text as usize)
                    .read() as i32
                    & 7
            };
        }
        let options = &*(*h.grids).options;
        let widths = (options.unicode_width_options)();
        crate::unicode::reovim_unicode_ptr2cells(text, &widths, options.unicode_property)
    }
}

unsafe fn utf_string_cells(h: &Host, text: *const u8) -> i32 {
    unsafe {
        let g = &*h.grids;
        let options = &*g.options;
        let widths = (options.unicode_width_options)();
        crate::unicode::reovim_string_cells(
            text,
            0,
            false,
            &widths,
            options.unicode_property,
            (*g.regex).grapheme_break,
            *g.arabic != 0 && *g.bidi == 0,
        ) as i32
    }
}
unsafe fn redraw(h: &Host, config: *mut c_void) {
    use crate::grid::controller::abi as grid;
    unsafe {
        let s = h.state;
        let g = &*h.grids;
        let w = &*g.windows;
        let options = &*g.options;
        let highlights = h.render_highlights;
        let attr_scroll = window_attribute(h, highlights[0]);
        let attr_thumb = window_attribute(h, highlights[1]);
        let trunc = load::<u32>(*w.current_win, h.truncation[usize::from((*s).rightleft)]);
        let mut row = 0;
        let mut thumb_pos = 0;
        let mut thumb_height = 1;
        let mut grid_width = (*s).width;
        let mut col_off = 0;
        let mut extra_space = false;
        if (*s).rightleft {
            col_off = (*s).width - 1;
            let end = load::<i32>(*w.current_win, crate::value::window::WIN_COL)
                + load::<i32>(*w.current_win, crate::value::window::WIN_WIDTH);
            if (*s).col < end - 1 {
                grid_width += 1;
                extra_space = true;
            }
        } else if (*s).col > 0 {
            grid_width += 1;
            col_off = 1;
            extra_space = true;
        }
        crate::options::retired::init_window_config(config);
        let border = border_width(h);
        let mut border_attr = 0;
        let mut border_char = 0;
        let fill = u32::from_ne_bytes([b' ', 0, 0, 0]);
        let has_border = border > 0;
        if has_border {
            let mut error = crate::decoration::ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            if !crate::api::win_config::reovim_api_win_config_winborder(
                config.cast(),
                *options.popup_border,
                &mut error,
            ) {
                if error.kind != -1 {
                    crate::message::reovim_emsg(error.message, (*h.screen).messages);
                }
                options.clear_error(&mut error);
                return;
            }
            if equal(*options.popup_border, *h.border_names.add(3)) {
                config
                    .cast::<u8>()
                    .add(BORDER_SHADOW)
                    .cast::<bool>()
                    .write(true);
                let blend = crate::highlight_group::reovim_syn_check_group(
                    c"PmenuShadow".as_ptr().cast(),
                    11,
                    options.highlight_groups,
                );
                let through = crate::highlight_group::reovim_syn_check_group(
                    c"PmenuShadowThrough".as_ptr().cast(),
                    18,
                    options.highlight_groups,
                );
                let ids = config
                    .cast::<u8>()
                    .add(crate::value::window::CONFIG_BORDER_HL)
                    .cast::<i32>();
                for (i, id) in [
                    (2, through),
                    (3, blend),
                    (4, blend),
                    (5, blend),
                    (6, through),
                ] {
                    ids.add(i).write(id);
                }
            }
            let ids = config
                .cast::<u8>()
                .add(crate::value::window::CONFIG_BORDER_HL)
                .cast::<i32>();
            let attrs = config.cast::<u8>().add(BORDER_ATTRIBUTES).cast::<i32>();
            for i in 0..8 {
                let mut attr = (*(*g.highlight).active_attributes)
                    .add(highlights[8] as usize)
                    .read();
                if ids.add(i).read() != 0 {
                    attr = crate::highlight::core::hl_get_ui_attr(
                        -1,
                        highlights[8],
                        ids.add(i).read(),
                        false,
                        &*g.highlight,
                    );
                }
                attrs.add(i).write(attr);
            }
            options.clear_error(&mut error);
            if (*s).scrollbar != 0 {
                border_char = grid::reovim_grid_schar_from_str(
                    config.cast::<u8>().add(
                        crate::value::window::CONFIG_BORDER_CHARS
                            + 3 * crate::value::window::CONFIG_BORDER_CHAR_SIZE,
                    ),
                    h.grids,
                );
                border_attr = attrs.add(3).read();
            }
        }
        let shadow = load::<bool>(config, BORDER_SHADOW);
        let bordered = load::<bool>(config, crate::value::window::CONFIG_BORDER);
        if (*s).scrollbar > 0 && (!bordered || shadow) {
            grid_width += 1;
            if (*s).rightleft {
                col_off += 1;
            }
        }
        (*h.grid).blending = *h.popup_blend > 0 || shadow;
        grid::reovim_grid_grid_assign_handle(h.grid, h.grids);
        (*s).left_col = (*s).col - col_off;
        (*s).right_col = (*s).left_col + grid_width;
        let moved = crate::compositor::reovim_ui_comp_put_grid(
            h.grid,
            (*s).row,
            (*s).left_col,
            (*s).height + border,
            grid_width + border,
            false,
            true,
            h.compositor,
        );
        let invalid = moved || (*s).invalid;
        (*s).invalid = false;
        *h.redraw = false;
        if (*h.grid).chars.is_null()
            || (*h.grid).rows != (*s).height + border
            || (*h.grid).cols != grid_width + border
        {
            grid::reovim_grid_grid_alloc(
                h.grid,
                (*s).height + border,
                grid_width + border,
                !invalid,
                false,
                h.grids,
            );
            (g.resize)(
                (*h.grid).handle as i64,
                (*h.grid).cols as i64,
                (*h.grid).rows as i64,
            );
        } else if invalid {
            grid::reovim_grid_grid_invalidate(h.grid, h.grids);
        }
        if *(*h.ui).extensions.add(6) {
            let offset = if (*s).above { -(*s).height } else { 0 };
            let anchor = if (*s).above { c"SW" } else { c"NW" };
            pum_float_position(
                (*h.grid).handle as i64,
                -1,
                crate::decoration::ApiString {
                    data: anchor.as_ptr().cast_mut().cast(),
                    size: 2,
                },
                (*s).anchor_grid as i64,
                ((*s).row - offset - (*s).window_row_offset) as f64,
                ((*s).left_col - (*s).window_col_offset) as f64,
                false,
                (*h.grid).zindex as i64,
                (*h.grid).comp_index as i32 as i64,
                (*h.grid).comp_row as i64,
                (*h.grid).comp_col as i64,
            );
        }
        let range = (*s).size - (*s).height;
        if bordered {
            grid::reovim_grid_grid_draw_border(
                h.grid,
                config,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                h.grids,
            );
            if !shadow {
                row += 1;
                col_off += 1;
            }
        }
        (*s).first = (*s).first.min(range);
        if (*s).scrollbar != 0 {
            thumb_height = ((*s).height * (*s).height / (*s).size).max(1);
            thumb_pos = ((*s).first * ((*s).height - thumb_height) + range / 2) / range;
        }
        for i in 0..(*s).height {
            let index = i + (*s).first;
            let selected = index == (*s).selected;
            let hlfs = if selected {
                &highlights[5..8]
            } else {
                &highlights[2..5]
            };
            let trunc_attr = window_attribute(
                h,
                if selected {
                    highlights[5]
                } else {
                    highlights[2]
                },
            );
            let attr = combine(
                h,
                window_attribute(h, highlights[2]),
                window_attribute(h, hlfs[0]),
            );
            grid::reovim_grid_screengrid_line_start(h.grid, row, 0, h.grids);
            if extra_space {
                crate::grid::controller::abi::reovim_grid_grid_line_puts(
                    if (*s).rightleft {
                        col_off + 1
                    } else {
                        col_off - 1
                    },
                    c" ".as_ptr().cast(),
                    1,
                    attr,
                    h.grids,
                );
            }
            let mut col = col_off;
            let mut total = 0;
            let mut needs_trunc = false;
            let mut order = [0; 3];
            align_order(h, order.as_mut_ptr());
            let item_widths = [(*s).base_width, (*s).kind_width, (*s).extra_width];
            let basic = item_widths[order[0] as usize];
            let last_abbr = order[2] == 0;
            let mut original_attr = -1;
            for j in 0..3 {
                let kind = order[j];
                let hlf = hlfs[kind as usize];
                let mut attr = combine(
                    h,
                    window_attribute(h, highlights[2]),
                    window_attribute(h, hlf),
                );
                original_attr = attr;
                if kind < 2 {
                    attr = user_attribute(h, index, kind, attr);
                }
                let mut width = 0;
                let mut segment: *mut u8 = ptr::null_mut();
                let mut text = get_item(h, index, kind);
                let next_empty = j + 1 >= 3 || get_item(h, index, order[j + 1]).is_null();
                if !text.is_null() {
                    loop {
                        // Do not scan/draw another segment from a negative grid column.
                        if (*s).rightleft && col < 0 {
                            needs_trunc |= *text != 0;
                            break;
                        }
                        if segment.is_null() {
                            segment = text;
                        }
                        let cells = pointer_cells(h, text, false);
                        if *text != 0 && *text != b'\t' && total + cells <= (*s).width {
                            width += cells;
                            text = text.add(advance(h, text));
                            continue;
                        }
                        let limit = (*s).width;
                        let saved = *text;
                        if saved != 0 {
                            *text = 0;
                        }
                        let translated = crate::value::expression::text::reovim_transstr(
                            w.text_host,
                            segment,
                            true,
                        );
                        if saved != 0 {
                            *text = saved;
                        }
                        let attrs = if kind == 0 {
                            text_attrs(
                                h,
                                translated,
                                hlf,
                                (*(*s).array.add(index as usize)).abbreviation_highlight,
                            )
                        } else {
                            ptr::null_mut()
                        };
                        if (*s).rightleft {
                            let reversed = crate::text_unicode::reovim_text_reverse_clusters(
                                translated,
                                (*g.regex).grapheme_break,
                                *g.arabic != 0 && *g.bidi == 0,
                                h.text_alloc,
                            );
                            let mut start = reversed;
                            let mut cells = utf_string_cells(h, start);
                            let padding = if next_empty { 0 } else { 2 };
                            if limit - total < cells + padding {
                                needs_trunc = true;
                            }
                            if col - cells < col_off - limit {
                                loop {
                                    cells -= pointer_cells(h, start, true);
                                    start = start.add(advance(h, start));
                                    if col - cells >= col_off - limit {
                                        break;
                                    }
                                }
                                if col - cells > col_off - limit {
                                    start = start.sub(1);
                                    *start = b'<';
                                    cells += 1;
                                }
                            }
                            if attrs.is_null() {
                                crate::grid::controller::abi::reovim_grid_grid_line_puts(
                                    col - cells + 1,
                                    start,
                                    -1,
                                    attr,
                                    h.grids,
                                );
                            } else {
                                grid_puts_with_attrs(h, col - cells + 1, cells, start, -1, attrs);
                            }
                            ((*g.allocation).free)(reversed.cast());
                            ((*g.allocation).free)(translated.cast());
                            col -= width;
                        } else {
                            let mut cells = utf_string_cells(h, translated);
                            let padding = if next_empty { 0 } else { 2 };
                            if limit - total < cells + padding {
                                needs_trunc = true;
                            }
                            if needs_trunc {
                                let available = limit - total;
                                let mut end = translated;
                                let mut displayed = 0;
                                while *end != 0 {
                                    let cells = pointer_cells(h, end, true);
                                    if displayed + cells > available {
                                        break;
                                    }
                                    displayed += cells;
                                    end = end.add(advance(h, end));
                                }
                                *end = 0;
                                cells = displayed;
                                width = displayed;
                            }
                            if attrs.is_null() {
                                crate::grid::controller::abi::reovim_grid_grid_line_puts(
                                    col, translated, -1, attr, h.grids,
                                );
                            } else {
                                grid_puts_with_attrs(h, col, cells, translated, -1, attrs);
                            }
                            ((*g.allocation).free)(translated.cast());
                            col += width;
                        }
                        if !attrs.is_null() {
                            ((*g.allocation).free)(attrs.cast());
                        }
                        if *text != b'\t' {
                            break;
                        }
                        let tab_col = if (*s).rightleft { col - 1 } else { col };
                        let first = if (*s).rightleft && tab_col < 0 {
                            tab_col.max(col_off - (*s).width + 1)
                        } else {
                            tab_col
                        };
                        let end = tab_col + 2;
                        if first > tab_col {
                            needs_trunc = true;
                        }
                        if first < end {
                            crate::grid::controller::abi::reovim_grid_grid_line_puts(
                                first,
                                c"  ".as_ptr().cast(),
                                end - first,
                                attr,
                                h.grids,
                            );
                        }
                        col += if (*s).rightleft { -2 } else { 2 };
                        total += 2;
                        segment = ptr::null_mut();
                        width = 0;
                        text = text.add(advance(h, text));
                    }
                }
                let padding = if j > 0 {
                    item_widths[order[1] as usize] + if last_abbr { 0 } else { 1 }
                } else {
                    i32::from(kind == 0)
                };
                if j == 2
                    || (next_empty
                        && (j == 1 || (j == 0 && get_item(h, index, order[j + 2]).is_null())))
                    || basic + padding >= (*s).width
                {
                    break;
                }
                if (*s).rightleft {
                    grid::reovim_grid_grid_line_fill(
                        col_off - basic - padding + 1,
                        col + 1,
                        fill,
                        original_attr,
                        h.grids,
                    );
                    col = col_off - basic - padding;
                } else {
                    grid::reovim_grid_grid_line_fill(
                        col,
                        col_off + basic + padding,
                        fill,
                        original_attr,
                        h.grids,
                    );
                    col = col_off + basic + padding;
                }
                total = basic + padding;
            }
            if (*s).rightleft {
                let left = col_off - (*s).width + 1;
                grid::reovim_grid_grid_line_fill(left, col + 1, fill, original_attr, h.grids);
                if needs_trunc {
                    (*g.chars).add(left as usize).write(if trunc != 0 {
                        trunc
                    } else {
                        u32::from_ne_bytes([b'<', 0, 0, 0])
                    });
                    (*g.attrs).add(left as usize).write(trunc_attr);
                    if (*s).width > 1 && (*g.chars).add((left + 1) as usize).read() == 0 {
                        (*g.chars).add((left + 1) as usize).write(fill);
                    }
                }
            } else {
                let right = col_off + (*s).width;
                grid::reovim_grid_grid_line_fill(col, right, fill, original_attr, h.grids);
                if needs_trunc {
                    if (*s).width > 1 && (*g.chars).add((right - 1) as usize).read() == 0 {
                        (*g.chars).add((right - 2) as usize).write(fill);
                    }
                    (*g.chars).add((right - 1) as usize).write(if trunc != 0 {
                        trunc
                    } else {
                        u32::from_ne_bytes([b'>', 0, 0, 0])
                    });
                    (*g.attrs).add((right - 1) as usize).write(trunc_attr);
                }
            }
            if (*s).scrollbar > 0 {
                let thumb = i >= thumb_pos && i < thumb_pos + thumb_height;
                let styled = has_border && !shadow;
                grid::reovim_grid_grid_line_put_schar(
                    col_off
                        + if (*s).rightleft {
                            -(*s).width
                        } else {
                            (*s).width
                        },
                    if styled && !thumb { border_char } else { fill },
                    if thumb {
                        attr_thumb
                    } else if styled {
                        border_attr
                    } else {
                        attr_scroll
                    },
                    h.grids,
                );
            }
            grid::reovim_grid_grid_line_flush(h.grids);
            row += 1;
        }
    }
}
// The caller supplies a Native WinConfig scratch value to preserve the C by-value call.
unsafe fn adjust_info(h: &Host, window: *mut c_void, width: i32, scratch: *mut c_void) -> bool {
    unsafe {
        let w = &*(*h.grids).windows;
        let config = window.cast::<u8>().add(crate::value::window::WIN_CONFIG);
        let state = h.state;
        let col = (*state).col + (*state).width + 1 + border_width(h).max((*state).scrollbar);
        let right = *h.columns - col;
        let left = (*state).col - 2;
        let available = right.max(left);
        if available < 10 {
            config
                .add(crate::value::window::CONFIG_HIDE)
                .cast::<bool>()
                .write(true);
            return false;
        }
        let (new_width, new_col) = if right > width {
            (width, col - 1)
        } else if left > width {
            (width, (*state).col - width - 1)
        } else {
            (
                available,
                if right > left {
                    col - 1
                } else {
                    (*state).col - available - 1
                },
            )
        };
        config
            .add(crate::value::window::CONFIG_WIDTH)
            .cast::<i32>()
            .write(new_width);
        config
            .add(crate::value::window::CONFIG_COL)
            .cast::<f64>()
            .write(new_col as f64);
        config
            .add(crate::value::window::CONFIG_ANCHOR)
            .cast::<i32>()
            .write(0);
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        let count = load::<i32>(buffer, crate::value::window::BUF_LINES);
        window
            .cast::<u8>()
            .add(crate::value::window::WIN_VIEW_WIDTH)
            .cast::<i32>()
            .write(new_width);
        let height = h.line_height(
            window,
            load(window, crate::value::window::WIN_TOPLINE),
            count,
            *h.rows,
        );
        config
            .add(crate::value::window::CONFIG_HEIGHT)
            .cast::<i32>()
            .write(height);
        config
            .add(crate::value::window::CONFIG_ROW)
            .cast::<f64>()
            .write((*state).row as f64);
        config
            .add(crate::value::window::CONFIG_HIDE)
            .cast::<bool>()
            .write(false);
        ptr::copy_nonoverlapping(
            config,
            scratch.cast::<u8>(),
            crate::value::window::CONFIG_SIZE,
        );
        crate::value::window::reovim_win_config_float(window, scratch, w);
        true
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Popup state, Native objects and output storage obey the original popupmenu contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty,)* host:*const Host) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
export!(reovim_pum_compute_size, () -> (), h, {compute_size(h)});
export!(reovim_pum_compute_vertical_placement, (size:i32,target:*mut c_void,cursor:i32,above:i32,below:i32,border:i32) -> (), h, {vertical(h,size,target,cursor,above,below,border)});
export!(reovim_pum_set_width_aligned, (width:i32,available:i32) -> bool, h, {aligned_width(h,width,available)});
export!(reovim_pum_compute_horizontal_placement, (target:*mut c_void,cursor:i32,border:i32) -> (), h, {horizontal(h,target,cursor,border)});
export!(reovim_pum_border_width, () -> i32, h, {border_width(h)});
export!(reovim_pum_align_order, (order:*mut i32) -> (), h, {align_order(h,order)});
export!(reovim_pum_get_item, (index:i32,kind:i32) -> *mut u8, h, {get_item(h,index,kind)});
export!(reovim_pum_user_attr_combine, (index:i32,kind:i32,attr:i32) -> i32, h, {user_attribute(h,index,kind,attr)});
export!(reovim_pum_check_clear, () -> (), h, {check_clear(h)});
export!(reovim_pum_undisplay, (immediate:bool) -> (), h, {undisplay(h,immediate)});
export!(reovim_pum_clear, () -> (), h, {(*h.state).first=0;});
export!(reovim_pum_visible, () -> bool, h, {(*h.state).visible});
export!(reovim_pum_drawn, () -> bool, h, {(*h.state).visible && !(*h.state).external});
export!(reovim_pum_invalidate, () -> (), h, {(*h.state).invalid=true;});
export!(reovim_pum_recompose, () -> (), h, {crate::compositor::reovim_ui_comp_compose_grid(h.grid,h.compositor)});
export!(reovim_pum_ext_select_item, (item:i32,insert:bool,finish:bool) -> (), h, {ext_select(h,item,insert,finish)});
export!(reovim_pum_get_height, () -> i32, h, {height(h)});

export!(reovim_pum_position_at_mouse, (width:i32) -> (), h, {position_at_mouse(h,width)});
export!(reovim_pum_select_mouse_pos, () -> (), h, {select_mouse(h)});
export!(reovim_pum_ui_flush, () -> (), h, {ui_flush(h)});

export!(reovim_pum_grid_puts_with_attrs, (col:i32,cells:i32,text:*const u8,length:i32,attrs:*const i32) -> (), h, {grid_puts_with_attrs(h,col,cells,text,length,attrs)});

export!(reovim_pum_set_event_info, (dictionary:*mut crate::value::Dict) -> (), h, {event_info(h,dictionary)});

export!(reovim_pum_compute_text_attrs, (text:*mut u8,kind:i32,user:i32) -> *mut i32, h, {text_attrs(h,text,kind,user)});

export!(reovim_pum_execute_menu, (menu:*mut crate::menu::ownership::Menu,mode:i32,eap:*mut c_void,saved:*mut c_void) -> (), h, {execute_menu(h,menu,mode,eap,saved)});

export!(reovim_pum_adjust_info_position, (window:*mut c_void,width:i32,scratch:*mut c_void) -> bool, h, {adjust_info(h,window,width,scratch)});

export!(reovim_pum_display, (array:*mut PopupItem,size:i32,selected:i32,changed:bool,start:i32,scratch:*mut c_void) -> (), h, {display(h,array,size,selected,changed,start,scratch)});

export!(reovim_pum_preview_set_text, (window:*mut c_void,info:*mut u8,line:*mut i32,max_width:*mut i32) -> (), h, {preview_text(h,window,info,line,max_width)});

export!(reovim_pum_set_info, (selected:i32,info:*mut u8,scratch:*mut c_void) -> *mut c_void, h, {set_info(h,selected,info,scratch)});

export!(reovim_pum_show_popupmenu, (menu:*mut crate::menu::ownership::Menu,eap:*mut c_void,saved:*mut c_void,config:*mut c_void) -> (), h, {show_menu(h,menu,eap,saved,config)});
export!(reovim_pum_make_popup, (path:*const u8,mouse:i32,eap:*mut c_void,saved:*mut c_void,config:*mut c_void) -> (), h, {make_popup(h,path,mouse,eap,saved,config)});

export!(reovim_pum_set_selected, (selected:i32,repeat:i32,scratch:*mut c_void) -> bool, h, {set_selected(h,selected,repeat,scratch)});

export!(reovim_pum_redraw, (config:*mut c_void) -> (), h, {redraw(h,config)});

pub(crate) unsafe fn redraw_with_scratch(h: *const Host) {
    unsafe { retired::redraw_with_host(h) }
}

impl Host {
    #[inline]
    pub(crate) unsafe fn validate_height(&self, a0: *mut c_void) {
        unsafe {
            let v = (*self.mouse).viewport;
            crate::cursor::viewport::reovim_validate_cheight(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_column(&self, a0: *mut c_void) {
        unsafe {
            let v = (*self.mouse).viewport;
            crate::cursor::viewport::reovim_validate_cursor_col(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn line_height(&self, a0: *mut c_void, a1: i32, a2: i32, a3: i32) -> i32 {
        unsafe {
            let v = (*self.mouse).viewport;
            crate::cursor::plines::reovim_plines_m_win(a0, a1, a2, a3, (*v).text)
        }
    }
}

pub(crate) mod retired;

#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn pum_float_position(
    grid: i64,
    win: i64,
    anchor: crate::decoration::ApiString,
    anchor_grid: i64,
    anchor_row: f64,
    anchor_col: f64,
    mouse_enabled: bool,
    zindex: i64,
    compindex: i64,
    screen_row: i64,
    screen_col: i64,
) {
    unsafe {
        crate::ui::retired::ui_call_win_float_pos(
            grid,
            win as i32,
            anchor,
            anchor_grid,
            anchor_row,
            anchor_col,
            mouse_enabled,
            zindex,
            compindex,
            screen_row,
            screen_col,
        );
    }
}
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn pum_buffer_set_lines(
    channel: u64,
    buffer: i32,
    start: i64,
    end: i64,
    strict: bool,
    replacement: crate::decoration::ApiArray,
    arena: *mut crate::ui::Arena,
    err: *mut crate::decoration::ApiError,
) {
    unsafe {
        crate::api::incoming::reovim_api_direct_nvim_buf_set_lines(
            channel,
            buffer,
            start,
            end,
            strict,
            replacement,
            arena.cast(),
            err,
        );
    }
}
