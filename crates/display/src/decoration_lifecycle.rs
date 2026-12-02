//! Decoration storage lifecycle and virtual-position entry points.
use crate::{
    allocation,
    decoration::{self, ApiObject, DecorRange, DecorState, VirtText},
};
use core::{ffi::c_void, ptr};
/// # Safety
/// Text payload is transferred into Native-owned allocated decoration storage.
pub unsafe extern "C" fn reovim_decor_put_vt(
    mut text: VirtText,
    next: *mut VirtText,
) -> *mut VirtText {
    unsafe {
        let data = allocation::reovim_xmalloc(
            core::mem::size_of::<VirtText>(),
            (&raw const crate::foundations::memory_retired::reovim_allocation_host).cast(),
        )
        .cast::<VirtText>();
        text.next = next;
        data.write(text);
        data
    }
}
/// # Safety
/// State is exclusively mutable and its window may be cleared.
pub unsafe extern "C" fn reovim_decor_redraw_end(state: *mut DecorState) {
    unsafe {
        (*state).window = ptr::null_mut();
    }
}
/// # Safety
/// State vectors exclusively own their Native allocations.
pub unsafe extern "C" fn reovim_decor_state_free(state: *mut DecorState) {
    unsafe {
        let alloc = (&raw const crate::foundations::memory_retired::reovim_allocation_host).cast();
        allocation::reovim_xfree((*state).slots.items.cast(), alloc);
        (*state).slots.size = 0;
        (*state).slots.capacity = 0;
        (*state).slots.items = ptr::null_mut();
        allocation::reovim_xfree((*state).indices.items.cast(), alloc);
        (*state).indices.size = 0;
        (*state).indices.capacity = 0;
        (*state).indices.items = ptr::null_mut();
    }
}
/// # Safety
/// Buffer, global state and window fields satisfy Native editor lifetimes.
pub unsafe extern "C" fn reovim_decor_state_invalidate(buffer: *mut c_void) {
    unsafe {
        let state = (&raw mut crate::startup::globals_retired::decor_state).cast::<DecorState>();
        let window = (*state).window;
        if !window.is_null()
            && *window
                .cast::<u8>()
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>()
                == buffer
        {
            (*state).iterator_valid = false;
        }
    }
}
/// # Safety
/// Range points at a live Native-compatible decoration range.
pub unsafe extern "C" fn reovim_decor_virt_pos(range: *const DecorRange) -> bool {
    unsafe { (*range).kind == 2 || (*range).kind == 4 }
}
/// # Safety
/// Range payload agrees with its kind; virtual text remains live.
pub unsafe extern "C" fn reovim_decor_virt_pos_kind(range: *const DecorRange) -> i32 {
    unsafe {
        match (*range).kind {
            2 => (*(*range).data.virtual_text).position,
            4 => (*range).data.watched.position,
            _ => 0,
        }
    }
}
/// # Safety
/// Highlight-name service returns a borrowed Native NUL-terminated name.
pub unsafe extern "C" fn reovim_hl_group_name(id: i32, name: bool) -> ApiObject {
    unsafe {
        if name {
            let text = crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2name(id);
            ApiObject {
                kind: 4,
                data: decoration::ApiData {
                    string: decoration::ApiString {
                        data: text,
                        size: crate::garray::string_len(text),
                    },
                },
            }
        } else {
            ApiObject {
                kind: 2,
                data: decoration::ApiData { integer: id as i64 },
            }
        }
    }
}
/// # Safety
/// Window and folding service reference live Native window storage.
pub unsafe extern "C" fn reovim_win_lines_concealed(window: *mut c_void) -> bool {
    unsafe {
        crate::upcalls_features::reovim_upcall_feat_fold_has_any_folding(window) != 0
            || *window
                .cast::<u8>()
                .add(crate::decoration_retired::reovim_decoration_host.win_conceallevel())
                .cast::<i64>()
                >= 2
    }
}
