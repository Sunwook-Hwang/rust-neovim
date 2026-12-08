//! Spell command entry points: 'mkspellmem' validation, :mkspell, the :spell* word commands
//! and reloading a spell file after it changed.
use crate::spell_affix as affix;
use crate::spell_builder as builder;
use crate::spell_dictionary as dictionary;
use crate::spell_file_read as file_read;
use crate::spell_language::{reovim_spell_language_parse_direct, same_file};
use crate::spell_wordlist as wordlist;
use crate::spell_wordtree::{compress_added, compress_inc, compress_start};
use crate::upcalls::{
    reovim_upcall_l3_free_wild as free_wild,
    reovim_upcall_l3_spell_command_arglist as reovim_spell_command_arglist,
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
};
use core::{ffi::c_void, ptr};

const CMD_SPELLWRONG: i32 = 427;
const CMD_SPELLRARE: i32 = 425;
const CMD_SPELLUNDO: i32 = 426;
const SPELL_ADD_GOOD: i32 = 0;
const SPELL_ADD_BAD: i32 = 1;
const SPELL_ADD_RARE: i32 = 2;

const OK: i32 = 1;
const FAIL: i32 = 0;
const SBLOCKSIZE: i32 = 16000;

const OFF_EA_ARG: usize = 0;
const OFF_EA_CMDIDX: usize = 64;
const OFF_EA_FORCEIT: usize = 76;
const OFF_EA_LINE2: usize = 88;

/// Pure Safe Rust parsed limits for the `'mkspellmem'` option (`start,increment,added`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MkspellMemLimits {
    pub start: i32,
    pub incr: i32,
    pub added: i32,
}

/// Pure Safe Rust parser and validator for `'mkspellmem'` (`"start,increment,added"`).
pub fn parse_mkspellmem(input: &[u8]) -> Option<MkspellMemLimits> {
    if !input.first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let (start_kb, used1) = affix::parse_signed_digits(input);
    let start = start_kb.wrapping_mul(10) / (SBLOCKSIZE / 102);
    let rest = input.get(used1..)?;
    if rest.first() != Some(&b',') {
        return None;
    }
    let rest = &rest[1..];
    if !rest.first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let (incr_kb, used2) = affix::parse_signed_digits(rest);
    let incr = incr_kb.wrapping_mul(102) / (SBLOCKSIZE / 10);
    let rest = rest.get(used2..)?;
    if rest.first() != Some(&b',') {
        return None;
    }
    let rest = &rest[1..];
    if !rest.first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let (added_k, used3) = affix::parse_signed_digits(rest);
    let added = added_k.wrapping_mul(1024);
    if used3 != rest.len() {
        return None;
    }
    if start == 0 || incr == 0 || added == 0 || incr > start {
        return None;
    }
    Some(MkspellMemLimits { start, incr, added })
}
/// Reload every loaded language that uses the spell file `fname`.
pub fn reload_one(fname: &core::ffi::CStr, added_word: bool) {
    let mut didit = false;
    let mut slang = dictionary::first_lang_get();
    // SAFETY: Walks live `first_lang` chain and reloads matching `.spl` files on the main thread.
    unsafe {
        while !slang.is_null() {
            if same_file(fname.as_ptr().cast(), (*slang).fname_ptr()) {
                dictionary::clear(&mut *slang);
                if file_read::reovim_spell_file_load(
                    fname.as_ptr().cast_mut().cast(),
                    ptr::null_mut(),
                    slang,
                    false,
                )
                .is_null()
                {
                    // reloading failed, clear the language
                    dictionary::clear(&mut *slang);
                }
                redraw_all_later(35);
                didit = true;
            }
            slang = (*slang).sl_next;
        }
        // When a word was added to a new file, 'spelllang' needs to find it.
        if added_word && !didit {
            reovim_spell_language_parse_direct(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
            );
        }
    }
}
pub unsafe fn ex_spell(eap: *mut c_void) {
    // SAFETY: Caller passes a live `exarg_T` pointer with NUL-terminated `arg`.
    let (word, what, idx, undo) = unsafe {
        let field = |offset: usize| *eap.cast::<u8>().add(offset).cast::<i32>();
        let arg = *eap.cast::<u8>().add(OFF_EA_ARG).cast::<*mut u8>();
        let cmd = field(OFF_EA_CMDIDX);
        let what = if cmd == CMD_SPELLWRONG {
            SPELL_ADD_BAD
        } else if cmd == CMD_SPELLRARE {
            SPELL_ADD_RARE
        } else {
            SPELL_ADD_GOOD
        };
        let idx = if field(OFF_EA_FORCEIT) != 0 {
            0
        } else {
            field(OFF_EA_LINE2)
        };
        let word = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        (word, what, idx, cmd == CMD_SPELLUNDO)
    };
    wordlist::add_word(word, what, idx, undo);
}
pub unsafe fn ex_mkspell(eap: *mut c_void) {
    // SAFETY: Caller passes a live `exarg_T` pointer with NUL-terminated `arg`.
    unsafe {
        let mut arg = *eap.cast::<u8>().add(OFF_EA_ARG).cast::<*mut u8>();
        let mut ascii = false;
        if b"-ascii".iter().enumerate().all(|(i, c)| *arg.add(i) == *c) {
            ascii = true;
            arg = arg.add(6);
            while *arg == b' ' || *arg == b'\t' {
                arg = arg.add(1);
            }
        }
        // Expand all the remaining arguments (e.g., $VIMRUNTIME).
        let mut fcount = 0i32;
        let mut fnames: *mut *mut u8 = ptr::null_mut();
        if !reovim_spell_command_arglist(arg, &mut fcount, &mut fnames) {
            return;
        }
        let forceit = *eap.cast::<u8>().add(OFF_EA_FORCEIT).cast::<i32>() != 0;
        let fname_cstrs: Vec<&core::ffi::CStr> = (0..fcount.max(0) as usize)
            .map(|i| core::ffi::CStr::from_ptr((*fnames.add(i)).cast()))
            .collect();
        builder::build(&fname_cstrs, ascii, forceit, false);
        free_wild(fcount, fnames);
    }
}

