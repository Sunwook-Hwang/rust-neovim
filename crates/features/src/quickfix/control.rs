//! List initialization, copying and navigation keep live Native state boundaries.
use super::{
    Entry, List, Stack,
    adjacent::EntryNode,
    flow,
    input::{self, State},
    parser::{self, Fields},
    retired,
};
use crate::allocation::reovim_xstrdup as duplicate;
use crate::value::{self, Value};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const BUFFER_FORMAT: usize = 10824;
const WINDOW_HISTORY: usize = 1000;
#[allow(clippy::too_many_arguments)]
unsafe fn initialize(
    stack: *mut Stack,
    mut index: i32,
    file: *const u8,
    buffer: *mut c_void,
    value: *mut Value,
    format: *mut u8,
    new: bool,
    first: i32,
    last: i32,
    title: *const u8,
    encoding: *mut u8,
) -> i32 {
    unsafe {
        let mut state: State = core::mem::zeroed();
        let mut fields: Fields = core::mem::zeroed();
        let mut old = ptr::null_mut();
        let mut result = -1;
        crate::allocation::xfree((*retired::qf_last_bufname.get()).cast());
        *retired::qf_last_bufname.get() = ptr::null_mut();
        parser::reovim_qf_fields_alloc(&mut fields);
        if input::reovim_qf_input_setup(&mut state, encoding, file, value, buffer, first, last) != 0
        {
            let list;
            let adding;
            if new || index == (*stack).count {
                super::reovim_qf_new_list(stack, title);
                index = (*stack).current;
                list = super::reovim_qf_get_list(stack, index);
                adding = false;
            } else {
                adding = true;
                list = super::reovim_qf_get_list(stack, index);
                if (*list).count > 0 {
                    old = (*list).last;
                }
            }
            let format = if format == *retired::p_efm_ptr() && value.is_null() && !buffer.is_null()
            {
                let local = *buffer.add(BUFFER_FORMAT).cast::<*mut u8>();
                if *local != 0 { local } else { format }
            } else {
                format
            };
            if (*retired::reovim_qf_last_format.get()).is_null()
                || CStr::from_ptr((*retired::reovim_qf_last_format.get()).cast()).to_bytes()
                    != CStr::from_ptr(format.cast()).to_bytes()
            {
                crate::allocation::xfree((*retired::reovim_qf_last_format.get()).cast());
                *retired::reovim_qf_last_format.get() = ptr::null_mut();
                parser::reovim_qf_efm_free(retired::reovim_qf_format_cache.get());
                *retired::reovim_qf_format_cache.get() = parser::reovim_qf_efm_parse(format);
                if !(*retired::reovim_qf_format_cache.get()).is_null() {
                    *retired::reovim_qf_last_format.get() = duplicate(format);
                }
            }
            let mut failed = (*retired::reovim_qf_format_cache.get()).is_null();
            if !failed {
                ptr::write_volatile(retired::got_int_ptr(), false);
                while !ptr::read_volatile(retired::got_int_ptr()) {
                    let status = flow::reovim_qf_process_line(
                        list,
                        *retired::reovim_qf_format_cache.get(),
                        &mut state,
                        &mut fields,
                    );
                    if status == 2 {
                        break;
                    }
                    if status == 0 {
                        failed = true;
                        break;
                    }
                    crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                }
                if !failed {
                    if state.file.is_null() || retired::ferror(state.file) == 0 {
                        if (*list).index == 0 {
                            (*list).current = (*list).first;
                            (*list).index = 1;
                            (*list).none_valid = true;
                        } else {
                            (*list).none_valid = false;
                            if (*list).current.is_null() {
                                (*list).current = (*list).first;
                            }
                        }
                        result = (*list).count;
                    } else {
                        crate::message::emsg(c"E47: Error while reading errorfile".as_ptr().cast());
                        failed = true;
                    }
                }
            }
            if failed && !adding {
                super::reovim_qf_free_list(list);
                (*stack).count = (*stack).count.wrapping_sub(1);
                if (*stack).current > 0 {
                    (*stack).current -= 1;
                }
            }
        }
        if index == (*stack).current {
            super::buffer::reovim_qf_buffer_update_native(stack, old);
        }
        input::reovim_qf_input_cleanup(&mut state);
        parser::reovim_qf_fields_free(&mut fields);
        result
    }
}
unsafe fn copy_entries(from: *const List, to: *mut List) -> i32 {
    unsafe {
        let mut i = 1;
        let mut entry = (*from).first;
        while !ptr::read_volatile(retired::got_int_ptr()) && i <= (*from).count && !entry.is_null()
        {
            if flow::reovim_qf_add_entry(
                to,
                ptr::null_mut(),
                ptr::null_mut(),
                (*entry).module,
                0,
                (*entry).text,
                (*entry).line,
                (*entry).end_line,
                (*entry).column,
                (*entry).end_column,
                (*entry).visual,
                (*entry).pattern,
                (*entry).number,
                0,
                &raw mut (*entry).user,
                (*entry).valid,
            ) == 0
            {
                return 0;
            }
            let last = (*to).last;
            (*last).buffer = (*entry).buffer;
            (*last).kind = (*entry).kind;
            if (*from).current == entry {
                (*to).current = last;
            }
            i += 1;
            entry = (*entry).next;
        }
        1
    }
}
unsafe fn copy_list(from: *mut List, to: *mut List) -> i32 {
    unsafe {
        (*to).kind = (*from).kind;
        (*to).none_valid = (*from).none_valid;
        (*to).has_user = (*from).has_user;
        (*to).count = 0;
        (*to).index = 0;
        (*to).first = ptr::null_mut();
        (*to).last = ptr::null_mut();
        (*to).current = ptr::null_mut();
        (*to).title = if (*from).title.is_null() {
            ptr::null_mut()
        } else {
            duplicate((*from).title)
        };
        if !(*from).context.is_null() {
            (*to).context = crate::allocation::xcalloc(1, core::mem::size_of::<Value>()).cast();
            value::reovim_tv_copy((*from).context, (*to).context);
        } else {
            (*to).context = ptr::null_mut();
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(
            &raw mut (*to).callback,
            &raw mut (*from).callback,
        );
        if (*from).count != 0 && copy_entries(from, to) == 0 {
            return 0;
        }
        (*to).index = (*from).index;
        *super::last_id() = (*super::last_id()).wrapping_add(1);
        (*to).id = *super::last_id();
        (*to).changed = 0;
        if (*to).none_valid {
            (*to).current = (*to).first;
            (*to).index = 1;
        }
        1
    }
}
unsafe fn window_stack(w: *mut c_void) -> *mut Stack {
    unsafe {
        let buffer = *w
            .add(crate::value::window::WIN_BUFFER)
            .cast::<*mut c_void>();
        let reference = *w.add(crate::quickfix::OFF_WIN_LL_REF).cast::<*mut Stack>();
        if crate::storage::buffer::reovim_buffer_type(buffer, 2) && !reference.is_null() {
            reference
        } else {
            *w.add(crate::quickfix::OFF_WIN_LL).cast::<*mut Stack>()
        }
    }
}
unsafe fn copy_stack(from: *mut c_void, to: *mut c_void) {
    unsafe {
        let source = window_stack(from);
        if source.is_null() {
            return;
        }
        let slot = to.add(crate::quickfix::OFF_WIN_LL).cast::<*mut Stack>();
        let from_history = *from.add(WINDOW_HISTORY).cast::<i64>();
        *slot = super::reovim_qf_alloc_stack(1, from_history as i32);
        *to.add(WINDOW_HISTORY).cast::<i64>() = (**slot).capacity as i64;
        (**slot).count = (*source).count;
        let mut index = 0;
        while index < (*source).count {
            (**slot).current = index;
            if copy_list(
                super::reovim_qf_get_list(source, index),
                super::reovim_qf_get_list(*slot, index),
            ) == 0
            {
                super::reovim_qf_free_all(to);
                return;
            }
            index += 1;
        }
        (**slot).current = (*source).current;
    }
}
fn present_safe(list: &List, wanted: *const Entry, interrupted: impl Fn() -> bool) -> bool {
    let mut i = 1;
    let mut cur = EntryNode::list_nodes(list).first;
    while !interrupted() && i <= list.count {
        let Some(e) = cur else {
            break;
        };
        if core::ptr::eq(e.as_ptr(), wanted) {
            break;
        }
        i += 1;
        cur = e.next();
    }
    i <= list.count
}

fn next_safe<'a>(
    list: &'a List,
    mut e: EntryNode<'a>,
    index: &mut i32,
    dir: i32,
) -> Option<EntryNode<'a>> {
    let mut i = *index;
    let old = e.buffer();
    loop {
        if i == list.count {
            return None;
        }
        let next = e.next()?;
        i += 1;
        e = next;
        if (list.none_valid || e.is_valid()) && (dir != 3 || e.buffer() != old) {
            break;
        }
    }
    *index = i;
    Some(e)
}

