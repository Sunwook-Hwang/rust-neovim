//! Ex file read/recovery/edit and shada controllers borrow current Native storage.
use super::{
    operations::{OperationHost, cursor},
    ranges::{Exarg, RangeHost, lines, read},
    settings::SettingHost,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct FileHost {
    pub range: *const RangeHost,
    pub operations: *const OperationHost,
    pub settings: *const SettingHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub shada: *mut *mut u8,
    pub recovery: *mut bool,
    pub autowrite: *const i32,
    pub exmode: *const bool,
    pub cpoptions: *const *mut u8,
    pub alternate_read: u8,
    pub pressed_return: *mut bool,
    pub shada_read: unsafe extern "C-unwind" fn(*const u8, bool, bool) -> i32,
    pub shada_write: unsafe extern "C-unwind" fn(*const u8, bool) -> i32,
    pub changed: unsafe extern "C-unwind" fn(*mut c_void, i32) -> bool,
    pub set_name: unsafe extern "C-unwind" fn(*mut c_void, *mut u8, *mut u8, bool) -> i32,
    pub recover: unsafe extern "C-unwind" fn(bool),
    pub bang: unsafe extern "C-unwind" fn(i32, *mut Exarg, bool, bool, bool),
    pub save: unsafe extern "C" fn(i32, i32) -> i32,
    pub check_name: unsafe extern "C" fn() -> i32,
    pub read:
        unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, i32, i32, *mut Exarg, i32, bool) -> i32,
    pub alternate: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32) -> *mut c_void,
    pub aborting: unsafe extern "C" fn() -> bool,
    pub line: unsafe extern "C" fn(i32) -> *mut u8,
    pub save_delete: unsafe extern "C" fn(i32, i32) -> i32,
    pub delete: unsafe extern "C" fn(i32) -> i32,
    pub deleted_mark: unsafe extern "C" fn(i32, i32),
    pub redraw: unsafe extern "C" fn(i32),
    pub compare_name: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub other_file: unsafe extern "C" fn(*mut u8) -> bool,
    pub can_change: unsafe extern "C" fn(i32) -> bool,
    pub prompt: unsafe extern "C" fn(*mut c_void) -> bool,
    pub edit: unsafe extern "C-unwind" fn(*mut Exarg, *mut c_void),
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &FileHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets.add(i)).cast::<T>() }
}
unsafe fn buffer(h: &FileHost) -> *mut c_void {
    unsafe { *(*h.range).buffer }
}
unsafe fn id(h: &FileHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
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
        let saved = *h.shada;
        if **h.shada == 0 {
            *h.shada = c"'100".as_ptr().cast_mut().cast();
        }
        if (*e).cmdidx == id(h, 0) || (*e).cmdidx == id(h, 1) {
            (h.shada_read)((*e).arg, (*e).forceit != 0, false);
        } else {
            (h.shada_write)((*e).arg, (*e).forceit != 0);
        }
        *h.shada = saved;
    }
}
/// # Safety
/// Recovery/current buffer globals are reread across change/name/recovery callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_recover(e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        *h.recovery = true;
        let flags =
            if *h.autowrite != 0 { 1 } else { 0 } | 2 | if (*e).forceit != 0 { 4 } else { 0 } | 16;
        if !(h.changed)(buffer(h), flags)
            && (*(*e).arg == 0 || (h.set_name)(buffer(h), (*e).arg, ptr::null_mut(), true) == 1)
        {
            (h.recover)(true);
        }
        *h.recovery = false;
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
            (h.bang)(1, e, false, false, true);
            return;
        }
        if (h.save)((*e).line2, (*e).line2 + 1) == 0 {
            return;
        }
        let result = if *(*e).arg == 0 {
            if (h.check_name)() == 0 {
                return;
            }
            (h.read)(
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
            if contains(*h.cpoptions, h.alternate_read) {
                (h.alternate)((*e).arg, (*e).arg, 1);
            }
            (h.read)(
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
            if !(h.aborting)() {
                (h.error)(0, (*e).arg);
            }
        } else {
            if empty && *h.exmode {
                let line = if (*e).line2 == 0 { lines(&*h.range) } else { 1 };
                if *(h.line)(line) == 0 && (h.save_delete)(line, 1) == 1 {
                    (h.delete)(line);
                    let p = cursor(&*h.operations);
                    if (*p).line > 1 && (*p).line >= line {
                        (*p).line -= 1;
                    }
                    (h.deleted_mark)(line, 1);
                }
            }
            (h.redraw)(id(h, 7));
        }
    }
}
/// # Safety
/// Native filename/file-id storage is borrowed without ownership transfer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_other_file(
    number: i32,
    name: *mut u8,
    host: *const FileHost,
) -> bool {
    unsafe {
        let h = &*host;
        if number != 0 {
            return number != read::<i32>(buffer(h), 3, &*h.range);
        }
        if name.is_null() {
            return true;
        }
        if *name == 0 {
            return false;
        }
        let short = field::<*mut u8>(buffer(h), 4, h);
        if !field::<bool>(buffer(h), 5, h) && !short.is_null() && *short != 0 {
            return (h.compare_name)(name, short) != 0;
        }
        (h.other_file)(name)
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
            && !(h.can_change)((*e).forceit)
        {
            return;
        }
        if (h.prompt)(buffer(h)) && (*e).cmdidx == id(h, 5) && *(*e).arg == 0 {
            (h.error)(1, ptr::null());
            return;
        }
        (h.edit)(e, ptr::null_mut());
    }
}
/// # Safety
/// Swap storage is borrowed only for the message callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_swapname(_e: *mut Exarg, host: *const FileHost) {
    unsafe {
        let h = &*host;
        let m = read::<*mut c_void>(buffer(h), 2, &*h.range);
        if m.is_null() || field::<*mut u8>(m, 3, h).is_null() {
            (h.error)(2, ptr::null());
        } else {
            ((*h.settings).message)(field(m, 3, h), 0);
        }
    }
}
/// # Safety
/// Host exposes the Native pressed-return flag.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_pressedreturn(host: *const FileHost) -> bool {
    unsafe { *(*host).pressed_return }
}
/// # Safety
/// Host exposes the writable Native pressed-return flag.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_pressedreturn(value: bool, host: *const FileHost) {
    unsafe {
        *(*host).pressed_return = value;
    }
}

crate::foundations::layout!(
    reovim_ex_files_host_layout,
    FileHost {
        range,
        operations,
        settings,
        offsets,
        ids,
        shada,
        recovery,
        autowrite,
        exmode,
        cpoptions,
        alternate_read,
        pressed_return,
        shada_read,
        shada_write,
        changed,
        set_name,
        recover,
        bang,
        save,
        check_name,
        read,
        alternate,
        aborting,
        line,
        save_delete,
        delete,
        deleted_mark,
        redraw,
        compare_name,
        other_file,
        can_change,
        prompt,
        edit,
        error
    }
);
