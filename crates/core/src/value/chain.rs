//! The chain of all lists and the chain of all dictionaries. A container is on its chain from the
//! moment it is made until it is freed, so the garbage collector finds the ones that only refer to
//! each other.
use super::{Dict, List, TypedPayload};
use crate::value::typval_retired::clear_lua;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

pub(super) static DICTS: Chain<Dict> = Chain::new();
pub(super) static LISTS: Chain<List> = Chain::new();
/// The collector is at work: it frees the containers itself, whoever gives up a reference to them.
static COLLECTING: AtomicBool = AtomicBool::new(false);

/// The neighbours of a container on its chain.
#[repr(C)]
pub struct Links<T> {
    next: *mut T,
    prev: *mut T,
}

impl<T> Links<T> {
    pub const NONE: Self = Self {
        next: ptr::null_mut(),
        prev: ptr::null_mut(),
    };
}

/// A container that counts the references to it and is freed with the last one.
pub trait Counted: Sized + 'static {
    /// Makes an empty container that nothing refers to yet.
    fn unreferenced() -> &'static mut Self;
    /// The number of references to this container.
    fn count(&mut self) -> &mut i32;
    /// What a value that refers to this container holds.
    fn payload(container: *mut Self) -> TypedPayload;
    /// Releases what is in the container, which stays, empty.
    fn release_items(&mut self);
    /// The Lua table that stands for this container.
    fn lua_ref(&mut self) -> &mut i32;
    fn links(&mut self) -> &mut Links<Self>;
    fn chain() -> &'static Chain<Self>;
}

pub struct Chain<T>(AtomicPtr<T>);

impl<T: Counted> Chain<T> {
    const fn new() -> Self {
        Self(AtomicPtr::new(ptr::null_mut()))
    }

    /// Puts a new container in front.
    #[inline]
    pub(super) fn add(&self, container: Box<T>) -> &'static mut T {
        let container = Box::leak(container);
        let next = self.0.load(Ordering::Relaxed);
        container.links().next = next;
        // SAFETY: what is on a chain is live.
        if let Some(next) = unsafe { next.as_mut() } {
            next.links().prev = container;
        }
        self.0.store(container, Ordering::Relaxed);
        container
    }

    /// Goes through the containers. The one that it gives may be freed before the next step.
    fn iter(&self) -> impl Iterator<Item = &'static mut T> {
        let mut next = self.0.load(Ordering::Relaxed);
        core::iter::from_fn(move || {
            // SAFETY: what is on a chain is live, and only the editor's main thread uses it.
            let container = unsafe { next.as_mut() }?;
            next = container.links().next;
            Some(container)
        })
    }

    /// Frees the containers that `is_gone` tells, which are empty.
    fn free_where(&self, is_gone: impl Fn(&T) -> bool) {
        for container in self.iter().filter(|container| is_gone(container)) {
            leave_chain(container);
            // SAFETY: `add` got the container from a box, and only containers that are gone too
            // still have its address.
            drop(unsafe { Box::from_raw(container) });
        }
    }
}

/// Takes an empty container from its chain, before it is freed.
fn leave_chain<T: Counted>(container: &mut T) {
    let Links { next, prev } = *container.links();
    // SAFETY: the neighbours on a chain are live.
    let (behind, before) = unsafe { (next.as_mut(), prev.as_mut()) };
    match before {
        Some(before) => before.links().next = next,
        None => T::chain().0.store(next, Ordering::Relaxed),
    }
    if let Some(behind) = behind {
        behind.links().prev = prev;
    }
    clear_lua(container.lua_ref());
}

/// Gives back one reference to `container`, which is freed with the last one.
///
/// # Safety
/// `container` is null or live, and the caller has a reference to it and gives that up.
#[inline]
pub unsafe fn unref<T: Counted>(container: *mut T) {
    // SAFETY: the container is live until its last reference is given up here, and `add` got it from
    // a box.
    unsafe {
        let Some(live) = container.as_mut() else {
            return;
        };
        *live.count() -= 1;
        if *live.count() > 0 || COLLECTING.load(Ordering::Relaxed) {
            return;
        }
        live.release_items();
        leave_chain(live);
        drop(Box::from_raw(container));
    }
}

/// Frees the containers whose copy ID is not one that the last search gave to what it reached. Tells
/// whether there were any. All of them are emptied first, since they may refer to each other.
pub fn free_unreachable(is_unreachable: impl Fn(i32) -> bool) -> bool {
    let dict_is_gone = |dict: &Dict| is_unreachable(dict.copy_id);
    let list_is_gone = |list: &List| is_unreachable(list.copy_id) && !list.items.is_watched();
    let mut any = false;
    COLLECTING.store(true, Ordering::Relaxed);
    for dict in DICTS.iter().filter(|dict| dict_is_gone(dict)) {
        dict.release_items();
        any = true;
    }
    for list in LISTS.iter().filter(|list| list_is_gone(list)) {
        list.release_items();
        any = true;
    }
    DICTS.free_where(dict_is_gone);
    LISTS.free_where(list_is_gone);
    COLLECTING.store(false, Ordering::Relaxed);
    any
}
