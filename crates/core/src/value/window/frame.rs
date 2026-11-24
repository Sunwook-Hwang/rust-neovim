//! Frame resizing and separator allocation preserve the editor's traversal order.
use super::*;
unsafe fn rows_available(h: &WindowHost) -> i64 {
    unsafe {
        i64::from(*h.rows())
            - *h.command_height()
            - i64::from(tabline_height(h) + global_stl_height(h))
    }
}
unsafe fn frame_set_size<const HEIGHT: bool>(h: &WindowHost, fr: *mut c_void, mut size: i32) {
    let height = HEIGHT;
    unsafe {
        let off = if height {
            crate::value::window::FRAME_HEIGHT
        } else {
            crate::value::window::FRAME_WIDTH
        };
        if load::<i32>(fr, off) == size {
            return;
        }
        let parent = load::<*mut c_void>(fr, crate::value::window::FRAME_PARENT);
        if parent.is_null() {
            if height && size > 0 {
                frame_new_height(h, fr, size, false, false, true)
            }
            return;
        }
        if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == if height { 1 } else { 2 } {
            size = size.max(frame_minimum::<HEIGHT>(h, parent, ptr::null_mut()));
            frame_set_size::<HEIGHT>(h, parent, size);
            return;
        }
        let (mut room, mut reserved, mut command_room) = (0, 0, 0);
        for run in 1..=2 {
            room = 0;
            reserved = 0;
            let mut child = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                let wp = load::<*mut c_void>(child, crate::value::window::FRAME_WIN);
                let actual = load::<i32>(child, off);
                if child != fr
                    && !wp.is_null()
                    && load::<i32>(
                        wp,
                        if height {
                            crate::value::window::WIN_FIXHEIGHT
                        } else {
                            super::WIN_FIXWIDTH
                        },
                    ) != 0
                {
                    reserved += actual
                }
                room += actual;
                if child != fr {
                    room -= frame_minimum::<HEIGHT>(h, child, ptr::null_mut())
                }
                child = load(child, crate::value::window::FRAME_NEXT);
            }
            if height {
                command_room = if load::<i32>(fr, crate::value::window::FRAME_WIDTH) != *h.columns()
                {
                    0
                } else {
                    let wp = lastwin_nofloating(h, ptr::null_mut());
                    (i64::from(*h.rows())
                        - *h.command_height()
                        - i64::from(global_stl_height(h))
                        - i64::from(
                            load::<i32>(wp, crate::value::window::WIN_ROW)
                                + load::<i32>(wp, crate::value::window::WIN_HEIGHT)
                                + load::<i32>(wp, crate::value::window::WIN_HSEP)
                                + load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT),
                        ))
                    .max(0) as i32
                };
            }
            if size <= room + command_room {
                break;
            }
            if run == 2
                || (height && load::<i32>(fr, crate::value::window::FRAME_WIDTH) == *h.columns())
                || (!height
                    && i64::from(load::<i32>(fr, crate::value::window::FRAME_HEIGHT))
                        >= rows_available(h))
            {
                size = room + command_room;
                break;
            }
            let minimum = if height {
                *h.min_height()
            } else {
                *super::MIN_WIDTH
            };
            frame_set_size::<HEIGHT>(
                h,
                parent,
                size + frame_minimum::<HEIGHT>(h, parent, usize::MAX as *mut c_void)
                    - minimum as i32
                    - 1,
            );
        }
        let mut take = size - load::<i32>(fr, off);
        if size > room + command_room - reserved {
            reserved = room + command_room - size
        }
        if take < 0
            && if height {
                room - load::<i32>(fr, off) <= reserved
            } else {
                room - load::<i32>(fr, off) < reserved
            }
        {
            reserved = 0
        }
        if height && take > 0 && command_room > 0 {
            command_room = command_room.min(take);
            take -= command_room;
            *field::<i32>(*h.topframe(), crate::value::window::FRAME_HEIGHT) += command_room;
        }
        if height {
            frame_new_height(h, fr, size, false, false, true)
        } else {
            frame_new_width(h, fr, size, false, false)
        }
        for run in 0..2 {
            let link = if run == 0 {
                crate::value::window::FRAME_NEXT
            } else {
                super::FRAME_PREV
            };
            let mut child = load::<*mut c_void>(fr, link);
            while !child.is_null() && take != 0 {
                let minimum = frame_minimum::<HEIGHT>(h, child, ptr::null_mut());
                let actual = load::<i32>(child, off);
                let wp = load::<*mut c_void>(child, crate::value::window::FRAME_WIN);
                let resized = if reserved > 0
                    && !wp.is_null()
                    && load::<i32>(
                        wp,
                        if height {
                            crate::value::window::WIN_FIXHEIGHT
                        } else {
                            super::WIN_FIXWIDTH
                        },
                    ) != 0
                {
                    if reserved >= actual {
                        reserved -= actual;
                        None
                    } else {
                        if actual - reserved > take {
                            reserved = actual - take
                        }
                        take -= actual - reserved;
                        let target = reserved;
                        reserved = 0;
                        Some(target)
                    }
                } else if actual - take < minimum {
                    take -= actual - minimum;
                    Some(minimum)
                } else {
                    let target = actual - take;
                    take = 0;
                    Some(target)
                };
                if let Some(target) = resized {
                    if height {
                        frame_new_height(h, child, target, false, false, true)
                    } else {
                        frame_new_width(h, child, target, false, false)
                    }
                }
                child = load(child, link);
            }
        }
    }
}
pub(super) unsafe fn frame_setheight(h: &WindowHost, fr: *mut c_void, height: i32) {
    unsafe { frame_set_size::<true>(h, fr, height) }
}
export!(reovim_frame_setheight,frame_setheight,(fr:*mut c_void,height:i32)->());
pub(super) unsafe fn frame_setwidth(h: &WindowHost, fr: *mut c_void, width: i32) {
    unsafe { frame_set_size::<false>(h, fr, width) }
}
export!(reovim_frame_setwidth,frame_setwidth,(fr:*mut c_void,width:i32)->());
unsafe fn win_setheight_win(h: &WindowHost, mut height: i32, win: *mut c_void) {
    unsafe {
        let minimum = if win == *h.current_win() {
            (*h.min_height()).max(1)
        } else {
            *h.min_height()
        };
        height =
            height.max(minimum as i32 + load::<i32>(win, crate::value::window::WIN_BAR_HEIGHT));
        if load::<bool>(win, crate::value::window::WIN_FLOATING) {
            *field::<i32>(win, super::WIN_CONFIG_HEIGHT) = height.max(1);
            configure_float_copy(h, win, field(win, crate::value::window::WIN_CONFIG));
            crate::value::window::eval_retired::reovim_window_redraw_level(win, super::UPDATE_VALID)
        } else {
            frame_setheight(
                h,
                load(win, crate::value::window::WIN_FRAME),
                height
                    + load::<i32>(win, crate::value::window::WIN_HSEP)
                    + load::<i32>(win, crate::value::window::WIN_STATUS_HEIGHT),
            );
            win_comp_pos(h);
            crate::value::window::frame::reovim_win_fix_scroll(true, h);
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            );
            *h.redraw_cmdline() = true
        }
    }
}
export!(reovim_win_setheight_win,win_setheight_win,(height:i32,win:*mut c_void)->());
unsafe fn win_setwidth_win(h: &WindowHost, mut width: i32, win: *mut c_void) {
    unsafe {
        width = if win == *h.current_win() {
            width.max(*super::MIN_WIDTH as i32).max(1)
        } else {
            width.max(0)
        };
        if load::<bool>(win, crate::value::window::WIN_FLOATING) {
            *field::<i32>(win, super::WIN_CONFIG_WIDTH) = width;
            configure_float_copy(h, win, field(win, crate::value::window::WIN_CONFIG));
            crate::value::window::eval_retired::reovim_window_redraw_level(
                win,
                crate::value::window::UPDATE_INVALID,
            )
        } else {
            frame_setwidth(
                h,
                load(win, crate::value::window::WIN_FRAME),
                width + load::<i32>(win, crate::value::window::WIN_VSEP),
            );
            win_comp_pos(h);
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            )
        }
    }
}
export!(reovim_win_setwidth_win,win_setwidth_win,(width:i32,win:*mut c_void)->());
pub(super) unsafe fn win_drag_status_line(h: &WindowHost, dragwin: *mut c_void, mut offset: i32) {
    unsafe {
        let mut fr = load::<*mut c_void>(dragwin, crate::value::window::WIN_FRAME);
        let mut current = fr;
        if fr != *h.topframe() {
            fr = load(fr, crate::value::window::FRAME_PARENT);
            if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) != 2 {
                current = fr;
                if fr != *h.topframe() {
                    fr = load(fr, crate::value::window::FRAME_PARENT)
                }
            }
        }
        while current != *h.topframe()
            && load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null()
        {
            if fr != *h.topframe() {
                fr = load(fr, crate::value::window::FRAME_PARENT)
            }
            current = fr;
            if fr != *h.topframe() {
                fr = load(fr, crate::value::window::FRAME_PARENT)
            }
        }
        let up = offset < 0;
        let mut room;
        if up {
            offset = -offset;
            if fr == current {
                room = load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
                    - frame_minheight(h, fr, ptr::null_mut())
            } else {
                room = 0;
                fr = load(fr, crate::value::window::FRAME_CHILD);
                loop {
                    room += load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
                        - frame_minheight(h, fr, ptr::null_mut());
                    if fr == current {
                        break;
                    }
                    fr = load(fr, crate::value::window::FRAME_NEXT)
                }
            }
            fr = load(current, crate::value::window::FRAME_NEXT);
        } else {
            room = *h.rows() - *h.cmdline_row();
            if !load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null() {
                room -= *h.command_height() as i32 + global_stl_height(h)
            } else if *retired::reovim_window_min_ch() > 0 {
                room -= 1
            }
            room = room.max(0);
            fr = load(current, crate::value::window::FRAME_NEXT);
            while !fr.is_null() {
                room += load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
                    - frame_minheight(h, fr, ptr::null_mut());
                fr = load(fr, crate::value::window::FRAME_NEXT)
            }
            fr = current;
        }
        offset = offset.min(room);
        if offset <= 0 {
            return;
        }
        if !fr.is_null() {
            frame_new_height(
                h,
                fr,
                load::<i32>(fr, crate::value::window::FRAME_HEIGHT) + offset,
                up,
                false,
                true,
            )
        }
        fr = if up {
            current
        } else {
            load(current, crate::value::window::FRAME_NEXT)
        };
        while !fr.is_null() && offset > 0 {
            let min = frame_minheight(h, fr, ptr::null_mut());
            let actual = load::<i32>(fr, crate::value::window::FRAME_HEIGHT);
            if actual - offset <= min {
                offset -= actual - min;
                frame_new_height(h, fr, min, !up, false, true)
            } else {
                frame_new_height(h, fr, actual - offset, !up, false, true);
                break;
            }
            fr = load(
                fr,
                if up {
                    super::FRAME_PREV
                } else {
                    crate::value::window::FRAME_NEXT
                },
            )
        }
        win_comp_pos(h);
        crate::value::window::frame::reovim_win_fix_scroll(true, h);
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            super::UPDATE_SOME,
        );
        h.showmode();
    }
}
export!(reovim_win_drag_status_line,win_drag_status_line,(dragwin:*mut c_void,offset:i32)->());
pub(super) unsafe fn win_drag_vsep_line(h: &WindowHost, dragwin: *mut c_void, mut offset: i32) {
    unsafe {
        let mut fr = load::<*mut c_void>(dragwin, crate::value::window::WIN_FRAME);
        if fr == *h.topframe() {
            return;
        }
        let mut current = fr;
        fr = load(fr, crate::value::window::FRAME_PARENT);
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) != 1 {
            if fr == *h.topframe() {
                return;
            }
            current = fr;
            fr = load(fr, crate::value::window::FRAME_PARENT)
        }
        while load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null() {
            if fr == *h.topframe() {
                break;
            }
            current = fr;
            fr = load(fr, crate::value::window::FRAME_PARENT);
            if fr != *h.topframe() {
                current = fr;
                fr = load(fr, crate::value::window::FRAME_PARENT)
            }
        }
        let left = offset < 0;
        let mut room = 0;
        if left {
            offset = -offset;
            fr = load(fr, crate::value::window::FRAME_CHILD);
            loop {
                room += load::<i32>(fr, crate::value::window::FRAME_WIDTH)
                    - frame_minwidth(h, fr, ptr::null_mut());
                if fr == current {
                    break;
                }
                fr = load(fr, crate::value::window::FRAME_NEXT)
            }
            fr = load(current, crate::value::window::FRAME_NEXT)
        } else {
            fr = load(current, crate::value::window::FRAME_NEXT);
            while !fr.is_null() {
                room += load::<i32>(fr, crate::value::window::FRAME_WIDTH)
                    - frame_minwidth(h, fr, ptr::null_mut());
                fr = load(fr, crate::value::window::FRAME_NEXT)
            }
            fr = current;
        }
        offset = offset.min(room);
        if offset <= 0 || fr.is_null() {
            return;
        }
        frame_new_width(
            h,
            fr,
            load::<i32>(fr, crate::value::window::FRAME_WIDTH) + offset,
            left,
            false,
        );
        fr = if left {
            current
        } else {
            load(current, crate::value::window::FRAME_NEXT)
        };
        while !fr.is_null() && offset > 0 {
            let min = frame_minwidth(h, fr, ptr::null_mut());
            let actual = load::<i32>(fr, crate::value::window::FRAME_WIDTH);
            if actual - offset <= min {
                offset -= actual - min;
                frame_new_width(h, fr, min, !left, false)
            } else {
                frame_new_width(h, fr, actual - offset, !left, false);
                break;
            }
            fr = load(
                fr,
                if left {
                    super::FRAME_PREV
                } else {
                    crate::value::window::FRAME_NEXT
                },
            )
        }
        win_comp_pos(h);
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_win_drag_vsep_line,win_drag_vsep_line,(dragwin:*mut c_void,offset:i32)->());
unsafe fn clear_clicks(h: &WindowHost, wp: *mut c_void, bar: bool) {
    unsafe {
        let (off, len) = if bar {
            (
                crate::value::window::WIN_BAR_CLICK,
                crate::value::window::WIN_BAR_CLICK_SIZE,
            )
        } else {
            (
                crate::value::window::WIN_STATUS_CLICK,
                crate::value::window::WIN_STATUS_CLICK_SIZE,
            )
        };
        let items = load::<*mut c_void>(wp, off);
        let count = load::<usize>(wp, len);
        h.clear_click(items, count);
        crate::allocation::xfree(items);
        *field::<usize>(wp, len) = 0;
        *field::<*mut c_void>(wp, off) = ptr::null_mut();
    }
}
unsafe fn win_remove_status_line(h: &WindowHost, wp: *mut c_void, separator: bool) {
    unsafe {
        *field::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT) = 0;
        if separator {
            *field::<i32>(wp, crate::value::window::WIN_HSEP) = 1
        } else {
            let off = if load::<bool>(wp, crate::value::window::WIN_FLOATING) {
                crate::value::window::WIN_VIEW_HEIGHT
            } else {
                crate::value::window::WIN_HEIGHT
            };
            win_new_height(h, wp, load::<i32>(wp, off) + 1)
        }
        h.comp_col();
        clear_clicks(h, wp, false)
    }
}
export!(reovim_win_remove_status_line,win_remove_status_line,(wp:*mut c_void,separator:bool)->());
unsafe fn find_horizontally_resizable_frame(h: &WindowHost, mut fr: *mut c_void) -> *mut c_void {
    unsafe {
        while load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
            <= frame_minheight(h, fr, ptr::null_mut())
        {
            if fr == *h.topframe() {
                return ptr::null_mut();
            }
            let parent = load::<*mut c_void>(fr, crate::value::window::FRAME_PARENT);
            let prev = load::<*mut c_void>(fr, super::FRAME_PREV);
            fr = if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 2 && !prev.is_null() {
                prev
            } else {
                parent
            };
        }
        fr
    }
}
export!(reovim_find_horizontally_resizable_frame,find_horizontally_resizable_frame,(fr:*mut c_void)->*mut c_void);
unsafe fn resize_frame_for_status(h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe {
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        let target = find_horizontally_resizable_frame(h, fr);
        if target.is_null() {
            h.error(5, ptr::null());
            return false;
        }
        if target != fr {
            frame_new_height(
                h,
                target,
                load::<i32>(target, crate::value::window::FRAME_HEIGHT) - 1,
                false,
                false,
                false,
            );
            frame_fix_height(h, wp);
            win_comp_pos(h);
        } else {
            win_new_height(h, wp, load::<i32>(wp, crate::value::window::WIN_HEIGHT) - 1)
        }
        true
    }
}
export!(reovim_resize_frame_for_status,resize_frame_for_status,(fr:*mut c_void)->bool);
unsafe fn resize_frame_for_winbar(h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe {
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        let target = find_horizontally_resizable_frame(h, fr);
        if target.is_null() || target == fr {
            h.error(5, ptr::null());
            return false;
        }
        frame_new_height(
            h,
            target,
            load::<i32>(target, crate::value::window::FRAME_HEIGHT) - 1,
            false,
            false,
            false,
        );
        win_new_height(h, wp, load::<i32>(wp, crate::value::window::WIN_HEIGHT) + 1);
        frame_fix_height(h, wp);
        win_comp_pos(h);
        true
    }
}
export!(reovim_resize_frame_for_winbar,resize_frame_for_winbar,(fr:*mut c_void)->bool);
unsafe fn last_status_rec(h: &WindowHost, fr: *mut c_void, status: bool, global: bool) {
    unsafe {
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            if is_bottom_win(h, wp) {
                let old = load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT);
                if old != 0 && (!status || global) {
                    win_remove_status_line(h, wp, false)
                } else if old == 0 && !global && status {
                    *field::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT) = 1;
                    if !resize_frame_for_status(h, fr) {
                        return;
                    }
                    h.comp_col();
                }
                let height = load::<i32>(wp, crate::value::window::WIN_HEIGHT);
                if (height - load::<i32>(wp, super::WIN_PREV_HEIGHT)).abs() == 1 {
                    *field::<i32>(wp, super::WIN_PREV_HEIGHT) = height
                }
            } else if load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT) != 0 && global {
                win_remove_status_line(h, wp, true)
            } else if load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT) == 0 && !global {
                *field::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT) = 1;
                *field::<i32>(wp, crate::value::window::WIN_HSEP) = 0;
                h.comp_col();
            }
        } else {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                last_status_rec(h, child, status, global);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        }
    }
}
export!(reovim_last_status_rec,last_status_rec,(fr:*mut c_void,status:bool,global:bool)->());
unsafe fn last_status(h: &WindowHost, more: bool) {
    unsafe {
        last_status_rec(
            h,
            *h.topframe(),
            last_stl_height(h, more) > 0,
            global_stl_height(h) > 0,
        );
        win_float_anchor_laststatus(h);
    }
}
export!(reovim_last_status,last_status,(more:bool)->());
unsafe fn set_winbar_win(h: &WindowHost, wp: *mut c_void, room: bool, valid: bool) -> i32 {
    unsafe {
        let local = load::<*mut u8>(wp, crate::value::window::WIN_LOCALBAR);
        let bar = i32::from(if load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            *local != 0
        } else {
            **h.winbar() != 0 || *local != 0
        });
        if load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT) != bar {
            if bar == 1 && load::<i32>(wp, crate::value::window::WIN_VIEW_HEIGHT) <= 1 {
                if load::<bool>(wp, crate::value::window::WIN_FLOATING) {
                    h.error(5, ptr::null());
                    return super::NOTDONE;
                } else if !room
                    || !resize_frame_for_winbar(h, load(wp, crate::value::window::WIN_FRAME))
                {
                    return 0;
                }
            }
            *field::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT) = bar;
            crate::value::window::frame::reovim_win_set_inner_size(wp, valid, h);
            if bar == 0 {
                clear_clicks(h, wp, true)
            }
        }
        1
    }
}
export!(reovim_set_winbar_win,set_winbar_win,(wp:*mut c_void,room:bool,valid:bool)->i32);
unsafe fn set_winbar(h: &WindowHost, room: bool) {
    unsafe {
        let mut wp = *h.first_win();
        while !wp.is_null() {
            if set_winbar_win(h, wp, room, true) == 0 {
                break;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
    }
}
export!(reovim_set_winbar,set_winbar,(room:bool)->());
unsafe fn win_append(h: &WindowHost, after: *mut c_void, wp: *mut c_void, tp: *mut c_void) {
    unsafe {
        let first = if tp.is_null() {
            h.first_win()
        } else {
            field(tp, crate::value::window::TAB_FIRST)
        };
        let last = if tp.is_null() {
            h.last_win()
        } else {
            field(tp, super::TAB_LAST)
        };
        let before = if after.is_null() {
            *first
        } else {
            load(after, crate::value::window::WIN_NEXT)
        };
        *field::<*mut c_void>(wp, crate::value::window::WIN_NEXT) = before;
        *field::<*mut c_void>(wp, crate::value::window::WIN_PREV) = after;
        if after.is_null() {
            *first = wp
        } else {
            *field::<*mut c_void>(after, crate::value::window::WIN_NEXT) = wp
        }
        if before.is_null() {
            *last = wp
        } else {
            *field::<*mut c_void>(before, crate::value::window::WIN_PREV) = wp
        }
    }
}
export!(reovim_win_append,win_append,(after:*mut c_void,wp:*mut c_void,tp:*mut c_void)->());
unsafe fn win_remove(h: &WindowHost, wp: *mut c_void, tp: *mut c_void) {
    unsafe {
        let prev = load::<*mut c_void>(wp, crate::value::window::WIN_PREV);
        let next = load::<*mut c_void>(wp, crate::value::window::WIN_NEXT);
        if !prev.is_null() {
            *field::<*mut c_void>(prev, crate::value::window::WIN_NEXT) = next
        } else if tp.is_null() {
            *h.first_win() = next;
            *field::<*mut c_void>(*h.current_tab(), crate::value::window::TAB_FIRST) = next
        } else {
            *field::<*mut c_void>(tp, crate::value::window::TAB_FIRST) = next
        }
        if !next.is_null() {
            *field::<*mut c_void>(next, crate::value::window::WIN_PREV) = prev
        } else if tp.is_null() {
            *h.last_win() = prev;
            *field::<*mut c_void>(*h.current_tab(), super::TAB_LAST) = prev
        } else {
            *field::<*mut c_void>(tp, super::TAB_LAST) = prev
        }
    }
}
export!(reovim_win_remove,win_remove,(wp:*mut c_void,tp:*mut c_void)->());
unsafe fn frame_flatten(h: &WindowHost, fr: *mut c_void) {
    unsafe {
        if !load::<*mut c_void>(fr, crate::value::window::FRAME_NEXT).is_null()
            || !load::<*mut c_void>(fr, super::FRAME_PREV).is_null()
        {
            return;
        }
        let parent = load::<*mut c_void>(fr, crate::value::window::FRAME_PARENT);
        let child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        *field::<u8>(parent, crate::value::window::FRAME_LAYOUT) =
            load(fr, crate::value::window::FRAME_LAYOUT);
        *field::<*mut c_void>(parent, crate::value::window::FRAME_CHILD) = child;
        let mut node = child;
        while !node.is_null() {
            *field::<*mut c_void>(node, crate::value::window::FRAME_PARENT) = parent;
            node = load(node, crate::value::window::FRAME_NEXT)
        }
        *field::<*mut c_void>(parent, crate::value::window::FRAME_WIN) = wp;
        if !wp.is_null() {
            *field::<*mut c_void>(wp, crate::value::window::WIN_FRAME) = parent
        }
        if load::<*mut c_void>(*h.topframe(), crate::value::window::FRAME_CHILD) == fr {
            *field::<*mut c_void>(*h.topframe(), crate::value::window::FRAME_CHILD) = parent
        }
        crate::allocation::xfree(fr);
        let grand = load::<*mut c_void>(parent, crate::value::window::FRAME_PARENT);
        if !grand.is_null()
            && load::<u8>(grand, crate::value::window::FRAME_LAYOUT)
                == load::<u8>(parent, crate::value::window::FRAME_LAYOUT)
        {
            let children = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
            if load::<*mut c_void>(grand, crate::value::window::FRAME_CHILD) == parent {
                *field::<*mut c_void>(grand, crate::value::window::FRAME_CHILD) = children
            }
            let prev = load::<*mut c_void>(parent, super::FRAME_PREV);
            let next = load::<*mut c_void>(parent, crate::value::window::FRAME_NEXT);
            *field::<*mut c_void>(children, super::FRAME_PREV) = prev;
            if !prev.is_null() {
                *field::<*mut c_void>(prev, crate::value::window::FRAME_NEXT) = children
            }
            node = children;
            loop {
                *field::<*mut c_void>(node, crate::value::window::FRAME_PARENT) = grand;
                let sibling = load::<*mut c_void>(node, crate::value::window::FRAME_NEXT);
                if sibling.is_null() {
                    *field::<*mut c_void>(node, crate::value::window::FRAME_NEXT) = next;
                    if !next.is_null() {
                        *field::<*mut c_void>(next, super::FRAME_PREV) = node
                    }
                    break;
                }
                node = sibling
            }
            if load::<*mut c_void>(*h.topframe(), crate::value::window::FRAME_CHILD) == parent {
                *field::<*mut c_void>(*h.topframe(), crate::value::window::FRAME_CHILD) = grand
            }
            crate::allocation::xfree(parent);
        }
    }
}
export!(reovim_frame_flatten,frame_flatten,(fr:*mut c_void)->());
unsafe fn get_maximum_wincount(h: &WindowHost, fr: *mut c_void, mut height: i32) -> i32 {
    unsafe {
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) != 2 {
            return height
                / (*h.min_height() as i32
                    + 1
                    + load::<i32>(frame2win(h, fr), crate::value::window::WIN_BAR_HEIGHT));
        }
        if global_winbar_height(h) != 0 {
            return height / (*h.min_height() as i32 + 2);
        }
        let mut count = 0;
        let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        while !child.is_null() {
            let wp = frame2win(h, child);
            let needed = *h.min_height()
                + 1
                + i64::from(load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT));
            if i64::from(height) < needed {
                break;
            }
            height -=
                *h.min_height() as i32 + 1 + load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT);
            count += 1;
            child = load(child, crate::value::window::FRAME_NEXT)
        }
        count + height / (*h.min_height() as i32 + 1)
    }
}
export!(reovim_get_maximum_wincount,get_maximum_wincount,(fr:*mut c_void,height:i32)->i32);
unsafe fn valid_tabpage_win(h: &WindowHost, target: *mut c_void) -> i32 {
    unsafe {
        let mut tp = *h.first_tab();
        while !tp.is_null() {
            if tp == target {
                let mut wp = first(h, tp);
                while !wp.is_null() {
                    if crate::value::window::frame::reovim_win_valid_any_tab(wp, h) {
                        return 1;
                    }
                    wp = load(wp, crate::value::window::WIN_NEXT)
                }
                return 0;
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
        0
    }
}
export!(reovim_valid_tabpage_win,valid_tabpage_win,(target:*mut c_void)->i32);
unsafe fn check_lnums_both(h: &WindowHost, current: bool, nested: bool) {
    use crate::value::mbyte::Position;
    unsafe {
        let mut tp = *h.first_tab();
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                if (current || wp != *h.current_win())
                    && load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) == *h.current_buf()
                {
                    let cursor = field::<Position>(wp, h.win_cursor());
                    let top = field::<i32>(wp, crate::value::window::WIN_TOPLINE);
                    let lines = load::<i32>(*h.current_buf(), crate::value::window::BUF_LINES);
                    if !nested {
                        *field::<Position>(wp, super::WIN_SAVED_CURSOR) = *cursor;
                        *field::<i32>(wp, super::WIN_SAVED_TOPLINE) = *top
                    }
                    let adjust = (*cursor).line > lines;
                    if adjust {
                        (*cursor).line = lines
                    }
                    if adjust || !nested {
                        *field::<Position>(wp, super::WIN_CORRECTED_CURSOR) = *cursor
                    }
                    let adjust = *top > lines;
                    if adjust {
                        *top = lines
                    }
                    if adjust || !nested {
                        *field::<i32>(wp, super::WIN_CORRECTED_TOPLINE) = *top
                    }
                }
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
    }
}
export!(reovim_check_lnums_both,check_lnums_both,(current:bool,nested:bool)->());
unsafe fn reset_lnums(h: &WindowHost) {
    use crate::value::mbyte::Position;
    unsafe {
        let mut tp = *h.first_tab();
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                if load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) == *h.current_buf() {
                    let corrected = load::<Position>(wp, super::WIN_CORRECTED_CURSOR);
                    let cursor = load::<Position>(wp, h.win_cursor());
                    let saved = load::<Position>(wp, super::WIN_SAVED_CURSOR);
                    if (corrected.line, corrected.col, corrected.extra)
                        == (cursor.line, cursor.col, cursor.extra)
                        && saved.line != 0
                    {
                        *field::<Position>(wp, h.win_cursor()) = saved
                    }
                    let top = load::<i32>(wp, super::WIN_SAVED_TOPLINE);
                    if load::<i32>(wp, super::WIN_CORRECTED_TOPLINE)
                        == load::<i32>(wp, crate::value::window::WIN_TOPLINE)
                        && top != 0
                    {
                        *field::<i32>(wp, crate::value::window::WIN_TOPLINE) = top
                    }
                    if top
                        > load::<i32>(
                            load(wp, crate::value::window::WIN_BUFFER),
                            crate::value::window::BUF_LINES,
                        )
                    {
                        *field::<i32>(wp, crate::value::window::WIN_VALID) &= !0x80
                    }
                }
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
    }
}
export!(reovim_reset_lnums,reset_lnums,()->());

