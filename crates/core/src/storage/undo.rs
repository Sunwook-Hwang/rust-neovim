//! Thin facade re-exporting L2 `reovim_storage::undo` and keeping core-side `retired` + `metadata` VimL helpers.
pub use reovim_storage::undo::*;
pub mod retired;

pub mod metadata {
    use super::{Header, retired};
    use crate::{
        allocation,
        value::{self, Dict, List, Value},
    };
    use core::ptr;
    use reovim_base::typed_refs::{LiveBuffer, buf};
    pub use reovim_storage::undo::metadata::{file_name, has_undofile, reovim_undo_hash};

    fn number(d: &mut Dict, key: &[u8], n: i64) {
        // SAFETY: `d` is a valid mutable `Dict` and `key` is a valid byte slice.
        unsafe {
            value::reovim_tv_dict_add_nr(d, key.as_ptr(), key.len(), n);
        }
    }

    fn eval_tree(live_b: LiveBuffer<'_>, mut header: Option<&Header>) -> *mut List {
        let newhead = live_b.read(buf::U_NEWHEAD).cast::<Header>().cast_const();
        let curhead = live_b.read(buf::U_CURHEAD).cast::<Header>().cast_const();
        // SAFETY: `live_b` is a live `buf_T` whose undo header chain is valid on the main thread.
        unsafe {
            let list = value::reovim_tv_list_alloc(-3);
            while let Some(h) = header {
                let d = value::reovim_tv_dict_alloc();
                number(&mut *d, b"seq", i64::from(h.sequence));
                number(&mut *d, b"time", h.time);
                if core::ptr::eq(h, newhead) {
                    number(&mut *d, b"newhead", 1);
                }
                if core::ptr::eq(h, curhead) {
                    number(&mut *d, b"curhead", 1);
                }
                if h.save_number > 0 {
                    number(&mut *d, b"save", i64::from(h.save_number));
                }
                if let Some(alt_hdr) = h.alternate.pointer.as_ref() {
                    let alt = eval_tree(live_b, Some(alt_hdr));
                    value::reovim_tv_dict_add_list(d, b"alt".as_ptr(), 3, alt);
                }
                value::reovim_tv_list_append_dict(list, d);
                header = h.previous.pointer.as_ref();
            }
            list
        }
    }

    pub fn file_result(args: &Value, result: &mut Value) {
        result.kind = 2;
        // SAFETY: `args` follows the VimL evaluator argument contract on the main thread.
        unsafe {
            let name = crate::value::control::reovim_value_get_string(
                core::ptr::from_ref(args).cast_mut(),
            );
            if *name == 0 {
                result.data.string = ptr::null_mut();
            } else {
                let full = retired::FullName_save(name, true);
                if !full.is_null() {
                    result.data.string = file_name(core::ffi::CStr::from_ptr(full.cast()), false)
                        .map_or(ptr::null_mut(), |file| {
                            allocation::reovim_xstrdup(file.as_ptr().cast())
                        });
                }
                allocation::reovim_xfree(full.cast());
            }
        }
    }

    pub fn tree_result(args: &Value, result: &mut Value) {
        // SAFETY: `args` and `result` follow the VimL evaluator contract on the main thread.
        unsafe {
            value::reovim_tv_dict_alloc_ret(result);
            let live_b = if args.kind == 0 {
                crate::value::window::host::curbuf_live()
            } else {
                LiveBuffer::from_raw(retired::get_buf_arg(core::ptr::from_ref(args).cast_mut()))
            };
            let Some(live_b) = live_b else {
                return;
            };
            let d = result.data.dict;
            number(&mut *d, b"synced", i64::from(live_b.read(buf::UNDO_SYNCED)));
            number(
                &mut *d,
                b"seq_last",
                i64::from(live_b.read(buf::U_SEQ_LAST)),
            );
            number(
                &mut *d,
                b"save_last",
                i64::from(live_b.read(buf::U_SAVE_NR_LAST)),
            );
            number(&mut *d, b"seq_cur", i64::from(live_b.read(buf::U_SEQ_CUR)));
            number(&mut *d, b"time_cur", live_b.read(buf::U_TIME_CUR));
            number(
                &mut *d,
                b"save_cur",
                i64::from(live_b.read(buf::U_SAVE_NR_CUR)),
            );
            let tree = eval_tree(
                live_b,
                live_b.read(buf::U_OLDHEAD).cast::<Header>().as_ref(),
            );
            value::reovim_tv_dict_add_list(d, b"entries".as_ptr(), 7, tree);
        }
    }
}
