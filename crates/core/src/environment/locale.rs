//! Locale discovery, message language and the :language command.
use super::access;
#[cfg(not(windows))]
use crate::allocation::xfree;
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
const VV_COLLATE: i32 = 90;
const SHELL_OPT_SILENT: i32 = 8;
#[cfg(target_vendor = "apple")]
const LOGLVL_ERR: i32 = 4;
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

fn with_locale_val<R>(category: i32, f: impl FnOnce(Option<&CStr>) -> R) -> R {
    // SAFETY: Querying `setlocale(category, NULL)` on the main thread has no memory preconditions
    // and returns null or a valid NUL-terminated C string that remains live while `f` runs.
    let name = unsafe {
        let ptr = setlocale(category, ptr::null());
        (!ptr.is_null()).then(|| CStr::from_ptr(ptr.cast()))
    };
    f(name)
}

fn get_locale_val(category: i32) -> *mut u8 {
    with_locale_val(category, |name| {
        name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast())
    })
}

fn is_valid_mess_lang_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1].is_ascii_alphabetic()
}

/// Returns a static/C-library locale string pointer or NULL per Neovim's `get_mess_lang`.
pub extern "C" fn get_mess_lang() -> *mut u8 {
    let category = if LC_MESSAGES >= 0 {
        LC_MESSAGES
    } else {
        LC_COLLATE
    };
    with_locale_val(category, |name| match name {
        Some(s) if is_valid_mess_lang_bytes(s.to_bytes()) => s.as_ptr().cast_mut().cast(),
        _ => ptr::null_mut(),
    })
}

fn with_mess_env<R>(f: impl FnOnce(*mut u8) -> R) -> R {
    if LC_MESSAGES >= 0 {
        return f(get_locale_val(LC_MESSAGES));
    }
    for key in [c"LC_ALL", c"LC_MESSAGES"] {
        if let Some(mut value) = access::getenv_bytes(key) {
            value.push(0);
            return f(value.as_mut_ptr());
        }
    }
    if let Some(mut lang) = access::getenv_bytes(c"LANG")
        && !lang.first().is_some_and(u8::is_ascii_digit)
    {
        lang.push(0);
        return f(lang.as_mut_ptr());
    }
    f(get_locale_val(LC_CTYPE))
}

/// Updates `v:ctype`, `v:lang`, `v:lc_time`, and `v:collate` per Neovim's `set_lang_var`.
pub fn set_lang_var() {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VV_CTYPE, get_locale_val(LC_CTYPE), -1);
        with_mess_env(|lang| {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VV_LANG, lang, -1);
        });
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

/// Initializes process locale per Neovim's `init_locale`.
pub fn init_locale() {
    // SAFETY: Applies process locale from environment and reads main-thread `time_fd`.
    let has_time_fd = unsafe {
        setlocale(LC_ALL, c"".as_ptr().cast());
        !(*crate::startup::globals_retired::time_fd
            .get()
            .cast_const()
            .cast::<*mut c_void>())
        .is_null()
    };
    numeric_c();
    if has_time_fd {
        time_msg(c"locale set", ptr::null());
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

/// # Safety
/// `eap` points to a valid `exarg_T`.
pub unsafe extern "C-unwind" fn ex_language(eap: *mut crate::value::abi_types::Exarg) {
    // SAFETY: Caller guarantees `eap` points to a valid `exarg_T` with NUL-terminated `arg`.
    unsafe {
        let arg = CStr::from_ptr((*eap).arg.cast());
        let (selection, what, label, name) = parse_language_arg(arg);
        if name.is_empty() {
            let show = |mut current: *mut u8| {
                if current.is_null() || *current == 0 {
                    current = c"Unknown".as_ptr().cast_mut().cast();
                }
                crate::message::smsg_fmt(
                    0,
                    c"Current %slanguage: \"%s\"",
                    &[
                        crate::message::FormatArg::Str(label),
                        crate::message::FormatArg::from_ptr(current),
                    ],
                );
            };
            if selection == Some(0) {
                with_mess_env(show);
            } else {
                show(get_locale_val(what));
            }
            return;
        }
        if what >= 0 {
            let locale = setlocale(what, name.as_ptr().cast());
            numeric_c();
            if locale.is_null() {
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
                set_helplang_default(name.as_ptr().cast());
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
pub fn reovim_free_locales() {
    LOCALES.with(|l| l.borrow_mut().clear());
}

/// # Safety
/// Frees cached locale strings during editor shutdown per Neovim's `free_locales`.
#[allow(dead_code)]
pub use reovim_free_locales as free_locales;

pub extern "C-unwind" fn get_locales(_xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    init_locales();
    LOCALES.with(|l| l.borrow().get_ptr(index))
}

/// Callback for `ExpandGeneric()` per Neovim's `get_lang_arg`.
pub extern "C-unwind" fn get_lang_arg(xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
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
        let mut buf = [0u8; 50];
        // SAFETY: `buf` is a 50-byte stack buffer; `LocaleRefGetPartString` writes up to 40 bytes.
        let applied = unsafe {
            LocaleRefGetPartString(ptr::null(), LOCALE_PRIMARY_MASK, 40, buf.as_mut_ptr()) == 0
                && format_apple_lang(&mut buf).is_some_and(|lang| {
                    access::os_setenv(c"LANG", lang, true);
                    setlocale(LC_ALL, c"".as_ptr().cast());
                    true
                })
        };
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
