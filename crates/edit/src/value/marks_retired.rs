//! Retired `mark.c` (REOVIM_RUST_CORE): its C entry points, file-scope state,
//! `reovim_mark_host` table, and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::startup::globals_retired as globals;
use core::cell::UnsafeCell;

use crate::message::retired::msg::msg;
use crate::message::retired::msg::msg_outtrans;

const IOSIZE: usize = 1025;
pub(crate) const MAXPATHL: usize = 4096;

std::thread_local! {
    /// Thread-local scratch `Mark` returned by `pos_to_mark` when the caller passes a null target.
    static POSITION_MARK: UnsafeCell<Mark> = const {
        UnsafeCell::new(Mark {
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: View {
                top_offset: 0x7fff_ffff,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        })
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MarkRowKind {
    Mark,
    Jump,
    Change,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MarkUiError<'a> {
    NoMarksSet,
    NoMarksMatching(&'a core::ffi::CStr),
    InvalidArgument,
    ArgumentRequired,
    InvalidArgumentDetail(&'a core::ffi::CStr),
}

/// Pure Safe Rust formatter for `:marks`, `:jumps`, and `:changes` rows.
fn format_mark_row_into(
    out: &mut [u8],
    kind: MarkRowKind,
    indicator: u8,
    distance: i32,
    line: i32,
    col: i32,
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    let mut push_byte = |b: u8| {
        if pos < limit {
            out[pos] = b;
            pos += 1;
        }
    };
    let mut num_buf = [0u8; 64];
    let n = match kind {
        MarkRowKind::Mark => {
            push_byte(b' ');
            push_byte(indicator);
            crate::message::format_into_stack_buf(
                &mut num_buf,
                format_args!(" {line:>6} {col:>4} "),
            )
        }
        MarkRowKind::Jump => {
            push_byte(indicator);
            crate::message::format_into_stack_buf(
                &mut num_buf,
                format_args!(" {distance:>2} {line:>5} {col:>4} "),
            )
        }
        MarkRowKind::Change => {
            push_byte(indicator);
            crate::message::format_into_stack_buf(
                &mut num_buf,
                format_args!(" {distance:>3} {line:>5} {col:>4} "),
            )
        }
    };
    let copy_len = n.min(limit.saturating_sub(pos));
    out[pos..pos + copy_len].copy_from_slice(&num_buf[..copy_len]);
    pos += copy_len;
    out[pos] = 0;
    pos
}

pub(super) fn emit_mark_row(kind: MarkRowKind, indicator: u8, distance: i32, pos: Position) {
    let mut out = [0u8; IOSIZE];
    let _ = format_mark_row_into(&mut out, kind, indicator, distance, pos.line, pos.col);
    // SAFETY: `out` is NUL-terminated by `format_mark_row_into` and valid for the duration of `msg_outtrans`.
    unsafe {
        msg_outtrans(out.as_mut_ptr(), 0, false);
    }
}

pub(super) fn emit_mark_ui_error(err: MarkUiError<'_>) {
    // SAFETY: All `CStr` payloads are NUL-terminated and error reporting globals are live.
    unsafe {
        match err {
            MarkUiError::NoMarksSet => {
                msg(c"No marks set".as_ptr().cast(), 0);
            }
            MarkUiError::NoMarksMatching(arg) => {
                crate::message::semsg_fmt(
                    c"E283: No marks matching \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(arg.as_ptr().cast())],
                );
            }
            MarkUiError::InvalidArgument => {
                crate::message::emsg(c"E474: Invalid argument".as_ptr().cast());
            }
            MarkUiError::ArgumentRequired => {
                crate::message::emsg(c"E471: Argument required".as_ptr().cast());
            }
            MarkUiError::InvalidArgumentDetail(arg) => {
                crate::message::semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(arg.as_ptr().cast())],
                );
            }
        }
    }
}

pub(super) use crate::upcalls_features::reovim_upcall_feat_qf_mark_adjust as reovim_mark_qf;

macro_rules! c_entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        c_entry!(@emit [] $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        c_entry!(@emit [unsafe] $c, $name, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the C entry-point contract of the retired `mark.c`.
            unsafe { $body }
        });
    };
    (@emit [$($uns:tt)*] $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `mark.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub $($uns)* extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}

c_entry!("setmark", entry_setmark, (c: i32) -> i32, safe super::reovim_setmark(c));
c_entry!("free_fmark", entry_free_fmark, (fm: Mark) -> (), safe super::reovim_free_fmark(fm));
c_entry!("free_xfmark", entry_free_xfmark, (fm: ExtendedMark) -> (), safe super::reovim_free_xfmark(fm));
c_entry!("clear_fmark", entry_clear_fmark, (fm: *mut Mark, timestamp: u64) -> (), super::reovim_clear_fmark(&mut *fm, timestamp));
c_entry!("setmark_pos", entry_setmark_pos, (c: i32, pos: *mut Position, fnum: i32, view_pt: *mut View) -> i32, super::reovim_setmark_pos(c, pos, fnum, view_pt));
c_entry!("mark_jumplist_forget_file", entry_mark_jumplist_forget_file, (wp: *mut c_void, fnum: i32) -> (), super::reovim_mark_jumplist_forget_file(reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp), fnum));
c_entry!("mark_forget_file", entry_mark_forget_file, (wp: *mut c_void, fnum: i32) -> (), super::reovim_mark_forget_file(reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp), fnum));
c_entry!("setpcmark", entry_setpcmark, () -> (), safe super::reovim_setpcmark());
c_entry!("checkpcmark", entry_checkpcmark, () -> (), safe super::reovim_checkpcmark());
c_entry!("get_jumplist", entry_get_jumplist, (win: *mut c_void, count: i32) -> *mut Mark, super::reovim_get_jumplist(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), count));
c_entry!("get_changelist", entry_get_changelist, (buf: *mut c_void, win: *mut c_void, count: i32) -> *mut Mark, super::reovim_get_changelist(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf), reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), count));
c_entry!("mark_get", entry_mark_get, (buf: *mut c_void, win: *mut c_void, fmp: *mut Mark, flag: i32, name: i32) -> *mut Mark, super::reovim_mark_get(buf, win, fmp, flag, name));
c_entry!("mark_get_global", entry_mark_get_global, (resolve: bool, name: i32) -> *mut ExtendedMark, safe super::reovim_mark_get_global(resolve, name));
c_entry!("mark_get_local", entry_mark_get_local, (buf: *mut c_void, win: *mut c_void, name: i32) -> *mut Mark, super::reovim_mark_get_local(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf), reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), name));
c_entry!("mark_get_motion", entry_mark_get_motion, (buf: *mut c_void, win: *mut c_void, name: i32) -> *mut Mark, super::reovim_mark_get_motion(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf), reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), name));
c_entry!("mark_get_visual", entry_mark_get_visual, (buf: *mut c_void, name: i32) -> *mut Mark, super::reovim_mark_get_visual(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf), name));
c_entry!("pos_to_mark", entry_pos_to_mark, (buf: *mut c_void, fmp: *mut Mark, pos: Position) -> *mut Mark, super::reovim_pos_to_mark(buf, fmp, pos));
c_entry!("mark_move_to", entry_mark_move_to, (fm: *mut Mark, flags: i32) -> i32, super::reovim_mark_move_to(fm, flags));
c_entry!("mark_view_restore", entry_mark_view_restore, (fm: *mut Mark) -> (), super::reovim_mark_view_restore(fm.as_ref()));
c_entry!("mark_view_make", entry_mark_view_make, (wp: *const c_void, pos: Position) -> View, super::reovim_mark_view_make(reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp.cast_mut()), pos));
c_entry!("getnextmark", entry_getnextmark, (startpos: *mut Position, dir: i32, begin_line: i32) -> *mut Mark, super::reovim_getnextmark(startpos, dir, begin_line));
c_entry!("fmarks_check_names", entry_fmarks_check_names, (buf: *mut c_void) -> (), super::reovim_fmarks_check_names(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)));
c_entry!("mark_check", entry_mark_check, (fm: *mut Mark, errormsg: *mut *const u8) -> bool, super::reovim_mark_check(fm, errormsg));
c_entry!("mark_check_line_bounds", entry_mark_check_line_bounds, (buf: *mut c_void, fm: *mut Mark, errormsg: *mut *const u8) -> bool, super::reovim_mark_check_line_bounds(buf, fm, errormsg));
c_entry!("clrallmarks", entry_clrallmarks, (buf: *mut c_void, timestamp: u64) -> (), super::reovim_clrallmarks(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf), timestamp));
c_entry!("fm_getname", entry_fm_getname, (fmark: *mut Mark, lead_len: i32) -> *mut u8, super::reovim_fm_getname(&*fmark, lead_len));
c_entry!("ex_marks", entry_ex_marks, (eap: *mut c_void) -> (), super::reovim_ex_marks(eap));
c_entry!("ex_delmarks", entry_ex_delmarks, (eap: *mut c_void) -> (), super::reovim_ex_delmarks(eap));
c_entry!("ex_jumps", entry_ex_jumps, (_eap: *mut c_void) -> (), safe super::reovim_ex_jumps());
c_entry!("ex_clearjumps", entry_ex_clearjumps, (_eap: *mut c_void) -> (), safe super::reovim_ex_clearjumps());
c_entry!("ex_changes", entry_ex_changes, (_eap: *mut c_void) -> (), safe super::reovim_ex_changes());
c_entry!("mark_adjust", entry_mark_adjust, (line1: i32, line2: i32, amount: i32, amount_after: i32, op: i32) -> (), safe super::reovim_mark_adjust(line1, line2, amount, amount_after, op));
c_entry!("mark_adjust_nofold", entry_mark_adjust_nofold, (line1: i32, line2: i32, amount: i32, amount_after: i32, op: i32) -> (), safe super::reovim_mark_adjust_nofold(line1, line2, amount, amount_after, op));
c_entry!("mark_adjust_buf", entry_mark_adjust_buf, (buf: *mut c_void, line1: i32, line2: i32, amount: i32, amount_after: i32, adjust_folds: bool, mode: i32, op: i32) -> (), super::reovim_mark_adjust_buf(buf, line1, line2, amount, amount_after, adjust_folds, mode, op));
c_entry!("mark_col_adjust", entry_mark_col_adjust, (lnum: i32, mincol: i32, lnum_amount: i32, col_amount: i32, spaces_removed: i32) -> (), safe super::reovim_mark_col_adjust(lnum, mincol, lnum_amount, col_amount, spaces_removed));

/// RS-041: `do_join` moves the marks of every joined line in one walk of the mark tables.
pub(crate) fn mark_join_adjust(first: i32, shifts: &[(i32, i32)]) {
    super::mark_join_adjust(first, shifts);
}
c_entry!("cleanup_jumplist", entry_cleanup_jumplist, (wp: *mut c_void, loadfiles: bool) -> (), super::reovim_cleanup_jumplist(reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp), loadfiles));
c_entry!("copy_jumplist", entry_copy_jumplist, (from: *mut c_void, to: *mut c_void) -> (), super::reovim_copy_jumplist(reovim_state::typed_refs::WindowRef::from_raw_unchecked(from), reovim_state::typed_refs::WindowRef::from_raw_unchecked(to)));
c_entry!("mark_jumplist_iter", entry_mark_jumplist_iter, (iter: *const c_void, win: *mut c_void, fm: *mut ExtendedMark) -> *const c_void, super::reovim_mark_jumplist_iter(iter, win, fm));
c_entry!("mark_global_iter", entry_mark_global_iter, (iter: *const c_void, name: *mut c_char, fm: *mut ExtendedMark) -> *const c_void, super::reovim_mark_global_iter(iter, name, fm));
c_entry!("mark_buffer_iter", entry_mark_buffer_iter, (iter: *const c_void, buf: *mut c_void, name: *mut c_char, fm: *mut Mark) -> *const c_void, super::reovim_mark_buffer_iter(iter, buf, name, fm));
c_entry!("mark_set_global", entry_mark_set_global, (name: c_char, fm: ExtendedMark, update: bool) -> bool, safe super::reovim_mark_set_global(name, fm, update));
c_entry!("mark_set_local", entry_mark_set_local, (name: c_char, buf: *mut c_void, fm: Mark, update: bool) -> bool, super::reovim_mark_set_local(name, reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf), fm, update));
c_entry!("free_jumplist", entry_free_jumplist, (wp: *mut c_void) -> (), super::reovim_free_jumplist(reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)));
c_entry!("set_last_cursor", entry_set_last_cursor, (win: *mut c_void) -> (), super::reovim_set_last_cursor(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)));
c_entry!("free_all_marks", entry_free_all_marks, () -> (), safe super::reovim_free_all_marks());
c_entry!("mark_mb_adjustpos", entry_mark_mb_adjustpos, (buf: *mut c_void, lp: *mut Position) -> (), super::reovim_mark_mb_adjustpos(buf, lp));
c_entry!("get_buf_local_marks", entry_get_buf_local_marks, (buf: *mut c_void, l: *mut List) -> (), super::reovim_get_buf_local_marks(buf, l));
c_entry!("get_raw_global_mark", entry_get_raw_global_mark, (name: c_char) -> ExtendedMark, safe super::reovim_get_raw_global_mark(name));
c_entry!("get_global_marks", entry_get_global_marks, (l: *mut List) -> (), super::reovim_get_global_marks(l));

pub mod host_retired {
    use super::*;
    #[inline(always)]
    pub fn current_buf() -> *mut *mut c_void {
        globals::curbuf.get().cast()
    }
    #[inline(always)]
    pub fn current_win() -> *mut *mut c_void {
        globals::curwin.get().cast()
    }
    #[inline(always)]
    pub fn current_tab() -> *mut *mut c_void {
        globals::curtab.get().cast()
    }
    #[inline(always)]
    pub fn global_marks() -> *mut ExtendedMark {
        globals::namedfm.get().cast()
    }
    #[inline(always)]
    pub fn scratch_mark() -> *mut Mark {
        POSITION_MARK.with(UnsafeCell::get)
    }
    #[inline(always)]
    pub fn command_flags() -> *const i32 {
        globals::cmdmod.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn jump_flags() -> *const u32 {
        globals::jop_flags.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn first_win() -> *mut *mut c_void {
        globals::firstwin.get().cast()
    }
    #[inline(always)]
    pub fn first_tab() -> *const *mut c_void {
        globals::first_tabpage.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn saved_cursor() -> *mut Position {
        globals::saved_cursor.get().cast()
    }
    #[inline(always)]
    pub fn columns() -> *const i32 {
        globals::Columns.get().cast_const().cast()
    }
}

#[cfg(test)]
mod marks_retired_safe_tests {
    use super::{MarkRowKind, format_mark_row_into};

    #[test]
    fn format_mark_row_matches_c_field_widths() {
        let mut buf = [0xAAu8; 64];
        let n = format_mark_row_into(&mut buf, MarkRowKind::Mark, b'a', 0, 12, 3);
        assert_eq!(&buf[..n], b" a     12    3 ");
        assert_eq!(buf[n], 0);

        let n = format_mark_row_into(&mut buf, MarkRowKind::Jump, b'>', 2, 100, 7);
        assert_eq!(&buf[..n], b">  2   100    7 ");
        assert_eq!(buf[n], 0);

        let n = format_mark_row_into(&mut buf, MarkRowKind::Change, b' ', 12, 99999, 1234);
        assert_eq!(&buf[..n], b"   12 99999 1234 ");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 5];
        let n = format_mark_row_into(&mut tiny, MarkRowKind::Mark, b'a', 0, 1, 2);
        assert_eq!(n, 4);
        assert_eq!(&tiny[..5], b" a  \0");
    }
}
