//! Frame resizing and separator allocation preserve the editor's traversal order.
use super::*;
use super::{
    reovim_clear_snapshot as clear_snapshot, reovim_switch_win_noblock as switch_win_noblock,
};
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use reovim_base::typed_refs::{
    FieldOffset, FrameLayout, FrameRef, LiveFrame, LiveTabpageMut, LiveWindow, LiveWindowMut,
    ScreenGridTag, TabpageRef, WinConfigTag, WindowRef, WindowTag,
};

/// Typed field offset for reading the embedded `Config` struct inside a live `win_T`.
const WIN_CONFIG_TYPED: FieldOffset<WindowTag, crate::value::abi_types::Config> =
    FieldOffset::new(reovim_base::typed_refs::win::CONFIG.offset());

/// Safe wrapper over `reovim_window_redraw_level` accepting an optional live window.
#[inline]
fn redraw_level_live(win: Option<LiveWindow<'_>>, level: i32) {
    // SAFETY: `win` is `None` (redraw all) or a live `win_T` on the editor main thread.
    unsafe {
        crate::value::window::eval_retired::reovim_window_redraw_level(
            win.map_or(ptr::null_mut(), LiveWindow::as_ptr),
            level,
        );
    }
}

/// Safe intrusive frame-list helper appending `fr` immediately after `after`.
fn frame_append_live(after: &mut LiveFrameMut<'_>, fr: &mut LiveFrameMut<'_>) {
    use reovim_base::typed_refs::frame;
    let next_ref = after.as_ref().next().map(LiveFrame::raw);
    let fr_ref = fr.raw();
    fr.set_next(next_ref);
    after.set_next(Some(fr_ref));
    if let Some(mut next_mut) = fr.linked_mut::<FrameTag>(frame::NEXT) {
        next_mut.set_prev(Some(fr_ref));
    }
    fr.set_prev(Some(after.raw()));
}

/// Safe intrusive frame-list helper inserting `fr` immediately before `before`.
fn frame_insert_live(before: &mut LiveFrameMut<'_>, fr: &mut LiveFrameMut<'_>) {
    use reovim_base::typed_refs::frame;
    let prev_ref = before.as_ref().prev().map(LiveFrame::raw);
    let fr_ref = fr.raw();
    fr.set_next(Some(before.raw()));
    fr.set_prev(prev_ref);
    before.set_prev(Some(fr_ref));
    if let Some(mut prev_mut) = fr.linked_mut::<FrameTag>(frame::PREV) {
        prev_mut.set_next(Some(fr_ref));
    } else if let Some(mut parent_mut) = fr.linked_mut::<FrameTag>(frame::PARENT) {
        parent_mut.set_child(Some(fr_ref));
    }
}

/// Safe intrusive frame-list helper unlinking `fr` from its siblings and parent.
fn frame_remove_live(fr: &mut LiveFrameMut<'_>) {
    use reovim_base::typed_refs::frame;
    let prev_ref = fr.as_ref().prev().map(LiveFrame::raw);
    let next_ref = fr.as_ref().next().map(LiveFrame::raw);
    if let Some(mut prev_mut) = fr.linked_mut::<FrameTag>(frame::PREV) {
        prev_mut.set_next(next_ref);
    } else if let Some(mut parent_mut) = fr.linked_mut::<FrameTag>(frame::PARENT) {
        parent_mut.set_child(next_ref);
    }
    if let Some(mut next_mut) = fr.linked_mut::<FrameTag>(frame::NEXT) {
        next_mut.set_prev(prev_ref);
    }
}

/// Opaque ABI-aligned slot types for inline/heap C arrays (`taggy_T`, `frame_T`, `aucmd_win_T`).
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct RawTagEntry([u8; super::TAG_SIZE]);

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct RawFrame([u8; super::FRAME_SIZE]);

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct RawAucmdWin([u8; super::AUCMD_SIZE]);

/// Pure Safe Rust encoder for `win_size_save` snapshots:
/// writes `[header_rows, w0, h0, w1, h1, ...]` into `out` and returns the slot count written.
fn encode_win_sizes(
    header_rows: i32,
    dims: impl IntoIterator<Item = (i32, i32)>,
    out: &mut [i32],
) -> usize {
    let Some((header, rest)) = out.split_first_mut() else {
        return 0;
    };
    *header = header_rows;
    let mut written = 1usize;
    let (pairs, _) = rest.as_chunks_mut::<2>();
    for ((width, height), pair) in dims.into_iter().zip(pairs.iter_mut()) {
        *pair = [width, height];
        written += 2;
    }
    written
}

