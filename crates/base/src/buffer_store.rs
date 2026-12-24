//! The buffers (nvim's `buf_T`) by number.

use crate::handle_index::HandleIndex;
use crate::typed_refs::{BufferRef, BufferTag};

static BY_HANDLE: HandleIndex<BufferTag> = HandleIndex::new();

/// The buffer with this number, unless it was wiped out or never existed.
// Kept out of line so handle 0 (the current buffer) stays inlined in callers.
#[inline(never)]
pub fn by_handle(handle: i32) -> Option<BufferRef> {
    BY_HANDLE.get(handle)
}

pub fn list_handle(handle: i32, buffer: BufferRef) {
    BY_HANDLE.list(handle, buffer);
}

/// To be called before the memory of the buffer is given back.
pub fn unlist_handle(handle: i32) {
    BY_HANDLE.unlist(handle);
}
