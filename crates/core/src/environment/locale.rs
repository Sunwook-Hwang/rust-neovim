//! Locale discovery, message language and the :language command.
use super::access;
use crate::allocation::xfree;
#[cfg(not(windows))]
use crate::allocation::{xmalloc, xmemdupz};
use crate::paths::{path_tail, path_tail_with_sep};
use crate::text::{
    reovim_text_skiptowhite, reovim_text_skipwhite, reovim_text_strlcat, reovim_text_strlcpy,
};
use crate::value::{
    expression::evaluator::{reovim_set_vim_var_string, vars::reovim_vars_get_string},
    window::reovim_maketitle,
};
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

unsafe extern "C" {
    fn setlocale(category: i32, locale: *const u8) -> *mut u8;
    fn set_helplang_default(name: *const u8);
    fn time_msg(mesg: *const u8, start: *const c_void);
    #[cfg(target_vendor = "apple")]
    fn LocaleRefGetPartString(locale: *const c_void, mask: u32, max_len: u32, out: *mut u8) -> i32;
}

unsafe fn get_locale_val(category: i32) -> *mut u8 {
    unsafe { setlocale(category, ptr::null()) }
}

unsafe fn is_valid_mess_lang(name: *const u8) -> bool {
    unsafe {
        !name.is_null() && (*name).is_ascii_alphabetic() && (*name.add(1)).is_ascii_alphabetic()
    }
}

/// # Safety
/// Returns a static/C-library locale string pointer or NULL per Neovim's `get_mess_lang`.
#[unsafe(export_name = "get_mess_lang")]
pub unsafe extern "C" fn get_mess_lang() -> *mut u8 {
    unsafe {
        let name = get_locale_val(if LC_MESSAGES >= 0 {
            LC_MESSAGES
        } else {
            LC_COLLATE
        });
        if is_valid_mess_lang(name) {
            name
        } else {
            ptr::null_mut()
        }
    }
}

