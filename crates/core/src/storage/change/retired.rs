//! Retired `change.c` (REOVIM_RUST_CORE): its C entry points, the five storage
//! change host tables and the `static` callbacks those tables named now live here.
//! Every scalar is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/storage_retired_change_verify.py`).
use super::{leader, notify, open, views};
use core::{ffi::c_void, slice::from_raw_parts};
use reovim_base::{cstr_arg::CStrArg, typed_refs::LiveBuffer};

pub(super) use crate::message::{
    msg_delay, msg_puts_hl_bytes, reovim_msg_clr_eos as msg_clr_eos,
    reovim_msg_source as msg_source, reovim_wait_return as wait_return,
};
pub use crate::message::{
    reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_start as msg_start,
};
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_lisp_indent as get_lisp_indent;

pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_text as set_vim_var_text;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_fixthisline as fixthisline;
pub(super) use crate::value::mbyte::retired::mb_adjust_cursor;

// Values of the C enums/macros the ported callbacks used.
pub(super) const HLF_W: i32 = 26;
pub(super) const VV_WARNINGMSG: i32 = 4;
pub(super) const K_MT_META_INLINE: usize = 0;
pub(super) const K_MT_META_LINES: usize = 1;

#[inline]
fn marktree_meta_slot(kind: i32) -> usize {
    if kind == 0 {
        K_MT_META_LINES
    } else {
        K_MT_META_INLINE
    }
}

/// `buf_meta_total(buf, kind == 0 ? kMTMetaLines : kMTMetaInline)`.
pub extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
    LiveBuffer::find(buffer).map_or(0, |b| b.extmark_meta()[marktree_meta_slot(kind)])
}
#[inline]
fn curbuf_ptr() -> *mut c_void {
    crate::value::window::host::curbuf_live().map_or(core::ptr::null_mut(), LiveBuffer::as_ptr)
}

pub(super) fn readonly_warning() {
    // `_()` is the identity: the build has no working libintl.
    const WARNING: &core::ffi::CStr = c"W10: Warning: Changing a readonly file";
    msg_source(HLF_W);
    msg_ext_set_kind(reovim_base::message_kind::MessageKind::Wmsg);
    msg_puts_hl_bytes(WARNING.to_bytes(), HLF_W, true);
    set_vim_var_text(VV_WARNINGMSG, Some(WARNING.to_bytes()));
}
pub(super) fn open_lisp_indent() {
    extern "C" fn lisp_indent_cb() -> i32 {
        get_lisp_indent()
    }
    fixthisline(lisp_indent_cb);
}

