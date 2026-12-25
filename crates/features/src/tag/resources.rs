//! Tag callback option and exit cleanup share existing Rust callback/stack owners.
use crate::{options::OptionSet, value::Callback};
use core::ptr;
pub(crate) fn reovim_tag_option_local(buffer: *mut core::ffi::c_void) {
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe {
        let global = super::retired::tfu_cb_ptr();
        let cb = buffer
            .cast::<u8>()
            .add(super::function::BUFFER_CALLBACK)
            .cast::<Callback>();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut *cb);
        cb.write(crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(
            &*global,
        ));
    }
}
pub(crate) fn reovim_tag_option_set(args: &mut OptionSet<'_>) -> *const u8 {
    // SAFETY: Caller passes a live `OptionSet*` with valid buffer/string fields on the main thread.
    unsafe {
        let buffer = args.buffer.as_ptr();
        let value = args.text().read();
        let result;
        if args.flags & 2 != 0 {
            result = crate::options::reovim_option_set_callback_func(
                value.as_ptr().cast_mut().cast(),
                buffer
                    .cast::<u8>()
                    .add(super::function::BUFFER_CALLBACK)
                    .cast(),
            );
        } else {
            result = crate::options::reovim_option_set_callback_func(
                value.as_ptr().cast_mut().cast(),
                super::retired::tfu_cb_ptr(),
            );
            if result == 1 && args.flags & 1 == 0 {
                reovim_tag_option_local(buffer);
            }
        }
        if result == 0 {
            crate::options::host::invalid_argument()
        } else {
            ptr::null()
        }
    }
}
pub(crate) fn reovim_tag_option_reference(id: i32) -> bool {
    // SAFETY: `tfu_cb_ptr()` points to the thread-local global `tagfunc` callback.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_set_ref(
            super::retired::tfu_cb_ptr(),
            id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
#[allow(dead_code)]
pub(crate) fn reovim_tag_free_all() {
    super::retired::clear_tag_fnames();
    if crate::value::window::host::curwin_live().is_some() {
        super::controller::free_cache();
    }
    super::files::reovim_tag_free_match();
    super::retired::with_preview_tag(|tag| tag.name = None);
}
