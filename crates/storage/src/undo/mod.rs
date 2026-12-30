//! Undo steps: what they save, and the entry points of the editor to undo and redo.
use crate::memline;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::UndoStepId;
use reovim_base::option_text::OptionText;
use reovim_base::{
    Position, VisualArea,
    text::stored_text,
    typed_refs::{LiveBuffer, LiveBufferMut, LiveWindowMut, buf, win},
};

pub(super) const UPDATE_INVALID: i32 = 40;

#[inline(always)]
pub const fn no_local() -> i64 {
    -123456
}

/// Resolves effective `'undolevels'` from buffer-local and global values.
#[inline]
const fn resolve_undo_level(local_level: i64, global_level: i64) -> i64 {
    if local_level == no_local() {
        global_level
    } else {
        local_level
    }
}

/// Reasons an undo operation is blocked on a buffer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum UndoBlockReason {
    NotModifiable,
    InSandbox,
    TextLocked,
}

impl UndoBlockReason {
    /// Maps the reason to its `retired::undo_error_msg` identifier.
    const fn error_id(self) -> i32 {
        match self {
            Self::NotModifiable => 0,
            Self::InSandbox => 1,
            Self::TextLocked => 2,
        }
    }
}

/// Evaluates undo permission checks in Native precedence order, returning the block reason if denied.
#[inline]
const fn check_undo_allowed_reason(
    modifiable: i32,
    sandbox: i32,
    textlock: i32,
    expr_map_locked: bool,
) -> Option<UndoBlockReason> {
    if modifiable == 0 {
        Some(UndoBlockReason::NotModifiable)
    } else if sandbox != 0 {
        Some(UndoBlockReason::InSandbox)
    } else if textlock != 0 || expr_map_locked {
        Some(UndoBlockReason::TextLocked)
    } else {
        None
    }
}

/// Returns whether `reovim_undo_save_line` should snapshot `line` for the `U` command.
#[inline]
const fn should_save_line(line: i32, current_saved_lnum: i32, buf_line_count: i32) -> bool {
    line != current_saved_lnum && line >= 1 && line <= buf_line_count
}

/// Validates `[top, bottom)` save bounds against the current buffer line count.
#[inline]
const fn validate_save_bounds(top: i32, bottom: i32, buf_line_count: i32) -> bool {
    top < bottom && bottom <= buf_line_count + 1
}

/// Mode for `reovim_undo_save_range`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SaveRangeKind {
    ChangeLine,
    InsertLine,
    Lines,
}

impl SaveRangeKind {
    const fn from_code(kind: i32) -> Self {
        match kind {
            0 => Self::ChangeLine,
            1 => Self::InsertLine,
            _ => Self::Lines,
        }
    }
}

/// Maps `(line, count, kind, total_lines)` to `(top, bottom, new_bottom)` for `reovim_undo_save_range`.
#[inline]
const fn compute_save_range(line: i32, count: i32, kind: i32, total_lines: i32) -> (i32, i32, i32) {
    match SaveRangeKind::from_code(kind) {
        SaveRangeKind::ChangeLine => (line - 1, line + 1, line + 1),
        SaveRangeKind::InsertLine => (line - 1, line, line + 1),
        SaveRangeKind::Lines => (
            line - 1,
            line + count,
            if count == total_lines { 2 } else { line },
        ),
    }
}

/// Computes the 1-based cursor line when `line_count` differs from `entry_size` after
/// all overlapping prefix lines match, or `None` if counts match.
#[inline]
const fn compute_first_changed_fallback(line_count: i32, entry_size: i32) -> Option<i32> {
    if line_count == entry_size {
        None
    } else {
        let min_len = if line_count < entry_size + 1 {
            line_count
        } else {
            entry_size + 1
        };
        Some(if min_len < 1 { 1 } else { min_len })
    }
}

/// Computes the finalized `bottom` line for a pending undo entry, or `Err(top + 1)` if out of range.
#[inline]
const fn compute_undo_bottom(
    top: i32,
    size: i32,
    line_count: i32,
    buf_line_count: i32,
) -> Result<i32, i32> {
    let extra = buf_line_count - line_count;
    let bottom = top + size + 1 + extra;
    if bottom < 1 || bottom > buf_line_count {
        Err(top + 1)
    } else {
        Ok(bottom)
    }
}

