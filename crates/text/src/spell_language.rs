//! Language loading/options preserve SpellFileMissing and live buffer/window boundaries.
#[cfg(not(unix))]
use crate::upcalls::reovim_upcall_l3_same_file_nonunix as same_file_nonunix;
use crate::{
    regex_types::Prog,
    spell_characters::{self as characters, OFF_B_CJK, OFF_B_LANGP, OFF_B_P_SPL},
    spell_dictionary as dictionary, spell_file_read,
    spell_models::{Language, Slang},
    upcalls::{
        reovim_upcall_ev_ac_apply_autocmds as apply_autocmds,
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
};
use reovim_base::SyncCell;
use reovim_base::paths::path_tail_cstr as path_tail;
use reovim_base::text::copy_option_part_cstr as copy_option_part;
use reovim_base::typed_refs::win;
use reovim_base::upcalls::path_fnamecmp as fnamecmp;
use reovim_base::{
    garray::{self, GArray},
    text,
};

const UPD_NOT_VALID: i32 = 40;

#[allow(non_upper_case_globals)]
static reovim_spell_language_recursive: SyncCell<bool> = SyncCell::new(false);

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

impl Default for BufRefRaw {
    #[inline]
    fn default() -> Self {
        Self {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        }
    }
}

#[repr(C)]
pub struct LoadState {
    pub sl_lang: [u8; 255],
    pub sl_slang: *mut Slang,
    pub sl_nobreak: i32,
}

impl Default for LoadState {
    #[inline]
    fn default() -> Self {
        Self {
            sl_lang: [0u8; 255],
            sl_slang: ptr::null_mut(),
            sl_nobreak: 0,
        }
    }
}

use crate::spell_characters::syntax;
use crate::spell_dictionary::field;
use crate::spell_output::buffer as current_buffer;
/// Equivalent to `path_full_compare(a, b, false, true) == kEqualFiles`.
pub fn same_file(a: Option<&CStr>, b: Option<&CStr>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let mut expanded = [0u8; 4096];
    // SAFETY: `a` is NUL-terminated and `expanded` has 4096 writable bytes.
    unsafe {
        expand_env(a.as_ptr().cast(), expanded.as_mut_ptr(), 4096);
    }
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::MetadataExt;
        let expanded_bytes = CStr::from_bytes_until_nul(&expanded)
            .map(CStr::to_bytes)
            .unwrap_or(&expanded);
        let pa = OsStr::from_bytes(expanded_bytes);
        let pb = OsStr::from_bytes(b.to_bytes());
        match (std::fs::metadata(pa), std::fs::metadata(pb)) {
            (Ok(ma), Ok(mb)) => ma.dev() == mb.dev() && ma.ino() == mb.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        // SAFETY: `expanded` is NUL-terminated by `expand_env` and `b` is a valid `CStr`.
        unsafe { same_file_nonunix(expanded.as_ptr(), b.as_ptr().cast()) }
    }
}
// snprintf's fixed literal/%s output, preserving raw bytes and capacity-1 truncation.
pub fn join(out: &mut [u8], parts: &[&[u8]]) {
    if out.is_empty() {
        return;
    }
    let limit = out.len() - 1;
    let mut used = 0;
    for p in parts {
        let n = p.len().min(limit - used);
        out[used..used + n].copy_from_slice(&p[..n]);
        used += n;
    }
    out[used] = 0;
}
fn callback(count: i32, names: *mut *mut u8, all: bool, state: *mut LoadState) -> bool {
    // SAFETY: Caller passes `count` NUL-terminated filenames in `names` and a live `LoadState`.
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
    callback(count, names, all, cookie.cast::<LoadState>())
}
/// Loads the spell files of `lang_cstr`. `again`: an earlier call for the same part of `'spelllang'`
/// already ran the SpellFileMissing autocommands and gave the warning.
fn load(lang_cstr: &CStr, again: bool) {
    let lang: *const u8 = lang_cstr.as_ptr().cast();
    // SAFETY: `lang` is a valid NUL-terminated `CStr`; runtimepath and buffer lock run on the main thread.
    unsafe {
        let mut filename = [0u8; 85];
        let mut state = LoadState::default();
        let lang_bytes = lang_cstr.to_bytes();
        let copy_len = lang_bytes.len().min(state.sl_lang.len() - 1);
        state.sl_lang[..copy_len].copy_from_slice(&lang_bytes[..copy_len]);
        state.sl_lang[copy_len] = 0;
        *field::<i32>(current_buffer(), OFF_B_LOCKED) += 1;
        let mut result = 0;
        for round in 1..=2 {
            let enc_bytes = characters::encoding_bytes();
            join(
                &mut filename[..80],
                &[b"spell/", lang_bytes, b".", enc_bytes, b".spl"],
            );
            result = do_in_runtimepath(
                filename.as_mut_ptr(),
                0,
                runtime_callback,
                (&mut state as *mut LoadState).cast(),
            );
            if result == 0 && state.sl_lang[0] != 0 {
                join(&mut filename[..80], &[b"spell/", lang_bytes, b".ascii.spl"]);
                result = do_in_runtimepath(
                    filename.as_mut_ptr(),
                    0,
                    runtime_callback,
                    (&mut state as *mut LoadState).cast(),
                );
                if result == 0
                    && state.sl_lang[0] != 0
                    && round == 1
                    && !again
                    && apply_autocmds(
                        106,
                        lang.cast_mut(),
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
            if again {
                // The user has seen the warning.
            } else if reovim_base::editor_globals::starting() != 0 {
                let mut command = [0u8; 512];
                join(
                    &mut command,
                    &[
                        b"autocmd VimEnter * call v:lua.require'nvim.spellfile'.get('",
                        lang_bytes,
                        b"')|set spell",
                    ],
                );
                do_cmdline_cmd(command.as_ptr());
            } else {
                crate::spell_affix::smsg_fmt(
                    0,
                    b"Warning: Cannot find word list \"%s.%s.spl\" or \"%s.ascii.spl\"",
                    &[
                        crate::spell_affix::FormatArg::Bytes(lang_bytes),
                        crate::spell_affix::FormatArg::Bytes(characters::encoding_bytes()),
                        crate::spell_affix::FormatArg::Bytes(lang_bytes),
                    ],
                );
            }
        } else if !state.sl_slang.is_null() {
            let end = text::length(filename.as_ptr());
            ptr::copy_nonoverlapping(
                c"add.spl".as_ptr().cast::<u8>(),
                filename.as_mut_ptr().add(end - 3),
                8,
            );
            do_in_runtimepath(
                filename.as_mut_ptr(),
                1,
                runtime_callback,
                (&mut state as *mut LoadState).cast(),
            );
        }
        *field::<i32>(current_buffer(), OFF_B_LOCKED) -= 1;
    }
}
fn part(input: *mut *mut u8, out: *mut u8, capacity: usize) -> usize {
    // SAFETY: caller guarantees valid `input`, writable `out[..capacity]`.
    unsafe { copy_option_part(input, out, capacity, c",".as_ptr().cast_mut().cast()) }
}
fn append(array: &mut GArray, lang: *mut Slang, region: i32, explicit: bool) {
    // SAFETY: `array` is a valid `GArray` of `Language` initialized in `parse`.
    unsafe {
        garray::reovim_ga_grow(array, 1);
        let p = array.data.cast::<Language>().add(array.len as usize);
        array.len += 1;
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
        let mut reference = BufRefRaw::default();
        bufref_init((&raw mut reference).cast(), *field(w, OFF_W_BUFFER));
        if *reovim_spell_language_recursive.get() {
            return ptr::null_mut();
        }
        *reovim_spell_language_recursive.get() = true;
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: mem::size_of::<Language>() as i32,
            growsize: 2,
            data: ptr::null_mut(),
        };
        dictionary::clear_midword(w);
        let spl_bytes =
            CStr::from_ptr((*field::<*const u8>(syntax(w), OFF_B_P_SPL)).cast()).to_bytes();
        let mut copy_buf = Vec::with_capacity(spl_bytes.len() + 1);
        copy_buf.extend_from_slice(spl_bytes);
        copy_buf.push(0);
        let copy = copy_buf.as_mut_ptr();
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
            // The part of 'spelllang' up to here was visited before an autocommand freed the files.
            let mut visited = copy;
            while *source != 0 {
                let again = source < visited;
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
                        same_file(Some(CStr::from_ptr(name.cast())), (*language).fname_cstr())
                    } else {
                        crate::spell_output::case_equal(
                            CStr::from_ptr(name.cast()).to_bytes(),
                            (*language).name_bytes(),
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
                        let freed = dictionary::times_freed();
                        load(CStr::from_ptr(name.cast()), again);
                        if !bufref_and_win_valid((&raw mut reference).cast(), w) {
                            break 'parse c"E797: SpellFileMissing autocommand deleted buffer"
                                .as_ptr()
                                .cast_mut()
                                .cast();
                        }
                        if dictionary::times_freed() != freed {
                            // `array` points at freed spell files: collect the languages again.
                            array.len = 0;
                            dictionary::clear_midword(w);
                            use_region = ptr::null_mut();
                            dont_use_region = false;
                            nobreak = false;
                            visited = source;
                            source = copy;
                            continue;
                        }
                    }
                }
                language = dictionary::first_lang_get();
                while !language.is_null() {
                    let matched = if filename {
                        same_file(Some(CStr::from_ptr(name.cast())), (*language).fname_cstr())
                    } else {
                        crate::spell_output::case_equal(
                            CStr::from_ptr(name.cast()).to_bytes(),
                            (*language).name_bytes(),
                            i32::MAX as usize,
                        )
                    };
                    if matched {
                        let mut mask = 255;
                        if !filename && !region.is_null() {
                            let found = dictionary::match_region_code(
                                &(*language).sl_regions,
                                core::slice::from_raw_parts(region, 2),
                            );
                            if found == 255 {
                                if (*language).sl_add {
                                    if (*language).sl_regions[0] != 0 {
                                        mask = 0;
                                    }
                                } else if source >= visited {
                                    crate::spell_affix::smsg_fmt(
                                        0,
                                        b"Warning: region %s not supported",
                                        &[crate::spell_affix::FormatArg::Bytes(
                                            CStr::from_ptr(region.cast()).to_bytes(),
                                        )],
                                    );
                                }
                            } else {
                                mask = 1 << found;
                            }
                        }
                        if mask != 0 {
                            append(&mut array, language, mask, false);
                            dictionary::midword(&*language, w);
                            if (*language).sl_nobreak {
                                nobreak = true;
                            }
                        }
                    }
                    language = (*language).sl_next;
                }
            }
            // The source is reovim_base::live_state::current_window_ptr()'s spellfile, deliberately distinct from wp in Native.
            let mut spellfile = *field::<*mut u8>(
                syntax(reovim_base::live_state::current_window_ptr()),
                OFF_B_P_SPF,
            );
            let mut round = 0;
            while round == 0 || *spellfile != 0 {
                let current_round = round;
                round += 1;
                if current_round == 0 {
                    if !dictionary::has_int_wordlist() {
                        continue;
                    }
                    dictionary::wordlist_filename(core::slice::from_raw_parts_mut(file, 4096));
                } else {
                    let len = part(&mut spellfile, file, 4092);
                    ptr::copy_nonoverlapping(c".spl".as_ptr().cast::<u8>(), file.add(len), 5);
                    let mut i = 0;
                    while i < array.len {
                        let old = (*(*array.data.cast::<Language>().add(i as usize)).lp_slang)
                            .fname_cstr();
                        if old.is_some() && same_file(Some(CStr::from_ptr(file.cast())), old) {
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
                    if same_file(Some(CStr::from_ptr(file.cast())), (*language).fname_cstr()) {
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
                        let found = dictionary::match_region_code(
                            &(*language).sl_regions,
                            core::slice::from_raw_parts(use_region, 2),
                        );
                        if found != 255 {
                            mask = 1 << found;
                        } else if (*language).sl_regions[0] != 0 {
                            mask = 0;
                        }
                    }
                    if mask != 0 {
                        append(&mut array, language, mask, true);
                        dictionary::midword(&*language, w);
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
                if (*lang).sl_sal.has_rules() {
                    (*p).lp_sallang = lang;
                } else {
                    let mut j = 0;
                    while j < array.len {
                        let other = (*array.data.cast::<Language>().add(j as usize)).lp_slang;
                        if (*other).sl_sal.has_rules()
                            && crate::spell_lookup::cstr_prefix_eq(
                                (*lang).name_bytes(),
                                (*other).name_bytes(),
                                2,
                            )
                        {
                            (*p).lp_sallang = other;
                            break;
                        }
                        j += 1;
                    }
                }
                if !(*lang).sl_rep.is_empty() {
                    (*p).lp_replang = lang;
                } else {
                    let mut j = 0;
                    while j < array.len {
                        let other = (*array.data.cast::<Language>().add(j as usize)).lp_slang;
                        if !(*other).sl_rep.is_empty()
                            && crate::spell_lookup::cstr_prefix_eq(
                                (*lang).name_bytes(),
                                (*other).name_bytes(),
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
        *reovim_spell_language_recursive.get() = false;
        result
    }
}
fn option() -> *const u8 {
    let curbuf = reovim_base::live_state::current_buffer();
    reovim_base::live_state::windows()
        .find(|w| w.buffer() == curbuf && w.read(win::SPELL) != 0)
        .map_or(ptr::null(), |w| {
            // SAFETY: `w` is a live window of the current tab page.
            unsafe { parse(w.as_ptr()) }
        })
}
fn compile(syn: *mut c_void) -> *const u8 {
    // SAFETY: caller guarantees `syn` is a valid syntax/buffer struct with `OFF_B_CAP_PROG`/`OFF_B_P_SPC`.
    unsafe {
        let slot = field::<*mut Prog>(syn, OFF_B_CAP_PROG);
        let old = *slot;
        let pattern = *field::<*mut u8>(syn, OFF_B_P_SPC);
        if pattern.is_null() || *pattern == 0 {
            *slot = ptr::null_mut();
        } else {
            let pat_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
            let mut joined = Vec::with_capacity(pat_bytes.len() + 2);
            joined.push(b'^');
            joined.extend_from_slice(pat_bytes);
            joined.push(0);
            *slot = vim_regcomp(joined.as_mut_ptr(), 1).cast::<Prog>();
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
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{
    // SAFETY: Caller satisfies the exported spell language ABI contract.
    unsafe{$inner($($a),*)}
}
};}
export!(reovim_spell_language_parse,parse,(w:*mut c_void)->*mut u8);
/// # Safety
/// Called on the main editor thread when `'spelllang'` option is evaluated.
pub unsafe extern "C-unwind" fn reovim_spell_language_option() -> *const u8 {
    option()
}
/// # Safety
/// Called on the main editor thread with a live syntax/buffer struct pointer.
pub unsafe extern "C-unwind" fn reovim_spell_language_compile(s: *mut c_void) -> *const u8 {
    compile(s)
}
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
