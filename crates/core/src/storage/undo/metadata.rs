//! Undo digest, filename selection and evaluator tree construction.
use super::*;
use crate::{
    codec::sha256,
    storage::memline::lifecycle::LifecycleHost,
    value::{self, Dict, List, Value, ValueHost},
};
use core::mem::MaybeUninit;
#[repr(C)]
pub struct MetadataHost {
    pub undo: *const UndoHost,
    pub lifecycle: *const LifecycleHost,
    pub value: *const ValueHost,
    pub sequence_last: usize,
    pub sequence_current: usize,
    pub time_current: usize,
    pub directory: *const *mut u8,
    pub resolve: unsafe extern "C" fn(*const u8, *mut u8) -> i32,
    pub option_part: unsafe extern "C" fn(*mut *mut u8, *mut u8, usize, *const u8) -> usize,
    pub is_directory: unsafe extern "C" fn(*const u8) -> bool,
    pub make_directory: unsafe extern "C-unwind" fn(*const u8) -> bool,
    pub string: unsafe extern "C-unwind" fn(*mut Value) -> *const u8,
    pub full_name: unsafe extern "C" fn(*const u8, bool) -> *mut u8,
    pub buffer_argument: unsafe extern "C-unwind" fn(*mut Value) -> *mut c_void,
}
/// # Safety
/// Buffer and output digest are live; host describes pinned Native storage.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_hash(
    b: *mut c_void,
    hash: *mut u8,
    host: *const UndoHost,
) {
    unsafe {
        let h = &*host;
        let m = &*h.memline;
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_file_name(
    filename: *const u8,
    reading: bool,
    host: *const MetadataHost,
) -> *mut u8 {
    unsafe {
        if filename.is_null() {
            return ptr::null_mut();
        }
        let h = &*host;
        let l = &*h.lifecycle;
        let a = (*h.undo).allocation;
        // Native's path limit is platform-dependent; allocation avoids assuming MAXPATHL.
        let cap = l.path_capacity;
        let resolved = allocation::reovim_xmalloc(cap, a).cast::<u8>();
        let name = if (h.resolve)(filename, resolved) == 1 {
            resolved.cast_const()
        } else {
            filename
        };
        let directory = allocation::reovim_xmalloc(cap + 1, a).cast::<u8>();
        let mut parts = *h.directory;
        let mut munged: *mut u8 = ptr::null_mut();
        let mut result = ptr::null_mut();
        while *parts != 0 {
            let len = (h.option_part)(&mut parts, directory, cap, c",".as_ptr().cast());
            if len == 1 && *directory == b'.' {
                let size = string_len(name);
                result = allocation::reovim_xmalloc(size + 6, a).cast::<u8>();
                ptr::copy_nonoverlapping(name, result, size + 1);
                let tail = (l.path_tail)(result);
                let tail_len = string_len(tail);
                ptr::copy(tail, tail.add(1), tail_len + 1);
                *tail = b'.';
                ptr::copy_nonoverlapping(c".un~".as_ptr().cast::<u8>(), tail.add(tail_len + 1), 5);
            } else {
                *directory.add(len) = 0;
                // Keep Native's unmodified dir_len condition and bytewise stripping order.
                if len > 1 {
                    let mut end = directory.add(len - 1);
                    while (l.path_separator)(i32::from(*end)) {
                        *end = 0;
                        end = end.sub(1);
                    }
                }
                let mut exists = (h.is_directory)(directory);
                if !exists && *parts == 0 && !reading {
                    exists = (h.make_directory)(directory);
                }
                if exists {
                    if munged.is_null() {
                        munged = allocation::reovim_xstrdup(name, a);
                        let mut p = munged;
                        while *p != 0 {
                            if (l.path_separator)(i32::from(*p)) {
                                *p = b'%';
                            }
                            p = p.add(crate::utf8::reovim_utf_ptr2len(p) as usize);
                        }
                    }
                    result = (l.concat)(directory, munged, true);
                }
            }
            if !result.is_null() && (!reading || (l.exists)(result)) {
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
unsafe fn number(d: *mut Dict, key: &[u8], n: i64, h: &MetadataHost) {
    unsafe {
        value::reovim_tv_dict_add_nr(h.value, d, key.as_ptr(), key.len(), n);
    }
}
/// # Safety
/// Header tree and buffer are live for Native allocation callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_eval_tree(
    b: *mut c_void,
    mut header: *const Header,
    host: *const MetadataHost,
) -> *mut List {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        let list = value::reovim_tv_list_alloc(h.value, -3);
        while !header.is_null() {
            let d = value::reovim_tv_dict_alloc(h.value);
            number(d, b"seq", i64::from((*header).sequence), h);
            number(d, b"time", (*header).time, h);
            if header == (*field::<*mut Header>(b, u.newest)).cast_const() {
                number(d, b"newhead", 1, h);
            }
            if header == (*field::<*mut Header>(b, u.current)).cast_const() {
                number(d, b"curhead", 1, h);
            }
            if (*header).save_number > 0 {
                number(d, b"save", i64::from((*header).save_number), h);
            }
            if !(*header).alternate.pointer.is_null() {
                let alt = reovim_undo_eval_tree(b, (*header).alternate.pointer, host);
                value::reovim_tv_dict_add_list(h.value, d, b"alt".as_ptr(), 3, alt);
            }
            value::reovim_tv_list_append_dict(h.value, list, d);
            header = (*header).previous.pointer;
        }
        list
    }
}
/// # Safety
/// Values follow the evaluator argument/result contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_file_result(
    args: *mut Value,
    result: *mut Value,
    host: *const MetadataHost,
) {
    unsafe {
        let h = &*host;
        (*result).kind = 2;
        let name = (h.string)(args);
        if *name == 0 {
            (*result).data.string = ptr::null_mut();
        } else {
            let full = (h.full_name)(name, true);
            if !full.is_null() {
                (*result).data.string = reovim_undo_file_name(full, false, host);
            }
            allocation::reovim_xfree(full.cast(), (*h.undo).allocation);
        }
    }
}
/// # Safety
/// Values follow the evaluator contract and host describes live buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_tree_result(
    args: *mut Value,
    result: *mut Value,
    host: *const MetadataHost,
) {
    unsafe {
        let h = &*host;
        let u = &*h.undo;
        value::reovim_tv_dict_alloc_ret(h.value, result);
        let b = if (*args).kind == 0 {
            current(u)
        } else {
            (h.buffer_argument)(args)
        };
        if b.is_null() {
            return;
        }
        let d = (*result).data.dict;
        number(d, b"synced", i64::from(*field::<bool>(b, u.synced)), h);
        number(
            d,
            b"seq_last",
            i64::from(*field::<i32>(b, h.sequence_last)),
            h,
        );
        number(d, b"save_last", i64::from(*field::<i32>(b, u.save_last)), h);
        number(
            d,
            b"seq_cur",
            i64::from(*field::<i32>(b, h.sequence_current)),
            h,
        );
        number(d, b"time_cur", *field::<i64>(b, h.time_current), h);
        number(
            d,
            b"save_cur",
            i64::from(*field::<i32>(b, u.save_current)),
            h,
        );
        let tree = reovim_undo_eval_tree(b, *field::<*mut Header>(b, u.oldest), host);
        value::reovim_tv_dict_add_list(h.value, d, b"entries".as_ptr(), 7, tree);
    }
}
