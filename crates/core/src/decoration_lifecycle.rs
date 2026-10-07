//! Decoration storage lifecycle and virtual-position entry points.
use crate::{
    allocation::{self, AllocationHost},
    decoration::{self, ApiObject, DecorRange, DecorState, DecorationHost, VirtText},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub decoration: *const DecorationHost,
    pub state: *mut DecorState,
    pub groups: *const crate::highlight_group::boundary::BoundaryHost,
    pub any_folding: unsafe extern "C" fn(*mut c_void) -> bool,
}
/// # Safety
/// Text payload is transferred into Native-owned allocated decoration storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_decor_put_vt(
    mut text: VirtText,
    next: *mut VirtText,
    host: *const Host,
) -> *mut VirtText {
    unsafe {
        let data = allocation::reovim_xmalloc(core::mem::size_of::<VirtText>(), (*host).allocation)
            .cast::<VirtText>();
        text.next = next;
        data.write(text);
        data
    }
}
/// # Safety
/// State is exclusively mutable and its window may be cleared.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_decor_redraw_end(state: *mut DecorState) {
    unsafe {
        (*state).window = ptr::null_mut();
    }
}
/// # Safety
/// State vectors exclusively own their Native allocations.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_decor_state_free(state: *mut DecorState, host: *const Host) {
    unsafe {
        let h = &*host;
        allocation::reovim_xfree((*state).slots.items.cast(), h.allocation);
        (*state).slots.size = 0;
        (*state).slots.capacity = 0;
        (*state).slots.items = ptr::null_mut();
        allocation::reovim_xfree((*state).indices.items.cast(), h.allocation);
        (*state).indices.size = 0;
        (*state).indices.capacity = 0;
        (*state).indices.items = ptr::null_mut();
    }
}
/// # Safety
/// Buffer, global state and window fields satisfy Native editor lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_decor_state_invalidate(buffer: *mut c_void, host: *const Host) {
    unsafe {
        let h = &*host;
        let state = h.state;
        let window = (*state).window;
        if !window.is_null()
            && *window
                .cast::<u8>()
                .add((*(*h.decoration).windows).win_buffer)
                .cast::<*mut c_void>()
                == buffer
        {
            (*state).iterator_valid = false;
        }
    }
}
/// # Safety
/// Range points at a live Native-compatible decoration range.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_decor_virt_pos(range: *const DecorRange) -> bool {
    unsafe { (*range).kind == 2 || (*range).kind == 4 }
}
/// # Safety
/// Range payload agrees with its kind; virtual text remains live.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hl_group_name(id: i32, name: bool, host: *const Host) -> ApiObject {
    unsafe {
        if name {
            let text =
                crate::highlight_group::boundary::reovim_group_syn_id2name(id, (*host).groups);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_lines_concealed(
    window: *mut c_void,
    host: *const Host,
) -> bool {
    unsafe {
        let h = &*host;
        (h.any_folding)(window)
            || *window
                .cast::<u8>()
                .add((*h.decoration).win_conceallevel)
                .cast::<i64>()
                >= 2
    }
}
