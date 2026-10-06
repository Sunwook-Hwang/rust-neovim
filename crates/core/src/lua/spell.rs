//! Lua spelling result assembly preserves the temporary Native window option.
use super::*;
#[repr(C)]
pub struct SpellHost {
    window: *mut *mut c_void,
    spell: usize,
    syntax: usize,
    language: usize,
    parse: unsafe extern "C-unwind" fn(*mut c_void) -> *mut u8,
    check: unsafe extern "C-unwind" fn(*mut c_void, *mut u8, *mut i32, *mut i32, bool) -> usize,
    no_spell: unsafe extern "C-unwind" fn(),
    attributes: [i32; 5],
}
unsafe extern "C-unwind" {
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    fn luaL_register(state: *mut State, name: *const u8, functions: *const c_void);
}
/// # Safety
/// Native window option and syntax offsets are audited; Lua stack owns its strings.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_lua_spell_check(
    state: *mut State,
    host: *const SpellHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if lua_gettop(state) < 1 {
            return luaL_error(state, c"Expected 1 argument".as_ptr().cast());
        }
        if lua_type(state, 1) != STRING {
            luaL_argerror(state, 1, c"expected string".as_ptr().cast());
        }
        let mut text = lua_tolstring(state, 1, ptr::null_mut());
        let saved = *(*h.window).byte_add(h.spell).cast::<i32>();
        if *(*h.window).byte_add(h.spell).cast::<i32>() == 0 {
            (h.parse)(*h.window);
            *(*h.window).byte_add(h.spell).cast::<i32>() = 1;
        }
        let syntax = *(*h.window).byte_add(h.syntax).cast::<*mut c_void>();
        let language = *syntax.byte_add(h.language).cast::<*const u8>();
        if *language == 0 {
            (h.no_spell)();
            *(*h.window).byte_add(h.spell).cast::<i32>() = saved;
            return 0;
        }
        let mut position = 0usize;
        let mut capital_column = -1i32;
        let mut output = 0;
        lua_createtable(state, 0, 0);
        while *text != 0 {
            let mut attribute = h.attributes[0];
            let length = (h.check)(
                *h.window,
                text.cast_mut(),
                &mut attribute,
                &mut capital_column,
                false,
            );
            debug_assert!(length <= i32::MAX as usize);
            if attribute != h.attributes[0] {
                lua_createtable(state, 3, 0);
                lua_pushlstring(state, text, length);
                lua_rawseti(state, -2, 1);
                let result = if attribute == h.attributes[1] {
                    c"bad".as_ptr()
                } else if attribute == h.attributes[2] {
                    c"rare".as_ptr()
                } else if attribute == h.attributes[3] {
                    c"local".as_ptr()
                } else if attribute == h.attributes[4] {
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
        *(*h.window).byte_add(h.spell).cast::<i32>() = saved;
        1
    }
}
/// # Safety
/// Functions is a terminated Native spell registration table.
#[unsafe(no_mangle)]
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

crate::foundations::layout!(
    reovim_final_layout_1,
    SpellHost {
        window,
        spell,
        syntax,
        language,
        parse,
        check,
        no_spell,
        attributes
    }
);
