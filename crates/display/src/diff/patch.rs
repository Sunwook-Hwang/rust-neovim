//! Apply a patch to a temporary copy, then open the result as a diff.
use super::{retired::diff_update_host, windows};
use crate::fileio::retired::c_shorten_fnames as shorten_fnames;
#[cfg(unix)]
use crate::filesystem::{executable::os_chdir, tempdir::get as vim_gettempdir};
use crate::{
    allocation::xfree,
    autocmd::{dispatch, groups},
    filesystem::{has_nonempty_file, operations::os_remove, tempdir::tempname as vim_tempname},
    options::load,
    os_shell::reovim_call_shell as call_shell,
    value::abi_types::Exarg,
    value::window,
};
use core::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
};
use std::ffi::CString;

struct TempFile {
    raw: NonNull<u8>,
    path: CString,
}
impl TempFile {
    fn new() -> Option<Self> {
        // SAFETY: `vim_tempname` returns null or a caller-owned NUL-terminated heap path.
        unsafe {
            let raw = NonNull::new(vim_tempname())?;
            let path = CStr::from_ptr(raw.as_ptr().cast()).to_owned();
            Some(Self { raw, path })
        }
    }
    fn as_ptr(&self) -> *mut u8 {
        self.raw.as_ptr()
    }
    fn as_cstr(&self) -> &CStr {
        &self.path
    }
    fn as_bytes(&self) -> &[u8] {
        self.path.as_bytes()
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        os_remove(&self.path);
        // SAFETY: `self.raw` was allocated by `vim_tempname` and is freed once on drop.
        unsafe { xfree(self.raw.as_ptr().cast()) };
    }
}
fn error(code: i32) {
    (diff_update_host().files.error)(code);
}

#[cfg(unix)]
fn enter_tempdir() -> Option<CString> {
    let mut current = vec![0; crate::value::window::PATH_SIZE];
    let current = crate::runtime_rs::uv::os::current_dir(&mut current).ok()?;
    os_chdir(current).ok()?;
    let _ = os_chdir(vim_gettempdir().as_deref().unwrap_or(c"/tmp"));
    shorten_fnames(1);
    Some(current.to_owned())
}

fn apply(arg: &CStr, orig: &TempFile, new: &TempFile) {
    // SAFETY: `arg`, `orig`, and `new` are valid NUL-terminated paths; `full` and `escaped` are
    // freed locally before returning.
    unsafe {
        let arg_ptr: *const u8 = arg.as_ptr().cast();
        #[cfg(unix)]
        let full = crate::paths::full_name_save(arg_ptr, false);
        #[cfg(unix)]
        let patch = if full.is_null() {
            arg_ptr
        } else {
            full.cast_const()
        };
        #[cfg(not(unix))]
        let patch = arg_ptr;
        let escaped = crate::upcalls_l4_eval::reovim_upcall_l4e_t_shellescape(patch, true, true);
        #[cfg(unix)]
        let directory = enter_tempdir();
        if reovim_base::option_values::PATCHEXPR.first_byte() != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_patch(
                orig.as_ptr().cast_const(),
                patch,
                new.as_ptr().cast_const(),
            );
        } else {
            let escaped_bytes = if escaped.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(escaped.cast()).to_bytes()
            };
            let mut command = [
                b"patch -o ".as_slice(),
                new.as_bytes(),
                b" ",
                orig.as_bytes(),
                b" < ",
                escaped_bytes,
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
                if os_chdir(&directory).is_err() {
                    error(5);
                }
                shorten_fnames(1);
            }
            xfree(full.cast());
        }
        xfree(escaped.cast());
    }
    for suffix in [b".orig".as_slice(), b".rej"] {
        if let Ok(left) = CString::new([new.as_bytes(), suffix].concat()) {
            os_remove(&left);
        }
    }
}

pub unsafe extern "C-unwind" fn reovim_ex_diffpatch(e: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer on the main editor thread.
    unsafe {
        let old = *crate::value::window::host::current_win();
        let (Some(orig), Some(new)) = (TempFile::new(), TempFile::new()) else {
            return;
        };
        let buf = *crate::value::window::host::current_buf();
        if window::reovim_buf_write(
            buf,
            orig.as_ptr(),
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
        let arg = if (*e).arg.is_null() {
            c""
        } else {
            CStr::from_ptr((*e).arg.cast())
        };
        apply(arg, &orig, &new);
        if !has_nonempty_file(new.as_cstr()) {
            error(6);
            return;
        }
        let fname = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::FNAME)
        .cast_const();
        let name = (!fname.is_null())
            .then(|| [CStr::from_ptr(fname.cast()).to_bytes(), b".new\0"].concat());
        if windows::open_patch(e, old, new.as_ptr())
            && let Some(mut name) = name
        {
            (*e).arg = name.as_mut_ptr();
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_file(e);
            if groups::reovim_autocmd_group_exists(
                c"filetypedetect".as_ptr().cast(),
                core::ptr::null(),
            ) {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                    c":doau filetypedetect BufRead",
                );
            }
        }
    }
}
