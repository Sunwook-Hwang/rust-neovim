//! Spelling builtin iteration and suggestion ownership use native spell lookup services.
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_base::found_names::FoundNames;
use reovim_state::typed_refs::{SynBlockTag, buf, synblock, win};
use reovim_text::{spell_lookup, spell_navigation};

const HLF_COUNT: i32 = 76;
const HLF_SPB: i32 = 37;
const HLF_SPC: i32 = 38;
const HLF_SPR: i32 = 39;
const HLF_SPL: i32 = 40;
const FORWARD: i32 = 1;
const ALL_WORDS: i32 = 0;

/// Pure Safe Rust mapping from Neovim spell highlight attribute ID to `spellbadword()` type label.
#[inline]
pub(crate) fn spell_attr_description(attr: i32) -> Option<&'static CStr> {
    match attr {
        HLF_SPB => Some(c"bad"),
        HLF_SPR => Some(c"rare"),
        HLF_SPL => Some(c"local"),
        HLF_SPC => Some(c"caps"),
        _ => None,
    }
}

fn prepare_spell_window<'a>() -> Option<(reovim_base::typed_refs::LiveWindowMut<'a>, i32)> {
    let mut cw = crate::value::window::host::curwin_live_mut()?;
    let saved = cw.read(win::SPELL);
    if saved == 0 {
        crate::spell::language::parse(cw.as_ref());
        // A SpellFileMissing autocommand can go to another window.
        cw = crate::value::window::host::curwin_live_mut()?;
        cw.write(win::SPELL, 1);
    }
    let has_lang = cw
        .as_ref()
        .read_linked::<SynBlockTag>(win::SYNTAX)
        .is_some_and(|syn| !syn.read_cstr_bytes(synblock::SPELL_LANGUAGE).is_empty());
    if !has_lang {
        safe_tv::emit_error(c"E756: Spell checking is not possible");
        cw.write(win::SPELL, saved);
        return None;
    }
    Some((cw, saved))
}

pub fn reovim_f_soundfold(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    safe_tv::set_string_bytes(ret, &reovim_text::spell_phonetic::eval(text.to_bytes()));
}

pub fn reovim_f_spellbadword(args: &mut [Value], ret: &mut Value) {
    let Some((mut cw, saved)) = prepare_spell_window() else {
        return;
    };
    let mut attr = HLF_COUNT;
    let mut bad_word: &[u8] = b"";
    let mut argbuf = [0u8; 65];
    let mut nav_buf = Vec::new();
    if let Some(arg0) = args.first() {
        let buf_has_lang = crate::value::window::host::curbuf_live().is_some_and(|cb| {
            !cb.sub_ref(buf::SYNBLOCK)
                .read_cstr_bytes(synblock::SPELL_LANGUAGE)
                .is_empty()
        });
        if buf_has_lang && let Some(text) = safe_tv::get_string_buf(arg0, &mut argbuf) {
            let bytes = text.to_bytes();
            let mut offset = 0usize;
            let mut capital = -1;
            let checker = spell_lookup::LineChecker::new(cw.as_ref());
            while offset < bytes.len() {
                let rest = &text.to_bytes_with_nul()[offset..];
                let checked = checker.check(rest, Some(&mut capital), false);
                if let Some(kind) = checked.bad {
                    attr = kind;
                    bad_word = &bytes[offset..(offset + checked.len).min(bytes.len())];
                    break;
                }
                offset += checked.len;
                capital -= checked.len as i32;
            }
        }
    } else {
        let window = cw.as_ref().to_mut();
        let len = spell_navigation::move_to(window, FORWARD, ALL_WORDS, true, Some(&mut attr));
        if len != 0 {
            let cursor = cw.read(win::CURSOR);
            if let Some(buffer) = cw.as_ref().buffer() {
                // The word can go on in the next line, which is not given.
                crate::storage::memline::with_buf_line(buffer, cursor.line, |line| {
                    let rest = line.get(cursor.col as usize..).unwrap_or_default();
                    nav_buf.extend_from_slice(&rest[..len.min(rest.len())]);
                });
            }
            cw.write(win::SET_CURSWANT, 1);
            bad_word = &nav_buf;
        }
    }
    cw.write(win::SPELL, saved);
    if let Some(mut list) = ValueMut::from_value(ret).alloc_list(2) {
        list.append_bytes(bad_word);
        list.append_bytes(spell_attr_description(attr).map_or(b"", CStr::to_bytes));
    }
}

pub fn reovim_f_spellsuggest(args: &mut [Value], ret: &mut Value) {
    let Some((mut cw, saved)) = prepare_spell_window() else {
        return;
    };
    let mut buf = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    let mut capital = false;
    let mut call = true;
    let max = if let Some(arg1) = args.get(1) {
        let (n, _) = safe_tv::get_number_checked(arg1);
        let max = n as i32;
        if max <= 0 {
            call = false;
        } else if let Some(arg2) = args.get(2) {
            let (cap, error) = safe_tv::get_number_checked(arg2);
            capital = cap != 0;
            if error {
                call = false;
            }
        }
        max
    } else {
        25
    };
    let found = if call {
        crate::spell::suggest_drive::suggest_list_of(text, max, capital, false)
    } else {
        FoundNames::with_room(0)
    };
    if let Some(mut list) = ValueMut::from_value(ret).alloc_list(found.len() as isize) {
        for word in found.texts() {
            list.append_bytes(word);
        }
    }
    cw.write(win::SPELL, saved);
}

#[path = "spell_builtins_funcs_retired.rs"]
pub(crate) mod spell_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{HLF_COUNT, HLF_SPB, HLF_SPC, HLF_SPL, HLF_SPR, spell_attr_description};

    #[test]
    fn spell_attr_description_maps_known_highlights() {
        assert_eq!(spell_attr_description(HLF_SPB), Some(c"bad"));
        assert_eq!(spell_attr_description(HLF_SPR), Some(c"rare"));
        assert_eq!(spell_attr_description(HLF_SPL), Some(c"local"));
        assert_eq!(spell_attr_description(HLF_SPC), Some(c"caps"));
        assert_eq!(spell_attr_description(HLF_COUNT), None);
    }
}
