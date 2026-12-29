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
use crate::value::shared::OwnedDict;
use crate::value::window::scope_vars;
use crate::value::{
    self, Dict, DictItems, FUNC, PARTIAL, Value,
    expression::{self, evaluator, evaluator::eval_host},
};
use crate::{
    allocation::Arena,
    decoration::{ApiError as Error, ApiObject as Object, ApiString as String},
};
use core::cell::Ref;
use reovim_state::typed_refs::{buf, win};
use std::borrow::Cow;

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
    pub(crate) fn variables(self, err: &mut Error) -> Option<Variables> {
        let dict = match self {
            Self::Global => Some(eval_host::global_scope()),
            Self::Vim => Some(eval_host::vim_scope()),
            Self::Buffer(id) => scope_vars::of_buffer(find_buffer_live(id, err)?),
            Self::Window(id) => scope_vars::of_window(find_window_live(id, err)?),
            Self::Tabpage(id) => scope_vars::of_tab(find_tab_live(id, err)?),
        };
        dict.map(Variables::from)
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
        let Some(variables) = self.variables(err) else {
            return nil();
        };
        variables.get(key, arena).unwrap_or_else(|| {
            report_missing_key(key, err);
            nil()
        })
    }
}

/// A live variable dictionary.
///
/// Watchers and autoload scripts may change the dictionary, so an entry is looked up by its key
/// again after each of them and never kept.
pub(crate) struct Variables(OwnedDict);

impl From<OwnedDict> for Variables {
    fn from(dict: OwnedDict) -> Self {
        Self(dict)
    }
}

/// The text of `key` in an error message, which nvim prints as a C string.
fn key_text(key: &String) -> &[u8] {
    if key.data.is_null() {
        return b"(null)";
    }
    until_nul(string_bytes(key))
}

pub(super) fn until_nul(name: &[u8]) -> &[u8] {
    name.split(|&b| b == 0).next().unwrap_or(name)
}

pub(crate) fn report_missing_key(key: &String, err: &mut Error) {
    set_error(err, 1, &format_key_not_found(key_text(key)));
}

/// Whether `dict` has an entry for `key`; `Err` after reporting, with `shown` for the key, that it cannot
/// be changed (or deleted).
pub(crate) fn has_writable_item(
    dict: &Dict,
    key: &[u8],
    shown: &[u8],
    delete: bool,
    err: &mut Error,
) -> Result<bool, Reported> {
    let state = dict.state_of(value::name_found_by(key));
    let refusal = match state {
        Some(state) => match check_dict_item_writable(state.flags, delete, shown) {
            Ok(()) => return Ok(true),
            Err(message) => (0, Cow::Owned(message)),
        },
        None => match check_new_dict_key_writable(dict.lock.get() != 0, key.len()) {
            Ok(()) => return Ok(false),
            Err((kind, message)) => (kind, Cow::Borrowed(message)),
        },
    };
    set_error(err, refusal.0, &refusal.1);
    Err(Reported)
}

/// The caller has the error message.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reported;

impl Variables {
    /// Unwraps the underlying `OwnedDict`.
    pub(crate) fn into_owned(self) -> OwnedDict {
        self.0
    }

    /// The value of `key` as an API object. With `reuse` its texts are those of the variable, for as long as
    /// that keeps the value.
    #[inline]
    pub(super) fn object(
        &self,
        key: &[u8],
        arena: Option<&mut Arena>,
        reuse: bool,
    ) -> Option<Object> {
        Some(vim_to_object(&self.0.find_value(key)?, arena, reuse))
    }

    /// Moves `value` under the new `key`, or releases it when the key is taken.
    fn insert(&self, key: &[u8], value: Value) {
        self.0.insert(key, value);
    }

    fn has_watchers(&self) -> bool {
        self.0.is_watched()
    }

    /// Tells the watchers of `key` about a change; their callbacks run scripts.
    fn notify(&self, key: &String, new: Option<&Value>, old: Option<&Value>) {
        // They get the key as a C string: up to the first NUL.
        let name = std::ffi::CString::new(until_nul(string_bytes(key))).unwrap_or_default();
        expression::tell_watchers(&self.0, &name, new, old);
    }