unsafe fn get_mess_env() -> *mut u8 {
    unsafe {
        if LC_MESSAGES >= 0 {
            return get_locale_val(LC_MESSAGES);
        }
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
#[unsafe(export_name = "set_lang_var")]
pub unsafe extern "C" fn set_lang_var() {
    unsafe {
        let eval =
            &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
        reovim_set_vim_var_string(eval, VV_CTYPE, get_locale_val(LC_CTYPE), -1);
        reovim_set_vim_var_string(eval, VV_LANG, get_mess_env(), -1);
        reovim_set_vim_var_string(eval, VV_LC_TIME, get_locale_val(LC_TIME), -1);
        reovim_set_vim_var_string(eval, VV_COLLATE, get_locale_val(LC_COLLATE), -1);
    }
}

unsafe fn numeric_c() {
    unsafe {
        if LC_NUMERIC >= 0 {
            setlocale(LC_NUMERIC, c"C".as_ptr().cast());
        }
    }
}

/// # Safety
/// Initializes process locale per Neovim's `init_locale`.
#[unsafe(export_name = "init_locale")]
pub unsafe extern "C" fn init_locale() {
    unsafe {
        setlocale(LC_ALL, c"".as_ptr().cast());
        numeric_c();
        let mut path = vec![0u8; MAXPATHL];
        let start = path.as_mut_ptr();
        reovim_text_strlcpy(
            start,
            reovim_vars_get_string(
                VV_PROGPATH,
                &raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host,
            ),
            MAXPATHL,
        );
        *path_tail_with_sep(start) = 0;
        let tail = path_tail(start);
        reovim_text_strlcpy(
            tail,
            c"share/locale".as_ptr().cast(),
            MAXPATHL - tail.offset_from(start) as usize,
        );
        if !(*(&raw const crate::startup::globals_retired::time_fd).cast::<*mut c_void>()).is_null()
        {
            time_msg(c"locale set".as_ptr().cast(), ptr::null());
        }
    }
}

const CATEGORIES: [(&CStr, &CStr); 4] = [
    (c"messages", c"messages "),
    (c"ctype", c"ctype "),
    (c"time", c"time "),
    (c"collate", c"collate "),
];

unsafe fn prefix_eq_ignore_ascii(left: *const u8, right: *const u8, len: usize) -> bool {
    unsafe {
        for i in 0..len {
            let a = *left.add(i);
            let b = *right.add(i);
            if !a.eq_ignore_ascii_case(&b) {
                return false;
            }
            if a == 0 {
                return true;
            }
        }
        true
    }
}

/// # Safety
/// `eap` points to a valid `exarg_T` whose first field is `char *arg`.
#[unsafe(export_name = "ex_language")]
pub unsafe extern "C" fn ex_language(eap: *mut *mut u8) {
    unsafe {
        let arg = *eap;
        let end = reovim_text_skiptowhite(arg);
        let len = end.offset_from(arg) as usize;
        let selection = if len >= 3 {
            CATEGORIES
                .iter()
                .position(|(name, _)| prefix_eq_ignore_ascii(arg, name.as_ptr().cast(), len))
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
        reovim_maketitle(
            (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast(),
        );
    }
}

static mut AVAILABLE: *mut *mut u8 = ptr::null_mut();
static mut COUNT: usize = 0;
#[cfg(not(windows))]
static mut CHECKED: bool = false;

#[cfg(not(windows))]
unsafe fn find_locales(count: *mut usize) -> *mut *mut u8 {
    unsafe {
        let output = crate::os_shell::reovim_get_cmd_output(
            c"locale -a".as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            SHELL_OPT_SILENT,
            ptr::null_mut(),
        );
        if output.is_null() {
            return ptr::null_mut();
        }
        let lines = CStr::from_ptr(output.cast())
            .to_bytes()
            .split(|&b| b == b'\n')
            .filter(|s| !s.is_empty());
        let len = lines.clone().count();
        let array = xmalloc((len + 1) * size_of::<*mut u8>()).cast::<*mut u8>();
        for (i, line) in lines.enumerate() {
            *array.add(i) = xmemdupz(line.as_ptr().cast(), line.len()).cast();
        }
        *array.add(len) = ptr::null_mut();
        xfree(output.cast());
        if !count.is_null() {
            *count = len;
        }
        array
    }
}

unsafe fn init_locales() {
    #[cfg(not(windows))]
    unsafe {
        if !CHECKED {
            CHECKED = true;
            AVAILABLE = find_locales(&raw mut COUNT);
        }
    }
}

pub(crate) unsafe fn reovim_free_locales() {
    unsafe {
        if AVAILABLE.is_null() {
            return;
        }
        for index in 0..COUNT {
            xfree((*AVAILABLE.add(index)).cast());
        }
        xfree(AVAILABLE.cast());
        AVAILABLE = ptr::null_mut();
        COUNT = 0;
    }
}

/// # Safety
/// Frees cached locale strings during editor shutdown per Neovim's `free_locales`.
#[unsafe(export_name = "free_locales")]
pub unsafe extern "C" fn free_locales() {
    unsafe { reovim_free_locales() }
}

/// # Safety
/// Callback for `ExpandGeneric()` per Neovim's `get_locales`.
#[unsafe(export_name = "get_locales")]
pub unsafe extern "C" fn get_locales(_xp: *mut c_void, index: i32) -> *mut u8 {
    unsafe {
        init_locales();
        if (index as usize) < COUNT {
            *AVAILABLE.add(index as usize)
        } else {
            ptr::null_mut()
        }
    }
}

/// # Safety
/// Callback for `ExpandGeneric()` per Neovim's `get_lang_arg`.
#[unsafe(export_name = "get_lang_arg")]
pub unsafe extern "C" fn get_lang_arg(xp: *mut c_void, index: i32) -> *mut u8 {
    if let Some((name, _)) = CATEGORIES.get(index as usize) {
        name.as_ptr().cast_mut().cast()
    } else if index >= 4 {
        unsafe { get_locales(xp, index - 4) }
    } else {
        ptr::null_mut()
    }
}

/// # Safety
/// Initializes `$LANG` from macOS primary language when unset per Neovim's `lang_init`.
#[unsafe(export_name = "lang_init")]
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
