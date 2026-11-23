//! Full write/saveas, overwrite, readonly and write-all controllers.
use super::{
    buffer_commands::{BufferReference, reovim_cmd_check_filename, reovim_cmd_write_all},
    display::{DisplayHost, reovim_not_exiting},
    lifecycle::reovim_cmd_before_quit_all,
    normal::NormalCommandHost,
    ranges::{Exarg, lines, read},
    write_commands::{WriteHost, reovim_write_disabled, reovim_write_mkdir, reovim_write_writable},
};
use crate::allocation::{reovim_xfree, reovim_xmalloc};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct WriteControllerHost {
    pub write: *const WriteHost,
    pub normal: *const NormalCommandHost,
    pub display: *const DisplayHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub unix: bool,
    pub write_any: *const i32,
    pub cpoptions: *const *mut u8,
    pub directory: *const *mut u8,
    pub error_silent: *const i32,
    pub path_size: usize,
    pub format_prompt: unsafe extern "C" fn(*mut u8, *mut u8, *mut u8),
    pub fix_name: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub alternate: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32) -> *mut c_void,
    pub find_name: unsafe extern "C" fn(*mut u8) -> *mut c_void,
    pub dontwrite_message: unsafe extern "C-unwind" fn(*const c_void) -> bool,
    pub swap_name: unsafe extern "C" fn(*mut u8, *mut u8, *mut c_void, *mut u8) -> *mut u8,
    pub name_changed: unsafe extern "C-unwind" fn(*mut c_void),
    pub group_exists: unsafe extern "C" fn(*const u8) -> bool,
    pub do_autocmd: unsafe extern "C-unwind" fn(*mut u8, bool, *mut bool) -> i32,
    pub no_write_buffer: unsafe extern "C-unwind" fn(*mut c_void),
}
unsafe fn write_ctrl_error(kind: i32, text: *const u8, number: i64) {
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(
                    c"E45: 'readonly' option is set (add ! to override)"
                        .as_ptr()
                        .cast(),
                );
            }
            1 => {
                crate::message::semsg_fmt(
                    c"E505: \"%s\" is read-only (add ! to override)"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            2 => {
                crate::message::semsg_fmt(
                    c"E17: \"%s\" is a directory".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            3 => {
                crate::message::emsg(c"E13: File exists (add ! to override)".as_ptr().cast());
            }
            4 => {
                crate::message::semsg_fmt(
                    c"E768: Swap file exists: %s (:silent! overrides)"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            5 => {
                crate::message::emsg(c"E471: Argument required".as_ptr().cast());
            }
            6 => {
                crate::message::emsg(c"E139: File is loaded in another buffer".as_ptr().cast());
            }
            7 => {
                crate::message::emsg(c"E140: Use ! to write partial buffer".as_ptr().cast());
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E141: No file name for buffer %lld".as_ptr().cast(),
                    &[crate::message::FormatArg::Unsigned(number as u64)],
                );
            }
        }
    }
}
fn prompt_text(kind: i32) -> *mut u8 {
    let s = match kind {
        0 => c"Overwrite existing file \"%s\"?",
        1 => c"Swap file \"%s\" exists, overwrite anyway?",
        2 => c"'readonly' option is set for \"%s\".\nDo you wish to write anyway?",
        3 => c"File permissions of \"%s\" are read-only.\nIt may still be possible to write it.\nDo you wish to try?",
        _ => c"Write partial file?",
    };
    s.as_ptr().cast_mut().cast()
}
unsafe fn confirm_dialog(text: *mut u8) -> i32 {
    unsafe {
        crate::message::reovim_vim_dialog_yesno(
            0,
            ptr::null_mut(),
            text,
            2,
            (*crate::host_tables::ui()).messages,
        )
    }
}
unsafe fn id(h: &WriteControllerHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &WriteControllerHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn allocation(h: &WriteControllerHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*(*h.write).range).lookup).arguments).allocation }
}
unsafe fn confirmed(h: &WriteControllerHost) -> bool {
    unsafe {
        let b = &*(*h.write).buffers;
        *b.confirm != 0 || *b.modifier_flags & id(h, 0) != 0
    }
}
unsafe fn prompt(kind: i32, name: *mut u8, h: &WriteControllerHost) -> bool {
    unsafe {
        let mut storage = mem::MaybeUninit::<[u8; 1000]>::uninit();
        let storage = storage.as_mut_ptr().cast::<u8>();
        (h.format_prompt)(storage, prompt_text(kind), name);
        confirm_dialog(storage) == id(h, 1)
    }
}
unsafe fn contains(text: *const u8, c: u8) -> bool {
    unsafe {
        let mut p = text;
        while *p != 0 {
            if *p == c {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
/// # Safety
/// Native filenames/options remain readable; dialogs may modify host state before forceit is written.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_check_readonly(
    force: *mut i32,
    buffer: *mut c_void,
    host: *const WriteControllerHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if *force == 0
            && (*field::<i32>(buffer, 0, h) != 0
                || (crate::filesystem::os_path_exists(*field(buffer, 1, h))
                    && crate::filesystem::reovim_os_file_is_writable(*field(buffer, 1, h)) == 0))
        {
            if confirmed(h) && !(*field::<*mut u8>(buffer, 2, h)).is_null() {
                if prompt(
                    if *field::<i32>(buffer, 0, h) != 0 {
                        2
                    } else {
                        3
                    },
                    *field(buffer, 2, h),
                    h,
                ) {
                    *force = 1;
                    return 0;
                }
                return 1;
            } else if *field::<i32>(buffer, 0, h) != 0 {
                write_ctrl_error(0, ptr::null(), 0);
            } else {
                write_ctrl_error(1, *field(buffer, 2, h), 0);
            }
            return 1;
        }
        0
    }
}
/// # Safety
/// Path and buffer follow Native overwrite checks; temporary directory/swap strings are freed on every branch.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_check_overwrite(
    e: *mut Exarg,
    buffer: *mut c_void,
    name: *mut u8,
    full: *mut u8,
    other: bool,
    host: *const WriteControllerHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let w = &*h.write;
        let r = &*w.range;
        let alloc = allocation(h);
        let flags = *field::<i32>(buffer, 3, h);
        if (other
            || (!crate::value::window::bt_nofilename(&*crate::host_tables::window(), buffer)
                && (flags & id(h, 2) != 0
                    || (flags & id(h, 3) != 0 && !contains(*h.cpoptions, id(h, 4) as u8))
                    || flags & id(h, 5) != 0)))
            && *h.write_any == 0
            && crate::filesystem::os_path_exists(full)
        {
            if (*e).forceit == 0 && (*e).append == 0 {
                if h.unix && crate::filesystem::os_isdir(full) {
                    write_ctrl_error(2, full, 0);
                    return 0;
                }
                if confirmed(h) {
                    if !prompt(0, name, h) {
                        return 0;
                    }
                    (*e).forceit = 1;
                } else {
                    write_ctrl_error(3, ptr::null(), 0);
                    return 0;
                }
            }
            if other && *h.error_silent == 0 {
                let directory = if **h.directory == 0 {
                    let dir = reovim_xmalloc(5, alloc).cast::<u8>();
                    *dir = b'.';
                    *dir.add(1) = 0;
                    dir
                } else {
                    let dir = reovim_xmalloc(h.path_size, alloc).cast::<u8>();
                    let mut source = *h.directory;
                    crate::options::copy_option_part(
                        &mut source,
                        dir,
                        h.path_size,
                        c",".as_ptr().cast_mut().cast(),
                    );
                    dir
                };
                let swap = (h.swap_name)(name, full, *r.buffer, directory);
                reovim_xfree(directory.cast(), alloc);
                if crate::filesystem::os_path_exists(swap) {
                    if confirmed(h) {
                        if !prompt(1, swap, h) {
                            reovim_xfree(swap.cast(), alloc);
                            return 0;
                        }
                        (*e).forceit = 1;
                    } else {
                        write_ctrl_error(4, swap, 0);
                        reovim_xfree(swap.cast(), alloc);
                        return 0;
                    }
                }
                reovim_xfree(swap.cast(), alloc);
            }
        }
        1
    }
}
/// # Safety
/// Write/autocommand callbacks may switch current buffers or names; each state probe is performed in original order.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_write(
    e: *mut Exarg,
    host: *const WriteControllerHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let w = &*h.write;
        let b = &*w.buffers;
        let r = &*w.range;
        let mut name = ptr::null_mut();
        let mut full = (*e).arg;
        let mut allocated = ptr::null_mut();
        let mut alternate = ptr::null_mut();
        let mut result = 0;
        if reovim_write_disabled(w) {
            return 0;
        }
        'write: {
            let other = if *full == 0 {
                if (*e).cmdidx == id(h, 6) {
                    write_ctrl_error(5, ptr::null(), 0);
                    break 'write;
                }
                false
            } else {
                name = full;
                allocated = (h.fix_name)(full);
                if !allocated.is_null() {
                    full = allocated;
                }
                (w.other_file)(full)
            };
            if other {
                alternate = if contains(*h.cpoptions, id(h, 7) as u8) || (*e).cmdidx == id(h, 6) {
                    (h.alternate)(full, name, 1)
                } else {
                    (h.find_name)(full)
                };
                if !alternate.is_null() && !(*field::<*mut c_void>(alternate, 4, h)).is_null() {
                    write_ctrl_error(6, ptr::null(), 0);
                    break 'write;
                }
            }
            if !other
                && ((h.dontwrite_message)(*r.buffer)
                    || reovim_cmd_check_filename(b) == 0
                    || (h.unix && reovim_write_writable(*field(*r.buffer, 1, h), w) == 0)
                    || reovim_check_readonly(&raw mut (*e).forceit, *r.buffer, h) != 0)
            {
                break 'write;
            }
            if !other {
                full = *field(*r.buffer, 1, h);
                name = *field(*r.buffer, 2, h);
                if ((*e).line1 != 1 || (*e).line2 != lines(r))
                    && (*e).forceit == 0
                    && (*e).append == 0
                    && *h.write_any == 0
                {
                    if confirmed(h) {
                        if confirm_dialog(prompt_text(4)) != id(h, 1) {
                            break 'write;
                        }
                        (*e).forceit = 1;
                    } else {
                        write_ctrl_error(7, ptr::null(), 0);
                        break 'write;
                    }
                }
            }
            if reovim_check_overwrite(e, *r.buffer, name, full, other, h) == 1 {
                if (*e).cmdidx == id(h, 6) && !alternate.is_null() {
                    let original = *r.buffer;
                    crate::autocmd::apply_autocmds(
                        id(h, 8),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *r.buffer,
                    );
                    crate::autocmd::apply_autocmds(
                        id(h, 8),
                        ptr::null(),
                        ptr::null(),
                        false,
                        alternate,
                    );
                    if *r.buffer != original || crate::ex_eval::aborting() {
                        break 'write;
                    }
                    for i in [2, 1, 5] {
                        name = *field(alternate, i, h);
                        *field::<*mut u8>(alternate, i, h) = *field(*r.buffer, i, h);
                        *field::<*mut u8>(*r.buffer, i, h) = name;
                    }
                    (h.name_changed)(*r.buffer);
                    crate::autocmd::apply_autocmds(
                        id(h, 9),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *r.buffer,
                    );
                    crate::autocmd::apply_autocmds(
                        id(h, 9),
                        ptr::null(),
                        ptr::null(),
                        false,
                        alternate,
                    );
                    if *field::<i32>(alternate, 6, h) == 0 {
                        *field::<i32>(alternate, 6, h) = 1;
                        crate::autocmd::apply_autocmds(
                            id(h, 10),
                            ptr::null(),
                            ptr::null(),
                            false,
                            alternate,
                        );
                    }
                    if *r.buffer != original || crate::ex_eval::aborting() {
                        break 'write;
                    }
                    if **field::<*mut u8>(*r.buffer, 7, h) == 0 {
                        if (h.group_exists)(c"filetypedetect".as_ptr().cast()) {
                            (h.do_autocmd)(
                                c"filetypedetect BufRead".as_ptr().cast_mut().cast(),
                                true,
                                ptr::null_mut(),
                            );
                        }
                        crate::value::window::frame::direct::do_modelines(0);
                    }
                    name = *field(*r.buffer, 5, h);
                }
                if reovim_write_mkdir(e, name, w) == 0 {
                    break 'write;
                }
                let missing = (*field::<*mut u8>(*r.buffer, 1, h)).is_null();
                result = (b.write_buffer)(
                    *r.buffer,
                    full,
                    name,
                    (*e).line1,
                    (*e).line2,
                    e,
                    (*e).append != 0,
                    (*e).forceit != 0,
                    true,
                    false,
                );
                if (*e).cmdidx == id(h, 6) && result == 1 {
                    *field::<i32>(*r.buffer, 0, h) = 0;
                    *w.redraw_tabline = true;
                }
                if (*e).cmdidx == id(h, 6) || missing {
                    crate::value::window::frame::direct::do_autochdir();
                }
            }
        }
        reovim_xfree(allocated.cast(), allocation(h));
        result
    }
}
/// # Safety
/// Buffer references are validated after writes/autocommands; iteration restarts exactly as Native when a buffer was deleted.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_wqall(e: *mut Exarg, host: *const WriteControllerHost) {
    unsafe {
        let h = &*host;
        let w = &*h.write;
        let b = &*w.buffers;
        let r = &*w.range;
        let mut errors = 0;
        let force = (*e).forceit;
        let exiting = *b.exiting;
        if matches_command((*e).cmdidx, h, &[11, 12]) {
            if reovim_cmd_before_quit_all(e, (*h.normal).lifecycle) == 0 {
                return;
            }
            *b.exiting = true;
        }
        let mut buffer = *r.first_buffer;
        while !buffer.is_null() {
            if *b.exiting
                && (*e).forceit == 0
                && !(*field::<*mut c_void>(buffer, 8, h)).is_null()
                && (*crate::host_tables::window()).job_running(*field::<i64>(buffer, 9, h) as u64)
            {
                (h.no_write_buffer)(buffer);
                errors += 1;
                buffer = read(buffer, 0, r);
                continue;
            } else if !(b.changed)(buffer) || (b.dontwrite)(buffer) {
                buffer = read(buffer, 0, r);
                continue;
            }
            if reovim_write_disabled(w) {
                errors += 1;
                break;
            }
            if (*field::<*mut u8>(buffer, 1, h)).is_null() {
                write_ctrl_error(8, ptr::null(), i64::from(read::<i32>(buffer, 3, r)));
                errors += 1;
            } else if reovim_check_readonly(&raw mut (*e).forceit, buffer, h) != 0
                || reovim_check_overwrite(
                    e,
                    buffer,
                    *field(buffer, 2, h),
                    *field(buffer, 1, h),
                    false,
                    h,
                ) == 0
            {
                errors += 1;
            } else {
                let mut reference = mem::MaybeUninit::<BufferReference>::uninit();
                (b.set_ref)(reference.as_mut_ptr(), buffer);
                if reovim_write_mkdir(e, *field(buffer, 2, h), w) == 0
                    || reovim_cmd_write_all(buffer, (*e).forceit != 0, b) == 0
                {
                    errors += 1;
                }
                if !(b.valid_ref)(reference.as_mut_ptr()) {
                    buffer = *r.first_buffer;
                }
            }
            (*e).forceit = force;
            buffer = read(buffer, 0, r);
        }
        if *b.exiting {
            if errors == 0 {
                crate::event::lifecycle::leave::getout(0);
            }
            reovim_not_exiting(exiting, h.display);
        }
    }
}
unsafe fn matches_command(command: i32, h: &WriteControllerHost, indices: &[usize]) -> bool {
    unsafe { indices.iter().any(|i| command == id(h, *i)) }
}

crate::foundations::layout!(
    reovim_write_controller_host_layout,
    WriteControllerHost {
        write,
        normal,
        display,
        offsets,
        ids,
        unix,
        write_any,
        cpoptions,
        directory,
        error_silent,
        path_size,
        format_prompt,
        fix_name,
        alternate,
        find_name,
        dontwrite_message,
        swap_name,
        name_changed,
        group_exists,
        do_autocmd,
        no_write_buffer
    }
);
