//! Retired `mark.c` (REOVIM_RUST_CORE): its C entry points, file-scope state,
//! `reovim_mark_host` table, and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: ValueHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_cursor_host: crate::cursor::CursorHost;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut curtab: *mut c_void;
    static mut firstwin: *mut c_void;
    static first_tabpage: *mut c_void;
    static mut saved_cursor: Position;
    static Columns: i32;
    static mut NameBuff: [u8; 4096];
    static mut IObuff: [u8; 1025];
    static mut namedfm: [ExtendedMark; 36];
    static global_busy: i32;
    static mut listcmd_busy: bool;
    static cmdmod: i32;
    static jop_flags: u32;

    fn snprintf(buf: *mut u8, size: usize, fmt: *const u8, ...) -> i32;
    fn msg(s: *const u8, hl_id: i32) -> bool;
    fn msg_outtrans(text: *const u8, hl_id: i32, hist: bool) -> i32;
}

const IOSIZE: usize = 1025;
const MAXPATHL: usize = 4096;

static mut reovim_mark_did_title: bool = false;
static mut reovim_position_mark: Mark = Mark {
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
};
static mut reovim_move_mark: Mark = Mark {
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
};

unsafe extern "C" fn reovim_mark_tag_clear(t: *mut c_void) {
    unsafe { crate::tag::retired::tagstack_clear_entry(t.cast()) }
}

unsafe extern "C" fn reovim_mark_paragraph(d: i32) -> bool {
    let mut inclusive = false;
    unsafe { crate::value::textobject_retired::findpar(&raw mut inclusive, d, 1, 0, false) }
}

unsafe extern "C" fn reovim_mark_sentence(d: i32) -> bool {
    unsafe { crate::value::textobject_retired::findsent(d, 1) != 0 }
}

unsafe extern "C" fn reovim_mark_error(n: i32) -> *const u8 {
    const ERRORS: [*const u8; 3] = [
        c"E78: Unknown mark".as_ptr().cast(),
        c"E20: Mark not set".as_ptr().cast(),
        c"E19: Mark has invalid line number".as_ptr().cast(),
    ];
    ERRORS[n as usize]
}

unsafe extern "C" fn reovim_mark_row(kind: i32, indicator: i32, distance: i32, p: *mut Position) {
    unsafe {
        let buf = (&raw mut IObuff).cast::<u8>();
        if kind == 0 {
            snprintf(
                buf,
                IOSIZE,
                c" %c %6d %4d ".as_ptr().cast(),
                indicator,
                (*p).line,
                (*p).col,
            );
        } else if kind == 1 {
            snprintf(
                buf,
                IOSIZE,
                c"%c %2d %5d %4d ".as_ptr().cast(),
                indicator,
                distance,
                (*p).line,
                (*p).col,
            );
        } else {
            snprintf(
                buf,
                IOSIZE,
                c"%c %3d %5d %4d ".as_ptr().cast(),
                indicator,
                distance,
                (*p).line,
                (*p).col,
            );
        }
        msg_outtrans(buf, 0, false);
    }
}

