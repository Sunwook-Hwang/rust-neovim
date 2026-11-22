//! Native ABI entry adapters; internal controllers call Rust directly.
use super::*;
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_move_region(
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
    host: *const Host,
) {
    unsafe {
        extmark_move_region(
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_splice_cols(
    buf: *mut c_void,
    start_row: i32,
    start_col: i32,
    old_col: i32,
    new_col: i32,
    undo: i32,
    host: *const Host,
) {
    unsafe { extmark_splice_cols(buf, start_row, start_col, old_col, new_col, undo, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_splice_impl(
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
    host: *const Host,
) {
    unsafe {
        extmark_splice_impl(
            buf, start_row, start_col, start_byte, old_row, old_col, old_byte, new_row, new_col,
            new_byte, undo, &*host,
        )
    }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_splice(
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
    host: *const Host,
) {
    unsafe {
        extmark_splice(
            buf, start_row, start_col, old_row, old_col, old_byte, new_row, new_col, new_byte,
            undo, &*host,
        )
    }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_adjust(
    buf: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
    undo: i32,
    host: *const Host,
) {
    unsafe { extmark_adjust(buf, line1, line2, amount, amount_after, undo, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_apply_undo(
    undo_info: UndoObject,
    undo: bool,
    host: *const Host,
) {
    unsafe { extmark_apply_undo(undo_info, undo, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_splice_delete(
    buf: *mut c_void,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
    uvp: *mut NativeVec<UndoObject>,
    only_copy: bool,
    op: i32,
    host: *const Host,
) {
    unsafe { extmark_splice_delete(buf, l_row, l_col, u_row, u_col, uvp, only_copy, op, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_free_all(buf: *mut c_void, host: *const Host) {
    unsafe { extmark_free_all(buf, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_from_id(
    buf: *mut c_void,
    ns_id: u32,
    id: u32,
    host: *const Host,
) -> Pair {
    unsafe { extmark_from_id(buf, ns_id, id, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_push_mark(
    array: *mut NativeVec<Pair>,
    ns_id: u32,
    type_filter: i32,
    mark: Pair,
    host: *const Host,
) {
    unsafe { push_mark(array, ns_id, type_filter, mark, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_get(
    buf: *mut c_void,
    ns_id: u32,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
    amount: i64,
    type_filter: i32,
    overlap: bool,
    host: *const Host,
) -> NativeVec<Pair> {
    unsafe {
        extmark_get(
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_clear(
    buf: *mut c_void,
    ns_id: u32,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
    host: *const Host,
) -> bool {
    unsafe { extmark_clear(buf, ns_id, l_row, l_col, u_row, u_col, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_del(
    buf: *mut c_void,
    itr: *mut Iter,
    key: Key,
    restore: bool,
    host: *const Host,
) {
    unsafe { extmark_del(buf, itr, key, restore, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_del_id(
    buf: *mut c_void,
    ns_id: u32,
    id: u32,
    host: *const Host,
) -> bool {
    unsafe { extmark_del_id(buf, ns_id, id, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_setraw(
    buf: *mut c_void,
    mark: u64,
    row: i32,
    col: i32,
    invalid: bool,
    host: *const Host,
) {
    unsafe { extmark_setraw(buf, mark, row, col, invalid, &*host) }
}
/// # Safety
/// Arguments obey the original Native extmark contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_em_extmark_set(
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
    host: *const Host,
) {
    unsafe {
        extmark_set(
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
            &*host,
        )
    }
}
