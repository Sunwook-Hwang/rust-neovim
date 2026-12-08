//! Language map ownership and dynamic-loader failure cleanup live in Rust.
use super::*;
use crate::ffi::treesitter::ts_language_abi_version;
use crate::runtime_rs::uv::os::DynamicLibrary;

pub extern "C-unwind" fn reovim_ts_has_language(lua: LuaStack) -> i32 {
    let name_bytes = lua.check_lstring(1);
    lua.push_bool(retired::reovim_ts_language_contains(name_bytes));
    1
}

/// Validates that argument `index` names a registered Tree-sitter language and returns its pointer.
pub(super) fn reovim_ts_language_check(lua: LuaStack, index: i32) -> *mut c_void {
    let name_bytes = lua.check_lstring(index);
    let language = retired::reovim_ts_language_lookup(name_bytes);
    if language.is_null() {
        let msg = format!("no such language: {}", String::from_utf8_lossy(name_bytes));
        lua.raise_error(&msg);
    }
    language
}

fn load_language_object(lua: LuaStack, path: &[u8], name: &[u8], symbol: &[u8]) -> *const c_void {
    let path_cstr = std::ffi::CString::new(path).unwrap_or_else(|_| {
        let msg = format!(
            "Failed to load parser for language '{}': invalid path",
            String::from_utf8_lossy(name)
        );
        lua.raise_error(&msg);
    });
    let mut symbol_buf = Vec::with_capacity(12 + symbol.len() + 1);
    symbol_buf.extend_from_slice(b"tree_sitter_");
    symbol_buf.extend_from_slice(symbol);
    let symbol_cstr = std::ffi::CString::new(symbol_buf).unwrap_or_else(|_| {
        lua.raise_error("Failed to load parser: invalid symbol");
    });

    // SAFETY: `path_cstr` and `symbol_cstr` are NUL-terminated; the loaded parser symbol
    // implements the Tree-sitter `extern "C" fn() -> *mut TSLanguage` ABI.
    unsafe {
        let mut library = match DynamicLibrary::open(&path_cstr) {
            Ok(library) => library,
            Err(error) => {
                let msg = format!(
                    "Failed to load parser for language '{}': uv_dlopen: {}",
                    String::from_utf8_lossy(name),
                    error.to_string_lossy()
                );
                drop(error);
                lua.raise_error(&msg);
            }
        };
        let address = match library.symbol(&symbol_cstr) {
            Ok(address) => address,
            Err(error) => {
                let msg = format!(
                    "Failed to load parser: uv_dlsym: {}",
                    error.to_string_lossy()
                );
                drop(library);
                lua.raise_error(&msg);
            }
        };
        let parser: unsafe extern "C" fn() -> *mut c_void = core::mem::transmute(address);
        let language = parser();
        if language.is_null() {
            drop(library);
            let msg = format!(
                "Failed to load parser {}: internal error",
                String::from_utf8_lossy(path)
            );
            lua.raise_error(&msg);
        }
        library.keep_loaded();
        language
    }
}

pub fn reovim_ts_add_language(lua: LuaStack, wasm: bool) -> i32 {
    let path = lua.check_lstring(1).to_vec();
    let name = lua.check_lstring(2).to_vec();
    let symbol = if !wasm && lua.get_top() >= 3 && lua.type_at(3) != NIL {
        lua.check_lstring(3).to_vec()
    } else {
        name.clone()
    };
    if retired::reovim_ts_language_contains(&name) {
        lua.push_bool(true);
        return 1;
    }
    let language = if wasm {
        runtime::reovim_ts_load_wasm(lua)
    } else {
        load_language_object(lua, &path, &name, &symbol)
    };
    // SAFETY: `language` is a non-null `TSLanguage*` returned by `load_language_object`.
    let version = unsafe { ts_language_abi_version(language) };
    if !(retired::TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION
        ..=retired::TREE_SITTER_LANGUAGE_VERSION)
        .contains(&version)
    {
        let msg = format!(
            "ABI version mismatch for {}: supported between {} and {}, found {}",
            String::from_utf8_lossy(&path),
            retired::TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION,
            retired::TREE_SITTER_LANGUAGE_VERSION,
            version
        );
        lua.raise_error(&msg);
    }
    retired::reovim_ts_language_insert(&name, language.cast_mut());
    lua.push_bool(true);
    1
}
/// # Safety
/// Removal drops the owned Rust map key when the name exists.
pub extern "C-unwind" fn reovim_ts_remove_language(lua: LuaStack) -> i32 {
    let name_bytes = lua.check_lstring(1);
    let present = retired::reovim_ts_language_remove(name_bytes);
    lua.push_bool(present);
    1
}
pub fn reovim_ts_language_version(lua: LuaStack, version: i32) -> i32 {
    lua.push_number(f64::from(version));
    1
}

use crate::ffi::treesitter::{
    ts_language_field_count, ts_language_field_name_for_id, ts_language_is_wasm,
    ts_language_metadata, ts_language_state_count, ts_language_subtypes, ts_language_supertypes,
    ts_language_symbol_count, ts_language_symbol_name, ts_language_symbol_type,
};
/// # Safety
/// Language metadata and symbol arrays obey the Tree-sitter API lifetime contract.
pub extern "C-unwind" fn reovim_ts_inspect_language(lua: LuaStack) -> i32 {
    let state = lua.as_ptr();
    let language = reovim_ts_language_check(lua, 1);
    // SAFETY: `state` is a live `lua_State*` passed by LuaJIT; `language` is a valid `TSLanguage*`.
    unsafe {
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
