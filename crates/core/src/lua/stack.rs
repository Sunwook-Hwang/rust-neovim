//! Native-owned work stacks keep Lua longjmp paths free of Rust drop state.
use crate::allocation::{self, AllocationHost};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

pub(super) struct Stack<T: Copy> {
    allocation: *mut T,
    len: usize,
    capacity: usize,
    inline: [MaybeUninit<T>; 2],
}
impl<T: Copy> Stack<T> {
    pub(super) fn new() -> Self {
        Self {
            allocation: ptr::null_mut(),
            len: 0,
            capacity: 2,
            inline: [MaybeUninit::uninit(); 2],
        }
    }
    fn data(&mut self) -> *mut T {
        if self.allocation.is_null() {
            self.inline.as_mut_ptr().cast()
        } else {
            self.allocation
        }
    }
    pub(super) fn len(&self) -> usize {
        self.len
    }
    pub(super) unsafe fn item(&mut self, index: usize) -> T {
        unsafe {
            debug_assert!(index < self.len);
            *self.data().add(index)
        }
    }
    pub(super) unsafe fn set(&mut self, index: usize, value: T) {
        unsafe {
            debug_assert!(index < self.len);
            ptr::write(self.data().add(index), value);
        }
    }
    pub(super) unsafe fn push(&mut self, value: T, host: *const AllocationHost) {
        unsafe {
            if self.len == self.capacity {
                let capacity = self.capacity * 2;
                if self.allocation.is_null() {
                    let pointer =
                        allocation::reovim_xmalloc(capacity * size_of::<T>(), host).cast::<T>();
                    ptr::copy_nonoverlapping(self.data(), pointer, self.len);
                    self.allocation = pointer;
                } else {
                    self.allocation = allocation::reovim_xrealloc(
                        self.allocation.cast(),
                        capacity * size_of::<T>(),
                        host,
                    )
                    .cast();
                }
                self.capacity = capacity;
            }
            ptr::write(self.data().add(self.len), value);
            self.len += 1;
        }
    }
    pub(super) unsafe fn pop(&mut self) -> T {
        unsafe {
            debug_assert!(self.len > 0);
            self.len -= 1;
            *self.data().add(self.len)
        }
    }
    pub(super) unsafe fn destroy(&mut self, host: *const AllocationHost) {
        unsafe {
            if !self.allocation.is_null() {
                ((*host).free)(self.allocation.cast());
                self.allocation = ptr::null_mut();
            }
        }
    }
}
