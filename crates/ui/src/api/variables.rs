//! The Vimscript variable scopes (`g:`, `v:`, `b:`, `w:`, `t:`) as the API reads and changes them.
use super::{
    converter::{object_to_vim, vim_to_object},
    helpers::{
        check_dict_item_writable, check_new_dict_key_writable, find_buffer_live, find_tab_live,
        find_window_live, format_key_not_found, format_vvar_type_error, nil, set_error,
        string_bytes,
    },
};
use crate::value::expression::evaluator::vars::VimStore;
use crate::value::window::tab_scope;
use crate::value::{
    self, Dict, DictItem, DictMut, FUNC, PARTIAL, Value,
    expression::{self, evaluator, evaluator::eval_host},
};
use crate::{
    allocation::Arena,
    decoration::{ApiError as Error, ApiObject as Object, ApiString as String},
};
use core::{marker::PhantomData, ptr::NonNull};
use reovim_state::typed_refs::{buf, win};

/// The owner of a variable dictionary, by handle.
#[derive(Clone, Copy)]
pub(crate) enum Scope {
    Global,
    Vim,
    Buffer(i32),
    Window(i32),
    Tabpage(i32),
}

impl Scope {
    /// The variables of this scope; `None` after an invalid handle was reported in `err`.
    #[inline]
    pub(crate) fn variables<'a>(self, err: &mut Error) -> Option<Variables<'a>> {
        // SAFETY: the two global dictionaries always exist, and a live buffer, window or tab
        // page owns its variable dictionary, on the main editor thread.
        unsafe {
            Variables::from_raw(match self {
                Self::Global => eval_host::global_dict(),
                Self::Vim => eval_host::vim_dict(),
                Self::Buffer(id) => find_buffer_live(id, err)?.read(buf::VARS).cast(),
                Self::Window(id) => find_window_live(id, err)?.read(win::VARS).cast(),
                Self::Tabpage(id) => tab_scope::dict(find_tab_live(id, err)?),
            })
        }
    }

    /// The scope that Lua names by its letter: `vim.g` is "g", `vim.b[handle]` is "b".
    pub(crate) fn from_letter(letter: u8, handle: i32) -> Option<Self> {
        Some(match letter {
            b'g' => Self::Global,
            b'v' => Self::Vim,
            b'b' => Self::Buffer(handle),
            b'w' => Self::Window(handle),
            b't' => Self::Tabpage(handle),
            _ => return None,
        })
    }

    /// The value of `key`; nil after a missing key or an invalid handle was reported in `err`.
    #[inline]
    pub(crate) fn get(self, key: &String, arena: Option<&mut Arena>, err: &mut Error) -> Object {
        let Some(mut variables) = self.variables(err) else {
            return nil();
        };
        match variables.value_mut(string_bytes(key)) {
            Some(value) => vim_to_object(value, arena, true),
            None => {
                report_missing_key(key, err);
                nil()
            }
        }
    }
}

/// A live variable dictionary.
///
/// Watchers and autoload scripts may change the dictionary, so an entry is looked up by its key
/// again after each of them and never kept.
pub(crate) struct Variables<'a> {
    dict: NonNull<Dict>,
    owner: PhantomData<&'a Dict>,
}

/// The text of `key` in an error message, which nvim prints as a C string.
fn key_text(key: &String) -> &[u8] {
    if key.data.is_null() {
        return b"(null)";
    }
    until_nul(string_bytes(key))
}

fn until_nul(name: &[u8]) -> &[u8] {
    name.split(|&b| b == 0).next().unwrap_or(name)
}

pub(crate) fn report_missing_key(key: &String, err: &mut Error) {
    set_error(err, 1, &format_key_not_found(key_text(key)));
}

