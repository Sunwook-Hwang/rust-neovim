//! Visual endpoints, Vimscript fold numbers and session output use Rust tree owners.
use super::*;
use crate::upcalls_l4_eval::reovim_upcall_l4e_put_line as reovim_put_line;
use crate::value::Value;
use std::fmt::Write as _;
fn visual() {
    let Some(mut cw) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    if !reovim_base::editor_globals::visual_active() || !any_folding(cw.as_ref()) {
        return;
    }
    let w = cw.as_ref();
    let mut visual = reovim_base::editor_globals::VISUAL.get();
    let mut cursor = cw.read(reovim_state::typed_refs::win::CURSOR);
    let end_folded = {
        let visual_first =
            (visual.line, visual.col, visual.extra) <= (cursor.line, cursor.col, cursor.extra);
        let (start, end) = if visual_first {
            (&mut visual, &mut cursor)
        } else {
            (&mut cursor, &mut visual)
        };
        if has_folding(w, start.line, Some(&mut start.line), None) {
            start.col = 0;
        }
        let end_folded = has_folding(w, end.line, None, Some(&mut end.line));
        if end_folded {
            end.col = retired::ml_get_len(end.line);
            if end.col > 0 && reovim_base::option_values::SELECTION.first_byte() == b'o' {
                end.col -= 1;
            }
        }
        end_folded
    };
    reovim_base::editor_globals::VISUAL.set(visual);
    cw.write(reovim_state::typed_refs::win::CURSOR, cursor);
    if !end_folded {
        return;
    }
    retired::mb_adjust_cursor();
}
fn script_line(args: &[Value]) -> i32 {
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(&args[0])
}
/// `foldclosed({lnum})`
pub fn f_foldclosed(args: &[Value], result: &mut Value) {
    let first = closed_fold(script_line(args)).map_or(-1, |(first, _)| first);
    result.set_number(first.into());
}
/// `foldclosedend({lnum})`
pub fn f_foldclosedend(args: &[Value], result: &mut Value) {
    let last = closed_fold(script_line(args)).map_or(-1, |(_, last)| last);
    result.set_number(last.into());
}
/// `foldclosed(line)` and `foldclosedend(line)` in the current window.
pub fn closed_fold(line: i32) -> Option<(i32, i32)> {
    let w = crate::value::window::host::curwin_live()?;
    let buf = w.buffer()?;
    if line < 1 || line > buf.line_count() {
        return None;
    }
    let (mut first, mut last) = (0, 0);
    has_fold(w, line, Some(&mut first), Some(&mut last), false, None).then_some((first, last))
}
/// `foldlevel({lnum})`
pub fn f_foldlevel(args: &[Value], result: &mut Value) {
    let line = script_line(args);
    if let Some(buf) = crate::value::window::host::curwin_live().and_then(|w| w.buffer())
        && line >= 1
        && line <= buf.line_count()
    {
        result.set_number(i64::from(fold_level(line)));
    }
}
/// Pure Safe Rust session serializer for manual fold creation commands (`sil! <top>,<bot>fold`).
fn collect_fold_tree_lines(folds: &FoldList, offset: i32, out: &mut Vec<String>) {
    for f in folds.iter() {
        collect_fold_tree_lines(&f.nested, offset + f.top, out);
        let top = i64::from(f.top) + i64::from(offset);
        let bottom = i64::from(f.top + offset + f.len - 1);
        let mut line = String::with_capacity(32);
        let _ = write!(line, "sil! {top},{bottom}fold");
        out.push(line);
    }
}

/// Pure Safe Rust helper appending `<line>` + `sil! normal! z{c|o}` session lines for one fold.
fn push_open_close_lines(top: i32, offset: i32, state: FoldState, out: &mut Vec<String>) {
    let mut line_cmd = String::with_capacity(16);
    let _ = write!(line_cmd, "{}", top + offset);
    out.push(line_cmd);
    out.push(if state == FoldState::Closed {
        "sil! normal! zc".to_owned()
    } else {
        "sil! normal! zo".to_owned()
    });
}

