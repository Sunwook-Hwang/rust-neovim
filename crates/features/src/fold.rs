//! The folds of a window: queries, manual changes, and updates after a change of the text.
//!
//! The folds are in the window store ([`reovim_base::folds`]). Nothing here keeps a level of them
//! while something runs that can change them.
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::arena::WindowId;
use reovim_base::folds::{Fold, FoldList, FoldState};
use reovim_base::option_text::OptionBytes;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut};
/// `MODE_INSERT` (state_defs.h) and `UPD_INVERTED` (drawscreen.h).
const MODE_INSERT: i32 = 0x10;
const UPD_INVERTED: i32 = 20;
// `win_T` field offsets.
pub(super) const W_FOLDINVALID: usize = 665;
pub(super) const W_P_FEN: usize = 856;
pub(super) const W_P_FDM: usize = 888;

pub mod host {
    use super::*;

    #[inline(always)]
    pub(crate) fn in_insert_mode() -> bool {
        reovim_base::live_state::mode_state() & MODE_INSERT != 0
    }
    #[inline(always)]
    pub fn invalid() -> usize {
        W_FOLDINVALID
    }
    #[inline(always)]
    pub fn method() -> usize {
        W_P_FDM
    }
    #[inline(always)]
    pub fn enabled() -> usize {
        W_P_FEN
    }

    #[inline(always)]
    pub fn foldlevel() -> usize {
        retired::W_P_FDL
    }
}
use crate::options::field;

fn level_safe(mut folds: &FoldList, mut line: i32) -> i32 {
    let mut count = 0;
    while let Ok(idx) = folds.find(line) {
        let fold = &folds[idx];
        line -= fold.top;
        folds = &fold.nested;
        count += 1;
    }
    count
}

fn open_nested_safe(fold: &mut Fold) {
    for child in fold.nested.iter_mut() {
        open_nested_safe(child);
        child.state = FoldState::Open;
    }
}

fn delete_entry_safe(array: &mut FoldList, index: usize, recursive: bool) {
    if recursive {
        array.remove(index);
    } else {
        array.dissolve(index);
    }
}

fn deepest_safe(folds: &[Fold]) -> i32 {
    let mut maximum = 0;
    for fold in folds {
        let depth = if fold.nested.is_empty() {
            1
        } else {
            deepest_safe(&fold.nested) + 1
        };
        maximum = maximum.max(depth);
    }
    maximum
}

fn small_maybe_safe(folds: &[Fold]) {
    for fold in folds {
        fold.small.set(None);
    }
}

fn split_safe(array: &mut FoldList, index: usize, top: i32, bottom: i32) {
    let fold = &mut array[index];
    let mut next = Fold {
        top: bottom + 1,
        len: fold.len - (bottom + 1 - fold.top),
        state: fold.state,
        ..Fold::default()
    };
    fold.small.set(None);
    let delta = next.top - fold.top;
    let (Ok(first_moved) | Err(first_moved)) = fold.nested.find(delta);
    fold.nested.move_tail(first_moved, &mut next.nested, -delta);
    fold.len = top - fold.top;
    array.insert(index + 1, next);
}

fn adjust_safe(
    array: &mut FoldList,
    line1: i32,
    line2: i32,
    amount: i32,
    after: i32,
    insert_mode: bool,
) {
    if array.is_empty() {
        return;
    }
    let top = if insert_mode && amount == 1 && line2 == i32::MAX {
        line1 + 1
    } else {
        line1
    };
    let mut index = match array.find(line1) {
        Ok(i) | Err(i) => i,
    };
    while index < array.len() {
        let (fold_top, fold_len) = {
            let f = &array[index];
            (f.top, f.len)
        };
        let last = fold_top + fold_len - 1;
        if last < line1 {
            index += 1;
            continue;
        }
        if fold_top > line2 {
            if after == 0 {
                break;
            }
            array[index].top += after;
        } else if fold_top >= top && last <= line2 {
            if amount == i32::MAX {
                delete_entry_safe(array, index, true);
                continue;
            }
            array[index].top += amount;
        } else if fold_top < top {
            let f = &mut array[index];
            adjust_safe(
                &mut f.nested,
                line1 - f.top,
                line2 - f.top,
                amount,
                after,
                insert_mode,
            );
            if last <= line2 {
                if amount == i32::MAX {
                    f.len = line1 - f.top;
                } else {
                    f.len += amount;
                }
            } else {
                f.len += after;
            }
        } else if amount == i32::MAX {
            let f = &mut array[index];
            adjust_safe(
                &mut f.nested,
                0,
                line2 - f.top,
                amount,
                after + (f.top - top),
                insert_mode,
            );
            f.len -= line2 - f.top + 1;
            f.top = line1;
        } else {
            let f = &mut array[index];
            adjust_safe(
                &mut f.nested,
                0,
                line2 - f.top,
                amount,
                after - amount,
                insert_mode,
            );
            f.len += after - amount;
            f.top += amount;
        }
        index += 1;
    }
}

fn remove_safe(array: &mut FoldList, top: i32, bottom: i32, insert_mode: bool) -> bool {
    if bottom < top {
        return false;
    }
    let mut changed = false;
    loop {
        if array.is_empty() {
            break;
        }
        match array.find(top) {
            Ok(idx) if array[idx].top < top => {
                let (fold_top, fold_end) = {
                    let f = &array[idx];
                    (f.top, f.top + f.len - 1)
                };
                remove_safe(
                    &mut array[idx].nested,
                    top - fold_top,
                    bottom - fold_top,
                    insert_mode,
                );
                if fold_end > bottom {
                    split_safe(array, idx, top, bottom);
                } else {
                    array[idx].len = top - fold_top;
                }
                changed = true;
                continue;
            }
            Ok(idx) | Err(idx) => {
                if idx >= array.len() || array[idx].top > bottom {
                    break;
                }
                if array[idx].top >= top {
                    changed = true;
                    let fold = &mut array[idx];
                    if fold.top + fold.len - 1 > bottom {
                        adjust_safe(
                            &mut fold.nested,
                            0,
                            bottom - fold.top,
                            i32::MAX,
                            fold.top - bottom - 1,
                            insert_mode,
                        );
                        fold.len -= bottom - fold.top + 1;
                        fold.top = bottom + 1;
                        break;
                    }
                    delete_entry_safe(array, idx, true);
                }
            }
        }
    }
    changed
}

/// `first` goes on with the lines and the folds of `second`, which was behind it.
fn merge(first: &mut Fold, mut second: Fold) {
    if let (Ok(last), Ok(next)) = (first.nested.find(first.len - 1), second.nested.find(0)) {
        let next = second.nested.remove(next);
        merge(&mut first.nested[last], next);
    }
    second.nested.move_tail(0, &mut first.nested, first.len);
    first.len += second.len;
}

/// Merges the fold behind the one at `index` into it.
fn merge_next(array: &mut FoldList, index: usize) {
    let next = array.remove(index + 1);
    merge(&mut array[index], next);
}

fn close_recursive_safe(folds: &mut [Fold], line: i32, level: i32) -> bool {
    let mut changed = false;
    for fold in folds {
        if fold.state == FoldState::Open {
            if level <= 0 && (line < fold.top || line >= fold.top + fold.len) {
                fold.state = FoldState::ByLevel;
                changed = true;
            } else {
                let rel = line - fold.top;
                changed |= close_recursive_safe(&mut fold.nested, rel, level - 1);
            }
        }
    }
    changed
}
#[inline]
fn method_matches(foldmethod: &[u8], index: usize, character: u8) -> bool {
    !foldmethod.is_empty() && foldmethod.get(index) == Some(&character)
}

