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
fn can_mutate_container_lock(refs: usize, check_refs: bool) -> bool {
    !(check_refs && refs > 1)
}

/// Pure Safe Rust check whether `item_lock` should recurse into child elements (`deep < 0 || deep > 1`).
#[inline]
fn should_recurse_lock(deep: i32) -> bool {
    !(0..=1).contains(&deep)
}

/// How deep the lock under way is inside containers.
static DEPTH: AtomicI32 = AtomicI32::new(0);

impl Value {
    /// Locks or unlocks this value, unless it is locked for good. Gives a copy of a container, whose own lock
    /// and values may follow, and an unknown value for anything else.
    pub(crate) fn relock(&mut self, lock: bool) -> Self {
        let mut level = self.lock();
        change_lock(&mut level, lock);
        self.set_lock(level);
        self.container()
    }

    fn container(&self) -> Self {
        if self.is_container() {
            self.counted()
        } else {
            Self::unknown()
        }
    }
}

/// `tv_item_lock()`: locks or unlocks the value for which `relock` does [`Value::relock`], and what is in it
/// `deep` levels down, or all of it when that is negative. With `check_refs`, a container that others refer
/// to as well stays as it is. Nothing of the place is borrowed when the containers follow: one of them may
/// be the one that has the value.
pub fn item_lock(
    relock: impl FnOnce(bool) -> Option<Value>,
    deep: i32,
    lock: bool,
    check_refs: bool,
) {
    if is_too_deep() || deep == 0 {
        return;
    }
    if let Some(value) = relock(lock)
        && value.is_container()
    {
        lock_container(&value, 1, deep, lock, check_refs);
    }
}

/// Whether the lock under way is as deep as it may go; says so then.
fn is_too_deep() -> bool {
    let is_too_deep = DEPTH.load(Ordering::Relaxed) >= 100;
    if is_too_deep {
        crate::message::emsg_cstr(c"E743: Variable nested too deep for (un)lock");
    }
    is_too_deep
}

/// The container in `value` and, `deep` levels down, what is in it. `held` references to that container
/// are ours and do not count.
fn lock_container(value: &Value, held: usize, deep: i32, lock: bool, check_refs: bool) {
    let may_change = |references: usize| can_mutate_container_lock(references - held, check_refs);
    let change = |own: &core::cell::Cell<i32>| {
        let mut level = own.get();
        change_lock(&mut level, lock);
        own.set(level);
    };
    DEPTH.fetch_add(1, Ordering::Relaxed);
    let inside = deep.wrapping_sub(1);
    // What is below a value in the container follows when nobody looks at the container: it may hold
    // itself.
    let below = |value: &mut Value| {
        if DEPTH.load(Ordering::Relaxed) < 100 {
            value.relock(lock)
        } else {
            value.container()
        }
    };
    let go_below = |value: &Value| {
        if !is_too_deep() && value.is_container() {
            lock_container(value, 1, inside, lock, check_refs);
        }
    };
    match value.view() {
        ValueView::Blob(Some(blob)) if may_change(value.blob_references()) => change(&blob.lock),
        ValueView::List(Some(list)) if may_change(list.references()) => {
            change(&list.lock);
            for at in 0.. {
                if !should_recurse_lock(deep) {
                    break;
                }
                let value = list.items.change().get_mut(at).map(below);
                let Some(value) = value else { break };
                go_below(&value);
            }
        }
        ValueView::Dict(Some(dict)) if may_change(dict.references()) => {
            change(&dict.lock);
            let mut at = 0;
            while should_recurse_lock(deep) {
                let value = {
                    let mut items = dict.change();
                    let next = items.table().entries_from(at).next().map(|entry| entry.0);
                    at = next.unwrap_or(at);
                    next.and_then(|at| items.item_at_mut(at))
                        .map(|item| below(&mut item.value))
                };
                let Some(value) = value else { break };
                at += 1;
                go_below(&value);
            }
        }
        _ => {}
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
    if let ValueView::Text(_) = value.view() {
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