fn current() -> *mut c_void {
    reovim_base::live_state::current_buffer_ptr()
}
pub(crate) fn current_live_mut<'a>() -> LiveBufferMut<'a> {
    memline::current_live_mut().expect("curbuf must be live")
}
pub(crate) fn current_window_mut<'a>() -> Option<LiveWindowMut<'a>> {
    reovim_base::live_state::current_window_mut()
}

/// Effective `'undolevels'` for `b`: the buffer-local value, else the global one.
pub(crate) fn undo_level(b: LiveBuffer<'_>) -> i64 {
    let global = reovim_base::option_values::UNDOLEVELS.get();
    resolve_undo_level(b.read(buf::UNDOLEVELS), global)
}

/// Whether the text of `buffer` may change; tells the user why not.
pub fn undo_allowed(buffer: LiveBuffer<'_>) -> bool {
    let failure = check_undo_allowed_reason(
        buffer.modifiable(),
        reovim_base::editor_globals::sandbox(),
        reovim_base::live_state::textlock(),
        crate::upcalls::reovim_upcall_l4e_expr_map_locked(),
    );
    if let Some(reason) = failure
        && let Some((msg, internal)) = retired::undo_error_msg(reason.error_id())
    {
        if internal {
            reovim_base::upcalls::siemsg(msg);
        } else {
            reovim_base::upcalls::semsg(msg);
        }
    }
    failure.is_none()
}

fn undo_clear(buf: &mut LiveBufferMut<'_>) {
    buf.write(buf::U_NEWHEAD, None);
    buf.write(buf::U_OLDHEAD, None);
    buf.write(buf::U_CURHEAD, None);
    buf.write(buf::UNDO_SYNCED, true);
    buf.write(buf::U_NUMHEAD, 0);
    buf.set_text(buf::U_LINE_PTR, None);
    buf.write(buf::U_LINE_LNUM, 0);
}

/// Buffer fields are writable; owned blocks have already been freed if the tree was populated.
pub extern "C" fn reovim_undo_clear(b: *mut c_void) {
    let Some(mut buf) = LiveBufferMut::find(b) else {
        return;
    };
    undo_clear(&mut buf);
}

fn undo_block_free(buf: &mut LiveBufferMut<'_>) {
    steps::with_steps_mut(|steps| steps.free_tree(buf));
    clear_line(buf);
}

/// Buffer exclusively owns its tree and saved U-command line; main oldest link advances after each free.
pub extern "C" fn reovim_undo_block_free(b: *mut c_void) {
    let Some(mut buf) = LiveBufferMut::find(b) else {
        return;
    };
    undo_block_free(&mut buf);
}

/// Forgets the undo tree of the buffer.
pub fn reovim_undo_clear_and_free(buf: &mut LiveBufferMut<'_>) {
    clear_undo(buf);
}

/// Drops all that can be undone or redone in the buffer.
pub fn clear_undo(buf: &mut LiveBufferMut<'_>) {
    undo_block_free(buf);
    undo_clear(buf);
}

/// Forgets the line that `U` brings back.
pub fn clear_line(buf: &mut LiveBufferMut<'_>) {
    if buf.replace_text(buf::U_LINE_PTR, None).is_some() {
        buf.write(buf::U_LINE_LNUM, 0);
    }
}

/// Saved line pointer is NULL or an owned allocation; no live borrow survives freeing.
pub extern "C" fn reovim_undo_clear_line(b: *mut c_void) {
    let Some(mut buf) = LiveBufferMut::find(b) else {
        return;
    };
    clear_line(&mut buf);
}

fn undo_save_line(buf: &mut LiveBufferMut<'_>, line: i32) {
    if !should_save_line(
        line,
        buf.as_ref().read(buf::U_LINE_LNUM),
        buf.as_ref().line_count(),
    ) {
        return;
    }
    buf.write(buf::U_LINE_LNUM, line);
    let col = current_window_mut().map_or(0, |win| {
        if win.as_ref().read(win::BUFFER) == buf.as_ptr() {
            let cur = win.as_ref().read(win::CURSOR);
            if cur.line == line { cur.col } else { 0 }
        } else {
            0
        }
    });
    buf.write(buf::U_LINE_COLNR, col);
    let saved = buf.as_ref().cell(buf::U_LINE_PTR);
    memline::with_buf_line(buf.as_ref(), line, |text| saved.refill(text));
}

/// Buffer owns its saved U line and current window's cursor is readable.
pub extern "C-unwind" fn reovim_undo_save_line(b: *mut c_void, line: i32) {
    let Some(mut buf) = LiveBufferMut::find(b) else {
        return;
    };
    undo_save_line(&mut buf, line);
}

