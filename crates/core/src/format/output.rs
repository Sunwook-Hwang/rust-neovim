//! Growable C-layout text buffers.
use core::ptr;

/// Computes the next power-of-two capacity (up to 32-bit shift doubling) for `Builder`.
#[inline]
fn next_builder_capacity(needed: usize) -> usize {
    let mut capacity = needed.wrapping_sub(1);
    for shift in [1, 2, 4, 8, 16] {
        capacity |= capacity >> shift;
    }
    capacity.wrapping_add(1)
}
#[repr(C)]
pub struct Builder {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut u8,
}

pub unsafe fn kv_push_bytes(builder: *mut Builder, bytes: &[u8]) -> i32 {
    unsafe {
        let len = bytes.len();
        let remaining = (*builder).capacity.saturating_sub((*builder).size);
        if len >= remaining {
            let needed = (*builder).size.wrapping_add(len).wrapping_add(1);
            if (*builder).capacity < needed {
                let capacity = next_builder_capacity(needed);
                (*builder).capacity = capacity;
                (*builder).items =
                    crate::allocation::xrealloc((*builder).items.cast(), capacity).cast();
            }
        }
        let dst = (*builder).items.add((*builder).size);
        if len > 0 {
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst, len);
        }
        *dst.add(len) = 0;
        (*builder).size += len;
        len as i32
    }
}

pub unsafe fn kv_push_fmt(builder: *mut Builder, args: core::fmt::Arguments<'_>) -> i32 {
    let text = std::fmt::format(args);
    unsafe { kv_push_bytes(builder, text.as_bytes()) }
}

pub(crate) unsafe fn arena_push_bytes(
    arena: *mut crate::allocation::Arena,
    bytes: &[u8],
) -> crate::decoration::ApiString {
    unsafe {
        let len = bytes.len();
        let buffer = crate::allocation::reovim_arena_alloc(arena, len + 1, false).cast::<u8>();
        if len > 0 {
            ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, len);
        }
        *buffer.add(len) = 0;
        crate::decoration::ApiString {
            data: buffer,
            size: len,
        }
    }
}

pub unsafe fn arena_push_fmt(
    arena: *mut crate::allocation::Arena,
    args: core::fmt::Arguments<'_>,
) -> crate::decoration::ApiString {
    let text = std::fmt::format(args);
    // SAFETY: Caller passes a valid initialized `Arena` pointer.
    unsafe { arena_push_bytes(arena, text.as_bytes()) }
}

#[cfg(test)]
mod tests {
    use super::next_builder_capacity;

    #[test]
    fn builder_capacity_is_the_next_power_of_two() {
        assert_eq!(next_builder_capacity(1), 1);
        assert_eq!(next_builder_capacity(5), 8);
        assert_eq!(next_builder_capacity(16), 16);
        assert_eq!(next_builder_capacity(17), 32);
    }
}
