//! Buffer editing and reloading policy, including reentrant autocommand recovery.
use super::{
    buffer_commands::{BufferReference, reovim_cmd_check_changed, reovim_cmd_check_filename},
    commandline::{CommandlineHost, reovim_do_cmdline},
    editing::EditingHost,
    operations::cursor,
    ranges::{Exarg, lines, read},
    write_controller::WriteControllerHost,
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::{reovim_aborting, reovim_should_abort},
    text::reovim_text_skipwhite,
    value::mbyte::Position,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct FileEditHost {
    pub editing: *const EditingHost,
    pub write: *const WriteControllerHost,
    pub commandline: *const CommandlineHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub insensitive: bool,
    pub scrolloff: *mut i64,
    pub startofline: *const i32,
    pub undo_reload: *const i64,
    pub keep_help: *const bool,
    pub swap_action: *mut i32,
    pub skip_redraw: *const bool,
    pub message_scrolled_ignore: *mut bool,
    pub command_window_type: *mut i32,
    pub command_window_buffer: *const *mut c_void,
    pub command_window: *mut *mut c_void,
    pub command_window_old: *mut *mut c_void,
    pub new_autocmd_buffer: *mut BufferReference,
    pub fix_case: unsafe extern "C" fn(*mut u8),
    pub reset_visual: unsafe extern "C-unwind" fn(),
    pub valid_any_window: unsafe extern "C" fn(*mut c_void) -> bool,
    pub valid_buffer: unsafe extern "C" fn(*mut c_void) -> bool,
    pub alternate_position: unsafe extern "C" fn(*mut c_void),
    pub last_position: unsafe extern "C" fn(*mut c_void) -> Position,
    pub deleted_message: unsafe extern "C-unwind" fn(*mut u8),
    pub copy_options: unsafe extern "C" fn(*mut c_void, i32),
    pub close: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, i32, bool, bool) -> bool,
    pub terminal_running: unsafe extern "C" fn(*const c_void) -> bool,
    pub file_options: unsafe extern "C" fn(bool, *mut Exarg),
    pub force_encoding: unsafe extern "C" fn(*mut Exarg),
    pub window_options: unsafe extern "C" fn(*mut c_void),
    pub prepare_help: unsafe extern "C" fn(),
    pub is_help: unsafe extern "C" fn(*const c_void) -> bool,
    pub free_buffer: unsafe extern "C-unwind" fn(*mut c_void, i32),
    pub clear_file: unsafe extern "C" fn(*mut c_void),
    pub window_init: unsafe extern "C" fn(),
    pub update_folds: unsafe extern "C" fn(*mut c_void),
    pub autocmd_retval: unsafe extern "C-unwind" fn(i32, *mut c_void, *mut i32),
    pub cursor_line: unsafe extern "C" fn() -> *mut u8,
    pub changed_above: unsafe extern "C" fn(),
    pub diff_add: unsafe extern "C" fn(*mut c_void),
    pub diff_invalidate: unsafe extern "C" fn(*mut c_void),
    pub parse_spell: unsafe extern "C-unwind" fn(*mut c_void) -> *mut u8,
    pub check_line: unsafe extern "C" fn(*mut c_void),
    pub check_column: unsafe extern "C" fn(*mut c_void),
    pub check_lines: unsafe extern "C" fn(bool),
    pub shortmess: unsafe extern "C" fn(i32) -> bool,
    pub fileinfo: unsafe extern "C-unwind" fn(i32, i32, bool),
    pub keymap_init: unsafe extern "C-unwind" fn() -> *mut u8,
    pub filled_lines: unsafe extern "C" fn(*mut c_void, i32, i32) -> i32,
    pub terminal_size: unsafe extern "C" fn(*mut c_void),
}
unsafe fn parse_atol(mut p: *const u8) -> i64 {
    unsafe {
        while matches!(*p, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
            p = p.add(1);
        }
        let neg = if *p == b'-' {
            p = p.add(1);
            true
        } else {
            if *p == b'+' {
                p = p.add(1);
            }
            false
        };
        let mut acc = 0i64;
        while (*p).is_ascii_digit() {
            acc = acc.wrapping_mul(10).wrapping_add(i64::from(*p - b'0'));
            p = p.add(1);
        }
        if neg { acc.wrapping_neg() } else { acc }
    }
}
unsafe fn field<T>(object: *mut c_void, index: usize, h: &FileEditHost) -> *mut T {
    unsafe { object.cast::<u8>().add(*h.offsets.add(index)).cast() }
}
unsafe fn id(h: &FileEditHost, index: usize) -> i32 {
    unsafe { *h.ids.add(index) }
}
/// # Safety
/// Native buffer references are refreshed across autocmds. Offsets and signed option fields follow Native ABI; scrolloff retains the original option pointer throughout reentry.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_ecmd(
    number: i32,
    mut full: *mut u8,
    mut short: *mut u8,
    e: *mut Exarg,
    mut new_line: i32,
    flags: i32,
    mut old_window: *mut c_void,
    host: *const FileEditHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let edit = &*h.editing;
        let write = &*h.write;
        let n = &*edit.normal;
        let r = &*n.range;
        let b = &*(*n.lifecycle).buffers;
        let ex = (*n.exceptions).primitive;
        let alloc = (*(*r.lookup).arguments).allocation;
        let display = &*edit.display;
        let mut auto_buffer = false;
        let mut swap_command = false;
        let mut free_name = ptr::null_mut();
        let mut result = 0;
        let mut topline = 0;
        let mut new_column = -1;
        let mut saved_column = -1;
        let mut got_options = false;
        let mut read_flags = 0;
        let mut redraw_inc = false;
        let local_so = field::<i64>(*r.window, 23, h);
        let so = if *local_so >= 0 {
            local_so
        } else {
            h.scrolloff
        };
        let command = if e.is_null() {
            ptr::null_mut()
        } else {
            (*e).do_ecmd_cmd
        };
        let mut old = MaybeUninit::<BufferReference>::uninit();
        (b.set_ref)(old.as_mut_ptr(), *r.buffer);
        let mut old = old.assume_init();
        let mut reference = MaybeUninit::<BufferReference>::uninit();
        'edit: {
            let other = if number != 0 {
                if number == read::<i32>(*r.buffer, 3, r) {
                    return 1;
                }
                true
            } else {
                if short.is_null() {
                    short = full;
                }
                if h.insensitive && !short.is_null() {
                    (h.fix_case)(short);
                }
                if flags & 0x30 != 0 && (full.is_null() || *full == 0) {
                    break 'edit;
                }
                if full.is_null() {
                    true
                } else if *full == 0 && (*field::<*mut u8>(*r.buffer, 0, h)).is_null() {
                    false
                } else {
                    if *full == 0 {
                        full = *field(*r.buffer, 0, h);
                        short = *field(*r.buffer, 1, h);
                    }
                    free_name = (write.fix_name)(full);
                    if !free_name.is_null() {
                        full = free_name;
                    }
                    ((*(*n.services).files).other_file)(full)
                }
            };
            if !other && !(*field::<*mut c_void>(*r.buffer, 24, h)).is_null() {
                (edit.check_argument)(*r.window);
                (display.title)();
                result = 1;
                break 'edit;
            }
            if ((!other && flags & 4 == 0)
                || (*field::<i32>(*r.buffer, 2, h) == 1 && flags & 0x31 == 0))
                && reovim_cmd_check_changed(
                    *r.buffer,
                    if *b.autowrite_all != 0 { 1 } else { 0 }
                        | if other { 0 } else { 2 }
                        | if flags & 8 != 0 { 4 } else { 0 }
                        | if e.is_null() { 0 } else { 16 },
                    (*n.lifecycle).buffers,
                )
            {
                if number == 0 && other && !full.is_null() {
                    (write.alternate)(full, short, new_line.max(0));
                }
                break 'edit;
            }
            (h.reset_visual)();
            if !old_window.is_null() && !crate::value::window::control::win_valid(old_window) {
                old_window = ptr::null_mut();
            }
            swap_command = (b.swap_command)(command, new_line);
            let old_buffer;
            if other {
                let previous_alt = *field::<i32>(*r.window, 6, h);
                if flags & 0x30 == 0 {
                    if *b.modifier_flags & id(h, 0) == 0 {
                        *field::<i32>(*r.window, 6, h) = read(*r.buffer, 3, r);
                    }
                    if !old_window.is_null() {
                        (h.alternate_position)(old_window);
                    }
                }
                let buffer = if number != 0 {
                    (b.find_buffer)(number)
                } else {
                    if flags & 0x30 != 0 {
                        let line = if command.is_null() {
                            0
                        } else {
                            (parse_atol(command) as i32).max(1)
                        };
                        let added = crate::value::window::frame::direct::buflist_new(
                            full,
                            short,
                            line,
                            id(h, 1),
                        );
                        if !added.is_null() && flags & 0x20 != 0 {
                            *field::<i32>(*r.window, 6, h) = read(added, 3, r);
                        }
                        break 'edit;
                    }
                    let buffer = crate::value::window::frame::direct::buflist_new(
                        full,
                        short,
                        0,
                        id(h, 2) | if flags & 2 != 0 { 0 } else { id(h, 3) },
                    );
                    if !old_window.is_null() {
                        old_window = *r.window;
                    }
                    (b.set_ref)(&mut old, *r.buffer);
                    buffer
                };
                if buffer.is_null() {
                    break 'edit;
                }
                if *field::<i32>(buffer, 3, h) != 0 {
                    let winbuf = *field::<*mut c_void>(*r.window, 5, h);
                    if old_window.is_null() && !winbuf.is_null() && *field::<i32>(winbuf, 2, h) > 1
                    {
                        *field::<i32>(winbuf, 2, h) -= 1;
                    }
                    crate::message::emsg(
                        c"E1546: Cannot switch to a closing buffer".as_ptr().cast(),
                    );
                    break 'edit;
                }
                if *field::<i32>(*r.window, 6, h) == read::<i32>(buffer, 3, r) && previous_alt != 0
                {
                    *field::<i32>(*r.window, 6, h) = previous_alt;
                }
                old_buffer = !read::<*mut c_void>(buffer, 2, r).is_null();
                if old_buffer {
                    (b.set_ref)(reference.as_mut_ptr(), buffer);
                    (b.timestamp)(buffer);
                    if !(b.valid_ref)(reference.as_mut_ptr())
                        || *r.buffer != old.buffer
                        || reovim_aborting(ex)
                    {
                        break 'edit;
                    }
                }
                if (old_buffer && new_line == 0) || new_line == -1 {
                    let position = (h.last_position)(buffer);
                    new_line = position.line;
                    saved_column = position.col;
                }
                if buffer != *r.buffer {
                    assert!((*h.command_window_buffer).is_null());
                    let saved_type = *h.command_window_type;
                    let saved_win = *h.command_window;
                    let saved_old = *h.command_window_old;
                    *h.command_window_type = 0;
                    *h.command_window = ptr::null_mut();
                    *h.command_window_old = ptr::null_mut();
                    let name = if (*field::<*mut u8>(buffer, 1, h)).is_null() {
                        ptr::null_mut()
                    } else {
                        reovim_xstrdup(*field(buffer, 1, h), alloc)
                    };
                    let mut saved_new = MaybeUninit::<BufferReference>::uninit();
                    ptr::copy_nonoverlapping(h.new_autocmd_buffer, saved_new.as_mut_ptr(), 1);
                    (b.set_ref)(h.new_autocmd_buffer, buffer);
                    crate::autocmd::apply_autocmds(
                        id(h, 4),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *r.buffer,
                    );
                    *h.command_window_type = saved_type;
                    *h.command_window = saved_win;
                    *h.command_window_old = saved_old;
                    if !(b.valid_ref)(h.new_autocmd_buffer) {
                        (h.deleted_message)(name);
                        ptr::copy_nonoverlapping(saved_new.as_ptr(), h.new_autocmd_buffer, 1);
                        break 'edit;
                    }
                    if reovim_aborting(ex) {
                        reovim_xfree(name.cast(), alloc);
                        ptr::copy_nonoverlapping(saved_new.as_ptr(), h.new_autocmd_buffer, 1);
                        break 'edit;
                    }
                    if buffer == *r.buffer {
                        auto_buffer = true;
                    } else {
                        let current_window = *r.window;
                        let was_buffer = *r.buffer;
                        *field::<bool>(current_window, 7, h) = true;
                        *field::<i32>(buffer, 4, h) += 1;
                        if *r.buffer == old.buffer {
                            (h.copy_options)(buffer, id(h, 5));
                        }
                        crate::storage::undo::reovim_undo_sync(
                            false,
                            (*crate::host_tables::storage_change()).undo,
                        );
                        let terminal = *field::<*mut c_void>(*r.buffer, 24, h);
                        let action = if flags & 1 != 0
                            || (!terminal.is_null() && (h.terminal_running)(terminal))
                        {
                            0
                        } else {
                            id(h, 6)
                        };
                        let decremented = (h.close)(old_window, *r.buffer, action, false, false);
                        if crate::value::window::control::win_valid(current_window) {
                            *field::<bool>(current_window, 7, h) = false;
                        }
                        *field::<i32>(buffer, 4, h) -= 1;
                        if reovim_aborting(ex)
                            && !(*field::<*mut c_void>(*r.window, 5, h)).is_null()
                        {
                            reovim_xfree(name.cast(), alloc);
                            ptr::copy_nonoverlapping(saved_new.as_ptr(), h.new_autocmd_buffer, 1);
                            break 'edit;
                        }
                        if !(b.valid_ref)(h.new_autocmd_buffer) {
                            (h.deleted_message)(name);
                            ptr::copy_nonoverlapping(saved_new.as_ptr(), h.new_autocmd_buffer, 1);
                            break 'edit;
                        }
                        if buffer == *r.buffer {
                            if decremented && (h.valid_buffer)(was_buffer) {
                                *field::<i32>(was_buffer, 2, h) += 1;
                            }
                            if (h.valid_any_window)(old_window)
                                && (*field::<*mut c_void>(old_window, 5, h)).is_null()
                            {
                                *field::<*mut c_void>(old_window, 5, h) = was_buffer;
                            }
                            auto_buffer = true;
                        } else {
                            let window_buffer = *field::<*mut c_void>(*r.window, 5, h);
                            if window_buffer.is_null()
                                || *field::<*mut c_void>(*r.window, 8, h)
                                    == field::<c_void>(window_buffer, 9, h)
                            {
                                *field::<*mut c_void>(*r.window, 8, h) = field(buffer, 9, h);
                            }
                            *field::<*mut c_void>(*r.window, 5, h) = buffer;
                            *r.buffer = buffer;
                            *field::<i32>(buffer, 2, h) += 1;
                            if !old_buffer && !e.is_null() {
                                (h.file_options)(true, e);
                                (h.force_encoding)(e);
                            }
                        }
                        (h.window_options)(*r.buffer);
                        got_options = true;
                    }
                    reovim_xfree(name.cast(), alloc);
                    ptr::copy_nonoverlapping(saved_new.as_ptr(), h.new_autocmd_buffer, 1);
                }
                let mark = field::<Position>(*r.window, 25, h);
                (*mark).line = 1;
                (*mark).col = 0;
            } else {
                if flags & 0x30 != 0 || reovim_cmd_check_filename((*n.lifecycle).buffers) == 0 {
                    break 'edit;
                }
                old_buffer = flags & 4 != 0;
            }
            *display.disabled += 1;
            redraw_inc = true;
            let buffer = *r.buffer;
            if flags & 2 != 0 || *h.keep_help {
                (h.prepare_help)();
            } else if !(h.is_help)(*r.buffer) {
                crate::value::window::frame::direct::set_buflisted(1);
            }
            if buffer != *r.buffer || reovim_aborting(ex) {
                break 'edit;
            }
            *field::<bool>(*r.buffer, 10, h) = false;
            if !other && !old_buffer {
                crate::value::marks::reovim_set_last_cursor(*r.window, crate::host_tables::mark());
                if new_line == -1 || new_line == 0 {
                    let position = cursor(&*n.operations);
                    new_line = (*position).line;
                    saved_column = (*position).col;
                }
                let buffer = *r.buffer;
                let name = if (*field::<*mut u8>(buffer, 1, h)).is_null() {
                    ptr::null_mut()
                } else {
                    reovim_xstrdup(*field(buffer, 1, h), alloc)
                };
                (b.set_ref)(reference.as_mut_ptr(), buffer);
                if *field::<i32>(*r.buffer, 11, h) & 4 == 0
                    && (*h.undo_reload < 0 || lines(r) as i64 <= *h.undo_reload)
                {
                    let undo = (*crate::host_tables::storage_change()).undo;
                    crate::storage::undo::reovim_undo_sync(false, undo);
                    if crate::storage::undo::save::reovim_undo_save_common(
                        *r.buffer,
                        0,
                        lines(r) + 1,
                        0,
                        true,
                        (*undo).save,
                    ) == 0
                    {
                        reovim_xfree(name.cast(), alloc);
                        break 'edit;
                    }
                    crate::storage::undo::reovim_undo_unchanged(*r.buffer, undo);
                    (h.free_buffer)(*r.buffer, id(h, 7));
                    read_flags = id(h, 8);
                } else {
                    (h.free_buffer)(*r.buffer, 0);
                }
                if !(b.valid_ref)(reference.as_mut_ptr()) {
                    (h.deleted_message)(name);
                    break 'edit;
                }
                reovim_xfree(name.cast(), alloc);
                if buffer != *r.buffer || reovim_aborting(ex) {
                    break 'edit;
                }
                (h.clear_file)(*r.buffer);
                (*field::<Position>(*r.buffer, 12, h)).line = 0;
                (*field::<Position>(*r.buffer, 13, h)).line = 0;
            }
            result = 1;
            if !other {
                *field::<i32>(*r.buffer, 11, h) &= !8;
            }
            (edit.check_argument)(*r.window);
            if !auto_buffer {
                (h.window_init)();
                let tab_first_off = (*crate::host_tables::window()).tab_first;
                let mut tab = *r.first_tab;
                while !tab.is_null() {
                    let mut window = if tab == *r.tab {
                        *r.first_window
                    } else {
                        *tab.cast::<u8>().add(tab_first_off).cast::<*mut c_void>()
                    };
                    while !window.is_null() {
                        if *field::<*mut c_void>(window, 5, h) == *r.buffer {
                            (h.update_folds)(window);
                        }
                        window = read(window, 5, r);
                    }
                    tab = read(tab, 10, r);
                }
                crate::value::window::frame::direct::do_autochdir();
                let position = *cursor(&*n.operations);
                topline = *field::<i32>(*r.window, 14, h);
                if !old_buffer {
                    *h.swap_action = id(h, 9);
                    *field::<i32>(*r.buffer, 11, h) |= 2;
                    if flags & 0x40 != 0 {
                        read_flags |= id(h, 10);
                    }
                    if reovim_should_abort(
                        crate::value::window::frame::direct::open_buffer(
                            false,
                            e.cast(),
                            read_flags,
                        ),
                        ex,
                    ) {
                        result = 0;
                    }
                    if *h.swap_action == id(h, 11) {
                        result = 0;
                    }
                    crate::value::window::frame::direct::handle_swap_exists((&raw mut old).cast());
                } else {
                    crate::value::window::frame::direct::do_modelines(id(h, 12));
                    (h.autocmd_retval)(id(h, 13), *r.buffer, &mut result);
                    if flags & 0x40 == 0 {
                        (h.autocmd_retval)(id(h, 14), *r.buffer, &mut result);
                    }
                }
                (edit.check_argument)(*r.window);
                let current = *cursor(&*n.operations);
                if current.line != position.line
                    || current.col != position.col
                    || current.extra != position.extra
                {
                    let text = (h.cursor_line)();
                    if current.line != position.line
                        || current.col != reovim_text_skipwhite(text).offset_from(text) as i32
                    {
                        new_line = current.line;
                        new_column = current.col;
                    }
                }
                if *field::<i32>(*r.window, 14, h) == topline {
                    topline = 0;
                }
                (h.changed_above)();
                (display.title)();
            }
            if *field::<i32>(*r.window, 15, h) != 0 {
                (h.diff_add)(*r.buffer);
                (h.diff_invalidate)(*r.buffer);
            }
            if got_options
                && *field::<i32>(*r.window, 16, h) != 0
                && *(*crate::host_tables::option()).spell_language(*r.window) != 0
            {
                (h.parse_spell)(*r.window);
            }
            if command.is_null() {
                if new_column >= 0 {
                    let position = cursor(&*n.operations);
                    (*position).line = new_line;
                    (*position).col = new_column;
                    (display.check_cursor)(*r.window);
                } else if new_line > 0 {
                    (*cursor(&*n.operations)).line = new_line;
                    (h.check_line)(*r.window);
                    if saved_column >= 0 && *h.startofline == 0 {
                        (*cursor(&*n.operations)).col = saved_column;
                        (h.check_column)(*r.window);
                        (*cursor(&*n.operations)).extra = 0;
                        *field::<i32>(*r.window, 17, h) = 1;
                    } else {
                        ((*n.operations).begin)(id(h, 15));
                    }
                } else {
                    if *edit.exmode {
                        (*cursor(&*n.operations)).line = lines(r);
                    }
                    ((*n.operations).begin)(id(h, 16));
                }
            }
            (h.check_lines)(false);
            if old_buffer && !auto_buffer {
                let msg_host = (*crate::host_tables::ui()).messages;
                let saved = *n.scroll;
                if (h.shortmess)(id(h, 17))
                    && *b.overwrite == 0
                    && !*b.exiting
                    && *(*n.exceptions).verbose == 0
                {
                    *n.scroll = 0;
                }
                if *n.scroll == 0 {
                    crate::message::reovim_msg_check_for_delay(false, msg_host);
                }
                crate::message::reovim_msg_start(msg_host);
                *n.scroll = saved;
                *h.message_scrolled_ignore = true;
                if !(h.shortmess)(id(h, 18)) {
                    (h.fileinfo)(0, 1, false);
                }
                *h.message_scrolled_ignore = false;
            }
            *field::<i64>(*r.buffer, 18, h) = crate::os_time::reovim_os_time() as i64;
            if !command.is_null() {
                reovim_do_cmdline(command, None, ptr::null_mut(), 1, h.commandline);
            }
            if *field::<i16>(*r.buffer, 19, h) & 1 != 0 {
                (h.keymap_init)();
            }
            *display.disabled -= 1;
            redraw_inc = false;
            if !*h.skip_redraw {
                let saved = *so;
                if topline == 0 && command.is_null() {
                    *so = 999;
                }
                (display.topline)(*r.window);
                *field::<i32>(*r.window, 20, h) =
                    (h.filled_lines)(*r.window, 1, *field::<i32>(*r.window, 14, h));
                *so = saved;
                (display.redraw_buffer)(id(h, 19));
            }
            crate::value::window::frame::direct::do_autochdir();
        }
        if (b.valid_ref)(&mut old) && !(*field::<*mut c_void>(old.buffer, 24, h)).is_null() {
            (h.terminal_size)(*field(old.buffer, 24, h));
        }
        if (!(b.valid_ref)(&mut old) || *r.buffer != old.buffer)
            && !(*field::<*mut c_void>(*r.buffer, 24, h)).is_null()
        {
            (h.terminal_size)(*field(*r.buffer, 24, h));
        }
        if redraw_inc {
            *display.disabled -= 1;
        }
        if swap_command {
            (b.variable_string)(id(h, 20), ptr::null(), -1);
        }
        reovim_xfree(free_name.cast(), alloc);
        result
    }
}

