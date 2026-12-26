//! The `t:` variables of a tab page. The tab page owns them, and the rest of the editor reaches
//! them by its ID.

use crate::value::{Dict, Value};
use core::{
    cell::Cell,
    ptr::{self, NonNull},
};
use reovim_base::arena::TabpageId;
use reovim_base::tabpage_store;

/// `VAR_SCOPE` of nvim: the dictionary belongs to a scope whose name must be written.
const VAR_SCOPE: i32 = 1;

struct TabScope {
    dict: NonNull<Dict>,
}

impl Drop for TabScope {
    fn drop(&mut self) {
        let dict = self.dict.as_ptr();
        // SAFETY: `dict` was made by `create` and is live: this scope holds the reference that is
        // given back last. A partial or a lambda can still hold the emptied dictionary.
        unsafe {
            (*dict).clear_variables(true);
            drop((*dict).leave_scope());
        }
    }
}

/// Gives a new tab page its empty `t:` scope.
pub(super) fn create(tab: TabpageId) {
    let dict = Dict::alloc_new(0);
    dict.start_scope(VAR_SCOPE);
    let dict = NonNull::from(dict);
    tab.set_scope(Some(Box::new(TabScope { dict })));
}

/// The `t:` dictionary, null when the tab page is freed.
pub fn dict(tab: TabpageId) -> *mut Dict {
    tab.with_scope(|scope: &TabScope| scope.dict.as_ptr())
        .unwrap_or(ptr::null_mut())
}

std::thread_local! {
    /// The tab page whose dictionary [`current_dict`] found last. A tab page keeps its dictionary
    /// until it is freed, and a freed one is not current, so this never has to be cleared.
    static LAST_FOUND: Cell<Option<(TabpageId, *mut Dict)>> = const { Cell::new(None) };
}

/// The `t:` dictionary of the current tab page, null when there is none. Every use of a `t:`
/// variable asks for it.
pub fn current_dict() -> *mut Dict {
    let Some(current) = tabpage_store::current() else {
        return ptr::null_mut();
    };
    if let Some((tab, dict)) = LAST_FOUND.get()
        && tab == current
    {
        return dict;
    }
    let dict = dict(current);
    LAST_FOUND.set(Some((current, dict)));
    dict
}

/// The scope as a value: a Dictionary with the variables. `None` when the tab page is freed.
pub fn value(tab: TabpageId) -> Option<Value> {
    // SAFETY: the dictionary lives as long as its tab page.
    tab.with_scope(|scope: &TabScope| unsafe { (*scope.dict.as_ptr()).scope_item().value })
}