unsafe extern "C" fn reovim_mark_ui_error(n: i32, arg: *const u8) {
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

unsafe extern "C" fn reovim_mark_qf(
    b: *mut c_void,
    w: *mut c_void,
    l1: i32,
    l2: i32,
    amount: i32,
    after: i32,
) -> bool {
    unsafe { crate::quickfix::retired::qf_mark_adjust(b, w, l1, l2, amount, after) }
}

unsafe extern "C" fn reovim_mark_directory(buf: *mut u8, len: usize) -> bool {
    unsafe { crate::filesystem::operations::reovim_os_dirname(buf, len) != 0 }
}

unsafe extern "C" fn reovim_mark_shorten(s: *mut u8, d: *const u8) -> *mut u8 {
    unsafe { crate::paths::retired::entry_path_shorten_fname(s, d.cast_mut()) }
}

unsafe impl Sync for MarkHost {}

#[unsafe(no_mangle)]
pub static reovim_mark_host: MarkHost = MarkHost {
    values: &raw const reovim_value_host,
    mbyte: &raw const reovim_mbyte_host,
    cursor: &raw const reovim_cursor_host,
    current_buf: &raw mut curbuf,
    current_win: &raw mut curwin,
    current_tab: &raw mut curtab,
    global_marks: (&raw mut namedfm).cast(),
    scratch_mark: &raw mut reovim_position_mark,
    move_copy: &raw mut reovim_move_mark,
    global_busy: &raw const global_busy,
    listcmd_busy: &raw mut listcmd_busy,
    command_flags: &raw const cmdmod,
    jump_flags: &raw const jop_flags,
    win_cursor: 136,
    win_pcmark: 4160,
    win_prevmark: 4172,
    win_jump: 4184,
    win_jump_len: 8984,
    win_jump_idx: 8988,
    win_tag: 9016,
    win_tag_len: 10300,
    win_tag_idx: 10296,
    win_change_idx: 8992,
    win_next: 112,
    win_skipcol: 388,
    win_topline: 364,
    buf_named: 384,
    buf_last_cursor: 1464,
    buf_last_insert: 1504,
    buf_last_change: 1544,
    buf_prompt: 11224,
    buf_op_start: 7704,
    buf_op_end: 7728,
    buf_visual_start: 1424,
    buf_visual_end: 1436,
    buf_visual_mode: 1448,
    buf_number: 0,
    buf_handle: 0,
    buf_lines: 8,
    buf_fullname: 160,
    buf_changes: 1584,
    buf_changes_len: 5584,
    tab_firstwin: 40,
    first_win: &raw mut firstwin,
    tag_fnum: 20,
    tag_size: 64,
    time: crate::os_time::entry_os_time,
    tag_clear: reovim_mark_tag_clear,
    paragraph: reovim_mark_paragraph,
    sentence: reovim_mark_sentence,
    name_cmp: crate::paths::retired::entry_path_fnamecmp,
    error: reovim_mark_error,
    first_tab: &raw const first_tabpage,
    saved_cursor: &raw mut saved_cursor,
    columns: &raw const Columns,
    name_buffer: (&raw mut NameBuff).cast(),
    name_capacity: MAXPATHL,
    did_title: &raw mut reovim_mark_did_title,
    win_buffer: 8,
    win_old_cursor: 168,
    win_old_visual: 180,
    win_topfill: 372,
    buf_qf: 10168,
    buf_wininfo_len: 288,
    buf_wininfo_data: 304,
    info_mark: 8,
    tab_next: 8,
    tag_pos: 8,
    ex_arg: 0,
    ex_force: 76,
    directory: reovim_mark_directory,
    shorten: reovim_mark_shorten,
    row: reovim_mark_row,
    ui_error: reovim_mark_ui_error,
    qf_adjust: reovim_mark_qf,
};

macro_rules! c_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `mark.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target($($arg,)* &raw const reovim_mark_host) }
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
c_entry!("cleanup_jumplist", entry_cleanup_jumplist, reovim_cleanup_jumplist, (wp: *mut c_void, loadfiles: bool) -> ());
c_entry!("copy_jumplist", entry_copy_jumplist, reovim_copy_jumplist, (from: *mut c_void, to: *mut c_void) -> ());
c_entry!("mark_jumplist_iter", entry_mark_jumplist_iter, reovim_mark_jumplist_iter, (iter: *const c_void, win: *mut c_void, fm: *mut ExtendedMark) -> *const c_void);
c_entry!("mark_global_iter", entry_mark_global_iter, reovim_mark_global_iter, (iter: *const c_void, name: *mut i8, fm: *mut ExtendedMark) -> *const c_void);
c_entry!("mark_buffer_iter", entry_mark_buffer_iter, reovim_mark_buffer_iter, (iter: *const c_void, buf: *mut c_void, name: *mut i8, fm: *mut Mark) -> *const c_void);
c_entry!("mark_set_global", entry_mark_set_global, reovim_mark_set_global, (name: i8, fm: ExtendedMark, update: bool) -> bool);
c_entry!("mark_set_local", entry_mark_set_local, reovim_mark_set_local, (name: i8, buf: *mut c_void, fm: Mark, update: bool) -> bool);
c_entry!("free_jumplist", entry_free_jumplist, reovim_free_jumplist, (wp: *mut c_void) -> ());
c_entry!("set_last_cursor", entry_set_last_cursor, reovim_set_last_cursor, (win: *mut c_void) -> ());
c_entry!("free_all_marks", entry_free_all_marks, reovim_free_all_marks, () -> ());
c_entry!("mark_mb_adjustpos", entry_mark_mb_adjustpos, reovim_mark_mb_adjustpos, (buf: *mut c_void, lp: *mut Position) -> ());
c_entry!("get_buf_local_marks", entry_get_buf_local_marks, reovim_get_buf_local_marks, (buf: *mut c_void, l: *mut List) -> ());
c_entry!("get_raw_global_mark", entry_get_raw_global_mark, reovim_get_raw_global_mark, (name: i8) -> ExtendedMark);
c_entry!("get_global_marks", entry_get_global_marks, reovim_get_global_marks, (l: *mut List) -> ());
