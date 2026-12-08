//! Frame resizing and separator allocation preserve the editor's traversal order.
use super::*;
use reovim_base::SyncCell;
use reovim_base::typed_refs::{
    FrameLayout, FrameRef, LiveFrame, LiveTabpageMut, LiveWindow, LiveWindowMut, TabpageIter,
    TabpageRef, WindowIter, WindowRef,
};
/// Pure Safe Rust calculation of available rows for window frames.
#[inline]
fn compute_available_rows(rows: i32, cmdheight: i64, tabline_h: i32, global_stl_h: i32) -> i64 {
    i64::from(rows) - cmdheight - i64::from(tabline_h + global_stl_h)
}

fn rows_available() -> i64 {
    compute_available_rows(
        super::host::rows_val(),
        super::host::command_height_val(),
        tabline_height(),
        global_stl_height(),
    )
}
unsafe fn frame_set_size<const HEIGHT: bool>(fr: *mut c_void, mut size: i32) {
    let height = HEIGHT;
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
                frame_new_height(fr, size, false, false, true)
            }
            return;
        }
        if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == if height { 1 } else { 2 } {
            size = size.max(
                LiveFrame::from_raw(parent).map_or(0, |f| frame_minimum_live::<HEIGHT>(f, None)),
            );
            frame_set_size::<HEIGHT>(parent, size);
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
                    room -= LiveFrame::from_raw(child)
                        .map_or(0, |f| frame_minimum_live::<HEIGHT>(f, None))
                }
                child = load(child, crate::value::window::FRAME_NEXT);
            }
            if height {
                command_room = if load::<i32>(fr, crate::value::window::FRAME_WIDTH)
                    != *super::host::columns()
                {
                    0
                } else {
                    let wp = lastwin_nofloating(ptr::null_mut());
                    (i64::from(*super::host::rows())
                        - *super::host::command_height()
                        - i64::from(global_stl_height())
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
                || (height
                    && load::<i32>(fr, crate::value::window::FRAME_WIDTH)
                        == *super::host::columns())
                || (!height
                    && i64::from(load::<i32>(fr, crate::value::window::FRAME_HEIGHT))
                        >= rows_available())
            {
                size = room + command_room;
                break;
            }
            let minimum = if height {
                *super::host::min_height()
            } else {
                *super::MIN_WIDTH
            };
            frame_set_size::<HEIGHT>(
                parent,
                size + LiveFrame::from_raw(parent).map_or(0, |f| {
                    frame_minimum_live::<HEIGHT>(f, WindowRef::from_raw(usize::MAX as *mut c_void))
                }) - minimum as i32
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
            *field::<i32>(*super::host::topframe(), crate::value::window::FRAME_HEIGHT) +=
                command_room;
        }
        if height {
            frame_new_height(fr, size, false, false, true)
        } else {
            frame_new_width(fr, size, false, false)
        }
        for run in 0..2 {
            let link = if run == 0 {
                crate::value::window::FRAME_NEXT
            } else {
                super::FRAME_PREV
            };
            let mut child = load::<*mut c_void>(fr, link);
            while !child.is_null() && take != 0 {
                let minimum =
                    LiveFrame::from_raw(child).map_or(0, |f| frame_minimum_live::<HEIGHT>(f, None));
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
                        frame_new_height(child, target, false, false, true)
                    } else {
                        frame_new_width(child, target, false, false)
                    }
                }
                child = load(child, link);
            }
        }
    }
}
pub use reovim_base::typed_refs::FrameTag;

fn clamp_win_height(requested: i32, is_current: bool, min_height: i64, winbar_height: i32) -> i32 {
    let minimum = if is_current {
        min_height.max(1)
    } else {
        min_height
    };
    requested.max(minimum as i32 + winbar_height)
}

fn clamp_win_width(requested: i32, is_current: bool, min_width: i64) -> i32 {
    if is_current {
        requested.max(min_width as i32).max(1)
    } else {
        requested.max(0)
    }
}

fn frame_outer_height(inner: i32, hsep: i32, status_height: i32) -> i32 {
    inner + hsep + status_height
}

fn frame_outer_width(inner: i32, vsep: i32) -> i32 {
    inner + vsep
}

unsafe fn win_setheight_win(height: i32, win: *mut c_void) {
    // SAFETY: Caller guarantees `win` is a live non-null `win_T` on the main thread.
    unsafe {
        let Some(live_win) = LiveWindow::from_raw(win) else {
            return;
        };
        let height = clamp_win_height(
            height,
            win == *super::host::current_win(),
            *super::host::min_height(),
            live_win.bar_height(),
        );
        if live_win.is_floating() {
            *field::<i32>(win, super::WIN_CONFIG_HEIGHT) = height.max(1);
            configure_float_copy(win, field(win, crate::value::window::WIN_CONFIG));
            crate::value::window::eval_retired::reovim_window_redraw_level(win, super::UPDATE_VALID)
        } else if let Some(fr) = live_win.frame() {
            frame_set_size::<true>(
                fr.as_ptr(),
                frame_outer_height(height, live_win.hsep(), live_win.status_height()),
            );
            win_comp_pos();
            crate::value::window::frame::reovim_win_fix_scroll(true);
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            );
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
    }
}
export!(reovim_win_setheight_win,win_setheight_win,(height:i32,win:*mut c_void)->());
unsafe fn win_setwidth_win(width: i32, win: *mut c_void) {
    // SAFETY: Caller guarantees `win` is a live non-null `win_T` on the main thread.
    unsafe {
        let Some(live_win) = LiveWindow::from_raw(win) else {
            return;
        };
        let width = clamp_win_width(width, win == *super::host::current_win(), *super::MIN_WIDTH);
        if live_win.is_floating() {
            *field::<i32>(win, super::WIN_CONFIG_WIDTH) = width;
            configure_float_copy(win, field(win, crate::value::window::WIN_CONFIG));
            crate::value::window::eval_retired::reovim_window_redraw_level(
                win,
                crate::value::window::UPDATE_INVALID,
            )
        } else if let Some(fr) = live_win.frame() {
            frame_set_size::<false>(fr.as_ptr(), frame_outer_width(width, live_win.vsep()));
            win_comp_pos();
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            )
        }
    }
}
export!(reovim_win_setwidth_win,win_setwidth_win,(width:i32,win:*mut c_void)->());
pub(super) unsafe fn win_drag_status_line(dragwin: *mut c_void, mut offset: i32) {
    // SAFETY: Caller passes a live `win_T` with initialized frame hierarchy on the main thread.
    unsafe {
        let mut fr = load::<*mut c_void>(dragwin, crate::value::window::WIN_FRAME);
        let mut current = fr;
        if fr != *super::host::topframe() {
            fr = load(fr, crate::value::window::FRAME_PARENT);
            if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) != 2 {
                current = fr;
                if fr != *super::host::topframe() {
                    fr = load(fr, crate::value::window::FRAME_PARENT)
                }
            }
        }
        while current != *super::host::topframe()
            && load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null()
        {
            if fr != *super::host::topframe() {
                fr = load(fr, crate::value::window::FRAME_PARENT)
            }
            current = fr;
            if fr != *super::host::topframe() {
                fr = load(fr, crate::value::window::FRAME_PARENT)
            }
        }
        let up = offset < 0;
        let mut room;
        if up {
            offset = -offset;
            if fr == current {
                room = load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
                    - LiveFrame::from_raw(fr).map_or(0, |f| frame_minimum_live::<true>(f, None))
            } else {
                room = 0;
                fr = load(fr, crate::value::window::FRAME_CHILD);
                loop {
                    room += load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
                        - LiveFrame::from_raw(fr)
                            .map_or(0, |f| frame_minimum_live::<true>(f, None));
                    if fr == current {
                        break;
                    }
                    fr = load(fr, crate::value::window::FRAME_NEXT)
                }
            }
            fr = load(current, crate::value::window::FRAME_NEXT);
        } else {
            room = compute_status_drag_down_base_room(
                *super::host::rows(),
                *super::host::cmdline_row(),
                !load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null(),
                *super::host::command_height() as i32,
                global_stl_height(),
                *retired::reovim_window_min_ch(),
            );
            fr = load(current, crate::value::window::FRAME_NEXT);
            while !fr.is_null() {
                room += load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
                    - LiveFrame::from_raw(fr).map_or(0, |f| frame_minimum_live::<true>(f, None));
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
            let min = LiveFrame::from_raw(fr).map_or(0, |f| frame_minimum_live::<true>(f, None));
            let actual = load::<i32>(fr, crate::value::window::FRAME_HEIGHT);
            if actual - offset <= min {
                offset -= actual - min;
                frame_new_height(fr, min, !up, false, true)
            } else {
                frame_new_height(fr, actual - offset, !up, false, true);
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
        win_comp_pos();
        crate::value::window::frame::reovim_win_fix_scroll(true);
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            super::UPDATE_SOME,
        );
        super::host::showmode();
    }
}
export!(reovim_win_drag_status_line,win_drag_status_line,(dragwin:*mut c_void,offset:i32)->());
pub(super) unsafe fn win_drag_vsep_line(dragwin: *mut c_void, mut offset: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut fr = load::<*mut c_void>(dragwin, crate::value::window::WIN_FRAME);
        if fr == *super::host::topframe() {
            return;
        }
        let mut current = fr;
        fr = load(fr, crate::value::window::FRAME_PARENT);
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) != 1 {
            if fr == *super::host::topframe() {
                return;
            }
            current = fr;
            fr = load(fr, crate::value::window::FRAME_PARENT)
        }
        while load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null() {
            if fr == *super::host::topframe() {
                break;
            }
            current = fr;
            fr = load(fr, crate::value::window::FRAME_PARENT);
            if fr != *super::host::topframe() {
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
                    - LiveFrame::from_raw(fr).map_or(0, |f| frame_minimum_live::<false>(f, None));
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
                    - LiveFrame::from_raw(fr).map_or(0, |f| frame_minimum_live::<false>(f, None));
                fr = load(fr, crate::value::window::FRAME_NEXT)
            }
            fr = current;
        }
        offset = offset.min(room);
        if offset <= 0 || fr.is_null() {
            return;
        }
        frame_new_width(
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
            let min = LiveFrame::from_raw(fr).map_or(0, |f| frame_minimum_live::<false>(f, None));
            let actual = load::<i32>(fr, crate::value::window::FRAME_WIDTH);
            if actual - offset <= min {
                offset -= actual - min;
                frame_new_width(fr, min, !left, false)
            } else {
                frame_new_width(fr, actual - offset, !left, false);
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
        win_comp_pos();
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_win_drag_vsep_line,win_drag_vsep_line,(dragwin:*mut c_void,offset:i32)->());
unsafe fn clear_clicks(wp: *mut c_void, bar: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
        super::host::clear_click(items.cast(), count);
        crate::allocation::xfree(items);
        *field::<usize>(wp, len) = 0;
        *field::<*mut c_void>(wp, off) = ptr::null_mut();
    }
}
/// Pure Safe Rust statusline removal state update on a live window.
/// Returns `Some(new_height)` when the window height must be grown by 1 instead of adding a separator.
fn remove_status_line_live(win: &mut LiveWindowMut<'_>, separator: bool) -> Option<i32> {
    win.set_status_height(0);
    if separator {
        win.set_hsep(1);
        None
    } else {
        let r = win.as_ref();
        let current = if r.is_floating() {
            r.view_height()
        } else {
            r.height()
        };
        Some(current + 1)
    }
}

unsafe fn win_remove_status_line(wp: *mut c_void, separator: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if let Some(mut live_win) = LiveWindowMut::from_raw(wp)
            && let Some(new_height) = remove_status_line_live(&mut live_win, separator)
        {
            win_new_height(wp, new_height);
        }
        super::host::comp_col();
        clear_clicks(wp, false)
    }
}
/// Pure Safe Rust upward traversal to locate a horizontally resizable frame.
fn find_horizontally_resizable_frame_live<'a>(
    mut fr: LiveFrame<'a>,
    topframe: Option<FrameRef>,
    min_height: impl Fn(LiveFrame<'a>) -> i32,
) -> Option<LiveFrame<'a>> {
    while fr.height() <= min_height(fr) {
        if Some(fr.raw()) == topframe {
            return None;
        }
        let parent = fr.parent()?;
        fr = if parent.layout() == Some(FrameLayout::Col) {
            fr.prev().unwrap_or(parent)
        } else {
            parent
        };
    }
    Some(fr)
}

unsafe fn resize_frame_for_status(fr: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_fr) = LiveFrame::from_raw(fr) else {
            return false;
        };
        let wp = live_fr.win().map_or(ptr::null_mut(), |w| w.as_ptr());
        let topframe = super::host::topframe_live().map(|f| f.raw());
        let Some(target) = find_horizontally_resizable_frame_live(live_fr, topframe, |f| {
            frame_minimum_live::<true>(f, None)
        }) else {
            super::host::error(5, "");
            return false;
        };
        if target != live_fr {
            frame_new_height(target.as_ptr(), target.height() - 1, false, false, false);
            if let Some(mut live_wp) = LiveWindowMut::from_raw(wp) {
                frame_fix_height_live(&mut live_wp);
            }
            win_comp_pos();
        } else if let Some(live_wp) = live_fr.win() {
            win_new_height(live_wp.as_ptr(), live_wp.height() - 1);
        }
        true
    }
}
export!(reovim_resize_frame_for_status,resize_frame_for_status,(fr:*mut c_void)->bool);
unsafe fn resize_frame_for_winbar(fr: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_fr) = LiveFrame::from_raw(fr) else {
            return false;
        };
        let Some(live_wp) = live_fr.win() else {
            return false;
        };
        let topframe = super::host::topframe_live().map(|f| f.raw());
        let Some(target) = find_horizontally_resizable_frame_live(live_fr, topframe, |f| {
            frame_minimum_live::<true>(f, None)
        }) else {
            super::host::error(5, "");
            return false;
        };
        if target == live_fr {
            super::host::error(5, "");
            return false;
        }
        frame_new_height(target.as_ptr(), target.height() - 1, false, false, false);
        win_new_height(live_wp.as_ptr(), live_wp.height() + 1);
        if let Some(mut live_wp_mut) = LiveWindowMut::from_raw(live_wp.as_ptr()) {
            frame_fix_height_live(&mut live_wp_mut);
        }
        win_comp_pos();
        true
    }
}
export!(reovim_resize_frame_for_winbar,resize_frame_for_winbar,(fr:*mut c_void)->bool);
/// Pure Safe Rust winbar height decision for a window.
#[inline]
fn desired_winbar_height(is_floating: bool, has_local: bool, has_global: bool) -> i32 {
    i32::from(if is_floating {
        has_local
    } else {
        has_global || has_local
    })
}

unsafe fn last_status_rec(fr: *mut c_void, status: bool, global: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_fr) = LiveFrame::from_raw(fr) else {
            return;
        };
        if live_fr.is_leaf() {
            let Some(live_wp) = live_fr.win() else {
                return;
            };
            let wp = live_wp.as_ptr();
            let mut live_wp_mut = live_wp.raw().as_live_mut();
            if LiveWindow::from_raw(wp).is_none_or(is_bottom_win_live) {
                let old = live_wp.status_height();
                if old != 0 && (!status || global) {
                    win_remove_status_line(wp, false)
                } else if old == 0 && !global && status {
                    live_wp_mut.set_status_height(1);
                    if !resize_frame_for_status(fr) {
                        return;
                    }
                    super::host::comp_col();
                }
                let height = live_wp.height();
                if (height - load::<i32>(wp, super::WIN_PREV_HEIGHT)).abs() == 1 {
                    *field::<i32>(wp, super::WIN_PREV_HEIGHT) = height
                }
            } else if live_wp.status_height() != 0 && global {
                win_remove_status_line(wp, true)
            } else if live_wp.status_height() == 0 && !global {
                live_wp_mut.set_status_height(1);
                live_wp_mut.set_hsep(0);
                super::host::comp_col();
            }
        } else {
            let mut child = live_fr.child();
            while let Some(c) = child {
                last_status_rec(c.as_ptr(), status, global);
                child = c.next();
            }
        }
    }
}
export!(reovim_last_status_rec,last_status_rec,(fr:*mut c_void,status:bool,global:bool)->());
unsafe fn last_status(more: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        last_status_rec(
            *super::host::topframe(),
            last_stl_height(more) > 0,
            global_stl_height() > 0,
        );
        win_float_anchor_laststatus();
    }
}
export!(reovim_last_status,last_status,(more:bool)->());
unsafe fn set_winbar_win(wp: *mut c_void, room: bool, valid: bool) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(mut live_wp) = LiveWindowMut::from_raw(wp) else {
            return 0;
        };
        let local = load::<*mut u8>(wp, crate::value::window::WIN_LOCALBAR);
        let bar = desired_winbar_height(
            live_wp.as_ref().is_floating(),
            *local != 0,
            **super::host::winbar() != 0,
        );
        if live_wp.as_ref().bar_height() != bar {
            if bar == 1 && live_wp.as_ref().view_height() <= 1 {
                if live_wp.as_ref().is_floating() {
                    super::host::error(5, "");
                    return super::NOTDONE;
                } else if !room
                    || !live_wp
                        .as_ref()
                        .frame()
                        .is_some_and(|f| resize_frame_for_winbar(f.as_ptr()))
                {
                    return 0;
                }
            }
            live_wp.set_bar_height(bar);
            crate::value::window::frame::reovim_win_set_inner_size(wp, valid);
            if bar == 0 {
                clear_clicks(wp, true)
            }
        }
        1
    }
}
export!(reovim_set_winbar_win,set_winbar_win,(wp:*mut c_void,room:bool,valid:bool)->i32);
unsafe fn set_winbar(room: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut wp = *super::host::first_win();
        while !wp.is_null() {
            if set_winbar_win(wp, room, true) == 0 {
                break;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
    }
}
export!(reovim_set_winbar,set_winbar,(room:bool)->());
/// Pure Safe Rust doubly-linked list insertion for `win_append`.
/// Returns `(update_first, update_last)` indicating whether the list head/tail must point to `wp`.
fn win_append_live(
    mut after: Option<LiveWindowMut<'_>>,
    mut wp: LiveWindowMut<'_>,
    mut before: Option<LiveWindowMut<'_>>,
) -> (bool, bool) {
    let wp_ref = wp.raw();
    wp.set_next(before.as_ref().map(LiveWindowMut::raw));
    wp.set_prev(after.as_ref().map(LiveWindowMut::raw));
    let update_first = match after.as_mut() {
        Some(after_win) => {
            after_win.set_next(Some(wp_ref));
            false
        }
        None => true,
    };
    let update_last = match before.as_mut() {
        Some(before_win) => {
            before_win.set_prev(Some(wp_ref));
            false
        }
        None => true,
    };
    (update_first, update_last)
}

unsafe fn win_append(after: *mut c_void, wp: *mut c_void, tp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_wp) = LiveWindowMut::from_raw(wp) else {
            return;
        };
        let wp_ref = live_wp.raw();
        let live_after = LiveWindowMut::from_raw(after);
        let mut live_tp = LiveTabpageMut::from_raw(tp);
        let before_raw = match live_after.as_ref() {
            Some(a) => a.as_ref().next().map_or(ptr::null_mut(), |w| w.as_ptr()),
            None => match live_tp.as_ref() {
                Some(t) => t
                    .as_ref()
                    .first_win()
                    .map_or(ptr::null_mut(), |w| w.as_ptr()),
                None => *super::host::first_win(),
            },
        };
        let live_before = LiveWindowMut::from_raw(before_raw);
        let (update_first, update_last) = win_append_live(live_after, live_wp, live_before);
        if update_first {
            if let Some(t) = live_tp.as_mut() {
                t.set_first_win(Some(wp_ref));
            } else {
                *super::host::first_win() = wp_ref.as_ptr();
            }
        }
        if update_last {
            if let Some(t) = live_tp.as_mut() {
                t.set_last_win(Some(wp_ref));
            } else {
                *super::host::last_win() = wp_ref.as_ptr();
            }
        }
    }
}
export!(reovim_win_append,win_append,(after:*mut c_void,wp:*mut c_void,tp:*mut c_void)->());
unsafe fn win_remove(wp: *mut c_void, tp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_wp) = LiveWindowMut::from_raw(wp) else {
            return;
        };
        let prev_ref = live_wp.as_ref().prev().map(|w| w.raw());
        let next_ref = live_wp.as_ref().next().map(|w| w.raw());
        let mut live_tp = LiveTabpageMut::from_raw(tp);
        if let Some(mut prev) = prev_ref.map(|r| r.as_live_mut()) {
            prev.set_next(next_ref);
        } else if let Some(t) = live_tp.as_mut() {
            t.set_first_win(next_ref);
        } else {
            *super::host::first_win() = next_ref.map_or(ptr::null_mut(), WindowRef::as_ptr);
            if let Some(mut cur_tp) = LiveTabpageMut::from_raw(*super::host::current_tab()) {
                cur_tp.set_first_win(next_ref);
            }
        }
        if let Some(mut next) = next_ref.map(|r| r.as_live_mut()) {
            next.set_prev(prev_ref);
        } else if let Some(t) = live_tp.as_mut() {
            t.set_last_win(prev_ref);
        } else {
            *super::host::last_win() = prev_ref.map_or(ptr::null_mut(), WindowRef::as_ptr);
            if let Some(mut cur_tp) = LiveTabpageMut::from_raw(*super::host::current_tab()) {
                cur_tp.set_last_win(prev_ref);
            }
        }
    }
}
export!(reovim_win_remove,win_remove,(wp:*mut c_void,tp:*mut c_void)->());
unsafe fn frame_flatten(fr: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_fr) = LiveFrame::from_raw(fr) else {
            return;
        };
        if live_fr.next().is_some() || live_fr.prev().is_some() {
            return;
        }
        let Some(parent_live) = live_fr.parent() else {
            return;
        };
        let parent_ref = parent_live.raw();
        let mut parent = parent_ref.as_live_mut();
        let child_ref = live_fr.child().map(LiveFrame::raw);
        let wp_ref = live_fr.win().map(LiveWindow::raw);
        if let Some(layout) = live_fr.layout() {
            parent.set_layout(layout);
        }
        parent.set_child(child_ref);
        let mut node = child_ref;
        while let Some(n_ref) = node {
            let mut n = n_ref.as_live_mut();
            n.set_parent(Some(parent_ref));
            node = n.as_ref().next().map(LiveFrame::raw);
        }
        parent.set_win(wp_ref);
        if let Some(mut wp) = wp_ref.map(|r| r.as_live_mut()) {
            wp.set_frame(Some(parent_ref));
        }
        if let Some(mut top) =
            reovim_base::typed_refs::LiveFrameMut::from_raw(*super::host::topframe())
            && top.as_ref().child().map(LiveFrame::raw) == Some(live_fr.raw())
        {
            top.set_child(Some(parent_ref));
        }
        crate::allocation::xfree(fr);
        let Some(grand_live) = parent.as_ref().parent() else {
            return;
        };
        if grand_live.layout_raw() == parent.as_ref().layout_raw() {
            let grand_ref = grand_live.raw();
            let mut grand = grand_ref.as_live_mut();
            let children_ref = parent.as_ref().child().map(LiveFrame::raw);
            if grand.as_ref().child().map(LiveFrame::raw) == Some(parent_ref) {
                grand.set_child(children_ref);
            }
            let prev_ref = parent.as_ref().prev().map(LiveFrame::raw);
            let next_ref = parent.as_ref().next().map(LiveFrame::raw);
            if let Some(mut children) = children_ref.map(|r| r.as_live_mut()) {
                children.set_prev(prev_ref);
            }
            if let Some(mut prev) = prev_ref.map(|r| r.as_live_mut()) {
                prev.set_next(children_ref);
            }
            let mut cur = children_ref;
            while let Some(n_ref) = cur {
                let mut n = n_ref.as_live_mut();
                n.set_parent(Some(grand_ref));
                let sibling = n.as_ref().next().map(LiveFrame::raw);
                if sibling.is_none() {
                    n.set_next(next_ref);
                    if let Some(mut next) = next_ref.map(|r| r.as_live_mut()) {
                        next.set_prev(Some(n_ref));
                    }
                    break;
                }
                cur = sibling;
            }
            if let Some(mut top) =
                reovim_base::typed_refs::LiveFrameMut::from_raw(*super::host::topframe())
                && top.as_ref().child().map(LiveFrame::raw) == Some(parent_ref)
            {
                top.set_child(Some(grand_ref));
            }
            crate::allocation::xfree(parent_ref.as_ptr());
        }
    }
}
export!(reovim_frame_flatten,frame_flatten,(fr:*mut c_void)->());
/// Pure Safe Rust maximum window count calculation for a vertical frame stack.
fn compute_max_wincount(
    mut height: i32,
    min_height: i64,
    global_winbar: bool,
    child_winbar_heights: impl Iterator<Item = i32>,
) -> i32 {
    if global_winbar {
        return height / (min_height as i32 + 2);
    }
    let mut count = 0;
    for wb_h in child_winbar_heights {
        let needed = min_height + 1 + i64::from(wb_h);
        if i64::from(height) < needed {
            break;
        }
        height -= min_height as i32 + 1 + wb_h;
        count += 1;
    }
    count + height / (min_height as i32 + 1)
}

/// Pure Safe Rust maximum window count calculation over a live frame tree.
fn get_maximum_wincount_live<'a>(
    fr: LiveFrame<'a>,
    height: i32,
    min_h: i64,
    global_winbar: bool,
    bar_height_of: impl Fn(LiveFrame<'a>) -> i32,
) -> i32 {
    if fr.layout() != Some(FrameLayout::Col) {
        return height / (min_h as i32 + 1 + bar_height_of(fr));
    }
    let mut child = fr.child();
    let child_iter = core::iter::from_fn(|| {
        let current = child?;
        child = current.next();
        Some(bar_height_of(current))
    });
    compute_max_wincount(height, min_h, global_winbar, child_iter)
}

/// Pure Safe Rust lookup of the first window in `tab` (using `firstwin` when `tab == curtab`).
#[inline]
fn first_win_of_tab<'a>(tab: reovim_base::typed_refs::LiveTabpage<'a>) -> Option<LiveWindow<'a>> {
    if super::host::curtab_live() == Some(tab) {
        super::host::firstwin_live()
    } else {
        tab.first_win()
    }
}

fn valid_tabpage_win(target: *mut c_void) -> i32 {
    let Some(target_tp) = TabpageRef::from_raw(target) else {
        return 0;
    };
    let mut tab = super::host::firsttab_live();
    while let Some(tp) = tab {
        if tp.raw() == target_tp {
            let mut win = first_win_of_tab(tp);
            while let Some(wp) = win {
                if win_valid_any_tab(wp.as_ptr()) {
                    return 1;
                }
                win = wp.next();
            }
            return 0;
        }
        tab = tp.next();
    }
    0
}
pub fn reovim_valid_tabpage_win(target: *mut c_void) -> i32 {
    valid_tabpage_win(target)
}
/// Pure Safe Rust line-number clamp returning `(clamped, was_adjusted)`.
#[inline]
fn clamp_lnum_for_lines(value: i32, max_lines: i32) -> (i32, bool) {
    if value > max_lines {
        (max_lines, true)
    } else {
        (value, false)
    }
}

