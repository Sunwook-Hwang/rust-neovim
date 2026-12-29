//! Copies of lists, dictionaries and what they hold.
use super::shared::{OwnedDict, OwnedList};
use super::{OwnedValue, Value, ValueView};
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

    /// The copy of what [`below`] gave. When the containers inside are copied too, one that lies in
    /// another has one reference more than script code gave it.
    #[inline]
    fn item(&mut self, value: OwnedValue) -> Option<Value> {
        if self.deep {
            self.copy(&value, 1)
        } else {
            Some(value.into_inner())
        }
    }

    /// `var_item_copy()`: a copy of `value` that is not locked. A container is copied even when those
    /// inside it are shared. `None` when it could not be copied, after the error message.
    pub fn value(&mut self, value: &Value) -> Option<Value> {
        self.copy(value, 0)
    }

    /// [`Self::value`], where `held` references to the container in `value` are ours.
    fn copy(&mut self, value: &Value, held: usize) -> Option<Value> {
        if self.depth >= MAX_DEPTH {
            crate::message::emsg_cstr(c"E698: Variable nested too deep for making a copy");
            return None;
        }
        self.depth += 1;
        let copy = match value.view() {
            ValueView::Text(_) => Some(self.text(value)),
            ValueView::List(Some(list)) => self.list_held(list, held).map(Value::from),
            ValueView::Dict(Some(dict)) => self.dict_held(dict, held).map(Value::from),
            ValueView::Blob(_) => {
                let mut copy = Value::unknown();
                copy.copy_blob_from(value.as_blob());
                Some(copy)
            }
            ValueView::Unknown => {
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
            |text| crate::value::Value::string(Some(&text)),
        )
    }

    /// A copy of `source`, or the one that was made already. After CTRL-C it is not complete.
    pub fn list(&mut self, source: &OwnedList) -> Option<OwnedList> {
        self.list_held(source, 0)
    }

    fn list_held(&mut self, source: &OwnedList, held: usize) -> Option<OwnedList> {
        let comes_again = self.id != 0 && source.references() - held != 1;
        if comes_again
            && source.copy_id.get() == self.id
            && let Some(copy) = self.lists.get(source.copy_at.get())
        {
            return Some(copy.clone());
        }
        let copy = OwnedList::with_capacity(source.items.len() as isize);
        if comes_again {
            source.copy_id.set(self.id);
            source.copy_at.set(self.lists.len());
            self.lists.push(copy.clone());
        }
        if !self.deep {
            // Nothing runs in between that could notice a CTRL-C.
            if !got_int() {
                copy.items.change().extend_copies(source.look().iter());
            }
            return Some(copy);
        }
        let mut at = 0;
        while !got_int() {
            // The leaves go over at once. Nobody looks at the list while something that can show a
            // message is copied, which can run script code.
            let next = {
                let values = source.look();
                let mut to = copy.items.change();
                let mut left = values.iter_from(at);
                loop {
                    let next = left.next();
                    at += 1;
                    match next {
                        Some(value) if self.is_plain(value) => _ = to.push(self.plain(value)),
                        next => break next.map(|value| OwnedValue(value.duplicate())),
                    }
                }
            };
            let Some(next) = next else { break };
            copy.append_owned(self.item(next)?);
        }
        Some(copy)
    }

    /// Whether the copy of `value` runs nothing and shows no message.
    #[inline]
    fn is_plain(&self, value: &Value) -> bool {
        self.depth < MAX_DEPTH && value.is_leaf()
    }

    /// The copy of a value for which [`Self::is_plain`] holds.
    #[inline]
    fn plain(&self, value: &Value) -> Value {
        match value.view() {
            ValueView::Text(_) if self.conversion.is_some() => self.text(value),
            ValueView::Blob(blob) if self.deep => {
                let mut copy = Value::unknown();
                copy.copy_blob_from(blob);
                copy
            }
            _ => value.duplicate(),
        }
    }

    /// As [`Self::list`]. `None` after CTRL-C.
    pub fn dict(&mut self, source: &OwnedDict) -> Option<OwnedDict> {
        self.dict_held(source, 0)
    }

    fn dict_held(&mut self, source: &OwnedDict, held: usize) -> Option<OwnedDict> {
        let comes_again = self.id != 0 && source.references() - held != 1;
        if comes_again
            && source.copy_id.get() == self.id
            && let Some(copy) = self.dicts.get(source.copy_at.get())
        {
            return Some(copy.clone());
        }
        let copy = OwnedDict::new();
        if comes_again {
            source.copy_id.set(self.id);
            source.copy_at.set(self.dicts.len());
            self.dicts.push(copy.clone());
        }
        let mut at = 0;
        while !got_int() {
            // As in `list_held`. A function may be refused, with a message.
            let next = {
                let items = source.look();
                let mut left = items.table().entries_from(at);
                loop {
                    let Some((place, item, hash)) = left.next() else {
                        break None;
                    };
                    at = place + 1;
                    let name = item.name_bytes();
                    let is_plain =
                        self.is_plain(&item.value) || (!self.deep && item.value.is_container());
                    if self.conversion.is_none() && is_plain {
                        copy.insert_hashed(name, hash, self.plain(&item.value));
                    } else {
                        break Some((
                            item.name().to_owned(),
                            hash,
                            OwnedValue(item.value.duplicate()),
                        ));
                    }
                }
            };
            let Some((name, hash, value)) = next else {
                break;
            };
            let name = name.to_bytes();
            let converted = self
                .conversion
                .and_then(|conversion| conversion.convert(name));
            // A value that cannot be copied ends the copy of this dictionary without an error of its own.
            let Some(value) = self.item(value) else {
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

impl OwnedList {
    /// A list with the same values. The containers among them are shared.
    pub fn copy(&self, copy_id: i32) -> Option<OwnedList> {
        Copying::new(None, false, copy_id).list(self)
    }

    /// `a + b`: a list with the values of both. `None` when neither is a list.
    pub fn concat(a: Option<&Self>, b: Option<&Self>) -> Option<OwnedList> {
        let (first, second) = (a.or(b)?, a.and(b));
        let sum = first.copy(0)?;
        if let Some(second) = second {
            sum.items.change().extend_copies(second.look().iter());
        }
        Some(sum)
    }
}
