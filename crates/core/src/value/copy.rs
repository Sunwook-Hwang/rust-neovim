//! Copies of lists, dictionaries and what they hold.
use super::owned::{OwnedDict, OwnedList};
use super::{Dict, List, TypedPayload, Value, duplicate_bytes};
use reovim_base::conversion::Conversion;
use reovim_base::editor_globals::got_int;

/// How deep containers may lie in each other for a copy of all of them.
const MAX_DEPTH: usize = 100;

/// One copy under way.
pub struct Copying<'a> {
    /// Turns the texts and the keys into another encoding.
    conversion: Option<&'a Conversion>,
    /// The containers inside are copied too, not shared.
    deep: bool,
    /// Marks the containers that have a copy, which is used wherever they come up again. One with a
    /// single reference does not. 0 when each place gets a copy of its own.
    id: i32,
    depth: usize,
    /// The copies so far. A container that is marked knows the place of its copy.
    lists: Vec<OwnedList>,
    dicts: Vec<OwnedDict>,
}

impl<'a> Copying<'a> {
    pub fn new(conversion: Option<&'a Conversion>, deep: bool, id: i32) -> Self {
        Self {
            conversion: conversion.filter(|conversion| !conversion.is_none()),
            deep,
            id,
            depth: 0,
            lists: Vec::new(),
            dicts: Vec::new(),
        }
    }

    /// A value to put into the copy of a container.
    #[inline]
    fn item(&mut self, value: &Value) -> Option<Value> {
        if self.deep {
            self.value(value)
        } else {
            Some(value.duplicate())
        }
    }

    /// `var_item_copy()`: a copy of `value` that is not locked. A container is copied even when those
    /// inside it are shared. `None` when it could not be copied, after the error message.
    pub fn value(&mut self, value: &Value) -> Option<Value> {
        if self.depth >= MAX_DEPTH {
            crate::message::emsg_cstr(c"E698: Variable nested too deep for making a copy");
            return None;
        }
        self.depth += 1;
        let copy = match value.payload() {
            TypedPayload::Text(_) => Some(self.text(value)),
            TypedPayload::List(_) => match value.as_list() {
                Some(list) => self.list(list).map(Value::from),
                None => Some(value.duplicate()),
            },
            TypedPayload::Dict(_) => match value.as_dict() {
                Some(dict) => self.dict(dict).map(Value::from),
                None => Some(value.duplicate()),
            },
            TypedPayload::Blob(_) => {
                let mut copy = Value::unknown();
                copy.copy_blob_from(value.as_blob());
                Some(copy)
            }
            TypedPayload::Unknown => {
                crate::message::semsg_fmt(
                    c"E685: Internal error: %s",
                    &[crate::message::FormatArg::Str(c"var_item_copy(UNKNOWN)")],
                );
                None
            }
            _ => Some(value.duplicate()),
        };
        self.depth -= 1;
        copy
    }

    /// A text that cannot be converted stays as it is.
    fn text(&self, value: &Value) -> Value {
        let converted = self
            .conversion
            .zip(value.as_text())
            .and_then(|(conversion, text)| conversion.convert(text.to_bytes()));
        converted.map_or_else(
            || value.duplicate(),
            |text| Value::new(TypedPayload::Text(duplicate_bytes(&text))),
        )
    }

    /// A copy of `source`, or the one that was made already. After CTRL-C it is not complete.
    pub fn list(&mut self, source: &List) -> Option<OwnedList> {
        let comes_again = self.id != 0 && source.refs.get() != 1;
        if comes_again
            && source.copy_id.get() == self.id
            && let Some(copy) = self.lists.get(source.copy_at.get())
        {
            return Some(copy.clone());
        }
        let mut copy = OwnedList::with_capacity(source.items.len() as isize);
        if comes_again {
            source.copy_id.set(self.id);
            source.copy_at.set(self.lists.len());
            self.lists.push(copy.clone());
        }
        if self.deep {
            for value in source {
                if got_int() {
                    break;
                }
                copy.append_owned(self.value(value)?);
            }
        } else if !got_int() {
            // Nothing runs in between that could notice a CTRL-C.
            copy.items.extend_copies(source.iter());
        }
        Some(copy)
    }

    /// As [`Self::list`]. `None` after CTRL-C.
    pub fn dict(&mut self, source: &Dict) -> Option<OwnedDict> {
        let comes_again = self.id != 0 && source.refs.get() != 1;
        if comes_again
            && source.copy_id.get() == self.id
            && let Some(copy) = self.dicts.get(source.copy_at.get())
        {
            return Some(copy.clone());
        }
        let mut copy = OwnedDict::new();
        if comes_again {
            source.copy_id.set(self.id);
            source.copy_at.set(self.dicts.len());
            self.dicts.push(copy.clone());
        }
        for (item, hash) in source.items() {
            if got_int() {
                break;
            }
            let name = item.name().to_bytes();
            let converted = self
                .conversion
                .and_then(|conversion| conversion.convert(name));
            // A value that cannot be copied ends the copy of this dictionary without an error of its own.
            let Some(value) = self.item(&item.value) else {
                break;
            };
            let added = match converted {
                Some(name) => copy.insert(&name, value),
                None => copy.insert_hashed(name, hash, value),
            };
            if !added {
                break;
            }
        }
        (!got_int()).then_some(copy)
    }
}

impl List {
    /// A list with the same values. The containers among them are shared.
    pub fn copy(&self, copy_id: i32) -> Option<OwnedList> {
        Copying::new(None, false, copy_id).list(self)
    }

    /// `a + b`: a list with the values of both. `None` when neither is a list.
    pub fn concat(a: Option<&Self>, b: Option<&Self>) -> Option<OwnedList> {
        let (first, second) = (a.or(b)?, a.and(b));
        let mut sum = first.copy(0)?;
        if let Some(second) = second {
            sum.items.extend_copies(second.iter());
        }
        Some(sum)
    }
}