fn check_lnums_both(current: bool, nested: bool) {
    use reovim_base::typed_refs::win;
    let Some(cur_buf) = super::host::curbuf_live() else {
        return;
    };
    let cur_buf_ref = cur_buf.raw();
    let cur_win_ref = super::host::curwin_live().map(|w| w.raw());
    let lines = cur_buf.line_count();
    let mut cur_tab = super::host::firsttab_live_mut();
    while let Some(mut tp) = cur_tab {
        let mut cur_win = first_win_live_mut(&mut tp);
        while let Some(mut live_wp) = cur_win {
            if (current || Some(live_wp.raw()) != cur_win_ref)
                && live_wp.as_ref().buffer().map(|b| b.raw()) == Some(cur_buf_ref)
            {
                let mut cursor = live_wp.read(win::CURSOR);
                let mut top = live_wp.as_ref().topline();
                if !nested {
                    live_wp.write(win::SAVED_CURSOR, cursor);
                    live_wp.write(win::SAVED_TOPLINE, top);
                }
                let (new_line, adjust) = clamp_lnum_for_lines(cursor.line, lines);
                cursor.line = new_line;
                live_wp.write(win::CURSOR, cursor);
                if adjust || !nested {
                    live_wp.write(win::CORRECTED_CURSOR, cursor);
                }
                let (new_top, adjust) = clamp_lnum_for_lines(top, lines);
                top = new_top;
                live_wp.write(win::TOPLINE, top);
                if adjust || !nested {
                    live_wp.write(win::CORRECTED_TOPLINE, top);
                }
            }
            cur_win = live_wp.into_next();
        }
        cur_tab = tp.into_next();
    }
}
pub fn reovim_check_lnums_both(current: bool, nested: bool) {
    check_lnums_both(current, nested);
}
fn reset_lnums() {
    use reovim_base::typed_refs::win;
    let cur_buf_ref = super::host::curbuf_live().map(|b| b.raw());
    let mut cur_tab = super::host::firsttab_live_mut();
    while let Some(mut tp) = cur_tab {
        let mut cur_win = first_win_live_mut(&mut tp);
        while let Some(mut live_wp) = cur_win {
            if live_wp.as_ref().buffer().map(|b| b.raw()) == cur_buf_ref {
                let corrected = live_wp.read(win::CORRECTED_CURSOR);
                let cursor = live_wp.read(win::CURSOR);
                let saved = live_wp.read(win::SAVED_CURSOR);
                if (corrected.line, corrected.col, corrected.extra)
                    == (cursor.line, cursor.col, cursor.extra)
                    && saved.line != 0
                {
                    live_wp.write(win::CURSOR, saved);
                }
                let top = live_wp.read(win::SAVED_TOPLINE);
                if live_wp.read(win::CORRECTED_TOPLINE) == live_wp.as_ref().topline() && top != 0 {
                    live_wp.write(win::TOPLINE, top);
                }
                if live_wp
                    .as_ref()
                    .buffer()
                    .is_some_and(|b| top > b.line_count())
                {
                    let valid = live_wp.as_ref().valid() & !0x80;
                    live_wp.write(win::VALID, valid);
                }
            }
            cur_win = live_wp.into_next();
        }
        cur_tab = tp.into_next();
    }
}
pub fn reovim_reset_lnums() {
    reset_lnums();
}

/// Pure Safe Rust selection of the alternate tabpage when closing the current tabpage.
fn alt_tabpage_live<'a>(
    cur: reovim_base::typed_refs::LiveTabpage<'a>,
    first: reovim_base::typed_refs::LiveTabpage<'a>,
    prefer_left: bool,
) -> reovim_base::typed_refs::LiveTabpage<'a> {
    if let Some(next) = cur.next()
        && (!prefer_left || cur == first)
    {
        return next;
    }
    let mut tab = first;
    while let Some(next) = tab.next() {
        if next == cur {
            break;
        }
        tab = next;
    }
    tab
}

fn alt_tabpage_selected<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
    if super::host::tabclose_flags() & super::TABCLOSE_USELAST != 0
        && let Some(lastused) = super::host::lastused_tab_live()
        && valid_tabpage(lastused.as_ptr())
    {
        return Some(lastused);
    }
    let cur = super::host::curtab_live()?;
    let first = super::host::firsttab_live()?;
    Some(alt_tabpage_live(
        cur,
        first,
        super::host::tabclose_flags() & super::TABCLOSE_LEFT != 0,
    ))
}

fn alt_tabpage() -> *mut c_void {
    alt_tabpage_selected().map_or(ptr::null_mut(), |tp| tp.as_ptr())
}
pub fn reovim_alt_tabpage() -> *mut c_void {
    alt_tabpage()
}

/// Pure Safe Rust selection of the alternate sibling frame when closing `frame`.
fn win_altframe_live<'a>(
    frame: LiveFrame<'a>,
    split_below: bool,
    split_right: bool,
    is_fixed: impl Fn(LiveFrame<'a>, bool) -> bool,
) -> Option<LiveFrame<'a>> {
    let previous = frame.prev();
    let next = frame.next();
    let (Some(previous), Some(next)) = (previous, next) else {
        return previous.or(next);
    };
    let parent_layout = frame.parent().and_then(LiveFrame::layout);
    let row = parent_layout == Some(FrameLayout::Row);
    let column = parent_layout == Some(FrameLayout::Col);
    let (target, other) = if (column && split_below) || (row && split_right) {
        (previous, next)
    } else {
        (next, previous)
    };
    let swap = is_fixed(target, !row) && !is_fixed(other, !row);
    Some(if swap { other } else { target })
}

fn win_altframe_from_live<'a>(
    live_win: LiveWindow<'a>,
    live_tab: Option<reovim_base::typed_refs::LiveTabpage<'a>>,
) -> Option<LiveFrame<'a>> {
    if one_window_live(live_win, live_tab) {
        return alt_tabpage_selected()
            .and_then(|tp| tp.current_win())
            .and_then(|w| w.frame());
    }
    let frame = live_win.frame()?;
    win_altframe_live(
        frame,
        super::host::split_below_val(),
        super::host::split_right_val(),
        |fr, vertical| {
            if vertical {
                fixed_frame_live::<true>(fr)
            } else {
                fixed_frame_live::<false>(fr)
            }
        },
    )
}

unsafe fn winframe_find_altwin(
    win: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
    alternate: *mut *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if one_window(win, tab) {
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
        let mut target = LiveWindow::from_raw(win)
            .and_then(|w| {
                win_altframe_from_live(w, reovim_base::typed_refs::LiveTabpage::from_raw(tab))
            })
            .map_or(ptr::null_mut(), LiveFrame::as_ptr);
        let mut window = LiveFrame::from_raw(target)
            .and_then(frame2win_live)
            .map_or(ptr::null_mut(), |w| w.as_ptr());
        let target_window = load::<*mut c_void>(target, crate::value::window::FRAME_WIN);
        if !target_window.is_null() && load::<i32>(target_window, fixed) != 0 {
            let mut previous = load::<*mut c_void>(closed, super::FRAME_PREV);
            let mut next = load::<*mut c_void>(closed, crate::value::window::FRAME_NEXT);
            while !previous.is_null() || !next.is_null() {
                if !previous.is_null() {
                    let reserved = if height {
                        LiveFrame::from_raw(previous).is_some_and(fixed_frame_live::<true>)
                    } else {
                        LiveFrame::from_raw(previous).is_some_and(fixed_frame_live::<false>)
                    };
                    if !reserved {
                        target = previous;
                        window = LiveFrame::from_raw(target)
                            .and_then(frame2win_live)
                            .map_or(ptr::null_mut(), |w| w.as_ptr());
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
    win: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
    unflattened: *mut *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut alternate = ptr::null_mut();
        let window = winframe_find_altwin(win, direction, tab, &mut alternate);
        if window.is_null() {
            return window;
        }
        let closed = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        let parent = load::<*mut c_void>(closed, crate::value::window::FRAME_PARENT);
        let lock = retired::reovim_window_frame_lock();
        *lock += 1;
        let top_left = LiveFrame::from_raw(parent)
            .and_then(frame2win_live)
            .map_or(ptr::null_mut(), |w| w.as_ptr());
        let mut row = load::<i32>(top_left, crate::value::window::WIN_ROW);
        let mut col = load::<i32>(top_left, crate::value::window::WIN_COL);
        let previous = load::<*mut c_void>(closed, super::FRAME_PREV);
        if load::<i32>(win, crate::value::window::WIN_VSEP) == 0
            && load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 1
            && !previous.is_null()
        {
            frame_set_vsep(previous, false);
        }
        frame_remove(closed);
        let next = load::<*mut c_void>(closed, crate::value::window::FRAME_NEXT);
        if *direction == i32::from(b'v') {
            frame_new_height(
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_HEIGHT)
                    + load::<i32>(closed, crate::value::window::FRAME_HEIGHT),
                alternate == next,
                false,
                false,
            );
        } else {
            frame_new_width(
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_WIDTH)
                    + load::<i32>(closed, crate::value::window::FRAME_WIDTH),
                alternate == next,
                false,
            );
        }
        if alternate != previous
            && let Some(mut live_parent) = reovim_base::typed_refs::LiveFrameMut::from_raw(parent)
        {
            frame_comp_pos_live(&mut live_parent, &mut row, &mut col);
        }
        if unflattened.is_null() {
            frame_flatten(alternate);
        } else {
            *unflattened = alternate;
        }
        *lock -= 1;
        window
    }
}
export!(reovim_winframe_remove,winframe_remove,(win:*mut c_void,direction:*mut i32,tab:*mut c_void,unflattened:*mut *mut c_void)->*mut c_void);

unsafe fn winframe_restore(win: *mut c_void, direction: i32, alternate: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let frame = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        let previous = load::<*mut c_void>(frame, super::FRAME_PREV);
        let next = load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT);
        let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
        if !previous.is_null() {
            frame_append(previous, frame);
        } else {
            frame_insert(next, frame);
        }
        let layout = load::<u8>(parent, crate::value::window::FRAME_LAYOUT);
        if load::<i32>(win, crate::value::window::WIN_VSEP) == 0
            && layout == 1
            && !previous.is_null()
        {
            frame_set_vsep(previous, true);
        }
        if layout == 2 && !previous.is_null() {
            let global = global_stl_height();
            if global == 0 && load::<i32>(win, crate::value::window::WIN_STATUS_HEIGHT) == 0 {
                if let Some(mut live_prev) =
                    reovim_base::typed_refs::LiveFrameMut::from_raw(previous)
                {
                    frame_add_edge_live(&mut live_prev, true);
                }
            } else if global > 0
                && load::<i32>(win, crate::value::window::WIN_HSEP) == 0
                && let Some(mut live_prev) =
                    reovim_base::typed_refs::LiveFrameMut::from_raw(previous)
            {
                frame_add_edge_live(&mut live_prev, false);
            }
        }
        if direction == i32::from(b'v') {
            frame_new_height(
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_HEIGHT)
                    - load::<i32>(frame, crate::value::window::FRAME_HEIGHT),
                alternate == next,
                false,
                false,
            );
        } else if direction == i32::from(b'h') {
            frame_new_width(
                alternate,
                load::<i32>(alternate, crate::value::window::FRAME_WIDTH)
                    - load::<i32>(frame, crate::value::window::FRAME_WIDTH),
                alternate == next,
                false,
            );
        }
        if alternate != previous {
            let top_left = LiveFrame::from_raw(parent)
                .and_then(frame2win_live)
                .map_or(ptr::null_mut(), |w| w.as_ptr());
            let mut row = load::<i32>(top_left, crate::value::window::WIN_ROW);
            let mut col = load::<i32>(top_left, crate::value::window::WIN_COL);
            if let Some(mut live_parent) = reovim_base::typed_refs::LiveFrameMut::from_raw(parent) {
                frame_comp_pos_live(&mut live_parent, &mut row, &mut col);
            }
        }
    }
}
export!(reovim_winframe_restore,winframe_restore,(win:*mut c_void,direction:i32,alternate:*mut c_void)->());

/// Pure Safe Rust neighbor window search in the frame tree along the vertical (`VERTICAL=true`)
/// or horizontal (`VERTICAL=false`) axis.
pub(super) fn neighbor_frame_live<'a, const VERTICAL: bool>(
    tab: reovim_base::typed_refs::LiveTabpage<'a>,
    window: LiveWindow<'a>,
    backward: bool,
    mut count: i32,
) -> Option<LiveWindow<'a>> {
    use reovim_base::typed_refs::win;
    if window.is_floating() {
        if let Some(prev) = super::host::prevwin_live()
            && !prev.is_floating()
            && super::host::curtab_live().is_some_and(|ct| {
                let mut w = first_win_of_tab(ct);
                while let Some(cur) = w {
                    if cur == prev {
                        return true;
                    }
                    w = cur.next();
                }
                false
            })
        {
            return Some(prev);
        }
        return super::host::firstwin_live();
    }
    let mut found = window.frame();
    let top = tab.frame();
    let axis = if VERTICAL { 2 } else { 1 };
    while count != 0 {
        count = count.wrapping_sub(1);
        let mut frame = found?;
        let mut neighbor;
        loop {
            if Some(frame) == top {
                return found.and_then(|f| f.win());
            }
            neighbor = if backward { frame.prev() } else { frame.next() };
            let parent = frame.parent()?;
            if parent.layout_raw() == axis && neighbor.is_some() {
                break;
            }
            frame = parent;
        }
        let mut cur_neighbor = neighbor?;
        loop {
            let layout = cur_neighbor.layout_raw();
            if layout == 0 {
                found = Some(cur_neighbor);
                break;
            }
            let mut child = cur_neighbor.child()?;
            if layout != axis {
                let win_pos = if VERTICAL {
                    window.col() + window.read(win::WCOL)
                } else {
                    window.row() + window.read(win::WROW)
                };
                while let Some(next_child) = child.next() {
                    let child_edge = frame2win_live(child)
                        .map_or(0, |w| if VERTICAL { w.col() } else { w.row() })
                        + child.size(!VERTICAL);
                    if child_edge <= win_pos {
                        child = next_child;
                    } else {
                        break;
                    }
                }
            }
            if layout == axis && backward {
                while let Some(next_child) = child.next() {
                    child = next_child;
                }
            }
            cur_neighbor = child;
        }
    }
    found.and_then(|f| f.win())
}

fn win_init_size() {
    use reovim_base::typed_refs::win;
    let Some(mut live_win) = super::host::firstwin_live_mut() else {
        return;
    };
    let height = rows_available() as i32;
    let bar_height = live_win.as_ref().bar_height();
    let cols = super::host::columns_val();
    live_win.set_height(height);
    live_win.write(win::PREV_HEIGHT, height);
    live_win.write(win::VIEW_HEIGHT, height - bar_height);
    live_win.write(win::OUTER_HEIGHT, height);
    live_win.write(win::ROW_OFFSET, bar_height);
    live_win.set_width(cols);
    live_win.write(win::VIEW_WIDTH, cols);
    live_win.write(win::OUTER_WIDTH, cols);
    if let Some(mut top) = super::host::topframe_live_mut() {
        top.set_height(height);
        top.set_width(cols);
    }
}
pub fn reovim_win_init_size() {
    win_init_size();
}
unsafe fn win_new_screen_rows() {
    if super::host::firstwin_live().is_none() {
        return;
    }
    let height = (rows_available() as i32)
        .max(super::host::topframe_live().map_or(0, |f| frame_minimum_live::<true>(f, None)));
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if let Some(tf) = super::host::topframe_live() {
            frame_new_height(tf.as_ptr(), height, false, true, false);
        }
        if !super::host::topframe_live()
            .is_some_and(|tf| frame_check_dimension_live(tf, height, true))
            && let Some(tf) = super::host::topframe_live()
        {
            frame_new_height(tf.as_ptr(), height, false, false, false);
        }
        win_comp_pos();
        win_reconfig_floats();
        super::host::compute_cmdrow();
        if let Some(mut curtab) = super::host::curtab_live_mut() {
            curtab.write(
                reovim_base::typed_refs::tab::CH_USED,
                super::host::command_height_val(),
            );
        }
        if !reovim_base::editor_globals::skip_win_fix_scroll() {
            crate::value::window::frame::reovim_win_fix_scroll(true);
        }
    }
}
export!(reovim_win_new_screen_rows,win_new_screen_rows,()->());
unsafe fn win_new_screen_cols() {
    if super::host::firstwin_live().is_none() {
        return;
    }
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let cols = *super::host::columns();
        if let Some(tf) = super::host::topframe_live() {
            frame_new_width(tf.as_ptr(), cols, false, true);
        }
        if !super::host::topframe_live()
            .is_some_and(|tf| frame_check_dimension_live(tf, cols, false))
            && let Some(tf) = super::host::topframe_live()
        {
            frame_new_width(tf.as_ptr(), cols, false, false);
        }
        win_comp_pos();
        win_reconfig_floats();
    }
}
export!(reovim_win_new_screen_cols,win_new_screen_cols,()->());
/// Pure Safe Rust target and predecessor lookup for `tabpage_move`.
/// Returns `None` if no move is needed or `cur` is not reachable from `first`.
fn find_tabpage_move_target<'a>(
    first: reovim_base::typed_refs::LiveTabpage<'a>,
    cur: reovim_base::typed_refs::LiveTabpage<'a>,
    nr: i32,
) -> Option<(
    reovim_base::typed_refs::LiveTabpage<'a>,
    Option<reovim_base::typed_refs::LiveTabpage<'a>>,
)> {
    let mut target = first;
    let mut n = 1;
    while let Some(next) = target.next() {
        if n >= nr {
            break;
        }
        target = next;
        n += 1;
    }
    if target == cur || (nr > 0 && target.next() == Some(cur)) {
        return None;
    }
    let prev = if cur == first {
        None
    } else {
        let mut p = first;
        loop {
            let next = p.next()?;
            if next == cur {
                break Some(p);
            }
            p = next;
        }
    };
    Some((target, prev))
}

unsafe fn tabpage_move(nr: i32) {
    use reovim_base::typed_refs::{LiveTabpage, tab};
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(first) = LiveTabpage::from_raw(*super::host::first_tab()) else {
            return;
        };
        if first.next().is_none() || reovim_base::editor_globals::tabpage_move_disallowed() != 0 {
            return;
        }
        let Some(cur) = LiveTabpage::from_raw(*super::host::current_tab()) else {
            return;
        };
        let Some((target, prev)) = find_tabpage_move_target(first, cur, nr) else {
            return;
        };
        let cur_next_ptr = cur.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
        if let Some(prev_tp) = prev {
            prev_tp.raw().as_live_mut().write(tab::NEXT, cur_next_ptr);
        } else {
            *super::host::first_tab() = cur_next_ptr;
        }
        let mut cur_mut = cur.raw().as_live_mut();
        if nr <= 0 {
            cur_mut.write(tab::NEXT, *super::host::first_tab());
            *super::host::first_tab() = cur.as_ptr();
        } else {
            let target_next_ptr = target.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            cur_mut.write(tab::NEXT, target_next_ptr);
            target.raw().as_live_mut().write(tab::NEXT, cur.as_ptr());
        }
        reovim_base::editor_globals::set_redraw_tabline(true);
    }
}
export!(reovim_tabpage_move,tabpage_move,(nr:i32)->());
/// Pure Safe Rust parser for `'foldcolumn'` width (`"0"`..`"9"`, `"auto"`, `"auto:N"`).
fn parse_foldcolumn_width(bytes: &[u8], deepest_nesting: impl FnOnce() -> i32) -> i32 {
    if let Some(rest) = bytes.strip_prefix(b"auto") {
        let requested = match rest {
            [b':', d, ..] => i32::from(*d) - i32::from(b'0'),
            _ => 1,
        };
        requested.min(deepest_nesting())
    } else {
        i32::from(bytes.first().copied().unwrap_or(0)) - i32::from(b'0')
    }
}

unsafe fn win_fdccol_count(window: *mut c_void) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let column = load::<*const u8>(window, crate::value::window::WIN_FOLDCOLUMN);
        let bytes = CStr::from_ptr(column.cast()).to_bytes();
        parse_foldcolumn_width(bytes, || super::host::deepest_nesting(window))
    }
}
export!(reovim_win_fdccol_count,win_fdccol_count,(window:*mut c_void)->i32);
fn snapshot_windows_scroll_size() {
    use reovim_base::typed_refs::win;
    let mut cur = super::host::firstwin_live_mut();
    while let Some(mut live_w) = cur {
        let (topline, topfill, leftcol, skipcol, width, height) = {
            let r = live_w.as_ref();
            (
                r.topline(),
                r.topfill(),
                r.leftcol(),
                r.skipcol(),
                r.width(),
                r.height(),
            )
        };
        live_w.write(win::LAST_TOPLINE, topline);
        live_w.write(win::LAST_TOPFILL, topfill);
        live_w.write(win::LAST_LEFTCOL, leftcol);
        live_w.write(win::LAST_SKIPCOL, skipcol);
        live_w.write(win::LAST_WIDTH, width);
        live_w.write(win::LAST_HEIGHT, height);
        cur = live_w.into_next();
    }
}
pub fn reovim_snapshot_windows_scroll_size() {
    snapshot_windows_scroll_size();
}

unsafe fn make_win_info_dict(
    width: i32,
    height: i32,
    topline: i32,
    topfill: i32,
    leftcol: i32,
    skipcol: i32,
) -> *mut Dict {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let dictionary = reovim_tv_dict_alloc();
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
                dictionary,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                &number,
            ) == 0
            {
                reovim_tv_dict_unref(dictionary);
                return ptr::null_mut();
            }
        }
        dictionary
    }
}
export!(reovim_make_win_info_dict,make_win_info_dict,(width:i32,height:i32,topline:i32,topfill:i32,leftcol:i32,skipcol:i32)->*mut Dict);
unsafe fn check_window_scroll_resize(
    size_count: *mut i32,
    first_scroll: *mut *mut c_void,
    first_size: *mut *mut c_void,
    windows: *mut List,
    event: *mut Dict,
) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
        let mut window = *super::host::first_win();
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
                let dictionary =
                    make_win_info_dict(delta[0], delta[1], delta[2], delta[3], delta[4], delta[5]);
                if dictionary.is_null() {
                    break;
                }
                let key = WindowDecimal::new(i64::from(load::<i32>(
                    window,
                    crate::value::window::WIN_HANDLE,
                )));
                if reovim_tv_dict_add_dict(event, key.as_ptr(), key.digits().len(), dictionary) == 0
                {
                    reovim_tv_dict_unref(dictionary);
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
                totals[0], totals[1], totals[2], totals[3], totals[4], totals[5],
            );
            if !all.is_null() {
                if reovim_tv_dict_add_dict(event, c"all".as_ptr().cast(), 3, all) == 0 {
                    reovim_tv_dict_unref(all);
                } else {
                    (*all).refs -= 1;
                }
            }
        }
    }
}
export!(reovim_check_window_scroll_resize,check_window_scroll_resize,(size_count:*mut i32,first_scroll:*mut *mut c_void,first_size:*mut *mut c_void,windows:*mut List,event:*mut Dict)->());

unsafe fn win_size_save(array: *mut GArray) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        garray::reovim_ga_init(array, core::mem::size_of::<i32>() as i32, 1);
        garray::grow(array, win_count() * 2 + 1);
        let data = (*array).data.cast::<i32>();
        *data = (rows_available() as i32) + global_stl_height() - last_stl_height(false);
        let mut index = 1;
        for window in WindowIter::from_raw(*super::host::first_win()) {
            let live_w = window.as_live();
            *data.add(index) = live_w.outer_width();
            *data.add(index + 1) = live_w.height();
            index += 2;
        }
        (*array).len = index as i32;
    }
}
export!(reovim_win_size_save,win_size_save,(array:*mut GArray)->());
unsafe fn win_size_restore(array: *mut GArray) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let data = (*array).data.cast::<i32>();
        if win_count() * 2 + 1 == (*array).len
            && i64::from(*data)
                == rows_available() + i64::from(global_stl_height() - last_stl_height(false))
        {
            for _ in 0..2 {
                let mut index = 1;
                for window in WindowIter::from_raw(*super::host::first_win()) {
                    let width = *data.add(index);
                    let height = *data.add(index + 1);
                    index += 2;
                    let live_w = window.as_live();
                    if !live_w.is_floating() {
                        if let Some(fr) = live_w.frame() {
                            frame_set_size::<false>(fr.as_ptr(), width);
                        }
                        win_setheight_win(height, window.as_ptr());
                    }
                }
            }
            win_comp_pos();
        }
    }
}
export!(reovim_win_size_restore,win_size_restore,(array:*mut GArray)->());

pub(super) fn valid_tabpage(target: *mut c_void) -> bool {
    let Some(target_tp) = TabpageRef::from_raw(target) else {
        return false;
    };
    super::host::tabpages_iter().any(|t| t == target_tp)
}
pub fn reovim_valid_tabpage(target: *mut c_void) -> bool {
    valid_tabpage(target)
}
fn win_valid_any_tab(target: *mut c_void) -> bool {
    let Some(target_win) = WindowRef::from_raw(target) else {
        return false;
    };
    let mut tab = super::host::firsttab_live();
    while let Some(tp) = tab {
        let mut win = first_win_of_tab(tp);
        while let Some(wp) = win {
            if wp.raw() == target_win {
                return true;
            }
            win = wp.next();
        }
        tab = tp.next();
    }
    false
}
pub fn reovim_win_valid_any_tab(target: *mut c_void) -> bool {
    win_valid_any_tab(target)
}

/// Pure Safe Rust default `'scroll'` value for a window view height.
#[inline]
fn default_scroll_amount(view_height: i32) -> i64 {
    i64::from((view_height / 2).max(1))
}

/// Pure Safe Rust `'scroll'` recomputation on a live window handle.
/// Returns `true` when the scroll value changed.
fn win_comp_scroll_live(win: &mut LiveWindowMut<'_>) -> bool {
    let scroll = default_scroll_amount(win.as_ref().view_height());
    let old = win.as_ref().scroll();
    win.set_scroll(scroll);
    scroll != old
}

unsafe fn win_comp_scroll(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(mut live_win) = LiveWindowMut::from_raw(window) else {
            return;
        };
        if win_comp_scroll_live(&mut live_win) {
            *field::<i32>(window, super::WIN_SCROLL_SID) = super::LAYOUT_SID;
            *field::<i32>(window, super::WIN_SCROLL_LNUM) = 0;
        }
    }
}
export!(reovim_win_comp_scroll,win_comp_scroll,(window:*mut c_void)->());
/// Pure Safe Rust target row and skipcol adjustment when a wrapped cursor line
/// overflows `height` during `scroll_to_fraction`. Returns `(new_row, added_skipcol)`.
fn compute_overflow_skipcol(
    mut row: i32,
    height: i32,
    first_width: i32,
    cont_width: i32,
) -> (i32, i32) {
    if row < height || first_width <= 0 {
        return (row, 0);
    }
    let mut added = first_width;
    row -= 1;
    while row >= height {
        added += cont_width;
        row -= 1;
    }
    (row, added)
}

