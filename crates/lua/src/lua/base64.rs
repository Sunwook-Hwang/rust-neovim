//! Pure Safe Rust Lua Base64 codec bindings (`vim.base64`).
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
    codec::base64_encoded_len(input_len)
}

extern "C-unwind" fn reovim_lua_base64_encode(lua: LuaStack) -> i32 {
    let bytes = source(&lua);
    let out_len = base64_encoded_len(bytes.len());
    let mut stack_buf = [0u8; 512];
    if out_len <= stack_buf.len() {
        let written = codec::base64_encode_into(bytes, &mut stack_buf[..out_len]);
        lua.push_bytes(&stack_buf[..written]);
    } else {
        let mut heap_buf = vec![0u8; out_len];
        let written = codec::base64_encode_into(bytes, &mut heap_buf);
        lua.push_bytes(&heap_buf[..written]);
    }
    1
}

extern "C-unwind" fn reovim_lua_base64_decode(lua: LuaStack) -> i32 {
    let bytes = source(&lua);
    let Some(max_len) = codec::base64_decoded_len(bytes) else {
        lua.raise_error("Invalid input");
    };
    let mut stack_buf = [0u8; 512];
    if max_len <= stack_buf.len() {
        let Some(written) = codec::base64_decode_into(bytes, &mut stack_buf[..max_len]) else {
            lua.raise_error("Invalid input");
        };
        lua.push_bytes(&stack_buf[..written]);
    } else {
        let mut heap_buf = vec![0u8; max_len];
        let Some(written) = codec::base64_decode_into(bytes, &mut heap_buf) else {
            lua.raise_error("Invalid input");
        };
        lua.push_bytes(&heap_buf[..written]);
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
