//! Changed-buffer ownership, autowrite and command-list iteration.
use super::{
    lines::Getter,
    navigation::NavigationHost,
    ranges::{Exarg, RangeHost},
    services::ServiceHost,
    settings::SettingHost,
};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct BufferReference {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}
#[repr(C)]
pub struct BufferCommandHost {
    pub range: *const RangeHost,
    pub navigation: *const NavigationHost,
    pub settings: *const SettingHost,
    pub services: *const ServiceHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub autowrite: *const i32,
    pub autowrite_all: *const i32,
    pub write: *const i32,
    pub confirm: *const i32,
    pub modifier_flags: *const i32,
    pub modifier_tab: *mut i32,
    pub exiting: *mut bool,
    pub get_busy: *const i32,
    pub message_row: *mut i32,
    pub command_row: *const i32,
    pub message_col: *mut i32,
    pub message_out: *mut bool,
    pub message_any: *const bool,
    pub no_wait: *mut i32,
    pub list_busy: *mut bool,
    pub interrupted: *const bool,
    pub overwrite: *mut i32,
    pub previous_window: *const *mut c_void,
    pub no_check: *mut i32,
    pub emsg_off: *mut i32,
    pub set_ref: unsafe extern "C" fn(*mut BufferReference, *mut c_void),
    pub valid_ref: unsafe extern "C" fn(*mut BufferReference) -> bool,
    pub changed: unsafe extern "C" fn(*mut c_void) -> bool,
    pub dontwrite: unsafe extern "C" fn(*mut c_void) -> bool,
    pub hide: unsafe extern "C" fn(*mut c_void) -> bool,
    pub write_buffer: unsafe extern "C-unwind" fn(
        *mut c_void,
        *mut u8,
        *mut u8,
        i32,
        i32,
        *mut Exarg,
        bool,
        bool,
        bool,
        bool,
    ) -> i32,
    pub check_overwrite:
        unsafe extern "C-unwind" fn(*mut Exarg, *mut c_void, *mut u8, *mut u8, bool) -> i32,
    pub no_write: unsafe extern "C-unwind" fn(),
    pub find_buffer: unsafe extern "C" fn(i32) -> *mut c_void,
    pub special_name: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub mark: unsafe extern "C" fn(),
    pub editing_argument: unsafe extern "C" fn(*mut c_void) -> bool,
    pub argument_file: unsafe extern "C-unwind" fn(*mut Exarg, i32),
    pub quickfix_first: unsafe extern "C-unwind" fn(*mut Exarg),
    pub quickfix_next: unsafe extern "C-unwind" fn(*mut Exarg),
    pub argument_list: unsafe extern "C-unwind" fn(*mut u8),
    pub all: unsafe extern "C-unwind" fn(*mut Exarg),
    pub rewind: unsafe extern "C-unwind" fn(*mut Exarg),
    pub timestamp: unsafe extern "C-unwind" fn(*mut c_void) -> i32,
    pub timestamps: unsafe extern "C-unwind" fn(i32) -> i32,
    pub swap_command: unsafe extern "C" fn(*mut u8, i32) -> bool,
    pub variable_string: unsafe extern "C" fn(i32, *const u8, isize),
    pub full_name: unsafe extern "C" fn(*const u8, *mut u8, usize, bool) -> i32,
}
unsafe fn messages_host() -> *const crate::message::Host {
    unsafe { (*crate::host_tables::screen()).messages }
}
unsafe fn buffer_message(kind: i32, arg: *const u8) -> bool {
    use crate::message::FormatArg;
    unsafe {
        match kind {
            0 => crate::message::reovim_msg(
                c"Warning: Entered other buffer unexpectedly (check autocommands)"
                    .as_ptr()
                    .cast(),
                0,
                messages_host(),
            ),
            1 => crate::message::emsg(c"E32: No file name".as_ptr().cast()),
            2 => crate::message::semsg_fmt(
                c"E947: Job still running in buffer \"%s\"".as_ptr().cast(),
                &[FormatArg::Str(arg)],
            ),
            3 => crate::message::semsg_fmt(
                c"E162: No write since last change for buffer \"%s\""
                    .as_ptr()
                    .cast(),
                &[FormatArg::Str(arg)],
            ),
            4 => crate::message::semsg_fmt(
                c"E666: Compiler not supported: %s".as_ptr().cast(),
                &[FormatArg::Str(arg)],
            ),
            _ => crate::message::emsg(
                c"E1513: Cannot switch buffer. 'winfixbuf' is enabled"
                    .as_ptr()
                    .cast(),
            ),
        }
    }
}
unsafe fn format_dialog_message(
    dst: &mut [u8; 1000],
    prefix: &[u8],
    name: *const u8,
    suffix: &[u8],
) {
    unsafe {
        let name = if name.is_null() {
            b"Untitled".as_slice()
        } else {
            let len = crate::garray::string_len(name);
            core::slice::from_raw_parts(name, len)
        };
        let mut pos = 0usize;
        let cap = dst.len() - 1;
        for part in [prefix, name, suffix] {
            let take = part.len().min(cap - pos);
            dst[pos..pos + take].copy_from_slice(&part[..take]);
            pos += take;
        }
        dst[pos] = 0;
    }
}
unsafe fn buffer_dialog(all: bool, text: *mut u8) -> i32 {
    const VIM_QUESTION: i32 = 4;
    unsafe {
        if all {
            crate::message::reovim_vim_dialog_yesnoallcancel(
                VIM_QUESTION,
                ptr::null_mut(),
                text,
                1,
                messages_host(),
            )
        } else {
            crate::message::reovim_vim_dialog_yesnocancel(
                VIM_QUESTION,
                ptr::null_mut(),
                text,
                1,
                messages_host(),
            )
        }
    }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &BufferCommandHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets.add(i)).cast::<T>() }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &BufferCommandHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn id(h: &BufferCommandHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn current(h: &BufferCommandHost) -> *mut c_void {
    unsafe { *(*h.range).buffer }
}
unsafe fn window(h: &BufferCommandHost) -> *mut c_void {
    unsafe { *(*h.range).window }
}
unsafe fn allocation(h: &BufferCommandHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
unsafe fn reference(h: &BufferCommandHost, b: *mut c_void) -> BufferReference {
    unsafe {
        let mut r = mem::zeroed();
        (h.set_ref)(&mut r, b);
        r
    }
}
unsafe fn next(h: &BufferCommandHost, b: *mut c_void) -> *mut c_void {
    unsafe { super::ranges::read(b, 0, &*h.range) }
}
unsafe fn confirmed(h: &BufferCommandHost) -> bool {
    unsafe { *h.confirm != 0 || *h.modifier_flags & id(h, 0) != 0 }
}
/// # Safety
/// Native buffer remains live until a write callback; buffer references track deletion.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_autowrite(
    b: *mut c_void,
    force: bool,
    host: *const BufferCommandHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*h.autowrite == 0 && *h.autowrite_all == 0)
            || *h.write == 0
            || (h.dontwrite)(b)
            || (!force && field::<i32>(b, 0, h) != 0)
            || field::<*mut u8>(b, 1, h).is_null()
        {
            return 0;
        }
        let mut r = reference(h, b);
        let result = reovim_cmd_write_all(b, force, host);
        if (h.valid_ref)(&mut r) && (h.changed)(b) {
            0
        } else {
            result
        }
    }
}
/// # Safety
/// Traversal follows Native restart semantics when autocommands delete a buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_autowrite_all(host: *const BufferCommandHost) {
    unsafe {
        let h = &*host;
        if (*h.autowrite == 0 && *h.autowrite_all == 0) || *h.write == 0 {
            return;
        }
        let mut b = *(*h.range).first_buffer;
        while !b.is_null() {
            if (h.changed)(b) && field::<i32>(b, 0, h) == 0 && !(h.dontwrite)(b) {
                let mut r = reference(h, b);
                reovim_cmd_write_all(b, false, host);
                if !(h.valid_ref)(&mut r) {
                    b = *(*h.range).first_buffer;
                }
            }
            b = next(h, b);
        }
    }
}
/// # Safety
/// Callers use CCGD flags; buffer validity is checked after writing and dialogs.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_check_changed(
    b: *mut c_void,
    flags: i32,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        let force = flags & 4 != 0;
        let mut r = reference(h, b);
        if !force
            && (h.changed)(b)
            && (flags & 2 != 0 || field::<i32>(b, 3, h) <= 1)
            && (flags & 1 == 0 || reovim_cmd_autowrite(b, force, host) == 0)
        {
            if confirmed(h) && *h.write != 0 {
                let mut count = 0;
                if flags & 8 != 0 {
                    let mut p = *(*h.range).first_buffer;
                    while !p.is_null() {
                        if (h.changed)(p) && !field::<*mut u8>(p, 1, h).is_null() {
                            count += 1;
                        }
                        p = next(h, p);
                    }
                }
                if !(h.valid_ref)(&mut r) {
                    return false;
                }
                reovim_cmd_dialog_changed(b, count > 1, host);
                if !(h.valid_ref)(&mut r) {
                    return false;
                }
                return (h.changed)(b);
            }
            if flags & 16 != 0 {
                (h.no_write)()
            } else {
                crate::storage::buffer::reovim_buffer_no_write(
                    current(h),
                    false,
                    crate::host_tables::storage_buffer(),
                );
            }
            return true;
        }
        false
    }
}
/// # Safety
/// Dialog callbacks follow the original Native buffer lifetime and overwrite contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_dialog_changed(
    b: *mut c_void,
    all: bool,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        let mut text = [0u8; 1000];
        let mut e: Exarg = mem::zeroed();
        format_dialog_message(&mut text, b"Save changes to \"", field(b, 2, h), b"\"?");
        match buffer_dialog(all, text.as_mut_ptr()) {
            2 => {
                let empty = field::<*mut u8>(b, 2, h).is_null();
                if empty {
                    crate::value::window::reovim_buf_set_name(
                        super::ranges::read(b, 3, &*h.range),
                        c"Untitled".as_ptr().cast_mut().cast(),
                        crate::host_tables::window(),
                    );
                }
                if (h.check_overwrite)(&mut e, b, field(b, 2, h), field(b, 1, h), false) == 1
                    && reovim_cmd_write_all(b, false, host) == 1
                {
                    return;
                }
                if empty {
                    *slot::<*mut u8>(b, 2, h) = ptr::null_mut();
                    let full = field::<*mut u8>(b, 1, h);
                    reovim_xfree(full.cast(), allocation(h));
                    *slot::<*mut u8>(b, 1, h) = ptr::null_mut();
                    let short = field::<*mut u8>(b, 4, h);
                    reovim_xfree(short.cast(), allocation(h));
                    *slot::<*mut u8>(b, 4, h) = ptr::null_mut();
                }
            }
            3 => crate::storage::change::reovim_change_unchanged(
                b,
                true,
                false,
                crate::host_tables::storage_change(),
            ),
            5 => {
                let mut p = *(*h.range).first_buffer;
                while !p.is_null() {
                    if (h.changed)(p)
                        && !field::<*mut u8>(p, 1, h).is_null()
                        && field::<i32>(p, 0, h) == 0
                    {
                        let mut r = reference(h, p);
                        if !field::<*mut u8>(p, 2, h).is_null()
                            && (h.check_overwrite)(&mut e, p, field(p, 2, h), field(p, 1, h), false)
                                == 1
                        {
                            reovim_cmd_write_all(p, false, host);
                        }
                        if !(h.valid_ref)(&mut r) {
                            p = *(*h.range).first_buffer;
                        }
                    }
                    p = next(h, p);
                }
            }
            6 => {
                let mut p = *(*h.range).first_buffer;
                while !p.is_null() {
                    crate::storage::change::reovim_change_unchanged(
                        p,
                        true,
                        false,
                        crate::host_tables::storage_change(),
                    );
                    p = next(h, p);
                }
            }
            _ => {}
        }
    }
}
/// # Safety
/// The terminal name is borrowed for the duration of the Native dialog.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_close_terminal(
    b: *mut c_void,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut text = [0u8; 1000];
        let name = field::<*mut u8>(b, 2, h);
        format_dialog_message(
            &mut text,
            b"Close \"",
            if name.is_null() {
                c"?".as_ptr().cast()
            } else {
                name
            },
            b"\"?",
        );
        buffer_dialog(false, text.as_mut_ptr()) == 2
    }
}
/// # Safety
/// Buffer and Native write callbacks obey abandonment contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_can_abandon(
    b: *mut c_void,
    force: bool,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        (h.hide)(b)
            || !(h.changed)(b)
            || field::<i32>(b, 3, h) > 1
            || reovim_cmd_autowrite(b, force, host) == 1
            || force
    }
}
/// # Safety
/// Array capacity is at least the total live buffer count; count is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_add_buffer_number(
    numbers: *mut i32,
    count: *mut i32,
    number: i32,
) {
    unsafe {
        for i in 0..*count {
            if *numbers.add(i as usize) == number {
                return;
            }
        }
        *numbers.add(*count as usize) = number;
        *count += 1;
    }
}
/// # Safety
/// Buffer names and line count are reread before entering the Native write service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_write_all(
    b: *mut c_void,
    force: bool,
    host: *const BufferCommandHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let old = current(h);
        let result = (h.write_buffer)(
            b,
            field(b, 1, h),
            field(b, 2, h),
            1,
            super::ranges::read(b, 4, &*h.range),
            ptr::null_mut(),
            false,
            force,
            true,
            false,
        );
        if current(h) != old {
            crate::message::reovim_msg_source(id(h, 1), messages_host());
            buffer_message(0, ptr::null());
        }
        result
    }
}
/// # Safety
/// The current buffer remains live during name lookup and diagnostic callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_check_filename(host: *const BufferCommandHost) -> i32 {
    unsafe {
        let h = &*host;
        if field::<*mut u8>(current(h), 1, h).is_null() {
            buffer_message(1, ptr::null());
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Native timestamp callbacks may change current state; suppression is restored afterward.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_checktime(e: *mut Exarg, host: *const BufferCommandHost) {
    unsafe {
        let h = &*host;
        let saved = *h.no_check;
        *h.no_check = 0;
        if (*e).addr_count == 0 {
            (h.timestamps)(0);
        } else {
            let b = (h.find_buffer)((*e).line2);
            if !b.is_null() {
                (h.timestamp)(b);
            }
        }
        *h.no_check = saved;
    }
}
unsafe fn argument_count(h: &BufferCommandHost) -> i32 {
    unsafe { field(field(window(h), 16, h), 17, h) }
}
unsafe fn tab_first(h: &BufferCommandHost, t: *mut c_void) -> *mut c_void {
    unsafe {
        if t == *(*h.range).tab {
            *(*h.range).first_window
        } else {
            field(t, 8, h)
        }
    }
}
/// # Safety
/// Snapshot buffer numbers survive callback deletion; refs guard later dereferences.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_changed_any(
    hidden: bool,
    unload: bool,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut count = 0;
        let mut b = *(*h.range).first_buffer;
        while !b.is_null() {
            count += 1;
            b = next(h, b);
        }
        if count == 0 {
            return false;
        }
        let numbers = reovim_xmalloc(count * mem::size_of::<i32>(), allocation(h)).cast::<i32>();
        let mut used = 1;
        *numbers = super::ranges::read(current(h), 3, &*h.range);
        let mut w = *(*h.range).first_window;
        while !w.is_null() {
            let wb = field::<*mut c_void>(w, 7, h);
            if wb != current(h) {
                reovim_cmd_add_buffer_number(
                    numbers,
                    &mut used,
                    super::ranges::read(wb, 3, &*h.range),
                );
            }
            w = super::ranges::read(w, 5, &*h.range);
        }
        let mut t = *(*h.range).first_tab;
        while !t.is_null() {
            if t != *(*h.range).tab {
                let mut w = tab_first(h, t);
                while !w.is_null() {
                    reovim_cmd_add_buffer_number(
                        numbers,
                        &mut used,
                        super::ranges::read(field(w, 7, h), 3, &*h.range),
                    );
                    w = super::ranges::read(w, 5, &*h.range);
                }
            }
            t = super::ranges::read(t, 10, &*h.range);
        }
        b = *(*h.range).first_buffer;
        while !b.is_null() {
            reovim_cmd_add_buffer_number(numbers, &mut used, super::ranges::read(b, 3, &*h.range));
            b = next(h, b);
        }
        let mut found = ptr::null_mut();
        for i in 0..used {
            b = (h.find_buffer)(*numbers.add(i as usize));
            if b.is_null() {
                continue;
            }
            if (!hidden || field::<i32>(b, 3, h) == 0) && (h.changed)(b) {
                let mut r = reference(h, b);
                if reovim_cmd_check_changed(
                    b,
                    (if *h.autowrite_all != 0 { 1 } else { 0 }) | 2 | 8,
                    host,
                ) && (h.valid_ref)(&mut r)
                {
                    found = b;
                    break;
                }
            }
        }
        if found.is_null() {
            reovim_xfree(numbers.cast(), allocation(h));
            return false;
        }
        *h.exiting = false;
        if !confirmed(h) {
            if *h.get_busy > 0 {
                *h.message_row = *h.command_row;
                *h.message_col = 0;
                *h.message_out = false;
            }
            let emitted = if !field::<*mut c_void>(found, 5, h).is_null()
                && crate::event::channel::reovim_channel_job_running_native(field::<i64>(
                    found, 6, h,
                )
                    as u64)
            {
                buffer_message(2, field(found, 2, h))
            } else {
                let special = (h.special_name)(found);
                let name = if !special.is_null() {
                    (h.special_name)(found)
                } else {
                    field(found, 2, h)
                };
                buffer_message(3, name)
            };
            if emitted && *h.message_any {
                let saved = *h.no_wait;
                *h.no_wait = 0;
                crate::message::reovim_wait_return(0, messages_host());
                *h.no_wait = saved;
            }
        }
        let mut live = true;
        if found != current(h) {
            let mut t = *(*h.range).first_tab;
            'tabs: while !t.is_null() {
                let mut w = tab_first(h, t);
                while !w.is_null() {
                    if field::<*mut c_void>(w, 7, h) == found {
                        let mut r = reference(h, found);
                        crate::value::window::reovim_goto_tabpage_win(
                            t,
                            w,
                            crate::host_tables::window(),
                        );
                        live = (h.valid_ref)(&mut r);
                        break 'tabs;
                    }
                    w = super::ranges::read(w, 5, &*h.range);
                }
                t = super::ranges::read(t, 10, &*h.range);
            }
        }
        if live && found != current(h) {
            crate::value::window::frame::direct::set_curbuf(
                found,
                if unload { id(h, 2) } else { id(h, 3) },
                true,
            );
        }
        reovim_xfree(numbers.cast(), allocation(h));
        true
    }
}
/// # Safety
/// Compiler runtime callbacks may mutate variables and Exarg; all state is reread.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_compiler(e: *mut Exarg, host: *const BufferCommandHost) {
    unsafe {
        let h = &*host;
        let command = (*h.services).command;
        if *(*e).arg == 0 {
            command(
                c"echo globpath(&rtp, 'compiler/*.vim')"
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                None,
                ptr::null_mut(),
                (*h.services).command_flags,
            );
            command(
                c"echo globpath(&rtp, 'compiler/*.lua')"
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                None,
                ptr::null_mut(),
                (*h.services).command_flags,
            );
            return;
        }
        let mut len = 0;
        while *(*e).arg.add(len) != 0 {
            len += 1;
        }
        let capacity = len + 14;
        let path = reovim_xmalloc(capacity, allocation(h)).cast::<u8>();
        let mut old = ptr::null_mut();
        if (*e).forceit != 0 {
            super::services::reovim_do_cmdline_cmd(
                c"command -nargs=* -keepscript CompilerSet set <args>"
                    .as_ptr()
                    .cast(),
                h.services,
            );
        } else {
            old = crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
                c"g:current_compiler".as_ptr().cast(),
                crate::host_tables::var_runtime(),
            );
            if !old.is_null() {
                old = reovim_xstrdup(old, allocation(h));
            }
            super::services::reovim_do_cmdline_cmd(
                c"command -nargs=* -keepscript CompilerSet setlocal <args>"
                    .as_ptr()
                    .cast(),
                h.services,
            );
        }
        crate::value::expression::evaluator::parser::reovim_do_unlet(
            crate::host_tables::evaluator(),
            c"g:current_compiler".as_ptr().cast(),
            18,
            true,
        );
        crate::value::expression::evaluator::parser::reovim_do_unlet(
            crate::host_tables::evaluator(),
            c"b:current_compiler".as_ptr().cast(),
            18,
            true,
        );
        // snprintf truncation contract: callbacks may alter e.arg after capacity was computed.
        let prefix = b"compiler/";
        let mut written = 0;
        for &byte in prefix {
            if written + 1 < capacity {
                *path.add(written) = byte;
                written += 1;
            }
        }
        let mut arg = (*e).arg;
        while *arg != 0 && written + 1 < capacity {
            *path.add(written) = *arg;
            written += 1;
            arg = arg.add(1);
        }
        for byte in b".*" {
            if written + 1 < capacity {
                *path.add(written) = *byte;
                written += 1;
            }
        }
        *path.add(written) = 0;
        if ((*h.settings).source)(path, id(h, 16)) == 0 {
            buffer_message(4, (*e).arg);
        }
        reovim_xfree(path.cast(), allocation(h));
        super::services::reovim_do_cmdline_cmd(
            c":delcommand CompilerSet".as_ptr().cast(),
            h.services,
        );
        let value = crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
            c"g:current_compiler".as_ptr().cast(),
            crate::host_tables::var_runtime(),
        );
        if !value.is_null() {
            crate::value::expression::evaluator::vars::reovim_vars_internal_string(
                c"b:current_compiler".as_ptr().cast(),
                value,
                crate::host_tables::var_runtime(),
            );
        }
        if (*e).forceit == 0 {
            if !old.is_null() {
                crate::value::expression::evaluator::vars::reovim_vars_internal_string(
                    c"g:current_compiler".as_ptr().cast(),
                    old,
                    crate::host_tables::var_runtime(),
                );
                reovim_xfree(old.cast(), allocation(h));
            } else {
                crate::value::expression::evaluator::parser::reovim_do_unlet(
                    crate::host_tables::evaluator(),
                    c"g:current_compiler".as_ptr().cast(),
                    18,
                    true,
                );
            }
        }
    }
}
/// # Safety
/// Script allocation is transferred to the provider argument list exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_script_host_execute(
    name: *const u8,
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        let mut len = 0;
        let script =
            crate::completion::reovim_script_get(e.cast(), &mut len, (*h.settings).options);
        if !script.is_null() {
            let args = crate::value::tv_list_alloc(3);
            crate::value::tv_list_append_allocated_string(args, script);
            crate::value::reovim_tv_list_append_number(
                crate::host_tables::value(),
                args,
                i64::from((*e).line1),
            );
            crate::value::reovim_tv_list_append_number(
                crate::host_tables::value(),
                args,
                i64::from((*e).line2),
            );
            crate::value::expression::evaluator::provider::reovim_provider_call(
                crate::host_tables::provider(),
                name.cast_mut(),
                c"execute".as_ptr().cast_mut().cast(),
                args,
                true,
            );
        }
    }
}
/// # Safety
/// Full filename buffer capacity follows the Native MAXPATHL constant.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_script_host_file(
    name: *const u8,
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        if (*e).skip == 0 {
            let mut path = [0u8; 4096];
            assert!(id(h, 15) as usize <= path.len());
            (h.full_name)((*e).arg, path.as_mut_ptr(), id(h, 15) as usize, false);
            let args = crate::value::tv_list_alloc(3);
            crate::value::tv_list_append_string(args, path.as_ptr(), -1);
            crate::value::reovim_tv_list_append_number(
                crate::host_tables::value(),
                args,
                i64::from((*e).line1),
            );
            crate::value::reovim_tv_list_append_number(
                crate::host_tables::value(),
                args,
                i64::from((*e).line2),
            );
            crate::value::expression::evaluator::provider::reovim_provider_call(
                crate::host_tables::provider(),
                name.cast_mut(),
                c"execute_file".as_ptr().cast_mut().cast(),
                args,
                true,
            );
        }
    }
}
/// # Safety
/// Borrowed argument strings are copied into a provider-owned list.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_script_host_range(
    name: *const u8,
    e: *mut Exarg,
    _host: *const BufferCommandHost,
) {
    unsafe {
        if (*e).skip == 0 {
            let args = crate::value::tv_list_alloc(3);
            crate::value::reovim_tv_list_append_number(
                crate::host_tables::value(),
                args,
                i64::from((*e).line1),
            );
            crate::value::reovim_tv_list_append_number(
                crate::host_tables::value(),
                args,
                i64::from((*e).line2),
            );
            crate::value::tv_list_append_string(args, (*e).arg, -1);
            crate::value::expression::evaluator::provider::reovim_provider_call(
                crate::host_tables::provider(),
                name.cast_mut(),
                c"do_range".as_ptr().cast_mut().cast(),
                args,
                true,
            );
        }
    }
}
/// # Safety
/// Argument list and Native window references follow drop-command reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_drop(e: *mut Exarg, host: *const BufferCommandHost) {
    unsafe {
        let h = &*host;
        (h.argument_list)((*e).arg);
        if argument_count(h) == 0 {
            return;
        }
        if *h.modifier_tab != 0 {
            (h.all)(e);
            *h.modifier_tab = 0;
            (h.rewind)(e);
            return;
        }
        let alist = field::<*mut c_void>(window(h), 16, h);
        let entries = field::<*mut c_void>(alist, 18, h);
        let b = (h.find_buffer)(field(entries, 19, h));
        let mut t = *(*h.range).first_tab;
        while !t.is_null() {
            let mut w = tab_first(h, t);
            while !w.is_null() {
                if field::<*mut c_void>(w, 7, h) == b {
                    crate::value::window::reovim_goto_tabpage_win(
                        t,
                        w,
                        crate::host_tables::window(),
                    );
                    *slot::<i32>(window(h), 14, h) = 0;
                    if !(h.changed)(current(h)) {
                        let saved = field::<i32>(current(h), 23, h);
                        *slot::<i32>(current(h), 23, h) = 1;
                        (h.timestamp)(current(h));
                        *slot::<i32>(current(h), 23, h) = saved;
                    }
                    if field::<i32>(current(h), 24, h) & id(h, 21) != 0 {
                        (h.rewind)(e);
                    }
                    if !(*e).do_ecmd_cmd.is_null() {
                        let did = (h.swap_command)((*e).do_ecmd_cmd, 0);
                        ((*h.services).command)((*e).do_ecmd_cmd, None, ptr::null_mut(), id(h, 18));
                        if did {
                            (h.variable_string)(id(h, 17), ptr::null(), -1);
                        }
                    }
                    return;
                }
                w = super::ranges::read(w, 5, &*h.range);
            }
            t = super::ranges::read(t, 10, &*h.range);
        }
        let mut split = false;
        if !(h.hide)(current(h)) {
            *h.emsg_off += 1;
            split = reovim_cmd_check_changed(current(h), 1 | 16, host);
            *h.emsg_off -= 1;
        }
        if split {
            (*e).cmdidx = id(h, 19);
            *(*e).cmd = b's';
        } else {
            (*e).cmdidx = id(h, 20);
        }
        (h.rewind)(e);
    }
}
/// # Safety
/// Iterator nodes are validated or replaced after commands that may close windows/buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_listdo(e: *mut Exarg, host: *const BufferCommandHost) {
    unsafe {
        let h = &*host;
        let nav = &*h.navigation;
        if field::<i32>(window(h), 9, h) != 0 {
            if ((*e).cmdidx == id(h, 9) || (*e).cmdidx == id(h, 11)) && (*e).forceit == 0 {
                buffer_message(5, ptr::null());
                return;
            }
            if (nav.valid_window)(*h.previous_window) && field::<i32>(*h.previous_window, 9, h) == 0
            {
                (nav.goto_window)(*h.previous_window);
            }
            if field::<i32>(window(h), 9, h) != 0 {
                crate::value::window::reovim_win_split(0, 0, crate::host_tables::window());
                if field::<i32>(window(h), 9, h) != 0 {
                    buffer_message(5, ptr::null());
                    return;
                }
            }
        }
        let mut save_ei = ptr::null_mut();
        *h.overwrite += 1;
        if (*e).cmdidx != id(h, 4) && (*e).cmdidx != id(h, 5) {
            save_ei = crate::autocmd::dispatch::reovim_autocmd_disable_event(
                c",Syntax".as_ptr().cast_mut().cast(),
                crate::host_tables::autocmd_dispatch(),
            );
            let mut b = *(*h.range).first_buffer;
            while !b.is_null() {
                *slot::<i32>(b, 13, h) &= !id(h, 12);
                b = next(h, b);
            }
        }
        if (*e).cmdidx == id(h, 4)
            || (*e).cmdidx == id(h, 5)
            || (h.hide)(current(h))
            || !reovim_cmd_check_changed(
                current(h),
                1 | if (*e).forceit != 0 { 4 } else { 0 } | 16,
                host,
            )
        {
            let mut next_number = 0;
            let mut i = 0;
            let mut w = *(*h.range).first_window;
            let mut t = *(*h.range).first_tab;
            if (*e).cmdidx == id(h, 4) {
                while !w.is_null() && i + 1 < (*e).line1 {
                    i += 1;
                    w = super::ranges::read(w, 5, &*h.range);
                }
            } else if (*e).cmdidx == id(h, 5) {
                while !t.is_null() && i + 1 < (*e).line1 {
                    i += 1;
                    t = super::ranges::read(t, 10, &*h.range);
                }
            } else if (*e).cmdidx == id(h, 6) {
                i = (*e).line1 - 1;
            }
            let mut b = current(h);
            let mut qf_size = 0;
            if (*e).cmdidx == id(h, 7) {
                b = *(*h.range).first_buffer;
                while !b.is_null()
                    && (super::ranges::read::<i32>(b, 3, &*h.range) < (*e).line1
                        || field::<i32>(b, 21, h) == 0)
                {
                    if super::ranges::read::<i32>(b, 3, &*h.range) > (*e).line2 {
                        b = ptr::null_mut();
                        break;
                    }
                    b = next(h, b);
                }
                if !b.is_null() {
                    crate::value::window::frame::reovim_goto_buffer(
                        e.cast(),
                        id(h, 13),
                        1,
                        super::ranges::read(b, 3, &*h.range),
                        crate::host_tables::window(),
                    );
                }
            } else if is_quickfix(e, h) {
                qf_size = ((*h.range).quickfix_size)(e);
                assert!((*e).line1 >= 0);
                if qf_size == 0 || (*e).line1 as usize > qf_size {
                    b = ptr::null_mut();
                } else {
                    (h.quickfix_first)(e);
                    b = current(h);
                    i = (*e).line1 - 1;
                    if (*e).addr_count <= 0 {
                        assert!(qf_size < i32::MAX as usize);
                        (*e).line2 = qf_size as i32;
                    }
                }
            } else {
                (h.mark)();
            }
            *h.list_busy = true;
            while !*h.interrupted && !b.is_null() {
                let mut execute = true;
                if (*e).cmdidx == id(h, 6) {
                    if i == argument_count(h) {
                        break;
                    }
                    if field::<i32>(window(h), 14, h) != i || !(h.editing_argument)(window(h)) {
                        (h.argument_file)(e, i);
                    }
                    if field::<i32>(window(h), 14, h) != i {
                        break;
                    }
                } else if (*e).cmdidx == id(h, 4) {
                    if !(nav.valid_window)(w) {
                        break;
                    }
                    assert!(!w.is_null());
                    execute = !field::<bool>(w, 10, h)
                        || (!field::<bool>(w, 11, h) && field::<bool>(w, 12, h));
                    if execute {
                        (nav.goto_window)(w);
                        if window(h) != w {
                            break;
                        }
                    }
                    w = super::ranges::read(w, 5, &*h.range);
                } else if (*e).cmdidx == id(h, 5) {
                    if !(nav.valid_tab)(t) {
                        break;
                    }
                    assert!(!t.is_null());
                    crate::value::window::reovim_goto_tabpage_tp(
                        t,
                        true,
                        true,
                        crate::host_tables::window(),
                    );
                    t = super::ranges::read(t, 10, &*h.range);
                } else if (*e).cmdidx == id(h, 7) {
                    next_number = -1;
                    let mut p = next(h, current(h));
                    while !p.is_null() {
                        if field::<i32>(p, 21, h) != 0 {
                            next_number = super::ranges::read(p, 3, &*h.range);
                            break;
                        }
                        p = next(h, p);
                    }
                }
                i += 1;
                if execute {
                    let getter: Option<Getter> = mem::transmute((*e).ea_getline);
                    ((*h.services).command)((*e).arg, getter, (*e).cookie, id(h, 14));
                }
                if (*e).cmdidx == id(h, 7) {
                    if next_number < 0 || next_number > (*e).line2 {
                        break;
                    }
                    let mut exists = false;
                    let mut p = *(*h.range).first_buffer;
                    while !p.is_null() {
                        if super::ranges::read::<i32>(p, 3, &*h.range) == next_number {
                            exists = true;
                            break;
                        }
                        p = next(h, p);
                    }
                    if !exists {
                        break;
                    }
                    crate::value::window::frame::reovim_goto_buffer(
                        e.cast(),
                        id(h, 13),
                        1,
                        next_number,
                        crate::host_tables::window(),
                    );
                    if super::ranges::read::<i32>(current(h), 3, &*h.range) != next_number {
                        break;
                    }
                }
                if is_quickfix(e, h) {
                    assert!(i >= 0);
                    if i as usize >= qf_size || i >= (*e).line2 {
                        break;
                    }
                    let index = ((*h.range).quickfix_index)(e);
                    (h.quickfix_next)(e);
                    if ((*h.range).quickfix_index)(e) == index {
                        break;
                    }
                }
                if (*e).cmdidx == id(h, 4) && execute {
                    (nav.validate)(window(h));
                    if field::<i32>(window(h), 15, h) != 0 {
                        crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(
                            true,
                            crate::host_tables::normal_mode(),
                        );
                    }
                }
                if ((*e).cmdidx == id(h, 4) || (*e).cmdidx == id(h, 5)) && i + 1 > (*e).line2 {
                    break;
                }
                if (*e).cmdidx == id(h, 6) && i >= (*e).line2 {
                    break;
                }
            }
            *h.list_busy = false;
        }
        *h.overwrite -= 1;
        if !save_ei.is_null() {
            crate::autocmd::dispatch::reovim_autocmd_restore_event(
                save_ei,
                crate::host_tables::autocmd_dispatch(),
            );
            let mut b = *(*h.range).first_buffer;
            while !b.is_null() {
                let mut following = next(h, b);
                if field::<i32>(b, 3, h) > 0 && field::<i32>(b, 13, h) & id(h, 12) != 0 {
                    *slot::<i32>(b, 13, h) &= !id(h, 12);
                    if b == current(h) {
                        crate::autocmd::dispatch::reovim_autocmd_apply(
                            id(h, 22),
                            field(current(h), 22, h),
                            field(current(h), 2, h),
                            true,
                            current(h),
                            crate::host_tables::autocmd_dispatch(),
                        );
                    } else {
                        let mut aco = mem::MaybeUninit::<
                            crate::value::expression::evaluator::AutoCommandSave,
                        >::uninit();
                        crate::autocmd::context::reovim_autocmd_prepare(
                            aco.as_mut_ptr().cast(),
                            b,
                            crate::host_tables::autocmd_context(),
                        );
                        crate::autocmd::dispatch::reovim_autocmd_apply(
                            id(h, 22),
                            field(b, 22, h),
                            field(b, 2, h),
                            true,
                            b,
                            crate::host_tables::autocmd_dispatch(),
                        );
                        crate::autocmd::context::reovim_autocmd_restore(
                            aco.as_mut_ptr().cast(),
                            crate::host_tables::autocmd_context(),
                        );
                    }
                    following = *(*h.range).first_buffer;
                }
                b = following;
            }
        }
    }
}
unsafe fn is_quickfix(e: *mut Exarg, h: &BufferCommandHost) -> bool {
    unsafe { [8, 9, 10, 11].iter().any(|i| (*e).cmdidx == id(h, *i)) }
}

crate::foundations::layout!(
    reovim_ex_buffer_commands_reference_layout,
    BufferReference {
        buffer,
        number,
        free_count
    }
);

crate::foundations::layout!(
    reovim_ex_buffer_commands_host_layout,
    BufferCommandHost {
        range,
        navigation,
        settings,
        services,
        offsets,
        ids,
        autowrite,
        autowrite_all,
        write,
        confirm,
        modifier_flags,
        modifier_tab,
        exiting,
        get_busy,
        message_row,
        command_row,
        message_col,
        message_out,
        message_any,
        no_wait,
        list_busy,
        interrupted,
        overwrite,
        previous_window,
        no_check,
        emsg_off,
        set_ref,
        valid_ref,
        changed,
        dontwrite,
        hide,
        write_buffer,
        check_overwrite,
        no_write,
        find_buffer,
        special_name,
        mark,
        editing_argument,
        argument_file,
        quickfix_first,
        quickfix_next,
        argument_list,
        all,
        rewind,
        timestamp,
        timestamps,
        swap_command,
        variable_string,
        full_name
    }
);