#[inline]
pub(crate) fn window_method(window: LiveWindow<'_>, index: usize, character: u8) -> bool {
    let foldmethod = window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMETHOD);
    method_matches(&foldmethod, index, character)
}

/// [`window_method`] for a window that may be gone.
fn method(window: *mut c_void, index: usize, character: u8) -> bool {
    LiveWindow::find(window).is_some_and(|window| window_method(window, index, character))
}
fn current_method(index: usize, character: u8) -> bool {
    crate::value::window::host::curwin_live()
        .is_some_and(|window| window_method(window, index, character))
}
/// Moves the folds of `window` with its lines (`foldMarkAdjust()`).
pub fn adjust(window: LiveWindow<'_>, mut line1: i32, mut line2: i32, amount: i32, after: i32) {
    if amount == i32::MAX && line2 >= line1 && line2 - line1 >= -after {
        line2 = line1 - after - 1;
    }
    line2 = line2.max(line1);
    let insert_mode = host::in_insert_mode();
    if insert_mode && amount == 1 && line2 == i32::MAX {
        line1 -= 1;
    }
    if window.has_folds() {
        window.with_folds(|folds| adjust_safe(folds, line1, line2, amount, after, insert_mode));
    }
}
/// `window` has no folds any more, and none to compute.
pub fn clear(window: LiveWindow<'_>) {
    window.with_folds(FoldList::clear);
    window
        .to_mut()
        .write(reovim_state::typed_refs::win::FOLDINVALID, false);
}
/// Whether `w` may have folds: they are on, and its method makes them or some were made by hand.
pub fn any_folding(w: LiveWindow<'_>) -> bool {
    w.buffer().is_some_and(|buffer| {
        buffer
            .read(reovim_state::typed_refs::buf::TERMINAL)
            .is_none()
            && w.read(reovim_state::typed_refs::win::FOLDENABLE) != 0
            && (!window_method(w, 3, b'u') || w.has_folds())
    })
}
pub fn reovim_fold_method_manual(window: *mut c_void) -> bool {
    method(window, 3, b'u')
}
pub(crate) fn reovim_fold_method_indent(window: *mut c_void) -> bool {
    method(window, 0, b'i')
}
pub fn reovim_fold_method_expr(window: *mut c_void) -> bool {
    method(window, 1, b'x')
}
pub fn reovim_fold_method_marker(window: *mut c_void) -> bool {
    method(window, 2, b'r')
}
pub fn reovim_fold_method_syntax(window: *mut c_void) -> bool {
    method(window, 0, b's')
}
pub fn reovim_fold_method_diff(window: *mut c_void) -> bool {
    method(window, 0, b'd')
}

/// Computes the folds of `window` when they are out of date.
fn check_update(window: LiveWindow<'_>) {
    if window.read(reovim_state::typed_refs::win::FOLDINVALID) {
        update_window(window, 1, i32::MAX);
        window
            .to_mut()
            .write(reovim_state::typed_refs::win::FOLDINVALID, false);
    }
}
fn check_small_safe(
    fold: &Fold,
    offset: i32,
    foldminlines: i64,
    mut plines: impl FnMut(i32) -> i32,
) {
    if fold.small.get().is_some() {
        return;
    }
    small_maybe_safe(&fold.nested);
    if i64::from(fold.len) > foldminlines {
        fold.small.set(Some(false));
    } else {
        let mut count = 0;
        for n in 0..fold.len {
            count += plines(fold.top + offset + n);
            if i64::from(count) > foldminlines {
                fold.small.set(Some(false));
                return;
            }
        }
        fold.small.set(Some(true));
    }
}

#[derive(Clone, Copy)]
struct ClosedCheckCtx {
    level: i32,
    offset: i32,
    foldlevel: i64,
    foldminlines: i64,
}

fn check_closed_safe(
    fold: &Fold,
    use_level: &mut bool,
    maybe_small: &mut bool,
    ctx: ClosedCheckCtx,
    plines: impl FnMut(i32) -> i32,
) -> bool {
    let mut closed = false;
    if *use_level || fold.state == FoldState::ByLevel {
        *use_level = true;
        closed = i64::from(ctx.level) >= ctx.foldlevel;
    } else if fold.state == FoldState::Closed {
        closed = true;
    }
    if fold.small.get().is_none() {
        *maybe_small = true;
    }
    if closed {
        if *maybe_small {
            fold.small.set(None);
        }
        check_small_safe(fold, ctx.offset, ctx.foldminlines, plines);
        if fold.small.get() == Some(true) {
            closed = false;
        }
    }
    closed
}
#[derive(Clone, Copy)]
struct ManualCtx {
    opening: bool,
    recursive: bool,
    foldlevel: i64,
}

struct ManualState {
    use_level: bool,
    next: i32,
    done: i32,
}

fn manual_tree_safe(
    folds: &mut FoldList,
    line: i32,
    offset: i32,
    level: i32,
    ctx: ManualCtx,
    state: &mut ManualState,
) -> (bool, bool) {
    let idx = match folds.find(line) {
        Ok(i) => i,
        Err(i) => {
            if let Some(f) = folds.get(i) {
                state.next = f.top + offset;
            }
            return (false, false);
        }
    };
    if let Some(after_fold) = folds.get(idx + 1) {
        state.next = after_fold.top + offset;
    }
    let fold = &mut folds[idx];
    if state.use_level || fold.state == FoldState::ByLevel {
        state.use_level = true;
        fold.state = if i64::from(level) >= ctx.foldlevel {
            FoldState::Closed
        } else {
            FoldState::Open
        };
        for child in fold.nested.iter_mut() {
            child.state = FoldState::ByLevel;
        }
    }
    if !ctx.opening && ctx.recursive {
        if fold.state != FoldState::Closed {
            state.done |= 1;
            fold.state = FoldState::Closed;
        }
    } else if fold.state == FoldState::Closed {
        if ctx.opening {
            fold.state = FoldState::Open;
            state.done |= 1;
            if ctx.recursive {
                open_nested_safe(fold);
            }
        }
        return (true, false);
    }
    let fold_top = fold.top;
    let (_, child_closed_target) = manual_tree_safe(
        &mut fold.nested,
        line - fold_top,
        offset + fold_top,
        level + 1,
        ctx,
        state,
    );
    if !child_closed_target && !ctx.opening {
        fold.state = FoldState::Closed;
        state.done |= 1;
    }
    (true, true)
}

