//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_feature_host`, the `has()` feature
//! name list, its static callbacks and the `has()` table wrapper.
#![allow(non_upper_case_globals)]
use super::*;
use crate::decoration::{ApiArray, ApiError, ApiObject, ApiString};
use core::ffi::CStr;

use crate::value::expression::evaluator::funcs_retired::native::*;

#[repr(transparent)]
pub struct Names<const N: usize>([*const u8; N]);
// SAFETY: the list names static NUL-terminated literals and is never written.
unsafe impl<const N: usize> Sync for Names<N> {}

/// `(const char *)` copies of `list`.
const fn pointers<const N: usize>(list: &[&CStr]) -> [*const u8; N] {
    let mut out = [ptr::null(); N];
    let mut i = 0;
    while i < N {
        out[i] = list[i].as_ptr().cast();
        i += 1;
    }
    out
}

/// The `has()` features of this build, in `eval/funcs.c` order. Build-configuration macros
/// follow the REOVIM_RUST_CORE build: unibilium is required (`HAVE_UNIBILIUM`), libintl is
/// not used (`HAVE_WORKING_LIBINTL` unset), `HAVE_XATTR` is the Linux `sys/xattr.h` check,
/// and `CASE_INSENSITIVE_FILENAME` is set for Windows and macOS.
const FEATURES: &[&CStr] = &[
    #[cfg(target_os = "android")]
    c"android",
    #[cfg(any(
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    c"bsd",
    #[cfg(target_os = "hurd")]
    c"hurd",
    #[cfg(target_os = "linux")]
    c"linux",
    #[cfg(any(target_os = "solaris", target_os = "illumos"))]
    c"sun",
    #[cfg(unix)]
    c"unix",
    #[cfg(windows)]
    c"win32",
    #[cfg(all(windows, target_pointer_width = "64"))]
    c"win64",
    #[cfg(not(any(windows, target_os = "macos")))]
    c"fname_case",
    #[cfg(unix)]
    c"acl",
    c"autochdir",
    c"arabic",
    c"autocmd",
    c"browsefilter",
    c"byte_offset",
    c"cindent",
    c"cmdline_compl",
    c"cmdline_hist",
    c"cmdwin",
    c"comments",
    c"conceal",
    c"cursorbind",
    c"cursorshape",
    c"dialog_con",
    c"diff",
    c"digraphs",
    c"eval",
    c"ex_extra",
    c"extra_search",
    c"file_in_path",
    c"filterpipe",
    c"find_in_path",
    c"float",
    c"folding",
    #[cfg(unix)]
    c"fork",
    c"iconv",
    c"insert_expand",
    c"jumplist",
    c"keymap",
    c"lambda",
    c"langmap",
    c"libcall",
    c"linebreak",
    c"lispindent",
    c"listcmds",
    c"localmap",
    #[cfg(target_os = "macos")]
    c"mac",
    #[cfg(target_os = "macos")]
    c"macunix",
    #[cfg(target_os = "macos")]
    c"osx",
    #[cfg(target_os = "macos")]
    c"osxdarwin",
    c"menu",
    c"mksession",
    c"modify_fname",
    c"mouse",
    c"multi_byte",
    c"multi_lang",
    c"nanotime",
    c"num64",
    c"packages",
    c"path_extra",
    c"persistent_undo",
    c"profile",
    c"reltime",
    c"quickfix",
    c"rightleft",
    c"scrollbind",
    c"showcmd",
    c"cmdline_info",
    c"shada",
    c"signs",
    c"smartindent",
    c"startuptime",
    c"statusline",
    c"spell",
    c"syntax",
    #[cfg(not(unix))]
    c"system",
    c"tablineat",
    c"tag_binary",
    c"termguicolors",
    c"terminfo",
    c"termresponse",
    c"textobjects",
    c"timers",
    c"title",
    c"user-commands",
    c"user_commands",
    c"vartabs",
    c"vertsplit",
    c"vimscript-1",
    c"virtualedit",
    c"visual",
    c"visualextra",
    c"vreplace",
    c"wildignore",
    c"wildmenu",
    c"windows",
    c"winaltkeys",
    c"writebackup",
    #[cfg(target_os = "linux")]
    c"xattr",
    c"nvim",
];

const FEATURE_COUNT: usize = FEATURES.len();
#[unsafe(no_mangle)]
pub static reovim_feature_names: Names<FEATURE_COUNT> = Names(pointers(FEATURES));

/// `kNone` until the first `has("wsl")`.
#[unsafe(no_mangle)]
pub static mut reovim_feature_wsl_cache: i32 = -1;

/// Whether the kernel release names Microsoft (WSL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_feature_wsl_probe() -> bool {
    const CODE: &CStr = c"return vim.uv.os_uname()['release']:lower():match('microsoft')";
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let o: ApiObject = crate::lua::converter::executor::nlua_exec(
            ApiString {
                data: CODE.as_ptr().cast_mut().cast(),
                size: CODE.count_bytes(),
            },
            ptr::null(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
            funcs_retired::K_RET_NIL_BOOL,
            ptr::null_mut(),
            &mut err,
        );
        debug_assert!(err.kind == -1);
        // LUARET_TRUTHY
        o.kind == funcs_retired::K_OBJECT_TYPE_BOOLEAN && o.data.boolean
    }
}
/// `STRICMP(a, b)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_feature_compare(a: *const u8, b: *const u8) -> i32 {
    #[cfg(not(windows))]
    unsafe {
        strcasecmp(a, b)
    }
    #[cfg(windows)]
    unsafe {
        vim_stricmp(a, b)
    }
}
/// `STRNICMP(a, b, n)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_feature_prefix(a: *const u8, b: *const u8, n: usize) -> i32 {
    #[cfg(not(windows))]
    unsafe {
        strncasecmp(a, b, n)
    }
    #[cfg(windows)]
    unsafe {
        vim_strnicmp(a, b, n)
    }
}
/// `strtoul(p, end, 10)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_feature_unsigned(p: *const u8, end: *mut *mut u8) -> u64 {
    unsafe { strtoul(p, end, 10) as u64 }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for FeatureHost {}

#[unsafe(no_mangle)]
pub static reovim_feature_host: FeatureHost = FeatureHost {
    evaluator: &raw const reovim_evaluator_host,
    provider: &raw const reovim_provider_host,
    names: (&raw const reovim_feature_names).cast(),
    count: FEATURE_COUNT,
    unix: cfg!(unix),
    starting: &raw const starting,
    stdin_tty: &raw const stdin_isatty,
    stdout_tty: &raw const stdout_isatty,
    window: &raw const curwin,
    // VV_SHELL_ERROR
    shell_error: 6,
    compare: reovim_feature_compare,
    compare_prefix: reovim_feature_prefix,
    unsigned: reovim_feature_unsigned,
    integer: atoi,
    patch: has_vim_patch,
    version: has_nvim_version,
    gui: ui_gui_attached,
    syntax: syntax_present,
    wsl_cache: &raw mut reovim_feature_wsl_cache,
    wsl_probe: reovim_feature_wsl_probe,
};

funcs_retired::builtin_wrappers!(&raw const reovim_feature_host; f_has => super::reovim_f_has);
