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
    filesystem::{operations::reovim_os_remove, reovim_os_open},
    message::reovim_msg,
    options::field,
    storage::memline::{reovim_ml_append_current, reovim_ml_delete_current, reovim_ml_get_buf},
    upcalls_features::reovim_upcall_feat_ex_aborting,
    value::window::{reovim_do_modelines, reovim_setfname},
};
use core::{ffi::c_void, ptr};

#[inline(always)]
pub(super) const fn events() -> [i32; 4] {
    [
        super::retired::EVENT_BUFDELETE,
        super::retired::EVENT_BUFWIPEOUT,
        super::retired::EVENT_BUFNEW,
        super::retired::EVENT_BUFADD,
    ]
}

pub(super) unsafe fn autocmd_did_filetype(buffer: *mut c_void) -> *mut bool {
    // The autocommand engine records FileType execution separately from b_did_filetype.
    unsafe { field(buffer, crate::autocmd::engine::BUFFER[3]) }
}
pub(crate) unsafe fn convert(name: *mut u8, enc: *mut u8, fd: *mut i32) -> *mut u8 {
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
            reovim_msg(super::retired::read_conversion_error(code), 0);
            if !temp.is_null() {
                reovim_os_remove(temp);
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
pub(super) unsafe fn set_name(name: *mut u8, short: *mut u8) -> i32 {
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
        if *field::<i32>(orig, crate::value::window::BUF_LISTED) != 0 {
            apply(events()[0]);
        }
        apply(events()[1]);
        if reovim_upcall_feat_ex_aborting() {
            return 0;
        }
        if *crate::value::window::host::current_buf() != orig {
            super::retired::read_changed_error();
            return 0;
        }
        if reovim_setfname(
            *crate::value::window::host::current_buf(),
            name,
            short,
            false,
        ) != 0
        {
            *field::<i32>(
                *crate::value::window::host::current_buf(),
                crate::value::window::BUFFER_FLAGS,
            ) |= super::retired::BF_NOTEDITED;
        }
        apply(events()[2]);
        if *field::<i32>(
            *crate::value::window::host::current_buf(),
            crate::value::window::BUF_LISTED,
        ) != 0
        {
            apply(events()[3]);
        }
        if reovim_upcall_feat_ex_aborting() {
            return 0;
        }
        if **field::<*mut u8>(
            *crate::value::window::host::current_buf(),
            crate::value::window::BUFFER_FILETYPE,
        ) == 0
        {
            if reovim_autocmd_group_exists(c"filetypedetect".as_ptr().cast(), ptr::null()) {
                // Group parsing can temporarily terminate the input.
                let mut args = *b"filetypedetect BufRead\0";
                reovim_autocmd_do(args.as_mut_ptr(), false, ptr::null_mut());
            }
            reovim_do_modelines(0);
        }
        1
    }
}
pub(crate) unsafe fn move_lines(from: *mut c_void, to: *mut c_void) -> i32 {
    unsafe {
        let saved = *crate::value::window::host::current_buf();
        *crate::value::window::host::current_buf() = to;
        let mut n = 1;
        let mut ok = 1;
        while n <= *field::<i32>(from, crate::value::window::BUF_LINES) {
            let copy = reovim_xmemdupz(
                reovim_ml_get_buf(from, n).cast(),
                reovim_ml_get_length(from, n) as usize,
            );
            ok = reovim_ml_append_current(n - 1, copy.cast(), 0, 0);
            reovim_xfree(copy.cast());
            if ok == 0 {
                break;
            }
            n += 1;
        }
        if ok != 0 {
            *crate::value::window::host::current_buf() = from;
            let mut n = *field::<i32>(from, crate::value::window::BUF_LINES);
            while n > 0 {
                if reovim_ml_delete_current(n, 0) == 0 {
                    ok = 0;
                    break;
                }
                n -= 1;
            }
        }
        *crate::value::window::host::current_buf() = saved;
        ok
    }
}