fn manual_window(
    window: LiveWindow<'_>,
    line: i32,
    opening: bool,
    recursive: bool,
    done_out: Option<&mut i32>,
) -> i32 {
    check_update(window);
    let foldlevel = window.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let mut state = ManualState {
        use_level: false,
        next: i32::MAX,
        done: 0,
    };
    let ctx = ManualCtx {
        opening,
        recursive,
        foldlevel,
    };
    let (found_fold, _) =
        window.with_folds(|folds| manual_tree_safe(folds, line, 0, 0, ctx, &mut state));
    if found_fold && state.done & 1 != 0 {
        retired::changed_window_setting(window);
    }
    if found_fold {
        window
            .to_mut()
            .write(reovim_state::typed_refs::win::FOLD_MANUAL, true);
        state.done |= 2;
    } else if done_out.is_none()
        && crate::value::window::host::curwin_live().is_some_and(|current| current == window)
    {
        retired::reovim_fold_native_nofold_error();
    }
    if let Some(out) = done_out {
        *out |= state.done;
    }
    state.next
}
fn new_level_window(window: LiveWindow<'_>) {
    check_update(window);
    if window.read(reovim_state::typed_refs::win::FOLD_MANUAL) {
        window.with_folds(|folds| {
            for fold in folds.iter_mut() {
                fold.state = FoldState::ByLevel;
            }
        });
        window
            .to_mut()
            .write(reovim_state::typed_refs::win::FOLD_MANUAL, false);
    }
    retired::changed_window_setting(window);
}
pub(super) fn fold_level(line: i32) -> i32 {
    let Some(window) = crate::value::window::host::curwin_live() else {
        return 0;
    };
    let (inv_top, inv_bot) = retired::invalid_range();
    let (prev_line, prev_lvl) = retired::prev_level();
    if inv_top == 0 {
        check_update(window);
    } else if line == prev_line && prev_lvl >= 0 {
        return prev_lvl;
    } else if line >= inv_top && line <= inv_bot {
        return -1;
    }
    if any_folding(window) {
        window.read_folds(|folds| level_safe(folds, line))
    } else {
        0
    }
}
/// How deep the folds of `window` are nested.
pub fn deepest(window: LiveWindow<'_>) -> i32 {
    check_update(window);
    window.read_folds(|folds| deepest_safe(folds))
}
// Exported for plugin `ffi.cdef` callers (nvim-ufo, bartender.nvim).
#[unsafe(export_name = "clearFolding")]
pub extern "C" fn c_clear_folding(window: *const core::ffi::c_void) {
    if let Some(window) = LiveWindow::find(window) {
        clear(window);
    }
}
#[unsafe(export_name = "getDeepestNesting")]
pub extern "C" fn c_deepest_nesting(window: *const core::ffi::c_void) -> i32 {
    LiveWindow::find(window).map_or(0, deepest)
}

/// `'foldclose'`: closes the folds the cursor is not in.
pub fn reovim_fold_check_close() {
    if reovim_base::option_values::FOLDCLOSE.first_byte() == 0 {
        return;
    }
    let Some(cw) = crate::value::window::host::curwin_live() else {
        return;
    };
    check_update(cw);
    let cursor_line = cw.read(reovim_state::typed_refs::win::CURSOR).line;
    let foldlevel = cw.read(reovim_state::typed_refs::win::FOLDLEVEL) as i32;
    if cw.with_folds(|folds| close_recursive_safe(folds, cursor_line, foldlevel)) {
        retired::changed_window_setting(cw);
    }
}

use crate::value::mbyte::Position;
#[repr(C)]
#[derive(Default)]
pub struct FoldInfo {
    pub line: i32,
    pub level: i32,
    pub low_level: i32,
    pub lines: i32,
}
/// Most windows have no folds. When the fold tree is up to date and the window has no
/// folds, answer here without entering the general search below.
#[inline]
pub fn has_fold(
    window: LiveWindow<'_>,
    line: i32,
    first_out: Option<&mut i32>,
    last_out: Option<&mut i32>,
    cache: bool,
    info: Option<&mut FoldInfo>,
) -> bool {
    let no_folds = !window.read(reovim_state::typed_refs::win::FOLDINVALID) && !any_folding(window);
    if no_folds {
        if let Some(info) = info {
            info.level = 0;
        }
        return false;
    }
    find_fold(window, line, first_out, last_out, cache, info)
}
struct FoldSearchResult {
    folded: bool,
    first: i32,
    last: i32,
    level: i32,
    low_level: i32,
    relative: i32,
}

fn find_fold_in_tree_safe(
    mut folds: &FoldList,
    line: i32,
    foldlevel: i64,
    foldminlines: i64,
    mut plines: impl FnMut(i32) -> i32,
) -> FoldSearchResult {
    let mut folded = false;
    let mut first = 0;
    let mut last = 0;
    let mut relative = line;
    let mut level = 0;
    let mut low_level = 0;
    let mut maybe_small = false;
    let mut use_level = false;
    while let Ok(idx) = folds.find(relative) {
        let fold = &folds[idx];
        if relative == fold.top && low_level == 0 {
            low_level = level + 1;
        }
        first += fold.top;
        last += fold.top;
        folded = check_closed_safe(
            fold,
            &mut use_level,
            &mut maybe_small,
            ClosedCheckCtx {
                level,
                offset: line - relative,
                foldlevel,
                foldminlines,
            },
            &mut plines,
        );
        if folded {
            last += fold.len - 1;
            break;
        }
        relative -= fold.top;
        folds = &fold.nested;
        level += 1;
    }
    FoldSearchResult {
        folded,
        first,
        last,
        level,
        low_level,
        relative,
    }
}

