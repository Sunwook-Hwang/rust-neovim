//! Add packages to runtimepath, then source plugins and filetype detectors in editor order.
use super::{
    cache::reovim_update_runtime_search_path_thread,
    search::{native_paths, path_limit, reovim_do_in_path, reovim_gen_expand_wildcards_and_cb},
    source::{
        AFTER, ALL, Callback, reovim_source_callback_vim_lua, reovim_source_in_path_vim_lua,
        reovim_source_runtime_vim_lua,
    },
};
use crate::{
    allocation::{xfree, xstrdup},
    command::{ranges::Exarg, services::reovim_do_cmdline_cmd},
    options::reovim_copy_option_part,
    profile::{StartupHost, reovim_startup_message},
    value::expression::evaluator::reovim_eval_to_number,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const ALL_DIRS: i32 = ALL | 2;
const NO_AFTER: i32 = 64;
static ADD_ONLY: u8 = 1;
static LOAD_ONLY: u8 = 2;
static BOTH: u8 = 3;
use crate::{
    command::ex_docmd_retired::reovim_ex_service_host, options::retired::REOVIM_OPTION_HOST,
};

pub(crate) unsafe fn startup_host() -> *const StartupHost {
    crate::host_tables::startup_profile()
}
fn token(item: &'static u8) -> *mut c_void {
    ptr::from_ref(item).cast_mut().cast()
}
fn joined(base: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(base.len() + suffix.len() + 1);
    out.extend_from_slice(base);
    out.extend_from_slice(suffix);
    out.push(0);
    out
}
unsafe fn source_files(dir: &CStr, suffix: &[u8]) {
    unsafe {
        let mut pattern = joined(dir.to_bytes(), suffix);
        let mut arg = pattern.as_mut_ptr();
        reovim_gen_expand_wildcards_and_cb(
            1,
            &mut arg,
            2,
            true,
            reovim_source_callback_vim_lua,
            ptr::null_mut(),
        );
    }
}
unsafe extern "C" fn reovim_load_pack_plugin(opt: bool, fname: *mut u8) -> i32 {
    unsafe {
        let absolute = native_paths().fix_name(fname);
        let dir = CStr::from_ptr(absolute.cast());
        source_files(dir, b"/plugin/**/*");
        let mut expr = *b"g:did_load_filetypes\0";
        if opt && reovim_eval_to_number(
            &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host,
            expr.as_mut_ptr(),
            false,
        ) > 0
        {
            reovim_do_cmdline_cmd(
                c"augroup filetypedetect".as_ptr().cast(),
                &raw const reovim_ex_service_host,
            );
            source_files(dir, b"/ftdetect/*");
            reovim_do_cmdline_cmd(
                c"augroup END".as_ptr().cast(),
                &raw const reovim_ex_service_host,
            );
        }
        xfree(absolute.cast());
        1
    }
}
unsafe extern "C" fn reovim_add_pack_plugins(
    opt: bool,
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) {
    unsafe {
        let n = if all { count } else { count.min(1) };
        if cookie != token(&LOAD_ONLY) {
            let mut buf = vec![0u8; path_limit()];
            for i in 0..n {
                let file = *files.add(i as usize);
                let mut present = false;
                let mut cursor =
                    *(&raw const crate::startup::globals_retired::p_rtp).cast::<*mut u8>();
                while *cursor != 0 {
                    reovim_copy_option_part(
                        &mut cursor,
                        buf.as_mut_ptr(),
                        buf.len(),
                        c",".as_ptr().cast_mut().cast(),
                        &raw const REOVIM_OPTION_HOST.0,
                    );
                    if native_paths().fnamecmp(buf.as_ptr(), file) == 0 {
                        present = true;
                        break;
                    }
                }
                if !present && super::insert::reovim_add_pack_dir_to_rtp(file, false) == 0 {
                    return;
                }
            }
            if !all && n > 0 {
                return;
            }
        }
        if cookie != token(&ADD_ONLY) {
            for i in 0..n {
                reovim_load_pack_plugin(opt, *files.add(i as usize));
            }
        }
    }
}
unsafe extern "C" fn reovim_add_start_pack_plugins(
    n: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    unsafe {
        reovim_add_pack_plugins(false, n, files, all, cookie);
    }
    n > 0
}
unsafe extern "C" fn reovim_add_opt_pack_plugins(
    n: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    unsafe {
        reovim_add_pack_plugins(true, n, files, all, cookie);
    }
    n > 0
}
pub(super) unsafe extern "C" fn reovim_pack_has_entries(mut pattern: *mut u8) -> bool {
    unsafe {
        let mut num = 0;
        let mut files = ptr::null_mut();
        let paths = native_paths();
        if paths.gen_expand_wildcards(1, &mut pattern, &mut num, &mut files, 1) == 1 {
            paths.free_wild(num, files);
        }
        num > 0
    }
}
unsafe extern "C" fn reovim_add_pack_start_dir(
    n: i32,
    files: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    unsafe {
        for i in 0..if all { n } else { n.min(1) } {
            let name = CStr::from_ptr((*files.add(i as usize)).cast());
            for suffix in [b"/start/*".as_slice(), b"/pack/*/start/*"] {
                if name.count_bytes() + suffix.len() + 1 > path_limit() {
                    continue;
                }
                let mut pattern = joined(name.to_bytes(), suffix);
                if reovim_pack_has_entries(pattern.as_mut_ptr()) {
                    super::insert::reovim_add_pack_dir_to_rtp(pattern.as_mut_ptr(), true);
                }
            }
        }
        n > 1
    }
}
unsafe fn in_packages(name: *mut u8, flags: i32, callback: Callback, cookie: *mut c_void) -> i32 {
    unsafe {
        reovim_do_in_path(
            *(&raw const crate::startup::globals_retired::p_pp).cast::<*mut u8>(),
            c"".as_ptr().cast(),
            name,
            flags,
            callback,
            cookie,
        )
    }
}
pub(super) unsafe extern "C" fn reovim_add_pack_start_dirs() {
    unsafe {
        in_packages(
            ptr::null_mut(),
            ALL_DIRS,
            reovim_add_pack_start_dir,
            ptr::null_mut(),
        );
    }
}
pub(super) unsafe extern "C" fn reovim_load_start_packages() {
    unsafe {
        *(&raw mut crate::startup::globals_retired::did_source_packages).cast::<bool>() = true;
        for pattern in [c"pack/*/start/*", c"start/*"] {
            in_packages(
                pattern.as_ptr().cast_mut().cast(),
                ALL_DIRS,
                reovim_add_start_pack_plugins,
                token(&LOAD_ONLY),
            );
        }
        reovim_update_runtime_search_path_thread(false);
    }
}
pub(super) unsafe extern "C" fn reovim_ex_packloadall(e: *mut Exarg) {
    unsafe {
        if !*(&raw mut crate::startup::globals_retired::did_source_packages).cast::<bool>()
            || (*e).forceit != 0
        {
            reovim_add_pack_start_dirs();
            reovim_load_start_packages();
        }
    }
}
pub(super) unsafe extern "C" fn reovim_load_plugins() {
    unsafe {
        if *(&raw const crate::startup::globals_retired::p_lpl).cast::<i32>() == 0 {
            return;
        }
        #[cfg(feature = "steel")]
        if super::steel_loader::is_steel_startup_mode() {
            crate::script::steel_hooks::load_builtin_plugins();
        }
        let mut path = *(&raw const crate::startup::globals_retired::p_rtp).cast::<*mut u8>();
        let pattern = c"plugin/**/*".as_ptr().cast_mut().cast();
        let owns_path =
            !*(&raw mut crate::startup::globals_retired::did_source_packages).cast::<bool>();
        if owns_path {
            path = xstrdup(path);
            reovim_add_pack_start_dirs();
        }
        reovim_source_in_path_vim_lua(path, pattern, ALL | NO_AFTER);
        reovim_startup_message(
            c"loading rtp plugins".as_ptr().cast(),
            ptr::null(),
            startup_host(),
        );
        if owns_path {
            xfree(path.cast());
        }
        if !*(&raw mut crate::startup::globals_retired::did_source_packages).cast::<bool>() {
            reovim_load_start_packages();
        }
        reovim_startup_message(
            c"loading packages".as_ptr().cast(),
            ptr::null(),
            startup_host(),
        );
        reovim_source_runtime_vim_lua(pattern, ALL | AFTER);
        reovim_startup_message(
            c"loading after plugins".as_ptr().cast(),
            ptr::null(),
            startup_host(),
        );
    }
}
pub(super) unsafe extern "C" fn reovim_ex_packadd(e: *mut Exarg) {
    unsafe {
        let mode = if (*e).forceit != 0 { &ADD_ONLY } else { &BOTH };
        let cookie = token(mode);
        let mut found = 1;
        if !*(&raw mut crate::startup::globals_retired::did_source_packages).cast::<bool>() {
            let mut pattern = joined(b"pack/*/start/", CStr::from_ptr((*e).arg.cast()).to_bytes());
            found = in_packages(
                pattern.as_mut_ptr(),
                ALL_DIRS,
                reovim_add_start_pack_plugins,
                cookie,
            );
        }
        let mut pattern = joined(b"pack/*/opt/", CStr::from_ptr((*e).arg.cast()).to_bytes());
        in_packages(
            pattern.as_mut_ptr(),
            ALL_DIRS | if found == 0 { 4 } else { 0 },
            reovim_add_opt_pack_plugins,
            cookie,
        );
        reovim_update_runtime_search_path_thread(false);
    }
}

pub(crate) unsafe fn load_plugins() {
    unsafe { reovim_load_plugins() }
}
