//! Tag callback option and exit cleanup share existing Rust callback/stack owners.
use super::{
    files::FileHost,
    stack::{Entry, StackHost},
};
use crate::{
    options::{OptionHost, OptionSet},
    value::{Callback, expression::ExpressionHost},
};
use core::ptr;
#[repr(C)]
pub struct ResourceHost {
    pub options: *const OptionHost,
    pub expression: *const ExpressionHost,
    pub stack: *const StackHost,
    pub files: *const FileHost,
    pub global: *mut Callback,
    pub preview: *mut Entry,
    pub flags: [i32; 2],
    pub cache_free: unsafe extern "C" fn(),
}
unsafe fn local(h: &ResourceHost, buffer: *mut core::ffi::c_void) {
    unsafe {
        let cb = buffer
            .cast::<u8>()
            .add((*(*h.stack).function).buffer_callback)
            .cast::<Callback>();
        crate::value::expression::reovim_callback_free(h.expression, cb);
        if (*h.global).kind != 0 {
            crate::value::expression::reovim_callback_copy(h.expression, cb, h.global);
        }
    }
}
unsafe fn set(h: &ResourceHost, args: *mut OptionSet) -> *const u8 {
    unsafe {
        let buffer = (*args).buffer;
        let result;
        if (*args).flags & h.flags[0] != 0 {
            result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                buffer
                    .cast::<u8>()
                    .add((*(*h.stack).function).buffer_callback)
                    .cast(),
                h.options,
            );
        } else {
            result = crate::options::reovim_option_set_callback_func(
                (*args).new.string.data,
                h.global,
                h.options,
            );
            if result == 1 && (*args).flags & h.flags[1] == 0 {
                local(h, buffer);
            }
        }
        if result == 0 {
            (*h.options).invalid_argument
        } else {
            ptr::null()
        }
    }
}
unsafe fn free(h: &ResourceHost) {
    unsafe {
        crate::value::expression::reovim_callback_free(h.expression, h.global);
    }
}
unsafe fn reference(h: &ResourceHost, id: i32) -> bool {
    unsafe {
        crate::value::expression::evaluator::reovim_set_ref_in_callback(
            (*(*h.stack).function).evaluator,
            h.global,
            id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
unsafe fn all(h: &ResourceHost) {
    unsafe {
        let f = &*h.files;
        let r = &*(*f.tag).regex;
        crate::garray::reovim_ga_clear_strings((*r.values).array, f.names);
        if !(*(*(*h.stack).function).window).is_null() {
            (h.cache_free)();
        }
        super::files::reovim_tag_free_match(h.files);
        super::stack::reovim_tag_stack_free(h.preview, h.stack);
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Callback ownership, option arguments and shared cleanup slots retain Native lifetimes/order.
#[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const ResourceHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_option_set,set,(args:*mut OptionSet)->*const u8);
export!(reovim_tag_option_local,local,(buffer:*mut core::ffi::c_void)->());
export!(reovim_tag_option_free,free,()->());
export!(reovim_tag_option_reference,reference,(id:i32)->bool);
export!(reovim_tag_free_all,all,()->());
crate::foundations::layout!(
    reovim_tag_resource_layout,
    ResourceHost {
        options,
        expression,
        stack,
        files,
        global,
        preview,
        flags,
        cache_free
    }
);
