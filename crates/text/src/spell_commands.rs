//! Spell command entry points: 'mkspellmem' validation, :mkspell, the :spell* word commands
//! and reloading a spell file after it changed.
use crate::spell_affix as affix;
use crate::spell_builder as builder;
use crate::spell_files::SpellFile;
use crate::spell_language::{is_from, parse};
use crate::spell_models::Slang;
use crate::spell_wordlist as wordlist;
use crate::spell_wordtree::{compress_added, compress_inc, compress_start};
use crate::upcalls::{
    reovim_upcall_l3_free_wild as free_wild,
    reovim_upcall_l3_spell_command_arglist as reovim_spell_command_arglist,
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
};
use core::ptr;
use reovim_base::{
    live_state,
    typed_refs::{LiveExarg, exarg},
};

const CMD_SPELLWRONG: i32 = 427;
const CMD_SPELLRARE: i32 = 425;
const CMD_SPELLUNDO: i32 = 426;
const SPELL_ADD_GOOD: i32 = 0;
const SPELL_ADD_BAD: i32 = 1;
const SPELL_ADD_RARE: i32 = 2;

const OK: i32 = 1;
const FAIL: i32 = 0;
const SBLOCKSIZE: i32 = 16000;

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
    let uses_file = |slang: &Slang| is_from(slang, fname);
    let newest = SpellFile::find(uses_file);
    let mut next = newest;
    while let Some(file) = next {
        file.reload(fname);
        // SAFETY: main thread, no window is being drawn.
        unsafe { redraw_all_later(35) };
        next = file.find_older(uses_file);
    }
    // When a word was added to a new file, 'spelllang' needs to find it.
    if added_word && newest.is_none() {
        parse(live_state::current_window().expect("curwin is set"));
    }
}
/// `:spellgood`, `:spellwrong`, `:spellrare` and `:spellundo`.
pub fn ex_spell(command: LiveExarg<'_>) {
    let id = command.read(exarg::COMMAND_ID);
    let what = match id {
        CMD_SPELLWRONG => SPELL_ADD_BAD,
        CMD_SPELLRARE => SPELL_ADD_RARE,
        _ => SPELL_ADD_GOOD,
    };
    let index = if command.read(exarg::COMMAND_FORCE) != 0 {
        0
    } else {
        command.read(exarg::LAST_LINE)
    };
    let word = command.read_cstr_bytes(exarg::ARGUMENT);
    wordlist::add_word(word, what, index, id == CMD_SPELLUNDO);
}

/// `:mkspell[!] [-ascii] {outname} {inname} ...`
pub fn ex_mkspell(command: LiveExarg<'_>) {
    let argument = command.read_cstr_bytes(exarg::ARGUMENT);
    let (names, ascii) = match argument.strip_prefix(b"-ascii") {
        Some(rest) => {
            let blanks = rest.iter().take_while(|&&b| b == b' ' || b == b'\t');
            (&rest[blanks.count()..], true)
        }
        None => (argument, false),
    };
    // A copy: splitting the arguments writes into them.
    let mut names = [names, b"\0"].concat();
    let mut count = 0i32;
    let mut expanded: *mut *mut u8 = ptr::null_mut();
    // SAFETY: `names` is NUL-terminated and writable, and both out parameters are writable. The call
    // expands the names (e.g., $VIMRUNTIME) into `count` strings, which `free_wild` frees.
    unsafe {
        if !reovim_spell_command_arglist(names.as_mut_ptr(), &mut count, &mut expanded) {
            return;
        }
        let files: Vec<&core::ffi::CStr> = (0..count.max(0) as usize)
            .map(|i| core::ffi::CStr::from_ptr((*expanded.add(i)).cast()))
            .collect();
        let force = command.read(exarg::COMMAND_FORCE) != 0;
        builder::build(&files, ascii, force, false);
        free_wild(count, expanded);
    }
}

/// # Safety
/// Live `'mkspellmem'` option string is NUL-terminated.
pub unsafe extern "C" fn reovim_spell_command_check_msm() -> i32 {
    // SAFETY: reads process-lifetime `'mkspellmem'` option string and updates spell compression limits.
    unsafe {
        let Some(limits) = reovim_base::live_state::StringOption::MkSpellMem
            .with(|msm| parse_mkspellmem(msm.to_bytes()))
        else {
            return FAIL;
        };
        *compress_start.get() = limits.start;
        *compress_inc.get() = limits.incr;
        *compress_added.get() = limits.added;
        OK
    }
}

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
