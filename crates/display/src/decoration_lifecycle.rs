//! Decoration storage lifecycle and virtual-position entry points.
use crate::decoration::{self, ApiObject, DecorState};
use reovim_base::{
    arena::WindowId,
    typed_refs::{LiveBuffer, LiveWindow, win},
};
/// Clears the active redraw window on `state`.
pub(crate) fn redraw_end(state: &mut DecorState) {
    state.window = None;
}
/// The marks of `buffer` changed: a redraw of it looks its place in them up again.
pub fn decor_state_invalidate(buffer: LiveBuffer<'_>) {
    decoration::with_decor_state(|state| {
        if let Some(win) = state.window.and_then(WindowId::live)
            && win.buffer() == Some(buffer)
        {
            state.iterator_valid = false;
        }
    });
}
/// Returns the highlight group name (when `name` is true) or numeric ID as an `ApiObject`.
pub fn hl_group_name(id: i32, name: bool) -> ApiObject {
    if name {
        ApiObject {
            kind: 4,
            data: decoration::ApiData {
                string: crate::highlight_group::boundary::syn_id2name_api_string(id),
            },
        }
    } else {
        ApiObject {
            kind: 2,
            data: decoration::ApiData { integer: id as i64 },
        }
    }
}
/// Whether lines of `window` can be hidden: it has folds, or 'conceallevel' is 2 or more.
pub fn lines_concealed(window: LiveWindow<'_>) -> bool {
    crate::fold::any_folding(window) || window.read(win::CONCEAL) >= 2
}
