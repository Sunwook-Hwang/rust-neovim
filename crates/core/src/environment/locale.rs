//! Locale discovery, message language and the :language command.
use super::access;
#[cfg(not(windows))]
use crate::allocation::xfree;
use crate::paths::{path_tail, path_tail_with_sep};
use crate::text::{
    reovim_text_skiptowhite, reovim_text_skipwhite, reovim_text_strlcat, reovim_text_strlcpy,
};
use crate::value::window::reovim_maketitle;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const LC_ALL: i32 = 0;
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const LC_COLLATE: i32 = 1;
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const LC_CTYPE: i32 = 2;
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const LC_NUMERIC: i32 = 4;
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const LC_TIME: i32 = 5;
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const LC_MESSAGES: i32 = 6;

#[cfg(any(target_os = "linux", target_os = "android"))]
const LC_CTYPE: i32 = 0;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LC_NUMERIC: i32 = 1;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LC_TIME: i32 = 2;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LC_COLLATE: i32 = 3;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LC_MESSAGES: i32 = 5;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LC_ALL: i32 = 6;

#[cfg(windows)]
const LC_ALL: i32 = 0;
#[cfg(windows)]
const LC_COLLATE: i32 = 1;
#[cfg(windows)]
const LC_CTYPE: i32 = 2;
#[cfg(windows)]
const LC_NUMERIC: i32 = 4;
#[cfg(windows)]
const LC_TIME: i32 = 5;
#[cfg(windows)]
const LC_MESSAGES: i32 = -1;

const VV_LANG: i32 = 13;
const VV_LC_TIME: i32 = 14;
const VV_CTYPE: i32 = 15;
const VV_PROGPATH: i32 = 60;
const VV_COLLATE: i32 = 90;
const SHELL_OPT_SILENT: i32 = 8;
#[cfg(target_vendor = "apple")]
const LOGLVL_ERR: i32 = 4;
const MAXPATHL: usize = 4096;
#[cfg(target_vendor = "apple")]
const LOCALE_PRIMARY_MASK: u32 = 51;

#[cfg(target_vendor = "apple")]
use crate::ffi::libc_ext::LocaleRefGetPartString;
use crate::ffi::libc_ext::setlocale;

use crate::options::option_retired::c_set_helplang_default as set_helplang_default;

fn time_msg(mesg: &CStr, start: *const c_void) {
    // SAFETY: `mesg` is a valid NUL-terminated C string; `start` is null or a valid profiler timestamp.
    unsafe {
        crate::upcalls_features::reovim_upcall_feat_prof_time_msg(
            mesg.as_ptr().cast(),
            start.cast(),
        );
    }
}

fn get_locale_val(category: i32) -> *mut u8 {
    // SAFETY: Querying `setlocale(category, NULL)` on the main thread has no memory preconditions.
    unsafe { setlocale(category, ptr::null()).cast_mut() }
}

fn is_valid_mess_lang_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1].is_ascii_alphabetic()
}

/// # Safety
/// Returns a static/C-library locale string pointer or NULL per Neovim's `get_mess_lang`.
pub unsafe extern "C" fn get_mess_lang() -> *mut u8 {
    let name = get_locale_val(if LC_MESSAGES >= 0 {
        LC_MESSAGES
    } else {
        LC_COLLATE
    });
    if name.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `setlocale` returns a valid NUL-terminated C string when non-null.
    let bytes = unsafe { CStr::from_ptr(name.cast()).to_bytes() };
    if is_valid_mess_lang_bytes(bytes) {
        name
    } else {
        ptr::null_mut()
    }
}

fn get_mess_env() -> *mut u8 {
    if LC_MESSAGES >= 0 {
        return get_locale_val(LC_MESSAGES);
    }
    // SAFETY: Queries static environment variable names on the main thread.
    unsafe {
        for key in [c"LC_ALL", c"LC_MESSAGES"] {
            let value = access::reovim_os_getenv_noalloc(key.as_ptr().cast());
            if !value.is_null() {
                return value;
            }
        }
        let lang = access::reovim_os_getenv_noalloc(c"LANG".as_ptr().cast());
        if !lang.is_null() && !(*lang).is_ascii_digit() {
            lang
        } else {
            get_locale_val(LC_CTYPE)
        }
    }
}

/// # Safety
/// Updates `v:ctype`, `v:lang`, `v:lc_time`, and `v:collate` per Neovim's `set_lang_var`.
pub unsafe extern "C" fn set_lang_var() {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VV_CTYPE, get_locale_val(LC_CTYPE), -1);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VV_LANG, get_mess_env(), -1);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
            VV_LC_TIME,
            get_locale_val(LC_TIME),
            -1,
        );
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
            VV_COLLATE,
            get_locale_val(LC_COLLATE),
            -1,
        );
    }
}

fn numeric_c() {
    if LC_NUMERIC >= 0 {
        // SAFETY: Sets `LC_NUMERIC` to static `"C"` locale on the main thread.
        unsafe { setlocale(LC_NUMERIC, c"C".as_ptr().cast()) };
    }
}

