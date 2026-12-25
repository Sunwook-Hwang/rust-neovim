//! Iterative value release using an owned typed frame stack (`Vec<ClearFrame>`).
//!
//! A container leaves the value that referred to it before its frame is pushed: from then on the
//! frame has the reference, and a cycle in the data finds an empty value.
//!
//! The walk visits only the values that may have others below them. A number, a text or a Blob goes
//! together with the container that holds it.
use super::*;
use crate::hashtab::HashItem;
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
        dict: *mut Dict,
        slot: *mut HashItem,
        todo: usize,
        saved_copy_id: i32,
    },
    List {
        list: *mut List,
        at: usize,
        saved_copy_id: i32,
    },
    Partial {
        partial: *mut Partial,
        stage: PartialClearStage,
    },
    Arguments {
        next: *mut Value,
        todo: usize,
    },
}

impl Value {
    /// Whether there can be nothing below this value: its container can release it. False for a value of
    /// unknown kind, which the walk reports.
    #[inline]
    pub(super) fn is_leaf(&self) -> bool {
        matches!(self.kind, NUMBER | FLOAT | BOOL | SPECIAL | STRING | BLOB)
    }

    /// Whether nothing is below this value now: a leaf or a container without items.
    #[inline]
    fn holds_nothing(&self) -> bool {
        match self.kind {
            LIST => self.as_list().is_none_or(|list| list.items.is_empty()),
            DICT => self.as_dict().is_none_or(|dict| dict.table.used == 0),
            _ => self.is_leaf(),
        }
    }
}

/// Gives back one of several references to a container. False when it is the last one, or when the
/// container has items and this release is already at work on it.
fn give_back(refs: &mut i32, empty: bool, being_released: bool) -> bool {
    let shared = *refs > 1 && (empty || !being_released);
    if shared {
        *refs -= 1;
    }
    shared
}

/// Releases the reference to `dict` that the caller took out of a value or partial: at once when
/// the dictionary is empty, else after its items.
fn release_dict(stack: &mut Vec<ClearFrame>, dict: &mut Dict, copy_id: i32) {
    if dict.table.used == 0 {
        // SAFETY: the caller gives up its reference to the live dictionary.
        unsafe { reovim_tv_dict_unref(dict) };
        return;
    }
    let saved_copy_id = core::mem::replace(&mut dict.copy_id, copy_id);
    stack.push(ClearFrame::Dict {
        slot: dict.table.array,
        todo: dict.table.used,
        dict,
        saved_copy_id,
    });
}

/// Gives back the last reference to `list` when none of its values holds another. False, with nothing done,
/// when one is not. On its own, so that a shared container does not pay for the loop.
#[inline(never)]
fn release_leaves(list: &mut List) -> bool {
    let flat = list
        .iter()
        .try_each(|value| match value.holds_nothing() {
            true => ControlFlow::Continue(()),
            false => ControlFlow::Break(()),
        })
        .is_continue();
    if flat {
        // SAFETY: the caller gives up its reference to the live list.
        unsafe { reovim_tv_list_unref(list) };
    }
    flat
}

/// Releases a value when that takes no walk over what is below it: a text, a Blob, a flat List,
/// an empty Dictionary, or one of several references to a container. False, with nothing done, for
/// any other.
/// `walk` is the copy ID of the release that is at work, if one is.
fn release_at_once(value: &mut Value, walk: Option<i32>) -> bool {
    // SAFETY: the value owns its text and one reference to its container, which is null or live,
    // and forgets both below.
    unsafe {
        match value.payload() {
            TypedPayload::Text(text) => crate::allocation::xfree(text.cast()),
            TypedPayload::Blob(blob) => reovim_tv_blob_unref(blob),
            TypedPayload::List(list) => match list.as_mut() {
                Some(list) if !list.items.is_empty() => {
                    if !give_back(&mut list.refs, false, walk == Some(list.copy_id))
                        && !release_leaves(list)
                    {
                        return false;
                    }
                }
                _ => reovim_tv_list_unref(list),
            },
            TypedPayload::Dict(dict) => match dict.as_mut() {
                Some(dict) if dict.table.used != 0 => {
                    if !give_back(&mut dict.refs, false, walk == Some(dict.copy_id)) {
                        return false;
                    }
                }
                Some(dict) => reovim_tv_dict_unref(dict),
                None => {}
            },
            _ => return false,
        }
    }
    value.forget_payload();
    value.lock = 0;
    true
}

