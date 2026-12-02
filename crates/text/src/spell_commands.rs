//! Spell command entry points: 'mkspellmem' validation, :mkspell, the :spell* word commands
//! and reloading a spell file after it changed.
use crate::spell_affix::{self as affix, strlen};
use crate::spell_builder as builder;
use crate::spell_dictionary::{self as dictionary, first_lang};
use crate::spell_file_read as file_read;
use crate::spell_wordlist as wordlist;
use crate::spell_wordtree::{compress_added, compress_inc, compress_start};
use crate::upcalls::{
    reovim_upcall_l3_curwin_ptr as curwin_ptr, reovim_upcall_l3_free_wild as free_wild,
    reovim_upcall_l3_p_msm_ptr as p_msm_ptr, reovim_upcall_l3_redraw_all_later as redraw_all_later,
    reovim_upcall_l3_spell_command_arglist as reovim_spell_command_arglist,
    reovim_upcall_l3_spell_language_parse_direct as reovim_spell_language_parse_direct,
    reovim_upcall_l3_spell_language_same_file as same_file,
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

/// Check the 'mkspellmem' value "start,increment,added" and store its three limits.
unsafe fn check_msm() -> i32 {
    unsafe {
        let mut p = *p_msm_ptr();
        // start value: number of blocks, given in Kbyte
        if !(*p).is_ascii_digit() {
            return FAIL;
        }
        let start = affix::getdigits_int(&mut p).wrapping_mul(10) / (SBLOCKSIZE / 102);
        if *p != b',' {
            return FAIL;
        }
        p = p.add(1);
        // increment: number of blocks, given in Kbyte
        if !(*p).is_ascii_digit() {
            return FAIL;
        }
        let incr = affix::getdigits_int(&mut p).wrapping_mul(102) / (SBLOCKSIZE / 10);
        if *p != b',' {
            return FAIL;
        }
        p = p.add(1);
        // added: number of words, given in thousands
        if !(*p).is_ascii_digit() {
            return FAIL;
        }
        let added = affix::getdigits_int(&mut p).wrapping_mul(1024);
        if *p != 0 {
            return FAIL;
        }
        if start == 0 || incr == 0 || added == 0 || incr > start {
            return FAIL;
        }
        compress_start = start;
        compress_inc = incr;
        compress_added = added;
        OK
    }
}
/// Reload every loaded language that uses the spell file `fname`.
pub unsafe fn reload_one(fname: *const u8, added_word: bool) {
    unsafe {
        let mut didit = false;
        let mut slang = first_lang;
        while !slang.is_null() {
            if same_file(fname, (*slang).sl_fname) {
                dictionary::reovim_spell_dictionary_clear(slang);
                if file_read::reovim_spell_file_load(
                    fname.cast_mut(),
                    ptr::null_mut(),
                    slang,
                    false,
                )
                .is_null()
                {
                    // reloading failed, clear the language
                    dictionary::reovim_spell_dictionary_clear(slang);
                }
                redraw_all_later(35);
                didit = true;
            }
            slang = (*slang).sl_next;
        }
        // When a word was added to a new file, 'spelllang' needs to find it.
        if added_word && !didit {
            reovim_spell_language_parse_direct(*curwin_ptr());
        }
    }
}
unsafe fn ex_spell(eap: *mut c_void) {
    unsafe {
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
        wordlist::reovim_spell_wordlist_add(
            arg,
            strlen(arg) as i32,
            what,
            idx,
            cmd == CMD_SPELLUNDO,
        );
    }
}
unsafe fn ex_mkspell(eap: *mut c_void) {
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
        builder::reovim_spell_build(fcount, fnames, ascii, forceit, false);
        free_wild(fcount, fnames);
    }
}

/// # Safety
/// Live `'mkspellmem'` option string is NUL-terminated.
pub unsafe extern "C" fn reovim_spell_command_check_msm() -> i32 {
    unsafe { check_msm() }
}
/// # Safety
/// `fname` is a NUL-terminated file name.
pub unsafe extern "C-unwind" fn reovim_spell_command_reload_one(
    fname: *const u8,
    added_word: bool,
) {
    unsafe { reload_one(fname, added_word) }
}
/// # Safety
/// `eap` is a live `exarg_T`.
pub unsafe extern "C-unwind" fn reovim_spell_command_ex_spell(eap: *mut c_void) {
    unsafe { ex_spell(eap) }
}
/// # Safety
/// `eap` is a live `exarg_T`.
pub unsafe extern "C-unwind" fn reovim_spell_command_ex_mkspell(eap: *mut c_void) {
    unsafe { ex_mkspell(eap) }
}
