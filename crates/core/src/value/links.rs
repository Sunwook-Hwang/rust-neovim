//! What a container leads to, for the garbage collection.

use core::cell::Cell;

use super::shared::{OwnedDict, OwnedList};
use super::{Dict, List, Value, ValueView};

/// The containers that were marked and whose values are still to be looked at.
pub struct Links {
    id: i32,
    dicts: Vec<OwnedDict>,
    lists: Vec<OwnedList>,
    /// Funcrefs and partials: what they lead to is up to the caller.
    functions: Vec<Value>,
}

/// What is still to be looked at.
pub enum Link {
    Function(Value),
    /// A dictionary, whose items were looked at.
    Dict(OwnedDict),
    /// A list, whose values were looked at.
    List,
}

impl Links {
    #[must_use]
    pub const fn new(id: i32) -> Self {
        Self {
            id,
            dicts: Vec::new(),
            lists: Vec::new(),
            functions: Vec::new(),
        }
    }

    /// The mark.
    #[must_use]
    pub const fn id(&self) -> i32 {
        self.id
    }

    /// Marks the container in `value`, which is new then.
    pub fn value(&mut self, value: &Value) {
        match value.view() {
            ValueView::Dict(Some(dict)) => self.dict(dict),
            ValueView::List(Some(list)) => {
                if self.is_new(&list.copy_id) {
                    self.lists.push(list.clone());
                }
            }
            ValueView::Func(Some(_)) | ValueView::Partial(Some(_)) => {
                self.functions.push(value.counted());
            }
            _ => {}
        }
    }

    pub fn dict(&mut self, dict: &OwnedDict) {
        if self.is_new(&dict.copy_id) {
            self.dicts.push(dict.clone());
        }
    }

    /// Whether `copy_id` does not have the mark yet, which it gets.
    pub fn is_new(&self, copy_id: &Cell<i32>) -> bool {
        copy_id.replace(self.id) != self.id
    }

    pub fn items_of(&mut self, dict: &Dict) {
        for (item, _) in dict.look().items() {
            self.value(&item.value);
        }
    }

    pub fn values_of(&mut self, list: &List) {
        for value in list.look().iter() {
            self.value(value);
        }
    }

    /// Looks at the next one of what was marked.
    pub fn follow(&mut self) -> Option<Link> {
        if let Some(function) = self.functions.pop() {
            return Some(Link::Function(function));
        }
        if let Some(dict) = self.dicts.pop() {
            self.items_of(&dict);
            return Some(Link::Dict(dict));
        }
        let list = self.lists.pop()?;
        self.values_of(&list);
        Some(Link::List)
    }
}
