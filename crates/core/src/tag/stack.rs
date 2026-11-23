//! Tag stack storage reuses canonical marks and Rust value/container owners.
use super::function::FunctionHost;
use crate::value::{
    self, Dict, List,
    marks::{Mark, View},
    mbyte::Position,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub name: *mut u8,
    pub mark: Mark,
    pub current: i32,
    pub number: i32,
    pub user: *mut u8,
}
#[repr(C)]
pub struct StackHost {
    pub function: *const FunctionHost,
    pub active: *const bool,
    pub number_buffer: *mut u8,
    pub capacity: i32,
    pub max_line: i32,
}
unsafe fn error(h: &StackHost, code: i32) {
    unsafe {
        let msg = if code == 0 {
            c"E986: Cannot modify the tag stack within tagfunc"
                .as_ptr()
                .cast()
        } else {
            c"E714: List required".as_ptr().cast()
        };
        let m = (*h.function).message;
        crate::message::reovim_emsg(((*(*m).prompt_input).translate)(msg), m);
    }
}
// Immutable literal hashes avoid recomputation; table and values stay live.
const fn key_hash(key: &[u8]) -> usize {
    let mut hash = 0usize;
    let mut i = 0;
    while i < key.len() {
        hash = hash.wrapping_mul(101).wrapping_add(key[i] as usize);
        i += 1;
    }
    hash
}
const FROM_HASH: usize = key_hash(b"from");
const ITEMS_HASH: usize = key_hash(b"items");
const CURIDX_HASH: usize = key_hash(b"curidx");
const TAGNAME_HASH: usize = key_hash(b"tagname");
const BUFNR_HASH: usize = key_hash(b"bufnr");
const MATCHNR_HASH: usize = key_hash(b"matchnr");
const USER_DATA_HASH: usize = key_hash(b"user_data");
#[inline]
unsafe fn entries(h: &StackHost, w: *mut c_void) -> *mut Entry {
    unsafe { w.cast::<u8>().add((*h.function).window_stack).cast() }
}
#[inline]
unsafe fn length(h: &StackHost, w: *mut c_void) -> *mut i32 {
    unsafe { w.cast::<u8>().add((*h.function).window_length).cast() }
}
#[inline]
unsafe fn index(h: &StackHost, w: *mut c_void) -> *mut i32 {
    unsafe { w.cast::<u8>().add((*h.function).window_index).cast() }
}
unsafe fn free(h: &StackHost, item: *mut Entry) {
    unsafe {
        let v = &*(*h.function).values;
        (v.free)((*item).name.cast());
        (*item).name = ptr::null_mut();
        (v.free)((*item).user.cast());
        (*item).user = ptr::null_mut();
    }
}
unsafe fn clear(h: &StackHost, w: *mut c_void) {
    unsafe {
        let mut i = 0;
        while i < *length(h, w) {
            free(h, entries(h, w).add(i as usize));
            i += 1;
        }
        *length(h, w) = 0;
        *index(h, w) = 0;
    }
}
unsafe fn shift(h: &StackHost, w: *mut c_void) {
    unsafe {
        let base = entries(h, w);
        free(h, base);
        let len = *length(h, w);
        ptr::copy(base.add(1), base, (len - 1) as usize);
        *length(h, w) -= 1;
    }
}
#[allow(clippy::too_many_arguments)] // Native owned-name/user and by-value position ABI.
unsafe fn push(
    h: &StackHost,
    w: *mut c_void,
    name: *mut u8,
    number: i32,
    current: i32,
    position: Position,
    file: i32,
    user: *mut u8,
) {
    unsafe {
        let base = entries(h, w);
        let mut idx = *length(h, w);
        if idx >= h.capacity {
            shift(h, w);
            idx = h.capacity - 1;
        }
        *length(h, w) += 1;
        let e = base.add(idx as usize);
        (*e).name = name;
        (*e).number = number;
        (*e).current = current.max(0);
        (*e).mark.position = position;
        (*e).mark.number = file;
        (*e).mark.view = View {
            top_offset: h.max_line,
            skipcol: 0,
        };
        (*e).user = user;
    }
}
unsafe fn details(h: &StackHost, e: *mut Entry, out: *mut Dict) {
    unsafe {
        let v = (*h.function).values;
        value::reovim_tv_dict_add_str_len(v, out, c"tagname".as_ptr().cast(), 7, (*e).name, -1);
        value::reovim_tv_dict_add_nr(
            v,
            out,
            c"matchnr".as_ptr().cast(),
            7,
            i64::from((*e).current.wrapping_add(1)),
        );
        value::reovim_tv_dict_add_nr(v, out, c"bufnr".as_ptr().cast(), 5, i64::from((*e).number));
        if !(*e).user.is_null() {
            value::reovim_tv_dict_add_str_len(
                v,
                out,
                c"user_data".as_ptr().cast(),
                9,
                (*e).user,
                -1,
            );
        }
        let list = value::reovim_tv_list_alloc(v, 4);
        value::reovim_tv_dict_add_list(v, out, c"from".as_ptr().cast(), 4, list);
        value::reovim_tv_list_append_number(
            v,
            list,
            i64::from(if (*e).mark.number != -1 {
                (*e).mark.number
            } else {
                0
            }),
        );
        value::reovim_tv_list_append_number(v, list, i64::from((*e).mark.position.line));
        value::reovim_tv_list_append_number(
            v,
            list,
            i64::from(if (*e).mark.position.col == i32::MAX {
                i32::MAX
            } else {
                (*e).mark.position.col.wrapping_add(1)
            }),
        );
        value::reovim_tv_list_append_number(v, list, i64::from((*e).mark.position.extra));
    }
}
unsafe fn get(h: &StackHost, w: *mut c_void, out: *mut Dict) {
    unsafe {
        let v = (*h.function).values;
        value::reovim_tv_dict_add_nr(
            v,
            out,
            c"length".as_ptr().cast(),
            6,
            i64::from(*length(h, w)),
        );
        value::reovim_tv_dict_add_nr(
            v,
            out,
            c"curidx".as_ptr().cast(),
            6,
            i64::from((*index(h, w)).wrapping_add(1)),
        );
        let list = value::reovim_tv_list_alloc(v, 2);
        value::reovim_tv_dict_add_list(v, out, c"items".as_ptr().cast(), 5, list);
        let mut i = 0;
        while i < *length(h, w) {
            let d = value::reovim_tv_dict_alloc(v);
            value::reovim_tv_list_append_dict(v, list, d);
            details(h, entries(h, w).add(i as usize), d);
            i += 1;
        }
    }
}
unsafe fn add_list(h: &StackHost, w: *mut c_void, list: *mut List) {
    unsafe {
        let f = &*h.function;
        let mut item = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !item.is_null() {
            let tv = ptr::addr_of_mut!((*item).value);
            if (*tv).kind == 5 && !(*tv).data.dict.is_null() {
                let d = (*tv).data.dict;
                let from =
                    value::dict_find_known(f.values, d, c"from".as_ptr().cast(), 4, FROM_HASH);
                if !from.is_null() {
                    let mut pos = MaybeUninit::<Position>::uninit();
                    let mut file = MaybeUninit::<i32>::uninit();
                    if value::expression::evaluator::reovim_list2fpos(
                        f.evaluator,
                        ptr::addr_of_mut!((*from).value),
                        pos.as_mut_ptr().cast(),
                        file.as_mut_ptr(),
                        ptr::null_mut(),
                        false,
                    ) == 1
                    {
                        let name = value::dict_owned_string_known(
                            f.values,
                            d,
                            c"tagname".as_ptr().cast(),
                            7,
                            TAGNAME_HASH,
                            h.number_buffer,
                        );
                        if !name.is_null() {
                            let mut pos = pos.assume_init();
                            if pos.col > 0 {
                                pos.col -= 1;
                            }
                            let number = value::dict_number_known(
                                f.values,
                                d,
                                c"bufnr".as_ptr().cast(),
                                5,
                                BUFNR_HASH,
                            ) as i32;
                            let current = (value::dict_number_known(
                                f.values,
                                d,
                                c"matchnr".as_ptr().cast(),
                                7,
                                MATCHNR_HASH,
                            ) as i32)
                                .wrapping_sub(1);
                            let user = value::dict_owned_string_known(
                                f.values,
                                d,
                                c"user_data".as_ptr().cast(),
                                9,
                                USER_DATA_HASH,
                                h.number_buffer,
                            );
                            push(h, w, name, number, current, pos, file.assume_init(), user);
                        }
                    }
                }
            }
            item = (*item).next;
        }
    }
}
unsafe fn set_index(h: &StackHost, w: *mut c_void, i: i32) {
    unsafe {
        *index(h, w) = i;
        *index(h, w) = (*index(h, w)).max(0).min(*length(h, w));
    }
}
unsafe fn set(h: &StackHost, w: *mut c_void, d: *const Dict, action: i32) -> i32 {
    unsafe {
        if *h.active {
            error(h, 0);
            return 0;
        }
        let v = (*h.function).values;
        let mut list = ptr::null_mut();
        let di = value::dict_find_known(v, d, c"items".as_ptr().cast(), 5, ITEMS_HASH);
        if !di.is_null() {
            if (*di).value.kind != 4 {
                error(h, 1);
                return 0;
            }
            list = (*di).value.data.list;
        }
        let di = value::dict_find_known(v, d, c"curidx".as_ptr().cast(), 6, CURIDX_HASH);
        if !di.is_null() {
            let mut error = false;
            let idx = (value::reovim_tv_get_number_chk(v, ptr::addr_of!((*di).value), &mut error)
                as i32)
                .wrapping_sub(1);
            set_index(h, w, idx);
        }
        if action == i32::from(b't') {
            let base = entries(h, w);
            let idx = *index(h, w);
            let mut len = *length(h, w);
            while idx < len {
                len -= 1;
                free(h, base.add(len as usize));
            }
            *length(h, w) = len;
        }
        if !list.is_null() {
            if action == i32::from(b'r') {
                clear(h, w);
            }
            add_list(h, w, list);
            *index(h, w) = *length(h, w);
        }
        1
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native embedded stack, owned entry strings and canonical value/mark lifetimes remain valid.
#[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const StackHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_stack_free,free,(entry:*mut Entry)->());
export!(reovim_tag_stack_clear,clear,(window:*mut c_void)->());
export!(reovim_tag_stack_shift,shift,(window:*mut c_void)->());
export!(reovim_tag_stack_push,push,(window:*mut c_void,name:*mut u8,number:i32,current:i32,position:Position,file:i32,user:*mut u8)->());
export!(reovim_tag_stack_details,details,(entry:*mut Entry,dict:*mut Dict)->());
export!(reovim_tag_stack_get,get,(window:*mut c_void,dict:*mut Dict)->());
export!(reovim_tag_stack_add_list,add_list,(window:*mut c_void,list:*mut List)->());
export!(reovim_tag_stack_index,set_index,(window:*mut c_void,index:i32)->());
export!(reovim_tag_stack_set,set,(window:*mut c_void,dict:*const Dict,action:i32)->i32);
crate::foundations::layout!(
    reovim_tag_stack_layout,
    Entry {
        name,
        mark,
        current,
        number,
        user
    },
    Mark {
        position,
        number,
        timestamp,
        view,
        additional
    },
    View {
        top_offset,
        skipcol
    },
    Position { line, col, extra },
    StackHost {
        function,
        active,
        number_buffer,
        capacity,
        max_line
    }
);
