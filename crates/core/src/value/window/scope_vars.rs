//! The `b:`, `w:` and `t:` variables. The buffer, the window or the tab page owns them; who uses them
//! has a reference that counts, so that they stay while script code runs.

use crate::value::owned::OwnedDict;
use core::any::Any;
use reovim_base::arena::TabpageId;
use reovim_base::tabpage_store;
use reovim_base::typed_refs::{
    LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, ScopeOwner, buf, win,
};
use std::rc::Rc;

/// `VAR_SCOPE` of nvim: the dictionary belongs to a scope whose name must be written.
const VAR_SCOPE: i32 = 1;

/// The one owner of a scope. The dictionary counts as shared for good until this is dropped.
struct ScopeVars(OwnedDict);

impl ScopeVars {
    fn new() -> Self {
        let mut dict = OwnedDict::new();
        dict.start_scope(VAR_SCOPE);
        Self(dict)
    }
}

impl Drop for ScopeVars {
    fn drop(&mut self) {
        self.0.end_scope();
    }
}

fn new_owner() -> ScopeOwner {
    Some(Rc::new(Box::new(ScopeVars::new())))
}

fn dict_of(owner: ScopeOwner) -> Option<OwnedDict> {
    let owner = owner?;
    Some(owner.downcast_ref::<ScopeVars>()?.0.clone())
}

/// Gives a new buffer its empty `b:` scope.
pub(super) fn start_buffer(buffer: &mut LiveBufferMut<'_>) {
    drop(buffer.replace(buf::VARS, new_owner()));
}

/// Gives a new window its empty `w:` scope.
pub(super) fn start_window(window: &mut LiveWindowMut<'_>) {
    drop(window.replace(win::VARS, new_owner()));
}

/// The buffer ends and gives up its `b:` scope, which stays as long as someone else refers to it.
pub(super) fn end_buffer(buffer: &mut LiveBufferMut<'_>) {
    drop(buffer.replace(buf::VARS, None));
}

/// The window ends: its variables go, and the scope as [`end_buffer`] says.
pub(super) fn end_window(window: &mut LiveWindowMut<'_>) {
    if let Some(mut variables) = of_window(window.as_ref()) {
        variables.clear_variables(true);
    }
    drop(window.replace(win::VARS, None));
}

/// The scope of a tab page.
struct TabVars(ScopeVars);

impl Drop for TabVars {
    fn drop(&mut self) {
        self.0.0.clear_variables(true);
    }
}

/// Gives a new tab page its empty `t:` scope.
pub(super) fn start_tab(tab: TabpageId) {
    let owner: Box<dyn Any> = Box::new(TabVars(ScopeVars::new()));
    tab.set_scope(Some(owner));
}

/// The `b:` dictionary, none when the buffer is freed.
#[inline]
pub fn of_buffer(buffer: LiveBuffer<'_>) -> Option<OwnedDict> {
    dict_of(buffer.held(buf::VARS))
}

/// The `w:` dictionary, none when the window is freed.
#[inline]
pub fn of_window(window: LiveWindow<'_>) -> Option<OwnedDict> {
    dict_of(window.held(win::VARS))
}

/// The `t:` dictionary, none when the tab page is freed.
pub fn of_tab(tab: TabpageId) -> Option<OwnedDict> {
    tab.with_scope(|scope: &TabVars| scope.0.0.clone())
}

/// The `t:` dictionary of the current tab page.
pub fn of_current_tab() -> Option<OwnedDict> {
    of_tab(tabpage_store::current()?)
}
