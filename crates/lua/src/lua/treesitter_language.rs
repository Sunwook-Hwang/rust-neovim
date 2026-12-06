//! Language map ownership and dynamic-loader failure cleanup live in Rust.
use super::*;
use crate::ffi::treesitter::ts_language_abi_version;
use crate::runtime_rs::uv::os::DynamicLibrary;
unsafe fn copy_error(error: &CStr) {
    unsafe {
        let bytes = error.to_bytes();
        let length = bytes.len().min(retired::IOSIZE - 1);
        let err_buf = retired::io_buff();
        ptr::copy_nonoverlapping(bytes.as_ptr(), err_buf, length);
        *err_buf.add(length) = 0;
    }
}
/// # Safety
/// Borrowed Lua state and Native map services preserve owned language names.
pub unsafe extern "C-unwind" fn reovim_ts_has_language(state: *mut State) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state; `luaL_checklstring` returns a valid NUL-terminated string.
    unsafe {
        let name = luaL_checklstring(state, 1, ptr::null_mut());
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        lua_pushboolean(
            state,
            i32::from(retired::reovim_ts_language_contains(name_bytes)),
        );
        1
    }
}
/// # Safety
/// Host map contains language pointers retained by their loaded library.
pub unsafe extern "C-unwind" fn reovim_ts_language_check(
    state: *mut State,
    index: i32,
) -> *mut c_void {
    // SAFETY: `state` is a valid LuaJIT state; `luaL_checklstring` returns a valid NUL-terminated string.
    unsafe {
        let name = luaL_checklstring(state, index, ptr::null_mut());
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let language = retired::reovim_ts_language_lookup(name_bytes);
        if language.is_null() {
            luaL_error(state, c"no such language: %s".as_ptr().cast(), name);
        }
        language
    }
}
/// # Safety
/// path and symbol are NUL-terminated, and the selected parser implements the Tree-sitter ABI.
pub unsafe extern "C-unwind" fn reovim_ts_language_load_object(
    state: *mut State,
    path: *const u8,
    name: *const u8,
    symbol: *const u8,
) -> *const c_void {
    unsafe {
        let mut library = match DynamicLibrary::open(CStr::from_ptr(path.cast())) {
            Ok(library) => library,
            Err(error) => {
                copy_error(&error);
                drop(error);
                luaL_error(
                    state,
                    c"Failed to load parser for language '%s': uv_dlopen: %s"
                        .as_ptr()
                        .cast(),
                    name,
                    retired::io_buff(),
                );
                return ptr::null();
            }
        };
        let symbol_bytes = CStr::from_ptr(symbol.cast()).to_bytes();
        let mut symbol_buf = Vec::with_capacity(12 + symbol_bytes.len() + 1);
        symbol_buf.extend_from_slice(b"tree_sitter_");
        symbol_buf.extend_from_slice(symbol_bytes);
        symbol_buf.push(0);
        let address = match library.symbol(CStr::from_bytes_with_nul(&symbol_buf).unwrap()) {
            Ok(address) => address,
            Err(error) => {
                copy_error(error);
                drop(library);
                luaL_error(
                    state,
                    c"Failed to load parser: uv_dlsym: %s".as_ptr().cast(),
                    retired::io_buff(),
                );
                return ptr::null();
            }
        };
        let parser: unsafe extern "C" fn() -> *mut c_void = core::mem::transmute(address);
        let language = parser();
        if language.is_null() {
            drop(library);
            luaL_error(
                state,
                c"Failed to load parser %s: internal error".as_ptr().cast(),
                path,
            );
            return ptr::null();
        }
        library.keep_loaded();
        language
    }
}
/// # Safety
/// Arguments are borrowed Lua strings; installed parser stays library-owned.
pub unsafe extern "C-unwind" fn reovim_ts_add_language(state: *mut State, wasm: bool) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state and `luaL_checklstring` returns valid C strings.
    unsafe {
        let path = luaL_checklstring(state, 1, ptr::null_mut());
        let name = luaL_checklstring(state, 2, ptr::null_mut());
        let symbol = if !wasm && lua_gettop(state) >= 3 && lua_type(state, 3) != NIL {
            luaL_checklstring(state, 3, ptr::null_mut())
        } else {
            name
        };
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        if retired::reovim_ts_language_contains(name_bytes) {
            lua_pushboolean(state, 1);
            return 1;
        }
        let language = if wasm {
            runtime::reovim_ts_load_wasm(state, path, name)
        } else {
            reovim_ts_language_load_object(state, path, name, symbol)
        };
        let version = ts_language_abi_version(language);
        if !(retired::TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION
            ..=retired::TREE_SITTER_LANGUAGE_VERSION)
            .contains(&version)
        {
            return luaL_error(
                state,
                c"ABI version mismatch for %s: supported between %d and %d, found %d"
                    .as_ptr()
                    .cast(),
                path,
                retired::TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION as i32,
                retired::TREE_SITTER_LANGUAGE_VERSION as i32,
                version,
            );
        }
        retired::reovim_ts_language_insert(name_bytes, language.cast_mut());
        lua_pushboolean(state, 1);
        1
    }
}
/// # Safety
/// Removal drops the owned Rust map key when the name exists.
pub unsafe extern "C-unwind" fn reovim_ts_remove_language(state: *mut State) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state; `luaL_checklstring` returns a valid NUL-terminated string.
    unsafe {
        let name = luaL_checklstring(state, 1, ptr::null_mut());
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let present = retired::reovim_ts_language_remove(name_bytes);
        lua_pushboolean(state, i32::from(present));
        1
    }
}
/// # Safety
/// Version is the pinned Native Tree-sitter ABI constant.
pub unsafe extern "C-unwind" fn reovim_ts_language_version(state: *mut State, version: i32) -> i32 {
    unsafe {
        lua_pushnumber(state, version as f64);
        1
    }
}