unsafe fn alt_tabpage(h: &WindowHost) -> *mut c_void {
    unsafe {
        if *super::TABCLOSE_FLAGS & super::TABCLOSE_USELAST != 0
            && valid_tabpage(h, *h.lastused_tab())
        {
            return *h.lastused_tab();
        }
        let next = load::<*mut c_void>(*h.current_tab(), crate::value::window::TAB_NEXT);
        if !next.is_null()
            && (*super::TABCLOSE_FLAGS & super::TABCLOSE_LEFT == 0
                || *h.current_tab() == *h.first_tab())
        {
            return next;
        }
        let mut tab = *h.first_tab();
        while load::<*mut c_void>(tab, crate::value::window::TAB_NEXT) != *h.current_tab() {
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
        tab
    }
}
export!(reovim_alt_tabpage,alt_tabpage,()->*mut c_void);

unsafe fn win_altframe(h: &WindowHost, win: *mut c_void, tab: *mut c_void) -> *mut c_void {
    unsafe {
        if one_window(h, win, tab) {
            return load(
                load(alt_tabpage(h), crate::value::window::TAB_CURRENT),
                crate::value::window::WIN_FRAME,
            );
        }
        let frame = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        let previous = load::<*mut c_void>(frame, super::FRAME_PREV);
        let next = load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT);
        if previous.is_null() {
            return next;
        }
        if next.is_null() {
            return previous;
        }
        let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
        let row = !parent.is_null() && load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 1;
        let column =
            !parent.is_null() && load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 2;
        let (target, other) = if (column && *h.split_below() != 0) || (row && *h.split_right() != 0)
        {
            (previous, next)
        } else {
            (next, previous)
        };
        let swap = if row {
            fixed_frame::<false>(target) && !fixed_frame::<false>(other)
        } else {
            fixed_frame::<true>(target) && !fixed_frame::<true>(other)
        };
        if swap { other } else { target }
    }
}
export!(reovim_win_altframe,win_altframe,(win:*mut c_void,tab:*mut c_void)->*mut c_void);

unsafe fn winframe_find_altwin(
    h: &WindowHost,
    win: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
    alternate: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        if one_window(h, win, tab) {
            return ptr::null_mut();
        }
        let closed = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        let parent = load::<*mut c_void>(closed, crate::value::window::FRAME_PARENT);
        let height = load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 2;
        let fixed = if height {
            crate::value::window::WIN_FIXHEIGHT
        } else {
            super::WIN_FIXWIDTH
        };
        let mut target = win_altframe(h, win, tab);
        let mut window = frame2win(h, target);
        let target_window = load::<*mut c_void>(target, crate::value::window::FRAME_WIN);
        if !target_window.is_null() && load::<i32>(target_window, fixed) != 0 {
            let mut previous = load::<*mut c_void>(closed, super::FRAME_PREV);
            let mut next = load::<*mut c_void>(closed, crate::value::window::FRAME_NEXT);
            while !previous.is_null() || !next.is_null() {
                if !previous.is_null() {
                    let reserved = if height {
                        fixed_frame::<true>(previous)
                    } else {
                        fixed_frame::<false>(previous)
                    };
                    if !reserved {
                        target = previous;
                        window = frame2win(h, target);
                        break;
                    }
                    previous = load(previous, super::FRAME_PREV);
                }
                if !next.is_null() {
                    let candidate = load::<*mut c_void>(next, crate::value::window::FRAME_WIN);
                    if !candidate.is_null() && load::<i32>(candidate, fixed) == 0 {
                        target = next;
                        window = candidate;
                        break;
                    }
                    next = load(next, crate::value::window::FRAME_NEXT);
                }
            }
        }
        *direction = if height {
            i32::from(b'v')
        } else {
            i32::from(b'h')
        };
        if !alternate.is_null() {
            *alternate = target;
        }
        window
    }
}
export!(reovim_winframe_find_altwin,winframe_find_altwin,(win:*mut c_void,direction:*mut i32,tab:*mut c_void,alternate:*mut *mut c_void)->*mut c_void);

unsafe fn winframe_remove(
    h: &WindowHost,
    win: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
    unflattened: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        let mut alternate = ptr::null_mut();
        let window = winframe_find_altwin(h, win, direction, tab, &mut alternate);
        if window.is_null() {
            return window;
        }
        let closed = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        let parent = load::<*mut c_void>(closed, crate::value::window::FRAME_PARENT);
        let lock = retired::reovim_window_frame_lock();
        *lock += 1;
        let top_left = frame2win(h, parent);
        let mut row = load::<i32>(top_left, crate::value::window::WIN_ROW);
        let mut col = load::<i32>(top_left, crate::value::window::WIN_COL);
        let previous = load::<*mut c_void>(closed, super::FRAME_PREV);
        if load::<i32>(win, crate::value::window::WIN_VSEP) == 0
            && load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 1
            && !previous.is_null()
        {
            frame_set_vsep(h, previous, false);
        }
        frame_remove(h, closed);
        let next = load::<*mut c_void>(closed, crate::value::window::FRAME_NEXT);
        if *direction == i32::from(b'v') {
            frame_new_height(
                h,
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_HEIGHT)
                    + load::<i32>(closed, crate::value::window::FRAME_HEIGHT),
                alternate == next,
                false,
                false,
            );
        } else {
            frame_new_width(
                h,
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_WIDTH)
                    + load::<i32>(closed, crate::value::window::FRAME_WIDTH),
                alternate == next,
                false,
            );
        }
        if alternate != previous {
            frame_comp_pos(h, parent, &mut row, &mut col);
        }
        if unflattened.is_null() {
            frame_flatten(h, alternate);
        } else {
            *unflattened = alternate;
        }
        *lock -= 1;
        window
    }
}
export!(reovim_winframe_remove,winframe_remove,(win:*mut c_void,direction:*mut i32,tab:*mut c_void,unflattened:*mut *mut c_void)->*mut c_void);

unsafe fn winframe_restore(
    h: &WindowHost,
    win: *mut c_void,
    direction: i32,
    alternate: *mut c_void,
) {
    unsafe {
        let frame = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        let previous = load::<*mut c_void>(frame, super::FRAME_PREV);
        let next = load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT);
        let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
        if !previous.is_null() {
            frame_append(h, previous, frame);
        } else {
            frame_insert(h, next, frame);
        }
        let layout = load::<u8>(parent, crate::value::window::FRAME_LAYOUT);
        if load::<i32>(win, crate::value::window::WIN_VSEP) == 0
            && layout == 1
            && !previous.is_null()
        {
            frame_set_vsep(h, previous, true);
        }
        if layout == 2 && !previous.is_null() {
            let global = global_stl_height(h);
            if global == 0 && load::<i32>(win, crate::value::window::WIN_STATUS_HEIGHT) == 0 {
                frame_add_statusline(h, previous);
            } else if global > 0 && load::<i32>(win, crate::value::window::WIN_HSEP) == 0 {
                frame_add_hsep(h, previous);
            }
        }
        if direction == i32::from(b'v') {
            frame_new_height(
                h,
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_HEIGHT)
                    - load::<i32>(frame, crate::value::window::FRAME_HEIGHT),
                alternate == next,
                false,
                false,
            );
        } else if direction == i32::from(b'h') {
            frame_new_width(
                h,
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_WIDTH)
                    - load::<i32>(frame, crate::value::window::FRAME_WIDTH),
                alternate == next,
                false,
            );
        }
        if alternate != previous {
            let top_left = frame2win(h, parent);
            let mut row = load::<i32>(top_left, crate::value::window::WIN_ROW);
            let mut col = load::<i32>(top_left, crate::value::window::WIN_COL);
            frame_comp_pos(h, parent, &mut row, &mut col);
        }
    }
}
export!(reovim_winframe_restore,winframe_restore,(win:*mut c_void,direction:i32,alternate:*mut c_void)->());

unsafe fn neighbor_frame<const VERTICAL: bool>(
    h: &WindowHost,
    tab: *mut c_void,
    window: *mut c_void,
    backward: bool,
    mut count: i32,
) -> *mut c_void {
    unsafe {
        let mut found = load::<*mut c_void>(window, crate::value::window::WIN_FRAME);
        if load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let previous = *h.prev_win();
            return if tabpage_win_valid(h, *h.current_tab(), previous)
                && !load::<bool>(previous, crate::value::window::WIN_FLOATING)
            {
                previous
            } else {
                *h.first_win()
            };
        }
        let top = load::<*mut c_void>(tab, crate::value::window::TAB_FRAME);
        let axis = if VERTICAL { 2 } else { 1 };
        while count != 0 {
            count = count.wrapping_sub(1);
            let mut frame = found;
            let mut neighbor;
            loop {
                if frame == top {
                    return if found.is_null() {
                        ptr::null_mut()
                    } else {
                        load(found, crate::value::window::FRAME_WIN)
                    };
                }
                neighbor = load::<*mut c_void>(
                    frame,
                    if backward {
                        super::FRAME_PREV
                    } else {
                        crate::value::window::FRAME_NEXT
                    },
                );
                let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
                if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == axis
                    && !neighbor.is_null()
                {
                    break;
                }
                frame = parent;
            }
            loop {
                let layout = load::<u8>(neighbor, crate::value::window::FRAME_LAYOUT);
                if layout == 0 {
                    found = neighbor;
                    break;
                }
                frame = load(neighbor, crate::value::window::FRAME_CHILD);
                if layout != axis {
                    let (position, size, cursor) = if VERTICAL {
                        (
                            crate::value::window::WIN_COL,
                            crate::value::window::FRAME_WIDTH,
                            crate::value::window::WIN_WCOL,
                        )
                    } else {
                        (
                            crate::value::window::WIN_ROW,
                            crate::value::window::FRAME_HEIGHT,
                            crate::value::window::WIN_WROW,
                        )
                    };
                    while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null()
                        && load::<i32>(frame2win(h, frame), position) + load::<i32>(frame, size)
                            <= load::<i32>(window, position) + load::<i32>(window, cursor)
                    {
                        frame = load(frame, crate::value::window::FRAME_NEXT);
                    }
                }
                if layout == axis && backward {
                    while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                        frame = load(frame, crate::value::window::FRAME_NEXT);
                    }
                }
                neighbor = frame;
            }
        }
        if found.is_null() {
            ptr::null_mut()
        } else {
            load(found, crate::value::window::FRAME_WIN)
        }
    }
}
unsafe fn win_vert_neighbor(
    h: &WindowHost,
    tab: *mut c_void,
    window: *mut c_void,
    backward: bool,
    count: i32,
) -> *mut c_void {
    unsafe { neighbor_frame::<true>(h, tab, window, backward, count) }
}
unsafe fn win_horz_neighbor(
    h: &WindowHost,
    tab: *mut c_void,
    window: *mut c_void,
    backward: bool,
    count: i32,
) -> *mut c_void {
    unsafe { neighbor_frame::<false>(h, tab, window, backward, count) }
}
export!(reovim_win_vert_neighbor,win_vert_neighbor,(tab:*mut c_void,window:*mut c_void,backward:bool,count:i32)->*mut c_void);
export!(reovim_win_horz_neighbor,win_horz_neighbor,(tab:*mut c_void,window:*mut c_void,backward:bool,count:i32)->*mut c_void);
unsafe fn win_goto_ver(h: &WindowHost, backward: bool, count: i32) {
    unsafe {
        let window = win_vert_neighbor(h, *h.current_tab(), *h.current_win(), backward, count);
        if !window.is_null() {
            crate::value::window::frame::reovim_win_goto(window, h);
        }
    }
}
unsafe fn win_goto_hor(h: &WindowHost, backward: bool, count: i32) {
    unsafe {
        let window = win_horz_neighbor(h, *h.current_tab(), *h.current_win(), backward, count);
        if !window.is_null() {
            crate::value::window::frame::reovim_win_goto(window, h);
        }
    }
}
export!(reovim_win_goto_ver,win_goto_ver,(backward:bool,count:i32)->());
export!(reovim_win_goto_hor,win_goto_hor,(backward:bool,count:i32)->());

unsafe fn win_init_size(h: &WindowHost) {
    unsafe {
        let window = *h.first_win();
        let height = rows_available(h) as i32;
        *field::<i32>(window, crate::value::window::WIN_HEIGHT) = height;
        *field::<i32>(window, super::WIN_PREV_HEIGHT) = height;
        *field::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) =
            height - load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT);
        *field::<i32>(window, super::WIN_OUTER_HEIGHT) = height;
        *field::<i32>(window, crate::value::window::WIN_ROW_OFFSET) =
            load(window, crate::value::window::WIN_BAR_HEIGHT);
        *field::<i32>(*h.topframe(), crate::value::window::FRAME_HEIGHT) = height;
        *field::<i32>(window, crate::value::window::WIN_WIDTH) = *h.columns();
        *field::<i32>(window, crate::value::window::WIN_VIEW_WIDTH) = *h.columns();
        *field::<i32>(window, super::WIN_OUTER_WIDTH) = *h.columns();
        *field::<i32>(*h.topframe(), crate::value::window::FRAME_WIDTH) = *h.columns();
    }
}
export!(reovim_win_init_size,win_init_size,()->());
unsafe fn win_new_screen_rows(h: &WindowHost) {
    unsafe {
        if (*h.first_win()).is_null() {
            return;
        }
        let height = (rows_available(h) as i32).max(frame_minimum::<true>(
            h,
            *h.topframe(),
            ptr::null_mut(),
        ));
        frame_new_height(h, *h.topframe(), height, false, true, false);
        if !frame_check_height(h, *h.topframe(), height) {
            frame_new_height(h, *h.topframe(), height, false, false, false);
        }
        win_comp_pos(h);
        win_reconfig_floats(h);
        h.compute_cmdrow();
        *field::<i64>(*h.current_tab(), super::TAB_CH_USED) = *h.command_height();
        if !*super::SKIP_SCROLL_FIX {
            crate::value::window::frame::reovim_win_fix_scroll(true, h);
        }
    }
}
export!(reovim_win_new_screen_rows,win_new_screen_rows,()->());
unsafe fn win_new_screen_cols(h: &WindowHost) {
    unsafe {
        if (*h.first_win()).is_null() {
            return;
        }
        frame_new_width(h, *h.topframe(), *h.columns(), false, true);
        if !frame_check_width(h, *h.topframe(), *h.columns()) {
            frame_new_width(h, *h.topframe(), *h.columns(), false, false);
        }
        win_comp_pos(h);
        win_reconfig_floats(h);
    }
}
export!(reovim_win_new_screen_cols,win_new_screen_cols,()->());
unsafe fn tabpage_move(h: &WindowHost, nr: i32) {
    unsafe {
        let current = *h.current_tab();
        if load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null()
            || *h.tab_move_disallowed() != 0
        {
            return;
        }
        let mut target = *h.first_tab();
        let mut n = 1;
        while !load::<*mut c_void>(target, crate::value::window::TAB_NEXT).is_null() && n < nr {
            target = load(target, crate::value::window::TAB_NEXT);
            n += 1;
        }
        let target_next = load::<*mut c_void>(target, crate::value::window::TAB_NEXT);
        if target == current || (nr > 0 && !target_next.is_null() && target_next == current) {
            return;
        }
        if current == *h.first_tab() {
            *h.first_tab() = load(current, crate::value::window::TAB_NEXT);
        } else {
            let mut previous = *h.first_tab();
            while !previous.is_null()
                && load::<*mut c_void>(previous, crate::value::window::TAB_NEXT) != current
            {
                previous = load(previous, crate::value::window::TAB_NEXT);
            }
            if previous.is_null() {
                return;
            }
            *field::<*mut c_void>(previous, crate::value::window::TAB_NEXT) =
                load(current, crate::value::window::TAB_NEXT);
        }
        if nr <= 0 {
            *field::<*mut c_void>(current, crate::value::window::TAB_NEXT) = *h.first_tab();
            *h.first_tab() = current;
        } else {
            *field::<*mut c_void>(current, crate::value::window::TAB_NEXT) =
                load(target, crate::value::window::TAB_NEXT);
            *field::<*mut c_void>(target, crate::value::window::TAB_NEXT) = current;
        }
        *h.redraw_tabline() = true;
    }
}
export!(reovim_tabpage_move,tabpage_move,(nr:i32)->());
unsafe fn win_fdccol_count(h: &WindowHost, window: *mut c_void) -> i32 {
    unsafe {
        let column = load::<*const u8>(window, crate::value::window::WIN_FOLDCOLUMN);
        let bytes = CStr::from_ptr(column.cast()).to_bytes();
        if bytes.starts_with(b"auto") {
            let requested = if *column.add(4) == b':' {
                i32::from(*column.add(5)) - i32::from(b'0')
            } else {
                1
            };
            requested.min(h.deepest_nesting(window))
        } else {
            i32::from(*column) - i32::from(b'0')
        }
    }
}
export!(reovim_win_fdccol_count,win_fdccol_count,(window:*mut c_void)->i32);
unsafe fn snapshot_windows_scroll_size(h: &WindowHost) {
    unsafe {
        let mut window = first(h, *h.current_tab());
        while !window.is_null() {
            for (destination, source) in [
                (super::WIN_LAST_TOPLINE, crate::value::window::WIN_TOPLINE),
                (super::WIN_LAST_TOPFILL, crate::value::window::WIN_TOPFILL),
                (super::WIN_LAST_LEFTCOL, crate::value::window::WIN_LEFTCOL),
                (super::WIN_LAST_SKIPCOL, crate::value::window::WIN_SKIPCOL),
                (super::WIN_LAST_WIDTH, crate::value::window::WIN_WIDTH),
                (super::WIN_LAST_HEIGHT, crate::value::window::WIN_HEIGHT),
            ] {
                *field::<i32>(window, destination) = load(window, source);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
export!(reovim_snapshot_windows_scroll_size,snapshot_windows_scroll_size,()->());

unsafe fn make_win_info_dict(
    h: &WindowHost,
    width: i32,
    height: i32,
    topline: i32,
    topfill: i32,
    leftcol: i32,
    skipcol: i32,
) -> *mut Dict {
    unsafe {
        let dictionary = reovim_tv_dict_alloc(h.values());
        (*dictionary).refs = 1;
        for (key, value) in [
            (c"width", width),
            (c"height", height),
            (c"topline", topline),
            (c"topfill", topfill),
            (c"leftcol", leftcol),
            (c"skipcol", skipcol),
        ] {
            let number = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload {
                    number: i64::from(value),
                },
            };
            if reovim_tv_dict_add_tv(
                h.values(),
                dictionary,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                &number,
            ) == 0
            {
                reovim_tv_dict_unref(h.values(), dictionary);
                return ptr::null_mut();
            }
        }
        dictionary
    }
}
export!(reovim_make_win_info_dict,make_win_info_dict,(width:i32,height:i32,topline:i32,topfill:i32,leftcol:i32,skipcol:i32)->*mut Dict);
unsafe fn check_window_scroll_resize(
    h: &WindowHost,
    size_count: *mut i32,
    first_scroll: *mut *mut c_void,
    first_size: *mut *mut c_void,
    windows: *mut List,
    event: *mut Dict,
) {
    unsafe {
        let fields = [
            (crate::value::window::WIN_WIDTH, super::WIN_LAST_WIDTH),
            (crate::value::window::WIN_HEIGHT, super::WIN_LAST_HEIGHT),
            (crate::value::window::WIN_TOPLINE, super::WIN_LAST_TOPLINE),
            (crate::value::window::WIN_TOPFILL, super::WIN_LAST_TOPFILL),
            (crate::value::window::WIN_LEFTCOL, super::WIN_LAST_LEFTCOL),
            (crate::value::window::WIN_SKIPCOL, super::WIN_LAST_SKIPCOL),
        ];
        let mut totals = [0i32; 6];
        let mut window = first(h, *h.current_tab());
        while !window.is_null() {
            if load::<bool>(window, crate::value::window::WIN_FLOATING)
                && load::<i32>(window, super::WIN_LAST_TOPLINE) == 0
            {
                for (source, destination) in fields {
                    *field::<i32>(window, destination) = load(window, source);
                }
                window = load(window, crate::value::window::WIN_NEXT);
                continue;
            }
            let ignored_scroll = eval_retired::reovim_window_event_ignored(window, false);
            let size_changed = !eval_retired::reovim_window_event_ignored(window, true)
                && (load::<i32>(window, super::WIN_LAST_WIDTH)
                    != load::<i32>(window, crate::value::window::WIN_WIDTH)
                    || load::<i32>(window, super::WIN_LAST_HEIGHT)
                        != load::<i32>(window, crate::value::window::WIN_HEIGHT));
            if size_changed {
                if !windows.is_null() {
                    reovim_tv_list_append_number(
                        h.values(),
                        windows,
                        i64::from(load::<i32>(window, crate::value::window::WIN_HANDLE)),
                    );
                } else if !size_count.is_null() {
                    *size_count += 1;
                    if (*first_size).is_null() {
                        *first_size = window;
                    }
                    if (*first_scroll).is_null() && !ignored_scroll {
                        *first_scroll = window;
                    }
                }
            }
            let scroll_changed = !ignored_scroll
                && fields[2..].iter().any(|&(source, previous)| {
                    load::<i32>(window, source) != load::<i32>(window, previous)
                });
            if scroll_changed && !first_scroll.is_null() && (*first_scroll).is_null() {
                *first_scroll = window;
            }
            if (size_changed || scroll_changed) && !event.is_null() {
                let delta = fields.map(|(source, previous)| {
                    load::<i32>(window, source) - load::<i32>(window, previous)
                });
                let dictionary = make_win_info_dict(
                    h, delta[0], delta[1], delta[2], delta[3], delta[4], delta[5],
                );
                if dictionary.is_null() {
                    break;
                }
                let key = WindowDecimal::new(i64::from(load::<i32>(
                    window,
                    crate::value::window::WIN_HANDLE,
                )));
                if reovim_tv_dict_add_dict(
                    h.values(),
                    event,
                    key.as_ptr(),
                    key.digits().len(),
                    dictionary,
                ) == 0
                {
                    reovim_tv_dict_unref(h.values(), dictionary);
                    break;
                }
                (*dictionary).refs -= 1;
                for (total, change) in totals.iter_mut().zip(delta) {
                    *total += change.abs();
                }
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
        if !event.is_null() {
            let all = make_win_info_dict(
                h, totals[0], totals[1], totals[2], totals[3], totals[4], totals[5],
            );
            if !all.is_null() {
                if reovim_tv_dict_add_dict(h.values(), event, c"all".as_ptr().cast(), 3, all) == 0 {
                    reovim_tv_dict_unref(h.values(), all);
                } else {
                    (*all).refs -= 1;
                }
            }
        }
    }
}
export!(reovim_check_window_scroll_resize,check_window_scroll_resize,(size_count:*mut i32,first_scroll:*mut *mut c_void,first_size:*mut *mut c_void,windows:*mut List,event:*mut Dict)->());

unsafe fn win_size_save(h: &WindowHost, array: *mut GArray) {
    unsafe {
        garray::reovim_ga_init(
            (*h.values()).array(),
            array,
            core::mem::size_of::<i32>() as i32,
            1,
        );
        garray::grow((*h.values()).array(), array, win_count(h) * 2 + 1);
        let data = (*array).data.cast::<i32>();
        *data = (rows_available(h) as i32) + global_stl_height(h) - last_stl_height(h, false);
        let mut index = 1;
        let mut window = first(h, *h.current_tab());
        while !window.is_null() {
            *data.add(index) = load::<i32>(window, crate::value::window::WIN_WIDTH)
                + load::<i32>(window, crate::value::window::WIN_VSEP);
            *data.add(index + 1) = load(window, crate::value::window::WIN_HEIGHT);
            index += 2;
            window = load(window, crate::value::window::WIN_NEXT);
        }
        (*array).len = index as i32;
    }
}
export!(reovim_win_size_save,win_size_save,(array:*mut GArray)->());
unsafe fn win_size_restore(h: &WindowHost, array: *mut GArray) {
    unsafe {
        let data = (*array).data.cast::<i32>();
        if win_count(h) * 2 + 1 == (*array).len
            && i64::from(*data)
                == rows_available(h) + i64::from(global_stl_height(h) - last_stl_height(h, false))
        {
            for _ in 0..2 {
                let mut index = 1;
                let mut window = first(h, *h.current_tab());
                while !window.is_null() {
                    let width = *data.add(index);
                    let height = *data.add(index + 1);
                    index += 2;
                    if !load::<bool>(window, crate::value::window::WIN_FLOATING) {
                        frame_set_size::<false>(
                            h,
                            load(window, crate::value::window::WIN_FRAME),
                            width,
                        );
                        win_setheight_win(h, height, window);
                    }
                    window = load(window, crate::value::window::WIN_NEXT);
                }
            }
            win_comp_pos(h);
        }
    }
}
export!(reovim_win_size_restore,win_size_restore,(array:*mut GArray)->());

pub(super) unsafe fn valid_tabpage(h: &WindowHost, target: *mut c_void) -> bool {
    unsafe {
        let mut tab = *h.first_tab();
        while !tab.is_null() {
            if tab == target {
                return true;
            }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
        false
    }
}
export!(reovim_valid_tabpage,valid_tabpage,(target:*mut c_void)->bool);
unsafe fn win_valid_any_tab(h: &WindowHost, target: *mut c_void) -> bool {
    unsafe {
        if target.is_null() {
            return false;
        }
        let mut tab = *h.first_tab();
        while !tab.is_null() {
            let mut window = first(h, tab);
            while !window.is_null() {
                if window == target {
                    return true;
                }
                window = load(window, crate::value::window::WIN_NEXT);
            }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
        false
    }
}
export!(reovim_win_valid_any_tab,win_valid_any_tab,(target:*mut c_void)->bool);

unsafe fn win_comp_scroll(_h: &WindowHost, window: *mut c_void) {
    unsafe {
        let scroll =
            i64::from((load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) / 2).max(1));
        let old = load::<i64>(window, crate::value::window::WIN_SCROLL);
        *field::<i64>(window, crate::value::window::WIN_SCROLL) = scroll;
        if scroll != old {
            *field::<i32>(window, super::WIN_SCROLL_SID) = super::LAYOUT_SID;
            *field::<i32>(window, super::WIN_SCROLL_LNUM) = 0;
        }
    }
}
export!(reovim_win_comp_scroll,win_comp_scroll,(window:*mut c_void)->());
unsafe fn scroll_to_fraction(h: &WindowHost, window: *mut c_void, previous_height: i32) {
    unsafe {
        let height = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT);
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if height > 0
            && (load::<i32>(window, crate::value::window::WIN_SCROLLBIND) == 0
                || window == *h.current_win())
            && (height < load::<i32>(buffer, crate::value::window::BUF_LINES)
                || load::<i32>(window, crate::value::window::WIN_TOPLINE) > 1)
        {
            let cursor = load::<crate::value::mbyte::Position>(window, h.win_cursor());
            let mut line = cursor.line.max(1);
            let mut row =
                (load::<i32>(window, super::WIN_FRACTION) * height - 1) / super::FRACTION_MULT;
            *field::<i32>(window, crate::value::window::WIN_WROW) = row;
            let mut line_size = crate::cursor::plines::reovim_plines_win_col(
                window,
                line,
                cursor.col as isize,
                crate::host_tables::plines(),
            ) - 1;
            let mut screen_line = row - line_size;
            if screen_line >= 0 {
                let rows = crate::cursor::plines::reovim_plines_win(
                    window,
                    line,
                    false,
                    crate::host_tables::plines(),
                );
                if screen_line > load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) - rows {
                    screen_line = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) - rows;
                    row -= rows - line_size;
                    *field::<i32>(window, crate::value::window::WIN_WROW) = row;
                }
            }
            if screen_line < 0 {
                row = line_size;
                *field::<i32>(window, crate::value::window::WIN_WROW) = row;
                let width = load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH)
                    - crate::cursor::viewport::reovim_win_col_off(
                        window,
                        (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                    );
                if row >= load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) && width > 0 {
                    *field::<i32>(window, crate::value::window::WIN_SKIPCOL) += width;
                    row -= 1;
                    *field::<i32>(window, crate::value::window::WIN_WROW) = row;
                    while row >= load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) {
                        *field::<i32>(window, crate::value::window::WIN_SKIPCOL) += load::<i32>(
                            window,
                            crate::value::window::WIN_VIEW_WIDTH,
                        )
                            - crate::cursor::viewport::reovim_win_col_off(
                                window,
                                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                            )
                            + crate::cursor::viewport::reovim_win_col_off2(
                                window,
                                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                            );
                        row -= 1;
                        *field::<i32>(window, crate::value::window::WIN_WROW) = row;
                    }
                }
            } else if screen_line > 0 {
                while screen_line > 0 && line > 1 {
                    crate::value::window::eval_retired::reovim_window_folding(
                        window,
                        line,
                        &mut line,
                        ptr::null_mut(),
                    );
                    if line == 1 {
                        line_size = i32::from(!h.conceal_line(window, line - 1));
                        screen_line -= 1;
                        break;
                    }
                    line -= 1;
                    line_size = if line == load::<i32>(window, crate::value::window::WIN_TOPLINE) {
                        crate::cursor::plines::reovim_plines_win_nofill(
                            window,
                            line,
                            true,
                            crate::host_tables::plines(),
                        ) + load::<i32>(window, crate::value::window::WIN_TOPFILL)
                    } else {
                        crate::cursor::plines::reovim_plines_win(
                            window,
                            line,
                            true,
                            crate::host_tables::plines(),
                        )
                    };
                    screen_line -= line_size;
                }
                if screen_line < 0 {
                    crate::value::window::eval_retired::reovim_window_folding(
                        window,
                        line,
                        ptr::null_mut(),
                        &mut line,
                    );
                    line += 1;
                    *field::<i32>(window, crate::value::window::WIN_WROW) -=
                        line_size + screen_line;
                } else if screen_line > 0 {
                    line = 1;
                    *field::<i32>(window, crate::value::window::WIN_WROW) -= screen_line;
                }
            }
            crate::cursor::viewport::reovim_set_topline(
                window,
                line,
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            );
        }
        if window == *h.current_win() {
            crate::cursor::viewport::scroll::reovim_curs_columns(
                window,
                i32::from(false),
                crate::host_tables::scroll(),
            );
        }
        if previous_height > 0 {
            *field::<i32>(window, super::WIN_PREV_FRACTION_ROW) =
                load(window, crate::value::window::WIN_WROW);
        }
        crate::value::window::eval_retired::reovim_window_redraw_level(window, super::UPDATE_SOME);
        crate::cursor::viewport::reovim_invalidate_botline_win(
            window,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
    }
}
export!(reovim_scroll_to_fraction,scroll_to_fraction,(window:*mut c_void,previous_height:i32)->());
unsafe fn win_set_inner_size(h: &WindowHost, window: *mut c_void, valid_cursor: bool) {
    unsafe {
        let mut width = load::<i32>(window, super::WIN_WIDTH_REQUEST);
        if width == 0 {
            width = load(window, crate::value::window::WIN_WIDTH);
        }
        let previous_height = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT);
        let mut height = load::<i32>(window, super::WIN_HEIGHT_REQUEST);
        if height == 0 {
            height = (load::<i32>(window, crate::value::window::WIN_HEIGHT)
                - load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT))
            .max(0);
        }
        if height != previous_height {
            if height > 0 && valid_cursor {
                if window == *h.current_win()
                    && (**super::SPLIT_KEEP == b'c'
                        || load::<bool>(window, crate::value::window::WIN_FLOATING))
                {
                    crate::cursor::viewport::reovim_validate_cursor(
                        *h.current_win(),
                        (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                    );
                }
                if load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) != previous_height {
                    return;
                }
                if load::<i32>(window, crate::value::window::WIN_WROW)
                    != load::<i32>(window, super::WIN_PREV_FRACTION_ROW)
                {
                    set_fraction(h, window);
                }
            }
            *field::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) = height;
            win_comp_scroll(h, window);
            if valid_cursor
                && !*super::EXITING
                && (**super::SPLIT_KEEP == b'c'
                    || load::<bool>(window, crate::value::window::WIN_FLOATING))
            {
                *field::<i32>(window, crate::value::window::WIN_SKIPCOL) = 0;
                scroll_to_fraction(h, window, previous_height);
            }
            crate::value::window::eval_retired::reovim_window_redraw_level(
                window,
                super::UPDATE_SOME,
            );
        }
        if width != load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH) {
            *field::<i32>(window, crate::value::window::WIN_VIEW_WIDTH) = width;
            *field::<i32>(window, crate::value::window::WIN_LINES_VALID) = 0;
            if valid_cursor {
                crate::cursor::viewport::reovim_changed_window_setting(
                    window,
                    (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                );
                crate::cursor::viewport::reovim_invalidate_botline_win(
                    window,
                    (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                );
                if window == *h.current_win()
                    && (**super::SPLIT_KEEP == b'c'
                        || load::<bool>(window, crate::value::window::WIN_FLOATING))
                {
                    crate::cursor::viewport::scroll::reovim_curs_columns(
                        window,
                        i32::from(true),
                        crate::host_tables::scroll(),
                    );
                }
            }
            crate::value::window::eval_retired::reovim_window_redraw_level(
                window,
                crate::value::window::UPDATE_INVALID,
            );
        }
        let terminal = load::<*mut c_void>(
            load(window, crate::value::window::WIN_BUFFER),
            crate::value::window::BUF_TERMINAL,
        );
        if !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        let border = load::<[i32; 4]>(window, crate::value::window::WIN_BORDER_ADJ);
        let status = i32::from(
            load::<bool>(window, crate::value::window::WIN_FLOATING)
                && load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) != 0,
        );
        *field::<i32>(window, super::WIN_OUTER_HEIGHT) =
            load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT)
                + border[0]
                + border[2]
                + load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT)
                + status;
        *field::<i32>(window, super::WIN_OUTER_WIDTH) =
            load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH) + border[1] + border[3];
        *field::<i32>(window, crate::value::window::WIN_ROW_OFFSET) =
            border[0] + load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT);
        *field::<i32>(window, crate::value::window::WIN_COL_OFFSET) = border[3];
        eval_retired::reovim_window_viewport_margins(window);
        *field::<bool>(window, crate::value::window::WIN_REDR_STATUS) = true;
    }
}
export!(reovim_win_set_inner_size,win_set_inner_size,(window:*mut c_void,valid_cursor:bool)->());

