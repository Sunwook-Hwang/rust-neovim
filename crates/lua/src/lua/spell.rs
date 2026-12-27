//! Lua spelling result assembly preserves the temporary Native window option.
use super::*;
use crate::lua::stack::{LuaStack, SafeLuaFn};
use crate::spell::retired::{HLF_SPB, HLF_SPC, HLF_SPL, HLF_SPR};
use core::ffi::CStr;
use reovim_base::typed_refs::{LiveSynBlock, synblock, win};

const HLF_COUNT: i32 = 76;

/// Pure Safe Rust mapping from spell highlight attribute ID to Lua result tag.
pub(super) const fn spell_attr_name(attr: i32) -> Option<&'static CStr> {
    if attr == HLF_SPB {
        Some(c"bad")
    } else if attr == HLF_SPR {
        Some(c"rare")
    } else if attr == HLF_SPL {
        Some(c"local")
    } else if attr == HLF_SPC {
        Some(c"caps")
    } else {
        None
    }
}

pub extern "C-unwind" fn reovim_lua_spell_check(lua: LuaStack) -> i32 {
    if lua.get_top() < 1 {
        lua.raise_error("Expected 1 argument");
    }
    if lua.type_at(1) != STRING {
        lua.arg_error(1, c"expected string");
    }
    let mut cur_win = crate::value::window::host::curwin_live_mut().expect("live curwin");
    let saved = cur_win.read(win::SPELL);
    // SAFETY: `cur_win` is the live current `win_T` on the main thread; Lua stack owns arg 1 string.
    unsafe {
        let mut text = lua.bytes_at(1).as_ptr();
        if saved == 0 {
            crate::spell::language::parse(cur_win.as_ref());
            // A SpellFileMissing autocommand can go to another window.
            cur_win = crate::value::window::host::curwin_live_mut().expect("live curwin");
            cur_win.write(win::SPELL, 1);
        }
        let language = LiveSynBlock::from_raw(cur_win.read(win::SYNTAX).as_ptr())
            .map_or(ptr::null(), |s| {
                s.text_ptr(synblock::SPELL_LANGUAGE).cast_const()
            });
        if language.is_null() || *language == 0 {
            crate::spell::characters::no_spell_error();
            cur_win.write(win::SPELL, saved);
            return 0;
        }
        let mut position = 0usize;
        let mut capital_column = -1i32;
        let mut output = 0;
        lua.create_table(0, 0);
        while *text != 0 {
            let mut attribute = HLF_COUNT;
            let length = crate::spell::incoming::reovim_spell_lookup_check_direct(
                cur_win.as_ptr(),
                text.cast_mut(),
                &mut attribute,
                &mut capital_column,
                false,
            );
            debug_assert!(length <= i32::MAX as usize);
            if attribute != HLF_COUNT {
                lua.create_table(3, 0);
                lua.push_bytes(core::slice::from_raw_parts(text, length));
                lua.raw_seti(-2, 1);
                let result = spell_attr_name(attribute);
                debug_assert!(result.is_some());
                if let Some(tag) = result {
                    lua.push_cstr(tag);
                } else {
                    lua.push_nil();
                }
                lua.raw_seti(-2, 2);
                lua.push_integer(position as isize + 1);
                lua.raw_seti(-2, 3);
                output += 1;
                lua.raw_seti(-2, output);
            }
            text = text.add(length);
            position += length;
            capital_column = capital_column.wrapping_sub(length as i32);
        }
        cur_win.write(win::SPELL, saved);
        1
    }
}

const SPELL_FUNCTIONS: &[(&core::ffi::CStr, SafeLuaFn)] = &[(c"check", reovim_lua_spell_check)];

/// Registers the `vim.spell` module table on the Lua stack.
pub extern "C-unwind" fn entry_luaopen_spell(lua: LuaStack) -> i32 {
    lua.create_table(0, SPELL_FUNCTIONS.len() as i32);
    lua.register_fns(SPELL_FUNCTIONS);
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spell_attr_name_maps_all_highlight_kinds() {
        assert_eq!(spell_attr_name(HLF_SPB), Some(c"bad"));
        assert_eq!(spell_attr_name(HLF_SPR), Some(c"rare"));
        assert_eq!(spell_attr_name(HLF_SPL), Some(c"local"));
        assert_eq!(spell_attr_name(HLF_SPC), Some(c"caps"));
        assert_eq!(spell_attr_name(HLF_COUNT), None);
    }
}
