//! Add packages to runtimepath, then source plugins and filetype detectors in editor order.
use super::{
    cache::reovim_update_runtime_search_path_thread,
    search::{Visit, path_limit, search_path, visit_files},
    source::{AFTER, ALL, reovim_source_in_path_vim_lua, source_runtime_vim_lua},
};
use crate::{
    allocation::xfree, upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
    value::abi_types::Exarg,
};
use core::{ffi::CStr, ptr};
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
const ALL_DIRS: i32 = ALL | 2;
const NO_AFTER: i32 = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PackMode {
    AddOnly,
    LoadOnly,
    Both,
}
fn joined(base: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(base.len() + suffix.len() + 1);
    out.extend_from_slice(base);
    out.extend_from_slice(suffix);
    out.push(0);
    out
}
fn source_files(dir: &CStr, suffix: &[u8]) {
    let pattern = joined(dir.to_bytes(), suffix);
    let pattern = CStr::from_bytes_until_nul(&pattern).unwrap_or(c"");
    visit_files(pattern, 2, true, &mut |files, all| {
        super::source::source_vim_lua(files, all, ptr::null_mut());
    });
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
            do_cmdline_cmd(c"augroup filetypedetect");
            source_files(dir, b"/ftdetect/*");
            do_cmdline_cmd(c"augroup END");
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
            super::retired::with_rtp(|rtp_cstr| {
                let mut rtp = rtp_cstr.to_bytes();
                while !rtp.is_empty() {
                    let (_, consumed) = copy_option_part_bytes(rtp, b",", &mut buf);
                    let skip = skip_to_option_part_offset(&rtp[consumed..]);
                    rtp = &rtp[consumed + skip..];
                    // SAFETY: `buf` holds a NUL-terminated option part and `file` is a valid `CStr`.
                    if unsafe { crate::paths::native::fnamecmp(buf.as_ptr(), file.as_ptr().cast()) }
                        == 0
                    {
                        present = true;
                        break;
                    }
                }
            });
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
pub(super) fn reovim_pack_has_entries(pattern: &CStr) -> bool {
    reovim_features::completion::expand_files(pattern, 1).is_some_and(|files| !files.is_empty())
}
fn add_pack_start_dir(files: &[&CStr], all: bool) {
    let selected = if all {
        files
    } else {
        &files[..files.len().min(1)]
    };
    for &name in selected {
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
}
fn in_packages(name: Option<&CStr>, flags: i32, visit: &mut Visit<'_>) -> i32 {
    let packpath = reovim_base::option_values::PACKPATH.read();
    i32::from(search_path(&packpath, c"", name, flags, visit))
}
pub(super) fn reovim_add_pack_start_dirs() {
    in_packages(None, ALL_DIRS, &mut add_pack_start_dir);
}
pub(super) fn reovim_load_start_packages() {
    reovim_base::editor_globals::set_did_source_packages(true);
    for pattern in [c"pack/*/start/*", c"start/*"] {
        in_packages(Some(pattern), ALL_DIRS, &mut |files, all| {
            reovim_add_pack_plugins(false, files, all, PackMode::LoadOnly);
        });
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
fn prof_startup_message(msg: &CStr) {
    // SAFETY: `msg` is a static NUL-terminated profiling label on the main thread.
    unsafe {
        crate::upcalls_features::reovim_upcall_feat_prof_startup_message(
            msg.as_ptr().cast(),
            ptr::null(),
        );
    }
}

pub(crate) fn reovim_load_plugins() {
    if !super::retired::load_plugins() {
        return;
    }
    let pattern = c"plugin/**/*";
    let rtp_snapshot = if !reovim_base::editor_globals::did_source_packages() {
        let copy = super::retired::rtp_cstring();
        reovim_add_pack_start_dirs();
        Some(copy)
    } else {
        None
    };
    if let Some(ref path_cstr) = rtp_snapshot {
        reovim_source_in_path_vim_lua(path_cstr, pattern, ALL | NO_AFTER);
    } else {
        super::retired::with_rtp(|rtp| reovim_source_in_path_vim_lua(rtp, pattern, ALL | NO_AFTER));
    }
    drop(rtp_snapshot);
    prof_startup_message(c"loading rtp plugins");
    if !reovim_base::editor_globals::did_source_packages() {
        reovim_load_start_packages();
    }
    prof_startup_message(c"loading packages");
    source_runtime_vim_lua(pattern, ALL | AFTER);
    prof_startup_message(c"loading after plugins");
}
pub(crate) fn reovim_ex_packadd(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    let (forceit, arg) = unsafe {
        (
            (*e).forceit != 0,
            CStr::from_ptr((*e).arg.cast()).to_bytes(),
        )
    };
    let mode = if forceit {
        PackMode::AddOnly
    } else {
        PackMode::Both
    };
    let mut found = 1;
    if !reovim_base::editor_globals::did_source_packages() {
        let pattern = joined(b"pack/*/start/", arg);
        if let Ok(cstr) = CStr::from_bytes_with_nul(&pattern) {
            found = in_packages(Some(cstr), ALL_DIRS, &mut |files, all| {
                reovim_add_pack_plugins(false, files, all, mode);
            });
        }
    }
    let pattern = joined(b"pack/*/opt/", arg);
    if let Ok(cstr) = CStr::from_bytes_with_nul(&pattern) {
        in_packages(
            Some(cstr),
            ALL_DIRS | if found == 0 { 4 } else { 0 },
            &mut |files, all| {
                reovim_add_pack_plugins(true, files, all, mode);
            },
        );
    }
    reovim_update_runtime_search_path_thread(false);
}
