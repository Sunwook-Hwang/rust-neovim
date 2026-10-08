//! Secure-file and trust-command Lua dispatch with exact stack restoration.
use super::*;
use crate::value::expression::evaluator::userfunc::ExCommand;
use core::ffi::CStr;
#[repr(C)]
pub struct SecureHost {
    values: *const value::ValueHost,
    runtime: *const executor::RuntimeHost,
    translate: unsafe extern "C-unwind" fn(*const u8) -> *const u8,
    error: unsafe extern "C-unwind" fn(*const u8, *const u8),
    message: unsafe extern "C-unwind" fn(*const u8, *const u8),
    invalid: *const u8,
    trust_error: *const u8,
}
unsafe extern "C-unwind" {
    fn lua_getfield(state: *mut State, index: i32, key: *const u8);
    fn lua_settable(state: *mut State, index: i32);
}
unsafe fn secure_function(state: *mut State, name: *const u8) {
    unsafe {
        lua_getfield(state, -10002, c"vim".as_ptr().cast());
        lua_getfield(state, -1, c"secure".as_ptr().cast());
        lua_getfield(state, -1, name);
    }
}
/// # Safety
/// Path and host are borrowed Native storage; Lua state belongs to this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_read_secure(
    path: *const u8,
    host: *const SecureHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let state = executor::reovim_lua_get_global(h.runtime);
        let top = lua_gettop(state);
        secure_function(state, c"read".as_ptr().cast());
        lua_pushstring(state, path);
        if executor::reovim_lua_pcall(state, 1, 1, h.runtime) != 0 {
            executor::reovim_lua_error(
                state,
                (h.translate)(c"vim.secure.read: %.*s".as_ptr().cast()),
                h.runtime,
            );
            lua_settop(state, top);
            return ptr::null_mut();
        }
        let mut length = 0;
        let contents = lua_tolstring(state, -1, &mut length);
        let mut buffer = ptr::null_mut();
        if !contents.is_null() {
            buffer = ((*h.values).calloc)(length + 1, 1).cast::<u8>();
            ptr::copy_nonoverlapping(contents, buffer, length + 1);
        }
        lua_settop(state, top);
        buffer
    }
}
/// # Safety
/// Action/path are borrowed C strings; Lua stack cleanup follows protected calls.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_trust(
    action: *const u8,
    path: *const u8,
    host: *const SecureHost,
) -> bool {
    unsafe {
        let h = &*host;
        let state = executor::reovim_lua_get_global(h.runtime);
        let top = lua_gettop(state);
        secure_function(state, c"trust".as_ptr().cast());
        lua_createtable(state, 0, 0);
        lua_pushstring(state, c"action".as_ptr().cast());
        lua_pushstring(state, action);
        lua_settable(state, -3);
        if path.is_null() {
            lua_pushstring(state, c"bufnr".as_ptr().cast());
            lua_pushnumber(state, 0.0);
        } else {
            lua_pushstring(state, c"path".as_ptr().cast());
            lua_pushstring(state, path);
        }
        lua_settable(state, -3);
        if executor::reovim_lua_pcall(state, 1, 2, h.runtime) != 0 {
            executor::reovim_lua_error(
                state,
                (h.translate)(c"vim.secure.trust: %.*s".as_ptr().cast()),
                h.runtime,
            );
            lua_settop(state, top);
            return false;
        }
        let success = lua_toboolean(state, -2) != 0;
        let message = lua_tolstring(state, -1, ptr::null_mut());
        if !message.is_null() {
            if success {
                let format = match CStr::from_ptr(action.cast()).to_bytes() {
                    b"allow" => Some(c"Allowed in trust database: \"%s\""),
                    b"deny" => Some(c"Denied in trust database: \"%s\""),
                    b"remove" => Some(c"Removed from trust database: \"%s\""),
                    _ => None,
                };
                if let Some(format) = format {
                    (h.message)(format.as_ptr().cast(), message);
                }
            } else {
                (h.error)(h.trust_error, message);
            }
        }
        lua_settop(state, top);
        success
    }
}
/// # Safety
/// ExCommand layout and Native allocator match the command host ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_ex_trust(
    command: *mut ExCommand,
    host: *const SecureHost,
) {
    unsafe {
        let h = &*host;
        let start = (*command).arg;
        let end = crate::text::reovim_text_skiptowhite(start);
        let length = end.offset_from(start) as usize;
        let action = match core::slice::from_raw_parts(start, length) {
            b"++deny" => Some(c"deny"),
            b"++remove" => Some(c"remove"),
            b"" => Some(c"allow"),
            _ => None,
        };
        if let Some(action) = action {
            let path = crate::text::reovim_text_skipwhite(end);
            reovim_lua_trust(
                action.as_ptr().cast(),
                if *path == 0 { ptr::null() } else { path },
                h,
            );
        } else {
            // Only the error service requires a terminated token. Valid actions
            // are selected from the borrowed command span without allocating.
            let first = ((*h.values).malloc)(length + 1).cast::<u8>();
            ptr::copy_nonoverlapping(start, first, length);
            *first.add(length) = 0;
            (h.error)(h.invalid, first);
            ((*h.values).free)(first.cast());
        }
    }
}

crate::foundations::layout!(
    reovim_final_layout_0,
    SecureHost {
        values,
        runtime,
        translate,
        error,
        message,
        invalid,
        trust_error
    }
);
