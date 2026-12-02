//! Inline small-buffer vector used by VimL parser and evaluator stacks.
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

#[repr(C)]
pub struct Vector<T, const N: usize> {
    pub size: usize,
    capacity: usize,
    pub items: *mut T,
    inline: [MaybeUninit<T>; N],
}

/// # Safety
/// `vector` must point to valid writable storage for `Vector<T, N>`.
pub unsafe fn initialize<T, const N: usize>(vector: *mut Vector<T, N>) {
    // SAFETY: caller guarantees `vector` is valid writable storage.
    unsafe {
        (*vector).size = 0;
        (*vector).capacity = N;
        (*vector).items = ptr::addr_of_mut!((*vector).inline).cast();
    }
}

/// # Safety
/// `vector` must have been initialized by `initialize` and not yet destroyed.
pub unsafe fn push<T: Copy, const N: usize>(vector: *mut Vector<T, N>, item: T) {
    // SAFETY: caller guarantees `vector` is initialized and valid.
    unsafe {
        if (*vector).size == (*vector).capacity {
            let capacity = (*vector).capacity.wrapping_mul(2);
            let bytes = capacity.wrapping_mul(size_of::<T>());
            let inline = ptr::addr_of_mut!((*vector).inline).cast::<T>();
            let items = if (*vector).items == inline {
                let items = crate::allocation::xmalloc(bytes).cast::<T>();
                ptr::copy_nonoverlapping(inline, items, (*vector).size);
                items
            } else {
                crate::allocation::xrealloc((*vector).items.cast(), bytes).cast::<T>()
            };
            (*vector).items = items;
            (*vector).capacity = capacity;
        }
        ptr::write((*vector).items.add((*vector).size), item);
        (*vector).size = (*vector).size.wrapping_add(1);
    }
}

/// # Safety
/// `vector` must have been initialized by `initialize`.
pub unsafe fn destroy<T, const N: usize>(vector: *mut Vector<T, N>) {
    // SAFETY: caller guarantees `vector` is initialized; frees heap buffer if spilled.
    unsafe {
        if (*vector).items != ptr::addr_of_mut!((*vector).inline).cast() {
            crate::allocation::xfree((*vector).items.cast());
            (*vector).items = ptr::null_mut();
        }
    }
}
