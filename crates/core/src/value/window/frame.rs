//! Frame resizing and separator allocation preserve the editor's traversal order.
use super::*;
unsafe fn rows_available(h: &WindowHost) -> i64 {
    unsafe {
        i64::from(*h.rows) - *h.command_height - i64::from(tabline_height(h) + global_stl_height(h))
    }
}
unsafe fn frame_set_size<const HEIGHT: bool>(h: &WindowHost, fr: *mut c_void, mut size: i32) {
    let height = HEIGHT;
    unsafe {
        let off = if height {
            h.frame_height
        } else {
            h.frame_width
        };
        if load::<i32>(fr, off) == size {
            return;
        }
        let parent = load::<*mut c_void>(fr, h.frame_parent);
        if parent.is_null() {
            if height && size > 0 {
                frame_new_height(h, fr, size, false, false, true)
            }
            return;
        }
        if load::<u8>(parent, h.frame_layout) == if height { 1 } else { 2 } {
            size = size.max(frame_minimum::<HEIGHT>(h, parent, ptr::null_mut()));
            frame_set_size::<HEIGHT>(h, parent, size);
            return;
        }
        let (mut room, mut reserved, mut command_room) = (0, 0, 0);
        for run in 1..=2 {
            room = 0;
            reserved = 0;
            let mut child = load::<*mut c_void>(parent, h.frame_child);
            while !child.is_null() {
                let wp = load::<*mut c_void>(child, h.frame_win);
                let actual = load::<i32>(child, off);
                if child != fr
                    && !wp.is_null()
                    && load::<i32>(
                        wp,
                        if height {
                            h.win_fixheight
                        } else {
                            h.win_fixwidth
                        },
                    ) != 0
                {
                    reserved += actual
                }
                room += actual;
                if child != fr {
                    room -= frame_minimum::<HEIGHT>(h, child, ptr::null_mut())
                }
                child = load(child, h.frame_next);
            }
            if height {
                command_room = if load::<i32>(fr, h.frame_width) != *h.columns {
                    0
                } else {
                    let wp = lastwin_nofloating(h, ptr::null_mut());
                    (i64::from(*h.rows)
                        - *h.command_height
                        - i64::from(global_stl_height(h))
                        - i64::from(
                            load::<i32>(wp, h.win_row)
                                + load::<i32>(wp, h.win_height)
                                + load::<i32>(wp, h.win_hsep)
                                + load::<i32>(wp, h.win_status_height),
                        ))
                    .max(0) as i32
                };
            }
            if size <= room + command_room {
                break;
            }
            if run == 2
                || (height && load::<i32>(fr, h.frame_width) == *h.columns)
                || (!height && i64::from(load::<i32>(fr, h.frame_height)) >= rows_available(h))
            {
                size = room + command_room;
                break;
            }
            let minimum = if height { *h.min_height } else { *h.min_width };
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
            *field::<i32>(*h.topframe, h.frame_height) += command_room;
        }
        if height {
            frame_new_height(h, fr, size, false, false, true)
        } else {
            frame_new_width(h, fr, size, false, false)
        }
        for run in 0..2 {
            let link = if run == 0 { h.frame_next } else { h.frame_prev };
            let mut child = load::<*mut c_void>(fr, link);
            while !child.is_null() && take != 0 {
                let minimum = frame_minimum::<HEIGHT>(h, child, ptr::null_mut());
                let actual = load::<i32>(child, off);
                let wp = load::<*mut c_void>(child, h.frame_win);
                let resized = if reserved > 0
                    && !wp.is_null()
                    && load::<i32>(
                        wp,
                        if height {
                            h.win_fixheight
                        } else {
                            h.win_fixwidth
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
        let minimum = if win == *h.current_win {
            (*h.min_height).max(1)
        } else {
            *h.min_height
        };
        height = height.max(minimum as i32 + load::<i32>(win, h.win_bar_height));
        if load::<bool>(win, h.win_floating) {
            *field::<i32>(win, h.win_config_height) = height.max(1);
            (h.configure_float)(win);
            (h.redraw_level)(win, h.update_valid)
        } else {
            frame_setheight(
                h,
                load(win, h.win_frame),
                height + load::<i32>(win, h.win_hsep) + load::<i32>(win, h.win_status_height),
            );
            win_comp_pos(h);
            (h.fix_scroll)(true);
            (h.redraw_level)(ptr::null_mut(), h.update_invalid);
            *h.redraw_cmdline = true
        }
    }
}
export!(reovim_win_setheight_win,win_setheight_win,(height:i32,win:*mut c_void)->());
unsafe fn win_setwidth_win(h: &WindowHost, mut width: i32, win: *mut c_void) {
    unsafe {
        width = if win == *h.current_win {
            width.max(*h.min_width as i32).max(1)
        } else {
            width.max(0)
        };
        if load::<bool>(win, h.win_floating) {
            *field::<i32>(win, h.win_config_width) = width;
            (h.configure_float)(win);
            (h.redraw_level)(win, h.update_invalid)
        } else {
            frame_setwidth(
                h,
                load(win, h.win_frame),
                width + load::<i32>(win, h.win_vsep),
            );
            win_comp_pos(h);
            (h.redraw_level)(ptr::null_mut(), h.update_invalid)
        }
    }
}
export!(reovim_win_setwidth_win,win_setwidth_win,(width:i32,win:*mut c_void)->());
pub(super) unsafe fn win_drag_status_line(h: &WindowHost, dragwin: *mut c_void, mut offset: i32) {
    unsafe {
        let mut fr = load::<*mut c_void>(dragwin, h.win_frame);
        let mut current = fr;
        if fr != *h.topframe {
            fr = load(fr, h.frame_parent);
            if load::<u8>(fr, h.frame_layout) != 2 {
                current = fr;
                if fr != *h.topframe {
                    fr = load(fr, h.frame_parent)
                }
            }
        }
        while current != *h.topframe && load::<*mut c_void>(current, h.frame_next).is_null() {
            if fr != *h.topframe {
                fr = load(fr, h.frame_parent)
            }
            current = fr;
            if fr != *h.topframe {
                fr = load(fr, h.frame_parent)
            }
        }
        let up = offset < 0;
        let mut room;
        if up {
            offset = -offset;
            if fr == current {
                room = load::<i32>(fr, h.frame_height) - frame_minheight(h, fr, ptr::null_mut())
            } else {
                room = 0;
                fr = load(fr, h.frame_child);
                loop {
                    room +=
                        load::<i32>(fr, h.frame_height) - frame_minheight(h, fr, ptr::null_mut());
                    if fr == current {
                        break;
                    }
                    fr = load(fr, h.frame_next)
                }
            }
            fr = load(current, h.frame_next);
        } else {
            room = *h.rows - *h.cmdline_row;
            if !load::<*mut c_void>(current, h.frame_next).is_null() {
                room -= *h.command_height as i32 + global_stl_height(h)
            } else if *(h.min_ch)() > 0 {
                room -= 1
            }
            room = room.max(0);
            fr = load(current, h.frame_next);
            while !fr.is_null() {
                room += load::<i32>(fr, h.frame_height) - frame_minheight(h, fr, ptr::null_mut());
                fr = load(fr, h.frame_next)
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
                load::<i32>(fr, h.frame_height) + offset,
                up,
                false,
                true,
            )
        }
        fr = if up {
            current
        } else {
            load(current, h.frame_next)
        };
        while !fr.is_null() && offset > 0 {
            let min = frame_minheight(h, fr, ptr::null_mut());
            let actual = load::<i32>(fr, h.frame_height);
            if actual - offset <= min {
                offset -= actual - min;
                frame_new_height(h, fr, min, !up, false, true)
            } else {
                frame_new_height(h, fr, actual - offset, !up, false, true);
                break;
            }
            fr = load(fr, if up { h.frame_prev } else { h.frame_next })
        }
        win_comp_pos(h);
        (h.fix_scroll)(true);
        (h.redraw_level)(ptr::null_mut(), h.update_some);
        (h.showmode)();
    }
}
export!(reovim_win_drag_status_line,win_drag_status_line,(dragwin:*mut c_void,offset:i32)->());
pub(super) unsafe fn win_drag_vsep_line(h: &WindowHost, dragwin: *mut c_void, mut offset: i32) {
    unsafe {
        let mut fr = load::<*mut c_void>(dragwin, h.win_frame);
        if fr == *h.topframe {
            return;
        }
        let mut current = fr;
        fr = load(fr, h.frame_parent);
        if load::<u8>(fr, h.frame_layout) != 1 {
            if fr == *h.topframe {
                return;
            }
            current = fr;
            fr = load(fr, h.frame_parent)
        }
        while load::<*mut c_void>(current, h.frame_next).is_null() {
            if fr == *h.topframe {
                break;
            }
            current = fr;
            fr = load(fr, h.frame_parent);
            if fr != *h.topframe {
                current = fr;
                fr = load(fr, h.frame_parent)
            }
        }
        let left = offset < 0;
        let mut room = 0;
        if left {
            offset = -offset;
            fr = load(fr, h.frame_child);
            loop {
                room += load::<i32>(fr, h.frame_width) - frame_minwidth(h, fr, ptr::null_mut());
                if fr == current {
                    break;
                }
                fr = load(fr, h.frame_next)
            }
            fr = load(current, h.frame_next)
        } else {
            fr = load(current, h.frame_next);
            while !fr.is_null() {
                room += load::<i32>(fr, h.frame_width) - frame_minwidth(h, fr, ptr::null_mut());
                fr = load(fr, h.frame_next)
            }
            fr = current;
        }
        offset = offset.min(room);
        if offset <= 0 || fr.is_null() {
            return;
        }
        frame_new_width(h, fr, load::<i32>(fr, h.frame_width) + offset, left, false);
        fr = if left {
            current
        } else {
            load(current, h.frame_next)
        };
        while !fr.is_null() && offset > 0 {
            let min = frame_minwidth(h, fr, ptr::null_mut());
            let actual = load::<i32>(fr, h.frame_width);
            if actual - offset <= min {
                offset -= actual - min;
                frame_new_width(h, fr, min, !left, false)
            } else {
                frame_new_width(h, fr, actual - offset, !left, false);
                break;
            }
            fr = load(fr, if left { h.frame_prev } else { h.frame_next })
        }
        win_comp_pos(h);
        (h.redraw_level)(ptr::null_mut(), h.update_invalid);
    }
}
export!(reovim_win_drag_vsep_line,win_drag_vsep_line,(dragwin:*mut c_void,offset:i32)->());
unsafe fn clear_clicks(h: &WindowHost, wp: *mut c_void, bar: bool) {
    unsafe {
        let (off, len) = if bar {
            (h.win_bar_click, h.win_bar_click_size)
        } else {
            (h.win_status_click, h.win_status_click_size)
        };
        let items = load::<*mut c_void>(wp, off);
        let count = load::<usize>(wp, len);
        (h.clear_click)(items, count);
        ((*h.values).free)(items);
        *field::<usize>(wp, len) = 0;
        *field::<*mut c_void>(wp, off) = ptr::null_mut();
    }
}
unsafe fn win_remove_status_line(h: &WindowHost, wp: *mut c_void, separator: bool) {
    unsafe {
        *field::<i32>(wp, h.win_status_height) = 0;
        if separator {
            *field::<i32>(wp, h.win_hsep) = 1
        } else {
            let off = if load::<bool>(wp, h.win_floating) {
                h.win_view_height
            } else {
                h.win_height
            };
            win_new_height(h, wp, load::<i32>(wp, off) + 1)
        }
        (h.comp_col)();
        clear_clicks(h, wp, false)
    }
}
export!(reovim_win_remove_status_line,win_remove_status_line,(wp:*mut c_void,separator:bool)->());
unsafe fn find_horizontally_resizable_frame(h: &WindowHost, mut fr: *mut c_void) -> *mut c_void {
    unsafe {
        while load::<i32>(fr, h.frame_height) <= frame_minheight(h, fr, ptr::null_mut()) {
            if fr == *h.topframe {
                return ptr::null_mut();
            }
            let parent = load::<*mut c_void>(fr, h.frame_parent);
            let prev = load::<*mut c_void>(fr, h.frame_prev);
            fr = if load::<u8>(parent, h.frame_layout) == 2 && !prev.is_null() {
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
        let wp = load::<*mut c_void>(fr, h.frame_win);
        let target = find_horizontally_resizable_frame(h, fr);
        if target.is_null() {
            (h.error)(5, ptr::null());
            return false;
        }
        if target != fr {
            frame_new_height(
                h,
                target,
                load::<i32>(target, h.frame_height) - 1,
                false,
                false,
                false,
            );
            frame_fix_height(h, wp);
            win_comp_pos(h);
        } else {
            win_new_height(h, wp, load::<i32>(wp, h.win_height) - 1)
        }
        true
    }
}
export!(reovim_resize_frame_for_status,resize_frame_for_status,(fr:*mut c_void)->bool);
unsafe fn resize_frame_for_winbar(h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe {
        let wp = load::<*mut c_void>(fr, h.frame_win);
        let target = find_horizontally_resizable_frame(h, fr);
        if target.is_null() || target == fr {
            (h.error)(5, ptr::null());
            return false;
        }
        frame_new_height(
            h,
            target,
            load::<i32>(target, h.frame_height) - 1,
            false,
            false,
            false,
        );
        win_new_height(h, wp, load::<i32>(wp, h.win_height) + 1);
        frame_fix_height(h, wp);
        win_comp_pos(h);
        true
    }
}
export!(reovim_resize_frame_for_winbar,resize_frame_for_winbar,(fr:*mut c_void)->bool);
unsafe fn last_status_rec(h: &WindowHost, fr: *mut c_void, status: bool, global: bool) {
    unsafe {
        if load::<u8>(fr, h.frame_layout) == 0 {
            let wp = load::<*mut c_void>(fr, h.frame_win);
            if is_bottom_win(h, wp) {
                let old = load::<i32>(wp, h.win_status_height);
                if old != 0 && (!status || global) {
                    win_remove_status_line(h, wp, false)
                } else if old == 0 && !global && status {
                    *field::<i32>(wp, h.win_status_height) = 1;
                    if !resize_frame_for_status(h, fr) {
                        return;
                    }
                    (h.comp_col)();
                }
                let height = load::<i32>(wp, h.win_height);
                if (height - load::<i32>(wp, h.win_prev_height)).abs() == 1 {
                    *field::<i32>(wp, h.win_prev_height) = height
                }
            } else if load::<i32>(wp, h.win_status_height) != 0 && global {
                win_remove_status_line(h, wp, true)
            } else if load::<i32>(wp, h.win_status_height) == 0 && !global {
                *field::<i32>(wp, h.win_status_height) = 1;
                *field::<i32>(wp, h.win_hsep) = 0;
                (h.comp_col)();
            }
        } else {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !child.is_null() {
                last_status_rec(h, child, status, global);
                child = load(child, h.frame_next)
            }
        }
    }
}
export!(reovim_last_status_rec,last_status_rec,(fr:*mut c_void,status:bool,global:bool)->());
unsafe fn last_status(h: &WindowHost, more: bool) {
    unsafe {
        last_status_rec(
            h,
            *h.topframe,
            last_stl_height(h, more) > 0,
            global_stl_height(h) > 0,
        );
        (h.anchor_status)();
    }
}
export!(reovim_last_status,last_status,(more:bool)->());
unsafe fn set_winbar_win(h: &WindowHost, wp: *mut c_void, room: bool, valid: bool) -> i32 {
    unsafe {
        let local = load::<*mut u8>(wp, h.win_localbar);
        let bar = i32::from(if load::<bool>(wp, h.win_floating) {
            *local != 0
        } else {
            **h.winbar != 0 || *local != 0
        });
        if load::<i32>(wp, h.win_bar_height) != bar {
            if bar == 1 && load::<i32>(wp, h.win_view_height) <= 1 {
                if load::<bool>(wp, h.win_floating) {
                    (h.error)(5, ptr::null());
                    return h.notdone;
                } else if !room || !resize_frame_for_winbar(h, load(wp, h.win_frame)) {
                    return 0;
                }
            }
            *field::<i32>(wp, h.win_bar_height) = bar;
            (h.inner_size)(wp, valid);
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
        let mut wp = *h.first_win;
        while !wp.is_null() {
            if set_winbar_win(h, wp, room, true) == 0 {
                break;
            }
            wp = load(wp, h.win_next)
        }
    }
}
export!(reovim_set_winbar,set_winbar,(room:bool)->());
unsafe fn win_append(h: &WindowHost, after: *mut c_void, wp: *mut c_void, tp: *mut c_void) {
    unsafe {
        let first = if tp.is_null() {
            h.first_win
        } else {
            field(tp, h.tab_first)
        };
        let last = if tp.is_null() {
            h.last_win
        } else {
            field(tp, h.tab_last)
        };
        let before = if after.is_null() {
            *first
        } else {
            load(after, h.win_next)
        };
        *field::<*mut c_void>(wp, h.win_next) = before;
        *field::<*mut c_void>(wp, h.win_prev) = after;
        if after.is_null() {
            *first = wp
        } else {
            *field::<*mut c_void>(after, h.win_next) = wp
        }
        if before.is_null() {
            *last = wp
        } else {
            *field::<*mut c_void>(before, h.win_prev) = wp
        }
    }
}
export!(reovim_win_append,win_append,(after:*mut c_void,wp:*mut c_void,tp:*mut c_void)->());
unsafe fn win_remove(h: &WindowHost, wp: *mut c_void, tp: *mut c_void) {
    unsafe {
        let prev = load::<*mut c_void>(wp, h.win_prev);
        let next = load::<*mut c_void>(wp, h.win_next);
        if !prev.is_null() {
            *field::<*mut c_void>(prev, h.win_next) = next
        } else if tp.is_null() {
            *h.first_win = next;
            *field::<*mut c_void>(*h.current_tab, h.tab_first) = next
        } else {
            *field::<*mut c_void>(tp, h.tab_first) = next
        }
        if !next.is_null() {
            *field::<*mut c_void>(next, h.win_prev) = prev
        } else if tp.is_null() {
            *h.last_win = prev;
            *field::<*mut c_void>(*h.current_tab, h.tab_last) = prev
        } else {
            *field::<*mut c_void>(tp, h.tab_last) = prev
        }
    }
}
export!(reovim_win_remove,win_remove,(wp:*mut c_void,tp:*mut c_void)->());
unsafe fn frame_flatten(h: &WindowHost, fr: *mut c_void) {
    unsafe {
        if !load::<*mut c_void>(fr, h.frame_next).is_null()
            || !load::<*mut c_void>(fr, h.frame_prev).is_null()
        {
            return;
        }
        let parent = load::<*mut c_void>(fr, h.frame_parent);
        let child = load::<*mut c_void>(fr, h.frame_child);
        let wp = load::<*mut c_void>(fr, h.frame_win);
        *field::<u8>(parent, h.frame_layout) = load(fr, h.frame_layout);
        *field::<*mut c_void>(parent, h.frame_child) = child;
        let mut node = child;
        while !node.is_null() {
            *field::<*mut c_void>(node, h.frame_parent) = parent;
            node = load(node, h.frame_next)
        }
        *field::<*mut c_void>(parent, h.frame_win) = wp;
        if !wp.is_null() {
            *field::<*mut c_void>(wp, h.win_frame) = parent
        }
        if load::<*mut c_void>(*h.topframe, h.frame_child) == fr {
            *field::<*mut c_void>(*h.topframe, h.frame_child) = parent
        }
        ((*h.values).free)(fr);
        let grand = load::<*mut c_void>(parent, h.frame_parent);
        if !grand.is_null()
            && load::<u8>(grand, h.frame_layout) == load::<u8>(parent, h.frame_layout)
        {
            let children = load::<*mut c_void>(parent, h.frame_child);
            if load::<*mut c_void>(grand, h.frame_child) == parent {
                *field::<*mut c_void>(grand, h.frame_child) = children
            }
            let prev = load::<*mut c_void>(parent, h.frame_prev);
            let next = load::<*mut c_void>(parent, h.frame_next);
            *field::<*mut c_void>(children, h.frame_prev) = prev;
            if !prev.is_null() {
                *field::<*mut c_void>(prev, h.frame_next) = children
            }
            node = children;
            loop {
                *field::<*mut c_void>(node, h.frame_parent) = grand;
                let sibling = load::<*mut c_void>(node, h.frame_next);
                if sibling.is_null() {
                    *field::<*mut c_void>(node, h.frame_next) = next;
                    if !next.is_null() {
                        *field::<*mut c_void>(next, h.frame_prev) = node
                    }
                    break;
                }
                node = sibling
            }
            if load::<*mut c_void>(*h.topframe, h.frame_child) == parent {
                *field::<*mut c_void>(*h.topframe, h.frame_child) = grand
            }
            ((*h.values).free)(parent);
        }
    }
}
export!(reovim_frame_flatten,frame_flatten,(fr:*mut c_void)->());
unsafe fn get_maximum_wincount(h: &WindowHost, fr: *mut c_void, mut height: i32) -> i32 {
    unsafe {
        if load::<u8>(fr, h.frame_layout) != 2 {
            return height
                / (*h.min_height as i32 + 1 + load::<i32>(frame2win(h, fr), h.win_bar_height));
        }
        if global_winbar_height(h) != 0 {
            return height / (*h.min_height as i32 + 2);
        }
        let mut count = 0;
        let mut child = load::<*mut c_void>(fr, h.frame_child);
        while !child.is_null() {
            let wp = frame2win(h, child);
            let needed = *h.min_height + 1 + i64::from(load::<i32>(wp, h.win_bar_height));
            if i64::from(height) < needed {
                break;
            }
            height -= *h.min_height as i32 + 1 + load::<i32>(wp, h.win_bar_height);
            count += 1;
            child = load(child, h.frame_next)
        }
        count + height / (*h.min_height as i32 + 1)
    }
}
export!(reovim_get_maximum_wincount,get_maximum_wincount,(fr:*mut c_void,height:i32)->i32);
unsafe fn valid_tabpage_win(h: &WindowHost, target: *mut c_void) -> i32 {
    unsafe {
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            if tp == target {
                let mut wp = first(h, tp);
                while !wp.is_null() {
                    if (h.valid_any_win)(wp) {
                        return 1;
                    }
                    wp = load(wp, h.win_next)
                }
                return 0;
            }
            tp = load(tp, h.tab_next)
        }
        0
    }
}
export!(reovim_valid_tabpage_win,valid_tabpage_win,(target:*mut c_void)->i32);
unsafe fn check_lnums_both(h: &WindowHost, current: bool, nested: bool) {
    use crate::value::mbyte::Position;
    unsafe {
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                if (current || wp != *h.current_win)
                    && load::<*mut c_void>(wp, h.win_buffer) == *h.current_buf
                {
                    let cursor = field::<Position>(wp, h.win_cursor);
                    let top = field::<i32>(wp, h.win_topline);
                    let lines = load::<i32>(*h.current_buf, h.buf_lines);
                    if !nested {
                        *field::<Position>(wp, h.win_saved_cursor) = *cursor;
                        *field::<i32>(wp, h.win_saved_topline) = *top
                    }
                    let adjust = (*cursor).line > lines;
                    if adjust {
                        (*cursor).line = lines
                    }
                    if adjust || !nested {
                        *field::<Position>(wp, h.win_corrected_cursor) = *cursor
                    }
                    let adjust = *top > lines;
                    if adjust {
                        *top = lines
                    }
                    if adjust || !nested {
                        *field::<i32>(wp, h.win_corrected_topline) = *top
                    }
                }
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next)
        }
    }
}
export!(reovim_check_lnums_both,check_lnums_both,(current:bool,nested:bool)->());
unsafe fn reset_lnums(h: &WindowHost) {
    use crate::value::mbyte::Position;
    unsafe {
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                if load::<*mut c_void>(wp, h.win_buffer) == *h.current_buf {
                    let corrected = load::<Position>(wp, h.win_corrected_cursor);
                    let cursor = load::<Position>(wp, h.win_cursor);
                    let saved = load::<Position>(wp, h.win_saved_cursor);
                    if (corrected.line, corrected.col, corrected.extra)
                        == (cursor.line, cursor.col, cursor.extra)
                        && saved.line != 0
                    {
                        *field::<Position>(wp, h.win_cursor) = saved
                    }
                    let top = load::<i32>(wp, h.win_saved_topline);
                    if load::<i32>(wp, h.win_corrected_topline) == load::<i32>(wp, h.win_topline)
                        && top != 0
                    {
                        *field::<i32>(wp, h.win_topline) = top
                    }
                    if top > load::<i32>(load(wp, h.win_buffer), h.buf_lines) {
                        *field::<i32>(wp, h.win_valid) &= !0x80
                    }
                }
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next)
        }
    }
}
export!(reovim_reset_lnums,reset_lnums,()->());