#[inline(never)]
fn find_fold(
    window: LiveWindow<'_>,
    line: i32,
    first_out: Option<&mut i32>,
    last_out: Option<&mut i32>,
    cache: bool,
    info: Option<&mut FoldInfo>,
) -> bool {
    check_update(window);
    if !any_folding(window) {
        if let Some(info) = info {
            info.level = 0;
        }
        return false;
    }
    let w = window;
    let foldlevel = w.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let foldminlines = w.read(reovim_state::typed_refs::win::FOLDMINLINES);
    let mut folded = false;
    let mut first = 0;
    let mut last = 0;
    let search = {
        if cache && let Some(entry) = w.with_known_lines(|known| known.holding(line)) {
            first = entry.line;
            last = entry.fold_end;
            folded = entry.folded;
        }
        if first == 0 {
            let res = w.read_folds(|folds| {
                find_fold_in_tree_safe(folds, line, foldlevel, foldminlines, |l| {
                    retired::plines_win_nofold(window, l)
                })
            });
            folded = res.folded;
            first = res.first;
            last = res.last;
            Some(res)
        } else {
            None
        }
    };
    let (level, low_level, relative) = match search {
        Some(res) => (res.level, res.low_level, res.relative),
        None => (0, 0, line),
    };
    if !folded {
        if let Some(info) = info {
            info.level = level;
            info.line = line - relative;
            info.low_level = if low_level == 0 { level } else { low_level };
        }
        return false;
    }
    if let Some(buffer) = w.buffer() {
        last = last.min(buffer.line_count());
    }
    if let Some(out) = last_out {
        *out = last;
    }
    if let Some(out) = first_out {
        *out = first;
    }
    if let Some(info) = info {
        info.level = level + 1;
        info.line = first;
        info.low_level = if low_level == 0 { level + 1 } else { low_level };
    }
    true
}
/// The fold that `line` of `window` is in, with its number of lines when it is closed.
pub fn info(window: LiveWindow<'_>, line: i32) -> FoldInfo {
    let mut info = FoldInfo::default();
    let mut last = 0;
    if has_fold(window, line, None, Some(&mut last), false, Some(&mut info)) {
        info.lines = last - line + 1;
    }
    info
}
fn manual(position: Position, opening: bool, recursive: bool, done: Option<&mut i32>) -> i32 {
    let Some(current) = crate::value::window::host::curwin_live() else {
        return i32::MAX;
    };
    if window_method(current, 0, b'd')
        && current.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
    {
        let cursor = current.read(reovim_state::typed_refs::win::CURSOR);
        let mut next_win = crate::value::window::host::firstwin_live();
        while let Some(win) = next_win {
            if win != current
                && window_method(win, 0, b'd')
                && win.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
            {
                let line = retired::diff_lnum_win(cursor.line, win);
                if line != 0 {
                    manual_window(win, line, opening, recursive, None);
                }
            }
            next_win = win.next();
        }
    }
    manual_window(current, position.line, opening, recursive, done)
}
fn repeat(position: Position, count: i32, opening: bool) {
    for n in 0..count {
        let mut done = 0;
        manual(position, opening, false, Some(&mut done));
        if done & 1 == 0 {
            if n == 0 && done & 2 == 0 {
                retired::reovim_fold_native_nofold_error();
            }
            break;
        }
    }
}
/// First and last line of the closed fold in `window` that holds `line`, if there is one.
pub fn closed_fold(window: LiveWindow<'_>, line: i32) -> Option<(i32, i32)> {
    let (mut first, mut last) = (line, line);
    has_folding(window, line, Some(&mut first), Some(&mut last)).then_some((first, last))
}
/// Whether `line` is in a closed fold of `window`; `first` and `last` then get the fold's range.
pub fn has_folding(
    window: LiveWindow<'_>,
    line: i32,
    first: Option<&mut i32>,
    last: Option<&mut i32>,
) -> bool {
    has_fold(window, line, first, last, true, None)
}
pub fn reovim_fold_line_folded(window: *mut c_void, line: i32) -> bool {
    LiveWindow::find(window).is_some_and(|window| info(window, line).lines != 0)
}
pub(crate) fn reovim_fold_adjust_cursor(window: *mut c_void) {
    let Some(mut w) = LiveWindowMut::find(window) else {
        return;
    };
    let mut pos = w.read(reovim_state::typed_refs::win::CURSOR);
    let cur = pos.line;
    if has_folding(w.as_ref(), cur, Some(&mut pos.line), None) {
        w.write(reovim_state::typed_refs::win::CURSOR, pos);
    }
}
pub fn reovim_fold_open(position: Position, count: i32) {
    repeat(position, count, true);
}
pub fn reovim_fold_close(position: Position, count: i32) {
    repeat(position, count, false);
}
pub fn reovim_fold_open_recursive(position: Position) {
    manual(position, true, true, None);
}
pub fn reovim_fold_close_recursive(position: Position) {
    manual(position, false, true, None);
}
pub fn reovim_fold_open_cursor() {
    let Some(cw) = crate::value::window::host::curwin_live() else {
        return;
    };
    check_update(cw);
    if any_folding(cw) {
        loop {
            let mut done = 0;
            let pos = cw.read(reovim_state::typed_refs::win::CURSOR);
            manual(pos, true, false, Some(&mut done));
            if done & 1 == 0 {
                break;
            }
        }
    }
}
pub fn reovim_fold_new_level() {
    let Some(current) = crate::value::window::host::curwin_live() else {
        return;
    };
    new_level_window(current);
    let Some(current) = crate::value::window::host::curwin_live() else {
        return;
    };
    if window_method(current, 0, b'd')
        && current.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
    {
        let foldlevel = current.read(reovim_state::typed_refs::win::FOLDLEVEL);
        let mut next_win = crate::value::window::host::firstwin_live();
        while let Some(window) = next_win {
            if window != current
                && window_method(window, 0, b'd')
                && window.read(reovim_state::typed_refs::win::SCROLLBIND) != 0
            {
                window
                    .to_mut()
                    .write(reovim_state::typed_refs::win::FOLDLEVEL, foldlevel);
                new_level_window(window);
            }
            next_win = window.next();
        }
    }
}
pub(crate) fn reovim_fold_range(
    first: Position,
    last: Position,
    opening: i32,
    recursive: i32,
    visual: bool,
) {
    let fold_end = |last: &mut i32| {
        if let Some(window) = crate::value::window::host::curwin_live() {
            has_folding(window, *last, None, Some(last));
        }
    };
    let mut done = 0;
    let mut line = first.line;
    while line <= last.line {
        let mut next = line;
        let pos = Position {
            line,
            col: 0,
            extra: 0,
        };
        if opening != 0 && recursive == 0 {
            fold_end(&mut next);
        }
        manual(pos, opening != 0, recursive != 0, Some(&mut done));
        if opening == 0 && recursive == 0 {
            fold_end(&mut next);
        }
        line = next + 1;
    }
    if done == 0 {
        retired::reovim_fold_native_nofold_error();
    }
    if visual {
        retired::redraw_curbuf_later(UPD_INVERTED);
    }
}

fn create_fold_in_list_safe(
    mut list: &mut FoldList,
    mut first: i32,
    mut last: i32,
    foldlevel: i64,
) -> (bool, Option<i32>) {
    let mut use_level = false;
    let mut closed = false;
    let mut depth = 0;
    let index = loop {
        match list.find(first) {
            Ok(idx) if list[idx].top + list[idx].len > last => {
                let fold = &mut list[idx];
                first -= fold.top;
                last -= fold.top;
                if use_level || fold.state == FoldState::ByLevel {
                    use_level = true;
                    if i64::from(depth) >= foldlevel {
                        closed = true;
                    }
                } else if fold.state == FoldState::Closed {
                    closed = true;
                }
                list = &mut fold.nested;
                depth += 1;
            }
            Ok(idx) | Err(idx) => break idx,
        }
    };
    let contained = list[index..].iter().take_while(|f| f.top <= last).count();
    let mut nested = FoldList::new();
    if contained > 0 {
        first = first.min(list[index].top);
        let last_contained = &list[index + contained - 1];
        last = last.max(last_contained.top + last_contained.len - 1);
        list[index..].rotate_left(contained);
        let kept = list.len() - contained;
        list.move_tail(kept, &mut nested, -first);
    }
    list.insert(
        index,
        Fold {
            top: first,
            len: last - first + 1,
            nested,
            state: FoldState::Closed,
            small: Cell::new(None),
        },
    );
    let needs_close = use_level && !closed && i64::from(depth) < foldlevel;
    (use_level, needs_close.then_some(depth))
}

/// Closes the fold that holds `line` below `depth` others.
fn close_fold_at(mut list: &mut FoldList, mut line: i32, depth: i32) {
    for _ in 0..depth {
        let Ok(index) = list.find(line) else { return };
        let fold = &mut list[index];
        line -= fold.top;
        list = &mut fold.nested;
    }
    if let Ok(index) = list.find(line) {
        let fold = &mut list[index];
        fold.state = FoldState::Closed;
        fold.small.set(None);
    }
}

fn create_fold(window: LiveWindow<'_>, mut start: Position, mut end: Position) {
    if start.line > end.line {
        mem::swap(&mut start, &mut end);
    }
    if window_method(window, 2, b'r') {
        create_markers(window, start, end);
        return;
    }
    check_update(window);
    let foldlevel = window.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let (use_level, open_depth) =
        window.with_folds(|folds| create_fold_in_list_safe(folds, start.line, end.line, foldlevel));
    if let Some(depth) = open_depth {
        // That opens the folds above 'foldlevel' on the way down, the new one too.
        repeat(start, 1, false);
        window.with_folds(|folds| close_fold_at(folds, start.line, depth));
    }
    if !use_level {
        window
            .to_mut()
            .write(reovim_state::typed_refs::win::FOLD_MANUAL, true);
    }
    retired::changed_window_setting(window);
}

#[derive(Clone, Copy)]
struct DeleteCtx {
    line: i32,
    foldlevel: i64,
    foldminlines: i64,
}

/// What the search for the folds to delete keeps from line to line, as nvim does.
struct DeleteWalkState {
    maybe_small: bool,
    depth: i32,
}

struct FoundFold {
    first: i32,
    end: i32,
    /// The fold and those around it, from the outermost one: the index of each in its list.
    path: Vec<usize>,
}

/// Finds the innermost fold at the line that is not in a closed one.
fn find_fold_to_delete(
    mut folds: &FoldList,
    ctx: DeleteCtx,
    walk: &mut DeleteWalkState,
    mut plines: impl FnMut(i32) -> i32,
) -> Option<FoundFold> {
    let mut use_level = false;
    let mut path = Vec::new();
    let (mut first, mut end) = (0, 0);
    while let Ok(index) = folds.find(ctx.line - first) {
        let fold = &folds[index];
        let closed = check_closed_safe(
            fold,
            &mut use_level,
            &mut walk.maybe_small,
            ClosedCheckCtx {
                level: walk.depth,
                offset: first,
                foldlevel: ctx.foldlevel,
                foldminlines: ctx.foldminlines,
            },
            &mut plines,
        );
        path.push(index);
        first += fold.top;
        end = first + fold.len;
        if closed {
            break;
        }
        folds = &fold.nested;
        walk.depth += 1;
    }
    (!path.is_empty()).then_some(FoundFold { first, end, path })
}

