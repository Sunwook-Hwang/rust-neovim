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
    expression::evaluator::{
        EvaluatorHost, reovim_set_vim_var_string,
        vars::{VarRuntimeHost, reovim_vars_get_string},
    },
    window::{WindowHost, reovim_maketitle},
};
use core::{ffi::CStr, ptr};

#[repr(C)]
struct Locales {
    all: i32,
    ctype: i32,
    time: i32,
    collate: i32,
    messages: i32,
    numeric: i32,
    v_ctype: i32,
    v_lang: i32,
    v_time: i32,
    v_collate: i32,
    v_progpath: i32,
    silent: i32,
    error_level: i32,
    maxpath: usize,
    message_counter: *mut i32,
    set: unsafe extern "C" fn(i32, *const u8) -> *mut u8,
    bind: unsafe extern "C" fn(*const u8),
    prefix: unsafe extern "C" fn(*const u8, *const u8, usize) -> bool,
    translation: unsafe extern "C" fn(*const u8) -> *const u8,
    primary: Option<unsafe extern "C" fn(*mut u8, u32) -> i32>,
}

unsafe extern "C" {
    static reovim_locale_settings: Locales;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_var_runtime_host: VarRuntimeHost;
    static reovim_window_host: WindowHost;
    fn set_helplang_default(name: *const u8);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_locale_val(category: i32) -> *mut u8 {
    unsafe { (reovim_locale_settings.set)(category, ptr::null()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_is_valid_mess_lang(name: *const u8) -> bool {
    unsafe {
        !name.is_null() && (*name).is_ascii_alphabetic() && (*name.add(1)).is_ascii_alphabetic()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_mess_lang() -> *mut u8 {
    unsafe {
        let h = &reovim_locale_settings;
        let name = reovim_get_locale_val(if h.messages >= 0 {
            h.messages
        } else {
            h.collate
        });
        if reovim_is_valid_mess_lang(name) {
            name
        } else {
            ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_mess_env() -> *mut u8 {
    unsafe {
        let h = &reovim_locale_settings;
        if h.messages >= 0 {
            return reovim_get_locale_val(h.messages);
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
            reovim_get_locale_val(h.ctype)
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_set_lang_var() {
    unsafe {
        let h = &reovim_locale_settings;
        let eval = &raw const reovim_evaluator_host;
        reovim_set_vim_var_string(eval, h.v_ctype, reovim_get_locale_val(h.ctype), -1);
        reovim_set_vim_var_string(eval, h.v_lang, reovim_get_mess_env(), -1);
        reovim_set_vim_var_string(eval, h.v_time, reovim_get_locale_val(h.time), -1);
        reovim_set_vim_var_string(eval, h.v_collate, reovim_get_locale_val(h.collate), -1);
    }
}

unsafe fn numeric_c() {
    unsafe {
        let h = &reovim_locale_settings;
        if h.numeric >= 0 {
            (h.set)(h.numeric, c"C".as_ptr().cast());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_init_locale() {
    unsafe {
        let h = &reovim_locale_settings;
        (h.set)(h.all, c"".as_ptr().cast());
        numeric_c();
        let mut path = vec![0u8; h.maxpath];
        let start = path.as_mut_ptr();
        reovim_text_strlcpy(
            start,
            reovim_vars_get_string(h.v_progpath, &raw const reovim_var_runtime_host),
            h.maxpath,
        );
        *path_tail_with_sep(start) = 0;
        let tail = path_tail(start);
        reovim_text_strlcpy(
            tail,
            c"share/locale".as_ptr().cast(),
            h.maxpath - tail.offset_from(start) as usize,
        );
        (h.bind)(start);
    }
}

const CATEGORIES: [(&CStr, &CStr); 4] = [
    (c"messages", c"messages "),
    (c"ctype", c"ctype "),
    (c"time", c"time "),
    (c"collate", c"collate "),
];

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_ex_language(arg: *mut u8) {
    unsafe {
        let h = &reovim_locale_settings;
        let end = reovim_text_skiptowhite(arg);
        let len = end.offset_from(arg) as usize;
        let selection = if len >= 3 {
            CATEGORIES
                .iter()
                .position(|(name, _)| (h.prefix)(arg, name.as_ptr().cast(), len))
        } else {
            None
        };
        let (what, label, name) = if let Some(i) = selection {
            (
                [h.messages, h.ctype, h.time, h.collate][i],
                CATEGORIES[i].1,
                reovim_text_skipwhite(end),
            )
        } else {
            (h.all, c"", arg)
        };
        if *name == 0 {
            let mut current = if selection == Some(0) {
                reovim_get_mess_env()
            } else {
                reovim_get_locale_val(what)
            };
            if current.is_null() || *current == 0 {
                current = c"Unknown".as_ptr().cast_mut().cast();
            }
            crate::message::smsg_fmt(
                0,
                (h.translation)(c"Current %slanguage: \"%s\"".as_ptr().cast()),
                &[
                    crate::message::FormatArg::Str(label.as_ptr().cast()),
                    crate::message::FormatArg::Str(current),
                ],
            );
            return;
        }
        if what >= 0 {
            let locale = (h.set)(what, name);
            numeric_c();
            if locale.is_null() {
                crate::message::semsg_fmt(
                    (h.translation)(c"E197: Cannot set language to \"%s\"".as_ptr().cast()),
                    &[crate::message::FormatArg::Str(name)],
                );
                return;
            }
        }
        if !h.message_counter.is_null() {
            *h.message_counter = (*h.message_counter).wrapping_add(1);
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
        reovim_set_lang_var();
        reovim_maketitle(&raw const reovim_window_host);
    }
}

static mut AVAILABLE: *mut *mut u8 = ptr::null_mut();
static mut COUNT: usize = 0;
#[cfg(not(windows))]
static mut CHECKED: bool = false;

#[cfg(not(windows))]
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_find_locales(count: *mut usize) -> *mut *mut u8 {
    unsafe {
        let output = crate::os_shell::reovim_get_cmd_output(
            c"locale -a".as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            reovim_locale_settings.silent,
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_init_locales() {
    #[cfg(not(windows))]
    unsafe {
        if !CHECKED {
            CHECKED = true;
            AVAILABLE = reovim_find_locales(&raw mut COUNT);
        }
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_free_locales() {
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_locales(index: i32) -> *mut u8 {
    unsafe {
        reovim_init_locales();
        if (index as usize) < COUNT {
            *AVAILABLE.add(index as usize)
        } else {
            ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_lang_arg(index: i32) -> *mut u8 {
    if let Some((name, _)) = CATEGORIES.get(index as usize) {
        name.as_ptr().cast_mut().cast()
    } else if index >= 4 {
        unsafe { reovim_get_locales(index - 4) }
    } else {
        ptr::null_mut()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_lang_init() {
    unsafe {
        let h = &reovim_locale_settings;
        let Some(primary) = h.primary else {
            return;
        };
        if access::reovim_os_env_exists(c"LANG".as_ptr().cast(), true) {
            return;
        }
        let mut buf = [0u8; 50];
        if primary(buf.as_mut_ptr(), 40) == 0 && buf[0] != 0 {
            let name = CStr::from_ptr(buf.as_ptr().cast()).to_bytes();
            if !name.windows(5).any(|s| s.eq_ignore_ascii_case(b"utf-8")) {
                reovim_text_strlcat(buf.as_mut_ptr(), c".UTF-8".as_ptr().cast(), 50);
            }
            access::reovim_os_setenv(c"LANG".as_ptr().cast(), buf.as_ptr(), 1);
            (h.set)(h.all, c"".as_ptr().cast());
            numeric_c();
        } else {
            crate::logging::log_cstr(
                h.error_level,
                ptr::null(),
                c"lang_init",
                line!(),
                true,
                c"$LANG is empty and the macOS primary language cannot be inferred.",
            );
        }
    }
}

pub(crate) unsafe fn init_locale() {
    unsafe { reovim_init_locale() }
}

pub(crate) unsafe fn set_lang_var() {
    unsafe { reovim_set_lang_var() }
}
