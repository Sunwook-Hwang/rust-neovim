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
unsafe fn reovim_lua_base64_encode(state: *mut State, host: *const CodecHost) -> i32 {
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
unsafe fn reovim_lua_base64_decode(state: *mut State, host: *const CodecHost) -> i32 {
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
unsafe fn reovim_lua_base64_open(state: *mut State, functions: *const c_void) -> i32 {
    unsafe {
        lua_createtable(state, 0, 0);
        luaL_register(state, ptr::null(), functions);
        1
    }
}

#[repr(C)]
struct LuaLReg {
    name: *const core::ffi::c_char,
    func: Option<unsafe extern "C-unwind" fn(*mut State) -> i32>,
}

struct SyncRegs([LuaLReg; 3]);
unsafe impl Sync for SyncRegs {}

unsafe extern "C-unwind" fn nlua_base64_encode_entry(state: *mut State) -> i32 {
    unsafe { reovim_lua_base64_encode(state, &codec::REOVIM_BINARY_CODEC_HOST) }
}

unsafe extern "C-unwind" fn nlua_base64_decode_entry(state: *mut State) -> i32 {
    unsafe { reovim_lua_base64_decode(state, &codec::REOVIM_BINARY_CODEC_HOST) }
}

static BASE64_FUNCTIONS: SyncRegs = SyncRegs([
    LuaLReg {
        name: c"encode".as_ptr(),
        func: Some(nlua_base64_encode_entry),
    },
    LuaLReg {
        name: c"decode".as_ptr(),
        func: Some(nlua_base64_decode_entry),
    },
    LuaLReg {
        name: ptr::null(),
        func: None,
    },
]);

/// # Safety
/// Retains Neovim's `luaopen_base64` C entry point contract.
#[unsafe(export_name = "luaopen_base64")]
pub unsafe extern "C-unwind" fn entry_luaopen_base64(state: *mut State) -> i32 {
    unsafe { reovim_lua_base64_open(state, BASE64_FUNCTIONS.0.as_ptr().cast()) }
}
