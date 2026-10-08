//! Profile reports traverse Native script/function objects without C control loops.
use super::*;
use crate::hashtab::HashTable;
use crate::value::expression::evaluator::{parser::ScriptContext, userfunc::ExCommand};
use core::{ffi::CStr, mem::offset_of, ptr};
#[repr(C)]
pub struct ReportHost {
    profile: *const ProfileHost,
    reset: *const ResetHost,
    table: unsafe extern "C" fn() -> *mut HashTable,
    removed: *const u8,
    filename: *mut *mut u8,
    allocate: unsafe extern "C" fn(usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    message_buffer: *mut u8,
    script_name: unsafe extern "C" fn(ScriptContext, *mut bool) -> *mut u8,
    open: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    read: unsafe extern "C" fn(*mut u8, i32, *mut c_void) -> bool,
    io: *mut u8,
    io_size: i32,
    not_open: unsafe extern "C" fn(*const u8),
    state: *mut i32,
    expand: unsafe extern "C" fn(*mut u8, bool) -> *mut u8,
    set_profiling: unsafe extern "C" fn(i64),
    error: unsafe extern "C" fn(*const u8),
    break_add: unsafe extern "C" fn(*mut ExCommand),
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn fclose(file: *mut c_void) -> i32;
    fn qsort(
        base: *mut c_void,
        length: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}
unsafe fn message(h: &ReportHost, time: u64) -> *const u8 {
    unsafe { reovim_profile_msg(time, h.message_buffer, 50) }
}
/// # Safety
/// File and Native timing pointers are live for report emission.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_report_line(
    file: *mut c_void,
    count: i32,
    total: *const u64,
    own: *const u64,
    prefer_self: bool,
    host: *const ReportHost,
) {
    unsafe {
        let h = &*host;
        if count > 0 {
            fprintf(file, c"%5d ".as_ptr().cast(), count);
            if prefer_self && *total == *own {
                fprintf(file, c"           ".as_ptr().cast());
            } else {
                fprintf(file, c"%s ".as_ptr().cast(), message(h, *total));
            }
            if !prefer_self && *total == *own {
                fprintf(file, c"           ".as_ptr().cast());
            } else {
                fprintf(file, c"%s ".as_ptr().cast(), message(h, *own));
            }
        } else {
            fprintf(file, c"                            ".as_ptr().cast());
        }
    }
}
/// # Safety
/// Sort table contains length valid Native function pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_report_sorted(
    file: *mut c_void,
    table: *const *mut Function,
    length: i32,
    title: *const u8,
    prefer_self: bool,
    host: *const ReportHost,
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
                host,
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_report_functions(
    file: *mut c_void,
    host: *const ReportHost,
) {
    unsafe {
        let h = &*host;
        let table = (h.table)();
        let mut length = 0i32;
        let mut todo = (*table).used as i32;
        if todo == 0 {
            return;
        }
        let sorted =
            (h.allocate)(size_of::<*mut Function>() * todo as usize).cast::<*mut Function>();
        let mut item = (*table).array;
        while todo > 0 {
            let key = (*item).key;
            if !key.is_null() && key != h.removed {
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
                        let name = (h.script_name)((*fp).script, &mut owned);
                        fprintf(
                            file,
                            c"    Defined: %s:%d\n".as_ptr().cast(),
                            name,
                            (*fp).script.line,
                        );
                        if owned {
                            (h.free)(name.cast());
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
                        message(h, (*fp).time_total),
                    );
                    fprintf(
                        file,
                        c" Self time: %s\n".as_ptr().cast(),
                        message(h, (*fp).time_self),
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
                                h,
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
            reovim_profile_report_sorted(file, sorted, length, c"TOTAL".as_ptr().cast(), false, h);
            qsort(
                sorted.cast(),
                length as usize,
                size_of::<*mut Function>(),
                reovim_profile_self_compare,
            );
            reovim_profile_report_sorted(file, sorted, length, c"SELF".as_ptr().cast(), true, h);
        }
        (h.free)(sorted.cast());
    }
}
/// # Safety
/// Script line arrays and the shared Native I/O buffer remain valid while reporting.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_report_scripts(file: *mut c_void, host: *const ReportHost) {
    unsafe {
        let h = &*host;
        let p = &*h.profile;
        let mut id = 1i32;
        while id <= (*p.scripts).len {
            let si = *(*p.scripts).data.cast::<*mut Script>().add(id as usize - 1);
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
                    message(h, (*si).total),
                );
                fprintf(
                    file,
                    c" Self time: %s\n".as_ptr().cast(),
                    message(h, (*si).own),
                );
                fprintf(file, c"\n".as_ptr().cast());
                fprintf(file, c"count  total (s)   self (s)\n".as_ptr().cast());
                let source = (h.open)((*si).name, c"r".as_ptr().cast());
                if source.is_null() {
                    fprintf(file, c"Cannot open file!\n".as_ptr().cast());
                } else {
                    let mut i = 0i32;
                    loop {
                        if (h.read)(h.io, h.io_size, source) {
                            break;
                        }
                        let mut n = h.io_size as usize - 2;
                        if *h.io.add(n) != 0 && *h.io.add(n) != 10 {
                            while n > 0 && *h.io.add(n) & 0xc0 == 0x80 {
                                n -= 1;
                            }
                            *h.io.add(n) = 10;
                            *h.io.add(n + 1) = 0;
                        }
                        if i < (*si).lines.len {
                            let line = &*(*si).lines.data.cast::<ScriptLine>().add(i as usize);
                            if line.count > 0 {
                                fprintf(file, c"%5d ".as_ptr().cast(), line.count);
                                if line.total == line.own {
                                    fprintf(file, c"           ".as_ptr().cast());
                                } else {
                                    fprintf(file, c"%s ".as_ptr().cast(), message(h, line.total));
                                }
                                fprintf(file, c"%s ".as_ptr().cast(), message(h, line.own));
                            } else {
                                fprintf(file, c"                            ".as_ptr().cast());
                            }
                        } else {
                            fprintf(file, c"                            ".as_ptr().cast());
                        }
                        fprintf(file, c"%s".as_ptr().cast(), h.io);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_dump(host: *const ReportHost) {
    unsafe {
        let h = &*host;
        if (*h.filename).is_null() {
            return;
        }
        let file = (h.open)(*h.filename, c"w".as_ptr().cast());
        if file.is_null() {
            (h.not_open)(*h.filename);
        } else {
            reovim_profile_report_scripts(file, h);
            reovim_profile_report_functions(file, h);
            fclose(file);
        }
    }
}
/// # Safety
/// Command and pause timer follow Native Ex and profiling-state layouts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_command(
    command: *mut ExCommand,
    pause: *mut u64,
    host: *const ReportHost,
) {
    unsafe {
        let h = &*host;
        let p = &*h.profile;
        let arg = (*command).arg;
        let end = crate::text::reovim_text_skiptowhite(arg);
        let length = end.offset_from(arg) as usize;
        let tail = crate::text::reovim_text_skipwhite(end);
        if length == 5 && core::slice::from_raw_parts(arg, 5) == b"start" && *tail != 0 {
            (h.free)((*h.filename).cast());
            *h.filename = (h.expand)(tail, true);
            *h.state = 1;
            *p.wait.cast_mut() = 0;
            (h.set_profiling)(1);
        } else if *h.state == 0 {
            (h.error)(
                c"E750: First use \":profile start {fname}\""
                    .as_ptr()
                    .cast(),
            );
        } else {
            match CStr::from_ptr(arg.cast()).to_bytes() {
                b"stop" => {
                    reovim_profile_dump(h);
                    *h.state = 0;
                    (h.set_profiling)(0);
                    reovim_profile_reset(h.reset);
                }
                b"pause" => {
                    if *h.state == 1 {
                        *pause = (p.clock)();
                    }
                    *h.state = 2;
                }
                b"continue" => {
                    if *h.state == 2 {
                        *pause = (p.clock)().wrapping_sub(*pause);
                        *p.wait.cast_mut() = (*p.wait).wrapping_add(*pause);
                    }
                    *h.state = 1;
                }
                b"dump" => reovim_profile_dump(h),
                _ => (h.break_add)(command),
            }
        }
    }
}

crate::foundations::layout!(
    reovim_final_layout_10,
    ReportHost {
        profile,
        reset,
        table,
        removed,
        filename,
        allocate,
        free,
        message_buffer,
        script_name,
        open,
        read,
        io,
        io_size,
        not_open,
        state,
        expand,
        set_profiling,
        error,
        break_add
    }
);
