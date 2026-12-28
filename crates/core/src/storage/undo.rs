//! Thin facade re-exporting L2 `reovim_storage::undo` and keeping core-side `retired` + `metadata` VimL helpers.
pub use reovim_storage::undo::*;
pub mod retired;

pub mod metadata {
    use super::{Steps, retired, with_steps};
    use crate::{
        allocation,
        value::{Dict, List, ListMut, Value},
    };
    use core::ptr;
    use reovim_base::arena::UndoStepId;
    use reovim_base::typed_refs::{LiveBuffer, buf};
    pub use reovim_storage::undo::metadata::{file_name, has_undofile, text_hash};

    /// The steps from `at` on, each with the other steps from the same text.
    fn eval_tree(
        live_b: LiveBuffer<'_>,
        steps: &Steps,
        mut at: Option<UndoStepId>,
    ) -> &'static mut List {
        let [newhead, curhead] = [buf::U_NEWHEAD, buf::U_CURHEAD].map(|head| live_b.read(head));
        let list = List::alloc_new(-3);
        while let Some(h) = steps.get(at) {
            let d = Dict::alloc_new(0);
            d.add_number(b"seq", i64::from(h.sequence));
            d.add_number(b"time", h.time);
            if at == newhead {
                d.add_number(b"newhead", 1);
            }
            if at == curhead {
                d.add_number(b"curhead", 1);
            }
            if h.save_number > 0 {
                d.add_number(b"save", i64::from(h.save_number));
            }
            if h.alternate.is_some() {
                d.add_list(b"alt", eval_tree(live_b, steps, h.alternate));
            }
            list.append_dict(d);
            at = h.previous;
        }
        list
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
            let Some(mut d) = result.alloc_dict() else {
                return;
            };
            let live_b = if args.kind == 0 {
                crate::value::window::host::curbuf_live()
            } else {
                LiveBuffer::find(retired::get_buf_arg(core::ptr::from_ref(args).cast_mut()))
            };
            let Some(live_b) = live_b else {
                return;
            };
            d.add_number(b"synced", i64::from(live_b.read(buf::UNDO_SYNCED)));
            d.add_number(b"seq_last", i64::from(live_b.read(buf::U_SEQ_LAST)));
            d.add_number(b"save_last", i64::from(live_b.read(buf::U_SAVE_NR_LAST)));
            d.add_number(b"seq_cur", i64::from(live_b.read(buf::U_SEQ_CUR)));
            d.add_number(b"time_cur", live_b.read(buf::U_TIME_CUR));
            d.add_number(b"save_cur", i64::from(live_b.read(buf::U_SAVE_NR_CUR)));
            let tree = with_steps(|steps| eval_tree(live_b, steps, live_b.read(buf::U_OLDHEAD)));
            if let Some(tree) = ListMut::from_raw(tree) {
                d.add_list(b"entries", tree);
            }
        }
    }
}