unsafe fn win_fix_cursor(h: &WindowHost, normal: bool) {
    unsafe {
        let window = *h.current_win();
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        let height = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT);
        if *h.skip_cursor_fix()
            || !load::<bool>(window, super::WIN_FIX_CURSOR_PENDING)
            || load::<i32>(buffer, crate::value::window::BUF_LINES) < height
        {
            return;
        }
        *field::<bool>(window, super::WIN_FIX_CURSOR_PENDING) = false;
        let scrolloff = i64::from(height / 2).min(h.scrolloff(window)) as i32;
        let cursor = field::<crate::value::mbyte::Position>(window, h.win_cursor());
        let line = (*cursor).line;
        (*cursor).line = load(window, crate::value::window::WIN_TOPLINE);
        h.cursor_down(window, scrolloff);
        let top = (*cursor).line;
        (*cursor).line = load::<i32>(window, crate::value::window::WIN_BOTLINE) - 1;
        h.cursor_up(window, scrolloff);
        let bottom = (*cursor).line;
        (*cursor).line = line;
        let target = if line > bottom
            && load::<i32>(window, crate::value::window::WIN_BOTLINE)
                - load::<i32>(buffer, crate::value::window::BUF_LINES)
                != 1
        {
            bottom
        } else if line < top && load::<i32>(window, crate::value::window::WIN_TOPLINE) != 1 {
            if scrolloff == height / 2 { bottom } else { top }
        } else {
            0
        };
        if target != 0 {
            if normal {
                h.set_jumpmark();
                (*cursor).line = target;
            } else {
                *field::<i32>(window, super::WIN_FRACTION) = if target == bottom {
                    super::FRACTION_MULT
                } else {
                    0
                };
                scroll_to_fraction(h, window, load(window, super::WIN_PREV_HEIGHT));
                crate::cursor::viewport::reovim_validate_botline_win(
                    *h.current_win(),
                    (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                );
            }
        }
    }
}
export!(reovim_win_fix_cursor,win_fix_cursor,(normal:bool)->());
unsafe fn win_fix_scroll(h: &WindowHost, resize: bool) {
    unsafe {
        if **super::SPLIT_KEEP == b'c' {
            return;
        }
        *h.skip_update_topline() = true;
        let mut window = first(h, *h.current_tab());
        while !window.is_null() {
            let height = load::<i32>(window, crate::value::window::WIN_HEIGHT);
            let previous_height = load::<i32>(window, super::WIN_PREV_HEIGHT);
            if !load::<bool>(window, crate::value::window::WIN_FLOATING)
                && height != previous_height
            {
                *field::<bool>(window, super::WIN_FIX_CURSOR_PENDING) = true;
                let row = load::<i32>(window, crate::value::window::WIN_ROW);
                let previous_row = load::<i32>(window, super::WIN_PREV_ROW);
                let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
                if **super::SPLIT_KEEP == b's'
                    && row != previous_row
                    && load::<i32>(window, crate::value::window::WIN_BOTLINE) - 1
                        <= load::<i32>(buffer, crate::value::window::BUF_LINES)
                {
                    let difference = (row - previous_row) + (height - previous_height);
                    let cursor = field::<crate::value::mbyte::Position>(window, h.win_cursor());
                    let saved = *cursor;
                    (*cursor).line = load::<i32>(window, crate::value::window::WIN_BOTLINE) - 1;
                    if difference > 0 {
                        h.cursor_down(window, difference);
                    } else {
                        h.cursor_up(window, -difference);
                    }
                    *field::<i32>(window, super::WIN_FRACTION) = super::FRACTION_MULT;
                    scroll_to_fraction(h, window, previous_height);
                    *cursor = saved;
                    *field::<i32>(window, crate::value::window::WIN_VALID) &= !super::VALID_WCOL;
                } else if window == *h.current_win() {
                    *field::<i32>(window, crate::value::window::WIN_VALID) &= !super::VALID_CROW;
                }
                crate::cursor::viewport::reovim_invalidate_botline_win(
                    window,
                    (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                );
                crate::cursor::viewport::reovim_validate_botline_win(
                    window,
                    (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                );
            }
            *field::<i32>(window, super::WIN_PREV_HEIGHT) =
                load(window, crate::value::window::WIN_HEIGHT);
            *field::<i32>(window, super::WIN_PREV_ROW) =
                load(window, crate::value::window::WIN_ROW);
            window = load(window, crate::value::window::WIN_NEXT);
        }
        *h.skip_update_topline() = false;
        if h.real_state() & super::NORMAL_MODES == 0 {
            win_fix_cursor(h, false);
        } else if resize {
            win_fix_cursor(h, true);
        }
    }
}
export!(reovim_win_fix_scroll,win_fix_scroll,(resize:bool)->());

unsafe fn did_set_winminheight(h: &WindowHost, _args: *mut c_void) -> *const u8 {
    unsafe {
        let mut first = true;
        let minimum = h.min_height().cast_mut();
        while *minimum > 0 {
            let room = *h.rows() - *h.command_height() as i32;
            if room >= min_rows_for_all_tabpages(h) {
                break;
            }
            *minimum -= 1;
            if first {
                h.error(5, ptr::null());
                first = false;
            }
        }
        ptr::null()
    }
}
unsafe fn did_set_winminwidth(h: &WindowHost, _args: *mut c_void) -> *const u8 {
    unsafe {
        let mut first = true;
        let minimum = super::MIN_WIDTH.cast_mut();
        while *minimum > 0 {
            if *h.columns() >= frame_minwidth(h, *h.topframe(), ptr::null_mut()) {
                break;
            }
            *minimum -= 1;
            if first {
                h.error(5, ptr::null());
                first = false;
            }
        }
        ptr::null()
    }
}
export!(reovim_did_set_winminheight,did_set_winminheight,(args:*mut c_void)->*const u8);
export!(reovim_did_set_winminwidth,did_set_winminwidth,(args:*mut c_void)->*const u8);

unsafe fn goto_tabpage_tp(h: &WindowHost, tab: *mut c_void, enter: bool, leave: bool) {
    unsafe {
        if (enter || leave) && *h.cmdwin_type() != 0 {
            h.cmdwin_error();
            return;
        }
        h.clear_keep_msg();
        *super::SKIP_SCROLL_FIX.cast_mut() = true;
        if tab != *h.current_tab()
            && leave_tabpage(
                h,
                load(
                    load(tab, crate::value::window::TAB_CURRENT),
                    crate::value::window::WIN_BUFFER,
                ),
                leave,
            ) != 0
        {
            let target = if valid_tabpage(h, tab) {
                tab
            } else {
                *h.current_tab()
            };
            enter_tabpage(h, target, *h.current_buf(), enter, leave);
        }
        *super::SKIP_SCROLL_FIX.cast_mut() = false;
    }
}
export!(reovim_goto_tabpage_tp,goto_tabpage_tp,(tab:*mut c_void,enter:bool,leave:bool)->());
unsafe fn goto_tabpage(h: &WindowHost, count: i32) {
    unsafe {
        if h.text_locked() {
            eval_retired::text_locked_msg();
            return;
        }
        if load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null() {
            if count > 1 {
                crate::input::buffer::retired::beep_flush();
            }
            return;
        }
        let mut target;
        if count == 0 {
            target = load::<*mut c_void>(*h.current_tab(), crate::value::window::TAB_NEXT);
            if target.is_null() {
                target = *h.first_tab();
            }
        } else if count < 0 {
            let mut previous = *h.current_tab();
            target = ptr::null_mut();
            for _ in count..0 {
                target = *h.first_tab();
                loop {
                    let next = load::<*mut c_void>(target, crate::value::window::TAB_NEXT);
                    if next == previous || next.is_null() {
                        break;
                    }
                    target = next;
                }
                previous = target;
            }
        } else if count == 9999 {
            target = *h.first_tab();
            while !load::<*mut c_void>(target, crate::value::window::TAB_NEXT).is_null() {
                target = load(target, crate::value::window::TAB_NEXT);
            }
        } else {
            target = find_tabpage(h, count);
            if target.is_null() {
                crate::input::buffer::retired::beep_flush();
                return;
            }
        }
        goto_tabpage_tp(h, target, true, true);
    }
}
export!(reovim_goto_tabpage,goto_tabpage,(count:i32)->());
unsafe fn goto_tabpage_lastused(h: &WindowHost) -> bool {
    unsafe {
        if !valid_tabpage(h, *h.lastused_tab()) {
            return false;
        }
        goto_tabpage_tp(h, *h.lastused_tab(), true, true);
        true
    }
}
export!(reovim_goto_tabpage_lastused,goto_tabpage_lastused,()->bool);
unsafe fn goto_tabpage_win(h: &WindowHost, tab: *mut c_void, window: *mut c_void) {
    unsafe {
        goto_tabpage_tp(h, tab, true, true);
        if *h.current_tab() == tab && tabpage_win_valid(h, *h.current_tab(), window) {
            enter_window(h, window, true);
        }
    }
}
export!(reovim_goto_tabpage_win,goto_tabpage_win,(tab:*mut c_void,window:*mut c_void)->());
unsafe fn win_goto(h: &WindowHost, window: *mut c_void) {
    unsafe {
        let previous = *h.current_win();
        if h.locked() {
            crate::input::buffer::retired::beep_flush();
            return;
        }
        if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) != *h.current_buf() {
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        } else if *h.visual_active() {
            *field::<crate::value::mbyte::Position>(window, h.win_cursor()) =
                load(previous, h.win_cursor());
        }
        if !tabpage_win_valid(h, *h.current_tab(), window) {
            return;
        }
        enter_window(h, window, true);
        if tabpage_win_valid(h, *h.current_tab(), previous)
            && load::<i64>(previous, crate::value::window::WIN_CONCEAL) > 0
            && *h.msg_scrolled() == 0
        {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                previous,
                load::<crate::value::mbyte::Position>(previous, h.win_cursor()).line,
            );
        }
        let current = *h.current_win();
        if load::<i64>(current, crate::value::window::WIN_CONCEAL) > 0 && *h.msg_scrolled() == 0 {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                current,
                load::<crate::value::mbyte::Position>(current, h.win_cursor()).line,
            );
        }
    }
}
export!(reovim_win_goto,win_goto,(window:*mut c_void)->());
unsafe fn buf_jump_open_win(h: &WindowHost, buffer: *mut c_void) -> *mut c_void {
    unsafe {
        if load::<*mut c_void>(*h.current_win(), crate::value::window::WIN_BUFFER) == buffer {
            enter_window(h, *h.current_win(), false);
            return *h.current_win();
        }
        let mut window = first(h, *h.current_tab());
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                enter_window(h, window, false);
                return window;
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
        ptr::null_mut()
    }
}
export!(reovim_buf_jump_open_win,buf_jump_open_win,(buffer:*mut c_void)->*mut c_void);
unsafe fn buf_jump_open_tab(h: &WindowHost, buffer: *mut c_void) -> *mut c_void {
    unsafe {
        let current = buf_jump_open_win(h, buffer);
        if !current.is_null() {
            return current;
        }
        let mut tab = *h.first_tab();
        while !tab.is_null() {
            if tab != *h.current_tab() {
                let mut window = first(h, tab);
                while !window.is_null() {
                    if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                        goto_tabpage_win(h, tab, window);
                        return if *h.current_win() == window {
                            window
                        } else {
                            ptr::null_mut()
                        };
                    }
                    window = load(window, crate::value::window::WIN_NEXT);
                }
            }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
        ptr::null_mut()
    }
}
export!(reovim_buf_jump_open_tab,buf_jump_open_tab,(buffer:*mut c_void)->*mut c_void);
unsafe fn tabpage_check_windows(h: &WindowHost, old: *mut c_void) {
    unsafe {
        let mut window = load::<*mut c_void>(old, crate::value::window::TAB_FIRST);
        while !window.is_null() {
            let next = load::<*mut c_void>(window, crate::value::window::WIN_NEXT);
            if load::<bool>(window, crate::value::window::WIN_FLOATING) {
                if load::<bool>(window, super::WIN_EXTERNAL) {
                    win_remove(h, window, old);
                    win_append(
                        h,
                        lastwin_nofloating(h, ptr::null_mut()),
                        window,
                        ptr::null_mut(),
                    );
                } else {
                    h.remove_grid(field::<u8>(window, crate::value::window::WIN_GRID).cast());
                }
            }
            *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            window = next;
        }
        window = *h.first_win();
        while !window.is_null() {
            if load::<bool>(window, crate::value::window::WIN_FLOATING)
                && !load::<bool>(window, super::WIN_EXTERNAL)
            {
                configure_float_copy(h, window, field(window, crate::value::window::WIN_CONFIG));
            }
            *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
export!(reovim_tabpage_check_windows,tabpage_check_windows,(old:*mut c_void)->());
unsafe fn make_tabpages(h: &WindowHost, maximum: i32) -> i32 {
    unsafe {
        let count = maximum.min(*h.tab_max() as i32);
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut todo = count - 1;
        while todo > 0 {
            if win_new_tabpage(h, 0, ptr::null(), true, ptr::null_mut()).is_null() {
                break;
            }
            todo -= 1;
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        count - todo
    }
}
export!(reovim_make_tabpages,make_tabpages,(maximum:i32)->i32);

unsafe fn leaving_window(h: &WindowHost, window: *mut c_void) {
    unsafe {
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !h.prompt(buffer) || crate::value::window::eval_retired::reovim_window_aucmd(window) {
            return;
        }
        *field::<i32>(buffer, crate::value::window::BUF_PROMPT_INSERT) = *h.restart_edit();
        if *h.restart_edit() != 0 && *h.mode_displayed() {
            *super::CLEAR_CMDLINE = true;
        }
        *h.restart_edit() = 0;
        if *super::STATE & super::INSERT_MODE != 0 && !*super::STOP_INSERT {
            *super::STOP_INSERT = true;
            if load::<i32>(buffer, crate::value::window::BUF_PROMPT_INSERT) == 0 {
                *field::<i32>(buffer, crate::value::window::BUF_PROMPT_INSERT) = i32::from(b'A');
            }
        }
    }
}
export!(reovim_leaving_window,leaving_window,(window:*mut c_void)->());
unsafe fn entering_window(h: &WindowHost, window: *mut c_void) {
    unsafe {
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !h.prompt(buffer) || crate::value::window::eval_retired::reovim_window_aucmd(window) {
            return;
        }
        let insert = load::<i32>(buffer, crate::value::window::BUF_PROMPT_INSERT);
        if insert != 0 {
            *super::STOP_INSERT = false;
        }
        if *super::STATE & super::INSERT_MODE == 0 {
            *h.restart_edit() = insert;
        }
    }
}
export!(reovim_entering_window,entering_window,(window:*mut c_void)->());
unsafe fn leave_tabpage(h: &WindowHost, new_buffer: *mut c_void, trigger: bool) -> i32 {
    unsafe {
        let tab = *h.current_tab();
        leaving_window(h, *h.current_win());
        crate::value::window::eval_retired::reset_VIsual_and_resel();
        if trigger {
            if new_buffer != *h.current_buf() {
                h.autocmd(super::EVENT_BUFLEAVE);
                if *h.current_tab() != tab {
                    return 0;
                }
            }
            h.autocmd(super::EVENT_WINLEAVE);
            if *h.current_tab() != tab {
                return 0;
            }
            h.autocmd(super::EVENT_TABLEAVE);
            if *h.current_tab() != tab {
                return 0;
            }
        }
        crate::cursor::mouse::reovim_reset_dragwin(h.mouse());
        *field::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) = *h.current_win();
        *field::<*mut c_void>(tab, crate::value::window::TAB_PREV) = *h.prev_win();
        *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST) = *h.first_win();
        *field::<*mut c_void>(tab, super::TAB_LAST) = *h.last_win();
        *field::<i32>(tab, super::TAB_OLD_ROWS) = rows_available(h) as i32;
        if load::<i32>(tab, super::TAB_OLD_COLUMNS) != -1 {
            *field::<i32>(tab, super::TAB_OLD_COLUMNS) = *h.columns();
        }
        *h.first_win() = ptr::null_mut();
        *h.last_win() = ptr::null_mut();
        1
    }
}
export!(reovim_leave_tabpage,leave_tabpage,(new_buffer:*mut c_void,trigger:bool)->i32);
unsafe fn enter_tabpage(
    h: &WindowHost,
    tab: *mut c_void,
    old_buffer: *mut c_void,
    enter: bool,
    leave: bool,
) {
    unsafe {
        let old_offset = load::<i32>(
            load(tab, crate::value::window::TAB_FIRST),
            crate::value::window::WIN_ROW,
        );
        let previous = load::<*mut c_void>(tab, crate::value::window::TAB_PREV);
        let old_tab = *h.current_tab();
        use_tabpage(h, tab);
        if old_tab != *h.current_tab() {
            tabpage_check_windows(h, old_tab);
            let current = *h.current_tab();
            let stored = load::<i64>(current, super::TAB_CH_USED);
            if *h.command_height() != stored {
                *field::<i64>(current, super::TAB_CH_USED) = *h.command_height();
                let resize = retired::reovim_window_command_frame();
                *resize = false;
                h.set_ch(stored);
                *resize = true;
            }
        }
        let flags = super::ENTER_INVALID
            | if enter {
                crate::value::window::ENTER_AUTOCMD
            } else {
                0
            }
            | if leave {
                crate::value::window::LEAVE_AUTOCMD
            } else {
                0
            };
        win_enter_ext(h, load(tab, crate::value::window::TAB_CURRENT), flags);
        *h.prev_win() = previous;
        last_status(h, false);
        crate::value::window::frame::reovim_win_float_update_statusline(h);
        win_comp_pos(h);
        *h.diff_scrollbind() = true;
        crate::cursor::mouse::reovim_reset_dragwin(h.mouse());
        if i64::from(load::<i32>(*h.current_tab(), super::TAB_OLD_ROWS)) != rows_available(h)
            || old_offset != load::<i32>(*h.first_win(), crate::value::window::WIN_ROW)
        {
            win_new_screen_rows(h);
        }
        if load::<i32>(*h.current_tab(), super::TAB_OLD_COLUMNS) != *h.columns() {
            if *super::STARTING == 0 {
                win_new_screen_cols(h);
                *field::<i32>(*h.current_tab(), super::TAB_OLD_COLUMNS) = *h.columns();
            } else {
                *field::<i32>(*h.current_tab(), super::TAB_OLD_COLUMNS) = -1;
            }
        }
        *h.lastused_tab() = old_tab;
        if enter {
            h.autocmd(super::EVENT_TABENTER);
            if old_buffer != *h.current_buf() {
                h.autocmd(super::EVENT_BUFENTER);
            }
        }
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_enter_tabpage,enter_tabpage,(tab:*mut c_void,old_buffer:*mut c_void,enter:bool,leave:bool)->());

unsafe fn win_init_empty(h: &WindowHost, window: *mut c_void) {
    unsafe {
        crate::value::window::eval_retired::reovim_window_redraw_level(
            window,
            crate::value::window::UPDATE_INVALID,
        );
        *field::<i32>(window, crate::value::window::WIN_LINES_VALID) = 0;
        *field::<crate::value::mbyte::Position>(window, h.win_cursor()) =
            crate::value::mbyte::Position {
                line: 1,
                col: 0,
                extra: 0,
            };
        *field::<i32>(window, crate::value::window::WIN_CURSWANT) = 0;
        let mark = field::<crate::value::mbyte::Position>(window, super::WIN_PCMARK);
        (*mark).line = 1;
        (*mark).col = 0;
        let previous = field::<crate::value::mbyte::Position>(window, super::WIN_PREV_PCMARK);
        (*previous).line = 0;
        (*previous).col = 0;
        *field::<i32>(window, crate::value::window::WIN_TOPLINE) = 1;
        *field::<i32>(window, crate::value::window::WIN_TOPFILL) = 0;
        *field::<i32>(window, crate::value::window::WIN_BOTLINE) = 2;
        *field::<i32>(window, crate::value::window::WIN_VALID) = 0;
        *field::<*mut c_void>(window, super::WIN_SYNTAX) = field::<u8>(
            load(window, crate::value::window::WIN_BUFFER),
            super::BUF_SYNTAX,
        )
        .cast();
    }
}
export!(reovim_win_init_empty,win_init_empty,(window:*mut c_void)->());
unsafe fn win_init_some(h: &WindowHost, new: *mut c_void, old: *mut c_void) {
    unsafe {
        let arguments = load::<*mut c_void>(old, crate::value::window::WIN_ALIST);
        *field::<*mut c_void>(new, crate::value::window::WIN_ALIST) = arguments;
        *field::<i32>(arguments, super::ALIST_REFS) += 1;
        *field::<i32>(new, crate::value::window::WIN_ARG_INDEX) =
            load(old, crate::value::window::WIN_ARG_INDEX);
        h.copy_win_options(old, new);
    }
}
export!(reovim_win_init_some,win_init_some,(new:*mut c_void,old:*mut c_void)->());
unsafe fn free_tabpage(h: &WindowHost, tab: *mut c_void) {
    unsafe {
        retired::reovim_window_delete_tab_handle(tab);
        eval_retired::reovim_window_diff_clear(tab);
        for index in 0..super::SNAPSHOT_COUNT {
            clear_snapshot(h, tab, index);
        }
        let variables = load::<*mut Dict>(tab, crate::value::window::TAB_VARS);
        h.vars_clear(ptr::addr_of_mut!((*variables).table));
        crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*variables).table));
        h.unref_var_dict(variables);
        if tab == *h.lastused_tab() {
            *h.lastused_tab() = ptr::null_mut();
        }
        crate::allocation::xfree(load(tab, crate::value::window::TAB_LOCALDIR));
        crate::allocation::xfree(load(tab, super::TAB_PREVDIR));
        crate::allocation::xfree(tab);
    }
}
export!(reovim_free_tabpage,free_tabpage,(tab:*mut c_void)->());
unsafe fn close_tabpage(h: &WindowHost, tab: *mut c_void) {
    unsafe {
        let previous = if tab == *h.first_tab() {
            *h.first_tab() = load(tab, crate::value::window::TAB_NEXT);
            *h.first_tab()
        } else {
            let mut candidate = *h.first_tab();
            while !candidate.is_null()
                && load::<*mut c_void>(candidate, crate::value::window::TAB_NEXT) != tab
            {
                candidate = load(candidate, crate::value::window::TAB_NEXT);
            }
            debug_assert!(!candidate.is_null());
            *field::<*mut c_void>(candidate, crate::value::window::TAB_NEXT) =
                load(tab, crate::value::window::TAB_NEXT);
            candidate
        };
        goto_tabpage_tp(h, previous, false, false);
        free_tabpage(h, tab);
    }
}
export!(reovim_close_tabpage,close_tabpage,(tab:*mut c_void)->());
unsafe fn win_free_mem(
    h: &WindowHost,
    window: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
) -> *mut c_void {
    unsafe {
        let owner = if tab.is_null() { *h.current_tab() } else { tab };
        let alternate;
        if !load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let frame = load::<*mut c_void>(window, crate::value::window::WIN_FRAME);
            alternate = winframe_remove(h, window, direction, tab, ptr::null_mut());
            crate::allocation::xfree(frame);
        } else {
            *direction = i32::from(b'h');
            alternate = crate::value::window::frame::reovim_win_float_find_altwin(window, tab, h);
        }
        win_free(h, window, tab);
        if window == load::<*mut c_void>(owner, crate::value::window::TAB_CURRENT) {
            *field::<*mut c_void>(owner, crate::value::window::TAB_CURRENT) = alternate;
        }
        if window == *h.cmdline_win() {
            *h.cmdline_win() = ptr::null_mut();
        }
        alternate
    }
}
export!(reovim_win_free_mem,win_free_mem,(window:*mut c_void,direction:*mut i32,tab:*mut c_void)->*mut c_void);
unsafe fn free_wininfo(h: &WindowHost, info: *mut c_void, buffer: *mut c_void) {
    unsafe {
        if load::<bool>(info, super::INFO_OPTSET) {
            h.clear_options(field::<u8>(info, super::INFO_OPTIONS).cast());
            h.delete_folds(buffer, field::<u8>(info, super::INFO_FOLDS).cast());
        }
        crate::allocation::xfree(info);
    }
}
export!(reovim_free_wininfo,free_wininfo,(info:*mut c_void,buffer:*mut c_void)->());
unsafe fn win_free_grid(h: &WindowHost, window: *mut c_void, reinit: bool) {
    unsafe {
        let handle = load::<i32>(window, super::GRID_HANDLE);
        if handle != 0 && h.multigrid() {
            h.destroy_grid(handle);
        }
        let grid = field::<u8>(window, crate::value::window::WIN_GRID);
        h.free_grid(grid.cast());
        if reinit {
            ptr::write_bytes(grid, 0, super::GRID_SIZE);
        }
    }
}
export!(reovim_win_free_grid,win_free_grid,(window:*mut c_void,reinit:bool)->());

