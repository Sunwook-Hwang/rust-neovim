//! Lua binary codec argument and Native allocation ownership control.
use super::*;
use crate::codec;
use crate::ffi::luajit::{luaL_argerror, luaL_error, luaL_register};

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
/// Pure Safe Rust padded Base64 output length for an input of `input_len` bytes.
pub const fn base64_encoded_len(input_len: usize) -> usize {
    input_len.div_ceil(3) * 4
}

unsafe extern "C-unwind" fn reovim_lua_base64_encode(state: *mut State) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state; `source` validates arg 1 and `encoded` is freed after pushing.
    unsafe {
        let mut length = 0;
        let bytes = source(state, &mut length);
        let encoded = codec::reovim_base64_encode(bytes, length);
        debug_assert!(!encoded.is_null());
        // The codec already determines the padded output length. Avoid Lua's
        // NUL scan; the Base64 alphabet cannot contain embedded NUL bytes.
        lua_pushlstring(state, encoded, base64_encoded_len(length));
        codec::free(encoded.cast());
        1
    }
}
unsafe extern "C-unwind" fn reovim_lua_base64_decode(state: *mut State) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state; `source` validates arg 1 and `decoded` is freed after pushing.
    unsafe {
        let mut length = 0;
        let bytes = source(state, &mut length);
        let mut output_length = 0;
        let decoded = codec::reovim_base64_decode(bytes, length, &mut output_length);
        if decoded.is_null() {
            return luaL_error(state, c"Invalid input".as_ptr().cast());
        }
        lua_pushlstring(state, decoded, output_length);
        codec::free(decoded.cast());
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

static BASE64_FUNCTIONS: SyncRegs = SyncRegs([
    LuaLReg {
        name: c"encode".as_ptr(),
        func: Some(reovim_lua_base64_encode),
    },
    LuaLReg {
        name: c"decode".as_ptr(),
        func: Some(reovim_lua_base64_decode),
    },
    LuaLReg {
        name: ptr::null(),
        func: None,
    },
]);

/// # Safety
/// Retains Neovim's `luaopen_base64` C entry point contract.
pub unsafe extern "C-unwind" fn entry_luaopen_base64(state: *mut State) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state and `BASE64_FUNCTIONS` is a static NUL-terminated luaL_Reg table.
    unsafe {
        lua_createtable(state, 0, 0);
        luaL_register(state, ptr::null(), BASE64_FUNCTIONS.0.as_ptr().cast());
        1
    }
}

#[cfg(test)]
mod base64_safe_tests {
    use super::base64_encoded_len;

    #[test]
    fn base64_encoded_len_matches_rfc4648_padding() {
        assert_eq!(base64_encoded_len(0), 0);
        assert_eq!(base64_encoded_len(1), 4);
        assert_eq!(base64_encoded_len(2), 4);
        assert_eq!(base64_encoded_len(3), 4);
        assert_eq!(base64_encoded_len(4), 8);
        assert_eq!(base64_encoded_len(6), 8);
    }
}