// C entry points of the retired `change.c`, calling the Rust kernels directly.
macro_rules! safe_entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*)$(-> $ret:ty)?, $body:expr) => {
        /// Retains the C entry point of the retired `change.c`.
        #[unsafe(export_name = $c)]
        pub extern "C-unwind" fn $name($($arg: $ty),*)$(-> $ret)? {
            $body
        }
    };
}
safe_entry!("change_warning",change_warning,(buf:*mut c_void,col:i32),notify::reovim_change_warning(buf,col));
safe_entry!("changed",changed,(buf:*mut c_void),notify::reovim_change_modified(buf));
safe_entry!("changed_internal",changed_internal,(buf:*mut c_void),super::reovim_change_internal(buf));
safe_entry!("changed_lines_invalidate_buf",changed_lines_invalidate_buf,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32),if let Some(buf)=LiveBuffer::find(buf) { views::invalidate_buffer(buf,lnum,col,lnume,xtra); });
safe_entry!("changed_bytes",changed_bytes,(lnum:i32,col:i32),views::changed_bytes(reovim_base::live_state::CurrentView::get(), lnum,col));
safe_entry!("inserted_bytes",inserted_bytes,(lnum:i32,start_col:i32,old_col:i32,new_col:i32),super::inserted_bytes(lnum,start_col,old_col,new_col));
safe_entry!("appended_lines_buf",appended_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_appended(buf,lnum,count));
safe_entry!("appended_lines",appended_lines,(lnum:i32,count:i32),super::reovim_change_appended(curbuf_ptr(),lnum,count));
safe_entry!("appended_lines_mark",appended_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,false));
safe_entry!("deleted_lines_buf",deleted_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_deleted(buf,lnum,count));
safe_entry!("deleted_lines",deleted_lines,(lnum:i32,count:i32),super::reovim_change_deleted(curbuf_ptr(),lnum,count));
safe_entry!("deleted_lines_mark",deleted_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,true));
safe_entry!("changed_lines_redraw_buf",changed_lines_redraw_buf,(buf:*mut c_void,lnum:i32,lnume:i32,xtra:i32),views::reovim_change_redraw_range(buf,lnum,lnume,xtra));
safe_entry!("changed_lines",changed_lines,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32,do_buf_event:bool),views::reovim_change_lines(buf,lnum,col,lnume,xtra,do_buf_event));
safe_entry!("save_file_ff",save_file_ff,(buf:*mut c_void),if let Some(mut buffer)=reovim_base::typed_refs::LiveBufferMut::find(buf){super::change_save_format(&mut buffer)});
safe_entry!("file_ff_differs",file_ff_differs,(buf:*mut c_void,ignore_empty:bool)->bool,super::reovim_change_format_differs(buf,ignore_empty));
safe_entry!("ins_bytes",ins_bytes,(p:CStrArg<'_>),super::insert_bytes(p.text().to_bytes()));
/// C entry point for `ins_bytes_len`.
///
/// # Safety
/// `p` is valid for reads of `len` bytes.
#[unsafe(export_name = "ins_bytes_len")]
pub unsafe extern "C-unwind" fn ins_bytes_len(p: *mut u8, len: usize) {
    // SAFETY: Caller passes a readable byte buffer of length `len`.
    let bytes = unsafe { from_raw_parts(p, len) };
    super::insert_bytes(bytes);
}
safe_entry!("ins_char",ins_char,(c:i32),super::insert_char(c));
/// C entry point for `ins_char_bytes`.
///
/// # Safety
/// `buf` is valid for reads of `charlen` bytes.
#[unsafe(export_name = "ins_char_bytes")]
pub unsafe extern "C-unwind" fn ins_char_bytes(buf: *mut u8, charlen: usize) {
    // SAFETY: Caller passes a readable byte buffer of length `charlen`.
    let bytes = unsafe { from_raw_parts(buf, charlen) };
    super::insert_char_bytes(bytes);
}
/// C entry point for `ins_str`.
///
/// # Safety
/// `s` is valid for reads of `slen` bytes.
#[unsafe(export_name = "ins_str")]
pub unsafe extern "C-unwind" fn ins_str(s: *mut u8, slen: usize) {
    // SAFETY: Caller passes a readable byte buffer of length `slen`.
    let bytes = unsafe { from_raw_parts(s, slen) };
    super::insert_text(bytes);
}
safe_entry!("del_char",del_char,(fixpos:bool)->i32,i32::from(super::delete_character(fixpos)));
safe_entry!("del_chars",del_chars,(count:i32,fixpos:i32)->i32,i32::from(super::delete_characters(count,fixpos!=0)));
safe_entry!("del_bytes",del_bytes,(count:i32,fixpos_arg:bool,use_delcombine:bool)->i32,i32::from(super::delete_bytes(count,fixpos_arg,use_delcombine)));
safe_entry!("open_line",open_line,(dir:i32,flags:i32,second_line_indent:i32,did_do_comment:Option<&mut bool>)->bool,open::open_line(dir,flags,second_line_indent,did_do_comment));
safe_entry!("truncate_line",truncate_line,(fixpos:i32),super::truncate_line(fixpos!=0));
safe_entry!("del_lines",del_lines,(nlines:i32,undo:bool),super::delete_lines(nlines,undo));
safe_entry!("get_leader_len",get_leader_len,(line:CStrArg<'_>,flags:Option<&mut *mut u8>,backward:bool,include_space:bool)->i32,leader::reovim_change_leader_length(line,flags,backward,include_space));
safe_entry!("get_last_leader_offset",get_last_leader_offset,(line:CStrArg<'_>,flags:Option<&mut *mut u8>)->i32,leader::reovim_change_last_leader(line,flags));

pub(crate) mod l2_upcall_exports {
    use super::*;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_l2_chg_buffer_increment_tick")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_buffer_increment_tick(buf: *mut c_void) {
        crate::storage::buffer::reovim_buffer_increment_tick(buf);
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_update_changes")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_update_changes(
        buf: *mut c_void,
        lnum: i32,
        added: i64,
        removed: i64,
    ) {
        crate::storage::updates::reovim_update_changes(buf, lnum, added, removed);
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_window_redraw_line")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_window_redraw_line(buf: *mut c_void, lnum: i32) {
        if let Some(win) = reovim_base::typed_refs::LiveWindow::find(buf) {
            crate::value::window::eval_retired::reovim_window_redraw_line(win, lnum);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_msg_clr_eos")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_msg_clr_eos() {
        msg_clr_eos()
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_msg_delay")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_msg_delay(ms: u64, ignore_input: bool) {
        msg_delay(ms, ignore_input)
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_wait_return")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_wait_return(redraw: i32) {
        wait_return(redraw)
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_readonly_warning")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_readonly_warning() {
        readonly_warning()
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_open_lisp_indent")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_open_lisp_indent() {
        open_lisp_indent()
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_mb_adjust_cursor")]
    pub extern "C-unwind" fn reovim_upcall_l2_chg_mb_adjust_cursor() {
        mb_adjust_cursor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marktree_meta_slot_and_invalid_count_formatting() {
        assert_eq!(marktree_meta_slot(0), K_MT_META_LINES);
        assert_eq!(marktree_meta_slot(1), K_MT_META_INLINE);
        assert_eq!(marktree_meta_slot(-1), K_MT_META_INLINE);
    }
}
