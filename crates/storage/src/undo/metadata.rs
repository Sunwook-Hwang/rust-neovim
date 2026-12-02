//! Undo digest, filename selection and evaluator tree construction.
use super::{retired, *};
use core::mem::MaybeUninit;
use reovim_base::sha256;
/// # Safety
/// Buffer and output digest are live; host describes pinned Native storage.
pub unsafe extern "C-unwind" fn reovim_undo_hash(
    b: *mut c_void,
    hash: *mut u8,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        let m = &*h.memline();
        let mut ctx = MaybeUninit::<sha256::Context>::uninit();
        sha256::reovim_sha256_start(ctx.as_mut_ptr());
        let mut n = 1;
        while n <= (*state(b, h)).count {
            let p = memline::reovim_ml_get_buf(b, n, m);
            sha256::reovim_sha256_update(ctx.as_mut_ptr(), p, string_len(p) + 1);
            n += 1;
        }
        sha256::reovim_sha256_finish(ctx.as_mut_ptr(), hash);
    }
}
/// # Safety
/// Filename is nullable or terminated; returned allocation belongs to Native.
pub unsafe fn file_name(filename: *const u8, reading: bool) -> *mut u8 {
    unsafe {
        if filename.is_null() {
            return ptr::null_mut();
        }
        let a = retired::reovim_storage_undo_host.allocation();
        // Native's path limit is platform-dependent; allocation avoids assuming MAXPATHL.
        let cap = 4096usize;
        let resolved = allocation::reovim_xmalloc(cap, a).cast::<u8>();
        let name = if retired::reovim_undo_native_resolve(filename, resolved) == 1 {
            resolved.cast_const()
        } else {
            filename
        };
        let directory = allocation::reovim_xmalloc(cap + 1, a).cast::<u8>();
        let mut parts = *super::retired::global_ptr::<*mut u8>(5);
        let mut munged: *mut u8 = ptr::null_mut();
        let mut result = ptr::null_mut();
        while *parts != 0 {
            let len = retired::copy_option_part(&mut parts, directory, cap, c",".as_ptr().cast());
            if len == 1 && *directory == b'.' {
                let size = string_len(name);
                result = allocation::reovim_xmalloc(size + 6, a).cast::<u8>();
                ptr::copy_nonoverlapping(name, result, size + 1);
                let tail = crate::upcalls::reovim_upcall_l2_pat_tail(result);
                let tail_len = string_len(tail);
                ptr::copy(tail, tail.add(1), tail_len + 1);
                *tail = b'.';
                ptr::copy_nonoverlapping(c".un~".as_ptr().cast::<u8>(), tail.add(tail_len + 1), 5);
            } else {
                *directory.add(len) = 0;
                // Keep Native's unmodified dir_len condition and bytewise stripping order.
                if len > 1 {
                    let mut end = directory.add(len - 1);
                    while crate::upcalls::reovim_upcall_l2_undo_vim_ispathsep(i32::from(*end)) {
                        *end = 0;
                        end = end.sub(1);
                    }
                }
                let mut exists = retired::os_isdir(directory);
                if !exists && *parts == 0 && !reading {
                    exists = retired::reovim_undo_native_make_directory(directory);
                }
                if exists {
                    if munged.is_null() {
                        munged = allocation::reovim_xstrdup(name, a);
                        let mut p = munged;
                        while *p != 0 {
                            if crate::upcalls::reovim_upcall_l2_undo_vim_ispathsep(i32::from(*p)) {
                                *p = b'%';
                            }
                            p = p.add(reovim_base::utf8::reovim_utf_ptr2len(p) as usize);
                        }
                    }
                    result = crate::upcalls::reovim_upcall_l2_undo_concat_fnames(
                        directory, munged, true,
                    );
                }
            }
            if !result.is_null()
                && (!reading || crate::upcalls::reovim_upcall_l2_path_os_path_exists(result))
            {
                break;
            }
            allocation::reovim_xfree(result.cast(), a);
            result = ptr::null_mut();
        }
        allocation::reovim_xfree(munged.cast(), a);
        allocation::reovim_xfree(directory.cast(), a);
        allocation::reovim_xfree(resolved.cast(), a);
        result
    }
}
/// Returns whether a readable undofile already exists on disk for `filename`.
///
/// # Safety
/// `filename` is nullable or NUL-terminated.
pub unsafe fn has_undofile(filename: *const u8) -> bool {
    // SAFETY: Caller guarantees `filename` is null or NUL-terminated; `file_name` returns a
    // Native-owned allocation which we free immediately via `reovim_xfree`.
    unsafe {
        let path = file_name(filename, true);
        if path.is_null() {
            false
        } else {
            allocation::reovim_xfree(path.cast(), retired::reovim_storage_undo_host.allocation());
            true
        }
    }
}