fn undo_save_common(
    buf: &mut LiveBufferMut<'_>,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    force_header: bool,
) -> i32 {
    save::save_common(buf, top, bottom, new_bottom, force_header)
}

/// Saves the lines between `top` and `bottom` of `buf`. 1 when they may be changed.
pub fn undo_save(buf: &mut LiveBufferMut<'_>, top: i32, bottom: i32) -> i32 {
    if !validate_save_bounds(top, bottom, buf.as_ref().line_count()) {
        return 0;
    }
    if top + 2 == bottom {
        undo_save_line(buf, top + 1);
    }
    undo_save_common(buf, top, bottom, 0, false)
}

/// Buffer ranges obey Native save bounds; common save may trigger autocommands.
pub extern "C-unwind" fn reovim_undo_save(b: *mut c_void, top: i32, bottom: i32) -> i32 {
    let Some(mut buf) = LiveBufferMut::find(b) else {
        return 0;
    };
    undo_save(&mut buf, top, bottom)
}

/// Saves the lines between `top` and `bottom` of the current buffer. 1 when they may be changed.
#[inline]
pub extern "C-unwind" fn reovim_undo_save_current(top: i32, bottom: i32) -> i32 {
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    undo_save(&mut buf, top, bottom)
}

/// Saves the cursor line of the current window. 1 when it may be changed.
#[inline]
pub extern "C-unwind" fn reovim_undo_save_cursor() -> i32 {
    let line = current_window_mut()
        .map(|w| w.as_ref().read(win::CURSOR).line)
        .unwrap_or(0);
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    undo_save(&mut buf, if line > 0 { line - 1 } else { 0 }, line + 1)
}

/// Saves the lines a change of `kind` at `line` touches in the current buffer. 1 when they may be
/// changed.
#[inline]
pub extern "C-unwind" fn reovim_undo_save_range(line: i32, count: i32, kind: i32) -> i32 {
    let Some(mut buf) = memline::current_live_mut() else {
        return 0;
    };
    let (top, bottom, new_bottom) =
        compute_save_range(line, count, kind, buf.as_ref().line_count());
    undo_save_common(&mut buf, top, bottom, new_bottom, false)
}

/// Tells the user that the open step has no entry, which has to be there.
pub(crate) fn list_corrupt() {
    reovim_base::upcalls::siemsg(b"E439: Undo list corrupt");
}

pub(crate) fn undo_bottom(buf: &mut LiveBufferMut<'_>) {
    let line_count = buf.as_ref().line_count();
    let known = steps::with_step_mut(buf.read(buf::U_NEWHEAD), |header| {
        if header.entries.is_empty() {
            return None;
        }
        let open = header.bottom_entry.take();
        let Some(entry) = open.and_then(|at| header.entries.get_mut(at)) else {
            return Some(true);
        };
        let bottom = compute_undo_bottom(entry.top, entry.size(), entry.line_count, line_count);
        entry.bottom = bottom.unwrap_or_else(|fallback| fallback);
        Some(bottom.is_ok())
    });
    match known.flatten() {
        None => return list_corrupt(),
        Some(true) => {}
        Some(false) => reovim_base::upcalls::siemsg(b"E440: Undo line missing"),
    }
    buf.write(buf::UNDO_SYNCED, true);
}

pub(crate) fn undo_sync(force: bool) {
    let Some(mut buf) = memline::current_live_mut() else {
        return;
    };
    if buf.as_ref().read(buf::UNDO_SYNCED)
        || (!force && reovim_base::editor_globals::no_u_sync() > 0)
    {
        return;
    }
    if undo_level(buf.as_ref()) < 0 {
        buf.write(buf::UNDO_SYNCED, true);
    } else {
        undo_bottom(&mut buf);
        buf.write(buf::U_CURHEAD, None);
    }
}

pub extern "C-unwind" fn reovim_undo_sync(force: bool) {
    undo_sync(force);
}

/// The file was written: the current undo state gets the next save number.
pub fn reovim_undo_save_number(buf: &mut LiveBufferMut<'_>) {
    let last = buf.read(buf::U_SAVE_NR_LAST).wrapping_add(1);
    buf.write(buf::U_SAVE_NR_LAST, last);
    buf.write(buf::U_SAVE_NR_CUR, last);
    steps::with_steps_mut(|steps| {
        let written = steps.to_undo(buf.as_ref());
        if let Some(header) = steps.get_mut(written) {
            header.save_number = last;
        }
    });
}

