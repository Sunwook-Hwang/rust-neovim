//! Apply a patch to a temporary copy, then open the result as a diff.
use super::{retired::diff_tabs, retired::diff_update_host, windows};
use crate::fileio::retired::c_shorten_fnames as shorten_fnames;
#[cfg(unix)]
use crate::filesystem::{
    chdir as os_chdir, operations::reovim_os_dirname as os_dirname, tempdir::get as vim_gettempdir,
};
use crate::{
    allocation::xfree,
    autocmd::{dispatch, groups},
    filesystem::{
        has_nonempty_file, operations::reovim_os_remove as os_remove,
        tempdir::tempname as vim_tempname,
    },
    options::load,
    os_shell::reovim_call_shell as call_shell,
    value::abi_types::Exarg,
    value::window,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

struct TempFile(*mut u8);
impl Drop for TempFile {
    fn drop(&mut self) {
        // SAFETY: `self.0` is null or a heap-allocated NUL-terminated path from `vim_tempname`.
        unsafe {
            if !self.0.is_null() {
                os_remove(self.0);
            }
            xfree(self.0.cast());
        }
    }
}

fn bytes<'a>(name: *const u8) -> &'a [u8] {
    if name.is_null() {
        &[]
    } else {
        // SAFETY: Non-null `name` is a valid NUL-terminated C string live for `'a`.
        unsafe { CStr::from_ptr(name.cast()).to_bytes() }
    }
}
fn error(code: i32) {
    (diff_update_host().files.error)(code);
}

#[cfg(unix)]
fn enter_tempdir() -> Option<Vec<u8>> {
    // SAFETY: Queries and changes working directory to tempdir on the main thread.
    unsafe {
        let mut current = vec![0; crate::value::window::PATH_SIZE];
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

fn apply(e: *mut Exarg, orig: *const u8, new: *mut u8) {
    // SAFETY: Caller passes live `Exarg` and valid NUL-terminated `orig`/`new` paths.
    unsafe {
        #[cfg(unix)]
        let full = crate::paths::full_name_save((*e).arg, false);
        #[cfg(unix)]
        let patch = if full.is_null() { (*e).arg } else { full };
        #[cfg(not(unix))]
        let patch = (*e).arg;
        let escaped = crate::upcalls_l4_eval::reovim_upcall_l4e_t_shellescape(patch, true, true);
        #[cfg(unix)]
        let directory = enter_tempdir();
        if **crate::startup::globals_retired::p_pex
            .get()
            .cast_const()
            .cast::<*const u8>()
            != 0
        {
            // The argument may have changed during directory handling.
            #[cfg(unix)]
            let patch = if full.is_null() { (*e).arg } else { full };
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_patch(orig, patch, new);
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
            dispatch::reovim_autocmd_block();
            call_shell(command.as_mut_ptr(), 1, ptr::null_mut());
            dispatch::reovim_autocmd_unblock();
        }
        #[cfg(unix)]
        {
            if let Some(directory) = directory {
                if os_chdir(directory.as_ptr()) != 0 {
                    error(5);
                }
                shorten_fnames(1);
            }
            xfree(full.cast());
        }
        xfree(escaped.cast());
        for suffix in [b".orig\0".as_slice(), b".rej\0"] {
            os_remove([bytes(new), suffix].concat().as_ptr());
        }
    }
}

pub unsafe extern "C" fn reovim_ex_diffpatch(e: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer on the main editor thread.
    unsafe {
        let old = *crate::value::window::host::current_win();
        let orig = TempFile(vim_tempname());
        let new = TempFile(vim_tempname());
        if orig.0.is_null() || new.0.is_null() {
            return;
        }
        let buf = *crate::value::window::host::current_buf();
        if window::reovim_buf_write(
            buf,
            orig.0,
            ptr::null_mut(),
            1,
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                .read(reovim_state::typed_refs::buf::LINES),
            ptr::null_mut::<c_void>(),
            false,
            false,
            false,
            true,
        ) == 0
        {
            return;
        }
        apply(e, orig.0, new.0);
        if !has_nonempty_file(new.0) {
            error(6);
            return;
        }
        let fname = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::FNAME)
        .cast_const();
        let name = (!fname.is_null()).then(|| [bytes(fname), b".new\0"].concat());
        if windows::open_patch(e, old, new.0)
            && let Some(mut name) = name
        {
            (*e).arg = name.as_mut_ptr();
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_file(e);
            if groups::reovim_autocmd_group_exists(
                c"filetypedetect".as_ptr().cast(),
                core::ptr::null(),
            ) {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                    c":doau filetypedetect BufRead".as_ptr().cast(),
                );
            }
        }
    }
}
