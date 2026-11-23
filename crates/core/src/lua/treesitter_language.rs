//! Language map ownership and dynamic-loader failure cleanup live in Rust.
use super::*;
#[repr(C)]
pub struct LanguageHost {
    pub(super) contains: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) lookup: unsafe extern "C" fn(*const u8) -> *mut c_void,
    pub(super) insert: unsafe extern "C" fn(*const u8, *mut c_void),
    pub(super) remove: unsafe extern "C" fn(*const u8, *mut *const u8),
    pub(super) duplicate: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub(super) open: unsafe extern "C" fn(*const u8, *mut c_void) -> i32,
    pub(super) symbol: unsafe extern "C" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32,
    pub(super) loader_error: unsafe extern "C" fn(*const c_void) -> *const u8,
    pub(super) close: unsafe extern "C" fn(*mut c_void),
    pub(super) error_buffer: *mut u8,
    pub(super) error_capacity: usize,
    pub(super) minimum: u32,
    pub(super) maximum: u32,
    pub(super) wasm_load:
        unsafe extern "C-unwind" fn(*mut State, *const u8, *const u8) -> *const c_void,
}
#[repr(C, align(16))]
struct Library {
    bytes: [u8; 256],
}
unsafe extern "C" {
    fn ts_language_abi_version(language: *const c_void) -> u32;
}
unsafe fn checked_string(state: *mut State, index: i32) -> *const u8 {
    unsafe { luaL_checklstring(state, index, ptr::null_mut()) }
}
unsafe fn copy_error(h: &LanguageHost, library: *const c_void) {
    unsafe {
        let source = (h.loader_error)(library);
        let bytes = CStr::from_ptr(source.cast()).to_bytes();
        let length = bytes.len().min(h.error_capacity - 1);
        ptr::copy_nonoverlapping(source, h.error_buffer, length);
        *h.error_buffer.add(length) = 0;
    }
}
/// # Safety
/// Borrowed Lua state and Native map services preserve owned language names.
pub unsafe extern "C-unwind" fn reovim_ts_has_language(
    state: *mut State,
    host: *const LanguageHost,
) -> i32 {
    unsafe {
        let name = checked_string(state, 1);
        lua_pushboolean(state, i32::from(((*host).contains)(name)));
        1
    }
}
/// # Safety
/// Host map contains language pointers retained by their loaded library.
pub unsafe extern "C-unwind" fn reovim_ts_language_check(
    state: *mut State,
    index: i32,
    host: *const LanguageHost,
) -> *mut c_void {
    unsafe {
        let name = checked_string(state, index);
        let language = ((*host).lookup)(name);
        if language.is_null() {
            luaL_error(state, c"no such language: %s".as_ptr().cast(), name);
        }
        language
    }
}
/// # Safety
/// Host dynamic library services accept the asserted opaque storage shape.
pub unsafe extern "C-unwind" fn reovim_ts_language_load_object(
    state: *mut State,
    path: *const u8,
    name: *const u8,
    symbol: *const u8,
    host: *const LanguageHost,
) -> *const c_void {
    unsafe {
        let h = &*host;
        let mut library = core::mem::MaybeUninit::<Library>::uninit();
        let library = library.as_mut_ptr().cast::<c_void>();
        if (h.open)(path, library) != 0 {
            copy_error(h, library);
            (h.close)(library);
            luaL_error(
                state,
                c"Failed to load parser for language '%s': uv_dlopen: %s"
                    .as_ptr()
                    .cast(),
                name,
                h.error_buffer,
            );
        }
        let mut symbol_buffer = [0u8; 128];
        snprintf(
            symbol_buffer.as_mut_ptr(),
            symbol_buffer.len(),
            c"tree_sitter_%s".as_ptr().cast(),
            symbol,
        );
        let mut address = ptr::null_mut();
        if (h.symbol)(library, symbol_buffer.as_ptr(), &mut address) != 0 {
            copy_error(h, library);
            (h.close)(library);
            luaL_error(
                state,
                c"Failed to load parser: uv_dlsym: %s".as_ptr().cast(),
                h.error_buffer,
            );
        }
        let parser: unsafe extern "C" fn() -> *mut c_void = core::mem::transmute(address);
        let language = parser();
        if language.is_null() {
            (h.close)(library);
            luaL_error(
                state,
                c"Failed to load parser %s: internal error".as_ptr().cast(),
                path,
            );
        }
        language
    }
}
/// # Safety
/// Arguments are borrowed Lua strings; installed parser stays library-owned.
pub unsafe extern "C-unwind" fn reovim_ts_add_language(
    state: *mut State,
    wasm: bool,
    host: *const LanguageHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let path = checked_string(state, 1);
        let name = checked_string(state, 2);
        let symbol = if !wasm && lua_gettop(state) >= 3 && lua_type(state, 3) != NIL {
            checked_string(state, 3)
        } else {
            name
        };
        if (h.contains)(name) {
            lua_pushboolean(state, 1);
            return 1;
        }
        let language = if wasm {
            (h.wasm_load)(state, path, name)
        } else {
            reovim_ts_language_load_object(state, path, name, symbol, h)
        };
        let version = ts_language_abi_version(language);
        if version < h.minimum || version > h.maximum {
            return luaL_error(
                state,
                c"ABI version mismatch for %s: supported between %d and %d, found %d"
                    .as_ptr()
                    .cast(),
                path,
                h.minimum as i32,
                h.maximum as i32,
                version,
            );
        }
        (h.insert)((h.duplicate)(name), language.cast_mut());
        lua_pushboolean(state, 1);
        1
    }
}
/// # Safety
/// Removal returns the owned Native map key only when the name exists.
pub unsafe extern "C-unwind" fn reovim_ts_remove_language(
    state: *mut State,
    host: *const LanguageHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let name = checked_string(state, 1);
        let present = (h.contains)(name);
        if present {
            let mut key = ptr::null();
            (h.remove)(name, &mut key);
            xfree(key.cast_mut().cast());
        }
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

#[repr(C)]
struct Metadata {
    major: u8,
    minor: u8,
    patch: u8,
}
unsafe extern "C" {
    fn ts_language_symbol_count(language: *const c_void) -> u32;
    fn ts_language_symbol_type(language: *const c_void, symbol: u16) -> i32;
    fn ts_language_symbol_name(language: *const c_void, symbol: u16) -> *const u8;
    fn ts_language_field_count(language: *const c_void) -> u32;
    fn ts_language_field_name_for_id(language: *const c_void, id: u16) -> *const u8;
    fn ts_language_is_wasm(language: *const c_void) -> bool;
    fn ts_language_metadata(language: *const c_void) -> *const Metadata;
    fn ts_language_state_count(language: *const c_void) -> u32;
    fn ts_language_supertypes(language: *const c_void, length: *mut u32) -> *const u16;
    fn ts_language_subtypes(language: *const c_void, symbol: u16, length: *mut u32) -> *const u16;
}
/// # Safety
/// Language metadata and symbol arrays obey the Tree-sitter API lifetime contract.
pub unsafe extern "C-unwind" fn reovim_ts_inspect_language(
    state: *mut State,
    host: *const LanguageHost,
) -> i32 {
    unsafe {
        let language = reovim_ts_language_check(state, 1, host);
        lua_createtable(state, 0, 2);
        let symbols = ts_language_symbol_count(language);
        debug_assert!(symbols < i32::MAX as u32);
        lua_createtable(state, symbols.wrapping_sub(1) as i32, 1);
        for i in 0..symbols {
            let kind = ts_language_symbol_type(language, i as u16);
            if kind == 2 {
                continue;
            }
            let name = ts_language_symbol_name(language, i as u16);
            let named = kind != 1;
            lua_pushboolean(state, i32::from(named));
            if named {
                lua_setfield(state, -2, name);
            } else {
                let mut buffer = [0u8; 256];
                snprintf(
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    c"\"%s\"".as_ptr().cast(),
                    name,
                );
                lua_setfield(state, -2, buffer.as_ptr());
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

crate::foundations::layout!(
    reovim_final_layout_3,
    LanguageHost {
        contains,
        lookup,
        insert,
        remove,
        duplicate,
        open,
        symbol,
        loader_error,
        close,
        error_buffer,
        error_capacity,
        minimum,
        maximum,
        wasm_load
    }
);