use crate::ffi::treesitter::{
    ts_language_field_count, ts_language_field_name_for_id, ts_language_is_wasm,
    ts_language_metadata, ts_language_state_count, ts_language_subtypes, ts_language_supertypes,
    ts_language_symbol_count, ts_language_symbol_name, ts_language_symbol_type,
};
/// # Safety
/// Language metadata and symbol arrays obey the Tree-sitter API lifetime contract.
pub unsafe extern "C-unwind" fn reovim_ts_inspect_language(state: *mut State) -> i32 {
    unsafe {
        let language = reovim_ts_language_check(state, 1);
        lua_createtable(state, 0, 2);
        let symbols = ts_language_symbol_count(language);
        debug_assert!(symbols < i32::MAX as u32);
        lua_createtable(state, symbols.wrapping_sub(1) as i32, 1);
        for i in 0..symbols {
            let kind = ts_language_symbol_type(language, i as u16);
            // Skip TSSymbolTypeAuxiliary (3); keep Regular (0), Anonymous (1), and Supertype (2).
            if kind == 3 {
                continue;
            }
            let name = ts_language_symbol_name(language, i as u16);
            let named = kind != 1;
            lua_pushboolean(state, i32::from(named));
            if named {
                lua_setfield(state, -2, name);
            } else {
                let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
                let mut quoted = Vec::with_capacity(name_bytes.len() + 3);
                quoted.push(b'"');
                quoted.extend_from_slice(name_bytes);
                quoted.extend_from_slice(b"\"\0");
                lua_setfield(state, -2, quoted.as_ptr());
            }
        }
        lua_setfield(state, -2, c"symbols".as_ptr().cast());
        let fields = ts_language_field_count(language);
        lua_createtable(state, fields as i32, 1);
        for i in 1..=fields {
            lua_pushstring(state, ts_language_field_name_for_id(language, i as u16));
            lua_rawseti(state, -2, i as i32);
        }
        lua_setfield(state, -2, c"fields".as_ptr().cast());
        lua_pushboolean(state, i32::from(ts_language_is_wasm(language)));
        lua_setfield(state, -2, c"_wasm".as_ptr().cast());
        lua_pushinteger(state, ts_language_abi_version(language) as isize);
        lua_setfield(state, -2, c"abi_version".as_ptr().cast());
        let metadata = ts_language_metadata(language);
        if !metadata.is_null() {
            lua_createtable(state, 0, 3);
            for (name, number) in [
                (c"major_version", (*metadata).major),
                (c"minor_version", (*metadata).minor),
                (c"patch_version", (*metadata).patch),
            ] {
                lua_pushinteger(state, number as isize);
                lua_setfield(state, -2, name.as_ptr().cast());
            }
            lua_setfield(state, -2, c"metadata".as_ptr().cast());
        }
        lua_pushinteger(state, ts_language_state_count(language) as isize);
        lua_setfield(state, -2, c"state_count".as_ptr().cast());
        let mut length = 0;
        let supertypes = ts_language_supertypes(language, &mut length);
        lua_createtable(state, 0, length as i32);
        for i in 0..length as usize {
            let symbol = *supertypes.add(i);
            let mut count = 0;
            let subtypes = ts_language_subtypes(language, symbol, &mut count);
            lua_createtable(state, count as i32, 0);
            // Native indexed subtypes[1..=count], reading one past the API array.
            // Read the defined 0..count range and expose its Lua entries at 1..=count.
            for j in 0..count as usize {
                lua_pushstring(state, ts_language_symbol_name(language, *subtypes.add(j)));
                lua_rawseti(state, -2, j as i32 + 1);
            }
            lua_setfield(state, -2, ts_language_symbol_name(language, symbol));
        }
        lua_setfield(state, -2, c"supertypes".as_ptr().cast());
        1
    }
}
