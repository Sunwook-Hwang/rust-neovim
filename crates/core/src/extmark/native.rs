//! `extmark.c` is not compiled under REOVIM_RUST_CORE: its C entry points and the
//! `reovim_extmark_host` table live here and call the Rust controllers directly.
//!
//! Non-pointer Host values are the C expressions of the retired initializer, written as
//! numbers with the expression in a comment; `tests/deco_retired_extmark_provider_verify.py`
//! checks every field against the C headers.
use super::*;
use crate::decoration_provider::{
    SyncWrap, curbuf, curbuf_splice_pending, reovim_decoration_host,
    reovim_decoration_lifecycle_host, reovim_marktree_host,
};
use crate::storage::{
    memline::native::REOVIM_MEMLINE_HOST, undo::retired::reovim_storage_undo_host,
    updates::reovim_storage_update_host,
};

#[unsafe(export_name = "reovim_extmark_host")]
pub static REOVIM_EXTMARK_HOST: SyncWrap<Host> = SyncWrap(Host {
    tree: (&raw const reovim_marktree_host).cast(),
    decoration: (&raw const reovim_decoration_host).cast(),
    memline: &raw const REOVIM_MEMLINE_HOST.0,
    undo: &raw const reovim_storage_undo_host,
    current: &raw mut curbuf,
    splice_pending: (&raw const curbuf_splice_pending).cast(),
    // offsetof(buf_T, b_extmark_ns)
    namespace: 12600,
    // sizeof(((buf_T *)0)->b_signcols.count) / sizeof(int)
    sign_count_len: 9,
    lifecycle: (&raw const reovim_decoration_lifecycle_host).cast(),
    updates: &raw const reovim_storage_update_host,
});
const H: *const Host = &raw const REOVIM_EXTMARK_HOST.0;

/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_set(
    buf: *mut c_void,
    ns_id: u32,
    idp: *mut u32,
    row: i32,
    col: i32,
    end_row: i32,
    end_col: i32,
    decor: InlineDecoration,
    decor_flags: u16,
    right_gravity: bool,
    end_right_gravity: bool,
    no_undo: bool,
    invalidate: bool,
    err: *mut c_void,
) {
    unsafe {
        super::extmark_set(
            buf,
            ns_id,
            idp,
            row,
            col,
            end_row,
            end_col,
            decor,
            decor_flags,
            right_gravity,
            end_right_gravity,
            no_undo,
            invalidate,
            err,
            &*H,
        )
    }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_del_id(buf: *mut c_void, ns_id: u32, id: u32) -> bool {
    unsafe { super::extmark_del_id(buf, ns_id, id, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_del(buf: *mut c_void, itr: *mut Iter, key: Key, restore: bool) {
    unsafe { super::extmark_del(buf, itr, key, restore, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_clear(
    buf: *mut c_void,
    ns_id: u32,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
) -> bool {
    unsafe { super::extmark_clear(buf, ns_id, l_row, l_col, u_row, u_col, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_get(
    buf: *mut c_void,
    ns_id: u32,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
    amount: i64,
    type_filter: i32,
    overlap: bool,
) -> NativeVec<Pair> {
    unsafe {
        super::extmark_get(
            buf,
            ns_id,
            l_row,
            l_col,
            u_row,
            u_col,
            amount,
            type_filter,
            overlap,
            false,
            &*H,
        )
    }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_from_id(buf: *mut c_void, ns_id: u32, id: u32) -> Pair {
    unsafe { super::extmark_from_id(buf, ns_id, id, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_free_all(buf: *mut c_void) {
    unsafe { super::extmark_free_all(buf, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_splice_delete(
    buf: *mut c_void,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
    uvp: *mut NativeVec<UndoObject>,
    only_copy: bool,
    op: i32,
) {
    unsafe {
        super::extmark_splice_delete(buf, l_row, l_col, u_row, u_col, uvp, only_copy, op, &*H)
    }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_apply_undo(undo_info: UndoObject, undo: bool) {
    unsafe { super::extmark_apply_undo(undo_info, undo, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_adjust(
    buf: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
    undo: i32,
) {
    unsafe { super::extmark_adjust(buf, line1, line2, amount, amount_after, undo, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_splice(
    buf: *mut c_void,
    start_row: i32,
    start_col: i32,
    old_row: i32,
    old_col: i32,
    old_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    undo: i32,
) {
    unsafe {
        super::extmark_splice(
            buf, start_row, start_col, old_row, old_col, old_byte, new_row, new_col, new_byte,
            undo, &*H,
        )
    }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_splice_impl(
    buf: *mut c_void,
    start_row: i32,
    start_col: i32,
    start_byte: isize,
    old_row: i32,
    old_col: i32,
    old_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    undo: i32,
) {
    unsafe {
        super::extmark_splice_impl(
            buf, start_row, start_col, start_byte, old_row, old_col, old_byte, new_row, new_col,
            new_byte, undo, &*H,
        )
    }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_splice_cols(
    buf: *mut c_void,
    start_row: i32,
    start_col: i32,
    old_col: i32,
    new_col: i32,
    undo: i32,
) {
    unsafe { super::extmark_splice_cols(buf, start_row, start_col, old_col, new_col, undo, &*H) }
}
/// # Safety
/// Same contract as the retired `extmark.c` entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn extmark_move_region(
    buf: *mut c_void,
    start_row: i32,
    start_col: i32,
    start_byte: isize,
    extent_row: i32,
    extent_col: i32,
    extent_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    undo: i32,
) {
    unsafe {
        super::extmark_move_region(
            buf,
            start_row,
            start_col,
            start_byte,
            extent_row,
            extent_col,
            extent_byte,
            new_row,
            new_col,
            new_byte,
            undo,
            &*H,
        )
    }
}