/// Pure Safe Rust session serializer for fold open/close state commands.
fn collect_open_tree_lines(
    folds: &FoldList,
    offset: i32,
    foldlevel_limit: i64,
    level_at: &mut impl FnMut(i32) -> i32,
    out: &mut Vec<String>,
) {
    for f in folds.iter() {
        if f.state == FoldState::ByLevel {
            continue;
        }
        if !f.nested.is_empty() {
            let mut line_cmd = String::with_capacity(16);
            let _ = write!(line_cmd, "{}", i64::from(f.top) + i64::from(offset));
            out.push(line_cmd);
            out.push("sil! normal! zo".to_owned());
            collect_open_tree_lines(&f.nested, offset + f.top, foldlevel_limit, level_at, out);
            if f.state == FoldState::Closed {
                push_open_close_lines(f.top, offset, f.state, out);
            }
        } else {
            let depth = level_at(offset + f.top);
            if (f.state == FoldState::Closed && foldlevel_limit >= i64::from(depth))
                || (f.state != FoldState::Closed && foldlevel_limit < i64::from(depth))
            {
                push_open_close_lines(f.top, offset, f.state, out);
            }
        }
    }
}

/// The commands of a session file that make the folds of `win` again, and what they open and close.
pub fn session_lines(win: LiveWindow<'_>) -> Vec<String> {
    let mut lines = Vec::new();
    if window_method(win, 3, b'u') {
        lines.push("silent! normal! zE".to_owned());
        win.read_folds(|folds| collect_fold_tree_lines(folds, 0, &mut lines));
        lines.push("let &fdl = &fdl".to_owned());
    }
    if win.read(reovim_state::typed_refs::win::FOLD_MANUAL) {
        let limit = win.read(reovim_state::typed_refs::win::FOLDLEVEL);
        win.read_folds(|folds| {
            let mut level_at = |lnum: i32| level_safe(folds, lnum);
            collect_open_tree_lines(folds, 0, limit, &mut level_at, &mut lines);
        });
    }
    lines
}
/// The C entry `put_folds()`: writes [`session_lines`] of `w` to the stream `file`.
pub(super) fn put_folds(file: *mut c_void, w: *mut c_void) -> i32 {
    let Some(win) = LiveWindow::find(w) else {
        return 1;
    };
    let written = session_lines(win).into_iter().all(|line| {
        let line = std::ffi::CString::new(line).expect("a command of a session has no NUL");
        // SAFETY: the C caller gives a stream that it has open; the text lives until the call ends.
        unsafe { reovim_put_line(file, line.as_ptr().cast()) != 0 }
    });
    i32::from(written)
}
pub fn reovim_fold_visual() {
    visual();
}

#[cfg(test)]
mod fold_session_tests {
    use super::*;

    #[test]
    fn collect_fold_tree_and_open_tree_emit_expected_session_commands() {
        let closed = |top, len, nested| Fold {
            top,
            len,
            nested,
            state: FoldState::Closed,
            small: core::cell::Cell::new(Some(false)),
        };
        let inner = [closed(2, 3, FoldList::new())].into_iter().collect();
        let root: FoldList = [closed(5, 10, inner)].into_iter().collect();

        let mut tree_lines = Vec::new();
        collect_fold_tree_lines(&root, 0, &mut tree_lines);
        assert_eq!(tree_lines, vec!["sil! 7,9fold", "sil! 5,14fold"]);

        let mut open_lines = Vec::new();
        let mut level_at = |lnum: i32| if lnum >= 7 { 2 } else { 1 };
        collect_open_tree_lines(&root, 0, 2, &mut level_at, &mut open_lines);
        assert_eq!(
            open_lines,
            vec![
                "5",
                "sil! normal! zo",
                "7",
                "sil! normal! zc",
                "5",
                "sil! normal! zc",
            ]
        );
    }
}
