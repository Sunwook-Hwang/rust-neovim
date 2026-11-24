//! Ex entry points for sourcing Vimscript files, buffer ranges and strings.
use super::{StackEntry, exestack, lines};
use crate::{
    allocation::{xfree, xstrdup},
    command::ranges::Exarg,
    ex_eval::{
        cleanup::{CleanupHost, ConditionalStack, reovim_cleanup_conditionals},
        pending::reovim_report_make_pending,
    },
    garray::{ga_append_via_ptr, ga_init},
    input::buffer::{BufferHost, reovim_openscript},
    options::{field, load},
    storage::memline::{Host as MemlineHost, reovim_ml_get},
    value::mbyte::{Conversion, MbyteHost, reovim_convert_setup_ext, reovim_enc_canonize},
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub(super) struct Commands {
    pub(super) full_name: usize,
    pub(super) buffer_id: usize,
    pub(super) conversion: usize,
    pub(super) io: *mut u8,
    pub(super) io_size: usize,
    pub(super) encoding: *const *mut u8,
    pub(super) modifiers: *const c_void,
    pub(super) options_script: *mut u8,
    pub(super) open_flags: i32,
    pub(super) read_mode: *const u8,
    pub(super) open_stream: unsafe extern "C" fn(i32, *const u8) -> *mut c_void,
    pub(super) add_modifiers: unsafe extern "C" fn(*mut u8, *const c_void, *mut bool) -> usize,
    pub(super) error: unsafe extern "C-unwind" fn(i32, *const u8),
}

use crate::ffi::libc_ext::snprintf;

unsafe extern "C" {
    static reovim_input_buffer_host: BufferHost;
    static reovim_memline_host: MemlineHost;
    static reovim_ex_cleanup_host: CleanupHost;
    static reovim_mbyte_host: MbyteHost;
}

pub(crate) unsafe fn input_buffer_host() -> *const BufferHost {
    &raw const reovim_input_buffer_host
}

pub(super) unsafe extern "C-unwind" fn reovim_do_source(
    name: *mut u8,
    check_other: bool,
    vimrc: i32,
    sid: *mut i32,
) -> i32 {
    unsafe {
        super::engine::reovim_do_source_ext(
            name,
            check_other,
            vimrc,
            sid,
            ptr::null(),
            false,
            ptr::null(),
        )
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_cmd_source_buffer(e: *const Exarg, lua: bool) {
    unsafe {
        super::engine::reovim_do_source_ext(
            ptr::null_mut(),
            false,
            0,
            ptr::null_mut(),
            e.cast(),
            lua,
            ptr::null(),
        );
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_do_source_str(
    text: *const u8,
    mut name: *mut u8,
) -> i32 {
    unsafe {
        let entry = exestack
            .data
            .cast::<StackEntry>()
            .add(exestack.len as usize - 1);
        let mut buffer = [0u8; 256];
        if !(*entry).name.is_null() {
            snprintf(
                buffer.as_mut_ptr(),
                buffer.len(),
                c"%s called at %s:%d".as_ptr().cast(),
                name,
                (*entry).name,
                (*entry).line,
            );
            name = buffer.as_mut_ptr();
        }
        super::engine::reovim_do_source_ext(
            name,
            false,
            0,
            ptr::null_mut(),
            ptr::null(),
            false,
            text,
        )
    }
}

unsafe extern "C-unwind" fn reovim_cmd_source(name: *mut u8, e: *mut Exarg) {
    unsafe {
        let h = super::retired::commands_host();
        if let Some(e) = e.as_ref() {
            if *name != 0 && e.addr_count > 0 {
                (h.error)(0, ptr::null());
                return;
            }
            if *name == 0 {
                if e.forceit != 0 {
                    (h.error)(1, ptr::null());
                } else {
                    reovim_cmd_source_buffer(e, false);
                }
                return;
            }
            if e.forceit != 0 {
                let direct = *(&raw const crate::startup::globals_retired::global_busy)
                    .cast::<i32>()
                    != 0
                    || *(&raw const crate::startup::globals_retired::listcmd_busy).cast::<bool>()
                    || !e.nextcmd.is_null()
                    || (*e.cstack.cast::<ConditionalStack>()).index >= 0;
                reovim_openscript(name, direct, &raw const reovim_input_buffer_host);
                return;
            }
        }
        if reovim_do_source(name, false, 0, ptr::null_mut()) == 0 {
            (h.error)(2, name);
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ex_source(e: *mut Exarg) {
    unsafe {
        reovim_cmd_source((*e).arg, e);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ex_options() {
    unsafe {
        let h = super::retired::commands_host();
        let mut modifiers = [0u8; 500];
        (h.add_modifiers)(modifiers.as_mut_ptr(), h.modifiers, &mut false);
        crate::environment::reovim_os_setenv(c"OPTWIN_CMD".as_ptr().cast(), modifiers.as_ptr(), 1);
        reovim_cmd_source(h.options_script, ptr::null_mut());
    }
}

pub(super) unsafe extern "C" fn reovim_fopen_noinh_readbin(filename: *const u8) -> *mut c_void {
    unsafe {
        let h = super::retired::commands_host();
        let fd = crate::filesystem::reovim_os_open(filename, h.open_flags, 0);
        if fd < 0 {
            return ptr::null_mut();
        }
        crate::filesystem::descriptors::os_set_cloexec(fd);
        (h.open_stream)(fd, h.read_mode)
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_do_source_buffer_init(
    cookie: *mut c_void,
    e: *const Exarg,
    lua: bool,
) -> *mut u8 {
    unsafe {
        if (*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>()).is_null() {
            return ptr::null_mut();
        }
        let h = super::retired::commands_host();
        let mut name = load::<*mut u8>(
            *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            h.full_name,
        );
        if name.is_null() {
            let pattern = if lua {
                c":{range}lua buffer=%d"
            } else {
                c":source buffer=%d"
            };
            snprintf(
                h.io,
                h.io_size,
                pattern.as_ptr().cast(),
                load::<i32>(
                    *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
                    h.buffer_id,
                ),
            );
            name = h.io;
        }
        let result = xstrdup(name);
        let arr = lines::buffer_lines(cookie);
        ga_init(arr, size_of::<*mut u8>() as i32, 100);
        for n in (*e).line1..=(*e).line2 {
            let line = reovim_ml_get(n, &raw const reovim_memline_host);
            let slot = ga_append_via_ptr(arr, size_of::<*mut u8>()).cast::<*mut u8>();
            slot.write(xstrdup(line));
        }
        lines::start_buffer(cookie, (*e).line1 - 1);
        result
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ex_scriptencoding(e: *mut Exarg) {
    unsafe {
        let h = super::retired::commands_host();
        if lines::reovim_sourcing_a_script(e) == 0 {
            (h.error)(3, ptr::null());
            return;
        }
        let arg = (*e).arg;
        let name = if *arg != 0 {
            reovim_enc_canonize(arg, &raw const reovim_mbyte_host)
        } else {
            arg
        };
        let conv = field::<Conversion>(lines::cookie(e), h.conversion);
        reovim_convert_setup_ext(
            conv,
            name,
            true,
            *h.encoding,
            true,
            &raw const reovim_mbyte_host,
        );
        if arg != name {
            xfree(name.cast());
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_do_finish(e: *mut Exarg, reanimate: bool) {
    unsafe {
        if reanimate {
            lines::set_finished(lines::cookie(e), false);
        }
        let stack = (*e).cstack.cast::<ConditionalStack>();
        let host = &reovim_ex_cleanup_host;
        let index = reovim_cleanup_conditionals(stack, 0, 1, host);
        if index >= 0 {
            (*stack).pending[index as usize] = 32;
            reovim_report_make_pending(32, ptr::null_mut(), host.pending);
        } else {
            lines::set_finished(lines::cookie(e), true);
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ex_finish(e: *mut Exarg) {
    unsafe {
        if lines::reovim_sourcing_a_script(e) != 0 {
            reovim_do_finish(e, false);
        } else {
            (super::retired::commands_host().error)(4, ptr::null());
        }
    }
}

pub(crate) unsafe fn do_source(name: *mut u8, check_other: bool, vimrc: i32, sid: *mut i32) -> i32 {
    unsafe { reovim_do_source(name, check_other, vimrc, sid) }
}
