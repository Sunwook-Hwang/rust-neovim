//! Lua spelling result assembly preserves the temporary Native window option.
use super::*;

const HLF_COUNT: i32 = 76;

unsafe extern "C-unwind" {
    static reovim_spell_character_host: crate::spell::characters::CharacterHost;
    static reovim_spell_lookup_host: crate::spell::lookup::LookupHost;
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    fn luaL_register(state: *mut State, name: *const u8, functions: *const c_void);
}
/// # Safety
/// Native window option and syntax offsets are audited; Lua stack owns its strings.
pub unsafe extern "C-unwind" fn reovim_lua_spell_check(state: *mut State) -> i32 {
    unsafe {
        let chars = &reovim_spell_character_host;
        let lookup = &reovim_spell_lookup_host;
        let window = chars.window;
        let spell = chars.offsets[1];
        let syntax_off = chars.offsets[0];
        let language_off = chars.offsets[2];
        // LookupHost stores [HLF_SPB, HLF_SPC, HLF_SPR, HLF_SPL].
        let attributes = [
            HLF_COUNT,
            lookup.attributes[0],
            lookup.attributes[2],
            lookup.attributes[3],
            lookup.attributes[1],
        ];
        if lua_gettop(state) < 1 {
            return luaL_error(state, c"Expected 1 argument".as_ptr().cast());
        }
        if lua_type(state, 1) != STRING {
            luaL_argerror(state, 1, c"expected string".as_ptr().cast());
        }
        let mut text = lua_tolstring(state, 1, ptr::null_mut());
        let saved = *(*window).byte_add(spell).cast::<i32>();
        if *(*window).byte_add(spell).cast::<i32>() == 0 {
            crate::spell::language::reovim_spell_language_parse_direct(*window);
            *(*window).byte_add(spell).cast::<i32>() = 1;
        }
        let syntax = *(*window).byte_add(syntax_off).cast::<*mut c_void>();
        let language = *syntax.byte_add(language_off).cast::<*const u8>();
        if *language == 0 {
            crate::spell::characters::no_spell_error();
            *(*window).byte_add(spell).cast::<i32>() = saved;
            return 0;
        }
        let mut position = 0usize;
        let mut capital_column = -1i32;
        let mut output = 0;
        lua_createtable(state, 0, 0);
        while *text != 0 {
            let mut attribute = attributes[0];
            let length = crate::spell::incoming::reovim_spell_lookup_check_direct(
                *window,
                text.cast_mut(),
                &mut attribute,
                &mut capital_column,
                false,
            );
            debug_assert!(length <= i32::MAX as usize);
            if attribute != attributes[0] {
                lua_createtable(state, 3, 0);
                lua_pushlstring(state, text, length);
                lua_rawseti(state, -2, 1);
                let result = if attribute == attributes[1] {
                    c"bad".as_ptr()
                } else if attribute == attributes[2] {
                    c"rare".as_ptr()
                } else if attribute == attributes[3] {
                    c"local".as_ptr()
                } else if attribute == attributes[4] {
                    c"caps".as_ptr()
                } else {
                    ptr::null()
                };
                debug_assert!(!result.is_null());
                lua_pushstring(state, result.cast());
                lua_rawseti(state, -2, 2);
                lua_pushinteger(state, position as isize + 1);
                lua_rawseti(state, -2, 3);
                output += 1;
                lua_rawseti(state, -2, output);
            }
            text = text.add(length);
            position += length;
            capital_column = capital_column.wrapping_sub(length as i32);
        }
        *(*window).byte_add(spell).cast::<i32>() = saved;
        1
    }
}
/// # Safety
/// Functions is a terminated Native spell registration table.
pub unsafe extern "C-unwind" fn reovim_lua_spell_open(
    state: *mut State,
    functions: *const c_void,
) -> i32 {
    unsafe {
        lua_createtable(state, 0, 0);
        luaL_register(state, ptr::null(), functions);
        1
    }
}

/// # Safety
/// Retains Neovim's `nlua_spell_check` C entry point contract.
#[unsafe(export_name = "nlua_spell_check")]
pub unsafe extern "C-unwind" fn entry_nlua_spell_check(state: *mut State) -> i32 {
    unsafe { reovim_lua_spell_check(state) }
}

#[repr(C)]
struct LuaLReg {
    name: *const core::ffi::c_char,
    func: Option<unsafe extern "C-unwind" fn(*mut State) -> i32>,
}

struct SyncRegs([LuaLReg; 2]);
unsafe impl Sync for SyncRegs {}

static SPELL_FUNCTIONS: SyncRegs = SyncRegs([
    LuaLReg {
        name: c"check".as_ptr(),
        func: Some(entry_nlua_spell_check),
    },
    LuaLReg {
        name: ptr::null(),
        func: None,
    },
]);

/// # Safety
/// Retains Neovim's `luaopen_spell` C entry point contract.
#[unsafe(export_name = "luaopen_spell")]
pub unsafe extern "C-unwind" fn entry_luaopen_spell(state: *mut State) -> i32 {
    unsafe { reovim_lua_spell_open(state, SPELL_FUNCTIONS.0.as_ptr().cast()) }
}