unsafe fn check_colorcolumn(h: &WindowHost, setting: *const u8, window: *mut c_void) -> *const u8 {
    unsafe {
        if !window.is_null()
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null()
        {
            return ptr::null();
        }
        let mut text = if !setting.is_null() {
            setting
        } else if !window.is_null() {
            load(window, super::WIN_COLORCOLUMN)
        } else {
            c"".as_ptr().cast()
        };
        let textwidth = if window.is_null() {
            0
        } else {
            load::<i64>(
                load(window, crate::value::window::WIN_BUFFER),
                super::BUF_TEXTWIDTH,
            )
        };
        let mut columns = [0i32; 256];
        let mut count = 0;
        while *text != 0 && count < 255 {
            let mut column;
            let mut skip = false;
            if *text == b'-' || *text == b'+' {
                let sign = if *text == b'-' { -1 } else { 1 };
                text = text.add(1);
                if !(*text).is_ascii_digit() {
                    return super::INVALID_ARGUMENT;
                }
                column = sign * h.digits_int(&mut text);
                if textwidth == 0 {
                    skip = true;
                } else {
                    column += textwidth as i32;
                    if column < 0 {
                        skip = true;
                    }
                }
            } else if (*text).is_ascii_digit() {
                column = h.digits_int(&mut text);
            } else {
                return super::INVALID_ARGUMENT;
            }
            if !skip {
                columns[count] = column - 1;
                count += 1;
            }
            if *text == 0 {
                break;
            }
            if *text != b',' {
                return super::INVALID_ARGUMENT;
            }
            text = text.add(1);
            if *text == 0 {
                return super::INVALID_ARGUMENT;
            }
        }
        if window.is_null() {
            return ptr::null();
        }
        let destination = field::<*mut i32>(window, super::WIN_COLORCOLUMNS);
        crate::allocation::xfree((*destination).cast());
        if count == 0 {
            *destination = ptr::null_mut();
        } else {
            let output =
                crate::allocation::xmalloc((count + 1) * core::mem::size_of::<i32>()).cast::<i32>();
            *destination = output;
            columns[..count].sort_unstable();
            let mut used = 0;
            for &column in &columns[..count] {
                if used == 0 || *output.add(used - 1) != column {
                    *output.add(used) = column;
                    used += 1;
                }
            }
            *output.add(used) = -1;
        }
        ptr::null()
    }
}
export!(reovim_check_colorcolumn,check_colorcolumn,(setting:*const u8,window:*mut c_void)->*const u8);

unsafe fn win_new_screensize(h: &WindowHost) {
    // The editor owns one screen state, matching the original function statics.
    static mut OLD_ROWS: i32 = 0;
    static mut OLD_COLUMNS: i32 = 0;
    unsafe {
        if OLD_ROWS != *h.rows() {
            if *h.window_option() == i64::from(OLD_ROWS - 1)
                || (OLD_ROWS == 0 && !h.window_was_set())
            {
                *h.window_option() = i64::from(*h.rows() - 1);
            }
            OLD_ROWS = *h.rows();
            win_new_screen_rows(h);
        }
        if OLD_COLUMNS != *h.columns() {
            OLD_COLUMNS = *h.columns();
            win_new_screen_cols(h);
        }
    }
}
export!(reovim_win_new_screensize,win_new_screensize,()->());
unsafe fn may_make_initial_scroll_size_snapshot(h: &WindowHost) {
    unsafe {
        let initialized = retired::reovim_window_initial_snapshot();
        if !*initialized {
            *initialized = true;
            snapshot_windows_scroll_size(h);
        }
    }
}
export!(reovim_may_make_initial_scroll_size_snapshot,may_make_initial_scroll_size_snapshot,()->());
unsafe fn win_ui_flush(h: &WindowHost, validate: bool) {
    unsafe {
        let mut tab = *h.first_tab();
        while !tab.is_null() {
            let mut window = first(h, tab);
            while !window.is_null() {
                if (load::<bool>(window, super::WIN_POS_CHANGED)
                    || load::<bool>(window, super::GRID_PENDING))
                    && !load::<*mut c_void>(window, super::GRID_CHARS).is_null()
                {
                    if tab == *h.current_tab() {
                        ui_ext_win_position(h, window, validate);
                    } else {
                        eval_retired::reovim_window_hide_grid(load(window, super::GRID_HANDLE));
                        *field::<bool>(window, super::WIN_POS_CHANGED) = false;
                    }
                    *field::<bool>(window, super::GRID_PENDING) = false;
                }
                if tab == *h.current_tab() {
                    ui_ext_win_viewport(h, window);
                }
                window = load(window, crate::value::window::WIN_NEXT);
            }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
        h.popup_flush();
        h.message_flush();
    }
}
export!(reovim_win_ui_flush,win_ui_flush,(validate:bool)->());

unsafe fn swap_window_field(
    h: &WindowHost,
    first: *mut c_void,
    second: *mut c_void,
    offset: usize,
) {
    let _ = h;
    unsafe {
        ptr::swap(field::<i32>(first, offset), field::<i32>(second, offset));
    }
}
unsafe fn win_exchange(h: &WindowHost, mut count: i32) {
    unsafe {
        let current = *h.current_win();
        if load::<bool>(current, crate::value::window::WIN_FLOATING) {
            h.move_error(0);
            return;
        }
        if one_window(h, current, ptr::null_mut()) || h.locked() {
            crate::input::buffer::retired::beep_flush();
            return;
        }
        let current_frame = load::<*mut c_void>(current, crate::value::window::WIN_FRAME);
        let mut frame: *mut c_void;
        if count != 0 {
            frame = load(
                load(current_frame, crate::value::window::FRAME_PARENT),
                crate::value::window::FRAME_CHILD,
            );
            while !frame.is_null() {
                count = count.wrapping_sub(1);
                if count <= 0 {
                    break;
                }
                frame = load(frame, crate::value::window::FRAME_NEXT);
            }
        } else {
            frame = load(current_frame, crate::value::window::FRAME_NEXT);
            if frame.is_null() {
                frame = load(current_frame, super::FRAME_PREV);
            }
        }
        if frame.is_null() {
            return;
        }
        let window = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        if window.is_null() || window == current {
            return;
        }
        let previous = load::<*mut c_void>(current, crate::value::window::WIN_PREV);
        let previous_frame = load::<*mut c_void>(current_frame, super::FRAME_PREV);
        if load::<*mut c_void>(window, crate::value::window::WIN_PREV) != current {
            win_remove(h, current, ptr::null_mut());
            frame_remove(h, current_frame);
            win_append(
                h,
                load(window, crate::value::window::WIN_PREV),
                current,
                ptr::null_mut(),
            );
            frame_insert(h, frame, current_frame);
        }
        if window != previous {
            win_remove(h, window, ptr::null_mut());
            frame_remove(h, frame);
            win_append(h, previous, window, ptr::null_mut());
            if previous_frame.is_null() {
                frame_insert(
                    h,
                    load(
                        load(frame, crate::value::window::FRAME_PARENT),
                        crate::value::window::FRAME_CHILD,
                    ),
                    frame,
                );
            } else {
                frame_append(h, previous_frame, frame);
            }
        }
        for offset in [
            crate::value::window::WIN_STATUS_HEIGHT,
            crate::value::window::WIN_VSEP,
            crate::value::window::WIN_HSEP,
        ] {
            swap_window_field(h, current, window, offset);
        }
        frame_fix_height(h, current);
        frame_fix_height(h, window);
        frame_fix_width(h, current);
        frame_fix_width(h, window);
        win_comp_pos(h);
        if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) != *h.current_buf() {
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        } else if *h.visual_active() {
            *field::<crate::value::mbyte::Position>(window, h.win_cursor()) =
                load(*h.current_win(), h.win_cursor());
        }
        enter_window(h, window, true);
        crate::value::window::eval_retired::reovim_window_redraw_level(
            *h.current_win(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_win_exchange,win_exchange,(count:i32)->());
unsafe fn win_rotate(h: &WindowHost, upwards: bool, mut count: i32) {
    unsafe {
        let current = *h.current_win();
        if load::<bool>(current, crate::value::window::WIN_FLOATING) {
            h.move_error(0);
            return;
        }
        if count <= 0 || one_window(h, current, ptr::null_mut()) {
            crate::input::buffer::retired::beep_flush();
            return;
        }
        let parent = load::<*mut c_void>(
            load(current, crate::value::window::WIN_FRAME),
            crate::value::window::FRAME_PARENT,
        );
        let mut frame = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
        while !frame.is_null() {
            if load::<*mut c_void>(frame, crate::value::window::FRAME_WIN).is_null() {
                h.move_error(1);
                return;
            }
            frame = load(frame, crate::value::window::FRAME_NEXT);
        }
        let mut moved = ptr::null_mut();
        let mut last = ptr::null_mut();
        while count != 0 {
            count -= 1;
            if upwards {
                frame = load(parent, crate::value::window::FRAME_CHILD);
                moved = load(frame, crate::value::window::FRAME_WIN);
                win_remove(h, moved, ptr::null_mut());
                frame_remove(h, frame);
                while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
                last = load(frame, crate::value::window::FRAME_WIN);
                win_append(h, last, moved, ptr::null_mut());
                frame_append(h, frame, load(moved, crate::value::window::WIN_FRAME));
            } else {
                frame = load(current, crate::value::window::WIN_FRAME);
                while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
                moved = load(frame, crate::value::window::FRAME_WIN);
                last = load(moved, crate::value::window::WIN_PREV);
                win_remove(h, moved, ptr::null_mut());
                frame_remove(h, frame);
                let first = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
                win_append(
                    h,
                    load(
                        load(first, crate::value::window::FRAME_WIN),
                        crate::value::window::WIN_PREV,
                    ),
                    moved,
                    ptr::null_mut(),
                );
                frame_insert(h, first, frame);
            }
            swap_window_field(h, last, moved, crate::value::window::WIN_STATUS_HEIGHT);
            swap_window_field(h, last, moved, crate::value::window::WIN_HSEP);
            frame_fix_height(h, moved);
            frame_fix_height(h, last);
            swap_window_field(h, last, moved, crate::value::window::WIN_VSEP);
            frame_fix_width(h, moved);
            frame_fix_width(h, last);
            win_comp_pos(h);
        }
        *field::<bool>(moved, super::WIN_POS_CHANGED) = true;
        *field::<bool>(last, super::WIN_POS_CHANGED) = true;
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_win_rotate,win_rotate,(upwards:bool,count:i32)->());
unsafe fn win_move_after(h: &WindowHost, moved: *mut c_void, after: *mut c_void) {
    unsafe {
        if moved == after {
            return;
        }
        if load::<*mut c_void>(after, crate::value::window::WIN_NEXT) != moved {
            let frame = load::<*mut c_void>(moved, crate::value::window::WIN_FRAME);
            let after_frame = load::<*mut c_void>(after, crate::value::window::WIN_FRAME);
            if load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT)
                != load::<*mut c_void>(after_frame, crate::value::window::FRAME_PARENT)
            {
                h.move_error(2);
                return;
            }
            if moved == *h.last_win() {
                let previous = load::<*mut c_void>(moved, crate::value::window::WIN_PREV);
                swap_window_field(h, previous, moved, crate::value::window::WIN_STATUS_HEIGHT);
                swap_window_field(h, previous, moved, crate::value::window::WIN_HSEP);
                if load::<i32>(previous, crate::value::window::WIN_VSEP) == 1 {
                    *field::<i32>(previous, crate::value::window::WIN_VSEP) = 0;
                    *field::<i32>(
                        load(previous, crate::value::window::WIN_FRAME),
                        crate::value::window::FRAME_WIDTH,
                    ) -= 1;
                    *field::<i32>(moved, crate::value::window::WIN_VSEP) = 1;
                    *field::<i32>(frame, crate::value::window::FRAME_WIDTH) += 1;
                }
            } else if after == *h.last_win() {
                swap_window_field(h, moved, after, crate::value::window::WIN_STATUS_HEIGHT);
                swap_window_field(h, moved, after, crate::value::window::WIN_HSEP);
                if load::<i32>(moved, crate::value::window::WIN_VSEP) == 1 {
                    *field::<i32>(after, crate::value::window::WIN_VSEP) = 1;
                    *field::<i32>(after_frame, crate::value::window::FRAME_WIDTH) += 1;
                    *field::<i32>(moved, crate::value::window::WIN_VSEP) = 0;
                    *field::<i32>(frame, crate::value::window::FRAME_WIDTH) -= 1;
                }
            }
            win_remove(h, moved, ptr::null_mut());
            frame_remove(h, frame);
            win_append(h, after, moved, ptr::null_mut());
            frame_append(h, after_frame, frame);
            win_comp_pos(h);
            crate::value::window::eval_retired::reovim_window_redraw_level(
                *h.current_win(),
                crate::value::window::UPDATE_INVALID,
            );
        }
        *field::<bool>(moved, super::WIN_POS_CHANGED) = true;
        *field::<bool>(after, super::WIN_POS_CHANGED) = true;
        enter_window(h, moved, false);
    }
}
export!(reovim_win_move_after,win_move_after,(moved:*mut c_void,after:*mut c_void)->());
unsafe fn win_splitmove(h: &WindowHost, window: *mut c_void, size: i32, flags: i32) -> i32 {
    unsafe {
        let height = load::<i32>(window, crate::value::window::WIN_HEIGHT);
        if one_window(h, window, ptr::null_mut()) {
            return 1;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(window)
            || crate::value::window::frame::reovim_check_split_disallowed(window, h) == 0
        {
            return 0;
        }
        let mut direction = 0;
        let mut alternate = ptr::null_mut();
        if load::<bool>(window, crate::value::window::WIN_FLOATING) {
            win_remove(h, window, ptr::null_mut());
        } else {
            winframe_remove(h, window, &mut direction, ptr::null_mut(), &mut alternate);
            win_remove(h, window, ptr::null_mut());
            last_status(h, false);
            win_comp_pos(h);
        }
        if win_split_ins(h, size, flags, window, direction, alternate).is_null() {
            if !load::<bool>(window, crate::value::window::WIN_FLOATING) {
                winframe_restore(h, window, direction, alternate);
            }
            win_append(
                h,
                load(window, crate::value::window::WIN_PREV),
                window,
                ptr::null_mut(),
            );
            return 0;
        }
        if size == 0
            && flags & crate::value::window::SPLIT_VERTICAL == 0
            && tabpage_win_valid(h, *h.current_tab(), window)
            && !load::<bool>(window, crate::value::window::WIN_FLOATING)
        {
            win_setheight_win(h, height, window);
            if *h.equal_always() != 0 {
                win_equal(
                    h,
                    *h.current_win(),
                    *h.current_win() == window,
                    i32::from(b'v'),
                );
            }
        }
        1
    }
}
export!(reovim_win_splitmove,win_splitmove,(window:*mut c_void,size:i32,flags:i32)->i32);
unsafe fn win_split(h: &WindowHost, size: i32, mut flags: i32) -> i32 {
    unsafe {
        if crate::value::window::frame::reovim_check_split_disallowed(*h.current_win(), h) == 0 {
            return 0;
        }
        if h.may_open_tab() != 0 {
            return 1;
        }
        flags |= *h.split_modifiers();
        if flags & super::SPLIT_TOP != 0 && flags & super::SPLIT_BOTTOM != 0 {
            h.move_error(3);
            return 0;
        }
        for (flag, index) in [
            (super::SPLIT_HELP, super::SNAPSHOT_HELP),
            (super::SPLIT_QUICKFIX, super::SNAPSHOT_QUICKFIX),
        ] {
            if flags & flag != 0 {
                make_snapshot(h, index);
            } else {
                clear_snapshot(h, *h.current_tab(), index);
            }
        }
        i32::from(!win_split_ins(h, size, flags, ptr::null_mut(), 0, ptr::null_mut()).is_null())
    }
}
export!(reovim_win_split,win_split,(size:i32,flags:i32)->i32);
unsafe fn make_windows(h: &WindowHost, mut count: i32, vertical: bool) -> i32 {
    unsafe {
        let window = *h.current_win();
        let maximum = if vertical {
            ((i64::from(
                load::<i32>(window, crate::value::window::WIN_WIDTH)
                    + load::<i32>(window, crate::value::window::WIN_VSEP),
            ) - (*super::WANTED_WIDTH - *super::MIN_WIDTH)) as i32)
                / (*super::MIN_WIDTH as i32 + 1)
        } else {
            ((i64::from(
                load::<i32>(window, crate::value::window::WIN_HEIGHT)
                    + load::<i32>(window, crate::value::window::WIN_HSEP)
                    + load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT),
            ) - (*super::WANTED_HEIGHT - *h.min_height())) as i32)
                / (*h.min_height() as i32 + 1 + global_winbar_height(h))
        };
        count = count.min(maximum.max(2));
        if count > 1 {
            last_status(h, true);
        }
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut todo = count - 1;
        while todo > 0 {
            let current = *h.current_win();
            let (size, flags) = if vertical {
                let width = load::<i32>(current, crate::value::window::WIN_WIDTH);
                (
                    width - (width - todo) / (todo + 1) - 1,
                    crate::value::window::SPLIT_VERTICAL | super::SPLIT_ABOVE,
                )
            } else {
                let height = load::<i32>(current, crate::value::window::WIN_HEIGHT);
                (
                    height - (height - todo) / (todo + 1) - 1,
                    super::SPLIT_ABOVE,
                )
            };
            if win_split(h, size, flags) == 0 {
                break;
            }
            todo -= 1;
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        count - todo
    }
}
export!(reovim_make_windows,make_windows,(count:i32,vertical:bool)->i32);

unsafe fn copy_window_string(h: &WindowHost, new: *mut c_void, old: *mut c_void, offset: usize) {
    unsafe {
        let source = load::<*const u8>(old, offset);
        let copied = if source.is_null() {
            ptr::null_mut()
        } else {
            duplicate(
                &*h.values(),
                source,
                CStr::from_ptr(source.cast()).count_bytes(),
            )
        };
        *field::<*mut u8>(new, offset) = copied;
    }
}
unsafe fn win_init(h: &WindowHost, new: *mut c_void, old: *mut c_void, flags: i32) {
    unsafe {
        let buffer = load::<*mut c_void>(old, crate::value::window::WIN_BUFFER);
        *field::<*mut c_void>(new, crate::value::window::WIN_BUFFER) = buffer;
        *field::<*mut c_void>(new, super::WIN_SYNTAX) =
            field::<u8>(buffer, super::BUF_SYNTAX).cast();
        *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) += 1;
        *field::<crate::value::mbyte::Position>(new, h.win_cursor()) = load(old, h.win_cursor());
        *field::<i32>(new, crate::value::window::WIN_VALID) = 0;
        for offset in [
            crate::value::window::WIN_CURSWANT,
            crate::value::window::WIN_SET_CURSWANT,
            crate::value::window::WIN_TOPLINE,
            crate::value::window::WIN_TOPFILL,
            crate::value::window::WIN_LEFTCOL,
            super::WIN_ALT_FNUM,
            crate::value::window::WIN_WROW,
            super::WIN_FRACTION,
            super::WIN_PREV_FRACTION_ROW,
        ] {
            *field::<i32>(new, offset) = load(old, offset);
        }
        for offset in [super::WIN_PCMARK, super::WIN_PREV_PCMARK] {
            *field::<crate::value::mbyte::Position>(new, offset) = load(old, offset);
        }
        h.copy_jumps(old, new);
        if flags & super::SPLIT_NEWLOC != 0 {
            *field::<*mut c_void>(new, crate::value::window::WIN_LLIST) = ptr::null_mut();
            *field::<*mut c_void>(new, crate::value::window::WIN_LLIST_REF) = ptr::null_mut();
        } else {
            eval_retired::reovim_window_copy_loclist(old, new);
        }
        copy_window_string(h, new, old, crate::value::window::WIN_LOCALDIR);
        copy_window_string(h, new, old, super::WIN_PREVDIR);
        if **super::SPLIT_KEEP != b'c' {
            if **super::SPLIT_KEEP == b't' {
                *field::<i32>(new, crate::value::window::WIN_SKIPCOL) =
                    load(old, crate::value::window::WIN_SKIPCOL);
            }
            *field::<i32>(new, crate::value::window::WIN_BOTLINE) =
                load(old, crate::value::window::WIN_BOTLINE);
            *field::<i32>(new, super::WIN_PREV_HEIGHT) =
                load(old, crate::value::window::WIN_HEIGHT);
            *field::<i32>(new, super::WIN_PREV_ROW) = load(old, crate::value::window::WIN_ROW);
        }
        let old_tags = field::<u8>(old, super::WIN_TAGSTACK);
        let new_tags = field::<u8>(new, super::WIN_TAGSTACK);
        for index in 0..load::<i32>(old, super::WIN_TAGSTACK_LEN) {
            let source = old_tags.add(index as usize * super::TAG_SIZE);
            let target = new_tags.add(index as usize * super::TAG_SIZE);
            ptr::copy_nonoverlapping(source, target, super::TAG_SIZE);
            for offset in [super::TAG_NAME, super::TAG_USER_DATA] {
                copy_window_string(h, target.cast(), source.cast(), offset);
            }
        }
        for offset in [
            super::WIN_TAGSTACK_INDEX,
            super::WIN_TAGSTACK_LEN,
            super::WIN_CHANGELIST_INDEX,
        ] {
            *field::<i32>(new, offset) = load(old, offset);
        }
        h.copy_folding(old, new);
        win_init_some(h, new, old);
        *field::<i32>(new, crate::value::window::WIN_BAR_HEIGHT) =
            load(old, crate::value::window::WIN_BAR_HEIGHT);
    }
}
export!(reovim_win_init,win_init,(new:*mut c_void,old:*mut c_void,flags:i32)->());

unsafe fn window_layout_locked_err(h: &WindowHost, command: i32, error: *mut c_void) -> bool {
    unsafe {
        if *retired::reovim_window_split_lock() > 0 || *retired::reovim_window_close_lock() > 0 {
            let kind =
                if *retired::reovim_window_close_lock() == 0 && command == super::COMMAND_TABNEW {
                    0
                } else {
                    1
                };
            h.layout_error(error, kind);
            true
        } else {
            false
        }
    }
}
export!(reovim_window_layout_locked_err,window_layout_locked_err,(command:i32,error:*mut c_void)->bool);
unsafe fn window_layout_locked(h: &WindowHost, command: i32) -> bool {
    unsafe {
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let locked = window_layout_locked_err(h, command, ptr::addr_of_mut!(error).cast());
        if error.kind != super::ERROR_NONE {
            h.show_api_error(ptr::addr_of_mut!(error).cast());
        }
        locked
    }
}
export!(reovim_window_layout_locked,window_layout_locked,(command:i32)->bool);
unsafe fn check_split_disallowed_err(
    h: &WindowHost,
    window: *mut c_void,
    error: *mut c_void,
) -> bool {
    unsafe {
        if *retired::reovim_window_split_lock() > 0 {
            h.layout_error(error, 2);
            false
        } else if load::<i32>(
            load(window, crate::value::window::WIN_BUFFER),
            super::BUFFER_SPLIT_LOCK,
        ) != 0
        {
            h.layout_error(error, 0);
            false
        } else {
            true
        }
    }
}
export!(reovim_check_split_disallowed_err,check_split_disallowed_err,(window:*mut c_void,error:*mut c_void)->bool);
unsafe fn check_split_disallowed(h: &WindowHost, window: *mut c_void) -> i32 {
    unsafe {
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let allowed = check_split_disallowed_err(h, window, ptr::addr_of_mut!(error).cast());
        if error.kind != super::ERROR_NONE {
            h.show_api_error(ptr::addr_of_mut!(error).cast());
        }
        i32::from(allowed)
    }
}
export!(reovim_check_split_disallowed,check_split_disallowed,(window:*mut c_void)->i32);

unsafe fn equal_axis_count<const HEIGHT: bool>(
    h: &WindowHost,
    frame: *mut c_void,
    minimum: i32,
) -> i32 {
    unsafe {
        if HEIGHT {
            get_maximum_wincount(h, frame, minimum)
        } else {
            minimum / (*super::MIN_WIDTH as i32 + 1)
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn equal_frame_axis<const HEIGHT: bool>(
    h: &WindowHost,
    next_window: *mut c_void,
    current: bool,
    frame: *mut c_void,
    direction: i32,
    mut col: i32,
    mut row: i32,
    mut width: i32,
    mut height: i32,
) {
    unsafe {
        *field::<i32>(frame, crate::value::window::FRAME_WIDTH) = width;
        *field::<i32>(frame, crate::value::window::FRAME_HEIGHT) = height;
        let equal = direction != i32::from(if HEIGHT { b'h' } else { b'v' });
        let size_offset = if HEIGHT {
            crate::value::window::FRAME_HEIGHT
        } else {
            crate::value::window::FRAME_WIDTH
        };
        let staged_offset = if HEIGHT {
            super::FRAME_NEW_HEIGHT
        } else {
            super::FRAME_NEW_WIDTH
        };
        let wanted = if HEIGHT {
            *super::WANTED_HEIGHT
        } else {
            *super::WANTED_WIDTH
        };
        let minimum_option = if HEIGHT {
            *h.min_height()
        } else {
            *super::MIN_WIDTH
        };
        let size = if HEIGHT { height } else { width };
        let mut extra_separator = 0;
        let mut total_windows = 0;
        let mut next_size = 0;
        let mut room = 0;
        let mut contains_next = false;
        let no_window = usize::MAX as *mut c_void;
        if equal {
            let minimum = frame_minimum::<HEIGHT>(h, frame, no_window);
            extra_separator = if HEIGHT {
                i32::from(
                    (row + height >= *h.cmdline_row() && *h.last_status() == 0)
                        || global_stl_height(h) > 0,
                )
            } else {
                i32::from(col + width == *h.columns())
            };
            total_windows = equal_axis_count::<HEIGHT>(h, frame, minimum + extra_separator);
            contains_next = frame_has_win(frame, next_window);
            let needed = frame_minimum::<HEIGHT>(h, frame, next_window);
            room = size - needed;
            if room < 0 {
                next_size = wanted as i32 + room;
                room = 0;
            } else {
                next_size = -1;
                let mut child = load::<*mut c_void>(frame, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    if fixed_frame::<HEIGHT>(child) {
                        let minimum = frame_minimum::<HEIGHT>(h, child, no_window);
                        let mut retained = load::<i32>(child, size_offset);
                        if frame_has_win(child, next_window) {
                            room += wanted as i32 - minimum_option as i32;
                            next_size = 0;
                            retained = retained.max(wanted as i32);
                        } else {
                            let separator =
                                if load::<*mut c_void>(child, crate::value::window::FRAME_NEXT)
                                    .is_null()
                                {
                                    extra_separator
                                } else {
                                    0
                                };
                            total_windows -=
                                equal_axis_count::<HEIGHT>(h, child, minimum + separator);
                        }
                        room -= retained - minimum;
                        if room < 0 {
                            retained += room;
                            room = 0;
                        }
                        *field::<i32>(child, staged_offset) = retained;
                    }
                    child = load(child, crate::value::window::FRAME_NEXT);
                }
                if next_size == -1 {
                    if !contains_next {
                        next_size = 0;
                    } else if total_windows > 1
                        && i64::from((room + total_windows - 2) / (total_windows - 1)) > wanted
                    {
                        next_size = (i64::from(room)
                            + wanted
                            + i64::from(total_windows - 1) * minimum_option
                            + i64::from(total_windows - 1))
                            as i32
                            / total_windows;
                        room -= next_size - wanted as i32;
                    } else {
                        next_size = wanted as i32;
                    }
                }
            }
            if contains_next {
                total_windows -= 1;
            }
        }
        let mut child = load::<*mut c_void>(frame, crate::value::window::FRAME_CHILD);
        while !child.is_null() {
            let following = load::<*mut c_void>(child, crate::value::window::FRAME_NEXT);
            let mut window_count = 1;
            let new_size;
            if following.is_null() {
                new_size = if HEIGHT { height } else { width };
            } else if !equal {
                new_size = load(child, size_offset);
            } else if fixed_frame::<HEIGHT>(child) {
                new_size = load(child, staged_offset);
                window_count = 0;
            } else {
                let minimum = frame_minimum::<HEIGHT>(h, child, no_window);
                let separator = if following.is_null() {
                    extra_separator
                } else {
                    0
                };
                window_count = equal_axis_count::<HEIGHT>(h, child, minimum + separator);
                let needed = frame_minimum::<HEIGHT>(h, child, next_window);
                let has_next = contains_next && frame_has_win(child, next_window);
                if has_next {
                    window_count -= 1;
                }
                let mut assigned = if total_windows == 0 {
                    room
                } else {
                    (window_count * room + total_windows / 2) / total_windows
                };
                if has_next {
                    next_size -= wanted as i32 - (needed - minimum);
                    if !HEIGHT {
                        next_size = next_size.max(0);
                    }
                    assigned += next_size;
                    room -= assigned - next_size;
                } else {
                    room -= assigned;
                }
                new_size = assigned + minimum;
            }
            if !current
                || equal
                || !load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT).is_null()
                || new_size != load::<i32>(child, size_offset)
                || frame_has_win(child, next_window)
            {
                win_equal_rec(
                    h,
                    next_window,
                    current,
                    child,
                    direction,
                    col,
                    row,
                    if HEIGHT { width } else { new_size },
                    if HEIGHT { new_size } else { height },
                );
            }
            if HEIGHT {
                row += new_size;
                height -= new_size;
            } else {
                col += new_size;
                width -= new_size;
            }
            total_windows -= window_count;
            child = following;
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn win_equal_rec(
    h: &WindowHost,
    next: *mut c_void,
    current: bool,
    frame: *mut c_void,
    direction: i32,
    col: i32,
    row: i32,
    width: i32,
    height: i32,
) {
    unsafe {
        match load::<u8>(frame, crate::value::window::FRAME_LAYOUT) {
            0 => {
                let window = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
                if load::<i32>(frame, crate::value::window::FRAME_HEIGHT) != height
                    || load::<i32>(window, crate::value::window::WIN_ROW) != row
                    || load::<i32>(frame, crate::value::window::FRAME_WIDTH) != width
                    || load::<i32>(window, crate::value::window::WIN_COL) != col
                {
                    *field::<i32>(window, crate::value::window::WIN_ROW) = row;
                    frame_new_height(h, frame, height, false, false, false);
                    *field::<i32>(window, crate::value::window::WIN_COL) = col;
                    frame_new_width(h, frame, width, false, false);
                    crate::value::window::eval_retired::reovim_window_redraw_level(
                        ptr::null_mut(),
                        crate::value::window::UPDATE_INVALID,
                    );
                }
            }
            1 => equal_frame_axis::<false>(
                h, next, current, frame, direction, col, row, width, height,
            ),
            _ => equal_frame_axis::<true>(
                h, next, current, frame, direction, col, row, width, height,
            ),
        }
    }
}
unsafe fn win_equal(h: &WindowHost, next: *mut c_void, current: bool, mut direction: i32) {
    unsafe {
        if direction == 0 {
            direction = i32::from(**super::EQUAL_DIRECTION);
        }
        let target = if next.is_null() {
            *h.current_win()
        } else {
            next
        };
        win_equal_rec(
            h,
            target,
            current,
            *h.topframe(),
            direction,
            0,
            tabline_height(h),
            *h.columns(),
            load(*h.topframe(), crate::value::window::FRAME_HEIGHT),
        );
        if !crate::value::window::eval_retired::reovim_window_aucmd(next) {
            win_fix_scroll(h, true);
        }
    }
}
export!(reovim_win_equal,win_equal,(next:*mut c_void,current:bool,direction:i32)->());

unsafe fn can_close_floating_windows(h: &WindowHost, tab: *mut c_void) -> bool {
    unsafe {
        let mut window = if tab.is_null() {
            *h.last_win()
        } else {
            load(tab, super::TAB_LAST)
        };
        while load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
            if crate::value::window::eval_retired::reovim_window_buffer_changed(buffer)
                && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) <= 1
                && !h.buffer_hide(buffer)
            {
                return false;
            }
            window = load(window, crate::value::window::WIN_PREV);
        }
        true
    }
}
export!(reovim_can_close_floating_windows,can_close_floating_windows,(tab:*mut c_void)->bool);
unsafe fn can_close_in_cmdwin(h: &WindowHost, window: *mut c_void, error: *mut c_void) -> bool {
    unsafe {
        if *h.cmdwin_type() != 0 {
            if window == *h.command_win() {
                *h.cmdwin_result() = super::CTRL_C;
                return false;
            }
            if window == *h.cmdwin_old_win() {
                h.layout_error(error, 3);
                return false;
            }
        }
        true
    }
}
export!(reovim_can_close_in_cmdwin,can_close_in_cmdwin,(window:*mut c_void,error:*mut c_void)->bool);
unsafe fn win_close_buffer(
    h: &WindowHost,
    window: *mut c_void,
    action: i32,
    abort_if_last: bool,
) -> bool {
    unsafe {
        if !load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null() {
            h.reset_syntax(window);
        }
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !buffer.is_null()
            && h.buffer_type(buffer, false)
            && load::<i32>(buffer, crate::value::window::BUF_WINDOWS) == 1
        {
            *field::<i32>(buffer, crate::value::window::BUF_LISTED) = 0;
        }
        let mut result = false;
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !buffer.is_null() {
            let mut reference = core::mem::MaybeUninit::<BufferRef>::uninit();
            eval_retired::reovim_window_set_buffer_ref(
                reference.as_mut_ptr().cast(),
                *h.current_buf(),
            );
            *field::<bool>(window, crate::value::window::WIN_LOCKED) = true;
            result = close_buffer(h, window, buffer, action, abort_if_last, true);
            if win_valid_any_tab(h, window) {
                *field::<bool>(window, crate::value::window::WIN_LOCKED) = false;
            }
            if !bufref_valid(h, reference.as_mut_ptr().cast::<BufferRef>()) {
                *h.current_buf() = *h.first_buffer();
            }
        }
        result
    }
}
export!(reovim_win_close_buffer,win_close_buffer,(window:*mut c_void,action:i32,abort_if_last:bool)->bool);
unsafe fn win_unclose_buffer(
    h: &WindowHost,
    window: *mut c_void,
    reference: *mut BufferRef,
    decremented: bool,
) {
    unsafe {
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if buffer.is_null() {
            *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER) = *h.first_buffer();
            *field::<i32>(*h.first_buffer(), crate::value::window::BUF_WINDOWS) += 1;
            if window == *h.current_win() {
                *h.current_buf() = load(window, crate::value::window::WIN_BUFFER);
            }
            win_init_empty(h, window);
        } else if decremented
            && buffer == (*reference).buffer
            && bufref_valid(h, reference.cast::<BufferRef>())
        {
            *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) += 1;
        }
    }
}
export!(reovim_win_unclose_buffer,win_unclose_buffer,(window:*mut c_void,reference:*mut BufferRef,decremented:bool)->());
unsafe fn trigger_winnewpre(h: &WindowHost) {
    unsafe {
        *retired::reovim_window_split_lock() += 1;
        *retired::reovim_window_close_lock() += 1;
        h.autocmd_null(super::EVENT_WINNEWPRE);
        *retired::reovim_window_split_lock() -= 1;
        *retired::reovim_window_close_lock() -= 1;
    }
}
export!(reovim_trigger_winnewpre,trigger_winnewpre,()->());
unsafe fn do_autocmd_winclosed(h: &WindowHost, window: *mut c_void) {
    static mut RECURSIVE: bool = false;
    unsafe {
        if RECURSIVE
            || !crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINCLOSED)
        {
            return;
        }
        RECURSIVE = true;
        let name = WindowDecimal::new(i64::from(load::<i32>(
            window,
            crate::value::window::WIN_HANDLE,
        )));
        h.autocmd_named(
            super::EVENT_WINCLOSED,
            name.as_ptr(),
            load(window, crate::value::window::WIN_BUFFER),
        );
        RECURSIVE = false;
    }
}
export!(reovim_do_autocmd_winclosed,do_autocmd_winclosed,(window:*mut c_void)->());
unsafe fn trigger_tabclosedpre(h: &WindowHost, tab: *mut c_void) {
    static mut RECURSIVE: bool = false;
    unsafe {
        let previous = *h.current_tab();
        if !crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_TABCLOSEDPRE)
            || RECURSIVE
        {
            return;
        }
        if valid_tabpage(h, tab) {
            goto_tabpage_tp(h, tab, false, false);
        }
        RECURSIVE = true;
        *retired::reovim_window_split_lock() += 1;
        *retired::reovim_window_close_lock() += 1;
        h.autocmd_null(super::EVENT_TABCLOSEDPRE);
        *retired::reovim_window_split_lock() -= 1;
        *retired::reovim_window_close_lock() -= 1;
        RECURSIVE = false;
        let target = if valid_tabpage(h, previous) {
            previous
        } else {
            *h.first_tab()
        };
        goto_tabpage_tp(h, target, false, false);
    }
}
export!(reovim_trigger_tabclosedpre,trigger_tabclosedpre,(tab:*mut c_void)->());

unsafe fn swbuf_goto_win_with_buf(h: &WindowHost, buffer: *mut c_void) -> *mut c_void {
    unsafe {
        if buffer.is_null() {
            return ptr::null_mut();
        }
        let mut window = ptr::null_mut();
        if *h.switchbuf_flags() & crate::value::window::SWITCHBUF_USEOPEN != 0 {
            window = buf_jump_open_win(h, buffer);
        }
        if window.is_null() && *h.switchbuf_flags() & crate::value::window::SWITCHBUF_USETAB != 0 {
            window = buf_jump_open_tab(h, buffer);
        }
        window
    }
}
export!(reovim_swbuf_goto_win_with_buf,swbuf_goto_win_with_buf,(buffer:*mut c_void)->*mut c_void);
unsafe fn may_open_tabpage(h: &WindowHost) -> i32 {
    unsafe {
        let number = if *h.tab_modifier() == 0 {
            *super::POSTPONED_TAB
        } else {
            *h.tab_modifier()
        };
        if number == 0 {
            return 0;
        }
        *h.tab_modifier() = 0;
        *super::POSTPONED_TAB = 0;
        let status =
            i32::from(!win_new_tabpage(h, number, ptr::null(), true, ptr::null_mut()).is_null());
        if status != 0 {
            h.autocmd(super::EVENT_TABNEWENTERED);
        }
        status
    }
}
export!(reovim_may_open_tabpage,may_open_tabpage,()->i32);
unsafe fn close_windows(h: &WindowHost, buffer: *mut c_void, keep_current: bool) {
    unsafe {
        *h.redrawing_disabled() += 1;
        'closing: {
            let mut window = *h.last_win();
            while !window.is_null()
                && (crate::value::window::eval_retired::reovim_window_aucmd(*h.last_win())
                    || !one_window(h, window, ptr::null_mut()))
            {
                let window_buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
                if window_buffer == buffer
                    && (!keep_current || window != *h.current_win())
                    && !load::<bool>(window, crate::value::window::WIN_LOCKED)
                    && load::<i32>(window_buffer, crate::value::window::BUFFER_LOCKED) <= 0
                {
                    if window_layout_locked(h, crate::value::window::COMMAND_SIZE) {
                        break 'closing;
                    }
                    if win_close(h, window, false, false) == 0 {
                        break;
                    }
                    window = *h.last_win();
                } else {
                    window = load(window, crate::value::window::WIN_PREV);
                }
            }
            let mut tab = *h.first_tab();
            while !tab.is_null() {
                let mut next = load::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
                if tab != *h.current_tab() {
                    window = load(tab, super::TAB_LAST);
                    while !window.is_null() {
                        let window_buffer =
                            load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
                        if window_buffer == buffer
                            && !load::<bool>(window, crate::value::window::WIN_LOCKED)
                            && load::<i32>(window_buffer, crate::value::window::BUFFER_LOCKED) <= 0
                        {
                            if window_layout_locked(h, crate::value::window::COMMAND_SIZE) {
                                break 'closing;
                            }
                            if !close_other_tab(h, window, false, tab, false) {
                                break 'closing;
                            }
                            next = *h.first_tab();
                            break;
                        }
                        window = load(window, crate::value::window::WIN_PREV);
                    }
                }
                tab = next;
            }
        }
        *h.redrawing_disabled() -= 1;
    }
}
export!(reovim_close_windows,close_windows,(buffer:*mut c_void,keep_current:bool)->());
unsafe fn close_last_window_tabpage(
    h: &WindowHost,
    window: *mut c_void,
    mut free_buffer: bool,
    previous: *mut c_void,
) -> bool {
    unsafe {
        if *h.first_win() != *h.last_win() {
            return false;
        }
        let old_buffer = *h.current_buf();
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !buffer.is_null()
            && !load::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL).is_null()
        {
            free_buffer = false;
        }
        goto_tabpage_tp(h, alt_tabpage(h), false, !buffer.is_null());
        if *h.current_tab() != previous
            && valid_tabpage(h, previous)
            && load::<*mut c_void>(previous, crate::value::window::TAB_FIRST) == window
        {
            close_other_tab(h, window, free_buffer, previous, false);
        }
        entering_window(h, *h.current_win());
        h.autocmd(super::EVENT_WINENTER);
        h.autocmd(super::EVENT_TABENTER);
        if old_buffer != *h.current_buf() {
            h.autocmd(super::EVENT_BUFENTER);
        }
        true
    }
}
export!(reovim_close_last_window_tabpage,close_last_window_tabpage,(window:*mut c_void,free_buffer:bool,previous:*mut c_void)->bool);