/// Deletes the fold at `path`.
fn delete_fold_at(mut folds: &mut FoldList, path: &[usize], recursive: bool) {
    if let Some((&index, around)) = path.split_last() {
        for &index in around {
            folds = &mut folds[index].nested;
        }
        delete_entry_safe(folds, index, recursive);
    }
}

/// A copy of the fold at `path`.
fn copy_of_fold(folds: &FoldList, path: &[usize]) -> Option<Fold> {
    let (&index, around) = path.split_last()?;
    let list = around.iter().fold(folds, |list, &at| &list[at].nested);
    list.get(index).cloned()
}

fn delete_fold(window: LiveWindow<'_>, start: i32, end: i32, recursive: bool, visual: bool) {
    check_update(window);
    let foldlevel = window.read(reovim_state::typed_refs::win::FOLDLEVEL);
    let foldminlines = window.read(reovim_state::typed_refs::win::FOLDMINLINES);
    let is_manual = window_method(window, 3, b'u');
    let mut walk = DeleteWalkState {
        maybe_small: false,
        depth: 0,
    };
    let mut line = start;
    let mut did_one = false;
    let mut first_line = i32::MAX;
    let mut last_line = 0;
    while line <= end {
        let ctx = DeleteCtx {
            line,
            foldlevel,
            foldminlines,
        };
        let found = window.read_folds(|folds| {
            find_fold_to_delete(folds, ctx, &mut walk, |l| {
                retired::plines_win_nofold(window, l)
            })
        });
        let Some(found) = found else {
            line += 1;
            continue;
        };
        if is_manual {
            window.with_folds(|folds| delete_fold_at(folds, &found.path, recursive));
        } else if let Some(fold) = window.read_folds(|folds| copy_of_fold(folds, &found.path)) {
            delete_markers(window, &fold, recursive, found.first - fold.top);
        }
        line = found.end;
        if !is_manual {
            first_line = first_line.min(found.first);
            last_line = last_line.max(found.end);
        }
        did_one = true;
        retired::changed_window_setting(window);
    }
    if !did_one {
        retired::reovim_fold_native_nofold_error();
        if visual && let Some(buffer) = window.buffer() {
            retired::redraw_buf_later(buffer, UPD_INVERTED);
        }
    } else {
        retired::check_cursor_col(window);
    }
    if last_line > 0
        && let Some(buffer) = window.buffer()
    {
        let count = i64::from(last_line - first_line);
        retired::changed_lines(buffer.as_ptr(), first_line, 0, last_line, 0, false);
        self::retired::buf_updates_send_changes(buffer.to_mut(), first_line, count, count);
    }
}
fn truncate_safe(fold: &mut Fold, end: i32, insert_mode: bool) -> bool {
    let end = end + 1;
    let changed = remove_safe(&mut fold.nested, end - fold.top, i32::MAX, insert_mode);
    fold.len = end - fold.top;
    changed
}

fn move_range_safe(
    array: &mut FoldList,
    line1: i32,
    line2: i32,
    destination: i32,
    insert_mode: bool,
) -> bool {
    let range = line2 - line1 + 1;
    let movement = destination - line2;
    let mut changed = false;
    let mut idx = match array.find(line1 - 1) {
        Ok(i) => {
            let fold = &mut array[i];
            let end = fold.top + fold.len - 1;
            if end > destination {
                return move_range_safe(
                    &mut fold.nested,
                    line1 - fold.top,
                    line2 - fold.top,
                    destination - fold.top,
                    insert_mode,
                );
            } else if end > line2 {
                adjust_safe(
                    &mut fold.nested,
                    line1 - fold.top,
                    line2 - fold.top,
                    i32::MAX,
                    -range,
                    insert_mode,
                );
                fold.len -= range;
            } else {
                changed |= truncate_safe(fold, line1 - 1, insert_mode);
            }
            i + 1
        }
        Err(i) => i,
    };
    let len = array.len();
    if len == 0 || idx >= len || array[idx].top > destination {
        return changed;
    }
    if array[idx].top > line2 {
        let slice = &mut *array;
        while idx < len && slice[idx].top + slice[idx].len - 1 <= destination {
            slice[idx].top -= range;
            idx += 1;
        }
        if idx < len && slice[idx].top <= destination {
            changed |= truncate_safe(&mut slice[idx], destination, insert_mode);
            slice[idx].top -= range;
        }
        return changed;
    }
    if array[idx].top + array[idx].len - 1 > destination {
        let fold = &mut array[idx];
        adjust_safe(
            &mut fold.nested,
            line2 + 1 - fold.top,
            destination - fold.top,
            i32::MAX,
            -movement,
            insert_mode,
        );
        fold.len -= movement;
        fold.top += movement;
        return changed;
    }
    let first = idx;
    let mut middle = 0usize;
    let slice = &mut *array;
    while idx < len && slice[idx].top <= destination {
        if slice[idx].top <= line2 {
            if slice[idx].top + slice[idx].len - 1 > line2 {
                changed |= truncate_safe(&mut slice[idx], line2, insert_mode);
            }
            slice[idx].top += movement;
            idx += 1;
            continue;
        }
        if middle == 0 {
            middle = idx;
        }
        if slice[idx].top + slice[idx].len - 1 > destination {
            changed |= truncate_safe(&mut slice[idx], destination, insert_mode);
        }
        slice[idx].top -= range;
        idx += 1;
    }
    let end = idx;
    if middle != 0 {
        slice[first..end].rotate_left(middle - first);
    }
    changed
}
#[derive(Clone, Copy)]
struct MoveToCtx {
    cursor: i32,
    updown: bool,
    direction: i32,
    foldlevel: i64,
    foldminlines: i64,
}

fn move_to_step_safe(
    mut folds: &FoldList,
    ctx: MoveToCtx,
    mut plines: impl FnMut(i32) -> i32,
) -> i32 {
    let mut offset = 0;
    let mut use_level = false;
    let mut maybe_small = false;
    let mut found_line = ctx.cursor;
    let mut depth = 0;
    let mut last = false;
    loop {
        let mut before_first = false;
        let arr_len = folds.len();
        let idx = match folds.find(ctx.cursor - offset) {
            Ok(i) => i,
            Err(i) => {
                if !ctx.updown || arr_len == 0 {
                    break;
                }
                last = true;
                if ctx.direction == retired::FORWARD {
                    if i >= arr_len {
                        break;
                    }
                    if i == 0 {
                        before_first = true;
                        0
                    } else {
                        i - 1
                    }
                } else if i == 0 {
                    break;
                } else {
                    i
                }
            }
        };
        if !last {
            let fold = &folds[idx];
            if check_closed_safe(
                fold,
                &mut use_level,
                &mut maybe_small,
                ClosedCheckCtx {
                    level: depth,
                    offset,
                    foldlevel: ctx.foldlevel,
                    foldminlines: ctx.foldminlines,
                },
                &mut plines,
            ) {
                last = true;
            }
            if last && !ctx.updown {
                break;
            }
        }
        if ctx.updown {
            if ctx.direction == retired::FORWARD {
                let next_idx = if before_first { idx } else { idx + 1 };
                if let Some(next) = folds.get(next_idx) {
                    let line = next.top + offset;
                    if line > ctx.cursor {
                        found_line = line;
                    }
                }
            } else if idx > 0 {
                let previous = &folds[idx - 1];
                let line = previous.top + offset + previous.len - 1;
                if line < ctx.cursor {
                    found_line = line;
                }
            }
        } else if ctx.direction == retired::FORWARD {
            let fold = &folds[idx];
            let line = fold.top + offset + fold.len - 1;
            if line > ctx.cursor {
                found_line = line;
            }
        } else {
            let fold = &folds[idx];
            let line = fold.top + offset;
            if line < ctx.cursor {
                found_line = line;
            }
        }
        if last {
            break;
        }
        let fold = &folds[idx];
        offset += fold.top;
        folds = &fold.nested;
        depth += 1;
    }
    found_line
}

