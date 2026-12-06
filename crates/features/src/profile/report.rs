//! Profile reports traverse Native script/function objects without C control loops.
use super::*;
use crate::profile_retired::{
    IOSIZE, ex_breakadd, expand_env_save_opt, func_tbl_get, get_scriptname, hash_removed,
    message_buffer, os_fopen, os_hrtime, profile_fname, reovim_profile_error,
    reovim_profile_not_open, reovim_profile_set_flag, reovim_profile_wait_time, script_items,
    vim_fgets, xfree, xmalloc,
};
use crate::value::abi_types::ExCommand;
use core::{ffi::CStr, mem::offset_of, ptr};

use crate::ffi::libc_ext::{fclose, fprintf, qsort};
unsafe fn message(time: u64) -> *const u8 {
    unsafe { reovim_profile_msg(time, message_buffer.get().cast(), 50) }
}
/// # Safety
/// File and Native timing pointers are live for report emission.
pub unsafe extern "C" fn reovim_profile_report_line(
    file: *mut c_void,
    count: i32,
    total: *const u64,
    own: *const u64,
    prefer_self: bool,
) {
    unsafe {
        if count > 0 {
            fprintf(file, c"%5d ".as_ptr().cast(), count);
            if prefer_self && *total == *own {
                fprintf(file, c"           ".as_ptr().cast());
            } else {
                fprintf(file, c"%s ".as_ptr().cast(), message(*total));
            }
            if !prefer_self && *total == *own {
                fprintf(file, c"           ".as_ptr().cast());
            } else {
                fprintf(file, c"%s ".as_ptr().cast(), message(*own));
            }
        } else {
            fprintf(file, c"                            ".as_ptr().cast());
        }
    }
}
/// # Safety
/// Sort table contains length valid Native function pointers.
pub unsafe extern "C" fn reovim_profile_report_sorted(
    file: *mut c_void,
    table: *const *mut Function,
    length: i32,
    title: *const u8,
    prefer_self: bool,
) {
    unsafe {
        fprintf(
            file,
            c"FUNCTIONS SORTED ON %s TIME\n".as_ptr().cast(),
            title,
        );
        fprintf(
            file,
            c"count  total (s)   self (s)  function\n".as_ptr().cast(),
        );
        for i in 0..length.min(20) {
            let fp = *table.add(i as usize);
            reovim_profile_report_line(
                file,
                (*fp).time_count,
                ptr::addr_of!((*fp).time_total),
                ptr::addr_of!((*fp).time_self),
                prefer_self,
            );
            let name = ptr::addr_of!((*fp).name).cast::<u8>();
            if *name == 128 {
                fprintf(file, c" <SNR>%s()\n".as_ptr().cast(), name.add(3));
            } else {
                fprintf(file, c" %s()\n".as_ptr().cast(), name);
            }
        }
        fprintf(file, c"\n".as_ptr().cast());
    }
}
/// # Safety
/// Hash table and function arrays are the Native profiling objects for this thread.
pub unsafe extern "C" fn reovim_profile_report_functions(file: *mut c_void) {
    unsafe {
        let table = func_tbl_get();
        let mut length = 0i32;
        let mut todo = (*table).used as i32;
        if todo == 0 {
            return;
        }
        let sorted = xmalloc(size_of::<*mut Function>() * todo as usize).cast::<*mut Function>();
        let mut item = (*table).array;
        while todo > 0 {
            let key = (*item).key;
            if !key.is_null() && key != &raw const hash_removed {
                todo -= 1;
                let fp = key
                    .sub(offset_of!(Function, name))
                    .cast_mut()
                    .cast::<Function>();
                if (*fp).profile_initialized != 0 {
                    *sorted.add(length as usize) = fp;
                    length += 1;
                    let name = ptr::addr_of!((*fp).name).cast::<u8>();
                    if *name == 128 {
                        fprintf(file, c"FUNCTION  <SNR>%s()\n".as_ptr().cast(), name.add(3));
                    } else {
                        fprintf(file, c"FUNCTION  %s()\n".as_ptr().cast(), name);
                    }
                    if (*fp).script.id != 0 {
                        let mut owned = false;
                        let name = get_scriptname((*fp).script, &mut owned);
                        fprintf(
                            file,
                            c"    Defined: %s:%d\n".as_ptr().cast(),
                            name,
                            (*fp).script.line,
                        );
                        if owned {
                            xfree(name.cast());
                        }
                    }
                    if (*fp).time_count == 1 {
                        fprintf(file, c"Called 1 time\n".as_ptr().cast());
                    } else {
                        fprintf(file, c"Called %d times\n".as_ptr().cast(), (*fp).time_count);
                    }
                    fprintf(
                        file,
                        c"Total time: %s\n".as_ptr().cast(),
                        message((*fp).time_total),
                    );
                    fprintf(
                        file,
                        c" Self time: %s\n".as_ptr().cast(),
                        message((*fp).time_self),
                    );
                    fprintf(file, c"\n".as_ptr().cast());
                    fprintf(file, c"count  total (s)   self (s)\n".as_ptr().cast());
                    let mut i = 0;
                    while i < (*fp).lines.len {
                        let text = *(*fp).lines.data.cast::<*mut u8>().add(i as usize);
                        if !text.is_null() {
                            reovim_profile_report_line(
                                file,
                                *(*fp).line_count.add(i as usize),
                                (*fp).line_total.add(i as usize),
                                (*fp).line_self.add(i as usize),
                                true,
                            );
                            fprintf(file, c"%s\n".as_ptr().cast(), text);
                        }
                        i += 1;
                    }
                    fprintf(file, c"\n".as_ptr().cast());
                }
            }
            item = item.add(1);
        }
        if length > 0 {
            qsort(
                sorted.cast(),
                length as usize,
                size_of::<*mut Function>(),
                reovim_profile_total_compare,
            );
            reovim_profile_report_sorted(file, sorted, length, c"TOTAL".as_ptr().cast(), false);
            qsort(
                sorted.cast(),
                length as usize,
                size_of::<*mut Function>(),
                reovim_profile_self_compare,
            );
            reovim_profile_report_sorted(file, sorted, length, c"SELF".as_ptr().cast(), true);
        }
        xfree(sorted.cast());
    }
}
/// # Safety
/// Script line arrays and the shared Native I/O buffer remain valid while reporting.
pub unsafe extern "C" fn reovim_profile_report_scripts(file: *mut c_void) {
    unsafe {
        let io = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let mut id = 1i32;
        while id <= (*script_items.get()).len {
            let si = *(*script_items.get())
                .data
                .cast::<*mut Script>()
                .add(id as usize - 1);
            if (*si).profiling {
                fprintf(file, c"SCRIPT  %s\n".as_ptr().cast(), (*si).name);
                if (*si).count == 1 {
                    fprintf(file, c"Sourced 1 time\n".as_ptr().cast());
                } else {
                    fprintf(file, c"Sourced %d times\n".as_ptr().cast(), (*si).count);
                }
                fprintf(
                    file,
                    c"Total time: %s\n".as_ptr().cast(),
                    message((*si).total),
                );
                fprintf(
                    file,
                    c" Self time: %s\n".as_ptr().cast(),
                    message((*si).own),
                );
                fprintf(file, c"\n".as_ptr().cast());
                fprintf(file, c"count  total (s)   self (s)\n".as_ptr().cast());
                let source = os_fopen((*si).name, c"r".as_ptr().cast());
                if source.is_null() {
                    fprintf(file, c"Cannot open file!\n".as_ptr().cast());
                } else {
                    let mut i = 0i32;
                    loop {
                        if vim_fgets(io, IOSIZE, source) {
                            break;
                        }
                        let mut n = IOSIZE as usize - 2;
                        if *io.add(n) != 0 && *io.add(n) != 10 {
                            while n > 0 && *io.add(n) & 0xc0 == 0x80 {
                                n -= 1;
                            }
                            *io.add(n) = 10;
                            *io.add(n + 1) = 0;
                        }
                        if i < (*si).lines.len {
                            let line = &*(*si).lines.data.cast::<ScriptLine>().add(i as usize);
                            if line.count > 0 {
                                fprintf(file, c"%5d ".as_ptr().cast(), line.count);
                                if line.total == line.own {
                                    fprintf(file, c"           ".as_ptr().cast());
                                } else {
                                    fprintf(file, c"%s ".as_ptr().cast(), message(line.total));
                                }
                                fprintf(file, c"%s ".as_ptr().cast(), message(line.own));
                            } else {
                                fprintf(file, c"                            ".as_ptr().cast());
                            }
                        } else {
                            fprintf(file, c"                            ".as_ptr().cast());
                        }
                        fprintf(file, c"%s".as_ptr().cast(), io);
                        i = i.wrapping_add(1);
                    }
                    fclose(source);
                }
                fprintf(file, c"\n".as_ptr().cast());
            }
            id += 1;
        }
    }
}
/// # Safety
/// Native filename and report callbacks preserve the profile stream ownership.
pub unsafe extern "C" fn reovim_profile_dump() {
    unsafe {
        if (*profile_fname.get()).is_null() {
            return;
        }
        let file = os_fopen(*profile_fname.get(), c"w".as_ptr().cast());
        if file.is_null() {
            reovim_profile_not_open(*profile_fname.get());
        } else {
            reovim_profile_report_scripts(file);
            reovim_profile_report_functions(file);
            fclose(file);
        }
    }
}
/// # Safety
/// Command and pause timer follow Native Ex and profiling-state layouts.
pub unsafe extern "C" fn reovim_profile_command(command: *mut ExCommand, pause: *mut u64) {
    unsafe {
        let arg = (*command).arg;
        let end = crate::text::reovim_text_skiptowhite(arg);
        let length = end.offset_from(arg) as usize;
        let tail = crate::text::reovim_text_skipwhite(end);
        if length == 5 && core::slice::from_raw_parts(arg, 5) == b"start" && *tail != 0 {
            xfree((*profile_fname.get()).cast());
            *profile_fname.get() = expand_env_save_opt(tail, true);
            (*crate::startup::globals_retired::do_profiling
                .get()
                .cast::<i32>()) = 1;
            *reovim_profile_wait_time.get() = 0;
            reovim_profile_set_flag(1);
        } else if (*crate::startup::globals_retired::do_profiling
            .get()
            .cast::<i32>())
            == 0
        {
            reovim_profile_error(
                c"E750: First use \":profile start {fname}\""
                    .as_ptr()
                    .cast(),
            );
        } else {
            match CStr::from_ptr(arg.cast()).to_bytes() {
                b"stop" => {
                    reovim_profile_dump();
                    (*crate::startup::globals_retired::do_profiling
                        .get()
                        .cast::<i32>()) = 0;
                    reovim_profile_set_flag(0);
                    reovim_profile_reset();
                }
                b"pause" => {
                    if (*crate::startup::globals_retired::do_profiling
                        .get()
                        .cast::<i32>())
                        == 1
                    {
                        *pause = os_hrtime();
                    }
                    (*crate::startup::globals_retired::do_profiling
                        .get()
                        .cast::<i32>()) = 2;
                }
                b"continue" => {
                    if (*crate::startup::globals_retired::do_profiling
                        .get()
                        .cast::<i32>())
                        == 2
                    {
                        *pause = os_hrtime().wrapping_sub(*pause);
                        *reovim_profile_wait_time.get() =
                            (*reovim_profile_wait_time.get()).wrapping_add(*pause);
                    }
                    (*crate::startup::globals_retired::do_profiling
                        .get()
                        .cast::<i32>()) = 1;
                }
                b"dump" => reovim_profile_dump(),
                _ => ex_breakadd(command),
            }
        }
    }
}
