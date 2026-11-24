//! Tag callback option and exit cleanup share existing Rust callback/stack owners.
use crate::{options::OptionSet, value::Callback};
use core::ptr;
pub(crate) unsafe fn reovim_tag_option_local(buffer: *mut core::ffi::c_void) {
    unsafe {
        let expr = super::retired::expression_host() as *const _;
        let global = &raw mut super::retired::tfu_cb;
        let cb = buffer
            .cast::<u8>()
            .add(super::function::BUFFER_CALLBACK)
            .cast::<Callback>();
        crate::value::expression::reovim_callback_free(expr, cb);
        if (*global).kind != 0 {
            crate::value::expression::reovim_callback_copy(expr, cb, global);
        }
    }
}
pub(crate) unsafe fn reovim_tag_option_set(args: *mut OptionSet) -> *const u8 {
    unsafe {
        let options = super::retired::option_host() as *const _;
        let buffer = (*args).buffer;
        let result;
        if (*args).flags & 2 != 0 {
            result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                buffer
                    .cast::<u8>()
                    .add(super::function::BUFFER_CALLBACK)
                    .cast(),
                options,
            );
        } else {
            result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                &raw mut super::retired::tfu_cb,
                options,
            );
            if result == 1 && (*args).flags & 1 == 0 {
                reovim_tag_option_local(buffer);
            }
        }
        if result == 0 {
            (*options).invalid_argument()
        } else {
            ptr::null()
        }
    }
}
#[allow(dead_code)]
pub(crate) unsafe fn reovim_tag_option_free() {
    unsafe {
        crate::value::expression::reovim_callback_free(
            super::retired::expression_host() as *const _,
            &raw mut super::retired::tfu_cb,
        );
    }
}
pub(crate) unsafe fn reovim_tag_option_reference(id: i32) -> bool {
    unsafe {
        crate::value::expression::evaluator::reovim_set_ref_in_callback(
            &raw const super::retired::reovim_evaluator_host,
            &raw mut super::retired::tfu_cb,
            id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
#[allow(dead_code)]
pub(crate) unsafe fn reovim_tag_free_all() {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        crate::garray::reovim_ga_clear_strings(
            (*r.values()).array(),
            &raw mut super::retired::tag_fnames,
        );
        if !(*super::retired::curwin_ptr()).is_null() {
            super::controller::free_cache();
        }
        super::files::reovim_tag_free_match();
        super::stack::reovim_tag_stack_free(&raw mut super::retired::ptag_entry);
    }
}
