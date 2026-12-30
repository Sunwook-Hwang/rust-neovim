//! `nvim__ns_set({wins = ..})`: namespaces that only some windows show.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::typed_refs::{LiveWindow, LiveWindowMut, win};

/// The namespaces that a window shows of those that not every window shows.
pub type WindowNamespaces = Option<Rc<BTreeSet<u32>>>;

thread_local! {
    /// nvim's `namespace_localscope`: the namespaces that not every window shows.
    static SCOPED: RefCell<BTreeSet<u32>> = const { RefCell::new(BTreeSet::new()) };
}

pub fn is_scoped(namespace: u32) -> bool {
    SCOPED.with_borrow(|scoped| scoped.contains(&namespace))
}

/// Whether this changed anything.
pub fn set_scoped(namespace: u32, scoped: bool) -> bool {
    SCOPED.with_borrow_mut(|all| {
        if scoped {
            all.insert(namespace)
        } else {
            all.remove(&namespace)
        }
    })
}

pub fn clear() {
    SCOPED.with_borrow_mut(BTreeSet::clear);
}

impl LiveWindow<'_> {
    /// Whether the window is one of those that show the scoped `namespace`.
    pub fn is_in_scope(self, namespace: u32) -> bool {
        self.held(win::NAMESPACES)
            .is_some_and(|shown| shown.contains(&namespace))
    }

    /// C `ns_in_win()`.
    #[inline]
    pub fn shows_namespace(self, namespace: u32) -> bool {
        !is_scoped(namespace) || self.is_in_scope(namespace)
    }
}

impl LiveWindowMut<'_> {
    /// Puts the window into the scope of `namespace`, or takes it out. Whether this changed anything.
    pub fn set_in_scope(&mut self, namespace: u32, shown: bool) -> bool {
        let mut namespaces = self.replace(win::NAMESPACES, None).unwrap_or_default();
        let changed = if shown {
            Rc::make_mut(&mut namespaces).insert(namespace)
        } else {
            Rc::make_mut(&mut namespaces).remove(&namespace)
        };
        let namespaces = (!namespaces.is_empty()).then_some(namespaces);
        drop(self.replace(win::NAMESPACES, namespaces));
        changed
    }
}
