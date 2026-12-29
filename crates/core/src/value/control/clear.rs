//! Iterative value release using an owned typed frame stack (`Vec<ClearFrame>`).
//!
//! A container is taken apart here when the value has the only reference to it: from then on its frame
//! has that one. So the depth of the data costs no depth of the stack.
//!
//! The walk visits only the values that may have others below them. A number, a text or a Blob goes
//! together with the container that holds it.
use super::expr_types::Partial;
use super::*;
use core::ops::ControlFlow;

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
        matches!(self.kind, NUMBER | FLOAT | BOOL | SPECIAL | STRING | BLOB)
    }

    /// Whether this is a List, a Dictionary or a Blob, which has a lock of its own.
    #[inline]
    pub(in crate::value) fn is_container(&self) -> bool {
        matches!(self.kind, LIST | DICT | BLOB)
    }

    /// Whether nothing below this value goes with it: it is a leaf, an empty container or one that others have
    /// too.
    ///
    /// Only a container whose last reference goes is looked into. So nobody can have borrowed it: who does
    /// has a reference.
    #[inline]
    fn takes_nothing_along(&self) -> bool {
        match self.kind {
            LIST => self
                .as_list()
                .is_none_or(|list| list.references() > 1 || list.is_empty()),
            DICT => self
                .as_dict()
                .is_none_or(|dict| dict.references() > 1 || dict.is_empty()),
            _ => self.is_leaf(),
        }
    }
}

/// Whether none of the values in `list`, whose last reference goes, takes another container along. On its
/// own, so that a shared container does not pay for the loop.
#[inline(never)]
fn is_flat_list(list: &List) -> bool {
    list.look()
        .iter()
        .try_each(|value| match value.takes_nothing_along() {
            true => ControlFlow::Continue(()),
            false => ControlFlow::Break(()),
        })
        .is_continue()
}

/// The frame that takes the container of `payload` apart. `None` when what is there could be dropped as
/// it is: it has nothing below it, or others refer to that as well.
fn frame_for(payload: OwnedPayload) -> Option<ClearFrame> {
    match payload {
        OwnedPayload::List(Some(list)) if list.references() <= 1 && !is_flat_list(&list) => {
            Some(ClearFrame::List { list, at: 0 })
        }
        OwnedPayload::Dict(Some(dict)) if dict.references() <= 1 && !dict.is_empty() => {
            Some(ClearFrame::Dict { dict, at: 0 })
        }
        OwnedPayload::Partial(Some(partial)) => {
            let partial = partial.into_last().ok()?;
            let stage = PartialClearStage::Args;
            Some(ClearFrame::Partial { partial, stage })
        }
        _ => None,
    }
}

/// Releases what `value`, which is no scalar, refers to. The value keeps its kind and is empty.
#[inline(never)]
pub(in crate::value) fn release_payload(value: &mut Value) {
    value.lock = 0;
    if let Some(frame) = frame_for(value.take_owned()) {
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
                        let dict = OwnedPayload::Dict(partial.dict.take());
                        stack.extend(frame_for(dict));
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
        if value.kind == UNKNOWN {
            if !core::mem::replace(&mut reported, true) {
                let place = c"_typval_encode_nothing_convert_one_value()";
                crate::message::internal_error(place);
            }
            continue;
        }
        stack.extend(frame_for(value.take_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::PartialClearStage;
    use crate::value::{Value, shared::OwnedList};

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
}
