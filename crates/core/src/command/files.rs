//! Ex file read/recovery/edit and shada controllers borrow current Native storage.
use super::{
    operations::{OperationHost, cursor},
    ranges::{Exarg, RangeHost, lines, read},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct FileHost(pub u8);
impl FileHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const super::ex_docmd_retired::reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn operations(&self) -> *const OperationHost {
        &raw const super::ex_docmd_retired::reovim_ex_operation_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        super::ex_docmd_retired::reovim_ex_file_offsets.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        super::ex_docmd_retired::reovim_ex_file_ids.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn shada(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_shada).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn recovery(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::recoverymode).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn autowrite(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_awa).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn exmode(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::exmode_active).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn cpoptions(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn alternate_read(&self) -> u8 {
        97
    }
    #[inline(always)]
    pub(crate) fn pressed_return(&self) -> *mut bool {
        &raw mut super::ex_docmd_retired::ex_pressedreturn
    }
    #[inline(always)]
    pub(crate) unsafe fn recover(&self, checkext: bool) {
        unsafe { crate::storage::memline::native::ml_recover(checkext) }
    }
    #[inline(always)]
    pub(crate) unsafe fn check_name(&self) -> i32 {
        unsafe { crate::command::ex_cmds_retired::retired_check_fname() }
    }
    #[inline(always)]
    pub(crate) unsafe fn line(&self, lnum: i32) -> *mut u8 {
        unsafe { crate::storage::memline::native::ml_get(lnum) }
    }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &FileHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets().add(i)).cast::<T>() }
}
unsafe fn buffer(h: &FileHost) -> *mut c_void {
    unsafe { *(*h.range()).buffer() }
}
unsafe fn id(h: &FileHost, i: usize) -> i32 {
    unsafe { *h.ids().add(i) }
}
unsafe fn contains(mut p: *const u8, b: u8) -> bool {
    unsafe {
        while *p != 0 {
            if *p == b {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
/// # Safety
/// Shada option is restored after Native read/write callbacks using original snapshot semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_shada(e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        let saved = *h.shada();
        if **h.shada() == 0 {
            *h.shada() = c"'100".as_ptr().cast_mut().cast();
        }
        if (*e).cmdidx == id(h, 0) || (*e).cmdidx == id(h, 1) {
            crate::shada::shada_read_everything((*e).arg, (*e).forceit != 0, false);
        } else {
            super::ex_docmd_retired::shada_write_file((*e).arg, (*e).forceit != 0);
        }
        *h.shada() = saved;
    }
}
/// # Safety
/// Recovery/current buffer globals are reread across change/name/recovery callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_recover(e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        *h.recovery() = true;
        let flags = if *h.autowrite() != 0 { 1 } else { 0 }
            | 2
            | if (*e).forceit != 0 { 4 } else { 0 }
            | 16;
        if !super::ex_docmd_retired::check_changed(buffer(h), flags)
            && (*(*e).arg == 0
                || crate::value::window::frame::direct::setfname(
                    buffer(h),
                    (*e).arg,
                    ptr::null_mut(),
                    true,
                ) == 1)
        {
            h.recover(true);
        }
        *h.recovery() = false;
    }
}
/// # Safety
/// File/undo/line services retain Native reentry and returned buffer lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_read(e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        let empty = field::<i32>(buffer(h), 0, h) & id(h, 6) != 0;
        if (*e).usefilter != 0 {
            super::ex_docmd_retired::do_bang(1, e, false, false, true);
            return;
        }
        if super::ex_docmd_retired::u_save((*e).line2, (*e).line2 + 1) == 0 {
            return;
        }
        let result = if *(*e).arg == 0 {
            if h.check_name() == 0 {
                return;
            }
            crate::fileio::read::readfile(
                field(buffer(h), 1, h),
                field(buffer(h), 2, h),
                (*e).line2,
                0,
                i32::MAX,
                e,
                0,
                false,
            )
        } else {
            if contains(*h.cpoptions(), h.alternate_read()) {
                super::ex_docmd_retired::setaltfname((*e).arg, (*e).arg, 1);
            }
            crate::fileio::read::readfile(
                (*e).arg,
                ptr::null_mut(),
                (*e).line2,
                0,
                i32::MAX,
                e,
                0,
                false,
            )
        };
        if result != 1 {
            if !crate::ex_eval::aborting() {
                crate::message::semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str((*e).arg)],
                );
            }
        } else {
            if empty && *h.exmode() {
                let line = if (*e).line2 == 0 {
                    lines(&*h.range())
                } else {
                    1
                };
                if *h.line(line) == 0 && super::ex_docmd_retired::u_savedel(line, 1) == 1 {
                    super::ex_docmd_retired::ml_delete(line);
                    let p = cursor(&*h.operations());
                    if (*p).line > 1 && (*p).line >= line {
                        (*p).line -= 1;
                    }
                    super::ex_docmd_retired::deleted_lines_mark(line, 1);
                }
            }
            crate::screen::reovim_redraw_curbuf_later(id(h, 7), crate::host_tables::screen());
        }
    }
}
/// # Safety
/// Native filename/file-id storage is borrowed without ownership transfer.
pub unsafe extern "C" fn reovim_ex_other_file(
    number: i32,
    name: *mut u8,
    host: *const FileHost,
) -> bool {
    unsafe {
        let h = &*host;
        if number != 0 {
            return number != read::<i32>(buffer(h), 3, &*h.range());
        }
        if name.is_null() {
            return true;
        }
        if *name == 0 {
            return false;
        }
        let short = field::<*mut u8>(buffer(h), 4, h);
        if !field::<bool>(buffer(h), 5, h) && !short.is_null() && *short != 0 {
            return super::ex_docmd_retired::path_fnamecmp(name, short) != 0;
        }
        super::ex_docmd_retired::otherfile(name)
    }
}
/// # Safety
/// Exarg and current buffer are reacquired after lock/prompt checks before editing.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_edit(e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        let filename = if (*e).cmdidx == id(h, 2) {
            ptr::null_mut()
        } else {
            (*e).arg
        };
        if (*e).cmdidx != id(h, 3)
            && (*e).cmdidx != id(h, 4)
            && reovim_ex_other_file(0, filename, host)
            && !super::ex_docmd_retired::check_can_set_curbuf_forceit((*e).forceit)
        {
            return;
        }
        if super::ex_docmd_retired::bt_prompt(buffer(h))
            && (*e).cmdidx == id(h, 5)
            && *(*e).arg == 0
        {
            crate::message::emsg(c"cannot :edit a prompt buffer".as_ptr().cast());
            return;
        }
        super::ex_docmd_retired::do_exedit(e, ptr::null_mut());
    }
}
/// # Safety
/// Swap storage is borrowed only for the message callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_swapname(_e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        let m = read::<*mut c_void>(buffer(h), 2, &*h.range());
        if m.is_null() || field::<*mut u8>(m, 3, h).is_null() {
            crate::message::smsg_bytes(0, b"No swap file");
        } else {
            crate::command::ex_docmd_retired::msg(field(m, 3, h), 0);
        }
    }
}
/// # Safety
/// Host exposes the Native pressed-return flag.
pub unsafe extern "C" fn reovim_get_pressedreturn(host: *const FileHost) -> bool {
    unsafe { *(*host).pressed_return() }
}
/// # Safety
/// Host exposes the writable Native pressed-return flag.
pub unsafe extern "C" fn reovim_set_pressedreturn(value: bool, host: *const FileHost) {
    unsafe {
        *(*host).pressed_return() = value;
    }
}
