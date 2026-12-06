//! Retired `mark.c` (REOVIM_RUST_CORE): its C entry points, file-scope state,
//! `reovim_mark_host` table, and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::startup::globals_retired as globals;
use reovim_base::SyncCell;

use crate::message::retired::msg::msg;
use crate::message::retired::msg::msg_outtrans;

const IOSIZE: usize = 1025;
pub(crate) const MAXPATHL: usize = 4096;

static reovim_mark_did_title: SyncCell<bool> = SyncCell::new(false);
static reovim_position_mark: SyncCell<Mark> = SyncCell::new(Mark {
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
});
static reovim_move_mark: SyncCell<Mark> = SyncCell::new(Mark {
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
});

pub(crate) fn reovim_mark_error(n: i32) -> *const u8 {
    const ERRORS: [*const u8; 3] = [
        c"E78: Unknown mark".as_ptr().cast(),
        c"E20: Mark not set".as_ptr().cast(),
        c"E19: Mark has invalid line number".as_ptr().cast(),
    ];
    ERRORS[n as usize]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkRowKind {
    Mark,
    Jump,
    Change,
}

impl MarkRowKind {
    const fn from_raw(kind: i32) -> Self {
        match kind {
            0 => Self::Mark,
            1 => Self::Jump,
            _ => Self::Change,
        }
    }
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

pub(crate) unsafe extern "C" fn reovim_mark_row(
    kind: i32,
    indicator: i32,
    distance: i32,
    p: *mut Position,
) {
    // SAFETY: `IObuff` has `IOSIZE` writable bytes and `p` is a valid `Position` pointer.
    unsafe {
        let buf = globals::IObuff.get().cast::<u8>();
        let out = core::slice::from_raw_parts_mut(buf, IOSIZE);
        let _ = format_mark_row_into(
            out,
            MarkRowKind::from_raw(kind),
            indicator as u8,
            distance,
            (*p).line,
            (*p).col,
        );
        msg_outtrans(buf, 0, false);
    }
}

pub(super) unsafe extern "C" fn reovim_mark_ui_error(n: i32, arg: *const u8) {
    unsafe {
        match n {
            0 => {
                msg(c"No marks set".as_ptr().cast(), 0);
            }
            1 => {
                crate::message::semsg_fmt(
                    c"E283: No marks matching \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(arg)],
                );
            }
            2 => {
                crate::message::emsg(c"E474: Invalid argument".as_ptr().cast());
            }
            3 => {
                crate::message::emsg(c"E471: Argument required".as_ptr().cast());
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(arg)],
                );
            }
        }
    }
}

pub(super) use crate::upcalls_features::reovim_upcall_feat_qf_mark_adjust as reovim_mark_qf;

