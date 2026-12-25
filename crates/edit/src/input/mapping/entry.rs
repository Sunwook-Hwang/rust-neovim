//! Mapping entry controllers compose existing Rust map argument and table kernels.
use super::*;
/// # Safety
/// Strings and mapping state remain live through keycode expansion and table insertion.
pub unsafe fn reovim_mapping_add(lhs: *mut u8, rhs: *mut u8, mode: i32, buffer: bool) {
    // SAFETY: Caller passes valid NUL-terminated `lhs`/`rhs` strings and editor globals are live.
    unsafe {
        let mut args = MapArguments {
            lua_reference: -2,
            ..MapArguments::default()
        };
        reovim_set_maparg_lhs_rhs(
            lhs,
            CStr::from_ptr(lhs.cast()).to_bytes().len(),
            rhs,
            CStr::from_ptr(rhs.cast()).to_bytes().len(),
            -2,
            reovim_base::option_values::CPOPTIONS.read().as_ptr().cast(),
            &mut args,
        );
        args.buffer = buffer;
        reovim_buf_do_map(2, &mut args, mode, false, *super::host::current_buffer());
        crate::input::free(args.rhs.cast());
        crate::input::free(args.original_rhs.cast());
    }
}
/// # Safety
/// Command/argument strings obey Native map syntax and the current buffer is live.
pub unsafe fn reovim_mapping_clear(
    mut command: *mut u8,
    argument: *mut u8,
    force: i32,
    abbreviation: i32,
) {
    // SAFETY: Caller passes valid NUL-terminated `command`/`argument` strings; `curbuf` is live.
    unsafe {
        let local = CStr::from_ptr(argument.cast()).to_bytes() == b"<buffer>";
        if !local && *argument != 0 {
            (crate::value::typval_retired::reovim_value_message)(super::host::invalid_argument());
            return;
        }
        let mode = reovim_get_map_mode(&mut command, force);
        reovim_map_clear_mode(
            *super::host::current_buffer(),
            mode,
            local,
            abbreviation != 0,
        );
    }
}
/// # Safety
/// Ex command fields and secure state are initialized and Native UI callbacks remain live.
pub unsafe fn reovim_mapping_ex(command: *mut c_void, kind: i32, _host: *const c_void) {
    // SAFETY: Caller passes a valid `exarg_T` pointer on the editor thread.
    unsafe {
        if kind == 0 {
            reovim_do_exmap(command, 1);
            return;
        }
        if kind == 1 || kind == 3 {
            let text = *command
                .cast::<u8>()
                .add(crate::options::COMPLETION_EX_COMMAND)
                .cast::<*mut u8>();
            let argument = *command
                .cast::<u8>()
                .add(crate::input::EX_ARGUMENT)
                .cast::<*mut u8>();
            let force = if kind == 1 {
                1
            } else {
                i32::from(
                    *command
                        .cast::<u8>()
                        .add(crate::options::EX_FORCE)
                        .cast::<i32>()
                        != 0,
                )
            };
            reovim_mapping_clear(text, argument, force, i32::from(kind == 1));
            return;
        }
        if kind == 2 && reovim_base::editor_globals::secure() != 0 {
            reovim_base::editor_globals::set_secure(2);
            let text = *command
                .cast::<u8>()
                .add(crate::options::COMPLETION_EX_COMMAND)
                .cast::<*const u8>();
            crate::message::msg_outtrans_bytes(
                core::ffi::CStr::from_ptr(text.cast()).to_bytes(),
                0,
                false,
            );
            crate::message::reovim_msg_putchar(b'\n' as i32);
        }
        reovim_do_exmap(command, 0);
    }
}