unsafe fn scroll_to_fraction(window: *mut c_void, previous_height: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let height = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT);
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if height > 0
            && (load::<i32>(window, crate::value::window::WIN_SCROLLBIND) == 0
                || window == *super::host::current_win())
            && (height < load::<i32>(buffer, crate::value::window::BUF_LINES)
                || load::<i32>(window, crate::value::window::WIN_TOPLINE) > 1)
        {
            let cursor = load::<crate::value::mbyte::Position>(window, super::host::win_cursor());
            let mut line = cursor.line.max(1);
            let mut row =
                (load::<i32>(window, super::WIN_FRACTION) * height - 1) / super::FRACTION_MULT;
            *field::<i32>(window, crate::value::window::WIN_WROW) = row;
            let mut line_size = crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win_col(
                window,
                line,
                cursor.col as isize,
            ) - 1;
            let mut screen_line = row - line_size;
            if screen_line >= 0 {
                let rows =
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win(window, line, false);
                if screen_line > load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) - rows {
                    screen_line = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) - rows;
                    row -= rows - line_size;
                    *field::<i32>(window, crate::value::window::WIN_WROW) = row;
                }
            }
            if screen_line < 0 {
                row = line_size;
                let view_height = load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT);
                let view_width = load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH);
                let col_off = crate::upcalls_l5_cursor::reovim_upcall_l5c_win_col_off(window);
                let first_width = view_width - col_off;
                let cont_width = if row > view_height && first_width > 0 {
                    first_width + crate::upcalls_l5_cursor::reovim_upcall_l5c_win_col_off2(window)
                } else {
                    0
                };
                let (new_row, added_skipcol) =
                    compute_overflow_skipcol(row, view_height, first_width, cont_width);
                row = new_row;
                *field::<i32>(window, crate::value::window::WIN_WROW) = row;
                if added_skipcol != 0 {
                    *field::<i32>(window, crate::value::window::WIN_SKIPCOL) += added_skipcol;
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
                        line_size = i32::from(!super::host::conceal_line(window, line - 1));
                        screen_line -= 1;
                        break;
                    }
                    line -= 1;
                    line_size = if line == load::<i32>(window, crate::value::window::WIN_TOPLINE) {
                        crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win_nofill(
                            window, line, true,
                        ) + load::<i32>(window, crate::value::window::WIN_TOPFILL)
                    } else {
                        crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win(window, line, true)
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
            crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(window, line);
        }
        if window == *super::host::current_win() {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_curs_columns(window, i32::from(false));
        }
        if previous_height > 0 {
            *field::<i32>(window, super::WIN_PREV_FRACTION_ROW) =
                load(window, crate::value::window::WIN_WROW);
        }
        crate::value::window::eval_retired::reovim_window_redraw_level(window, super::UPDATE_SOME);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(window);
    }
}
export!(reovim_scroll_to_fraction,scroll_to_fraction,(window:*mut c_void,previous_height:i32)->());
unsafe fn win_set_inner_size(window: *mut c_void, valid_cursor: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
                if window == *super::host::current_win()
                    && (**super::SPLIT_KEEP == b'c'
                        || load::<bool>(window, crate::value::window::WIN_FLOATING))
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
                        *super::host::current_win(),
                    );
                }
                if load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) != previous_height {
                    return;
                }
                if load::<i32>(window, crate::value::window::WIN_WROW)
                    != load::<i32>(window, super::WIN_PREV_FRACTION_ROW)
                {
                    set_fraction(window);
                }
            }
            *field::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) = height;
            win_comp_scroll(window);
            if valid_cursor
                && !*super::EXITING
                && (**super::SPLIT_KEEP == b'c'
                    || load::<bool>(window, crate::value::window::WIN_FLOATING))
            {
                *field::<i32>(window, crate::value::window::WIN_SKIPCOL) = 0;
                scroll_to_fraction(window, previous_height);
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
                crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window);
                crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(window);
                if window == *super::host::current_win()
                    && (**super::SPLIT_KEEP == b'c'
                        || load::<bool>(window, crate::value::window::WIN_FLOATING))
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_curs_columns(
                        window,
                        i32::from(true),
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

/// Pure Safe Rust target line calculation for `win_fix_cursor`.
/// Returns `0` when the cursor already lies within the visible scrolloff band.
#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_fix_cursor_target(
    line: i32,
    top: i32,
    bottom: i32,
    botline: i32,
    buf_lines: i32,
    topline: i32,
    scrolloff: i32,
    height: i32,
) -> i32 {
    if line > bottom && botline - buf_lines != 1 {
        bottom
    } else if line < top && topline != 1 {
        if scrolloff == height / 2 { bottom } else { top }
    } else {
        0
    }
}

unsafe fn win_fix_cursor(normal: bool) {
    use reovim_base::typed_refs::win;
    let Some(mut w) = super::host::curwin_live_mut() else {
        return;
    };
    let Some(buf) = w.as_ref().buffer() else {
        return;
    };
    let height = w.read(win::VIEW_HEIGHT);
    let buf_lines = buf.line_count();
    if reovim_base::editor_globals::skip_win_fix_cursor()
        || !w.read(win::FIX_CURSOR_PENDING)
        || buf_lines < height
    {
        return;
    }
    w.write(win::FIX_CURSOR_PENDING, false);
    // SAFETY: `w` is the live `curwin` on the editor main thread with valid cursor/buffer state.
    unsafe {
        let scrolloff = i64::from(height / 2).min(super::host::scrolloff(w.as_ptr())) as i32;
        let saved_cursor = w.read(win::CURSOR);
        let line = saved_cursor.line;
        let mut probe = saved_cursor;
        probe.line = w.read(win::TOPLINE);
        w.write(win::CURSOR, probe);
        super::host::cursor_down(w.as_ptr(), scrolloff);
        let top = w.read(win::CURSOR).line;
        probe.line = w.read(win::BOTLINE) - 1;
        w.write(win::CURSOR, probe);
        super::host::cursor_up(w.as_ptr(), scrolloff);
        let bottom = w.read(win::CURSOR).line;
        w.write(win::CURSOR, saved_cursor);
        let target = compute_fix_cursor_target(
            line,
            top,
            bottom,
            w.read(win::BOTLINE),
            buf_lines,
            w.read(win::TOPLINE),
            scrolloff,
            height,
        );
        if target != 0 {
            if normal {
                super::host::set_jumpmark();
                let mut next_cursor = w.read(win::CURSOR);
                next_cursor.line = target;
                w.write(win::CURSOR, next_cursor);
            } else {
                w.write(
                    win::FRACTION,
                    if target == bottom {
                        super::FRACTION_MULT
                    } else {
                        0
                    },
                );
                scroll_to_fraction(w.as_ptr(), w.read(win::PREV_HEIGHT));
                crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(
                    *super::host::current_win(),
                );
            }
        }
    }
}
export!(reovim_win_fix_cursor,win_fix_cursor,(normal:bool)->());
unsafe fn win_fix_scroll(resize: bool) {
    use reovim_base::typed_refs::win;
    // SAFETY: Main-thread window scroll adjustment across the live window list.
    unsafe {
        if **super::SPLIT_KEEP == b'c' {
            return;
        }
        reovim_base::editor_globals::set_skip_update_topline(true);
        let split_keep_screen = **super::SPLIT_KEEP == b's';
        let cur_win = super::host::curwin_live().map(LiveWindow::raw);
        let mut cur = super::host::firstwin_live_mut();
        while let Some(mut w) = cur {
            let height = w.read(win::HEIGHT);
            let previous_height = w.read(win::PREV_HEIGHT);
            if !w.read(win::FLOATING) && height != previous_height {
                w.write(win::FIX_CURSOR_PENDING, true);
                let row = w.read(win::ROW);
                let previous_row = w.read(win::PREV_ROW);
                let buf_lines = w
                    .as_ref()
                    .buffer()
                    .map_or(0, reovim_base::typed_refs::LiveBuffer::line_count);
                if split_keep_screen && row != previous_row && w.read(win::BOTLINE) - 1 <= buf_lines
                {
                    let difference = (row - previous_row) + (height - previous_height);
                    let saved = w.read(win::CURSOR);
                    let mut probe = saved;
                    probe.line = w.read(win::BOTLINE) - 1;
                    w.write(win::CURSOR, probe);
                    if difference > 0 {
                        super::host::cursor_down(w.as_ptr(), difference);
                    } else {
                        super::host::cursor_up(w.as_ptr(), -difference);
                    }
                    w.write(win::FRACTION, super::FRACTION_MULT);
                    scroll_to_fraction(w.as_ptr(), previous_height);
                    w.write(win::CURSOR, saved);
                    let valid = w.read(win::VALID);
                    w.write(win::VALID, valid & !super::VALID_WCOL);
                } else if Some(w.raw()) == cur_win {
                    let valid = w.read(win::VALID);
                    w.write(win::VALID, valid & !super::VALID_CROW);
                }
                crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(w.as_ptr());
                crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(w.as_ptr());
            }
            let h = w.read(win::HEIGHT);
            let r = w.read(win::ROW);
            w.write(win::PREV_HEIGHT, h);
            w.write(win::PREV_ROW, r);
            cur = w.into_next();
        }
        reovim_base::editor_globals::set_skip_update_topline(false);
        if super::host::real_state() & super::NORMAL_MODES == 0 {
            win_fix_cursor(false);
        } else if resize {
            win_fix_cursor(true);
        }
    }
}
export!(reovim_win_fix_scroll,win_fix_scroll,(resize:bool)->());

unsafe fn did_set_winminheight(_args: *mut c_void) -> *const u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut first = true;
        let minimum = super::host::min_height().cast_mut();
        while *minimum > 0 {
            let room = *super::host::rows() - *super::host::command_height() as i32;
            if room >= min_rows_for_all_tabpages() {
                break;
            }
            *minimum -= 1;
            if first {
                super::host::error(5, "");
                first = false;
            }
        }
        ptr::null()
    }
}
unsafe fn did_set_winminwidth(_args: *mut c_void) -> *const u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut first = true;
        let minimum = super::MIN_WIDTH.cast_mut();
        while *minimum > 0 {
            if *super::host::columns()
                >= super::host::topframe_live().map_or(0, |f| frame_minimum_live::<false>(f, None))
            {
                break;
            }
            *minimum -= 1;
            if first {
                super::host::error(5, "");
                first = false;
            }
        }
        ptr::null()
    }
}
export!(reovim_did_set_winminheight,did_set_winminheight,(args:*mut c_void)->*const u8);
export!(reovim_did_set_winminwidth,did_set_winminwidth,(args:*mut c_void)->*const u8);

/// Pure Safe Rust tabpage navigation target selection for `goto_tabpage`.
fn resolve_goto_tabpage<'a>(
    first: reovim_base::typed_refs::LiveTabpage<'a>,
    cur: reovim_base::typed_refs::LiveTabpage<'a>,
    count: i32,
) -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
    if count == 0 {
        return Some(cur.next().unwrap_or(first));
    }
    if count < 0 {
        let mut previous = cur;
        let mut target = first;
        for _ in count..0 {
            target = first;
            while let Some(next) = target.next() {
                if next == previous {
                    break;
                }
                target = next;
            }
            previous = target;
        }
        return Some(target);
    }
    if count == 9999 {
        let mut target = first;
        while let Some(next) = target.next() {
            target = next;
        }
        return Some(target);
    }
    let mut target = first;
    for _ in 1..count {
        target = target.next()?;
    }
    Some(target)
}

unsafe fn goto_tabpage_tp(tab: *mut c_void, enter: bool, leave: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if (enter || leave) && reovim_base::editor_globals::cmdwin_type() != 0 {
            super::host::cmdwin_error();
            return;
        }
        super::host::clear_keep_msg();
        reovim_base::editor_globals::set_skip_win_fix_scroll(true);
        let new_buf = reovim_base::typed_refs::LiveTabpage::from_raw(tab)
            .and_then(|tp| tp.current_win())
            .and_then(|w| w.buffer())
            .map_or(ptr::null_mut(), |b| b.as_ptr());
        if tab != *super::host::current_tab() && leave_tabpage(new_buf, leave) != 0 {
            let target = if valid_tabpage(tab) {
                tab
            } else {
                *super::host::current_tab()
            };
            enter_tabpage(target, *super::host::current_buf(), enter, leave);
        }
        reovim_base::editor_globals::set_skip_win_fix_scroll(false);
    }
}
export!(reovim_goto_tabpage_tp,goto_tabpage_tp,(tab:*mut c_void,enter:bool,leave:bool)->());
unsafe fn goto_tabpage(count: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if super::host::text_locked() {
            eval_retired::text_locked_msg();
            return;
        }
        let Some(first) = reovim_base::typed_refs::LiveTabpage::from_raw(*super::host::first_tab())
        else {
            return;
        };
        if first.next().is_none() {
            if count > 1 {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            }
            return;
        }
        let Some(cur) = reovim_base::typed_refs::LiveTabpage::from_raw(*super::host::current_tab())
        else {
            return;
        };
        let Some(target) = resolve_goto_tabpage(first, cur, count) else {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        };
        goto_tabpage_tp(target.as_ptr(), true, true);
    }
}
export!(reovim_goto_tabpage,goto_tabpage,(count:i32)->());
unsafe fn goto_tabpage_lastused() -> bool {
    let Some(tp) = super::host::lastused_tab_live() else {
        return false;
    };
    let tp_ptr = tp.as_ptr();
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !valid_tabpage(tp_ptr) {
            return false;
        }
        goto_tabpage_tp(tp_ptr, true, true);
        true
    }
}
export!(reovim_goto_tabpage_lastused,goto_tabpage_lastused,()->bool);
unsafe fn goto_tabpage_win(tab: *mut c_void, window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        goto_tabpage_tp(tab, true, true);
        if let (Some(curtab), Some(wref)) =
            (super::host::curtab_live(), WindowRef::from_raw(window))
            && curtab.as_ptr() == tab
            && tabpage_win_valid_live(curtab, wref)
        {
            enter_window(window, true);
        }
    }
}
export!(reovim_goto_tabpage_win,goto_tabpage_win,(tab:*mut c_void,window:*mut c_void)->());
unsafe fn win_goto(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let previous = *super::host::current_win();
        if super::host::locked() {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER)
            != *super::host::current_buf()
        {
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        } else if *super::host::visual_active() {
            *field::<crate::value::mbyte::Position>(window, super::host::win_cursor()) =
                load(previous, super::host::win_cursor());
        }
        if !tabpage_win_valid(*super::host::current_tab(), window) {
            return;
        }
        enter_window(window, true);
        if tabpage_win_valid(*super::host::current_tab(), previous)
            && load::<i64>(previous, crate::value::window::WIN_CONCEAL) > 0
            && *super::host::msg_scrolled() == 0
        {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                previous,
                load::<crate::value::mbyte::Position>(previous, super::host::win_cursor()).line,
            );
        }
        let current = *super::host::current_win();
        if load::<i64>(current, crate::value::window::WIN_CONCEAL) > 0
            && *super::host::msg_scrolled() == 0
        {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                current,
                load::<crate::value::mbyte::Position>(current, super::host::win_cursor()).line,
            );
        }
    }
}
export!(reovim_win_goto,win_goto,(window:*mut c_void)->());
unsafe fn buf_jump_open_win(buffer: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(target_buf) = reovim_base::typed_refs::BufferRef::from_raw(buffer) else {
            return ptr::null_mut();
        };
        if let Some(cur) =
            reovim_base::typed_refs::LiveWindow::from_raw(*super::host::current_win())
            && cur.buffer().map(|b| b.raw()) == Some(target_buf)
        {
            enter_window(cur.as_ptr(), false);
            return cur.as_ptr();
        }
        for wp in WindowIter::from_raw(*super::host::first_win()) {
            if wp.as_live().buffer().map(|b| b.raw()) == Some(target_buf) {
                enter_window(wp.as_ptr(), false);
                return wp.as_ptr();
            }
        }
        ptr::null_mut()
    }
}
export!(reovim_buf_jump_open_win,buf_jump_open_win,(buffer:*mut c_void)->*mut c_void);
unsafe fn buf_jump_open_tab(buffer: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let current = buf_jump_open_win(buffer);
        if !current.is_null() {
            return current;
        }
        let Some(target_buf) = reovim_base::typed_refs::BufferRef::from_raw(buffer) else {
            return ptr::null_mut();
        };
        let cur_tab = TabpageRef::from_raw(*super::host::current_tab());
        for tab in TabpageIter::from_raw(*super::host::first_tab()) {
            if Some(tab) == cur_tab {
                continue;
            }
            for wp in WindowIter::from_raw(
                first_win_of_tab(tab.as_live()).map_or(ptr::null_mut(), |w| w.as_ptr()),
            ) {
                if wp.as_live().buffer().map(|b| b.raw()) == Some(target_buf) {
                    goto_tabpage_win(tab.as_ptr(), wp.as_ptr());
                    return if *super::host::current_win() == wp.as_ptr() {
                        wp.as_ptr()
                    } else {
                        ptr::null_mut()
                    };
                }
            }
        }
        ptr::null_mut()
    }
}
export!(reovim_buf_jump_open_tab,buf_jump_open_tab,(buffer:*mut c_void)->*mut c_void);
unsafe fn tabpage_check_windows(old: *mut c_void) {
    use reovim_base::typed_refs::{LiveTabpage, win};
    // SAFETY: Caller passes a live `tabpage_T*` on the editor main thread.
    unsafe {
        let mut window = LiveTabpage::from_raw(old)
            .and_then(|tp| tp.first_win())
            .map(LiveWindow::raw);
        while let Some(w_ref) = window {
            let mut live_w = w_ref.as_live_mut();
            let next = live_w.as_ref().next().map(LiveWindow::raw);
            let w_ptr = live_w.as_ptr();
            if live_w.as_ref().is_floating() {
                if live_w.read(win::EXTERNAL) {
                    win_remove(w_ptr, old);
                    win_append(lastwin_nofloating(ptr::null_mut()), w_ptr, ptr::null_mut());
                } else {
                    super::host::remove_grid(live_w.field_ptr(win::GRID).cast());
                }
            }
            live_w.write(win::POS_CHANGED, true);
            window = next;
        }
        let mut cur = super::host::firstwin_live_mut();
        while let Some(mut live_w) = cur {
            if live_w.as_ref().is_floating() && !live_w.read(win::EXTERNAL) {
                reconfig_float_list(&[live_w.raw()]);
            }
            live_w.write(win::POS_CHANGED, true);
            cur = live_w.into_next();
        }
    }
}
export!(reovim_tabpage_check_windows,tabpage_check_windows,(old:*mut c_void)->());
unsafe fn make_tabpages(maximum: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let count = maximum.min(*super::host::tab_max() as i32);
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut todo = count - 1;
        while todo > 0 {
            if win_new_tabpage(0, ptr::null(), true, ptr::null_mut()).is_null() {
                break;
            }
            todo -= 1;
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        count - todo
    }
}
export!(reovim_make_tabpages,make_tabpages,(maximum:i32)->i32);

/// Pure Safe Rust flag assembly for `enter_tabpage` -> `win_enter_ext`.
#[inline]
fn tabpage_enter_flags(enter: bool, leave: bool) -> i32 {
    super::ENTER_INVALID
        | if enter {
            crate::value::window::ENTER_AUTOCMD
        } else {
            0
        }
        | if leave {
            crate::value::window::LEAVE_AUTOCMD
        } else {
            0
        }
}

unsafe fn leaving_window(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(buffer) = LiveWindow::from_raw(window).and_then(|w| w.buffer()) else {
            return;
        };
        let buf_ptr = buffer.as_ptr();
        if !super::host::prompt(buf_ptr)
            || crate::value::window::eval_retired::reovim_window_aucmd(window)
        {
            return;
        }
        *field::<i32>(buf_ptr, crate::value::window::BUF_PROMPT_INSERT) =
            reovim_base::editor_globals::restart_edit();
        if reovim_base::editor_globals::restart_edit() != 0
            && reovim_base::editor_globals::mode_displayed()
        {
            reovim_base::editor_globals::set_clear_cmdline(true);
        }
        reovim_base::editor_globals::set_restart_edit(0);
        if *super::STATE & super::INSERT_MODE != 0
            && !reovim_base::editor_globals::stop_insert_mode()
        {
            reovim_base::editor_globals::set_stop_insert_mode(true);
            if load::<i32>(buf_ptr, crate::value::window::BUF_PROMPT_INSERT) == 0 {
                *field::<i32>(buf_ptr, crate::value::window::BUF_PROMPT_INSERT) = i32::from(b'A');
            }
        }
    }
}
export!(reovim_leaving_window,leaving_window,(window:*mut c_void)->());
unsafe fn entering_window(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(buffer) = LiveWindow::from_raw(window).and_then(|w| w.buffer()) else {
            return;
        };
        let buf_ptr = buffer.as_ptr();
        if !super::host::prompt(buf_ptr)
            || crate::value::window::eval_retired::reovim_window_aucmd(window)
        {
            return;
        }
        let insert = load::<i32>(buf_ptr, crate::value::window::BUF_PROMPT_INSERT);
        if insert != 0 {
            reovim_base::editor_globals::set_stop_insert_mode(false);
        }
        if *super::STATE & super::INSERT_MODE == 0 {
            reovim_base::editor_globals::set_restart_edit(insert);
        }
    }
}
export!(reovim_entering_window,entering_window,(window:*mut c_void)->());
unsafe fn leave_tabpage(new_buffer: *mut c_void, trigger: bool) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let tab = *super::host::current_tab();
        leaving_window(*super::host::current_win());
        crate::value::window::eval_retired::reset_VIsual_and_resel();
        if trigger {
            if new_buffer != *super::host::current_buf() {
                super::host::autocmd(super::EVENT_BUFLEAVE);
                if *super::host::current_tab() != tab {
                    return 0;
                }
            }
            super::host::autocmd(super::EVENT_WINLEAVE);
            if *super::host::current_tab() != tab {
                return 0;
            }
            super::host::autocmd(super::EVENT_TABLEAVE);
            if *super::host::current_tab() != tab {
                return 0;
            }
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_reset_dragwin();
        if let Some(mut live_tab) = LiveTabpageMut::from_raw(tab) {
            live_tab.set_current_win(WindowRef::from_raw(*super::host::current_win()));
            live_tab.set_prev_win(WindowRef::from_raw(*super::host::prev_win()));
            live_tab.set_first_win(WindowRef::from_raw(*super::host::first_win()));
            live_tab.set_last_win(WindowRef::from_raw(*super::host::last_win()));
        }
        *field::<i32>(tab, super::TAB_OLD_ROWS) = rows_available() as i32;
        if load::<i32>(tab, super::TAB_OLD_COLUMNS) != -1 {
            *field::<i32>(tab, super::TAB_OLD_COLUMNS) = *super::host::columns();
        }
        *super::host::first_win() = ptr::null_mut();
        *super::host::last_win() = ptr::null_mut();
        1
    }
}
export!(reovim_leave_tabpage,leave_tabpage,(new_buffer:*mut c_void,trigger:bool)->i32);
unsafe fn enter_tabpage(tab: *mut c_void, old_buffer: *mut c_void, enter: bool, leave: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let old_offset = load::<i32>(
            load(tab, crate::value::window::TAB_FIRST),
            crate::value::window::WIN_ROW,
        );
        let previous = reovim_base::typed_refs::LiveTabpage::from_raw(tab)
            .and_then(|tp| tp.prev_win())
            .map_or(ptr::null_mut(), LiveWindow::as_ptr);
        let old_tab = *super::host::current_tab();
        use_tabpage(tab);
        if old_tab != *super::host::current_tab() {
            tabpage_check_windows(old_tab);
            let current = *super::host::current_tab();
            let stored = load::<i64>(current, super::TAB_CH_USED);
            if *super::host::command_height() != stored {
                *field::<i64>(current, super::TAB_CH_USED) = *super::host::command_height();
                let resize = retired::reovim_window_command_frame();
                *resize = false;
                super::host::set_ch(stored);
                *resize = true;
            }
        }
        let flags = tabpage_enter_flags(enter, leave);
        let tab_curwin = reovim_base::typed_refs::LiveTabpage::from_raw(tab)
            .and_then(|tp| tp.current_win())
            .map_or(ptr::null_mut(), LiveWindow::as_ptr);
        win_enter_ext(tab_curwin, flags);
        *super::host::prev_win() = previous;
        last_status(false);
        crate::value::window::frame::reovim_win_float_update_statusline();
        win_comp_pos();
        reovim_base::editor_globals::set_diff_need_scrollbind(true);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_reset_dragwin();
        let cur_tab_live =
            reovim_base::typed_refs::LiveTabpage::from_raw(*super::host::current_tab());
        let first_win_row =
            LiveWindow::from_raw(*super::host::first_win()).map_or(0, LiveWindow::row);
        if cur_tab_live.is_some_and(|tp| i64::from(tp.old_rows()) != rows_available())
            || old_offset != first_win_row
        {
            win_new_screen_rows();
        }
        if cur_tab_live.is_some_and(|tp| tp.old_columns() != *super::host::columns()) {
            if *super::STARTING == 0 {
                win_new_screen_cols();
                *field::<i32>(*super::host::current_tab(), super::TAB_OLD_COLUMNS) =
                    *super::host::columns();
            } else {
                *field::<i32>(*super::host::current_tab(), super::TAB_OLD_COLUMNS) = -1;
            }
        }
        *super::host::lastused_tab() = old_tab;
        if enter {
            super::host::autocmd(super::EVENT_TABENTER);
            if old_buffer != *super::host::current_buf() {
                super::host::autocmd(super::EVENT_BUFENTER);
            }
        }
        crate::value::window::eval_retired::reovim_window_redraw_level(
            ptr::null_mut(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_enter_tabpage,enter_tabpage,(tab:*mut c_void,old_buffer:*mut c_void,enter:bool,leave:bool)->());

/// Pure Safe Rust predecessor lookup in the intrusive tabpage singly-linked list.
fn find_prev_tabpage<'a>(
    first: reovim_base::typed_refs::LiveTabpage<'a>,
    target: TabpageRef,
) -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
    let mut candidate = first;
    while let Some(next) = candidate.next() {
        if next.raw() == target {
            return Some(candidate);
        }
        candidate = next;
    }
    None
}

