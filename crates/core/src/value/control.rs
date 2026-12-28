//! Recursive value locks share Native depth state across reentrant diagnostics.
use super::*;
use core::sync::atomic::{AtomicI32, Ordering};
/// Pure Safe Rust lock mutation preserving `VAR_FIXED` (2) immutability.
fn change_lock(value: &mut i32, lock: bool) {
    if *value != 2 {
        *value = i32::from(lock);
    }
}

/// Pure Safe Rust guard checking whether a container's lock may be mutated under `check_refs`.
#[inline]
fn can_mutate_container_lock(refs: i32, check_refs: bool) -> bool {
    !(check_refs && refs > 1)
}

/// Pure Safe Rust check whether `item_lock` should recurse into child elements (`deep < 0 || deep > 1`).
#[inline]
fn should_recurse_lock(deep: i32) -> bool {
    !(0..=1).contains(&deep)
}
/// How deep the lock under way is inside containers.
static DEPTH: AtomicI32 = AtomicI32::new(0);

/// `tv_item_lock()`: locks or unlocks a value, and what is in it `deep` levels down, or all of it when
/// that is negative. With `check_refs`, a container that others refer to as well stays as it is. A value that
/// was never set, as a call with too many arguments leaves it, ends nvim here.
pub fn item_lock(value: &mut Value, deep: i32, lock: bool, check_refs: bool) {
    if DEPTH.load(Ordering::Relaxed) >= 100 {
        crate::message::emsg_cstr(c"E743: Variable nested too deep for (un)lock");
        return;
    }
    if deep == 0 {
        return;
    }
    DEPTH.fetch_add(1, Ordering::Relaxed);
    change_lock(&mut value.lock, lock);
    let inside = deep.wrapping_sub(1);
    if let Some(blob) = value.as_blob_mut() {
        if can_mutate_container_lock(blob.refs.get(), check_refs) {
            change_lock(&mut blob.lock, lock);
        }
    } else if let Some(list) = value.as_list_mut() {
        if can_mutate_container_lock(list.refs.get(), check_refs) {
            change_lock(&mut list.lock, lock);
            let mut at = 0;
            while should_recurse_lock(deep)
                && let Some(value) = list.items.get_mut(at)
            {
                item_lock(value, inside, lock, check_refs);
                at += 1;
            }
        }
    } else if let Some(dict) = value.as_dict_mut()
        && can_mutate_container_lock(dict.refs.get(), check_refs)
    {
        change_lock(&mut dict.lock, lock);
        if should_recurse_lock(deep) {
            dict.for_each_item_mut(|item| {
                item_lock(&mut item.value, inside, lock, check_refs);
            });
        }
    }
    DEPTH.fetch_sub(1, Ordering::Relaxed);
}

/// Text view of a [`Value`]: borrows directly for `STRING` values or holds formatted scalar bytes inline.
pub enum ValueText<'a> {
    Borrowed(&'a core::ffi::CStr),
    Inline { buf: NumberBuffer, len: usize },
}

impl core::ops::Deref for ValueText<'_> {
    type Target = core::ffi::CStr;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(s) => s,
            Self::Inline { buf, len } => {
                core::ffi::CStr::from_bytes_with_nul(&buf[..=*len]).unwrap_or_default()
            }
        }
    }
}

impl AsRef<core::ffi::CStr> for ValueText<'_> {
    #[inline]
    fn as_ref(&self) -> &core::ffi::CStr {
        self
    }
}

/// Converts `value` to NUL-terminated text, returning `None` (with an error message) on type error
/// (`tv_get_string_chk()`).
#[inline]
pub fn value_text_checked(value: &Value) -> Option<ValueText<'_>> {
    if let TypedPayload::Text(_) = value.payload() {
        return Some(ValueText::Borrowed(value.as_text().unwrap_or_default()));
    }
    let mut buf: NumberBuffer = [0; 65];
    let len = value.text(&mut buf)?.count_bytes();
    Some(ValueText::Inline { buf, len })
}

/// Converts `value` to NUL-terminated text, falling back to `c""` on type error (`tv_get_string()`).
#[inline]
pub fn value_text(value: &Value) -> ValueText<'_> {
    value_text_checked(value).unwrap_or(ValueText::Borrowed(c""))
}

pub mod clear;
