//! Buffer argument lookup preserves temporary option and diagnostic state.
use super::*;

/// # Safety
/// Host state is native main-thread state and `tv` obeys its active type.
pub unsafe extern "C" fn reovim_tv_get_buf(tv: *mut Value, current_tab: i32) -> *mut c_void {
    // SAFETY: Caller supplies a valid `Value` pointer on the main thread.
    unsafe {
        if (*tv).kind == NUMBER {
            return funcs_retired::native::buflist_findnr((*tv).data.number as i32);
        }
        if (*tv).kind != STRING {
            return ptr::null_mut();
        }
        let name = (*tv).data.string;
        if name.is_null() || *name == 0 {
            return *buffer_builtins_funcs_retired::current();
        }
        if *name == b'$' && *name.add(1) == 0 {
            return *buffer_builtins_funcs_retired::last();
        }
        let saved_magic = *buffer_builtins_funcs_retired::magic();
        *buffer_builtins_funcs_retired::magic() = 1;
        let saved_compat = *buffer_builtins_funcs_retired::compatibility();
        *buffer_builtins_funcs_retired::compatibility() = buffer_builtins_funcs_retired::empty();
        let number = funcs_retired::native::buflist_findpat(
            name,
            name.add(garray::string_len(name)),
            true,
            false,
            current_tab != 0,
        );
        let mut buffer = funcs_retired::native::buflist_findnr(number);
        *buffer_builtins_funcs_retired::magic() = saved_magic;
        *buffer_builtins_funcs_retired::compatibility() = saved_compat;
        if buffer.is_null() {
            buffer = funcs_retired::native::find_buffer(tv);
        }
        buffer
    }
}

/// # Safety
/// Host state is native main-thread state and `tv` obeys its active type.
pub unsafe extern "C" fn reovim_tv_get_buf_from_arg(tv: *mut Value) -> *mut c_void {
    // SAFETY: Caller supplies a valid `Value` pointer on the main thread.
    unsafe {
        if !crate::value::expression::reovim_tv_check_str_or_nr(tv) {
            return ptr::null_mut();
        }
        reovim_base::editor_globals::add_emsg_off(1);
        let buffer = reovim_tv_get_buf(tv, 0);
        reovim_base::editor_globals::add_emsg_off(-1);
        buffer
    }
}

/// # Safety
/// Host state is native main-thread state and `tv` obeys its active type.
pub unsafe extern "C" fn reovim_get_buf_arg(tv: *mut Value) -> *mut c_void {
    // SAFETY: Caller supplies a valid `Value` pointer on the main thread.
    unsafe {
        reovim_base::editor_globals::add_emsg_off(1);
        let buffer = reovim_tv_get_buf(tv, 0);
        reovim_base::editor_globals::add_emsg_off(-1);
        if buffer.is_null() {
            let mut numbuf = [0u8; 65];
            let text = crate::value::reovim_tv_get_string_buf_chk(tv, numbuf.as_mut_ptr());
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E158: Invalid buffer name: %s".as_ptr().cast(),
                if text.is_null() {
                    crate::value::host::empty()
                } else {
                    text
                },
            );
        }
        buffer
    }
}

#[path = "buffer_builtins_funcs_retired.rs"]
pub mod buffer_builtins_funcs_retired;