/// # Safety
/// Initializes process locale per Neovim's `init_locale`.
pub unsafe extern "C" fn init_locale() {
    unsafe {
        setlocale(LC_ALL, c"".as_ptr().cast());
        numeric_c();
        let mut path = vec![0u8; MAXPATHL];
        let start = path.as_mut_ptr();
        reovim_text_strlcpy(
            start,
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_PROGPATH),
            MAXPATHL,
        );
        *path_tail_with_sep(start) = 0;
        let tail = path_tail(start);
        reovim_text_strlcpy(
            tail,
            c"share/locale".as_ptr().cast(),
            MAXPATHL - tail.offset_from(start) as usize,
        );
        if !(*crate::startup::globals_retired::time_fd
            .get()
            .cast_const()
            .cast::<*mut c_void>())
        .is_null()
        {
            time_msg(c"locale set", ptr::null());
        }
    }
}

const CATEGORIES: [(&CStr, &CStr); 4] = [
    (c"messages", c"messages "),
    (c"ctype", c"ctype "),
    (c"time", c"time "),
    (c"collate", c"collate "),
];

fn prefix_eq_ignore_ascii(left: &[u8], right: &[u8]) -> bool {
    left.len() <= right.len() && left.eq_ignore_ascii_case(&right[..left.len()])
}

