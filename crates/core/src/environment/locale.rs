//! Locale discovery, message language and the :language command.
use super::access;
use crate::value::window::reovim_maketitle;
use core::{ffi::CStr, ptr};
use std::ffi::CString;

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
const VV_COLLATE: i32 = 90;
const SHELL_OPT_SILENT: i32 = 8;
#[cfg(target_vendor = "apple")]
const LOGLVL_ERR: i32 = 4;
#[cfg(target_vendor = "apple")]
const LOCALE_PRIMARY_MASK: u32 = 51;

use crate::ffi::libc_ext::setlocale;
#[cfg(target_vendor = "apple")]
use crate::ffi::libc_ext::{LOCALE_PART_CAP, LocalePartBuf, LocaleRefGetPartString, SYSTEM_LOCALE};

use crate::options::option_retired::c_set_helplang_default as set_helplang_default;

fn with_setlocale<R>(
    category: i32,
    locale: Option<&CStr>,
    f: impl FnOnce(Option<&CStr>) -> R,
) -> R {
    let raw = locale.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `setlocale` runs on the main thread with NULL or a NUL-terminated C string;
    // any returned static C string stays valid until the next `setlocale` call.
    let name = unsafe {
        let ptr = setlocale(category, raw);
        (!ptr.is_null()).then(|| CStr::from_ptr(ptr.cast()))
    };
    f(name)
}

fn set_locale(category: i32, locale: &CStr) -> bool {
    with_setlocale(category, Some(locale), |name| name.is_some())
}

pub(crate) fn with_locale_val<R>(category: i32, f: impl FnOnce(Option<&CStr>) -> R) -> R {
    with_setlocale(category, None, f)
}

fn is_valid_mess_lang_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1].is_ascii_alphabetic()
}

/// `get_mess_lang()`: hands the locale of the messages to `f` when it names a language.
pub fn with_mess_lang<R>(f: impl FnOnce(Option<&CStr>) -> R) -> R {
    let category = if LC_MESSAGES >= 0 {
        LC_MESSAGES
    } else {
        LC_COLLATE
    };
    with_locale_val(category, |name| {
        f(name.filter(|name| is_valid_mess_lang_bytes(name.to_bytes())))
    })
}

fn with_mess_env<R>(f: impl FnOnce(Option<&CStr>) -> R) -> R {
    if LC_MESSAGES >= 0 {
        return with_locale_val(LC_MESSAGES, f);
    }
    let value = |key| access::getenv_bytes(key).and_then(|value| CString::new(value).ok());
    if let Some(name) = value(c"LC_ALL").or_else(|| value(c"LC_MESSAGES")) {
        return f(Some(&name));
    }
    if let Some(lang) = value(c"LANG")
        && !lang.to_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        return f(Some(&lang));
    }
    with_locale_val(LC_CTYPE, f)
}

/// Updates `v:ctype`, `v:lang`, `v:lc_time`, and `v:collate` per Neovim's `set_lang_var`.
pub fn set_lang_var() {
    use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_text as set_text;
    let set_locale = |variable, category| {
        with_locale_val(category, |name| {
            set_text(variable, name.map(CStr::to_bytes))
        });
    };
    set_locale(VV_CTYPE, LC_CTYPE);
    with_mess_env(|lang| {
        set_text(VV_LANG, lang.map(CStr::to_bytes));
    });
    set_locale(VV_LC_TIME, LC_TIME);
    set_locale(VV_COLLATE, LC_COLLATE);
}

fn numeric_c() {
    if LC_NUMERIC >= 0 {
        set_locale(LC_NUMERIC, c"C");
    }
}

