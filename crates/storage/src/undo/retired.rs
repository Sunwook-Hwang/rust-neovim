//! L2 bridge for `reovim-storage::undo` submodules (delegates to L2/Track C upcalls).
#![allow(non_upper_case_globals, non_snake_case)]

use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};

pub(super) use crate::change::{
    notify::reovim_change_warning as change_warning,
    reovim_change_format_differs as change_format_differs,
    reovim_change_unchanged as change_unchanged,
    views::{reovim_change_bytes as change_bytes, reovim_change_lines as change_lines},
};

static U_NEWCOUNT: AtomicI32 = AtomicI32::new(0);
static U_OLDCOUNT: AtomicI32 = AtomicI32::new(0);
static UNDO_UNDOES: AtomicBool = AtomicBool::new(false);
static LASTMARK: AtomicI32 = AtomicI32::new(0);

#[inline(always)]
pub(super) fn get_u_newcount() -> i32 {
    U_NEWCOUNT.load(Ordering::Relaxed)
}
#[inline(always)]
pub(super) fn set_u_newcount(v: i32) {
    U_NEWCOUNT.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(super) fn add_u_newcount(delta: i32) {
    U_NEWCOUNT.fetch_add(delta, Ordering::Relaxed);
}
#[inline(always)]
pub(super) fn get_u_oldcount() -> i32 {
    U_OLDCOUNT.load(Ordering::Relaxed)
}
#[inline(always)]
pub(super) fn set_u_oldcount(v: i32) {
    U_OLDCOUNT.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(super) fn add_u_oldcount(delta: i32) {
    U_OLDCOUNT.fetch_add(delta, Ordering::Relaxed);
}
#[inline(always)]
pub(super) fn get_undo_undoes() -> bool {
    UNDO_UNDOES.load(Ordering::Relaxed)
}
#[inline(always)]
pub(super) fn set_undo_undoes(v: bool) {
    UNDO_UNDOES.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(super) fn get_lastmark() -> i32 {
    LASTMARK.load(Ordering::Relaxed)
}
#[inline(always)]
pub(super) fn next_lastmark() -> i32 {
    LASTMARK.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

pub(super) const FDO_FLAG_UNDO: u32 = 512;
pub(super) const IOSIZE: usize = 1025;
pub(super) const READ_FLAGS: i32 = 0;
#[cfg(target_os = "macos")]
pub(super) const WRITE_FLAGS: i32 = 0x200 | 0x1 | 0x800 | 0x100;
#[cfg(target_os = "linux")]
pub(super) const WRITE_FLAGS: i32 = 0o100 | 0o1 | 0o200 | 0o100000;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "linux")))]
pub(super) const WRITE_FLAGS: i32 = 0o100 | 0o1 | 0o200 | 0o400000;
#[cfg(windows)]
pub(super) const WRITE_FLAGS: i32 = 0x100 | 0x1 | 0x400;

pub(super) use crate::change::notify::reovim_change_modified as changed;
pub(super) use crate::fileio_stdio::reovim_fileio_read_number as read_number_stream;
pub(super) use crate::filesystem_descriptors::{
    reovim_os_fopen as os_fopen, reovim_os_open as os_open,
};
pub(super) use crate::undo::file::reovim_undo_corruption as reovim_undo_native_corruption;
pub(super) use crate::upcalls::{
    reovim_upcall_ev_ac_block_autocmds as block_autocmds,
    reovim_upcall_ev_ac_unblock_autocmds as unblock_autocmds,
    reovim_upcall_feat_cmp_text_locked as text_locked,
    reovim_upcall_feat_cmp_text_locked_msg as text_locked_msg,
    reovim_upcall_feat_fold_open_cursor as foldOpenCursor,
    reovim_upcall_l2_mf_os_fsync as os_fsync, reovim_upcall_l2_undo_bt_dontwrite as bt_dontwrite,
    reovim_upcall_l2_undo_messaging as messaging, reovim_upcall_l2_undo_msg_end as msg_end,
    reovim_upcall_l2_undo_msg_ext_set_kind as msg_ext_set_kind,
    reovim_upcall_l2_undo_msg_start as msg_start,
    reovim_upcall_l2_undo_native_calendar as reovim_undo_native_calendar,
    reovim_upcall_l2_undo_native_file_acl as reovim_undo_native_file_acl,
    reovim_upcall_l2_undo_native_file_group as reovim_undo_native_file_group,
    reovim_upcall_l2_undo_native_file_message as reovim_undo_native_file_message,
    reovim_upcall_l2_undo_native_list_message as reovim_undo_native_list_message,
    reovim_upcall_l2_undo_native_make_directory as reovim_undo_native_make_directory,
    reovim_upcall_l2_undo_native_owner_matches as reovim_undo_native_owner_matches,
    reovim_upcall_l2_undo_native_resolve as reovim_undo_native_resolve,
    reovim_upcall_l2_undo_native_summary as reovim_undo_native_summary,
    reovim_upcall_l2_undo_os_getperm as os_getperm, reovim_upcall_l2_undo_os_setperm as os_setperm,
    reovim_upcall_l2_undo_update_tick as update_tick,
    reovim_upcall_l2s_buffer_empty as buffer_empty, reovim_upcall_l2s_buffer_type as buffer_type,
    reovim_upcall_l2s_update_unload as update_unload, reovim_upcall_l3_curwin_ptr as curwin_ptr,
    reovim_upcall_l3_firstbuf_ptr as firstbuf_ptr, reovim_upcall_l3_firstwin_ptr as firstwin_ptr,
    reovim_upcall_l3_os_isdir as os_isdir, reovim_upcall_l3_os_remove as os_remove,
    reovim_upcall_l3_out_msg_putchar as msg_putchar, reovim_upcall_l3_sugcmd_msg_puts as msg_puts,
    reovim_upcall_l3_verbose_enter as verbose_enter,
    reovim_upcall_l3_verbose_leave as verbose_leave,
    reovim_upcall_l4d_em_apply_undo as extmark_apply_undo,
    reovim_upcall_l5c_check_cursor_col as check_cursor_col,
    reovim_upcall_l5c_check_cursor_lnum as check_cursor_lnum,
    reovim_upcall_l5c_check_pos as check_pos, reovim_upcall_l5i_edit_beginline as beginline,
    reovim_upcall_l5i_os_fast_breakcheck as fast_breakcheck,
    reovim_upcall_l6s_redraw_winline as redrawWinline,
};
pub(super) use reovim_base::libc_ext::{close, fclose, fdopen, fflush, fread, fwrite, getc};
pub(super) use reovim_base::text::copy_option_part_cstr as copy_option_part;
pub(super) use reovim_base::upcalls::os_time_secs as os_time;

