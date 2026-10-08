//! Lua binary codec argument and Native allocation ownership control.
use super::*;
use crate::codec::{self, CodecHost};
unsafe extern "C-unwind" {
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    fn luaL_register(state: *mut State, name: *const u8, functions: *const c_void);
}
unsafe fn source(state: *mut State, length: *mut usize) -> *const u8 {
    unsafe {
        if lua_gettop(state) < 1 {
            luaL_error(state, c"Expected 1 argument".as_ptr().cast());
        }
        if lua_type(state, 1) != STRING {
            luaL_argerror(state, 1, c"expected string".as_ptr().cast());
        }
        lua_tolstring(state, 1, length)
    }
}
/// # Safety
/// Lua state and the borrowed Native allocator follow the codec host contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_base64_encode(
    state: *mut State,
    host: *const CodecHost,
) -> i32 {
    unsafe {
        let mut length = 0;
        let bytes = source(state, &mut length);
        let encoded = codec::reovim_base64_encode(bytes, length, host);
        debug_assert!(!encoded.is_null());
        // The codec already determines the padded output length. Avoid Lua's
        // NUL scan; the Base64 alphabet cannot contain embedded NUL bytes.
        lua_pushlstring(state, encoded, length.div_ceil(3) * 4);
        ((*host).free)(encoded.cast());
        1
    }
}
/// # Safety
/// Lua state and allocator are valid; only POD state survives Lua errors.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_base64_decode(
    state: *mut State,
    host: *const CodecHost,
) -> i32 {
    unsafe {
        let mut length = 0;
        let bytes = source(state, &mut length);
        let mut output_length = 0;
        let decoded = codec::reovim_base64_decode(bytes, length, &mut output_length, host);
        if decoded.is_null() {
            return luaL_error(state, c"Invalid input".as_ptr().cast());
        }
        lua_pushlstring(state, decoded, output_length);
        ((*host).free)(decoded.cast());
        1
    }
}
/// # Safety
/// Functions is a terminated Native luaL_Reg table with Lua callback ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_base64_open(
    state: *mut State,
    functions: *const c_void,
) -> i32 {
    unsafe {
        lua_createtable(state, 0, 0);
        luaL_register(state, ptr::null(), functions);
        1
    }
}
