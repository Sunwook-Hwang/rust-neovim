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
