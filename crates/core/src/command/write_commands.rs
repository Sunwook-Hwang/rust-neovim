//! File naming, write dispatch and buffer transition policy live in Rust.
use super::{
    buffer_commands::{
        BufferCommandHost, BufferReference, reovim_cmd_autowrite, reovim_cmd_dialog_changed,
    },
    operations::{OperationHost, cursor},
    ranges::{Exarg, RangeHost, lines},
};
use crate::allocation::reovim_xfree;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct WriteHost {
    pub range: *const RangeHost,
    pub buffers: *const BufferCommandHost,
    pub operations: *const OperationHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub secure: *mut i32,
    pub sandbox: *const i32,
    pub new_buffer: *mut BufferReference,
    pub redraw_tabline: *mut bool,
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
    pub node_type: unsafe extern "C" fn(*const u8) -> i32,
    pub mkdir: unsafe extern "C" fn(*mut u8, i32) -> i32,
    pub changed: unsafe extern "C" fn() -> bool,
    pub no_filename: unsafe extern "C" fn(*const c_void) -> bool,
    pub exists: unsafe extern "C" fn(*const u8) -> bool,
    pub write: unsafe extern "C-unwind" fn(*mut Exarg) -> i32,
    pub bang: unsafe extern "C-unwind" fn(i32, *mut Exarg, bool, bool, bool),
    pub short_message: unsafe extern "C" fn(i32) -> bool,
    pub file_info: unsafe extern "C" fn(i32, i32, bool),
    pub autocmd: unsafe extern "C-unwind" fn(i32, *mut u8, *mut u8, bool, *mut c_void) -> bool,
    pub aborting: unsafe extern "C" fn() -> bool,
    pub set_name: unsafe extern "C-unwind" fn(*mut c_void, *mut u8, *mut u8, bool) -> i32,
    pub new_named: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, i32) -> *mut c_void,
    pub auto_directory: unsafe extern "C-unwind" fn(),
    pub can_set: unsafe extern "C-unwind" fn(i32) -> bool,
    pub text_locked: unsafe extern "C-unwind" fn() -> bool,
    pub buffer_locked: unsafe extern "C-unwind" fn() -> bool,
    pub expand: unsafe extern "C" fn(*mut c_void, *mut *mut u8, *mut *mut u8),
    pub other_file: unsafe extern "C" fn(*mut u8) -> bool,
    pub check_cursor: unsafe extern "C" fn(*mut c_void),
    pub edit: unsafe extern "C-unwind" fn(
        i32,
        *mut u8,
        *mut u8,
        *mut Exarg,
        i32,
        i32,
        *mut c_void,
    ) -> i32,
}
unsafe fn id(h: &WriteHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &WriteHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn buf(h: &WriteHost) -> *mut c_void {
    unsafe { *(*h.range).buffer }
}
unsafe fn win(h: &WriteHost) -> *mut c_void {
    unsafe { *(*h.range).window }
}
unsafe fn free(p: *mut u8, h: &WriteHost) {
    unsafe { reovim_xfree(p.cast(), (*(*(*h.range).lookup).arguments).allocation) }
}
/// # Safety
/// Host globals and callbacks must retain Native lifetimes across error reporting.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_secure(host: *const WriteHost) -> bool {
    unsafe {
        let h = &*host;
        if *h.secure != 0 {
            *h.secure = 2;
            (h.error)(0, ptr::null());
            return true;
        }
        if *h.sandbox != 0 {
            (h.error)(1, ptr::null());
            return true;
        }
        false
    }
}
/// # Safety
/// Name is a terminated Native path, borrowed by the filesystem and message services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_writable(
    name: *const u8,
    host: *const WriteHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if (h.node_type)(name) == id(h, 0) {
            (h.error)(2, name);
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Host refers to live writing options and error services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_disabled(host: *const WriteHost) -> bool {
    unsafe {
        let h = &*host;
        if *(*h.buffers).write != 0 {
            return false;
        }
        (h.error)(3, ptr::null());
        true
    }
}
/// # Safety
/// Name is owned by the Native allocator and consumed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_deleted(name: *mut u8, host: *const WriteHost) {
    unsafe {
        let h = &*host;
        (h.error)(
            4,
            if name.is_null() {
                c"".as_ptr().cast()
            } else {
                name
            },
        );
        free(name, h);
        (*h.new_buffer).buffer = ptr::null_mut();
        (*h.new_buffer).free_count = 0;
    }
}
/// # Safety
/// Exarg and name are valid for the synchronous filesystem callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_mkdir(
    e: *mut Exarg,
    name: *mut u8,
    host: *const WriteHost,
) -> i32 {
    unsafe {
        let h = &*host;
        i32::from((*e).mkdir_p == 0 || (h.mkdir)(name, 0o755) >= 0)
    }
}
/// # Safety
/// Buffer fields are re-read after Native services that may reenter the editor.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_update(e: *mut Exarg, host: *const WriteHost) {
    unsafe {
        let h = &*host;
        if (h.changed)()
            || (!(h.no_filename)(buf(h))
                && !(*slot::<*mut u8>(buf(h), 0, h)).is_null()
                && !(h.exists)(*slot::<*mut u8>(buf(h), 0, h)))
        {
            (h.write)(e);
        }
    }
}
/// # Safety
/// Exarg is mutable and all line counts come from the live current buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_write(e: *mut Exarg, host: *const WriteHost) {
    unsafe {
        let h = &*host;
        if (*e).cmdidx == id(h, 1) {
            (*e).line1 = 1;
            (*e).line2 = lines(&*h.range);
        }
        if (*e).usefilter != 0 {
            (h.bang)(1, e, false, true, false);
        } else {
            (h.write)(e);
        }
    }
}
/// # Safety
/// Command has a second character, as required by the Native command table.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_wnext(e: *mut Exarg, host: *const WriteHost) {
    unsafe {
        let h = &*host;
        let index = *slot::<i32>(win(h), 4, h);
        let next = if *(*e).cmd.add(1) == b'n' {
            index.wrapping_add((*e).line2)
        } else {
            index.wrapping_sub((*e).line2)
        };
        (*e).line1 = 1;
        (*e).line2 = lines(&*h.range);
        if (h.write)(e) != 0 {
            ((*h.buffers).argument_file)(e, next);
        }
    }
}
/// # Safety
/// Name and buffer ownership follow Native setfname/autocommand reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_rename(name: *mut u8, host: *const WriteHost) -> i32 {
    unsafe {
        let h = &*host;
        let original = buf(h);
        (h.autocmd)(id(h, 2), ptr::null_mut(), ptr::null_mut(), false, buf(h));
        if original != buf(h) || (h.aborting)() {
            return 0;
        }
        let full = *slot::<*mut u8>(buf(h), 0, h);
        let short = *slot::<*mut u8>(buf(h), 1, h);
        let display = *slot::<*mut u8>(buf(h), 2, h);
        *slot::<*mut u8>(buf(h), 0, h) = ptr::null_mut();
        *slot::<*mut u8>(buf(h), 1, h) = ptr::null_mut();
        if (h.set_name)(buf(h), name, ptr::null_mut(), true) == 0 {
            *slot::<*mut u8>(buf(h), 0, h) = full;
            *slot::<*mut u8>(buf(h), 1, h) = short;
            return 0;
        }
        *slot::<i32>(buf(h), 3, h) |= id(h, 4);
        if !display.is_null() && *display != 0 {
            let old = (h.new_named)(full, display, (*cursor(&*h.operations)).line, 0);
            if !old.is_null() && *(*h.buffers).modifier_flags & id(h, 5) == 0 {
                *slot::<i32>(win(h), 5, h) = *slot::<i32>(old, 6, h);
            }
        }
        free(full, h);
        free(short, h);
        (h.autocmd)(id(h, 3), ptr::null_mut(), ptr::null_mut(), false, buf(h));
        (h.auto_directory)();
        1
    }
}
/// # Safety
/// Exarg strings and live current buffer fields retain Native command lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_file(e: *mut Exarg, host: *const WriteHost) {
    unsafe {
        let h = &*host;
        if (*e).addr_count > 0 && (*(*e).arg != 0 || (*e).line2 > 0 || (*e).addr_count > 1) {
            (h.error)(5, ptr::null());
            return;
        }
        if *(*e).arg != 0 || (*e).addr_count == 1 {
            if reovim_write_rename((*e).arg, host) == 0 {
                return;
            }
            *h.redraw_tabline = true;
        }
        if *(*e).arg == 0 || !(h.short_message)(id(h, 6)) {
            (h.file_info)(0, 0, (*e).forceit != 0);
        }
    }
}
/// # Safety
/// Expanded filenames are owned by the Native allocator and editor callbacks may replace buffer/window.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_write_getfile(
    number: i32,
    mut full: *mut u8,
    mut short: *mut u8,
    set_mark: bool,
    line: i32,
    force: bool,
    host: *const WriteHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if !(h.can_set)(i32::from(force)) || (h.text_locked)() || (h.buffer_locked)() {
            return id(h, 7);
        }
        let mut owned = ptr::null_mut();
        let other = if number == 0 {
            (h.expand)(buf(h), &mut full, &mut short);
            owned = full;
            (h.other_file)(full)
        } else {
            number != *slot::<i32>(buf(h), 6, h)
        };
        if other {
            *(*h.buffers).no_wait += 1;
        }
        if other
            && !force
            && *slot::<i32>(buf(h), 7, h) == 1
            && !((*h.buffers).hide)(buf(h))
            && (h.changed)()
            && reovim_cmd_autowrite(buf(h), force, h.buffers) == 0
        {
            if *(*h.buffers).confirm != 0 && *(*h.buffers).write != 0 {
                reovim_cmd_dialog_changed(buf(h), false, h.buffers);
            }
            if (h.changed)() {
                *(*h.buffers).no_wait -= 1;
                ((*h.buffers).no_write)();
                free(owned, h);
                return id(h, 8);
            }
        }
        if other {
            *(*h.buffers).no_wait -= 1;
        }
        if set_mark {
            ((*h.operations).mark)();
        }
        let result = if !other {
            if line != 0 {
                (*cursor(&*h.operations)).line = line;
            }
            (h.check_cursor)(win(h));
            ((*h.operations).begin)(id(h, 11));
            id(h, 9)
        } else {
            let flags = if ((*h.buffers).hide)(buf(h)) {
                id(h, 12)
            } else {
                0
            } + if force { id(h, 13) } else { 0 };
            if (h.edit)(number, full, short, ptr::null_mut(), line, flags, win(h)) == 1 {
                id(h, 10)
            } else {
                id(h, 7)
            }
        };
        free(owned, h);
        result
    }
}

crate::foundations::layout!(
    reovim_ex_write_writehost_layout,
    WriteHost {
        range,
        buffers,
        operations,
        offsets,
        ids,
        secure,
        sandbox,
        new_buffer,
        redraw_tabline,
        error,
        node_type,
        mkdir,
        changed,
        no_filename,
        exists,
        write,
        bang,
        short_message,
        file_info,
        autocmd,
        aborting,
        set_name,
        new_named,
        auto_directory,
        can_set,
        text_locked,
        buffer_locked,
        expand,
        other_file,
        check_cursor,
        edit
    }
);