    /// The value of `key` as an API object.
    #[inline]
    pub(crate) fn get(&self, key: &String, arena: Option<&mut Arena>) -> Option<Object> {
        self.object_of(string_bytes(key), arena, true)
    }

    #[inline]
    fn object_of(&self, key: &[u8], arena: Option<&mut Arena>, reuse: bool) -> Option<Object> {
        self.object(value::name_found_by(key), arena, reuse)
    }

    /// Deletes `key` and returns its last value when `retval` asks for it.
    pub(crate) fn remove(
        &self,
        key: &String,
        retval: bool,
        arena: Option<&mut Arena>,
        err: &mut Error,
    ) -> Object {
        let bytes = string_bytes(key);
        match has_writable_item(&self.0, bytes, key_text(key), true, err) {
            Err(Reported) => return nil(),
            Ok(false) => {
                report_missing_key(key, err);
                return nil();
            }
            Ok(true) => {}
        }
        let name = value::name_found_by(bytes);
        if self.has_watchers() {
            let old = self.0.find_value(name).map(Value::known);
            self.notify(key, None, old.as_ref());
            // A watcher may have deleted the entry.
            if !self.0.contains_key(name) {
                return nil();
            }
        }
        let last = if retval {
            self.object_of(bytes, arena, false).unwrap_or_else(nil)
        } else {
            nil()
        };
        if let Some(mut gone) = self.0.remove(name) {
            gone.clear();
        }
        last
    }

    /// Stores `object` under `key` and returns the value it replaces when `retval` asks for it.
    pub(crate) fn set(
        &self,
        key: &String,
        mut object: Object,
        retval: bool,
        arena: Option<&mut Arena>,
        err: &mut Error,
    ) -> Object {
        let watched = self.has_watchers();
        let bytes = string_bytes(key);
        let Ok(exists) = has_writable_item(&self.0, bytes, key_text(key), false, err) else {
            return nil();
        };
        let mut new = Value::unknown();
        object_to_vim(&mut object, &mut new, false);
        let mut old = None;
        let mut replaced = nil();
        if exists {
            if retval {
                replaced = self.object_of(bytes, arena, false).unwrap_or_else(nil);
            }
            let name = value::name_found_by(bytes);
            if eval_host::is_vim_scope(&self.0) {
                if watched {
                    old = self.0.find_value(name).map(Value::known);
                }
                let outcome = evaluator::vars::store_vim_named(name, &mut new, true);
                if outcome != VimStore::Assignable {
                    if outcome == VimStore::WrongType {
                        set_error(err, 1, &format_vvar_type_error(key_text(key)));
                    } else if watched {
                        let stored = self.0.find_value(name);
                        self.notify(key, stored.as_ref(), old.as_ref());
                    }
                    drop(old);
                    new.clear();
                    return replaced;
                }
            }
            let stored = if watched {
                new.duplicate()
            } else {
                core::mem::take(&mut new)
            };
            let gone = match self.0.place_of(name) {
                Some(at) => self.0.replace_at(at, stored),
                None => stored,
            };
            if !watched {
                drop(gone);
                return replaced;
            }
            old = Some(gone);
        } else {
            let stored = if watched {
                new.duplicate()
            } else {
                core::mem::take(&mut new)
            };
            // The table stores the key as a C string.
            self.insert_any(until_nul(bytes), stored);
        }
        if watched {
            self.notify(
                key,
                Some(&new),
                Some(old.as_ref().unwrap_or(&Value::unknown())),
            );
            drop(old);
            new.clear();
        }
        replaced
    }

    /// Inserts `value` as nvim does here: without the check of function names (E704).
    fn insert_any(&self, key: &[u8], value: Value) {
        if !matches!(value.kind(), FUNC | PARTIAL) {
            return self.insert(key, value);
        }
        let mut left = value;
        if !self.0.contains_key(key) {
            self.insert(key, Value::unknown());
            if let Some(at) = self.0.place_of(key) {
                left = self.0.replace_at(at, left);
            }
        }
        left.clear();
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
