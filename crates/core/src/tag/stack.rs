//! Tag stack storage reuses canonical marks and Rust value/container owners.
use crate::value::{
    self, Dict, List,
    abi_types::{Mark, MarkView as View},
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
pub(super) const CAPACITY: i32 = 20;
pub(super) const MAX_LINE: i32 = i32::MAX;
unsafe fn error(code: i32) {
    unsafe {
        let msg = if code == 0 {
            c"E986: Cannot modify the tag stack within tagfunc"
                .as_ptr()
                .cast()
        } else {
            c"E714: List required".as_ptr().cast()
        };
        let m = &raw const super::retired::reovim_message_core_host;
        crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(msg), m);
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
unsafe fn entries(w: *mut c_void) -> *mut Entry {
    unsafe { w.cast::<u8>().add(super::function::WINDOW_STACK).cast() }
}
#[inline]
unsafe fn length(w: *mut c_void) -> *mut i32 {
    unsafe { w.cast::<u8>().add(super::function::WINDOW_LENGTH).cast() }
}
#[inline]
unsafe fn index(w: *mut c_void) -> *mut i32 {
    unsafe { w.cast::<u8>().add(super::function::WINDOW_INDEX).cast() }
}
pub(crate) unsafe fn reovim_tag_stack_free(item: *mut Entry) {
    unsafe {
        let _v = &super::retired::reovim_value_host;
        crate::allocation::xfree((*item).name.cast());
        (*item).name = ptr::null_mut();
        crate::allocation::xfree((*item).user.cast());
        (*item).user = ptr::null_mut();
    }
}
unsafe fn clear(w: *mut c_void) {
    unsafe {
        let mut i = 0;
        while i < *length(w) {
            reovim_tag_stack_free(entries(w).add(i as usize));
            i += 1;
        }
        *length(w) = 0;
        *index(w) = 0;
    }
}
unsafe fn shift(w: *mut c_void) {
    unsafe {
        let base = entries(w);
        reovim_tag_stack_free(base);
        let len = *length(w);
        ptr::copy(base.add(1), base, (len - 1) as usize);
        *length(w) -= 1;
    }
}
#[allow(clippy::too_many_arguments)] // Native owned-name/user and by-value position ABI.
unsafe fn push(
    w: *mut c_void,
    name: *mut u8,
    number: i32,
    current: i32,
    position: Position,
    file: i32,
    user: *mut u8,
) {
    unsafe {
        let base = entries(w);
        let mut idx = *length(w);
        if idx >= CAPACITY {
            shift(w);
            idx = CAPACITY - 1;
        }
        *length(w) += 1;
        let e = base.add(idx as usize);
        (*e).name = name;
        (*e).number = number;
        (*e).current = current.max(0);
        (*e).mark.position = position;
        (*e).mark.number = file;
        (*e).mark.view = View {
            top_offset: MAX_LINE,
            skipcol: 0,
        };
        (*e).user = user;
    }
}
unsafe fn details(e: *mut Entry, out: *mut Dict) {
    unsafe {
        let v = &raw const super::retired::reovim_value_host;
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
pub(crate) unsafe fn reovim_tag_stack_get(w: *mut c_void, out: *mut Dict) {
    unsafe {
        let v = &raw const super::retired::reovim_value_host;
        value::reovim_tv_dict_add_nr(v, out, c"length".as_ptr().cast(), 6, i64::from(*length(w)));
        value::reovim_tv_dict_add_nr(
            v,
            out,
            c"curidx".as_ptr().cast(),
            6,
            i64::from((*index(w)).wrapping_add(1)),
        );
        let list = value::reovim_tv_list_alloc(v, 2);
        value::reovim_tv_dict_add_list(v, out, c"items".as_ptr().cast(), 5, list);
        let mut i = 0;
        while i < *length(w) {
            let d = value::reovim_tv_dict_alloc(v);
            value::reovim_tv_list_append_dict(v, list, d);
            details(entries(w).add(i as usize), d);
            i += 1;
        }
    }
}
unsafe fn add_list(w: *mut c_void, list: *mut List) {
    unsafe {
        let v = &raw const super::retired::reovim_value_host;
        let eval = &raw const super::retired::reovim_evaluator_host;
        let num_buf = super::retired::dict_number_buffer_ptr();
        let mut item = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !item.is_null() {
            let tv = ptr::addr_of_mut!((*item).value);
            if (*tv).kind == 5 && !(*tv).data.dict.is_null() {
                let d = (*tv).data.dict;
                let from = value::dict_find_known(v, d, c"from".as_ptr().cast(), 4, FROM_HASH);
                if !from.is_null() {
                    let mut pos = MaybeUninit::<Position>::uninit();
                    let mut file = MaybeUninit::<i32>::uninit();
                    if value::expression::evaluator::reovim_list2fpos(
                        eval,
                        ptr::addr_of_mut!((*from).value),
                        pos.as_mut_ptr().cast(),
                        file.as_mut_ptr(),
                        ptr::null_mut(),
                        false,
                    ) == 1
                    {
                        let name = value::dict_owned_string_known(
                            v,
                            d,
                            c"tagname".as_ptr().cast(),
                            7,
                            TAGNAME_HASH,
                            num_buf,
                        );
                        if !name.is_null() {
                            let mut pos = pos.assume_init();
                            if pos.col > 0 {
                                pos.col -= 1;
                            }
                            let number = value::dict_number_known(
                                v,
                                d,
                                c"bufnr".as_ptr().cast(),
                                5,
                                BUFNR_HASH,
                            ) as i32;
                            let current = (value::dict_number_known(
                                v,
                                d,
                                c"matchnr".as_ptr().cast(),
                                7,
                                MATCHNR_HASH,
                            ) as i32)
                                .wrapping_sub(1);
                            let user = value::dict_owned_string_known(
                                v,
                                d,
                                c"user_data".as_ptr().cast(),
                                9,
                                USER_DATA_HASH,
                                num_buf,
                            );
                            push(w, name, number, current, pos, file.assume_init(), user);
                        }
                    }
                }
            }
            item = (*item).next;
        }
    }
}
unsafe fn set_index(w: *mut c_void, i: i32) {
    unsafe {
        *index(w) = i;
        *index(w) = (*index(w)).max(0).min(*length(w));
    }
}
pub(crate) unsafe fn reovim_tag_stack_set(w: *mut c_void, d: *const Dict, action: i32) -> i32 {
    unsafe {
        if super::retired::tfu_in_use {
            error(0);
            return 0;
        }
        let v = &raw const super::retired::reovim_value_host;
        let mut list = ptr::null_mut();
        let di = value::dict_find_known(v, d, c"items".as_ptr().cast(), 5, ITEMS_HASH);
        if !di.is_null() {
            if (*di).value.kind != 4 {
                error(1);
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
            set_index(w, idx);
        }
        if action == i32::from(b't') {
            let base = entries(w);
            let idx = *index(w);
            let mut len = *length(w);
            while idx < len {
                len -= 1;
                reovim_tag_stack_free(base.add(len as usize));
            }
            *length(w) = len;
        }
        if !list.is_null() {
            if action == i32::from(b'r') {
                clear(w);
            }
            add_list(w, list);
            *index(w) = *length(w);
        }
        1
    }
}