fn previous_safe<'a>(
    list: &'a List,
    mut e: EntryNode<'a>,
    index: &mut i32,
    dir: i32,
) -> Option<EntryNode<'a>> {
    let mut i = *index;
    let old = e.buffer();
    loop {
        if i == 1 {
            return None;
        }
        let prev = e.prev()?;
        i -= 1;
        e = prev;
        if (list.none_valid || e.is_valid()) && (dir != -3 || e.buffer() != old) {
            break;
        }
    }
    *index = i;
    Some(e)
}

fn nth_valid_safe<'a>(
    list: &'a List,
    mut n: i32,
    dir: i32,
    index: &mut i32,
) -> Result<Option<EntryNode<'a>>, ()> {
    let mut e = EntryNode::list_nodes(list).current;
    let mut i = list.index;
    let mut error = true;
    while n != 0 {
        n = n.wrapping_sub(1);
        let old = e;
        let old_index = i;
        e = match e {
            Some(node) if dir == 1 || dir == 3 => next_safe(list, node, &mut i, dir),
            Some(node) => previous_safe(list, node, &mut i, dir),
            None => None,
        };
        if e.is_none() {
            e = old;
            i = old_index;
            if error {
                return Err(());
            }
            break;
        }
        error = false;
    }
    *index = i;
    Ok(e)
}

