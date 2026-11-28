//! Undo digest, filename selection and evaluator tree construction.
use super::{retired, *};
use crate::{
    codec::sha256,
    storage::memline::lifecycle::LifecycleHost,
    value::{self, Dict, List, Value, ValueHost},
};
use core::mem::MaybeUninit;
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
        let _l: &LifecycleHost = &*(&raw const retired::reovim_storage_lifecycle_host).cast();
        let a = retired::reovim_storage_undo_host.allocation();
        // Native's path limit is platform-dependent; allocation avoids assuming MAXPATHL.
        let cap = crate::storage::memline::lifecycle::PATH_CAPACITY;
        let resolved = allocation::reovim_xmalloc(cap, a).cast::<u8>();
        let name = if retired::reovim_undo_native_resolve(filename, resolved) == 1 {
            resolved.cast_const()
        } else {
            filename
        };
        let directory = allocation::reovim_xmalloc(cap + 1, a).cast::<u8>();
        let mut parts = *(&raw const crate::startup::globals_retired::p_udir).cast::<*mut u8>();
        let mut munged: *mut u8 = ptr::null_mut();
        let mut result = ptr::null_mut();
        while *parts != 0 {
            let len = retired::copy_option_part(&mut parts, directory, cap, c",".as_ptr().cast());
            if len == 1 && *directory == b'.' {
                let size = string_len(name);
                result = allocation::reovim_xmalloc(size + 6, a).cast::<u8>();
                ptr::copy_nonoverlapping(name, result, size + 1);
                let tail = crate::storage::memline::native::path_tail(result);
                let tail_len = string_len(tail);
                ptr::copy(tail, tail.add(1), tail_len + 1);
                *tail = b'.';
                ptr::copy_nonoverlapping(c".un~".as_ptr().cast::<u8>(), tail.add(tail_len + 1), 5);
            } else {
                *directory.add(len) = 0;
                // Keep Native's unmodified dir_len condition and bytewise stripping order.
                if len > 1 {
                    let mut end = directory.add(len - 1);
                    while crate::storage::memline::native::vim_ispathsep(i32::from(*end)) {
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
                            if crate::storage::memline::native::vim_ispathsep(i32::from(*p)) {
                                *p = b'%';
                            }
                            p = p.add(crate::utf8::reovim_utf_ptr2len(p) as usize);
                        }
                    }
                    result =
                        crate::storage::memline::native::concat_fnames(directory, munged, true);
                }
            }
            if !result.is_null() && (!reading || crate::filesystem::reovim_os_path_exists(result)) {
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
pub(crate) unsafe fn has_undofile(filename: *const u8) -> bool {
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
unsafe fn number(d: *mut Dict, key: &[u8], n: i64) {
    unsafe {
        let vh: *const ValueHost = (&raw const retired::reovim_value_host).cast();
        value::reovim_tv_dict_add_nr(vh, d, key.as_ptr(), key.len(), n);
    }
}
/// # Safety
/// Header tree and buffer are live for Native allocation callbacks.
unsafe fn eval_tree(b: *mut c_void, mut header: *const Header) -> *mut List {
    unsafe {
        let vh: *const ValueHost = (&raw const retired::reovim_value_host).cast();
        let list = value::reovim_tv_list_alloc(vh, -3);
        while !header.is_null() {
            let d = value::reovim_tv_dict_alloc(vh);
            number(d, b"seq", i64::from((*header).sequence));
            number(d, b"time", (*header).time);
            if header == (*field::<*mut Header>(b, B_U_NEWHEAD)).cast_const() {
                number(d, b"newhead", 1);
            }
            if header == (*field::<*mut Header>(b, B_U_CURHEAD)).cast_const() {
                number(d, b"curhead", 1);
            }
            if (*header).save_number > 0 {
                number(d, b"save", i64::from((*header).save_number));
            }
            if !(*header).alternate.pointer.is_null() {
                let alt = eval_tree(b, (*header).alternate.pointer);
                value::reovim_tv_dict_add_list(vh, d, b"alt".as_ptr(), 3, alt);
            }
            value::reovim_tv_list_append_dict(vh, list, d);
            header = (*header).previous.pointer;
        }
        list
    }
}
/// # Safety
/// Values follow the evaluator argument/result contract.
pub unsafe fn file_result(args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        let name = retired::reovim_undo_native_metadata_string(args);
        if *name == 0 {
            (*result).data.string = ptr::null_mut();
        } else {
            let full = retired::FullName_save(name, true);
            if !full.is_null() {
                (*result).data.string = file_name(full, false);
            }
            allocation::reovim_xfree(full.cast(), retired::reovim_storage_undo_host.allocation());
        }
    }
}
/// # Safety
/// Values follow the evaluator contract and host describes live buffers.
pub unsafe fn tree_result(args: *mut Value, result: *mut Value) {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let vh: *const ValueHost = (&raw const retired::reovim_value_host).cast();
        value::reovim_tv_dict_alloc_ret(vh, result);
        let b = if (*args).kind == 0 {
            current(u)
        } else {
            retired::get_buf_arg(args)
        };
        if b.is_null() {
            return;
        }
        let d = (*result).data.dict;
        number(d, b"synced", i64::from(*field::<bool>(b, B_U_SYNCED)));
        number(
            d,
            b"seq_last",
            i64::from(*field::<i32>(b, retired::B_U_SEQ_LAST)),
        );
        number(
            d,
            b"save_last",
            i64::from(*field::<i32>(b, B_U_SAVE_NR_LAST)),
        );
        number(
            d,
            b"seq_cur",
            i64::from(*field::<i32>(b, retired::B_U_SEQ_CUR)),
        );
        number(d, b"time_cur", *field::<i64>(b, retired::B_U_TIME_CUR));
        number(d, b"save_cur", i64::from(*field::<i32>(b, B_U_SAVE_NR_CUR)));
        let tree = eval_tree(b, *field::<*mut Header>(b, B_U_OLDHEAD));
        value::reovim_tv_dict_add_list(vh, d, b"entries".as_ptr(), 7, tree);
    }
}
