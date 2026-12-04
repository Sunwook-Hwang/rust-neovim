//! Thin facade re-exporting L2 `reovim_storage::undo` and keeping core-side `retired` + `metadata` VimL helpers.
pub use reovim_storage::undo::*;
pub mod retired;

pub mod metadata {
    use super::{
        B_U_CURHEAD, B_U_NEWHEAD, B_U_OLDHEAD, B_U_SAVE_NR_CUR, B_U_SAVE_NR_LAST, B_U_SYNCED,
        Header, UndoHost, retired,
    };
    use crate::{
        allocation,
        value::{self, Dict, List, Value, ValueHost},
    };
    use core::{ffi::c_void, ptr};
    pub use reovim_storage::undo::metadata::{file_name, has_undofile, reovim_undo_hash};

    #[inline]
    unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
        unsafe { b.cast::<u8>().add(o).cast() }
    }
    #[inline]
    unsafe fn current(h: &UndoHost) -> *mut c_void {
        unsafe { *(*h.memline()).current() }
    }

    unsafe fn number(d: *mut Dict, key: &[u8], n: i64) {
        unsafe {
            let vh: *const ValueHost = (&raw const retired::reovim_value_host).cast();
            value::reovim_tv_dict_add_nr(vh, d, key.as_ptr(), key.len(), n);
        }
    }
    /// # Safety
    /// Header tree and buffer are live for Native allocation callbacks.
    unsafe fn eval_tree(b: *mut c_void, mut header: *const Header) -> *mut List {
        unsafe {
            let vh: *const ValueHost = (&raw const retired::reovim_value_host).cast();
            let list = value::reovim_tv_list_alloc(vh, -3);
            while !header.is_null() {
                let d = value::reovim_tv_dict_alloc(vh);
                number(d, b"seq", i64::from((*header).sequence));
                number(d, b"time", (*header).time);
                if header == (*field::<*mut Header>(b, B_U_NEWHEAD)).cast_const() {
                    number(d, b"newhead", 1);
                }
                if header == (*field::<*mut Header>(b, B_U_CURHEAD)).cast_const() {
                    number(d, b"curhead", 1);
                }
                if (*header).save_number > 0 {
                    number(d, b"save", i64::from((*header).save_number));
                }
                if !(*header).alternate.pointer.is_null() {
                    let alt = eval_tree(b, (*header).alternate.pointer);
                    value::reovim_tv_dict_add_list(vh, d, b"alt".as_ptr(), 3, alt);
                }
                value::reovim_tv_list_append_dict(vh, list, d);
                header = (*header).previous.pointer;
            }
            list
        }
    }
    /// # Safety
    /// Values follow the evaluator argument/result contract.
    pub unsafe fn file_result(args: *mut Value, result: *mut Value) {
        unsafe {
            (*result).kind = 2;
            let name = retired::reovim_undo_native_metadata_string(args);
            if *name == 0 {
                (*result).data.string = ptr::null_mut();
            } else {
                let full = retired::FullName_save(name, true);
                if !full.is_null() {
                    (*result).data.string = file_name(full, false);
                }
                allocation::reovim_xfree(
                    full.cast(),
                    retired::reovim_storage_undo_host.allocation(),
                );
            }
        }
    }
    /// # Safety
    /// Values follow the evaluator contract and host describes live buffers.
    pub unsafe fn tree_result(args: *mut Value, result: *mut Value) {
        unsafe {
            let u = &retired::reovim_storage_undo_host;
            let vh: *const ValueHost = (&raw const retired::reovim_value_host).cast();
            value::reovim_tv_dict_alloc_ret(vh, result);
            let b = if (*args).kind == 0 {
                current(u)
            } else {
                retired::get_buf_arg(args)
            };
            if b.is_null() {
                return;
            }
            let d = (*result).data.dict;
            number(d, b"synced", i64::from(*field::<bool>(b, B_U_SYNCED)));
            number(
                d,
                b"seq_last",
                i64::from(*field::<i32>(b, retired::B_U_SEQ_LAST)),
            );
            number(
                d,
                b"save_last",
                i64::from(*field::<i32>(b, B_U_SAVE_NR_LAST)),
            );
            number(
                d,
                b"seq_cur",
                i64::from(*field::<i32>(b, retired::B_U_SEQ_CUR)),
            );
            number(d, b"time_cur", *field::<i64>(b, retired::B_U_TIME_CUR));
            number(d, b"save_cur", i64::from(*field::<i32>(b, B_U_SAVE_NR_CUR)));
            let tree = eval_tree(b, *field::<*mut Header>(b, B_U_OLDHEAD));
            value::reovim_tv_dict_add_list(vh, d, b"entries".as_ptr(), 7, tree);
        }
    }
}
