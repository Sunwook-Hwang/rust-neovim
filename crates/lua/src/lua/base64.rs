//! Lua binary codec argument and Native allocation ownership control.
use super::*;
use crate::codec;
use crate::lua::stack::{LuaStack, SafeLuaLReg};

fn source(lua: &LuaStack) -> &[u8] {
    if lua.get_top() < 1 {
        lua.raise_error("Expected 1 argument");
    }
    if lua.type_at(1) != STRING {
        lua.arg_error(1, c"expected string");
    }
    lua.bytes_at(1)
}
/// Pure Safe Rust padded Base64 output length for an input of `input_len` bytes.
pub const fn base64_encoded_len(input_len: usize) -> usize {
    input_len.div_ceil(3) * 4
}

extern "C-unwind" fn reovim_lua_base64_encode(lua: LuaStack) -> i32 {
    let bytes = source(&lua);
    let out_len = base64_encoded_len(bytes.len());
    // SAFETY: `bytes` is valid for `bytes.len()`; `reovim_base64_encode` returns a heap buffer of `out_len` bytes freed immediately after pushing.
    unsafe {
        let encoded = codec::reovim_base64_encode(bytes.as_ptr(), bytes.len());
        debug_assert!(!encoded.is_null());
        lua.push_bytes(core::slice::from_raw_parts(encoded, out_len));
        codec::free(encoded.cast());
    }
    1
}
extern "C-unwind" fn reovim_lua_base64_decode(lua: LuaStack) -> i32 {
    let bytes = source(&lua);
    let mut output_length = 0;
    // SAFETY: `bytes` is valid for `bytes.len()`; `reovim_base64_decode` returns null on invalid input or a heap buffer of `output_length` bytes.
    let decoded =
        unsafe { codec::reovim_base64_decode(bytes.as_ptr(), bytes.len(), &mut output_length) };
    if decoded.is_null() {
        lua.raise_error("Invalid input");
    }
    // SAFETY: `decoded` is non-null and valid for `output_length` bytes until `codec::free`.
    unsafe {
        lua.push_bytes(core::slice::from_raw_parts(decoded, output_length));
        codec::free(decoded.cast());
    }
    1
}

static BASE64_FUNCTIONS: [SafeLuaLReg; 3] = [
    SafeLuaLReg {
        name: c"encode".as_ptr().cast(),
        func: Some(reovim_lua_base64_encode),
    },
    SafeLuaLReg {
        name: c"decode".as_ptr().cast(),
        func: Some(reovim_lua_base64_decode),
    },
    SafeLuaLReg {
        name: ptr::null(),
        func: None,
    },
];

/// Registers the `vim.base64` module table on the Lua stack.
pub extern "C-unwind" fn entry_luaopen_base64(lua: LuaStack) -> i32 {
    lua.create_table(0, 0);
    lua.register_lib(&BASE64_FUNCTIONS);
    1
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