unsafe fn win_init_empty(window: *mut c_void) {
    use reovim_base::typed_refs::win;
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        crate::value::window::eval_retired::reovim_window_redraw_level(
            window,
            crate::value::window::UPDATE_INVALID,
        );
        if let Some(mut live_win) = LiveWindowMut::from_raw(window) {
            live_win.write(win::LINES_VALID, 0);
            live_win.write(win::CURSWANT, 0);
            live_win.write(win::TOPLINE, 1);
            live_win.write(win::TOPFILL, 0);
            live_win.write(win::BOTLINE, 2);
            live_win.write(win::VALID, 0);
            if let Some(buf) = live_win.as_ref().buffer() {
                live_win.write(
                    win::SYNTAX,
                    field::<u8>(buf.as_ptr(), super::BUF_SYNTAX).cast(),
                );
            }
        }
        *field::<crate::value::mbyte::Position>(window, super::host::win_cursor()) =
            crate::value::mbyte::Position {
                line: 1,
                col: 0,
                extra: 0,
            };
        let mark = field::<crate::value::mbyte::Position>(window, super::WIN_PCMARK);
        (*mark).line = 1;
        (*mark).col = 0;
        let previous = field::<crate::value::mbyte::Position>(window, super::WIN_PREV_PCMARK);
        (*previous).line = 0;
        (*previous).col = 0;
    }
}
export!(reovim_win_init_empty,win_init_empty,(window:*mut c_void)->());
unsafe fn win_init_some(new: *mut c_void, old: *mut c_void) {
    use reovim_base::typed_refs::win;
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if let (Some(live_old), Some(mut live_new)) =
            (LiveWindow::from_raw(old), LiveWindowMut::from_raw(new))
        {
            let arguments = live_old.read(win::ALIST);
            live_new.write(win::ALIST, arguments);
            *field::<i32>(arguments, super::ALIST_REFS) += 1;
            live_new.write(win::ARG_INDEX, live_old.read(win::ARG_INDEX));
        }
        super::host::copy_win_options(old, new);
    }
}
export!(reovim_win_init_some,win_init_some,(new:*mut c_void,old:*mut c_void)->());
unsafe fn free_tabpage(tab: *mut c_void) {
    use reovim_base::typed_refs::{LiveTabpage, tab as tab_fields};
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        retired::reovim_window_delete_tab_handle(tab);
        eval_retired::reovim_window_diff_clear(tab);
        for index in 0..super::SNAPSHOT_COUNT {
            clear_snapshot(tab, index);
        }
        if let Some(live_tab) = LiveTabpage::from_raw(tab) {
            let variables = live_tab.read(tab_fields::VARS).cast::<Dict>();
            super::host::vars_clear(ptr::addr_of_mut!((*variables).table));
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*variables).table));
            super::host::unref_var_dict(variables);
            if tab == *super::host::lastused_tab() {
                *super::host::lastused_tab() = ptr::null_mut();
            }
            crate::allocation::xfree(live_tab.read(tab_fields::LOCALDIR).cast());
            crate::allocation::xfree(live_tab.read(tab_fields::PREVDIR).cast());
        }
        crate::allocation::xfree(tab);
    }
}
export!(reovim_free_tabpage,free_tabpage,(tab:*mut c_void)->());
unsafe fn close_tabpage(tab: *mut c_void) {
    use reovim_base::typed_refs::{LiveTabpage, tab as tab_fields};
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(live_tab) = LiveTabpage::from_raw(tab) else {
            return;
        };
        let tab_next_ptr = live_tab.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
        let previous = if tab == *super::host::first_tab() {
            *super::host::first_tab() = tab_next_ptr;
            *super::host::first_tab()
        } else {
            let candidate = LiveTabpage::from_raw(*super::host::first_tab())
                .and_then(|first| find_prev_tabpage(first, live_tab.raw()));
            debug_assert!(candidate.is_some());
            if let Some(prev_tp) = candidate {
                prev_tp
                    .raw()
                    .as_live_mut()
                    .write(tab_fields::NEXT, tab_next_ptr);
                prev_tp.as_ptr()
            } else {
                ptr::null_mut()
            }
        };
        goto_tabpage_tp(previous, false, false);
        free_tabpage(tab);
    }
}
export!(reovim_close_tabpage,close_tabpage,(tab:*mut c_void)->());
unsafe fn win_free_mem(window: *mut c_void, direction: *mut i32, tab: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let owner = if tab.is_null() {
            *super::host::current_tab()
        } else {
            tab
        };
        let alternate;
        let is_floating = LiveWindow::from_raw(window).is_some_and(LiveWindow::is_floating);
        if !is_floating {
            let frame = LiveWindow::from_raw(window)
                .and_then(LiveWindow::frame)
                .map_or(ptr::null_mut(), LiveFrame::as_ptr);
            alternate = winframe_remove(window, direction, tab, ptr::null_mut());
            crate::allocation::xfree(frame);
        } else {
            *direction = i32::from(b'h');
            alternate = crate::value::window::frame::reovim_win_float_find_altwin(window, tab);
        }
        win_free(window, tab);
        if let Some(mut live_owner) = LiveTabpageMut::from_raw(owner)
            && live_owner.as_ref().current_win().map(LiveWindow::as_ptr) == Some(window)
        {
            live_owner.set_current_win(WindowRef::from_raw(alternate));
        }
        if window == *super::host::cmdline_win() {
            *super::host::cmdline_win() = ptr::null_mut();
        }
        alternate
    }
}
export!(reovim_win_free_mem,win_free_mem,(window:*mut c_void,direction:*mut i32,tab:*mut c_void)->*mut c_void);
unsafe fn free_wininfo(info: *mut c_void, buffer: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if load::<bool>(info, super::INFO_OPTSET) {
            super::host::clear_options(field::<u8>(info, super::INFO_OPTIONS).cast());
            super::host::delete_folds(buffer, field::<u8>(info, super::INFO_FOLDS).cast());
        }
        crate::allocation::xfree(info);
    }
}
export!(reovim_free_wininfo,free_wininfo,(info:*mut c_void,buffer:*mut c_void)->());
unsafe fn win_free_grid(window: *mut c_void, reinit: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let handle = load::<i32>(window, super::GRID_HANDLE);
        if handle != 0 && super::host::multigrid() {
            super::host::destroy_grid(handle);
        }
        let grid = field::<u8>(window, crate::value::window::WIN_GRID);
        super::host::free_grid(grid.cast());
        if reinit {
            ptr::write_bytes(grid, 0, super::GRID_SIZE);
        }
    }
}
export!(reovim_win_free_grid,win_free_grid,(window:*mut c_void,reinit:bool)->());

/// Pure Safe Rust parser, sorter, and deduplicator for `'colorcolumn'`.
/// Writes sorted unique 0-based column indices into `out[..used]` followed by `-1` at `out[used]`.
/// Returns `Ok(used)` on valid input or `Err(())` on syntax error.
fn parse_colorcolumns(input: &[u8], textwidth: i64, out: &mut [i32; 256]) -> Result<usize, ()> {
    let mut pos = 0usize;
    let mut count = 0usize;
    while pos < input.len() && count < 255 {
        let mut skip = false;
        let column = if matches!(input[pos], b'-' | b'+') {
            let sign = if input[pos] == b'-' { -1i32 } else { 1i32 };
            pos += 1;
            if pos >= input.len() || !input[pos].is_ascii_digit() {
                return Err(());
            }
            let mut val = 0i32;
            while pos < input.len() && input[pos].is_ascii_digit() {
                val = val
                    .wrapping_mul(10)
                    .wrapping_add(i32::from(input[pos] - b'0'));
                pos += 1;
            }
            let mut col = sign.wrapping_mul(val);
            if textwidth == 0 {
                skip = true;
            } else {
                col = col.wrapping_add(textwidth as i32);
                if col < 0 {
                    skip = true;
                }
            }
            col
        } else if input[pos].is_ascii_digit() {
            let mut val = 0i32;
            while pos < input.len() && input[pos].is_ascii_digit() {
                val = val
                    .wrapping_mul(10)
                    .wrapping_add(i32::from(input[pos] - b'0'));
                pos += 1;
            }
            val
        } else {
            return Err(());
        };
        if !skip {
            out[count] = column - 1;
            count += 1;
        }
        if pos >= input.len() {
            break;
        }
        if input[pos] != b',' {
            return Err(());
        }
        pos += 1;
        if pos >= input.len() {
            return Err(());
        }
    }
    if count == 0 {
        return Ok(0);
    }
    out[..count].sort_unstable();
    let mut used = 0usize;
    for i in 0..count {
        let col = out[i];
        if used == 0 || out[used - 1] != col {
            out[used] = col;
            used += 1;
        }
    }
    out[used] = -1;
    Ok(used)
}

unsafe fn check_colorcolumn(setting: *const u8, window: *mut c_void) -> *const u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !window.is_null()
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null()
        {
            return ptr::null();
        }
        let text = if !setting.is_null() {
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
        let input = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let mut columns = [0i32; 256];
        let Ok(used) = parse_colorcolumns(input, textwidth, &mut columns) else {
            return super::INVALID_ARGUMENT;
        };
        if window.is_null() {
            return ptr::null();
        }
        let destination = field::<*mut i32>(window, super::WIN_COLORCOLUMNS);
        crate::allocation::xfree((*destination).cast());
        if used == 0 {
            *destination = ptr::null_mut();
        } else {
            let output =
                crate::allocation::xmalloc((used + 1) * core::mem::size_of::<i32>()).cast::<i32>();
            *destination = output;
            ptr::copy_nonoverlapping(columns.as_ptr(), output, used + 1);
        }
        ptr::null()
    }
}
export!(reovim_check_colorcolumn,check_colorcolumn,(setting:*const u8,window:*mut c_void)->*const u8);

unsafe fn win_new_screensize() {
    // The editor owns one screen state, matching the original function statics.
    static OLD_ROWS: SyncCell<i32> = SyncCell::new(0);
    static OLD_COLUMNS: SyncCell<i32> = SyncCell::new(0);
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *OLD_ROWS.get() != *super::host::rows() {
            if *super::host::window_option() == i64::from(*OLD_ROWS.get() - 1)
                || (*OLD_ROWS.get() == 0 && !super::host::window_was_set())
            {
                *super::host::window_option() = i64::from(*super::host::rows() - 1);
            }
            *OLD_ROWS.get() = *super::host::rows();
            win_new_screen_rows();
        }
        if *OLD_COLUMNS.get() != *super::host::columns() {
            *OLD_COLUMNS.get() = *super::host::columns();
            win_new_screen_cols();
        }
    }
}
export!(reovim_win_new_screensize,win_new_screensize,()->());
fn may_make_initial_scroll_size_snapshot() {
    if super::host::take_initial_snapshot() {
        snapshot_windows_scroll_size();
    }
}
pub fn reovim_may_make_initial_scroll_size_snapshot() {
    may_make_initial_scroll_size_snapshot();
}
unsafe fn win_ui_flush(validate: bool) {
    use reovim_base::typed_refs::{LiveTabpage, win};
    let cur_tab = super::host::curtab_live().map(LiveTabpage::raw);
    let mut tab = super::host::firsttab_live();
    // SAFETY: Main-thread UI flush over the live tabpage and window lists.
    unsafe {
        while let Some(live_tab) = tab {
            let is_cur_tab = Some(live_tab.raw()) == cur_tab;
            let mut win_cur = first_win_of_tab(live_tab).map(|w| w.raw().as_live_mut());
            while let Some(mut live_w) = win_cur {
                if (live_w.read(win::POS_CHANGED) || live_w.read(win::GRID_PENDING))
                    && !live_w.read(win::GRID_CHARS).is_null()
                {
                    if is_cur_tab {
                        ui_ext_win_position(live_w.as_ptr(), validate);
                    } else {
                        eval_retired::reovim_window_hide_grid(live_w.read(win::GRID_HANDLE));
                        live_w.write(win::POS_CHANGED, false);
                    }
                    live_w.write(win::GRID_PENDING, false);
                }
                if is_cur_tab {
                    ui_ext_win_viewport(live_w.as_ptr());
                }
                win_cur = live_w.into_next();
            }
            tab = live_tab.next();
        }
        super::host::popup_flush();
        super::host::message_flush();
    }
}
export!(reovim_win_ui_flush,win_ui_flush,(validate:bool)->());

fn swap_window_field(
    first: &mut LiveWindowMut<'_>,
    second: &mut LiveWindowMut<'_>,
    offset: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::WindowTag, i32>,
) {
    let a = first.read(offset);
    let b = second.read(offset);
    first.write(offset, b);
    second.write(offset, a);
}
unsafe fn win_exchange(mut count: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let current = *super::host::current_win();
        if load::<bool>(current, crate::value::window::WIN_FLOATING) {
            super::host::move_error(0);
            return;
        }
        if one_window(current, ptr::null_mut()) || super::host::locked() {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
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
            win_remove(current, ptr::null_mut());
            frame_remove(current_frame);
            win_append(
                load(window, crate::value::window::WIN_PREV),
                current,
                ptr::null_mut(),
            );
            frame_insert(frame, current_frame);
        }
        if window != previous {
            win_remove(window, ptr::null_mut());
            frame_remove(frame);
            win_append(previous, window, ptr::null_mut());
            if previous_frame.is_null() {
                frame_insert(
                    load(
                        load(frame, crate::value::window::FRAME_PARENT),
                        crate::value::window::FRAME_CHILD,
                    ),
                    frame,
                );
            } else {
                frame_append(previous_frame, frame);
            }
        }
        if let (Some(mut cur_live), Some(mut win_live)) = (
            LiveWindowMut::from_raw(current),
            LiveWindowMut::from_raw(window),
        ) {
            for offset in [
                reovim_base::typed_refs::win::STATUS_HEIGHT,
                reovim_base::typed_refs::win::VSEP,
                reovim_base::typed_refs::win::HSEP,
            ] {
                swap_window_field(&mut cur_live, &mut win_live, offset);
            }
        }
        if let Some(mut live_cur) = LiveWindowMut::from_raw(current) {
            frame_fix_height_live(&mut live_cur);
            frame_fix_width_live(&mut live_cur);
        }
        if let Some(mut live_win) = LiveWindowMut::from_raw(window) {
            frame_fix_height_live(&mut live_win);
            frame_fix_width_live(&mut live_win);
        }
        win_comp_pos();
        if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER)
            != *super::host::current_buf()
        {
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        } else if *super::host::visual_active() {
            *field::<crate::value::mbyte::Position>(window, super::host::win_cursor()) =
                load(*super::host::current_win(), super::host::win_cursor());
        }
        enter_window(window, true);
        crate::value::window::eval_retired::reovim_window_redraw_level(
            *super::host::current_win(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(reovim_win_exchange,win_exchange,(count:i32)->());
unsafe fn win_rotate(upwards: bool, mut count: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let current = *super::host::current_win();
        if load::<bool>(current, crate::value::window::WIN_FLOATING) {
            super::host::move_error(0);
            return;
        }
        if count <= 0 || one_window(current, ptr::null_mut()) {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        let parent = load::<*mut c_void>(
            load(current, crate::value::window::WIN_FRAME),
            crate::value::window::FRAME_PARENT,
        );
        let mut frame = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
        while !frame.is_null() {
            if load::<*mut c_void>(frame, crate::value::window::FRAME_WIN).is_null() {
                super::host::move_error(1);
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
                win_remove(moved, ptr::null_mut());
                frame_remove(frame);
                while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
                last = load(frame, crate::value::window::FRAME_WIN);
                win_append(last, moved, ptr::null_mut());
                frame_append(frame, load(moved, crate::value::window::WIN_FRAME));
            } else {
                frame = load(current, crate::value::window::WIN_FRAME);
                while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
                moved = load(frame, crate::value::window::FRAME_WIN);
                last = load(moved, crate::value::window::WIN_PREV);
                win_remove(moved, ptr::null_mut());
                frame_remove(frame);
                let first = load::<*mut c_void>(parent, crate::value::window::FRAME_CHILD);
                win_append(
                    load(
                        load(first, crate::value::window::FRAME_WIN),
                        crate::value::window::WIN_PREV,
                    ),
                    moved,
                    ptr::null_mut(),
                );
                frame_insert(first, frame);
            }
            if let (Some(mut last_live), Some(mut moved_live)) = (
                LiveWindowMut::from_raw(last),
                LiveWindowMut::from_raw(moved),
            ) {
                swap_window_field(
                    &mut last_live,
                    &mut moved_live,
                    reovim_base::typed_refs::win::STATUS_HEIGHT,
                );
                swap_window_field(
                    &mut last_live,
                    &mut moved_live,
                    reovim_base::typed_refs::win::HSEP,
                );
            }
            if let Some(mut live_moved) = LiveWindowMut::from_raw(moved) {
                frame_fix_height_live(&mut live_moved);
            }
            if let Some(mut live_last) = LiveWindowMut::from_raw(last) {
                frame_fix_height_live(&mut live_last);
            }
            if let (Some(mut last_live), Some(mut moved_live)) = (
                LiveWindowMut::from_raw(last),
                LiveWindowMut::from_raw(moved),
            ) {
                swap_window_field(
                    &mut last_live,
                    &mut moved_live,
                    reovim_base::typed_refs::win::VSEP,
                );
            }
            if let Some(mut live_moved) = LiveWindowMut::from_raw(moved) {
                frame_fix_width_live(&mut live_moved);
            }
            if let Some(mut live_last) = LiveWindowMut::from_raw(last) {
                frame_fix_width_live(&mut live_last);
            }
            win_comp_pos();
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
unsafe fn win_move_after(moved: *mut c_void, after: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
                super::host::move_error(2);
                return;
            }
            if moved == *super::host::last_win() {
                let previous = load::<*mut c_void>(moved, crate::value::window::WIN_PREV);
                if let (Some(mut prev_live), Some(mut moved_live)) = (
                    LiveWindowMut::from_raw(previous),
                    LiveWindowMut::from_raw(moved),
                ) {
                    swap_window_field(
                        &mut prev_live,
                        &mut moved_live,
                        reovim_base::typed_refs::win::STATUS_HEIGHT,
                    );
                    swap_window_field(
                        &mut prev_live,
                        &mut moved_live,
                        reovim_base::typed_refs::win::HSEP,
                    );
                }
                if load::<i32>(previous, crate::value::window::WIN_VSEP) == 1 {
                    *field::<i32>(previous, crate::value::window::WIN_VSEP) = 0;
                    *field::<i32>(
                        load(previous, crate::value::window::WIN_FRAME),
                        crate::value::window::FRAME_WIDTH,
                    ) -= 1;
                    *field::<i32>(moved, crate::value::window::WIN_VSEP) = 1;
                    *field::<i32>(frame, crate::value::window::FRAME_WIDTH) += 1;
                }
            } else if after == *super::host::last_win() {
                if let (Some(mut moved_live), Some(mut after_live)) = (
                    LiveWindowMut::from_raw(moved),
                    LiveWindowMut::from_raw(after),
                ) {
                    swap_window_field(
                        &mut moved_live,
                        &mut after_live,
                        reovim_base::typed_refs::win::STATUS_HEIGHT,
                    );
                    swap_window_field(
                        &mut moved_live,
                        &mut after_live,
                        reovim_base::typed_refs::win::HSEP,
                    );
                }
                if load::<i32>(moved, crate::value::window::WIN_VSEP) == 1 {
                    *field::<i32>(after, crate::value::window::WIN_VSEP) = 1;
                    *field::<i32>(after_frame, crate::value::window::FRAME_WIDTH) += 1;
                    *field::<i32>(moved, crate::value::window::WIN_VSEP) = 0;
                    *field::<i32>(frame, crate::value::window::FRAME_WIDTH) -= 1;
                }
            }
            win_remove(moved, ptr::null_mut());
            frame_remove(frame);
            win_append(after, moved, ptr::null_mut());
            frame_append(after_frame, frame);
            win_comp_pos();
            crate::value::window::eval_retired::reovim_window_redraw_level(
                *super::host::current_win(),
                crate::value::window::UPDATE_INVALID,
            );
        }
        *field::<bool>(moved, super::WIN_POS_CHANGED) = true;
        *field::<bool>(after, super::WIN_POS_CHANGED) = true;
        enter_window(moved, false);
    }
}
export!(reovim_win_move_after,win_move_after,(moved:*mut c_void,after:*mut c_void)->());
unsafe fn win_splitmove(window: *mut c_void, size: i32, flags: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let height = load::<i32>(window, crate::value::window::WIN_HEIGHT);
        if one_window(window, ptr::null_mut()) {
            return 1;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(window)
            || crate::value::window::frame::reovim_check_split_disallowed(window) == 0
        {
            return 0;
        }
        let mut direction = 0;
        let mut alternate = ptr::null_mut();
        if load::<bool>(window, crate::value::window::WIN_FLOATING) {
            win_remove(window, ptr::null_mut());
        } else {
            winframe_remove(window, &mut direction, ptr::null_mut(), &mut alternate);
            win_remove(window, ptr::null_mut());
            last_status(false);
            win_comp_pos();
        }
        if win_split_ins(size, flags, window, direction, alternate).is_null() {
            if !load::<bool>(window, crate::value::window::WIN_FLOATING) {
                winframe_restore(window, direction, alternate);
            }
            win_append(
                load(window, crate::value::window::WIN_PREV),
                window,
                ptr::null_mut(),
            );
            return 0;
        }
        if size == 0
            && flags & crate::value::window::SPLIT_VERTICAL == 0
            && tabpage_win_valid(*super::host::current_tab(), window)
            && !load::<bool>(window, crate::value::window::WIN_FLOATING)
        {
            win_setheight_win(height, window);
            if *super::host::equal_always() != 0 {
                win_equal(
                    *super::host::current_win(),
                    *super::host::current_win() == window,
                    i32::from(b'v'),
                );
            }
        }
        1
    }
}
export!(reovim_win_splitmove,win_splitmove,(window:*mut c_void,size:i32,flags:i32)->i32);
unsafe fn win_split(size: i32, mut flags: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if crate::value::window::frame::reovim_check_split_disallowed(*super::host::current_win())
            == 0
        {
            return 0;
        }
        if super::host::may_open_tab() != 0 {
            return 1;
        }
        flags |= *super::host::split_modifiers();
        if flags & super::SPLIT_TOP != 0 && flags & super::SPLIT_BOTTOM != 0 {
            super::host::move_error(3);
            return 0;
        }
        for (flag, index) in [
            (super::SPLIT_HELP, super::SNAPSHOT_HELP),
            (super::SPLIT_QUICKFIX, super::SNAPSHOT_QUICKFIX),
        ] {
            if flags & flag != 0 {
                make_snapshot(index);
            } else {
                clear_snapshot(*super::host::current_tab(), index);
            }
        }
        i32::from(!win_split_ins(size, flags, ptr::null_mut(), 0, ptr::null_mut()).is_null())
    }
}
export!(reovim_win_split,win_split,(size:i32,flags:i32)->i32);
unsafe fn make_windows(mut count: i32, vertical: bool) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let window = *super::host::current_win();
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
            ) - (*super::WANTED_HEIGHT - *super::host::min_height())) as i32)
                / (*super::host::min_height() as i32 + 1 + global_winbar_height())
        };
        count = count.min(maximum.max(2));
        if count > 1 {
            last_status(true);
        }
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut todo = count - 1;
        while todo > 0 {
            let current = *super::host::current_win();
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
            if win_split(size, flags) == 0 {
                break;
            }
            todo -= 1;
        }
        crate::value::window::eval_retired::reovim_window_block(false);
        count - todo
    }
}
export!(reovim_make_windows,make_windows,(count:i32,vertical:bool)->i32);

unsafe fn copy_window_string(new: *mut c_void, old: *mut c_void, offset: usize) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let source = load::<*const u8>(old, offset);
        let copied = if source.is_null() {
            ptr::null_mut()
        } else {
            duplicate(source, CStr::from_ptr(source.cast()).count_bytes())
        };
        *field::<*mut u8>(new, offset) = copied;
    }
}
unsafe fn win_init(new: *mut c_void, old: *mut c_void, flags: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let buffer = load::<*mut c_void>(old, crate::value::window::WIN_BUFFER);
        *field::<*mut c_void>(new, crate::value::window::WIN_BUFFER) = buffer;
        *field::<*mut c_void>(new, super::WIN_SYNTAX) =
            field::<u8>(buffer, super::BUF_SYNTAX).cast();
        *field::<i32>(buffer, crate::value::window::BUF_WINDOWS) += 1;
        *field::<crate::value::mbyte::Position>(new, super::host::win_cursor()) =
            load(old, super::host::win_cursor());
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
        super::host::copy_jumps(old, new);
        if flags & super::SPLIT_NEWLOC != 0 {
            *field::<*mut c_void>(new, crate::value::window::WIN_LLIST) = ptr::null_mut();
            *field::<*mut c_void>(new, crate::value::window::WIN_LLIST_REF) = ptr::null_mut();
        } else {
            eval_retired::reovim_window_copy_loclist(old, new);
        }
        copy_window_string(new, old, crate::value::window::WIN_LOCALDIR);
        copy_window_string(new, old, super::WIN_PREVDIR);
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
                copy_window_string(target.cast(), source.cast(), offset);
            }
        }
        for offset in [
            super::WIN_TAGSTACK_INDEX,
            super::WIN_TAGSTACK_LEN,
            super::WIN_CHANGELIST_INDEX,
        ] {
            *field::<i32>(new, offset) = load(old, offset);
        }
        super::host::copy_folding(old, new);
        win_init_some(new, old);
        *field::<i32>(new, crate::value::window::WIN_BAR_HEIGHT) =
            load(old, crate::value::window::WIN_BAR_HEIGHT);
    }
}
export!(reovim_win_init,win_init,(new:*mut c_void,old:*mut c_void,flags:i32)->());

unsafe fn window_layout_locked_err(command: i32, error: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *retired::reovim_window_split_lock() > 0 || *retired::reovim_window_close_lock() > 0 {
            let kind =
                if *retired::reovim_window_close_lock() == 0 && command == super::COMMAND_TABNEW {
                    0
                } else {
                    1
                };
            super::host::layout_error(error, kind);
            true
        } else {
            false
        }
    }
}
export!(reovim_window_layout_locked_err,window_layout_locked_err,(command:i32,error:*mut c_void)->bool);
unsafe fn window_layout_locked(command: i32) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let locked = window_layout_locked_err(command, ptr::addr_of_mut!(error).cast());
        if error.kind != super::ERROR_NONE {
            super::host::show_api_error(ptr::addr_of_mut!(error).cast());
        }
        locked
    }
}
export!(reovim_window_layout_locked,window_layout_locked,(command:i32)->bool);
unsafe fn check_split_disallowed_err(window: *mut c_void, error: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *retired::reovim_window_split_lock() > 0 {
            super::host::layout_error(error, 2);
            false
        } else if load::<i32>(
            load(window, crate::value::window::WIN_BUFFER),
            super::BUFFER_SPLIT_LOCK,
        ) != 0
        {
            super::host::layout_error(error, 0);
            false
        } else {
            true
        }
    }
}
export!(reovim_check_split_disallowed_err,check_split_disallowed_err,(window:*mut c_void,error:*mut c_void)->bool);
unsafe fn check_split_disallowed(window: *mut c_void) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let allowed = check_split_disallowed_err(window, ptr::addr_of_mut!(error).cast());
        if error.kind != super::ERROR_NONE {
            super::host::show_api_error(ptr::addr_of_mut!(error).cast());
        }
        i32::from(allowed)
    }
}
export!(reovim_check_split_disallowed,check_split_disallowed,(window:*mut c_void)->i32);