fn nth_safe<'a>(list: &'a List, n: i32, index: &mut i32) -> Option<EntryNode<'a>> {
    let nodes = EntryNode::list_nodes(list);
    let mut e = nodes.current;
    let mut i = list.index;
    let distance = n.abs_diff(i);
    if distance > 1 {
        if n < i && n.abs_diff(1) < distance {
            e = nodes.first;
            i = 1;
        } else if n > i && n.abs_diff(list.count) < distance {
            e = nodes.last;
            i = list.count;
        }
    }
    while n < i && i > 1 {
        let Some(prev) = e.and_then(EntryNode::prev) else {
            break;
        };
        i -= 1;
        e = Some(prev);
    }
    while n > i && i < list.count {
        let Some(next) = e.and_then(EntryNode::next) else {
            break;
        };
        i += 1;
        e = Some(next);
    }
    *index = i;
    e
}

fn get_safe<'a>(
    list: &'a List,
    n: i32,
    dir: i32,
    index: &mut i32,
) -> Result<Option<EntryNode<'a>>, ()> {
    let mut e = EntryNode::list_nodes(list).current;
    let mut i = list.index;
    if dir != 0 {
        e = nth_valid_safe(list, n, dir, &mut i)?;
    } else if n != 0 {
        e = nth_safe(list, n, &mut i);
    }
    *index = i;
    Ok(e)
}

macro_rules! export{($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Arguments satisfy the original Quickfix controller contract.
 #[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
};}
export!(reovim_qf_initialize,initialize,(stack:*mut Stack,index:i32,file:*const u8,buffer:*mut c_void,value:*mut Value,format:*mut u8,new:bool,first:i32,last:i32,title:*const u8,encoding:*mut u8)->i32);
export!(reovim_qf_copy_entries,copy_entries,(from:*const List,to:*mut List)->i32);
export!(reovim_qf_copy_list,copy_list,(from:*mut List,to:*mut List)->i32);
export!(reovim_qf_copy_stack,copy_stack,(from:*mut c_void,to:*mut c_void)->());

/// # Safety
/// `list` is a live quickfix `List` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_entry_present(list: *mut List, wanted: *mut Entry) -> bool {
    // SAFETY: Caller passes a valid `List` pointer; `got_int_ptr` is a live volatile flag.
    unsafe {
        present_safe(
            &*list,
            wanted,
            || ptr::read_volatile(retired::got_int_ptr()),
        )
    }
}

/// # Safety
/// `list`, `e`, and `index` are valid non-null pointers for the quickfix list.
pub unsafe extern "C" fn reovim_qf_next_entry(
    list: *mut List,
    e: *mut Entry,
    index: *mut i32,
    dir: i32,
) -> *mut Entry {
    // SAFETY: Caller passes valid `list`, `e`, and writable `index`.
    unsafe {
        next_safe(&*list, EntryNode::from_ref(&*e), &mut *index, dir)
            .map_or(ptr::null_mut(), |n| n.as_ptr().cast_mut())
    }
}

/// # Safety
/// `list`, `e`, and `index` are valid non-null pointers for the quickfix list.
pub unsafe extern "C" fn reovim_qf_previous_entry(
    list: *mut List,
    e: *mut Entry,
    index: *mut i32,
    dir: i32,
) -> *mut Entry {
    // SAFETY: Caller passes valid `list`, `e`, and writable `index`.
    unsafe {
        previous_safe(&*list, EntryNode::from_ref(&*e), &mut *index, dir)
            .map_or(ptr::null_mut(), |n| n.as_ptr().cast_mut())
    }
}