/// Every state in the undo tree counts as changed from the file from now on.
pub fn reovim_undo_unchanged(buf: &mut LiveBufferMut<'_>) {
    steps::with_steps_mut(|steps| steps.mark_changed(buf.read(buf::U_OLDHEAD)));
    buf.write(buf::WARNED, false);
}

/// Frees and clears each named mark's owned `additional` allocation.
pub fn undo_buffer_changed(buf: LiveBuffer<'_>) -> bool {
    if buf.has_type(reovim_base::typed_refs::BufferTypeKind::Prompt) {
        buf.read(buf::MODIFIED_WAS_SET)
    } else {
        !retired::bt_dontwrite(buf.as_ptr())
            && (buf.read(buf::CHANGED) != 0 || retired::change_format_differs(buf.as_ptr(), true))
    }
}

/// Buffer is loaded and its options/explicit prompt modification state are valid.
pub extern "C-unwind" fn reovim_undo_buffer_changed(b: *mut c_void) -> bool {
    let Some(buf) = LiveBuffer::find(b) else {
        return false;
    };
    undo_buffer_changed(buf)
}

pub extern "C-unwind" fn reovim_undo_any_changed() -> bool {
    reovim_base::live_state::buffers().any(undo_buffer_changed)
}

pub extern "C-unwind" fn reovim_undo_current_changed() -> bool {
    let Some(buf) = memline::current_live_mut() else {
        return false;
    };
    undo_buffer_changed(buf.as_ref())
}

/// The buffer was read again and its old text is the newest entry: the cursor of that step goes to the
/// first line that differs.
pub fn reovim_undo_first_changed() {
    let Some(mut buf) = memline::current_live_mut() else {
        return;
    };
    let newest = buf.read(buf::U_NEWHEAD);
    if buf.read(buf::U_CURHEAD).is_some() {
        return;
    }
    // The lines are out of the step while the text of the buffer is read.
    let entry = steps::with_step_mut(newest, |header| {
        header
            .entries
            .last_mut()
            .filter(|entry| entry.top == 0 && entry.bottom == 0)
            .map(|entry| core::mem::take(&mut entry.lines))
    });
    let Some(saved) = entry.flatten() else {
        return;
    };
    let count = buf.as_ref().line_count();
    let changed = (1..count)
        .zip(saved.iter())
        .find(|&(line, saved)| {
            *stored_text(&memline::ml_get_line_bytes(&mut buf, line)) != *saved.to_bytes()
        })
        .map(|(line, _)| line)
        .or_else(|| compute_first_changed_fallback(count, saved.len() as i32));
    steps::with_step_mut(newest, |header| {
        if let Some(entry) = header.entries.last_mut() {
            entry.lines = saved;
        }
        if let Some(line) = changed {
            header.cursor = Position {
                line,
                col: 0,
                extra: 0,
            };
        }
    });
}

/// "U": the line that was changed last gets its text from before the changes back.
pub fn reovim_undo_line() {
    let Some(mut buf) = memline::current_live_mut() else {
        return;
    };
    let line = buf.as_ref().read(buf::U_LINE_LNUM);
    if !buf.as_ref().has_text(buf::U_LINE_PTR) || line > buf.as_ref().line_count() {
        crate::upcalls::reovim_upcall_l5i_buf_beep_flush();
        return;
    }
    if undo_save_common(&mut buf, line - 1, line + 1, 0, false) == 0 {
        return;
    }
    let line = buf.as_ref().read(buf::U_LINE_LNUM);
    let saved = buf.read_cstr(buf::U_LINE_PTR).unwrap_or_default();
    let old = memline::with_buf_line(buf.as_ref(), line, OptionText::copy_of);
    // `saved` keeps the text it reads, also when user code runs here.
    memline::replace_current_line(line, saved.to_bytes());
    crate::upcalls::reovim_upcall_l4d_em_splice_cols(
        &mut buf,
        line - 1,
        0,
        old.count_bytes() as i32,
        saved.count_bytes() as i32,
        1,
    );
    retired::change_bytes(reovim_base::live_state::CurrentView::get(), line, 0);
    buf.set_text(buf::U_LINE_PTR, Some(old));
    let col = buf.as_ref().read(buf::U_LINE_COLNR);
    if let Some(mut win) = current_window_mut() {
        let mut cur = win.as_ref().read(win::CURSOR);
        if cur.line == line {
            buf.write(buf::U_LINE_COLNR, cur.col);
        }
        cur.col = col;
        cur.line = line;
        win.write(win::CURSOR, cur);
        retired::check_cursor_col(win.as_ref());
    }
}

