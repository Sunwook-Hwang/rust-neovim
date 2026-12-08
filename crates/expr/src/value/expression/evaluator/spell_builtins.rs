//! Spelling builtin iteration and suggestion ownership use native spell lookup services.
use self::spell_builtins_funcs_retired::{curbuf, curwin};
use super::*;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr as cursor_text;
use core::ffi::CStr;

const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
const BUFFER: *const *mut u8 = curbuf.get().cast_const().cast();

/// `offsetof(win_T, w_p_spell)`.
const WIN_P_SPELL_OFFSET: usize = 1036;
/// `offsetof(win_T, w_set_curswant)`.
const WIN_SET_CURSWANT_OFFSET: usize = 152;
/// `offsetof(win_T, w_s)`.
const WIN_SPELL_STATE_OFFSET: usize = 16;
/// `offsetof(wininfo_T/synblock_T, b_p_spl)`.
const SPELL_LANG_OFFSET: usize = 1104;
/// `offsetof(buf_T, b_p_spl)` / spell language buffer check.
const BUF_SPELL_LANG_OFFSET: usize = 12368;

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

fn spell_option() -> *mut i32 {
    // SAFETY: `curwin` is live on the main thread and `WIN_P_SPELL_OFFSET` matches `win_T.w_p_spell`.
    unsafe { (*WINDOW).add(WIN_P_SPELL_OFFSET).cast() }
}

fn language() -> *const u8 {
    // SAFETY: `curwin` and its `w_s` spell state are live on the main thread.
    unsafe {
        let state = *(*WINDOW).add(WIN_SPELL_STATE_OFFSET).cast::<*mut u8>();
        *state.add(SPELL_LANG_OFFSET).cast::<*const u8>()
    }
}

pub(crate) fn reovim_f_soundfold(args: &mut [Value], ret: &mut Value) {
    ret.kind = STRING;
    // SAFETY: `args[0]` and `ret` are valid references on the editor main thread.
    unsafe {
        let mut buf = [0u8; 65];
        let p = crate::value::reovim_tv_get_string_buf_chk(&args[0], buf.as_mut_ptr());
        ret.data.string = funcs_retired::native::reovim_spell_soundfold_direct(if p.is_null() {
            crate::value::host::empty()
        } else {
            p
        });
    }
}

pub(crate) fn reovim_f_spellbadword(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let saved = *spell_option();
        if *spell_option() == 0 {
            funcs_retired::native::reovim_spell_language_parse_direct((*WINDOW).cast());
            *spell_option() = 1;
        }
        if *language() == 0 {
            (crate::value::typval_retired::reovim_value_message)(
                c"E756: Spell checking is not possible".as_ptr().cast(),
            );
            *spell_option() = saved;
            return;
        }
        let mut word = c"".as_ptr().cast::<u8>();
        let mut attr = HLF_COUNT;
        let mut len = 0;
        let mut argbuf = [0u8; 65];
        if let Some(arg0) = args.first() {
            if **(*BUFFER).add(BUF_SPELL_LANG_OFFSET).cast::<*const u8>() != 0 {
                let mut text =
                    crate::value::reovim_tv_get_string_buf_chk(arg0, argbuf.as_mut_ptr())
                        .cast_mut();
                let mut capital = -1;
                if !text.is_null() {
                    while *text != 0 {
                        len = funcs_retired::native::reovim_spell_lookup_check_direct(
                            (*WINDOW).cast(),
                            text,
                            &mut attr,
                            &mut capital,
                            false,
                        );
                        if attr != HLF_COUNT {
                            word = text;
                            break;
                        }
                        text = text.add(len);
                        capital -= len as i32;
                        len = 0;
                    }
                }
            }
        } else {
            len = funcs_retired::native::reovim_spell_navigation_move_direct(
                (*WINDOW).cast(),
                FORWARD,
                ALL_WORDS,
                true,
                &mut attr,
            );
            if len != 0 {
                word = cursor_text();
                *(*WINDOW).add(WIN_SET_CURSWANT_OFFSET).cast::<i32>() = 1;
            }
        }
        *spell_option() = saved;
        assert!(len <= i32::MAX as usize);
        crate::value::reovim_tv_list_alloc_ret(ret, 2);
        let list = ret.data.list;
        crate::value::reovim_tv_list_append_string(list, word, len as isize);
        let description =
            spell_attr_description(attr).map_or(ptr::null(), |s| s.as_ptr().cast::<u8>());
        crate::value::reovim_tv_list_append_string(list, description, -1);
    }
}

pub(crate) fn reovim_f_spellsuggest(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let mut ga = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        };
        let saved = *spell_option();
        if *spell_option() == 0 {
            funcs_retired::native::reovim_spell_language_parse_direct((*WINDOW).cast());
            *spell_option() = 1;
        }
        if *language() == 0 {
            (crate::value::typval_retired::reovim_value_message)(
                c"E756: Spell checking is not possible".as_ptr().cast(),
            );
            *spell_option() = saved;
            return;
        }
        let mut buf = [0u8; 65];
        let p = crate::value::reovim_tv_get_string_buf_chk(&args[0], buf.as_mut_ptr());
        let text = if p.is_null() {
            crate::value::host::empty().cast_mut()
        } else {
            p.cast_mut()
        };
        let mut capital = false;
        let mut call = true;
        let max = if let Some(arg1) = args.get(1) {
            let mut error = false;
            let max = crate::value::reovim_tv_get_number_chk(arg1, &mut error) as i32;
            if max <= 0 {
                call = false;
            } else if let Some(arg2) = args.get(2) {
                capital = crate::value::reovim_tv_get_number_chk(arg2, &mut error) != 0;
                if error {
                    call = false;
                }
            }
            max
        } else {
            25
        };
        if call {
            funcs_retired::native::spell_suggest_list(&mut ga, text, max, capital, false);
        }
        crate::value::reovim_tv_list_alloc_ret(ret, ga.len as isize);
        for i in 0..ga.len {
            crate::value::reovim_tv_list_append_allocated_string(
                ret.data.list,
                *ga.data.cast::<*mut u8>().add(i as usize),
            );
        }
        garray::reovim_ga_clear(&mut ga);
        *spell_option() = saved;
    }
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
