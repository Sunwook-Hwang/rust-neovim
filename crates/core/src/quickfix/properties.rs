//! Quickfix dictionary queries preserve key order, partial insertion and value owners.
use super::{
    control::{self, ControlHost},
    Entry, List, Stack,
};
use crate::value::{self, window, Dict, DictItem, List as Values, Value, ValueHost};
use core::{ffi::c_void, ptr};
unsafe fn values(h: &ControlHost) -> *const ValueHost {
    unsafe { (*(*(*h.flow).parser).ownership).values }
}
unsafe fn find(h: &ControlHost, d: *const Dict, key: &[u8]) -> *mut DictItem {
    unsafe { value::reovim_tv_dict_find(values(h), d, key.as_ptr(), (key.len() - 1) as isize) }
}
unsafe fn number(h: &ControlHost, d: *mut Dict, key: &[u8], n: i64) -> i32 {
    unsafe { value::reovim_tv_dict_add_nr(values(h), d, key.as_ptr(), key.len() - 1, n) }
}
unsafe fn string(h: &ControlHost, d: *mut Dict, key: &[u8], s: *const u8) -> i32 {
    unsafe { value::reovim_tv_dict_add_str_len(values(h), d, key.as_ptr(), key.len() - 1, s, -1) }
}
pub(super) unsafe fn ll_window(h: &ControlHost, w: *const c_void) -> bool {
    unsafe {
        let f = &*h.flow;
        let owner = &*(*f.parser).ownership;
        let b = *w
            .cast::<u8>()
            .add((*f.windows).win_buffer)
            .cast::<*mut c_void>();
        crate::storage::buffer::reovim_buffer_type(b, 2, f.buffer)
            && !(*w
                .cast::<u8>()
                .add(owner.window_reference)
                .cast::<*mut Stack>())
            .is_null()
    }
}
unsafe fn stack(h: &ControlHost, w: *const c_void) -> *mut Stack {
    unsafe {
        let owner = &*(*(*h.flow).parser).ownership;
        if w.is_null() {
            *owner.global
        } else {
            *w.cast::<u8>()
                .add(if ll_window(h, w) {
                    owner.window_reference
                } else {
                    owner.window_list
                })
                .cast::<*mut Stack>()
        }
    }
}
unsafe fn is_window(h: &ControlHost, w: *const c_void, s: *const Stack) -> i32 {
    unsafe {
        let f = &*h.flow;
        let owner = &*(*f.parser).ownership;
        let b = *w
            .cast::<u8>()
            .add((*f.windows).win_buffer)
            .cast::<*mut c_void>();
        if window::reovim_buf_valid(b, f.windows)
            && crate::storage::buffer::reovim_buffer_type(b, 2, f.buffer)
        {
            let r = *w
                .cast::<u8>()
                .add(owner.window_reference)
                .cast::<*const Stack>();
            if ((*s).kind == 0 && r.is_null()) || ((*s).kind == 1 && r == s) {
                return 1;
            }
        }
        0
    }
}
unsafe fn first_window(h: &ControlHost) -> *mut c_void {
    unsafe { *(*(*h.flow).windows).first_win }
}
unsafe fn find_window(h: &ControlHost, s: *const Stack) -> *mut c_void {
    unsafe {
        let mut w = first_window(h);
        while !w.is_null() {
            if is_window(h, w, s) != 0 {
                return w;
            }
            w = *w
                .cast::<u8>()
                .add((*(*h.flow).windows).win_next)
                .cast::<*mut c_void>();
        }
        ptr::null_mut()
    }
}
unsafe fn find_file_window(h: &ControlHost, s: *const Stack) -> *mut c_void {
    unsafe {
        let f = &*h.flow;
        let owner = &*(*f.parser).ownership;
        let mut w = first_window(h);
        while !w.is_null() {
            if *w.cast::<u8>().add(owner.window_list).cast::<*const Stack>() == s
                && !crate::storage::buffer::reovim_buffer_type(
                    *w.cast::<u8>()
                        .add((*f.windows).win_buffer)
                        .cast::<*mut c_void>(),
                    2,
                    f.buffer,
                )
            {
                return w;
            }
            w = *w
                .cast::<u8>()
                .add((*f.windows).win_next)
                .cast::<*mut c_void>();
        }
        ptr::null_mut()
    }
}
unsafe fn winid(h: &ControlHost, s: *mut Stack) -> i32 {
    unsafe {
        if s.is_null() {
            return 0;
        }
        let w = find_window(h, s);
        if w.is_null() {
            0
        } else {
            *w.cast::<u8>()
                .add((*(*h.flow).windows).win_handle)
                .cast::<i32>()
        }
    }
}
unsafe fn entry(h: &ControlHost, e: *mut Entry, list: *mut Values) -> i32 {
    unsafe {
        let mut n = (*e).buffer;
        if n != 0 && window::reovim_buflist_findnr(n, (*h.flow).windows).is_null() {
            n = 0;
        }
        let d = value::reovim_tv_dict_alloc(values(h));
        value::reovim_tv_list_append_dict(values(h), list, d);
        let numbers = [
            (b"bufnr\0" as &[u8], n),
            (b"lnum\0", (*e).line),
            (b"end_lnum\0", (*e).end_line),
            (b"col\0", (*e).column),
            (b"end_col\0", (*e).end_column),
            (b"vcol\0", (*e).visual as i32),
            (b"nr\0", (*e).number),
        ];
        for (key, n) in numbers {
            if number(h, d, key, n as i64) == 0 {
                std::process::abort();
            }
        }
        for (key, p) in [
            (b"module\0" as &[u8], (*e).module),
            (b"pattern\0", (*e).pattern),
            (b"text\0", (*e).text),
        ] {
            if string(h, d, key, if p.is_null() { c"".as_ptr().cast() } else { p }) == 0 {
                std::process::abort();
            }
        }
        let kind = [(*e).kind as u8, 0];
        if string(h, d, b"type\0", kind.as_ptr()) == 0 {
            std::process::abort();
        }
        if (*e).user.kind != 0
            && value::reovim_tv_dict_add_tv(
                values(h),
                d,
                c"user_data".as_ptr().cast(),
                9,
                &raw const (*e).user,
            ) == 0
        {
            std::process::abort();
        }
        if number(h, d, b"valid\0", (*e).valid as i64) == 0 {
            std::process::abort();
        }
        1
    }
}
unsafe fn errors(
    h: &ControlHost,
    mut s: *mut Stack,
    w: *mut c_void,
    mut index: i32,
    selected: i32,
    list: *mut Values,
) -> i32 {
    unsafe {
        if s.is_null() {
            s = stack(h, w);
            if s.is_null() {
                return 0;
            }
        }
        if selected < 0 {
            return 1;
        }
        if index == -1 {
            index = (*s).current;
        }
        if index >= (*s).count {
            return 0;
        }
        let l = super::reovim_qf_get_list(s, index);
        if (*l).count <= 0 {
            return 0;
        }
        if selected > (*l).count {
            return 1;
        }
        if selected > (*l).count / 2 {
            let mut e = (*l).last;
            for i in (selected..=(*l).count).rev() {
                if ptr::read_volatile(h.interrupted) || e.is_null() {
                    break;
                }
                if i == selected {
                    return entry(h, e, list);
                }
                e = (*e).previous;
            }
            return 1;
        }
        let mut e = (*l).first;
        let mut i = 1;
        while !ptr::read_volatile(h.interrupted) && i <= (*l).count && !e.is_null() {
            if selected > 0 {
                if selected == i {
                    return entry(h, e, list);
                }
            } else if entry(h, e, list) == 0 {
                return 0;
            }
            i += 1;
            e = (*e).next;
        }
        1
    }
}
unsafe fn lines(h: &ControlHost, what: *mut Dict, di: *mut DictItem, out: *mut Dict) -> i32 {
    unsafe {
        if (*di).value.kind != 4 || (*di).value.data.list.is_null() {
            return 0;
        }
        let mut format = *h.global_format;
        let item = find(h, what, b"efm\0");
        if !item.is_null() {
            if (*item).value.kind != 2 || (*item).value.data.string.is_null() {
                return 0;
            }
            format = (*item).value.data.string;
        }
        let list = value::reovim_tv_list_alloc(values(h), -3);
        let owner = (*(*h.flow).parser).ownership;
        let s = super::reovim_qf_alloc_stack(2, 1, owner);
        if control::reovim_qf_initialize(
            s,
            0,
            ptr::null(),
            ptr::null_mut(),
            &raw mut (*di).value,
            format,
            true,
            0,
            0,
            ptr::null(),
            ptr::null_mut(),
            h,
        ) > 0
        {
            errors(h, s, ptr::null_mut(), 0, 0, list);
            super::reovim_qf_free_list((*s).lists, owner);
        }
        super::reovim_qf_free_stack(s, owner);
        value::reovim_tv_dict_add_list(values(h), out, c"items".as_ptr().cast(), 5, list);
        1
    }
}
unsafe fn buffer_number(h: &ControlHost, s: *const Stack, out: *mut Dict) -> i32 {
    unsafe {
        let n = if !s.is_null()
            && !window::reovim_buflist_findnr((*s).buffer, (*h.flow).windows).is_null()
        {
            (*s).buffer
        } else {
            0
        };
        number(h, out, b"qfbufnr\0", n as i64)
    }
}
const KEYS: [(&[u8], i32); 12] = [
    (b"title\0", 1),
    (b"nr\0", 4),
    (b"winid\0", 8),
    (b"context\0", 16),
    (b"id\0", 32),
    (b"items\0", 2),
    (b"idx\0", 64),
    (b"size\0", 128),
    (b"changedtick\0", 256),
    (b"filewinid\0", 512),
    (b"qfbufnr\0", 1024),
    (b"quickfixtextfunc\0", 2048),
];
unsafe fn flags(h: &ControlHost, what: *const Dict, local: bool) -> i32 {
    unsafe {
        let mut flags = 0;
        if !find(h, what, b"all\0").is_null() {
            flags = if local { 4095 } else { 4095 & !512 };
        }
        for (key, flag) in KEYS {
            if (flag != 512 || local) && !find(h, what, key).is_null() {
                flags |= flag;
            }
        }
        flags
    }
}
unsafe fn index(h: &ControlHost, s: *mut Stack, what: *mut Dict) -> i32 {
    unsafe {
        let mut result = (*s).current;
        let n = find(h, what, b"nr\0");
        if !n.is_null() {
            if (*n).value.kind == 1 {
                let v = (*n).value.data.number;
                if v != 0 {
                    result = (v as i32).wrapping_sub(1);
                    if result < 0 || result >= (*s).count {
                        result = -1;
                    }
                }
            } else if (*n).value.kind == 2
                // an empty string is stored as NULL
                && !(*n).value.data.string.is_null()
                && *(*n).value.data.string == b'$'
                && *(*n).value.data.string.add(1) == 0
            {
                result = (*s).count.wrapping_sub(1);
            } else {
                result = -1;
            }
        }
        let id = find(h, what, b"id\0");
        if !id.is_null() {
            if (*id).value.kind == 1 {
                if (*id).value.data.number != 0 {
                    result = super::reovim_qf_id_index(s, (*id).value.data.number as u32);
                }
            } else {
                result = -1;
            }
        }
        result
    }
}
unsafe fn defaults(h: &ControlHost, s: *mut Stack, flags: i32, local: i32, out: *mut Dict) -> i32 {
    unsafe {
        let mut status = 1;
        for (key, bit) in [
            (b"title\0" as &[u8], 1),
            (b"items\0", 2),
            (b"nr\0", 4),
            (b"winid\0", 8),
            (b"context\0", 16),
            (b"id\0", 32),
            (b"idx\0", 64),
            (b"size\0", 128),
            (b"changedtick\0", 256),
            (b"filewinid\0", 512),
            (b"qfbufnr\0", 1024),
            (b"quickfixtextfunc\0", 2048),
        ] {
            if status == 1 && flags & bit != 0 && (bit != 512 || local != 0) {
                status = match bit {
                    1 | 16 | 2048 => string(h, out, key, c"".as_ptr().cast()),
                    2 => {
                        let l = value::reovim_tv_list_alloc(values(h), -3);
                        value::reovim_tv_dict_add_list(
                            values(h),
                            out,
                            key.as_ptr(),
                            key.len() - 1,
                            l,
                        )
                    }
                    8 => number(h, out, key, winid(h, s) as i64),
                    1024 => buffer_number(h, s, out),
                    _ => number(h, out, key, 0),
                };
            }
        }
        status
    }
}
unsafe fn title(h: &ControlHost, l: *mut List, out: *mut Dict) -> i32 {
    unsafe { string(h, out, b"title\0", (*l).title) }
}
unsafe fn filewinid(h: &ControlHost, w: *const c_void, s: *const Stack, out: *mut Dict) -> i32 {
    unsafe {
        let mut id = 0;
        if !w.is_null() && ll_window(h, w) {
            let other = find_file_window(h, s);
            if !other.is_null() {
                id = *other
                    .cast::<u8>()
                    .add((*(*h.flow).windows).win_handle)
                    .cast::<i32>();
            }
        }
        number(h, out, b"filewinid\0", id as i64)
    }
}
unsafe fn items(h: &ControlHost, s: *mut Stack, index: i32, selected: i32, out: *mut Dict) -> i32 {
    unsafe {
        let list = value::reovim_tv_list_alloc(values(h), -3);
        errors(h, s, ptr::null_mut(), index, selected, list);
        value::reovim_tv_dict_add_list(values(h), out, c"items".as_ptr().cast(), 5, list);
        1
    }
}
unsafe fn context(h: &ControlHost, l: *mut List, out: *mut Dict) -> i32 {
    unsafe {
        if !(*l).context.is_null() {
            let di = value::reovim_tv_dict_item_alloc_len(values(h), c"context".as_ptr().cast(), 7);
            value::reovim_tv_copy(values(h), (*l).context, &raw mut (*di).value);
            let status = value::reovim_tv_dict_add(values(h), out, di);
            if status == 0 {
                value::reovim_tv_dict_item_free(values(h), di);
            }
            status
        } else {
            string(h, out, b"context\0", c"".as_ptr().cast())
        }
    }
}
unsafe fn entry_index(h: &ControlHost, l: *mut List, mut selected: i32, out: *mut Dict) -> i32 {
    unsafe {
        if selected == 0 {
            selected = if (*l).count <= 0 { 0 } else { (*l).index };
        }
        number(h, out, b"idx\0", selected as i64)
    }
}
unsafe fn callback(h: &ControlHost, l: *mut List, out: *mut Dict) -> i32 {
    unsafe {
        if (*l).callback.kind != 0 {
            let mut v = core::mem::MaybeUninit::<Value>::uninit();
            value::expression::reovim_callback_put(
                (*(*(*h.flow).parser).ownership).expression,
                &raw mut (*l).callback,
                v.as_mut_ptr(),
            );
            let status = value::reovim_tv_dict_add_tv(
                values(h),
                out,
                c"quickfixtextfunc".as_ptr().cast(),
                16,
                v.as_ptr(),
            );
            value::clear_value(&*values(h), v.as_mut_ptr());
            status
        } else {
            string(h, out, b"quickfixtextfunc\0", c"".as_ptr().cast())
        }
    }
}
unsafe fn properties(h: &ControlHost, w: *mut c_void, what: *mut Dict, out: *mut Dict) -> i32 {
    unsafe {
        let owner = &*(*(*h.flow).parser).ownership;
        let mut s = *owner.global;
        assert!(!s.is_null());
        let di = find(h, what, b"lines\0");
        if !di.is_null() {
            return lines(h, what, di, out);
        }
        if !w.is_null() {
            s = stack(h, w);
        }
        let mask = flags(h, what, !w.is_null());
        let mut selected = -1;
        if !s.is_null() && (*s).count > 0 {
            selected = index(h, s, what);
        }
        if s.is_null() || (*s).count <= 0 || selected == -1 {
            return defaults(h, s, mask, i32::from(!w.is_null()), out);
        }
        let l = super::reovim_qf_get_list(s, selected);
        let di = find(h, what, b"idx\0");
        let mut eidx = 0;
        if !di.is_null() {
            if (*di).value.kind != 1 {
                return 0;
            }
            eidx = (*di).value.data.number as i32;
        }
        let mut status = 1;
        for bit in [1, 4, 8, 2, 16, 32, 64, 128, 256, 512, 1024, 2048] {
            if status == 1 && mask & bit != 0 && (bit != 512 || !w.is_null()) {
                status = match bit {
                    1 => title(h, l, out),
                    4 => number(h, out, b"nr\0", selected.wrapping_add(1) as i64),
                    8 => number(h, out, b"winid\0", winid(h, s) as i64),
                    2 => items(h, s, selected, eidx, out),
                    16 => context(h, l, out),
                    32 => number(h, out, b"id\0", (*l).id as i64),
                    64 => entry_index(h, l, eidx, out),
                    128 => number(h, out, b"size\0", (*l).count as i64),
                    256 => number(h, out, b"changedtick\0", (*l).changed as i64),
                    512 => filewinid(h, w, s, out),
                    1024 => buffer_number(h, s, out),
                    2048 => callback(h, l, out),
                    _ => unreachable!(),
                };
            }
        }
        status
    }
}
macro_rules! export{($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Borrowed Native state and arguments retain the original Quickfix query contract.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const ControlHost)->$ret{unsafe{$kernel(&*host,$($arg,)*)}}
};}
export!(reovim_qf_export_entry,entry,(e:*mut Entry,list:*mut Values)->i32);
export!(reovim_qf_export_errors,errors,(s:*mut Stack,w:*mut c_void,index:i32,selected:i32,list:*mut Values)->i32);
export!(reovim_qf_export_lines,lines,(what:*mut Dict,di:*mut DictItem,out:*mut Dict)->i32);
export!(reovim_qf_query_winid,winid,(s:*mut Stack)->i32);
export!(reovim_qf_query_buffer,buffer_number,(s:*const Stack,out:*mut Dict)->i32);
export!(reovim_qf_query_flags,flags,(what:*const Dict,local:bool)->i32);
export!(reovim_qf_query_index,index,(s:*mut Stack,what:*mut Dict)->i32);
export!(reovim_qf_query_defaults,defaults,(s:*mut Stack,flags:i32,local:i32,out:*mut Dict)->i32);
export!(reovim_qf_query_title,title,(l:*mut List,out:*mut Dict)->i32);
export!(reovim_qf_query_filewinid,filewinid,(w:*const c_void,s:*const Stack,out:*mut Dict)->i32);
export!(reovim_qf_query_items,items,(s:*mut Stack,index:i32,selected:i32,out:*mut Dict)->i32);
export!(reovim_qf_query_context,context,(l:*mut List,out:*mut Dict)->i32);
export!(reovim_qf_query_entry_index,entry_index,(l:*mut List,selected:i32,out:*mut Dict)->i32);
export!(reovim_qf_query_callback,callback,(l:*mut List,out:*mut Dict)->i32);
export!(reovim_qf_query_properties,properties,(w:*mut c_void,what:*mut Dict,out:*mut Dict)->i32);
export!(reovim_qf_is_window,is_window,(w:*const c_void,s:*const Stack)->i32);
export!(reovim_qf_find_window,find_window,(s:*const Stack)->*mut c_void);
export!(reovim_qf_find_file_window,find_file_window,(s:*const Stack)->*mut c_void);
