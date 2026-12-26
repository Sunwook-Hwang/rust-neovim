//! The C library's sort of indices. It calls the comparison in the order that Neovim does, which a
//! script can see, and takes comparisons that contradict each other.
use crate::ffi::libc_ext::{qsort, strcoll};
use core::cell::Cell;
use core::cmp::Ordering;
use core::ffi::{CStr, c_void};
use core::ptr;

type Compare<'a> = &'a mut dyn FnMut(usize, usize) -> i32;

std::thread_local! {
    /// The `Compare` of the sort under way.
    static COMPARE: Cell<*mut c_void> = const { Cell::new(ptr::null_mut()) };
}

unsafe extern "C" fn compare_indices(a: *const c_void, b: *const c_void) -> i32 {
    let compare = COMPARE.get().cast::<Compare<'_>>();
    // SAFETY: `sort_indices` lends its comparison while `qsort` runs, which passes two of the indices.
    unsafe { (*compare)(*a.cast(), *b.cast()) }
}

/// Sorts `indices` by `compare`, which is negative when its first index comes before the second one. It
/// may sort something else meanwhile.
pub fn sort_indices(indices: &mut [usize], mut compare: impl FnMut(usize, usize) -> i32) {
    let mut compare: Compare<'_> = &mut compare;
    let outer = COMPARE.replace((&raw mut compare).cast());
    let size = size_of::<usize>();
    // SAFETY: the array is lent for the call, and `COMPARE` is the comparison until it returns.
    unsafe {
        qsort(
            indices.as_mut_ptr().cast(),
            indices.len(),
            size,
            compare_indices,
        )
    };
    COMPARE.set(outer);
}

/// Compares two texts in the order of the locale.
pub fn compare_in_locale(a: &CStr, b: &CStr) -> Ordering {
    // SAFETY: both texts end with a NUL.
    unsafe { strcoll(a.as_ptr().cast(), b.as_ptr().cast()) }.cmp(&0)
}

#[cfg(test)]
mod tests {
    use super::sort_indices;

    #[test]
    fn a_sort_inside_a_comparison_leaves_the_outer_one_as_it_is() {
        let values = [30, 10, 20];
        let mut order = [0, 1, 2];
        sort_indices(&mut order, |a, b| {
            let mut inner = [0, 1];
            sort_indices(&mut inner, |a, b| b.cmp(&a) as i32);
            assert_eq!(inner, [1, 0]);
            values[a] - values[b]
        });
        assert_eq!(order, [1, 2, 0]);
        sort_indices(&mut [], |_, _| unreachable!());
    }
}