/// Releases an item of a container. False for a value that no container may hold.
fn one(stack: &mut Vec<ClearFrame>, value: &mut Value, copy_id: i32) -> bool {
    if value.kind == UNKNOWN {
        // Only the top level may be unknown, and does not get here.
        crate::message::internal_error(c"_typval_encode_nothing_convert_one_value()");
        return false;
    }
    if !clear_scalar_ref(value) && !release_at_once(value, Some(copy_id)) {
        release(stack, value, copy_id);
    }
    true
}

/// Releases what `value` holds, which [`release_at_once`] left, or pushes the frame that will.
fn release(stack: &mut Vec<ClearFrame>, value: &mut Value, copy_id: i32) {
    let payload = value.payload();
    // SAFETY: the value owns the reference that its payload stands for. It is released here, or by
    // the frame that is pushed, and the value forgets it below. A container that is not null is live.
    unsafe {
        match payload {
            TypedPayload::Func(name) => {
                if !name.is_null() {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_unref(
                        core::ffi::CStr::from_ptr(name.cast()),
                    );
                }
                if name.cast_const() != crate::value::typval_retired::ctrl_hf::empty_string() {
                    crate::allocation::xfree(name.cast());
                }
            }
            TypedPayload::Partial(partial) => {
                if let Some(shared) = partial.as_ref().filter(|partial| partial.refs.get() > 1) {
                    shared.refs.update(|refs| refs - 1);
                } else if !partial.is_null() {
                    let stage = PartialClearStage::Args;
                    stack.push(ClearFrame::Partial { partial, stage });
                }
            }
            TypedPayload::List(list) => {
                if (*list).copy_id == copy_id {
                    // A cycle: the frame further up releases the list.
                    return;
                }
                stack.push(ClearFrame::List {
                    list,
                    at: 0,
                    saved_copy_id: core::mem::replace(&mut (*list).copy_id, copy_id),
                });
            }
            TypedPayload::Dict(dict) => {
                if (*dict).copy_id == copy_id {
                    return;
                }
                release_dict(stack, &mut *dict, copy_id);
            }
            _ => unreachable!(),
        }
    }
    value.forget_payload();
    value.lock = 0;
}

/// # Safety
/// Value owns its Native references, and host callbacks/allocator remain live
/// throughout release. Container graph may contain shared or cyclic references.
pub unsafe extern "C" fn reovim_value_clear_full(value: *mut Value) -> i32 {
    // SAFETY: Caller guarantees `value` is null or a live exclusively accessible `Value`
    // whose container graph is owned on the editor main thread.
    let Some(value) = (unsafe { value.as_mut() }) else {
        return 1;
    };
    if clear_scalar_ref(value) || release_at_once(value, None) {
        return 1;
    }
    let copy_id = crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_copy_id();
    i32::from(release_graph(value, copy_id))
}