/// The step that takes the change now, made if there is none yet. `None` only without undo.
fn undo_force_header(buf: &mut LiveBufferMut<'_>) -> Option<UndoStepId> {
    let open = |buf: &LiveBufferMut<'_>| buf.read(buf::U_CURHEAD).or(buf.read(buf::U_NEWHEAD));
    if let Some(step) = open(buf) {
        return Some(step);
    }
    undo_save_common(buf, 0, 1, 1, true);
    let step = open(buf);
    if step.is_none() && undo_level(buf.as_ref()) > 0 {
        std::process::abort();
    }
    step
}

/// Runs `note` on the list that notes changes of the marks for the undo of the current change;
/// `None` if there is none. `note` must not come back to the undo steps.
pub fn note_extmarks<R>(
    buf: &mut LiveBufferMut<'_>,
    note: impl FnOnce(&mut Vec<UndoObject>) -> R,
) -> Option<R> {
    let step = undo_force_header(buf);
    steps::with_step_mut(step, |header| note(&mut header.extmarks))
}

/// `u_force_get_undo_header()`: a step has no C layout, so the address says only whether there is one
/// and which.
pub extern "C-unwind" fn reovim_undo_force_header(b: *mut c_void) -> *const c_void {
    let step = LiveBufferMut::find(b).and_then(|mut buf| undo_force_header(&mut buf));
    with_steps(|steps| {
        steps
            .get(step)
            .map_or(ptr::null(), |header| ptr::from_ref(header).cast())
    })
}

pub mod apply;
pub mod codec;
pub mod extmark;
pub use extmark::UndoObject;
pub mod io;
pub mod lines;
pub mod outside;
pub mod replay;
pub mod report;
pub mod save;
pub mod steps;
pub mod time;
pub use steps::{Entry, Header, Steps, sequences_back, with_steps};

pub mod metadata;

pub mod debug;

pub mod file;

pub mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_undo_level_and_permissions() {
        assert_eq!(resolve_undo_level(no_local(), 1000), 1000);
        assert_eq!(resolve_undo_level(50, 1000), 50);
        assert_eq!(
            check_undo_allowed_reason(0, 1, 1, true),
            Some(UndoBlockReason::NotModifiable)
        );
        assert_eq!(
            check_undo_allowed_reason(1, 1, 1, true),
            Some(UndoBlockReason::InSandbox)
        );
        assert_eq!(
            check_undo_allowed_reason(1, 0, 1, false),
            Some(UndoBlockReason::TextLocked)
        );
        assert_eq!(
            check_undo_allowed_reason(1, 0, 0, true),
            Some(UndoBlockReason::TextLocked)
        );
        assert_eq!(check_undo_allowed_reason(1, 0, 0, false), None);
    }

    #[test]
    fn save_bounds_and_ranges() {
        assert!(should_save_line(3, 1, 5));
        assert!(!should_save_line(3, 3, 5));
        assert!(!should_save_line(0, 1, 5));
        assert!(!should_save_line(6, 1, 5));

        assert!(validate_save_bounds(0, 2, 1));
        assert!(!validate_save_bounds(2, 2, 5));
        assert!(!validate_save_bounds(0, 7, 5));

        assert_eq!(compute_save_range(5, 0, 0, 10), (4, 6, 6));
        assert_eq!(compute_save_range(5, 0, 1, 10), (4, 5, 6));
        assert_eq!(compute_save_range(1, 10, 2, 10), (0, 11, 2));
        assert_eq!(compute_save_range(3, 2, 2, 10), (2, 5, 3));
    }

    #[test]
    fn entry_bottom_follows_the_line_count() {
        assert_eq!(compute_undo_bottom(2, 3, 10, 12), Ok(8));
        assert_eq!(compute_undo_bottom(2, 3, 10, 5), Ok(1));
        assert_eq!(compute_undo_bottom(2, 3, 10, 4), Err(3));
        assert_eq!(compute_undo_bottom(2, 3, 5, 5), Err(3));

        assert_eq!(compute_first_changed_fallback(5, 5), None);
        assert_eq!(compute_first_changed_fallback(5, 3), Some(4));
        assert_eq!(compute_first_changed_fallback(3, 5), Some(3));
        assert_eq!(compute_first_changed_fallback(1, 0), Some(1));
        assert_eq!(compute_first_changed_fallback(0, 0), None);
        assert_eq!(compute_first_changed_fallback(1, -1), Some(1));
    }
}
