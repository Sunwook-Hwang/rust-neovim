use super::{ApiString, Context, FileId, List, Stack, StateHost, Visited};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use crate::grapheme::reovim_cluster_len;
use crate::paths::{reovim_path_separator, reovim_path_with_url, wildcard::reovim_path_free_wild};
use crate::utf8::reovim_utf_ptr2char;
use crate::value::mbyte::reovim_mb_tolower;
use core::{
    mem::{offset_of, size_of},
    ptr,
};

pub(super) unsafe fn copy_string(mut p: *const u8, mut size: usize, h: &StateHost) -> ApiString {
    unsafe {
        if p.is_null() {
            p = c"".as_ptr().cast();
            size = 0;
        }
        ApiString {
            data: reovim_xmemdupz(p.cast(), size, h.alloc).cast(),
            size,
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_search_clear_string(s: *mut ApiString, h: &StateHost) {
    unsafe {
        reovim_xfree((*s).data.cast(), h.alloc);
        *s = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_stack_new(
    fixed: *const u8,
    fixed_len: usize,
    wild: *const u8,
    wild_len: usize,
    level: i32,
    empty_star: i32,
    h: &StateHost,
) -> *mut Stack {
    unsafe {
        let p = reovim_xmalloc(size_of::<Stack>(), h.alloc).cast::<Stack>();
        p.write(Stack {
            prev: ptr::null_mut(),
            fixed: copy_string(fixed, fixed_len, h),
            wild: copy_string(wild, wild_len, h),
            names: ptr::null_mut(),
            count: 0,
            index: 0,
            stage: 0,
            level,
            empty_star,
        });
        p
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_push(ctx: *mut Context, stack: *mut Stack) {
    unsafe {
        if !stack.is_null() {
            (*stack).prev = (*ctx).stack;
            (*ctx).stack = stack;
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_pop(ctx: *mut Context) -> *mut Stack {
    unsafe {
        let p = (*ctx).stack;
        if !p.is_null() {
            (*ctx).stack = (*p).prev;
        }
        p
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_stack_free(stack: *mut Stack, h: &StateHost) {
    unsafe {
        if !stack.is_null() {
            reovim_file_search_clear_string(&raw mut (*stack).fixed, h);
            reovim_file_search_clear_string(&raw mut (*stack).wild, h);
            reovim_path_free_wild((*stack).count, (*stack).names, h.alloc);
            reovim_xfree(stack.cast(), h.alloc);
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_clear(ctx: *mut Context, h: &StateHost) {
    unsafe {
        loop {
            let p = reovim_file_search_pop(ctx);
            if p.is_null() {
                break;
            }
            reovim_file_search_stack_free(p, h);
        }
        if !(*ctx).stops.is_null() {
            let mut p = (*ctx).stops;
            while !(*p).data.is_null() {
                reovim_xfree((*p).data.cast(), h.alloc);
                p = p.add(1);
            }
            reovim_xfree((*ctx).stops.cast(), h.alloc);
            (*ctx).stops = ptr::null_mut();
        }
        for s in [
            &raw mut (*ctx).file,
            &raw mut (*ctx).start,
            &raw mut (*ctx).fixed,
            &raw mut (*ctx).wild,
        ] {
            reovim_file_search_clear_string(s, h);
        }
        (*ctx).level = 0;
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_cleanup(ctx: *mut Context, h: &StateHost) {
    unsafe {
        if !ctx.is_null() {
            reovim_file_search_free_visited(ctx, h);
            reovim_file_search_clear(ctx, h);
            reovim_xfree(ctx.cast(), h.alloc);
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_free_visited(ctx: *mut Context, h: &StateHost) {
    unsafe {
        if !ctx.is_null() {
            reovim_file_search_free_lists(&raw mut (*ctx).file_lists, h);
            reovim_file_search_free_lists(&raw mut (*ctx).dir_lists, h);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_search_free_lists(head: *mut *mut List, h: &StateHost) {
    unsafe {
        while !(*head).is_null() {
            let list = *head;
            let next = (*list).next;
            reovim_file_search_free_entries((*list).visited, h);
            reovim_xfree((*list).name.cast(), h.alloc);
            reovim_xfree(list.cast(), h.alloc);
            *head = next;
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_search_free_entries(mut entry: *mut Visited, h: &StateHost) {
    unsafe {
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_xfree((*entry).wild.cast(), h.alloc);
            reovim_xfree(entry.cast(), h.alloc);
            entry = next;
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_get_list(
    name: *const u8,
    len: usize,
    head: *mut *mut List,
    h: &StateHost,
) -> *mut List {
    unsafe {
        let mut p = *head;
        while !p.is_null() {
            if (h.compare)(name, (*p).name) == 0 {
                if let Some(trace) = h.trace_list {
                    trace(true, name);
                }
                return p;
            }
            p = (*p).next;
        }
        if let Some(trace) = h.trace_list {
            trace(false, name);
        }
        let p = reovim_xmalloc(size_of::<List>(), h.alloc).cast::<List>();
        p.write(List {
            next: *head,
            name: reovim_xmemdupz(name.cast(), len, h.alloc).cast(),
            visited: ptr::null_mut(),
        });
        *head = p;
        p
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_search_wild_equal(
    mut a: *const u8,
    mut b: *const u8,
    h: &StateHost,
) -> bool {
    unsafe {
        if a == b {
            return true;
        }
        if a.is_null() || b.is_null() {
            return false;
        }
        let mb = &*h.mbyte;
        let arabic = *mb.arabic != 0 && *mb.bidi == 0;
        let (mut prev, mut older) = (0, 0);
        while *a != 0 && *b != 0 {
            let (x, y) = (reovim_utf_ptr2char(a), reovim_utf_ptr2char(b));
            let equal = if *h.ignore_case != 0 {
                reovim_mb_tolower(x, mb) == reovim_mb_tolower(y, mb)
            } else {
                x == y
            };
            if !equal && (prev != 42 || older != 42) {
                return false;
            }
            older = prev;
            prev = x;
            a = a.add(reovim_cluster_len(a, 0, false, h.breaks, arabic) as usize);
            b = b.add(reovim_cluster_len(b, 0, false, h.breaks, arabic) as usize);
        }
        *a == *b
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_visit(
    head: *mut *mut Visited,
    name: *const u8,
    len: usize,
    wild: *const u8,
    wild_len: usize,
    h: &StateHost,
) -> i32 {
    unsafe {
        let url = reovim_path_with_url(name) != 0;
        let scratch = h.scratch;
        let mut id = FileId::default();
        if url {
            if len >= h.maxpath {
                return 0;
            }
            ptr::copy(name, (*scratch).data, len);
            *(*scratch).data.add(len) = 0;
            (*scratch).size = len;
        } else {
            *(*scratch).data = 0;
            (*scratch).size = 0;
            if !(h.stat)(name, &mut id) {
                return 0;
            }
        }
        let mut p = *head;
        while !p.is_null() {
            let same = if url {
                (h.compare)((&raw const (*p).name).cast(), (*scratch).data) == 0
            } else {
                (*p).valid && (*p).id == id
            };
            if same && reovim_file_search_wild_equal((*p).wild, wild, h) {
                return 0;
            }
            p = (*p).next;
        }
        let p = reovim_xmalloc(offset_of!(Visited, name) + (*scratch).size + 1, h.alloc)
            .cast::<Visited>();
        (*p).valid = !url;
        (&raw mut (*p).id).write(id);
        ptr::copy_nonoverlapping(
            (*scratch).data,
            (&raw mut (*p).name).cast(),
            (*scratch).size + 1,
        );
        (*p).wild = if wild.is_null() {
            ptr::null_mut()
        } else {
            reovim_xmemdupz(wild.cast(), wild_len, h.alloc).cast()
        };
        (*p).next = *head;
        *head = p;
        1
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_in_stoplist(
    path: *const u8,
    mut len: usize,
    mut stops: *const ApiString,
    platform: u32,
    h: &StateHost,
) -> bool {
    unsafe {
        while len > 1 && reovim_path_separator((*path.add(len - 1)).into(), platform, false) {
            len -= 1;
        }
        if len == 0 {
            return true;
        }
        while !(*stops).data.is_null() {
            let s = &*stops;
            if (h.compare_n)(s.data, path, len) == 0
                && (s.size <= len
                    || reovim_path_separator((*s.data.add(len)).into(), platform, false))
            {
                return true;
            }
            stops = stops.add(1);
        }
        false
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_file_search_split_stopdir(mut src: *mut u8) -> *mut u8 {
    unsafe {
        let mut dst = src;
        while *src != 0 && *src != b';' {
            if *src == b'\\' && *src.add(1) == b';' {
                src = src.add(1);
            }
            *dst = *src;
            dst = dst.add(1);
            src = src.add(1);
        }
        let has_next = *src == b';';
        *dst = 0;
        if has_next {
            *src = 0;
            src.add(1)
        } else {
            ptr::null_mut()
        }
    }
}
