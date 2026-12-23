//! Spelling builtin iteration and suggestion ownership use native spell lookup services.
use super::*;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr as cursor_text;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_state::typed_refs::{SynBlockTag, buf, synblock, win};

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

pub(crate) fn reovim_f_soundfold(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    // SAFETY: `text` is a valid NUL-terminated `CStr`; `reovim_spell_soundfold_direct` returns an owned NUL-terminated string.
    let folded =
        unsafe { funcs_retired::native::reovim_spell_soundfold_direct(text.as_ptr().cast()) };
    ValueMut::from_value(ret).set_owned_string(folded);
}

pub(crate) fn reovim_f_spellbadword(args: &mut [Value], ret: &mut Value) {
    let Some((mut cw, saved)) = prepare_spell_window() else {
        return;
    };
    let mut attr = HLF_COUNT;
    let mut bad_word: &[u8] = b"";
    let mut argbuf = [0u8; 65];
    let mut nav_buf = Vec::new();
    if let Some(arg0) = args.first() {
        let buf_has_lang = crate::value::window::host::curbuf_live().is_some_and(|cb| {
            !cb.sub_ref::<SynBlockTag, _>(buf::SYNBLOCK)
                .read_cstr_bytes(synblock::SPELL_LANGUAGE)
                .is_empty()
        });
        if buf_has_lang && let Some(text) = safe_tv::get_string_buf(arg0, &mut argbuf) {
            let bytes = text.to_bytes();
            let mut offset = 0usize;
            let mut capital = -1;
            while offset < bytes.len() {
                // SAFETY: `cw` is live and `bytes[offset..]` is a NUL-terminated suffix of `text`.
                let len = unsafe {
                    funcs_retired::native::reovim_spell_lookup_check_direct(
                        cw.as_ptr(),
                        bytes[offset..].as_ptr().cast_mut(),
                        &mut attr,
                        &mut capital,
                        false,
                    )
                };
                if attr != HLF_COUNT {
                    bad_word = &bytes[offset..offset + len.min(bytes.len() - offset)];
                    break;
                }
                offset += len;
                capital -= len as i32;
            }
        }
    } else {
        // SAFETY: `cw` is live on the main thread; `cursor_text()` points into the current line when `len != 0`.
        let len = unsafe {
            let len = funcs_retired::native::reovim_spell_navigation_move_direct(
                cw.as_ptr(),
                FORWARD,
                ALL_WORDS,
                true,
                &mut attr,
            );
            if len != 0 {
                let ptr = cursor_text();
                nav_buf.extend_from_slice(core::slice::from_raw_parts(ptr, len));
            }
            len
        };
        if len != 0 {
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

pub(crate) fn reovim_f_spellsuggest(args: &mut [Value], ret: &mut Value) {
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
    let mut ga = GArray {
        len: 0,
        maxlen: 0,
        itemsize: 0,
        growsize: 0,
        data: ptr::null_mut(),
    };
    // SAFETY: `text` is a valid NUL-terminated `CStr`; `ga` receives owned string pointers transferred to `ret` list.
    unsafe {
        if call {
            funcs_retired::native::spell_suggest_list(
                &mut ga,
                text.as_ptr().cast_mut().cast(),
                max,
                capital,
                false,
            );
        }
        if let Some(mut list) = ValueMut::from_value(ret).alloc_list(ga.len as isize) {
            let items = if ga.len <= 0 || ga.data.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(ga.data.cast::<*mut u8>(), ga.len as usize)
            };
            for &item in items {
                crate::value::reovim_tv_list_append_allocated_string(list.as_ptr(), item);
            }
        }
        garray::reovim_ga_clear(&mut ga);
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