fn equal_axis_count_live<const HEIGHT: bool>(frame: LiveFrame<'_>, minimum: i32) -> i32 {
    if HEIGHT {
        get_maximum_wincount_live(
            frame,
            minimum,
            super::host::min_height_val(),
            global_winbar_height() != 0,
            |node| frame2win_live(node).map_or(0, |w| w.bar_height()),
        )
    } else {
        minimum / (super::host::min_width_val() as i32 + 1)
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn equal_frame_axis<const HEIGHT: bool>(
    next_window: *mut c_void,
    current: bool,
    frame: *mut c_void,
    direction: i32,
    mut col: i32,
    mut row: i32,
    mut width: i32,
    mut height: i32,
) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
            *super::host::min_height()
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
            let minimum = LiveFrame::from_raw(frame).map_or(0, |f| {
                frame_minimum_live::<HEIGHT>(f, WindowRef::from_raw(no_window))
            });
            extra_separator = if HEIGHT {
                i32::from(
                    (row + height >= *super::host::cmdline_row()
                        && *super::host::last_status() == 0)
                        || global_stl_height() > 0,
                )
            } else {
                i32::from(col + width == *super::host::columns())
            };
            total_windows = LiveFrame::from_raw(frame).map_or(0, |f| {
                equal_axis_count_live::<HEIGHT>(f, minimum + extra_separator)
            });
            contains_next = LiveFrame::from_raw(frame)
                .zip(WindowRef::from_raw(next_window))
                .is_some_and(|(f, w)| frame_has_win_live(f, w));
            let needed = LiveFrame::from_raw(frame).map_or(0, |f| {
                frame_minimum_live::<HEIGHT>(f, WindowRef::from_raw(next_window))
            });
            room = size - needed;
            if room < 0 {
                next_size = wanted as i32 + room;
                room = 0;
            } else {
                next_size = -1;
                let mut child = load::<*mut c_void>(frame, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    if LiveFrame::from_raw(child).is_some_and(fixed_frame_live::<HEIGHT>) {
                        let minimum = LiveFrame::from_raw(child).map_or(0, |f| {
                            frame_minimum_live::<HEIGHT>(f, WindowRef::from_raw(no_window))
                        });
                        let mut retained = load::<i32>(child, size_offset);
                        if LiveFrame::from_raw(child)
                            .zip(WindowRef::from_raw(next_window))
                            .is_some_and(|(f, w)| frame_has_win_live(f, w))
                        {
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
                            total_windows -= LiveFrame::from_raw(child).map_or(0, |f| {
                                equal_axis_count_live::<HEIGHT>(f, minimum + separator)
                            });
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
            } else if LiveFrame::from_raw(child).is_some_and(fixed_frame_live::<HEIGHT>) {
                new_size = load(child, staged_offset);
                window_count = 0;
            } else {
                let minimum = LiveFrame::from_raw(child).map_or(0, |f| {
                    frame_minimum_live::<HEIGHT>(f, WindowRef::from_raw(no_window))
                });
                let separator = if following.is_null() {
                    extra_separator
                } else {
                    0
                };
                window_count = LiveFrame::from_raw(child).map_or(0, |f| {
                    equal_axis_count_live::<HEIGHT>(f, minimum + separator)
                });
                let needed = LiveFrame::from_raw(child).map_or(0, |f| {
                    frame_minimum_live::<HEIGHT>(f, WindowRef::from_raw(next_window))
                });
                let has_next = contains_next
                    && LiveFrame::from_raw(child)
                        .zip(WindowRef::from_raw(next_window))
                        .is_some_and(|(f, w)| frame_has_win_live(f, w));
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
                || LiveFrame::from_raw(child)
                    .zip(WindowRef::from_raw(next_window))
                    .is_some_and(|(f, w)| frame_has_win_live(f, w))
            {
                win_equal_rec(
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
/// Pure Safe Rust predicate checking whether a leaf frame's geometry differs from its target rect.
#[inline]
#[allow(clippy::too_many_arguments)]
fn leaf_frame_needs_resize(
    frame_height: i32,
    frame_width: i32,
    win_row: i32,
    win_col: i32,
    height: i32,
    width: i32,
    row: i32,
    col: i32,
) -> bool {
    frame_height != height || win_row != row || frame_width != width || win_col != col
}

#[allow(clippy::too_many_arguments)]
unsafe fn win_equal_rec(
    next: *mut c_void,
    current: bool,
    frame: *mut c_void,
    direction: i32,
    col: i32,
    row: i32,
    width: i32,
    height: i32,
) {
    use reovim_base::typed_refs::{LiveFrame, frame as fr, win};
    // SAFETY: Caller passes a live `frame_T*` tree on the editor main thread.
    unsafe {
        let Some(live_frame) = LiveFrame::from_raw(frame) else {
            return;
        };
        match live_frame.read(fr::LAYOUT) {
            0 => {
                let Some(mut w) = live_frame.win().map(|w| w.raw().as_live_mut()) else {
                    return;
                };
                if leaf_frame_needs_resize(
                    live_frame.read(fr::HEIGHT),
                    live_frame.read(fr::WIDTH),
                    w.read(win::ROW),
                    w.read(win::COL),
                    height,
                    width,
                    row,
                    col,
                ) {
                    w.write(win::ROW, row);
                    frame_new_height(frame, height, false, false, false);
                    w.write(win::COL, col);
                    frame_new_width(frame, width, false, false);
                    crate::value::window::eval_retired::reovim_window_redraw_level(
                        ptr::null_mut(),
                        crate::value::window::UPDATE_INVALID,
                    );
                }
            }
            1 => {
                equal_frame_axis::<false>(next, current, frame, direction, col, row, width, height)
            }
            _ => equal_frame_axis::<true>(next, current, frame, direction, col, row, width, height),
        }
    }
}
unsafe fn win_equal(next: *mut c_void, current: bool, mut direction: i32) {
    use reovim_base::typed_refs::frame as fr;
    // SAFETY: Main-thread window equalization over `topframe`.
    unsafe {
        if direction == 0 {
            direction = i32::from(**super::EQUAL_DIRECTION);
        }
        let target = if next.is_null() {
            *super::host::current_win()
        } else {
            next
        };
        let top = super::host::topframe_live();
        let top_ptr = top.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveFrame::as_ptr);
        let top_height = top.map_or(0, |f| f.read(fr::HEIGHT));
        win_equal_rec(
            target,
            current,
            top_ptr,
            direction,
            0,
            tabline_height(),
            *super::host::columns(),
            top_height,
        );
        if !crate::value::window::eval_retired::reovim_window_aucmd(next) {
            win_fix_scroll(true);
        }
    }
}
export!(reovim_win_equal,win_equal,(next:*mut c_void,current:bool,direction:i32)->());

unsafe fn can_close_floating_windows(tab: *mut c_void) -> bool {
    use reovim_base::typed_refs::{LiveTabpage, buf};
    // SAFETY: Caller passes null or a live `tabpage_T*` on the editor main thread.
    unsafe {
        let mut cur = match LiveTabpage::from_raw(tab) {
            Some(tp) => tp.last_win(),
            None => super::host::lastwin_live(),
        };
        while let Some(w) = cur {
            if !w.is_floating() {
                break;
            }
            if let Some(b) = w.buffer()
                && crate::value::window::eval_retired::reovim_window_buffer_changed(b.as_ptr())
                && b.read(buf::WINDOWS) <= 1
                && !super::host::buffer_hide(b.as_ptr())
            {
                return false;
            }
            cur = w.prev();
        }
        true
    }
}
export!(reovim_can_close_floating_windows,can_close_floating_windows,(tab:*mut c_void)->bool);
unsafe fn can_close_in_cmdwin(window: *mut c_void, error: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            if window == *super::host::command_win() {
                reovim_base::editor_globals::set_cmdwin_result(super::CTRL_C);
                return false;
            }
            if window == *super::host::cmdwin_old_win() {
                super::host::layout_error(error, 3);
                return false;
            }
        }
        true
    }
}
export!(reovim_can_close_in_cmdwin,can_close_in_cmdwin,(window:*mut c_void,error:*mut c_void)->bool);
unsafe fn win_close_buffer(window: *mut c_void, action: i32, abort_if_last: bool) -> bool {
    use reovim_base::typed_refs::{LiveWindowMut, buf, win};
    // SAFETY: Caller passes a live writable `win_T*` on the editor main thread.
    unsafe {
        let Some(mut w) = LiveWindowMut::from_raw(window) else {
            return false;
        };
        if w.as_ref().buffer().is_some() {
            super::host::reset_syntax(w.as_ptr());
        }
        if let Some(mut b) = w.as_ref().buffer().map(|b| b.raw().as_live_mut())
            && super::host::buffer_type(b.as_ptr(), false)
            && b.read(buf::WINDOWS) == 1
        {
            b.write(buf::LISTED, 0);
        }
        let mut result = false;
        if let Some(buf_ptr) = w
            .as_ref()
            .buffer()
            .map(reovim_base::typed_refs::LiveBuffer::as_ptr)
        {
            let mut reference = core::mem::MaybeUninit::<BufferRef>::uninit();
            eval_retired::reovim_window_set_buffer_ref(
                reference.as_mut_ptr().cast(),
                *super::host::current_buf(),
            );
            w.write(win::LOCKED, true);
            result = close_buffer(w.as_ptr(), buf_ptr, action, abort_if_last, true);
            if win_valid_any_tab(w.as_ptr()) {
                w.write(win::LOCKED, false);
            }
            if !bufref_valid(reference.as_mut_ptr().cast::<BufferRef>()) {
                *super::host::current_buf() = *super::host::first_buffer();
            }
        }
        result
    }
}
export!(reovim_win_close_buffer,win_close_buffer,(window:*mut c_void,action:i32,abort_if_last:bool)->bool);
unsafe fn win_unclose_buffer(window: *mut c_void, reference: *mut BufferRef, decremented: bool) {
    use reovim_base::typed_refs::{LiveWindowMut, buf, win};
    // SAFETY: Caller passes a live writable `win_T*` and valid `BufferRef*` on the editor main thread.
    unsafe {
        let Some(mut w) = LiveWindowMut::from_raw(window) else {
            return;
        };
        match w.as_ref().buffer() {
            None => {
                let first_buf = *super::host::first_buffer();
                w.write(win::BUFFER, first_buf);
                if let Some(mut fb) = reovim_base::typed_refs::LiveBufferMut::from_raw(first_buf) {
                    let count = fb.read(buf::WINDOWS);
                    fb.write(buf::WINDOWS, count + 1);
                }
                if Some(w.raw()) == super::host::curwin_live().map(LiveWindow::raw) {
                    *super::host::current_buf() = w.read(win::BUFFER);
                }
                win_init_empty(w.as_ptr());
            }
            Some(b)
                if decremented
                    && b.as_ptr() == (*reference).buffer
                    && bufref_valid(reference.cast::<BufferRef>()) =>
            {
                let mut bm = b.raw().as_live_mut();
                let count = bm.read(buf::WINDOWS);
                bm.write(buf::WINDOWS, count + 1);
            }
            Some(_) => {}
        }
    }
}
export!(reovim_win_unclose_buffer,win_unclose_buffer,(window:*mut c_void,reference:*mut BufferRef,decremented:bool)->());
fn trigger_winnewpre() {
    super::host::split_lock_inc(1);
    super::host::close_lock_inc(1);
    super::host::autocmd_null(super::EVENT_WINNEWPRE);
    super::host::split_lock_inc(-1);
    super::host::close_lock_inc(-1);
}
unsafe fn do_autocmd_winclosed(window: *mut c_void) {
    static RECURSIVE: SyncCell<bool> = SyncCell::new(false);
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *RECURSIVE.get()
            || !crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINCLOSED)
        {
            return;
        }
        *RECURSIVE.get() = true;
        let name = WindowDecimal::new(i64::from(load::<i32>(
            window,
            crate::value::window::WIN_HANDLE,
        )));
        super::host::autocmd_named(
            super::EVENT_WINCLOSED,
            name.as_ptr(),
            load(window, crate::value::window::WIN_BUFFER),
        );
        *RECURSIVE.get() = false;
    }
}
export!(reovim_do_autocmd_winclosed,do_autocmd_winclosed,(window:*mut c_void)->());
unsafe fn trigger_tabclosedpre(tab: *mut c_void) {
    static RECURSIVE: SyncCell<bool> = SyncCell::new(false);
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let previous = *super::host::current_tab();
        if !crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_TABCLOSEDPRE)
            || *RECURSIVE.get()
        {
            return;
        }
        if valid_tabpage(tab) {
            goto_tabpage_tp(tab, false, false);
        }
        *RECURSIVE.get() = true;
        *retired::reovim_window_split_lock() += 1;
        *retired::reovim_window_close_lock() += 1;
        super::host::autocmd_null(super::EVENT_TABCLOSEDPRE);
        *retired::reovim_window_split_lock() -= 1;
        *retired::reovim_window_close_lock() -= 1;
        *RECURSIVE.get() = false;
        let target = if valid_tabpage(previous) {
            previous
        } else {
            *super::host::first_tab()
        };
        goto_tabpage_tp(target, false, false);
    }
}
export!(reovim_trigger_tabclosedpre,trigger_tabclosedpre,(tab:*mut c_void)->());

unsafe fn swbuf_goto_win_with_buf(buffer: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if buffer.is_null() {
            return ptr::null_mut();
        }
        let mut window = ptr::null_mut();
        if *super::host::switchbuf_flags() & crate::value::window::SWITCHBUF_USEOPEN != 0 {
            window = buf_jump_open_win(buffer);
        }
        if window.is_null()
            && *super::host::switchbuf_flags() & crate::value::window::SWITCHBUF_USETAB != 0
        {
            window = buf_jump_open_tab(buffer);
        }
        window
    }
}
export!(reovim_swbuf_goto_win_with_buf,swbuf_goto_win_with_buf,(buffer:*mut c_void)->*mut c_void);
unsafe fn may_open_tabpage() -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let number = if *super::host::tab_modifier() == 0 {
            reovim_base::editor_globals::postponed_split_tab()
        } else {
            *super::host::tab_modifier()
        };
        if number == 0 {
            return 0;
        }
        *super::host::tab_modifier() = 0;
        reovim_base::editor_globals::set_postponed_split_tab(0);
        let status =
            i32::from(!win_new_tabpage(number, ptr::null(), true, ptr::null_mut()).is_null());
        if status != 0 {
            super::host::autocmd(super::EVENT_TABNEWENTERED);
        }
        status
    }
}
export!(reovim_may_open_tabpage,may_open_tabpage,()->i32);
unsafe fn close_windows(buffer: *mut c_void, keep_current: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *super::host::redrawing_disabled() += 1;
        'closing: {
            let mut window = *super::host::last_win();
            while !window.is_null()
                && (crate::value::window::eval_retired::reovim_window_aucmd(
                    *super::host::last_win(),
                ) || !one_window(window, ptr::null_mut()))
            {
                let window_buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
                if window_buffer == buffer
                    && (!keep_current || window != *super::host::current_win())
                    && !load::<bool>(window, crate::value::window::WIN_LOCKED)
                    && load::<i32>(window_buffer, crate::value::window::BUFFER_LOCKED) <= 0
                {
                    if window_layout_locked(crate::value::window::COMMAND_SIZE) {
                        break 'closing;
                    }
                    if win_close(window, false, false) == 0 {
                        break;
                    }
                    window = *super::host::last_win();
                } else {
                    window = load(window, crate::value::window::WIN_PREV);
                }
            }
            let mut tab = *super::host::first_tab();
            while !tab.is_null() {
                let mut next = load::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
                if tab != *super::host::current_tab() {
                    window = load(tab, super::TAB_LAST);
                    while !window.is_null() {
                        let window_buffer =
                            load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
                        if window_buffer == buffer
                            && !load::<bool>(window, crate::value::window::WIN_LOCKED)
                            && load::<i32>(window_buffer, crate::value::window::BUFFER_LOCKED) <= 0
                        {
                            if window_layout_locked(crate::value::window::COMMAND_SIZE) {
                                break 'closing;
                            }
                            if !win_close_othertab(window, 0, tab, false) {
                                break 'closing;
                            }
                            next = *super::host::first_tab();
                            break;
                        }
                        window = load(window, crate::value::window::WIN_PREV);
                    }
                }
                tab = next;
            }
        }
        *super::host::redrawing_disabled() -= 1;
    }
}
export!(reovim_close_windows,close_windows,(buffer:*mut c_void,keep_current:bool)->());
unsafe fn close_last_window_tabpage(
    window: *mut c_void,
    mut free_buffer: bool,
    previous: *mut c_void,
) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *super::host::first_win() != *super::host::last_win() {
            return false;
        }
        let old_buffer = *super::host::current_buf();
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !buffer.is_null()
            && !load::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL).is_null()
        {
            free_buffer = false;
        }
        goto_tabpage_tp(alt_tabpage(), false, !buffer.is_null());
        if *super::host::current_tab() != previous
            && valid_tabpage(previous)
            && load::<*mut c_void>(previous, crate::value::window::TAB_FIRST) == window
        {
            win_close_othertab(window, i32::from(free_buffer), previous, false);
        }
        entering_window(*super::host::current_win());
        super::host::autocmd(super::EVENT_WINENTER);
        super::host::autocmd(super::EVENT_TABENTER);
        if old_buffer != *super::host::current_buf() {
            super::host::autocmd(super::EVENT_BUFENTER);
        }
        true
    }
}
export!(reovim_close_last_window_tabpage,close_last_window_tabpage,(window:*mut c_void,free_buffer:bool,previous:*mut c_void)->bool);

unsafe fn win_fix_current_dir() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let local = load::<*mut u8>(
            *super::host::current_win(),
            crate::value::window::WIN_LOCALDIR,
        );
        let new_dir = if local.is_null() {
            load(
                *super::host::current_tab(),
                crate::value::window::TAB_LOCALDIR,
            )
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
        if super::host::dirname(cwd, crate::value::window::PATH_SIZE) != 1 {
            *cwd = 0;
        }
        if !new_dir.is_null() {
            if (*super::GLOBAL_DIR).is_null() && *cwd != 0 {
                *super::GLOBAL_DIR = duplicate(cwd, CStr::from_ptr(cwd.cast()).count_bytes());
            }
            let differs = eval_retired::reovim_window_path_compare(new_dir, cwd) != 0;
            if *super::host::acd() == 0 && differs {
                let scope = i32::from(
                    load::<*mut u8>(
                        *super::host::current_win(),
                        crate::value::window::WIN_LOCALDIR,
                    )
                    .is_null(),
                );
                eval_retired::reovim_window_dirchanged(new_dir, scope, true);
            }
            if super::host::chdir(new_dir) == 0 && *super::host::acd() == 0 && differs {
                let scope = i32::from(
                    load::<*mut u8>(
                        *super::host::current_win(),
                        crate::value::window::WIN_LOCALDIR,
                    )
                    .is_null(),
                );
                eval_retired::reovim_window_dirchanged(new_dir, scope, false);
            }
            *super::LAST_CHDIR_REASON = ptr::null_mut();
            eval_retired::reovim_window_shorten_names();
        } else if !(*super::GLOBAL_DIR).is_null() {
            let differs = eval_retired::reovim_window_path_compare(*super::GLOBAL_DIR, cwd) != 0;
            if *super::host::acd() == 0 && differs {
                eval_retired::reovim_window_dirchanged(*super::GLOBAL_DIR, 2, true);
            }
            if super::host::chdir(*super::GLOBAL_DIR) == 0 && *super::host::acd() == 0 && differs {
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
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
unsafe fn win_free_all() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        reovim_base::editor_globals::set_cmdwin_type(0);
        *super::host::cmdwin_buffer() = ptr::null_mut();
        *super::host::command_win() = ptr::null_mut();
        *super::host::cmdwin_old_win() = ptr::null_mut();
        while !load::<*mut c_void>(*super::host::first_tab(), crate::value::window::TAB_NEXT)
            .is_null()
        {
            super::host::close_current_tab();
        }
        while !(*super::host::last_win()).is_null()
            && load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING)
        {
            let window = *super::host::last_win();
            win_remove(window, ptr::null_mut());
            let mut direction = 0;
            win_free_mem(window, &mut direction, ptr::null_mut());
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
                win_free_mem(window, &mut direction, ptr::null_mut());
                *aucmd_window_slot(index) = ptr::null_mut();
            }
            index += 1;
        }
        eval_retired::reovim_window_destroy_aucmd_vec();
        while !(*super::host::first_win()).is_null() {
            let mut direction = 0;
            win_free_mem(*super::host::first_win(), &mut direction, ptr::null_mut());
        }
        *super::host::current_win() = ptr::null_mut();
    }
}
export!(reovim_win_free_all,win_free_all,()->());

unsafe fn merge_win_config(destination: *mut c_void, source: *mut c_void) {
    use crate::value::abi_types::Config;
    // SAFETY: Caller passes initialized `Config*` pointers (which may alias) on the main thread.
    unsafe {
        let dst = destination.cast::<Config>();
        let src = source.cast::<Config>();
        if (*dst).title_chunks.items != (*src).title_chunks.items {
            super::host::clear_virttext(ptr::addr_of_mut!((*dst).title_chunks).cast());
        }
        if (*dst).footer_chunks.items != (*src).footer_chunks.items {
            super::host::clear_virttext(ptr::addr_of_mut!((*dst).footer_chunks).cast());
        }
        ptr::copy(src, dst, 1);
    }
}
export!(reovim_merge_win_config,merge_win_config,(destination:*mut c_void,source:*mut c_void)->());
unsafe fn clear_float_config(config: *mut c_void, free_fields: bool) {
    use crate::value::abi_types::Config;
    // SAFETY: Caller passes an initialized mutable `Config*` on the main thread.
    unsafe {
        let cfg = &mut *config.cast::<Config>();
        let style = cfg.style;
        let command_offset = cfg.cmdline_offset;
        if free_fields {
            let mut default = core::mem::MaybeUninit::<Config>::uninit();
            crate::value::window::eval_retired::reovim_window_init_config(
                default.as_mut_ptr().cast(),
            );
            merge_win_config((cfg as *mut Config).cast(), default.as_mut_ptr().cast());
        } else {
            crate::value::window::eval_retired::reovim_window_init_config(
                (cfg as *mut Config).cast(),
            );
        }
        cfg.style = style;
        cfg.cmdline_offset = command_offset;
    }
}
export!(reovim_clear_float_config,clear_float_config,(config:*mut c_void,free_fields:bool)->());

unsafe fn alloc_tabpage() -> *mut c_void {
    static LAST_HANDLE: SyncCell<i32> = SyncCell::new(0);
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let tab = crate::allocation::xcalloc(1, super::TAB_SIZE);
        *LAST_HANDLE.get() = (*LAST_HANDLE.get()).wrapping_add(1);
        *field::<i32>(tab, crate::value::window::TAB_HANDLE) = *LAST_HANDLE.get();
        retired::reovim_window_register_tab(tab);
        let vars = reovim_tv_dict_alloc();
        *field::<*mut Dict>(tab, crate::value::window::TAB_VARS) = vars;
        super::host::init_vars(
            vars,
            field::<u8>(tab, crate::value::window::TAB_WINVAR).cast(),
        );
        *field::<i32>(tab, crate::value::window::TAB_DIFF_INVALID) = 1;
        *field::<i64>(tab, super::TAB_CH_USED) = *super::host::command_height();
        tab
    }
}
export!(reovim_alloc_tabpage,alloc_tabpage,()->*mut c_void);
unsafe fn win_alloc(after: *mut c_void, hidden: bool) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let window = crate::allocation::xcalloc(1, super::WIN_SIZE);
        let id = retired::reovim_window_last_win_id();
        *id = id.read().wrapping_add(1);
        *field::<i32>(window, crate::value::window::WIN_HANDLE) = *id;
        retired::reovim_window_register_window(window);
        *field::<bool>(window, super::GRID_MOUSE) = true;
        super::host::assign_grid(field::<u8>(window, crate::value::window::WIN_GRID).cast());
        let vars = reovim_tv_dict_alloc();
        *field::<*mut Dict>(window, crate::value::window::WIN_VARS) = vars;
        super::host::init_vars(
            vars,
            field::<u8>(window, crate::value::window::WIN_WINVAR).cast(),
        );
        crate::value::window::eval_retired::reovim_window_block(true);
        if !hidden {
            let mut tab = ptr::null_mut();
            if !after.is_null() {
                tab = win_find_tabpage(after);
                if tab == *super::host::current_tab() {
                    tab = ptr::null_mut();
                }
            }
            win_append(after, window, tab);
        }
        *field::<i32>(window, crate::value::window::WIN_COL) = 0;
        *field::<i32>(window, crate::value::window::WIN_WIDTH) = *super::host::columns();
        *field::<i32>(window, crate::value::window::WIN_TOPLINE) = 1;
        *field::<i32>(window, crate::value::window::WIN_TOPFILL) = 0;
        *field::<i32>(window, crate::value::window::WIN_BOTLINE) = 2;
        (*field::<crate::value::mbyte::Position>(window, super::host::win_cursor())).line = 1;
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
        super::host::init_folds(window);
        crate::value::window::eval_retired::reovim_window_block(false);
        *field::<i32>(window, super::WIN_NEXT_MATCH_ID) = 1000;
        window
    }
}
export!(reovim_win_alloc,win_alloc,(after:*mut c_void,hidden:bool)->*mut c_void);
unsafe fn new_frame(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let frame = crate::allocation::xcalloc(1, super::FRAME_SIZE);
        *field::<*mut c_void>(window, crate::value::window::WIN_FRAME) = frame;
        *field::<u8>(frame, crate::value::window::FRAME_LAYOUT) = 0;
        *field::<*mut c_void>(frame, crate::value::window::FRAME_WIN) = window;
    }
}
export!(reovim_new_frame,new_frame,(window:*mut c_void)->());
unsafe fn win_alloc_firstwin(old: *mut c_void) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *super::host::current_win() = win_alloc(ptr::null_mut(), false);
        if old.is_null() {
            *super::host::current_buf() = super::host::new_buffer();
            if (*super::host::current_buf()).is_null() {
                return 0;
            }
            *field::<*mut c_void>(
                *super::host::current_win(),
                crate::value::window::WIN_BUFFER,
            ) = *super::host::current_buf();
            *field::<*mut c_void>(*super::host::current_win(), super::WIN_SYNTAX) =
                field::<u8>(*super::host::current_buf(), super::BUF_SYNTAX).cast();
            *field::<i32>(
                *super::host::current_buf(),
                crate::value::window::BUF_WINDOWS,
            ) = 1;
            *field::<*mut c_void>(*super::host::current_win(), crate::value::window::WIN_ALIST) =
                super::GLOBAL_ALIST;
            crate::value::window::frame::reovim_win_init_empty(*super::host::current_win());
        } else {
            win_init(*super::host::current_win(), old, 0);
            *field::<i32>(
                *super::host::current_win(),
                crate::value::window::WIN_SCROLLBIND,
            ) = 0;
            *field::<i32>(
                *super::host::current_win(),
                crate::value::window::WIN_CURSORBIND,
            ) = 0;
        }
        new_frame(*super::host::current_win());
        *super::host::topframe() =
            load(*super::host::current_win(), crate::value::window::WIN_FRAME);
        *field::<i32>(*super::host::topframe(), crate::value::window::FRAME_WIDTH) =
            *super::host::columns();
        *field::<i32>(*super::host::topframe(), crate::value::window::FRAME_HEIGHT) =
            *super::host::rows() - *super::host::command_height() as i32 - global_stl_height();
        1
    }
}
export!(reovim_win_alloc_firstwin,win_alloc_firstwin,(old:*mut c_void)->i32);
unsafe fn win_alloc_first() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if win_alloc_firstwin(ptr::null_mut()) == 0 {
            std::process::abort();
        }
        *super::host::first_tab() = alloc_tabpage();
        *super::host::current_tab() = *super::host::first_tab();
        unuse_tabpage(*super::host::first_tab());
    }
}
export!(reovim_win_alloc_first,win_alloc_first,()->());