/// # Safety
/// `eap` points to a valid `exarg_T` whose first field is `char *arg`.
pub unsafe extern "C" fn ex_language(eap: *mut *mut u8) {
    // SAFETY: Caller guarantees `eap` points to a valid `exarg_T` with NUL-terminated `arg`.
    unsafe {
        let arg = *eap;
        let end = reovim_text_skiptowhite(arg);
        let len = end.offset_from(arg) as usize;
        let arg_prefix = core::slice::from_raw_parts(arg, len);
        let selection = if len >= 3 {
            CATEGORIES
                .iter()
                .position(|(name, _)| prefix_eq_ignore_ascii(arg_prefix, name.to_bytes()))
        } else {
            None
        };
        let (what, label, name) = if let Some(i) = selection {
            (
                [LC_MESSAGES, LC_CTYPE, LC_TIME, LC_COLLATE][i],
                CATEGORIES[i].1,
                reovim_text_skipwhite(end),
            )
        } else {
            (LC_ALL, c"", arg)
        };
        if *name == 0 {
            let mut current = if selection == Some(0) {
                get_mess_env()
            } else {
                get_locale_val(what)
            };
            if current.is_null() || *current == 0 {
                current = c"Unknown".as_ptr().cast_mut().cast();
            }
            crate::message::smsg_fmt(
                0,
                c"Current %slanguage: \"%s\"".as_ptr().cast(),
                &[
                    crate::message::FormatArg::Str(label.as_ptr().cast()),
                    crate::message::FormatArg::Str(current),
                ],
            );
            return;
        }
        if what >= 0 {
            let locale = setlocale(what, name);
            numeric_c();
            if locale.is_null() {
                crate::message::semsg_fmt(
                    c"E197: Cannot set language to \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
                return;
            }
        }
        let set =
            |key: &CStr, value: *const u8| access::reovim_os_setenv(key.as_ptr().cast(), value, 1);
        set(c"LC_ALL", c"".as_ptr().cast());
        if selection != Some(2) && selection != Some(3) {
            if selection.is_none() {
                set(c"LANG", name);
                set(c"LANGUAGE", c"".as_ptr().cast());
            }
            if selection != Some(1) {
                set(c"LC_MESSAGES", name);
                set_helplang_default(name);
            }
        }
        set_lang_var();
        reovim_maketitle();
    }
}

/// Safe Rust cache of `locale -a` entries, replacing `AVAILABLE` (`xmalloc`/`xmemdupz`/`xfree`),
/// `COUNT`, and `CHECKED` globals.
#[derive(Default)]
struct LocaleCache {
    #[cfg(not(windows))]
    checked: bool,
    /// NUL-terminated locale names returned to `ExpandGeneric()`.
    entries: Vec<Vec<u8>>,
}

impl LocaleCache {
    fn parse_output(output: &[u8]) -> Vec<Vec<u8>> {
        output
            .split(|&b| b == b'\n')
            .filter(|s| !s.is_empty())
            .map(|line| {
                let mut v = Vec::with_capacity(line.len() + 1);
                v.extend_from_slice(line);
                v.push(0);
                v
            })
            .collect()
    }

    fn get_ptr(&self, index: i32) -> *mut u8 {
        let Ok(idx) = usize::try_from(index) else {
            return ptr::null_mut();
        };
        self.entries
            .get(idx)
            .map_or(ptr::null_mut(), |entry| entry.as_ptr().cast_mut())
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

thread_local! {
    static LOCALES: core::cell::RefCell<LocaleCache> =
        core::cell::RefCell::new(LocaleCache::default());
}

#[cfg(not(windows))]
fn find_locales() -> Vec<Vec<u8>> {
    // SAFETY: `reovim_get_cmd_output` returns null or a NUL-terminated xmalloc string owned by caller.
    unsafe {
        let output = crate::os_shell::reovim_get_cmd_output(
            c"locale -a".as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            SHELL_OPT_SILENT,
            ptr::null_mut(),
        );
        if output.is_null() {
            return Vec::new();
        }
        let entries = LocaleCache::parse_output(CStr::from_ptr(output.cast()).to_bytes());
        xfree(output.cast());
        entries
    }
}

fn init_locales() {
    #[cfg(not(windows))]
    {
        let already_checked = LOCALES.with(|l| {
            let mut cache = l.borrow_mut();
            let was = cache.checked;
            cache.checked = true;
            was
        });
        if !already_checked {
            let entries = find_locales();
            LOCALES.with(|l| l.borrow_mut().entries = entries);
        }
    }
}

#[allow(dead_code)]
pub unsafe extern "C" fn reovim_free_locales() {
    LOCALES.with(|l| l.borrow_mut().clear());
}

/// # Safety
/// Frees cached locale strings during editor shutdown per Neovim's `free_locales`.
#[allow(dead_code)]
pub use reovim_free_locales as free_locales;

/// # Safety
/// Callback for `ExpandGeneric()` per Neovim's `get_locales`.
pub unsafe extern "C" fn get_locales(_xp: *mut c_void, index: i32) -> *mut u8 {
    init_locales();
    LOCALES.with(|l| l.borrow().get_ptr(index))
}

/// # Safety
/// Callback for `ExpandGeneric()` per Neovim's `get_lang_arg`.
pub unsafe extern "C" fn get_lang_arg(xp: *mut c_void, index: i32) -> *mut u8 {
    if let Some((name, _)) = CATEGORIES.get(index as usize) {
        name.as_ptr().cast_mut().cast()
    } else if index >= 4 {
        // SAFETY: Delegates to `get_locales` with the shifted index per `ExpandGeneric()`.
        unsafe { get_locales(xp, index - 4) }
    } else {
        ptr::null_mut()
    }
}

/// # Safety
/// Initializes `$LANG` from macOS primary language when unset per Neovim's `lang_init`.
pub unsafe extern "C" fn lang_init() {
    #[cfg(target_vendor = "apple")]
    unsafe {
        if access::reovim_os_env_exists(c"LANG".as_ptr().cast(), true) {
            return;
        }
        let mut buf = [0u8; 50];
        if LocaleRefGetPartString(ptr::null(), LOCALE_PRIMARY_MASK, 40, buf.as_mut_ptr()) == 0
            && buf[0] != 0
        {
            let name = CStr::from_ptr(buf.as_ptr().cast()).to_bytes();
            if !name.windows(5).any(|s| s.eq_ignore_ascii_case(b"utf-8")) {
                reovim_text_strlcat(buf.as_mut_ptr(), c".UTF-8".as_ptr().cast(), 50);
            }
            access::reovim_os_setenv(c"LANG".as_ptr().cast(), buf.as_ptr(), 1);
            setlocale(LC_ALL, c"".as_ptr().cast());
            numeric_c();
        } else {
            crate::logging::log_cstr(
                LOGLVL_ERR,
                ptr::null(),
                c"lang_init",
                line!(),
                true,
                c"$LANG is empty and the macOS primary language cannot be inferred.",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_cache_parses_indexes_and_clears_safely() {
        let mut cache = LocaleCache {
            entries: LocaleCache::parse_output(b"C\n\nen_US.UTF-8\nko_KR.UTF-8\n"),
            ..LocaleCache::default()
        };
        assert_eq!(cache.entries.len(), 3);
        assert_eq!(cache.entries[0], b"C\0");
        assert_eq!(cache.entries[1], b"en_US.UTF-8\0");
        assert_eq!(cache.entries[2], b"ko_KR.UTF-8\0");
        assert!(!cache.get_ptr(0).is_null());
        assert!(!cache.get_ptr(2).is_null());
        assert!(cache.get_ptr(-1).is_null());
        assert!(cache.get_ptr(3).is_null());

        cache.clear();
        assert!(cache.entries.is_empty());
        assert!(cache.get_ptr(0).is_null());
    }

    #[test]
    fn mess_lang_and_category_prefix_helpers_match_contract() {
        assert!(is_valid_mess_lang_bytes(b"en_US.UTF-8"));
        assert!(is_valid_mess_lang_bytes(b"ko"));
        assert!(!is_valid_mess_lang_bytes(b"C"));
        assert!(!is_valid_mess_lang_bytes(b"1a"));
        assert!(!is_valid_mess_lang_bytes(b""));

        assert!(prefix_eq_ignore_ascii(b"MES", b"messages"));
        assert!(prefix_eq_ignore_ascii(b"messages", b"messages"));
        assert!(!prefix_eq_ignore_ascii(b"messagesx", b"messages"));
        assert!(!prefix_eq_ignore_ascii(b"cty", b"messages"));
    }
}