macro_rules! c_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `mark.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target($($arg),*) }
        }
    };
}

c_entry!("setmark", entry_setmark, reovim_setmark, (c: i32) -> i32);
c_entry!("free_fmark", entry_free_fmark, reovim_free_fmark, (fm: Mark) -> ());
c_entry!("free_xfmark", entry_free_xfmark, reovim_free_xfmark, (fm: ExtendedMark) -> ());
c_entry!("clear_fmark", entry_clear_fmark, reovim_clear_fmark, (fm: *mut Mark, timestamp: u64) -> ());
c_entry!("setmark_pos", entry_setmark_pos, reovim_setmark_pos, (c: i32, pos: *mut Position, fnum: i32, view_pt: *mut View) -> i32);
c_entry!("mark_jumplist_forget_file", entry_mark_jumplist_forget_file, reovim_mark_jumplist_forget_file, (wp: *mut c_void, fnum: i32) -> ());
c_entry!("mark_forget_file", entry_mark_forget_file, reovim_mark_forget_file, (wp: *mut c_void, fnum: i32) -> ());
c_entry!("setpcmark", entry_setpcmark, reovim_setpcmark, () -> ());
c_entry!("checkpcmark", entry_checkpcmark, reovim_checkpcmark, () -> ());
c_entry!("get_jumplist", entry_get_jumplist, reovim_get_jumplist, (win: *mut c_void, count: i32) -> *mut Mark);
c_entry!("get_changelist", entry_get_changelist, reovim_get_changelist, (buf: *mut c_void, win: *mut c_void, count: i32) -> *mut Mark);
c_entry!("mark_get", entry_mark_get, reovim_mark_get, (buf: *mut c_void, win: *mut c_void, fmp: *mut Mark, flag: i32, name: i32) -> *mut Mark);
c_entry!("mark_get_global", entry_mark_get_global, reovim_mark_get_global, (resolve: bool, name: i32) -> *mut ExtendedMark);
c_entry!("mark_get_local", entry_mark_get_local, reovim_mark_get_local, (buf: *mut c_void, win: *mut c_void, name: i32) -> *mut Mark);
c_entry!("mark_get_motion", entry_mark_get_motion, reovim_mark_get_motion, (buf: *mut c_void, win: *mut c_void, name: i32) -> *mut Mark);
c_entry!("mark_get_visual", entry_mark_get_visual, reovim_mark_get_visual, (buf: *mut c_void, name: i32) -> *mut Mark);
c_entry!("pos_to_mark", entry_pos_to_mark, reovim_pos_to_mark, (buf: *mut c_void, fmp: *mut Mark, pos: Position) -> *mut Mark);
c_entry!("mark_move_to", entry_mark_move_to, reovim_mark_move_to, (fm: *mut Mark, flags: i32) -> i32);
c_entry!("mark_view_restore", entry_mark_view_restore, reovim_mark_view_restore, (fm: *mut Mark) -> ());
c_entry!("mark_view_make", entry_mark_view_make, reovim_mark_view_make, (wp: *const c_void, pos: Position) -> View);
c_entry!("getnextmark", entry_getnextmark, reovim_getnextmark, (startpos: *mut Position, dir: i32, begin_line: i32) -> *mut Mark);
c_entry!("fmarks_check_names", entry_fmarks_check_names, reovim_fmarks_check_names, (buf: *mut c_void) -> ());
c_entry!("mark_check", entry_mark_check, reovim_mark_check, (fm: *mut Mark, errormsg: *mut *const u8) -> bool);
c_entry!("mark_check_line_bounds", entry_mark_check_line_bounds, reovim_mark_check_line_bounds, (buf: *mut c_void, fm: *mut Mark, errormsg: *mut *const u8) -> bool);
c_entry!("clrallmarks", entry_clrallmarks, reovim_clrallmarks, (buf: *mut c_void, timestamp: u64) -> ());
c_entry!("fm_getname", entry_fm_getname, reovim_fm_getname, (fmark: *mut Mark, lead_len: i32) -> *mut u8);
c_entry!("ex_marks", entry_ex_marks, reovim_ex_marks, (eap: *mut c_void) -> ());
c_entry!("ex_delmarks", entry_ex_delmarks, reovim_ex_delmarks, (eap: *mut c_void) -> ());
c_entry!("ex_jumps", entry_ex_jumps, reovim_ex_jumps, (eap: *mut c_void) -> ());
c_entry!("ex_clearjumps", entry_ex_clearjumps, reovim_ex_clearjumps, (eap: *mut c_void) -> ());
c_entry!("ex_changes", entry_ex_changes, reovim_ex_changes, (eap: *mut c_void) -> ());
c_entry!("mark_adjust", entry_mark_adjust, reovim_mark_adjust, (line1: i32, line2: i32, amount: i32, amount_after: i32, op: i32) -> ());
c_entry!("mark_adjust_nofold", entry_mark_adjust_nofold, reovim_mark_adjust_nofold, (line1: i32, line2: i32, amount: i32, amount_after: i32, op: i32) -> ());
c_entry!("mark_adjust_buf", entry_mark_adjust_buf, reovim_mark_adjust_buf, (buf: *mut c_void, line1: i32, line2: i32, amount: i32, amount_after: i32, adjust_folds: bool, mode: i32, op: i32) -> ());
c_entry!("mark_col_adjust", entry_mark_col_adjust, reovim_mark_col_adjust, (lnum: i32, mincol: i32, lnum_amount: i32, col_amount: i32, spaces_removed: i32) -> ());

/// RS-041: `do_join` moves the marks of every joined line in one walk of the mark tables.
///
/// # Safety
/// Same contract as `mark_col_adjust`: the current buffer and windows are live.
pub(crate) unsafe fn mark_join_adjust(first: i32, shifts: &[(i32, i32)]) {
    // SAFETY: `reovim_mark_host` is the static host table; the caller upholds the mark contract.
    unsafe { super::mark_join_adjust(first, shifts) }
}
c_entry!("cleanup_jumplist", entry_cleanup_jumplist, reovim_cleanup_jumplist, (wp: *mut c_void, loadfiles: bool) -> ());
c_entry!("copy_jumplist", entry_copy_jumplist, reovim_copy_jumplist, (from: *mut c_void, to: *mut c_void) -> ());
c_entry!("mark_jumplist_iter", entry_mark_jumplist_iter, reovim_mark_jumplist_iter, (iter: *const c_void, win: *mut c_void, fm: *mut ExtendedMark) -> *const c_void);
c_entry!("mark_global_iter", entry_mark_global_iter, reovim_mark_global_iter, (iter: *const c_void, name: *mut c_char, fm: *mut ExtendedMark) -> *const c_void);
c_entry!("mark_buffer_iter", entry_mark_buffer_iter, reovim_mark_buffer_iter, (iter: *const c_void, buf: *mut c_void, name: *mut c_char, fm: *mut Mark) -> *const c_void);
c_entry!("mark_set_global", entry_mark_set_global, reovim_mark_set_global, (name: c_char, fm: ExtendedMark, update: bool) -> bool);
c_entry!("mark_set_local", entry_mark_set_local, reovim_mark_set_local, (name: c_char, buf: *mut c_void, fm: Mark, update: bool) -> bool);
c_entry!("free_jumplist", entry_free_jumplist, reovim_free_jumplist, (wp: *mut c_void) -> ());
c_entry!("set_last_cursor", entry_set_last_cursor, reovim_set_last_cursor, (win: *mut c_void) -> ());
c_entry!("free_all_marks", entry_free_all_marks, reovim_free_all_marks, () -> ());
c_entry!("mark_mb_adjustpos", entry_mark_mb_adjustpos, reovim_mark_mb_adjustpos, (buf: *mut c_void, lp: *mut Position) -> ());
c_entry!("get_buf_local_marks", entry_get_buf_local_marks, reovim_get_buf_local_marks, (buf: *mut c_void, l: *mut List) -> ());
c_entry!("get_raw_global_mark", entry_get_raw_global_mark, reovim_get_raw_global_mark, (name: c_char) -> ExtendedMark);
c_entry!("get_global_marks", entry_get_global_marks, reovim_get_global_marks, (l: *mut List) -> ());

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
        reovim_position_mark.get()
    }
    #[inline(always)]
    pub fn move_copy() -> *mut Mark {
        reovim_move_mark.get()
    }
    #[inline(always)]
    pub fn global_busy() -> *const i32 {
        globals::global_busy.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn listcmd_busy() -> *mut bool {
        globals::listcmd_busy.get().cast()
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
    #[inline(always)]
    pub fn name_buffer() -> *mut u8 {
        globals::NameBuff.get().cast()
    }
    #[inline(always)]
    pub fn did_title() -> *mut bool {
        reovim_mark_did_title.get()
    }
}

#[cfg(test)]
mod marks_retired_safe_tests {
    use super::{MarkRowKind, format_mark_row_into, reovim_mark_error};

    #[test]
    fn mark_error_returns_non_null_distinct_messages() {
        let e0 = reovim_mark_error(0);
        let e1 = reovim_mark_error(1);
        let e2 = reovim_mark_error(2);
        assert!(!e0.is_null() && !e1.is_null() && !e2.is_null());
        assert_ne!(e0, e1);
        assert_ne!(e1, e2);
        assert_ne!(e0, e2);
    }

    #[test]
    fn format_mark_row_matches_c_field_widths() {
        let mut buf = [0xAAu8; 64];
        let n = format_mark_row_into(&mut buf, MarkRowKind::from_raw(0), b'a', 0, 12, 3);
        assert_eq!(&buf[..n], b" a     12    3 ");
        assert_eq!(buf[n], 0);

        let n = format_mark_row_into(&mut buf, MarkRowKind::from_raw(1), b'>', 2, 100, 7);
        assert_eq!(&buf[..n], b">  2   100    7 ");
        assert_eq!(buf[n], 0);

        let n = format_mark_row_into(&mut buf, MarkRowKind::from_raw(2), b' ', 12, 99999, 1234);
        assert_eq!(&buf[..n], b"   12 99999 1234 ");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 5];
        let n = format_mark_row_into(&mut tiny, MarkRowKind::Mark, b'a', 0, 1, 2);
        assert_eq!(n, 4);
        assert_eq!(&tiny[..5], b" a  \0");
    }
}
