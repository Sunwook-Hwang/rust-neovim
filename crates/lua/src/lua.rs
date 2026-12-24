//! Lua 5.1 conversion control borrows Native state and allocation services.
//! Lua calls may jump to their Native error handler; no Rust-owned drop state
//! is kept live across a potentially throwing Lua API call.
pub mod converter;
mod diag_async_parse;
mod diagnostic_store;
mod lpeg_match;
mod luv;
mod rvim_explorer;
mod rvim_git;
mod rvim_whichkey;
pub(crate) mod stack;

// LuaJIT may propagate a foreign exception to an outer protected Lua frame.
// The Release build permits unwinding. The Lua FFI, exported entry points
// and Lua host callbacks use
// C-unwind; plain C would prohibit propagation across the Rust boundary.
// Potentially throwing calls retain only borrowed or Native-owned POD state.

#[derive(Clone, Copy)]
enum CDeallocator {
    XFree,
    LibcFree,
}

/// RAII guard for uniquely owned C-allocated buffers (`xfree` or `libc::free`),
/// guaranteeing cleanup across early returns and `C-unwind` Lua error propagation.
pub(crate) struct OwnedCAlloc<T> {
    ptr: *mut T,
    dealloc: CDeallocator,
}

impl<T> OwnedCAlloc<T> {
    /// Returns an empty null guard whose `Drop` is a no-op.
    pub(crate) const fn null() -> Self {
        Self {
            ptr: core::ptr::null_mut(),
            dealloc: CDeallocator::XFree,
        }
    }

    /// Wrap a nullable `xmalloc`/`xfree`-owned pointer.
    ///
    /// # Safety
    /// If `ptr` is non-null, it must be uniquely owned and freeable via `crate::allocation::xfree`.
    pub(crate) const unsafe fn from_xmalloc(ptr: *mut T) -> Self {
        Self {
            ptr,
            dealloc: CDeallocator::XFree,
        }
    }

    /// Wrap a nullable `libc::malloc`/`libc::free`-owned pointer.
    ///
    /// # Safety
    /// If `ptr` is non-null, it must be uniquely owned and freeable via `crate::ffi::libc_ext::free`.
    pub(crate) const unsafe fn from_libc(ptr: *mut T) -> Self {
        Self {
            ptr,
            dealloc: CDeallocator::LibcFree,
        }
    }

    pub(crate) const fn as_ptr(&self) -> *const T {
        self.ptr.cast_const()
    }

    pub(crate) const fn as_mut_ptr(&mut self) -> *mut T {
        self.ptr
    }

    pub(crate) const fn is_null(&self) -> bool {
        self.ptr.is_null()
    }
}

impl<T> Drop for OwnedCAlloc<T> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: Constructor contract guarantees `self.ptr` is uniquely owned and freeable
            // via the selected deallocator (`xfree` or `libc::free`).
            unsafe {
                match self.dealloc {
                    CDeallocator::XFree => crate::allocation::xfree(self.ptr.cast()),
                    CDeallocator::LibcFree => crate::ffi::libc_ext::free(self.ptr.cast()),
                }
            }
            self.ptr = core::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod owned_c_alloc_safe_tests {
    use super::OwnedCAlloc;

    #[test]
    fn owned_c_alloc_null_is_safe_noop() {
        let empty = OwnedCAlloc::<u8>::null();
        assert!(empty.is_null());
        assert!(empty.as_ptr().is_null());
        drop(empty);
    }
}
