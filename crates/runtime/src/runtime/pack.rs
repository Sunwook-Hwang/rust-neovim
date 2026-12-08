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
    allocation::xfree,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd, value::abi_types::Exarg,
};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
const ALL_DIRS: i32 = ALL | 2;
const NO_AFTER: i32 = 64;
static ADD_ONLY: u8 = 1;
static LOAD_ONLY: u8 = 2;
static BOTH: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PackMode {
    AddOnly,
    LoadOnly,
    Both,
}

fn token(item: &'static u8) -> *mut c_void {
    ptr::from_ref(item).cast_mut().cast()
}
fn pack_mode(cookie: *mut c_void) -> PackMode {
    if cookie == token(&ADD_ONLY) {
        PackMode::AddOnly
    } else if cookie == token(&LOAD_ONLY) {
        PackMode::LoadOnly
    } else {
        PackMode::Both
    }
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
    reovim_gen_expand_wildcards_and_cb(
        1,
        &mut arg,
        2,
        true,
        reovim_source_callback_vim_lua,
        ptr::null_mut(),
    );
}
fn reovim_load_pack_plugin(opt: bool, fname: &CStr) -> i32 {
    // SAFETY: `fname` is a valid `CStr` path and FFI calls run on the main thread.
    unsafe {
        let absolute = crate::paths::native::fix_name(fname.as_ptr().cast_mut().cast());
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
fn reovim_add_pack_plugins(opt: bool, files: &[&CStr], all: bool, mode: PackMode) {
    let selected = if all {
        files
    } else {
        &files[..files.len().min(1)]
    };
    if mode != PackMode::LoadOnly {
        let mut buf = vec![0u8; path_limit()];
        for &file in selected {
            let mut present = false;
            // SAFETY: Main-thread read of global `p_rtp` via Safe Rust option-part splitting.
            unsafe {
                let mut rtp = CStr::from_ptr(
                    (*crate::startup::globals_retired::p_rtp
                        .get()
                        .cast_const()
                        .cast::<*const u8>())
                    .cast(),
                )
                .to_bytes();
                while !rtp.is_empty() {
                    let (_, consumed) = copy_option_part_bytes(rtp, b",", &mut buf);
                    let skip = skip_to_option_part_offset(&rtp[consumed..]);
                    rtp = &rtp[consumed + skip..];
                    if crate::paths::native::fnamecmp(buf.as_ptr(), file.as_ptr().cast()) == 0 {
                        present = true;
                        break;
                    }
                }
            }
            if !present && super::insert::reovim_add_pack_dir_to_rtp(file, false) == 0 {
                return;
            }
        }
        if !all && !selected.is_empty() {
            return;
        }
    }
    if mode != PackMode::AddOnly {
        for &file in selected {
            reovim_load_pack_plugin(opt, file);
        }
    }
}
unsafe extern "C" fn reovim_add_start_pack_plugins(
    n: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    let count = if all { n } else { n.min(1) }.max(0) as usize;
    // SAFETY: `files` points to `n` valid NUL-terminated path pointers.
    let paths: Vec<&CStr> = unsafe {
        (0..count)
            .map(|i| CStr::from_ptr((*files.add(i)).cast()))
            .collect()
    };
    reovim_add_pack_plugins(false, &paths, all, pack_mode(cookie));
    n > 0
}
unsafe extern "C" fn reovim_add_opt_pack_plugins(
    n: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    let count = if all { n } else { n.min(1) }.max(0) as usize;
    // SAFETY: `files` points to `n` valid NUL-terminated path pointers.
    let paths: Vec<&CStr> = unsafe {
        (0..count)
            .map(|i| CStr::from_ptr((*files.add(i)).cast()))
            .collect()
    };
    reovim_add_pack_plugins(true, &paths, all, pack_mode(cookie));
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
    let count = if all { n } else { n.min(1) }.max(0) as usize;
    // SAFETY: `files` points to `n` valid NUL-terminated C strings.
    let names: Vec<&CStr> = unsafe {
        slice::from_raw_parts(files, count)
            .iter()
            .map(|&p| CStr::from_ptr(p.cast()))
            .collect()
    };
    for name in names {
        for suffix in [b"/start/*".as_slice(), b"/pack/*/start/*"] {
            if name.count_bytes() + suffix.len() + 1 > path_limit() {
                continue;
            }
            let pattern = joined(name.to_bytes(), suffix);
            if let Ok(cstr) = CStr::from_bytes_with_nul(&pattern)
                && reovim_pack_has_entries(cstr)
            {
                super::insert::reovim_add_pack_dir_to_rtp(cstr, true);
            }
        }
    }
    n > 1
}
fn in_packages(name: Option<&CStr>, flags: i32, callback: Callback, cookie: *mut c_void) -> i32 {
    let name_ptr = name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: Main-thread read of global `p_pp`; `callback` and `cookie` are valid for this module's handlers.
    unsafe {
        reovim_do_in_path(
            *crate::startup::globals_retired::p_pp
                .get()
                .cast_const()
                .cast::<*mut u8>(),
            c"".as_ptr().cast(),
            name_ptr,
            flags,
            callback,
            cookie,
        )
    }
}
pub(super) fn reovim_add_pack_start_dirs() {
    in_packages(None, ALL_DIRS, reovim_add_pack_start_dir, ptr::null_mut());
}
pub(super) fn reovim_load_start_packages() {
    reovim_base::editor_globals::set_did_source_packages(true);
    for pattern in [c"pack/*/start/*", c"start/*"] {
        in_packages(
            Some(pattern),
            ALL_DIRS,
            reovim_add_start_pack_plugins,
            token(&LOAD_ONLY),
        );
    }
    reovim_update_runtime_search_path_thread(false);
}
pub(crate) fn reovim_ex_packloadall(e: *mut Exarg) {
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
        let pattern = c"plugin/**/*";
        let owned_path = if !reovim_base::editor_globals::did_source_packages() {
            let copy = CStr::from_ptr(rtp.cast()).to_bytes_with_nul().to_vec();
            reovim_add_pack_start_dirs();
            Some(copy)
        } else {
            None
        };
        let path_cstr = owned_path.as_deref().map_or_else(
            || Ok(CStr::from_ptr(rtp.cast())),
            CStr::from_bytes_with_nul,
        );
        if let Ok(path_cstr) = path_cstr {
            reovim_source_in_path_vim_lua(path_cstr, pattern, ALL | NO_AFTER);
        }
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
        reovim_source_runtime_vim_lua(pattern.as_ptr().cast_mut().cast(), ALL | AFTER);
        crate::upcalls_features::reovim_upcall_feat_prof_startup_message(
            c"loading after plugins".as_ptr().cast(),
            ptr::null(),
        );
    }
}
pub(crate) fn reovim_ex_packadd(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    unsafe {
        let mode = if (*e).forceit != 0 { &ADD_ONLY } else { &BOTH };
        let cookie = token(mode);
        let arg = CStr::from_ptr((*e).arg.cast()).to_bytes();
        let mut found = 1;
        if !reovim_base::editor_globals::did_source_packages() {
            let pattern = joined(b"pack/*/start/", arg);
            if let Ok(cstr) = CStr::from_bytes_with_nul(&pattern) {
                found = in_packages(Some(cstr), ALL_DIRS, reovim_add_start_pack_plugins, cookie);
            }
        }
        let pattern = joined(b"pack/*/opt/", arg);
        if let Ok(cstr) = CStr::from_bytes_with_nul(&pattern) {
            in_packages(
                Some(cstr),
                ALL_DIRS | if found == 0 { 4 } else { 0 },
                reovim_add_opt_pack_plugins,
                cookie,
            );
        }
        reovim_update_runtime_search_path_thread(false);
    }
}
