//! The `t:` variables of a tab page. The tab page owns them, and the rest of the editor reaches
//! them by its ID.

use crate::value::{Dict, DictItem, ScopeItem, Value, reovim_tv_dict_alloc};
use core::{
    cell::Cell,
    ptr::{self, NonNull},
};
use reovim_base::arena::TabpageId;

/// `VAR_SCOPE` of nvim: the dictionary belongs to a scope whose name must be written.
const VAR_SCOPE: i32 = 1;

struct TabScope {
    dict: NonNull<Dict>,
    /// The scope as a variable. An expression with a bare `t:` points at it while it is evaluated,
    /// so it has an address of its own.
    item: Box<Cell<ScopeItem>>,
}

impl Drop for TabScope {
    fn drop(&mut self) {
        let dict = self.dict.as_ptr();
        // SAFETY: `dict` was made by `create` and is live: this scope holds the reference that is
        // given back last. A partial or a lambda can still hold the emptied dictionary.
        unsafe {
            super::host::vars_clear(&raw mut (*dict).table);
            crate::hashtab::reovim_hash_init(&raw mut (*dict).table);
            super::host::unref_var_dict(dict);
        }
    }
}

/// Gives a new tab page its empty `t:` scope.
pub(super) fn create(tab: TabpageId) {
    let item = Box::new(Cell::new(ScopeItem::EMPTY));
    // SAFETY: Both live until the tab page is freed; `ScopeItem` is a `DictItem` with a key of one
    // byte.
    let dict = unsafe {
        let dict = reovim_tv_dict_alloc();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_init_var_dict(
            dict,
            item.as_ptr().cast::<DictItem>(),
            VAR_SCOPE,
        );
        dict
    };
    tab.set_scope(NonNull::new(dict).map(|dict| Box::new(TabScope { dict, item }) as _));
}

/// The `t:` dictionary, null when the tab page is freed.
pub fn dict(tab: TabpageId) -> *mut Dict {
    tab.with_scope(|scope: &TabScope| scope.dict.as_ptr())
        .unwrap_or(ptr::null_mut())
}

/// The scope as a value: a Dictionary with the variables. `None` when the tab page is freed.
pub fn value(tab: TabpageId) -> Option<Value> {
    tab.with_scope(|scope: &TabScope| scope.item.get().value)
}

/// The scope as a variable, null when the tab page is freed.
pub fn item(tab: TabpageId) -> *mut DictItem {
    tab.with_scope(|scope: &TabScope| scope.item.as_ptr().cast())
        .unwrap_or(ptr::null_mut())
}