impl Variables<'_> {
    /// # Safety
    /// A non-null `dict` is a live dictionary for as long as the result is used.
    pub(crate) unsafe fn from_raw(dict: *mut Dict) -> Option<Self> {
        Some(Self {
            dict: NonNull::new(dict)?,
            owner: PhantomData,
        })
    }

    pub(crate) fn as_ptr(&self) -> *mut Dict {
        self.dict.as_ptr()
    }

    fn dict(&self) -> &Dict {
        // SAFETY: the dictionary outlives `self`, and no script runs while the borrow lives.
        unsafe { self.dict.as_ref() }
    }

    /// The entry of `key`; the borrow keeps scripts from running while it is in use.
    #[inline]
    fn item_mut(&mut self, key: &[u8]) -> Option<&mut DictItem> {
        // SAFETY: a found entry belongs to the live dictionary that `self` borrows exclusively.
        unsafe {
            value::reovim_tv_dict_find(self.dict.as_ptr(), key.as_ptr(), key.len() as isize)
                .as_mut()
        }
    }

    #[inline]
    pub(super) fn value_mut(&mut self, key: &[u8]) -> Option<&mut Value> {
        self.item_mut(key).map(|item| &mut item.value)
    }

    /// Moves `value` under the new `key`, or releases it when the key is taken.
    fn insert(&mut self, key: &[u8], value: Value) {
        // SAFETY: the dictionary is live and `self` is the only view of it in use.
        if let Some(mut dict) = unsafe { DictMut::from_raw(self.dict.as_ptr()) } {
            dict.insert_value(key, value);
        }
    }

    fn has_watchers(&self) -> bool {
        let watchers = &self.dict().watchers;
        !core::ptr::eq(watchers.next, watchers)
    }

    /// Tells the watchers of `key` about a change; their callbacks run scripts.
    fn notify(&mut self, key: &String, new: Option<&mut Value>, old: Option<&mut Value>) {
        let raw = |value: Option<&mut Value>| value.map_or(core::ptr::null_mut(), |v| v);
        // SAFETY: the dictionary, the NUL-terminated key and both values are live; the values
        // are copied before the first callback runs.
        unsafe {
            expression::reovim_tv_dict_watcher_notify(
                self.dict.as_ptr(),
                key.data,
                raw(new),
                raw(old),
            );
        }
    }

    /// The value of `key` as an API object.
    pub(crate) fn get(&mut self, key: &String, arena: Option<&mut Arena>) -> Option<Object> {
        let value = self.value_mut(string_bytes(key))?;
        Some(vim_to_object(value, arena, true))
    }

    /// The entry of `key`, if it exists; `Err` after reporting that it cannot be changed (or
    /// deleted).
    pub(crate) fn writable_item(
        &mut self,
        key: &String,
        delete: bool,
        err: &mut Error,
    ) -> Result<Option<&mut DictItem>, ()> {
        let locked = self.dict().lock != 0;
        match self.item_mut(string_bytes(key)) {
            Some(item) => match check_dict_item_writable(item.flags, delete, key_text(key)) {
                Ok(()) => Ok(Some(item)),
                Err(message) => {
                    set_error(err, 0, &message);
                    Err(())
                }
            },
            None => check_new_dict_key_writable(locked, key.size)
                .map(|()| None)
                .map_err(|(kind, message)| set_error(err, kind, message)),
        }
    }

    /// Deletes `key` and returns its last value when `retval` asks for it.
    pub(crate) fn remove(
        &mut self,
        key: &String,
        retval: bool,
        arena: Option<&mut Arena>,
        err: &mut Error,
    ) -> Object {
        let watched = self.has_watchers();
        let mut item = match self.writable_item(key, true, err) {
            Err(()) => return nil(),
            Ok(None) => {
                report_missing_key(key, err);
                return nil();
            }
            Ok(Some(item)) => item,
        };
        if watched {
            let mut old = Value::unknown();
            item.value.clone_into(&mut old);
            self.notify(key, None, Some(&mut old));
            old.clear();
            // A watcher may have deleted the entry.
            let Some(found) = self.item_mut(string_bytes(key)) else {
                return nil();
            };
            item = found;
        }
        let last = if retval {
            vim_to_object(&mut item.value, arena, false)
        } else {
            nil()
        };
        let item: *mut DictItem = item;
        // SAFETY: the entry was just found in the live dictionary, which releases it.
        unsafe { value::reovim_tv_dict_item_remove(self.dict.as_ptr(), item) };
        last
    }

    /// Stores `object` under `key` and returns the value it replaces when `retval` asks for it.
    pub(crate) fn set(
        &mut self,
        key: &String,
        mut object: Object,
        retval: bool,
        arena: Option<&mut Arena>,
        err: &mut Error,
    ) -> Object {
        let watched = self.has_watchers();
        let checks_type = self.is_vim_scope();
        let Ok(item) = self.writable_item(key, false, err) else {
            return nil();
        };
        let mut new = Value::unknown();
        object_to_vim(&mut object, &mut new, false);
        let mut old = Value::unknown();
        let mut replaced = nil();
        if let Some(item) = item {
            if retval {
                replaced = vim_to_object(&mut item.value, arena, false);
            }
            if checks_type {
                if watched {
                    old = item.value.duplicate();
                }
                let name = until_nul(string_bytes(key));
                let outcome = evaluator::vars::store_vim_variable(item, name, &mut new, true);
                if outcome != VimStore::Assignable {
                    if outcome == VimStore::WrongType {
                        set_error(err, 1, &format_vvar_type_error(key_text(key)));
                    } else if watched {
                        let mut stored = item.value.duplicate();
                        self.notify(key, Some(&mut stored), Some(&mut old));
                        stored.clear();
                    }
                    old.clear();
                    new.clear();
                    return replaced;
                }
                old.clear();
                old = Value::unknown();
            }
            if !watched {
                item.value.clear();
                item.value = new;
                return replaced;
            }
            core::mem::swap(&mut item.value, &mut old);
            new.clone_into(&mut item.value);
        } else {
            let stored = if watched {
                let mut copy = Value::unknown();
                new.clone_into(&mut copy);
                copy
            } else {
                core::mem::take(&mut new)
            };
            // The table stores the key as a C string.
            self.insert_any(until_nul(string_bytes(key)), stored);
        }
        if watched {
            self.notify(key, Some(&mut new), Some(&mut old));
            old.clear();
            new.clear();
        }
        replaced
    }

    /// Inserts `value` as nvim does here: without the check of function names (E704).
    fn insert_any(&mut self, key: &[u8], mut value: Value) {
        if !matches!(value.kind, FUNC | PARTIAL) {
            return self.insert(key, value);
        }
        if self.item_mut(key).is_none() {
            self.insert(key, Value::unknown());
            if let Some(slot) = self.value_mut(key) {
                core::mem::swap(slot, &mut value);
            }
        }
        value.clear();
    }

    fn is_vim_scope(&self) -> bool {
        self.dict.as_ptr() == eval_host::vim_dict()
    }
}

#[cfg(test)]
mod tests {
    use super::{String, key_text, until_nul};

    fn text(bytes: &'static [u8]) -> String {
        String {
            data: bytes.as_ptr().cast_mut(),
            size: bytes.len(),
        }
    }

    #[test]
    fn a_key_is_shown_as_a_c_string() {
        assert_eq!(key_text(&text(b"foo")), b"foo");
        assert_eq!(key_text(&text(b"a\0b")), b"a");
        assert_eq!(key_text(&text(b"")), b"");
        let null = String {
            data: core::ptr::null_mut(),
            size: 0,
        };
        assert_eq!(key_text(&null), b"(null)");
        assert_eq!(until_nul(b"\0"), b"");
    }
}
