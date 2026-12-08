//! Language loading/options preserve SpellFileMissing and live buffer/window boundaries.
#[cfg(not(unix))]
use crate::upcalls::reovim_upcall_l3_same_file_nonunix as same_file_nonunix;
use crate::{
    regex_types::Prog,
    spell_characters::{self as characters, OFF_B_CJK, OFF_B_LANGP, OFF_B_P_SPL, OFF_W_P_SPELL},
    spell_dictionary::{self as dictionary, OFF_W_NEXT},
    spell_file_read,
    spell_models::{Language, Slang},
    upcalls::{
        reovim_upcall_ev_ac_apply_autocmds as apply_autocmds, reovim_upcall_l2_undo_global_ptr,
        reovim_upcall_l2s_set_bufref as bufref_init,
        reovim_upcall_l3_bufref_and_win_valid as bufref_and_win_valid,
        reovim_upcall_l3_expand_env as expand_env,
        reovim_upcall_l3_regex_free_program as regex_free_program,
        reovim_upcall_l3_vim_regcomp as vim_regcomp,
        reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
        reovim_upcall_l4e_do_in_runtimepath as do_in_runtimepath,
        reovim_upcall_l6s_redraw_later as redraw_later,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use reovim_base::paths::path_tail_cstr as path_tail;
use reovim_base::text::copy_option_part_cstr as copy_option_part;
use reovim_base::upcalls::path_fnamecmp as fnamecmp;
use reovim_base::{
    allocation::{self, xfree, xmalloc},
    garray::{self, GArray},
    text,
};

const UPD_NOT_VALID: i32 = 40;

#[allow(non_upper_case_globals)]
static reovim_spell_language_recursive: AtomicBool = AtomicBool::new(false);

struct LanguageRecursionGuard<'a>(&'a AtomicBool);

impl<'a> LanguageRecursionGuard<'a> {
    fn try_enter(flag: &'a AtomicBool) -> Option<Self> {
        if flag.swap(true, Ordering::Relaxed) {
            None
        } else {
            Some(Self(flag))
        }
    }
}

impl Drop for LanguageRecursionGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

pub const OFF_W_BUFFER: usize = 8;
const OFF_B_LOCKED: usize = 144;
const OFF_B_FNAME: usize = 176;
pub const OFF_B_P_SPF: usize = 1096;
const OFF_B_P_SPC: usize = 1080;
const OFF_B_CAP_PROG: usize = 1088;

#[repr(C)]
struct BufRefRaw {
    buffer: *mut c_void,
    number: i32,
    free_count: i32,
}

#[repr(C)]
pub struct LoadState {
    pub sl_lang: [u8; 255],
    pub sl_slang: *mut Slang,
    pub sl_nobreak: i32,
}

use crate::spell_characters::syntax;
use crate::spell_dictionary::field;
use crate::spell_output::buffer as current_buffer;
/// Equivalent to `path_full_compare(a, b, false, true) == kEqualFiles`.
///
/// # Safety
/// Caller guarantees `a` and `b` are either null or NUL-terminated paths.
pub unsafe fn same_file(a: *const u8, b: *const u8) -> bool {
    // SAFETY: caller guarantees valid NUL-terminated path strings when non-null.
    unsafe {
        if a.is_null() || b.is_null() {
            return false;
        }
        let mut expanded = [0u8; 4096];
        expand_env(a, expanded.as_mut_ptr(), 4096);
        #[cfg(unix)]
        {
            use core::ffi::CStr;
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            use std::os::unix::fs::MetadataExt;
            let pa = OsStr::from_bytes(CStr::from_ptr(expanded.as_ptr().cast()).to_bytes());
            let pb = OsStr::from_bytes(CStr::from_ptr(b.cast()).to_bytes());
            match (std::fs::metadata(pa), std::fs::metadata(pb)) {
                (Ok(ma), Ok(mb)) => ma.dev() == mb.dev() && ma.ino() == mb.ino(),
                _ => false,
            }
        }
        #[cfg(not(unix))]
        {
            same_file_nonunix(expanded.as_ptr(), b)
        }
    }
}
// snprintf's fixed literal/%s output, preserving raw bytes and capacity-1 truncation.
/// # Safety
/// Caller guarantees `out` has `capacity >= 1` bytes and each entry in `parts` is NUL-terminated.
pub unsafe fn join(out: *mut u8, capacity: usize, parts: &[*const u8]) {
    unsafe {
        let mut used = 0;
        for p in parts {
            let n = text::length(*p).min(capacity - 1 - used);
            ptr::copy_nonoverlapping(*p, out.add(used), n);
            used += n;
        }
        *out.add(used) = 0;
    }
}
unsafe fn callback(count: i32, names: *mut *mut u8, all: bool, state: *mut LoadState) -> bool {
    unsafe {
        for i in 0..count {
            let lang = spell_file_read::reovim_spell_file_load(
                *names.add(i as usize),
                (*state).sl_lang.as_mut_ptr(),
                ptr::null_mut(),
                false,
            );
            if lang.is_null() {
                continue;
            }
            if (*state).sl_nobreak != 0 && (*lang).sl_add {
                (*lang).sl_nobreak = true;
            } else if (*lang).sl_nobreak {
                (*state).sl_nobreak = 1;
            }
            (*state).sl_slang = lang;
            if !all {
                break;
            }
        }
        count > 0
    }
}
unsafe extern "C" fn runtime_callback(
    count: i32,
    names: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    unsafe { callback(count, names, all, cookie.cast::<LoadState>()) }
}
unsafe fn load(lang: *mut u8) {
    unsafe {
        let mut filename = [0u8; 85];
        let file = filename.as_mut_ptr();
        let mut state: LoadState = mem::zeroed();
        ptr::copy_nonoverlapping(lang, state.sl_lang.as_mut_ptr(), text::length(lang) + 1);
        *field::<i32>(current_buffer(), OFF_B_LOCKED) += 1;
        let mut result = 0;
        for round in 1..=2 {
            join(
                file,
                80,
                &[
                    c"spell/".as_ptr().cast(),
                    lang,
                    c".".as_ptr().cast(),
                    characters::encoding(),
                    c".spl".as_ptr().cast(),
                ],
            );
            result = do_in_runtimepath(
                file,
                0,
                runtime_callback,
                (&mut state as *mut LoadState).cast(),
            );
            if result == 0 && state.sl_lang[0] != 0 {
                join(
                    file,
                    80,
                    &[
                        c"spell/".as_ptr().cast(),
                        lang,
                        c".ascii.spl".as_ptr().cast(),
                    ],
                );
                result = do_in_runtimepath(
                    file,
                    0,
                    runtime_callback,
                    (&mut state as *mut LoadState).cast(),
                );
                if result == 0
                    && state.sl_lang[0] != 0
                    && round == 1
                    && apply_autocmds(
                        106,
                        lang,
                        *field(current_buffer(), OFF_B_FNAME),
                        false,
                        current_buffer(),
                    )
                {
                    continue;
                }
                break;
            }
            break;
        }
        if result == 0 {
            if *reovim_upcall_l2_undo_global_ptr(17).cast::<i32>() != 0 {
                let mut command = [0u8; 512];
                join(
                    command.as_mut_ptr(),
                    512,
                    &[
                        c"autocmd VimEnter * call v:lua.require'nvim.spellfile'.get('"
                            .as_ptr()
                            .cast(),
                        lang,
                        c"')|set spell".as_ptr().cast(),
                    ],
                );
                do_cmdline_cmd(command.as_ptr());
            } else {
                let enc = characters::encoding();
                crate::spell_affix::smsg_fmt(
                    0,
                    c"Warning: Cannot find word list \"%s.%s.spl\" or \"%s.ascii.spl\""
                        .as_ptr()
                        .cast(),
                    &[
                        crate::spell_affix::FormatArg::Str(lang),
                        crate::spell_affix::FormatArg::Str(enc),
                        crate::spell_affix::FormatArg::Str(lang),
                    ],
                );
            }
        } else if !state.sl_slang.is_null() {
            let end = text::length(file);
            ptr::copy_nonoverlapping(c"add.spl".as_ptr().cast::<u8>(), file.add(end - 3), 8);
            do_in_runtimepath(
                file,
                1,
                runtime_callback,
                (&mut state as *mut LoadState).cast(),
            );
        }
        *field::<i32>(current_buffer(), OFF_B_LOCKED) -= 1;
    }
}
unsafe fn part(input: *mut *mut u8, out: *mut u8, capacity: usize) -> usize {
    // SAFETY: caller guarantees valid `input`, writable `out[..capacity]`.
    unsafe { copy_option_part(input, out, capacity, c",".as_ptr().cast_mut().cast()) }
}
unsafe fn append(array: *mut GArray, lang: *mut Slang, region: i32, explicit: bool) {
    // SAFETY: caller guarantees `array` is a valid `GArray` of `Language`.
    unsafe {
        garray::reovim_ga_grow(array, 1);
        let p = (*array).data.cast::<Language>().add((*array).len as usize);
        (*array).len += 1;
        (*p).lp_slang = lang;
        (*p).lp_region = region;
        if explicit {
            (*p).lp_sallang = ptr::null_mut();
            (*p).lp_replang = ptr::null_mut();
        }
    }
}
pub unsafe fn parse(w: *mut c_void) -> *mut u8 {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe {
        let mut reference: BufRefRaw = mem::zeroed();
        bufref_init((&raw mut reference).cast(), *field(w, OFF_W_BUFFER));
        let Some(_recursion_guard) =
            LanguageRecursionGuard::try_enter(&reovim_spell_language_recursive)
        else {
            return ptr::null_mut();
        };
        let mut array: GArray = mem::zeroed();
        garray::reovim_ga_init(&mut array, mem::size_of::<Language>() as i32, 2);
        dictionary::reovim_spell_dictionary_midword_clear(w);
        let copy = allocation::reovim_xstrdup(*field(syntax(w), OFF_B_P_SPL));
        *field::<i32>(syntax(w), OFF_B_CJK) = 0;
        let mut names = [0u8; 255];
        let name = names.as_mut_ptr();
        let mut region_bytes = [0u8; 3];
        let region_copy = region_bytes.as_mut_ptr();
        let mut filename = [0u8; 4096];
        let file = filename.as_mut_ptr();
        let mut use_region: *mut u8 = ptr::null_mut();
        let mut dont_use_region = false;
        let mut nobreak = false;
        let result = 'parse: {
            let mut source = copy;
            while *source != 0 {
                let len = part(&mut source, name, 254);
                let mut region: *mut u8 = ptr::null_mut();
                if !characters::reovim_spell_valid_language(name) {
                    continue;
                }
                if crate::spell_suggest_drive::bytes(name) == b"cjk" {
                    *field::<i32>(syntax(w), OFF_B_CJK) = 1;
                    continue;
                }
                let filename = len > 4 && fnamecmp(name.add(len - 4), c".spl".as_ptr().cast()) == 0;
                if filename {
                    let tail = path_tail(name);
                    let tail_bytes = CStr::from_ptr(tail.cast()).to_bytes();
                    if let Some((pos, reg)) = find_spl_filename_region(tail_bytes) {
                        let p = tail.add(pos);
                        ptr::copy_nonoverlapping(reg.as_ptr(), region_copy, 2);
                        *region_copy.add(2) = 0;
                        ptr::copy(p.add(3), p, len - p.offset_from(name) as usize - 2);
                        region = region_copy;
                    } else {
                        dont_use_region = true;
                    }
                } else if len > 3 && *name.add(len - 3) == 95 {
                    region = name.add(len - 2);
                    *name.add(len - 3) = 0;
                } else {
                    dont_use_region = true;
                }
                let mut language = dictionary::first_lang_get();
                while !language.is_null() {
                    let matched = if filename {
                        same_file(name, (*language).sl_fname)
                    } else {
                        crate::spell_output::case_equal(
                            name,
                            (*language).sl_name,
                            i32::MAX as usize,
                        )
                    };
                    if matched {
                        break;
                    }
                    language = (*language).sl_next;
                }
                if !region.is_null() {
                    if !use_region.is_null()
                        && crate::spell_suggest_drive::bytes(region)
                            != crate::spell_suggest_drive::bytes(use_region)
                    {
                        dont_use_region = true;
                    }
                    use_region = region;
                }
                if language.is_null() {
                    if filename {
                        spell_file_read::reovim_spell_file_load(name, name, ptr::null_mut(), false);
                    } else {
                        load(name);
                        if !bufref_and_win_valid((&raw mut reference).cast(), w) {
                            break 'parse c"E797: SpellFileMissing autocommand deleted buffer"
                                .as_ptr()
                                .cast_mut()
                                .cast();
                        }
                    }
                }
                language = dictionary::first_lang_get();
                while !language.is_null() {
                    let matched = if filename {
                        same_file(name, (*language).sl_fname)
                    } else {
                        crate::spell_output::case_equal(
                            name,
                            (*language).sl_name,
                            i32::MAX as usize,
                        )
                    };
                    if matched {
                        let mut mask = 255;
                        if !filename && !region.is_null() {
                            let found = dictionary::reovim_spell_dictionary_region(
                                (*language).sl_regions.as_ptr(),
                                region,
                            );
                            if found == 255 {
                                if (*language).sl_add {
                                    if (*language).sl_regions[0] != 0 {
                                        mask = 0;
                                    }
                                } else {
                                    crate::spell_affix::smsg_fmt(
                                        0,
                                        c"Warning: region %s not supported".as_ptr().cast(),
                                        &[crate::spell_affix::FormatArg::Str(region)],
                                    );
                                }
                            } else {
                                mask = 1 << found;
                            }
                        }
                        if mask != 0 {
                            append(&mut array, language, mask, false);
                            dictionary::reovim_spell_dictionary_midword(language, w);
                            if (*language).sl_nobreak {
                                nobreak = true;
                            }
                        }
                    }
                    language = (*language).sl_next;
                }
            }
            // The source is *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>()'s spellfile, deliberately distinct from wp in Native.
            let mut spellfile = *field::<*mut u8>(
                syntax(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>(),
                ),
                OFF_B_P_SPF,
            );
            let mut round = 0;
            while round == 0 || *spellfile != 0 {
                let current_round = round;
                round += 1;
                if current_round == 0 {
                    if dictionary::int_wordlist_get().is_null() {
                        continue;
                    }
                    dictionary::reovim_spell_dictionary_wordlist_name(file);
                } else {
                    let len = part(&mut spellfile, file, 4092);
                    ptr::copy_nonoverlapping(c".spl".as_ptr().cast::<u8>(), file.add(len), 5);
                    let mut i = 0;
                    while i < array.len {
                        let old =
                            (*(*array.data.cast::<Language>().add(i as usize)).lp_slang).sl_fname;
                        if !old.is_null() && same_file(file, old) {
                            break;
                        }
                        i += 1;
                    }
                    if i < array.len {
                        continue;
                    }
                }
                let mut language = dictionary::first_lang_get();
                while !language.is_null() {
                    if same_file(file, (*language).sl_fname) {
                        break;
                    }
                    language = (*language).sl_next;
                }
                if language.is_null() {
                    if current_round == 0 {
                        ptr::copy_nonoverlapping(
                            c"internal wordlist".as_ptr().cast::<u8>(),
                            name,
                            18,
                        );
                    } else {
                        text::reovim_text_strlcpy(name, path_tail(file), 255);
                        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
                        let stem_len = stem_before_dot_len(name_bytes);
                        if stem_len < name_bytes.len() {
                            *name.add(stem_len) = 0;
                        }
                    }
                    language =
                        spell_file_read::reovim_spell_file_load(file, name, ptr::null_mut(), true);
                    if !language.is_null() && nobreak {
                        (*language).sl_nobreak = true;
                    }
                }
                if !language.is_null() {
                    let mut mask = 255;
                    if !use_region.is_null() && !dont_use_region {
                        let found = dictionary::reovim_spell_dictionary_region(
                            (*language).sl_regions.as_ptr(),
                            use_region,
                        );
                        if found != 255 {
                            mask = 1 << found;
                        } else if (*language).sl_regions[0] != 0 {
                            mask = 0;
                        }
                    }
                    if mask != 0 {
                        append(&mut array, language, mask, true);
                        dictionary::reovim_spell_dictionary_midword(language, w);
                    }
                }
            }
            let target = field::<GArray>(syntax(w), OFF_B_LANGP);
            garray::reovim_ga_clear(target);
            // Native transfers ownership while retaining a local metadata view.
            ptr::copy_nonoverlapping(&array, field::<GArray>(syntax(w), OFF_B_LANGP), 1);
            let mut i = 0;
            while i < array.len {
                let p = array.data.cast::<Language>().add(i as usize);
                let lang = (*p).lp_slang;
                if (*lang).sl_sal.len > 0 {
                    (*p).lp_sallang = lang;
                } else {
                    let mut j = 0;
                    while j < array.len {
                        let other = (*array.data.cast::<Language>().add(j as usize)).lp_slang;
                        if (*other).sl_sal.len > 0
                            && crate::spell_lookup::cstr_prefix_eq(
                                core::ffi::CStr::from_ptr((*lang).sl_name.cast()).to_bytes(),
                                core::ffi::CStr::from_ptr((*other).sl_name.cast()).to_bytes(),
                                2,
                            )
                        {
                            (*p).lp_sallang = other;
                            break;
                        }
                        j += 1;
                    }
                }
                if (*lang).sl_rep.len > 0 {
                    (*p).lp_replang = lang;
                } else {
                    let mut j = 0;
                    while j < array.len {
                        let other = (*array.data.cast::<Language>().add(j as usize)).lp_slang;
                        if (*other).sl_rep.len > 0
                            && crate::spell_lookup::cstr_prefix_eq(
                                core::ffi::CStr::from_ptr((*lang).sl_name.cast()).to_bytes(),
                                core::ffi::CStr::from_ptr((*other).sl_name.cast()).to_bytes(),
                                2,
                            )
                        {
                            (*p).lp_replang = other;
                            break;
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
            redraw_later(w, UPD_NOT_VALID);
            ptr::null_mut()
        };
        xfree(copy.cast());
        drop(_recursion_guard);
        result
    }
}
unsafe fn option() -> *const u8 {
    // SAFETY: walks global window list starting at `*crate::upcalls::reovim_upcall_l2_undo_global_ptr(23).cast::<*mut core::ffi::c_void>()`.
    unsafe {
        let mut w =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(23).cast::<*mut core::ffi::c_void>();
        while !w.is_null() {
            if *field::<*mut c_void>(w, OFF_W_BUFFER) == current_buffer()
                && *field::<i32>(w, OFF_W_P_SPELL) != 0
            {
                return parse(w);
            }
            w = *field(w, OFF_W_NEXT);
        }
        ptr::null()
    }
}
unsafe fn compile(syn: *mut c_void) -> *const u8 {
    // SAFETY: caller guarantees `syn` is a valid syntax/buffer struct with `OFF_B_CAP_PROG`/`OFF_B_P_SPC`.
    unsafe {
        let slot = field::<*mut Prog>(syn, OFF_B_CAP_PROG);
        let old = *slot;
        let pattern = *field::<*mut u8>(syn, OFF_B_P_SPC);
        if pattern.is_null() || *pattern == 0 {
            *slot = ptr::null_mut();
        } else {
            let pat_len = text::length(pattern);
            let joined = xmalloc(pat_len + 2).cast::<u8>();
            *joined = b'^';
            ptr::copy_nonoverlapping(pattern, joined.add(1), pat_len + 1);
            *slot = vim_regcomp(joined, 1).cast::<Prog>();
            xfree(joined.cast());
            if (*slot).is_null() {
                *slot = old;
                return c"E474: Invalid argument".as_ptr().cast();
            }
        }
        regex_free_program(old);
        ptr::null()
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies live language/window records and the original callback ownership contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_language_load,load,(p:*mut u8)->());
export!(reovim_spell_language_callback,callback,(n:i32,p:*mut *mut u8,a:bool,s:*mut LoadState)->bool);
export!(reovim_spell_language_parse,parse,(w:*mut c_void)->*mut u8);
export!(reovim_spell_language_option,option,()->*const u8);
export!(reovim_spell_language_compile,compile,(s:*mut c_void)->*const u8);
/// Pure Safe Rust extractor for a 2-letter `_XX` region suffix inside a `.spl` filename tail.
/// Returns `(underscore_index, [reg0, reg1])` when the first `_` is followed by exactly two ASCII
/// letters not followed by a third ASCII letter.
pub fn find_spl_filename_region(tail: &[u8]) -> Option<(usize, [u8; 2])> {
    let pos = tail.iter().position(|&b| b == b'_')?;
    let r0 = *tail.get(pos + 1)?;
    let r1 = *tail.get(pos + 2)?;
    let after = tail.get(pos + 3).copied().unwrap_or(0);
    if r0.is_ascii_alphabetic() && r1.is_ascii_alphabetic() && !after.is_ascii_alphabetic() {
        Some((pos, [r0, r1]))
    } else {
        None
    }
}

/// Pure Safe Rust length of the filename stem before the first `.` byte.
pub fn stem_before_dot_len(name: &[u8]) -> usize {
    name.iter().position(|&b| b == b'.').unwrap_or(name.len())
}

/// # Safety
/// Native's immutable production language host and live window follow the parse contract.
pub use parse as reovim_spell_language_parse_direct;

#[cfg(test)]
mod spell_language_safe_tests {
    use super::*;

    #[test]
    fn language_recursion_guard_blocks_reentry_and_clears_on_drop() {
        let flag = AtomicBool::new(false);
        {
            let _g = LanguageRecursionGuard::try_enter(&flag).expect("first entry");
            assert!(flag.load(Ordering::Relaxed));
            assert!(LanguageRecursionGuard::try_enter(&flag).is_none());
        }
        assert!(!flag.load(Ordering::Relaxed));
        assert!(LanguageRecursionGuard::try_enter(&flag).is_some());
    }
    use super::{find_spl_filename_region, stem_before_dot_len};

    #[test]
    fn spl_filename_region_and_dot_stem_parse_safely() {
        assert_eq!(
            find_spl_filename_region(b"en_us.utf-8.spl"),
            Some((2, *b"us"))
        );
        assert_eq!(find_spl_filename_region(b"de_20.utf-8.spl"), None);
        assert_eq!(find_spl_filename_region(b"en_usa.utf-8.spl"), None);
        assert_eq!(find_spl_filename_region(b"en.utf-8.spl"), None);
        assert_eq!(find_spl_filename_region(b"en_us"), Some((2, *b"us")));
        assert_eq!(find_spl_filename_region(b"en_u"), None);

        assert_eq!(stem_before_dot_len(b"en.utf-8.spl"), 2);
        assert_eq!(stem_before_dot_len(b".hidden"), 0);
        assert_eq!(stem_before_dot_len(b"plain"), 5);
    }
}
