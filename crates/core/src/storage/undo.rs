//! Thin facade re-exporting L2 `reovim_storage::undo` and keeping core-side `retired` + `metadata` VimL helpers.
pub use reovim_storage::undo::*;
pub mod retired;

pub mod metadata {
    use super::{Steps, retired, with_steps};
    use crate::value::Value;
    use crate::value::owned::{OwnedDict, OwnedList};
    use reovim_base::arena::UndoStepId;
    use reovim_base::typed_refs::{LiveBuffer, buf};
    pub use reovim_storage::undo::metadata::{file_name, has_undofile, text_hash};

    /// The steps from `at` on, each with the other steps from the same text.
    fn eval_tree(live_b: LiveBuffer<'_>, steps: &Steps, mut at: Option<UndoStepId>) -> OwnedList {
        let [newhead, curhead] = [buf::U_NEWHEAD, buf::U_CURHEAD].map(|head| live_b.read(head));
        let mut list = OwnedList::with_capacity(-3);
        while let Some(h) = steps.get(at) {
            let mut d = OwnedDict::new();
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

    /// `undofile({name})`
    pub fn file_result(args: &[Value], result: &mut Value) {
        result.set_empty_string();
        let mut buffer = [0; 65];
        let name = args[0].text(&mut buffer).unwrap_or_default();
        if name.is_empty() {
            return;
        }
        let full = crate::paths::native::full_name_text(name, true);
        if let Some(file) = file_name(&full, false) {
            result.set_bytes(file.to_bytes());
        }
    }

    /// `undotree([{buf}])`
    pub fn tree_result(args: &[Value], result: &mut Value) {
        let Some(mut d) = result.alloc_dict() else {
            return;
        };
        let live_b = match args.first() {
            None => crate::value::window::host::curbuf_live(),
            Some(buffer) => retired::get_buf_arg(buffer),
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
        let oldest = live_b.read(buf::U_OLDHEAD);
        let entries = with_steps(|steps| eval_tree(live_b, steps, oldest));
        d.add_list(b"entries", entries);
    }
}
