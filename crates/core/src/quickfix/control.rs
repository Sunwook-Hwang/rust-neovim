//! List initialization, copying and navigation keep live Native state boundaries.
use super::{
    Entry, List, Stack, flow,
    input::{self, State},
    parser::{self, Fields},
    retired,
};
use crate::value::{self, Value, expression};
use core::{ffi::c_void, ptr};
const BUFFER_FORMAT: usize = 10824;
const WINDOW_HISTORY: usize = 1000;
unsafe fn duplicate(p: *const u8) -> *mut u8 {
    unsafe {
        let n = crate::text::length(p) + 1;
        let out = (retired::reovim_value_host.malloc)(n).cast();
        ptr::copy_nonoverlapping(p, out, n);
        out
    }
}
unsafe fn free(p: *mut u8) {
    unsafe {
        (retired::reovim_value_host.free)(p.cast());
    }
}
unsafe fn equal(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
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
        let owner = &raw const retired::reovim_quickfix_host;
        let mut state: State = core::mem::zeroed();
        let mut fields: Fields = core::mem::zeroed();
        let mut old = ptr::null_mut();
        let mut result = -1;
        free(retired::qf_last_bufname);
        retired::qf_last_bufname = ptr::null_mut();
        parser::reovim_qf_fields_alloc(&mut fields);
        if input::reovim_qf_input_setup(&mut state, encoding, file, value, buffer, first, last) != 0
        {
            let list;
            let adding;
            if new || index == (*stack).count {
                super::reovim_qf_new_list(stack, title, owner);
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
            let format = if format == retired::p_efm && value.is_null() && !buffer.is_null() {
                let local = *buffer.add(BUFFER_FORMAT).cast::<*mut u8>();
                if *local != 0 { local } else { format }
            } else {
                format
            };
            if retired::reovim_qf_last_format.is_null()
                || !equal(retired::reovim_qf_last_format, format)
            {
                free(retired::reovim_qf_last_format);
                retired::reovim_qf_last_format = ptr::null_mut();
                parser::reovim_qf_efm_free(&raw mut retired::reovim_qf_format_cache);
                retired::reovim_qf_format_cache = parser::reovim_qf_efm_parse(format);
                if !retired::reovim_qf_format_cache.is_null() {
                    retired::reovim_qf_last_format = duplicate(format);
                }
            }
            let mut failed = retired::reovim_qf_format_cache.is_null();
            if !failed {
                ptr::write_volatile(&raw mut retired::got_int, false);
                while !ptr::read_volatile(&raw const retired::got_int) {
                    let status = flow::reovim_qf_process_line(
                        list,
                        retired::reovim_qf_format_cache,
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
                    crate::input::os::line_breakcheck();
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
                super::reovim_qf_free_list(list, owner);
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
        while !ptr::read_volatile(&raw const retired::got_int)
            && i <= (*from).count
            && !entry.is_null()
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
        let owner = &retired::reovim_quickfix_host;
        let values = &*owner.values;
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
            (*to).context = (values.calloc)(1, core::mem::size_of::<Value>()).cast();
            value::reovim_tv_copy(owner.values, (*from).context, (*to).context);
        } else {
            (*to).context = ptr::null_mut();
        }
        expression::reovim_callback_copy(
            owner.expression,
            &raw mut (*to).callback,
            &raw mut (*from).callback,
        );
        if (*from).count != 0 && copy_entries(from, to) == 0 {
            return 0;
        }
        (*to).index = (*from).index;
        *owner.last_id = (*owner.last_id).wrapping_add(1);
        (*to).id = *owner.last_id;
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
        let owner = &retired::reovim_quickfix_host;
        let buffer = *w
            .add(retired::reovim_window_host.win_buffer)
            .cast::<*mut c_void>();
        let reference = *w.add(owner.window_reference).cast::<*mut Stack>();
        if crate::storage::buffer::reovim_buffer_type(
            buffer,
            2,
            &raw const retired::reovim_storage_buffer_host,
        ) && !reference.is_null()
        {
            reference
        } else {
            *w.add(owner.window_list).cast::<*mut Stack>()
        }
    }
}
unsafe fn copy_stack(from: *mut c_void, to: *mut c_void) {
    unsafe {
        let source = window_stack(from);
        if source.is_null() {
            return;
        }
        let owner = &retired::reovim_quickfix_host;
        let slot = to.add(owner.window_list).cast::<*mut Stack>();
        let from_history = *from.add(WINDOW_HISTORY).cast::<i64>();
        *slot = super::reovim_qf_alloc_stack(1, from_history as i32, owner);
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
                super::reovim_qf_free_all(to, owner);
                return;
            }
            index += 1;
        }
        (**slot).current = (*source).current;
    }
}
unsafe fn present(list: *mut List, wanted: *mut Entry) -> bool {
    unsafe {
        let mut i = 1;
        let mut e = (*list).first;
        while !ptr::read_volatile(&raw const retired::got_int) && i <= (*list).count && !e.is_null()
        {
            if e == wanted {
                break;
            }
            i += 1;
            e = (*e).next;
        }
        i <= (*list).count
    }
}
unsafe fn next(list: *mut List, mut e: *mut Entry, index: *mut i32, dir: i32) -> *mut Entry {
    unsafe {
        let mut i = *index;
        let old = (*e).buffer;
        loop {
            if i == (*list).count || (*e).next.is_null() {
                return ptr::null_mut();
            }
            i += 1;
            e = (*e).next;
            if ((*list).none_valid || (*e).valid != 0) && (dir != 3 || (*e).buffer != old) {
                break;
            }
        }
        *index = i;
        e
    }
}
unsafe fn previous(list: *mut List, mut e: *mut Entry, index: *mut i32, dir: i32) -> *mut Entry {
    unsafe {
        let mut i = *index;
        let old = (*e).buffer;
        loop {
            if i == 1 || (*e).previous.is_null() {
                return ptr::null_mut();
            }
            i -= 1;
            e = (*e).previous;
            if ((*list).none_valid || (*e).valid != 0) && (dir != -3 || (*e).buffer != old) {
                break;
            }
        }
        *index = i;
        e
    }
}
unsafe fn nth_valid(list: *mut List, mut n: i32, dir: i32, index: *mut i32) -> *mut Entry {
    unsafe {
        let mut e = (*list).current;
        let mut i = (*list).index;
        let mut error = true;
        while n != 0 {
            n = n.wrapping_sub(1);
            let old = e;
            let old_index = i;
            e = if dir == 1 || dir == 3 {
                next(list, e, &mut i, dir)
            } else {
                previous(list, e, &mut i, dir)
            };
            if e.is_null() {
                e = old;
                i = old_index;
                if error {
                    crate::message::emsg(c"E553: No more items".as_ptr().cast());
                    return ptr::null_mut();
                }
                break;
            }
            error = false;
        }
        *index = i;
        e
    }
}
unsafe fn nth(list: *mut List, n: i32, index: *mut i32) -> *mut Entry {
    unsafe {
        let mut e = (*list).current;
        let mut i = (*list).index;
        let distance = n.abs_diff(i);
        if distance > 1 {
            if n < i && n.abs_diff(1) < distance {
                e = (*list).first;
                i = 1;
            } else if n > i && n.abs_diff((*list).count) < distance {
                e = (*list).last;
                i = (*list).count;
            }
        }
        while n < i && i > 1 && !(*e).previous.is_null() {
            i -= 1;
            e = (*e).previous;
        }
        while n > i && i < (*list).count && !(*e).next.is_null() {
            i += 1;
            e = (*e).next;
        }
        *index = i;
        e
    }
}
unsafe fn get(list: *mut List, n: i32, dir: i32, index: *mut i32) -> *mut Entry {
    unsafe {
        let mut e = (*list).current;
        let mut i = (*list).index;
        if dir != 0 {
            e = nth_valid(list, n, dir, &mut i);
        } else if n != 0 {
            e = nth(list, n, &mut i);
        }
        *index = i;
        e
    }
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
export!(reovim_qf_entry_present,present,(list:*mut List,wanted:*mut Entry)->bool);
export!(reovim_qf_next_entry,next,(list:*mut List,e:*mut Entry,index:*mut i32,dir:i32)->*mut Entry);
export!(reovim_qf_previous_entry,previous,(list:*mut List,e:*mut Entry,index:*mut i32,dir:i32)->*mut Entry);
export!(reovim_qf_nth_valid,nth_valid,(list:*mut List,n:i32,dir:i32,index:*mut i32)->*mut Entry);
export!(reovim_qf_nth_entry,nth,(list:*mut List,n:i32,index:*mut i32)->*mut Entry);
export!(reovim_qf_get_entry,get,(list:*mut List,n:i32,dir:i32,index:*mut i32)->*mut Entry);