fn move_to(updown: bool, direction: i32, count: i32) -> i32 {
    let Some(mut cw) = crate::value::window::host::curwin_live_mut() else {
        return 0;
    };
    check_update(cw.as_ref());
    let mut result = 0;
    for _ in 0..count {
        let foldlevel = cw.read(reovim_state::typed_refs::win::FOLDLEVEL);
        let foldminlines = cw.read(reovim_state::typed_refs::win::FOLDMINLINES);
        let mut cursor = cw.read(reovim_state::typed_refs::win::CURSOR);
        let window = cw.as_ref();
        if !window.has_folds() {
            break;
        }
        let ctx = MoveToCtx {
            cursor: cursor.line,
            updown,
            direction,
            foldlevel,
            foldminlines,
        };
        let found_line = window.read_folds(|folds| {
            move_to_step_safe(folds, ctx, |l| retired::plines_win_nofold(window, l))
        });
        if found_line != cursor.line {
            if result == 0 {
                retired::setpcmark();
            }
            cursor.line = found_line;
            cursor.col = 0;
            cw.write(reovim_state::typed_refs::win::CURSOR, cursor);
            result = 1;
        } else {
            break;
        }
    }
    result
}
/// Computes the folds of `window` again after a change of the lines `top` to `bottom`.
pub fn update_window(window: LiveWindow<'_>, top: i32, bottom: i32) {
    let (is_indent, needs_engine) = {
        let foldmethod = window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMETHOD);
        let is_method = |index, letter| method_matches(&foldmethod, index, letter);
        let is_indent = is_method(0, b'i');
        let needs_engine = is_indent
            || is_method(1, b'x')
            || is_method(2, b'r')
            || is_method(0, b'd')
            || is_method(0, b's');
        (is_indent, needs_engine)
    };
    if reovim_base::editor_globals::disable_fold_update() != 0
        || (host::in_insert_mode() && !is_indent)
        || reovim_base::editor_globals::need_diff_redraw()
    {
        return;
    }
    if window.has_folds() {
        window.with_folds(|folds| {
            let (Ok(start) | Err(start)) = folds.find(top.min(bottom));
            let last = top.max(bottom);
            for fold in folds[start..]
                .iter_mut()
                .take_while(|fold| fold.top <= last)
            {
                fold.small.set(None);
            }
        });
    }
    if needs_engine {
        let previous = reovim_base::editor_globals::got_int();
        reovim_base::editor_globals::set_got_int(false);
        engine::update(window, top, bottom);
        reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | previous);
    }
}
pub fn reovim_fold_create(window: *mut c_void, start: Position, end: Position) {
    if let Some(window) = LiveWindow::find(window) {
        create_fold(window, start, end);
    }
}
pub fn reovim_fold_delete(window: *mut c_void, start: i32, end: i32, recursive: i32, visual: bool) {
    if let Some(window) = LiveWindow::find(window) {
        delete_fold(window, start, end, recursive != 0, visual);
    }
}
/// Moves the folds of `window` in the lines `first` to `last` behind the line `destination`.
pub fn move_range(window: LiveWindow<'_>, first: i32, last: i32, destination: i32) {
    let insert_mode = host::in_insert_mode();
    if window.has_folds()
        && window.with_folds(|folds| move_range_safe(folds, first, last, destination, insert_mode))
    {
        retired::set_fold_changed(true);
    }
}
pub fn reovim_fold_move_to(updown: bool, direction: i32, count: i32) -> i32 {
    move_to(updown, direction, count)
}
pub fn reovim_fold_update(window: *mut c_void, top: i32, bottom: i32) {
    if let Some(window) = LiveWindow::find(window) {
        update_window(window, top, bottom);
    }
}
/// All folds of `window` are computed again before they are used.
pub fn update_all(window: &mut LiveWindowMut<'_>) {
    window.write(reovim_state::typed_refs::win::FOLDINVALID, true);
    crate::value::window::host::redraw_live(Some(window.as_ref()));
}
pub fn reovim_fold_update_after_insert() {
    let Some(mut window) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let shown = window.as_ref();
    if window_method(shown, 3, b'u')
        || window_method(shown, 0, b's')
        || window_method(shown, 1, b'x')
    {
        return;
    }
    update_all(&mut window);
    reovim_fold_open_cursor();
}
pub(crate) fn reovim_fold_manual_allowed(create: bool) -> i32 {
    if current_method(3, b'u') || current_method(2, b'r') {
        1
    } else {
        self::retired::reovim_fold_native_manual_error(create);
        0
    }
}

/// What the level of a line is computed from, and what is known about the lines around it.
pub struct FoldLine {
    pub window: WindowId,
    pub line: i32,
    pub offset: i32,
    pub saved_line: i32,
    pub level: i32,
    pub next_level: i32,
    pub start: i32,
    pub end: i32,
    pub previous_end: i32,
}
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_foldmarker_option(fmr: &[u8]) -> Option<(usize, usize, usize)> {
    let comma = fmr.iter().position(|&b| b == b',')?;
    let end_offset = comma + 1;
    Some((comma, end_offset, fmr.len() - end_offset))
}