/// Releases `value` and what only it refers to. On its own, so that the release of a number or of
/// a shared container, which is most of them, does not pay for the frame of the loop.
#[inline(never)]
fn release_graph(value: &mut Value, copy_id: i32) -> bool {
    let mut stack = Vec::new();
    release(&mut stack, value, copy_id);
    let mut ok = true;
    // SAFETY: every frame has a reference to its container, so the container and the items that the
    // frame points to live until the frame ends.
    unsafe {
        while ok {
            let Some(frame) = stack.last_mut() else {
                break;
            };
            let leaf = match frame {
                ClearFrame::Dict {
                    dict,
                    slot,
                    todo,
                    saved_copy_id,
                } => {
                    if *todo == 0 {
                        (**dict).copy_id = *saved_copy_id;
                        reovim_tv_dict_unref(*dict);
                        stack.pop();
                        continue;
                    }
                    let mut cur = *slot;
                    while (*cur).key.is_null() || (*cur).key == crate::value::host::removed() {
                        cur = cur.add(1);
                    }
                    let item = dict_slot_item(cur);
                    *slot = cur.add(1);
                    *todo -= 1;
                    if (*item).value.is_leaf() {
                        continue;
                    }
                    ptr::addr_of_mut!((*item).value)
                }
                ClearFrame::List {
                    list,
                    at,
                    saved_copy_id,
                } => {
                    // The value stays where it is until its own release is over: this frame has the
                    // last reference to the list, so nothing changes the list in between.
                    let items = &mut (**list).items;
                    let skip = items.iter_from(*at).position(|value| !value.is_leaf());
                    let place = skip.map(|skip| *at + skip);
                    let Some((place, cur)) = place.and_then(|at| Some((at, items.get_mut(at)?)))
                    else {
                        (**list).copy_id = *saved_copy_id;
                        reovim_tv_list_unref(*list);
                        stack.pop();
                        continue;
                    };
                    *at = place + 1;
                    ptr::from_mut(cur)
                }
                ClearFrame::Partial { partial, stage } => {
                    let partial = *partial;
                    let cur_stage = *stage;
                    if let Some(next_stage) = cur_stage.next() {
                        *stage = next_stage;
                    }
                    match cur_stage {
                        PartialClearStage::Args => {
                            if (*partial).argc > 0 {
                                let next = (*partial).argv;
                                let todo = (*partial).argc as usize;
                                stack.push(ClearFrame::Arguments { next, todo });
                            }
                        }
                        PartialClearStage::Dict => {
                            if let Some(dict) = (*partial).dict.as_mut() {
                                let empty = dict.table.used == 0;
                                let being_released = dict.copy_id == copy_id;
                                // Of a cycle, the frame further up releases the dictionary.
                                let cycle = !empty && being_released;
                                if !cycle && !give_back(&mut dict.refs, empty, being_released) {
                                    release_dict(&mut stack, dict, copy_id);
                                }
                            }
                            (*partial).dict = ptr::null_mut();
                        }
                        PartialClearStage::End => {
                            stack.pop();
                            (*partial).argc = 0;
                            assert!((*partial).refs.get() <= 1);
                            crate::upcalls_l4_eval::reovim_upcall_l4e_e_partial_unref(
                                partial.cast(),
                            );
                        }
                    }
                    continue;
                }
                ClearFrame::Arguments { next, todo } => {
                    if *todo == 0 {
                        stack.pop();
                        continue;
                    }
                    let arg = *next;
                    *next = arg.add(1);
                    *todo -= 1;
                    arg
                }
            };
            // Frame borrow is dropped before calling `one` so `stack` may reallocate freely.
            ok = one(&mut stack, &mut *leaf, copy_id);
        }
    }
    ok
}

pub unsafe fn tv_clear(value: *mut Value) {
    // SAFETY: Caller guarantees `value` is null or a valid owned `Value`.
    let result = unsafe { reovim_value_clear_full(value) };
    debug_assert_eq!(result, 1);
}

#[cfg(test)]
mod tests {
    use super::{PartialClearStage, give_back};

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
    fn a_reference_goes_back_unless_it_is_the_last_or_part_of_a_cycle() {
        for (refs, empty, being_released, left) in [
            (3, false, false, Some(2)),
            (3, true, true, Some(2)),
            (3, false, true, None),
            (1, true, false, None),
        ] {
            let mut count = refs;
            assert_eq!(give_back(&mut count, empty, being_released), left.is_some());
            assert_eq!(count, left.unwrap_or(refs));
        }
    }
}
