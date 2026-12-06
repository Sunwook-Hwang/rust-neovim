//! Safe Rust global editor state replacing C-ported `SyncCell` statics and
//! `reovim_upcall_*_ptr()` raw-pointer shims.
//!
//! Only non-C-ABI-exported scalar globals (verified absent from LuaJIT
//! `ffi.cdef` and `globals_no_mangle_narrow_verify.py` `KEPT_STATICS`) live
//! here. All accessors are 100% Safe Rust.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

static SUB_NSUBS: AtomicI32 = AtomicI32::new(0);
static SUB_NLINES: AtomicI32 = AtomicI32::new(0);
static KEY_STUFFED: AtomicBool = AtomicBool::new(false);

/// Number of substitutions performed by the last `:substitute` / spell-replace.
#[inline]
pub fn sub_nsubs() -> i32 {
    SUB_NSUBS.load(Ordering::Relaxed)
}

/// Set the substitution count (`sub_nsubs`).
#[inline]
pub fn set_sub_nsubs(value: i32) {
    SUB_NSUBS.store(value, Ordering::Relaxed);
}

/// Increment `sub_nsubs` by `delta` (wrapping, matching C `int` arithmetic).
#[inline]
pub fn add_sub_nsubs(delta: i32) {
    SUB_NSUBS.fetch_add(delta, Ordering::Relaxed);
}

/// Number of lines modified by the last `:substitute` / spell-replace.
#[inline]
pub fn sub_nlines() -> i32 {
    SUB_NLINES.load(Ordering::Relaxed)
}

/// Set the substituted-line count (`sub_nlines`).
#[inline]
pub fn set_sub_nlines(value: i32) {
    SUB_NLINES.store(value, Ordering::Relaxed);
}

/// Increment `sub_nlines` by `delta` (wrapping, matching C `int` arithmetic).
#[inline]
pub fn add_sub_nlines(delta: i32) {
    SUB_NLINES.fetch_add(delta, Ordering::Relaxed);
}

/// Whether the last key was read from the stuffbuff (`KeyStuffed`).
#[inline]
pub fn key_stuffed() -> bool {
    KEY_STUFFED.load(Ordering::Relaxed)
}

/// Set whether the last key was read from the stuffbuff (`KeyStuffed`).
#[inline]
pub fn set_key_stuffed(value: bool) {
    KEY_STUFFED.store(value, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_counters_and_key_stuffed_roundtrip() {
        set_sub_nsubs(0);
        set_sub_nlines(0);
        assert_eq!(sub_nsubs(), 0);
        assert_eq!(sub_nlines(), 0);

        add_sub_nsubs(3);
        add_sub_nlines(1);
        add_sub_nsubs(2);
        assert_eq!(sub_nsubs(), 5);
        assert_eq!(sub_nlines(), 1);

        set_sub_nsubs(0);
        set_sub_nlines(0);

        set_key_stuffed(true);
        assert!(key_stuffed());
        set_key_stuffed(false);
        assert!(!key_stuffed());
    }
}
