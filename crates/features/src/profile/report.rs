//! Profile reports traverse Native script/function objects without C control loops.
use super::*;
use crate::profile_retired::{
    IOSIZE, ex_breakadd, expand_env_save_opt, func_tbl_get, get_scriptname, hash_removed, os_fopen,
    os_hrtime, profile_fname, reovim_profile_error, reovim_profile_not_open,
    reovim_profile_set_flag, reovim_profile_wait_time, script_items, vim_fgets, xfree,
};
use crate::value::abi_types::ExCommand;
use core::{ffi::CStr, mem::offset_of, ptr};

use crate::ffi::libc_ext::{fclose, fprintf};

/// Pure Safe Rust profile time formatter into a stack NUL-terminated `[u8; 50]` buffer.
#[inline]
fn format_time_cstr(time: u64) -> [u8; 50] {
    let mut buf = [0u8; 50];
    format_profile_time(time, &mut buf);
    buf
}

/// Pure Safe Rust formatter for the 28-column profile count/total/self prefix (`reovim_profile_report_line`).
pub(crate) fn format_profile_report_prefix(
    count: i32,
    total: u64,
    own: u64,
    prefer_self: bool,
) -> Vec<u8> {
    if count <= 0 {
        return b"                            ".to_vec();
    }
    let mut out = Vec::with_capacity(32);
    let count_str = format!("{count:5} ");
    out.extend_from_slice(count_str.as_bytes());
    let mut tbuf = [0u8; 50];
    if prefer_self && total == own {
        out.extend_from_slice(b"           ");
    } else {
        let len = format_profile_time(total, &mut tbuf);
        out.extend_from_slice(&tbuf[..len]);
        out.push(b' ');
    }
    if !prefer_self && total == own {
        out.extend_from_slice(b"           ");
    } else {
        let len = format_profile_time(own, &mut tbuf);
        out.extend_from_slice(&tbuf[..len]);
        out.push(b' ');
    }
    out
}

/// Pure Safe Rust UTF-8-aware line-tail truncation for fixed `IOSIZE` script-line buffers.
pub(crate) fn truncate_utf8_io_line(buf: &mut [u8]) {
    if buf.len() < 2 {
        return;
    }
    let mut n = buf.len() - 2;
    if buf[n] != 0 && buf[n] != b'\n' {
        while n > 0 && (buf[n] & 0xc0) == 0x80 {
            n -= 1;
        }
        buf[n] = b'\n';
        buf[n + 1] = 0;
    }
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
    // SAFETY: `file` is a valid `FILE*`, and `total`/`own` are readable when `count > 0`.
    unsafe {
        let (t, o) = if count > 0 { (*total, *own) } else { (0, 0) };
        let mut prefix = format_profile_report_prefix(count, t, o, prefer_self);
        prefix.push(0);
        fprintf(file, c"%s".as_ptr().cast(), prefix.as_ptr());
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
    // SAFETY: `file` is a valid `FILE*` and the function hash table is live on the main thread.
    unsafe {
        let table = func_tbl_get();
        let mut todo = (*table).used as i32;
        if todo == 0 {
            return;
        }
        let mut sorted: Vec<*mut Function> = Vec::with_capacity(todo as usize);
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
                    sorted.push(fp);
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
                    let total_msg = format_time_cstr((*fp).time_total);
                    fprintf(
                        file,
                        c"Total time: %s\n".as_ptr().cast(),
                        total_msg.as_ptr(),
                    );
                    let self_msg = format_time_cstr((*fp).time_self);
                    fprintf(file, c" Self time: %s\n".as_ptr().cast(), self_msg.as_ptr());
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
        if !sorted.is_empty() {
            sorted.sort_by(|&a, &b| reovim_profile_cmp((*a).time_total, (*b).time_total).cmp(&0));
            reovim_profile_report_sorted(
                file,
                sorted.as_ptr(),
                sorted.len() as i32,
                c"TOTAL".as_ptr().cast(),
                false,
            );
            sorted.sort_by(|&a, &b| reovim_profile_cmp((*a).time_self, (*b).time_self).cmp(&0));
            reovim_profile_report_sorted(
                file,
                sorted.as_ptr(),
                sorted.len() as i32,
                c"SELF".as_ptr().cast(),
                true,
            );
        }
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
                let total_msg = format_time_cstr((*si).total);
                fprintf(
                    file,
                    c"Total time: %s\n".as_ptr().cast(),
                    total_msg.as_ptr(),
                );
                let own_msg = format_time_cstr((*si).own);
                fprintf(file, c" Self time: %s\n".as_ptr().cast(), own_msg.as_ptr());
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
                        truncate_utf8_io_line(core::slice::from_raw_parts_mut(io, IOSIZE as usize));
                        let (cnt, tot, own) = if i < (*si).lines.len {
                            let line = &*(*si).lines.data.cast::<ScriptLine>().add(i as usize);
                            (line.count, line.total, line.own)
                        } else {
                            (0, 0, 0)
                        };
                        let mut prefix = format_profile_report_prefix(cnt, tot, own, true);
                        prefix.push(0);
                        fprintf(file, c"%s%s".as_ptr().cast(), prefix.as_ptr(), io);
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
            reovim_base::editor_globals::set_do_profiling(1);
            *reovim_profile_wait_time.get() = 0;
            reovim_profile_set_flag(1);
        } else if reovim_base::editor_globals::do_profiling() == 0 {
            reovim_profile_error(
                c"E750: First use \":profile start {fname}\""
                    .as_ptr()
                    .cast(),
            );
        } else {
            match CStr::from_ptr(arg.cast()).to_bytes() {
                b"stop" => {
                    reovim_profile_dump();
                    reovim_base::editor_globals::set_do_profiling(0);
                    reovim_profile_set_flag(0);
                    reovim_profile_reset();
                }
                b"pause" => {
                    if reovim_base::editor_globals::do_profiling() == 1 {
                        *pause = os_hrtime();
                    }
                    reovim_base::editor_globals::set_do_profiling(2);
                }
                b"continue" => {
                    if reovim_base::editor_globals::do_profiling() == 2 {
                        *pause = os_hrtime().wrapping_sub(*pause);
                        *reovim_profile_wait_time.get() =
                            (*reovim_profile_wait_time.get()).wrapping_add(*pause);
                    }
                    reovim_base::editor_globals::set_do_profiling(1);
                }
                b"dump" => reovim_profile_dump(),
                _ => ex_breakadd(command),
            }
        }
    }
}

#[cfg(test)]
mod profile_report_safe_tests {
    use super::{format_profile_report_prefix, truncate_utf8_io_line};

    #[test]
    fn format_profile_report_prefix_handles_zero_equal_and_distinct_times() {
        assert_eq!(
            format_profile_report_prefix(0, 100, 100, true),
            b"                            "
        );
        let equal_self = format_profile_report_prefix(3, 1_000_000_000, 1_000_000_000, true);
        assert_eq!(equal_self, b"    3              1.000000 ");
        let equal_total = format_profile_report_prefix(3, 1_000_000_000, 1_000_000_000, false);
        assert_eq!(equal_total, b"    3   1.000000            ");
    }

    #[test]
    fn truncate_utf8_io_line_backs_up_to_char_boundary() {
        let mut buf = [b'a', b'b', 0xe2, 0x82, 0xac, 0];
        // Index 4 is continuation byte 0xac; backing up lands on 0xe2 at index 2.
        truncate_utf8_io_line(&mut buf);
        assert_eq!(&buf[..4], &[b'a', b'b', b'\n', 0]);
    }
}
