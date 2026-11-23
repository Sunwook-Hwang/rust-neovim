//! Apply a patch to a temporary copy, then open the result as a diff.
use super::{
    hunk::{os_remove, reovim_text_host},
    reovim_allocation_host,
    status::reovim_diff_tabs,
    update::{reovim_autocmd_dispatch_host, reovim_diff_update_host, vim_tempname},
    windows,
};
use crate::{
    allocation::reovim_xfree,
    autocmd::{dispatch, groups},
    command::{ranges::Exarg, services, write_commands},
    options::load,
    value::{
        expression::{evaluator::vars, text::reovim_vim_strsave_shellescape},
        window,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

unsafe extern "C" {
    fn reovim_diff_patch_has_output(path: *const u8) -> bool;
    fn call_shell(command: *mut u8, options: i32, extra: *mut u8) -> i32;
    static p_pex: *const u8;
    static reovim_var_runtime_host: vars::VarRuntimeHost;
    static reovim_write_host: write_commands::WriteHost;
    static reovim_autocmd_group_host: groups::GroupHost;
}
#[cfg(unix)]
unsafe extern "C" {
    fn os_dirname(path: *mut u8, size: usize) -> i32;
    fn os_chdir(path: *const u8) -> i32;
    fn vim_gettempdir() -> *const u8;
    fn shorten_fnames(force: i32);
    fn FullName_save(path: *const u8, force: bool) -> *mut u8;
}

struct TempFile(*mut u8);
impl Drop for TempFile {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                os_remove(self.0);
            }
            reovim_xfree(self.0.cast(), &raw const reovim_allocation_host);
        }
    }
}

unsafe fn bytes<'a>(name: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(name.cast()).to_bytes() }
}
unsafe fn error(code: i32) {
    unsafe {
        ((*reovim_diff_update_host.files).error)(code);
    }
}

#[cfg(unix)]
unsafe fn enter_tempdir() -> Option<Vec<u8>> {
    unsafe {
        let mut current = vec![0; reovim_diff_tabs.windows().path_size];
        if os_dirname(current.as_mut_ptr(), current.len()) != 1 || os_chdir(current.as_ptr()) != 0 {
            return None;
        }
        let temp = vim_gettempdir();
        os_chdir(if temp.is_null() {
            c"/tmp".as_ptr().cast()
        } else {
            temp
        });
        shorten_fnames(1);
        Some(current)
    }
}

unsafe fn apply(e: *mut Exarg, orig: *const u8, new: *mut u8) {
    unsafe {
        #[cfg(unix)]
        let full = FullName_save((*e).arg, false);
        #[cfg(unix)]
        let patch = if full.is_null() { (*e).arg } else { full };
        #[cfg(not(unix))]
        let patch = (*e).arg;
        let escaped =
            reovim_vim_strsave_shellescape(&raw const reovim_text_host, patch, true, true);
        #[cfg(unix)]
        let directory = enter_tempdir();
        if *p_pex != 0 {
            // The argument may have changed during directory handling.
            #[cfg(unix)]
            let patch = if full.is_null() { (*e).arg } else { full };
            vars::reovim_vars_patch(orig, patch, new, &raw const reovim_var_runtime_host);
        } else {
            let mut command = [
                b"patch -o ".as_slice(),
                bytes(new),
                b" ",
                bytes(orig),
                b" < ",
                bytes(escaped),
                b"\0",
            ]
            .concat();
            dispatch::reovim_autocmd_block(&raw const reovim_autocmd_dispatch_host);
            call_shell(command.as_mut_ptr(), 1, ptr::null_mut());
            dispatch::reovim_autocmd_unblock(&raw const reovim_autocmd_dispatch_host);
        }
        #[cfg(unix)]
        {
            if let Some(directory) = directory {
                if os_chdir(directory.as_ptr()) != 0 {
                    error(5);
                }
                shorten_fnames(1);
            }
            reovim_xfree(full.cast(), &raw const reovim_allocation_host);
        }
        reovim_xfree(escaped.cast(), &raw const reovim_allocation_host);
        for suffix in [b".orig\0".as_slice(), b".rej\0"] {
            os_remove([bytes(new), suffix].concat().as_ptr());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_ex_diffpatch(e: *mut Exarg) {
    unsafe {
        let w = reovim_diff_tabs.windows();
        let old = *w.current_win;
        let orig = TempFile(vim_tempname());
        let new = TempFile(vim_tempname());
        if orig.0.is_null() || new.0.is_null() {
            return;
        }
        let buf = *w.current_buf;
        if window::reovim_buf_write(
            buf,
            orig.0,
            ptr::null_mut(),
            1,
            load(buf, w.buf_lines),
            ptr::null_mut::<c_void>(),
            false,
            false,
            false,
            true,
            w,
        ) == 0
        {
            return;
        }
        apply(e, orig.0, new.0);
        if !reovim_diff_patch_has_output(new.0) {
            error(6);
            return;
        }
        let fname = load::<*const u8>(*w.current_buf, w.buf_fname);
        let name = (!fname.is_null()).then(|| [bytes(fname), b".new\0"].concat());
        if windows::open_patch(e, old, new.0)
            && let Some(mut name) = name
        {
            (*e).arg = name.as_mut_ptr();
            write_commands::reovim_ex_file(e, &raw const reovim_write_host);
            if groups::reovim_autocmd_group_exists(
                c"filetypedetect".as_ptr().cast(),
                &raw const reovim_autocmd_group_host,
            ) {
                services::reovim_do_cmdline_cmd(
                    c":doau filetypedetect BufRead".as_ptr().cast(),
                    &raw const windows::reovim_ex_service_host,
                );
            }
        }
    }
}
