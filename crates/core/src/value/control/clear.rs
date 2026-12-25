//! Iterative value release using an owned typed frame stack (`Vec<ClearFrame>`).
//!
//! A container leaves the value that referred to it before its frame is pushed: from then on the
//! frame has the reference, and a cycle in the data finds an empty value.
use super::*;
use crate::hashtab::HashItem;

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
        item: *mut ListItem,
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

/// Gives back one of several references to a container. False when it is the last one, or when the
/// container has items and this release is already at work on it.
fn give_back(refs: &mut i32, empty: bool, being_released: bool) -> bool {
    let shared = *refs > 1 && (empty || !being_released);
    if shared {
        *refs -= 1;
    }
    shared
}

// A shared container is detached without constructing a frame that would be
// immediately popped. Empty containers skip copy-ID checking in Native too.
#[inline]
fn detach_shared(value: &mut Value, copy_id: i32) -> bool {
    let detached = match value.payload() {
        TypedPayload::List(list) => {
            // SAFETY: a List value holds null or a live list.
            unsafe { list.as_mut() }.is_some_and(|list| {
                give_back(&mut list.refs, list.len == 0, list.copy_id == copy_id)
            })
        }
        TypedPayload::Dict(dict) => {
            // SAFETY: a Dictionary value holds null or a live dictionary.
            unsafe { dict.as_mut() }.is_some_and(|dict| {
                give_back(
                    &mut dict.refs,
                    dict.table.used == 0,
                    dict.copy_id == copy_id,
                )
            })
        }
        _ => false,
    };
    if detached {
        value.forget_payload();
        value.lock = 0;
    }
    detached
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

/// Releases an item of a container. False for a value that no container may hold.
fn one(stack: &mut Vec<ClearFrame>, value: &mut Value, copy_id: i32) -> bool {
    if value.kind == UNKNOWN {
        // Only the top level may be unknown, and does not get here.
        crate::message::internal_error(c"_typval_encode_nothing_convert_one_value()");
        return false;
    }
    if !clear_scalar_ref(value) && !detach_shared(value, copy_id) {
        release(stack, value, copy_id);
    }
    true
}

/// Releases what `value`, no scalar and no shared container, holds, or pushes the frame that will.
fn release(stack: &mut Vec<ClearFrame>, value: &mut Value, copy_id: i32) {
    let payload = value.payload();
    // SAFETY: the value owns the reference that its payload stands for. It is released here, or by
    // the frame that is pushed, and the value forgets it below. A container that is not null is live.
    unsafe {
        match payload {
            TypedPayload::Text(text) => crate::allocation::xfree(text.cast()),
            TypedPayload::Blob(blob) => reovim_tv_blob_unref(blob),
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
                if list_len(list) == 0 {
                    reovim_tv_list_unref(list);
                } else if (*list).copy_id == copy_id {
                    // A cycle: the frame further up releases the list.
                    return;
                } else {
                    stack.push(ClearFrame::List {
                        list,
                        item: (*list).first,
                        saved_copy_id: core::mem::replace(&mut (*list).copy_id, copy_id),
                    });
                }
            }
            TypedPayload::Dict(dict) => {
                if let Some(dict) = dict.as_mut() {
                    if dict.table.used != 0 && dict.copy_id == copy_id {
                        return;
                    }
                    release_dict(stack, dict, copy_id);
                }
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
    if clear_scalar_ref(value) {
        return 1;
    }
    let copy_id = crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_copy_id();
    i32::from(detach_shared(value, copy_id) || release_graph(value, copy_id))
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
                    ptr::addr_of_mut!((*item).value)
                }
                ClearFrame::List {
                    list,
                    item,
                    saved_copy_id,
                } => {
                    let cur = *item;
                    if cur.is_null() {
                        (**list).copy_id = *saved_copy_id;
                        reovim_tv_list_unref(*list);
                        stack.pop();
                        continue;
                    }
                    *item = (*cur).next;
                    ptr::addr_of_mut!((*cur).value)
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
