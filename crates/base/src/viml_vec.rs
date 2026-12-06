//! Inline small-buffer vector used by VimL parser and evaluator stacks.
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GrowthPlan {
    new_capacity: usize,
    byte_size: usize,
}

#[inline]
const fn plan_growth(current_capacity: usize, elem_size: usize) -> GrowthPlan {
    let new_capacity = current_capacity.wrapping_mul(2);
    let byte_size = new_capacity.wrapping_mul(elem_size);
    GrowthPlan {
        new_capacity,
        byte_size,
    }
}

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
            let plan = plan_growth((*vector).capacity, size_of::<T>());
            let inline = ptr::addr_of_mut!((*vector).inline).cast::<T>();
            let items = if (*vector).items == inline {
                let items = crate::allocation::xmalloc(plan.byte_size).cast::<T>();
                ptr::copy_nonoverlapping(inline, items, (*vector).size);
                items
            } else {
                crate::allocation::xrealloc((*vector).items.cast(), plan.byte_size).cast::<T>()
            };
            (*vector).items = items;
            (*vector).capacity = plan.new_capacity;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_growth_doubles_capacity_and_scales_by_elem_size() {
        assert_eq!(
            plan_growth(4, size_of::<u32>()),
            GrowthPlan {
                new_capacity: 8,
                byte_size: 32,
            }
        );
        assert_eq!(
            plan_growth(8, size_of::<u64>()),
            GrowthPlan {
                new_capacity: 16,
                byte_size: 128,
            }
        );
    }
}
