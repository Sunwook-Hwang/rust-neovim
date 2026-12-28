//! Lua spelling result assembly preserves the temporary Native window option.
use super::*;
use crate::lua::stack::{LuaStack, SafeLuaFn};
use crate::spell::retired::{HLF_SPB, HLF_SPC, HLF_SPL, HLF_SPR};
use core::ffi::CStr;
use reovim_base::typed_refs::{SynBlockTag, synblock, win};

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
    // The argument, up to its first NUL and with a NUL behind it.
    let text = lua.cstr_at(1).to_owned();
    if saved == 0 {
        crate::spell::language::parse(cur_win.as_ref());
        // A SpellFileMissing autocommand can go to another window.
        cur_win = crate::value::window::host::curwin_live_mut().expect("live curwin");
        cur_win.write(win::SPELL, 1);
    }
    let has_language = cur_win
        .as_ref()
        .read_linked::<SynBlockTag>(win::SYNTAX)
        .is_some_and(|block| !block.read_cstr_bytes(synblock::SPELL_LANGUAGE).is_empty());
    if !has_language {
        crate::spell::characters::no_spell_error();
        cur_win.write(win::SPELL, saved);
        return 0;
    }
    let bytes = text.to_bytes();
    let mut position = 0usize;
    let mut capital_column = -1i32;
    let mut output = 0;
    lua.create_table(0, 0);
    {
        let checker = crate::spell::lookup::LineChecker::new(cur_win.as_ref());
        while position < bytes.len() {
            let rest = &text.to_bytes_with_nul()[position..];
            let checked = checker.check(rest, Some(&mut capital_column), false);
            if let Some(attribute) = checked.bad {
                lua.create_table(3, 0);
                lua.push_bytes(&rest[..checked.len]);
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
            position += checked.len;
            capital_column = capital_column.wrapping_sub(checked.len as i32);
        }
    }
    cur_win.write(win::SPELL, saved);
    1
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
        assert_eq!(spell_attr_name(reovim_base::hlf::HLF_COUNT), None);
    }
}