unsafe fn win_free(window: *mut c_void, tab: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        retired::reovim_window_unregister_window(window);
        super::host::clear_folds(window);
        eval_retired::reovim_window_unlink_alist(load(window, crate::value::window::WIN_ALIST));
        crate::value::window::eval_retired::reovim_window_block(true);
        eval_retired::reovim_window_destroy_namespace_set(window);
        for offset in [
            crate::value::window::WIN_ONEBUF_OPTIONS,
            super::WIN_ALLBUF_OPTIONS,
        ] {
            super::host::clear_options(field::<u8>(window, offset).cast());
        }
        for offset in [super::WIN_MULTISPACE, super::WIN_LEADMULTISPACE] {
            crate::allocation::xfree(load(window, offset));
        }
        let variables = load::<*mut Dict>(window, crate::value::window::WIN_VARS);
        super::host::vars_clear(ptr::addr_of_mut!((*variables).table));
        crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*variables).table));
        super::host::unref_var_dict(variables);
        if *super::host::prev_win() == window {
            *super::host::prev_win() = ptr::null_mut();
        }
        let mut page = *super::host::first_tab();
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
            super::host::clear_click(pointer.cast(), load(window, size));
            crate::allocation::xfree(pointer);
        }
        let mut buffer = *super::host::first_buffer();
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
                    super::host::clear_options(field::<u8>(matched, super::INFO_OPTIONS).cast());
                    super::host::delete_folds(
                        buffer,
                        field::<u8>(matched, super::INFO_FOLDS).cast(),
                    );
                    *field::<bool>(matched, super::INFO_OPTSET) = false;
                }
                if null_index < load::<usize>(buffer, crate::value::window::BUFFER_INFOS_SIZE) {
                    let removed = null_index.max(matched_index);
                    free_wininfo(*items.add(removed), buffer);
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
            super::host::clear_virttext(config.add(offset).cast());
        }
        super::host::clear_matches(window);
        super::host::free_jumps(window);
        eval_retired::reovim_window_free_quickfix(window);
        crate::allocation::xfree(load(window, super::WIN_COLORCOLUMNS));
        win_free_grid(window, false);
        if win_valid_any_tab(window) {
            win_remove(window, tab);
        }
        if reovim_base::editor_globals::autocmd_busy() != 0 {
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

unsafe fn win_enter_ext(wp: *mut c_void, flags: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let invalid = flags & super::ENTER_INVALID != 0;
        if wp == *super::host::current_win() && !invalid {
            return;
        }
        let mut other_buffer = false;
        if !invalid {
            leaving_window(*super::host::current_win());
        }
        if !invalid && flags & crate::value::window::LEAVE_AUTOCMD != 0 {
            if load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER)
                != *super::host::current_buf()
            {
                super::host::autocmd(super::EVENT_BUFLEAVE);
                other_buffer = true;
                if !tabpage_win_valid(*super::host::current_tab(), wp) {
                    return;
                }
            }
            super::host::autocmd(super::EVENT_WINLEAVE);
            if !tabpage_win_valid(*super::host::current_tab(), wp) || super::host::script_aborting()
            {
                return;
            }
        }
        if flags & crate::value::window::ENTER_UNDO != 0
            && load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER)
                != *super::host::current_buf()
        {
            super::host::sync_undo();
        }
        if **super::SPLIT_KEEP == b'c' && !invalid {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*super::host::current_win());
        }
        let buffer = load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER);
        if buffer != *super::host::current_buf() {
            super::host::copy_buffer_options(buffer);
        }
        if !invalid {
            *super::host::prev_win() = *super::host::current_win();
            *field::<bool>(
                *super::host::current_win(),
                crate::value::window::WIN_REDR_STATUS,
            ) = true;
        }
        *super::host::current_win() = wp;
        *super::host::current_buf() = buffer;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp);
        if !crate::value::window::eval_retired::reovim_window_virtual_active(wp) {
            (*field::<crate::value::mbyte::Position>(wp, super::host::win_cursor())).extra = 0;
        }
        if **super::SPLIT_KEEP == b'c' {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();
        } else {
            win_fix_cursor(super::host::real_state() & super::NORMAL_MODES != 0);
        }
        win_fix_current_dir();
        entering_window(*super::host::current_win());
        if flags & super::ENTER_NEW != 0 {
            super::host::autocmd(crate::value::window::EVENT_WINNEW);
        }
        if flags & crate::value::window::ENTER_AUTOCMD != 0 {
            super::host::autocmd(super::EVENT_WINENTER);
            if other_buffer {
                super::host::autocmd(super::EVENT_BUFENTER);
            }
        }
        maketitle();
        *field::<bool>(
            *super::host::current_win(),
            crate::value::window::WIN_REDR_STATUS,
        ) = true;
        reovim_base::editor_globals::set_redraw_tabline(true);
        if reovim_base::editor_globals::restart_edit() != 0 {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                *super::host::current_win(),
                super::UPDATE_VALID,
            );
        }
        let current = *super::host::current_win();
        if load::<i32>(current, super::WIN_NORMAL_ATTR)
            != load::<i32>(current, super::WIN_NORMALNC_ATTR)
        {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                current,
                crate::value::window::UPDATE_INVALID,
            );
        }
        let previous = *super::host::prev_win();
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
            win_setheight_win(*super::WANTED_HEIGHT as i32, current);
        } else if load::<i32>(current, crate::value::window::WIN_HEIGHT) == 0 {
            win_setheight_win(1, current);
        }
        if i64::from(load::<i32>(current, crate::value::window::WIN_WIDTH)) < *super::WANTED_WIDTH
            && load::<i32>(current, super::WIN_FIXWIDTH) == 0
            && !load::<bool>(current, crate::value::window::WIN_FLOATING)
        {
            win_setwidth_win(*super::WANTED_WIDTH as i32, current);
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_setmouse();
        super::host::autochdir();
    }
}
export!(reovim_win_enter_ext,win_enter_ext,(wp:*mut c_void,flags:i32)->());

unsafe fn win_new_tabpage(
    after: i32,
    filename: *const u8,
    enter: bool,
    first: *mut *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let old = *super::host::current_tab();
        if enter && reovim_base::editor_globals::cmdwin_type() != 0 {
            super::host::cmdwin_error();
            return ptr::null_mut();
        }
        if window_layout_locked(super::COMMAND_TABNEW) {
            return ptr::null_mut();
        }
        let tab = alloc_tabpage();
        if enter {
            if leave_tabpage(*super::host::current_buf(), true) == 0 {
                crate::allocation::xfree(tab.cast());
                return ptr::null_mut();
            }
        } else {
            unuse_tabpage(*super::host::current_tab());
            *field::<i32>(*super::host::current_tab(), super::TAB_OLD_ROWS) =
                rows_available() as i32;
            *super::host::first_win() = ptr::null_mut();
            *super::host::last_win() = ptr::null_mut();
        }
        copy_window_string(tab, old, crate::value::window::TAB_LOCALDIR);
        *super::host::current_tab() = tab;
        let result = win_alloc_firstwin(load(old, crate::value::window::TAB_CURRENT));
        debug_assert_eq!(result, 1);
        if !first.is_null() {
            *first = *super::host::current_win();
        }
        if after == 1 {
            *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT) = *super::host::first_tab();
            *super::host::first_tab() = tab;
        } else {
            let mut previous = old;
            if after > 0 {
                previous = *super::host::first_tab();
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
            *field::<*mut c_void>(tab, offset) = *super::host::current_win();
        }
        win_init_size();
        let row = tabline_height();
        *field::<i32>(*super::host::first_win(), crate::value::window::WIN_ROW) = row;
        *field::<i32>(*super::host::first_win(), super::WIN_PREV_ROW) = row;
        win_comp_scroll(*super::host::current_win());
        *field::<*mut c_void>(tab, crate::value::window::TAB_FRAME) = *super::host::topframe();
        last_status(false);
        let terminal = load::<*mut c_void>(
            *super::host::current_buf(),
            crate::value::window::BUF_TERMINAL,
        );
        if !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        if enter {
            crate::value::window::eval_retired::reovim_window_redraw_level(
                ptr::null_mut(),
                crate::value::window::UPDATE_INVALID,
            );
            tabpage_check_windows(old);
            *super::host::lastused_tab() = old;
            entering_window(*super::host::current_win());
            super::host::autocmd(crate::value::window::EVENT_WINNEW);
            super::host::autocmd(super::EVENT_WINENTER);
            super::host::autocmd_named(super::EVENT_TABNEW, filename, *super::host::current_buf());
            super::host::autocmd(super::EVENT_TABENTER);
        } else {
            unuse_tabpage(*super::host::current_tab());
            use_tabpage(old);
            reovim_base::editor_globals::set_redraw_tabline(true);
            if i64::from(load::<i32>(
                *super::host::current_tab(),
                super::TAB_OLD_ROWS,
            )) != rows_available()
            {
                win_new_screen_rows();
            }
            let mut switch = core::mem::MaybeUninit::<SwitchWin>::uninit();
            let result = switch_win_noblock(
                switch.as_mut_ptr(),
                load(tab, crate::value::window::TAB_CURRENT),
                tab,
                true,
            );
            debug_assert_eq!(result, 1);
            super::host::autocmd(crate::value::window::EVENT_WINNEW);
            super::host::autocmd_named(super::EVENT_TABNEW, filename, *super::host::current_buf());
            restore_win_noblock(switch.as_mut_ptr(), true);
        }
        tab
    }
}
export!(reovim_win_new_tabpage,win_new_tabpage,(after:i32,filename:*const u8,enter:bool,first:*mut *mut c_void)->*mut c_void);

unsafe fn close_others(message: i32, force: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let old = *super::host::current_win();
        if load::<bool>(old, crate::value::window::WIN_FLOATING) {
            if message != 0 && reovim_base::editor_globals::autocmd_busy() == 0 {
                super::host::close_others_message(0);
            }
            return;
        }
        if one_window(*super::host::first_win(), ptr::null_mut())
            && !load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING)
        {
            if message != 0 && reovim_base::editor_globals::autocmd_busy() == 0 {
                super::host::close_others_message(1);
            }
            return;
        }
        let mut window = *super::host::first_win();
        while tabpage_win_valid(*super::host::current_tab(), window) {
            let mut next = load::<*mut c_void>(window, crate::value::window::WIN_NEXT);
            if old != *super::host::current_win()
                && tabpage_win_valid(*super::host::current_tab(), old)
            {
                *super::host::current_win() = old;
                *super::host::current_buf() = load(old, crate::value::window::WIN_BUFFER);
            }
            if window == *super::host::current_win() {
                window = next;
                continue;
            }
            if !buf_valid(load(window, crate::value::window::WIN_BUFFER))
                && tabpage_win_valid(*super::host::current_tab(), window)
            {
                *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER) = ptr::null_mut();
                win_close(window, false, false);
                window = next;
                continue;
            }
            let abandon = super::host::can_abandon(
                load(window, crate::value::window::WIN_BUFFER),
                force != 0,
            );
            if !tabpage_win_valid(*super::host::current_tab(), window) {
                window = *super::host::first_win();
                continue;
            }
            if !abandon {
                if message != 0
                    && (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0)
                    && *super::WRITE_ENABLED != 0
                {
                    super::host::dialog_changed(load(window, crate::value::window::WIN_BUFFER));
                    if !tabpage_win_valid(*super::host::current_tab(), window) {
                        next = *super::host::first_win();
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
                window,
                !super::host::buffer_hide(buffer)
                    && !crate::value::window::eval_retired::reovim_window_buffer_changed(buffer),
                false,
            );
            window = next;
        }
        if message != 0 && *super::host::first_win() != *super::host::last_win() {
            super::host::close_others_message(2);
        }
    }
}
export!(reovim_close_others,close_others,(message:i32,force:i32)->());

/// Pure Safe Rust lookup of the initial frame to shrink/grow when `'cmdheight'` changes.
fn find_cmdheight_resize_frame_live(cols: i32) -> Option<reovim_base::typed_refs::FrameRef> {
    let mut cur_win = super::host::lastwin_live();
    let last_nonfloat = loop {
        let wp = cur_win?;
        if !wp.is_floating() {
            break wp;
        }
        cur_win = wp.prev();
    };
    let mut frame = last_nonfloat.frame()?;
    while frame.width() != cols {
        let Some(parent) = frame.parent() else {
            break;
        };
        frame = parent;
    }
    while let Some(prev) = frame.prev() {
        if frame.is_leaf() && frame.win().is_some_and(LiveWindow::fixheight) {
            frame = prev;
        } else {
            break;
        }
    }
    Some(frame.raw())
}

unsafe fn command_height() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut old = super::host::curtab_live()
            .map_or(0, |tp| tp.read(reovim_base::typed_refs::tab::CH_USED))
            as i32;
        let mut frame = find_cmdheight_resize_frame_live(super::host::columns_val())
            .map_or(ptr::null_mut(), reovim_base::typed_refs::FrameRef::as_ptr);
        while *super::host::command_height() > i64::from(old)
            && *retired::reovim_window_command_frame()
        {
            let Some(live_fr) = LiveFrame::from_raw(frame) else {
                super::host::error(5, "");
                *super::host::command_height().cast_mut() = i64::from(old);
                break;
            };
            let amount = ((*super::host::command_height() - i64::from(old)) as i32)
                .min(live_fr.height() - frame_minimum_live::<true>(live_fr, None));
            let prev = live_fr.prev().map_or(ptr::null_mut(), LiveFrame::as_ptr);
            frame_add_height(frame, -amount);
            old += amount;
            frame = prev;
        }
        if *super::host::command_height() < i64::from(old)
            && *retired::reovim_window_command_frame()
            && !frame.is_null()
        {
            frame_add_height(
                frame,
                (i64::from(old) - *super::host::command_height()) as i32,
            );
        }
        win_comp_pos();
        *super::CMDLINE_ROW_MUT = *super::host::rows() - *super::host::command_height() as i32;
        reovim_base::editor_globals::set_redraw_cmdline(true);
        if *super::host::msg_scrolled() == 0 && reovim_base::editor_globals::full_screen() {
            eval_retired::reovim_window_clear_command_area();
            *super::host::message_row() = *super::host::cmdline_row();
        }
        let ch = *super::host::command_height();
        if let Some(mut curtab) = super::host::curtab_live_mut() {
            curtab.write(reovim_base::typed_refs::tab::CH_USED, ch);
        }
        *retired::reovim_window_min_ch() = ch;
    }
}
export!(reovim_command_height,command_height,()->());

unsafe fn win_alloc_aucmd_win(index: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        // WinConfig is native ABI storage, initialized by its pinned constructor.
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        debug_assert!(crate::value::window::CONFIG_SIZE <= core::mem::size_of::<[usize; 128]>());
        let config = storage.as_mut_ptr().cast::<c_void>();
        crate::value::window::eval_retired::reovim_window_init_config(config);
        *field::<i32>(config, crate::value::window::CONFIG_WIDTH) = *super::host::columns();
        *field::<i32>(config, crate::value::window::CONFIG_HEIGHT) = 5;
        *field::<bool>(config, super::CONFIG_FOCUSABLE) = false;
        *field::<bool>(config, crate::value::window::CONFIG_MOUSE) = false;
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let window = new_aucmd_float(config, &mut error);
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

/// Input state for computing `win_viewport` scroll delta.
#[derive(Debug, Clone, Copy)]
struct ViewportDeltaInput {
    line_count: i32,
    top: i32,
    bottom: i32,
    skip: i64,
    fill: i32,
    last_top: i32,
    last_bottom: i32,
    last_fill: i32,
    last_skip: i64,
}

/// Optional `win_text_height` measurement span required to finish a viewport scroll delta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewportHeightSpan {
    sign: i64,
    start_line: i32,
    start_col: i64,
    end_line: i32,
    end_col: i64,
}

/// Pure Safe Rust plan for `ui_ext_win_viewport` scroll delta calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewportDeltaPlan {
    base_delta: i64,
    height_span: Option<ViewportHeightSpan>,
}

fn plan_viewport_delta(input: ViewportDeltaInput) -> ViewportDeltaPlan {
    let count = input.line_count;
    let top = input.top.min(count);
    let bottom = input.bottom.min(count);
    let mut delta = 0i64;
    let mut last_top = input.last_top;
    let last_bottom = input.last_bottom.min(count);
    let mut last_fill = input.last_fill;
    let mut last_skip = input.last_skip;

    if last_top > count {
        delta -= i64::from(last_top - count);
        last_top = count;
        last_fill = 0;
        last_skip = i64::from(i32::MAX);
    }

    let height_span = if top < last_top || (top == last_top && input.skip < last_skip) {
        let (mut end, mut col) = (last_top, last_skip);
        if last_top > 0 && bottom < last_top {
            delta -= i64::from(last_top - bottom);
            end = bottom;
            col = 0;
        }
        Some(ViewportHeightSpan {
            sign: -1,
            start_line: top,
            start_col: input.skip,
            end_line: end,
            end_col: col,
        })
    } else if top > last_top || (top == last_top && input.skip > last_skip) {
        let (mut end, mut col) = (top, input.skip);
        if last_bottom > 0 && top > last_bottom {
            delta += i64::from(top - last_bottom);
            end = last_bottom;
            col = 0;
        }
        Some(ViewportHeightSpan {
            sign: 1,
            start_line: last_top,
            start_col: last_skip,
            end_line: end,
            end_col: col,
        })
    } else {
        None
    };

    delta += i64::from(last_fill) - i64::from(input.fill);
    ViewportDeltaPlan {
        base_delta: delta,
        height_span,
    }
}

/// Pure Safe Rust bottom line adjustment for `win_viewport` event emission.
#[inline]
const fn compute_viewport_event_bottom(
    actual_bottom: i32,
    line_count: i32,
    empty_rows: i32,
) -> i32 {
    if actual_bottom == line_count + 1 && empty_rows == 0 {
        line_count
    } else {
        actual_bottom
    }
}

unsafe fn ui_ext_win_viewport(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(win) = LiveWindow::from_raw(window) else {
            return;
        };
        if (window != *super::host::current_win() && !super::host::multigrid())
            || !load::<bool>(window, super::WIN_VIEWPORT_INVALID)
            || win.read(reovim_base::typed_refs::win::REDRAW_TYPE) != 0
        {
            return;
        }
        let Some(buf) = win.buffer() else {
            return;
        };
        let count = buf.read(reovim_base::typed_refs::buf::LINES);
        let topline = win.topline();
        let actual_bottom = win.botline();
        let skip = i64::from(win.skipcol());
        let fill = win.topfill();
        let plan = plan_viewport_delta(ViewportDeltaInput {
            line_count: count,
            top: topline,
            bottom: actual_bottom,
            skip,
            fill,
            last_top: load::<i32>(window, super::WIN_VIEWPORT_TOPLINE),
            last_bottom: load::<i32>(window, super::WIN_VIEWPORT_BOTLINE),
            last_fill: load::<i32>(window, super::WIN_VIEWPORT_TOPFILL),
            last_skip: i64::from(load::<i32>(window, super::WIN_VIEWPORT_SKIPCOL)),
        });
        let mut delta = plan.base_delta;
        if let Some(span) = plan.height_span {
            let (mut end, mut col) = (span.end_line, span.end_col);
            let measured = crate::upcalls_l5_cursor::reovim_upcall_l5c_win_text_height(
                window,
                span.start_line,
                span.start_col,
                &mut end,
                &mut col,
                ptr::null_mut(),
                i64::MAX,
            );
            delta += span.sign * measured;
        }
        let event_bottom = compute_viewport_event_bottom(
            actual_bottom,
            count,
            load::<i32>(window, super::WIN_EMPTY_ROWS),
        );
        let cursor = load::<crate::value::mbyte::Position>(window, super::host::win_cursor());
        let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
        eval_retired::reovim_window_send_viewport(
            load(grid, super::SCREEN_HANDLE),
            win.handle(),
            topline - 1,
            event_bottom,
            cursor.line - 1,
            cursor.col,
            count,
            delta,
        );
        *field::<bool>(window, super::WIN_VIEWPORT_INVALID) = false;
        *field::<i32>(window, super::WIN_VIEWPORT_TOPLINE) = topline;
        *field::<i32>(window, super::WIN_VIEWPORT_BOTLINE) = actual_bottom;
        *field::<i32>(window, super::WIN_VIEWPORT_TOPFILL) = fill;
        *field::<i32>(window, super::WIN_VIEWPORT_SKIPCOL) = skip as i32;
    }
}
export!(reovim_ui_ext_win_viewport,ui_ext_win_viewport,(window:*mut c_void)->());

unsafe fn may_trigger_win_scrolled_resized() {
    static RECURSIVE: SyncCell<bool> = SyncCell::new(false);
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let resize =
            crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINRESIZED);
        let scroll =
            crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINSCROLLED);
        if *RECURSIVE.get() || !(resize || scroll) || !*retired::reovim_window_initial_snapshot() {
            return;
        }
        let mut count = 0;
        let mut first_scroll = ptr::null_mut();
        let mut first_resize = ptr::null_mut();
        check_window_scroll_resize(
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
            windows = reovim_tv_list_alloc(count as isize);
            check_window_scroll_resize(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                windows,
                ptr::null_mut(),
            );
        }
        let mut scroll_dict = ptr::null_mut();
        if scroll {
            scroll_dict = reovim_tv_dict_alloc();
            (*scroll_dict).refs = 1;
            check_window_scroll_resize(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                scroll_dict,
            );
        }
        snapshot_windows_scroll_size();
        *RECURSIVE.get() = true;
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
            let event = super::host::get_event(save.as_mut_ptr().cast());
            if reovim_tv_dict_add_list(event, c"windows".as_ptr().cast(), 7, windows) != 0 {
                reovim_tv_dict_set_keys_readonly(event);
                let buffer = if bufref_valid(resize_ref.as_mut_ptr().cast::<BufferRef>()) {
                    (*resize_ref.as_ptr()).buffer
                } else {
                    *super::host::current_buf()
                };
                super::host::autocmd_named(super::EVENT_WINRESIZED, resize_name.as_ptr(), buffer);
            }
            super::host::restore_event(event, save.as_mut_ptr().cast());
        }
        if scroll {
            let mut save = core::mem::MaybeUninit::<[usize; 128]>::uninit();
            let event = super::host::get_event(save.as_mut_ptr().cast());
            reovim_tv_dict_extend(event, scroll_dict, c"move".as_ptr().cast());
            reovim_tv_dict_set_keys_readonly(event);
            reovim_tv_dict_unref(scroll_dict);
            let buffer = if bufref_valid(scroll_ref.as_mut_ptr().cast::<BufferRef>()) {
                (*scroll_ref.as_ptr()).buffer
            } else {
                *super::host::current_buf()
            };
            super::host::autocmd_named(super::EVENT_WINSCROLLED, scroll_name.as_ptr(), buffer);
            super::host::restore_event(event, save.as_mut_ptr().cast());
        }
        *RECURSIVE.get() = false;
    }
}
export!(reovim_may_trigger_win_scrolled_resized,may_trigger_win_scrolled_resized,()->());

unsafe fn win_set_buf(window: *mut c_void, buffer: *mut c_void, error: *mut ApiError) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let handle = load::<i32>(window, crate::value::window::WIN_HANDLE);
        let tab = win_find_tabpage(window);
        *super::host::redrawing_disabled() += 1;
        let mut switch = core::mem::MaybeUninit::<SwitchWin>::uninit();
        let mut state = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        eval_retired::reovim_api_indirect_reovim_window_try_enter(state.as_mut_ptr().cast());
        let result = switch_win_noblock(switch.as_mut_ptr(), window, tab, true);
        if result != 0 {
            let saved_acd = *super::host::acd();
            if !(*switch.as_ptr()).same {
                *super::host::acd().cast_mut() = 0;
            }
            super::host::goto_buffer(load(buffer, crate::value::window::BUF_NUMBER));
            if !(*switch.as_ptr()).same {
                *super::host::acd().cast_mut() = saved_acd;
            }
        }
        eval_retired::reovim_api_indirect_reovim_window_try_leave(
            state.as_mut_ptr().cast(),
            error.cast(),
        );
        if result == 0 && (*error).kind == super::ERROR_NONE {
            eval_retired::reovim_api_indirect_reovim_window_switch_error(error.cast(), handle);
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*super::host::current_win());
        restore_win_noblock(switch.as_mut_ptr(), true);
        *super::host::redrawing_disabled() -= 1;
    }
}
export!(reovim_win_set_buf,win_set_buf,(window:*mut c_void,buffer:*mut c_void,error:*mut ApiError)->());

/// Pure Safe Rust formatter for `<command><count>\0` into a fixed buffer.
/// Returns the number of bytes written excluding the trailing NUL.
fn format_cmd_with_count_into(command: &[u8], out: &mut [u8], count: i64) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let copied = command.len().min(cap);
    out[..copied].copy_from_slice(&command[..copied]);
    out[copied] = 0;
    if count > 0 && command.len() <= cap {
        let decimal = WindowDecimal::new(count);
        let digits = decimal.digits();
        let dlen = digits.len().min(cap - command.len());
        out[command.len()..command.len() + dlen].copy_from_slice(&digits[..dlen]);
        let total = command.len() + dlen;
        out[total] = 0;
        total
    } else {
        copied
    }
}