unsafe fn win_fix_current_dir(h: &WindowHost) {
    unsafe {
        let local = load::<*mut u8>(*h.current_win(), crate::value::window::WIN_LOCALDIR);
        let new_dir = if local.is_null() {
            load(*h.current_tab(), crate::value::window::TAB_LOCALDIR)
        } else {
            local
        };
        // Without a local target or saved global directory, cwd is never consumed.
        if new_dir.is_null() && (*super::GLOBAL_DIR).is_null() {
            return;
        }
        let mut stack = core::mem::MaybeUninit::<[u8; 4096]>::uninit();
        let mut dynamic = Vec::<u8>::new();
        let cwd = if crate::value::window::PATH_SIZE <= 4096 {
            stack.as_mut_ptr().cast::<u8>()
        } else {
            dynamic.resize(crate::value::window::PATH_SIZE, 0);
            dynamic.as_mut_ptr()
        };
        if h.dirname(cwd, crate::value::window::PATH_SIZE) != 1 {
            *cwd = 0;
        }
        if !new_dir.is_null() {
            if (*super::GLOBAL_DIR).is_null() && *cwd != 0 {
                *super::GLOBAL_DIR =
                    duplicate(&*h.values(), cwd, CStr::from_ptr(cwd.cast()).count_bytes());
            }
            let differs = eval_retired::reovim_window_path_compare(new_dir, cwd) != 0;
            if *h.acd() == 0 && differs {
                let scope = i32::from(
                    load::<*mut u8>(*h.current_win(), crate::value::window::WIN_LOCALDIR).is_null(),
                );
                eval_retired::reovim_window_dirchanged(new_dir, scope, true);
            }
            if h.chdir(new_dir) == 0 && *h.acd() == 0 && differs {
                let scope = i32::from(
                    load::<*mut u8>(*h.current_win(), crate::value::window::WIN_LOCALDIR).is_null(),
                );
                eval_retired::reovim_window_dirchanged(new_dir, scope, false);
            }
            *super::LAST_CHDIR_REASON = ptr::null_mut();
            eval_retired::reovim_window_shorten_names();
        } else if !(*super::GLOBAL_DIR).is_null() {
            let differs = eval_retired::reovim_window_path_compare(*super::GLOBAL_DIR, cwd) != 0;
            if *h.acd() == 0 && differs {
                eval_retired::reovim_window_dirchanged(*super::GLOBAL_DIR, 2, true);
            }
            if h.chdir(*super::GLOBAL_DIR) == 0 && *h.acd() == 0 && differs {
                eval_retired::reovim_window_dirchanged(*super::GLOBAL_DIR, 2, false);
            }
            crate::allocation::xfree((*super::GLOBAL_DIR).cast());
            *super::GLOBAL_DIR = ptr::null_mut();
            *super::LAST_CHDIR_REASON = ptr::null_mut();
            eval_retired::reovim_window_shorten_names();
        }
    }
}
export!(reovim_win_fix_current_dir,win_fix_current_dir,()->());
unsafe fn aucmd_window_slot(index: usize) -> *mut *mut c_void {
    unsafe {
        field::<*mut c_void>(
            (*super::AUCMD_ITEMS)
                .cast::<u8>()
                .add(index * super::AUCMD_SIZE)
                .cast(),
            super::AUCMD_WINDOW,
        )
    }
}
unsafe fn win_free_all(h: &WindowHost) {
    unsafe {
        *h.cmdwin_type().cast_mut() = 0;
        *h.cmdwin_buffer() = ptr::null_mut();
        *h.command_win() = ptr::null_mut();
        *h.cmdwin_old_win() = ptr::null_mut();
        while !load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null() {
            h.close_current_tab();
        }
        while !(*h.last_win()).is_null()
            && load::<bool>(*h.last_win(), crate::value::window::WIN_FLOATING)
        {
            let window = *h.last_win();
            win_remove(h, window, ptr::null_mut());
            let mut direction = 0;
            win_free_mem(h, window, &mut direction, ptr::null_mut());
            let mut index = 0;
            while index < *super::AUCMD_COUNT {
                let slot = aucmd_window_slot(index);
                if *slot == window {
                    *slot = ptr::null_mut();
                }
                index += 1;
            }
        }
        let mut index = 0;
        while index < *super::AUCMD_COUNT {
            let window = *aucmd_window_slot(index);
            if !window.is_null() {
                let mut direction = 0;
                win_free_mem(h, window, &mut direction, ptr::null_mut());
                *aucmd_window_slot(index) = ptr::null_mut();
            }
            index += 1;
        }
        eval_retired::reovim_window_destroy_aucmd_vec();
        while !(*h.first_win()).is_null() {
            let mut direction = 0;
            win_free_mem(h, *h.first_win(), &mut direction, ptr::null_mut());
        }
        *h.current_win() = ptr::null_mut();
    }
}
export!(reovim_win_free_all,win_free_all,()->());

unsafe fn merge_win_config(h: &WindowHost, destination: *mut c_void, source: *mut c_void) {
    unsafe {
        for offset in [super::CONFIG_TITLE, super::CONFIG_FOOTER] {
            let old = field::<u8>(destination, offset).cast::<c_void>();
            let new = field::<u8>(source, offset).cast::<c_void>();
            if load::<*mut c_void>(old, super::TEXT_ITEMS)
                != load::<*mut c_void>(new, super::TEXT_ITEMS)
            {
                h.clear_virttext(old);
            }
        }
        ptr::copy(
            source.cast::<u8>(),
            destination.cast::<u8>(),
            crate::value::window::CONFIG_SIZE,
        );
    }
}
export!(reovim_merge_win_config,merge_win_config,(destination:*mut c_void,source:*mut c_void)->());
unsafe fn clear_float_config(h: &WindowHost, config: *mut c_void, free_fields: bool) {
    unsafe {
        let style = load::<i32>(config, super::CONFIG_STYLE);
        let command_offset = load::<i32>(config, crate::value::window::CONFIG_CMDLINE_OFFSET);
        if free_fields {
            let mut stack = core::mem::MaybeUninit::<[usize; 128]>::uninit();
            let mut dynamic = Vec::<usize>::new();
            let default =
                if crate::value::window::CONFIG_SIZE <= core::mem::size_of::<[usize; 128]>() {
                    stack.as_mut_ptr().cast::<c_void>()
                } else {
                    dynamic.resize(
                        crate::value::window::CONFIG_SIZE.div_ceil(core::mem::size_of::<usize>()),
                        0,
                    );
                    dynamic.as_mut_ptr().cast()
                };
            crate::value::window::eval_retired::reovim_window_init_config(default);
            merge_win_config(h, config, default);
        } else {
            crate::value::window::eval_retired::reovim_window_init_config(config);
        }
        *field::<i32>(config, super::CONFIG_STYLE) = style;
        *field::<i32>(config, crate::value::window::CONFIG_CMDLINE_OFFSET) = command_offset;
    }
}
export!(reovim_clear_float_config,clear_float_config,(config:*mut c_void,free_fields:bool)->());

unsafe fn alloc_tabpage(h: &WindowHost) -> *mut c_void {
    static mut LAST_HANDLE: i32 = 0;
    unsafe {
        let tab = crate::allocation::xcalloc(1, super::TAB_SIZE);
        LAST_HANDLE = LAST_HANDLE.wrapping_add(1);
        *field::<i32>(tab, crate::value::window::TAB_HANDLE) = LAST_HANDLE;
        retired::reovim_window_register_tab(tab);
        let vars = reovim_tv_dict_alloc(h.values());
        *field::<*mut Dict>(tab, crate::value::window::TAB_VARS) = vars;
        h.init_vars(
            vars,
            field::<u8>(tab, crate::value::window::TAB_WINVAR).cast(),
        );
        *field::<bool>(tab, crate::value::window::TAB_DIFF_INVALID) = true;
        *field::<i64>(tab, super::TAB_CH_USED) = *h.command_height();
        tab
    }
}
export!(reovim_alloc_tabpage,alloc_tabpage,()->*mut c_void);
unsafe fn win_alloc(h: &WindowHost, after: *mut c_void, hidden: bool) -> *mut c_void {
    unsafe {
        let window = crate::allocation::xcalloc(1, super::WIN_SIZE);
        let id = retired::reovim_window_last_win_id();
        *id = id.read().wrapping_add(1);
        *field::<i32>(window, crate::value::window::WIN_HANDLE) = *id;
        retired::reovim_window_register_window(window);
        *field::<bool>(window, super::GRID_MOUSE) = true;
        h.assign_grid(field::<u8>(window, crate::value::window::WIN_GRID).cast());
        let vars = reovim_tv_dict_alloc(h.values());
        *field::<*mut Dict>(window, crate::value::window::WIN_VARS) = vars;
        h.init_vars(
            vars,
            field::<u8>(window, crate::value::window::WIN_WINVAR).cast(),
        );
        crate::value::window::eval_retired::reovim_window_block(true);
        if !hidden {
            let mut tab = ptr::null_mut();
            if !after.is_null() {
                tab = win_find_tabpage(h, after);
                if tab == *h.current_tab() {
                    tab = ptr::null_mut();
                }
            }
            win_append(h, after, window, tab);
        }
        *field::<i32>(window, crate::value::window::WIN_COL) = 0;
        *field::<i32>(window, crate::value::window::WIN_WIDTH) = *h.columns();
        *field::<i32>(window, crate::value::window::WIN_TOPLINE) = 1;
        *field::<i32>(window, crate::value::window::WIN_TOPFILL) = 0;
        *field::<i32>(window, crate::value::window::WIN_BOTLINE) = 2;
        (*field::<crate::value::mbyte::Position>(window, h.win_cursor())).line = 1;
        *field::<i32>(window, crate::value::window::WIN_SCBIND_POS) = 1;
        *field::<bool>(window, crate::value::window::WIN_FLOATING) = false;
        crate::value::window::eval_retired::reovim_window_init_config(
            field::<u8>(window, crate::value::window::WIN_CONFIG).cast(),
        );
        *field::<bool>(window, super::WIN_VIEWPORT_INVALID) = true;
        *field::<i32>(window, super::WIN_VIEWPORT_TOPLINE) = 1;
        *field::<i32>(window, crate::value::window::WIN_NS_HL) = -1;
        eval_retired::reovim_window_init_namespace_set(window);
        for offset in [
            crate::value::window::WIN_SCROLLOFF,
            super::WIN_ALL_SCROLLOFF,
            super::WIN_SIDESCROLLOFF,
            super::WIN_ALL_SIDESCROLLOFF,
        ] {
            *field::<i64>(window, offset) = -1;
        }
        *field::<i32>(window, super::WIN_FRACTION) = 0;
        *field::<i32>(window, super::WIN_PREV_FRACTION_ROW) = -1;
        h.init_folds(window);
        crate::value::window::eval_retired::reovim_window_block(false);
        *field::<i32>(window, super::WIN_NEXT_MATCH_ID) = 1000;
        window
    }
}
export!(reovim_win_alloc,win_alloc,(after:*mut c_void,hidden:bool)->*mut c_void);
unsafe fn new_frame(_h: &WindowHost, window: *mut c_void) {
    unsafe {
        let frame = crate::allocation::xcalloc(1, super::FRAME_SIZE);
        *field::<*mut c_void>(window, crate::value::window::WIN_FRAME) = frame;
        *field::<u8>(frame, crate::value::window::FRAME_LAYOUT) = 0;
        *field::<*mut c_void>(frame, crate::value::window::FRAME_WIN) = window;
    }
}
export!(reovim_new_frame,new_frame,(window:*mut c_void)->());
unsafe fn win_alloc_firstwin(h: &WindowHost, old: *mut c_void) -> i32 {
    unsafe {
        *h.current_win() = win_alloc(h, ptr::null_mut(), false);
        if old.is_null() {
            *h.current_buf() = h.new_buffer();
            if (*h.current_buf()).is_null() {
                return 0;
            }
            *field::<*mut c_void>(*h.current_win(), crate::value::window::WIN_BUFFER) =
                *h.current_buf();
            *field::<*mut c_void>(*h.current_win(), super::WIN_SYNTAX) =
                field::<u8>(*h.current_buf(), super::BUF_SYNTAX).cast();
            *field::<i32>(*h.current_buf(), crate::value::window::BUF_WINDOWS) = 1;
            *field::<*mut c_void>(*h.current_win(), crate::value::window::WIN_ALIST) =
                super::GLOBAL_ALIST;
            crate::value::window::frame::reovim_win_init_empty(*h.current_win(), h);
        } else {
            win_init(h, *h.current_win(), old, 0);
            *field::<i32>(*h.current_win(), crate::value::window::WIN_SCROLLBIND) = 0;
            *field::<i32>(*h.current_win(), crate::value::window::WIN_CURSORBIND) = 0;
        }
        new_frame(h, *h.current_win());
        *h.topframe() = load(*h.current_win(), crate::value::window::WIN_FRAME);
        *field::<i32>(*h.topframe(), crate::value::window::FRAME_WIDTH) = *h.columns();
        *field::<i32>(*h.topframe(), crate::value::window::FRAME_HEIGHT) =
            *h.rows() - *h.command_height() as i32 - global_stl_height(h);
        1
    }
}
export!(reovim_win_alloc_firstwin,win_alloc_firstwin,(old:*mut c_void)->i32);
unsafe fn win_alloc_first(h: &WindowHost) {
    unsafe {
        if win_alloc_firstwin(h, ptr::null_mut()) == 0 {
            std::process::abort();
        }
        *h.first_tab() = alloc_tabpage(h);
        *h.current_tab() = *h.first_tab();
        unuse_tabpage(h, *h.first_tab());
    }
}
export!(reovim_win_alloc_first,win_alloc_first,()->());

unsafe fn win_free(h: &WindowHost, window: *mut c_void, tab: *mut c_void) {
    unsafe {
        retired::reovim_window_unregister_window(window);
        h.clear_folds(window);
        eval_retired::reovim_window_unlink_alist(load(window, crate::value::window::WIN_ALIST));
        crate::value::window::eval_retired::reovim_window_block(true);
        eval_retired::reovim_window_destroy_namespace_set(window);
        for offset in [
            crate::value::window::WIN_ONEBUF_OPTIONS,
            super::WIN_ALLBUF_OPTIONS,
        ] {
            h.clear_options(field::<u8>(window, offset).cast());
        }
        for offset in [super::WIN_MULTISPACE, super::WIN_LEADMULTISPACE] {
            crate::allocation::xfree(load(window, offset));
        }
        let variables = load::<*mut Dict>(window, crate::value::window::WIN_VARS);
        h.vars_clear(ptr::addr_of_mut!((*variables).table));
        crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*variables).table));
        h.unref_var_dict(variables);
        if *h.prev_win() == window {
            *h.prev_win() = ptr::null_mut();
        }
        let mut page = *h.first_tab();
        while !page.is_null() {
            if load::<*mut c_void>(page, crate::value::window::TAB_PREV) == window {
                *field::<*mut c_void>(page, crate::value::window::TAB_PREV) = ptr::null_mut();
            }
            page = load(page, crate::value::window::TAB_NEXT);
        }
        crate::allocation::xfree(load(window, crate::value::window::WIN_LINES));
        for index in 0..load::<i32>(window, super::WIN_TAGSTACK_LEN) {
            eval_retired::reovim_window_clear_tag_entry(
                field::<u8>(window, super::WIN_TAGSTACK)
                    .add(index as usize * super::TAG_SIZE)
                    .cast(),
            );
        }
        for offset in [crate::value::window::WIN_LOCALDIR, super::WIN_PREVDIR] {
            crate::allocation::xfree(load(window, offset));
        }
        for (items, size) in [
            (
                crate::value::window::WIN_STATUS_CLICK,
                crate::value::window::WIN_STATUS_CLICK_SIZE,
            ),
            (
                crate::value::window::WIN_BAR_CLICK,
                crate::value::window::WIN_BAR_CLICK_SIZE,
            ),
            (
                crate::value::window::WIN_STATUSCOL_CLICK,
                crate::value::window::WIN_STATUSCOL_CLICK_SIZE,
            ),
        ] {
            let pointer = load::<*mut c_void>(window, items);
            h.clear_click(pointer, load(window, size));
            crate::allocation::xfree(pointer);
        }
        let mut buffer = *h.first_buffer();
        while !buffer.is_null() {
            let count = load::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE);
            let items = load::<*mut *mut c_void>(buffer, crate::value::window::BUFFER_INFOS_ITEMS);
            let mut matched = ptr::null_mut();
            let mut matched_index = count;
            let mut null_index = count;
            for index in 0..count {
                let info = *items.add(index);
                let owner = load::<*mut c_void>(info, super::INFO_WINDOW);
                if owner == window {
                    matched = info;
                    matched_index = index;
                } else if owner.is_null() {
                    null_index = index;
                }
            }
            if !matched.is_null() {
                *field::<*mut c_void>(matched, super::INFO_WINDOW) = ptr::null_mut();
                let style = load::<i32>(
                    field::<u8>(window, crate::value::window::WIN_CONFIG).cast(),
                    super::CONFIG_STYLE,
                );
                if style == super::MINIMAL_STYLE && load::<bool>(matched, super::INFO_OPTSET) {
                    h.clear_options(field::<u8>(matched, super::INFO_OPTIONS).cast());
                    h.delete_folds(buffer, field::<u8>(matched, super::INFO_FOLDS).cast());
                    *field::<bool>(matched, super::INFO_OPTSET) = false;
                }
                if null_index < load::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE) {
                    let removed = null_index.max(matched_index);
                    free_wininfo(h, *items.add(removed), buffer);
                    let length = field::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE);
                    *length -= 1;
                    if removed < *length {
                        ptr::copy(
                            items.add(removed + 1),
                            items.add(removed),
                            *length - removed,
                        );
                    }
                }
            }
            buffer = load(buffer, crate::value::window::BUFFER_NEXT);
        }
        let config = field::<u8>(window, crate::value::window::WIN_CONFIG);
        for offset in [super::CONFIG_TITLE, super::CONFIG_FOOTER] {
            h.clear_virttext(config.add(offset).cast());
        }
        h.clear_matches(window);
        h.free_jumps(window);
        eval_retired::reovim_window_free_quickfix(window);
        crate::allocation::xfree(load(window, super::WIN_COLORCOLUMNS));
        win_free_grid(h, window, false);
        if win_valid_any_tab(h, window) {
            win_remove(h, window, tab);
        }
        if *h.autocmd_busy() {
            *field::<*mut c_void>(window, crate::value::window::WIN_NEXT) =
                *super::PENDING_FREE_WIN;
            *super::PENDING_FREE_WIN = window;
        } else {
            crate::allocation::xfree(window);
        }
        crate::value::window::eval_retired::reovim_window_block(false);
    }
}
export!(reovim_win_free,win_free,(window:*mut c_void,tab:*mut c_void)->());

