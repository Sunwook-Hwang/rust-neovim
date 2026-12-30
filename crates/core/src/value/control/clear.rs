//! Iterative value release using an owned typed frame stack (`Vec<ClearFrame>`).
//!
//! A container is taken apart here when the value has the only reference to it: from then on its frame
//! has that one. So the depth of the data costs no depth of the stack.
//!
//! The walk visits only the values that may have others below them. A number, a text or a Blob goes
//! together with the container that holds it.
use super::expr_types::Partial;
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartialClearStage {
    Args,
    Dict,
    End,
}

impl PartialClearStage {
    #[inline]
    fn next(self) -> Option<Self> {
        match self {
            Self::Args => Some(Self::Dict),
            Self::Dict => Some(Self::End),
            Self::End => None,
        }
    }
}

enum ClearFrame {
    Dict {
        dict: OwnedDict,
        at: usize,
    },
    List {
        list: OwnedList,
        at: usize,
    },
    Partial {
        partial: Partial,
        stage: PartialClearStage,
    },
    Arguments(std::vec::IntoIter<Value>),
}

impl Value {
    /// Whether there can be nothing below this value: its container can release it. False for a value of
    /// unknown kind, which the walk reports.
    #[inline]
    pub(in crate::value) fn is_leaf(&self) -> bool {
        matches!(self.kind(), NUMBER | FLOAT | BOOL | SPECIAL | STRING | BLOB)
    }

    /// Whether nothing is below this value now: a leaf or a container without items. However many have it, its
    /// end is no recursion.
    #[inline]
    fn holds_nothing(&self) -> bool {
        match self {
            Self::List(_, list) => list.get().is_none_or(|list| list.is_empty()),
            Self::Dict(_, dict) => dict.get().is_none_or(|dict| dict.is_empty()),
            _ => self.is_leaf(),
        }
    }

    /// Whether this is a List, a Dictionary or a Blob, which has a lock of its own.
    #[inline]
    pub(in crate::value) fn is_container(&self) -> bool {
        matches!(self.kind(), LIST | DICT | BLOB)
    }

    /// Whether nothing below this value goes with it: it is a leaf, an empty container or one that others have
    /// too.
    ///
    /// Only a container whose last reference goes is looked into. So nobody can have borrowed it: who does
    /// has a reference.
    #[inline]
    pub(in crate::value) fn takes_nothing_along(&self) -> bool {
        match self {
            Self::List(_, list) => list
                .get()
                .is_none_or(|list| list.references() > 1 || list.is_empty()),
            Self::Dict(_, dict) => dict
                .get()
                .is_none_or(|dict| dict.references() > 1 || dict.is_empty()),
            _ => self.is_leaf(),
        }
    }
}

/// Where the walk through `list`, whose last reference goes, begins. `None` when it can be dropped as it is:
/// nothing is below any of its values. A container that others have as well is not passed over, for the
/// others can be later values of this list. On its own, so that a shared or an empty container does not pay
/// for the loop.
#[inline(never)]
fn first_in_list(list: &List) -> Option<usize> {
    list.look().first(|value| !value.holds_nothing())
}

/// The same for the items of a dictionary.
#[inline(never)]
fn first_in_dict(dict: &Dict) -> Option<usize> {
    let items = dict.look();
    let mut entries = items.table().entries_from(0);
    let first = entries.find(|(_, item, _)| !item.value.holds_nothing());
    first.map(|entry| entry.0)
}

/// What the walk through `list` begins with. `None`, with the list released, when it needs none.
#[inline]
fn walk_through(list: OwnedList) -> Option<ClearFrame> {
    if list.references() > 1 || list.is_empty() {
        return None;
    }
    let at = first_in_list(&list)?;
    Some(ClearFrame::List { list, at })
}

/// The same for a dictionary.
#[inline]
fn walk_through_dict(dict: OwnedDict) -> Option<ClearFrame> {
    if dict.references() > 1 || dict.is_empty() {
        return None;
    }
    let at = first_in_dict(&dict)?;
    Some(ClearFrame::Dict { dict, at })
}

/// The frame that takes the container of `value` apart. `None` when what is there could be dropped as
/// it is: it has nothing below it, or others refer to that as well.
fn frame_for(value: &mut Value) -> Option<ClearFrame> {
    match value {
        Value::List(_, list) => walk_through(list.take()?),
        Value::Dict(_, dict) => walk_through_dict(dict.take()?),
        Value::Rare(_, rare) => {
            let partial = rare.take()?.into_last_partial()?;
            let stage = PartialClearStage::Args;
            Some(ClearFrame::Partial { partial, stage })
        }
        _ => None,
    }
}

/// Releases the container that `value` has. The value is empty when that begins.
#[inline]
pub(in crate::value) fn release_container(value: &mut Value) {
    if let Value::List(_, list) = value {
        // Most of these need no walk, and then no room for a frame.
        if let Some(frame) = list.take().and_then(walk_through) {
            release_graph(frame);
        }
    } else if let Some(frame) = frame_for(value) {
        release_graph(frame);
    }
}