fn format_into_cstr_buf(out: &mut [u8], args: core::fmt::Arguments<'_>) {
    if out.is_empty() {
        return;
    }
    let cap = out.len() - 1;
    let mut cursor = std::io::Cursor::new(&mut out[..cap]);
    let _ = std::io::Write::write_fmt(&mut cursor, args);
    let pos = (cursor.position() as usize).min(cap);
    out[pos] = 0;
}

pub(super) unsafe fn reovim_undo_native_seconds(out: *mut u8, capacity: usize, seconds: i64) {
    if capacity == 0 {
        return;
    }
    // SAFETY: Caller passes writable `out[..capacity]`.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    if seconds as u32 == 1 {
        format_into_cstr_buf(dst, format_args!("{seconds} second ago"));
    } else {
        format_into_cstr_buf(dst, format_args!("{seconds} seconds ago"));
    }
}

pub(super) unsafe fn reovim_undo_native_leaf_prefix(
    out: *mut u8,
    capacity: usize,
    sequence: i32,
    changes: i32,
) {
    if capacity == 0 {
        return;
    }
    // SAFETY: Caller passes writable `out[..capacity]`.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    format_into_cstr_buf(dst, format_args!("{sequence:6} {changes:7}  "));
}

pub(super) unsafe fn reovim_undo_native_leaf_saved(out: *mut u8, capacity: usize, saved: i32) {
    if capacity == 0 {
        return;
    }
    // SAFETY: Caller passes writable NUL-terminated `out[..capacity]`.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    let used = dst.iter().position(|&b| b == 0).unwrap_or(capacity - 1);
    format_into_cstr_buf(&mut dst[used..], format_args!("  {saved:3}"));
}

/// Global pointers:
/// 0=p_ul, 1=no_u_sync, 2=sandbox, 3=textlock, 4=p_verbose, 5=p_udir,
/// 6=p_fs, 7=p_cpo, 8=KeyTyped, 9=IObuff, 10=global_busy, 11=fdo_flags,
/// 12=VIsual_active, 13=VIsual
#[inline]
pub(super) unsafe fn global_ptr<T>(which: i32) -> *mut T {
    // SAFETY: `reovim_upcall_l2_undo_global_ptr` returns a valid static global pointer.
    unsafe { crate::upcalls::reovim_upcall_l2_undo_global_ptr(which).cast() }
}

pub(super) fn undo_error_msg(id: i32) -> Option<(&'static [u8], bool)> {
    match id {
        0 => Some((b"E21: Cannot make changes, 'modifiable' is off", false)),
        1 => Some((b"E48: Not allowed in sandbox", false)),
        2 => Some((b"E565: Not allowed to change text or change window", false)),
        3 => Some((b"E439: Undo list corrupt", true)),
        4 => Some((b"E440: Undo line missing", true)),
        5 => Some((b"E881: Line count changed unexpectedly", false)),
        _ => None,
    }
}