unsafe fn win_enter_ext(h: &WindowHost, wp: *mut c_void, flags: i32) {
    unsafe {
        let invalid = flags & super::ENTER_INVALID != 0;
        if wp == *h.current_win() && !invalid {
            return;
        }
        let mut other_buffer = false;
        if !invalid {
            leaving_window(h, *h.current_win());
        }
        if !invalid && flags & crate::value::window::LEAVE_AUTOCMD != 0 {
            if load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) != *h.current_buf() {
                h.autocmd(super::EVENT_BUFLEAVE);
                other_buffer = true;
                if !tabpage_win_valid(h, *h.current_tab(), wp) {
                    return;
                }
            }
            h.autocmd(super::EVENT_WINLEAVE);
            if !tabpage_win_valid(h, *h.current_tab(), wp) || h.script_aborting() {
                return;
            }
        }
        if flags & crate::value::window::ENTER_UNDO != 0
            && load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) != *h.current_buf()
        {
            h.sync_undo();
        }
        if **super::SPLIT_KEEP == b'c' && !invalid {
            crate::cursor::viewport::scroll::reovim_update_topline(
                *h.current_win(),
                crate::host_tables::scroll(),
            );
        }
        let buffer = load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER);
        if buffer != *h.current_buf() {
            h.copy_buffer_options(buffer);
        }
        if !invalid {
            *h.prev_win() = *h.current_win();
            *field::<bool>(*h.current_win(), crate::value::window::WIN_REDR_STATUS) = true;
        }
        *h.current_win() = wp;
        *h.current_buf() = buffer;
        crate::cursor::reovim_check_cursor(wp, crate::host_tables::cursor());
        if !crate::value::window::eval_retired::reovim_window_virtual_active(wp) {
            (*field::<crate::value::mbyte::Position>(wp, h.win_cursor())).extra = 0;
        }
        if **super::SPLIT_KEEP == b'c' {
            crate::cursor::viewport::reovim_changed_line_abv_curs(
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            );
        } else {
            win_fix_cursor(h, h.real_state() & super::NORMAL_MODES != 0);
        }
        win_fix_current_dir(h);
        entering_window(h, *h.current_win());
        if flags & super::ENTER_NEW != 0 {
            h.autocmd(crate::value::window::EVENT_WINNEW);
        }
        if flags & crate::value::window::ENTER_AUTOCMD != 0 {
            h.autocmd(super::EVENT_WINENTER);
            if other_buffer {
                h.autocmd(super::EVENT_BUFENTER);
            }
        }
        maketitle(h);
        *field::<bool>(*h.current_win(), crate::value::window::WIN_REDR_STATUS) = true;
        *h.redraw_tabline() = true;
        if *h.restart_edit() != 0 {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                *h.current_win(),
                super::UPDATE_VALID,
            );
        }
        let current = *h.current_win();
        if load::<i32>(current, super::WIN_NORMAL_ATTR)
            != load::<i32>(current, super::WIN_NORMALNC_ATTR)
        {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                current,
                crate::value::window::UPDATE_INVALID,
            );
        }
        let previous = *h.prev_win();
        if !previous.is_null()
            && load::<i32>(previous, super::WIN_NORMAL_ATTR)
                != load::<i32>(previous, super::WIN_NORMALNC_ATTR)
        {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                previous,
                crate::value::window::UPDATE_INVALID,
            );
        }
        if i64::from(load::<i32>(current, crate::value::window::WIN_HEIGHT)) < *super::WANTED_HEIGHT
            && load::<i32>(current, crate::value::window::WIN_FIXHEIGHT) == 0
            && !load::<bool>(current, crate::value::window::WIN_FLOATING)
        {
            win_setheight_win(h, *super::WANTED_HEIGHT as i32, current);
        } else if load::<i32>(current, crate::value::window::WIN_HEIGHT) == 0 {
            win_setheight_win(h, 1, current);
        }
        if i64::from(load::<i32>(current, crate::value::window::WIN_WIDTH)) < *super::WANTED_WIDTH
            && load::<i32>(current, super::WIN_FIXWIDTH) == 0
            && !load::<bool>(current, crate::value::window::WIN_FLOATING)
        {
            win_setwidth_win(h, *super::WANTED_WIDTH as i32, current);
        }
        crate::cursor::mouse::reovim_setmouse(h.mouse());
        h.autochdir();
    }
}
export!(reovim_win_enter_ext,win_enter_ext,(wp:*mut c_void,flags:i32)->());

unsafe fn win_new_tabpage(
    h: &WindowHost,
    after: i32,
    filename: *const u8,
    enter: bool,
    first: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        let old = *h.current_tab();
        if enter && *h.cmdwin_type() != 0 {
            h.cmdwin_error();
            return ptr::null_mut();
        }
        if window_layout_locked(h, super::COMMAND_TABNEW) {
            return ptr::null_mut();
        }
        let tab = alloc_tabpage(h);
        if enter {
            if leave_tabpage(h, *h.current_buf(), true) == 0 {
                crate::allocation::xfree(tab.cast());
                return ptr::null_mut();
            }
        } else {
            unuse_tabpage(h, *h.current_tab());
            *field::<i32>(*h.current_tab(), super::TAB_OLD_ROWS) = rows_available(h) as i32;
            *h.first_win() = ptr::null_mut();
            *h.last_win() = ptr::null_mut();
        }
        copy_window_string(h, tab, old, crate::value::window::TAB_LOCALDIR);
        *h.current_tab() = tab;
        let result = win_alloc_firstwin(h, load(old, crate::value::window::TAB_CURRENT));
        debug_assert_eq!(result, 1);
        if !first.is_null() {
            *first = *h.current_win();
        }
        if after == 1 {
            *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT) = *h.first_tab();
            *h.first_tab() = tab;
        } else {
            let mut previous = old;
            if after > 0 {
                previous = *h.first_tab();
                let mut n = 2;
                while !load::<*mut c_void>(previous, crate::value::window::TAB_NEXT).is_null()
                    && n < after
                {
                    previous = load(previous, crate::value::window::TAB_NEXT);
                    n += 1;
                }
            }
            *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT) =
                load(previous, crate::value::window::TAB_NEXT);
            *field::<*mut c_void>(previous, crate::value::window::TAB_NEXT) = tab;
        }
        for offset in [
            crate::value::window::TAB_FIRST,
            super::TAB_LAST,
            crate::value::window::TAB_CURRENT,
        ] {
            *field::<*mut c_void>(tab, offset) = *h.current_win();
        }
        win_init_size(h);
        let row = tabline_height(h);
        *field::<i32>(*h.first_win(), crate::value::window::WIN_ROW) = row;
        *field::<i32>(*h.first_win(), super::WIN_PREV_ROW) = row;
        win_comp_scroll(h, *h.current_win());
        *field::<*mut c_void>(tab, crate::value::window::TAB_FRAME) = *h.topframe();
        last_status(h, false);
        let terminal = load::<*mut c_void>(*h.current_buf(), crate::value::window::BUF_TERMINAL);
        if !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        if enter {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            );
            tabpage_check_windows(h, old);
            *h.lastused_tab() = old;
            entering_window(h, *h.current_win());
            h.autocmd(crate::value::window::EVENT_WINNEW);
            h.autocmd(super::EVENT_WINENTER);
            h.autocmd_named(super::EVENT_TABNEW, filename, *h.current_buf());
            h.autocmd(super::EVENT_TABENTER);
        } else {
            unuse_tabpage(h, *h.current_tab());
            use_tabpage(h, old);
            *h.redraw_tabline() = true;
            if i64::from(load::<i32>(*h.current_tab(), super::TAB_OLD_ROWS)) != rows_available(h) {
                win_new_screen_rows(h);
            }
            let mut switch = core::mem::MaybeUninit::<SwitchWin>::uninit();
            let result = switch_win_noblock(
                h,
                switch.as_mut_ptr(),
                load(tab, crate::value::window::TAB_CURRENT),
                tab,
                true,
            );
            debug_assert_eq!(result, 1);
            h.autocmd(crate::value::window::EVENT_WINNEW);
            h.autocmd_named(super::EVENT_TABNEW, filename, *h.current_buf());
            restore_win_noblock(h, switch.as_mut_ptr(), true);
        }
        tab
    }
}
export!(reovim_win_new_tabpage,win_new_tabpage,(after:i32,filename:*const u8,enter:bool,first:*mut *mut c_void)->*mut c_void);

unsafe fn close_others(h: &WindowHost, message: i32, force: i32) {
    unsafe {
        let old = *h.current_win();
        if load::<bool>(old, crate::value::window::WIN_FLOATING) {
            if message != 0 && !*h.autocmd_busy() {
                h.close_others_message(0);
            }
            return;
        }
        if one_window(h, *h.first_win(), ptr::null_mut())
            && !load::<bool>(*h.last_win(), crate::value::window::WIN_FLOATING)
        {
            if message != 0 && !*h.autocmd_busy() {
                h.close_others_message(1);
            }
            return;
        }
        let mut window = *h.first_win();
        while tabpage_win_valid(h, *h.current_tab(), window) {
            let mut next = load::<*mut c_void>(window, crate::value::window::WIN_NEXT);
            if old != *h.current_win() && tabpage_win_valid(h, *h.current_tab(), old) {
                *h.current_win() = old;
                *h.current_buf() = load(old, crate::value::window::WIN_BUFFER);
            }
            if window == *h.current_win() {
                window = next;
                continue;
            }
            if !buf_valid(h, load(window, crate::value::window::WIN_BUFFER))
                && tabpage_win_valid(h, *h.current_tab(), window)
            {
                *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER) = ptr::null_mut();
                win_close(h, window, false, false);
                window = next;
                continue;
            }
            let abandon = h.can_abandon(load(window, crate::value::window::WIN_BUFFER), force != 0);
            if !tabpage_win_valid(h, *h.current_tab(), window) {
                window = *h.first_win();
                continue;
            }
            if !abandon {
                if message != 0
                    && (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0)
                    && *super::WRITE_ENABLED != 0
                {
                    h.dialog_changed(load(window, crate::value::window::WIN_BUFFER));
                    if !tabpage_win_valid(h, *h.current_tab(), window) {
                        next = *h.first_win();
                        window = next;
                        continue;
                    }
                }
                if crate::value::window::eval_retired::reovim_window_buffer_changed(load(
                    window,
                    crate::value::window::WIN_BUFFER,
                )) {
                    window = next;
                    continue;
                }
            }
            let buffer = load(window, crate::value::window::WIN_BUFFER);
            win_close(
                h,
                window,
                !h.buffer_hide(buffer)
                    && !crate::value::window::eval_retired::reovim_window_buffer_changed(buffer),
                false,
            );
            window = next;
        }
        if message != 0 && *h.first_win() != *h.last_win() {
            h.close_others_message(2);
        }
    }
}
export!(reovim_close_others,close_others,(message:i32,force:i32)->());

unsafe fn command_height(h: &WindowHost) {
    unsafe {
        let mut old = load::<i64>(*h.current_tab(), super::TAB_CH_USED) as i32;
        let mut frame = load::<*mut c_void>(
            lastwin_nofloating(h, ptr::null_mut()),
            crate::value::window::WIN_FRAME,
        );
        while load::<i32>(frame, crate::value::window::FRAME_WIDTH) != *h.columns()
            && !load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT).is_null()
        {
            frame = load(frame, crate::value::window::FRAME_PARENT);
        }
        while !load::<*mut c_void>(frame, super::FRAME_PREV).is_null()
            && load::<u8>(frame, crate::value::window::FRAME_LAYOUT) == 0
            && load::<i32>(
                load(frame, crate::value::window::FRAME_WIN),
                crate::value::window::WIN_FIXHEIGHT,
            ) != 0
        {
            frame = load(frame, super::FRAME_PREV);
        }
        while *h.command_height() > i64::from(old) && *retired::reovim_window_command_frame() {
            if frame.is_null() {
                h.error(5, ptr::null());
                *h.command_height().cast_mut() = i64::from(old);
                break;
            }
            let amount = ((*h.command_height() - i64::from(old)) as i32).min(
                load::<i32>(frame, crate::value::window::FRAME_HEIGHT)
                    - frame_minheight(h, frame, ptr::null_mut()),
            );
            frame_add_height(h, frame, -amount);
            old += amount;
            frame = load(frame, super::FRAME_PREV);
        }
        if *h.command_height() < i64::from(old)
            && *retired::reovim_window_command_frame()
            && !frame.is_null()
        {
            frame_add_height(h, frame, (i64::from(old) - *h.command_height()) as i32);
        }
        win_comp_pos(h);
        *super::CMDLINE_ROW_MUT = *h.rows() - *h.command_height() as i32;
        *h.redraw_cmdline() = true;
        if *h.msg_scrolled() == 0 && *super::FULL_SCREEN {
            eval_retired::reovim_window_clear_command_area();
            *h.message_row() = *h.cmdline_row();
        }
        *field::<i64>(*h.current_tab(), super::TAB_CH_USED) = *h.command_height();
        *retired::reovim_window_min_ch() = *h.command_height();
    }
}
export!(reovim_command_height,command_height,()->());

unsafe fn win_alloc_aucmd_win(h: &WindowHost, index: i32) {
    unsafe {
        // WinConfig is native ABI storage, initialized by its pinned constructor.
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        debug_assert!(crate::value::window::CONFIG_SIZE <= core::mem::size_of::<[usize; 128]>());
        let config = storage.as_mut_ptr().cast::<c_void>();
        crate::value::window::eval_retired::reovim_window_init_config(config);
        *field::<i32>(config, crate::value::window::CONFIG_WIDTH) = *h.columns();
        *field::<i32>(config, crate::value::window::CONFIG_HEIGHT) = 5;
        *field::<bool>(config, super::CONFIG_FOCUSABLE) = false;
        *field::<bool>(config, crate::value::window::CONFIG_MOUSE) = false;
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let window = new_aucmd_float(h, config, &mut error);
        let slot = (*super::AUCMD_ITEMS)
            .cast::<u8>()
            .add(index as usize * super::AUCMD_SIZE)
            .cast::<c_void>();
        *field::<*mut c_void>(slot, super::AUCMD_WINDOW) = window;
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) -= 1;
        *field::<i32>(window, crate::value::window::WIN_SCROLLBIND) = 0;
        *field::<i32>(window, crate::value::window::WIN_CURSORBIND) = 0;
    }
}
export!(reovim_win_alloc_aucmd_win,win_alloc_aucmd_win,(index:i32)->());

unsafe fn ui_ext_win_viewport(h: &WindowHost, window: *mut c_void) {
    unsafe {
        if (window != *h.current_win() && !h.multigrid())
            || !load::<bool>(window, super::WIN_VIEWPORT_INVALID)
            || load::<i32>(window, crate::value::window::WIN_REDRAW_TYPE) != 0
        {
            return;
        }
        let count = load::<i32>(
            load(window, crate::value::window::WIN_BUFFER),
            crate::value::window::BUF_LINES,
        );
        let top = load::<i32>(window, crate::value::window::WIN_TOPLINE).min(count);
        let bottom = load::<i32>(window, crate::value::window::WIN_BOTLINE).min(count);
        let skip = i64::from(load::<i32>(window, crate::value::window::WIN_SKIPCOL));
        let mut delta = 0i64;
        let mut last_top = load::<i32>(window, super::WIN_VIEWPORT_TOPLINE);
        let last_bottom = load::<i32>(window, super::WIN_VIEWPORT_BOTLINE).min(count);
        let mut last_fill = load::<i32>(window, super::WIN_VIEWPORT_TOPFILL);
        let mut last_skip = i64::from(load::<i32>(window, super::WIN_VIEWPORT_SKIPCOL));
        if last_top > count {
            delta -= i64::from(last_top - count);
            last_top = count;
            last_fill = 0;
            last_skip = i64::from(i32::MAX);
        }
        if top < last_top || (top == last_top && skip < last_skip) {
            let (mut end, mut col) = (last_top, last_skip);
            if last_top > 0 && bottom < last_top {
                delta -= i64::from(last_top - bottom);
                end = bottom;
                col = 0;
            }
            delta -= crate::cursor::plines::reovim_win_text_height(
                window,
                top,
                skip,
                &mut end,
                &mut col,
                ptr::null_mut(),
                i64::MAX,
                crate::host_tables::plines(),
            );
        } else if top > last_top || (top == last_top && skip > last_skip) {
            let (mut end, mut col) = (top, skip);
            if last_bottom > 0 && top > last_bottom {
                delta += i64::from(top - last_bottom);
                end = last_bottom;
                col = 0;
            }
            delta += crate::cursor::plines::reovim_win_text_height(
                window,
                last_top,
                last_skip,
                &mut end,
                &mut col,
                ptr::null_mut(),
                i64::MAX,
                crate::host_tables::plines(),
            );
        }
        let fill = load::<i32>(window, crate::value::window::WIN_TOPFILL);
        delta += i64::from(last_fill) - i64::from(fill);
        let actual_bottom = load::<i32>(window, crate::value::window::WIN_BOTLINE);
        let event_bottom =
            if actual_bottom == count + 1 && load::<i32>(window, super::WIN_EMPTY_ROWS) == 0 {
                count
            } else {
                actual_bottom
            };
        let cursor = load::<crate::value::mbyte::Position>(window, h.win_cursor());
        let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
        eval_retired::reovim_window_send_viewport(
            load(grid, super::SCREEN_HANDLE),
            load(window, crate::value::window::WIN_HANDLE),
            load::<i32>(window, crate::value::window::WIN_TOPLINE) - 1,
            event_bottom,
            cursor.line - 1,
            cursor.col,
            count,
            delta,
        );
        *field::<bool>(window, super::WIN_VIEWPORT_INVALID) = false;
        *field::<i32>(window, super::WIN_VIEWPORT_TOPLINE) =
            load(window, crate::value::window::WIN_TOPLINE);
        *field::<i32>(window, super::WIN_VIEWPORT_BOTLINE) = actual_bottom;
        *field::<i32>(window, super::WIN_VIEWPORT_TOPFILL) = fill;
        *field::<i32>(window, super::WIN_VIEWPORT_SKIPCOL) = skip as i32;
    }
}
export!(reovim_ui_ext_win_viewport,ui_ext_win_viewport,(window:*mut c_void)->());

unsafe fn may_trigger_win_scrolled_resized(h: &WindowHost) {
    static mut RECURSIVE: bool = false;
    unsafe {
        let resize =
            crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINRESIZED);
        let scroll =
            crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINSCROLLED);
        if RECURSIVE || !(resize || scroll) || !*retired::reovim_window_initial_snapshot() {
            return;
        }
        let mut count = 0;
        let mut first_scroll = ptr::null_mut();
        let mut first_resize = ptr::null_mut();
        check_window_scroll_resize(
            h,
            &mut count,
            &mut first_scroll,
            &mut first_resize,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        let resize = resize && count > 0;
        let scroll = scroll && !first_scroll.is_null();
        if !resize && !scroll {
            return;
        }
        let mut windows = ptr::null_mut();
        if resize {
            windows = reovim_tv_list_alloc(h.values(), count as isize);
            check_window_scroll_resize(
                h,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                windows,
                ptr::null_mut(),
            );
        }
        let mut scroll_dict = ptr::null_mut();
        if scroll {
            scroll_dict = reovim_tv_dict_alloc(h.values());
            (*scroll_dict).refs = 1;
            check_window_scroll_resize(
                h,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                scroll_dict,
            );
        }
        snapshot_windows_scroll_size(h);
        RECURSIVE = true;
        let mut resize_ref = core::mem::MaybeUninit::<BufferRef>::uninit();
        let mut scroll_ref = core::mem::MaybeUninit::<BufferRef>::uninit();
        let resize_name = if resize {
            eval_retired::reovim_window_set_buffer_ref(
                resize_ref.as_mut_ptr().cast(),
                load(first_resize, crate::value::window::WIN_BUFFER),
            );
            WindowDecimal::new(i64::from(load::<i32>(
                first_resize,
                crate::value::window::WIN_HANDLE,
            )))
        } else {
            WindowDecimal::new(0)
        };
        let scroll_name = if scroll {
            eval_retired::reovim_window_set_buffer_ref(
                scroll_ref.as_mut_ptr().cast(),
                load(first_scroll, crate::value::window::WIN_BUFFER),
            );
            WindowDecimal::new(i64::from(load::<i32>(
                first_scroll,
                crate::value::window::WIN_HANDLE,
            )))
        } else {
            WindowDecimal::new(0)
        };
        if resize {
            let mut save = core::mem::MaybeUninit::<[usize; 128]>::uninit();
            let event = h.get_event(save.as_mut_ptr().cast());
            if reovim_tv_dict_add_list(h.values(), event, c"windows".as_ptr().cast(), 7, windows)
                != 0
            {
                reovim_tv_dict_set_keys_readonly(h.values(), event);
                let buffer = if bufref_valid(h, resize_ref.as_mut_ptr().cast::<BufferRef>()) {
                    (*resize_ref.as_ptr()).buffer
                } else {
                    *h.current_buf()
                };
                h.autocmd_named(super::EVENT_WINRESIZED, resize_name.as_ptr(), buffer);
            }
            h.restore_event(event, save.as_mut_ptr().cast());
        }
        if scroll {
            let mut save = core::mem::MaybeUninit::<[usize; 128]>::uninit();
            let event = h.get_event(save.as_mut_ptr().cast());
            reovim_tv_dict_extend(h.values(), event, scroll_dict, c"move".as_ptr().cast());
            reovim_tv_dict_set_keys_readonly(h.values(), event);
            reovim_tv_dict_unref(h.values(), scroll_dict);
            let buffer = if bufref_valid(h, scroll_ref.as_mut_ptr().cast::<BufferRef>()) {
                (*scroll_ref.as_ptr()).buffer
            } else {
                *h.current_buf()
            };
            h.autocmd_named(super::EVENT_WINSCROLLED, scroll_name.as_ptr(), buffer);
            h.restore_event(event, save.as_mut_ptr().cast());
        }
        RECURSIVE = false;
    }
}
export!(reovim_may_trigger_win_scrolled_resized,may_trigger_win_scrolled_resized,()->());

