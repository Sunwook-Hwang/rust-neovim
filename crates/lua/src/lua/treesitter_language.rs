//! Language map ownership and dynamic-loader failure cleanup live in Rust.
use super::*;
use crate::runtime_rs::uv::os::DynamicLibrary;

pub extern "C-unwind" fn reovim_ts_has_language(lua: LuaStack) -> i32 {
    let name_bytes = lua.check_lstring(1);
    lua.push_bool(retired::reovim_ts_language_contains(name_bytes));
    1
}

/// Validates that argument `index` names a registered Tree-sitter language and returns its handle.
pub(super) fn reovim_ts_language_check(lua: LuaStack, index: i32) -> TsLanguageRef {
    let name_bytes = lua.check_lstring(index);
    match retired::reovim_ts_language_lookup(name_bytes) {
        Some(language) => language,
        None => {
            // nvim formats the name with `%s`.
            let shown = name_bytes
                .split(|&byte| byte == 0)
                .next()
                .unwrap_or_default();
            lua.raise_error([b"no such language: ", shown].concat());
        }
    }
}

fn load_language_object(path: &[u8], name: &[u8], symbol: &[u8]) -> Result<TsLanguageRef, Vec<u8>> {
    let path_cstr = std::ffi::CString::new(path).map_err(|_| {
        [
            b"Failed to load parser for language '",
            name,
            b"': invalid path",
        ]
        .concat()
    })?;
    let mut symbol_buf = Vec::with_capacity(12 + symbol.len() + 1);
    symbol_buf.extend_from_slice(b"tree_sitter_");
    symbol_buf.extend_from_slice(symbol);
    let symbol_cstr = std::ffi::CString::new(symbol_buf)
        .map_err(|_| b"Failed to load parser: invalid symbol".to_vec())?;

    // SAFETY: `path_cstr` and `symbol_cstr` are NUL-terminated; the loaded parser symbol
    // implements the Tree-sitter `extern "C" fn() -> *mut TSLanguage` ABI.
    unsafe {
        let library = DynamicLibrary::open(&path_cstr).map_err(|error| {
            [
                b"Failed to load parser for language '",
                name,
                b"': uv_dlopen: ",
                error.to_bytes(),
            ]
            .concat()
        })?;
        let address = library
            .symbol(&symbol_cstr)
            .map_err(|error| [b"Failed to load parser: uv_dlsym: ", error.to_bytes()].concat())?;
        let parser: unsafe extern "C" fn() -> Option<&'static crate::ffi::treesitter::TsLanguage> =
            core::mem::transmute(address);
        let Some(language) = parser() else {
            return Err([b"Failed to load parser ", path, b": internal error"].concat());
        };
        library.keep_loaded();
        Ok(TsLanguageRef::new(language))
    }
}

pub fn reovim_ts_add_language(lua: LuaStack, wasm: bool) -> i32 {
    let path = lua.check_lstring(1);
    let name = lua.check_lstring(2);
    let symbol = if !wasm && lua.get_top() >= 3 && lua.type_at(3) != NIL {
        lua.check_lstring(3)
    } else {
        name
    };
    if retired::reovim_ts_language_contains(name) {
        lua.push_bool(true);
        return 1;
    }
    let language = if wasm {
        runtime::reovim_ts_load_wasm(lua)
    } else {
        match load_language_object(path, name, symbol) {
            Ok(language) => language,
            Err(message) => lua.raise_error(message),
        }
    };
    let version = language.abi_version();
    if !(retired::TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION
        ..=retired::TREE_SITTER_LANGUAGE_VERSION)
        .contains(&version)
    {
        let versions = format!(
            ": supported between {} and {}, found {}",
            retired::TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION,
            retired::TREE_SITTER_LANGUAGE_VERSION,
            version
        );
        let message = [b"ABI version mismatch for ", path, versions.as_bytes()].concat();
        drop(versions);
        lua.raise_error(message);
    }
    retired::reovim_ts_language_insert(name, language);
    lua.push_bool(true);
    1
}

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

pub extern "C-unwind" fn reovim_ts_inspect_language(lua: LuaStack) -> i32 {
    let language = reovim_ts_language_check(lua, 1);
    lua.create_table(0, 2);
    let symbols = language.symbol_count();
    debug_assert!(symbols < i32::MAX as u32);
    lua.create_table(symbols.wrapping_sub(1) as i32, 1);
    for i in 0..symbols {
        let kind = language.symbol_type(i as u16);
        // Skip TSSymbolTypeAuxiliary (3); keep Regular (0), Anonymous (1), and Supertype (2).
        if kind == 3 {
            continue;
        }
        let name = language.symbol_name(i as u16).unwrap_or(c"");
        let named = kind != 1;
        if named {
            lua.push_bool(true);
            lua.set_field(-2, name);
        } else {
            let name_bytes = name.to_bytes();
            let mut quoted = Vec::with_capacity(name_bytes.len() + 2);
            quoted.push(b'"');
            quoted.extend_from_slice(name_bytes);
            quoted.push(b'"');
            lua.push_bytes(&quoted);
            lua.push_bool(false);
            lua.raw_set(-3);
        }
    }
    lua.set_field(-2, c"symbols");
    let fields = language.field_count();
    lua.create_table(fields as i32, 1);
    for i in 1..=fields {
        let field_name = language.field_name_for_id(i as u16).unwrap_or(c"");
        lua.push_cstr(field_name);
        lua.raw_seti(-2, i as i32);
    }
    lua.set_field(-2, c"fields");
    lua.push_bool(language.is_wasm());
    lua.set_field(-2, c"_wasm");
    lua.push_integer(language.abi_version() as isize);
    lua.set_field(-2, c"abi_version");
    if let Some(metadata) = language.metadata() {
        lua.create_table(0, 3);
        for (name, number) in [
            (c"major_version", metadata.major),
            (c"minor_version", metadata.minor),
            (c"patch_version", metadata.patch),
        ] {
            lua.push_integer(number as isize);
            lua.set_field(-2, name);
        }
        lua.set_field(-2, c"metadata");
    }
    lua.push_integer(language.state_count() as isize);
    lua.set_field(-2, c"state_count");
    let supertypes = language.supertypes();
    lua.create_table(0, supertypes.len() as i32);
    for &symbol in supertypes {
        let subtypes = language.subtypes(symbol);
        lua.create_table(subtypes.len() as i32, 0);
        // Native indexed subtypes[1..=count], reading one past the API array.
        // Read the defined 0..count range and expose its Lua entries at 1..=count.
        for (j, &sub) in subtypes.iter().enumerate() {
            let sub_name = language.symbol_name(sub).unwrap_or(c"");
            lua.push_cstr(sub_name);
            lua.raw_seti(-2, j as i32 + 1);
        }
        let super_name = language.symbol_name(symbol).unwrap_or(c"");
        lua.set_field(-2, super_name);
    }
    lua.set_field(-2, c"supertypes");
    1
}
