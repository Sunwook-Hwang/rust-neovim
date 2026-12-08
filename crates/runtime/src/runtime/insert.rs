//! Insert an optional package in runtimepath and splice its entries into a live search cache.
use super::{
    pack::reovim_pack_has_entries,
    search::{path_limit, runtime_option},
};
use crate::{
    allocation::{reovim_try_malloc, xfree},
    filesystem::reovim_os_isdir,
    options::{
        OptionData, OptionString, OptionValue, reovim_copy_option_part,
        reovim_set_option_value_give_err,
    },
};
use core::{ffi::CStr, ptr};
unsafe fn roots(fname: *mut u8) -> *mut u8 {
    unsafe {
        let mut cursor = crate::paths::native::past_head(fname);
        let mut separators = [cursor; 4];
        while *cursor != 0 {
            if crate::paths::native::is_separator_no_colon(*cursor) {
                separators.rotate_left(1);
                separators[3] = cursor;
            }
            cursor = cursor.add(crate::paths::native::character_len(cursor));
        }
        let end = separators[0].add(1);
        let saved = *end;
        *end = 0;
        let dir = crate::paths::native::fix_name(fname);
        *end = saved;
        dir
    }
}
// Match the first occurrence of "after" using package-insertion separator rules.
fn after_component(buf: &[u8]) -> bool {
    let Some(index) = buf.windows(5).position(|s| s == b"after") else {
        return false;
    };
    index > 0
        && crate::paths::native::is_separator(buf[index - 1])
        && match buf.get(index + 5) {
            None | Some(b',') => true,
            Some(&b) => crate::paths::native::is_separator(b),
        }
}
unsafe fn positions(root: &CStr) -> Option<(usize, Option<usize>)> {
    unsafe {
        let mut scratch = vec![0; path_limit()];
        let start = *crate::startup::globals_retired::p_rtp
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let mut cursor = start;
        let mut insertion = None;
        while *cursor != 0 {
            let current = cursor.offset_from(start) as usize;
            let n = reovim_copy_option_part(
                &mut cursor,
                scratch.as_mut_ptr(),
                scratch.len(),
                c",".as_ptr().cast_mut().cast(),
            );
            if after_component(&scratch[..n]) {
                return Some((insertion.unwrap_or(current), Some(current)));
            }
            if insertion.is_none() {
                crate::paths::native::add_pathsep(scratch.as_mut_ptr());
                let full = crate::paths::native::fix_name(scratch.as_ptr());
                if full.is_null() {
                    return None;
                }
                if crate::paths::native::fnamencmp(full, root.as_ptr().cast(), root.count_bytes())
                    == 0
                {
                    insertion = Some(cursor.offset_from(start) as usize);
                }
                xfree(full.cast());
            }
        }
        Some((
            insertion.unwrap_or(cursor.offset_from(start) as usize),
            None,
        ))
    }
}
pub(super) unsafe fn reovim_add_pack_dir_to_rtp(fname: *mut u8, is_pack: bool) -> i32 {
    // SAFETY: `fname` is a valid NUL-terminated path on the main thread.
    unsafe {
        let root = roots(fname);
        if root.is_null() {
            return 0;
        }
        let insertion = positions(CStr::from_ptr(root.cast()));
        xfree(root.cast());
        let Some((keep, after_insert)) = insertion else {
            return 0;
        };
        let afterdir = crate::paths::native::concat_fnames(fname, c"after".as_ptr().cast());
        let has_after = if is_pack {
            reovim_pack_has_entries(afterdir)
        } else {
            reovim_os_isdir(afterdir)
        };
        let old = CStr::from_ptr(
            (*crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*mut u8>())
            .cast(),
        )
        .to_bytes();
        let file = CStr::from_ptr(fname.cast()).to_bytes();
        let ad = CStr::from_ptr(afterdir.cast()).to_bytes();
        let addlen = file.len() + 1;
        let afterlen = if has_after { ad.len() + 1 } else { 0 };
        let new_len = old.len() + addlen + afterlen;
        let new = reovim_try_malloc(new_len + 1).cast::<u8>();
        if new.is_null() {
            xfree(afterdir.cast());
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
        let valid = super::cache::is_valid();
        let value = OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: new,
                    size: new_len,
                },
            },
        };
        reovim_set_option_value_give_err(runtime_option(), value, 0);
        if valid && !is_pack {
            super::cache::splice_pack_dir(file, ad, first, after_pos, addlen, afterlen);
        }
        xfree(new.cast());
        xfree(afterdir.cast());
        1
    }
}