unsafe fn win_set_buf(
    h: &WindowHost,
    window: *mut c_void,
    buffer: *mut c_void,
    error: *mut ApiError,
) {
    unsafe {
        let handle = load::<i32>(window, crate::value::window::WIN_HANDLE);
        let tab = win_find_tabpage(h, window);
        *h.redrawing_disabled() += 1;
        let mut switch = core::mem::MaybeUninit::<SwitchWin>::uninit();
        let mut state = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        eval_retired::reovim_api_indirect_reovim_window_try_enter(state.as_mut_ptr().cast());
        let result = switch_win_noblock(h, switch.as_mut_ptr(), window, tab, true);
        if result != 0 {
            let saved_acd = *h.acd();
            if !(*switch.as_ptr()).same {
                *h.acd().cast_mut() = 0;
            }
            h.goto_buffer(load(buffer, crate::value::window::BUF_NUMBER));
            if !(*switch.as_ptr()).same {
                *h.acd().cast_mut() = saved_acd;
            }
        }
        eval_retired::reovim_api_indirect_reovim_window_try_leave(
            state.as_mut_ptr().cast(),
            error.cast(),
        );
        if result == 0 && (*error).kind == super::ERROR_NONE {
            eval_retired::reovim_api_indirect_reovim_window_switch_error(error.cast(), handle);
        }
        crate::cursor::viewport::reovim_validate_cursor(
            *h.current_win(),
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
        restore_win_noblock(h, switch.as_mut_ptr(), true);
        *h.redrawing_disabled() -= 1;
    }
}
export!(reovim_win_set_buf,win_set_buf,(window:*mut c_void,buffer:*mut c_void,error:*mut ApiError)->());

unsafe fn cmd_with_count(
    _h: &WindowHost,
    command: *const u8,
    buffer: *mut u8,
    capacity: usize,
    count: i64,
) {
    unsafe {
        let command = CStr::from_ptr(command.cast()).to_bytes();
        let len = command.len();
        if capacity > 0 {
            let copied = len.min(capacity - 1);
            ptr::copy_nonoverlapping(command.as_ptr(), buffer, copied);
            *buffer.add(copied) = 0;
        }
        if count > 0 && len < capacity {
            let decimal = WindowDecimal::new(count);
            let digits = decimal.digits();
            let copied = digits.len().min(capacity - len - 1);
            ptr::copy_nonoverlapping(digits.as_ptr(), buffer.add(len), copied);
            *buffer.add(len + copied) = 0;
        }
    }
}
export!(reovim_cmd_with_count,cmd_with_count,(command:*const u8,buffer:*mut u8,capacity:usize,count:i64)->());

unsafe fn win_close_othertab(
    h: &WindowHost,
    window: *mut c_void,
    free_buffer: i32,
    tab: *mut c_void,
    force: bool,
) -> bool {
    unsafe {
        debug_assert_ne!(tab, *h.current_tab());
        let mut decremented = false;
        // The C path may reach leave_open before set_bufref. Its fields are never
        // read there unless close_buffer actually decremented the buffer link.
        let mut reference = BufferRef {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        if window_layout_locked(h, crate::value::window::COMMAND_SIZE) {
            return false;
        }
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if load::<bool>(window, crate::value::window::WIN_LOCKED)
            || (!buffer.is_null() && load::<i32>(buffer, crate::value::window::BUFFER_LOCKED) > 0)
        {
            return false;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(window) {
            h.close_error(1);
            return false;
        }
        let result = 'close: {
            if load::<bool>(
                load(tab, super::TAB_LAST),
                crate::value::window::WIN_FLOATING,
            ) && one_window(h, window, tab)
            {
                if force || can_close_floating_windows(h, tab) {
                    while load::<bool>(
                        load(tab, super::TAB_LAST),
                        crate::value::window::WIN_FLOATING,
                    ) {
                        let last = load::<*mut c_void>(tab, super::TAB_LAST);
                        if !win_close_othertab(
                            h,
                            last,
                            i32::from(!h.buffer_hide(load(last, crate::value::window::WIN_BUFFER))),
                            tab,
                            true,
                        ) {
                            break 'close false;
                        }
                    }
                    if !win_valid_any_tab(h, window) {
                        return false;
                    }
                } else {
                    h.close_error(3);
                    break 'close false;
                }
            }
            if !load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null() {
                do_autocmd_winclosed(h, window);
                if !win_valid_any_tab(h, window) {
                    return false;
                }
            }
            if load::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                == load::<*mut c_void>(tab, super::TAB_LAST)
                && !load::<bool>(tab, super::TAB_CLOSED_PRE)
            {
                trigger_tabclosedpre(h, tab);
                if !win_valid_any_tab(h, window) {
                    return false;
                }
            }
            let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
            eval_retired::reovim_window_set_buffer_ref(
                (&mut reference as *mut BufferRef).cast(),
                buffer,
            );
            if !buffer.is_null() {
                decremented = close_buffer(
                    h,
                    window,
                    buffer,
                    if free_buffer != 0 {
                        super::UNLOAD_BUFFER
                    } else {
                        0
                    },
                    false,
                    true,
                );
            }
            if !valid_tabpage(h, tab)
                || tab == *h.current_tab()
                || !tabpage_win_valid(h, tab, window)
            {
                break 'close false;
            }
            if load::<bool>(
                load(tab, super::TAB_LAST),
                crate::value::window::WIN_FLOATING,
            ) && one_window(h, window, tab)
            {
                h.close_error(3);
                break 'close false;
            }
            let mut freed_index = 0;
            if load::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                == load::<*mut c_void>(tab, super::TAB_LAST)
            {
                freed_index = tabpage_index(h, tab);
                let old_height = tabline_height(h);
                if tab == *h.first_tab() {
                    *h.first_tab() = load(tab, crate::value::window::TAB_NEXT);
                } else {
                    let mut previous = *h.first_tab();
                    while !previous.is_null()
                        && load::<*mut c_void>(previous, crate::value::window::TAB_NEXT) != tab
                    {
                        previous = load(previous, crate::value::window::TAB_NEXT);
                    }
                    if previous.is_null() {
                        h.close_error(4);
                        return false;
                    }
                    *field::<*mut c_void>(previous, crate::value::window::TAB_NEXT) =
                        load(tab, crate::value::window::TAB_NEXT);
                }
                *h.redraw_tabline() = true;
                if old_height != tabline_height(h) {
                    win_new_screen_rows(h);
                }
            }
            let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
            if h.multigrid() {
                h.close_grid(load(grid, super::SCREEN_HANDLE));
            }
            if load::<bool>(window, crate::value::window::WIN_FLOATING) {
                h.remove_grid(grid);
            }
            eval_retired::reovim_window_set_buffer_ref(
                (&mut reference as *mut BufferRef).cast(),
                load(window, crate::value::window::WIN_BUFFER),
            );
            let mut direction = 0;
            win_free_mem(h, window, &mut direction, tab);
            if !reference.buffer.is_null()
                && bufref_valid(h, (&mut reference as *mut BufferRef).cast::<BufferRef>())
            {
                let terminal =
                    load::<*mut c_void>(reference.buffer, crate::value::window::BUF_TERMINAL);
                if !terminal.is_null() {
                    crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
                }
            }
            if freed_index > 0 {
                free_tabpage(h, tab);
                if crate::value::window::eval_retired::reovim_window_has_event(
                    super::EVENT_TABCLOSED,
                ) {
                    let name = WindowDecimal::new(i64::from(freed_index));
                    let buffer = if !reference.buffer.is_null()
                        && bufref_valid(h, (&mut reference as *mut BufferRef).cast::<BufferRef>())
                    {
                        reference.buffer
                    } else {
                        *h.current_buf()
                    };
                    h.autocmd_named(super::EVENT_TABCLOSED, name.as_ptr(), buffer);
                }
            }
            true
        };
        if !result && win_valid_any_tab(h, window) {
            win_unclose_buffer(h, window, &mut reference, decremented);
        }
        result
    }
}
export!(reovim_win_close_othertab,win_close_othertab,(window:*mut c_void,free_buffer:i32,tab:*mut c_void,force:bool)->bool);

unsafe fn win_close(h: &WindowHost, window: *mut c_void, free_buffer: bool, force: bool) -> i32 {
    unsafe {
        let previous_tab = *h.current_tab();
        let floating = load::<bool>(window, crate::value::window::WIN_FLOATING);
        let old_parent = if floating {
            ptr::null_mut()
        } else {
            load::<*mut c_void>(
                load(window, crate::value::window::WIN_FRAME),
                crate::value::window::FRAME_PARENT,
            )
        };
        let had_diff = load::<i32>(window, crate::value::window::WIN_DIFF) != 0;
        let last_window = |w| {
            one_window(h, w, ptr::null_mut())
                && load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null()
        };
        if last_window(window) {
            h.close_error(0);
            return 0;
        }
        if !floating && window_layout_locked(h, super::COMMAND_CLOSE) {
            return 0;
        }
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if load::<bool>(window, crate::value::window::WIN_LOCKED)
            || (!buffer.is_null() && load::<i32>(buffer, crate::value::window::BUFFER_LOCKED) > 0)
        {
            return 0;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(window) {
            h.close_error(1);
            return 0;
        }
        if load::<bool>(*h.last_win(), crate::value::window::WIN_FLOATING)
            && one_window(h, window, ptr::null_mut())
        {
            if crate::value::window::eval_retired::reovim_window_aucmd(*h.last_win()) {
                h.close_error(2);
                return 0;
            }
            if force || can_close_floating_windows(h, ptr::null_mut()) {
                while load::<bool>(*h.last_win(), crate::value::window::WIN_FLOATING) {
                    let last = *h.last_win();
                    if win_close(
                        h,
                        last,
                        !h.buffer_hide(load(last, crate::value::window::WIN_BUFFER)),
                        true,
                    ) == 0
                    {
                        return 0;
                    }
                }
                if !win_valid_any_tab(h, window) {
                    return 0;
                }
                if last_window(window) {
                    h.close_error(0);
                    return 0;
                }
            } else {
                h.close_error(3);
                return 0;
            }
        }
        if close_last_window_tabpage(h, window, free_buffer, previous_tab) {
            return 0;
        }
        let help =
            eval_retired::reovim_window_help_buffer(load(window, crate::value::window::WIN_BUFFER));
        if !help {
            clear_snapshot(h, *h.current_tab(), super::SNAPSHOT_HELP);
        }
        let quickfix = h.buffer_type(load(window, crate::value::window::WIN_BUFFER), false);
        if !quickfix {
            clear_snapshot(h, *h.current_tab(), super::SNAPSHOT_QUICKFIX);
        }
        let mut other_buffer = false;
        if window == *h.current_win() {
            leaving_window(h, *h.current_win());
            let alternate = if load::<bool>(window, crate::value::window::WIN_FLOATING) {
                crate::value::window::frame::reovim_win_float_find_altwin(
                    window,
                    ptr::null_mut(),
                    h,
                )
            } else {
                frame2win(h, win_altframe(h, window, ptr::null_mut()))
            };
            if load::<*mut c_void>(alternate, crate::value::window::WIN_BUFFER) != *h.current_buf()
            {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                other_buffer = true;
                if !tabpage_win_valid(h, *h.current_tab(), window) {
                    return 0;
                }
                *field::<bool>(window, crate::value::window::WIN_LOCKED) = true;
                h.autocmd(super::EVENT_BUFLEAVE);
                if !tabpage_win_valid(h, *h.current_tab(), window) {
                    return 0;
                }
                *field::<bool>(window, crate::value::window::WIN_LOCKED) = false;
                if last_window(window) {
                    return 0;
                }
            }
            *field::<bool>(window, crate::value::window::WIN_LOCKED) = true;
            h.autocmd(super::EVENT_WINLEAVE);
            if !tabpage_win_valid(h, *h.current_tab(), window) {
                return 0;
            }
            *field::<bool>(window, crate::value::window::WIN_LOCKED) = false;
            if last_window(window) || h.script_aborting() {
                return 0;
            }
        }
        do_autocmd_winclosed(h, window);
        if !win_valid_any_tab(h, window) {
            return 1;
        }
        let mut reference = core::mem::MaybeUninit::<BufferRef>::uninit();
        eval_retired::reovim_window_set_buffer_ref(
            reference.as_mut_ptr().cast(),
            load(window, crate::value::window::WIN_BUFFER),
        );
        let decremented = win_close_buffer(
            h,
            window,
            if free_buffer { super::UNLOAD_BUFFER } else { 0 },
            true,
        );
        if tabpage_win_valid(h, *h.current_tab(), window)
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null()
            && !load::<bool>(window, crate::value::window::WIN_FLOATING)
            && last_window(window)
        {
            if load::<*mut c_void>(*h.current_win(), crate::value::window::WIN_BUFFER).is_null() {
                *field::<*mut c_void>(*h.current_win(), crate::value::window::WIN_BUFFER) =
                    *h.current_buf();
            }
            h.exit_editor();
        }
        if *h.current_tab() != previous_tab
            && win_valid_any_tab(h, window)
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null()
        {
            win_close_othertab(h, window, 0, previous_tab, force);
            return 0;
        }
        if !tabpage_win_valid(h, *h.current_tab(), window) {
            return 0;
        }
        if one_window(h, window, ptr::null_mut())
            && (load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null()
                || load::<bool>(*h.last_win(), crate::value::window::WIN_FLOATING))
        {
            if !load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null() {
                h.close_error(3);
            }
            win_unclose_buffer(h, window, reference.as_mut_ptr(), decremented);
            return 0;
        }
        if close_last_window_tabpage(h, window, free_buffer, previous_tab) {
            return 0;
        }
        *retired::reovim_window_split_lock() += 1;
        let was_floating = load::<bool>(window, crate::value::window::WIN_FLOATING);
        let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
        if h.multigrid() {
            h.close_grid(load(grid, super::SCREEN_HANDLE));
        }
        if was_floating {
            h.remove_grid(grid);
            if load::<bool>(window, super::WIN_EXTERNAL) {
                let mut tab = *h.first_tab();
                while !tab.is_null() {
                    if tab != *h.current_tab()
                        && load::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) == window
                    {
                        *field::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) =
                            load(tab, crate::value::window::TAB_FIRST);
                    }
                    tab = load(tab, crate::value::window::TAB_NEXT);
                }
            }
        }
        eval_retired::reovim_window_set_buffer_ref(
            reference.as_mut_ptr().cast(),
            load(window, crate::value::window::WIN_BUFFER),
        );
        let had_ruler = *h.ruler() != 0
            && window == *h.current_win()
            && load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) == 0;
        let mut direction = 0;
        let mut alternate = win_free_mem(h, window, &mut direction, ptr::null_mut());
        if help || quickfix {
            let previous = get_snapshot_curwin(
                h,
                if help {
                    super::SNAPSHOT_HELP
                } else {
                    super::SNAPSHOT_QUICKFIX
                },
            );
            if tabpage_win_valid(h, *h.current_tab(), previous) {
                alternate = previous;
            }
        }
        let mut close_current = false;
        if window == *h.current_win() {
            *h.current_win() = alternate;
            if load::<i32>(alternate, crate::value::window::WIN_PREVIEW) != 0
                || h.buffer_type(load(alternate, crate::value::window::WIN_BUFFER), false)
            {
                loop {
                    let next = load::<*mut c_void>(alternate, crate::value::window::WIN_NEXT);
                    alternate = if next.is_null() { *h.first_win() } else { next };
                    if alternate == *h.current_win() {
                        break;
                    }
                    if load::<i32>(alternate, crate::value::window::WIN_PREVIEW) == 0
                        && !h.buffer_type(load(alternate, crate::value::window::WIN_BUFFER), false)
                        && !(load::<bool>(alternate, crate::value::window::WIN_FLOATING)
                            && (load::<bool>(alternate, crate::value::window::WIN_HIDE)
                                || !load::<bool>(alternate, crate::value::window::WIN_FOCUSABLE)))
                    {
                        *h.current_win() = alternate;
                        break;
                    }
                }
            }
            *h.current_buf() = load(*h.current_win(), crate::value::window::WIN_BUFFER);
            close_current = true;
            crate::cursor::reovim_check_cursor(*h.current_win(), crate::host_tables::cursor());
        }
        if !was_floating {
            last_status(h, false);
            if !load::<bool>(*h.current_win(), crate::value::window::WIN_FLOATING)
                && *h.equal_always() != 0
                && (**super::EQUAL_DIRECTION == b'b'
                    || i32::from(**super::EQUAL_DIRECTION) == direction)
            {
                let parent = load::<*mut c_void>(
                    load(*h.current_win(), crate::value::window::WIN_FRAME),
                    crate::value::window::FRAME_PARENT,
                );
                win_equal(h, *h.current_win(), parent == old_parent, direction);
            } else {
                win_comp_pos(h);
                win_fix_scroll(h, false);
            }
        } else if had_ruler && load::<i32>(alternate, crate::value::window::WIN_STATUS_HEIGHT) > 0 {
            *h.redraw_cmdline() = true;
        }
        if !(*reference.as_ptr()).buffer.is_null()
            && bufref_valid(h, reference.as_mut_ptr().cast::<BufferRef>())
        {
            let terminal = load::<*mut c_void>(
                (*reference.as_ptr()).buffer,
                crate::value::window::BUF_TERMINAL,
            );
            if !terminal.is_null() {
                crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
            }
        }
        if close_current {
            win_enter_ext(
                h,
                alternate,
                super::ENTER_INVALID
                    | crate::value::window::ENTER_AUTOCMD
                    | crate::value::window::LEAVE_AUTOCMD,
            );
            if other_buffer {
                h.autocmd(super::EVENT_BUFENTER);
            }
        }
        if *h.first_win() == *h.last_win()
            && load::<bool>(*h.current_win(), crate::value::window::WIN_LOCKED)
            && load::<i32>(*h.current_buf(), super::BUFFER_SPLIT_LOCK) != 0
            && !load::<*mut c_void>(*h.first_tab(), crate::value::window::TAB_NEXT).is_null()
        {
            h.autocmd(super::EVENT_TABLEAVE);
        }
        *retired::reovim_window_split_lock() -= 1;
        if help || quickfix {
            restore_snapshot(
                h,
                if help {
                    super::SNAPSHOT_HELP
                } else {
                    super::SNAPSHOT_QUICKFIX
                },
                i32::from(close_current),
            );
        }
        if eval_retired::diffopt_closeoff() && had_diff && *h.current_tab() == previous_tab {
            let mut count = 0;
            let mut current = first(h, *h.current_tab());
            while !current.is_null() {
                count += i32::from(load::<i32>(current, crate::value::window::WIN_DIFF) != 0);
                current = load(current, crate::value::window::WIN_NEXT);
            }
            if count == 1 {
                h.command(c"diffoff!".as_ptr().cast());
            }
        }
        *field::<bool>(*h.current_win(), super::WIN_POS_CHANGED) = true;
        if !was_floating {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            );
        }
        1
    }
}
export!(reovim_win_close,win_close,(window:*mut c_void,free_buffer:bool,force:bool)->i32);

unsafe fn ui_ext_win_position(h: &WindowHost, window: *mut c_void, validate: bool) {
    unsafe {
        *field::<bool>(window, super::WIN_POS_CHANGED) = false;
        let allocated = field::<c_void>(window, crate::value::window::WIN_GRID);
        if !load::<bool>(window, crate::value::window::WIN_FLOATING) {
            if h.multigrid() {
                *field::<i32>(allocated, super::GRID_COMP_COL) =
                    load(window, crate::value::window::WIN_COL);
                *field::<i32>(allocated, super::GRID_COMP_ROW) =
                    load(window, crate::value::window::WIN_ROW);
            }
            eval_retired::reovim_window_send_position(window);
            return;
        }
        // UI allocation can recurse, so preserve the original config snapshot.
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        let config = storage.as_mut_ptr().cast::<c_void>();
        ptr::copy_nonoverlapping(
            field::<u8>(window, crate::value::window::WIN_CONFIG),
            config.cast(),
            crate::value::window::CONFIG_SIZE,
        );
        if load::<bool>(config, super::CONFIG_EXTERNAL) {
            eval_retired::reovim_window_send_external_position(
                load(allocated, super::SCREEN_HANDLE),
                load(window, crate::value::window::WIN_HANDLE),
            );
            return;
        }
        let mut grid = super::DEFAULT_GRID;
        let mut row = load::<f64>(config, crate::value::window::CONFIG_ROW);
        let mut col = load::<f64>(config, crate::value::window::CONFIG_COL);
        let relative = load::<i32>(config, super::CONFIG_RELATIVE);
        if relative == super::RELATIVE_WINDOW {
            let anchor = eval_retired::reovim_api_indirect_reovim_window_find_api_window(load(
                config,
                super::CONFIG_WINDOW,
            ));
            if !anchor.is_null() {
                let anchor_grid = field::<c_void>(anchor, crate::value::window::WIN_GRID);
                if load::<bool>(anchor, super::WIN_POS_CHANGED)
                    && !load::<*mut c_void>(anchor_grid, super::SCREEN_CHARS).is_null()
                    && tabpage_win_valid(h, *h.current_tab(), anchor)
                {
                    ui_ext_win_position(h, anchor, validate);
                }
                let (mut row_off, mut col_off) = (0, 0);
                h.alloc_window_grid(anchor);
                grid = h.adjust_grid(
                    field::<c_void>(anchor, crate::value::window::WIN_GRIDVIEW),
                    &mut row_off,
                    &mut col_off,
                );
                row += f64::from(row_off);
                col += f64::from(col_off);
                let buffer_pos = load::<[i32; 2]>(config, super::CONFIG_BUFPOS);
                if buffer_pos[0] >= 0 {
                    let line = (buffer_pos[0] + 1).min(load::<i32>(
                        load(anchor, crate::value::window::WIN_BUFFER),
                        crate::value::window::BUF_LINES,
                    ));
                    let mut position = crate::value::mbyte::Position {
                        line,
                        col: buffer_pos[1],
                        extra: 0,
                    };
                    let (mut text_row, mut text_col) = (0, 0);
                    text_screenpos(h, anchor, &mut position, &mut text_row, &mut text_col);
                    row += f64::from(text_row - 1);
                    col += f64::from(text_col - 1);
                }
            }
        } else if relative == super::RELATIVE_LASTSTATUS {
            row += f64::from(*h.rows() - *h.command_height() as i32 - last_stl_height(h, false));
        } else if relative == super::RELATIVE_TABLINE {
            row += f64::from(tabline_height(h));
        }
        let index = load::<usize>(allocated, super::GRID_COMP_INDEX);
        let zindex = load::<i32>(
            field::<c_void>(window, crate::value::window::WIN_CONFIG),
            super::CONFIG_ZINDEX,
        );
        let previous_zindex = load::<i32>(allocated, super::GRID_ZINDEX);
        let resort = index != 0 && previous_zindex != zindex;
        *field::<i32>(allocated, super::GRID_ZINDEX) = zindex;
        if resort {
            h.adjust_layers(index, previous_zindex < zindex);
        }
        let valid =
            load::<i32>(window, crate::value::window::WIN_REDRAW_TYPE) == 0 || h.multigrid();
        if !valid && !validate {
            *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            return;
        }
        let anchor = load::<i32>(config, crate::value::window::CONFIG_ANCHOR);
        let east = anchor & super::ANCHOR_EAST != 0;
        let south = anchor & super::ANCHOR_SOUTH != 0;
        let height = load::<i32>(window, super::WIN_OUTER_HEIGHT);
        let width = load::<i32>(window, super::WIN_OUTER_WIDTH);
        let above = if zindex < super::MESSAGES_ZINDEX {
            *h.command_height() as i32
        } else {
            0
        };
        let comp_row = (row as i32 - if south { height } else { 0 }
            + load::<i32>(grid, super::GRID_COMP_ROW))
        .min(*h.rows() - height - above)
        .max(0);
        let mut comp_col =
            col as i32 - if east { width } else { 0 } + load::<i32>(grid, super::GRID_COMP_COL);
        if !load::<bool>(config, super::CONFIG_FIXED) || east {
            comp_col = comp_col.min(*h.columns() - width).max(0);
        }
        *field::<i32>(window, crate::value::window::WIN_ROW) = comp_row;
        *field::<i32>(window, crate::value::window::WIN_COL) = comp_col;
        if !load::<bool>(config, crate::value::window::CONFIG_HIDE) {
            h.put_grid(allocated, comp_row, comp_col, height, width, valid);
            if h.multigrid() {
                eval_retired::reovim_window_send_float_position(window, config, grid, row, col);
            }
            h.check_cursor_grid(load(allocated, super::SCREEN_HANDLE));
            *field::<bool>(allocated, super::SCREEN_MOUSE) = load(
                field::<c_void>(window, crate::value::window::WIN_CONFIG),
                crate::value::window::CONFIG_MOUSE,
            );
            if !valid {
                *field::<bool>(allocated, super::GRID_VALID) = false;
                crate::value::window::eval_retired::reovim_window_redraw_level(
                    window,
                    crate::value::window::UPDATE_INVALID,
                );
            }
        } else {
            if h.multigrid() {
                eval_retired::reovim_window_hide_grid(load(allocated, super::SCREEN_HANDLE));
            }
            h.remove_grid(allocated);
        }
    }
}
export!(reovim_ui_ext_win_position,ui_ext_win_position,(window:*mut c_void,validate:bool)->());

unsafe fn win_new_float(
    h: &WindowHost,
    mut window: *mut c_void,
    last: bool,
    config: *mut c_void,
    error: *mut ApiError,
) -> *mut c_void {
    unsafe {
        if window.is_null() {
            let mut tail = if last {
                *h.last_win()
            } else {
                lastwin_nofloating(h, ptr::null_mut())
            };
            let handle = load::<i32>(config, super::CONFIG_WINDOW);
            if handle != 0 {
                debug_assert!(!last);
                // Preserve the API error output when the configured parent is invalid.
                let parent = eval_retired::reovim_api_indirect_reovim_window_find_for_float(
                    handle,
                    error.cast(),
                );
                if parent.is_null() {
                    return ptr::null_mut();
                }
                let tab = win_find_tabpage(h, parent);
                if tab.is_null() {
                    return ptr::null_mut();
                }
                tail = lastwin_nofloating(
                    h,
                    if tab == *h.current_tab() {
                        ptr::null_mut()
                    } else {
                        tab
                    },
                );
            }
            window = win_alloc(h, tail, false);
            win_init(h, window, *h.current_win(), 0);
            let bar = load::<*mut u8>(window, crate::value::window::WIN_LOCALBAR);
            if !bar.is_null() && load::<i32>(config, crate::value::window::CONFIG_HEIGHT) == 1 {
                if bar != h.empty_option() {
                    h.free_string_option(bar);
                }
                *field::<*mut u8>(window, crate::value::window::WIN_LOCALBAR) = h.empty_option();
            }
            let status = load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE);
            if !status.is_null() && status != h.empty_option() {
                h.free_string_option(status);
                *field::<*mut u8>(window, crate::value::window::WIN_STATUSLINE) = h.empty_option();
            }
        } else {
            debug_assert!(!last && !load::<bool>(window, crate::value::window::WIN_FLOATING));
            let owner = win_find_tabpage(h, window);
            debug_assert!(!owner.is_null());
            if (owner == *h.current_tab()
                && *h.first_win() == window
                && lastwin_nofloating(h, ptr::null_mut()) == window)
                || (owner != *h.current_tab()
                    && load::<*mut c_void>(owner, crate::value::window::TAB_FIRST) == window
                    && lastwin_nofloating(h, owner) == window)
            {
                eval_retired::reovim_api_indirect_reovim_window_float_error(error.cast(), true);
                return ptr::null_mut();
            } else if !(*h.command_win()).is_null()
                && !load::<bool>(*h.command_win(), crate::value::window::WIN_FLOATING)
            {
                let mut candidate = first(h, owner);
                let mut other = false;
                while !candidate.is_null() {
                    if load::<bool>(candidate, crate::value::window::WIN_FLOATING) {
                        break;
                    }
                    if candidate != window && candidate != *h.command_win() {
                        other = true;
                        break;
                    }
                    candidate = load(candidate, crate::value::window::WIN_NEXT);
                }
                if !other {
                    eval_retired::reovim_api_indirect_reovim_window_float_error(
                        error.cast(),
                        false,
                    );
                    return ptr::null_mut();
                }
            }
            let tab = if owner == *h.current_tab() {
                ptr::null_mut()
            } else {
                owner
            };
            let mut direction = 0;
            winframe_remove(h, window, &mut direction, tab, ptr::null_mut());
            crate::allocation::xfree(load(window, crate::value::window::WIN_FRAME));
            *field::<*mut c_void>(window, crate::value::window::WIN_FRAME) = ptr::null_mut();
            win_remove(h, window, tab);
            if owner == *h.current_tab() {
                last_status(h, false);
                win_comp_pos(h);
            }
            win_append(h, lastwin_nofloating(h, tab), window, tab);
        }
        *field::<bool>(window, crate::value::window::WIN_FLOATING) = true;
        let status = load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE);
        *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) = i32::from(
            !status.is_null() && *status != 0 && (*h.last_status() == 1 || *h.last_status() == 2),
        );
        for offset in [
            crate::value::window::WIN_BAR_HEIGHT,
            crate::value::window::WIN_HSEP,
            crate::value::window::WIN_VSEP,
        ] {
            *field::<i32>(window, offset) = 0;
        }
        configure_float_copy(h, window, config);
        crate::value::window::eval_retired::reovim_window_redraw_level(window, super::UPDATE_VALID);
        window
    }
}
export!(internal reovim_win_new_float, win_new_float, (window: *mut c_void, last: bool, config: *mut c_void, error: *mut ApiError) -> *mut c_void);

