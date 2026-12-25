//! Decoration storage lifecycle and virtual-position entry points.
use crate::allocation;
use crate::decoration::{self, ApiObject, DecorRange, DecorState, VirtText};
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{LiveWindow, win};
/// Allocates a `VirtText` node in native editor storage and links `next` as its successor.
pub fn put_vt(mut text: VirtText, next: *mut VirtText) -> *mut VirtText {
    // SAFETY: `reovim_xmalloc` allocates writable storage sized for `VirtText`.
    unsafe {
        let data = allocation::reovim_xmalloc(core::mem::size_of::<VirtText>()).cast::<VirtText>();
        text.next = next;
        data.write(text);
        data
    }
}
/// Clears the active redraw window on `state`.
pub(crate) fn redraw_end(state: &mut DecorState) {
    state.window = ptr::null_mut();
}
/// # Safety
/// State vectors exclusively own their Native allocations.
pub unsafe extern "C" fn reovim_decor_state_free(state: *mut DecorState) {
    unsafe {
        allocation::reovim_xfree((*state).slots.items.cast());
        (*state).slots.size = 0;
        (*state).slots.capacity = 0;
        (*state).slots.items = ptr::null_mut();
        allocation::reovim_xfree((*state).indices.items.cast());
        (*state).indices.size = 0;
        (*state).indices.capacity = 0;
        (*state).indices.items = ptr::null_mut();
    }
}
/// # Safety
/// Buffer, global state and window fields satisfy Native editor lifetimes.
pub unsafe extern "C" fn reovim_decor_state_invalidate(buffer: *mut c_void) {
    // SAFETY: `decor_state` is live editor state and any non-null `window` is a live `win_T`.
    unsafe {
        let state = crate::startup::globals_retired::decor_state
            .get()
            .cast::<DecorState>();
        let window = (*state).window;
        if let Some(win) = reovim_state::typed_refs::WindowRef::from_raw(window)
            && win.read(reovim_state::typed_refs::win::BUFFER) == buffer
        {
            (*state).iterator_valid = false;
        }
    }
}
/// Whether `range` has a virtual-text or UI-watched position.
pub(crate) fn virt_pos(range: &DecorRange) -> bool {
    range.kind == 2 || range.kind == 4
}
/// Virtual-text position kind of `range`.
pub(crate) fn virt_pos_kind(range: &DecorRange) -> i32 {
    decoration::position_kind(range)
}
/// Returns the highlight group name (when `name` is true) or numeric ID as an `ApiObject`.
pub fn hl_group_name(id: i32, name: bool) -> ApiObject {
    if name {
        // SAFETY: Highlight-name service returns a borrowed NUL-terminated name on the main thread.
        unsafe {
            let text = crate::highlight_group::boundary::reovim_group_syn_id2name(id);
            ApiObject {
                kind: 4,
                data: decoration::ApiData {
                    string: decoration::ApiString {
                        data: text,
                        size: crate::garray::string_len(text),
                    },
                },
            }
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
    // SAFETY: `window` is a live window.
    let folds = unsafe {
        crate::upcalls_features::reovim_upcall_feat_fold_has_any_folding(window.as_ptr())
    };
    folds != 0 || window.read(win::CONCEAL) >= 2
}