fn find_fold_marker_span(line: &[u8], marker: &[u8], comment: &[u8]) -> Option<(usize, usize)> {
    if marker.is_empty() {
        return None;
    }
    let mut column = find_subslice(line, marker)?;
    let mut length = marker.len();
    if line.get(column + length).is_some_and(u8::is_ascii_digit) {
        length += 1;
    }
    if !comment.is_empty()
        && let Some(prefix_len) = find_subslice(comment, b"%s")
    {
        let prefix = &comment[..prefix_len];
        let suffix = &comment[prefix_len + 2..];
        if column >= prefix_len
            && &line[column - prefix_len..column] == prefix
            && line[column + length..].starts_with(suffix)
        {
            column -= prefix_len;
            length += comment.len() - 2;
        }
    }
    Some((column, length))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FoldMarkerScan {
    level: i32,
    next_level: i32,
    start: i32,
}

/// The levels of `line`, whose text ends at a NUL.
fn scan_fold_marker_level(
    line: &[u8],
    start_marker: &[u8],
    end_marker: &[u8],
    initial: i32,
    mut non_ascii_len: impl FnMut(usize) -> usize,
) -> FoldMarkerScan {
    let mut level = initial;
    let mut next_level = initial;
    let mut start = 0;
    let mut i = 0;
    // A marker can only be where its first byte is. An ASCII byte always begins a character, so the
    // text in front of the next one is passed without a look at its characters.
    let first_bytes = match (start_marker.first(), end_marker.first()) {
        (Some(&byte), None) | (None, Some(&byte)) => Some((byte, byte)),
        (Some(&start), Some(&end)) => Some((start, end)),
        (None, None) => None,
    }
    .filter(|(start, end)| start.is_ascii() && end.is_ascii());
    while i < line.len() {
        if let Some((start, end)) = first_bytes {
            let Some(skipped) = memchr::memchr3(start, end, 0, &line[i..]) else {
                break;
            };
            i += skipped;
        }
        if line[i] == 0 {
            break;
        }
        let rest = &line[i..];
        if !start_marker.is_empty() && rest.starts_with(start_marker) {
            i += start_marker.len();
            if line.get(i).is_some_and(u8::is_ascii_digit) {
                let number = reovim_base::text::atoi(&line[i..]);
                if number > 0 {
                    level = number;
                    next_level = number;
                    start = (number - initial).max(1);
                }
            } else {
                level += 1;
                next_level += 1;
                start += 1;
            }
        } else if !end_marker.is_empty() && rest.starts_with(end_marker) {
            i += end_marker.len();
            if line.get(i).is_some_and(u8::is_ascii_digit) {
                let number = reovim_base::text::atoi(&line[i..]);
                if number > 0 {
                    level = number;
                    next_level = (number - 1).min(initial);
                }
            } else {
                next_level -= 1;
            }
        } else {
            // Match canonical utfc_ptr2len's ASCII short path; keep cluster semantics otherwise.
            let step = if line[i] < 0x80 && line.get(i + 1).copied().unwrap_or(0) < 0x80 {
                1
            } else {
                non_ascii_len(i).max(1)
            };
            i = (i + step).min(line.len());
        }
    }
    FoldMarkerScan {
        level,
        next_level: next_level.max(0),
        start,
    }
}

/// Pure Safe Rust builder for appending a fold marker (wrapped in `commentstring` when
/// not already inside a comment) to a line slice. Returns `(new_line, added_bytes)`.
fn build_line_with_marker(
    line: &[u8],
    marker: &[u8],
    comment: &[u8],
    is_comment: bool,
) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(line.len() + marker.len() + comment.len());
    out.extend_from_slice(line);
    let added = if let Some(prefix) = find_subslice(comment, b"%s")
        && !is_comment
    {
        out.extend_from_slice(&comment[..prefix]);
        out.extend_from_slice(marker);
        out.extend_from_slice(&comment[prefix + 2..]);
        marker.len() + comment.len() - 2
    } else {
        out.extend_from_slice(marker);
        marker.len()
    };
    (out, added)
}

/// Pure Safe Rust builder for removing `[column..column + length]` from a line slice.
fn build_line_without_marker(line: &[u8], column: usize, length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(line.len().saturating_sub(length));
    out.extend_from_slice(&line[..column]);
    out.extend_from_slice(&line[column + length..]);
    out
}

/// The two parts of 'foldmarker', kept while this is there.
struct FoldMarkers {
    text: OptionBytes,
    start: core::ops::Range<usize>,
    end: core::ops::Range<usize>,
}

impl FoldMarkers {
    pub(super) fn of(window: reovim_state::typed_refs::LiveWindow<'_>) -> Self {
        let text = window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDMARKER);
        let (start, end) = match parse_foldmarker_option(&text) {
            Some((start_len, end_offset, end_len)) => {
                (0..start_len, end_offset..end_offset + end_len)
            }
            None => (0..text.len(), 0..0),
        };
        Self { text, start, end }
    }

    fn start(&self) -> &[u8] {
        &self.text[self.start.clone()]
    }

    fn end(&self) -> &[u8] {
        &self.text[self.end.clone()]
    }
}

fn add_marker(
    buffer: reovim_state::typed_refs::LiveBuffer<'_>,
    position: Position,
    marker_bytes: &[u8],
) {
    let comment_bytes = buffer.read_cstr_bytes(reovim_state::typed_refs::buf::COMMENTSTRING);
    let line = retired::line_copy(buffer, position.line);
    if retired::u_save(position.line - 1, position.line + 1) != 1 {
        return;
    }
    let is_comment = retired::starts_open_comment(&line);
    let line = line.to_bytes();
    let (built, added) = build_line_with_marker(line, marker_bytes, &comment_bytes, is_comment);
    let mut buffer = buffer.to_mut();
    crate::storage::memline::replace_line(&mut buffer, position.line, &built);
    if added != 0 {
        retired::extmark_splice_cols(
            &mut buffer,
            position.line - 1,
            line.len() as i32,
            0,
            added as i32,
            retired::EXTMARK_UNDO,
        );
    }
}
/// The number of a line that the buffer has. A fold can name one that it does not have: line changes move folds
/// before the first line and past the last one until 'foldmethod' computes them again.
struct BufferLine(i32);

impl BufferLine {
    fn of(buffer: reovim_state::typed_refs::LiveBuffer<'_>, line: i32) -> Option<Self> {
        (1..=buffer.line_count())
            .contains(&line)
            .then_some(Self(line))
    }
}

/// nvim goes on with a line number under 1 and writes in front of the text of a block.
fn delete_marker(buffer: reovim_state::typed_refs::LiveBuffer<'_>, line: i32, marker_bytes: &[u8]) {
    let Some(BufferLine(line_number)) = BufferLine::of(buffer, line) else {
        return;
    };
    let comment_bytes = buffer.read_cstr_bytes(reovim_state::typed_refs::buf::COMMENTSTRING);
    let line = retired::line_copy(buffer, line_number);
    let line = line.to_bytes();
    if let Some((column, length)) = find_fold_marker_span(line, marker_bytes, &comment_bytes)
        && retired::u_save(line_number - 1, line_number + 1) == 1
    {
        let built = build_line_without_marker(line, column, length);
        let mut buffer = buffer.to_mut();
        crate::storage::memline::replace_line(&mut buffer, line_number, &built);
        retired::extmark_splice_cols(
            &mut buffer,
            line_number - 1,
            column as i32,
            length as i32,
            0,
            retired::EXTMARK_UNDO,
        );
    }
}
fn create_markers(w: LiveWindow<'_>, start: Position, end: Position) {
    let Some(buffer) = w.buffer() else {
        return;
    };
    if buffer.modifiable() == 0 {
        retired::reovim_fold_native_marker_error();
        return;
    }
    let markers = FoldMarkers::of(w);
    let (start_marker, end_marker) = (markers.start(), markers.end());
    add_marker(buffer, start, start_marker);
    add_marker(buffer, end, end_marker);
    let count = i64::from(1 + end.line - start.line);
    retired::changed_lines(buffer.as_ptr(), start.line, 0, end.line, 0, false);
    self::retired::buf_updates_send_changes(buffer.to_mut(), start.line, count, count);
}
fn delete_markers(w: LiveWindow<'_>, fold: &Fold, recursive: bool, offset: i32) {
    if recursive {
        let child_offset = offset + fold.top;
        for child in fold.nested.iter() {
            delete_markers(w, child, true, child_offset);
        }
    }
    let Some(buffer) = w.buffer() else {
        return;
    };
    let markers = FoldMarkers::of(w);
    let (start_marker, end_marker) = (markers.start(), markers.end());
    delete_marker(buffer, fold.top + offset, start_marker);
    delete_marker(buffer, fold.top + offset + fold.len - 1, end_marker);
}
/// 'foldmarker' for the lines of `buffer`.
pub(super) struct MarkerRule<'a> {
    buffer: LiveBuffer<'a>,
    markers: FoldMarkers,
}

impl<'a> MarkerRule<'a> {
    fn of(window: LiveWindow<'_>, buffer: LiveBuffer<'a>) -> Self {
        Self {
            buffer,
            markers: FoldMarkers::of(window),
        }
    }
}

pub(super) fn marker_level(rule: &MarkerRule<'_>, info: &mut FoldLine) {
    let scan =
        crate::storage::memline::with_buf_line(rule.buffer, info.line + info.offset, |line| {
            scan_fold_marker_level(
                line,
                rule.markers.start(),
                rule.markers.end(),
                info.level,
                |offset| reovim_base::mbyte::cluster_len(&line[offset..]),
            )
        });
    info.level = scan.level;
    info.next_level = scan.next_level;
    info.start = scan.start;
}