unsafe fn win_split_ins(
    h: &WindowHost,
    size: i32,
    flags: i32,
    new: *mut c_void,
    direction: i32,
    flatten: *mut c_void,
) -> *mut c_void {
    unsafe {
        if !new.is_null() && crate::value::window::eval_retired::reovim_window_aucmd(new) {
            return ptr::null_mut();
        }
        if new.is_null() {
            trigger_winnewpre(h);
        }
        let old = if flags & super::SPLIT_TOP != 0 {
            *h.first_win()
        } else if flags & super::SPLIT_BOTTOM != 0
            || load::<bool>(*h.current_win(), crate::value::window::WIN_FLOATING)
        {
            lastwin_nofloating(h, ptr::null_mut())
        } else {
            *h.current_win()
        };
        let vertical = flags & crate::value::window::SPLIT_VERTICAL != 0;
        let top_level = flags & (super::SPLIT_TOP | super::SPLIT_BOTTOM) != 0;
        let layout = if vertical { 1u8 } else { 2u8 };
        let mut need_status = 0;
        if one_window(h, *h.first_win(), ptr::null_mut())
            && *h.last_status() == 1
            && load::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT) == 0
        {
            if i64::from(load::<i32>(old, crate::value::window::WIN_HEIGHT)) <= *h.min_height() {
                h.error(5, ptr::null());
                return ptr::null_mut();
            }
            need_status = 1;
            win_float_anchor_laststatus(h);
        }
        let mut new_size = size;
        let mut equal = false;
        let mut old_height = 0;
        let mut fraction_set = false;
        // Both axes walk the borrowed frame tree. No temporary frame arrays are needed.
        let win_extent = if vertical {
            crate::value::window::WIN_WIDTH
        } else {
            crate::value::window::WIN_HEIGHT
        };
        let frame_extent = if vertical {
            crate::value::window::FRAME_WIDTH
        } else {
            crate::value::window::FRAME_HEIGHT
        };
        let minimum = if vertical {
            *super::MIN_WIDTH
        } else {
            *h.min_height()
        };
        let wanted = if vertical {
            *super::WANTED_WIDTH
        } else {
            *super::WANTED_HEIGHT
        };
        let bar = if vertical {
            0
        } else {
            load::<i32>(old, crate::value::window::WIN_BAR_HEIGHT)
        };
        let min_one = if vertical {
            if minimum == 0 { 1 } else { minimum as i32 }
        } else {
            (minimum as i32).max(1) + bar
        };
        let mut needed = min_one + 1;
        if flags & super::SPLIT_ROOM != 0 {
            needed += wanted as i32 - min_one + bar;
        }
        if !vertical && *h.command_height() < 1 {
            needed += 1;
        }
        let old_frame = load::<*mut c_void>(old, crate::value::window::WIN_FRAME);
        let nowin = usize::MAX as *mut c_void;
        let frame_min = |f| {
            if vertical {
                frame_minwidth(h, f, nowin)
            } else {
                frame_minheight(h, f, nowin)
            }
        };
        let mut min_extent = frame_min(if top_level { *h.topframe() } else { old_frame })
            + if vertical { 0 } else { need_status };
        let available = if top_level {
            load::<i32>(*h.topframe(), frame_extent)
        } else if *h.equal_always() != 0 {
            let mut previous = old_frame;
            let mut parent = load::<*mut c_void>(old_frame, crate::value::window::FRAME_PARENT);
            while !parent.is_null() {
                if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == layout {
                    let mut sibling =
                        load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
                    while !sibling.is_null() {
                        if sibling != previous {
                            min_extent += frame_min(sibling);
                        }
                        sibling = load(sibling, crate::value::window::FRAME_NEXT);
                    }
                }
                previous = parent;
                parent = load(parent, crate::value::window::FRAME_PARENT);
            }
            load::<i32>(*h.topframe(), frame_extent)
        } else {
            load::<i32>(old_frame, frame_extent)
        };
        needed += min_extent;
        if available < needed {
            h.error(5, ptr::null());
            return ptr::null_mut();
        }
        if !vertical {
            old_height = load::<i32>(old, crate::value::window::WIN_HEIGHT);
            if need_status != 0 {
                *field::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT) = 1;
                old_height -= 1;
            }
        }
        let old_extent = if vertical {
            load::<i32>(old, crate::value::window::WIN_WIDTH)
        } else {
            old_height
        };
        if new_size == 0 {
            new_size = old_extent / 2;
        }
        new_size = new_size.min(available - min_extent - 1).max(min_one);
        if i64::from(old_extent - new_size - 1) < minimum {
            equal = true;
        }
        let fixed = load::<i32>(
            old,
            if vertical {
                super::WIN_FIXWIDTH
            } else {
                crate::value::window::WIN_FIXHEIGHT
            },
        ) != 0;
        if fixed {
            if vertical {
                win_setwidth_win(
                    h,
                    load::<i32>(old, crate::value::window::WIN_WIDTH) + new_size + 1,
                    old,
                );
            } else {
                set_fraction(h, old);
                fraction_set = true;
                win_setheight_win(
                    h,
                    load::<i32>(old, crate::value::window::WIN_HEIGHT) + new_size + 1,
                    old,
                );
                old_height = load::<i32>(old, crate::value::window::WIN_HEIGHT) - need_status;
            }
        }
        let parent = load::<*mut c_void>(old_frame, crate::value::window::FRAME_PARENT);
        if !equal
            && *h.equal_always() != 0
            && size == 0
            && **super::EQUAL_DIRECTION != if vertical { b'v' } else { b'h' }
            && !parent.is_null()
        {
            let mut sibling = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
            while !sibling.is_null() {
                let window = load::<*mut c_void>(sibling, crate::value::window::FRAME_WIN);
                if !window.is_null() && window != old {
                    let extent = load::<i32>(window, win_extent);
                    let old_extent = if vertical {
                        load::<i32>(old, crate::value::window::WIN_WIDTH)
                    } else {
                        old_height
                    };
                    if extent > new_size || extent > old_extent - new_size - 1 {
                        equal = true;
                        break;
                    }
                }
                sibling = load(sibling, crate::value::window::FRAME_NEXT);
            }
        }
        let after = flags & super::SPLIT_TOP == 0
            && (flags & (super::SPLIT_BOTTOM | super::SPLIT_BELOW_FLAG) != 0
                || (flags & super::SPLIT_ABOVE == 0
                    && if vertical {
                        *h.split_right() != 0
                    } else {
                        *h.split_below() != 0
                    }));
        let previous = if after {
            old
        } else {
            load(old, crate::value::window::WIN_PREV)
        };
        let window = if new.is_null() {
            win_alloc(h, previous, false)
        } else {
            win_append(h, previous, new, ptr::null_mut());
            new
        };
        if new.is_null() {
            if window.is_null() {
                return ptr::null_mut();
            }
            new_frame(h, window);
            win_init(h, window, *h.current_win(), flags);
        } else if load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
            h.remove_grid(grid);
            if h.multigrid() {
                *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            } else {
                eval_retired::reovim_window_hide_grid(load(grid, super::SCREEN_HANDLE));
                win_free_grid(h, window, true);
            }
            if load::<bool>(window, super::WIN_EXTERNAL) {
                let mut tab = *h.first_tab();
                while !tab.is_null() {
                    if tab != *h.current_tab()
                        && load::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) == window
                    {
                        *field::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) =
                            load(tab, crate::value::window::TAB_FIRST);
                    }
                    tab = load(tab, crate::value::window::TAB_NEXT);
                }
            }
            *field::<bool>(window, crate::value::window::WIN_FLOATING) = false;
            new_frame(h, window);
            clear_float_config(
                h,
                field::<c_void>(window, crate::value::window::WIN_CONFIG),
                true,
            );
            ptr::write_bytes(
                field::<i32>(window, crate::value::window::WIN_BORDER_ADJ),
                0,
                4,
            );
        }
        if !flatten.is_null() {
            frame_flatten(h, flatten);
        }
        let mut current_frame;
        let before;
        if top_level {
            if load::<u8>(*h.topframe(), crate::value::window::FRAME_LAYOUT) == layout {
                current_frame =
                    load::<*mut c_void>(*h.topframe(), crate::value::window::FRAME_CHILD);
                if flags & super::SPLIT_BOTTOM != 0 {
                    while !load::<*mut c_void>(current_frame, crate::value::window::FRAME_NEXT)
                        .is_null()
                    {
                        current_frame = load(current_frame, crate::value::window::FRAME_NEXT);
                    }
                }
            } else {
                current_frame = *h.topframe();
            }
            before = flags & super::SPLIT_TOP != 0;
        } else {
            current_frame = load(old, crate::value::window::WIN_FRAME);
            before = if flags & super::SPLIT_BELOW_FLAG != 0 {
                false
            } else if flags & super::SPLIT_ABOVE != 0 {
                true
            } else if vertical {
                *h.split_right() == 0
            } else {
                *h.split_below() == 0
            };
        }
        let parent = load::<*mut c_void>(current_frame, crate::value::window::FRAME_PARENT);
        if parent.is_null() || load::<u8>(parent, crate::value::window::FRAME_LAYOUT) != layout {
            let branch = crate::allocation::xcalloc(1, super::FRAME_SIZE).cast::<c_void>();
            ptr::copy_nonoverlapping(current_frame.cast::<u8>(), branch.cast(), super::FRAME_SIZE);
            *field::<u8>(current_frame, crate::value::window::FRAME_LAYOUT) = layout;
            *field::<*mut c_void>(branch, crate::value::window::FRAME_PARENT) = current_frame;
            *field::<*mut c_void>(branch, crate::value::window::FRAME_NEXT) = ptr::null_mut();
            *field::<*mut c_void>(branch, super::FRAME_PREV) = ptr::null_mut();
            *field::<*mut c_void>(current_frame, crate::value::window::FRAME_CHILD) = branch;
            *field::<*mut c_void>(current_frame, crate::value::window::FRAME_WIN) = ptr::null_mut();
            current_frame = branch;
            if !load::<*mut c_void>(branch, crate::value::window::FRAME_WIN).is_null() {
                *field::<*mut c_void>(old, crate::value::window::WIN_FRAME) = branch;
            } else {
                let mut child = load::<*mut c_void>(branch, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    *field::<*mut c_void>(child, crate::value::window::FRAME_PARENT) =
                        current_frame;
                    child = load(child, crate::value::window::FRAME_NEXT);
                }
            }
        }
        let frame = load::<*mut c_void>(window, crate::value::window::WIN_FRAME);
        *field::<*mut c_void>(frame, crate::value::window::FRAME_PARENT) =
            load(current_frame, crate::value::window::FRAME_PARENT);
        if before {
            frame_insert(h, current_frame, frame);
        } else {
            frame_append(h, current_frame, frame);
        }
        if !fraction_set {
            set_fraction(h, old);
        }
        *field::<i32>(window, super::WIN_FRACTION) = load(old, super::WIN_FRACTION);
        if vertical {
            *field::<i64>(window, crate::value::window::WIN_SCROLL) =
                load(*h.current_win(), crate::value::window::WIN_SCROLL);
            if need_status != 0 {
                win_new_height(
                    h,
                    old,
                    load::<i32>(old, crate::value::window::WIN_HEIGHT) - 1,
                );
                *field::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT) = need_status;
            }
            if top_level {
                *field::<i32>(window, crate::value::window::WIN_ROW) = tabline_height(h);
                let status = i32::from(*h.last_status() == 1 || *h.last_status() == 2);
                win_new_height(
                    h,
                    window,
                    load::<i32>(current_frame, crate::value::window::FRAME_HEIGHT) - status,
                );
                *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) = status;
                *field::<i32>(window, crate::value::window::WIN_HSEP) = 0;
            } else {
                *field::<i32>(window, crate::value::window::WIN_ROW) =
                    load(old, crate::value::window::WIN_ROW);
                win_new_height(h, window, load(old, crate::value::window::WIN_HEIGHT));
                *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) =
                    load(old, crate::value::window::WIN_STATUS_HEIGHT);
                *field::<i32>(window, crate::value::window::WIN_HSEP) =
                    load(old, crate::value::window::WIN_HSEP);
            }
            *field::<i32>(frame, crate::value::window::FRAME_HEIGHT) =
                load(current_frame, crate::value::window::FRAME_HEIGHT);
            win_new_width(h, window, new_size);
            if before {
                *field::<i32>(window, crate::value::window::WIN_VSEP) = 1;
            } else {
                *field::<i32>(window, crate::value::window::WIN_VSEP) =
                    load(old, crate::value::window::WIN_VSEP);
                *field::<i32>(old, crate::value::window::WIN_VSEP) = 1;
            }
            if top_level {
                if flags & super::SPLIT_BOTTOM != 0 {
                    frame_set_vsep(h, current_frame, true);
                }
                frame_new_width(
                    h,
                    current_frame,
                    load::<i32>(current_frame, crate::value::window::FRAME_WIDTH)
                        - (new_size + i32::from(flags & super::SPLIT_TOP != 0)),
                    flags & super::SPLIT_TOP != 0,
                    false,
                );
            } else {
                win_new_width(
                    h,
                    old,
                    load::<i32>(old, crate::value::window::WIN_WIDTH) - (new_size + 1),
                );
            }
            if before {
                *field::<i32>(window, crate::value::window::WIN_COL) =
                    load(old, crate::value::window::WIN_COL);
                *field::<i32>(old, crate::value::window::WIN_COL) += new_size + 1;
            } else {
                *field::<i32>(window, crate::value::window::WIN_COL) =
                    load::<i32>(old, crate::value::window::WIN_COL)
                        + load::<i32>(old, crate::value::window::WIN_WIDTH)
                        + 1;
            }
            frame_fix_width(h, old);
            frame_fix_width(h, window);
        } else {
            let global = global_stl_height(h) > 0;
            if top_level {
                *field::<i32>(window, crate::value::window::WIN_COL) = 0;
                win_new_width(h, window, *h.columns());
                *field::<i32>(window, crate::value::window::WIN_VSEP) = 0;
            } else {
                *field::<i32>(window, crate::value::window::WIN_COL) =
                    load(old, crate::value::window::WIN_COL);
                win_new_width(h, window, load(old, crate::value::window::WIN_WIDTH));
                *field::<i32>(window, crate::value::window::WIN_VSEP) =
                    load(old, crate::value::window::WIN_VSEP);
            }
            *field::<i32>(frame, crate::value::window::FRAME_WIDTH) =
                load(current_frame, crate::value::window::FRAME_WIDTH);
            win_new_height(h, window, new_size);
            let old_status = load::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT);
            if before {
                *field::<i32>(window, crate::value::window::WIN_HSEP) = i32::from(global);
            } else {
                *field::<i32>(window, crate::value::window::WIN_HSEP) =
                    load(old, crate::value::window::WIN_HSEP);
                *field::<i32>(old, crate::value::window::WIN_HSEP) = i32::from(global);
            }
            if top_level {
                let mut height =
                    load::<i32>(current_frame, crate::value::window::FRAME_HEIGHT) - new_size;
                if global {
                    if flags & super::SPLIT_BOTTOM != 0 {
                        frame_add_hsep(h, current_frame);
                    } else {
                        height -= 1;
                    }
                } else {
                    if !(flags & super::SPLIT_BOTTOM != 0 && *h.last_status() == 0) {
                        height -= 1;
                    }
                    if flags & super::SPLIT_BOTTOM != 0 {
                        frame_add_statusline(h, current_frame);
                    }
                }
                frame_new_height(
                    h,
                    current_frame,
                    height,
                    flags & super::SPLIT_TOP != 0,
                    false,
                    false,
                );
            } else {
                win_new_height(h, old, old_height - (new_size + 1));
            }
            if before {
                *field::<i32>(window, crate::value::window::WIN_ROW) =
                    load(old, crate::value::window::WIN_ROW);
                *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) = i32::from(!global);
                *field::<i32>(old, crate::value::window::WIN_ROW) +=
                    load::<i32>(window, crate::value::window::WIN_HEIGHT) + 1;
            } else {
                *field::<i32>(window, crate::value::window::WIN_ROW) =
                    load::<i32>(old, crate::value::window::WIN_ROW)
                        + load::<i32>(old, crate::value::window::WIN_HEIGHT)
                        + 1;
                *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) =
                    if global { 0 } else { old_status };
                if !global && flags & super::SPLIT_BOTTOM == 0 {
                    *field::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT) = 1;
                }
            }
            frame_fix_height(h, window);
            frame_fix_height(h, old);
        }
        if top_level {
            win_comp_pos(h);
        }
        crate::value::window::eval_retired::reovim_window_redraw_level(
            window,
            crate::value::window::UPDATE_INVALID,
        );
        crate::value::window::eval_retired::reovim_window_redraw_level(
            old,
            crate::value::window::UPDATE_INVALID,
        );
        h.status_redraw_all();
        if need_status != 0 {
            h.split_clear_message();
        }
        if equal || direction != 0 {
            win_equal(
                h,
                window,
                true,
                if vertical {
                    if direction == i32::from(b'v') {
                        i32::from(b'b')
                    } else {
                        i32::from(b'h')
                    }
                } else if direction == i32::from(b'h') {
                    i32::from(b'b')
                } else {
                    i32::from(b'v')
                },
            );
        } else if !crate::value::window::eval_retired::reovim_window_aucmd(window) {
            win_fix_scroll(h, false);
        }
        let desired = if vertical {
            super::WANTED_WIDTH
        } else {
            super::WANTED_HEIGHT
        };
        let saved = *desired as i32;
        if size != 0 {
            *desired.cast_mut() = i64::from(size);
        }
        if flags & super::SPLIT_NOENTER == 0 {
            win_enter_ext(
                h,
                window,
                if new.is_null() { super::ENTER_NEW } else { 0 }
                    | crate::value::window::ENTER_AUTOCMD
                    | crate::value::window::LEAVE_AUTOCMD,
            );
        }
        *desired.cast_mut() = i64::from(saved);
        if tabpage_win_valid(h, *h.current_tab(), old) {
            *field::<bool>(old, super::WIN_POS_CHANGED) = true;
        }
        window
    }
}
export!(reovim_win_split_ins,win_split_ins,(size:i32,flags:i32,new:*mut c_void,direction:i32,flatten:*mut c_void)->*mut c_void);

// File lookup and editing are services from the still-native buffer/path modules.
// Window selection, splitting, binding reset and failure rollback stay in Rust.
unsafe fn window_goto_file(h: &WindowHost, command: i32, count: i32) {
    unsafe {
        if h.text_or_buffer_locked() {
            return;
        }
        let mut line = -1;
        let filename = eval_retired::grab_file_name(count, &mut line);
        if filename.is_null() {
            return;
        }
        let old_tab = *h.current_tab();
        let old_window = *h.current_win();
        h.set_jumpmark();
        let mut window = ptr::null_mut();
        if *h.switchbuf_flags()
            & (crate::value::window::SWITCHBUF_USEOPEN | crate::value::window::SWITCHBUF_USETAB)
            != 0
            && *h.tab_modifier() == 0
        {
            window = swbuf_goto_win_with_buf(h, h.find_filename_buffer(filename));
        }
        if window.is_null() && win_split(h, 0, 0) != 0 {
            *field::<i32>(*h.current_win(), crate::value::window::WIN_SCROLLBIND) = 0;
            *field::<i32>(*h.current_win(), crate::value::window::WIN_CURSORBIND) = 0;
            if h.edit_filename(filename) == 0 {
                win_close(h, *h.current_win(), false, false);
                goto_tabpage_win(h, old_tab, old_window);
            } else {
                window = *h.current_win();
            }
        }
        if !window.is_null() && command == i32::from(b'F') && line >= 0 {
            (*field::<crate::value::mbyte::Position>(*h.current_win(), h.win_cursor())).line = line;
            crate::cursor::reovim_check_cursor_lnum(*h.current_win(), crate::host_tables::cursor());
            h.begin_start_line();
        }
        crate::allocation::xfree(filename.cast());
    }
}
unsafe fn do_window(h: &WindowHost, command: i32, mut count: i32, mut extra: i32) {
    unsafe {
        let count_one = if count == 0 { 1 } else { count };
        let command = if command == super::KEY_DOWN {
            i32::from(b'j')
        } else if command == super::KEY_UP {
            i32::from(b'k')
        } else if command == super::KEY_LEFT || command == super::KEY_BACKSPACE {
            i32::from(b'h')
        } else if command == super::KEY_RIGHT {
            i32::from(b'l')
        } else if command == super::KEY_ENTER {
            13
        } else {
            match command {
                19 | 83 => 115,
                22 => 118,
                30 => 94,
                14 => 110,
                17 => 113,
                3 => 99,
                26 => 122,
                15 => 111,
                23 => 119,
                10 => 106,
                11 => 107,
                8 => 104,
                12 => 108,
                20 => 116,
                2 => 98,
                16 => 112,
                24 => 120,
                18 => 114,
                31 => 95,
                29 => 93,
                6 => 102,
                9 => 105,
                4 => 100,
                7 => 103,
                _ => command,
            }
        };
        // These commands reject the command-line window before changing state.
        if matches!(
            command,
            115 | 118
                | 94
                | 110
                | 122
                | 111
                | 119
                | 87
                | 106
                | 107
                | 104
                | 108
                | 84
                | 120
                | 114
                | 82
                | 75
                | 74
                | 72
                | 76
                | 125
                | 93
                | 102
                | 70
                | 105
                | 100
                | 103
        ) && *h.cmdwin_type() != 0
        {
            h.cmdwin_error();
            return;
        }
        let mut buffer = [0u8; 40];
        match command {
            115 | 118 | 110 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                if command == 110 || h.buffer_type(*h.current_buf(), false) {
                    let decimal = WindowDecimal::new(i64::from(count));
                    let prefix = if count != 0 { decimal.digits() } else { &[] };
                    buffer[..prefix.len()].copy_from_slice(prefix);
                    let suffix = if command == 118 {
                        b"vnew\0".as_slice()
                    } else {
                        b"new\0".as_slice()
                    };
                    buffer[prefix.len()..prefix.len() + suffix.len()].copy_from_slice(suffix);
                    h.command(buffer.as_ptr());
                } else {
                    win_split(
                        h,
                        count,
                        if command == 118 {
                            crate::value::window::SPLIT_VERTICAL
                        } else {
                            0
                        },
                    );
                }
            }
            94 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                let number = if count == 0 {
                    load(*h.current_win(), super::WIN_ALT_FNUM)
                } else {
                    count
                };
                if h.find_buffer(number).is_null() {
                    h.window_command_error(i32::from(count != 0), count);
                } else if !h.current_buffer_locked() && win_split(h, 0, 0) != 0 {
                    h.edit_alternate(if count == 0 {
                        load(*h.current_win(), super::WIN_ALT_FNUM)
                    } else {
                        count
                    });
                }
            }
            113 | 99 | 111 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                let text = if command == 113 {
                    c"quit"
                } else if command == 99 {
                    c"close"
                } else {
                    c"only"
                };
                cmd_with_count(
                    h,
                    text.as_ptr().cast(),
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    i64::from(count),
                );
                h.command(buffer.as_ptr());
            }
            122 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                h.command(c"pclose".as_ptr().cast());
            }
            80 => {
                let mut window = first(h, *h.current_tab());
                while !window.is_null()
                    && load::<i32>(window, crate::value::window::WIN_PREVIEW) == 0
                {
                    window = load(window, crate::value::window::WIN_NEXT);
                }
                if window.is_null() {
                    h.window_command_error(2, 0);
                } else {
                    win_goto(h, window);
                }
            }
            119 | 87 => {
                if *h.first_win() == *h.last_win() && count != 1 {
                    crate::input::buffer::retired::beep_flush();
                } else {
                    let mut window;
                    let unfocusable = |w| {
                        load::<bool>(w, crate::value::window::WIN_FLOATING)
                            && (load::<bool>(w, crate::value::window::WIN_HIDE)
                                || !load::<bool>(w, crate::value::window::WIN_FOCUSABLE))
                    };
                    if count != 0 {
                        window = *h.first_win();
                        let mut last_focusable = window;
                        loop {
                            count -= 1;
                            if count <= 0 {
                                break;
                            }
                            if !unfocusable(window) {
                                last_focusable = window;
                            }
                            let next = load::<*mut c_void>(window, crate::value::window::WIN_NEXT);
                            if next.is_null() {
                                break;
                            }
                            window = next;
                        }
                        while !window.is_null() && unfocusable(window) {
                            window = load(window, crate::value::window::WIN_NEXT);
                        }
                        if window.is_null() {
                            window = last_focusable;
                        }
                    } else if command == 87 {
                        window = load(*h.current_win(), crate::value::window::WIN_PREV);
                        if window.is_null() {
                            window = *h.last_win();
                        }
                        while !window.is_null() && unfocusable(window) {
                            window = load(window, crate::value::window::WIN_PREV);
                        }
                    } else {
                        window = load(*h.current_win(), crate::value::window::WIN_NEXT);
                        while !window.is_null() && unfocusable(window) {
                            window = load(window, crate::value::window::WIN_NEXT);
                        }
                        if window.is_null() {
                            window = *h.first_win();
                        }
                    }
                    win_goto(h, window);
                }
            }
            106 | 107 => win_goto_ver(h, command == 107, count_one),
            104 | 108 => win_goto_hor(h, command == 104, count_one),
            84 => {
                if one_window(h, *h.current_win(), ptr::null_mut()) {
                    h.close_others_message(1);
                } else {
                    let old = *h.current_tab();
                    let window = *h.current_win();
                    if !win_new_tabpage(h, count, ptr::null(), true, ptr::null_mut()).is_null()
                        && valid_tabpage(h, old)
                    {
                        let new = *h.current_tab();
                        goto_tabpage_tp(h, old, true, true);
                        if *h.current_win() == window {
                            win_close(h, *h.current_win(), false, false);
                        }
                        if valid_tabpage(h, new) {
                            goto_tabpage_tp(h, new, true, true);
                            h.autocmd(super::EVENT_TABNEWENTERED);
                        }
                    }
                }
            }
            116 => win_goto(h, *h.first_win()),
            98 => win_goto(h, lastwin_nofloating(h, ptr::null_mut())),
            112 => {
                let previous = *h.prev_win();
                if !tabpage_win_valid(h, *h.current_tab(), previous)
                    || load::<bool>(previous, crate::value::window::WIN_HIDE)
                    || !load::<bool>(previous, crate::value::window::WIN_FOCUSABLE)
                {
                    crate::input::buffer::retired::beep_flush();
                } else {
                    win_goto(h, previous);
                }
            }
            120 => win_exchange(h, count),
            114 | 82 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                win_rotate(h, command == 82, count_one);
            }
            75 | 74 | 72 | 76 => {
                if one_window(h, *h.current_win(), ptr::null_mut()) {
                    crate::input::buffer::retired::beep_flush();
                } else {
                    let flags = if command == 72 || command == 76 {
                        crate::value::window::SPLIT_VERTICAL
                    } else {
                        0
                    } | if command == 72 || command == 75 {
                        super::SPLIT_TOP
                    } else {
                        super::SPLIT_BOTTOM
                    };
                    win_splitmove(h, *h.current_win(), count, flags);
                }
            }
            61 => {
                let modifier = *h.split_modifiers()
                    & (crate::value::window::SPLIT_VERTICAL | super::SPLIT_HORIZONTAL);
                win_equal(
                    h,
                    ptr::null_mut(),
                    false,
                    i32::from(if modifier == crate::value::window::SPLIT_VERTICAL {
                        b'v'
                    } else if modifier == super::SPLIT_HORIZONTAL {
                        b'h'
                    } else {
                        b'b'
                    }),
                );
            }
            43 | 45 | 95 => {
                let height = if command == 43 {
                    load::<i32>(*h.current_win(), crate::value::window::WIN_HEIGHT) + count_one
                } else if command == 45 {
                    load::<i32>(*h.current_win(), crate::value::window::WIN_HEIGHT) - count_one
                } else if count != 0 {
                    count
                } else {
                    *h.rows() - *retired::reovim_window_min_ch() as i32
                };
                win_setheight_win(h, height, *h.current_win());
            }
            62 | 60 | 124 => {
                let width = if command == 62 {
                    load::<i32>(*h.current_win(), crate::value::window::WIN_WIDTH) + count_one
                } else if command == 60 {
                    load::<i32>(*h.current_win(), crate::value::window::WIN_WIDTH) - count_one
                } else if count != 0 {
                    count
                } else {
                    *h.columns()
                };
                win_setwidth_win(h, width, *h.current_win());
            }
            125 | 93 => {
                *h.tag_preview() = if command == 125 {
                    if count != 0 {
                        count
                    } else {
                        *super::PREVIEW_HEIGHT as i32
                    }
                } else {
                    0
                };
                *h.postponed_split() = if count != 0 { count } else { -1 };
                h.identify(29, 0);
                *h.postponed_split() = 0;
            }
            102 | 70 => window_goto_file(h, command, count_one),
            105 | 100 => {
                let mut identifier = ptr::null_mut();
                let len = h.find_identifier(&mut identifier);
                if len == 0 {
                    return;
                }
                let copy = crate::allocation::xmalloc(len + 1).cast::<u8>();
                ptr::copy_nonoverlapping(identifier, copy, len);
                *copy.add(len) = 0;
                h.find_path_pattern(copy, len, count == 0, command == 105, count_one);
                crate::allocation::xfree(copy.cast());
                *field::<i32>(*h.current_win(), crate::value::window::WIN_SET_CURSWANT) = 1;
            }
            13 => {
                if h.buffer_type(*h.current_buf(), false) {
                    eval_retired::reovim_window_view_quickfix();
                }
            }
            103 => {
                *super::NO_MAPPING += 1;
                *super::ALLOW_KEYS += 1;
                if extra == 0 {
                    extra = h.read_key();
                }
                extra = eval_retired::reovim_window_langmap_key(extra);
                *super::NO_MAPPING -= 1;
                *super::ALLOW_KEYS -= 1;
                h.show_command_key(extra);
                match extra {
                    125 | 93 | 29 => {
                        if extra == 125 {
                            extra = 29;
                            *h.tag_preview() = if count != 0 {
                                count
                            } else {
                                *super::PREVIEW_HEIGHT as i32
                            };
                        }
                        *h.postponed_split() = if count != 0 { count } else { -1 };
                        h.identify(i32::from(b'g'), extra);
                        *h.postponed_split() = 0;
                    }
                    102 | 70 => {
                        *h.tab_modifier() = tabpage_index(h, *h.current_tab()) + 1;
                        window_goto_file(h, extra, count_one);
                    }
                    116 => goto_tabpage(h, count),
                    84 => goto_tabpage(h, -count_one),
                    9 => {
                        if !goto_tabpage_lastused(h) {
                            crate::input::buffer::retired::beep_flush();
                        }
                    }
                    101 => {
                        if load::<bool>(*h.current_win(), crate::value::window::WIN_FLOATING)
                            || !h.multigrid()
                        {
                            crate::input::buffer::retired::beep_flush();
                            return;
                        }
                        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
                        let config = storage.as_mut_ptr().cast::<c_void>();
                        crate::value::window::eval_retired::reovim_window_init_config(config);
                        *field::<i32>(config, crate::value::window::CONFIG_WIDTH) =
                            load(*h.current_win(), crate::value::window::WIN_WIDTH);
                        *field::<i32>(config, crate::value::window::CONFIG_HEIGHT) =
                            load(*h.current_win(), crate::value::window::WIN_HEIGHT);
                        *field::<bool>(config, super::CONFIG_EXTERNAL) = true;
                        let mut error = ApiError {
                            kind: super::ERROR_NONE,
                            message: ptr::null_mut(),
                        };
                        if win_new_float(h, *h.current_win(), false, config, &mut error).is_null() {
                            h.show_api_error((&mut error as *mut ApiError).cast());
                            crate::input::buffer::retired::beep_flush();
                        }
                    }
                    _ => crate::input::buffer::retired::beep_flush(),
                }
            }
            _ => crate::input::buffer::retired::beep_flush(),
        }
    }
}
export!(reovim_do_window,do_window,(command:i32,count:i32,extra:i32)->());

unsafe fn enter_window(h: &WindowHost, window: *mut c_void, undo: bool) {
    unsafe {
        win_enter_ext(
            h,
            window,
            (if undo {
                crate::value::window::ENTER_UNDO
            } else {
                0
            }) | crate::value::window::ENTER_AUTOCMD
                | crate::value::window::LEAVE_AUTOCMD,
        );
    }
}
unsafe fn close_other_tab(
    h: &WindowHost,
    window: *mut c_void,
    free: bool,
    tab: *mut c_void,
    force: bool,
) -> bool {
    unsafe { win_close_othertab(h, window, i32::from(free), tab, force) }
}

// Maximum signed i64: 20 characters and a trailing NUL, with no allocator.
struct WindowDecimal {
    bytes: [u8; 21],
    start: usize,
}
impl WindowDecimal {
    fn new(value: i64) -> Self {
        let mut result = Self {
            bytes: [0; 21],
            start: 20,
        };
        let mut magnitude = value.unsigned_abs();
        loop {
            result.start -= 1;
            result.bytes[result.start] = b'0' + (magnitude % 10) as u8;
            magnitude /= 10;
            if magnitude == 0 {
                break;
            }
        }
        if value < 0 {
            result.start -= 1;
            result.bytes[result.start] = b'-';
        }
        result
    }
    fn as_ptr(&self) -> *const u8 {
        self.bytes[self.start..].as_ptr()
    }
    fn digits(&self) -> &[u8] {
        &self.bytes[self.start..20]
    }
}

include!("float.rs");
include!("buffer.rs");

include!("write.rs");

// Preserve Native by-value WinConfig snapshot before any callbacks in float creation.
unsafe fn new_aucmd_float(
    h: &WindowHost,
    source: *mut c_void,
    error: *mut ApiError,
) -> *mut c_void {
    unsafe {
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        let config = storage.as_mut_ptr().cast::<c_void>();
        ptr::copy_nonoverlapping(
            source.cast::<u8>(),
            config.cast(),
            crate::value::window::CONFIG_SIZE,
        );
        win_new_float(h, ptr::null_mut(), true, config, error)
    }
}
unsafe fn text_screenpos(
    _h: &WindowHost,
    window: *mut c_void,
    position: *mut crate::value::mbyte::Position,
    row: *mut i32,
    start: *mut i32,
) {
    unsafe {
        let (mut col, mut end) = (0, 0);
        crate::cursor::viewport::scroll::reovim_textpos2screenpos(
            window,
            position,
            row,
            start,
            &mut col,
            &mut end,
            true,
            crate::host_tables::scroll(),
        );
    }
}

pub(crate) mod direct {
    use super::*;

    pub(crate) unsafe fn buflist_findnr(number: i32) -> *mut c_void {
        unsafe { reovim_buflist_findnr(number, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn buflist_new(
        full: *mut u8,
        short: *mut u8,
        line: i32,
        flags: i32,
    ) -> *mut c_void {
        unsafe { reovim_buflist_new(full, short, line, flags, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn buflist_setfpos(
        buffer: *mut c_void,
        window: *mut c_void,
        line: i32,
        col: i32,
        copy_options: bool,
    ) {
        unsafe {
            reovim_buflist_setfpos(
                buffer,
                window,
                line,
                col,
                copy_options,
                crate::host_tables::window(),
            )
        }
    }

    pub(crate) unsafe fn do_autochdir() {
        unsafe { reovim_do_autochdir(crate::host_tables::window()) }
    }

    pub(crate) unsafe fn do_modelines(flags: i32) {
        unsafe { reovim_do_modelines(flags, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn goto_tabpage(count: i32) {
        unsafe { reovim_goto_tabpage(count, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn handle_swap_exists(old_buffer: *mut BufferRef) {
        unsafe { reovim_handle_swap_exists(old_buffer, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn make_tabpages(maximum: i32) -> i32 {
        unsafe { reovim_make_tabpages(maximum, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn make_windows(count: i32, vertical: bool) -> i32 {
        unsafe { reovim_make_windows(count, vertical, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn may_trigger_win_scrolled_resized() {
        unsafe { reovim_may_trigger_win_scrolled_resized(crate::host_tables::window()) }
    }

    pub(crate) unsafe fn open_buffer(stdin: bool, args: *mut c_void, flags: i32) -> i32 {
        unsafe { reovim_open_buffer(stdin, args, flags, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn set_buflisted(on: i32) {
        unsafe { reovim_set_buflisted(on, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn set_curbuf(buffer: *mut c_void, action: i32, update_jumplist: bool) {
        unsafe {
            reovim_set_curbuf(
                buffer,
                action,
                update_jumplist,
                crate::host_tables::window(),
            )
        }
    }

    pub(crate) unsafe fn setfname(
        buffer: *mut c_void,
        full: *mut u8,
        short: *mut u8,
        message: bool,
    ) -> i32 {
        unsafe { reovim_setfname(buffer, full, short, message, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn win_alloc_first() {
        unsafe { reovim_win_alloc_first(crate::host_tables::window()) }
    }

    pub(crate) unsafe fn win_close(window: *mut c_void, free_buffer: bool, force: bool) -> i32 {
        unsafe { reovim_win_close(window, free_buffer, force, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn win_count() -> i32 {
        unsafe { reovim_win_count(crate::host_tables::window()) }
    }

    pub(crate) unsafe fn win_equal(next: *mut c_void, current: bool, direction: i32) {
        unsafe { reovim_win_equal(next, current, direction, crate::host_tables::window()) }
    }

    pub(crate) unsafe fn win_init_size() {
        unsafe { reovim_win_init_size(crate::host_tables::window()) }
    }

    pub(crate) unsafe fn win_new_screensize() {
        unsafe { reovim_win_new_screensize(crate::host_tables::window()) }
    }
}
