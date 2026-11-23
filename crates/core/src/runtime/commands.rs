//! Ex entry points for sourcing Vimscript files, buffer ranges and strings.
use super::{StackEntry, exestack, lines, reovim_allocation_host, reovim_array_host};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    command::ranges::Exarg,
    ex_eval::{
        cleanup::{CleanupHost, ConditionalStack, reovim_cleanup_conditionals},
        pending::reovim_report_make_pending,
    },
    garray::{reovim_ga_append_via_ptr, reovim_ga_init},
    input::buffer::{BufferHost, reovim_openscript},
    options::{field, load},
    storage::memline::{Host as MemlineHost, reovim_ml_get},
    value::mbyte::{Conversion, MbyteHost, reovim_convert_setup_ext, reovim_enc_canonize},
};
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Commands {
    full_name: usize,
    buffer_id: usize,
    conversion: usize,
    io: *mut u8,
    io_size: usize,
    encoding: *const *mut u8,
    modifiers: *const c_void,
    options_script: *mut u8,
    open_flags: i32,
    read_mode: *const u8,
    open_stream: unsafe extern "C" fn(i32, *const u8) -> *mut c_void,
    add_modifiers: unsafe extern "C" fn(*mut u8, *const c_void, *mut bool) -> usize,
    source: unsafe extern "C-unwind" fn(
        *mut u8,
        bool,
        i32,
        *mut i32,
        *const Exarg,
        bool,
        *const u8,
    ) -> i32,
    error: unsafe extern "C-unwind" fn(i32, *const u8),
}

unsafe extern "C" {
    static reovim_runtime_commands: Commands;
    static reovim_input_buffer_host: BufferHost;
    static reovim_memline_host: MemlineHost;
    static reovim_ex_cleanup_host: CleanupHost;
    static reovim_mbyte_host: MbyteHost;
    static global_busy: i32;
    static listcmd_busy: bool;
    static curbuf: *mut c_void;
    fn os_set_cloexec(fd: i32) -> i32;
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C-unwind" fn reovim_do_source(
    name: *mut u8,
    check_other: bool,
    vimrc: i32,
    sid: *mut i32,
) -> i32 {
    unsafe {
        (reovim_runtime_commands.source)(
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

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_cmd_source_buffer(e: *const Exarg, lua: bool) {
    unsafe {
        (reovim_runtime_commands.source)(
            ptr::null_mut(),
            false,
            0,
            ptr::null_mut(),
            e,
            lua,
            ptr::null(),
        );
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_do_source_str(text: *const u8, mut name: *mut u8) -> i32 {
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
        (reovim_runtime_commands.source)(name, false, 0, ptr::null_mut(), ptr::null(), false, text)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_cmd_source(name: *mut u8, e: *mut Exarg) {
    unsafe {
        let h = &reovim_runtime_commands;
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
                let direct = global_busy != 0
                    || listcmd_busy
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

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_ex_source(e: *mut Exarg) {
    unsafe {
        reovim_cmd_source((*e).arg, e);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_ex_options() {
    unsafe {
        let h = &reovim_runtime_commands;
        let mut modifiers = [0u8; 500];
        (h.add_modifiers)(modifiers.as_mut_ptr(), h.modifiers, &mut false);
        crate::environment::reovim_os_setenv(c"OPTWIN_CMD".as_ptr().cast(), modifiers.as_ptr(), 1);
        reovim_cmd_source(h.options_script, ptr::null_mut());
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_fopen_noinh_readbin(filename: *const u8) -> *mut c_void {
    unsafe {
        let h = &reovim_runtime_commands;
        let fd = crate::filesystem::reovim_os_open(filename, h.open_flags, 0);
        if fd < 0 {
            return ptr::null_mut();
        }
        os_set_cloexec(fd);
        (h.open_stream)(fd, h.read_mode)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_do_source_buffer_init(
    cookie: *mut c_void,
    e: *const Exarg,
    lua: bool,
) -> *mut u8 {
    unsafe {
        if curbuf.is_null() {
            return ptr::null_mut();
        }
        let h = &reovim_runtime_commands;
        let mut name = load::<*mut u8>(curbuf, h.full_name);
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
                load::<i32>(curbuf, h.buffer_id),
            );
            name = h.io;
        }
        let result = reovim_xstrdup(name, &raw const reovim_allocation_host);
        let arr = lines::buffer_lines(cookie);
        reovim_ga_init(
            &raw const reovim_array_host,
            arr,
            size_of::<*mut u8>() as i32,
            100,
        );
        for n in (*e).line1..=(*e).line2 {
            let line = reovim_ml_get(n, &raw const reovim_memline_host);
            let slot =
                reovim_ga_append_via_ptr(&raw const reovim_array_host, arr, size_of::<*mut u8>())
                    .cast::<*mut u8>();
            slot.write(reovim_xstrdup(line, &raw const reovim_allocation_host));
        }
        lines::start_buffer(cookie, (*e).line1 - 1);
        result
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_ex_scriptencoding(e: *mut Exarg) {
    unsafe {
        let h = &reovim_runtime_commands;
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
            reovim_xfree(name.cast(), &raw const reovim_allocation_host);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_do_finish(e: *mut Exarg, reanimate: bool) {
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

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn reovim_ex_finish(e: *mut Exarg) {
    unsafe {
        if lines::reovim_sourcing_a_script(e) != 0 {
            reovim_do_finish(e, false);
        } else {
            (reovim_runtime_commands.error)(4, ptr::null());
        }
    }
}
