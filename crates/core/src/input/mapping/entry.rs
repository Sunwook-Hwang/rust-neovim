//! Mapping entry controllers compose existing Rust map argument and table kernels.
use super::*;
#[inline]
unsafe fn show_secure_command(command: *const u8) {
    unsafe {
        let m = (*(*(&raw const crate::input::mapping::retired::reovim_mapping_host)
            .cast::<crate::input::mapping::MappingHost>())
        .input)
            .messages;
        crate::message::reovim_msg_outtrans(command, 0, false, m);
        crate::message::reovim_msg_putchar(b'\n' as i32, m);
    }
}
/// # Safety
/// Strings and mapping state remain live through keycode expansion and table insertion.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mapping_add(
    lhs: *mut u8,
    rhs: *mut u8,
    mode: i32,
    buffer: bool,
    host: *const MappingHost,
) {
    unsafe {
        let h = &*host;
        let mut args: MapArguments = core::mem::zeroed();
        args.lua_reference = -2;
        reovim_set_maparg_lhs_rhs(
            lhs,
            CStr::from_ptr(lhs.cast()).to_bytes().len(),
            rhs,
            CStr::from_ptr(rhs.cast()).to_bytes().len(),
            -2,
            *h.compatibility,
            &mut args,
            h,
        );
        args.buffer = buffer;
        reovim_buf_do_map(2, &mut args, mode, false, *h.current_buffer, h);
        (*h.input).free(args.rhs.cast());
        (*h.input).free(args.original_rhs.cast());
    }
}
/// # Safety
/// Command/argument strings obey Native map syntax and the current buffer is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mapping_clear(
    mut command: *mut u8,
    argument: *mut u8,
    force: i32,
    abbreviation: i32,
    host: *const MappingHost,
) {
    unsafe {
        let h = &*host;
        let local = CStr::from_ptr(argument.cast()).to_bytes() == b"<buffer>";
        if !local && *argument != 0 {
            (crate::value::typval_retired::reovim_value_message)(h.invalid_argument);
            return;
        }
        let mode = reovim_get_map_mode(&mut command, force, h);
        reovim_map_clear_mode(*h.current_buffer, mode, local, abbreviation != 0, h);
    }
}
/// # Safety
/// Ex command fields and secure state are initialized and Native UI callbacks remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mapping_ex(command: *mut c_void, kind: i32, _host: *const c_void) {
    unsafe {
        let h = &*(&raw const crate::input::mapping::retired::reovim_mapping_host)
            .cast::<crate::input::mapping::MappingHost>();
        if kind == 0 {
            reovim_do_exmap(command, 1, h);
            return;
        }
        if kind == 1 || kind == 3 {
            let text = *command
                .cast::<u8>()
                .add(crate::options::COMPLETION_EX_COMMAND)
                .cast::<*mut u8>();
            let argument = *command
                .cast::<u8>()
                .add((*h.input).ex_argument)
                .cast::<*mut u8>();
            let force = if kind == 1 {
                1
            } else {
                i32::from(
                    *command
                        .cast::<u8>()
                        .add(crate::options::EX_FORCE)
                        .cast::<bool>(),
                )
            };
            reovim_mapping_clear(text, argument, force, i32::from(kind == 1), h);
            return;
        }
        if kind == 2 && *(&raw mut crate::startup::globals_retired::secure).cast::<i32>() != 0 {
            *(&raw mut crate::startup::globals_retired::secure).cast::<i32>() = 2;
            let text = *command
                .cast::<u8>()
                .add(crate::options::COMPLETION_EX_COMMAND)
                .cast::<*const u8>();
            show_secure_command(text);
        }
        reovim_do_exmap(command, 0, h);
    }
}