crate::foundations::layout!(
    reovim_file_edit_host_layout,
    FileEditHost {
        editing,
        write,
        commandline,
        offsets,
        ids,
        insensitive,
        scrolloff,
        startofline,
        undo_reload,
        keep_help,
        swap_action,
        skip_redraw,
        message_scrolled_ignore,
        command_window_type,
        command_window_buffer,
        command_window,
        command_window_old,
        new_autocmd_buffer,
        fix_case,
        reset_visual,
        valid_any_window,
        valid_buffer,
        alternate_position,
        last_position,
        deleted_message,
        copy_options,
        close,
        terminal_running,
        file_options,
        force_encoding,
        window_options,
        prepare_help,
        is_help,
        free_buffer,
        clear_file,
        window_init,
        update_folds,
        autocmd_retval,
        cursor_line,
        changed_above,
        diff_add,
        diff_invalidate,
        parse_spell,
        check_line,
        check_column,
        check_lines,
        shortmess,
        fileinfo,
        keymap_init,
        filled_lines,
        terminal_size
    }
);

pub(crate) unsafe fn do_ecmd(
    number: i32,
    full: *mut u8,
    short: *mut u8,
    e: *mut Exarg,
    new_line: i32,
    flags: i32,
    old_window: *mut c_void,
) -> i32 {
    unsafe {
        reovim_do_ecmd(
            number,
            full,
            short,
            e,
            new_line,
            flags,
            old_window,
            crate::host_tables::file_edit(),
        )
    }
}
