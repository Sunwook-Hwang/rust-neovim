use super::{ApiString, Context, FileId, List, Stack, StateCfg, Visited};
use crate::paths::{reovim_path_separator, reovim_path_with_url, wildcard::reovim_path_free_wild};
use core::{
    mem::{offset_of, size_of},
    ptr, slice,
};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use reovim_base::grapheme::reovim_cluster_len;
use reovim_base::text::length;
use reovim_base::utf8::reovim_utf_ptr2char;

pub unsafe fn copy_string(mut p: *const u8, mut size: usize, _h: &StateCfg) -> ApiString {
    unsafe {
        if p.is_null() {
            p = c"".as_ptr().cast();
            size = 0;
        }
        ApiString {
            data: reovim_xmemdupz(p.cast(), size).cast(),
            size,
        }
    }
}

unsafe extern "C" fn reovim_file_search_clear_string(s: *mut ApiString, _h: &StateCfg) {
    unsafe {
        reovim_xfree((*s).data.cast());
        *s = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
    }
}

pub unsafe extern "C" fn reovim_file_search_stack_new(
    fixed: *const u8,
    fixed_len: usize,
    wild: *const u8,
    wild_len: usize,
    level: i32,
    empty_star: i32,
    h: &StateCfg,
) -> *mut Stack {
    unsafe {
        let p = reovim_xmalloc(size_of::<Stack>()).cast::<Stack>();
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
pub unsafe extern "C" fn reovim_file_search_push(ctx: *mut Context, stack: *mut Stack) {
    unsafe {
        if !stack.is_null() {
            (*stack).prev = (*ctx).stack;
            (*ctx).stack = stack;
        }
    }
}
pub unsafe extern "C" fn reovim_file_search_pop(ctx: *mut Context) -> *mut Stack {
    unsafe {
        let p = (*ctx).stack;
        if !p.is_null() {
            (*ctx).stack = (*p).prev;
        }
        p
    }
}
pub unsafe extern "C" fn reovim_file_search_stack_free(stack: *mut Stack, h: &StateCfg) {
    unsafe {
        if !stack.is_null() {
            reovim_file_search_clear_string(&raw mut (*stack).fixed, h);
            reovim_file_search_clear_string(&raw mut (*stack).wild, h);
            reovim_path_free_wild((*stack).count, (*stack).names);
            reovim_xfree(stack.cast());
        }
    }
}
pub unsafe extern "C" fn reovim_file_search_clear(ctx: *mut Context, h: &StateCfg) {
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
                reovim_xfree((*p).data.cast());
                p = p.add(1);
            }
            reovim_xfree((*ctx).stops.cast());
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
pub unsafe extern "C" fn reovim_file_search_cleanup(ctx: *mut Context, h: &StateCfg) {
    unsafe {
        if !ctx.is_null() {
            reovim_file_search_free_visited(ctx, h);
            reovim_file_search_clear(ctx, h);
            reovim_xfree(ctx.cast());
        }
    }
}
pub unsafe extern "C" fn reovim_file_search_free_visited(ctx: *mut Context, h: &StateCfg) {
    unsafe {
        if !ctx.is_null() {
            reovim_file_search_free_lists(&raw mut (*ctx).file_lists, h);
            reovim_file_search_free_lists(&raw mut (*ctx).dir_lists, h);
        }
    }
}
unsafe extern "C" fn reovim_file_search_free_lists(head: *mut *mut List, h: &StateCfg) {
    unsafe {
        while !(*head).is_null() {
            let list = *head;
            let next = (*list).next;
            reovim_file_search_free_entries((*list).visited, h);
            reovim_xfree((*list).name.cast());
            reovim_xfree(list.cast());
            *head = next;
        }
    }
}
unsafe extern "C" fn reovim_file_search_free_entries(mut entry: *mut Visited, _h: &StateCfg) {
    unsafe {
        while !entry.is_null() {
            let next = (*entry).next;
            reovim_xfree((*entry).wild.cast());
            reovim_xfree(entry.cast());
            entry = next;
        }
    }
}
pub unsafe extern "C" fn reovim_file_search_get_list(
    name: *const u8,
    len: usize,
    head: *mut *mut List,
    h: &StateCfg,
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
        let p = reovim_xmalloc(size_of::<List>()).cast::<List>();
        p.write(List {
            next: *head,
            name: reovim_xmemdupz(name.cast(), len).cast(),
            visited: ptr::null_mut(),
        });
        *head = p;
        p
    }
}
unsafe extern "C" fn reovim_file_search_wild_equal(
    mut a: *const u8,
    mut b: *const u8,
    h: &StateCfg,
) -> bool {
    unsafe {
        if a == b {
            return true;
        }
        if a.is_null() || b.is_null() {
            return false;
        }
        let _mb = &*h.mbyte;
        let arabic = crate::upcalls::reovim_upcall_l3_regex_arabic_shaping();
        let (mut prev, mut older) = (0, 0);
        while *a != 0 && *b != 0 {
            let (x, y) = (reovim_utf_ptr2char(a), reovim_utf_ptr2char(b));
            let equal = if *h.ignore_case != 0 {
                crate::upcalls::reovim_upcall_l3_regex_mb_tolower(x)
                    == crate::upcalls::reovim_upcall_l3_regex_mb_tolower(y)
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
pub unsafe extern "C" fn reovim_file_search_visit(
    head: *mut *mut Visited,
    name: *const u8,
    len: usize,
    wild: *const u8,
    wild_len: usize,
    h: &StateCfg,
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
        let p = reovim_xmalloc(offset_of!(Visited, name) + (*scratch).size + 1).cast::<Visited>();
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
            reovim_xmemdupz(wild.cast(), wild_len).cast()
        };
        (*p).next = *head;
        *head = p;
        1
    }
}
pub unsafe extern "C" fn reovim_file_search_in_stoplist(
    path: *const u8,
    mut len: usize,
    mut stops: *const ApiString,
    platform: u32,
    h: &StateCfg,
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
/// Splits a `;`-delimited stopdir string in place, unescaping `\;` to `;`.
///
/// Writes a NUL terminator at the end of the first segment (and at the `;` separator if present),
/// returning the byte index of the start of the next segment, or `None` if there is no `;`.
fn split_stopdir_in_place(bytes: &mut [u8]) -> Option<usize> {
    let mut src = 0usize;
    let mut dst = 0usize;
    while src < bytes.len() && bytes[src] != 0 && bytes[src] != b';' {
        if bytes[src] == b'\\' && bytes.get(src + 1) == Some(&b';') {
            src += 1;
        }
        bytes[dst] = bytes[src];
        dst += 1;
        src += 1;
    }
    let has_next = bytes.get(src) == Some(&b';');
    bytes[dst] = 0;
    if has_next {
        bytes[src] = 0;
        Some(src + 1)
    } else {
        None
    }
}

pub unsafe extern "C" fn reovim_file_search_split_stopdir(src: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid mutable NUL-terminated stopdir string.
    unsafe {
        let len = length(src);
        let bytes = slice::from_raw_parts_mut(src, len + 1);
        match split_stopdir_in_place(bytes) {
            Some(next) => src.add(next),
            None => ptr::null_mut(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split_stopdir_in_place;

    #[test]
    fn split_stopdir_unescapes_semicolons_and_advances() {
        let mut buf = b"a\\;b;c\0".to_vec();
        let next = split_stopdir_in_place(&mut buf).unwrap();
        assert_eq!(&buf[..3], b"a;b");
        assert_eq!(buf[3], 0);
        assert_eq!(&buf[next..next + 1], b"c");
        assert_eq!(split_stopdir_in_place(&mut buf[next..]), None);
    }
}
