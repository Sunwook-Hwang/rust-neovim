//! Spell command entry points: 'mkspellmem' validation, :mkspell, the :spell* word commands
//! and reloading a spell file after it changed.
use super::affix::{AffixHost, strlen};
use super::models::Slang;
use core::{ffi::c_void, ptr};

const OK: i32 = 1;
const FAIL: i32 = 0;
const SBLOCKSIZE: i32 = 16000;

#[repr(C)]
pub struct CommandHost {
    pub affix: *const AffixHost,
    pub msm: *const *mut u8,
    pub compress_start: *mut i32,
    pub compress_inc: *mut i32,
    pub compress_added: *mut i32,
    pub first_lang: *const *mut Slang,
    pub same_file: unsafe extern "C" fn(*const u8, *const u8) -> bool,
    pub slang_clear: unsafe extern "C" fn(*mut Slang),
    pub load_into: unsafe extern "C-unwind" fn(*const u8, *mut Slang) -> bool,
    pub redraw: unsafe extern "C" fn(),
    pub parse_spelllang: unsafe extern "C-unwind" fn(),
    pub add_word: unsafe extern "C-unwind" fn(*mut u8, i32, i32, i32, bool),
    pub arglist: unsafe extern "C-unwind" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> bool,
    pub mkspell: unsafe extern "C-unwind" fn(i32, *mut *mut u8, bool, bool),
    pub free_wild: unsafe extern "C" fn(i32, *mut *mut u8),
    pub cmd_wrong: i32,
    pub cmd_rare: i32,
    pub cmd_undo: i32,
    pub add_good: i32,
    pub add_bad: i32,
    pub add_rare: i32,
    pub arg: usize,
    pub cmdidx: usize,
    pub forceit: usize,
    pub line2: usize,
}
/// Check the 'mkspellmem' value "start,increment,added" and store its three limits.
unsafe fn check_msm(h: &CommandHost) -> i32 {
    unsafe {
        let digits = (*h.affix).digits;
        let mut p = *h.msm;
        // start value: number of blocks, given in Kbyte
        if !(*p).is_ascii_digit() {
            return FAIL;
        }
        let start = digits(&mut p).wrapping_mul(10) / (SBLOCKSIZE / 102);
        if *p != b',' {
            return FAIL;
        }
        p = p.add(1);
        // increment: number of blocks, given in Kbyte
        if !(*p).is_ascii_digit() {
            return FAIL;
        }
        let incr = digits(&mut p).wrapping_mul(102) / (SBLOCKSIZE / 10);
        if *p != b',' {
            return FAIL;
        }
        p = p.add(1);
        // added: number of words, given in thousands
        if !(*p).is_ascii_digit() {
            return FAIL;
        }
        let added = digits(&mut p).wrapping_mul(1024);
        if *p != 0 {
            return FAIL;
        }
        if start == 0 || incr == 0 || added == 0 || incr > start {
            return FAIL;
        }
        *h.compress_start = start;
        *h.compress_inc = incr;
        *h.compress_added = added;
        OK
    }
}
/// Reload every loaded language that uses the spell file `fname`.
pub(super) unsafe fn reload_one(h: &CommandHost, fname: *const u8, added_word: bool) {
    unsafe {
        let mut didit = false;
        let mut slang = *h.first_lang;
        while !slang.is_null() {
            if (h.same_file)(fname, (*slang).sl_fname) {
                (h.slang_clear)(slang);
                if !(h.load_into)(fname, slang) {
                    // reloading failed, clear the language
                    (h.slang_clear)(slang);
                }
                (h.redraw)();
                didit = true;
            }
            slang = (*slang).sl_next;
        }
        // When a word was added to a new file, 'spelllang' needs to find it.
        if added_word && !didit {
            (h.parse_spelllang)();
        }
    }
}
unsafe fn ex_spell(h: &CommandHost, eap: *mut c_void) {
    unsafe {
        let field = |offset: usize| *eap.cast::<u8>().add(offset).cast::<i32>();
        let arg = *eap.cast::<u8>().add(h.arg).cast::<*mut u8>();
        let cmd = field(h.cmdidx);
        let what = if cmd == h.cmd_wrong {
            h.add_bad
        } else if cmd == h.cmd_rare {
            h.add_rare
        } else {
            h.add_good
        };
        let idx = if field(h.forceit) != 0 {
            0
        } else {
            field(h.line2)
        };
        (h.add_word)(arg, strlen(arg) as i32, what, idx, cmd == h.cmd_undo);
    }
}
unsafe fn ex_mkspell(h: &CommandHost, eap: *mut c_void) {
    unsafe {
        let mut arg = *eap.cast::<u8>().add(h.arg).cast::<*mut u8>();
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
        if !(h.arglist)(arg, &mut fcount, &mut fnames) {
            return;
        }
        let forceit = *eap.cast::<u8>().add(h.forceit).cast::<i32>() != 0;
        (h.mkspell)(fcount, fnames, ascii, forceit);
        (h.free_wild)(fcount, fnames);
    }
}

/// # Safety
/// Host is the Native spell command Host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_command_check_msm(host: *const CommandHost) -> i32 {
    unsafe { check_msm(&*host) }
}
/// # Safety
/// `fname` is a NUL-terminated file name.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_command_reload_one(
    fname: *const u8,
    added_word: bool,
    host: *const CommandHost,
) {
    unsafe { reload_one(&*host, fname, added_word) }
}
/// # Safety
/// `eap` is a live `exarg_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_command_ex_spell(
    eap: *mut c_void,
    host: *const CommandHost,
) {
    unsafe { ex_spell(&*host, eap) }
}
/// # Safety
/// `eap` is a live `exarg_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_command_ex_mkspell(
    eap: *mut c_void,
    host: *const CommandHost,
) {
    unsafe { ex_mkspell(&*host, eap) }
}