/// Releases what `first` has and what only that refers to. On its own, so that the release of a number
/// or of a shared container, which is most of them, does not pay for the frame of the loop.
#[inline(never)]
fn release_graph(first: ClearFrame) {
    let mut stack = vec![first];
    // What a failed call left in a container has no kind. It is reported once.
    let mut reported = false;
    while let Some(frame) = stack.last_mut() {
        let mut value = match frame {
            ClearFrame::Dict { dict, at } => {
                let next = {
                    let mut items = dict.change();
                    let place = {
                        let mut entries = items.table().entries_from(*at);
                        let next = entries.find(|(_, item, _)| !item.value.is_leaf());
                        next.map(|entry| entry.0)
                    };
                    *at = place.map_or(0, |place| place + 1);
                    let item = place.and_then(|place| items.item_at_mut(place));
                    item.map(|item| core::mem::replace(&mut item.value, Value::number(0)))
                };
                let Some(next) = next else {
                    stack.pop();
                    continue;
                };
                next
            }
            ClearFrame::List { list, at } => {
                let next = {
                    let mut values = list.items.change();
                    let skip = values.iter_from(*at).position(|value| !value.is_leaf());
                    *at += skip.map_or(0, |skip| skip + 1);
                    let slot = skip.and_then(|_| values.get_mut(*at - 1));
                    slot.map(|slot| core::mem::replace(slot, Value::number(0)))
                };
                let Some(next) = next else {
                    stack.pop();
                    continue;
                };
                next
            }
            ClearFrame::Partial { partial, stage } => {
                let cur_stage = *stage;
                if let Some(next_stage) = cur_stage.next() {
                    *stage = next_stage;
                }
                match cur_stage {
                    PartialClearStage::Args => {
                        let args = core::mem::take(&mut partial.args);
                        if !args.is_empty() {
                            stack.push(ClearFrame::Arguments(args.into_iter()));
                        }
                    }
                    PartialClearStage::Dict => {
                        let mut dict = partial.dict.take().map_or_else(Value::unknown, Value::from);
                        stack.extend(frame_for(&mut dict));
                    }
                    PartialClearStage::End => {
                        stack.pop();
                    }
                }
                continue;
            }
            ClearFrame::Arguments(args) => {
                let Some(next) = args.next() else {
                    stack.pop();
                    continue;
                };
                next
            }
        };
        // Nothing is borrowed from `stack` any more, so it may grow.
        if value.kind() == UNKNOWN {
            if !core::mem::replace(&mut reported, true) {
                let place = c"_typval_encode_nothing_convert_one_value()";
                crate::message::internal_error(place);
            }
            continue;
        }
        stack.extend(frame_for(&mut value));
    }
}

#[cfg(test)]
mod tests {
    use super::PartialClearStage;
    use crate::value::Value;
    use crate::value::expr_types::Partial;
    use crate::value::function::{FunctionName, PartialFunction};
    use crate::value::shared::{OwnedDict, OwnedList};
    use reovim_base::heap_text::HeapText;

    #[test]
    fn partial_clear_stage_advances_in_order() {
        assert_eq!(
            PartialClearStage::Args.next(),
            Some(PartialClearStage::Dict)
        );
        assert_eq!(PartialClearStage::Dict.next(), Some(PartialClearStage::End));
        assert_eq!(PartialClearStage::End.next(), None);
    }

    #[test]
    fn a_deep_nesting_goes_without_recursion() {
        let kept = OwnedList::new();
        let mut value = Value::from(kept.clone());
        for _ in 0..200_000 {
            let list = OwnedList::new();
            list.append_owned(value);
            value = list.into();
        }
        value.clear();
        assert_eq!(kept.references(), 1);
    }

    /// A list in a list and so on, and the one at the bottom.
    fn deep() -> (OwnedList, OwnedList) {
        let kept = OwnedList::new();
        let mut list = kept.clone();
        for _ in 0..200_000 {
            let outer = OwnedList::new();
            outer.append_owned(list.into());
            list = outer;
        }
        (list, kept)
    }

    /// Whatever has the last reference, and however it goes: its values go by the walk.
    #[test]
    fn a_deep_nesting_that_nobody_clears_goes_without_recursion() {
        let ends: [fn(OwnedList); 8] = [
            drop,
            |list| drop(Value::from(list)),
            |list| drop(vec![Value::number(1), list.into()]),
            |list| drop(Some(Box::new([Value::from(list), Value::unknown()]))),
            |list| {
                let dict = OwnedDict::new();
                dict.insert(b"a", list.into());
                drop(dict);
            },
            |list| {
                let mut partial = Partial::of(PartialFunction::Named(FunctionName::counted(
                    HeapText::copy_of(b""),
                )));
                partial.args = vec![list.into()];
                drop(partial);
            },
            |list| {
                // A reader is the last one that has the values.
                let values = list.items.read();
                drop(list);
                drop(values);
            },
            |list| {
                let outer = OwnedList::new();
                outer.append_owned(list.into());
                drop(outer.items.replace(0, Value::number(1)));
            },
        ];
        for end in ends {
            let (list, kept) = deep();
            end(list);
            assert_eq!(kept.references(), 1);
        }
    }

    #[test]
    fn a_container_that_a_list_has_twice_is_no_recursion() {
        let kept = OwnedList::new();
        let mut value = Value::from(kept.clone());
        for _ in 0..200_000 {
            let list = OwnedList::new();
            list.append_owned(value.duplicate());
            list.append_owned(value);
            value = list.into();
        }
        value.clear();
        assert_eq!(kept.references(), 1);
    }
}