/// # Safety
/// Live `'mkspellmem'` option string is NUL-terminated.
pub unsafe extern "C" fn reovim_spell_command_check_msm() -> i32 {
    // SAFETY: reads process-lifetime `'mkspellmem'` option string and updates spell compression limits.
    unsafe {
        let input = core::ffi::CStr::from_ptr(
            (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(28).cast::<*mut u8>()).cast(),
        )
        .to_bytes();
        let Some(limits) = parse_mkspellmem(input) else {
            return FAIL;
        };
        *compress_start.get() = limits.start;
        *compress_inc.get() = limits.incr;
        *compress_added.get() = limits.added;
        OK
    }
}
/// # Safety
/// `eap` is a live `exarg_T`.
pub use ex_mkspell as reovim_spell_command_ex_mkspell;
/// # Safety
/// `eap` is a live `exarg_T`.
pub use ex_spell as reovim_spell_command_ex_spell;

#[cfg(test)]
mod spell_commands_safe_tests {
    use super::{MkspellMemLimits, parse_mkspellmem};

    #[test]
    fn parse_mkspellmem_validates_default_and_invalid_values() {
        assert_eq!(
            parse_mkspellmem(b"460000,2000,500"),
            Some(MkspellMemLimits {
                start: 460000 * 10 / (super::SBLOCKSIZE / 102),
                incr: 2000 * 102 / (super::SBLOCKSIZE / 10),
                added: 500 * 1024,
            })
        );
        assert_eq!(parse_mkspellmem(b""), None);
        assert_eq!(parse_mkspellmem(b"abc,2000,500"), None);
        assert_eq!(parse_mkspellmem(b"460000,2000"), None);
        assert_eq!(parse_mkspellmem(b"460000,2000,500,1"), None);
        assert_eq!(parse_mkspellmem(b"0,2000,500"), None);
        assert_eq!(parse_mkspellmem(b"100,200000,500"), None);
    }
}