/// Pure Safe Rust validator & decoder for `win_size_restore` snapshots.
/// Returns `(width, height)` pairs when both the window count and available row count match.
fn decode_win_sizes(
    data: &[i32],
    expected_windows: usize,
    expected_rows: i64,
) -> Option<impl Iterator<Item = (i32, i32)> + '_> {
    let (&header, rest) = data.split_first()?;
    if rest.len() != expected_windows.checked_mul(2)? || i64::from(header) != expected_rows {
        return None;
    }
    let (pairs, _) = rest.as_chunks::<2>();
    Some(pairs.iter().map(|&[w, h]| (w, h)))
}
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
fn frame_set_size<const HEIGHT: bool>(live_fr: &mut LiveFrameMut<'_>, mut size: i32) {
    use reovim_base::typed_refs::{frame, win};
    let height = HEIGHT;
    let size_field = if height { frame::HEIGHT } else { frame::WIDTH };
    let fix_field = if height {
        win::FIXHEIGHT
    } else {
        win::FIXWIDTH
    };
    let fr_raw = live_fr.raw();
    if live_fr.read(size_field) == size {
        return;
    }
    let Some(parent_ro) = live_fr.as_ref().parent() else {
        if height && size > 0 {
            super::frame_new_height_live(live_fr, size, false, false, true);
        }
        return;
    };
    if parent_ro.read(frame::LAYOUT) == if height { 1 } else { 2 } {
        size = size.max(frame_minimum_live::<HEIGHT>(parent_ro, None));
        if let Some(mut parent) = live_fr.linked_mut::<FrameTag>(frame::PARENT) {
            frame_set_size::<HEIGHT>(&mut parent, size);
        }
        return;
    }
    let (mut room, mut reserved, mut command_room) = (0, 0, 0);
    for run in 1..=2 {
        let Some(parent_ro) = live_fr.as_ref().parent() else {
            return;
        };
        room = 0;
        reserved = 0;
        let mut child = parent_ro.child();
        while let Some(c) = child {
            let actual = c.read(size_field);
            if c.raw() != fr_raw && c.win().is_some_and(|w| w.read(fix_field) != 0) {
                reserved += actual;
            }
            room += actual;
            if c.raw() != fr_raw {
                room -= frame_minimum_live::<HEIGHT>(c, None);
            }
            child = c.next();
        }
        if height {
            command_room = if live_fr.read(frame::WIDTH) != super::host::columns_val() {
                0
            } else {
                let bottom = super::lastwin_nofloating_live(None).map_or(0, |w| {
                    w.read(win::ROW)
                        + w.read(win::HEIGHT)
                        + w.read(win::HSEP)
                        + w.read(win::STATUS_HEIGHT)
                });
                (i64::from(super::host::rows_val())
                    - super::host::command_height_val()
                    - i64::from(global_stl_height())
                    - i64::from(bottom))
                .max(0) as i32
            };
        }
        if size <= room + command_room {
            break;
        }
        if run == 2
            || (height && live_fr.read(frame::WIDTH) == super::host::columns_val())
            || (!height && i64::from(live_fr.read(frame::HEIGHT)) >= rows_available())
        {
            size = room + command_room;
            break;
        }
        let minimum = if height {
            super::host::min_height_val()
        } else {
            super::host::min_width_val()
        };
        let parent_target =
            size + frame_minimum_live::<HEIGHT>(
                parent_ro,
                WindowRef::from_raw(usize::MAX as *mut c_void),
            ) - minimum as i32
                - 1;
        if let Some(mut parent) = live_fr.linked_mut::<FrameTag>(frame::PARENT) {
            frame_set_size::<HEIGHT>(&mut parent, parent_target);
        }
    }
    let mut take = size - live_fr.read(size_field);
    if size > room + command_room - reserved {
        reserved = room + command_room - size;
    }
    if take < 0
        && if height {
            room - live_fr.read(size_field) <= reserved
        } else {
            room - live_fr.read(size_field) < reserved
        }
    {
        reserved = 0;
    }
    if height && take > 0 && command_room > 0 {
        command_room = command_room.min(take);
        take -= command_room;
        if let Some(mut top) = super::host::topframe_live_mut() {
            let h = top.read(frame::HEIGHT);
            top.set_height(h + command_room);
        }
    }
    if height {
        super::frame_new_height_live(live_fr, size, false, false, true);
    } else {
        super::frame_new_width_live(live_fr, size, false, false);
    }
    for run in 0..2 {
        let link = if run == 0 { frame::NEXT } else { frame::PREV };
        let mut child = live_fr.linked_mut::<FrameTag>(link);
        while let Some(mut c) = child
            && take != 0
        {
            let minimum = frame_minimum_live::<HEIGHT>(c.as_ref(), None);
            let actual = c.read(size_field);
            let resized =
                if reserved > 0 && c.as_ref().win().is_some_and(|w| w.read(fix_field) != 0) {
                    if reserved >= actual {
                        reserved -= actual;
                        None
                    } else {
                        if actual - reserved > take {
                            reserved = actual - take;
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
                    super::frame_new_height_live(&mut c, target, false, false, true);
                } else {
                    super::frame_new_width_live(&mut c, target, false, false);
                }
            }
            child = c.into_linked_mut::<FrameTag>(link);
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

fn win_setheight_win_live(height: i32, live_win: &mut LiveWindowMut<'_>) {
    use reovim_base::typed_refs::win as wf;
    let is_current = super::host::curwin_live().is_some_and(|cw| cw.raw() == live_win.raw());
    let height = clamp_win_height(
        height,
        is_current,
        super::host::min_height_val(),
        live_win.as_ref().bar_height(),
    );
    if live_win.as_ref().is_floating() {
        live_win.write(wf::CONFIG_HEIGHT, height.max(1));
        let cfg = live_win.read(WIN_CONFIG_TYPED);
        configure_float_copy_live(live_win, &cfg);
        redraw_level_live(Some(live_win.as_ref()), super::UPDATE_VALID);
    } else {
        let target_height = frame_outer_height(
            height,
            live_win.as_ref().hsep(),
            live_win.as_ref().status_height(),
        );
        if let Some(mut fr) = live_win.linked_mut::<FrameTag>(wf::FRAME) {
            frame_set_size::<true>(&mut fr, target_height);
            win_comp_pos();
            win_fix_scroll(true);
            super::host::redraw_live(None);
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
    }
}
fn win_setheight_win(height: i32, live_win: Option<LiveWindowMut<'_>>) {
    if let Some(mut live_win) = live_win {
        win_setheight_win_live(height, &mut live_win);
    }
}
export!(i32_live_win_mut reovim_win_setheight_win, win_setheight_win);
fn win_setwidth_win_live(width: i32, live_win: &mut LiveWindowMut<'_>) {
    use reovim_base::typed_refs::win as wf;
    let is_current = super::host::curwin_live().is_some_and(|cw| cw.raw() == live_win.raw());
    let width = clamp_win_width(width, is_current, super::host::min_width_val());
    if live_win.as_ref().is_floating() {
        live_win.write(wf::CONFIG_WIDTH, width);
        let cfg = live_win.read(WIN_CONFIG_TYPED);
        configure_float_copy_live(live_win, &cfg);
        super::host::redraw_live(Some(live_win.as_ref()));
    } else {
        let target_width = frame_outer_width(width, live_win.as_ref().vsep());
        if let Some(mut fr) = live_win.linked_mut::<FrameTag>(wf::FRAME) {
            frame_set_size::<false>(&mut fr, target_width);
            win_comp_pos();
            super::host::redraw_live(None);
        }
    }
}
fn win_setwidth_win(width: i32, live_win: Option<LiveWindowMut<'_>>) {
    if let Some(mut live_win) = live_win {
        win_setwidth_win_live(width, &mut live_win);
    }
}
export!(i32_live_win_mut reovim_win_setwidth_win, win_setwidth_win);
pub(super) fn win_drag_status_line(dragwin: Option<LiveWindow<'_>>, mut offset: i32) {
    use reovim_base::typed_refs::frame;
    let Some(drag) = dragwin else {
        return;
    };
    let Some(mut fr) = drag.frame() else {
        return;
    };
    // SAFETY: `drag` is a live `win_T` with initialized frame hierarchy on the main thread.
    unsafe {
        let topframe = super::host::topframe_live();
        let mut current = fr;
        if Some(fr) != topframe {
            fr = fr.parent().expect("parent frame");
            if fr.read(frame::LAYOUT) != 2 {
                current = fr;
                if Some(fr) != topframe {
                    fr = fr.parent().expect("parent frame");
                }
            }
        }
        while Some(current) != topframe && current.next().is_none() {
            if Some(fr) != topframe {
                fr = fr.parent().expect("parent frame");
            }
            current = fr;
            if Some(fr) != topframe {
                fr = fr.parent().expect("parent frame");
            }
        }
        let up = offset < 0;
        let mut room;
        let grow_target = if up {
            offset = -offset;
            if fr == current {
                room = fr.read(frame::HEIGHT) - frame_minimum_live::<true>(fr, None);
            } else {
                room = 0;
                let mut cur = fr.child();
                while let Some(c) = cur {
                    room += c.read(frame::HEIGHT) - frame_minimum_live::<true>(c, None);
                    if c == current {
                        break;
                    }
                    cur = c.next();
                }
            }
            current.next()
        } else {
            room = compute_status_drag_down_base_room(
                super::host::rows_val(),
                *super::host::cmdline_row(),
                current.next().is_some(),
                super::host::command_height_val() as i32,
                global_stl_height(),
                retired::reovim_window_min_ch().load(core::sync::atomic::Ordering::Relaxed),
            );
            let mut cur = current.next();
            while let Some(c) = cur {
                room += c.read(frame::HEIGHT) - frame_minimum_live::<true>(c, None);
                cur = c.next();
            }
            Some(current)
        };
        offset = offset.min(room);
        if offset <= 0 {
            return;
        }
        if let Some(target) = grow_target
            && let Some(mut target_mut) = LiveFrameMut::from_raw(target.as_ptr())
        {
            super::frame_new_height_live(
                &mut target_mut,
                target.read(frame::HEIGHT) + offset,
                up,
                false,
                true,
            );
        }
        let mut shrink_cur = if up { Some(current) } else { current.next() };
        while let Some(c) = shrink_cur
            && offset > 0
        {
            let min = frame_minimum_live::<true>(c, None);
            let actual = c.read(frame::HEIGHT);
            if let Some(mut c_mut) = LiveFrameMut::from_raw(c.as_ptr()) {
                if actual - offset <= min {
                    offset -= actual - min;
                    super::frame_new_height_live(&mut c_mut, min, !up, false, true);
                } else {
                    super::frame_new_height_live(&mut c_mut, actual - offset, !up, false, true);
                    break;
                }
            }
            shrink_cur = if up { c.prev() } else { c.next() };
        }
        win_comp_pos();
        win_fix_scroll(true);
        redraw_level_live(None, super::UPDATE_SOME);
        super::host::showmode();
    }
}
export!(live_win reovim_win_drag_status_line,win_drag_status_line,(offset:i32)->());
pub(super) fn win_drag_vsep_line(dragwin: Option<LiveWindow<'_>>, mut offset: i32) {
    use reovim_base::typed_refs::frame;
    let Some(drag) = dragwin else {
        return;
    };
    let Some(mut fr) = drag.frame() else {
        return;
    };
    let topframe = super::host::topframe_live();
    if Some(fr) == topframe {
        return;
    }
    let mut current = fr;
    fr = fr.parent().expect("parent frame");
    if fr.read(frame::LAYOUT) != 1 {
        if Some(fr) == topframe {
            return;
        }
        current = fr;
        fr = fr.parent().expect("parent frame");
    }
    while current.next().is_none() {
        if Some(fr) == topframe {
            break;
        }
        current = fr;
        fr = fr.parent().expect("parent frame");
        if Some(fr) != topframe {
            current = fr;
            fr = fr.parent().expect("parent frame");
        }
    }
    let left = offset < 0;
    let mut room = 0;
    let grow_target = if left {
        offset = -offset;
        let mut cur = fr.child();
        while let Some(c) = cur {
            room += c.read(frame::WIDTH) - frame_minimum_live::<false>(c, None);
            if c == current {
                break;
            }
            cur = c.next();
        }
        current.next()
    } else {
        let mut cur = current.next();
        while let Some(c) = cur {
            room += c.read(frame::WIDTH) - frame_minimum_live::<false>(c, None);
            cur = c.next();
        }
        Some(current)
    };
    offset = offset.min(room);
    let Some(target) = grow_target else {
        return;
    };
    if offset <= 0 {
        return;
    }
    // SAFETY: `target` and siblings in `drag`'s frame hierarchy are live writable `frame_T`s on the main thread.
    unsafe {
        if let Some(mut target_mut) = LiveFrameMut::from_raw(target.as_ptr()) {
            super::frame_new_width_live(
                &mut target_mut,
                target.read(frame::WIDTH) + offset,
                left,
                false,
            );
        }
        let mut shrink_cur = if left { Some(current) } else { current.next() };
        while let Some(c) = shrink_cur
            && offset > 0
        {
            let min = frame_minimum_live::<false>(c, None);
            let actual = c.read(frame::WIDTH);
            if let Some(mut c_mut) = LiveFrameMut::from_raw(c.as_ptr()) {
                if actual - offset <= min {
                    offset -= actual - min;
                    super::frame_new_width_live(&mut c_mut, min, !left, false);
                } else {
                    super::frame_new_width_live(&mut c_mut, actual - offset, !left, false);
                    break;
                }
            }
            shrink_cur = if left { c.prev() } else { c.next() };
        }
    }
    win_comp_pos();
    super::host::redraw_live(None);
}
export!(live_win reovim_win_drag_vsep_line,win_drag_vsep_line,(offset:i32)->());
fn clear_clicks_live(live_wp: &mut LiveWindowMut<'_>, bar: bool) {
    use reovim_base::typed_refs::win;
    let (off, len) = if bar {
        (win::BAR_CLICK, win::BAR_CLICK_SIZE)
    } else {
        (win::STATUS_CLICK, win::STATUS_CLICK_SIZE)
    };
    let items = live_wp.read(off);
    let count = live_wp.read(len);
    // SAFETY: `items` is null or an owned `stlclickdefs_T` array of `count` elements on the main thread.
    unsafe {
        super::host::clear_click(items.cast(), count);
        crate::allocation::xfree(items);
    }
    live_wp.write(len, 0);
    live_wp.write(off, ptr::null_mut());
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

fn win_remove_status_line_live(live_win: &mut LiveWindowMut<'_>, separator: bool) {
    let new_height = remove_status_line_live(live_win, separator);
    if let Some(height) = new_height {
        win_new_height_live(live_win, height);
    }
    super::host::comp_col();
    clear_clicks_live(live_win, false);
}
/// Pure Safe Rust upward traversal from `live_fr` to find an ancestor or sibling frame
/// that has room above its minimum height to shrink vertically.
fn step_horizontally_resizable_frame_mut<'a>(
    live_fr: &'a mut LiveFrameMut<'_>,
    topframe: Option<FrameRef>,
) -> Option<LiveFrameMut<'a>> {
    use reovim_base::typed_refs::frame;
    if Some(live_fr.raw()) == topframe {
        return None;
    }
    let parent_is_col = live_fr
        .as_ref()
        .parent()
        .is_some_and(|p| p.layout() == Some(FrameLayout::Col));
    let mut cur = if parent_is_col && live_fr.as_ref().prev().is_some() {
        live_fr.linked_mut::<FrameTag>(frame::PREV)?
    } else {
        live_fr.linked_mut::<FrameTag>(frame::PARENT)?
    };
    while cur.as_ref().height() <= frame_minimum_live::<true>(cur.as_ref(), None) {
        if Some(cur.raw()) == topframe {
            return None;
        }
        let cur_parent_col = cur
            .as_ref()
            .parent()
            .is_some_and(|p| p.layout() == Some(FrameLayout::Col));
        cur = if cur_parent_col && cur.as_ref().prev().is_some() {
            cur.into_linked_mut::<FrameTag>(frame::PREV)?
        } else {
            cur.into_linked_mut::<FrameTag>(frame::PARENT)?
        };
    }
    Some(cur)
}

/// Shrinks the nearest horizontally-resizable ancestor or sibling frame by 1 row.
fn shrink_horizontally_resizable_frame_mut(live_fr: &mut LiveFrameMut<'_>) -> bool {
    let topframe = super::host::topframe_live().map(|f| f.raw());
    let Some(mut target_mut) = step_horizontally_resizable_frame_mut(live_fr, topframe) else {
        super::host::error(5, "");
        return false;
    };
    let target_height = target_mut.as_ref().height() - 1;
    frame_new_height_live(&mut target_mut, target_height, false, false, false);
    true
}

fn resize_frame_for_status_live(live_fr: &mut LiveFrameMut<'_>) -> bool {
    if live_fr.as_ref().height() <= frame_minimum_live::<true>(live_fr.as_ref(), None) {
        if !shrink_horizontally_resizable_frame_mut(live_fr) {
            return false;
        }
        if let Some(mut live_wp) = live_fr.win_mut() {
            frame_fix_height_live(&mut live_wp);
        }
        win_comp_pos();
    } else if let Some(mut live_wp) = live_fr.win_mut() {
        let h = live_wp.as_ref().height() - 1;
        win_new_height_live(&mut live_wp, h);
    }
    true
}

export!(live_frame_mut_bool reovim_resize_frame_for_status, resize_frame_for_status_live);

fn resize_frame_for_winbar_live(live_fr: &mut LiveFrameMut<'_>) -> bool {
    if live_fr.as_ref().win().is_none() {
        return false;
    }
    if live_fr.as_ref().height() > frame_minimum_live::<true>(live_fr.as_ref(), None) {
        super::host::error(5, "");
        return false;
    }
    if !shrink_horizontally_resizable_frame_mut(live_fr) {
        return false;
    }
    if let Some(mut live_wp) = live_fr.win_mut() {
        let h = live_wp.as_ref().height() + 1;
        win_new_height_live(&mut live_wp, h);
        frame_fix_height_live(&mut live_wp);
    }
    win_comp_pos();
    true
}

export!(live_frame_mut_bool reovim_resize_frame_for_winbar, resize_frame_for_winbar_live);
/// Pure Safe Rust winbar height decision for a window.
#[inline]
fn desired_winbar_height(is_floating: bool, has_local: bool, has_global: bool) -> i32 {
    i32::from(if is_floating {
        has_local
    } else {
        has_global || has_local
    })
}

fn last_status_rec_live(live_fr: &mut LiveFrameMut<'_>, status: bool, global: bool) {
    if live_fr.as_ref().is_leaf() {
        let Some(mut live_wp) = live_fr.win_mut() else {
            return;
        };
        if is_bottom_win_live(live_wp.as_ref()) {
            let old = live_wp.as_ref().status_height();
            if old != 0 && (!status || global) {
                win_remove_status_line_live(&mut live_wp, false);
            } else if old == 0 && !global && status {
                live_wp.set_status_height(1);
                if !resize_frame_for_status_live(live_fr) {
                    return;
                }
                super::host::comp_col();
                let Some(mut wp) = live_fr.win_mut() else {
                    return;
                };
                let height = wp.as_ref().height();
                if (height - wp.read(reovim_base::typed_refs::win::PREV_HEIGHT)).abs() == 1 {
                    wp.write(reovim_base::typed_refs::win::PREV_HEIGHT, height);
                }
                return;
            }
            let height = live_wp.as_ref().height();
            if (height - live_wp.read(reovim_base::typed_refs::win::PREV_HEIGHT)).abs() == 1 {
                live_wp.write(reovim_base::typed_refs::win::PREV_HEIGHT, height);
            }
        } else if live_wp.as_ref().status_height() != 0 && global {
            win_remove_status_line_live(&mut live_wp, true);
        } else if live_wp.as_ref().status_height() == 0 && !global {
            live_wp.set_status_height(1);
            live_wp.set_hsep(0);
            super::host::comp_col();
        }
    } else {
        let mut child = live_fr.child_mut();
        while let Some(mut c) = child {
            last_status_rec_live(&mut c, status, global);
            child = c.into_next();
        }
    }
}

/// # Safety
/// `fr` must be null or a live writable `frame_T*` on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_last_status_rec(fr: *mut c_void, status: bool, global: bool) {
    // SAFETY: Caller passes null or a live writable `frame_T*` on the editor main thread.
    let Some(mut live_fr) = (unsafe { LiveFrameMut::from_raw(fr) }) else {
        return;
    };
    last_status_rec_live(&mut live_fr, status, global);
}

fn last_status(more: bool) {
    if let Some(mut top) = super::host::topframe_live_mut() {
        last_status_rec_live(&mut top, last_stl_height(more) > 0, global_stl_height() > 0);
    }
    win_float_anchor_laststatus();
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_last_status(more: bool) {
    last_status(more);
}
fn set_winbar_win_live(live_wp: &mut LiveWindowMut<'_>, room: bool, valid: bool) -> i32 {
    use reovim_base::typed_refs::win;
    let has_local = !live_wp.read_cstr_bytes(win::LOCALBAR).is_empty();
    let bar = desired_winbar_height(
        live_wp.as_ref().is_floating(),
        has_local,
        super::host::winbar_nonempty(),
    );
    if live_wp.as_ref().bar_height() != bar {
        if bar == 1 && live_wp.as_ref().view_height() <= 1 {
            if live_wp.as_ref().is_floating() {
                super::host::error(5, "");
                return super::NOTDONE;
            } else if !room
                || !live_wp
                    .linked_mut::<FrameTag>(reovim_base::typed_refs::win::FRAME)
                    .is_some_and(|mut f| resize_frame_for_winbar_live(&mut f))
            {
                return 0;
            }
        }
        live_wp.set_bar_height(bar);
        super::host::win_set_inner_size_live(live_wp, valid);
        if bar == 0 {
            clear_clicks_live(live_wp, true);
        }
    }
    1
}

/// # Safety
/// `wp` must be null or a live writable `win_T*` on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_set_winbar_win(wp: *mut c_void, room: bool, valid: bool) -> i32 {
    // SAFETY: Caller passes null or a live writable `win_T*` on the editor main thread.
    let Some(mut live_wp) = (unsafe { LiveWindowMut::from_raw(wp) }) else {
        return 0;
    };
    set_winbar_win_live(&mut live_wp, room, valid)
}

fn set_winbar(room: bool) {
    let mut cur = super::host::firstwin_live_mut();
    while let Some(mut wp) = cur {
        if set_winbar_win_live(&mut wp, room, true) == 0 {
            break;
        }
        cur = wp.into_next();
    }
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_set_winbar(room: bool) {
    set_winbar(room);
}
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

fn win_append(
    live_after: Option<LiveWindowMut<'_>>,
    live_wp: Option<LiveWindowMut<'_>>,
    mut live_tp: Option<LiveTabpageMut<'_>>,
) {
    let Some(live_wp) = live_wp else {
        return;
    };
    let wp_ref = live_wp.raw();
    // SAFETY: `live_after`/`live_wp`/`live_tp` are live pointers and window list globals are accessed on the main thread.
    unsafe {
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
export!(live_win_append reovim_win_append, win_append);
fn win_remove(live_wp: Option<&mut LiveWindowMut<'_>>, mut live_tp: Option<LiveTabpageMut<'_>>) {
    let Some(live_wp) = live_wp else {
        return;
    };
    let prev_ref = live_wp.as_ref().prev().map(|w| w.raw());
    let next_ref = live_wp.as_ref().next().map(|w| w.raw());
    // SAFETY: `live_wp` and `live_tp` are live editor objects on the main thread.
    unsafe {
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
/// # Safety
/// Borrowed editor objects satisfy the pinned C contract.
pub unsafe extern "C" fn reovim_win_remove(wp: *mut c_void, tp: *mut c_void) {
    // SAFETY: Caller guarantees `wp` and `tp` are null or live pointers on the main thread.
    let (mut live_wp, live_tp) =
        unsafe { (LiveWindowMut::from_raw(wp), LiveTabpageMut::from_raw(tp)) };
    win_remove(live_wp.as_mut(), live_tp);
}
fn frame_flatten(live_fr: Option<LiveFrame<'_>>) {
    let Some(live_fr) = live_fr else {
        return;
    };
    if live_fr.next().is_some() || live_fr.prev().is_some() {
        return;
    }
    let Some(parent_live) = live_fr.parent() else {
        return;
    };
    let fr = live_fr.as_ptr();
    // SAFETY: `live_fr` and its parent/child links belong to the live frame tree on the main thread.
    unsafe {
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
        if let Some(mut top) = super::host::topframe_live_mut()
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
            if let Some(mut top) = super::host::topframe_live_mut()
                && top.as_ref().child().map(LiveFrame::raw) == Some(parent_ref)
            {
                top.set_child(Some(grand_ref));
            }
            crate::allocation::xfree(parent_ref.as_ptr());
        }
    }
}
export!(live_frame reovim_frame_flatten, frame_flatten, () -> ());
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

fn winframe_find_altwin(
    live_win: Option<LiveWindow<'_>>,
    direction: Option<&mut i32>,
    live_tab: Option<LiveTabpage<'_>>,
    alternate: Option<&mut *mut c_void>,
) -> *mut c_void {
    use reovim_base::typed_refs::{frame, win as wf};
    let Some(live_win) = live_win else {
        return ptr::null_mut();
    };
    if super::one_window_live(live_win, live_tab) {
        return ptr::null_mut();
    }
    let Some(closed) = live_win.frame() else {
        return ptr::null_mut();
    };
    let parent = closed.parent().expect("frame parent");
    let height = parent.read(frame::LAYOUT) == 2;
    let fixed = if height { wf::FIXHEIGHT } else { wf::FIXWIDTH };
    let mut target = win_altframe_from_live(live_win, live_tab);
    let mut window = target.and_then(frame2win_live);
    if target
        .and_then(LiveFrame::win)
        .is_some_and(|w| w.read(fixed) != 0)
    {
        let mut previous = closed.prev();
        let mut next = closed.next();
        while previous.is_some() || next.is_some() {
            if let Some(prev_fr) = previous {
                let reserved = if height {
                    fixed_frame_live::<true>(prev_fr)
                } else {
                    fixed_frame_live::<false>(prev_fr)
                };
                if !reserved {
                    target = Some(prev_fr);
                    window = frame2win_live(prev_fr);
                    break;
                }
                previous = prev_fr.prev();
            }
            if let Some(next_fr) = next {
                if let Some(candidate) = next_fr.win()
                    && candidate.read(fixed) == 0
                {
                    target = Some(next_fr);
                    window = Some(candidate);
                    break;
                }
                next = next_fr.next();
            }
        }
    }
    if let Some(dir) = direction {
        *dir = if height {
            i32::from(b'v')
        } else {
            i32::from(b'h')
        };
    }
    if let Some(alt) = alternate {
        *alt = target.map_or(ptr::null_mut(), LiveFrame::as_ptr);
    }
    window.map_or(ptr::null_mut(), LiveWindow::as_ptr)
}
export!(live_win_dir_tab reovim_winframe_find_altwin, winframe_find_altwin, out alternate);

fn winframe_remove(
    live_win: Option<LiveWindow<'_>>,
    mut direction: Option<&mut i32>,
    live_tab: Option<LiveTabpage<'_>>,
    unflattened: Option<&mut *mut c_void>,
) -> *mut c_void {
    use reovim_base::typed_refs::{LiveFrameMut, frame, win as wf};
    let Some(live_win) = live_win else {
        return ptr::null_mut();
    };
    let mut alternate = ptr::null_mut();
    let window = winframe_find_altwin(
        Some(live_win),
        direction.as_deref_mut(),
        live_tab,
        Some(&mut alternate),
    );
    if window.is_null() {
        return window;
    }
    // SAFETY: `live_win` and `alternate` are live frame-tree nodes on the editor main thread.
    unsafe {
        let closed = live_win.frame().expect("win frame");
        let parent = closed.parent().expect("frame parent");
        let lock = retired::reovim_window_frame_lock();
        lock.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let top_left = frame2win_live(parent).expect("parent top_left");
        let mut row = top_left.read(wf::ROW);
        let mut col = top_left.read(wf::COL);
        let previous = closed.prev();
        if live_win.read(wf::VSEP) == 0
            && parent.read(frame::LAYOUT) == 1
            && let Some(prev_fr) = previous
            && let Some(mut prev_mut) = LiveFrameMut::from_raw(prev_fr.as_ptr())
        {
            super::frame_set_vsep_live(&mut prev_mut, false);
        }
        if let Some(mut closed_mut) = LiveFrameMut::from_raw(closed.as_ptr()) {
            frame_remove_live(&mut closed_mut);
        }
        let next = closed.next().map_or(ptr::null_mut(), LiveFrame::as_ptr);
        let alt_fr = LiveFrame::from_raw(alternate).expect("alternate frame");
        if let Some(mut alt_mut) = LiveFrameMut::from_raw(alternate) {
            if direction.as_deref() == Some(&i32::from(b'v')) {
                super::frame_new_height_live(
                    &mut alt_mut,
                    alt_fr.read(frame::HEIGHT) + closed.read(frame::HEIGHT),
                    alternate == next,
                    false,
                    false,
                );
            } else {
                super::frame_new_width_live(
                    &mut alt_mut,
                    alt_fr.read(frame::WIDTH) + closed.read(frame::WIDTH),
                    alternate == next,
                    false,
                );
            }
        }
        if previous.is_none_or(|p| alternate != p.as_ptr())
            && let Some(mut live_parent) = LiveFrameMut::from_raw(parent.as_ptr())
        {
            frame_comp_pos_live(&mut live_parent, &mut row, &mut col);
        }
        if let Some(out) = unflattened {
            *out = alternate;
        } else {
            frame_flatten(LiveFrame::from_raw(alternate));
        }
        lock.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
        window
    }
}
export!(live_win_dir_tab reovim_winframe_remove, winframe_remove, out unflattened);

fn winframe_restore(
    live_win: Option<LiveWindow<'_>>,
    direction: i32,
    live_alt: Option<LiveFrame<'_>>,
) {
    use reovim_base::typed_refs::{LiveFrameMut, frame, win as wf};
    let Some(live_win) = live_win else {
        return;
    };
    let Some(fr) = live_win.frame() else {
        return;
    };
    let alternate = live_alt.map_or(ptr::null_mut(), LiveFrame::as_ptr);
    // SAFETY: `live_win` and `live_alt` are live frame-tree pointers on the editor main thread.
    unsafe {
        let previous = fr.prev();
        let next = fr.next();
        let parent = fr.parent().expect("frame parent");
        if let Some(mut fr_mut) = LiveFrameMut::from_raw(fr.as_ptr()) {
            if let Some(prev_fr) = previous
                && let Some(mut prev_mut) = LiveFrameMut::from_raw(prev_fr.as_ptr())
            {
                frame_append_live(&mut prev_mut, &mut fr_mut);
            } else if let Some(next_fr) = next
                && let Some(mut next_mut) = LiveFrameMut::from_raw(next_fr.as_ptr())
            {
                frame_insert_live(&mut next_mut, &mut fr_mut);
            }
        }
        let layout = parent.read(frame::LAYOUT);
        if live_win.read(wf::VSEP) == 0
            && layout == 1
            && let Some(prev_fr) = previous
            && let Some(mut prev_mut) = LiveFrameMut::from_raw(prev_fr.as_ptr())
        {
            super::frame_set_vsep_live(&mut prev_mut, true);
        }
        if layout == 2
            && let Some(prev_fr) = previous
        {
            let global = global_stl_height();
            if global == 0 && live_win.read(wf::STATUS_HEIGHT) == 0 {
                if let Some(mut live_prev) = LiveFrameMut::from_raw(prev_fr.as_ptr()) {
                    frame_add_edge_live(&mut live_prev, true);
                }
            } else if global > 0
                && live_win.read(wf::HSEP) == 0
                && let Some(mut live_prev) = LiveFrameMut::from_raw(prev_fr.as_ptr())
            {
                frame_add_edge_live(&mut live_prev, false);
            }
        }
        let next_ptr = next.map_or(ptr::null_mut(), LiveFrame::as_ptr);
        if let Some(alt_fr) = live_alt
            && let Some(mut alt_mut) = LiveFrameMut::from_raw(alternate)
        {
            if direction == i32::from(b'v') {
                super::frame_new_height_live(
                    &mut alt_mut,
                    alt_fr.read(frame::HEIGHT) - fr.read(frame::HEIGHT),
                    alternate == next_ptr,
                    false,
                    false,
                );
            } else if direction == i32::from(b'h') {
                super::frame_new_width_live(
                    &mut alt_mut,
                    alt_fr.read(frame::WIDTH) - fr.read(frame::WIDTH),
                    alternate == next_ptr,
                    false,
                );
            }
        }
        if previous.is_none_or(|p| alternate != p.as_ptr()) {
            let top_left = frame2win_live(parent).expect("parent top_left");
            let mut row = top_left.read(wf::ROW);
            let mut col = top_left.read(wf::COL);
            if let Some(mut live_parent) = LiveFrameMut::from_raw(parent.as_ptr()) {
                frame_comp_pos_live(&mut live_parent, &mut row, &mut col);
            }
        }
    }
}
export!(live_win_i32_frame reovim_winframe_restore, winframe_restore);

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
fn win_new_screen_rows() {
    if super::host::firstwin_live().is_none() {
        return;
    }
    let height = (rows_available() as i32)
        .max(super::host::topframe_live().map_or(0, |f| frame_minimum_live::<true>(f, None)));
    if let Some(mut tf) = super::host::topframe_live_mut() {
        frame_new_height_live(&mut tf, height, false, true, false);
    }
    if !super::host::topframe_live().is_some_and(|tf| frame_check_dimension_live(tf, height, true))
        && let Some(mut tf) = super::host::topframe_live_mut()
    {
        frame_new_height_live(&mut tf, height, false, false, false);
    }
    win_comp_pos();
    win_reconfig_floats();
    // SAFETY: Main-thread command row recalculation.
    unsafe {
        super::host::compute_cmdrow();
    }
    if !reovim_base::editor_globals::skip_win_fix_scroll() {
        win_fix_scroll(true);
    }
    if let Some(mut curtab) = super::host::curtab_live_mut() {
        curtab.write(
            reovim_base::typed_refs::tab::CH_USED,
            super::host::command_height_val(),
        );
    }
}
export!(safe reovim_win_new_screen_rows, win_new_screen_rows, () -> ());
fn win_new_screen_cols() {
    if super::host::firstwin_live().is_none() {
        return;
    }
    let cols = super::host::columns_val();
    if let Some(mut tf) = super::host::topframe_live_mut() {
        frame_new_width_live(&mut tf, cols, false, true);
    }
    if !super::host::topframe_live().is_some_and(|tf| frame_check_dimension_live(tf, cols, false))
        && let Some(mut tf) = super::host::topframe_live_mut()
    {
        frame_new_width_live(&mut tf, cols, false, false);
    }
    win_comp_pos();
    win_reconfig_floats();
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_win_new_screen_cols() {
    win_new_screen_cols();
}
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

fn tabpage_move(nr: i32) {
    use reovim_base::typed_refs::{LiveTabpage, tab};
    let Some(first) = super::host::firsttab_live() else {
        return;
    };
    if first.next().is_none() || reovim_base::editor_globals::tabpage_move_disallowed() != 0 {
        return;
    }
    let Some(cur) = super::host::curtab_live() else {
        return;
    };
    let Some((target, prev)) = find_tabpage_move_target(first, cur, nr) else {
        return;
    };
    let cur_next_ptr = cur.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let target_next_ptr = target.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    // SAFETY: Reorders live tabpages on the editor main thread.
    unsafe {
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
            cur_mut.write(tab::NEXT, target_next_ptr);
            target.raw().as_live_mut().write(tab::NEXT, cur.as_ptr());
        }
    }
    reovim_base::editor_globals::set_redraw_tabline(true);
}
export!(safe reovim_tabpage_move,tabpage_move,(nr:i32)->());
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

fn win_fdccol_count(live_win: Option<LiveWindow<'_>>) -> i32 {
    use reovim_base::typed_refs::win;
    let Some(live_win) = live_win else {
        return 0;
    };
    let bytes = live_win.read_cstr_bytes(win::FOLDCOLUMN);
    parse_foldcolumn_width(bytes, || {
        // SAFETY: `live_win` is a live `win_T` on the editor main thread.
        unsafe { super::host::deepest_nesting(live_win.as_ptr()) }
    })
}
export!(live_win reovim_win_fdccol_count,win_fdccol_count,()->i32);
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

fn make_win_info_dict(
    width: i32,
    height: i32,
    topline: i32,
    topfill: i32,
    leftcol: i32,
    skipcol: i32,
) -> *mut Dict {
    let Some(mut d) = DictMut::alloc_owned() else {
        return ptr::null_mut();
    };
    for (key, value) in [
        (b"width".as_slice(), width),
        (b"height".as_slice(), height),
        (b"topline".as_slice(), topline),
        (b"topfill".as_slice(), topfill),
        (b"leftcol".as_slice(), leftcol),
        (b"skipcol".as_slice(), skipcol),
    ] {
        d.add_number(key, i64::from(value));
    }
    d.into_raw()
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_make_win_info_dict(
    width: i32,
    height: i32,
    topline: i32,
    topfill: i32,
    leftcol: i32,
    skipcol: i32,
) -> *mut Dict {
    make_win_info_dict(width, height, topline, topfill, leftcol, skipcol)
}
fn check_window_scroll_resize(
    mut size_count: Option<&mut i32>,
    mut first_scroll: Option<&mut *mut c_void>,
    mut first_size: Option<&mut *mut c_void>,
    windows: *mut List,
    event: *mut Dict,
) {
    use reovim_base::typed_refs::{LiveWindowMut, win};
    // SAFETY: Iterates live windows on the editor main thread and updates optional `List`/`Dict` containers.
    unsafe {
        let fields = [
            (win::WIDTH, win::LAST_WIDTH),
            (win::HEIGHT, win::LAST_HEIGHT),
            (win::TOPLINE, win::LAST_TOPLINE),
            (win::TOPFILL, win::LAST_TOPFILL),
            (win::LEFTCOL, win::LAST_LEFTCOL),
            (win::SKIPCOL, win::LAST_SKIPCOL),
        ];
        let mut totals = [0i32; 6];
        let mut window = LiveWindowMut::from_raw(*super::host::first_win());
        while let Some(mut live_win) = window {
            let win_ptr = live_win.as_ptr();
            if live_win.as_ref().is_floating() && live_win.read(win::LAST_TOPLINE) == 0 {
                for (source, destination) in fields {
                    let val = live_win.read(source);
                    live_win.write(destination, val);
                }
                window = live_win.into_linked_mut(win::NEXT);
                continue;
            }
            let ignored_scroll =
                eval_retired::reovim_window_event_ignored(live_win.as_ref(), false);
            let size_changed = !eval_retired::reovim_window_event_ignored(live_win.as_ref(), true)
                && (live_win.read(win::LAST_WIDTH) != live_win.read(win::WIDTH)
                    || live_win.read(win::LAST_HEIGHT) != live_win.read(win::HEIGHT));
            if size_changed {
                if !windows.is_null() {
                    reovim_tv_list_append_number(windows, i64::from(live_win.read(win::HANDLE)));
                } else if let Some(count) = size_count.as_deref_mut() {
                    *count += 1;
                    if let Some(fs) = first_size.as_deref_mut()
                        && fs.is_null()
                    {
                        *fs = win_ptr;
                    }
                    if let Some(fsc) = first_scroll.as_deref_mut()
                        && fsc.is_null()
                        && !ignored_scroll
                    {
                        *fsc = win_ptr;
                    }
                }
            }
            let scroll_changed = !ignored_scroll
                && fields[2..]
                    .iter()
                    .any(|&(source, previous)| live_win.read(source) != live_win.read(previous));
            if scroll_changed
                && let Some(fsc) = first_scroll.as_deref_mut()
                && fsc.is_null()
            {
                *fsc = win_ptr;
            }
            if (size_changed || scroll_changed) && !event.is_null() {
                let delta = fields
                    .map(|(source, previous)| live_win.read(source) - live_win.read(previous));
                let dictionary =
                    make_win_info_dict(delta[0], delta[1], delta[2], delta[3], delta[4], delta[5]);
                if dictionary.is_null() {
                    break;
                }
                let key = WindowDecimal::new(i64::from(live_win.read(win::HANDLE)));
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
            window = live_win.into_linked_mut(win::NEXT);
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
export!(scroll_resize reovim_check_window_scroll_resize, check_window_scroll_resize);

fn win_size_save(array: Option<&mut GArray>) {
    let Some(array) = array else {
        return;
    };
    let count = win_count().max(0) as usize;
    let slots = count * 2 + 1;
    let header_rows = (rows_available() as i32) + global_stl_height() - last_stl_height(false);
    let array_ptr: *mut GArray = array;
    // SAFETY: `array` is a valid writable `GArray` grown to `slots` `i32` elements on the main thread.
    let out = unsafe {
        garray::reovim_ga_init(array_ptr, core::mem::size_of::<i32>() as i32, 1);
        garray::grow(array_ptr, slots as i32);
        core::slice::from_raw_parts_mut(array.data.cast::<i32>(), slots)
    };
    let dims = super::host::windows_live_iter().map(|w| (w.outer_width(), w.height()));
    array.len = encode_win_sizes(header_rows, dims, out) as i32;
}
export!(garray_mut reovim_win_size_save, win_size_save);
fn win_size_restore(array: Option<&mut GArray>) {
    use reovim_base::typed_refs::win;
    let Some(array) = array else {
        return;
    };
    let data_ptr = array.data.cast::<i32>();
    let Ok(len) = usize::try_from(array.len) else {
        return;
    };
    if data_ptr.is_null() || len == 0 {
        return;
    }
    // SAFETY: `array.data` holds `len` readable `i32` entries for the duration of this call.
    let data = unsafe { core::slice::from_raw_parts(data_ptr, len) };
    let expected_windows = win_count().max(0) as usize;
    let expected_rows = rows_available() + i64::from(global_stl_height() - last_stl_height(false));
    if decode_win_sizes(data, expected_windows, expected_rows).is_none() {
        return;
    }
    for _ in 0..2 {
        if let Some(pairs) = decode_win_sizes(data, expected_windows, expected_rows) {
            let mut cur = super::host::firstwin_live_mut();
            for (width, height) in pairs {
                let Some(mut live_w) = cur else {
                    break;
                };
                if !live_w.as_ref().is_floating() {
                    if let Some(mut fr) = live_w.linked_mut::<FrameTag>(win::FRAME) {
                        frame_set_size::<false>(&mut fr, width);
                    }
                    win_setheight_win_live(height, &mut live_w);
                }
                cur = live_w.into_next();
            }
        }
    }
    win_comp_pos();
}
export!(garray_mut reovim_win_size_restore, win_size_restore);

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

fn win_comp_scroll_mut(live_win: &mut LiveWindowMut<'_>) {
    use reovim_base::typed_refs::win;
    if win_comp_scroll_live(live_win) {
        live_win.write(win::SCROLL_SID, super::LAYOUT_SID);
        live_win.write(win::SCROLL_LNUM, 0);
    }
}
fn win_comp_scroll(live_win: Option<LiveWindowMut<'_>>) {
    if let Some(mut live_win) = live_win {
        win_comp_scroll_mut(&mut live_win);
    }
}
export!(live_win_mut reovim_win_comp_scroll,win_comp_scroll,()->());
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

fn scroll_to_fraction_live(live_win: &mut LiveWindowMut<'_>, previous_height: i32) {
    use reovim_base::typed_refs::win;
    let window = live_win.as_ptr();
    let is_curwin = super::host::curwin_live().is_some_and(|cw| cw.raw() == live_win.raw());
    // SAFETY: `live_win` is a live writable `win_T` on the editor main thread.
    unsafe {
        let height = live_win.read(win::VIEW_HEIGHT);
        let buf_lines = live_win.as_ref().buffer().map_or(0, |b| b.line_count());
        if height > 0
            && (live_win.read(win::SCROLLBIND) == 0 || is_curwin)
            && (height < buf_lines || live_win.read(win::TOPLINE) > 1)
        {
            let cursor = live_win.read(win::CURSOR);
            let mut line = cursor.line.max(1);
            let mut row = (live_win.read(win::FRACTION) * height - 1) / super::FRACTION_MULT;
            live_win.write(win::WROW, row);
            let mut line_size = crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win_col(
                window,
                line,
                cursor.col as isize,
            ) - 1;
            let mut screen_line = row - line_size;
            if screen_line >= 0 {
                let rows =
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win(window, line, false);
                let view_height = live_win.read(win::VIEW_HEIGHT);
                if screen_line > view_height - rows {
                    screen_line = view_height - rows;
                    row -= rows - line_size;
                    live_win.write(win::WROW, row);
                }
            }
            if screen_line < 0 {
                row = line_size;
                let view_height = live_win.read(win::VIEW_HEIGHT);
                let view_width = live_win.read(win::VIEW_WIDTH);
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
                live_win.write(win::WROW, row);
                if added_skipcol != 0 {
                    let skip = live_win.read(win::SKIPCOL);
                    live_win.write(win::SKIPCOL, skip + added_skipcol);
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
                        line_size =
                            i32::from(!super::host::conceal_line(live_win.as_ref(), line - 1));
                        screen_line -= 1;
                        break;
                    }
                    line -= 1;
                    line_size = if line == live_win.read(win::TOPLINE) {
                        crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win_nofill(
                            window, line, true,
                        ) + live_win.read(win::TOPFILL)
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
                    let wrow = live_win.read(win::WROW);
                    live_win.write(win::WROW, wrow - (line_size + screen_line));
                } else if screen_line > 0 {
                    line = 1;
                    let wrow = live_win.read(win::WROW);
                    live_win.write(win::WROW, wrow - screen_line);
                }
            }
            crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(window, line);
        }
        if is_curwin {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_curs_columns(window, i32::from(false));
        }
        if previous_height > 0 {
            let wrow = live_win.read(win::WROW);
            live_win.write(win::PREV_FRACTION_ROW, wrow);
        }
        redraw_level_live(Some(live_win.as_ref()), super::UPDATE_SOME);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(window);
    }
}
fn scroll_to_fraction(live_win: Option<LiveWindowMut<'_>>, previous_height: i32) {
    if let Some(mut live_win) = live_win {
        scroll_to_fraction_live(&mut live_win, previous_height);
    }
}
export!(live_win_mut reovim_scroll_to_fraction,scroll_to_fraction,(previous_height:i32)->());
fn win_set_inner_size(mut live_win: Option<LiveWindowMut<'_>>, valid_cursor: bool) {
    if let Some(ref mut live_win) = live_win {
        win_set_inner_size_ref(live_win, valid_cursor);
    }
}
pub(super) fn win_set_inner_size_ref(live_win: &mut LiveWindowMut<'_>, valid_cursor: bool) {
    use reovim_base::typed_refs::{buf, win};
    let window = live_win.as_ptr();
    // SAFETY: `live_win` is a live writable `win_T` on the editor main thread.
    unsafe {
        let mut width = live_win.read(win::WIDTH_REQUEST);
        if width == 0 {
            width = live_win.read(win::WIDTH);
        }
        let previous_height = live_win.read(win::VIEW_HEIGHT);
        let mut height = live_win.read(win::HEIGHT_REQUEST);
        if height == 0 {
            height = (live_win.read(win::HEIGHT) - live_win.read(win::BAR_HEIGHT)).max(0);
        }
        if height != previous_height {
            if height > 0 && valid_cursor {
                if window == *super::host::current_win()
                    && (**super::SPLIT_KEEP == b'c' || live_win.as_ref().is_floating())
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
                        *super::host::current_win(),
                    );
                }
                if live_win.read(win::VIEW_HEIGHT) != previous_height {
                    return;
                }
                if live_win.read(win::WROW) != live_win.read(win::PREV_FRACTION_ROW) {
                    set_fraction_live(live_win);
                }
            }
            live_win.write(win::VIEW_HEIGHT, height);
            win_comp_scroll_mut(live_win);
            if valid_cursor
                && !*super::EXITING
                && (**super::SPLIT_KEEP == b'c' || live_win.as_ref().is_floating())
            {
                live_win.write(win::SKIPCOL, 0);
                scroll_to_fraction_live(live_win, previous_height);
            }
            redraw_level_live(Some(live_win.as_ref()), super::UPDATE_SOME);
        }
        if width != live_win.read(win::VIEW_WIDTH) {
            live_win.write(win::VIEW_WIDTH, width);
            live_win.write(win::LINES_VALID, 0);
            if valid_cursor {
                crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window);
                crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(window);
                if window == *super::host::current_win()
                    && (**super::SPLIT_KEEP == b'c' || live_win.as_ref().is_floating())
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_curs_columns(
                        window,
                        i32::from(true),
                    );
                }
            }
            redraw_level_live(
                Some(live_win.as_ref()),
                crate::value::window::UPDATE_INVALID,
            );
        }
        let terminal = live_win
            .as_ref()
            .buffer()
            .map_or(ptr::null_mut(), |b| b.read(buf::TERMINAL));
        if !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        let border = live_win.read(win::BORDER_ADJ);
        let status =
            i32::from(live_win.as_ref().is_floating() && live_win.read(win::STATUS_HEIGHT) != 0);
        let view_height = live_win.read(win::VIEW_HEIGHT);
        let view_width = live_win.read(win::VIEW_WIDTH);
        let bar_height = live_win.read(win::BAR_HEIGHT);
        live_win.write(
            win::OUTER_HEIGHT,
            view_height + border[0] + border[2] + bar_height + status,
        );
        live_win.write(win::OUTER_WIDTH, view_width + border[1] + border[3]);
        live_win.write(win::ROW_OFFSET, border[0] + bar_height);
        live_win.write(win::COL_OFFSET, border[3]);
        eval_retired::reovim_window_viewport_margins(live_win.as_ref());
        live_win.write(win::REDR_STATUS, true);
    }
}
export!(live_win_mut reovim_win_set_inner_size,win_set_inner_size,(valid_cursor:bool)->());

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

fn win_fix_cursor(normal: bool) {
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
        super::host::cursor_down(w.as_ref(), scrolloff);
        let top = w.read(win::CURSOR).line;
        probe.line = w.read(win::BOTLINE) - 1;
        w.write(win::CURSOR, probe);
        super::host::cursor_up(w.as_ref(), scrolloff);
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
                let prev_height = w.read(win::PREV_HEIGHT);
                scroll_to_fraction_live(&mut w, prev_height);
                crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(
                    *super::host::current_win(),
                );
            }
        }
    }
}
export!(safe reovim_win_fix_cursor,win_fix_cursor,(normal:bool)->());
fn win_fix_scroll(resize: bool) {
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
                        super::host::cursor_down(w.as_ref(), difference);
                    } else {
                        super::host::cursor_up(w.as_ref(), -difference);
                    }
                    w.write(win::FRACTION, super::FRACTION_MULT);
                    scroll_to_fraction_live(&mut w, previous_height);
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
export!(safe reovim_win_fix_scroll,win_fix_scroll,(resize:bool)->());

fn did_set_winminheight(_args: *mut c_void) -> *const u8 {
    let mut first = true;
    while super::host::min_height_val() > 0 {
        let room = super::host::rows_val() - super::host::command_height_val() as i32;
        if room >= min_rows_for_all_tabpages() {
            break;
        }
        super::host::set_min_height(super::host::min_height_val() - 1);
        if first {
            super::host::error(5, "");
            first = false;
        }
    }
    ptr::null()
}
fn did_set_winminwidth(_args: *mut c_void) -> *const u8 {
    let mut first = true;
    while super::host::min_width_val() > 0 {
        if super::host::columns_val()
            >= super::host::topframe_live().map_or(0, |f| frame_minimum_live::<false>(f, None))
        {
            break;
        }
        super::host::set_min_width(super::host::min_width_val() - 1);
        if first {
            super::host::error(5, "");
            first = false;
        }
    }
    ptr::null()
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_did_set_winminheight(args: *mut c_void) -> *const u8 {
    did_set_winminheight(args)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_did_set_winminwidth(args: *mut c_void) -> *const u8 {
    did_set_winminwidth(args)
}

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

pub(super) fn goto_tabpage_tp(live_tab: Option<LiveTabpage<'_>>, enter: bool, leave: bool) {
    if (enter || leave) && reovim_base::editor_globals::cmdwin_type() != 0 {
        super::host::cmdwin_error();
        return;
    }
    super::host::clear_keep_msg();
    reovim_base::editor_globals::set_skip_win_fix_scroll(true);
    let new_buf = live_tab
        .and_then(|tp| tp.current_win())
        .and_then(|w| w.buffer());
    if live_tab != super::host::curtab_live() && leave_tabpage(new_buf, leave) != 0 {
        let target = live_tab
            .filter(|tp| valid_tabpage(tp.as_ptr()))
            .or_else(super::host::curtab_live);
        enter_tabpage(target, super::host::curbuf_live(), enter, leave);
    }
    reovim_base::editor_globals::set_skip_win_fix_scroll(false);
}
export!(live_tab reovim_goto_tabpage_tp,goto_tabpage_tp,(enter:bool,leave:bool)->());
fn goto_tabpage(count: i32) {
    // SAFETY: Checks text lock and plays beep on invalid tabpage navigation on the main thread.
    unsafe {
        if super::host::text_locked() {
            eval_retired::text_locked_msg();
            return;
        }
        let Some(first) = super::host::firsttab_live() else {
            return;
        };
        if first.next().is_none() {
            if count > 1 {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            }
            return;
        }
        let Some(cur) = super::host::curtab_live() else {
            return;
        };
        let Some(target) = resolve_goto_tabpage(first, cur, count) else {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        };
        goto_tabpage_tp(Some(target), true, true);
    }
}
export!(safe reovim_goto_tabpage,goto_tabpage,(count:i32)->());
fn goto_tabpage_lastused() -> bool {
    let Some(tp) = super::host::lastused_tab_live() else {
        return false;
    };
    if !valid_tabpage(tp.as_ptr()) {
        return false;
    }
    super::host::goto_tabpage_live(tp, true, true);
    true
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_goto_tabpage_lastused() -> bool {
    goto_tabpage_lastused()
}
fn goto_tabpage_win(live_tab: Option<LiveTabpage<'_>>, window: *mut c_void) {
    goto_tabpage_tp(live_tab, true, true);
    if let (Some(tab), Some(curtab), Some(wref)) = (
        live_tab,
        super::host::curtab_live(),
        WindowRef::from_raw(window),
    ) && curtab == tab
        && let Some(live_win) = find_tabpage_win_live(curtab, wref)
    {
        enter_window(Some(live_win), true);
    }
}
export!(live_tab reovim_goto_tabpage_win,goto_tabpage_win,(window:*mut c_void)->());
pub(super) fn win_goto(live_win: Option<LiveWindow<'_>>) {
    use reovim_base::typed_refs::win;
    let window = live_win.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    // SAFETY: `live_win` is a live `win_T` on the editor main thread.
    unsafe {
        let previous = *super::host::current_win();
        if super::host::locked() {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        if let Some(live_win) = live_win {
            if live_win.read(win::BUFFER) != *super::host::current_buf() {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
            } else if *super::host::visual_active()
                && let Some(live_prev) = LiveWindow::from_raw(previous)
            {
                let mut live_win_mut = live_win.raw().as_live_mut();
                live_win_mut.write(win::CURSOR, live_prev.read(win::CURSOR));
            }
        }
        if !tabpage_win_valid(*super::host::current_tab(), window) {
            return;
        }
        enter_window(LiveWindow::from_raw(window), true);
        if tabpage_win_valid(*super::host::current_tab(), previous)
            && let Some(live_prev) = LiveWindow::from_raw(previous)
            && live_prev.read(win::CONCEAL) > 0
            && *super::host::msg_scrolled() == 0
        {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                previous,
                live_prev.read(win::CURSOR).line,
            );
        }
        let current = *super::host::current_win();
        if let Some(live_cur) = LiveWindow::from_raw(current)
            && live_cur.read(win::CONCEAL) > 0
            && *super::host::msg_scrolled() == 0
        {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                current,
                live_cur.read(win::CURSOR).line,
            );
        }
    }
}
export!(live_win reovim_win_goto,win_goto,()->());
fn enter_window_live(win: LiveWindow<'_>, flags: bool) {
    enter_window(Some(win), flags);
}

pub(super) fn goto_tabpage_win_live(tab: LiveTabpage<'_>, win: LiveWindow<'_>) {
    goto_tabpage_win(Some(tab), win.as_ptr());
}

fn buf_jump_open_win(buffer: *mut c_void) -> *mut c_void {
    let Some(target_buf) = reovim_base::typed_refs::BufferRef::from_raw(buffer) else {
        return ptr::null_mut();
    };
    if let Some(cur) = super::host::curwin_live()
        && cur.buffer().map(|b| b.raw()) == Some(target_buf)
    {
        enter_window_live(cur, false);
        return cur.as_ptr();
    }
    let mut wp = super::host::firstwin_live();
    while let Some(w) = wp {
        if w.buffer().map(|b| b.raw()) == Some(target_buf) {
            enter_window_live(w, false);
            return w.as_ptr();
        }
        wp = w.next();
    }
    ptr::null_mut()
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_buf_jump_open_win(buffer: *mut c_void) -> *mut c_void {
    buf_jump_open_win(buffer)
}

fn buf_jump_open_tab(buffer: *mut c_void) -> *mut c_void {
    let current = buf_jump_open_win(buffer);
    if !current.is_null() {
        return current;
    }
    let Some(target_buf) = reovim_base::typed_refs::BufferRef::from_raw(buffer) else {
        return ptr::null_mut();
    };
    let cur_tab = super::host::curtab_live();
    let mut tab = super::host::firsttab_live();
    while let Some(tp) = tab {
        if Some(tp) != cur_tab {
            let mut wp = first_win_of_tab(tp);
            while let Some(w) = wp {
                if w.buffer().map(|b| b.raw()) == Some(target_buf) {
                    let w_ptr = w.as_ptr();
                    goto_tabpage_win_live(tp, w);
                    return if super::host::curwin_live().is_some_and(|cw| cw.as_ptr() == w_ptr) {
                        w_ptr
                    } else {
                        ptr::null_mut()
                    };
                }
                wp = w.next();
            }
        }
        tab = tp.next();
    }
    ptr::null_mut()
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_buf_jump_open_tab(buffer: *mut c_void) -> *mut c_void {
    buf_jump_open_tab(buffer)
}
fn tabpage_check_windows(old_tab: Option<LiveTabpage<'_>>) {
    use reovim_base::typed_refs::win;
    let old = old_tab.map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    // SAFETY: `old_tab` is null or a live `tabpage_T` on the editor main thread.
    unsafe {
        let mut window = old_tab.and_then(|tp| tp.first_win()).map(LiveWindow::raw);
        while let Some(w_ref) = window {
            let mut live_w = w_ref.as_live_mut();
            let next = live_w.as_ref().next().map(LiveWindow::raw);
            let w_ptr = live_w.as_ptr();
            if live_w.as_ref().is_floating() {
                if live_w.read(win::EXTERNAL) {
                    win_remove(Some(&mut live_w), LiveTabpageMut::from_raw(old));
                    win_append(
                        LiveWindowMut::from_raw(lastwin_nofloating(ptr::null_mut())),
                        LiveWindowMut::from_raw(w_ptr),
                        None,
                    );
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
export!(live_tab reovim_tabpage_check_windows,tabpage_check_windows,()->());
fn win_new_tabpage_empty(after: i32, enter: bool) -> bool {
    !win_new_tabpage(after, None, enter, None).is_null()
}

fn make_tabpages(maximum: i32) -> i32 {
    let count = maximum.min(super::host::tab_max_val() as i32);
    crate::value::window::eval_retired::reovim_window_block(true);
    let mut todo = count - 1;
    while todo > 0 {
        if !win_new_tabpage_empty(0, true) {
            break;
        }
        todo -= 1;
    }
    crate::value::window::eval_retired::reovim_window_block(false);
    count - todo
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_make_tabpages(maximum: i32) -> i32 {
    make_tabpages(maximum)
}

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

fn leaving_window(live_win: Option<LiveWindow<'_>>) {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    let Some(live_win) = live_win else {
        return;
    };
    let Some(buffer) = live_win.buffer() else {
        return;
    };
    if !super::host::prompt(buffer) || super::host::is_window_aucmd(live_win) {
        return;
    }
    // SAFETY: `buffer` is a live `buf_T` and `super::STATE` is the initialized editor mode bitmask on the main thread.
    unsafe {
        let Some(mut live_buf) = LiveBufferMut::from_raw(buffer.as_ptr()) else {
            return;
        };
        live_buf.write(
            buf::PROMPT_INSERT,
            reovim_base::editor_globals::restart_edit(),
        );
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
            if live_buf.read(buf::PROMPT_INSERT) == 0 {
                live_buf.write(buf::PROMPT_INSERT, i32::from(b'A'));
            }
        }
    }
}
export!(live_win reovim_leaving_window,leaving_window,()->());
fn entering_window(live_win: Option<LiveWindow<'_>>) {
    use reovim_base::typed_refs::buf;
    let Some(live_win) = live_win else {
        return;
    };
    let Some(buffer) = live_win.buffer() else {
        return;
    };
    let is_aucmd = super::host::is_window_aucmd(live_win);
    if !super::host::prompt(buffer) || is_aucmd {
        return;
    }
    let insert = buffer.read(buf::PROMPT_INSERT);
    if insert != 0 {
        reovim_base::editor_globals::set_stop_insert_mode(false);
    }
    // SAFETY: `super::STATE` is the initialized editor mode bitmask on the main thread.
    let in_insert = unsafe { *super::STATE & super::INSERT_MODE != 0 };
    if !in_insert {
        reovim_base::editor_globals::set_restart_edit(insert);
    }
}
export!(live_win reovim_entering_window,entering_window,()->());
fn leave_tabpage(
    new_buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    trigger: bool,
) -> i32 {
    use reovim_base::typed_refs::tab as tb;
    let new_buffer =
        new_buffer.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `new_buffer` is null or a live `buf_T` on the editor main thread.
    unsafe {
        let tab = *super::host::current_tab();
        leaving_window(super::host::curwin_live());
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
            live_tab.write(tb::OLD_ROWS, rows_available() as i32);
            if live_tab.read(tb::OLD_COLUMNS) != -1 {
                live_tab.write(tb::OLD_COLUMNS, *super::host::columns());
            }
        }
        *super::host::first_win() = ptr::null_mut();
        *super::host::last_win() = ptr::null_mut();
        1
    }
}
export!(live_buf reovim_leave_tabpage,leave_tabpage,(trigger:bool)->i32);
fn enter_tabpage(
    live_tab: Option<LiveTabpage<'_>>,
    old_buffer_ref: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    enter: bool,
    leave: bool,
) {
    use reovim_base::typed_refs::{LiveTabpage, tab as tb};
    let old_buffer =
        old_buffer_ref.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `live_tab` and `old_buffer_ref` are live pointers and editor globals are accessed on the main thread.
    unsafe {
        let old_offset = live_tab
            .and_then(|tp| tp.first_win())
            .map_or(0, LiveWindow::row);
        let previous = live_tab
            .and_then(|tp| tp.prev_win())
            .map_or(ptr::null_mut(), LiveWindow::as_ptr);
        let old_tab = *super::host::current_tab();
        use_tabpage_live(live_tab);
        if old_tab != *super::host::current_tab() {
            tabpage_check_windows(LiveTabpage::from_raw(old_tab));
            if let Some(mut live_cur) = LiveTabpageMut::from_raw(*super::host::current_tab()) {
                let stored = live_cur.read(tb::CH_USED);
                if *super::host::command_height() != stored {
                    live_cur.write(tb::CH_USED, *super::host::command_height());
                    let resize = retired::reovim_window_command_frame();
                    resize.store(false, core::sync::atomic::Ordering::Relaxed);
                    super::host::set_ch(stored);
                    resize.store(true, core::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        let flags = tabpage_enter_flags(enter, leave);
        let tab_curwin = live_tab
            .and_then(|tp| tp.current_win())
            .map_or(ptr::null_mut(), LiveWindow::as_ptr);
        win_enter_ext(LiveWindow::from_raw(tab_curwin), flags);
        *super::host::prev_win() = previous;
        last_status(false);
        win_float_update_statusline();
        win_comp_pos();
        reovim_base::editor_globals::set_diff_need_scrollbind(true);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_reset_dragwin();
        let cur_tab_live = LiveTabpage::from_raw(*super::host::current_tab());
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
                if let Some(mut live_cur) = LiveTabpageMut::from_raw(*super::host::current_tab()) {
                    live_cur.write(tb::OLD_COLUMNS, *super::host::columns());
                }
            } else if let Some(mut live_cur) = LiveTabpageMut::from_raw(*super::host::current_tab())
            {
                live_cur.write(tb::OLD_COLUMNS, -1);
            }
        }
        *super::host::lastused_tab() = old_tab;
        if enter {
            super::host::autocmd(super::EVENT_TABENTER);
            if old_buffer != *super::host::current_buf() {
                super::host::autocmd(super::EVENT_BUFENTER);
            }
        }
        redraw_level_live(None, crate::value::window::UPDATE_INVALID);
    }
}
export!(live_tab_buf reovim_enter_tabpage, enter_tabpage, (enter: bool, leave: bool) -> ());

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

fn find_tabpage_by_ref<'a>(target: TabpageRef) -> Option<LiveTabpage<'a>> {
    super::host::tabpages_live_iter().find(|t| t.raw() == target)
}

fn win_init_empty_live(live_win: &mut LiveWindowMut<'_>) {
    use reovim_base::typed_refs::{buf, win};
    super::host::redraw_live(Some(live_win.as_ref()));
    live_win.write(win::LINES_VALID, 0);
    live_win.write(win::CURSWANT, 0);
    live_win.write(win::TOPLINE, 1);
    live_win.write(win::TOPFILL, 0);
    live_win.write(win::BOTLINE, 2);
    live_win.write(win::VALID, 0);
    if let Some(live_buf) = live_win.as_ref().buffer() {
        live_win.write(win::SYNTAX, live_buf.field_ptr(buf::SYNBLOCK));
    }
    live_win.write(
        win::CURSOR,
        reovim_base::Position {
            line: 1,
            col: 0,
            extra: 0,
        },
    );
    let mut mark = live_win.read(win::PCMARK);
    mark.line = 1;
    mark.col = 0;
    live_win.write(win::PCMARK, mark);
    let mut previous = live_win.read(win::PREV_PCMARK);
    previous.line = 0;
    previous.col = 0;
    live_win.write(win::PREV_PCMARK, previous);
}
fn win_init_empty(live_win: Option<LiveWindowMut<'_>>) {
    match live_win {
        Some(mut live_win) => win_init_empty_live(&mut live_win),
        None => super::host::redraw_live(None),
    }
}
export!(live_win_mut reovim_win_init_empty,win_init_empty,()->());
fn win_init_some_live(live_new: &mut LiveWindowMut<'_>, live_old: LiveWindow<'_>) {
    use reovim_base::typed_refs::{AlistTag, alist, win};
    let old = live_old.as_ptr();
    let new = live_new.as_ptr();
    let arguments = live_old.read(win::ALIST);
    live_new.write(win::ALIST, arguments);
    if let Some(mut live_alist) = live_new.linked_mut::<AlistTag>(win::ALIST) {
        let refs = live_alist.read(alist::REFS);
        live_alist.write(alist::REFS, refs + 1);
    }
    live_new.write(win::ARG_INDEX, live_old.read(win::ARG_INDEX));
    // SAFETY: `old` and `new` are live `win_T` pointers on the editor main thread.
    unsafe {
        super::host::copy_win_options(old, new);
    }
}
fn win_init_some(live_new: Option<LiveWindowMut<'_>>, live_old: Option<LiveWindow<'_>>) {
    if let (Some(mut live_new), Some(live_old)) = (live_new, live_old) {
        win_init_some_live(&mut live_new, live_old);
    }
}
export!(live_win_mut_win reovim_win_init_some, win_init_some, () -> ());
fn free_tabpage(live_tab: Option<LiveTabpage<'_>>) {
    use reovim_base::typed_refs::tab as tab_fields;
    let tab = live_tab.map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    // SAFETY: `live_tab` is null or a live `tabpage_T` being torn down on the editor main thread.
    unsafe {
        retired::reovim_window_delete_tab_handle(tab);
        eval_retired::reovim_window_diff_clear(live_tab);
        for index in 0..super::SNAPSHOT_COUNT {
            clear_snapshot(tab, index);
        }
        if let Some(live_tab) = live_tab {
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
export!(live_tab reovim_free_tabpage,free_tabpage,()->());
fn close_tabpage(live_tab: Option<LiveTabpage<'_>>) {
    use reovim_base::typed_refs::{LiveTabpage, tab as tab_fields};
    let Some(live_tab) = live_tab else {
        return;
    };
    let tab_next_ptr = live_tab.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let first_ref = super::host::firsttab_live().map(LiveTabpage::raw);
    let previous = if first_ref == Some(live_tab.raw()) {
        // SAFETY: `first_tab()` is the live global tabpage list head on the editor main thread.
        unsafe {
            *super::host::first_tab() = tab_next_ptr;
        }
        super::host::firsttab_live().map(LiveTabpage::raw)
    } else {
        let candidate = super::host::firsttab_live()
            .and_then(|first| find_prev_tabpage(first, live_tab.raw()))
            .map(LiveTabpage::raw);
        debug_assert!(candidate.is_some());
        if let Some(prev_ref) = candidate {
            let mut cur = super::host::firsttab_live_mut();
            while let Some(mut tp) = cur {
                if tp.as_ref().raw() == prev_ref {
                    tp.write(tab_fields::NEXT, tab_next_ptr);
                    break;
                }
                cur = tp.into_next();
            }
        }
        candidate
    };
    goto_tabpage_tp(previous.and_then(find_tabpage_by_ref), false, false);
    free_tabpage(Some(live_tab));
}
export!(live_tab reovim_close_tabpage,close_tabpage,()->());
fn win_free_mem(
    live_win: Option<LiveWindow<'_>>,
    direction: Option<&mut i32>,
    live_tab: Option<LiveTabpage<'_>>,
) -> *mut c_void {
    let Some(live_win) = live_win else {
        return ptr::null_mut();
    };
    let window = live_win.as_ptr();
    // SAFETY: `live_win` and `live_tab` are live pointers on the editor main thread.
    unsafe {
        let owner = live_tab.map_or(*super::host::current_tab(), LiveTabpage::as_ptr);
        let alternate;
        let is_floating = live_win.is_floating();
        if !is_floating {
            let frame = live_win.frame().map_or(ptr::null_mut(), LiveFrame::as_ptr);
            alternate = winframe_remove(Some(live_win), direction, live_tab, None);
            crate::allocation::xfree(frame);
        } else {
            if let Some(dir) = direction {
                *dir = i32::from(b'h');
            }
            alternate = win_float_find_altwin_live(WindowRef::from_raw(window), live_tab)
                .map_or(ptr::null_mut(), WindowRef::as_ptr);
        }
        win_free(LiveWindowMut::from_raw(window), live_tab);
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
export!(live_win_dir_tab reovim_win_free_mem, win_free_mem);
fn free_wininfo(
    live_info: Option<reovim_base::typed_refs::LiveWinInfoMut<'_>>,
    live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
) {
    use reovim_base::typed_refs::wininfo;
    let Some(live_info) = live_info else {
        return;
    };
    let info = live_info.as_ptr();
    let buffer = live_buf.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `live_info` is a heap-allocated `wininfo_T` and `live_buf` is null or live on the main thread.
    unsafe {
        if live_info.read(wininfo::OPTSET) {
            super::host::clear_options(live_info.field_ptr(wininfo::OPTIONS));
            super::host::delete_folds(buffer, live_info.field_ptr(wininfo::FOLDS).cast());
        }
        crate::allocation::xfree(info);
    }
}
export!(live_wininfo_buf reovim_free_wininfo, free_wininfo);
fn win_free_grid_live(live_win: &mut LiveWindowMut<'_>, reinit: bool) {
    use reovim_base::typed_refs::win;
    // SAFETY: `live_win` is a live writable `win_T` on the editor main thread.
    unsafe {
        let handle = live_win.read(win::GRID_HANDLE);
        if handle != 0 && super::host::multigrid() {
            super::host::destroy_grid(handle);
        }
        let grid = live_win.field_ptr(win::GRID);
        if let Some(live_grid) = reovim_base::typed_refs::LiveScreenGridMut::from_raw(grid) {
            super::host::free_grid(live_grid);
        }
        if reinit {
            core::slice::from_raw_parts_mut(grid.cast::<u8>(), super::GRID_SIZE).fill(0);
        }
    }
}
fn win_free_grid(live_win: Option<LiveWindowMut<'_>>, reinit: bool) {
    if let Some(mut live_win) = live_win {
        win_free_grid_live(&mut live_win, reinit);
    }
}
export!(live_win_mut reovim_win_free_grid,win_free_grid,(reinit:bool)->());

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

fn check_colorcolumn(
    setting: Option<&core::ffi::CStr>,
    live_win_mut: Option<LiveWindowMut<'_>>,
) -> *const u8 {
    use reovim_base::typed_refs::{buf, win};
    let live_win = live_win_mut.as_ref().map(LiveWindowMut::as_ref);
    if let Some(lw) = live_win
        && lw.buffer().is_none()
    {
        return ptr::null();
    }
    let textwidth = live_win
        .and_then(|lw| lw.buffer())
        .map_or(0, |lb| lb.read(buf::TEXTWIDTH));
    let input = match setting {
        Some(cstr) => cstr.to_bytes(),
        None => match live_win {
            Some(lw) => lw.read_cstr_bytes(win::COLORCOLUMN),
            None => b"",
        },
    };
    let mut columns = [0i32; 256];
    let Ok(used) = parse_colorcolumns(input, textwidth, &mut columns) else {
        return super::INVALID_ARGUMENT;
    };
    let Some(mut live_win_mut) = live_win_mut else {
        return ptr::null();
    };
    // SAFETY: `live_win_mut`'s `COLORCOLUMNS` is null or owned heap memory; `output` holds `used + 1` `i32`s.
    unsafe {
        crate::allocation::xfree(live_win_mut.read(win::COLORCOLUMNS).cast());
        if used == 0 {
            live_win_mut.write(win::COLORCOLUMNS, ptr::null_mut());
        } else {
            let output =
                crate::allocation::xmalloc((used + 1) * core::mem::size_of::<i32>()).cast::<i32>();
            live_win_mut.write(win::COLORCOLUMNS, output);
            core::slice::from_raw_parts_mut(output, used + 1).copy_from_slice(&columns[..=used]);
        }
    }
    ptr::null()
}
export!(cstr_const_live_win reovim_check_colorcolumn, check_colorcolumn);

fn win_new_screensize() {
    // The editor owns one screen state, matching the original function statics.
    static OLD_ROWS: AtomicI32 = AtomicI32::new(0);
    static OLD_COLUMNS: AtomicI32 = AtomicI32::new(0);
    let old_rows = OLD_ROWS.load(Ordering::Relaxed);
    let cur_rows = super::host::rows_val();
    if old_rows != cur_rows {
        if super::host::window_option_val() == i64::from(old_rows - 1)
            || (old_rows == 0 && !super::host::window_was_set())
        {
            super::host::set_window_option(i64::from(cur_rows - 1));
        }
        OLD_ROWS.store(cur_rows, Ordering::Relaxed);
        win_new_screen_rows();
    }
    let cur_cols = super::host::columns_val();
    if OLD_COLUMNS.load(Ordering::Relaxed) != cur_cols {
        OLD_COLUMNS.store(cur_cols, Ordering::Relaxed);
        win_new_screen_cols();
    }
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_win_new_screensize() {
    win_new_screensize();
}
fn may_make_initial_scroll_size_snapshot() {
    if super::host::take_initial_snapshot() {
        snapshot_windows_scroll_size();
    }
}
pub fn reovim_may_make_initial_scroll_size_snapshot() {
    may_make_initial_scroll_size_snapshot();
}
fn win_ui_flush(validate: bool) {
    use reovim_base::typed_refs::{LiveTabpage, win};
    let cur_tab = super::host::curtab_live().map(LiveTabpage::raw);
    let mut tab = super::host::firsttab_live_mut();
    while let Some(mut live_tab) = tab {
        let is_cur_tab = Some(live_tab.as_ref().raw()) == cur_tab;
        let mut win_cur = super::first_win_live_mut(&mut live_tab);
        while let Some(mut live_w) = win_cur {
            if (live_w.read(win::POS_CHANGED) || live_w.read(win::GRID_PENDING))
                && !live_w.read(win::GRID_CHARS).is_null()
            {
                if is_cur_tab {
                    ui_ext_win_position_live(&mut live_w, validate);
                } else {
                    eval_retired::reovim_window_hide_grid(live_w.read(win::GRID_HANDLE));
                    live_w.write(win::POS_CHANGED, false);
                }
                live_w.write(win::GRID_PENDING, false);
            }
            if is_cur_tab {
                ui_ext_win_viewport_live(&mut live_w);
            }
            win_cur = live_w.into_next();
        }
        tab = live_tab.into_next();
    }
    // SAFETY: Main-thread popup and message UI flushes.
    unsafe {
        super::host::popup_flush();
        super::host::message_flush();
    }
}
export!(safe reovim_win_ui_flush,win_ui_flush,(validate:bool)->());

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
fn win_exchange(mut count: i32) {
    use reovim_base::typed_refs::{LiveFrameMut, win};
    let Some(current_win) = super::host::curwin_live() else {
        return;
    };
    if current_win.is_floating() {
        super::host::move_error(0);
        return;
    }
    let current = current_win.as_ptr();
    // SAFETY: Exchanges `curwin` with a sibling window in the same parent frame on the main thread.
    unsafe {
        if super::one_window_live(current_win, None) || super::host::locked() {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        let Some(current_frame) = current_win.frame() else {
            return;
        };
        let target_frame = if count != 0 {
            let mut fr = current_frame.parent().and_then(LiveFrame::child);
            while let Some(c) = fr {
                count = count.wrapping_sub(1);
                if count <= 0 {
                    break;
                }
                fr = c.next();
            }
            fr
        } else {
            current_frame.next().or_else(|| current_frame.prev())
        };
        let Some(frame) = target_frame else {
            return;
        };
        let Some(target_win) = frame.win() else {
            return;
        };
        let window = target_win.as_ptr();
        if window == current {
            return;
        }
        let previous = current_win
            .prev()
            .map_or(ptr::null_mut(), LiveWindow::as_ptr);
        let previous_frame = current_frame.prev();
        if target_win
            .prev()
            .map_or(ptr::null_mut(), LiveWindow::as_ptr)
            != current
        {
            win_remove(LiveWindowMut::from_raw(current).as_mut(), None);
            if let Some(mut cur_fr_mut) = LiveFrameMut::from_raw(current_frame.as_ptr()) {
                frame_remove_live(&mut cur_fr_mut);
            }
            win_append(
                LiveWindowMut::from_raw(
                    target_win
                        .prev()
                        .map_or(ptr::null_mut(), LiveWindow::as_ptr),
                ),
                LiveWindowMut::from_raw(current),
                None,
            );
            if let (Some(mut fr_mut), Some(mut cur_fr_mut)) = (
                LiveFrameMut::from_raw(frame.as_ptr()),
                LiveFrameMut::from_raw(current_frame.as_ptr()),
            ) {
                frame_insert_live(&mut fr_mut, &mut cur_fr_mut);
            }
        }
        if window != previous {
            win_remove(LiveWindowMut::from_raw(window).as_mut(), None);
            if let Some(mut fr_mut) = LiveFrameMut::from_raw(frame.as_ptr()) {
                frame_remove_live(&mut fr_mut);
            }
            win_append(
                LiveWindowMut::from_raw(previous),
                LiveWindowMut::from_raw(window),
                None,
            );
            if let Some(prev_fr) = previous_frame
                && let (Some(mut prev_mut), Some(mut fr_mut)) = (
                    LiveFrameMut::from_raw(prev_fr.as_ptr()),
                    LiveFrameMut::from_raw(frame.as_ptr()),
                )
            {
                frame_append_live(&mut prev_mut, &mut fr_mut);
            } else if let Some(first_child) = frame.parent().and_then(LiveFrame::child)
                && let (Some(mut first_mut), Some(mut fr_mut)) = (
                    LiveFrameMut::from_raw(first_child.as_ptr()),
                    LiveFrameMut::from_raw(frame.as_ptr()),
                )
            {
                frame_insert_live(&mut first_mut, &mut fr_mut);
            }
        }
        if let (Some(mut cur_live), Some(mut win_live)) = (
            LiveWindowMut::from_raw(current),
            LiveWindowMut::from_raw(window),
        ) {
            for offset in [win::STATUS_HEIGHT, win::VSEP, win::HSEP] {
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
        if target_win.buffer().map(|b| b.raw()) != super::host::curbuf_live().map(|b| b.raw()) {
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        } else if super::host::visual_active_val()
            && let (Some(cur_w), Some(mut dst_w)) =
                (super::host::curwin_live(), LiveWindowMut::from_raw(window))
        {
            dst_w.write(win::CURSOR, cur_w.read(win::CURSOR));
        }
        enter_window(LiveWindow::from_raw(window), true);
        redraw_level_live(
            super::host::curwin_live(),
            crate::value::window::UPDATE_INVALID,
        );
    }
}
export!(safe reovim_win_exchange,win_exchange,(count:i32)->());
fn win_rotate(upwards: bool, mut count: i32) {
    use reovim_base::typed_refs::{LiveFrameMut, win};
    let Some(current_win) = super::host::curwin_live() else {
        return;
    };
    if current_win.is_floating() {
        super::host::move_error(0);
        return;
    }
    // SAFETY: Rotates sibling windows inside `curwin`'s parent frame on the editor main thread.
    unsafe {
        if count <= 0 || super::one_window_live(current_win, None) {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            return;
        }
        let Some(parent) = current_win.frame().and_then(LiveFrame::parent) else {
            return;
        };
        let mut check_fr = parent.child();
        while let Some(c) = check_fr {
            if c.win().is_none() {
                super::host::move_error(1);
                return;
            }
            check_fr = c.next();
        }
        let mut moved = ptr::null_mut();
        let mut last = ptr::null_mut();
        while count != 0 {
            count -= 1;
            if upwards {
                let first_fr = parent.child().expect("parent child");
                let moved_win = first_fr.win().expect("leaf win");
                moved = moved_win.as_ptr();
                win_remove(LiveWindowMut::from_raw(moved).as_mut(), None);
                if let Some(mut first_mut) = LiveFrameMut::from_raw(first_fr.as_ptr()) {
                    frame_remove_live(&mut first_mut);
                }
                let mut tail = first_fr;
                while let Some(next_fr) = tail.next() {
                    tail = next_fr;
                }
                last = tail.win().expect("tail win").as_ptr();
                win_append(
                    LiveWindowMut::from_raw(last),
                    LiveWindowMut::from_raw(moved),
                    None,
                );
                if let (Some(mut tail_mut), Some(mut moved_fr_mut)) = (
                    LiveFrameMut::from_raw(tail.as_ptr()),
                    LiveFrameMut::from_raw(moved_win.frame().expect("moved frame").as_ptr()),
                ) {
                    frame_append_live(&mut tail_mut, &mut moved_fr_mut);
                }
            } else {
                let mut tail = current_win.frame().expect("cur frame");
                while let Some(next_fr) = tail.next() {
                    tail = next_fr;
                }
                let moved_win = tail.win().expect("tail win");
                moved = moved_win.as_ptr();
                last = moved_win.prev().map_or(ptr::null_mut(), LiveWindow::as_ptr);
                win_remove(LiveWindowMut::from_raw(moved).as_mut(), None);
                if let Some(mut tail_mut) = LiveFrameMut::from_raw(tail.as_ptr()) {
                    frame_remove_live(&mut tail_mut);
                }
                let first = parent.child().expect("parent child");
                let first_prev = first
                    .win()
                    .and_then(LiveWindow::prev)
                    .map_or(ptr::null_mut(), LiveWindow::as_ptr);
                win_append(
                    LiveWindowMut::from_raw(first_prev),
                    LiveWindowMut::from_raw(moved),
                    None,
                );
                if let (Some(mut first_mut), Some(mut tail_mut)) = (
                    LiveFrameMut::from_raw(first.as_ptr()),
                    LiveFrameMut::from_raw(tail.as_ptr()),
                ) {
                    frame_insert_live(&mut first_mut, &mut tail_mut);
                }
            }
            if let (Some(mut last_live), Some(mut moved_live)) = (
                LiveWindowMut::from_raw(last),
                LiveWindowMut::from_raw(moved),
            ) {
                swap_window_field(&mut last_live, &mut moved_live, win::STATUS_HEIGHT);
                swap_window_field(&mut last_live, &mut moved_live, win::HSEP);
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
                swap_window_field(&mut last_live, &mut moved_live, win::VSEP);
            }
            if let Some(mut live_moved) = LiveWindowMut::from_raw(moved) {
                frame_fix_width_live(&mut live_moved);
            }
            if let Some(mut live_last) = LiveWindowMut::from_raw(last) {
                frame_fix_width_live(&mut live_last);
            }
            win_comp_pos();
        }
        if let Some(mut m) = LiveWindowMut::from_raw(moved) {
            m.write(win::POS_CHANGED, true);
        }
        if let Some(mut l) = LiveWindowMut::from_raw(last) {
            l.write(win::POS_CHANGED, true);
        }
        redraw_level_live(None, crate::value::window::UPDATE_INVALID);
    }
}
export!(safe reovim_win_rotate,win_rotate,(upwards:bool,count:i32)->());
fn win_move_after(moved_live: Option<LiveWindowMut<'_>>, after_ref: Option<LiveWindow<'_>>) {
    use reovim_base::typed_refs::{LiveFrameMut, frame as fr, win};
    let (Some(mut moved_live), Some(after_ref)) = (moved_live, after_ref) else {
        return;
    };
    let moved = moved_live.as_ptr();
    let after = after_ref.as_ptr();
    if moved == after {
        return;
    }
    // SAFETY: `moved` and `after` are distinct live `win_T` pointers on the editor main thread.
    unsafe {
        let Some(mut after_live) = LiveWindowMut::from_raw(after) else {
            return;
        };
        if after_live.read(win::NEXT) != moved {
            let frame_ptr = moved_live.read(win::FRAME);
            let after_frame_ptr = after_live.read(win::FRAME);
            if LiveFrame::from_raw(frame_ptr).and_then(LiveFrame::parent)
                != LiveFrame::from_raw(after_frame_ptr).and_then(LiveFrame::parent)
            {
                super::host::move_error(2);
                return;
            }
            if moved == *super::host::last_win() {
                if let Some(mut prev_live) = LiveWindowMut::from_raw(moved_live.read(win::PREV)) {
                    swap_window_field(&mut prev_live, &mut moved_live, win::STATUS_HEIGHT);
                    swap_window_field(&mut prev_live, &mut moved_live, win::HSEP);
                    if prev_live.read(win::VSEP) == 1 {
                        prev_live.write(win::VSEP, 0);
                        if let Some(mut prev_fr) =
                            LiveFrameMut::from_raw(prev_live.read(win::FRAME))
                        {
                            let w = prev_fr.read(fr::WIDTH);
                            prev_fr.write(fr::WIDTH, w - 1);
                        }
                        moved_live.write(win::VSEP, 1);
                        if let Some(mut moved_fr) = LiveFrameMut::from_raw(frame_ptr) {
                            let w = moved_fr.read(fr::WIDTH);
                            moved_fr.write(fr::WIDTH, w + 1);
                        }
                    }
                }
            } else if after == *super::host::last_win() {
                swap_window_field(&mut moved_live, &mut after_live, win::STATUS_HEIGHT);
                swap_window_field(&mut moved_live, &mut after_live, win::HSEP);
                if moved_live.read(win::VSEP) == 1 {
                    after_live.write(win::VSEP, 1);
                    if let Some(mut after_fr) = LiveFrameMut::from_raw(after_frame_ptr) {
                        let w = after_fr.read(fr::WIDTH);
                        after_fr.write(fr::WIDTH, w + 1);
                    }
                    moved_live.write(win::VSEP, 0);
                    if let Some(mut moved_fr) = LiveFrameMut::from_raw(frame_ptr) {
                        let w = moved_fr.read(fr::WIDTH);
                        moved_fr.write(fr::WIDTH, w - 1);
                    }
                }
            }
            win_remove(Some(&mut moved_live), None);
            if let Some(mut fr_mut) = LiveFrameMut::from_raw(frame_ptr) {
                frame_remove_live(&mut fr_mut);
            }
            win_append(
                LiveWindowMut::from_raw(after),
                LiveWindowMut::from_raw(moved),
                None,
            );
            if let (Some(mut after_fr_mut), Some(mut fr_mut)) = (
                LiveFrameMut::from_raw(after_frame_ptr),
                LiveFrameMut::from_raw(frame_ptr),
            ) {
                frame_append_live(&mut after_fr_mut, &mut fr_mut);
            }
            win_comp_pos();
            redraw_level_live(
                super::host::curwin_live(),
                crate::value::window::UPDATE_INVALID,
            );
        }
        moved_live.write(win::POS_CHANGED, true);
        after_live.write(win::POS_CHANGED, true);
        enter_window(Some(moved_live.as_ref()), false);
    }
}
export!(live_win_mut_win reovim_win_move_after,win_move_after,()->());
pub(super) fn win_splitmove(live_win: Option<LiveWindow<'_>>, size: i32, flags: i32) -> i32 {
    use reovim_base::typed_refs::win;
    let Some(live_win) = live_win else {
        return 0;
    };
    let window = live_win.as_ptr();
    let height = live_win.read(win::HEIGHT);
    if super::one_window_live(live_win, None) {
        return 1;
    }
    if super::host::is_window_aucmd(live_win) || check_split_disallowed_live(Some(live_win)) == 0 {
        return 0;
    }
    // SAFETY: `live_win` is a live `win_T` on the editor main thread.
    unsafe {
        let mut direction = 0;
        let mut alternate = ptr::null_mut();
        if live_win.is_floating() {
            win_remove(LiveWindowMut::from_raw(window).as_mut(), None);
        } else {
            winframe_remove(
                Some(live_win),
                Some(&mut direction),
                None,
                Some(&mut alternate),
            );
            win_remove(LiveWindowMut::from_raw(window).as_mut(), None);
            last_status(false);
            win_comp_pos();
        }
        if win_split_ins(
            size,
            flags,
            Some(live_win),
            direction,
            LiveFrame::from_raw(alternate),
        )
        .is_null()
        {
            if !live_win.is_floating() {
                winframe_restore(Some(live_win), direction, LiveFrame::from_raw(alternate));
            }
            win_append(
                LiveWindowMut::from_raw(live_win.read(win::PREV)),
                LiveWindowMut::from_raw(window),
                None,
            );
            return 0;
        }
        if size == 0
            && flags & crate::value::window::SPLIT_VERTICAL == 0
            && super::host::curtab_live()
                .is_some_and(|ct| super::tabpage_win_valid_live(ct, live_win.raw()))
            && !live_win.is_floating()
        {
            win_setheight_win(height, LiveWindowMut::from_raw(window));
            if *super::host::equal_always() != 0 {
                let is_cur =
                    super::host::curwin_live().is_some_and(|cw| cw.raw() == live_win.raw());
                win_equal(super::host::curwin_live(), is_cur, i32::from(b'v'));
            }
        }
        1
    }
}
export!(live_win reovim_win_splitmove,win_splitmove,(size:i32,flags:i32)->i32);
fn win_split(size: i32, mut flags: i32) -> i32 {
    if check_split_disallowed_live(super::host::curwin_live()) == 0 {
        return 0;
    }
    if may_open_tabpage() != 0 {
        return 1;
    }
    // SAFETY: `split_modifiers()` returns a valid main-thread command-modifier pointer.
    flags |= unsafe { *super::host::split_modifiers() };
    if flags & super::SPLIT_TOP != 0 && flags & super::SPLIT_BOTTOM != 0 {
        super::host::move_error(3);
        return 0;
    }
    for (flag, index) in [
        (super::SPLIT_HELP, super::SNAPSHOT_HELP),
        (super::SPLIT_QUICKFIX, super::SNAPSHOT_QUICKFIX),
    ] {
        if flags & flag != 0 {
            make_snapshot_live(index);
        } else if let Some(mut cur_tab) = super::host::curtab_live_mut() {
            clear_snapshot_live(&mut cur_tab, index);
        }
    }
    i32::from(!win_split_ins(size, flags, None, 0, None).is_null())
}
export!(safe reovim_win_split,win_split,(size:i32,flags:i32)->i32);
fn make_windows(mut count: i32, vertical: bool) -> i32 {
    use reovim_base::typed_refs::win;
    let Some(live_win) = super::host::curwin_live() else {
        return 0;
    };
    let maximum = if vertical {
        ((i64::from(live_win.read(win::WIDTH) + live_win.read(win::VSEP))
            - (super::host::wanted_width_val() - super::host::min_width_val())) as i32)
            / (super::host::min_width_val() as i32 + 1)
    } else {
        ((i64::from(
            live_win.read(win::HEIGHT)
                + live_win.read(win::HSEP)
                + live_win.read(win::STATUS_HEIGHT),
        ) - (super::host::wanted_height_val() - super::host::min_height_val())) as i32)
            / (super::host::min_height_val() as i32 + 1 + global_winbar_height())
    };
    count = count.min(maximum.max(2));
    if count > 1 {
        last_status(true);
    }
    crate::value::window::eval_retired::reovim_window_block(true);
    let mut todo = count - 1;
    while todo > 0 {
        let Some(cur_win) = super::host::curwin_live() else {
            break;
        };
        let (size, flags) = if vertical {
            let width = cur_win.read(win::WIDTH);
            (
                width - (width - todo) / (todo + 1) - 1,
                crate::value::window::SPLIT_VERTICAL | super::SPLIT_ABOVE,
            )
        } else {
            let height = cur_win.read(win::HEIGHT);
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
export!(safe reovim_make_windows,make_windows,(count:i32,vertical:bool)->i32);

fn copy_live_string<Tag>(
    new: &mut reovim_base::typed_refs::LiveRefMut<'_, Tag>,
    old: reovim_base::typed_refs::LiveRef<'_, Tag>,
    field_off: reovim_base::typed_refs::FieldOffset<Tag, *mut u8>,
) {
    // SAFETY: `old`'s string field is either null or a NUL-terminated C string on the editor main thread.
    unsafe {
        let source = old.read(field_off).cast_const();
        let copied = if source.is_null() {
            ptr::null_mut()
        } else {
            duplicate(source, CStr::from_ptr(source.cast()).count_bytes())
        };
        new.write(field_off, copied);
    }
}
fn win_init_live(new_win: &mut LiveWindowMut<'_>, old_win: LiveWindow<'_>, flags: i32) {
    use reovim_base::typed_refs::{LiveBufferMut, buf, win};
    let new = new_win.as_ptr();
    let old = old_win.as_ptr();
    // SAFETY: `new_win` is a newly allocated `win_T` and `old_win` is a live `win_T` on the main thread.
    unsafe {
        let mut live_buf = LiveBufferMut::from_raw(old_win.read(win::BUFFER)).expect("win buffer");
        new_win.write(win::BUFFER, live_buf.as_ptr());
        new_win.write(win::SYNTAX, live_buf.field_ptr(buf::SYNBLOCK));
        live_buf.write(buf::WINDOWS, live_buf.read(buf::WINDOWS) + 1);
        new_win.write(win::CURSOR, old_win.read(win::CURSOR));
        new_win.write(win::VALID, 0);
        for field_off in [
            win::CURSWANT,
            win::SET_CURSWANT,
            win::TOPLINE,
            win::TOPFILL,
            win::LEFTCOL,
            win::ALT_FNUM,
            win::WROW,
            win::FRACTION,
            win::PREV_FRACTION_ROW,
        ] {
            new_win.write(field_off, old_win.read(field_off));
        }
        for pos_off in [win::PCMARK, win::PREV_PCMARK] {
            new_win.write(pos_off, old_win.read(pos_off));
        }
        super::host::copy_jumps(old, new);
        if flags & super::SPLIT_NEWLOC != 0 {
            new_win.write(win::LLIST_REF, ptr::null_mut());
        } else {
            eval_retired::reovim_window_copy_loclist(old, new);
        }
        copy_live_string(new_win, old_win, win::LOCALDIR);
        copy_live_string(new_win, old_win, win::PREVDIR);
        if **super::SPLIT_KEEP != b'c' {
            if **super::SPLIT_KEEP == b't' {
                new_win.write(win::SKIPCOL, old_win.read(win::SKIPCOL));
            }
            new_win.write(win::BOTLINE, old_win.read(win::BOTLINE));
            new_win.write(win::PREV_HEIGHT, old_win.read(win::HEIGHT));
            new_win.write(win::PREV_ROW, old_win.read(win::ROW));
        }
        let tag_len = usize::try_from(old_win.read(win::TAGSTACK_LEN)).unwrap_or(0);
        let old_tags = core::slice::from_raw_parts(
            old_win.field_ptr(win::TAGSTACK).cast::<RawTagEntry>(),
            tag_len,
        );
        let new_tags = core::slice::from_raw_parts_mut(
            new_win.field_ptr(win::TAGSTACK).cast::<RawTagEntry>(),
            tag_len,
        );
        new_tags.copy_from_slice(old_tags);
        for (target, source) in new_tags.iter_mut().zip(old_tags.iter()) {
            if let (Some(mut dst), Some(src)) = (
                reovim_base::typed_refs::LiveTagEntryMut::from_raw(ptr::from_mut(target).cast()),
                reovim_base::typed_refs::LiveTagEntry::from_raw(
                    ptr::from_ref(source).cast_mut().cast(),
                ),
            ) {
                for field_off in [
                    reovim_base::typed_refs::tag_entry::NAME,
                    reovim_base::typed_refs::tag_entry::USER_DATA,
                ] {
                    copy_live_string(&mut dst, src, field_off);
                }
            }
        }
        for field_off in [
            win::TAGSTACK_INDEX,
            win::TAGSTACK_LEN,
            win::CHANGELIST_INDEX,
        ] {
            new_win.write(field_off, old_win.read(field_off));
        }
        super::host::copy_folding(old, new);
        win_init_some_live(new_win, old_win);
        new_win.write(win::BAR_HEIGHT, old_win.read(win::BAR_HEIGHT));
    }
}
fn win_init(new_win: Option<LiveWindowMut<'_>>, old_win: Option<LiveWindow<'_>>, flags: i32) {
    if let (Some(mut new_win), Some(old_win)) = (new_win, old_win) {
        win_init_live(&mut new_win, old_win, flags);
    }
}
export!(live_win_mut_win reovim_win_init, win_init, (flags: i32) -> ());

fn window_layout_locked_err_live(command: i32, error: &mut ApiError) -> bool {
    if retired::reovim_window_split_lock().load(core::sync::atomic::Ordering::Relaxed) > 0
        || retired::reovim_window_close_lock().load(core::sync::atomic::Ordering::Relaxed) > 0
    {
        let kind =
            if retired::reovim_window_close_lock().load(core::sync::atomic::Ordering::Relaxed) == 0
                && command == super::COMMAND_TABNEW
            {
                0
            } else {
                1
            };
        super::host::layout_error_ref(error, kind);
        true
    } else {
        false
    }
}

/// # Safety
/// `error` must be a valid writable `ApiError*` on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_window_layout_locked_err(command: i32, error: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid writable `ApiError*` on the editor main thread.
    let err = unsafe { &mut *error.cast::<ApiError>() };
    window_layout_locked_err_live(command, err)
}

fn window_layout_locked(command: i32) -> bool {
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let locked = window_layout_locked_err_live(command, &mut error);
    if error.kind != super::ERROR_NONE {
        super::host::show_api_error_ref(&mut error);
    }
    locked
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_window_layout_locked(command: i32) -> bool {
    window_layout_locked(command)
}
fn check_split_disallowed_err_live(window: Option<LiveWindow<'_>>, error: &mut ApiError) -> bool {
    use reovim_base::typed_refs::buf;
    if retired::reovim_window_split_lock().load(core::sync::atomic::Ordering::Relaxed) > 0 {
        super::host::layout_error_ref(error, 2);
        false
    } else if window
        .and_then(LiveWindow::buffer)
        .is_some_and(|b| b.read(buf::SPLIT_LOCK) != 0)
    {
        super::host::layout_error_ref(error, 0);
        false
    } else {
        true
    }
}

/// # Safety
/// `window` must be null or a live `win_T*`, and `error` must be a valid writable `ApiError*`.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_check_split_disallowed_err(
    window: *mut c_void,
    error: *mut c_void,
) -> bool {
    // SAFETY: Caller passes null/live `window` and writable `error` on the editor main thread.
    let (win, err) = unsafe { (LiveWindow::from_raw(window), &mut *error.cast::<ApiError>()) };
    check_split_disallowed_err_live(win, err)
}

pub(super) fn check_split_disallowed_live(window: Option<LiveWindow<'_>>) -> i32 {
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let allowed = check_split_disallowed_err_live(window, &mut error);
    if error.kind != super::ERROR_NONE {
        super::host::show_api_error_ref(&mut error);
    }
    i32::from(allowed)
}

/// # Safety
/// `window` must be null or a live `win_T*` on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_check_split_disallowed(window: *mut c_void) -> i32 {
    // SAFETY: Caller passes null or a live `win_T*` on the editor main thread.
    let win = unsafe { LiveWindow::from_raw(window) };
    check_split_disallowed_live(win)
}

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
fn equal_frame_axis<const HEIGHT: bool>(
    next_window: Option<LiveWindow<'_>>,
    current: bool,
    live_frame: &mut LiveFrameMut<'_>,
    direction: i32,
    mut col: i32,
    mut row: i32,
    mut width: i32,
    mut height: i32,
) {
    use reovim_base::typed_refs::frame as fr;
    live_frame.write(fr::WIDTH, width);
    live_frame.write(fr::HEIGHT, height);
    let equal = direction != i32::from(if HEIGHT { b'h' } else { b'v' });
    let size_field = if HEIGHT { fr::HEIGHT } else { fr::WIDTH };
    let staged_field = if HEIGHT {
        fr::NEW_HEIGHT
    } else {
        fr::NEW_WIDTH
    };
    let wanted = if HEIGHT {
        super::host::wanted_height_val()
    } else {
        super::host::wanted_width_val()
    };
    let minimum_option = if HEIGHT {
        super::host::min_height_val()
    } else {
        super::host::min_width_val()
    };
    let size = if HEIGHT { height } else { width };
    let mut extra_separator = 0;
    let mut total_windows = 0;
    let mut next_size = 0;
    let mut room = 0;
    let mut contains_next = false;
    let no_window = WindowRef::from_raw(usize::MAX as *mut c_void);
    let next_win_ref = next_window.map(LiveWindow::raw);
    if equal {
        let ro_frame = live_frame.as_ref();
        let minimum = frame_minimum_live::<HEIGHT>(ro_frame, no_window);
        extra_separator = if HEIGHT {
            // SAFETY: `cmdline_row()` returns a valid main-thread global pointer.
            let cmdline_row = unsafe { *super::host::cmdline_row() };
            i32::from(
                (row + height >= cmdline_row && super::host::last_status_val() == 0)
                    || global_stl_height() > 0,
            )
        } else {
            i32::from(col + width == super::host::columns_val())
        };
        total_windows = equal_axis_count_live::<HEIGHT>(ro_frame, minimum + extra_separator);
        contains_next = next_win_ref.is_some_and(|w| frame_has_win_live(ro_frame, w));
        let needed = frame_minimum_live::<HEIGHT>(ro_frame, next_win_ref);
        room = size - needed;
        if room < 0 {
            next_size = wanted as i32 + room;
            room = 0;
        } else {
            next_size = -1;
            let mut child = live_frame.child_mut();
            while let Some(mut cm) = child {
                let c = cm.as_ref();
                let has_next = c.next().is_some();
                if fixed_frame_live::<HEIGHT>(c) {
                    let minimum = frame_minimum_live::<HEIGHT>(c, no_window);
                    let mut retained = c.read(size_field);
                    if next_win_ref.is_some_and(|w| frame_has_win_live(c, w)) {
                        room += wanted as i32 - minimum_option as i32;
                        next_size = 0;
                        retained = retained.max(wanted as i32);
                    } else {
                        let separator = if !has_next { extra_separator } else { 0 };
                        total_windows -= equal_axis_count_live::<HEIGHT>(c, minimum + separator);
                    }
                    room -= retained - minimum;
                    if room < 0 {
                        retained += room;
                        room = 0;
                    }
                    cm.write(staged_field, retained);
                }
                child = cm.into_next();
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
                        + i64::from(total_windows - 1)) as i32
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
    let has_parent = live_frame.as_ref().parent().is_some();
    let mut child = live_frame.child_mut();
    while let Some(mut cm) = child {
        let c = cm.as_ref();
        let has_following = c.next().is_some();
        let mut window_count = 1;
        let new_size;
        if !has_following {
            new_size = if HEIGHT { height } else { width };
        } else if !equal {
            new_size = c.read(size_field);
        } else if fixed_frame_live::<HEIGHT>(c) {
            new_size = c.read(staged_field);
            window_count = 0;
        } else {
            let minimum = frame_minimum_live::<HEIGHT>(c, no_window);
            let separator = if !has_following { extra_separator } else { 0 };
            window_count = equal_axis_count_live::<HEIGHT>(c, minimum + separator);
            let needed = frame_minimum_live::<HEIGHT>(c, next_win_ref);
            let has_next = contains_next && next_win_ref.is_some_and(|w| frame_has_win_live(c, w));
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
            || has_parent
            || new_size != c.read(size_field)
            || next_win_ref.is_some_and(|w| frame_has_win_live(c, w))
        {
            win_equal_rec(
                next_window,
                current,
                Some(&mut cm),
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
        child = cm.into_next();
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
fn win_equal_rec(
    next: Option<LiveWindow<'_>>,
    current: bool,
    live_frame: Option<&mut LiveFrameMut<'_>>,
    direction: i32,
    col: i32,
    row: i32,
    width: i32,
    height: i32,
) {
    let Some(live_frame) = live_frame else {
        return;
    };
    match live_frame.as_ref().layout_raw() {
        0 => {
            let (win_row, win_col) = {
                let Some(w) = live_frame.as_ref().win() else {
                    return;
                };
                (w.row(), w.col())
            };
            if leaf_frame_needs_resize(
                live_frame.as_ref().height(),
                live_frame.as_ref().width(),
                win_row,
                win_col,
                height,
                width,
                row,
                col,
            ) {
                if let Some(mut w) = live_frame.win_mut() {
                    w.set_row(row);
                }
                super::frame_new_height_live(live_frame, height, false, false, false);
                if let Some(mut w) = live_frame.win_mut() {
                    w.set_col(col);
                }
                super::frame_new_width_live(live_frame, width, false, false);
                super::host::redraw_live(None);
            }
        }
        1 => equal_frame_axis::<false>(
            next, current, live_frame, direction, col, row, width, height,
        ),
        _ => equal_frame_axis::<true>(
            next, current, live_frame, direction, col, row, width, height,
        ),
    }
}
fn win_equal(next: Option<LiveWindow<'_>>, current: bool, mut direction: i32) {
    if direction == 0 {
        // SAFETY: `super::EQUAL_DIRECTION` points to a valid NUL-terminated `'equalalways'`/`'eadirection'` option string.
        direction = unsafe { i32::from(**super::EQUAL_DIRECTION) };
    }
    let target = next.or_else(super::host::curwin_live);
    let mut top = super::host::topframe_live_mut();
    let top_height = top.as_ref().map_or(0, |f| f.as_ref().height());
    win_equal_rec(
        target,
        current,
        top.as_mut(),
        direction,
        0,
        tabline_height(),
        super::host::columns_val(),
        top_height,
    );
    if !next.is_some_and(super::host::is_window_aucmd) {
        win_fix_scroll(true);
    }
}
export!(live_win reovim_win_equal,win_equal,(current:bool,direction:i32)->());

fn can_close_floating_windows(tab: Option<LiveTabpage<'_>>) -> bool {
    use reovim_base::typed_refs::buf;
    let mut cur = match tab {
        Some(tp) => tp.last_win(),
        None => super::host::lastwin_live(),
    };
    while let Some(w) = cur {
        if !w.is_floating() {
            break;
        }
        if let Some(b) = w.buffer()
            && super::host::is_buffer_changed(b)
            && b.read(buf::WINDOWS) <= 1
            && !buf_hide(Some(b))
        {
            return false;
        }
        cur = w.prev();
    }
    true
}
export!(live_tab reovim_can_close_floating_windows,can_close_floating_windows,()->bool);
fn can_close_in_cmdwin_live(window: *mut c_void, error: &mut ApiError) -> bool {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        if window == super::host::command_win_ptr() {
            reovim_base::editor_globals::set_cmdwin_result(super::CTRL_C);
            return false;
        }
        if window == super::host::cmdwin_old_win_ptr() {
            super::host::layout_error_ref(error, 3);
            return false;
        }
    }
    true
}

/// # Safety
/// `error` must be a valid writable `ApiError*` on the editor main thread.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_can_close_in_cmdwin(
    window: *mut c_void,
    error: *mut c_void,
) -> bool {
    // SAFETY: Caller passes a valid writable `ApiError*` on the editor main thread.
    let err = unsafe { &mut *error.cast::<ApiError>() };
    can_close_in_cmdwin_live(window, err)
}
fn win_close_buffer(window: Option<LiveWindowMut<'_>>, action: i32, abort_if_last: bool) -> bool {
    use reovim_base::typed_refs::{buf, win};
    let Some(mut w) = window else {
        return false;
    };
    // SAFETY: `w` is a live writable `win_T` on the editor main thread.
    unsafe {
        if w.as_ref().buffer().is_some() {
            super::host::reset_syntax(w.as_ptr());
        }
        if let Some(mut b) = w.as_ref().buffer().map(|b| b.raw().as_live_mut())
            && super::host::buffer_type_live(b.as_ref(), false)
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
            let mut reference = BufferRef::default();
            eval_retired::reovim_window_set_buffer_ref(
                (&mut reference as *mut BufferRef).cast(),
                *super::host::current_buf(),
            );
            w.write(win::LOCKED, true);
            result = close_buffer(
                Some(w.as_ref()),
                reovim_base::typed_refs::LiveBufferMut::from_raw(buf_ptr),
                action,
                abort_if_last,
                true,
            );
            if win_valid_any_tab(w.as_ptr()) {
                w.write(win::LOCKED, false);
            }
            if !bufref_valid(&reference) {
                *super::host::current_buf() = *super::host::first_buffer();
            }
        }
        result
    }
}
export!(live_win_mut reovim_win_close_buffer,win_close_buffer,(action:i32,abort_if_last:bool)->bool);
fn win_unclose_buffer(
    live_win: Option<LiveWindowMut<'_>>,
    reference: Option<&BufferRef>,
    decremented: bool,
) {
    use reovim_base::typed_refs::{buf, win};
    let Some(mut w) = live_win else {
        return;
    };
    // SAFETY: `w` is a live writable `win_T` and `reference` is a valid `BufferRef` on the main thread.
    unsafe {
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
                win_init_empty_live(&mut w);
            }
            Some(b)
                if decremented
                    && reference.is_some_and(|r| b.as_ptr() == r.buffer && bufref_valid(r)) =>
            {
                let mut bm = b.raw().as_live_mut();
                let count = bm.read(buf::WINDOWS);
                bm.write(buf::WINDOWS, count + 1);
            }
            Some(_) => {}
        }
    }
}
export!(live_win_mut_bufref reovim_win_unclose_buffer, win_unclose_buffer, (decremented: bool) -> ());
fn trigger_winnewpre() {
    super::host::split_lock_inc(1);
    super::host::close_lock_inc(1);
    super::host::autocmd_null(super::EVENT_WINNEWPRE);
    super::host::split_lock_inc(-1);
    super::host::close_lock_inc(-1);
}
fn do_autocmd_winclosed(live_win: Option<LiveWindow<'_>>) {
    static RECURSIVE: AtomicBool = AtomicBool::new(false);
    // SAFETY: Queries main-thread autocmd event table for `EVENT_WINCLOSED`.
    let has_event = unsafe {
        crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINCLOSED)
    };
    if RECURSIVE.load(Ordering::Relaxed) || !has_event {
        return;
    }
    let Some(live_win) = live_win else {
        return;
    };
    RECURSIVE.store(true, Ordering::Relaxed);
    let name = WindowDecimal::new(i64::from(live_win.handle()));
    super::host::autocmd_named(
        super::EVENT_WINCLOSED,
        Some(name.as_c_str()),
        live_win.buffer(),
    );
    RECURSIVE.store(false, Ordering::Relaxed);
}
export!(live_win reovim_do_autocmd_winclosed,do_autocmd_winclosed,()->());
fn trigger_tabclosedpre(live_tab: Option<LiveTabpage<'_>>) {
    static RECURSIVE: AtomicBool = AtomicBool::new(false);
    let tab = live_tab.map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let previous = super::host::curtab_live().map(LiveTabpage::raw);
    // SAFETY: Queries main-thread autocmd event table for `EVENT_TABCLOSEDPRE`.
    let has_event = unsafe {
        crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_TABCLOSEDPRE)
    };
    if !has_event || RECURSIVE.load(Ordering::Relaxed) {
        return;
    }
    if valid_tabpage(tab) {
        goto_tabpage_tp(live_tab, false, false);
    }
    RECURSIVE.store(true, Ordering::Relaxed);
    super::host::split_lock_inc(1);
    super::host::close_lock_inc(1);
    super::host::autocmd_null(super::EVENT_TABCLOSEDPRE);
    super::host::split_lock_inc(-1);
    super::host::close_lock_inc(-1);
    RECURSIVE.store(false, Ordering::Relaxed);
    let target = previous
        .and_then(find_tabpage_by_ref)
        .or_else(super::host::firsttab_live);
    goto_tabpage_tp(target, false, false);
}
export!(live_tab reovim_trigger_tabclosedpre,trigger_tabclosedpre,()->());

fn swbuf_goto_win_with_buf(buffer: *mut c_void) -> *mut c_void {
    if buffer.is_null() {
        return ptr::null_mut();
    }
    let flags = super::host::switchbuf_flags_val();
    let mut window = ptr::null_mut();
    if flags & crate::value::window::SWITCHBUF_USEOPEN != 0 {
        window = buf_jump_open_win(buffer);
    }
    if window.is_null() && flags & crate::value::window::SWITCHBUF_USETAB != 0 {
        window = buf_jump_open_tab(buffer);
    }
    window
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_swbuf_goto_win_with_buf(buffer: *mut c_void) -> *mut c_void {
    swbuf_goto_win_with_buf(buffer)
}

fn may_open_tabpage() -> i32 {
    let tab_mod = super::host::tab_modifier_val();
    let number = if tab_mod == 0 {
        reovim_base::editor_globals::postponed_split_tab()
    } else {
        tab_mod
    };
    if number == 0 {
        return 0;
    }
    super::host::set_tab_modifier(0);
    reovim_base::editor_globals::set_postponed_split_tab(0);
    let status = i32::from(win_new_tabpage_empty(number, true));
    if status != 0 {
        super::host::autocmd(super::EVENT_TABNEWENTERED);
    }
    status
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_may_open_tabpage() -> i32 {
    may_open_tabpage()
}
fn close_windows(live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>, keep_current: bool) {
    use reovim_base::typed_refs::{LiveTabpage, buf, tab as tb, win};
    let buffer = live_buf.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `live_buf` is null or a live `buf_T` on the editor main thread.
    unsafe {
        *super::host::redrawing_disabled() += 1;
        'closing: {
            let mut window = *super::host::last_win();
            while let Some(live_win) = LiveWindow::from_raw(window) {
                if !super::host::lastwin_live().is_some_and(super::host::is_window_aucmd)
                    && super::one_window_live(live_win, None)
                {
                    break;
                }
                let win_buf = live_win.buffer();
                if win_buf.is_some_and(|b| b.as_ptr() == buffer && b.read(buf::LOCKED) <= 0)
                    && (!keep_current || window != *super::host::current_win())
                    && !live_win.read(win::LOCKED)
                {
                    if window_layout_locked(crate::value::window::COMMAND_SIZE) {
                        break 'closing;
                    }
                    if win_close(Some(live_win), false, false) == 0 {
                        break;
                    }
                    window = *super::host::last_win();
                } else {
                    window = live_win.read(win::PREV);
                }
            }
            let mut tab = *super::host::first_tab();
            while let Some(live_tab) = LiveTabpage::from_raw(tab) {
                let mut next = live_tab.read(tb::NEXT);
                if tab != *super::host::current_tab() {
                    window = live_tab.read(tb::LAST);
                    while let Some(live_win) = LiveWindow::from_raw(window) {
                        let win_buf = live_win.buffer();
                        if win_buf.is_some_and(|b| b.as_ptr() == buffer && b.read(buf::LOCKED) <= 0)
                            && !live_win.read(win::LOCKED)
                        {
                            if window_layout_locked(crate::value::window::COMMAND_SIZE) {
                                break 'closing;
                            }
                            if !win_close_othertab(
                                Some(live_win),
                                0,
                                reovim_base::typed_refs::LiveTabpage::from_raw(tab),
                                false,
                            ) {
                                break 'closing;
                            }
                            next = *super::host::first_tab();
                            break;
                        }
                        window = live_win.read(win::PREV);
                    }
                }
                tab = next;
            }
        }
        *super::host::redrawing_disabled() -= 1;
    }
}
export!(live_buf reovim_close_windows,close_windows,(keep_current:bool)->());
fn close_last_window_tabpage(
    live_win: Option<LiveWindow<'_>>,
    mut free_buffer: bool,
    previous: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) -> bool {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    if super::host::firstwin_live() != super::host::lastwin_live() {
        return false;
    }
    let old_buffer = super::host::curbuf_live().map(LiveBuffer::raw);
    let live_buf = live_win.and_then(|w| w.buffer());
    if live_buf.is_some_and(|b| !b.read(buf::TERMINAL).is_null()) {
        free_buffer = false;
    }
    goto_tabpage_tp(alt_tabpage_selected(), false, live_buf.is_some());
    if super::host::curtab_live() != previous
        && let Some(prev_tp) = previous
        && valid_tabpage(prev_tp.as_ptr())
        && prev_tp.first_win() == live_win
    {
        win_close_othertab(live_win, i32::from(free_buffer), previous, false);
    }
    entering_window(super::host::curwin_live());
    super::host::autocmd(super::EVENT_WINENTER);
    super::host::autocmd(super::EVENT_TABENTER);
    if old_buffer != super::host::curbuf_live().map(LiveBuffer::raw) {
        super::host::autocmd(super::EVENT_BUFENTER);
    }
    true
}
export!(live_win_tab reovim_close_last_window_tabpage, close_last_window_tabpage, (free_buffer: bool) -> bool);

fn win_fix_current_dir() {
    use reovim_base::typed_refs::{LiveTabpage, tab as tb, win};
    // SAFETY: Synchronizes process working directory with live window/tabpage globals on the main thread.
    unsafe {
        let local = LiveWindow::from_raw(*super::host::current_win())
            .map_or(ptr::null_mut(), |w| w.read(win::LOCALDIR));
        let new_dir = if local.is_null() {
            LiveTabpage::from_raw(*super::host::current_tab())
                .map_or(ptr::null_mut(), |tp| tp.read(tb::LOCALDIR))
        } else {
            local
        };
        // Without a local target or saved global directory, cwd is never consumed.
        if new_dir.is_null() && (*super::GLOBAL_DIR).is_null() {
            return;
        }
        let mut stack = [0u8; 4096];
        let mut dynamic = Vec::<u8>::new();
        let cwd = if crate::value::window::PATH_SIZE <= 4096 {
            stack.as_mut_ptr()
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
            let new_dir_cstr = CStr::from_ptr(new_dir.cast());
            let cwd_cstr = CStr::from_ptr(cwd.cast());
            let differs = eval_retired::reovim_window_path_compare(new_dir_cstr, cwd_cstr) != 0;
            if *super::host::acd() == 0 && differs {
                let scope = i32::from(
                    LiveWindow::from_raw(*super::host::current_win())
                        .is_none_or(|w| w.read(win::LOCALDIR).is_null()),
                );
                eval_retired::reovim_window_dirchanged(new_dir_cstr, scope, true);
            }
            if super::host::chdir(new_dir_cstr) == 0 && *super::host::acd() == 0 && differs {
                let scope = i32::from(
                    LiveWindow::from_raw(*super::host::current_win())
                        .is_none_or(|w| w.read(win::LOCALDIR).is_null()),
                );
                eval_retired::reovim_window_dirchanged(new_dir_cstr, scope, false);
            }
            *super::LAST_CHDIR_REASON = ptr::null_mut();
            eval_retired::reovim_window_shorten_names();
        } else if !(*super::GLOBAL_DIR).is_null() {
            let global_cstr = CStr::from_ptr((*super::GLOBAL_DIR).cast());
            let cwd_cstr = CStr::from_ptr(cwd.cast());
            let differs = eval_retired::reovim_window_path_compare(global_cstr, cwd_cstr) != 0;
            if *super::host::acd() == 0 && differs {
                eval_retired::reovim_window_dirchanged(global_cstr, 2, true);
            }
            if super::host::chdir(global_cstr) == 0 && *super::host::acd() == 0 && differs {
                eval_retired::reovim_window_dirchanged(global_cstr, 2, false);
            }
            crate::allocation::xfree((*super::GLOBAL_DIR).cast());
            *super::GLOBAL_DIR = ptr::null_mut();
            *super::LAST_CHDIR_REASON = ptr::null_mut();
            eval_retired::reovim_window_shorten_names();
        }
    }
}
export!(safe reovim_win_fix_current_dir,win_fix_current_dir,()->());
fn aucmd_window_slot(index: usize) -> *mut *mut c_void {
    use reovim_base::typed_refs::{LiveAucmdWinMut, aucmd_win};
    // SAFETY: `AUCMD_ITEMS`/`AUCMD_COUNT` are live main-thread globals and `index < count` is bounds-checked below.
    unsafe {
        let items = (*super::AUCMD_ITEMS).cast::<RawAucmdWin>();
        let count = *super::AUCMD_COUNT;
        if items.is_null() || index >= count {
            return ptr::null_mut();
        }
        let entries = core::slice::from_raw_parts_mut(items, count);
        LiveAucmdWinMut::from_raw(ptr::from_mut(&mut entries[index]).cast())
            .map_or(ptr::null_mut(), |a| a.field_ptr(aucmd_win::WINDOW))
    }
}
fn win_free_all() {
    // SAFETY: Tears down all live windows and tabpages on editor shutdown on the main thread.
    unsafe {
        reovim_base::editor_globals::set_cmdwin_type(0);
        *super::host::cmdwin_buffer() = ptr::null_mut();
        *super::host::command_win() = ptr::null_mut();
        *super::host::cmdwin_old_win() = ptr::null_mut();
        while super::host::firsttab_live()
            .and_then(reovim_base::typed_refs::LiveTabpage::next)
            .is_some()
        {
            super::host::close_current_tab();
        }
        while let Some(lw) = super::host::lastwin_live()
            && lw.is_floating()
        {
            let window = lw.as_ptr();
            win_remove(LiveWindowMut::from_raw(window).as_mut(), None);
            let mut direction = 0;
            win_free_mem(Some(lw), Some(&mut direction), None);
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
                win_free_mem(LiveWindow::from_raw(window), Some(&mut direction), None);
                *aucmd_window_slot(index) = ptr::null_mut();
            }
            index += 1;
        }
        eval_retired::reovim_window_destroy_aucmd_vec();
        while let Some(first) = super::host::firstwin_live() {
            let mut direction = 0;
            win_free_mem(Some(first), Some(&mut direction), None);
        }
        *super::host::current_win() = ptr::null_mut();
    }
}
export!(safe reovim_win_free_all,win_free_all,()->());

fn merge_win_config(
    dst: &mut crate::value::abi_types::Config,
    src: &crate::value::abi_types::Config,
) {
    // SAFETY: `dst` and `src` are initialized, non-aliasing `Config` references on the main thread.
    unsafe {
        if dst.title_chunks.items != src.title_chunks.items {
            super::host::clear_virttext(ptr::addr_of_mut!(dst.title_chunks).cast());
        }
        if dst.footer_chunks.items != src.footer_chunks.items {
            super::host::clear_virttext(ptr::addr_of_mut!(dst.footer_chunks).cast());
        }
    }
    *dst = *src;
}
/// # Safety
/// `destination` and `source` are valid initialized `Config*` pointers (which may alias).
pub unsafe extern "C" fn reovim_merge_win_config(destination: *mut c_void, source: *mut c_void) {
    use crate::value::abi_types::Config;
    let dst = destination.cast::<Config>();
    let src = source.cast::<Config>();
    if dst.is_null() || src.is_null() || ptr::eq(dst, src) {
        return;
    }
    // SAFETY: `dst` and `src` are non-null, non-aliasing initialized `Config` pointers.
    unsafe { merge_win_config(&mut *dst, &*src) };
}
fn clear_float_config(cfg: &mut crate::value::abi_types::Config, free_fields: bool) {
    use crate::value::abi_types::Config;
    let style = cfg.style;
    let command_offset = cfg.cmdline_offset;
    if free_fields {
        let default = Config::default();
        merge_win_config(cfg, &default);
    } else {
        *cfg = Config::default();
    }
    cfg.style = style;
    cfg.cmdline_offset = command_offset;
}
/// # Safety
/// `config` is null or a valid writable `Config*` on the editor main thread.
pub unsafe extern "C" fn reovim_clear_float_config(config: *mut c_void, free_fields: bool) {
    // SAFETY: Caller guarantees `config` is null or a valid writable `Config*`.
    if let Some(cfg) = unsafe { config.cast::<crate::value::abi_types::Config>().as_mut() } {
        clear_float_config(cfg, free_fields);
    }
}

fn alloc_tabpage() -> *mut c_void {
    use reovim_base::typed_refs::{LiveTabpageMut, tab};
    static LAST_HANDLE: AtomicI32 = AtomicI32::new(0);
    // SAFETY: Main-thread allocation and registration of a new `tabpage_T`.
    unsafe {
        let raw = crate::allocation::xcalloc(1, super::TAB_SIZE);
        let Some(mut tp) = LiveTabpageMut::from_raw(raw) else {
            return ptr::null_mut();
        };
        let handle = LAST_HANDLE.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        tp.write(tab::HANDLE, handle);
        retired::reovim_window_register_tab(tp.as_ptr());
        let vars = reovim_tv_dict_alloc();
        tp.write(tab::VARS, vars.cast());
        super::host::init_vars(&mut *vars, &mut tp, tab::WINVAR);
        tp.write(tab::DIFF_INVALID, 1);
        tp.write(tab::CH_USED, *super::host::command_height());
        tp.as_ptr()
    }
}
export!(safe reovim_alloc_tabpage,alloc_tabpage,()->*mut c_void);
fn win_alloc(after: Option<LiveWindow<'_>>, hidden: bool) -> *mut c_void {
    use reovim_base::typed_refs::{LiveWindowMut, win};
    let after = after.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    // SAFETY: Main-thread allocation and initialization of a new `win_T`.
    unsafe {
        let raw = crate::allocation::xcalloc(1, super::WIN_SIZE);
        let Some(mut w) = LiveWindowMut::from_raw(raw) else {
            return ptr::null_mut();
        };
        let next_id = retired::reovim_window_last_win_id()
            .fetch_add(1, core::sync::atomic::Ordering::Relaxed)
            .wrapping_add(1);
        w.write(win::HANDLE, next_id);
        retired::reovim_window_register_window(w.as_ptr());
        w.write(win::GRID_MOUSE, true);
        if let Some(live_grid) =
            reovim_base::typed_refs::LiveScreenGridMut::from_raw(w.field_ptr(win::GRID))
        {
            super::host::assign_grid(live_grid);
        }
        let vars = reovim_tv_dict_alloc();
        w.write(win::VARS, vars.cast());
        super::host::init_vars(&mut *vars, &mut w, win::WINVAR);
        crate::value::window::eval_retired::reovim_window_block(true);
        if !hidden {
            let mut tab = ptr::null_mut();
            if !after.is_null() {
                tab = win_find_tabpage(after);
                if tab == *super::host::current_tab() {
                    tab = ptr::null_mut();
                }
            }
            win_append(
                LiveWindowMut::from_raw(after),
                LiveWindowMut::from_raw(w.as_ptr()),
                LiveTabpageMut::from_raw(tab),
            );
        }
        w.write(win::COL, 0);
        w.write(win::WIDTH, *super::host::columns());
        w.write(win::TOPLINE, 1);
        w.write(win::TOPFILL, 0);
        w.write(win::BOTLINE, 2);
        let mut cursor = w.read(win::CURSOR);
        cursor.line = 1;
        w.write(win::CURSOR, cursor);
        w.write(win::SCBIND_POS, 1);
        w.write(win::FLOATING, false);
        crate::value::window::eval_retired::reovim_window_init_config(w.field_ptr(win::CONFIG));
        w.write(win::VIEWPORT_INVALID, true);
        w.write(win::VIEWPORT_TOPLINE, 1);
        w.write(win::NS_HL, -1);
        eval_retired::reovim_window_init_namespace_set(&mut w);
        for opt in [
            win::SCROLLOFF,
            win::ALL_SCROLLOFF,
            win::SIDE_SCROLL,
            win::ALL_SIDESCROLLOFF,
        ] {
            w.write(opt, -1);
        }
        w.write(win::FRACTION, 0);
        w.write(win::PREV_FRACTION_ROW, -1);
        super::host::init_folds(w.as_ptr());
        crate::value::window::eval_retired::reovim_window_block(false);
        w.write(win::NEXT_MATCH_ID, 1000);
        w.as_ptr()
    }
}
export!(live_win reovim_win_alloc,win_alloc,(hidden:bool)->*mut c_void);
fn new_frame_live(w: &mut LiveWindowMut<'_>) {
    use reovim_base::typed_refs::{LiveFrameMut, frame as fr, win};
    // SAFETY: `w` is a live writable `win_T` on the editor main thread.
    unsafe {
        let raw_frame = crate::allocation::xcalloc(1, super::FRAME_SIZE);
        let Some(mut f) = LiveFrameMut::from_raw(raw_frame) else {
            return;
        };
        w.write(win::FRAME, f.as_ptr());
        f.write(fr::LAYOUT, 0);
        f.write(fr::WIN, w.as_ptr());
    }
}
fn new_frame(live_win: Option<LiveWindowMut<'_>>) {
    if let Some(mut w) = live_win {
        new_frame_live(&mut w);
    }
}
export!(live_win_mut reovim_new_frame,new_frame,()->());
fn win_alloc_firstwin(old: Option<LiveWindow<'_>>) -> i32 {
    use reovim_base::typed_refs::{
        LiveBufferMut, LiveFrameMut, LiveWindowMut, buf, frame as fr, win,
    };
    // SAFETY: Main-thread initialization of the first window, buffer, and top frame.
    unsafe {
        let first_win_ptr = win_alloc(None, false);
        *super::host::current_win() = first_win_ptr;
        let Some(mut cw) = LiveWindowMut::from_raw(first_win_ptr) else {
            return 0;
        };
        match old {
            None => {
                let new_buf_ptr = super::host::new_buffer();
                *super::host::current_buf() = new_buf_ptr;
                let Some(mut cb) = LiveBufferMut::from_raw(new_buf_ptr) else {
                    return 0;
                };
                cw.write(win::BUFFER, cb.as_ptr());
                cw.write(win::SYNTAX, cb.field_ptr(buf::SYNBLOCK));
                cb.write(buf::WINDOWS, 1);
                cw.write(win::ALIST, super::GLOBAL_ALIST);
                win_init_empty_live(&mut cw);
            }
            Some(old_live) => {
                win_init_live(&mut cw, old_live, 0);
                cw.write(win::SCROLLBIND, 0);
                cw.write(win::CURSORBIND, 0);
            }
        }
        new_frame_live(&mut cw);
        let top_ptr = cw.read(win::FRAME);
        *super::host::topframe() = top_ptr;
        if let Some(mut top) = LiveFrameMut::from_raw(top_ptr) {
            top.write(fr::WIDTH, super::host::columns_val());
            top.write(
                fr::HEIGHT,
                super::host::rows_val()
                    - super::host::command_height_val() as i32
                    - global_stl_height(),
            );
        }
        1
    }
}
export!(live_win reovim_win_alloc_firstwin,win_alloc_firstwin,()->i32);
fn win_alloc_first() {
    // SAFETY: Allocates the initial window and tabpage on editor startup on the main thread.
    unsafe {
        if win_alloc_firstwin(None) == 0 {
            std::process::abort();
        }
        *super::host::first_tab() = alloc_tabpage();
        *super::host::current_tab() = *super::host::first_tab();
        if let Some(mut first_tab) = LiveTabpageMut::from_raw(*super::host::first_tab()) {
            unuse_tabpage_live(&mut first_tab);
        }
    }
}
export!(safe reovim_win_alloc_first,win_alloc_first,()->());

fn win_free(
    live_win: Option<LiveWindowMut<'_>>,
    live_tab: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) {
    use reovim_base::typed_refs::{
        LiveBufferMut, LiveTabpageMut, LiveWinInfoMut, buf, tab as tb, win, wininfo,
    };
    let Some(mut live_win) = live_win else {
        return;
    };
    let window = live_win.as_ptr();
    let tab = live_tab.map_or(
        ptr::null_mut(),
        reovim_base::typed_refs::LiveTabpage::as_ptr,
    );
    // SAFETY: Caller transfers ownership of `live_win` being torn down on the editor main thread.
    unsafe {
        retired::reovim_window_unregister_window(window);
        super::host::clear_folds(window);
        eval_retired::reovim_window_unlink_alist(live_win.read(win::ALIST));
        crate::value::window::eval_retired::reovim_window_block(true);
        eval_retired::reovim_window_destroy_namespace_set(&mut live_win);
        for opt_field in [win::OPTIONS, win::ALL_OPTIONS] {
            super::host::clear_options(live_win.field_ptr(opt_field));
        }
        for ptr_field in [win::MULTISPACE, win::LEADMULTISPACE] {
            crate::allocation::xfree(live_win.read(ptr_field));
        }
        let variables = live_win.read(win::VARS).cast::<Dict>();
        super::host::vars_clear(ptr::addr_of_mut!((*variables).table));
        crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*variables).table));
        super::host::unref_var_dict(variables);
        if *super::host::prev_win() == window {
            *super::host::prev_win() = ptr::null_mut();
        }
        let mut page = LiveTabpageMut::from_raw(*super::host::first_tab());
        while let Some(mut live_tab) = page {
            if live_tab.read(tb::PREV) == window {
                live_tab.write(tb::PREV, ptr::null_mut());
            }
            page = live_tab.into_linked_mut(tb::NEXT);
        }
        crate::allocation::xfree(live_win.read(win::LINES));
        let tag_len = usize::try_from(live_win.read(win::TAGSTACK_LEN)).unwrap_or(0);
        let tagstack = core::slice::from_raw_parts_mut(
            live_win.field_ptr(win::TAGSTACK).cast::<RawTagEntry>(),
            tag_len,
        );
        for entry in tagstack {
            eval_retired::reovim_window_clear_tag_entry(ptr::from_mut(entry).cast());
        }
        for dir_field in [win::LOCALDIR, win::PREVDIR] {
            crate::allocation::xfree(live_win.read(dir_field).cast());
        }
        for (items_f, size_f) in [
            (win::STATUS_CLICK, win::STATUS_CLICK_SIZE),
            (win::BAR_CLICK, win::BAR_CLICK_SIZE),
            (win::STATUSCOL_CLICK, win::STATUSCOL_CLICK_SIZE),
        ] {
            let pointer = live_win.read(items_f);
            super::host::clear_click(pointer.cast(), live_win.read(size_f));
            crate::allocation::xfree(pointer);
        }
        let win_style = live_win.read(win::CONFIG_STYLE);
        let mut buffer = LiveBufferMut::from_raw(*super::host::first_buffer());
        while let Some(mut live_buf) = buffer {
            let count = live_buf.read(buf::INFOS_SIZE);
            let items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
            let mut matched = ptr::null_mut();
            let mut matched_index = count;
            let mut null_index = count;
            if count > 0 && !items.is_null() {
                let infos = core::slice::from_raw_parts(items, count);
                for (index, &raw_info) in infos.iter().enumerate() {
                    if let Some(wi) = reovim_base::typed_refs::LiveWinInfo::from_raw(raw_info) {
                        let owner = wi.read(wininfo::WINDOW);
                        if owner == window {
                            matched = raw_info;
                            matched_index = index;
                        } else if owner.is_null() {
                            null_index = index;
                        }
                    }
                }
            }
            if let Some(mut wi) = LiveWinInfoMut::from_raw(matched) {
                wi.write(wininfo::WINDOW, ptr::null_mut());
                if win_style == super::MINIMAL_STYLE && wi.read(wininfo::OPTSET) {
                    super::host::clear_options(wi.field_ptr(wininfo::OPTIONS));
                    super::host::delete_folds(
                        live_buf.as_ptr(),
                        wi.field_ptr(wininfo::FOLDS).cast(),
                    );
                    wi.write(wininfo::OPTSET, false);
                }
                let cur_len = live_buf.read(buf::INFOS_SIZE);
                let cur_items = live_buf.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
                if null_index < cur_len && !cur_items.is_null() {
                    let removed = null_index.max(matched_index);
                    let victim = core::slice::from_raw_parts(cur_items, cur_len)[removed];
                    free_wininfo(
                        reovim_base::typed_refs::LiveWinInfoMut::from_raw(victim),
                        Some(live_buf.as_ref()),
                    );
                    let new_len = cur_len - 1;
                    live_buf.write(buf::INFOS_SIZE, new_len);
                    if removed < new_len {
                        let infos_mut = core::slice::from_raw_parts_mut(cur_items, cur_len);
                        infos_mut.copy_within((removed + 1)..cur_len, removed);
                    }
                }
            }
            buffer = live_buf.into_linked_mut(buf::NEXT);
        }
        let cfg = &mut *live_win
            .field_ptr(win::CONFIG)
            .cast::<crate::value::abi_types::Config>();
        super::host::clear_virttext(ptr::addr_of_mut!(cfg.title_chunks).cast());
        super::host::clear_virttext(ptr::addr_of_mut!(cfg.footer_chunks).cast());
        super::host::clear_matches(window);
        super::host::free_jumps(window);
        eval_retired::reovim_window_free_quickfix(window);
        crate::allocation::xfree(live_win.read(win::COLORCOLUMNS).cast());
        win_free_grid_live(&mut live_win, false);
        if win_valid_any_tab(window) {
            win_remove(Some(&mut live_win), LiveTabpageMut::from_raw(tab));
        }
        if reovim_base::editor_globals::autocmd_busy() != 0 {
            live_win.write(win::NEXT, *super::PENDING_FREE_WIN);
            *super::PENDING_FREE_WIN = window;
        } else {
            crate::allocation::xfree(window);
        }
        crate::value::window::eval_retired::reovim_window_block(false);
    }
}
/// # Safety
/// Caller transfers ownership of `window` (if non-null) on the editor main thread.
pub unsafe extern "C" fn reovim_win_free(window: *mut c_void, tab: *mut c_void) {
    // SAFETY: Caller guarantees `window` and `tab` are null or live pointers on the main thread.
    let (live_win, live_tab) = unsafe {
        (
            LiveWindowMut::from_raw(window),
            reovim_base::typed_refs::LiveTabpage::from_raw(tab),
        )
    };
    win_free(live_win, live_tab);
}

fn win_enter_ext(target_win: Option<LiveWindow<'_>>, flags: i32) {
    use reovim_base::typed_refs::win;
    let Some(target_win) = target_win else {
        return;
    };
    let wp = target_win.as_ptr();
    // SAFETY: `target_win` is a live `win_T` on the editor main thread.
    unsafe {
        let invalid = flags & super::ENTER_INVALID != 0;
        if wp == *super::host::current_win() && !invalid {
            return;
        }
        let mut other_buffer = false;
        if !invalid {
            leaving_window(super::host::curwin_live());
        }
        if !invalid && flags & crate::value::window::LEAVE_AUTOCMD != 0 {
            if target_win.read(win::BUFFER) != *super::host::current_buf() {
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
            && target_win.read(win::BUFFER) != *super::host::current_buf()
        {
            super::host::sync_undo();
        }
        if **super::SPLIT_KEEP == b'c' && !invalid {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*super::host::current_win());
        }
        let buffer = target_win.read(win::BUFFER);
        if let Some(target_buf) = target_win.buffer()
            && buffer != *super::host::current_buf()
        {
            super::host::copy_buffer_options(target_buf);
        }
        if !invalid {
            *super::host::prev_win() = *super::host::current_win();
            if let Some(mut cw) = super::host::curwin_live_mut() {
                cw.write(win::REDR_STATUS, true);
            }
        }
        *super::host::current_win() = wp;
        *super::host::current_buf() = buffer;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp);
        if !crate::value::window::eval_retired::reovim_window_virtual_active(wp)
            && let Some(mut dst_win) = LiveWindowMut::from_raw(wp)
        {
            let mut cursor = dst_win.read(win::CURSOR);
            cursor.extra = 0;
            dst_win.write(win::CURSOR, cursor);
        }
        if **super::SPLIT_KEEP == b'c' {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();
        } else {
            win_fix_cursor(super::host::real_state() & super::NORMAL_MODES != 0);
        }
        win_fix_current_dir();
        entering_window(super::host::curwin_live());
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
        if let Some(mut cw) = super::host::curwin_live_mut() {
            cw.write(win::REDR_STATUS, true);
        }
        reovim_base::editor_globals::set_redraw_tabline(true);
        if reovim_base::editor_globals::restart_edit() != 0 {
            redraw_level_live(super::host::curwin_live(), super::UPDATE_VALID);
        }
        if let Some(current) = super::host::curwin_live() {
            if current.read(win::NORMAL_ATTR) != current.read(win::NORMALNC_ATTR) {
                redraw_level_live(Some(current), crate::value::window::UPDATE_INVALID);
            }
            if let Some(previous) = super::host::prevwin_live()
                && previous.read(win::NORMAL_ATTR) != previous.read(win::NORMALNC_ATTR)
            {
                redraw_level_live(Some(previous), crate::value::window::UPDATE_INVALID);
            }
            if i64::from(current.read(win::HEIGHT)) < super::host::wanted_height_val()
                && current.read(win::FIXHEIGHT) == 0
                && !current.is_floating()
            {
                win_setheight_win(
                    super::host::wanted_height_val() as i32,
                    super::host::curwin_live_mut(),
                );
            } else if current.read(win::HEIGHT) == 0 {
                win_setheight_win(1, super::host::curwin_live_mut());
            }
            if let Some(current) = super::host::curwin_live()
                && i64::from(current.read(win::WIDTH)) < super::host::wanted_width_val()
                && current.read(win::FIXWIDTH) == 0
                && !current.is_floating()
            {
                win_setwidth_win(
                    super::host::wanted_width_val() as i32,
                    super::host::curwin_live_mut(),
                );
            }
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_setmouse();
        super::host::autochdir();
    }
}
export!(live_win reovim_win_enter_ext,win_enter_ext,(flags:i32)->());

fn win_new_tabpage(
    after: i32,
    filename_cstr: Option<&CStr>,
    enter: bool,
    first: Option<&mut *mut c_void>,
) -> *mut c_void {
    use reovim_base::typed_refs::{LiveTabpage, LiveTabpageMut, buf, tab as tb, win};
    // SAFETY: Allocates and inserts a new `tabpage_T` on the editor main thread.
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
            if leave_tabpage(super::host::curbuf_live(), true) == 0 {
                crate::allocation::xfree(tab.cast());
                return ptr::null_mut();
            }
        } else {
            if let Some(mut cur_tab) = super::host::curtab_live_mut() {
                unuse_tabpage_live(&mut cur_tab);
            }
            if let Some(mut ct) = LiveTabpageMut::from_raw(*super::host::current_tab()) {
                ct.write(tb::OLD_ROWS, rows_available() as i32);
            }
            *super::host::first_win() = ptr::null_mut();
            *super::host::last_win() = ptr::null_mut();
        }
        if let (Some(mut new_tab), Some(old_tab)) =
            (LiveTabpageMut::from_raw(tab), LiveTabpage::from_raw(old))
        {
            copy_live_string(&mut new_tab, old_tab, tb::LOCALDIR);
        }
        *super::host::current_tab() = tab;
        let old_curwin =
            LiveTabpage::from_raw(old).map_or(ptr::null_mut(), |t| t.read(tb::CURRENT));
        let result = win_alloc_firstwin(LiveWindow::from_raw(old_curwin));
        debug_assert_eq!(result, 1);
        if let Some(first_slot) = first {
            *first_slot = *super::host::current_win();
        }
        let mut live_tab = LiveTabpageMut::from_raw(tab).expect("allocated tabpage");
        if after == 1 {
            live_tab.write(tb::NEXT, *super::host::first_tab());
            *super::host::first_tab() = tab;
        } else {
            let mut previous = old;
            if after > 0 {
                previous = *super::host::first_tab();
                let mut n = 2;
                while let Some(prev_tab) = LiveTabpage::from_raw(previous)
                    && let Some(next_tab) = prev_tab.next()
                    && n < after
                {
                    previous = next_tab.as_ptr();
                    n += 1;
                }
            }
            if let Some(mut prev_tab) = LiveTabpageMut::from_raw(previous) {
                let prev_next = prev_tab.read(tb::NEXT);
                live_tab.write(tb::NEXT, prev_next);
                prev_tab.write(tb::NEXT, tab);
            }
        }
        let cur_win_ptr = *super::host::current_win();
        for field_off in [tb::FIRST, tb::LAST, tb::CURRENT] {
            live_tab.write(field_off, cur_win_ptr);
        }
        win_init_size();
        let row = tabline_height();
        if let Some(mut fw) = LiveWindowMut::from_raw(*super::host::first_win()) {
            fw.write(win::ROW, row);
            fw.write(win::PREV_ROW, row);
        }
        win_comp_scroll(super::host::curwin_live_mut());
        live_tab.write(tb::FRAME, *super::host::topframe());
        last_status(false);
        let terminal =
            super::host::curbuf_live().map_or(ptr::null_mut(), |b| b.read(buf::TERMINAL));
        if !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        if enter {
            redraw_level_live(None, crate::value::window::UPDATE_INVALID);
            tabpage_check_windows(LiveTabpage::from_raw(old));
            *super::host::lastused_tab() = old;
            entering_window(super::host::curwin_live());
            super::host::autocmd(crate::value::window::EVENT_WINNEW);
            super::host::autocmd(super::EVENT_WINENTER);
            super::host::autocmd_named(
                super::EVENT_TABNEW,
                filename_cstr,
                super::host::curbuf_live(),
            );
            super::host::autocmd(super::EVENT_TABENTER);
        } else {
            if let Some(mut cur_tab) = super::host::curtab_live_mut() {
                unuse_tabpage_live(&mut cur_tab);
            }
            use_tabpage_live(LiveTabpage::from_raw(old));
            reovim_base::editor_globals::set_redraw_tabline(true);
            if super::host::curtab_live()
                .is_some_and(|ct| i64::from(ct.read(tb::OLD_ROWS)) != rows_available())
            {
                win_new_screen_rows();
            }
            let mut switch = SwitchWin::default();
            let result = switch_win_noblock(&mut switch, live_tab.read(tb::CURRENT), tab, true);
            debug_assert_eq!(result, 1);
            super::host::autocmd(crate::value::window::EVENT_WINNEW);
            super::host::autocmd_named(
                super::EVENT_TABNEW,
                filename_cstr,
                super::host::curbuf_live(),
            );
            restore_win_noblock_live(&mut switch, true);
        }
        tab
    }
}
export!(new_tabpage reovim_win_new_tabpage, win_new_tabpage);

fn close_others(message: i32, force: i32) {
    use reovim_base::typed_refs::win;
    // SAFETY: Closes non-current windows in the live tabpage on the editor main thread.
    unsafe {
        let old = *super::host::current_win();
        if LiveWindow::from_raw(old).is_some_and(|w| w.read(win::FLOATING_WIN)) {
            if message != 0 && reovim_base::editor_globals::autocmd_busy() == 0 {
                super::host::close_others_message(0);
            }
            return;
        }
        if one_window(*super::host::first_win(), ptr::null_mut())
            && !LiveWindow::from_raw(*super::host::last_win())
                .is_some_and(|w| w.read(win::FLOATING_WIN))
        {
            if message != 0 && reovim_base::editor_globals::autocmd_busy() == 0 {
                super::host::close_others_message(1);
            }
            return;
        }
        let mut window = *super::host::first_win();
        while tabpage_win_valid(*super::host::current_tab(), window) {
            let Some(mut live_win) = LiveWindowMut::from_raw(window) else {
                break;
            };
            let mut next = live_win.read(win::NEXT);
            if old != *super::host::current_win()
                && tabpage_win_valid(*super::host::current_tab(), old)
            {
                *super::host::current_win() = old;
                *super::host::current_buf() =
                    LiveWindow::from_raw(old).map_or(ptr::null_mut(), |w| w.read(win::BUFFER));
            }
            if window == *super::host::current_win() {
                window = next;
                continue;
            }
            if !buf_valid(live_win.read(win::BUFFER))
                && tabpage_win_valid(*super::host::current_tab(), window)
            {
                live_win.write(win::BUFFER, ptr::null_mut());
                win_close(Some(live_win.as_ref()), false, false);
                window = next;
                continue;
            }
            let abandon = super::host::can_abandon(live_win.read(win::BUFFER), force != 0);
            if !tabpage_win_valid(*super::host::current_tab(), window) {
                window = *super::host::first_win();
                continue;
            }
            if !abandon {
                if message != 0
                    && (*super::CONFIRM != 0 || *super::COMMAND_FLAGS & super::CONFIRM_FLAG != 0)
                    && *super::WRITE_ENABLED != 0
                {
                    if let Some(wb) = live_win.as_ref().buffer() {
                        super::host::dialog_changed(wb);
                    }
                    if !tabpage_win_valid(*super::host::current_tab(), window) {
                        next = *super::host::first_win();
                        window = next;
                        continue;
                    }
                }
                if crate::value::window::eval_retired::reovim_window_buffer_changed(
                    live_win.read(win::BUFFER),
                ) {
                    window = next;
                    continue;
                }
            }
            let buffer = live_win.read(win::BUFFER);
            win_close(
                Some(live_win.as_ref()),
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
export!(safe reovim_close_others,close_others,(message:i32,force:i32)->());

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

fn command_height() {
    // SAFETY: Adjusts topframe and window heights for `cmdheight` on the editor main thread.
    unsafe {
        let mut old = super::host::curtab_live()
            .map_or(0, |tp| tp.read(reovim_base::typed_refs::tab::CH_USED))
            as i32;
        let mut frame = find_cmdheight_resize_frame_live(super::host::columns_val())
            .map_or(ptr::null_mut(), reovim_base::typed_refs::FrameRef::as_ptr);
        while super::host::command_height_val() > i64::from(old)
            && retired::reovim_window_command_frame().load(core::sync::atomic::Ordering::Relaxed)
        {
            let Some(live_fr) = LiveFrameMut::from_raw(frame) else {
                super::host::error(5, "");
                *super::host::command_height().cast_mut() = i64::from(old);
                break;
            };
            let amount = ((super::host::command_height_val() - i64::from(old)) as i32).min(
                live_fr.as_ref().height() - frame_minimum_live::<true>(live_fr.as_ref(), None),
            );
            let prev = live_fr
                .as_ref()
                .prev()
                .map_or(ptr::null_mut(), LiveFrame::as_ptr);
            super::frame_add_height_live(live_fr, -amount);
            old += amount;
            frame = prev;
        }
        if super::host::command_height_val() < i64::from(old)
            && retired::reovim_window_command_frame().load(core::sync::atomic::Ordering::Relaxed)
            && let Some(live_fr) = LiveFrameMut::from_raw(frame)
        {
            super::frame_add_height_live(
                live_fr,
                (i64::from(old) - super::host::command_height_val()) as i32,
            );
        }
        win_comp_pos();
        *super::CMDLINE_ROW_MUT =
            super::host::rows_val() - super::host::command_height_val() as i32;
        reovim_base::editor_globals::set_redraw_cmdline(true);
        if *super::host::msg_scrolled() == 0 && reovim_base::editor_globals::full_screen() {
            eval_retired::reovim_window_clear_command_area();
            *super::host::message_row() = *super::host::cmdline_row();
        }
        let ch = super::host::command_height_val();
        if let Some(mut curtab) = super::host::curtab_live_mut() {
            curtab.write(reovim_base::typed_refs::tab::CH_USED, ch);
        }
        retired::reovim_window_min_ch().store(ch, core::sync::atomic::Ordering::Relaxed);
    }
}
export!(safe reovim_command_height,command_height,()->());

fn win_alloc_aucmd_win(index: i32) {
    use reovim_base::typed_refs::{LiveBufferMut, buf, win};
    // SAFETY: Allocates or initializes an autocmd window slot on the editor main thread.
    unsafe {
        let cfg = crate::value::abi_types::Config {
            width: *super::host::columns(),
            height: 5,
            focusable: false,
            mouse: false,
            ..Default::default()
        };
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let window = new_aucmd_float(&cfg, &mut error);
        let slot = aucmd_window_slot(index as usize);
        if !slot.is_null() {
            *slot = window;
        }
        if let Some(mut live_win) = LiveWindowMut::from_raw(window) {
            if let Some(mut live_buf) = LiveBufferMut::from_raw(live_win.read(win::BUFFER)) {
                let windows = live_buf.read(buf::WINDOWS);
                live_buf.write(buf::WINDOWS, windows - 1);
            }
            live_win.write(win::SCROLLBIND, 0);
            live_win.write(win::CURSORBIND, 0);
        }
    }
}
export!(safe reovim_win_alloc_aucmd_win,win_alloc_aucmd_win,(index:i32)->());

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

fn ui_ext_win_viewport_live(live_win: &mut LiveWindowMut<'_>) {
    use reovim_base::typed_refs::{buf, screen_grid, win};
    if (super::host::curwin_live().map(LiveWindow::raw) != Some(live_win.raw())
        && !super::host::multigrid())
        || !live_win.read(win::VIEWPORT_INVALID)
        || live_win.read(win::REDRAW_TYPE) != 0
    {
        return;
    }
    let Some(live_buf) = live_win.as_ref().buffer() else {
        return;
    };
    let count = live_buf.read(buf::LINES);
    let topline = live_win.as_ref().topline();
    let actual_bottom = live_win.as_ref().botline();
    let skip = i64::from(live_win.as_ref().skipcol());
    let fill = live_win.as_ref().topfill();
    let plan = plan_viewport_delta(ViewportDeltaInput {
        line_count: count,
        top: topline,
        bottom: actual_bottom,
        skip,
        fill,
        last_top: live_win.read(win::VIEWPORT_TOPLINE),
        last_bottom: live_win.read(win::VIEWPORT_BOTLINE),
        last_fill: live_win.read(win::VIEWPORT_TOPFILL),
        last_skip: i64::from(live_win.read(win::VIEWPORT_SKIPCOL)),
    });
    let mut delta = plan.base_delta;
    if let Some(span) = plan.height_span {
        let (mut end, mut col) = (span.end_line, span.end_col);
        // SAFETY: `live_win` is a live `win_T` on the editor main thread.
        let measured = unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_win_text_height(
                live_win.as_ptr(),
                span.start_line,
                span.start_col,
                &mut end,
                &mut col,
                ptr::null_mut(),
                i64::MAX,
            )
        };
        delta += span.sign * measured;
    }
    let event_bottom =
        compute_viewport_event_bottom(actual_bottom, count, live_win.read(win::EMPTY_ROWS));
    let cursor = live_win.read(win::CURSOR);
    let grid_handle = live_win
        .as_ref()
        .sub_ref::<ScreenGridTag, c_void>(win::GRID)
        .read(screen_grid::HANDLE);
    eval_retired::reovim_window_send_viewport(
        grid_handle,
        live_win.as_ref().handle(),
        topline - 1,
        event_bottom,
        cursor.line - 1,
        cursor.col,
        count,
        delta,
    );
    live_win.write(win::VIEWPORT_INVALID, false);
    live_win.write(win::VIEWPORT_TOPLINE, topline);
    live_win.write(win::VIEWPORT_BOTLINE, actual_bottom);
    live_win.write(win::VIEWPORT_TOPFILL, fill);
    live_win.write(win::VIEWPORT_SKIPCOL, skip as i32);
}
fn ui_ext_win_viewport(live_win: Option<LiveWindowMut<'_>>) {
    if let Some(mut live_win) = live_win {
        ui_ext_win_viewport_live(&mut live_win);
    }
}
export!(live_win_mut reovim_ui_ext_win_viewport,ui_ext_win_viewport,()->());

fn may_trigger_win_scrolled_resized() {
    static RECURSIVE: AtomicBool = AtomicBool::new(false);
    // SAFETY: Dispatches `WinScrolled`/`WinResized` autocmds across live windows on the main thread.
    unsafe {
        let resize =
            crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINRESIZED);
        let scroll =
            crate::value::window::eval_retired::reovim_window_has_event(super::EVENT_WINSCROLLED);
        if RECURSIVE.load(Ordering::Relaxed)
            || !(resize || scroll)
            || !retired::reovim_window_initial_snapshot()
                .load(core::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let mut count = 0;
        let mut first_scroll = ptr::null_mut();
        let mut first_resize = ptr::null_mut();
        check_window_scroll_resize(
            Some(&mut count),
            Some(&mut first_scroll),
            Some(&mut first_resize),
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
            check_window_scroll_resize(None, None, None, windows, ptr::null_mut());
        }
        let mut scroll_dict = ptr::null_mut();
        if scroll {
            scroll_dict = reovim_tv_dict_alloc();
            (*scroll_dict).refs = 1;
            check_window_scroll_resize(None, None, None, ptr::null_mut(), scroll_dict);
        }
        snapshot_windows_scroll_size();
        RECURSIVE.store(true, Ordering::Relaxed);
        let mut resize_ref = BufferRef::default();
        let mut scroll_ref = BufferRef::default();
        let resize_name = if resize {
            let live_resize = LiveWindow::from_raw(first_resize);
            eval_retired::reovim_window_set_buffer_ref(
                (&mut resize_ref as *mut BufferRef).cast(),
                live_resize.map_or(ptr::null_mut(), |w| {
                    w.read(reovim_base::typed_refs::win::BUFFER)
                }),
            );
            WindowDecimal::new(i64::from(live_resize.map_or(0, LiveWindow::handle)))
        } else {
            WindowDecimal::new(0)
        };
        let scroll_name = if scroll {
            let live_scroll = LiveWindow::from_raw(first_scroll);
            eval_retired::reovim_window_set_buffer_ref(
                (&mut scroll_ref as *mut BufferRef).cast(),
                live_scroll.map_or(ptr::null_mut(), |w| {
                    w.read(reovim_base::typed_refs::win::BUFFER)
                }),
            );
            WindowDecimal::new(i64::from(live_scroll.map_or(0, LiveWindow::handle)))
        } else {
            WindowDecimal::new(0)
        };
        if resize {
            let mut save = [0usize; 128];
            let event = super::host::get_event(save.as_mut_ptr().cast());
            if reovim_tv_dict_add_list(event, c"windows".as_ptr().cast(), 7, windows) != 0 {
                reovim_tv_dict_set_keys_readonly(event);
                let buffer = if bufref_valid(&resize_ref) {
                    resize_ref.buffer
                } else {
                    *super::host::current_buf()
                };
                super::host::autocmd_named(
                    super::EVENT_WINRESIZED,
                    Some(resize_name.as_c_str()),
                    reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                );
            }
            super::host::restore_event(&mut *event, &mut save);
        }
        if scroll {
            let mut save = [0usize; 128];
            let event = super::host::get_event(save.as_mut_ptr().cast());
            reovim_tv_dict_extend(event, scroll_dict, c"move".as_ptr().cast());
            reovim_tv_dict_set_keys_readonly(event);
            reovim_tv_dict_unref(scroll_dict);
            let buffer = if bufref_valid(&scroll_ref) {
                scroll_ref.buffer
            } else {
                *super::host::current_buf()
            };
            super::host::autocmd_named(
                super::EVENT_WINSCROLLED,
                Some(scroll_name.as_c_str()),
                reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
            );
            super::host::restore_event(&mut *event, &mut save);
        }
        RECURSIVE.store(false, Ordering::Relaxed);
    }
}
export!(safe reovim_may_trigger_win_scrolled_resized,may_trigger_win_scrolled_resized,()->());

fn win_set_buf(
    live_win: Option<LiveWindow<'_>>,
    live_buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    error: Option<&mut ApiError>,
) {
    use reovim_base::typed_refs::buf;
    let window = live_win.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let handle = live_win.map_or(0, LiveWindow::handle);
    let buf_num = live_buf.map_or(0, |b| b.read(buf::NUMBER));
    let error_ptr = error.map_or(ptr::null_mut(), |e| e as *mut ApiError);
    // SAFETY: `live_win`/`live_buf` are null or live and `error_ptr` is null or writable on the main thread.
    unsafe {
        let tab = win_find_tabpage(window);
        *super::host::redrawing_disabled() += 1;
        let mut switch = SwitchWin::default();
        let mut state = [0usize; 16];
        eval_retired::reovim_api_indirect_reovim_window_try_enter(state.as_mut_ptr().cast());
        let result = switch_win_noblock(&mut switch, window, tab, true);
        if result != 0 {
            let saved_acd = *super::host::acd();
            if !switch.same {
                *super::host::acd().cast_mut() = 0;
            }
            super::host::goto_buffer(buf_num);
            if !switch.same {
                *super::host::acd().cast_mut() = saved_acd;
            }
        }
        eval_retired::reovim_api_indirect_reovim_window_try_leave(
            state.as_mut_ptr().cast(),
            error_ptr.cast(),
        );
        if result == 0 && !error_ptr.is_null() && (*error_ptr).kind == super::ERROR_NONE {
            eval_retired::reovim_api_indirect_reovim_window_switch_error(error_ptr.cast(), handle);
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*super::host::current_win());
        restore_win_noblock_live(&mut switch, true);
        *super::host::redrawing_disabled() -= 1;
    }
}
export!(live_win_buf_api_err reovim_win_set_buf, win_set_buf);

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

fn win_close_othertab(
    live_win: Option<LiveWindow<'_>>,
    free_buffer: i32,
    live_tab: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
    force: bool,
) -> bool {
    use reovim_base::typed_refs::{
        LiveBuffer, LiveScreenGrid, LiveTabpage, LiveTabpageMut, buf, screen_grid, tab as tb, win,
    };
    let Some(live_win) = live_win else {
        return false;
    };
    let window = live_win.as_ptr();
    let tab = live_tab.map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    // SAFETY: `live_win` and `live_tab` are live editor objects on the main thread.
    unsafe {
        debug_assert_ne!(tab, *super::host::current_tab());
        let mut decremented = false;
        let mut reference = BufferRef {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        if window_layout_locked(crate::value::window::COMMAND_SIZE) {
            return false;
        }
        if live_win.read(win::LOCKED) || live_win.buffer().is_some_and(|b| b.read(buf::LOCKED) > 0)
        {
            return false;
        }
        if super::host::is_window_aucmd(live_win) {
            super::host::close_error(1);
            return false;
        }
        let result = 'close: {
            if LiveTabpage::from_raw(tab)
                .and_then(|t| LiveWindow::from_raw(t.read(tb::LAST)))
                .is_some_and(LiveWindow::is_floating)
                && one_window(window, tab)
            {
                if force || can_close_floating_windows(LiveTabpage::from_raw(tab)) {
                    while let Some(last) = LiveTabpage::from_raw(tab)
                        .and_then(|t| LiveWindow::from_raw(t.read(tb::LAST)))
                        .filter(|w| w.is_floating())
                    {
                        if !win_close_othertab(
                            Some(last),
                            i32::from(!super::host::buffer_hide(last.read(win::BUFFER))),
                            live_tab,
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
            if !live_win.read(win::BUFFER).is_null() {
                do_autocmd_winclosed(LiveWindow::from_raw(window));
                if !win_valid_any_tab(window) {
                    return false;
                }
            }
            if LiveTabpage::from_raw(tab)
                .is_some_and(|t| t.read(tb::FIRST) == t.read(tb::LAST) && !t.read(tb::CLOSED_PRE))
            {
                trigger_tabclosedpre(LiveTabpage::from_raw(tab));
                if !win_valid_any_tab(window) {
                    return false;
                }
            }
            let buffer = live_win.read(win::BUFFER);
            eval_retired::reovim_window_set_buffer_ref(
                (&mut reference as *mut BufferRef).cast(),
                buffer,
            );
            if !buffer.is_null() {
                decremented = close_buffer(
                    LiveWindow::from_raw(window),
                    reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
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
            if LiveTabpage::from_raw(tab)
                .and_then(|t| LiveWindow::from_raw(t.read(tb::LAST)))
                .is_some_and(LiveWindow::is_floating)
                && one_window(window, tab)
            {
                super::host::close_error(3);
                break 'close false;
            }
            let mut freed_index = 0;
            if let Some(live_tab) = LiveTabpage::from_raw(tab)
                && live_tab.read(tb::FIRST) == live_tab.read(tb::LAST)
            {
                freed_index = tabpage_index(tab);
                let old_height = tabline_height();
                let next_tab = live_tab.read(tb::NEXT);
                if tab == *super::host::first_tab() {
                    *super::host::first_tab() = next_tab;
                } else {
                    let mut previous = LiveTabpageMut::from_raw(*super::host::first_tab());
                    while let Some(prev_tab) = previous {
                        if prev_tab.read(tb::NEXT) == tab {
                            let mut prev_tab = prev_tab;
                            prev_tab.write(tb::NEXT, next_tab);
                            previous = Some(prev_tab);
                            break;
                        }
                        previous = prev_tab.into_linked_mut(tb::NEXT);
                    }
                    if previous.is_none() {
                        super::host::close_error(4);
                        return false;
                    }
                }
                reovim_base::editor_globals::set_redraw_tabline(true);
                if old_height != tabline_height() {
                    win_new_screen_rows();
                }
            }
            let grid_ptr = live_win.field_ptr(win::GRID);
            if super::host::multigrid()
                && let Some(grid) = LiveScreenGrid::from_raw(grid_ptr)
            {
                super::host::close_grid(grid.read(screen_grid::HANDLE));
            }
            if live_win.is_floating() {
                super::host::remove_grid(grid_ptr.cast());
            }
            eval_retired::reovim_window_set_buffer_ref(
                (&mut reference as *mut BufferRef).cast(),
                live_win.read(win::BUFFER),
            );
            let mut direction = 0;
            win_free_mem(
                LiveWindow::from_raw(window),
                Some(&mut direction),
                LiveTabpage::from_raw(tab),
            );
            if let Some(ref_buf) = LiveBuffer::from_raw(reference.buffer)
                && bufref_valid(&reference)
            {
                let terminal = ref_buf.read(buf::TERMINAL);
                if !terminal.is_null() {
                    crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
                }
            }
            if freed_index > 0 {
                free_tabpage(LiveTabpage::from_raw(tab));
                if crate::value::window::eval_retired::reovim_window_has_event(
                    super::EVENT_TABCLOSED,
                ) {
                    let name = WindowDecimal::new(i64::from(freed_index));
                    let buffer = if !reference.buffer.is_null() && bufref_valid(&reference) {
                        reference.buffer
                    } else {
                        *super::host::current_buf()
                    };
                    super::host::autocmd_named(
                        super::EVENT_TABCLOSED,
                        Some(name.as_c_str()),
                        reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                    );
                }
            }
            true
        };
        if !result && win_valid_any_tab(window) {
            win_unclose_buffer(
                LiveWindowMut::from_raw(window),
                Some(&reference),
                decremented,
            );
        }
        result
    }
}
export!(live_win_tab reovim_win_close_othertab, win_close_othertab, (free_buffer: i32, force: bool) -> bool);

fn win_close(live_win: Option<LiveWindow<'_>>, free_buffer: bool, force: bool) -> i32 {
    use reovim_base::typed_refs::{
        LiveBuffer, LiveScreenGrid, LiveTabpage, LiveTabpageMut, buf, screen_grid, tab as tb, win,
    };
    let Some(live_win) = live_win else {
        return 0;
    };
    let window = live_win.as_ptr();
    // SAFETY: `live_win` is a live `win_T` on the editor main thread.
    unsafe {
        let previous_tab = *super::host::current_tab();
        let floating = live_win.is_floating();
        let old_parent = if floating {
            ptr::null_mut()
        } else {
            live_win
                .frame()
                .and_then(LiveFrame::parent)
                .map_or(ptr::null_mut(), LiveFrame::as_ptr)
        };
        let had_diff = live_win.read(win::DIFF) != 0;
        let last_window = |w| {
            one_window(w, ptr::null_mut())
                && LiveTabpage::from_raw(*super::host::first_tab())
                    .is_none_or(|t| t.next().is_none())
        };
        if last_window(window) {
            super::host::close_error(0);
            return 0;
        }
        if !floating && window_layout_locked(super::COMMAND_CLOSE) {
            return 0;
        }
        if live_win.read(win::LOCKED) || live_win.buffer().is_some_and(|b| b.read(buf::LOCKED) > 0)
        {
            return 0;
        }
        if super::host::is_window_aucmd(live_win) {
            super::host::close_error(1);
            return 0;
        }
        if super::host::lastwin_live().is_some_and(LiveWindow::is_floating)
            && super::one_window_live(live_win, None)
        {
            if super::host::lastwin_live().is_some_and(super::host::is_window_aucmd) {
                super::host::close_error(2);
                return 0;
            }
            if force || can_close_floating_windows(None) {
                while let Some(last) =
                    LiveWindow::from_raw(*super::host::last_win()).filter(|w| w.is_floating())
                {
                    if win_close(
                        Some(last),
                        !super::host::buffer_hide(last.read(win::BUFFER)),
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
        if close_last_window_tabpage(
            Some(live_win),
            free_buffer,
            LiveTabpage::from_raw(previous_tab),
        ) {
            return 0;
        }
        let help = eval_retired::reovim_window_help_buffer(live_win.read(win::BUFFER));
        if !help && let Some(mut cur_tab) = super::host::curtab_live_mut() {
            clear_snapshot_live(&mut cur_tab, super::SNAPSHOT_HELP);
        }
        let quickfix = live_win
            .buffer()
            .is_some_and(|b| super::host::buffer_type_live(b, false));
        if !quickfix && let Some(mut cur_tab) = super::host::curtab_live_mut() {
            clear_snapshot_live(&mut cur_tab, super::SNAPSHOT_QUICKFIX);
        }
        let mut other_buffer = false;
        if window == *super::host::current_win() {
            leaving_window(super::host::curwin_live());
            let alternate = if live_win.is_floating() {
                win_float_find_altwin_live(Some(live_win.raw()), None)
                    .map_or(ptr::null_mut(), WindowRef::as_ptr)
            } else {
                win_altframe_from_live(live_win, None)
                    .and_then(frame2win_live)
                    .map_or(ptr::null_mut(), LiveWindow::as_ptr)
            };
            if LiveWindow::from_raw(alternate)
                .is_some_and(|w| w.read(win::BUFFER) != *super::host::current_buf())
            {
                crate::value::window::eval_retired::reset_VIsual_and_resel();
                other_buffer = true;
                if !tabpage_win_valid(*super::host::current_tab(), window) {
                    return 0;
                }
                if let Some(mut wm) = LiveWindowMut::from_raw(window) {
                    wm.write(win::LOCKED, true);
                }
                super::host::autocmd(super::EVENT_BUFLEAVE);
                if !tabpage_win_valid(*super::host::current_tab(), window) {
                    return 0;
                }
                if let Some(mut wm) = LiveWindowMut::from_raw(window) {
                    wm.write(win::LOCKED, false);
                }
                if last_window(window) {
                    return 0;
                }
            }
            if let Some(mut wm) = LiveWindowMut::from_raw(window) {
                wm.write(win::LOCKED, true);
            }
            super::host::autocmd(super::EVENT_WINLEAVE);
            if !tabpage_win_valid(*super::host::current_tab(), window) {
                return 0;
            }
            if let Some(mut wm) = LiveWindowMut::from_raw(window) {
                wm.write(win::LOCKED, false);
            }
            if last_window(window) || super::host::script_aborting() {
                return 0;
            }
        }
        do_autocmd_winclosed(LiveWindow::from_raw(window));
        if !win_valid_any_tab(window) {
            return 1;
        }
        let mut reference = BufferRef::default();
        eval_retired::reovim_window_set_buffer_ref(
            (&mut reference as *mut BufferRef).cast(),
            live_win.read(win::BUFFER),
        );
        let decremented = win_close_buffer(
            LiveWindowMut::from_raw(window),
            if free_buffer { super::UNLOAD_BUFFER } else { 0 },
            true,
        );
        if tabpage_win_valid(*super::host::current_tab(), window)
            && live_win.read(win::BUFFER).is_null()
            && !live_win.is_floating()
            && last_window(window)
        {
            if let Some(mut cw) = super::host::curwin_live_mut()
                && cw.read(win::BUFFER).is_null()
            {
                cw.write(win::BUFFER, *super::host::current_buf());
            }
            super::host::exit_editor();
        }
        if *super::host::current_tab() != previous_tab
            && win_valid_any_tab(window)
            && live_win.read(win::BUFFER).is_null()
        {
            win_close_othertab(
                Some(live_win),
                0,
                LiveTabpage::from_raw(previous_tab),
                force,
            );
            return 0;
        }
        if !tabpage_win_valid(*super::host::current_tab(), window) {
            return 0;
        }
        if one_window(window, ptr::null_mut())
            && (LiveTabpage::from_raw(*super::host::first_tab()).is_none_or(|t| t.next().is_none())
                || LiveWindow::from_raw(*super::host::last_win())
                    .is_some_and(LiveWindow::is_floating))
        {
            if LiveTabpage::from_raw(*super::host::first_tab()).is_some_and(|t| t.next().is_some())
            {
                super::host::close_error(3);
            }
            win_unclose_buffer(
                LiveWindowMut::from_raw(window),
                Some(&reference),
                decremented,
            );
            return 0;
        }
        if close_last_window_tabpage(
            Some(live_win),
            free_buffer,
            LiveTabpage::from_raw(previous_tab),
        ) {
            return 0;
        }
        retired::reovim_window_split_lock().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let was_floating = live_win.is_floating();
        let grid_ptr = live_win.field_ptr(win::GRID);
        if super::host::multigrid()
            && let Some(grid) = LiveScreenGrid::from_raw(grid_ptr)
        {
            super::host::close_grid(grid.read(screen_grid::HANDLE));
        }
        if was_floating {
            super::host::remove_grid(grid_ptr.cast());
            if live_win.read(win::EXTERNAL) {
                let mut tab = LiveTabpageMut::from_raw(*super::host::first_tab());
                while let Some(mut live_tab) = tab {
                    if live_tab.as_ptr() != *super::host::current_tab()
                        && live_tab.read(tb::CURRENT) == window
                    {
                        let first = live_tab.read(tb::FIRST);
                        live_tab.write(tb::CURRENT, first);
                    }
                    tab = live_tab.into_linked_mut(tb::NEXT);
                }
            }
        }
        eval_retired::reovim_window_set_buffer_ref(
            (&mut reference as *mut BufferRef).cast(),
            live_win.read(win::BUFFER),
        );
        let had_ruler = *super::host::ruler() != 0
            && window == *super::host::current_win()
            && live_win.read(win::STATUS_HEIGHT) == 0;
        let mut direction = 0;
        let mut alternate = win_free_mem(LiveWindow::from_raw(window), Some(&mut direction), None);
        if help || quickfix {
            let previous = get_snapshot_curwin_live(if help {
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
            if LiveWindow::from_raw(alternate).is_some_and(|aw| {
                aw.read(win::PREVIEW) != 0
                    || aw
                        .buffer()
                        .is_some_and(|b| super::host::buffer_type_live(b, false))
            }) {
                loop {
                    alternate = LiveWindow::from_raw(alternate)
                        .and_then(LiveWindow::next)
                        .map_or(*super::host::first_win(), LiveWindow::as_ptr);
                    if alternate == *super::host::current_win() {
                        break;
                    }
                    if let Some(aw) = LiveWindow::from_raw(alternate)
                        && aw.read(win::PREVIEW) == 0
                        && !aw
                            .buffer()
                            .is_some_and(|b| super::host::buffer_type_live(b, false))
                        && !(aw.is_floating() && (aw.read(win::HIDE) || !aw.read(win::FOCUSABLE)))
                    {
                        *super::host::current_win() = alternate;
                        break;
                    }
                }
            }
            *super::host::current_buf() =
                super::host::curwin_live().map_or(ptr::null_mut(), |cw| cw.read(win::BUFFER));
            close_current = true;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*super::host::current_win());
        }
        if !was_floating {
            last_status(false);
            if let Some(cw) = super::host::curwin_live()
                && !cw.is_floating()
                && *super::host::equal_always() != 0
                && (**super::EQUAL_DIRECTION == b'b'
                    || i32::from(**super::EQUAL_DIRECTION) == direction)
            {
                let parent = cw
                    .frame()
                    .and_then(LiveFrame::parent)
                    .map_or(ptr::null_mut(), LiveFrame::as_ptr);
                win_equal(Some(cw), parent == old_parent, direction);
            } else {
                win_comp_pos();
                win_fix_scroll(false);
            }
        } else if had_ruler
            && LiveWindow::from_raw(alternate).is_some_and(|aw| aw.read(win::STATUS_HEIGHT) > 0)
        {
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
        if let Some(ref_buf) = LiveBuffer::from_raw(reference.buffer)
            && bufref_valid(&reference)
        {
            let terminal = ref_buf.read(buf::TERMINAL);
            if !terminal.is_null() {
                crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
            }
        }
        if close_current {
            win_enter_ext(
                LiveWindow::from_raw(alternate),
                super::ENTER_INVALID
                    | crate::value::window::ENTER_AUTOCMD
                    | crate::value::window::LEAVE_AUTOCMD,
            );
            if other_buffer {
                super::host::autocmd(super::EVENT_BUFENTER);
            }
        }
        if *super::host::first_win() == *super::host::last_win()
            && super::host::curwin_live().is_some_and(|cw| cw.read(win::LOCKED))
            && super::host::curbuf_live().is_some_and(|cb| cb.read(buf::SPLIT_LOCK) != 0)
            && LiveTabpage::from_raw(*super::host::first_tab()).is_some_and(|t| t.next().is_some())
        {
            super::host::autocmd(super::EVENT_TABLEAVE);
        }
        retired::reovim_window_split_lock().fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
        if help || quickfix {
            restore_snapshot_live(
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
            let mut current = super::host::firstwin_live();
            while let Some(cw) = current {
                count += i32::from(cw.read(win::DIFF) != 0);
                current = cw.next();
            }
            if count == 1 {
                super::host::command(c"diffoff!".as_ptr().cast());
            }
        }
        if let Some(mut cw) = super::host::curwin_live_mut() {
            cw.write(win::POS_CHANGED, true);
        }
        if !was_floating {
            redraw_level_live(None, crate::value::window::UPDATE_INVALID);
        }
        1
    }
}
export!(live_win reovim_win_close,win_close,(free_buffer:bool,force:bool)->i32);

fn ui_ext_win_position_live(live_win: &mut LiveWindowMut<'_>, validate: bool) {
    use reovim_base::typed_refs::{
        LiveScreenGrid, LiveScreenGridMut, screen_grid, win, win_config,
    };
    // SAFETY: `live_win` is a live writable `win_T` on the editor main thread.
    unsafe {
        live_win.write(win::POS_CHANGED, false);
        let allocated_ptr = live_win.field_ptr(win::GRID);
        let mut allocated = LiveScreenGridMut::from_raw(allocated_ptr).expect("win grid");
        if !live_win.as_ref().is_floating() {
            if super::host::multigrid() {
                allocated.write(screen_grid::COMP_COL, live_win.read(win::COL));
                allocated.write(screen_grid::COMP_ROW, live_win.read(win::ROW));
            }
            eval_retired::reovim_window_send_position(live_win.as_ref());
            return;
        }
        // UI allocation can recurse, so preserve the original config snapshot.
        let config_copy = live_win.read(WIN_CONFIG_TYPED);
        if config_copy.external {
            eval_retired::reovim_window_send_external_position(
                allocated.read(screen_grid::HANDLE),
                live_win.read(win::HANDLE),
            );
            return;
        }
        let mut grid_ptr = super::DEFAULT_GRID;
        let mut row = config_copy.row;
        let mut col = config_copy.col;
        let relative = config_copy.relative;
        if relative == super::RELATIVE_WINDOW {
            let anchor_ptr =
                eval_retired::reovim_api_indirect_reovim_window_find_api_window(config_copy.window);
            if let Some(anchor) = LiveWindow::from_raw(anchor_ptr) {
                let anchor_has_chars = !anchor
                    .sub_ref::<ScreenGridTag, c_void>(win::GRID)
                    .read(screen_grid::CHARS)
                    .is_null();
                if anchor.read(win::POS_CHANGED)
                    && anchor_has_chars
                    && super::host::curtab_live()
                        .is_some_and(|ct| super::tabpage_win_valid_live(ct, anchor.raw()))
                {
                    ui_ext_win_position(LiveWindowMut::from_raw(anchor_ptr), validate);
                }
                let (mut row_off, mut col_off) = (0, 0);
                super::host::alloc_window_grid(anchor_ptr);
                let anchor_gridview = anchor.sub_ref::<ScreenGridTag, c_void>(win::GRIDVIEW);
                grid_ptr = super::host::adjust_grid(anchor_gridview, &mut row_off, &mut col_off);
                row += f64::from(row_off);
                col += f64::from(col_off);
                if config_copy.bufpos.line >= 0 {
                    let max_lines = anchor.buffer().map_or(0, |b| b.line_count());
                    let line = (config_copy.bufpos.line + 1).min(max_lines);
                    let mut position = crate::value::mbyte::Position {
                        line,
                        col: config_copy.bufpos.col,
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
                super::host::rows_val(),
                super::host::command_height_val() as i32,
                last_stl_height(false),
                tabline_height(),
            );
        }
        let index = allocated.read(screen_grid::COMP_INDEX);
        let zindex = live_win
            .as_ref()
            .sub_ref::<WinConfigTag, c_void>(win::CONFIG)
            .read(win_config::ZINDEX);
        let previous_zindex = allocated.read(screen_grid::ZINDEX);
        let resort = index != 0 && previous_zindex != zindex;
        allocated.write(screen_grid::ZINDEX, zindex);
        if resort {
            super::host::adjust_layers(index, previous_zindex < zindex);
        }
        let valid = live_win.read(win::REDRAW_TYPE) == 0 || super::host::multigrid();
        if !valid && !validate {
            live_win.write(win::POS_CHANGED, true);
            return;
        }
        let east = config_copy.anchor & super::ANCHOR_EAST != 0;
        let south = config_copy.anchor & super::ANCHOR_SOUTH != 0;
        let height = live_win.read(win::OUTER_HEIGHT);
        let width = live_win.read(win::OUTER_WIDTH);
        let above = if zindex < super::MESSAGES_ZINDEX {
            super::host::command_height_val() as i32
        } else {
            0
        };
        let target_grid = LiveScreenGrid::from_raw(grid_ptr).expect("target grid");
        let (comp_row, comp_col) = compute_float_comp_pos(FloatCompInput {
            row: row as i32,
            col: col as i32,
            height,
            width,
            grid_row: target_grid.read(screen_grid::COMP_ROW),
            grid_col: target_grid.read(screen_grid::COMP_COL),
            screen_rows: super::host::rows_val(),
            screen_cols: super::host::columns_val(),
            above,
            east,
            south,
            fixed: config_copy.fixed,
        });
        live_win.write(win::ROW, comp_row);
        live_win.write(win::COL, comp_col);
        if !config_copy.hide {
            if let Some(live_grid) = LiveScreenGridMut::from_raw(allocated_ptr) {
                super::host::put_grid(live_grid, comp_row, comp_col, height, width, valid);
            }
            if super::host::multigrid()
                && let Some(live_grid_ref) = LiveScreenGrid::from_raw(grid_ptr)
            {
                let mut config_mut = config_copy;
                let config_ptr =
                    (&mut config_mut as *mut crate::value::abi_types::Config).cast::<c_void>();
                if let Some(live_cfg) = reovim_base::typed_refs::LiveWinConfig::from_raw(config_ptr)
                {
                    eval_retired::reovim_window_send_float_position(
                        live_win.as_ref(),
                        live_cfg,
                        live_grid_ref,
                        row,
                        col,
                    );
                }
            }
            super::host::check_cursor_grid(allocated.read(screen_grid::HANDLE));
            let mouse = live_win
                .as_ref()
                .sub_ref::<WinConfigTag, c_void>(win::CONFIG)
                .read(win_config::MOUSE);
            allocated.write(screen_grid::MOUSE, mouse);
            if !valid {
                allocated.write(screen_grid::VALID, false);
                redraw_level_live(
                    Some(live_win.as_ref()),
                    crate::value::window::UPDATE_INVALID,
                );
            }
        } else {
            if super::host::multigrid() {
                eval_retired::reovim_window_hide_grid(allocated.read(screen_grid::HANDLE));
            }
            super::host::remove_grid(allocated_ptr.cast());
        }
    }
}
fn ui_ext_win_position(live_win: Option<LiveWindowMut<'_>>, validate: bool) {
    if let Some(mut live_win) = live_win {
        ui_ext_win_position_live(&mut live_win, validate);
    }
}
export!(live_win_mut reovim_ui_ext_win_position,ui_ext_win_position,(validate:bool)->());

fn win_new_float_live(
    window: Option<LiveWindowMut<'_>>,
    last: bool,
    cfg: &crate::value::abi_types::Config,
    error: &mut ApiError,
) -> *mut c_void {
    use reovim_base::typed_refs::{LiveTabpage, tab as tb, win};
    let error_ptr: *mut ApiError = error;
    // SAFETY: Caller passes optional live writable `win_T`, initialized `Config`, and writable `ApiError`.
    unsafe {
        let win_ptr = match window {
            None => {
                let mut tail = if last {
                    *super::host::last_win()
                } else {
                    lastwin_nofloating(ptr::null_mut())
                };
                let handle = cfg.window;
                if handle != 0 {
                    debug_assert!(!last);
                    // Preserve the API error output when the configured parent is invalid.
                    let parent = eval_retired::reovim_api_indirect_reovim_window_find_for_float(
                        handle,
                        error_ptr.cast(),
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
                let allocated = win_alloc(LiveWindow::from_raw(tail), false);
                win_init(
                    LiveWindowMut::from_raw(allocated),
                    super::host::curwin_live(),
                    0,
                );
                if let Some(mut live_win) = LiveWindowMut::from_raw(allocated) {
                    let bar = live_win.read(win::LOCALBAR);
                    if !bar.is_null() && cfg.height == 1 {
                        if bar != super::host::empty_option() {
                            super::host::free_string_option(bar);
                        }
                        live_win.write(win::LOCALBAR, super::host::empty_option());
                    }
                    let status = live_win.read(win::STATUSLINE);
                    if !status.is_null() && status != super::host::empty_option() {
                        super::host::free_string_option(status);
                        live_win.write(win::STATUSLINE, super::host::empty_option());
                    }
                }
                allocated
            }
            Some(mut live_win) => {
                let existing = live_win.as_ptr();
                debug_assert!(!last && !live_win.as_ref().is_floating());
                let owner = win_find_tabpage(existing);
                debug_assert!(!owner.is_null());
                if (owner == *super::host::current_tab()
                    && *super::host::first_win() == existing
                    && lastwin_nofloating(ptr::null_mut()) == existing)
                    || (owner != *super::host::current_tab()
                        && LiveTabpage::from_raw(owner)
                            .is_some_and(|t| t.read(tb::FIRST) == existing)
                        && lastwin_nofloating(owner) == existing)
                {
                    eval_retired::reovim_api_indirect_reovim_window_float_error(
                        error_ptr.cast(),
                        true,
                    );
                    return ptr::null_mut();
                } else if LiveWindow::from_raw(*super::host::command_win())
                    .is_some_and(|cw| !cw.is_floating())
                {
                    let mut candidate = LiveTabpage::from_raw(owner).and_then(first_win_of_tab);
                    let mut other = false;
                    while let Some(cand) = candidate {
                        if cand.is_floating() {
                            break;
                        }
                        if cand.as_ptr() != existing && cand.as_ptr() != *super::host::command_win()
                        {
                            other = true;
                            break;
                        }
                        candidate = cand.next();
                    }
                    if !other {
                        eval_retired::reovim_api_indirect_reovim_window_float_error(
                            error_ptr.cast(),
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
                winframe_remove(
                    Some(live_win.as_ref()),
                    Some(&mut direction),
                    LiveTabpage::from_raw(tab),
                    None,
                );
                crate::allocation::xfree(live_win.read(win::FRAME));
                live_win.write(win::FRAME, ptr::null_mut());
                win_remove(Some(&mut live_win), LiveTabpageMut::from_raw(tab));
                if owner == *super::host::current_tab() {
                    last_status(false);
                    win_comp_pos();
                }
                win_append(
                    LiveWindowMut::from_raw(lastwin_nofloating(tab)),
                    LiveWindowMut::from_raw(existing),
                    LiveTabpageMut::from_raw(tab),
                );
                existing
            }
        };
        if let Some(mut live_win) = LiveWindowMut::from_raw(win_ptr) {
            live_win.write(win::FLOATING, true);
            let status = live_win.read(win::STATUSLINE);
            live_win.write(
                win::STATUS_HEIGHT,
                i32::from(
                    !status.is_null()
                        && *status != 0
                        && (super::host::last_status_val() == 1
                            || super::host::last_status_val() == 2),
                ),
            );
            for field_off in [win::BAR_HEIGHT, win::HSEP, win::VSEP] {
                live_win.write(field_off, 0);
            }
            configure_float_copy_live(&mut live_win, cfg);
            redraw_level_live(Some(live_win.as_ref()), super::UPDATE_VALID);
        } else {
            redraw_level_live(None, super::UPDATE_VALID);
        }
        win_ptr
    }
}

/// # Safety
/// Borrowed editor objects and value arguments satisfy the pinned C contract.
pub unsafe fn reovim_win_new_float(
    window: *mut c_void,
    last: bool,
    config: *mut c_void,
    error: *mut ApiError,
) -> *mut c_void {
    // SAFETY: Caller passes nullable `win_T*`, live `Config*`, and writable `ApiError*`.
    let (live_win, cfg, err) = unsafe {
        (
            LiveWindowMut::from_raw(window),
            &*config.cast::<crate::value::abi_types::Config>(),
            &mut *error,
        )
    };
    win_new_float_live(live_win, last, cfg, err)
}
use reovim_win_new_float as win_new_float;

fn win_split_ins(
    size: i32,
    flags: i32,
    live_new: Option<LiveWindow<'_>>,
    direction: i32,
    live_flatten: Option<LiveFrame<'_>>,
) -> *mut c_void {
    use reovim_base::typed_refs::{
        LiveFrameMut, LiveScreenGrid, frame as fr, screen_grid, tab, win,
    };
    let new = live_new.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let flatten = live_flatten.map_or(ptr::null_mut(), LiveFrame::as_ptr);
    // SAFETY: `live_new` and `live_flatten` are null or live pointers and editor globals are accessed on the main thread.
    unsafe {
        if live_new.is_some_and(super::host::is_window_aucmd) {
            return ptr::null_mut();
        }
        if new.is_null() {
            trigger_winnewpre();
        }
        let old = if flags & super::SPLIT_TOP != 0 {
            *super::host::first_win()
        } else if flags & super::SPLIT_BOTTOM != 0
            || LiveWindow::from_raw(*super::host::current_win())
                .is_some_and(|w| w.read(win::FLOATING_WIN))
        {
            lastwin_nofloating(ptr::null_mut())
        } else {
            *super::host::current_win()
        };
        let Some(mut live_old) = LiveWindowMut::from_raw(old) else {
            return ptr::null_mut();
        };
        let vertical = flags & crate::value::window::SPLIT_VERTICAL != 0;
        let top_level = flags & (super::SPLIT_TOP | super::SPLIT_BOTTOM) != 0;
        let layout = if vertical { 1u8 } else { 2u8 };
        let mut need_status = 0;
        if one_window(*super::host::first_win(), ptr::null_mut())
            && *super::host::last_status() == 1
            && live_old.read(win::STATUS_HEIGHT) == 0
        {
            if i64::from(live_old.read(win::HEIGHT)) <= *super::host::min_height() {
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
        let win_extent = if vertical { win::WIDTH } else { win::HEIGHT };
        let frame_extent = if vertical { fr::WIDTH } else { fr::HEIGHT };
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
            live_old.read(win::BAR_HEIGHT)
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
        let old_frame = live_old.read(win::FRAME);
        let nowin = WindowRef::from_raw(usize::MAX as *mut c_void);
        let frame_min = |f: LiveFrame<'_>| {
            if vertical {
                frame_minimum_live::<false>(f, nowin)
            } else {
                frame_minimum_live::<true>(f, nowin)
            }
        };
        let top_frame = LiveFrame::from_raw(*super::host::topframe());
        let old_live_frame = LiveFrame::from_raw(old_frame);
        let mut min_extent = if top_level { top_frame } else { old_live_frame }
            .map_or(0, frame_min)
            + if vertical { 0 } else { need_status };
        let available = if top_level {
            top_frame.map_or(0, |f| f.read(frame_extent))
        } else if *super::host::equal_always() != 0 {
            let mut previous = old_frame;
            let mut parent = old_live_frame.and_then(|f| f.parent());
            while let Some(p) = parent {
                if p.read(fr::LAYOUT) == layout {
                    let mut sibling = p.child();
                    while let Some(s) = sibling {
                        if s.as_ptr() != previous {
                            min_extent += frame_min(s);
                        }
                        sibling = s.next();
                    }
                }
                previous = p.as_ptr();
                parent = p.parent();
            }
            top_frame.map_or(0, |f| f.read(frame_extent))
        } else {
            old_live_frame.map_or(0, |f| f.read(frame_extent))
        };
        needed += min_extent;
        if available < needed {
            super::host::error(5, "");
            return ptr::null_mut();
        }
        if !vertical {
            old_height = live_old.read(win::HEIGHT);
            if need_status != 0 {
                live_old.write(win::STATUS_HEIGHT, 1);
                old_height -= 1;
            }
        }
        let old_extent = if vertical {
            live_old.read(win::WIDTH)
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
        let fixed = live_old.read(if vertical {
            win::FIXWIDTH
        } else {
            win::FIXHEIGHT
        }) != 0;
        if fixed {
            if vertical {
                win_setwidth_win(
                    live_old.read(win::WIDTH) + new_size + 1,
                    LiveWindowMut::from_raw(old),
                );
            } else {
                set_fraction_live(&mut live_old);
                fraction_set = true;
                win_setheight_win(
                    live_old.read(win::HEIGHT) + new_size + 1,
                    LiveWindowMut::from_raw(old),
                );
                old_height = live_old.read(win::HEIGHT) - need_status;
            }
        }
        let parent = old_live_frame.and_then(|f| f.parent());
        if !equal
            && *super::host::equal_always() != 0
            && size == 0
            && **super::EQUAL_DIRECTION != if vertical { b'v' } else { b'h' }
            && let Some(p) = parent
        {
            let mut sibling = p.child();
            while let Some(s) = sibling {
                if let Some(w) = s.win()
                    && w.as_ptr() != old
                {
                    let extent = w.read(win_extent);
                    let old_extent = if vertical {
                        live_old.read(win::WIDTH)
                    } else {
                        old_height
                    };
                    if extent > new_size || extent > old_extent - new_size - 1 {
                        equal = true;
                        break;
                    }
                }
                sibling = s.next();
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
        let previous = if after { old } else { live_old.read(win::PREV) };
        let window = if new.is_null() {
            win_alloc(LiveWindow::from_raw(previous), false)
        } else {
            win_append(
                LiveWindowMut::from_raw(previous),
                LiveWindowMut::from_raw(new),
                None,
            );
            new
        };
        let Some(mut live_win) = LiveWindowMut::from_raw(window) else {
            return ptr::null_mut();
        };
        if new.is_null() {
            new_frame_live(&mut live_win);
            if let Some(cur_win) = super::host::curwin_live() {
                win_init_live(&mut live_win, cur_win, flags);
            }
        } else if live_win.read(win::FLOATING_WIN) {
            let grid_ptr = live_win.field_ptr(win::GRID);
            super::host::remove_grid(grid_ptr.cast());
            if super::host::multigrid() {
                live_win.write(win::POS_CHANGED, true);
            } else {
                let grid_handle =
                    LiveScreenGrid::from_raw(grid_ptr).map_or(0, |g| g.read(screen_grid::HANDLE));
                eval_retired::reovim_window_hide_grid(grid_handle);
                win_free_grid_live(&mut live_win, true);
            }
            if live_win.read(win::EXTERNAL) {
                let cur_tab = *super::host::current_tab();
                let mut tab_ptr = *super::host::first_tab();
                while let Some(mut tp) = LiveTabpageMut::from_raw(tab_ptr) {
                    if tab_ptr != cur_tab && tp.read(tab::CURRENT) == window {
                        let first = tp.read(tab::FIRST);
                        tp.write(tab::CURRENT, first);
                    }
                    tab_ptr = tp.read(tab::NEXT);
                }
            }
            live_win.write(win::FLOATING_WIN, false);
            new_frame_live(&mut live_win);
            clear_float_config(
                &mut *live_win
                    .field_ptr(win::CONFIG)
                    .cast::<crate::value::abi_types::Config>(),
                true,
            );
            live_win.write(win::BORDER_ADJ, [0; 4]);
        }
        if !flatten.is_null() {
            frame_flatten(LiveFrame::from_raw(flatten));
        }
        let mut current_frame;
        let before;
        if top_level {
            if top_frame.is_some_and(|tf| tf.read(fr::LAYOUT) == layout) {
                let mut cur = top_frame.and_then(|tf| tf.child());
                if flags & super::SPLIT_BOTTOM != 0 {
                    while let Some(c) = cur {
                        match c.next() {
                            Some(next) => cur = Some(next),
                            None => break,
                        }
                    }
                }
                current_frame = cur.map_or(ptr::null_mut(), LiveFrame::as_ptr);
            } else {
                current_frame = *super::host::topframe();
            }
            before = flags & super::SPLIT_TOP != 0;
        } else {
            current_frame = live_old.read(win::FRAME);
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
        let cur_parent = LiveFrame::from_raw(current_frame).and_then(|f| f.parent());
        if cur_parent.is_none_or(|p| p.read(fr::LAYOUT) != layout) {
            let branch = crate::allocation::xcalloc(1, super::FRAME_SIZE).cast::<c_void>();
            *branch.cast::<RawFrame>() = *current_frame.cast::<RawFrame>();
            if let Some(mut cur_fr) = LiveFrameMut::from_raw(current_frame) {
                cur_fr.write(fr::LAYOUT, layout);
                cur_fr.write(fr::CHILD, branch);
                cur_fr.write(fr::WIN, ptr::null_mut());
            }
            if let Some(mut br) = LiveFrameMut::from_raw(branch) {
                br.write(fr::PARENT, current_frame);
                br.write(fr::NEXT, ptr::null_mut());
                br.write(fr::PREV, ptr::null_mut());
                current_frame = branch;
                if !br.read(fr::WIN).is_null() {
                    live_old.write(win::FRAME, branch);
                } else {
                    let mut child_ptr = br.read(fr::CHILD);
                    while let Some(mut c) = LiveFrameMut::from_raw(child_ptr) {
                        c.write(fr::PARENT, current_frame);
                        child_ptr = c.read(fr::NEXT);
                    }
                }
            }
        }
        let frame = live_win.read(win::FRAME);
        let cur_fr_parent =
            LiveFrame::from_raw(current_frame).map_or(ptr::null_mut(), |f| f.read(fr::PARENT));
        if let Some(mut live_fr) = LiveFrameMut::from_raw(frame) {
            live_fr.write(fr::PARENT, cur_fr_parent);
        }
        if let (Some(mut cur_fr_mut), Some(mut fr_mut)) = (
            LiveFrameMut::from_raw(current_frame),
            LiveFrameMut::from_raw(frame),
        ) {
            if before {
                frame_insert_live(&mut cur_fr_mut, &mut fr_mut);
            } else {
                frame_append_live(&mut cur_fr_mut, &mut fr_mut);
            }
        }
        if !fraction_set {
            set_fraction_live(&mut live_old);
        }
        let old_fraction = live_old.read(win::FRACTION);
        live_win.write(win::FRACTION, old_fraction);
        if vertical {
            let cur_scroll = LiveWindow::from_raw(*super::host::current_win())
                .map_or(0, |w| w.read(win::SCROLL));
            live_win.write(win::SCROLL, cur_scroll);
            if need_status != 0 {
                let new_h = live_old.read(win::HEIGHT) - 1;
                super::win_new_height_live(&mut live_old, new_h);
                live_old.write(win::STATUS_HEIGHT, need_status);
            }
            let cur_fr_height =
                LiveFrame::from_raw(current_frame).map_or(0, |f| f.read(fr::HEIGHT));
            if top_level {
                live_win.write(win::ROW, tabline_height());
                let status =
                    i32::from(*super::host::last_status() == 1 || *super::host::last_status() == 2);
                super::win_new_height_live(&mut live_win, cur_fr_height - status);
                live_win.write(win::STATUS_HEIGHT, status);
                live_win.write(win::HSEP, 0);
            } else {
                live_win.write(win::ROW, live_old.read(win::ROW));
                super::win_new_height_live(&mut live_win, live_old.read(win::HEIGHT));
                live_win.write(win::STATUS_HEIGHT, live_old.read(win::STATUS_HEIGHT));
                live_win.write(win::HSEP, live_old.read(win::HSEP));
            }
            if let Some(mut live_fr) = LiveFrameMut::from_raw(frame) {
                live_fr.write(fr::HEIGHT, cur_fr_height);
            }
            super::win_new_width_live(&mut live_win, new_size);
            if before {
                live_win.write(win::VSEP, 1);
            } else {
                live_win.write(win::VSEP, live_old.read(win::VSEP));
                live_old.write(win::VSEP, 1);
            }
            if top_level {
                if flags & super::SPLIT_BOTTOM != 0
                    && let Some(mut cur_fr_mut) = LiveFrameMut::from_raw(current_frame)
                {
                    super::frame_set_vsep_live(&mut cur_fr_mut, true);
                }
                let cur_fr_width =
                    LiveFrame::from_raw(current_frame).map_or(0, |f| f.read(fr::WIDTH));
                if let Some(mut cur_fr_mut) = LiveFrameMut::from_raw(current_frame) {
                    super::frame_new_width_live(
                        &mut cur_fr_mut,
                        cur_fr_width - (new_size + i32::from(flags & super::SPLIT_TOP != 0)),
                        flags & super::SPLIT_TOP != 0,
                        false,
                    );
                }
            } else {
                let new_w = live_old.read(win::WIDTH) - (new_size + 1);
                super::win_new_width_live(&mut live_old, new_w);
            }
            if before {
                let old_col = live_old.read(win::COL);
                live_win.write(win::COL, old_col);
                live_old.write(win::COL, old_col + new_size + 1);
            } else {
                live_win.write(
                    win::COL,
                    live_old.read(win::COL) + live_old.read(win::WIDTH) + 1,
                );
            }
            frame_fix_width_live(&mut live_old);
            frame_fix_width_live(&mut live_win);
        } else {
            let global = global_stl_height() > 0;
            if top_level {
                live_win.write(win::COL, 0);
                super::win_new_width_live(&mut live_win, super::host::columns_val());
                live_win.write(win::VSEP, 0);
            } else {
                live_win.write(win::COL, live_old.read(win::COL));
                super::win_new_width_live(&mut live_win, live_old.read(win::WIDTH));
                live_win.write(win::VSEP, live_old.read(win::VSEP));
            }
            let cur_fr_width = LiveFrame::from_raw(current_frame).map_or(0, |f| f.read(fr::WIDTH));
            if let Some(mut live_fr) = LiveFrameMut::from_raw(frame) {
                live_fr.write(fr::WIDTH, cur_fr_width);
            }
            super::win_new_height_live(&mut live_win, new_size);
            let old_status = live_old.read(win::STATUS_HEIGHT);
            if before {
                live_win.write(win::HSEP, i32::from(global));
            } else {
                live_win.write(win::HSEP, live_old.read(win::HSEP));
                live_old.write(win::HSEP, i32::from(global));
            }
            if top_level {
                let cur_fr_height =
                    LiveFrame::from_raw(current_frame).map_or(0, |f| f.read(fr::HEIGHT));
                let mut height = cur_fr_height - new_size;
                if global {
                    if flags & super::SPLIT_BOTTOM != 0
                        && let Some(mut live_cur) = LiveFrameMut::from_raw(current_frame)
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
                        && let Some(mut live_cur) = LiveFrameMut::from_raw(current_frame)
                    {
                        frame_add_edge_live(&mut live_cur, true);
                    }
                }
                if let Some(mut cur_fr_mut) = LiveFrameMut::from_raw(current_frame) {
                    super::frame_new_height_live(
                        &mut cur_fr_mut,
                        height,
                        flags & super::SPLIT_TOP != 0,
                        false,
                        false,
                    );
                }
            } else {
                super::win_new_height_live(&mut live_old, old_height - (new_size + 1));
            }
            if before {
                let old_row = live_old.read(win::ROW);
                live_win.write(win::ROW, old_row);
                live_win.write(win::STATUS_HEIGHT, i32::from(!global));
                live_old.write(win::ROW, old_row + live_win.read(win::HEIGHT) + 1);
            } else {
                live_win.write(
                    win::ROW,
                    live_old.read(win::ROW) + live_old.read(win::HEIGHT) + 1,
                );
                live_win.write(win::STATUS_HEIGHT, if global { 0 } else { old_status });
                if !global && flags & super::SPLIT_BOTTOM == 0 {
                    live_old.write(win::STATUS_HEIGHT, 1);
                }
            }
            frame_fix_height_live(&mut live_win);
            frame_fix_height_live(&mut live_old);
        }
        if top_level {
            win_comp_pos();
        }
        redraw_level_live(
            Some(live_win.as_ref()),
            crate::value::window::UPDATE_INVALID,
        );
        redraw_level_live(
            Some(live_old.as_ref()),
            crate::value::window::UPDATE_INVALID,
        );
        super::host::status_redraw_all();
        if need_status != 0 {
            super::host::split_clear_message();
        }
        if equal || direction != 0 {
            win_equal(
                Some(live_win.as_ref()),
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
        } else if !super::host::is_window_aucmd(live_win.as_ref()) {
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
                Some(live_win.as_ref()),
                if new.is_null() { super::ENTER_NEW } else { 0 }
                    | crate::value::window::ENTER_AUTOCMD
                    | crate::value::window::LEAVE_AUTOCMD,
            );
        }
        *desired.cast_mut() = i64::from(saved);
        if tabpage_win_valid(*super::host::current_tab(), old) {
            live_old.write(win::POS_CHANGED, true);
        }
        window
    }
}
export!(win_split_ins reovim_win_split_ins, win_split_ins);

// File lookup and editing are services from the still-native buffer/path modules.
// Window selection, splitting, binding reset and failure rollback stay in Rust.
fn window_goto_file(command: i32, count: i32) {
    // SAFETY: Opens the filename under the cursor in a split window on the editor main thread.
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
            window = swbuf_goto_win_with_buf(super::host::find_filename_buffer(CStr::from_ptr(
                filename.cast(),
            )));
        }
        if window.is_null() && win_split(0, 0) != 0 {
            if let Some(mut cur_win) = LiveWindowMut::from_raw(*super::host::current_win()) {
                cur_win.write(reovim_base::typed_refs::win::SCROLLBIND, 0);
                cur_win.write(reovim_base::typed_refs::win::CURSORBIND, 0);
            }
            if super::host::edit_filename(CStr::from_ptr(filename.cast())) == 0 {
                win_close(super::host::curwin_live(), false, false);
                goto_tabpage_win(LiveTabpage::from_raw(old_tab), old_window);
            } else {
                window = *super::host::current_win();
            }
        }
        if !window.is_null() && command == i32::from(b'F') && line >= 0 {
            if let Some(mut cur_win) = LiveWindowMut::from_raw(*super::host::current_win()) {
                let mut cursor = cur_win.read(reovim_base::typed_refs::win::CURSOR);
                cursor.line = line;
                cur_win.write(reovim_base::typed_refs::win::CURSOR, cursor);
            }
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(
                *super::host::current_win(),
            );
            super::host::begin_start_line();
        }
        crate::allocation::xfree(filename.cast());
    }
}
fn do_window(command: i32, mut count: i32, mut extra: i32) {
    use reovim_base::typed_refs::win;
    // SAFETY: Dispatches `<C-w>` window commands on the editor main thread.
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
                if command == 110
                    || super::host::curbuf_live()
                        .is_some_and(|b| super::host::buffer_type_live(b, false))
                {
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
                    LiveWindow::from_raw(*super::host::current_win())
                        .map_or(0, |w| w.read(win::ALT_FNUM))
                } else {
                    count
                };
                if super::host::find_buffer(number).is_null() {
                    super::host::window_command_error(i32::from(count != 0), count);
                } else if !super::host::current_buffer_locked() && win_split(0, 0) != 0 {
                    super::host::edit_alternate(if count == 0 {
                        LiveWindow::from_raw(*super::host::current_win())
                            .map_or(0, |w| w.read(win::ALT_FNUM))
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
                let target = super::host::windows_live_iter().find(|w| w.read(win::PREVIEW) != 0);
                match target {
                    None => super::host::window_command_error(2, 0),
                    Some(w) => win_goto(Some(w)),
                }
            }
            119 | 87 => {
                if *super::host::first_win() == *super::host::last_win() && count != 1 {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                } else {
                    let unfocusable = |w: LiveWindow<'_>| {
                        w.read(win::FLOATING_WIN) && (w.read(win::HIDE) || !w.read(win::FOCUSABLE))
                    };
                    let mut target: Option<LiveWindow<'_>>;
                    if count != 0 {
                        target = LiveWindow::from_raw(*super::host::first_win());
                        let mut last_focusable = target;
                        while let Some(w) = target {
                            count -= 1;
                            if count <= 0 {
                                break;
                            }
                            if !unfocusable(w) {
                                last_focusable = Some(w);
                            }
                            let Some(next) = w.next() else {
                                break;
                            };
                            target = Some(next);
                        }
                        while let Some(w) = target {
                            if !unfocusable(w) {
                                break;
                            }
                            target = w.next();
                        }
                        if target.is_none() {
                            target = last_focusable;
                        }
                    } else if command == 87 {
                        target = LiveWindow::from_raw(*super::host::current_win())
                            .and_then(LiveWindow::prev)
                            .or_else(|| LiveWindow::from_raw(*super::host::last_win()));
                        while let Some(w) = target {
                            if !unfocusable(w) {
                                break;
                            }
                            target = w.prev();
                        }
                    } else {
                        target = LiveWindow::from_raw(*super::host::current_win())
                            .and_then(LiveWindow::next);
                        while let Some(w) = target {
                            if !unfocusable(w) {
                                break;
                            }
                            target = w.next();
                        }
                        if target.is_none() {
                            target = LiveWindow::from_raw(*super::host::first_win());
                        }
                    }
                    win_goto(target);
                }
            }
            106 | 107 => {
                if let (Some(ct), Some(cw)) =
                    (super::host::curtab_live(), super::host::curwin_live())
                    && let Some(target) =
                        neighbor_frame_live::<true>(ct, cw, command == 107, count_one)
                {
                    win_goto(Some(target));
                }
            }
            104 | 108 => {
                if let (Some(ct), Some(cw)) =
                    (super::host::curtab_live(), super::host::curwin_live())
                    && let Some(target) =
                        neighbor_frame_live::<false>(ct, cw, command == 104, count_one)
                {
                    win_goto(Some(target));
                }
            }
            84 => {
                if one_window(*super::host::current_win(), ptr::null_mut()) {
                    super::host::close_others_message(1);
                } else {
                    let old = *super::host::current_tab();
                    let window = *super::host::current_win();
                    if !win_new_tabpage(count, None, true, None).is_null() && valid_tabpage(old) {
                        let new = *super::host::current_tab();
                        goto_tabpage_tp(LiveTabpage::from_raw(old), true, true);
                        if *super::host::current_win() == window {
                            win_close(super::host::curwin_live(), false, false);
                        }
                        if valid_tabpage(new) {
                            goto_tabpage_tp(LiveTabpage::from_raw(new), true, true);
                            super::host::autocmd(super::EVENT_TABNEWENTERED);
                        }
                    }
                }
            }
            116 => win_goto(super::host::firstwin_live()),
            98 => win_goto(LiveWindow::from_raw(lastwin_nofloating(ptr::null_mut()))),
            112 => {
                let previous = *super::host::prev_win();
                let prev_unfocusable = LiveWindow::from_raw(previous)
                    .is_some_and(|w| w.read(win::HIDE) || !w.read(win::FOCUSABLE));
                if !tabpage_win_valid(*super::host::current_tab(), previous) || prev_unfocusable {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                } else {
                    win_goto(LiveWindow::from_raw(previous));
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
                    win_splitmove(super::host::curwin_live(), count, flags);
                }
            }
            61 => {
                let modifier = *super::host::split_modifiers()
                    & (crate::value::window::SPLIT_VERTICAL | super::SPLIT_HORIZONTAL);
                win_equal(
                    None,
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
                let cur_height = super::host::curwin_live().map_or(0, |w| w.read(win::HEIGHT));
                let height = if command == 43 {
                    cur_height + count_one
                } else if command == 45 {
                    cur_height - count_one
                } else if count != 0 {
                    count
                } else {
                    super::host::rows_val()
                        - retired::reovim_window_min_ch()
                            .load(core::sync::atomic::Ordering::Relaxed)
                            as i32
                };
                win_setheight_win(height, super::host::curwin_live_mut());
            }
            62 | 60 | 124 => {
                let cur_width = super::host::curwin_live().map_or(0, |w| w.read(win::WIDTH));
                let width = if command == 62 {
                    cur_width + count_one
                } else if command == 60 {
                    cur_width - count_one
                } else if count != 0 {
                    count
                } else {
                    super::host::columns_val()
                };
                win_setwidth_win(width, super::host::curwin_live_mut());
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
                let mut copy = Vec::with_capacity(len + 1);
                copy.extend_from_slice(core::slice::from_raw_parts(identifier, len));
                copy.push(0);
                if let Ok(copy_cstr) = CStr::from_bytes_with_nul(&copy) {
                    super::host::find_path_pattern(
                        copy_cstr,
                        count == 0,
                        command == 105,
                        count_one,
                    );
                }
                if let Some(mut cur_win) = LiveWindowMut::from_raw(*super::host::current_win()) {
                    cur_win.write(win::SET_CURSWANT, 1);
                }
            }
            13 => {
                if super::host::curbuf_live()
                    .is_some_and(|b| super::host::buffer_type_live(b, false))
                {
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
                        let Some(cur_win) = LiveWindow::from_raw(*super::host::current_win())
                        else {
                            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                            return;
                        };
                        if cur_win.read(win::FLOATING_WIN) || !super::host::multigrid() {
                            crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
                            return;
                        }
                        let cfg = crate::value::abi_types::Config {
                            width: cur_win.read(win::WIDTH),
                            height: cur_win.read(win::HEIGHT),
                            external: true,
                            ..Default::default()
                        };
                        let mut error = ApiError {
                            kind: super::ERROR_NONE,
                            message: ptr::null_mut(),
                        };
                        if win_new_float_live(
                            super::host::curwin_live_mut(),
                            false,
                            &cfg,
                            &mut error,
                        )
                        .is_null()
                        {
                            super::host::show_api_error_ref(&mut error);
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
export!(safe reovim_do_window,do_window,(command:i32,count:i32,extra:i32)->());

fn enter_window(window: Option<LiveWindow<'_>>, undo: bool) {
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
    fn as_c_str(&self) -> &CStr {
        CStr::from_bytes_with_nul(&self.bytes[self.start..])
            .expect("WindowDecimal is NUL-terminated")
    }
    fn digits(&self) -> &[u8] {
        &self.bytes[self.start..20]
    }
}

include!("float.rs");
include!("buffer.rs");

include!("write.rs");

// Preserve Native by-value WinConfig snapshot before any callbacks in float creation.
fn new_aucmd_float(source: &crate::value::abi_types::Config, error: &mut ApiError) -> *mut c_void {
    let cfg = *source;
    win_new_float_live(None, true, &cfg, error)
}
fn text_screenpos(
    window: LiveWindow<'_>,
    position: &mut crate::value::mbyte::Position,
    row: &mut i32,
    start: &mut i32,
) {
    let (mut col, mut end) = (0, 0);
    // SAFETY: `window` is a live `win_T` and output references are valid on the editor main thread.
    unsafe {
        crate::upcalls_l5_cursor::reovim_upcall_l5c_textpos2screenpos(
            window.as_ptr(),
            position,
            row,
            start,
            &mut col,
            &mut end,
            true,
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
        FloatCompInput, RawAucmdWin, RawFrame, RawTagEntry, clamp_win_height, clamp_win_width,
        compute_available_rows, compute_fix_cursor_target, compute_float_comp_pos,
        compute_float_relative_row_offset, compute_max_wincount, compute_overflow_skipcol,
        compute_status_drag_down_base_room, decode_win_sizes, default_scroll_amount,
        encode_win_sizes, format_cmd_with_count_into, frame_outer_height, frame_outer_width,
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

    #[test]
    fn win_size_snapshot_encode_decode_and_abi_slot_invariants() {
        let mut buf = [0i32; 7];
        let written = encode_win_sizes(40, [(80, 20), (40, 19), (40, 19)], &mut buf);
        assert_eq!(written, 7);
        assert_eq!(buf, [40, 80, 20, 40, 19, 40, 19]);

        let decoded: Vec<(i32, i32)> = decode_win_sizes(&buf[..written], 3, 40)
            .expect("matching header and count should decode")
            .collect();
        assert_eq!(decoded, vec![(80, 20), (40, 19), (40, 19)]);

        // Mismatched rows or window count or empty buffer must reject.
        assert!(decode_win_sizes(&buf[..written], 3, 41).is_none());
        assert!(decode_win_sizes(&buf[..written], 2, 40).is_none());
        assert!(decode_win_sizes(&[], 0, 40).is_none());
        assert_eq!(encode_win_sizes(40, [(80, 20)], &mut []), 0);

        // Zero-window snapshot round-trip.
        let mut single = [0i32; 1];
        assert_eq!(encode_win_sizes(24, core::iter::empty(), &mut single), 1);
        assert_eq!(
            decode_win_sizes(&single, 0, 24)
                .expect("zero-window snapshot")
                .collect::<Vec<_>>(),
            Vec::<(i32, i32)>::new()
        );

        // Verify typed opaque slot sizes and Config virttext field offsets match ABI constants.
        assert_eq!(core::mem::size_of::<RawTagEntry>(), super::super::TAG_SIZE);
        assert_eq!(core::mem::size_of::<RawFrame>(), super::super::FRAME_SIZE);
        assert_eq!(
            core::mem::size_of::<RawAucmdWin>(),
            super::super::AUCMD_SIZE
        );
        assert_eq!(
            core::mem::offset_of!(crate::value::abi_types::Config, title_chunks),
            super::super::CONFIG_TITLE
        );
        assert_eq!(
            core::mem::offset_of!(crate::value::abi_types::Config, footer_chunks),
            super::super::CONFIG_FOOTER
        );
    }

    #[test]
    fn window_decimal_as_c_str_and_digits() {
        for (val, expected) in [(0i64, c"0"), (1000, c"1000"), (-42, c"-42")] {
            let dec = super::WindowDecimal::new(val);
            assert_eq!(dec.as_c_str(), expected);
            assert_eq!(dec.digits(), expected.to_bytes());
        }
    }
}