#[cfg(test)]
mod tests {
    use super::{
        FoldMarkerScan, find_fold_marker_span, parse_foldmarker_option, scan_fold_marker_level,
    };

    #[test]
    fn foldmarker_option_splits_start_and_end_markers() {
        assert_eq!(parse_foldmarker_option(b"{{{,}}}"), Some((3, 4, 3)));
        assert_eq!(parse_foldmarker_option(b"/*{,}*/"), Some((3, 4, 3)));
        assert_eq!(parse_foldmarker_option(b"a,bcde"), Some((1, 2, 4)));
        assert_eq!(parse_foldmarker_option(b"missing_comma"), None);
        assert_eq!(parse_foldmarker_option(b""), None);
    }

    #[test]
    fn fold_marker_span_handles_plain_digits_and_commentstring() {
        assert_eq!(
            find_fold_marker_span(b"code {{{1 end", b"{{{", b""),
            Some((5, 4))
        );
        assert_eq!(
            find_fold_marker_span(b"code /*{{{2*/ tail", b"{{{", b"/*%s*/"),
            Some((5, 8))
        );
        assert_eq!(
            find_fold_marker_span(b"code {{{ tail", b"{{{", b"/*%s*/"),
            Some((5, 3))
        );
        assert_eq!(find_fold_marker_span(b"no markers", b"{{{", b"//%s"), None);
        assert_eq!(find_fold_marker_span(b"{{{", b"", b""), None);
    }

    #[test]
    fn fold_marker_level_tracks_relative_and_explicit_levels() {
        let open = scan_fold_marker_level(b"fn a() { // {{{", b"{{{", b"}}}", 0, |_| 1);
        assert_eq!(
            open,
            FoldMarkerScan {
                level: 1,
                next_level: 1,
                start: 1
            }
        );

        let explicit_open = scan_fold_marker_level(b"// {{{3", b"{{{", b"}}}", 1, |_| 1);
        assert_eq!(
            explicit_open,
            FoldMarkerScan {
                level: 3,
                next_level: 3,
                start: 2
            }
        );

        let explicit_close = scan_fold_marker_level(b"// }}}2", b"{{{", b"}}}", 2, |_| 1);
        assert_eq!(
            explicit_close,
            FoldMarkerScan {
                level: 2,
                next_level: 1,
                start: 0
            }
        );

        let underflow_clamped = scan_fold_marker_level(b"}}}}}}", b"{{{", b"}}}", 0, |_| 1);
        assert_eq!(
            underflow_clamped,
            FoldMarkerScan {
                level: 0,
                next_level: 0,
                start: 0
            }
        );
    }

    #[test]
    fn a_marker_goes_into_a_comment_unless_the_line_ends_in_one() {
        use super::build_line_with_marker;
        assert_eq!(
            build_line_with_marker(b"int x;", b"{{{", b"/* %s */", false),
            (b"int x;/* {{{ */".to_vec(), 9)
        );
        assert_eq!(
            build_line_with_marker(b"// hi", b"{{{", b"/* %s */", true),
            (b"// hi{{{".to_vec(), 3)
        );
    }

    fn fold(top: i32, len: i32, state: super::FoldState) -> super::Fold {
        super::Fold {
            top,
            len,
            state,
            small: std::cell::Cell::new(Some(false)),
            ..super::Fold::default()
        }
    }

    #[test]
    fn fold_queries_and_states() {
        use super::{
            ClosedCheckCtx, FoldList, FoldState, check_closed_safe, close_recursive_safe,
            deepest_safe, level_safe, open_nested_safe, small_maybe_safe,
        };
        let mut outer = fold(1, 10, FoldState::ByLevel);
        outer.small.set(None);
        outer.nested.insert(0, fold(2, 3, FoldState::Closed));
        let mut folds: FoldList = [outer, fold(11, 5, FoldState::Open)].into_iter().collect();

        assert_eq!(level_safe(&folds, 1), 1);
        assert_eq!(level_safe(&folds, 3), 2);
        assert_eq!(level_safe(&folds, 12), 1);
        assert_eq!(level_safe(&folds, 20), 0);
        assert_eq!(deepest_safe(&folds), 2);

        open_nested_safe(&mut folds[0]);
        assert_eq!(folds[0].nested[0].state, FoldState::Open);
        small_maybe_safe(&folds);
        assert_eq!(folds[1].small.get(), None);

        // An open fold that the cursor is not in closes.
        assert!(close_recursive_safe(&mut folds, 2, 0));
        assert_eq!(folds[1].state, FoldState::ByLevel);

        let (mut use_level, mut maybe_small) = (false, false);
        let ctx = ClosedCheckCtx {
            level: 0,
            offset: 0,
            foldlevel: 0,
            foldminlines: 1,
        };
        let closed = check_closed_safe(&folds[0], &mut use_level, &mut maybe_small, ctx, |_| 1);
        assert!(closed);
        assert!(use_level);
        assert_eq!(folds[0].small.get(), Some(false));
    }

    #[test]
    fn split_and_merge_keep_the_nested_folds_at_their_lines() {
        use super::{FoldList, FoldState, merge_next, split_safe};
        let mut outer = fold(10, 20, FoldState::Closed);
        outer.nested = [fold(1, 3, FoldState::Open), fold(12, 4, FoldState::Open)]
            .into_iter()
            .collect();
        let mut folds: FoldList = [outer].into_iter().collect();
        split_safe(&mut folds, 0, 15, 19);
        let lines = |folds: &FoldList| folds.iter().map(|f| (f.top, f.len)).collect::<Vec<_>>();
        assert_eq!(lines(&folds), [(10, 5), (20, 10)]);
        assert_eq!(lines(&folds[0].nested), [(1, 3)]);
        assert_eq!(lines(&folds[1].nested), [(2, 4)]);
        assert_eq!(folds[1].state, FoldState::Closed);

        merge_next(&mut folds, 0);
        assert_eq!(lines(&folds), [(10, 15)]);
        assert_eq!(lines(&folds[0].nested), [(1, 3), (7, 4)]);
    }

    #[test]
    fn foldmethod_matching_and_marker_building_are_safe() {
        assert!(super::method_matches(b"manual", 3, b'u'));
        assert!(super::method_matches(b"indent", 0, b'i'));
        assert!(super::method_matches(b"expr", 1, b'x'));
        assert!(super::method_matches(b"marker", 2, b'r'));
        assert!(super::method_matches(b"syntax", 0, b's'));
        assert!(super::method_matches(b"diff", 0, b'd'));
        assert!(!super::method_matches(b"", 0, b'd'));
        assert!(!super::method_matches(b"ab", 3, b'u'));

        let (built, added) = super::build_line_with_marker(b"hello", b"{{{", b"/* %s */", false);
        assert_eq!(built, b"hello/* {{{ */");
        assert_eq!(added, 9);
        let (built_in_comment, added_in_comment) =
            super::build_line_with_marker(b"// hello", b"{{{", b"// %s", true);
        assert_eq!(built_in_comment, b"// hello{{{");
        assert_eq!(added_in_comment, 3);

        assert_eq!(
            super::build_line_without_marker(b"code /*{{{2*/ tail", 5, 8),
            b"code  tail"
        );
        assert_eq!(super::build_line_without_marker(b"{{{end", 0, 3), b"end");
        assert_eq!(
            super::build_line_without_marker(b"start{{{", 5, 3),
            b"start"
        );
    }
}

pub mod engine;

pub mod finish;

pub mod text;

pub mod retired;
