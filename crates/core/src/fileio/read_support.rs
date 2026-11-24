//! Buffer renaming, character conversion fallback and line preservation during reads.
#[cfg(windows)]
use crate::ffi::libc_ext::_close as close;
#[cfg(not(windows))]
use crate::ffi::libc_ext::close;
use crate::storage::memline::reovim_ml_get_length;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    autocmd::{
        dispatch::{DispatchHost, reovim_autocmd_apply, reovim_autocmd_do},
        groups::reovim_autocmd_group_exists,
    },
    ex_eval::{ExceptionHost, reovim_aborting},
    filesystem::{operations::reovim_os_remove, reovim_os_open},
    message::{Host as MessageHost, reovim_msg},
    options::field,
    storage::memline::{
        Host as Lines, reovim_ml_append_current, reovim_ml_delete_current, reovim_ml_get_buf,
    },
    value::{
        expression::evaluator::vars::reovim_vars_charconvert,
        window::{WindowHost, reovim_do_modelines, reovim_setfname},
    },
};
use core::{ffi::c_void, ptr};

#[repr(transparent)]
pub(crate) struct ReadHost(pub(super) u8);
impl ReadHost {
    #[inline(always)]
    pub(crate) fn messages(&self) -> *const MessageHost {
        &raw const crate::decoration_provider::reovim_message_core_host
    }
    #[inline(always)]
    pub(crate) fn dispatch(&self) -> *const DispatchHost {
        &raw const crate::autocmd::retired::reovim_autocmd_dispatch_host
    }
    #[inline(always)]
    pub(crate) fn exceptions(&self) -> *const ExceptionHost {
        &raw const crate::ex_eval::retired::reovim_ex_exception_host
    }
    #[inline(always)]
    pub(crate) fn lines(&self) -> *const Lines {
        &raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST.0
    }
    #[inline(always)]
    pub(super) const fn events(&self) -> [i32; 4] {
        [
            super::retired::EVENT_BUFDELETE,
            super::retired::EVENT_BUFWIPEOUT,
            super::retired::EVENT_BUFNEW,
            super::retired::EVENT_BUFADD,
        ]
    }
}

impl ReadHost {
    pub(super) unsafe fn autocmd_did_filetype(&self, buffer: *mut c_void) -> *mut bool {
        // The autocommand engine records FileType execution separately from b_did_filetype.
        unsafe { field(buffer, crate::autocmd::engine::BUFFER[3]) }
    }
    pub(crate) unsafe fn windows(&self) -> &WindowHost {
        unsafe { &*(*(*self.messages()).options()).windows() }
    }
    pub(super) unsafe extern "C-unwind" fn convert(
        &self,
        name: *mut u8,
        enc: *mut u8,
        fd: *mut i32,
    ) -> *mut u8 {
        unsafe {
            let m = &*self.messages();
            let mut temp = crate::filesystem::tempdir::tempname();
            let error = if temp.is_null() {
                Some(0)
            } else {
                close(*fd);
                *fd = -1;
                if reovim_vars_charconvert(enc, c"utf-8".as_ptr().cast(), name, temp, m.vars()) == 0
                {
                    Some(1)
                } else {
                    *fd = reovim_os_open(temp, super::retired::O_RDONLY, 0);
                    (*fd < 0).then_some(2)
                }
            };
            if let Some(code) = error {
                reovim_msg(super::retired::read_conversion_error(code), 0, m);
                if !temp.is_null() {
                    reovim_os_remove(temp);
                    reovim_xfree(temp.cast(), m.allocation());
                    temp = ptr::null_mut();
                }
            }
            if *fd < 0 {
                *fd = reovim_os_open(name, super::retired::O_RDONLY, 0);
            }
            temp
        }
    }
    pub(super) unsafe extern "C-unwind" fn set_name(&self, name: *mut u8, short: *mut u8) -> i32 {
        unsafe {
            let w = self.windows();
            let orig = *w.current_buf();
            let apply = |event| {
                reovim_autocmd_apply(
                    event,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    *w.current_buf(),
                    self.dispatch(),
                );
            };
            if *field::<i32>(orig, crate::value::window::BUF_LISTED) != 0 {
                apply(self.events()[0]);
            }
            apply(self.events()[1]);
            if reovim_aborting(self.exceptions()) {
                return 0;
            }
            if *w.current_buf() != orig {
                super::retired::read_changed_error();
                return 0;
            }
            if reovim_setfname(*w.current_buf(), name, short, false, w) != 0 {
                *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_FLAGS) |=
                    super::retired::BF_NOTEDITED;
            }
            apply(self.events()[2]);
            if *field::<i32>(*w.current_buf(), crate::value::window::BUF_LISTED) != 0 {
                apply(self.events()[3]);
            }
            if reovim_aborting(self.exceptions()) {
                return 0;
            }
            if **field::<*mut u8>(*w.current_buf(), crate::value::window::BUFFER_FILETYPE) == 0 {
                if reovim_autocmd_group_exists(c"filetypedetect".as_ptr().cast(), ptr::null()) {
                    // Group parsing can temporarily terminate the input.
                    let mut args = *b"filetypedetect BufRead\0";
                    reovim_autocmd_do(args.as_mut_ptr(), false, ptr::null_mut(), self.dispatch());
                }
                reovim_do_modelines(0, w);
            }
            1
        }
    }
    pub(crate) unsafe extern "C-unwind" fn move_lines(
        &self,
        from: *mut c_void,
        to: *mut c_void,
    ) -> i32 {
        unsafe {
            let w = self.windows();
            let saved = *w.current_buf();
            *w.current_buf() = to;
            let mut n = 1;
            let mut ok = 1;
            while n <= *field::<i32>(from, crate::value::window::BUF_LINES) {
                let copy = reovim_xmemdupz(
                    reovim_ml_get_buf(from, n, self.lines()).cast(),
                    reovim_ml_get_length(from, n, self.lines()) as usize,
                    (*self.messages()).allocation(),
                );
                ok = reovim_ml_append_current(n - 1, copy.cast(), 0, 0, self.lines());
                reovim_xfree(copy.cast(), (*self.messages()).allocation());
                if ok == 0 {
                    break;
                }
                n += 1;
            }
            if ok != 0 {
                *w.current_buf() = from;
                let mut n = *field::<i32>(from, crate::value::window::BUF_LINES);
                while n > 0 {
                    if reovim_ml_delete_current(n, 0, self.lines()) == 0 {
                        ok = 0;
                        break;
                    }
                    n -= 1;
                }
            }
            *w.current_buf() = saved;
            ok
        }
    }
}
