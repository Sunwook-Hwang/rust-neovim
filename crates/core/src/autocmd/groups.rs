//! Group identity maps and command/query parsing share the registry owner.
use super::{
    MetadataHost, field, parse,
    registry::{self, RegistryHost},
    white,
};
use crate::{decoration::ApiString, garray::string_len, maps};
use core::{ffi::c_void, mem::size_of, ptr};
const ERROR: i32 = -2;
const ALL: i32 = -3;
const DELETED: i32 = -4;
#[repr(C)]
pub struct GroupHost {
    pub registry: *const RegistryHost,
    pub metadata: *const MetadataHost,
    pub current: *mut i32,
    pub next: *mut i32,
    pub deleted: *mut *const u8,
    pub include: *const bool,
    pub compare: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32,
    pub path_compare: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32,
    pub message: unsafe extern "C-unwind" fn(i32, *const u8),
    pub deleted_text: unsafe extern "C-unwind" fn() -> *const u8,
}
unsafe fn duplicate(h: &GroupHost, text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let p = ((*(*h.registry).arrays).alloc)(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, length);
        *p.add(length) = 0;
        p
    }
}
unsafe fn borrowed(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() { 0 } else { string_len(text) },
        }
    }
}
unsafe fn find(h: &GroupHost, name: *const u8) -> i32 {
    unsafe {
        find_key(h, borrowed(name))
    }
}
unsafe fn find_key(h: &GroupHost, key: ApiString) -> i32 {
    unsafe {
        let r = &*h.registry;
        let initial = 0i32;
        let value = *maps::reovim_map_get(
            r.names,
            ptr::addr_of!(key).cast(),
            size_of::<ApiString>(),
            3,
            size_of::<i32>(),
            ptr::addr_of!(initial).cast(),
            r.arrays,
        )
        .cast::<i32>();
        if value == DELETED || value > 0 {
            value
        } else {
            ERROR
        }
    }
}
unsafe fn map_delete(h: &GroupHost, id: i32, name: *const u8) {
    unsafe {
        let r = &*h.registry;
        if !name.is_null() {
            let mut key = ApiString {
                data: name.cast_mut(),
                size: string_len(name),
            };
            let mut original = ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
            let mut value = 0i32;
            maps::reovim_map_del(
                r.names,
                ptr::addr_of_mut!(key).cast(),
                size_of::<ApiString>(),
                3,
                size_of::<i32>(),
                ptr::addr_of_mut!(value).cast(),
                ptr::addr_of_mut!(original).cast(),
                r.arrays,
            );
            ((*r.arrays).free)(original.data.cast());
        }
        if id > 0 {
            let mut key = id;
            let mut value = ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
            maps::reovim_map_del(
                r.ids,
                ptr::addr_of_mut!(key).cast(),
                size_of::<i32>(),
                0,
                size_of::<ApiString>(),
                ptr::addr_of_mut!(value).cast(),
                ptr::null_mut(),
                r.arrays,
            );
            ((*r.arrays).free)(value.data.cast());
        }
    }
}
pub(super) unsafe fn deleted(h: &GroupHost) -> *mut u8 {
    unsafe {
        if (*h.deleted).is_null() {
            *h.deleted = (h.deleted_text)();
        }
        (*h.deleted).cast_mut()
    }
}
pub(super) unsafe fn name(h: &GroupHost, mut group: i32) -> *mut u8 {
    unsafe {
        debug_assert!(group != 0);
        if group == DELETED {
            return deleted(h);
        }
        if group == ALL {
            group = *h.current;
        }
        if group == *h.next {
            return c"END".as_ptr().cast_mut().cast();
        }
        if group > *h.next {
            return ptr::null_mut();
        }
        let r = &*h.registry;
        let initial = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
        let value = *maps::reovim_map_get(
            r.ids,
            ptr::addr_of!(group).cast(),
            size_of::<i32>(),
            0,
            size_of::<ApiString>(),
            ptr::addr_of!(initial).cast(),
            r.arrays,
        )
        .cast::<ApiString>();
        if value.data.is_null() {
            deleted(h)
        } else {
            value.data
        }
    }
}
unsafe fn put_name(h: &GroupHost, key: ApiString, value: i32) {
    unsafe {
        let r = &*h.registry;
        let initial = 0i32;
        maps::reovim_map_put_ref(
            r.names,
            ptr::addr_of!(key).cast(),
            size_of::<ApiString>(),
            3,
            size_of::<i32>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            r.arrays,
        )
        .cast::<i32>()
        .write(value);
    }
}
pub(super) unsafe fn add(h: &GroupHost, text: *const u8) -> i32 {
    unsafe {
        debug_assert!((h.compare)(text, c"end".as_ptr().cast()) != 0);
        let mut key = borrowed(text);
        let old = find_key(h, key);
        if old > 0 {
            return old;
        }
        if old == DELETED {
            map_delete(h, old, text);
            // Reacquire the name after the deletion/free service boundary.
            key = borrowed(text);
        }
        let id = *h.next;
        *h.next += 1;
        let mut value = key;
        // Native cstr_to_string preserves NULL, and duplicates non-NULL empty strings.
        // The two maps own independent allocations.
        if !text.is_null() {
            key.data = duplicate(h, text, key.size);
            value.data = duplicate(h, text, value.size);
        }
        put_name(h, key, id);
        let r = &*h.registry;
        let initial = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
        maps::reovim_map_put_ref(
            r.ids,
            ptr::addr_of!(id).cast(),
            size_of::<i32>(),
            0,
            size_of::<ApiString>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            r.arrays,
        )
        .cast::<ApiString>()
        .write(value);
        id
    }
}
pub(super) unsafe fn delete(h: &GroupHost, text: *const u8, legacy: bool) {
    unsafe {
        let group = find(h, text);
        if group == ERROR {
            (h.message)(0, text);
            return;
        }
        if group == *h.current {
            (h.message)(1, text);
            return;
        }
        let r = &*h.registry;
        for event in 0..r.count {
            let commands = r.commands.add(event as usize);
            let mut i = 0;
            while i < (*commands).size {
                let ac = (*commands).items.add(i);
                let pat = (*ac).pattern;
                if !pat.is_null() && (*pat).group == group {
                    if legacy {
                        (h.message)(2, text);
                        put_name(h, borrowed(text), DELETED);
                        map_delete(h, (*pat).group, ptr::null());
                        return;
                    }
                    registry::release(r, ac);
                }
                i += 1;
            }
        }
        map_delete(h, group, text);
        registry::cleanup(r);
    }
}
pub(super) unsafe fn argument_group(h: &GroupHost, input: *mut *mut u8) -> i32 {
    unsafe {
        let start = *input;
        let mut p = start;
        while *p != 0 && !white(*p) && *p != b'|' {
            p = p.add(1);
        }
        if p == start {
            return ALL;
        }
        let copy = duplicate(h, start, p.offset_from(start) as usize);
        let group = find(h, copy);
        if group != ERROR {
            while white(*p) {
                p = p.add(1);
            }
            *input = p;
        }
        ((*(*h.registry).arrays).free)(copy.cast());
        if group == ERROR { ALL } else { group }
    }
}
pub(super) unsafe fn event_skip(h: &GroupHost, input: *mut u8, have_group: bool) -> *mut u8 {
    unsafe {
        if *input == b'*' {
            if *input.add(1) != 0 && !white(*input.add(1)) {
                (h.message)(3, input);
                return ptr::null_mut();
            }
            return input.add(1);
        }
        let mut p = input;
        while *p != 0 && *p != b'|' && !white(*p) {
            let mut end = ptr::null_mut();
            if parse(&*h.metadata, p, &mut end) >= (*h.metadata).count {
                (h.message)(if have_group { 4 } else { 5 }, p);
                return ptr::null_mut();
            }
            p = end;
        }
        p
    }
}
unsafe fn split(text: *mut u8) -> *mut u8 {
    unsafe {
        let mut p = text;
        while *p != 0 {
            if *p == b'#' {
                *p = 0;
                return p.add(1);
            }
            p = p.add(1);
        }
        ptr::null_mut()
    }
}
unsafe fn exists(h: &GroupHost, input: *const u8) -> bool {
    unsafe {
        let copy = duplicate(h, input, string_len(input));
        let mut pattern = split(copy);
        let mut group = find(h, copy);
        let event_name;
        if group == ERROR {
            group = ALL;
            event_name = copy;
        } else {
            if pattern.is_null() {
                ((*(*h.registry).arrays).free)(copy.cast());
                return true;
            }
            event_name = pattern;
            pattern = split(event_name);
        }
        let m = &*h.metadata;
        let mut end = ptr::null_mut();
        let event = parse(m, event_name, &mut end);
        let mut result = false;
        if event != m.count {
            let commands = (*h.registry).commands.add(event as usize);
            let buffer =
                if !pattern.is_null() && (h.compare)(pattern, c"<buffer>".as_ptr().cast()) == 0 {
                    *m.current_buffer
                } else {
                    ptr::null_mut()
                };
            for i in 0..(*commands).size {
                let pat = (*(*commands).items.add(i)).pattern;
                if !pat.is_null()
                    && (group == ALL || (*pat).group == group)
                    && (pattern.is_null()
                        || if buffer.is_null() {
                            (h.path_compare)((*pat).pattern, pattern) == 0
                        } else {
                            (*pat).buffer == *field::<i32>(buffer, m.buffer_number)
                        })
                {
                    result = true;
                    break;
                }
            }
        }
        ((*(*h.registry).arrays).free)(copy.cast());
        result
    }
}
macro_rules! export {
    ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Host and editor-owned storage follow the Native group lifetime contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const GroupHost)->$ret{unsafe{($body)(&*host)}}
    };
}
export!(reovim_autocmd_group_map_delete,(id:i32,text:*const u8)->(),|h|map_delete(h,id,text));
export!(reovim_autocmd_deleted_group,()->*mut u8,deleted);
export!(reovim_autocmd_group_add,(text:*const u8)->i32,|h|add(h,text));
export!(reovim_autocmd_group_find,(text:*const u8)->i32,|h|find(h,text));
export!(reovim_autocmd_group_name,(group:i32)->*mut u8,|h|name(h,group));
export!(reovim_autocmd_group_exists,(text:*const u8)->bool,|h|find(h,text)>0);
export!(reovim_autocmd_group_delete,(text:*const u8,legacy:bool)->(),|h|delete(h,text,legacy));
export!(reovim_autocmd_argument_group,(input:*mut *mut u8)->i32,|h|argument_group(h,input));
export!(reovim_autocmd_event_skip,(input:*mut u8,have_group:bool)->*mut u8,|h|event_skip(h,input,have_group));
export!(reovim_autocmd_exists,(text:*const u8)->bool,|h|exists(h,text));
export!(reovim_autocmd_expand_group,(_xp:*mut c_void,index:i32)->*mut u8,|h|name(h,index+1));
export!(reovim_autocmd_expand_event,(_xp:*mut c_void,index:i32)->*mut u8,|h:&GroupHost| {
    let n=name(h,index+1);
    if !n.is_null(){return if !*h.include || n==deleted(h){c"".as_ptr().cast_mut().cast()}else{n};}
    let i=index-*h.next;
    if i<0 || i>=(*h.metadata).count {ptr::null_mut()} else {(*(*h.metadata).names.add(i as usize)).name.cast_mut()}
});
export!(reovim_autocmd_event_no_group,(_xp:*mut c_void,index:i32,window:bool)->*mut u8,|h:&GroupHost| {
    let m=&*h.metadata;
    if index<0 || index>=m.count{return ptr::null_mut();}
    if !window{return (*m.names.add(index as usize)).name.cast_mut();}
    let mut j=0;
    for i in 0..m.count {
        j+=i32::from((*m.names.add(i as usize)).event<=0);
        if j==index+1{return (*m.names.add(i as usize)).name.cast_mut();}
    }
    ptr::null_mut()
});
crate::foundations::layout!(
    reovim_autocmd_groups_layout,
    GroupHost {
        registry,
        metadata,
        current,
        next,
        deleted,
        include,
        compare,
        path_compare,
        message,
        deleted_text
    }
);
