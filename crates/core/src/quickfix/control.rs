//! List initialization, copying and navigation keep live Native state boundaries.
use super::{
    Entry, List, Stack,
    flow::{self, FlowHost},
    input::{self, State},
    parser::{self, Fields, Format},
};
use crate::value::{self, Value, expression};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct ControlHost {
    pub flow: *const FlowHost,
    pub formats: *mut *mut Format,
    pub last_format: *mut *mut u8,
    pub global_format: *const *mut u8,
    pub buffer_format: usize,
    pub window_history: usize,
    pub interrupted: *mut bool,
    pub file_error: unsafe extern "C" fn(*mut c_void) -> i32,
}
unsafe fn duplicate(h: &ControlHost, p: *const u8) -> *mut u8 {
    unsafe {
        let n = crate::text::length(p) + 1;
        let out = ((*(*(*(*h.flow).parser).ownership).values).malloc)(n).cast();
        ptr::copy_nonoverlapping(p, out, n);
        out
    }
}
unsafe fn free(h: &ControlHost, p: *mut u8) {
    unsafe {
        ((*(*(*(*h.flow).parser).ownership).values).free)(p.cast());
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
    h: &ControlHost,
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
        let f = &*h.flow;
        let p = &*f.parser;
        let mut state: State = core::mem::zeroed();
        let mut fields: Fields = core::mem::zeroed();
        let mut old = ptr::null_mut();
        let mut result = -1;
        free(h, *f.cache_name);
        *f.cache_name = ptr::null_mut();
        parser::reovim_qf_fields_alloc(&mut fields, f.parser);
        if input::reovim_qf_input_setup(
            &mut state, encoding, file, value, buffer, first, last, f.input,
        ) != 0
        {
            let list;
            let adding;
            if new || index == (*stack).count {
                super::reovim_qf_new_list(stack, title, p.ownership);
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
            let format = if format == *h.global_format && value.is_null() && !buffer.is_null() {
                let local = *buffer.add(h.buffer_format).cast::<*mut u8>();
                if *local != 0 { local } else { format }
            } else {
                format
            };
            if (*h.last_format).is_null() || !equal(*h.last_format, format) {
                free(h, *h.last_format);
                *h.last_format = ptr::null_mut();
                parser::reovim_qf_efm_free(h.formats, f.parser);
                *h.formats = parser::reovim_qf_efm_parse(format, f.parser);
                if !(*h.formats).is_null() {
                    *h.last_format = duplicate(h, format);
                }
            }
            let mut failed = (*h.formats).is_null();
            if !failed {
                ptr::write_volatile(h.interrupted, false);
                while !ptr::read_volatile(h.interrupted) {
                    let status = flow::reovim_qf_process_line(
                        list,
                        *h.formats,
                        &mut state,
                        &mut fields,
                        h.flow,
                    );
                    if status == 2 {
                        break;
                    }
                    if status == 0 {
                        failed = true;
                        break;
                    }
                    (f.breakcheck)();
                }
                if !failed {
                    if state.file.is_null() || (h.file_error)(state.file) == 0 {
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
                super::reovim_qf_free_list(list, p.ownership);
                (*stack).count = (*stack).count.wrapping_sub(1);
                if (*stack).current > 0 {
                    (*stack).current -= 1;
                }
            }
        }
        if index == (*stack).current {
            super::buffer::reovim_qf_buffer_update_native(stack, old);
        }
        input::reovim_qf_input_cleanup(&mut state, f.input);
        parser::reovim_qf_fields_free(&mut fields, f.parser);
        result
    }
}
unsafe fn copy_entries(h: &ControlHost, from: *const List, to: *mut List) -> i32 {
    unsafe {
        let mut i = 1;
        let mut entry = (*from).first;
        while !ptr::read_volatile(h.interrupted) && i <= (*from).count && !entry.is_null() {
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
                h.flow,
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
unsafe fn copy_list(h: &ControlHost, from: *mut List, to: *mut List) -> i32 {
    unsafe {
        let owner = &*(*(*h.flow).parser).ownership;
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
            duplicate(h, (*from).title)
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
        if (*from).count != 0 && copy_entries(h, from, to) == 0 {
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
unsafe fn window_stack(h: &ControlHost, w: *mut c_void) -> *mut Stack {
    unsafe {
        let f = &*h.flow;
        let owner = &*(*f.parser).ownership;
        let buffer = *w.add((*f.windows).win_buffer).cast::<*mut c_void>();
        let reference = *w.add(owner.window_reference).cast::<*mut Stack>();
        if crate::storage::buffer::reovim_buffer_type(buffer, 2, f.buffer) && !reference.is_null() {
            reference
        } else {
            *w.add(owner.window_list).cast::<*mut Stack>()
        }
    }
}
unsafe fn copy_stack(h: &ControlHost, from: *mut c_void, to: *mut c_void) {
    unsafe {
        let source = window_stack(h, from);
        if source.is_null() {
            return;
        }
        let owner = &*(*(*h.flow).parser).ownership;
        let slot = to.add(owner.window_list).cast::<*mut Stack>();
        let from_history = *from.add(h.window_history).cast::<i64>();
        *slot = super::reovim_qf_alloc_stack(1, from_history as i32, (*(*h.flow).parser).ownership);
        *to.add(h.window_history).cast::<i64>() = (**slot).capacity as i64;
        (**slot).count = (*source).count;
        let mut index = 0;
        while index < (*source).count {
            (**slot).current = index;
            if copy_list(
                h,
                super::reovim_qf_get_list(source, index),
                super::reovim_qf_get_list(*slot, index),
            ) == 0
            {
                super::reovim_qf_free_all(to, (*(*h.flow).parser).ownership);
                return;
            }
            index += 1;
        }
        (**slot).current = (*source).current;
    }
}
unsafe fn present(h: &ControlHost, list: *mut List, wanted: *mut Entry) -> bool {
    unsafe {
        let mut i = 1;
        let mut e = (*list).first;
        while !ptr::read_volatile(h.interrupted) && i <= (*list).count && !e.is_null() {
            if e == wanted {
                break;
            }
            i += 1;
            e = (*e).next;
        }
        i <= (*list).count
    }
}
unsafe fn next(
    _h: &ControlHost,
    list: *mut List,
    mut e: *mut Entry,
    index: *mut i32,
    dir: i32,
) -> *mut Entry {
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
unsafe fn previous(
    _h: &ControlHost,
    list: *mut List,
    mut e: *mut Entry,
    index: *mut i32,
    dir: i32,
) -> *mut Entry {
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
unsafe fn nth_valid(
    h: &ControlHost,
    list: *mut List,
    mut n: i32,
    dir: i32,
    index: *mut i32,
) -> *mut Entry {
    unsafe {
        let mut e = (*list).current;
        let mut i = (*list).index;
        let mut error = true;
        while n != 0 {
            n = n.wrapping_sub(1);
            let old = e;
            let old_index = i;
            e = if dir == 1 || dir == 3 {
                next(h, list, e, &mut i, dir)
            } else {
                previous(h, list, e, &mut i, dir)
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
unsafe fn nth(_h: &ControlHost, list: *mut List, n: i32, index: *mut i32) -> *mut Entry {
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
unsafe fn get(h: &ControlHost, list: *mut List, n: i32, dir: i32, index: *mut i32) -> *mut Entry {
    unsafe {
        let mut e = (*list).current;
        let mut i = (*list).index;
        if dir != 0 {
            e = nth_valid(h, list, n, dir, &mut i);
        } else if n != 0 {
            e = nth(h, list, n, &mut i);
        }
        *index = i;
        e
    }
}
macro_rules! export{($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Borrowed Native state and arguments satisfy the original Quickfix controller contract.
 #[unsafe(no_mangle)]#[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const ControlHost)->$ret{unsafe{$kernel(&*host,$($arg,)*)}}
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

/// # Safety
/// Output is writable for capacity usize elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_control_layout(out: *mut usize, capacity: usize) -> usize {
    let v = [
        core::mem::size_of::<ControlHost>(),
        core::mem::align_of::<ControlHost>(),
        core::mem::offset_of!(ControlHost, flow),
        core::mem::offset_of!(ControlHost, formats),
        core::mem::offset_of!(ControlHost, last_format),
        core::mem::offset_of!(ControlHost, global_format),
        core::mem::offset_of!(ControlHost, buffer_format),
        core::mem::offset_of!(ControlHost, window_history),
        core::mem::offset_of!(ControlHost, interrupted),
        core::mem::offset_of!(ControlHost, file_error),
    ];
    if capacity >= v.len() {
        unsafe {
            ptr::copy_nonoverlapping(v.as_ptr(), out, v.len());
        }
    }
    v.len()
}
