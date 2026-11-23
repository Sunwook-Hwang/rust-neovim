//! Insert an optional package in runtimepath and splice its entries into a live search cache.
use super::{
    cache::{Item, SearchPath, reovim_runtime_cache},
    pack::reovim_pack_has_entries,
    reovim_allocation_host,
    search::{native_paths, path_limit, runtime_option},
};
use crate::{
    allocation::{reovim_try_malloc, reovim_xfree, reovim_xrealloc, reovim_xstrdup},
    filesystem::reovim_os_isdir,
    options::{
        OptionData, OptionHost, OptionString, OptionValue, reovim_copy_option_part,
        reovim_set_option_value_give_err,
    },
};
use core::{ffi::CStr, ptr};
unsafe extern "C" {
    static p_rtp: *mut u8;
    static reovim_option_host: OptionHost;
}
unsafe fn free(p: *mut u8) {
    unsafe {
        reovim_xfree(p.cast(), &raw const reovim_allocation_host);
    }
}
unsafe fn roots(fname: *mut u8) -> *mut u8 {
    unsafe {
        let paths = native_paths();
        let mut cursor = paths.past_head(fname);
        let mut separators = [cursor; 4];
        while *cursor != 0 {
            if paths.is_separator_no_colon(*cursor) {
                separators.rotate_left(1);
                separators[3] = cursor;
            }
            cursor = cursor.add(paths.character_len(cursor));
        }
        let end = separators[0].add(1);
        let saved = *end;
        *end = 0;
        let dir = paths.fix_name(fname);
        *end = saved;
        dir
    }
}
// Match the first occurrence of "after" using package-insertion separator rules.
fn after_component(buf: &[u8]) -> bool {
    let Some(index) = buf.windows(5).position(|s| s == b"after") else {
        return false;
    };
    let paths = native_paths();
    index > 0
        && paths.is_separator(buf[index - 1])
        && match buf.get(index + 5) {
            None | Some(b',') => true,
            Some(&b) => paths.is_separator(b),
        }
}
unsafe fn positions(root: &CStr) -> Option<(usize, Option<usize>)> {
    unsafe {
        let paths = native_paths();
        let mut scratch = vec![0; path_limit()];
        let start = p_rtp;
        let mut cursor = start;
        let mut insertion = None;
        while *cursor != 0 {
            let current = cursor.offset_from(start) as usize;
            let n = reovim_copy_option_part(
                &mut cursor,
                scratch.as_mut_ptr(),
                scratch.len(),
                c",".as_ptr().cast_mut().cast(),
                &raw const reovim_option_host,
            );
            if after_component(&scratch[..n]) {
                return Some((insertion.unwrap_or(current), Some(current)));
            }
            if insertion.is_none() {
                paths.add_pathsep(scratch.as_mut_ptr());
                let full = paths.fix_name(scratch.as_ptr());
                if full.is_null() {
                    return None;
                }
                if paths.fnamencmp(full, root.as_ptr().cast(), root.count_bytes()) == 0 {
                    insertion = Some(cursor.offset_from(start) as usize);
                }
                free(full);
            }
        }
        Some((
            insertion.unwrap_or(cursor.offset_from(start) as usize),
            None,
        ))
    }
}
unsafe fn insert_item(
    cache: &mut SearchPath,
    before: usize,
    name: *const u8,
    after: bool,
    pos: usize,
) {
    unsafe {
        if cache.size == cache.capacity {
            cache.capacity = (cache.capacity * 2).max(8);
            cache.items = reovim_xrealloc(
                cache.items.cast(),
                cache.capacity * size_of::<Item>(),
                &raw const reovim_allocation_host,
            )
            .cast();
        }
        let slot = cache.items.add(before);
        ptr::copy(slot, slot.add(1), cache.size - before);
        slot.write(Item {
            path: reovim_xstrdup(name, &raw const reovim_allocation_host),
            after,
            pack_inserted: true,
            has_lua: -1,
            position: pos,
        });
        cache.size += 1;
    }
}
unsafe fn splice(
    file: *const u8,
    after_dir: *const u8,
    first: usize,
    after_pos: usize,
    addlen: usize,
    afterlen: usize,
) {
    unsafe {
        let cache = &mut *reovim_runtime_cache.main;
        let mut end = cache.size;
        if afterlen > 0 {
            while end > 0 && (*cache.items.add(end - 1)).position >= after_pos {
                end -= 1;
                (*cache.items.add(end)).position += addlen + afterlen;
            }
            insert_item(cache, end, after_dir, true, after_pos + addlen);
        }
        while end > 0 && (*cache.items.add(end - 1)).position >= first {
            end -= 1;
            (*cache.items.add(end)).position += addlen;
        }
        insert_item(cache, end, file, false, first);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_add_pack_dir_to_rtp(fname: *mut u8, is_pack: bool) -> i32 {
    unsafe {
        let root = roots(fname);
        if root.is_null() {
            return 0;
        }
        let insertion = positions(CStr::from_ptr(root.cast()));
        free(root);
        let Some((keep, after_insert)) = insertion else {
            return 0;
        };
        let afterdir = native_paths().concat_fnames(fname, c"after".as_ptr().cast());
        let has_after = if is_pack {
            reovim_pack_has_entries(afterdir)
        } else {
            reovim_os_isdir(afterdir)
        };
        let old = CStr::from_ptr(p_rtp.cast()).to_bytes();
        let file = CStr::from_ptr(fname.cast()).to_bytes();
        let ad = CStr::from_ptr(afterdir.cast()).to_bytes();
        let addlen = file.len() + 1;
        let afterlen = if has_after { ad.len() + 1 } else { 0 };
        let new_len = old.len() + addlen + afterlen;
        let new = reovim_try_malloc(new_len + 1, &raw const reovim_allocation_host).cast::<u8>();
        if new.is_null() {
            free(afterdir);
            return 0;
        }
        let mut index = 0;
        let mut emit = |bytes: &[u8]| {
            ptr::copy_nonoverlapping(bytes.as_ptr(), new.add(index), bytes.len());
            index += bytes.len();
            index
        };
        emit(&old[..keep]);
        let mut first = keep;
        if keep == old.len() {
            first = emit(b",");
        }
        emit(file);
        if keep != old.len() {
            emit(b",");
        }
        let mut after_pos = 0;
        if let Some(a) = after_insert.filter(|_| has_after) {
            emit(&old[keep..a]);
            emit(ad);
            emit(b",");
            emit(&old[a..]);
            after_pos = a;
        } else {
            emit(&old[keep..]);
            if has_after {
                after_pos = emit(b",");
                emit(ad);
            }
        }
        *new.add(new_len) = 0;
        let state = &reovim_runtime_cache;
        let valid = *state.valid;
        let value = OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: new,
                    size: new_len,
                },
            },
        };
        reovim_set_option_value_give_err(runtime_option(), value, 0, &raw const reovim_option_host);
        if valid && !is_pack && (*state.reference).is_null() {
            *state.valid = true;
            *state.thread_valid = false;
            splice(fname, afterdir, first, after_pos, addlen, afterlen);
        }
        free(new);
        free(afterdir);
        1
    }
}