unsafe fn win_close_othertab(
    window: *mut c_void,
    free_buffer: i32,
    tab: *mut c_void,
    force: bool,
) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        debug_assert_ne!(tab, *super::host::current_tab());
        let mut decremented = false;
        // The C path may reach leave_open before set_bufref. Its fields are never
        // read there unless close_buffer actually decremented the buffer link.
        let mut reference = BufferRef {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        if window_layout_locked(crate::value::window::COMMAND_SIZE) {
            return false;
        }
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if load::<bool>(window, crate::value::window::WIN_LOCKED)
            || (!buffer.is_null() && load::<i32>(buffer, crate::value::window::BUFFER_LOCKED) > 0)
        {
            return false;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(window) {
            super::host::close_error(1);
            return false;
        }
        let result = 'close: {
            if load::<bool>(
                load(tab, super::TAB_LAST),
                crate::value::window::WIN_FLOATING,
            ) && one_window(window, tab)
            {
                if force || can_close_floating_windows(tab) {
                    while load::<bool>(
                        load(tab, super::TAB_LAST),
                        crate::value::window::WIN_FLOATING,
                    ) {
                        let last = load::<*mut c_void>(tab, super::TAB_LAST);
                        if !win_close_othertab(
                            last,
                            i32::from(!super::host::buffer_hide(load(
                                last,
                                crate::value::window::WIN_BUFFER,
                            ))),
                            tab,
                            true,
                        ) {
                            break 'close false;
                        }
                    }
                    if !win_valid_any_tab(window) {
                        return false;
                    }
                } else {
                    super::host::close_error(3);
                    break 'close false;
                }
            }
            if !load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null() {
                do_autocmd_winclosed(window);
                if !win_valid_any_tab(window) {
                    return false;
                }
            }
            if load::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                == load::<*mut c_void>(tab, super::TAB_LAST)
                && !load::<bool>(tab, super::TAB_CLOSED_PRE)
            {
                trigger_tabclosedpre(tab);
                if !win_valid_any_tab(window) {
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
            if !valid_tabpage(tab)
                || tab == *super::host::current_tab()
                || !tabpage_win_valid(tab, window)
            {
                break 'close false;
            }
            if load::<bool>(
                load(tab, super::TAB_LAST),
                crate::value::window::WIN_FLOATING,
            ) && one_window(window, tab)
            {
                super::host::close_error(3);
                break 'close false;
            }
            let mut freed_index = 0;
            if load::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                == load::<*mut c_void>(tab, super::TAB_LAST)
            {
                freed_index = tabpage_index(tab);
                let old_height = tabline_height();
                if tab == *super::host::first_tab() {
                    *super::host::first_tab() = load(tab, crate::value::window::TAB_NEXT);
                } else {
                    let mut previous = *super::host::first_tab();
                    while !previous.is_null()
                        && load::<*mut c_void>(previous, crate::value::window::TAB_NEXT) != tab
                    {
                        previous = load(previous, crate::value::window::TAB_NEXT);
                    }
                    if previous.is_null() {
                        super::host::close_error(4);
                        return false;
                    }
                    *field::<*mut c_void>(previous, crate::value::window::TAB_NEXT) =
                        load(tab, crate::value::window::TAB_NEXT);
                }
                reovim_base::editor_globals::set_redraw_tabline(true);
                if old_height != tabline_height() {
                    win_new_screen_rows();
                }
            }
            let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
            if super::host::multigrid() {
                super::host::close_grid(load(grid, super::SCREEN_HANDLE));
            }
            if load::<bool>(window, crate::value::window::WIN_FLOATING) {
                super::host::remove_grid(grid.cast());
            }
            eval_retired::reovim_window_set_buffer_ref(
                (&mut reference as *mut BufferRef).cast(),
                load(window, crate::value::window::WIN_BUFFER),
            );
            let mut direction = 0;
            win_free_mem(window, &mut direction, tab);
            if !reference.buffer.is_null()
                && bufref_valid((&mut reference as *mut BufferRef).cast::<BufferRef>())
            {
                let terminal =
                    load::<*mut c_void>(reference.buffer, crate::value::window::BUF_TERMINAL);
                if !terminal.is_null() {
                    crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
                }
            }
            if freed_index > 0 {
                free_tabpage(tab);
                if crate::value::window::eval_retired::reovim_window_has_event(
                    super::EVENT_TABCLOSED,
                ) {
                    let name = WindowDecimal::new(i64::from(freed_index));
                    let buffer = if !reference.buffer.is_null()
                        && bufref_valid((&mut reference as *mut BufferRef).cast::<BufferRef>())
                    {
                        reference.buffer
                    } else {
                        *super::host::current_buf()
                    };
                    super::host::autocmd_named(super::EVENT_TABCLOSED, name.as_ptr(), buffer);
                }
            }
            true
        };
        if !result && win_valid_any_tab(window) {
            win_unclose_buffer(window, &mut reference, decremented);
        }
        result
    }
}
export!(reovim_win_close_othertab,win_close_othertab,(window:*mut c_void,free_buffer:i32,tab:*mut c_void,force:bool)->bool);

unsafe fn win_close(window: *mut c_void, free_buffer: bool, force: bool) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let previous_tab = *super::host::current_tab();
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
            one_window(w, ptr::null_mut())
                && load::<*mut c_void>(*super::host::first_tab(), crate::value::window::TAB_NEXT)
                    .is_null()
        };
        if last_window(window) {
            super::host::close_error(0);
            return 0;
        }
        if !floating && window_layout_locked(super::COMMAND_CLOSE) {
            return 0;
        }
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if load::<bool>(window, crate::value::window::WIN_LOCKED)
            || (!buffer.is_null() && load::<i32>(buffer, crate::value::window::BUFFER_LOCKED) > 0)
        {
            return 0;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(window) {
            super::host::close_error(1);
            return 0;
        }
        if load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING)
            && one_window(window, ptr::null_mut())
        {
            if crate::value::window::eval_retired::reovim_window_aucmd(*super::host::last_win()) {
                super::host::close_error(2);
                return 0;
            }
            if force || can_close_floating_windows(ptr::null_mut()) {
                while load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING) {
                    let last = *super::host::last_win();
                    if win_close(
                        last,
                        !super::host::buffer_hide(load(last, crate::value::window::WIN_BUFFER)),
                        true,
                    ) == 0
                    {
                        return 0;
                    }
                }
                if !win_valid_any_tab(window) {
                    return 0;
                }
                if last_window(window) {
                    super::host::close_error(0);
                    return 0;
                }
            } else {
                super::host::close_error(3);
                return 0;
            }
        }
        if close_last_window_tabpage(window, free_buffer, previous_tab) {
            return 0;
        }
        let help =
            eval_retired::reovim_window_help_buffer(load(window, crate::value::window::WIN_BUFFER));
        if !help {
            clear_snapshot(*super::host::current_tab(), super::SNAPSHOT_HELP);
        }
        let quickfix =
            super::host::buffer_type(load(window, crate::value::window::WIN_BUFFER), false);
        if !quickfix {
            clear_snapshot(*super::host::current_tab(), super::SNAPSHOT_QUICKFIX);
        }
        let mut other_buffer = false;
        if window == *super::host::current_win() {
            leaving_window(*super::host::current_win());
            let alternate = if load::<bool>(window, crate::value::window::WIN_FLOATING) {
                crate::value::window::frame::reovim_win_float_find_altwin(window, ptr::null_mut())
            } else {
                LiveWindow::from_raw(window)
                    .and_then(|w| win_altframe_from_live(w, None))
                    .and_then(frame2win_live)
                    .map_or(ptr::null_mut(), |w| w.as_ptr())
            };
            if load::<*mut c_void>(alternate, crate::value::window::WIN_BUFFER)
                != *super::host::current_buf()
            {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                other_buffer = true;
                if !tabpage_win_valid(*super::host::current_tab(), window) {
                    return 0;
                }
                *field::<bool>(window, crate::value::window::WIN_LOCKED) = true;
                super::host::autocmd(super::EVENT_BUFLEAVE);
                if !tabpage_win_valid(*super::host::current_tab(), window) {
                    return 0;
                }
                *field::<bool>(window, crate::value::window::WIN_LOCKED) = false;
                if last_window(window) {
                    return 0;
                }
            }
            *field::<bool>(window, crate::value::window::WIN_LOCKED) = true;
            super::host::autocmd(super::EVENT_WINLEAVE);
            if !tabpage_win_valid(*super::host::current_tab(), window) {
                return 0;
            }
            *field::<bool>(window, crate::value::window::WIN_LOCKED) = false;
            if last_window(window) || super::host::script_aborting() {
                return 0;
            }
        }
        do_autocmd_winclosed(window);
        if !win_valid_any_tab(window) {
            return 1;
        }
        let mut reference = core::mem::MaybeUninit::<BufferRef>::uninit();
        eval_retired::reovim_window_set_buffer_ref(
            reference.as_mut_ptr().cast(),
            load(window, crate::value::window::WIN_BUFFER),
        );
        let decremented = win_close_buffer(
            window,
            if free_buffer { super::UNLOAD_BUFFER } else { 0 },
            true,
        );
        if tabpage_win_valid(*super::host::current_tab(), window)
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null()
            && !load::<bool>(window, crate::value::window::WIN_FLOATING)
            && last_window(window)
        {
            if load::<*mut c_void>(
                *super::host::current_win(),
                crate::value::window::WIN_BUFFER,
            )
            .is_null()
            {
                *field::<*mut c_void>(
                    *super::host::current_win(),
                    crate::value::window::WIN_BUFFER,
                ) = *super::host::current_buf();
            }
            super::host::exit_editor();
        }
        if *super::host::current_tab() != previous_tab
            && win_valid_any_tab(window)
            && load::<*mut c_void>(window, crate::value::window::WIN_BUFFER).is_null()
        {
            win_close_othertab(window, 0, previous_tab, force);
            return 0;
        }
        if !tabpage_win_valid(*super::host::current_tab(), window) {
            return 0;
        }
        if one_window(window, ptr::null_mut())
            && (load::<*mut c_void>(*super::host::first_tab(), crate::value::window::TAB_NEXT)
                .is_null()
                || load::<bool>(*super::host::last_win(), crate::value::window::WIN_FLOATING))
        {
            if !load::<*mut c_void>(*super::host::first_tab(), crate::value::window::TAB_NEXT)
                .is_null()
            {
                super::host::close_error(3);
            }
            win_unclose_buffer(window, reference.as_mut_ptr(), decremented);
            return 0;
        }
        if close_last_window_tabpage(window, free_buffer, previous_tab) {
            return 0;
        }
        *retired::reovim_window_split_lock() += 1;
        let was_floating = load::<bool>(window, crate::value::window::WIN_FLOATING);
        let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
        if super::host::multigrid() {
            super::host::close_grid(load(grid, super::SCREEN_HANDLE));
        }
        if was_floating {
            super::host::remove_grid(grid.cast());
            if load::<bool>(window, super::WIN_EXTERNAL) {
                let mut tab = *super::host::first_tab();
                while !tab.is_null() {
                    if tab != *super::host::current_tab()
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
        let had_ruler = *super::host::ruler() != 0
            && window == *super::host::current_win()
            && load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) == 0;
        let mut direction = 0;
        let mut alternate = win_free_mem(window, &mut direction, ptr::null_mut());
        if help || quickfix {
            let previous = get_snapshot_curwin(if help {
                super::SNAPSHOT_HELP
            } else {
                super::SNAPSHOT_QUICKFIX
            });
            if tabpage_win_valid(*super::host::current_tab(), previous) {
                alternate = previous;
            }
        }
        let mut close_current = false;
        if window == *super::host::current_win() {
            *super::host::current_win() = alternate;
            if load::<i32>(alternate, crate::value::window::WIN_PREVIEW) != 0
                || super::host::buffer_type(
                    load(alternate, crate::value::window::WIN_BUFFER),
                    false,
                )
            {
                loop {
                    let next = load::<*mut c_void>(alternate, crate::value::window::WIN_NEXT);
                    alternate = if next.is_null() {
                        *super::host::first_win()
                    } else {
                        next
                    };
                    if alternate == *super::host::current_win() {
                        break;
                    }
                    if load::<i32>(alternate, crate::value::window::WIN_PREVIEW) == 0
                        && !super::host::buffer_type(
                            load(alternate, crate::value::window::WIN_BUFFER),
                            false,
                        )
                        && !(load::<bool>(alternate, crate::value::window::WIN_FLOATING)
                            && (load::<bool>(alternate, crate::value::window::WIN_HIDE)
                                || !load::<bool>(alternate, crate::value::window::WIN_FOCUSABLE)))
                    {
                        *super::host::current_win() = alternate;
                        break;
                    }
                }
            }
            *super::host::current_buf() = load(
                *super::host::current_win(),
                crate::value::window::WIN_BUFFER,
            );
            close_current = true;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*super::host::current_win());
        }
        if !was_floating {
            last_status(false);
            if !load::<bool>(
                *super::host::current_win(),
                crate::value::window::WIN_FLOATING,
            ) && *super::host::equal_always() != 0
                && (**super::EQUAL_DIRECTION == b'b'
                    || i32::from(**super::EQUAL_DIRECTION) == direction)
            {
                let parent = load::<*mut c_void>(
                    load(*super::host::current_win(), crate::value::window::WIN_FRAME),
                    crate::value::window::FRAME_PARENT,
                );
                win_equal(*super::host::current_win(), parent == old_parent, direction);
            } else {
                win_comp_pos();
                win_fix_scroll(false);
            }
        } else if had_ruler && load::<i32>(alternate, crate::value::window::WIN_STATUS_HEIGHT) > 0 {
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
        if !(*reference.as_ptr()).buffer.is_null()
            && bufref_valid(reference.as_mut_ptr().cast::<BufferRef>())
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
                alternate,
                super::ENTER_INVALID
                    | crate::value::window::ENTER_AUTOCMD
                    | crate::value::window::LEAVE_AUTOCMD,
            );
            if other_buffer {
                super::host::autocmd(super::EVENT_BUFENTER);
            }
        }
        if *super::host::first_win() == *super::host::last_win()
            && load::<bool>(
                *super::host::current_win(),
                crate::value::window::WIN_LOCKED,
            )
            && load::<i32>(*super::host::current_buf(), super::BUFFER_SPLIT_LOCK) != 0
            && !load::<*mut c_void>(*super::host::first_tab(), crate::value::window::TAB_NEXT)
                .is_null()
        {
            super::host::autocmd(super::EVENT_TABLEAVE);
        }
        *retired::reovim_window_split_lock() -= 1;
        if help || quickfix {
            restore_snapshot(
                if help {
                    super::SNAPSHOT_HELP
                } else {
                    super::SNAPSHOT_QUICKFIX
                },
                i32::from(close_current),
            );
        }
        if eval_retired::diffopt_closeoff()
            && had_diff
            && *super::host::current_tab() == previous_tab
        {
            let mut count = 0;
            let mut current = *super::host::first_win();
            while !current.is_null() {
                count += i32::from(load::<i32>(current, crate::value::window::WIN_DIFF) != 0);
                current = load(current, crate::value::window::WIN_NEXT);
            }
            if count == 1 {
                super::host::command(c"diffoff!".as_ptr().cast());
            }
        }
        *field::<bool>(*super::host::current_win(), super::WIN_POS_CHANGED) = true;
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

unsafe fn ui_ext_win_position(window: *mut c_void, validate: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *field::<bool>(window, super::WIN_POS_CHANGED) = false;
        let allocated = field::<c_void>(window, crate::value::window::WIN_GRID);
        if !load::<bool>(window, crate::value::window::WIN_FLOATING) {
            if super::host::multigrid() {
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
                    && tabpage_win_valid(*super::host::current_tab(), anchor)
                {
                    ui_ext_win_position(anchor, validate);
                }
                let (mut row_off, mut col_off) = (0, 0);
                super::host::alloc_window_grid(anchor);
                grid = super::host::adjust_grid(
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
                    text_screenpos(anchor, &mut position, &mut text_row, &mut text_col);
                    row += f64::from(text_row - 1);
                    col += f64::from(text_col - 1);
                }
            }
        } else {
            row += compute_float_relative_row_offset(
                relative,
                *super::host::rows(),
                *super::host::command_height() as i32,
                last_stl_height(false),
                tabline_height(),
            );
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
            super::host::adjust_layers(index, previous_zindex < zindex);
        }
        let valid = load::<i32>(window, crate::value::window::WIN_REDRAW_TYPE) == 0
            || super::host::multigrid();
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
            *super::host::command_height() as i32
        } else {
            0
        };
        let (comp_row, comp_col) = compute_float_comp_pos(FloatCompInput {
            row: row as i32,
            col: col as i32,
            height,
            width,
            grid_row: load::<i32>(grid, super::GRID_COMP_ROW),
            grid_col: load::<i32>(grid, super::GRID_COMP_COL),
            screen_rows: *super::host::rows(),
            screen_cols: *super::host::columns(),
            above,
            east,
            south,
            fixed: load::<bool>(config, super::CONFIG_FIXED),
        });
        *field::<i32>(window, crate::value::window::WIN_ROW) = comp_row;
        *field::<i32>(window, crate::value::window::WIN_COL) = comp_col;
        if !load::<bool>(config, crate::value::window::CONFIG_HIDE) {
            super::host::put_grid(allocated, comp_row, comp_col, height, width, valid);
            if super::host::multigrid() {
                eval_retired::reovim_window_send_float_position(window, config, grid, row, col);
            }
            super::host::check_cursor_grid(load(allocated, super::SCREEN_HANDLE));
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
            if super::host::multigrid() {
                eval_retired::reovim_window_hide_grid(load(allocated, super::SCREEN_HANDLE));
            }
            super::host::remove_grid(allocated.cast());
        }
    }
}
export!(reovim_ui_ext_win_position,ui_ext_win_position,(window:*mut c_void,validate:bool)->());

unsafe fn win_new_float(
    mut window: *mut c_void,
    last: bool,
    config: *mut c_void,
    error: *mut ApiError,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if window.is_null() {
            let mut tail = if last {
                *super::host::last_win()
            } else {
                lastwin_nofloating(ptr::null_mut())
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
                let tab = win_find_tabpage(parent);
                if tab.is_null() {
                    return ptr::null_mut();
                }
                tail = lastwin_nofloating(if tab == *super::host::current_tab() {
                    ptr::null_mut()
                } else {
                    tab
                });
            }
            window = win_alloc(tail, false);
            win_init(window, *super::host::current_win(), 0);
            let bar = load::<*mut u8>(window, crate::value::window::WIN_LOCALBAR);
            if !bar.is_null() && load::<i32>(config, crate::value::window::CONFIG_HEIGHT) == 1 {
                if bar != super::host::empty_option() {
                    super::host::free_string_option(bar);
                }
                *field::<*mut u8>(window, crate::value::window::WIN_LOCALBAR) =
                    super::host::empty_option();
            }
            let status = load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE);
            if !status.is_null() && status != super::host::empty_option() {
                super::host::free_string_option(status);
                *field::<*mut u8>(window, crate::value::window::WIN_STATUSLINE) =
                    super::host::empty_option();
            }
        } else {
            debug_assert!(!last && !load::<bool>(window, crate::value::window::WIN_FLOATING));
            let owner = win_find_tabpage(window);
            debug_assert!(!owner.is_null());
            if (owner == *super::host::current_tab()
                && *super::host::first_win() == window
                && lastwin_nofloating(ptr::null_mut()) == window)
                || (owner != *super::host::current_tab()
                    && load::<*mut c_void>(owner, crate::value::window::TAB_FIRST) == window
                    && lastwin_nofloating(owner) == window)
            {
                eval_retired::reovim_api_indirect_reovim_window_float_error(error.cast(), true);
                return ptr::null_mut();
            } else if !(*super::host::command_win()).is_null()
                && !load::<bool>(
                    *super::host::command_win(),
                    crate::value::window::WIN_FLOATING,
                )
            {
                let mut candidate = reovim_base::typed_refs::LiveTabpage::from_raw(owner)
                    .and_then(first_win_of_tab)
                    .map_or(ptr::null_mut(), |w| w.as_ptr());
                let mut other = false;
                while !candidate.is_null() {
                    if load::<bool>(candidate, crate::value::window::WIN_FLOATING) {
                        break;
                    }
                    if candidate != window && candidate != *super::host::command_win() {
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
            let tab = if owner == *super::host::current_tab() {
                ptr::null_mut()
            } else {
                owner
            };
            let mut direction = 0;
            winframe_remove(window, &mut direction, tab, ptr::null_mut());
            crate::allocation::xfree(load(window, crate::value::window::WIN_FRAME));
            *field::<*mut c_void>(window, crate::value::window::WIN_FRAME) = ptr::null_mut();
            win_remove(window, tab);
            if owner == *super::host::current_tab() {
                last_status(false);
                win_comp_pos();
            }
            win_append(lastwin_nofloating(tab), window, tab);
        }
        *field::<bool>(window, crate::value::window::WIN_FLOATING) = true;
        let status = load::<*mut u8>(window, crate::value::window::WIN_STATUSLINE);
        *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) = i32::from(
            !status.is_null()
                && *status != 0
                && (*super::host::last_status() == 1 || *super::host::last_status() == 2),
        );
        for offset in [
            crate::value::window::WIN_BAR_HEIGHT,
            crate::value::window::WIN_HSEP,
            crate::value::window::WIN_VSEP,
        ] {
            *field::<i32>(window, offset) = 0;
        }
        configure_float_copy(window, config);
        crate::value::window::eval_retired::reovim_window_redraw_level(window, super::UPDATE_VALID);
        window
    }
}
export!(internal reovim_win_new_float, win_new_float, (window: *mut c_void, last: bool, config: *mut c_void, error: *mut ApiError) -> *mut c_void);

unsafe fn win_split_ins(
    size: i32,
    flags: i32,
    new: *mut c_void,
    direction: i32,
    flatten: *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !new.is_null() && crate::value::window::eval_retired::reovim_window_aucmd(new) {
            return ptr::null_mut();
        }
        if new.is_null() {
            trigger_winnewpre();
        }
        let old = if flags & super::SPLIT_TOP != 0 {
            *super::host::first_win()
        } else if flags & super::SPLIT_BOTTOM != 0
            || load::<bool>(
                *super::host::current_win(),
                crate::value::window::WIN_FLOATING,
            )
        {
            lastwin_nofloating(ptr::null_mut())
        } else {
            *super::host::current_win()
        };
        let vertical = flags & crate::value::window::SPLIT_VERTICAL != 0;
        let top_level = flags & (super::SPLIT_TOP | super::SPLIT_BOTTOM) != 0;
        let layout = if vertical { 1u8 } else { 2u8 };
        let mut need_status = 0;
        if one_window(*super::host::first_win(), ptr::null_mut())
            && *super::host::last_status() == 1
            && load::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT) == 0
        {
            if i64::from(load::<i32>(old, crate::value::window::WIN_HEIGHT))
                <= *super::host::min_height()
            {
                super::host::error(5, "");
                return ptr::null_mut();
            }
            need_status = 1;
            win_float_anchor_laststatus();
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
            *super::host::min_height()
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
        if !vertical && *super::host::command_height() < 1 {
            needed += 1;
        }
        let old_frame = load::<*mut c_void>(old, crate::value::window::WIN_FRAME);
        let nowin = usize::MAX as *mut c_void;
        let frame_min = |f| {
            if vertical {
                LiveFrame::from_raw(f).map_or(0, |lf| {
                    frame_minimum_live::<false>(lf, WindowRef::from_raw(nowin))
                })
            } else {
                LiveFrame::from_raw(f).map_or(0, |lf| {
                    frame_minimum_live::<true>(lf, WindowRef::from_raw(nowin))
                })
            }
        };
        let mut min_extent = frame_min(if top_level {
            *super::host::topframe()
        } else {
            old_frame
        }) + if vertical { 0 } else { need_status };
        let available = if top_level {
            load::<i32>(*super::host::topframe(), frame_extent)
        } else if *super::host::equal_always() != 0 {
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
            load::<i32>(*super::host::topframe(), frame_extent)
        } else {
            load::<i32>(old_frame, frame_extent)
        };
        needed += min_extent;
        if available < needed {
            super::host::error(5, "");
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
                    load::<i32>(old, crate::value::window::WIN_WIDTH) + new_size + 1,
                    old,
                );
            } else {
                set_fraction(old);
                fraction_set = true;
                win_setheight_win(
                    load::<i32>(old, crate::value::window::WIN_HEIGHT) + new_size + 1,
                    old,
                );
                old_height = load::<i32>(old, crate::value::window::WIN_HEIGHT) - need_status;
            }
        }
        let parent = load::<*mut c_void>(old_frame, crate::value::window::FRAME_PARENT);
        if !equal
            && *super::host::equal_always() != 0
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
                        *super::host::split_right() != 0
                    } else {
                        *super::host::split_below() != 0
                    }));
        let previous = if after {
            old
        } else {
            load(old, crate::value::window::WIN_PREV)
        };
        let window = if new.is_null() {
            win_alloc(previous, false)
        } else {
            win_append(previous, new, ptr::null_mut());
            new
        };
        if new.is_null() {
            if window.is_null() {
                return ptr::null_mut();
            }
            new_frame(window);
            win_init(window, *super::host::current_win(), flags);
        } else if load::<bool>(window, crate::value::window::WIN_FLOATING) {
            let grid = field::<c_void>(window, crate::value::window::WIN_GRID);
            super::host::remove_grid(grid.cast());
            if super::host::multigrid() {
                *field::<bool>(window, super::WIN_POS_CHANGED) = true;
            } else {
                eval_retired::reovim_window_hide_grid(load(grid, super::SCREEN_HANDLE));
                win_free_grid(window, true);
            }
            if load::<bool>(window, super::WIN_EXTERNAL) {
                let mut tab = *super::host::first_tab();
                while !tab.is_null() {
                    if tab != *super::host::current_tab()
                        && load::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) == window
                    {
                        *field::<*mut c_void>(tab, crate::value::window::TAB_CURRENT) =
                            load(tab, crate::value::window::TAB_FIRST);
                    }
                    tab = load(tab, crate::value::window::TAB_NEXT);
                }
            }
            *field::<bool>(window, crate::value::window::WIN_FLOATING) = false;
            new_frame(window);
            clear_float_config(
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
            frame_flatten(flatten);
        }
        let mut current_frame;
        let before;
        if top_level {
            if load::<u8>(*super::host::topframe(), crate::value::window::FRAME_LAYOUT) == layout {
                current_frame = load::<*mut c_void>(
                    *super::host::topframe(),
                    crate::value::window::FRAME_CHILD,
                );
                if flags & super::SPLIT_BOTTOM != 0 {
                    while !load::<*mut c_void>(current_frame, crate::value::window::FRAME_NEXT)
                        .is_null()
                    {
                        current_frame = load(current_frame, crate::value::window::FRAME_NEXT);
                    }
                }
            } else {
                current_frame = *super::host::topframe();
            }
            before = flags & super::SPLIT_TOP != 0;
        } else {
            current_frame = load(old, crate::value::window::WIN_FRAME);
            before = if flags & super::SPLIT_BELOW_FLAG != 0 {
                false
            } else if flags & super::SPLIT_ABOVE != 0 {
                true
            } else if vertical {
                *super::host::split_right() == 0
            } else {
                *super::host::split_below() == 0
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
            frame_insert(current_frame, frame);
        } else {
            frame_append(current_frame, frame);
        }
        if !fraction_set {
            set_fraction(old);
        }
        *field::<i32>(window, super::WIN_FRACTION) = load(old, super::WIN_FRACTION);
        if vertical {
            *field::<i64>(window, crate::value::window::WIN_SCROLL) = load(
                *super::host::current_win(),
                crate::value::window::WIN_SCROLL,
            );
            if need_status != 0 {
                win_new_height(old, load::<i32>(old, crate::value::window::WIN_HEIGHT) - 1);
                *field::<i32>(old, crate::value::window::WIN_STATUS_HEIGHT) = need_status;
            }
            if top_level {
                *field::<i32>(window, crate::value::window::WIN_ROW) = tabline_height();
                let status =
                    i32::from(*super::host::last_status() == 1 || *super::host::last_status() == 2);
                win_new_height(
                    window,
                    load::<i32>(current_frame, crate::value::window::FRAME_HEIGHT) - status,
                );
                *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) = status;
                *field::<i32>(window, crate::value::window::WIN_HSEP) = 0;
            } else {
                *field::<i32>(window, crate::value::window::WIN_ROW) =
                    load(old, crate::value::window::WIN_ROW);
                win_new_height(window, load(old, crate::value::window::WIN_HEIGHT));
                *field::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) =
                    load(old, crate::value::window::WIN_STATUS_HEIGHT);
                *field::<i32>(window, crate::value::window::WIN_HSEP) =
                    load(old, crate::value::window::WIN_HSEP);
            }
            *field::<i32>(frame, crate::value::window::FRAME_HEIGHT) =
                load(current_frame, crate::value::window::FRAME_HEIGHT);
            win_new_width(window, new_size);
            if before {
                *field::<i32>(window, crate::value::window::WIN_VSEP) = 1;
            } else {
                *field::<i32>(window, crate::value::window::WIN_VSEP) =
                    load(old, crate::value::window::WIN_VSEP);
                *field::<i32>(old, crate::value::window::WIN_VSEP) = 1;
            }
            if top_level {
                if flags & super::SPLIT_BOTTOM != 0 {
                    frame_set_vsep(current_frame, true);
                }
                frame_new_width(
                    current_frame,
                    load::<i32>(current_frame, crate::value::window::FRAME_WIDTH)
                        - (new_size + i32::from(flags & super::SPLIT_TOP != 0)),
                    flags & super::SPLIT_TOP != 0,
                    false,
                );
            } else {
                win_new_width(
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
            if let Some(mut live_old) = LiveWindowMut::from_raw(old) {
                frame_fix_width_live(&mut live_old);
            }
            if let Some(mut live_win) = LiveWindowMut::from_raw(window) {
                frame_fix_width_live(&mut live_win);
            }
        } else {
            let global = global_stl_height() > 0;
            if top_level {
                *field::<i32>(window, crate::value::window::WIN_COL) = 0;
                win_new_width(window, *super::host::columns());
                *field::<i32>(window, crate::value::window::WIN_VSEP) = 0;
            } else {
                *field::<i32>(window, crate::value::window::WIN_COL) =
                    load(old, crate::value::window::WIN_COL);
                win_new_width(window, load(old, crate::value::window::WIN_WIDTH));
                *field::<i32>(window, crate::value::window::WIN_VSEP) =
                    load(old, crate::value::window::WIN_VSEP);
            }
            *field::<i32>(frame, crate::value::window::FRAME_WIDTH) =
                load(current_frame, crate::value::window::FRAME_WIDTH);
            win_new_height(window, new_size);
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
                    if flags & super::SPLIT_BOTTOM != 0
                        && let Some(mut live_cur) =
                            reovim_base::typed_refs::LiveFrameMut::from_raw(current_frame)
                    {
                        frame_add_edge_live(&mut live_cur, false);
                    } else if flags & super::SPLIT_BOTTOM == 0 {
                        height -= 1;
                    }
                } else {
                    if !(flags & super::SPLIT_BOTTOM != 0 && *super::host::last_status() == 0) {
                        height -= 1;
                    }
                    if flags & super::SPLIT_BOTTOM != 0
                        && let Some(mut live_cur) =
                            reovim_base::typed_refs::LiveFrameMut::from_raw(current_frame)
                    {
                        frame_add_edge_live(&mut live_cur, true);
                    }
                }
                frame_new_height(
                    current_frame,
                    height,
                    flags & super::SPLIT_TOP != 0,
                    false,
                    false,
                );
            } else {
                win_new_height(old, old_height - (new_size + 1));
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
            if let Some(mut live_win) = LiveWindowMut::from_raw(window) {
                frame_fix_height_live(&mut live_win);
            }
            if let Some(mut live_old) = LiveWindowMut::from_raw(old) {
                frame_fix_height_live(&mut live_old);
            }
        }
        if top_level {
            win_comp_pos();
        }
        crate::value::window::eval_retired::reovim_window_redraw_level(
            window,
            crate::value::window::UPDATE_INVALID,
        );
        crate::value::window::eval_retired::reovim_window_redraw_level(
            old,
            crate::value::window::UPDATE_INVALID,
        );
        super::host::status_redraw_all();
        if need_status != 0 {
            super::host::split_clear_message();
        }
        if equal || direction != 0 {
            win_equal(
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
            win_fix_scroll(false);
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
                window,
                if new.is_null() { super::ENTER_NEW } else { 0 }
                    | crate::value::window::ENTER_AUTOCMD
                    | crate::value::window::LEAVE_AUTOCMD,
            );
        }
        *desired.cast_mut() = i64::from(saved);
        if tabpage_win_valid(*super::host::current_tab(), old) {
            *field::<bool>(old, super::WIN_POS_CHANGED) = true;
        }
        window
    }
}
export!(reovim_win_split_ins,win_split_ins,(size:i32,flags:i32,new:*mut c_void,direction:i32,flatten:*mut c_void)->*mut c_void);