/// Initializes process locale per Neovim's `init_locale`.
pub fn init_locale() {
    set_locale(LC_ALL, c"");
    numeric_c();
    if reovim_base::editor_globals::startup_is_timed() {
        crate::upcalls_features::reovim_upcall_feat_prof_time_msg(c"locale set", None);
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

fn parse_language_arg(arg: &CStr) -> (Option<usize>, i32, &'static CStr, &CStr) {
    let bytes = arg.to_bytes();
    let len = bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    let selection = (len >= 3)
        .then(|| {
            CATEGORIES
                .iter()
                .position(|(name, _)| prefix_eq_ignore_ascii(&bytes[..len], name.to_bytes()))
        })
        .flatten();
    let Some(i) = selection else {
        return (None, LC_ALL, c"", arg);
    };
    let ws = bytes[len..]
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len() - len);
    let name = CStr::from_bytes_with_nul(&arg.to_bytes_with_nul()[len + ws..])
        .expect("suffix of valid CStr is NUL-terminated");
    (
        Some(i),
        [LC_MESSAGES, LC_CTYPE, LC_TIME, LC_COLLATE][i],
        CATEGORIES[i].1,
        name,
    )
}

pub fn ex_language(command: &crate::value::abi_types::Exarg) {
    let arg = command.argument();
    let (selection, what, label, name) = parse_language_arg(arg);
    if name.is_empty() {
        let show = |current: Option<&CStr>| {
            let current = current
                .filter(|name| !name.is_empty())
                .unwrap_or(c"Unknown");
            crate::message::smsg_fmt(
                0,
                c"Current %slanguage: \"%s\"",
                &[
                    crate::message::FormatArg::Str(label),
                    crate::message::FormatArg::Str(current),
                ],
            );
        };
        if selection == Some(0) {
            with_mess_env(show);
        } else {
            with_locale_val(what, show);
        }
        return;
    }
    if what >= 0 {
        let ok = set_locale(what, name);
        numeric_c();
        if !ok {
            crate::message::semsg_fmt(
                c"E197: Cannot set language to \"%s\"",
                &[crate::message::FormatArg::Str(name)],
            );
            return;
        }
    }
    let set = |key: &CStr, value: &CStr| access::os_setenv(key, value, true);
    set(c"LC_ALL", c"");
    if selection != Some(2) && selection != Some(3) {
        if selection.is_none() {
            set(c"LANG", name);
            set(c"LANGUAGE", c"");
        }
        if selection != Some(1) {
            set(c"LC_MESSAGES", name);
            set_helplang_default(Some(name.into()));
        }
    }
    set_lang_var();
    reovim_maketitle();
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
    crate::os_shell::command_output(c"locale -a", SHELL_OPT_SILENT)
        .map_or_else(Vec::new, |output| LocaleCache::parse_output(&output))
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
pub fn reovim_free_locales() {
    LOCALES.with(|l| l.borrow_mut().clear());
}

/// # Safety
/// Frees cached locale strings during editor shutdown per Neovim's `free_locales`.
#[allow(dead_code)]
pub use reovim_free_locales as free_locales;

pub fn get_locales(_xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    init_locales();
    LOCALES.with(|l| l.borrow().get_ptr(index))
}

/// Callback for `ExpandGeneric()` per Neovim's `get_lang_arg`.
pub fn get_lang_arg(xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if let Some((name, _)) = CATEGORIES.get(index as usize) {
        name.as_ptr().cast_mut().cast()
    } else if index >= 4 {
        get_locales(xp, index - 4)
    } else {
        ptr::null_mut()
    }
}

#[cfg(any(target_vendor = "apple", test))]
fn format_apple_lang(buf: &mut [u8]) -> Option<&CStr> {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    if !buf[..len]
        .windows(5)
        .any(|s| s.eq_ignore_ascii_case(b"utf-8"))
    {
        reovim_base::text::strlcat_bytes(buf, b".UTF-8");
    }
    CStr::from_bytes_until_nul(buf).ok()
}

/// Initializes `$LANG` from macOS primary language when unset per Neovim's `lang_init`.
pub extern "C" fn lang_init() {
    #[cfg(target_vendor = "apple")]
    {
        if access::env_exists(c"LANG", true) {
            return;
        }
        let mut buf = LocalePartBuf([0u8; 50]);
        let applied = LocaleRefGetPartString(
            SYSTEM_LOCALE,
            LOCALE_PRIMARY_MASK,
            LOCALE_PART_CAP,
            &mut buf,
        ) == 0
            && format_apple_lang(&mut buf.0).is_some_and(|lang| {
                access::os_setenv(c"LANG", lang, true);
                set_locale(LC_ALL, c"");
                true
            });
        if applied {
            numeric_c();
        } else {
            crate::logging::log_line(
                LOGLVL_ERR,
                c"lang_init",
                line!(),
                true,
                format_args!("$LANG is empty and the macOS primary language cannot be inferred."),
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

        assert_eq!(parse_language_arg(c"mes \t en_US.UTF-8").3, c"en_US.UTF-8");
        assert_eq!(
            parse_language_arg(c"ctype"),
            (Some(1), LC_CTYPE, c"ctype ", c"")
        );
        assert_eq!(parse_language_arg(c"C"), (None, LC_ALL, c"", c"C"));
        let mut buf = [0u8; 50];
        buf[..5].copy_from_slice(b"en_US");
        assert_eq!(format_apple_lang(&mut buf), Some(c"en_US.UTF-8"));
        assert_eq!(format_apple_lang(&mut [0u8; 50]), None);
    }
}
