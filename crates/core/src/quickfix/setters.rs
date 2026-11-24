//! Quickfix mutation follows live list selection, value ownership and update boundaries.
use super::{Entry, List, Stack, control, flow, retired};
use crate::value::{self, Callback, Dict, DictItem, List as Values, Value, ValueHost, expression};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};
unsafe fn owner() -> &'static super::Host {
    &retired::reovim_quickfix_host
}
unsafe fn values() -> *const ValueHost {
    &raw const retired::reovim_value_host
}
unsafe fn find(d: *const Dict, key: *const u8) -> *mut DictItem {
    unsafe { value::reovim_tv_dict_find(values(), d, key, -1) }
}
unsafe fn text(d: *const Dict, key: *const u8, save: bool) -> *mut u8 {
    unsafe {
        value::reovim_tv_dict_get_string(
            values(),
            d,
            key,
            save,
            &raw mut retired::reovim_dictionary_number_buffer,
        )
    }
}
unsafe fn number(d: *const Dict, key: *const u8) -> i32 {
    unsafe { value::reovim_tv_dict_get_number_def(values(), d, key, 0) as i32 }
}
unsafe fn free(p: *mut u8) {
    unsafe { ((*values()).free)(p.cast()) }
}
unsafe fn duplicate(p: *const u8) -> *mut u8 {
    unsafe {
        if p.is_null() {
            return ptr::null_mut();
        }
        let n = crate::text::length(p) + 1;
        let q = ((*values()).malloc)(n).cast();
        ptr::copy_nonoverlapping(p, q, n);
        q
    }
}
unsafe fn list(s: *mut Stack, index: i32) -> *mut List {
    unsafe { (*s).lists.add(index as usize) }
}
unsafe fn callback(l: *mut List, di: *mut DictItem) -> i32 {
    unsafe {
        if retired::check_secure() {
            return 0;
        }
        expression::reovim_callback_free(owner().expression, &raw mut (*l).callback);
        let mut cb = MaybeUninit::<Callback>::uninit();
        if expression::evaluator::reovim_callback_from_typval(
            &raw const retired::reovim_evaluator_host,
            cb.as_mut_ptr(),
            &raw const (*di).value,
        ) {
            (*l).callback = cb.assume_init()
        }
        1
    }
}
unsafe fn add_dict(l: *mut List, d: *mut Dict, first: bool, valid_entry: *mut bool) -> i32 {
    unsafe {
        if first {
            retired::reovim_qf_buffer_error_seen = false
        }
        let filename = text(d, c"filename".as_ptr().cast(), true);
        let module = text(d, c"module".as_ptr().cast(), true);
        let mut buffer = number(d, c"bufnr".as_ptr().cast());
        let line = number(d, c"lnum".as_ptr().cast());
        let end = number(d, c"end_lnum".as_ptr().cast());
        let col = number(d, c"col".as_ptr().cast());
        let endcol = number(d, c"end_col".as_ptr().cast());
        let visual = number(d, c"vcol".as_ptr().cast()) as i8;
        let nr = number(d, c"nr".as_ptr().cast());
        let kind = text(d, c"type".as_ptr().cast(), false);
        let pattern = text(d, c"pattern".as_ptr().cast(), true);
        let mut message = text(d, c"text".as_ptr().cast(), true);
        if message.is_null() {
            message = ((*values()).calloc)(1, 1).cast()
        }
        let mut user: Value = core::mem::zeroed();
        value::reovim_tv_dict_get_tv(values(), d, c"user_data".as_ptr().cast(), &mut user);
        let mut valid = !((filename.is_null() && buffer == 0) || (line == 0 && pattern.is_null()));
        if buffer != 0
            && value::window::reovim_buflist_findnr(buffer, &raw const retired::reovim_window_host)
                .is_null()
        {
            if !retired::reovim_qf_buffer_error_seen {
                retired::reovim_qf_buffer_error_seen = true;
                crate::message::semsg_bytes(format!("E92: Buffer {buffer} not found").as_bytes());
            }
            valid = false;
            buffer = 0;
        }
        if !find(d, c"valid".as_ptr().cast()).is_null() {
            valid = value::reovim_tv_dict_get_bool(values(), d, c"valid".as_ptr().cast(), 0) != 0
        }
        let result = flow::reovim_qf_add_entry(
            l,
            ptr::null_mut(),
            filename,
            module,
            buffer,
            message,
            line,
            end,
            col,
            endcol,
            visual,
            pattern,
            nr,
            if kind.is_null() { 0 } else { *kind as i8 },
            &mut user,
            i8::from(valid),
        );
        free(filename);
        free(module);
        free(pattern);
        free(message);
        value::clear_value(&*values(), &mut user);
        if valid {
            *valid_entry = true
        }
        result
    }
}
unsafe fn closer(e: *const Entry, other: *const Entry, file: i32, line: i32, col: i32) -> bool {
    unsafe {
        if file == 0 {
            return false;
        }
        let a = (*e).buffer != 0 && (*e).buffer == file;
        let b = (*other).buffer != 0 && (*other).buffer == file;
        if !a && b {
            return false;
        } else if a && !b {
            return true;
        }
        if line == 0 {
            return false;
        }
        let distance = |n: i32, target: i32| {
            if n == 0 {
                i32::MAX
            } else {
                n.wrapping_sub(target).wrapping_abs()
            }
        };
        let a = distance((*e).line, line);
        let b = distance((*other).line, line);
        if a > b {
            return false;
        } else if a < b {
            return true;
        }
        if col == 0 {
            return false;
        }
        distance((*e).column, col) < distance((*other).column, col)
    }
}
unsafe fn add_entries(
    s: *mut Stack,
    mut index: i32,
    items: *mut Values,
    title: *mut u8,
    action: i32,
) -> i32 {
    unsafe {
        let mut l = list(s, index);
        let mut old_last = ptr::null_mut();
        let mut result = 1;
        let mut valid = false;
        let (file, line, col) = if (*l).current.is_null() {
            (0, 0, 0)
        } else {
            let p = &*(*l).current;
            (p.buffer, p.line, p.column)
        };
        let mut first = false;
        let mut nearest = false;
        if action == 32 || index == (*s).count {
            first = true;
            super::reovim_qf_new_list(s, title, owner());
            index = (*s).current;
            l = list(s, index)
        } else if action == 97 {
            if (*l).count <= 0 {
                first = true
            } else {
                old_last = (*l).last
            }
        } else if action == 114 || action == 117 {
            first = action == 114;
            nearest = action == 117;
            super::reovim_qf_free_items(l, owner());
            super::reovim_qf_title(l, title, owner())
        }
        let mut select: *mut Entry = ptr::null_mut();
        let mut select_index = 0;
        let mut item = if items.is_null() {
            ptr::null_mut()
        } else {
            (*items).first
        };
        while !item.is_null() {
            if (*item).value.kind == 5 && !(*item).value.data.dict.is_null() {
                result = add_dict(
                    l,
                    (*item).value.data.dict,
                    item == (*items).first,
                    &mut valid,
                );
                if result == 0 {
                    break;
                }
                let e = (*l).last;
                if (first && select.is_null())
                    || (nearest && (select.is_null() || closer(e, select, file, line, col)))
                {
                    select = e;
                    select_index = (*l).count
                }
            }
            item = (*item).next;
        }
        if valid {
            (*l).none_valid = false
        } else if (*l).index == 0 {
            (*l).none_valid = true
        }
        if !select.is_null() {
            (*l).current = select;
            (*l).index = select_index
        }
        super::buffer::reovim_qf_buffer_update_native(s, old_last);
        result
    }
}
unsafe fn index(s: *const Stack, what: *const Dict, action: i32, new: *mut bool) -> i32 {
    unsafe {
        let mut index = (*s).current;
        let di = find(what, c"nr".as_ptr().cast());
        if !di.is_null() {
            let v = &(*di).value;
            if v.kind == 1 {
                if v.data.number != 0 {
                    index = (v.data.number as i32).wrapping_sub(1)
                }
                if (action == 32 || action == 97) && index == (*s).count {
                    *new = true;
                    index = if (*s).count <= 0 { 0 } else { (*s).count - 1 }
                } else if index < 0 || index >= (*s).count {
                    return -1;
                } else if action != 32 {
                    *new = false
                }
            // an empty string is stored as NULL
            } else if v.kind == 2
                && !v.data.string.is_null()
                && *v.data.string == b'$'
                && *v.data.string.add(1) == 0
            {
                if (*s).count > 0 {
                    index = (*s).count - 1
                } else if *new {
                    index = 0
                } else {
                    return -1;
                }
            } else {
                return -1;
            }
        }
        if !*new {
            let di = find(what, c"id".as_ptr().cast());
            if !di.is_null() {
                if (*di).value.kind != 1 {
                    return -1;
                }
                return super::reovim_qf_id_index(s, (*di).value.data.number as u32);
            }
        }
        index
    }
}
unsafe fn title(s: *mut Stack, index: i32, what: *const Dict, di: *const DictItem) -> i32 {
    unsafe {
        let l = list(s, index);
        if (*di).value.kind != 2 {
            return 0;
        }
        free((*l).title);
        (*l).title = text(what, c"title".as_ptr().cast(), true);
        if index == (*s).current {
            super::buffer::reovim_qf_buffer_titles_native(s)
        }
        1
    }
}
unsafe fn items(s: *mut Stack, index: i32, di: *mut DictItem, action: i32) -> i32 {
    unsafe {
        if (*di).value.kind != 4 {
            return 0;
        }
        let saved = duplicate((*list(s, index)).title);
        let result = add_entries(
            s,
            index,
            (*di).value.data.list,
            saved,
            if action == 32 { 97 } else { action },
        );
        free(saved);
        result
    }
}
unsafe fn lines(
    s: *mut Stack,
    index: i32,
    what: *const Dict,
    di: *mut DictItem,
    action: i32,
) -> i32 {
    unsafe {
        let mut format = retired::p_efm;
        let efm = find(what, c"efm".as_ptr().cast());
        if !efm.is_null() {
            if (*efm).value.kind != 2 || (*efm).value.data.string.is_null() {
                return 0;
            }
            format = (*efm).value.data.string
        }
        if (*di).value.kind != 4 || (*di).value.data.list.is_null() {
            return 0;
        }
        if action == 114 || action == 117 {
            super::reovim_qf_free_items(list(s, index), owner())
        }
        i32::from(
            control::reovim_qf_initialize(
                s,
                index,
                ptr::null(),
                ptr::null_mut(),
                &raw mut (*di).value,
                format,
                false,
                0,
                0,
                ptr::null(),
                ptr::null_mut(),
            ) >= 0,
        )
    }
}
unsafe fn context(l: *mut List, di: *mut DictItem) -> i32 {
    unsafe {
        value::reovim_tv_free(values(), (*l).context);
        let p = ((*values()).calloc)(1, size_of::<Value>()).cast();
        value::reovim_tv_copy(values(), &raw const (*di).value, p);
        (*l).context = p;
        1
    }
}
unsafe fn current(s: *mut Stack, l: *mut List, di: *const DictItem) -> i32 {
    unsafe {
        let v = &(*di).value;
        let mut index;
        if v.kind == 2
            && !v.data.string.is_null()
            && *v.data.string == b'$'
            && *v.data.string.add(1) == 0
        {
            index = (*l).count
        } else {
            let mut error = false;
            index = value::reovim_tv_get_number_chk(values(), v, &mut error) as i32;
            if error {
                return 0;
            }
        }
        if index < 1 {
            return 0;
        }
        index = index.min((*l).count);
        let old = (*l).index;
        let p = control::reovim_qf_nth_entry(l, index, &mut index);
        if p.is_null() {
            return 0;
        }
        (*l).current = p;
        (*l).index = index;
        if (*list(s, (*s).current)).id == (*l).id {
            super::buffer::reovim_qf_buffer_position_native(s, old);
        }
        1
    }
}
unsafe fn properties(s: *mut Stack, what: *const Dict, action: i32, title_text: *mut u8) -> i32 {
    unsafe {
        let mut new = action == 32 || (*s).count <= 0;
        let mut idx = index(s, what, action, &mut new);
        if idx == -1 {
            return 0;
        }
        if new {
            (*s).current = idx;
            super::reovim_qf_new_list(s, title_text, owner());
            idx = (*s).current
        }
        let l = list(s, idx);
        let mut result = 0;
        for (key, kind) in [
            (c"title", 0),
            (c"items", 1),
            (c"lines", 2),
            (c"context", 3),
            (c"idx", 4),
            (c"quickfixtextfunc", 5),
        ] {
            let di = find(what, key.as_ptr().cast());
            if di.is_null() {
                continue;
            }
            result = match kind {
                0 => title(s, idx, what, di),
                1 => items(s, idx, di, action),
                2 => lines(s, idx, what, di, action),
                3 => context(l, di),
                4 => current(s, l, di),
                _ => callback(l, di),
            };
        }
        if new || result == 1 {
            super::reovim_qf_changed(l)
        }
        if new {
            super::buffer::reovim_qf_buffer_update_native(s, ptr::null_mut())
        }
        result
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native Quickfix/value pointers and services obey the original main-thread lifetime contracts.
pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$inner($($arg),*)}}
};}
export!(reovim_qf_set_callback,callback,(l:*mut List,di:*mut DictItem)->i32);
export!(reovim_qf_add_dict,add_dict,(l:*mut List,d:*mut Dict,first:bool,valid:*mut bool)->i32);
/// # Safety
/// Entries are live; distances follow Native defined integer inputs.
pub unsafe extern "C" fn reovim_qf_closer(
    e: *const Entry,
    other: *const Entry,
    file: i32,
    line: i32,
    col: i32,
) -> bool {
    unsafe { closer(e, other, file, line, col) }
}
export!(reovim_qf_add_entries,add_entries,(s:*mut Stack,index:i32,items:*mut Values,title:*mut u8,action:i32)->i32);
export!(reovim_qf_set_index,index,(s:*const Stack,what:*const Dict,action:i32,new:*mut bool)->i32);
export!(reovim_qf_set_title,title,(s:*mut Stack,index:i32,what:*const Dict,di:*const DictItem)->i32);
export!(reovim_qf_set_items,items,(s:*mut Stack,index:i32,di:*mut DictItem,action:i32)->i32);
export!(reovim_qf_set_lines,lines,(s:*mut Stack,index:i32,what:*const Dict,di:*mut DictItem,action:i32)->i32);
export!(reovim_qf_set_context,context,(l:*mut List,di:*mut DictItem)->i32);
export!(reovim_qf_set_current,current,(s:*mut Stack,l:*mut List,di:*const DictItem)->i32);
export!(reovim_qf_set_properties,properties,(s:*mut Stack,what:*const Dict,action:i32,title:*mut u8)->i32);
