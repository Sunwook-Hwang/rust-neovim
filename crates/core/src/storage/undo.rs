//! Thin facade re-exporting L2 `reovim_storage::undo` and keeping core-side `retired` + `metadata` VimL helpers.
pub use reovim_storage::undo::*;
pub mod retired;

pub mod metadata {
    use super::{Header, retired};
    use crate::{
        allocation,
        value::{self, Dict, List, Value},
    };
    use core::{ffi::c_void, ptr};
    use reovim_base::typed_refs::{LiveBuffer, buf};
    pub use reovim_storage::undo::metadata::{file_name, has_undofile, reovim_undo_hash};

    #[inline]
    unsafe fn current() -> *mut c_void {
        // SAFETY: Called on the editor main thread while `curbuf` is valid.
        unsafe { *crate::storage::memline::current() }
    }

    unsafe fn number(d: *mut Dict, key: &[u8], n: i64) {
        // SAFETY: Caller passes a valid `Dict*` and key bytes.
        unsafe {
            value::reovim_tv_dict_add_nr(d, key.as_ptr(), key.len(), n);
        }
    }
    /// # Safety
    /// Header tree and buffer are live for Native allocation callbacks.
    unsafe fn eval_tree(b: *mut c_void, mut header: *const Header) -> *mut List {
        // SAFETY: Caller passes a live `buf_T*` and undo header chain on the main thread.
        unsafe {
            let live_b = LiveBuffer::from_raw(b);
            let newhead = live_b.map_or(ptr::null(), |lb| {
                lb.read(buf::U_NEWHEAD).cast::<Header>().cast_const()
            });
            let curhead = live_b.map_or(ptr::null(), |lb| {
                lb.read(buf::U_CURHEAD).cast::<Header>().cast_const()
            });
            let list = value::reovim_tv_list_alloc(-3);
            while !header.is_null() {
                let d = value::reovim_tv_dict_alloc();
                number(d, b"seq", i64::from((*header).sequence));
                number(d, b"time", (*header).time);
                if header == newhead {
                    number(d, b"newhead", 1);
                }
                if header == curhead {
                    number(d, b"curhead", 1);
                }
                if (*header).save_number > 0 {
                    number(d, b"save", i64::from((*header).save_number));
                }
                if !(*header).alternate.pointer.is_null() {
                    let alt = eval_tree(b, (*header).alternate.pointer);
                    value::reovim_tv_dict_add_list(d, b"alt".as_ptr(), 3, alt);
                }
                value::reovim_tv_list_append_dict(list, d);
                header = (*header).previous.pointer;
            }
            list
        }
    }
    /// # Safety
    /// Values follow the evaluator argument/result contract.
    pub unsafe fn file_result(args: *mut Value, result: *mut Value) {
        // SAFETY: Caller passes valid VimL `args` and writable `result`.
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
                allocation::reovim_xfree(full.cast());
            }
        }
    }
    /// # Safety
    /// Values follow the evaluator contract and host describes live buffers.
    pub unsafe fn tree_result(args: *mut Value, result: *mut Value) {
        // SAFETY: Caller passes valid VimL `args` and writable `result` on the main thread.
        unsafe {
            value::reovim_tv_dict_alloc_ret(result);
            let b = if (*args).kind == 0 {
                current()
            } else {
                retired::get_buf_arg(args)
            };
            let Some(live_b) = LiveBuffer::from_raw(b) else {
                return;
            };
            let d = (*result).data.dict;
            number(d, b"synced", i64::from(live_b.read(buf::UNDO_SYNCED)));
            number(d, b"seq_last", i64::from(live_b.read(buf::U_SEQ_LAST)));
            number(d, b"save_last", i64::from(live_b.read(buf::U_SAVE_NR_LAST)));
            number(d, b"seq_cur", i64::from(live_b.read(buf::U_SEQ_CUR)));
            number(d, b"time_cur", live_b.read(buf::U_TIME_CUR));
            number(d, b"save_cur", i64::from(live_b.read(buf::U_SAVE_NR_CUR)));
            let tree = eval_tree(b, live_b.read(buf::U_OLDHEAD).cast::<Header>());
            value::reovim_tv_dict_add_list(d, b"entries".as_ptr(), 7, tree);
        }
    }
}
