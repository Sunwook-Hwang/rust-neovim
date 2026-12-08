//! Add packages to runtimepath, then source plugins and filetype detectors in editor order.
use super::{
    cache::reovim_update_runtime_search_path_thread,
    search::{path_limit, reovim_do_in_path, reovim_gen_expand_wildcards_and_cb},
    source::{
        AFTER, ALL, Callback, reovim_source_callback_vim_lua, reovim_source_in_path_vim_lua,
        reovim_source_runtime_vim_lua,
    },
};
use crate::{
    allocation::xfree, options::reovim_copy_option_part,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd, value::abi_types::Exarg,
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
fn source_files(dir: &CStr, suffix: &[u8]) {
    let mut pattern = joined(dir.to_bytes(), suffix);
    let mut arg = pattern.as_mut_ptr();
    // SAFETY: `pattern` is NUL-terminated and wildcard expansion runs on the main editor thread.
    unsafe {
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
unsafe fn reovim_load_pack_plugin(opt: bool, fname: *mut u8) -> i32 {
    // SAFETY: `fname` is a valid NUL-terminated path on the main thread.
    unsafe {
        let absolute = crate::paths::native::fix_name(fname);
        let dir = CStr::from_ptr(absolute.cast());
        source_files(dir, b"/plugin/**/*");
        let mut expr = *b"g:did_load_filetypes\0";
        if opt
            && reovim_expr::value::expression::evaluator::reovim_eval_to_number(
                expr.as_mut_ptr(),
                false,
            ) > 0
        {
            do_cmdline_cmd(c"augroup filetypedetect".as_ptr().cast());
            source_files(dir, b"/ftdetect/*");
            do_cmdline_cmd(c"augroup END".as_ptr().cast());
        }
        xfree(absolute.cast());
        1
    }
}
unsafe fn reovim_add_pack_plugins(
    opt: bool,
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) {
    // SAFETY: `files` points to `count` valid NUL-terminated paths on the main thread.
    unsafe {
        let n = if all { count } else { count.min(1) };
        if cookie != token(&LOAD_ONLY) {
            let mut buf = vec![0u8; path_limit()];
            for i in 0..n {
                let file = *files.add(i as usize);
                let mut present = false;
                let mut cursor = *crate::startup::globals_retired::p_rtp
                    .get()
                    .cast_const()
                    .cast::<*mut u8>();
                while *cursor != 0 {
                    reovim_copy_option_part(
                        &mut cursor,
                        buf.as_mut_ptr(),
                        buf.len(),
                        c",".as_ptr().cast_mut().cast(),
                    );
                    if crate::paths::native::fnamecmp(buf.as_ptr(), file) == 0 {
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
pub(super) fn reovim_pack_has_entries(pattern: &CStr) -> bool {
    // SAFETY: `pattern` is a valid NUL-terminated glob pattern.
    unsafe {
        let mut pat = pattern.as_ptr().cast_mut().cast();
        let mut num = 0;
        let mut files = ptr::null_mut();
        if crate::paths::native::gen_expand_wildcards(1, &mut pat, &mut num, &mut files, 1) == 1 {
            crate::paths::native::free_wild(num, files);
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
                if let Ok(cstr) = CStr::from_bytes_with_nul(&pattern)
                    && reovim_pack_has_entries(cstr)
                {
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
            *crate::startup::globals_retired::p_pp
                .get()
                .cast_const()
                .cast::<*mut u8>(),
            c"".as_ptr().cast(),
            name,
            flags,
            callback,
            cookie,
        )
    }
}
pub(super) fn reovim_add_pack_start_dirs() {
    // SAFETY: Main-thread packpath traversal.
    unsafe {
        in_packages(
            ptr::null_mut(),
            ALL_DIRS,
            reovim_add_pack_start_dir,
            ptr::null_mut(),
        );
    }
}
pub(super) fn reovim_load_start_packages() {
    // SAFETY: Main-thread loading of start packages.
    unsafe {
        reovim_base::editor_globals::set_did_source_packages(true);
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
pub(crate) unsafe fn reovim_ex_packloadall(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` on the main thread.
    unsafe {
        if !reovim_base::editor_globals::did_source_packages() || (*e).forceit != 0 {
            reovim_add_pack_start_dirs();
            reovim_load_start_packages();
        }
    }
}
pub(crate) fn reovim_load_plugins() {
    // SAFETY: Main-thread startup plugin loading.
    unsafe {
        if *crate::startup::globals_retired::p_lpl
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
        {
            return;
        }
        let rtp = *crate::startup::globals_retired::p_rtp
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let pattern = c"plugin/**/*".as_ptr().cast_mut().cast();
        let mut owned_path = if !reovim_base::editor_globals::did_source_packages() {
            let copy = CStr::from_ptr(rtp.cast()).to_bytes_with_nul().to_vec();
            reovim_add_pack_start_dirs();
            Some(copy)
        } else {
            None
        };
        let path = owned_path.as_mut().map_or(rtp, Vec::as_mut_ptr);
        reovim_source_in_path_vim_lua(path, pattern, ALL | NO_AFTER);
        crate::upcalls_features::reovim_upcall_feat_prof_startup_message(
            c"loading rtp plugins".as_ptr().cast(),
            ptr::null(),
        );
        drop(owned_path);
        if !reovim_base::editor_globals::did_source_packages() {
            reovim_load_start_packages();
        }
        crate::upcalls_features::reovim_upcall_feat_prof_startup_message(
            c"loading packages".as_ptr().cast(),
            ptr::null(),
        );
        reovim_source_runtime_vim_lua(pattern, ALL | AFTER);
        crate::upcalls_features::reovim_upcall_feat_prof_startup_message(
            c"loading after plugins".as_ptr().cast(),
            ptr::null(),
        );
    }
}
pub(crate) unsafe fn reovim_ex_packadd(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    unsafe {
        let mode = if (*e).forceit != 0 { &ADD_ONLY } else { &BOTH };
        let cookie = token(mode);
        let mut found = 1;
        if !reovim_base::editor_globals::did_source_packages() {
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