// File lookup and editing are services from the still-native buffer/path modules.
// Window selection, splitting, binding reset and failure rollback stay in Rust.
unsafe fn window_goto_file(command: i32, count: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if super::host::text_or_buffer_locked() {
            return;
        }
        let mut line = -1;
        let filename = eval_retired::grab_file_name(count, &mut line);
        if filename.is_null() {
            return;
        }
        let old_tab = *super::host::current_tab();
        let old_window = *super::host::current_win();
        super::host::set_jumpmark();
        let mut window = ptr::null_mut();
        if *super::host::switchbuf_flags()
            & (crate::value::window::SWITCHBUF_USEOPEN | crate::value::window::SWITCHBUF_USETAB)
            != 0
            && *super::host::tab_modifier() == 0
        {
            window = swbuf_goto_win_with_buf(super::host::find_filename_buffer(filename));
        }
        if window.is_null() && win_split(0, 0) != 0 {
            *field::<i32>(
                *super::host::current_win(),
                crate::value::window::WIN_SCROLLBIND,
            ) = 0;
            *field::<i32>(
                *super::host::current_win(),
                crate::value::window::WIN_CURSORBIND,
            ) = 0;
            if super::host::edit_filename(filename) == 0 {
                win_close(*super::host::current_win(), false, false);
                goto_tabpage_win(old_tab, old_window);
            } else {
                window = *super::host::current_win();
            }
        }
        if !window.is_null() && command == i32::from(b'F') && line >= 0 {
            (*field::<crate::value::mbyte::Position>(
                *super::host::current_win(),
                super::host::win_cursor(),
            ))
            .line = line;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(
                *super::host::current_win(),
            );
            super::host::begin_start_line();
        }
        crate::allocation::xfree(filename.cast());
    }
}
unsafe fn do_window(command: i32, mut count: i32, mut extra: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
        ) && reovim_base::editor_globals::cmdwin_type() != 0
        {
            super::host::cmdwin_error();
            return;
        }
        let mut buffer = [0u8; 40];
        match command {
            115 | 118 | 110 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                if command == 110 || super::host::buffer_type(*super::host::current_buf(), false) {
                    let decimal = WindowDecimal::new(i64::from(count));
                    let prefix = if count != 0 { decimal.digits() } else { &[] };
                    buffer[..prefix.len()].copy_from_slice(prefix);
                    let suffix = if command == 118 {
                        b"vnew\0".as_slice()
                    } else {
                        b"new\0".as_slice()
                    };
                    buffer[prefix.len()..prefix.len() + suffix.len()].copy_from_slice(suffix);
                    super::host::command(buffer.as_ptr());
                } else {
                    win_split(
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
                    load(*super::host::current_win(), super::WIN_ALT_FNUM)
                } else {
                    count
                };
                if super::host::find_buffer(number).is_null() {
                    super::host::window_command_error(i32::from(count != 0), count);
                } else if !super::host::current_buffer_locked() && win_split(0, 0) != 0 {
                    super::host::edit_alternate(if count == 0 {
                        load(*super::host::current_win(), super::WIN_ALT_FNUM)
                    } else {
                        count
                    });
                }
            }
            113 | 99 | 111 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                let text: &[u8] = if command == 113 {
                    b"quit"
                } else if command == 99 {
                    b"close"
                } else {
                    b"only"
                };
                let _ = format_cmd_with_count_into(text, &mut buffer, i64::from(count));
                super::host::command(buffer.as_ptr());
            }
            122 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                super::host::command(c"pclose".as_ptr().cast());
            }
            80 => {
                let mut window = *super::host::first_win();
                while !window.is_null()
                    && load::<i32>(window, crate::value::window::WIN_PREVIEW) == 0
                {
                    window = load(window, crate::value::window::WIN_NEXT);
                }
                if window.is_null() {
                    super::host::window_command_error(2, 0);
                } else {
                    win_goto(window);
                }
            }
            119 | 87 => {
                if *super::host::first_win() == *super::host::last_win() && count != 1 {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                } else {
                    let mut window;
                    let unfocusable = |w| {
                        load::<bool>(w, crate::value::window::WIN_FLOATING)
                            && (load::<bool>(w, crate::value::window::WIN_HIDE)
                                || !load::<bool>(w, crate::value::window::WIN_FOCUSABLE))
                    };
                    if count != 0 {
                        window = *super::host::first_win();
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
                        window = load(*super::host::current_win(), crate::value::window::WIN_PREV);
                        if window.is_null() {
                            window = *super::host::last_win();
                        }
                        while !window.is_null() && unfocusable(window) {
                            window = load(window, crate::value::window::WIN_PREV);
                        }
                    } else {
                        window = load(*super::host::current_win(), crate::value::window::WIN_NEXT);
                        while !window.is_null() && unfocusable(window) {
                            window = load(window, crate::value::window::WIN_NEXT);
                        }
                        if window.is_null() {
                            window = *super::host::first_win();
                        }
                    }
                    win_goto(window);
                }
            }
            106 | 107 => {
                if let (Some(ct), Some(cw)) =
                    (super::host::curtab_live(), super::host::curwin_live())
                    && let Some(target) =
                        neighbor_frame_live::<true>(ct, cw, command == 107, count_one)
                {
                    crate::value::window::frame::reovim_win_goto(target.as_ptr());
                }
            }
            104 | 108 => {
                if let (Some(ct), Some(cw)) =
                    (super::host::curtab_live(), super::host::curwin_live())
                    && let Some(target) =
                        neighbor_frame_live::<false>(ct, cw, command == 104, count_one)
                {
                    crate::value::window::frame::reovim_win_goto(target.as_ptr());
                }
            }
            84 => {
                if one_window(*super::host::current_win(), ptr::null_mut()) {
                    super::host::close_others_message(1);
                } else {
                    let old = *super::host::current_tab();
                    let window = *super::host::current_win();
                    if !win_new_tabpage(count, ptr::null(), true, ptr::null_mut()).is_null()
                        && valid_tabpage(old)
                    {
                        let new = *super::host::current_tab();
                        goto_tabpage_tp(old, true, true);
                        if *super::host::current_win() == window {
                            win_close(*super::host::current_win(), false, false);
                        }
                        if valid_tabpage(new) {
                            goto_tabpage_tp(new, true, true);
                            super::host::autocmd(super::EVENT_TABNEWENTERED);
                        }
                    }
                }
            }
            116 => win_goto(*super::host::first_win()),
            98 => win_goto(lastwin_nofloating(ptr::null_mut())),
            112 => {
                let previous = *super::host::prev_win();
                if !tabpage_win_valid(*super::host::current_tab(), previous)
                    || load::<bool>(previous, crate::value::window::WIN_HIDE)
                    || !load::<bool>(previous, crate::value::window::WIN_FOCUSABLE)
                {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                } else {
                    win_goto(previous);
                }
            }
            120 => win_exchange(count),
            114 | 82 => {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                win_rotate(command == 82, count_one);
            }
            75 | 74 | 72 | 76 => {
                if one_window(*super::host::current_win(), ptr::null_mut()) {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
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
                    win_splitmove(*super::host::current_win(), count, flags);
                }
            }
            61 => {
                let modifier = *super::host::split_modifiers()
                    & (crate::value::window::SPLIT_VERTICAL | super::SPLIT_HORIZONTAL);
                win_equal(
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
                    load::<i32>(
                        *super::host::current_win(),
                        crate::value::window::WIN_HEIGHT,
                    ) + count_one
                } else if command == 45 {
                    load::<i32>(
                        *super::host::current_win(),
                        crate::value::window::WIN_HEIGHT,
                    ) - count_one
                } else if count != 0 {
                    count
                } else {
                    *super::host::rows() - *retired::reovim_window_min_ch() as i32
                };
                win_setheight_win(height, *super::host::current_win());
            }
            62 | 60 | 124 => {
                let width = if command == 62 {
                    load::<i32>(*super::host::current_win(), crate::value::window::WIN_WIDTH)
                        + count_one
                } else if command == 60 {
                    load::<i32>(*super::host::current_win(), crate::value::window::WIN_WIDTH)
                        - count_one
                } else if count != 0 {
                    count
                } else {
                    *super::host::columns()
                };
                win_setwidth_win(width, *super::host::current_win());
            }
            125 | 93 => {
                reovim_base::editor_globals::set_g_do_tagpreview(if command == 125 {
                    if count != 0 {
                        count
                    } else {
                        *super::PREVIEW_HEIGHT as i32
                    }
                } else {
                    0
                });
                reovim_base::editor_globals::set_postponed_split(if count != 0 {
                    count
                } else {
                    -1
                });
                super::host::identify(29, 0);
                reovim_base::editor_globals::set_postponed_split(0);
            }
            102 | 70 => window_goto_file(command, count_one),
            105 | 100 => {
                let mut identifier = ptr::null_mut();
                let len = super::host::find_identifier(&mut identifier);
                if len == 0 {
                    return;
                }
                let copy = crate::allocation::xmalloc(len + 1).cast::<u8>();
                ptr::copy_nonoverlapping(identifier, copy, len);
                *copy.add(len) = 0;
                super::host::find_path_pattern(copy, len, count == 0, command == 105, count_one);
                crate::allocation::xfree(copy.cast());
                *field::<i32>(
                    *super::host::current_win(),
                    crate::value::window::WIN_SET_CURSWANT,
                ) = 1;
            }
            13 => {
                if super::host::buffer_type(*super::host::current_buf(), false) {
                    eval_retired::reovim_window_view_quickfix();
                }
            }
            103 => {
                *super::NO_MAPPING += 1;
                *super::ALLOW_KEYS += 1;
                if extra == 0 {
                    extra = super::host::read_key();
                }
                extra = eval_retired::reovim_window_langmap_key(extra);
                *super::NO_MAPPING -= 1;
                *super::ALLOW_KEYS -= 1;
                super::host::show_command_key(extra);
                match extra {
                    125 | 93 | 29 => {
                        if extra == 125 {
                            extra = 29;
                            reovim_base::editor_globals::set_g_do_tagpreview(if count != 0 {
                                count
                            } else {
                                *super::PREVIEW_HEIGHT as i32
                            });
                        }
                        reovim_base::editor_globals::set_postponed_split(if count != 0 {
                            count
                        } else {
                            -1
                        });
                        super::host::identify(i32::from(b'g'), extra);
                        reovim_base::editor_globals::set_postponed_split(0);
                    }
                    102 | 70 => {
                        *super::host::tab_modifier() =
                            tabpage_index(*super::host::current_tab()) + 1;
                        window_goto_file(extra, count_one);
                    }
                    116 => goto_tabpage(count),
                    84 => goto_tabpage(-count_one),
                    9 => {
                        if !goto_tabpage_lastused() {
                            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                        }
                    }
                    101 => {
                        if load::<bool>(
                            *super::host::current_win(),
                            crate::value::window::WIN_FLOATING,
                        ) || !super::host::multigrid()
                        {
                            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                            return;
                        }
                        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
                        let config = storage.as_mut_ptr().cast::<c_void>();
                        crate::value::window::eval_retired::reovim_window_init_config(config);
                        *field::<i32>(config, crate::value::window::CONFIG_WIDTH) =
                            load(*super::host::current_win(), crate::value::window::WIN_WIDTH);
                        *field::<i32>(config, crate::value::window::CONFIG_HEIGHT) = load(
                            *super::host::current_win(),
                            crate::value::window::WIN_HEIGHT,
                        );
                        *field::<bool>(config, super::CONFIG_EXTERNAL) = true;
                        let mut error = ApiError {
                            kind: super::ERROR_NONE,
                            message: ptr::null_mut(),
                        };
                        if win_new_float(*super::host::current_win(), false, config, &mut error)
                            .is_null()
                        {
                            super::host::show_api_error((&mut error as *mut ApiError).cast());
                            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                        }
                    }
                    _ => crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush(),
                }
            }
            _ => crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush(),
        }
    }
}
export!(reovim_do_window,do_window,(command:i32,count:i32,extra:i32)->());

unsafe fn enter_window(window: *mut c_void, undo: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        win_enter_ext(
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
unsafe fn new_aucmd_float(source: *mut c_void, error: *mut ApiError) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut storage = core::mem::MaybeUninit::<[usize; 128]>::uninit();
        let config = storage.as_mut_ptr().cast::<c_void>();
        ptr::copy_nonoverlapping(
            source.cast::<u8>(),
            config.cast(),
            crate::value::window::CONFIG_SIZE,
        );
        win_new_float(ptr::null_mut(), true, config, error)
    }
}
unsafe fn text_screenpos(
    window: *mut c_void,
    position: *mut crate::value::mbyte::Position,
    row: *mut i32,
    start: *mut i32,
) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let (mut col, mut end) = (0, 0);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_textpos2screenpos(
            window, position, row, start, &mut col, &mut end, true,
        );
    }
}

pub mod direct {
    pub(crate) use super::super::reovim_win_count as win_count;
    pub use super::reovim_buflist_findnr as buflist_findnr;
    pub use super::reovim_buflist_new as buflist_new;
    pub use super::reovim_buflist_setfpos as buflist_setfpos;
    pub use super::reovim_do_autochdir as do_autochdir;
    pub use super::reovim_do_modelines as do_modelines;
    pub use super::reovim_goto_tabpage as goto_tabpage;
    pub use super::reovim_handle_swap_exists as handle_swap_exists;
    pub(crate) use super::reovim_make_tabpages as make_tabpages;
    pub(crate) use super::reovim_make_windows as make_windows;
    pub use super::reovim_may_trigger_win_scrolled_resized as may_trigger_win_scrolled_resized;
    pub use super::reovim_open_buffer as open_buffer;
    pub use super::reovim_set_buflisted as set_buflisted;
    pub use super::reovim_set_curbuf as set_curbuf;
    pub use super::reovim_setfname as setfname;
    pub(crate) use super::reovim_win_alloc_first as win_alloc_first;
    pub use super::reovim_win_close as win_close;
    pub(crate) use super::reovim_win_equal as win_equal;
    pub(crate) use super::reovim_win_init_size as win_init_size;
    pub(crate) use super::reovim_win_new_screensize as win_new_screensize;
}

/// Pure Safe Rust base room calculation when dragging a statusline downward.
#[inline]
fn compute_status_drag_down_base_room(
    rows: i32,
    cmdline_row: i32,
    has_next_frame: bool,
    cmdheight: i32,
    global_stl_h: i32,
    min_ch: i64,
) -> i32 {
    let mut room = rows - cmdline_row;
    if has_next_frame {
        room -= cmdheight + global_stl_h;
    } else if min_ch > 0 {
        room -= 1;
    }
    room.max(0)
}

/// Pure Safe Rust row offset for non-window relative floating placements.
#[inline]
fn compute_float_relative_row_offset(
    relative: i32,
    rows: i32,
    cmdheight: i32,
    last_stl_h: i32,
    tabline_h: i32,
) -> f64 {
    if relative == super::RELATIVE_LASTSTATUS {
        f64::from(rows - cmdheight - last_stl_h)
    } else if relative == super::RELATIVE_TABLINE {
        f64::from(tabline_h)
    } else {
        0.0
    }
}

/// Domain input for floating-window anchor & screen-clamp composition coordinates.
#[derive(Clone, Copy)]
struct FloatCompInput {
    row: i32,
    col: i32,
    height: i32,
    width: i32,
    grid_row: i32,
    grid_col: i32,
    screen_rows: i32,
    screen_cols: i32,
    above: i32,
    east: bool,
    south: bool,
    fixed: bool,
}

/// Pure Safe Rust floating-window anchor and screen-clamping calculation.
fn compute_float_comp_pos(input: FloatCompInput) -> (i32, i32) {
    let comp_row = (input.row - if input.south { input.height } else { 0 } + input.grid_row)
        .min(input.screen_rows - input.height - input.above)
        .max(0);
    let mut comp_col = input.col - if input.east { input.width } else { 0 } + input.grid_col;
    if !input.fixed || input.east {
        comp_col = comp_col.min(input.screen_cols - input.width).max(0);
    }
    (comp_row, comp_col)
}

#[cfg(test)]
mod frame_geometry_tests {
    use super::{
        FloatCompInput, clamp_win_height, clamp_win_width, compute_available_rows,
        compute_fix_cursor_target, compute_float_comp_pos, compute_float_relative_row_offset,
        compute_max_wincount, compute_overflow_skipcol, compute_status_drag_down_base_room,
        default_scroll_amount, format_cmd_with_count_into, frame_outer_height, frame_outer_width,
        leaf_frame_needs_resize, parse_colorcolumns, parse_foldcolumn_width,
    };

    #[test]
    fn window_height_and_width_clamping_respects_current_and_minimums() {
        assert_eq!(clamp_win_height(0, true, 0, 1), 2);
        assert_eq!(clamp_win_height(0, false, 0, 1), 1);
        assert_eq!(clamp_win_height(10, true, 3, 2), 10);
        assert_eq!(clamp_win_height(2, false, 4, 1), 5);

        assert_eq!(clamp_win_width(0, true, 0), 1);
        assert_eq!(clamp_win_width(-5, false, 4), 0);
        assert_eq!(clamp_win_width(3, true, 12), 12);
        assert_eq!(clamp_win_width(20, true, 12), 20);

        assert_eq!(frame_outer_height(10, 1, 1), 12);
        assert_eq!(frame_outer_width(40, 1), 41);
    }

    #[test]
    fn available_rows_scroll_and_max_wincount_compute_correctly() {
        assert_eq!(compute_available_rows(40, 1, 1, 1), 37);
        assert_eq!(default_scroll_amount(0), 1);
        assert_eq!(default_scroll_amount(1), 1);
        assert_eq!(default_scroll_amount(25), 12);
        assert_eq!(compute_max_wincount(20, 1, true, core::iter::empty()), 6);
        assert_eq!(compute_max_wincount(10, 1, false, [1, 0, 1].into_iter()), 4);
    }

    #[test]
    fn parse_colorcolumns_handles_absolute_relative_dedup_and_errors() {
        let mut out = [0i32; 256];
        assert_eq!(parse_colorcolumns(b"80,120,80", 0, &mut out), Ok(2));
        assert_eq!(&out[..3], &[79, 119, -1]);

        assert_eq!(parse_colorcolumns(b"+1,-2,80", 80, &mut out), Ok(3));
        assert_eq!(&out[..4], &[77, 79, 80, -1]);

        assert_eq!(parse_colorcolumns(b"+1,-2", 0, &mut out), Ok(0));
        assert_eq!(parse_colorcolumns(b"80,", 0, &mut out), Err(()));
        assert_eq!(parse_colorcolumns(b"+", 80, &mut out), Err(()));
        assert_eq!(parse_colorcolumns(b"abc", 80, &mut out), Err(()));
    }

    #[test]
    fn foldcolumn_width_and_overflow_skipcol_compute_correctly() {
        assert_eq!(parse_foldcolumn_width(b"3", || 9), 3);
        assert_eq!(parse_foldcolumn_width(b"auto", || 5), 1);
        assert_eq!(parse_foldcolumn_width(b"auto", || 0), 0);
        assert_eq!(parse_foldcolumn_width(b"auto:4", || 2), 2);
        assert_eq!(parse_foldcolumn_width(b"auto:4", || 7), 4);

        assert_eq!(compute_overflow_skipcol(3, 5, 80, 76), (3, 0));
        assert_eq!(compute_overflow_skipcol(5, 5, 80, 76), (4, 80));
        assert_eq!(compute_overflow_skipcol(7, 5, 80, 76), (4, 80 + 76 + 76));
    }

    #[test]
    fn format_cmd_with_count_and_float_comp_pos_work() {
        let mut buf = [0xffu8; 12];
        let n = format_cmd_with_count_into(b"win", &mut buf, 42);
        assert_eq!(&buf[..n + 1], b"win42\0");

        let mut small = [0xffu8; 5];
        let n = format_cmd_with_count_into(b"win", &mut small, 42);
        assert_eq!(&small[..n + 1], b"win4\0");

        let n = format_cmd_with_count_into(b"win", &mut buf, 0);
        assert_eq!(&buf[..n + 1], b"win\0");

        assert_eq!(
            compute_float_comp_pos(FloatCompInput {
                row: 10,
                col: 20,
                height: 4,
                width: 10,
                grid_row: 0,
                grid_col: 0,
                screen_rows: 24,
                screen_cols: 80,
                above: 1,
                east: true,
                south: true,
                fixed: false,
            }),
            (6, 10)
        );
        // Fixed non-east float is not clamped horizontally.
        assert_eq!(
            compute_float_comp_pos(FloatCompInput {
                row: 30,
                col: 75,
                height: 4,
                width: 10,
                grid_row: 0,
                grid_col: 0,
                screen_rows: 24,
                screen_cols: 80,
                above: 1,
                east: false,
                south: false,
                fixed: true,
            }),
            (19, 75)
        );
    }

    #[test]
    fn status_drag_room_and_float_relative_row_offset_work() {
        assert_eq!(compute_status_drag_down_base_room(24, 20, true, 1, 1, 1), 2);
        assert_eq!(
            compute_status_drag_down_base_room(24, 20, false, 1, 1, 1),
            3
        );
        assert_eq!(compute_status_drag_down_base_room(24, 23, true, 2, 1, 1), 0);

        assert_eq!(
            compute_float_relative_row_offset(super::super::RELATIVE_LASTSTATUS, 24, 1, 1, 1),
            22.0
        );
        assert_eq!(
            compute_float_relative_row_offset(super::super::RELATIVE_TABLINE, 24, 1, 1, 2),
            2.0
        );
        assert_eq!(compute_float_relative_row_offset(0, 24, 1, 1, 2), 0.0);
    }

    #[test]
    fn desired_winbar_height_handles_floating_local_and_global() {
        use super::{clamp_lnum_for_lines, desired_winbar_height};
        assert_eq!(desired_winbar_height(true, true, false), 1);
        assert_eq!(desired_winbar_height(true, false, true), 0);
        assert_eq!(desired_winbar_height(false, false, true), 1);
        assert_eq!(desired_winbar_height(false, true, false), 1);
        assert_eq!(desired_winbar_height(false, false, false), 0);

        assert_eq!(clamp_lnum_for_lines(5, 10), (5, false));
        assert_eq!(clamp_lnum_for_lines(10, 10), (10, false));
        assert_eq!(clamp_lnum_for_lines(15, 10), (10, true));

        assert_eq!(
            super::tabpage_enter_flags(false, false),
            super::super::ENTER_INVALID
        );
        assert_eq!(
            super::tabpage_enter_flags(true, false),
            super::super::ENTER_INVALID | crate::value::window::ENTER_AUTOCMD
        );
        assert_eq!(
            super::tabpage_enter_flags(true, true),
            super::super::ENTER_INVALID
                | crate::value::window::ENTER_AUTOCMD
                | crate::value::window::LEAVE_AUTOCMD
        );
    }

    #[test]
    fn viewport_delta_plan_and_event_bottom_cover_scroll_cases() {
        use super::{
            ViewportDeltaInput, ViewportDeltaPlan, ViewportHeightSpan,
            compute_viewport_event_bottom, plan_viewport_delta,
        };

        // Unchanged topline/skipcol with topfill change only.
        assert_eq!(
            plan_viewport_delta(ViewportDeltaInput {
                line_count: 100,
                top: 10,
                bottom: 30,
                skip: 0,
                fill: 1,
                last_top: 10,
                last_bottom: 30,
                last_fill: 3,
                last_skip: 0,
            }),
            ViewportDeltaPlan {
                base_delta: 2,
                height_span: None,
            }
        );

        // Scroll down overlapping.
        assert_eq!(
            plan_viewport_delta(ViewportDeltaInput {
                line_count: 100,
                top: 15,
                bottom: 35,
                skip: 0,
                fill: 0,
                last_top: 10,
                last_bottom: 30,
                last_fill: 0,
                last_skip: 0,
            }),
            ViewportDeltaPlan {
                base_delta: 0,
                height_span: Some(ViewportHeightSpan {
                    sign: 1,
                    start_line: 10,
                    start_col: 0,
                    end_line: 15,
                    end_col: 0,
                }),
            }
        );

        // Disjoint jump up (bottom < last_top) clamps end to bottom and subtracts gap.
        assert_eq!(
            plan_viewport_delta(ViewportDeltaInput {
                line_count: 100,
                top: 1,
                bottom: 20,
                skip: 0,
                fill: 0,
                last_top: 50,
                last_bottom: 70,
                last_fill: 0,
                last_skip: 4,
            }),
            ViewportDeltaPlan {
                base_delta: -30,
                height_span: Some(ViewportHeightSpan {
                    sign: -1,
                    start_line: 1,
                    start_col: 0,
                    end_line: 20,
                    end_col: 0,
                }),
            }
        );

        // last_top > line_count clamps last_top and zeroes last_fill.
        assert_eq!(
            plan_viewport_delta(ViewportDeltaInput {
                line_count: 20,
                top: 20,
                bottom: 21,
                skip: 0,
                fill: 0,
                last_top: 25,
                last_bottom: 30,
                last_fill: 2,
                last_skip: 0,
            }),
            ViewportDeltaPlan {
                base_delta: -5,
                height_span: Some(ViewportHeightSpan {
                    sign: -1,
                    start_line: 20,
                    start_col: 0,
                    end_line: 20,
                    end_col: i64::from(i32::MAX),
                }),
            }
        );

        assert_eq!(compute_viewport_event_bottom(21, 20, 0), 20);
        assert_eq!(compute_viewport_event_bottom(21, 20, 2), 21);
        assert_eq!(compute_viewport_event_bottom(15, 20, 0), 15);
    }

    #[test]
    fn fix_cursor_target_and_leaf_frame_resize_invariants() {
        // Inside visible band -> no adjustment.
        assert_eq!(compute_fix_cursor_target(10, 5, 15, 21, 100, 1, 4, 20), 0);
        // Past bottom and not at EOF -> clamp to bottom.
        assert_eq!(compute_fix_cursor_target(18, 5, 15, 21, 100, 1, 4, 20), 15);
        // Past bottom but at EOF (botline - buf_lines == 1) -> no adjustment.
        assert_eq!(compute_fix_cursor_target(18, 5, 15, 21, 20, 1, 4, 20), 0);
        // Above top and topline > 1 -> clamp to top (or bottom if scrolloff == height / 2).
        assert_eq!(compute_fix_cursor_target(3, 5, 15, 21, 100, 2, 4, 20), 5);
        assert_eq!(compute_fix_cursor_target(3, 5, 15, 21, 100, 2, 10, 20), 15);
        // Above top but topline == 1 -> no adjustment.
        assert_eq!(compute_fix_cursor_target(3, 5, 15, 21, 100, 1, 4, 20), 0);

        assert!(!leaf_frame_needs_resize(24, 80, 0, 0, 24, 80, 0, 0));
        assert!(leaf_frame_needs_resize(23, 80, 0, 0, 24, 80, 0, 0));
        assert!(leaf_frame_needs_resize(24, 79, 0, 0, 24, 80, 0, 0));
        assert!(leaf_frame_needs_resize(24, 80, 1, 0, 24, 80, 0, 0));
        assert!(leaf_frame_needs_resize(24, 80, 0, 1, 24, 80, 0, 0));
    }
}
