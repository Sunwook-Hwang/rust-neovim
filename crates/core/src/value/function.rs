//! The references that Funcrefs and partials have to the functions which they call.
use super::expr_types::Function;
use super::owned::{Counted, Owned};
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_func_ref, reovim_upcall_l4e_e_func_unref, reovim_upcall_l4e_x_free_function,
};
use core::cell::Cell;
use core::ffi::CStr;
use core::ptr::NonNull;

/// The name of a function, as a Funcref has it. The name of a numbered function or a lambda counts
/// as a reference to that function.
pub struct FunctionName(pub(super) NonNull<u8>);

impl FunctionName {
    #[inline]
    pub fn new(name: &CStr) -> Self {
        reovim_upcall_l4e_e_func_ref(name);
        Self(NonNull::new(super::duplicate_bytes(name.to_bytes())).expect("a copy"))
    }

    /// Hands the name with its reference to the caller.
    #[inline]
    pub fn into_raw(self) -> *mut u8 {
        core::mem::ManuallyDrop::new(self).0.as_ptr()
    }

    #[inline]
    pub fn as_cstr(&self) -> &CStr {
        // SAFETY: the text is NUL-terminated and lives as long as this.
        unsafe { CStr::from_ptr(self.0.as_ptr().cast()) }
    }
}

impl From<FunctionName> for super::Value {
    /// A Funcref, which has the name from then on.
    fn from(name: FunctionName) -> Self {
        Self::new(super::TypedPayload::Func(name.into_raw()))
    }
}

impl Clone for FunctionName {
    fn clone(&self) -> Self {
        Self::new(self.as_cstr())
    }
}

impl Drop for FunctionName {
    #[inline]
    fn drop(&mut self) {
        reovim_upcall_l4e_e_func_unref(self.as_cstr());
        let name = self.0.as_ptr();
        if !core::ptr::eq(name, super::typval_retired::ctrl_hf::empty_string()) {
            // SAFETY: this owns the text, which is on the C heap unless it is the shared empty one.
            unsafe { crate::allocation::xfree(name.cast()) };
        }
    }
}

/// A counted reference to a function, which stays when its name is given to another one. The last
/// reference frees the function, but a running one only when its last call ends.
pub type FunctionRef = Owned<Function>;

impl FunctionRef {
    pub fn name(&self) -> &CStr {
        // SAFETY: the function is live, and its NUL-terminated name is behind it in the same memory.
        unsafe { CStr::from_ptr((&raw const (*self.as_ptr()).name).cast()) }
    }
}

impl Counted for Function {
    #[inline]
    fn count(&mut self) -> &Cell<i32> {
        &self.refs
    }

    #[inline]
    fn dispose(&'static mut self) {
        if self.calls == 0 {
            // SAFETY: nothing refers to the function any more, and it does not run.
            unsafe { reovim_upcall_l4e_x_free_function(self) };
        }
    }
}

/// What a partial calls.
#[derive(Clone)]
pub enum PartialFunction {
    /// The function that has this name at the time of the call.
    Named(FunctionName),
    /// This function, whatever its name stands for by then.
    Bound(FunctionRef),
}
