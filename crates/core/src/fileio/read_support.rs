//! Buffer renaming, character conversion fallback and line preservation during reads.
#[cfg(windows)]
use crate::ffi::libc_ext::_close as close;
#[cfg(not(windows))]
use crate::ffi::libc_ext::close;
use crate::storage::memline::reovim_ml_get_length;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    autocmd::{
        dispatch::{reovim_autocmd_apply, reovim_autocmd_do},
        groups::reovim_autocmd_group_exists,
    },
    filesystem::{operations::os_remove, reovim_os_open},
    message::reovim_msg,
    storage::memline::{reovim_ml_append_current, reovim_ml_delete_current, reovim_ml_get_buf},
    upcalls_features::reovim_upcall_feat_ex_aborting,
    value::window::{reovim_do_modelines, reovim_setfname},
};
use core::{ffi::CStr, ptr};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};

#[inline(always)]
pub(super) const fn events() -> [i32; 4] {
    [
        super::retired::EVENT_BUFDELETE,
        super::retired::EVENT_BUFWIPEOUT,
        super::retired::EVENT_BUFNEW,
        super::retired::EVENT_BUFADD,
    ]
}

pub(crate) unsafe fn convert(name: *mut u8, enc: *mut u8, fd: *mut i32) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated `name`/`enc` and writable `fd` on the main thread.
    unsafe {
        let mut temp = crate::filesystem::tempdir::tempname();
        let error = if temp.is_null() {
            Some(0)
        } else {
            close(*fd);
            *fd = -1;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_v_charconvert(
                enc,
                c"utf-8".as_ptr().cast(),
                name,
                temp,
            ) == 0
            {
                Some(1)
            } else {
                *fd = reovim_os_open(temp, super::retired::O_RDONLY, 0);
                (*fd < 0).then_some(2)
            }
        };
        if let Some(code) = error {
            reovim_msg(
                super::retired::read_conversion_error(code).as_ptr().cast(),
                0,
            );
            if !temp.is_null() {
                os_remove(CStr::from_ptr(temp.cast()));
                reovim_xfree(temp.cast());
                temp = ptr::null_mut();
            }
        }
        if *fd < 0 {
            *fd = reovim_os_open(name, super::retired::O_RDONLY, 0);
        }
        temp
    }
}
pub(super) fn set_name(name: Option<&CStr>, short: Option<&CStr>) -> bool {
    let name = name.map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast());
    let short = short.map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast());
    // SAFETY: Runs on the editor main thread; `name` and `short` are null or valid NUL-terminated C strings.
    unsafe {
        let orig = *crate::value::window::host::current_buf();
        let apply = |event| {
            reovim_autocmd_apply(
                event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *crate::value::window::host::current_buf(),
            );
        };
        if LiveBuffer::from_raw(orig).is_some_and(|b| b.read(buf::LISTED) != 0) {
            apply(events()[0]);
        }
        apply(events()[1]);
        if reovim_upcall_feat_ex_aborting() {
            return false;
        }
        if *crate::value::window::host::current_buf() != orig {
            super::retired::read_changed_error();
            return false;
        }
        if reovim_setfname(
            *crate::value::window::host::current_buf(),
            name,
            short,
            false,
        ) != 0
            && let Some(mut cur) =
                LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
        {
            let flags = cur.read(buf::FLAGS);
            cur.write(buf::FLAGS, flags | super::retired::BF_NOTEDITED);
        }
        apply(events()[2]);
        if LiveBuffer::from_raw(*crate::value::window::host::current_buf())
            .is_some_and(|b| b.read(buf::LISTED) != 0)
        {
            apply(events()[3]);
        }
        if reovim_upcall_feat_ex_aborting() {
            return false;
        }
        if LiveBuffer::from_raw(*crate::value::window::host::current_buf())
            .is_some_and(|b| *b.read(buf::FILETYPE) == 0)
        {
            if reovim_autocmd_group_exists(c"filetypedetect".as_ptr().cast(), ptr::null()) {
                // Group parsing can temporarily terminate the input.
                let mut args = *b"filetypedetect BufRead\0";
                reovim_autocmd_do(args.as_mut_ptr(), false, ptr::null_mut());
            }
            reovim_do_modelines(0);
        }
        true
    }
}
pub(super) fn move_lines(from: LiveBuffer<'_>, to: LiveBuffer<'_>) -> bool {
    let from_ptr = from.as_ptr();
    let to_ptr = to.as_ptr();
    // SAFETY: `from` and `to` are live `buf_T*` references on the editor main thread.
    unsafe {
        let saved = *crate::value::window::host::current_buf();
        *crate::value::window::host::current_buf() = to_ptr;
        let mut n = 1;
        let mut ok = true;
        while n <= from.read(buf::LINES) {
            let copy = reovim_xmemdupz(
                reovim_ml_get_buf(from_ptr, n).cast(),
                reovim_ml_get_length(from_ptr, n) as usize,
            );
            ok = reovim_ml_append_current(n - 1, copy.cast(), 0, 0) != 0;
            reovim_xfree(copy.cast());
            if !ok {
                break;
            }
            n += 1;
        }
        if ok {
            *crate::value::window::host::current_buf() = from_ptr;
            let mut n = from.read(buf::LINES);
            while n > 0 {
                if reovim_ml_delete_current(n, 0) == 0 {
                    ok = false;
                    break;
                }
                n -= 1;
            }
        }
        *crate::value::window::host::current_buf() = saved;
        ok
    }
}
