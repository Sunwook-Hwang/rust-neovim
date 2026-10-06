//! Swap filename selection, symlink traversal and header metadata inspection.
use super::{
    lifecycle::{self, LifecycleHost},
    *,
};
use crate::{
    allocation,
    value::{self, Dict, ValueHost},
};
use core::{ffi::CStr, mem::MaybeUninit};
#[repr(C)]
pub struct DiscoveryHost {
    pub lifecycle: *const LifecycleHost,
    pub values: *const ValueHost,
    pub has_readlink: bool,
    pub read_link: unsafe extern "C" fn(*const u8, *mut u8, usize, *mut bool) -> i32,
    pub absolute: unsafe extern "C" fn(*const u8) -> bool,
    pub loop_error: unsafe extern "C-unwind" fn(*const u8),
    pub after_separator: unsafe extern "C" fn(*const u8, *const u8) -> bool,
    pub modified_name: unsafe extern "C" fn(*const u8, *const u8, bool) -> *mut u8,
    pub buffer_name: usize,
    pub all_buffer_lock: *mut i32,
    pub swap_name: i32,
    pub swap_choice: i32,
    pub set_variable: unsafe extern "C" fn(i32, *const u8, isize),
    pub get_variable: unsafe extern "C" fn(i32) -> *const u8,
    pub swap_event: unsafe extern "C-unwind" fn(*const u8),
    pub open: unsafe extern "C" fn(*const u8, i32, i32) -> i32,
    pub read: unsafe extern "C" fn(i32, *mut c_void, usize) -> isize,
    pub close: unsafe extern "C" fn(i32) -> i32,
    pub read_flags: i32,
    pub directory: *const *mut u8,
    pub skip_flush: *mut bool,
    pub option_part: unsafe extern "C" fn(*mut *mut u8, *mut u8, usize, *const u8) -> usize,
    pub expand: unsafe extern "C" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32,
    pub free_wild: unsafe extern "C" fn(i32, *mut *mut u8),
    pub compare: unsafe extern "C" fn(*mut u8, *mut u8, bool, bool) -> i32,
    pub wildcard_flags: i32,
    pub equal_files: i32,
    pub report_start: unsafe extern "C-unwind" fn(),
    pub report_directory: unsafe extern "C-unwind" fn(*const u8, bool),
    pub report_file: unsafe extern "C-unwind" fn(i32, *mut u8),
    pub report_none: unsafe extern "C-unwind" fn(),
    pub ui_flush: unsafe extern "C" fn(),
}
/// # Safety
/// Names are terminated and output has Native path-capacity bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_resolve_symlink(
    name: *const u8,
    out: *mut u8,
    host: *const DiscoveryHost,
) -> i32 {
    unsafe {
        if name.is_null() {
            return 0;
        }
        let h = &*host;
        let l = &*h.lifecycle;
        let a = (*(*l.lines).memfile).allocation;
        let cap = l.path_capacity;
        let tmp = allocation::reovim_xmalloc(cap, a).cast::<u8>();
        crate::text::reovim_text_strlcpy(tmp, name, cap);
        let mut result = 0;
        'resolve: {
            for depth in 1..=100 {
                if depth == 100 {
                    (h.loop_error)(name);
                    break 'resolve;
                }
                let mut stop = false;
                let size = (h.read_link)(tmp, out, cap - 1, &mut stop);
                if size <= 0 {
                    if !stop || depth == 1 {
                        break 'resolve;
                    }
                    result = (l.full_path)(tmp, out, cap, true);
                    break 'resolve;
                }
                *out.add(size as usize) = 0;
                if (h.absolute)(out) {
                    ptr::copy_nonoverlapping(out, tmp, string_len(out) + 1);
                } else {
                    let tail = (l.path_tail)(tmp);
                    // Preserve Native's tail-length check and relative-path interpretation.
                    if string_len(tail) + string_len(out) >= cap {
                        break 'resolve;
                    }
                    ptr::copy_nonoverlapping(out, tail, string_len(out) + 1);
                }
            }
        }
        allocation::reovim_xfree(tmp.cast(), a);
        result
    }
}
/// # Safety
/// Names and directory obey makeswapname's mutable path contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_make_swap(
    name: *mut u8,
    directory: *mut u8,
    host: *const DiscoveryHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let l = &*h.lifecycle;
        let a = (*(*l.lines).memfile).allocation;
        let temp = allocation::reovim_xmalloc(l.path_capacity, a).cast::<u8>();
        let resolved = if h.has_readlink && reovim_storage_resolve_symlink(name, temp, host) == 1 {
            temp
        } else {
            name
        };
        let len = string_len(directory) as i32;
        let end = directory.offset(len as isize);
        let result = if (h.after_separator)(directory, end) && len > 1 && *end.sub(1) == *end.sub(2)
        {
            let percent = lifecycle::reovim_storage_percent_name(directory, end, resolved, l);
            let result = if percent.is_null() {
                ptr::null_mut()
            } else {
                (h.modified_name)(percent, c".swp".as_ptr().cast(), false)
            };
            allocation::reovim_xfree(percent.cast(), a);
            result
        } else {
            let file = (h.modified_name)(
                resolved,
                c".swp".as_ptr().cast(),
                *directory == b'.' && *directory.add(1) == 0,
            );
            let result = if file.is_null() {
                ptr::null_mut()
            } else {
                lifecycle::reovim_storage_file_in_directory(file, directory, l)
            };
            allocation::reovim_xfree(file.cast(), a);
            result
        };
        allocation::reovim_xfree(temp.cast(), a);
        result
    }
}
/// # Safety
/// Output has two pointer slots; path is terminated. Returned names belong to Native.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_recovery_names(
    names: *mut *mut u8,
    path: *mut u8,
    dot: bool,
    host: *const DiscoveryHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = &*h.lifecycle;
        let a = (*(*l.lines).memfile).allocation;
        let mut count = 0;
        if dot {
            *names = (h.modified_name)(path, c".sw?".as_ptr().cast(), true);
            if (*names).is_null() {
                return 0;
            }
            count = 1;
        }
        *names.add(count) = (l.concat)(path, c".sw?".as_ptr().cast(), false);
        if count > 0 {
            let mut previous = *names.add(count - 1);
            let delta =
                (string_len(previous) as i32).wrapping_sub(string_len(*names.add(count)) as i32);
            if delta > 0 {
                previous = previous.add(delta as usize);
            }
            if CStr::from_ptr(previous.cast()) != CStr::from_ptr((*names.add(count)).cast()) {
                count += 1;
            } else {
                allocation::reovim_xfree((*names.add(count)).cast(), a);
            }
        } else {
            count += 1;
        }
        count as i32
    }
}
/// # Safety
/// Buffer stays live through the SwapExists event; variable services retain Native ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_swap_exists(
    buffer: *mut c_void,
    name: *mut u8,
    host: *const DiscoveryHost,
) -> i32 {
    unsafe {
        let h = &*host;
        (h.set_variable)(h.swap_name, name, -1);
        (h.set_variable)(h.swap_choice, ptr::null(), -1);
        *h.all_buffer_lock += 1;
        (h.swap_event)(*field::<*mut u8>(buffer, h.buffer_name));
        *h.all_buffer_lock -= 1;
        (h.set_variable)(h.swap_name, ptr::null(), -1);
        match *(h.get_variable)(h.swap_choice) {
            b'o' => 1,
            b'e' => 2,
            b'r' => 3,
            b'd' => 4,
            b'q' => 5,
            b'a' => 6,
            _ => 0,
        }
    }
}
unsafe fn string(d: *mut Dict, key: &[u8], text: *const u8, length: i32, h: &DiscoveryHost) {
    unsafe {
        value::reovim_tv_dict_add_str_len(h.values, d, key.as_ptr(), key.len(), text, length);
    }
}
/// # Safety
/// Name is terminated; dictionary is live for allocation and insertion services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_swap_dictionary(
    name: *const u8,
    d: *mut Dict,
    host: *const DiscoveryHost,
) {
    unsafe {
        let h = &*host;
        let fd = (h.open)(name, h.read_flags, 0);
        let mut block = MaybeUninit::<ZeroBlock>::uninit();
        let error = if fd < 0 {
            Some(c"Cannot open file")
        } else {
            let error = if (h.read)(fd, block.as_mut_ptr().cast(), mem::size_of::<ZeroBlock>())
                != mem::size_of::<ZeroBlock>() as isize
            {
                Some(c"Cannot read file")
            } else {
                let z = block.as_ptr();
                if !reovim_ml_check_id(z) {
                    Some(c"Not a swap file")
                } else if reovim_ml_magic_wrong(z) != 0 {
                    Some(c"Magic number mismatch")
                } else {
                    for (key, text, len) in [
                        (b"version".as_slice(), (*z).version.as_ptr(), 10),
                        (b"user".as_slice(), (*z).user.as_ptr(), 40),
                        (b"host".as_slice(), (*z).hostname.as_ptr(), 40),
                        (b"fname".as_slice(), (*z).filename.as_ptr(), 900),
                    ] {
                        string(d, key, text, len, h);
                    }
                    for (key, n) in [
                        (
                            b"pid".as_slice(),
                            i64::from(lifecycle::reovim_storage_process_running(
                                z,
                                name,
                                h.lifecycle,
                            )),
                        ),
                        (
                            b"mtime".as_slice(),
                            reovim_ml_bytes_to_long((*z).mtime.as_ptr()),
                        ),
                        (b"dirty".as_slice(), i64::from((*z).filename[899] != 0)),
                        (
                            b"inode".as_slice(),
                            reovim_ml_bytes_to_long((*z).inode.as_ptr()),
                        ),
                    ] {
                        value::reovim_tv_dict_add_nr(h.values, d, key.as_ptr(), key.len(), n);
                    }
                    None
                }
            };
            (h.close)(fd);
            error
        };
        if let Some(error) = error {
            string(d, b"error", error.as_ptr().cast(), -1, h);
        }
    }
}
/// # Safety
/// Optional filename/list/output and host match the original recovery enumeration contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_find_recovery(
    filename: *mut u8,
    listing: bool,
    list: *mut value::List,
    ordinal: i32,
    output: *mut *mut u8,
    host: *const DiscoveryHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = &*h.lifecycle;
        let m = &*l.lines;
        let a = (*m.memfile).allocation;
        let temp = allocation::reovim_xmalloc(l.path_capacity, a).cast::<u8>();
        let name = if !filename.is_null()
            && h.has_readlink
            && reovim_storage_resolve_symlink(filename, temp, host) == 1
        {
            temp
        } else {
            filename
        };
        *h.skip_flush = true;
        if listing {
            (h.report_start)();
        }
        let directory = allocation::reovim_xmalloc(string_len(*h.directory) + 1, a).cast::<u8>();
        let mut parts = *h.directory;
        let mut total = 0;
        while *parts != 0 {
            let length = (h.option_part)(&mut parts, directory, 31000, c",".as_ptr().cast());
            let mut names = [ptr::null_mut::<u8>(); 6];
            let local = *directory == b'.' && *directory.add(1) == 0;
            let count = if name.is_null() {
                for (slot, pattern) in names.iter_mut().zip([c"*.sw?", c".*.sw?", c".sw?"]) {
                    *slot = if local {
                        allocation::reovim_xstrdup(pattern.as_ptr().cast(), a)
                    } else {
                        (l.concat)(directory, pattern.as_ptr().cast(), true)
                    };
                }
                3
            } else if local {
                reovim_storage_recovery_names(names.as_mut_ptr(), name, true, host)
            } else {
                let end = directory.add(length);
                let tail = if (h.after_separator)(directory, end)
                    && length > 1
                    && *end.sub(1) == *end.sub(2)
                {
                    lifecycle::reovim_storage_percent_name(directory, end, name, l)
                } else {
                    (l.concat)(directory, (l.path_tail)(name), true)
                };
                let count = reovim_storage_recovery_names(names.as_mut_ptr(), tail, false, host);
                allocation::reovim_xfree(tail.cast(), a);
                count
            };
            let mut files = ptr::null_mut();
            let mut found = 0;
            if count != 0
                && (h.expand)(
                    count,
                    names.as_mut_ptr(),
                    &mut found,
                    &mut files,
                    h.wildcard_flags,
                ) == 0
            {
                found = 0;
            }
            if *parts == 0 && total + found == 0 && !filename.is_null() {
                let swap = (h.modified_name)(name, c".swp".as_ptr().cast(), true);
                if !swap.is_null() {
                    if (l.exists)(swap) {
                        files = allocation::reovim_xmalloc(mem::size_of::<*mut u8>(), a).cast();
                        *files = swap;
                        found = 1;
                    } else {
                        allocation::reovim_xfree(swap.cast(), a);
                    }
                }
            }
            let current_file = (*lines(*m.current, m)).file;
            if !current_file.is_null() && !(*current_file).name.is_null() && list.is_null() {
                let own = (*current_file).name;
                let mut i = 0;
                while i < found {
                    if (h.compare)(own, *files.add(i as usize), true, false) & h.equal_files != 0 {
                        allocation::reovim_xfree((*files.add(i as usize)).cast(), a);
                        found -= 1;
                        if found == 0 {
                            allocation::reovim_xfree(files.cast(), a);
                        } else {
                            while i < found {
                                *files.add(i as usize) = *files.add(i as usize + 1);
                                i += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            if ordinal > 0 {
                total += found;
                if ordinal <= total {
                    *output = allocation::reovim_xstrdup(
                        *files.add((ordinal - 1 + found - total) as usize),
                        a,
                    );
                    parts = c"".as_ptr().cast_mut().cast();
                }
            } else if listing {
                (h.report_directory)(directory, filename.is_null());
                if found != 0 {
                    for i in 0..found {
                        total += 1;
                        (h.report_file)(total, *files.add(i as usize));
                    }
                } else {
                    (h.report_none)();
                }
                (h.ui_flush)();
            } else if !list.is_null() {
                for i in 0..found {
                    let name = (l.concat)(directory, *files.add(i as usize), true);
                    value::reovim_tv_list_append_allocated_string(h.values, list, name);
                }
            } else {
                total += found;
            }
            for name in names.iter().take(count as usize) {
                allocation::reovim_xfree((*name).cast(), a);
            }
            if found > 0 {
                (h.free_wild)(found, files);
            }
        }
        *h.skip_flush = false;
        allocation::reovim_xfree(directory.cast(), a);
        allocation::reovim_xfree(temp.cast(), a);
        total
    }
}
