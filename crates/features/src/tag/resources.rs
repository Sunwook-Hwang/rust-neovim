//! Tag callback option and exit cleanup share existing Rust callback/stack owners.
use crate::{options::OptionSet, value::Callback};
use core::ptr;
pub(crate) unsafe fn reovim_tag_option_local(buffer: *mut core::ffi::c_void) {
    unsafe {
        let global = super::retired::tfu_cb.get();
        let cb = buffer
            .cast::<u8>()
            .add(super::function::BUFFER_CALLBACK)
            .cast::<Callback>();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(cb);
        if (*global).kind != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(cb, global);
        }
    }
}
pub(crate) unsafe fn reovim_tag_option_set(args: *mut OptionSet) -> *const u8 {
    unsafe {
        let buffer = (*args).buffer;
        let result;
        if (*args).flags & 2 != 0 {
            result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                buffer
                    .cast::<u8>()
                    .add(super::function::BUFFER_CALLBACK)
                    .cast(),
            );
        } else {
            result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                super::retired::tfu_cb.get(),
            );
            if result == 1 && (*args).flags & 1 == 0 {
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
#[allow(dead_code)]
pub(crate) unsafe fn reovim_tag_option_free() {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(super::retired::tfu_cb.get());
    }
}
pub(crate) unsafe fn reovim_tag_option_reference(id: i32) -> bool {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_set_ref(
            super::retired::tfu_cb.get(),
            id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
#[allow(dead_code)]
pub(crate) unsafe fn reovim_tag_free_all() {
    unsafe {
        crate::garray::reovim_ga_clear_strings(super::retired::tag_fnames.get());
        if !(*super::retired::curwin_ptr()).is_null() {
            super::controller::free_cache();
        }
        super::files::reovim_tag_free_match();
        super::stack::reovim_tag_stack_free(super::retired::ptag_entry.get());
    }
}