/// # Safety
/// `list` and `index` are valid non-null pointers for the quickfix list.
pub unsafe extern "C" fn reovim_qf_nth_valid(
    list: *mut List,
    n: i32,
    dir: i32,
    index: *mut i32,
) -> *mut Entry {
    // SAFETY: Caller passes valid `list` and writable `index`.
    unsafe {
        match nth_valid_safe(&*list, n, dir, &mut *index) {
            Ok(opt) => opt.map_or(ptr::null_mut(), |node| node.as_ptr().cast_mut()),
            Err(()) => {
                crate::message::emsg(c"E553: No more items".as_ptr().cast());
                ptr::null_mut()
            }
        }
    }
}

/// # Safety
/// `list` and `index` are valid non-null pointers for the quickfix list.
pub unsafe extern "C" fn reovim_qf_nth_entry(
    list: *mut List,
    n: i32,
    index: *mut i32,
) -> *mut Entry {
    // SAFETY: Caller passes valid `list` and writable `index`.
    unsafe {
        nth_safe(&*list, n, &mut *index).map_or(ptr::null_mut(), |node| node.as_ptr().cast_mut())
    }
}

/// # Safety
/// `list` and `index` are valid non-null pointers for the quickfix list.
pub unsafe extern "C" fn reovim_qf_get_entry(
    list: *mut List,
    n: i32,
    dir: i32,
    index: *mut i32,
) -> *mut Entry {
    // SAFETY: Caller passes valid `list` and writable `index`.
    unsafe {
        match get_safe(&*list, n, dir, &mut *index) {
            Ok(opt) => opt.map_or(ptr::null_mut(), |node| node.as_ptr().cast_mut()),
            Err(()) => {
                crate::message::emsg(c"E553: No more items".as_ptr().cast());
                ptr::null_mut()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Callback, CallbackPayload, Payload};

    fn make_entry(buffer: i32, line: i32, valid: i8) -> Entry {
        Entry {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
            line,
            end_line: 0,
            buffer,
            column: 1,
            end_column: 0,
            number: 0,
            module: ptr::null_mut(),
            filename: ptr::null_mut(),
            pattern: ptr::null_mut(),
            text: ptr::null_mut(),
            visual: 0,
            cleared: 0,
            kind: 0,
            user: Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            },
            valid,
        }
    }

    fn make_list(
        first: *mut Entry,
        last: *mut Entry,
        current: *mut Entry,
        count: i32,
        index: i32,
    ) -> List {
        List {
            id: 1,
            kind: 0,
            first,
            last,
            current,
            count,
            index,
            none_valid: false,
            has_user: false,
            title: ptr::null_mut(),
            context: ptr::null_mut(),
            callback: Callback {
                data: CallbackPayload {
                    pointer: ptr::null_mut(),
                },
                kind: 0,
            },
            directories: ptr::null_mut(),
            directory: ptr::null_mut(),
            files: ptr::null_mut(),
            filename: ptr::null_mut(),
            multiline: false,
            ignore: false,
            scan: false,
            changed: 0,
        }
    }

    #[test]
    fn quickfix_navigation_traverses_valid_files_and_nth() {
        let mut e1 = make_entry(1, 10, 1);
        let mut e2 = make_entry(1, 20, 0);
        let mut e3 = make_entry(2, 30, 1);
        e1.next = &raw mut e2;
        e2.previous = &raw mut e1;
        e2.next = &raw mut e3;
        e3.previous = &raw mut e2;

        let list = make_list(&raw mut e1, &raw mut e3, &raw mut e1, 3, 1);
        assert!(present_safe(&list, &raw const e2, || false));
        let mut idx = 1;
        let next = next_safe(&list, EntryNode::from_ref(&e1), &mut idx, 1).unwrap();
        assert_eq!(next.line(), 30);
        assert_eq!(idx, 3);

        let prev = previous_safe(&list, next, &mut idx, -1).unwrap();
        assert_eq!(prev.line(), 10);
        assert_eq!(idx, 1);

        // nth_safe jumps directly to 3rd entry
        let mut nth_idx = 0;
        let third = nth_safe(&list, 3, &mut nth_idx).unwrap();
        assert_eq!(third.line(), 30);
        assert_eq!(nth_idx, 3);

        // nth_valid_safe forward 1 from e1 lands on e3; backward from e1 errors (E553)
        let mut v_idx = 0;
        assert_eq!(
            nth_valid_safe(&list, 1, 1, &mut v_idx)
                .unwrap()
                .unwrap()
                .line(),
            30
        );
        assert_eq!(v_idx, 3);
        assert!(nth_valid_safe(&list, 1, -1, &mut v_idx).is_err());
    }
}
