//! Iterative value release using an owned typed frame stack (`Vec<ClearFrame>`).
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
        value: *mut Value,
        dict: *mut Dict,
        location: *mut *mut Dict,
        slot: *mut HashItem,
        todo: usize,
        saved_copy_id: i32,
    },
    List {
        value: *mut Value,
        list: *mut List,
        item: *mut ListItem,
        saved_copy_id: i32,
    },
    Partial {
        value: *mut Value,
        partial: *mut Partial,
        stage: PartialClearStage,
    },
    Arguments {
        next: *mut Value,
        todo: usize,
    },
}

enum DictSlot<'a> {
    Value(&'a mut Value),
    Field(&'a mut *mut Dict),
}

fn push_dict_frame(stack: &mut Vec<ClearFrame>, slot: DictSlot<'_>, copy_id: i32) {
    let (value, location): (*mut Value, *mut *mut Dict) = match slot {
        DictSlot::Value(val) => {
            val.lock = 0;
            let dict_ptr = ptr::addr_of_mut!(val.data.dict);
            (val, dict_ptr)
        }
        DictSlot::Field(loc) => (ptr::null_mut(), loc),
    };
    // SAFETY: `location` points to a live `*mut Dict` on the editor main thread.
    unsafe {
        let dict = *location;
        if (*dict).refs > 1 {
            (*dict).refs -= 1;
            *location = ptr::null_mut();
            return;
        }
        let saved_copy_id = (*dict).copy_id;
        (*dict).copy_id = copy_id;
        stack.push(ClearFrame::Dict {
            value,
            dict,
            location,
            slot: (*dict).table.array,
            todo: (*dict).table.used,
            saved_copy_id,
        });
    }
}

// A shared container is detached without constructing a frame that would be
// immediately popped. Empty containers skip copy-ID checking in Native too.
#[inline]
fn detach_shared(value: &mut Value, copy_id: i32) -> bool {
    let detached = match value.kind {
        LIST => {
            // SAFETY: `value.kind == LIST` guarantees `value.data.list` is the active union field and points to null or a live `List`.
            unsafe {
                let list = value.data.list;
                if !list.is_null()
                    && (*list).refs > 1
                    && ((*list).len == 0 || (*list).copy_id != copy_id)
                {
                    (*list).refs -= 1;
                    value.data.list = ptr::null_mut();
                    true
                } else {
                    false
                }
            }
        }
        DICT => {
            // SAFETY: `value.kind == DICT` guarantees `value.data.dict` is the active union field and points to null or a live `Dict`.
            unsafe {
                let dict = value.data.dict;
                if !dict.is_null()
                    && (*dict).refs > 1
                    && ((*dict).table.used == 0 || (*dict).copy_id != copy_id)
                {
                    (*dict).refs -= 1;
                    value.data.dict = ptr::null_mut();
                    true
                } else {
                    false
                }
            }
        }
        _ => false,
    };
    if detached {
        value.lock = 0;
    }
    detached
}

fn one(stack: &mut Vec<ClearFrame>, value: &mut Value, copy_id: i32) -> bool {
    let val_ptr: *mut Value = value;
    // SAFETY: `value` is a live `Value` owned by the traversal graph and host callbacks remain live.
    unsafe {
        // UNKNOWN is an error inside containers; only top-level clear accepts it.
        if value.kind != UNKNOWN && clear_scalar(val_ptr) {
            return true;
        }
        if detach_shared(value, copy_id) {
            return true;
        }
        match value.kind {
            STRING => {
                crate::allocation::xfree(value.data.string.cast());
                value.data.string = ptr::null_mut();
                value.lock = 0;
            }
            BLOB => {
                reovim_tv_blob_unref(value.data.blob);
                value.data.blob = ptr::null_mut();
                value.lock = 0;
            }
            FUNC | PARTIAL => {
                let partial = value.data.pointer.cast::<Partial>();
                let name = if value.kind == PARTIAL {
                    if partial.is_null() {
                        ptr::null_mut()
                    } else {
                        crate::upcalls_l4_eval::reovim_upcall_l4e_x_partial_name(partial)
                    }
                } else {
                    value.data.string
                };
                if reovim_value_clear_func_start(val_ptr, name) == 1 {
                    return true;
                }
                if value.kind == FUNC {
                    reovim_value_clear_func_end(val_ptr, copy_id);
                } else {
                    stack.push(ClearFrame::Partial {
                        value: val_ptr,
                        partial,
                        stage: PartialClearStage::Args,
                    });
                }
            }
            LIST => {
                let list = value.data.list;
                if list_len(list) == 0 {
                    reovim_tv_list_unref(list);
                    value.data.list = ptr::null_mut();
                    value.lock = 0;
                } else if (*list).copy_id != copy_id {
                    value.lock = 0;
                    if (*list).refs > 1 {
                        (*list).refs -= 1;
                        value.data.list = ptr::null_mut();
                    } else {
                        let saved_copy_id = (*list).copy_id;
                        (*list).copy_id = copy_id;
                        stack.push(ClearFrame::List {
                            value: val_ptr,
                            list,
                            item: (*list).first,
                            saved_copy_id,
                        });
                    }
                }
            }
            DICT => {
                let dict = value.data.dict;
                if dict_len(dict) == 0 {
                    let location = ptr::addr_of_mut!(value.data.dict);
                    reovim_value_clear_empty_dict(val_ptr, location);
                } else if (*dict).copy_id != copy_id {
                    push_dict_frame(stack, DictSlot::Value(value), copy_id);
                }
            }
            UNKNOWN => {
                crate::message::retired::msg::internal_error(
                    c"_typval_encode_nothing_convert_one_value()"
                        .as_ptr()
                        .cast(),
                );
                return false;
            }
            _ => unreachable!(),
        }
        true
    }
}

/// # Safety
/// Value owns its Native references, and host callbacks/allocator remain live
/// throughout release. Container graph may contain shared or cyclic references.
pub unsafe extern "C" fn reovim_value_clear_full(value: *mut Value) -> i32 {
    // SAFETY: Caller guarantees `value` is null or a live exclusively accessible `Value`
    // whose container graph is owned on the editor main thread.
    unsafe {
        if clear_scalar(value) {
            return 1;
        }
        let copy_id = crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_copy_id();
        if detach_shared(&mut *value, copy_id) {
            return 1;
        }
        if (*value).kind == PARTIAL {
            let partial = (*value).data.pointer.cast::<Partial>();
            // A stored name is a pure borrow. A function-name callback may
            // reenter, so that case retains the complete dispatch below.
            if !partial.is_null() && (*partial).refs > 1 && !(*partial).name.is_null() {
                return reovim_value_clear_func_start(value, (*partial).name);
            }
        }
        // A function name has no child frames. Keep copy-ID and callbacks in
        // Native order, including the end dispatch after possible reentry.
        if (*value).kind == FUNC {
            let name = (*value).data.string;
            if reovim_value_clear_func_start(value, name) != 1 {
                reovim_value_clear_func_end(value, copy_id);
            }
            return 1;
        }

        let mut stack: Vec<ClearFrame> = Vec::with_capacity(8);
        let mut ok = one(&mut stack, &mut *value, copy_id);
        while ok {
            let Some(frame) = stack.last_mut() else {
                break;
            };
            let leaf = match frame {
                ClearFrame::Dict {
                    value,
                    dict,
                    location,
                    slot,
                    todo,
                    saved_copy_id,
                } => {
                    if *todo == 0 {
                        let frame_value = *value;
                        let frame_dict = *dict;
                        let frame_location = *location;
                        let restore_id = *saved_copy_id;
                        stack.pop();
                        (*frame_dict).copy_id = restore_id;
                        reovim_value_clear_dict_end(frame_value, frame_location, ptr::null());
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
                    value,
                    list,
                    item,
                    saved_copy_id,
                } => {
                    let cur = *item;
                    if cur.is_null() {
                        let frame_value = *value;
                        let frame_list = *list;
                        let restore_id = *saved_copy_id;
                        stack.pop();
                        (*frame_list).copy_id = restore_id;
                        reovim_value_clear_list_end(frame_value);
                        continue;
                    }
                    *item = (*cur).next;
                    ptr::addr_of_mut!((*cur).value)
                }
                ClearFrame::Partial {
                    value,
                    partial,
                    stage,
                } => {
                    let cur_stage = *stage;
                    let frame_value = *value;
                    let frame_partial = *partial;
                    if let Some(next_stage) = cur_stage.next() {
                        *stage = next_stage;
                    }
                    match cur_stage {
                        PartialClearStage::Args => {
                            if !frame_partial.is_null() && (*frame_partial).argc > 0 {
                                let argv = (*frame_partial).argv;
                                let todo = (*frame_partial).argc as usize;
                                stack.push(ClearFrame::Arguments { next: argv, todo });
                            }
                        }
                        PartialClearStage::Dict => {
                            if !frame_partial.is_null() {
                                let location = ptr::addr_of_mut!((*frame_partial).dict);
                                if !(*location).is_null() {
                                    if dict_len(*location) == 0 {
                                        reovim_value_clear_empty_dict(ptr::null_mut(), location);
                                    } else if (**location).copy_id != copy_id {
                                        push_dict_frame(
                                            &mut stack,
                                            DictSlot::Field(&mut *location),
                                            copy_id,
                                        );
                                    }
                                }
                            }
                        }
                        PartialClearStage::End => {
                            reovim_value_clear_func_end(frame_value, copy_id);
                            stack.pop();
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
        i32::from(ok)
    }
}

pub unsafe fn tv_clear(value: *mut Value) {
    // SAFETY: Caller guarantees `value` is null or a valid owned `Value`.
    let result = unsafe { reovim_value_clear_full(value) };
    debug_assert_eq!(result, 1);
}

#[cfg(test)]
mod tests {
    use super::PartialClearStage;

    #[test]
    fn partial_clear_stage_advances_in_order() {
        assert_eq!(
            PartialClearStage::Args.next(),
            Some(PartialClearStage::Dict)
        );
        assert_eq!(PartialClearStage::Dict.next(), Some(PartialClearStage::End));
        assert_eq!(PartialClearStage::End.next(), None);
    }
}
