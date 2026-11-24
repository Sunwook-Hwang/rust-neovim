//! Language loading/options preserve SpellFileMissing and live buffer/window boundaries.
use super::{
    characters::{self, OFF_B_CJK, OFF_B_LANGP, OFF_B_P_SPL, OFF_W_P_SPELL},
    dictionary::{self, OFF_W_NEXT},
    models::{Language, Slang},
    retired::{
        EVENT_SPELLFILEMISSING, UPD_NOT_VALID, UTF8PROC_CASEFOLD, curbuf_ptr, curwin_ptr,
        first_lang, firstwin_ptr, int_wordlist, option_host, reovim_allocation_host,
        reovim_autocmd_dispatch_host, reovim_ex_service_host, reovim_regex_boundary_host,
        reovim_screen_host, reovim_spell_language_recursive, reovim_text_host, reovim_value_host,
        starting_ptr, storage_buffer_host, utf8proc_decompose_char, window_host,
    },
};
use crate::{
    allocation,
    autocmd::dispatch::{self, DispatchHost},
    command::services,
    garray::{self, GArray},
    options,
    regex::{self, Prog, boundaries},
    screen::{self, ScreenHost},
    storage::buffer,
    text, text_unicode,
    value::{expression::text as value_text, window},
};
use core::{
    ffi::{c_char, c_void},
    mem, ptr,
};

pub(super) const OFF_W_BUFFER: usize = 8;
const OFF_B_LOCKED: usize = 144;
const OFF_B_FNAME: usize = 176;
pub(super) const OFF_B_P_SPF: usize = 1096;
const OFF_B_P_SPC: usize = 1080;
const OFF_B_CAP_PROG: usize = 1088;

#[repr(C)]
pub struct LoadState {
    pub sl_lang: [u8; 255],
    pub sl_slang: *mut Slang,
    pub sl_nobreak: i32,
}

pub(crate) struct ExternalHosts {
    pub(crate) events: *const DispatchHost,
    pub(crate) screen: *const ScreenHost,
}
unsafe impl Sync for ExternalHosts {}

static EXTERNAL_HOSTS: ExternalHosts = ExternalHosts {
    events: &raw const reovim_autocmd_dispatch_host,
    screen: &raw const reovim_screen_host,
};

pub(crate) unsafe fn host() -> *const ExternalHosts {
    &raw const EXTERNAL_HOSTS
}

unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> i32;
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn current_buffer() -> *mut c_void {
    unsafe { *curbuf_ptr() }
}
unsafe fn syntax(w: *mut c_void) -> *mut c_void {
    unsafe { characters::syntax(w) }
}
unsafe fn case_equal(a: *const u8, b: *const u8) -> bool {
    unsafe {
        text_unicode::reovim_text_utf_compare(
            a,
            b,
            i32::MAX as usize,
            i32::MAX as usize,
            UTF8PROC_CASEFOLD,
            utf8proc_decompose_char,
        ) == 0
    }
}
unsafe fn equal(a: *const u8, b: *const u8) -> bool {
    unsafe { strcmp(a, b) == 0 }
}
/// Equivalent to `path_full_compare(a, b, false, true) == kEqualFiles`.
pub(super) unsafe fn same_file(a: *const u8, b: *const u8) -> bool {
    unsafe {
        if a.is_null() || b.is_null() {
            return false;
        }
        let mut expanded = [0u8; 4096];
        crate::environment::reovim_expand_env(a, expanded.as_mut_ptr(), 4096);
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
            let mut sa = crate::filesystem::Stat::default();
            let mut sb = crate::filesystem::Stat::default();
            if !crate::filesystem::reovim_os_fileinfo(expanded.as_ptr(), &mut sa)
                || !crate::filesystem::reovim_os_fileinfo(b, &mut sb)
            {
                return false;
            }
            let a_words = (&raw const sa).cast::<u64>();
            let b_words = (&raw const sb).cast::<u64>();
            *a_words == *b_words && *a_words.add(6) == *b_words.add(6)
        }
    }
}
// snprintf's fixed literal/%s output, preserving raw bytes and capacity-1 truncation.
pub(super) unsafe fn join(out: *mut u8, capacity: usize, parts: &[*const u8]) {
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
            let lang = super::incoming::reovim_spell_file_load_direct(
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
            result = crate::runtime::reovim_do_in_runtimepath(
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
                result = crate::runtime::reovim_do_in_runtimepath(
                    file,
                    0,
                    runtime_callback,
                    (&mut state as *mut LoadState).cast(),
                );
                if result == 0
                    && state.sl_lang[0] != 0
                    && round == 1
                    && dispatch::reovim_autocmd_apply(
                        EVENT_SPELLFILEMISSING,
                        lang,
                        *field(current_buffer(), OFF_B_FNAME),
                        false,
                        current_buffer(),
                        &raw const reovim_autocmd_dispatch_host,
                    )
                {
                    continue;
                }
                break;
            }
            break;
        }
        if result == 0 {
            if *starting_ptr() != 0 {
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
                services::reovim_do_cmdline_cmd(
                    command.as_ptr(),
                    &raw const reovim_ex_service_host,
                );
            } else {
                let enc = characters::encoding();
                crate::message::smsg_fmt(
                    0,
                    c"Warning: Cannot find word list \"%s.%s.spl\" or \"%s.ascii.spl\""
                        .as_ptr()
                        .cast(),
                    &[
                        crate::message::FormatArg::Str(lang),
                        crate::message::FormatArg::Str(enc),
                        crate::message::FormatArg::Str(lang),
                    ],
                );
            }
        } else if !state.sl_slang.is_null() {
            let end = text::length(file);
            ptr::copy_nonoverlapping(c"add.spl".as_ptr().cast::<u8>(), file.add(end - 3), 8);
            crate::runtime::reovim_do_in_runtimepath(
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
    unsafe {
        options::reovim_copy_option_part(
            input,
            out,
            capacity,
            c",".as_ptr().cast_mut().cast(),
            option_host() as *const _,
        )
    }
}
unsafe fn append(array: *mut GArray, lang: *mut Slang, region: i32, explicit: bool) {
    unsafe {
        garray::reovim_ga_grow(reovim_value_host.array, array, 1);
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
unsafe fn parse(w: *mut c_void) -> *mut u8 {
    unsafe {
        let mut reference: buffer::Reference = mem::zeroed();
        buffer::reovim_buffer_reference(
            &mut reference,
            *field(w, OFF_W_BUFFER),
            storage_buffer_host(),
        );
        if reovim_spell_language_recursive {
            return ptr::null_mut();
        }
        reovim_spell_language_recursive = true;
        let mut array: GArray = mem::zeroed();
        garray::reovim_ga_init(
            reovim_value_host.array,
            &mut array,
            mem::size_of::<Language>() as i32,
            2,
        );
        dictionary::reovim_spell_dictionary_midword_clear(w);
        let copy = allocation::reovim_xstrdup(
            *field(syntax(w), OFF_B_P_SPL),
            &raw const reovim_allocation_host,
        );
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
                if equal(name, c"cjk".as_ptr().cast()) {
                    *field::<i32>(syntax(w), OFF_B_CJK) = 1;
                    continue;
                }
                let filename = len > 4
                    && crate::paths::native_paths()
                        .fnamecmp(name.add(len - 4), c".spl".as_ptr().cast())
                        == 0;
                if filename {
                    let p = text_unicode::reovim_text_strchr(crate::paths::path_tail(name), 95);
                    if !p.is_null()
                        && (*p.add(1)).is_ascii_alphabetic()
                        && (*p.add(2)).is_ascii_alphabetic()
                        && !(*p.add(3)).is_ascii_alphabetic()
                    {
                        ptr::copy_nonoverlapping(p.add(1), region_copy, 2);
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
                let mut language = first_lang;
                while !language.is_null() {
                    let matched = if filename {
                        same_file(name, (*language).sl_fname)
                    } else {
                        case_equal(name, (*language).sl_name)
                    };
                    if matched {
                        break;
                    }
                    language = (*language).sl_next;
                }
                if !region.is_null() {
                    if !use_region.is_null() && !equal(region, use_region) {
                        dont_use_region = true;
                    }
                    use_region = region;
                }
                if language.is_null() {
                    if filename {
                        super::incoming::reovim_spell_file_load_direct(
                            name,
                            name,
                            ptr::null_mut(),
                            false,
                        );
                    } else {
                        load(name);
                        if !window::reovim_bufref_valid(
                            (&mut reference as *mut buffer::Reference).cast(),
                            window_host() as *const _,
                        ) || !window::reovim_win_valid_any_tab(w, window_host() as *const _)
                        {
                            break 'parse c"E797: SpellFileMissing autocommand deleted buffer"
                                .as_ptr()
                                .cast_mut()
                                .cast();
                        }
                    }
                }
                language = first_lang;
                while !language.is_null() {
                    let matched = if filename {
                        same_file(name, (*language).sl_fname)
                    } else {
                        case_equal(name, (*language).sl_name)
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
                                    crate::message::smsg_fmt(
                                        0,
                                        c"Warning: region %s not supported".as_ptr().cast(),
                                        &[crate::message::FormatArg::Str(region)],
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
            // The source is *curwin_ptr()'s spellfile, deliberately distinct from wp in Native.
            let mut spellfile = *field::<*mut u8>(syntax(*curwin_ptr()), OFF_B_P_SPF);
            let mut round = 0;
            while round == 0 || *spellfile != 0 {
                let current_round = round;
                round += 1;
                if current_round == 0 {
                    if int_wordlist.is_null() {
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
                let mut language = first_lang;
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
                        text::reovim_text_strlcpy(name, crate::paths::path_tail(file), 255);
                        let dot = text_unicode::reovim_text_strchr(name, 46);
                        if !dot.is_null() {
                            *dot = 0;
                        }
                    }
                    language = super::incoming::reovim_spell_file_load_direct(
                        file,
                        name,
                        ptr::null_mut(),
                        true,
                    );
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
            garray::reovim_ga_clear(reovim_value_host.array, target);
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
                            && strncmp((*lang).sl_name.cast(), (*other).sl_name.cast(), 2) == 0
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
                            && strncmp((*lang).sl_name.cast(), (*other).sl_name.cast(), 2) == 0
                        {
                            (*p).lp_replang = other;
                            break;
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
            screen::reovim_redraw_later(w, UPD_NOT_VALID, &raw const reovim_screen_host);
            ptr::null_mut()
        };
        (reovim_value_host.free)(copy.cast());
        reovim_spell_language_recursive = false;
        result
    }
}
unsafe fn option() -> *const u8 {
    unsafe {
        let mut w = *firstwin_ptr();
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
    unsafe {
        let slot = field::<*mut Prog>(syn, OFF_B_CAP_PROG);
        let old = *slot;
        let pattern = *field::<*mut u8>(syn, OFF_B_P_SPC);
        if pattern.is_null() || *pattern == 0 {
            *slot = ptr::null_mut();
        } else {
            let joined = value_text::reovim_concat_str(
                &raw const reovim_text_host,
                c"^".as_ptr().cast(),
                pattern,
            );
            *slot = regex::reovim_vim_regcomp(joined, 1, &raw const regex::reovim_regex_host);
            (reovim_value_host.free)(joined.cast());
            if (*slot).is_null() {
                *slot = old;
                return c"E474: Invalid argument".as_ptr().cast();
            }
        }
        boundaries::reovim_regex_free_program(old, &raw const reovim_regex_boundary_host);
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
/// # Safety
/// Native's immutable production language host and live window follow the parse contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_language_parse_direct(w: *mut c_void) -> *mut u8 {
    unsafe { parse(w) }
}
