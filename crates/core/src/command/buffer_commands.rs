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
pub struct BufferCommandHost(pub u8);
impl BufferCommandHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const super::ex_docmd_retired::reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn navigation(&self) -> *const NavigationHost {
        &raw const super::ex_docmd_retired::reovim_ex_navigation_host
    }
    #[inline(always)]
    pub(crate) fn settings(&self) -> *const SettingHost {
        &raw const super::ex_docmd_retired::reovim_ex_setting_host
    }
    #[inline(always)]
    pub(crate) fn services(&self) -> *const ServiceHost {
        &raw const super::ex_docmd_retired::reovim_ex_service_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const super::ex_cmds_retired::reovim_buffer_command_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        (&raw const super::ex_cmds_retired::reovim_buffer_command_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn autowrite(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_aw).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn autowrite_all(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_awa).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn write(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_write).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn confirm(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_confirm).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn modifier_flags(&self) -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn modifier_tab(&self) -> *mut i32 {
        ((&raw mut crate::startup::globals_retired::cmdmod).cast::<u8>())
            .wrapping_byte_add(8)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn exiting(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::exiting).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn get_busy(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::vgetc_busy).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_row).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn command_row(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdline_row).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_col(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_col).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_out(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn message_any(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::msg_didany).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn no_wait(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn list_busy(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::listcmd_busy).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn overwrite(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_listdo_overwrite).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn previous_window(&self) -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::prevwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn no_check(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::no_check_timestamps).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn emsg_off(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()
    }
}
unsafe fn messages_host() -> *const crate::message::Host {
    (&raw const crate::message::retired::reovim_message_core_host).cast()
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
    unsafe { *p.cast::<u8>().add(*h.offsets().add(i)).cast::<T>() }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &BufferCommandHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets().add(i)).cast() }
}
unsafe fn id(h: &BufferCommandHost, i: usize) -> i32 {
    unsafe { *h.ids().add(i) }
}
unsafe fn current(h: &BufferCommandHost) -> *mut c_void {
    unsafe { *(*h.range()).buffer() }
}
unsafe fn window(h: &BufferCommandHost) -> *mut c_void {
    unsafe { *(*h.range()).window() }
}
unsafe fn allocation(h: &BufferCommandHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*h.range()).lookup()).arguments()).allocation() }
}
unsafe fn reference(_h: &BufferCommandHost, b: *mut c_void) -> BufferReference {
    unsafe {
        let mut r = mem::zeroed();
        super::ex_cmds_retired::set_bufref(&mut r, b);
        r
    }
}
unsafe fn next(h: &BufferCommandHost, b: *mut c_void) -> *mut c_void {
    unsafe { super::ranges::read(b, 0, &*h.range()) }
}
unsafe fn confirmed(h: &BufferCommandHost) -> bool {
    unsafe { *h.confirm() != 0 || *h.modifier_flags() & id(h, 0) != 0 }
}
/// # Safety
/// Native buffer remains live until a write callback; buffer references track deletion.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_autowrite(
    b: *mut c_void,
    force: bool,
    host: *const BufferCommandHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*h.autowrite() == 0 && *h.autowrite_all() == 0)
            || *h.write() == 0
            || super::ex_cmds_retired::bt_dontwrite(b)
            || (!force && field::<i32>(b, 0, h) != 0)
            || field::<*mut u8>(b, 1, h).is_null()
        {
            return 0;
        }
        let mut r = reference(h, b);
        let result = reovim_cmd_write_all(b, force, host);
        if super::ex_cmds_retired::bufref_valid(&mut r) && super::ex_cmds_retired::bufIsChanged(b) {
            0
        } else {
            result
        }
    }
}
/// # Safety
/// Traversal follows Native restart semantics when autocommands delete a buffer.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_autowrite_all(host: *const BufferCommandHost) {
    unsafe {
        let h = &*host;
        if (*h.autowrite() == 0 && *h.autowrite_all() == 0) || *h.write() == 0 {
            return;
        }
        let mut b = *(*h.range()).first_buffer();
        while !b.is_null() {
            if super::ex_cmds_retired::bufIsChanged(b)
                && field::<i32>(b, 0, h) == 0
                && !super::ex_cmds_retired::bt_dontwrite(b)
            {
                let mut r = reference(h, b);
                reovim_cmd_write_all(b, false, host);
                if !super::ex_cmds_retired::bufref_valid(&mut r) {
                    b = *(*h.range()).first_buffer();
                }
            }
            b = next(h, b);
        }
    }
}
/// # Safety
/// Callers use CCGD flags; buffer validity is checked after writing and dialogs.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_check_changed(
    b: *mut c_void,
    flags: i32,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        let force = flags & 4 != 0;
        let mut r = reference(h, b);
        if !force
            && super::ex_cmds_retired::bufIsChanged(b)
            && (flags & 2 != 0 || field::<i32>(b, 3, h) <= 1)
            && (flags & 1 == 0 || reovim_cmd_autowrite(b, force, host) == 0)
        {
            if confirmed(h) && *h.write() != 0 {
                let mut count = 0;
                if flags & 8 != 0 {
                    let mut p = *(*h.range()).first_buffer();
                    while !p.is_null() {
                        if super::ex_cmds_retired::bufIsChanged(p)
                            && !field::<*mut u8>(p, 1, h).is_null()
                        {
                            count += 1;
                        }
                        p = next(h, p);
                    }
                }
                if !super::ex_cmds_retired::bufref_valid(&mut r) {
                    return false;
                }
                reovim_cmd_dialog_changed(b, count > 1, host);
                if !super::ex_cmds_retired::bufref_valid(&mut r) {
                    return false;
                }
                return super::ex_cmds_retired::bufIsChanged(b);
            }
            if flags & 16 != 0 {
                super::ex_cmds_retired::no_write_message()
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
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_dialog_changed(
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
                        super::ranges::read(b, 3, &*h.range()),
                        c"Untitled".as_ptr().cast_mut().cast(),
                        crate::host_tables::window(),
                    );
                }
                if super::ex_cmds_retired::retired_check_overwrite(
                    &mut e,
                    b,
                    field(b, 2, h),
                    field(b, 1, h),
                    false,
                ) == 1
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
                let mut p = *(*h.range()).first_buffer();
                while !p.is_null() {
                    if super::ex_cmds_retired::bufIsChanged(p)
                        && !field::<*mut u8>(p, 1, h).is_null()
                        && field::<i32>(p, 0, h) == 0
                    {
                        let mut r = reference(h, p);
                        if !field::<*mut u8>(p, 2, h).is_null()
                            && super::ex_cmds_retired::retired_check_overwrite(
                                &mut e,
                                p,
                                field(p, 2, h),
                                field(p, 1, h),
                                false,
                            ) == 1
                        {
                            reovim_cmd_write_all(p, false, host);
                        }
                        if !super::ex_cmds_retired::bufref_valid(&mut r) {
                            p = *(*h.range()).first_buffer();
                        }
                    }
                    p = next(h, p);
                }
            }
            6 => {
                let mut p = *(*h.range()).first_buffer();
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
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_close_terminal(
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
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_can_abandon(
    b: *mut c_void,
    force: bool,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        super::ex_cmds_retired::buf_hide(b)
            || !super::ex_cmds_retired::bufIsChanged(b)
            || field::<i32>(b, 3, h) > 1
            || reovim_cmd_autowrite(b, force, host) == 1
            || force
    }
}
/// # Safety
/// Array capacity is at least the total live buffer count; count is writable.
pub(crate) unsafe extern "C" fn reovim_cmd_add_buffer_number(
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
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_write_all(
    b: *mut c_void,
    force: bool,
    host: *const BufferCommandHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let old = current(h);
        let result = super::ex_cmds_retired::buf_write(
            b,
            field(b, 1, h),
            field(b, 2, h),
            1,
            super::ranges::read(b, 4, &*h.range()),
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
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_check_filename(
    host: *const BufferCommandHost,
) -> i32 {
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
pub(crate) unsafe extern "C-unwind" fn reovim_ex_checktime(
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        let saved = *h.no_check();
        *h.no_check() = 0;
        if (*e).addr_count == 0 {
            super::ex_cmds_retired::check_timestamps(0);
        } else {
            let b = super::ex_cmds_retired::buflist_findnr((*e).line2);
            if !b.is_null() {
                super::ex_cmds_retired::reovim_buffer_check_timestamp(b);
            }
        }
        *h.no_check() = saved;
    }
}
unsafe fn argument_count(h: &BufferCommandHost) -> i32 {
    unsafe { field(field(window(h), 16, h), 17, h) }
}
unsafe fn tab_first(h: &BufferCommandHost, t: *mut c_void) -> *mut c_void {
    unsafe {
        if t == *(*h.range()).tab() {
            *(*h.range()).first_window()
        } else {
            field(t, 8, h)
        }
    }
}
/// # Safety
/// Snapshot buffer numbers survive callback deletion; refs guard later dereferences.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_changed_any(
    hidden: bool,
    unload: bool,
    host: *const BufferCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut count = 0;
        let mut b = *(*h.range()).first_buffer();
        while !b.is_null() {
            count += 1;
            b = next(h, b);
        }
        if count == 0 {
            return false;
        }
        let numbers = reovim_xmalloc(count * mem::size_of::<i32>(), allocation(h)).cast::<i32>();
        let mut used = 1;
        *numbers = super::ranges::read(current(h), 3, &*h.range());
        let mut w = *(*h.range()).first_window();
        while !w.is_null() {
            let wb = field::<*mut c_void>(w, 7, h);
            if wb != current(h) {
                reovim_cmd_add_buffer_number(
                    numbers,
                    &mut used,
                    super::ranges::read(wb, 3, &*h.range()),
                );
            }
            w = super::ranges::read(w, 5, &*h.range());
        }
        let mut t = *(*h.range()).first_tab();
        while !t.is_null() {
            if t != *(*h.range()).tab() {
                let mut w = tab_first(h, t);
                while !w.is_null() {
                    reovim_cmd_add_buffer_number(
                        numbers,
                        &mut used,
                        super::ranges::read(field(w, 7, h), 3, &*h.range()),
                    );
                    w = super::ranges::read(w, 5, &*h.range());
                }
            }
            t = super::ranges::read(t, 10, &*h.range());
        }
        b = *(*h.range()).first_buffer();
        while !b.is_null() {
            reovim_cmd_add_buffer_number(
                numbers,
                &mut used,
                super::ranges::read(b, 3, &*h.range()),
            );
            b = next(h, b);
        }
        let mut found = ptr::null_mut();
        for i in 0..used {
            b = super::ex_cmds_retired::buflist_findnr(*numbers.add(i as usize));
            if b.is_null() {
                continue;
            }
            if (!hidden || field::<i32>(b, 3, h) == 0) && super::ex_cmds_retired::bufIsChanged(b) {
                let mut r = reference(h, b);
                if reovim_cmd_check_changed(
                    b,
                    (if *h.autowrite_all() != 0 { 1 } else { 0 }) | 2 | 8,
                    host,
                ) && super::ex_cmds_retired::bufref_valid(&mut r)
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
        *h.exiting() = false;
        if !confirmed(h) {
            if *h.get_busy() > 0 {
                *h.message_row() = *h.command_row();
                *h.message_col() = 0;
                *h.message_out() = false;
            }
            let emitted = if !field::<*mut c_void>(found, 5, h).is_null()
                && crate::event::channel::reovim_channel_job_running_native(field::<i64>(
                    found, 6, h,
                )
                    as u64)
            {
                buffer_message(2, field(found, 2, h))
            } else {
                let special = super::ex_cmds_retired::buf_spname(found);
                let name = if !special.is_null() {
                    super::ex_cmds_retired::buf_spname(found)
                } else {
                    field(found, 2, h)
                };
                buffer_message(3, name)
            };
            if emitted && *h.message_any() {
                let saved = *h.no_wait();
                *h.no_wait() = 0;
                crate::message::reovim_wait_return(0, messages_host());
                *h.no_wait() = saved;
            }
        }
        let mut live = true;
        if found != current(h) {
            let mut t = *(*h.range()).first_tab();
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
                        live = super::ex_cmds_retired::bufref_valid(&mut r);
                        break 'tabs;
                    }
                    w = super::ranges::read(w, 5, &*h.range());
                }
                t = super::ranges::read(t, 10, &*h.range());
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
pub(crate) unsafe extern "C-unwind" fn reovim_ex_compiler(
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 {
            (*h.services()).command(
                c"echo globpath(&rtp, 'compiler/*.vim')"
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                None,
                ptr::null_mut(),
                (*h.services()).command_flags(),
            );
            (*h.services()).command(
                c"echo globpath(&rtp, 'compiler/*.lua')"
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                None,
                ptr::null_mut(),
                (*h.services()).command_flags(),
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
                h.services(),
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
                h.services(),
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
        if crate::command::ex_docmd_retired::source_runtime_vim_lua(path, id(h, 16)) == 0 {
            buffer_message(4, (*e).arg);
        }
        reovim_xfree(path.cast(), allocation(h));
        super::services::reovim_do_cmdline_cmd(
            c":delcommand CompilerSet".as_ptr().cast(),
            h.services(),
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
pub(crate) unsafe extern "C-unwind" fn reovim_script_host_execute(
    name: *const u8,
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        let mut len = 0;
        let script =
            crate::completion::reovim_script_get(e.cast(), &mut len, (*h.settings()).options());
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
pub(crate) unsafe extern "C-unwind" fn reovim_script_host_file(
    name: *const u8,
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        if (*e).skip == 0 {
            let mut path = [0u8; 4096];
            assert!(id(h, 15) as usize <= path.len());
            super::ex_cmds_retired::reovim_buffer_full_name(
                (*e).arg,
                path.as_mut_ptr(),
                id(h, 15) as usize,
                false,
            );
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
pub(crate) unsafe extern "C-unwind" fn reovim_script_host_range(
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
pub(crate) unsafe extern "C-unwind" fn reovim_ex_drop(
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        super::ex_cmds_retired::set_arglist((*e).arg);
        if argument_count(h) == 0 {
            return;
        }
        if *h.modifier_tab() != 0 {
            super::ex_cmds_retired::ex_all(e);
            *h.modifier_tab() = 0;
            super::ex_cmds_retired::ex_rewind(e);
            return;
        }
        let alist = field::<*mut c_void>(window(h), 16, h);
        let entries = field::<*mut c_void>(alist, 18, h);
        let b = super::ex_cmds_retired::buflist_findnr(field(entries, 19, h));
        let mut t = *(*h.range()).first_tab();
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
                    if !super::ex_cmds_retired::bufIsChanged(current(h)) {
                        let saved = field::<i32>(current(h), 23, h);
                        *slot::<i32>(current(h), 23, h) = 1;
                        super::ex_cmds_retired::reovim_buffer_check_timestamp(current(h));
                        *slot::<i32>(current(h), 23, h) = saved;
                    }
                    if field::<i32>(current(h), 24, h) & id(h, 21) != 0 {
                        super::ex_cmds_retired::ex_rewind(e);
                    }
                    if !(*e).do_ecmd_cmd.is_null() {
                        let did =
                            super::ex_cmds_retired::retired_set_swapcommand((*e).do_ecmd_cmd, 0);
                        (*h.services()).command((*e).do_ecmd_cmd, None, ptr::null_mut(), id(h, 18));
                        if did {
                            super::ex_cmds_retired::set_vim_var_string(id(h, 17), ptr::null(), -1);
                        }
                    }
                    return;
                }
                w = super::ranges::read(w, 5, &*h.range());
            }
            t = super::ranges::read(t, 10, &*h.range());
        }
        let mut split = false;
        if !super::ex_cmds_retired::buf_hide(current(h)) {
            *h.emsg_off() += 1;
            split = reovim_cmd_check_changed(current(h), 1 | 16, host);
            *h.emsg_off() -= 1;
        }
        if split {
            (*e).cmdidx = id(h, 19);
            *(*e).cmd = b's';
        } else {
            (*e).cmdidx = id(h, 20);
        }
        super::ex_cmds_retired::ex_rewind(e);
    }
}
/// # Safety
/// Iterator nodes are validated or replaced after commands that may close windows/buffers.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_listdo(
    e: *mut Exarg,
    host: *const BufferCommandHost,
) {
    unsafe {
        let h = &*host;
        let _nav = &*h.navigation();
        if field::<i32>(window(h), 9, h) != 0 {
            if ((*e).cmdidx == id(h, 9) || (*e).cmdidx == id(h, 11)) && (*e).forceit == 0 {
                buffer_message(5, ptr::null());
                return;
            }
            if crate::command::ex_docmd_retired::win_valid(*h.previous_window())
                && field::<i32>(*h.previous_window(), 9, h) == 0
            {
                crate::command::ex_docmd_retired::win_goto(*h.previous_window());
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
        *h.overwrite() += 1;
        if (*e).cmdidx != id(h, 4) && (*e).cmdidx != id(h, 5) {
            save_ei = crate::autocmd::dispatch::reovim_autocmd_disable_event(
                c",Syntax".as_ptr().cast_mut().cast(),
                crate::host_tables::autocmd_dispatch(),
            );
            let mut b = *(*h.range()).first_buffer();
            while !b.is_null() {
                *slot::<i32>(b, 13, h) &= !id(h, 12);
                b = next(h, b);
            }
        }
        if (*e).cmdidx == id(h, 4)
            || (*e).cmdidx == id(h, 5)
            || super::ex_cmds_retired::buf_hide(current(h))
            || !reovim_cmd_check_changed(
                current(h),
                1 | if (*e).forceit != 0 { 4 } else { 0 } | 16,
                host,
            )
        {
            let mut next_number = 0;
            let mut i = 0;
            let mut w = *(*h.range()).first_window();
            let mut t = *(*h.range()).first_tab();
            if (*e).cmdidx == id(h, 4) {
                while !w.is_null() && i + 1 < (*e).line1 {
                    i += 1;
                    w = super::ranges::read(w, 5, &*h.range());
                }
            } else if (*e).cmdidx == id(h, 5) {
                while !t.is_null() && i + 1 < (*e).line1 {
                    i += 1;
                    t = super::ranges::read(t, 10, &*h.range());
                }
            } else if (*e).cmdidx == id(h, 6) {
                i = (*e).line1 - 1;
            }
            let mut b = current(h);
            let mut qf_size = 0;
            if (*e).cmdidx == id(h, 7) {
                b = *(*h.range()).first_buffer();
                while !b.is_null()
                    && (super::ranges::read::<i32>(b, 3, &*h.range()) < (*e).line1
                        || field::<i32>(b, 21, h) == 0)
                {
                    if super::ranges::read::<i32>(b, 3, &*h.range()) > (*e).line2 {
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
                        super::ranges::read(b, 3, &*h.range()),
                        crate::host_tables::window(),
                    );
                }
            } else if is_quickfix(e, h) {
                qf_size = crate::command::ex_docmd_retired::qf_get_valid_size(e);
                assert!((*e).line1 >= 0);
                if qf_size == 0 || (*e).line1 as usize > qf_size {
                    b = ptr::null_mut();
                } else {
                    super::ex_cmds_retired::ex_cc(e);
                    b = current(h);
                    i = (*e).line1 - 1;
                    if (*e).addr_count <= 0 {
                        assert!(qf_size < i32::MAX as usize);
                        (*e).line2 = qf_size as i32;
                    }
                }
            } else {
                super::ex_cmds_retired::setpcmark();
            }
            *h.list_busy() = true;
            while !*h.interrupted() && !b.is_null() {
                let mut execute = true;
                if (*e).cmdidx == id(h, 6) {
                    if i == argument_count(h) {
                        break;
                    }
                    if field::<i32>(window(h), 14, h) != i
                        || !super::ex_cmds_retired::editing_arg_idx(window(h))
                    {
                        super::ex_cmds_retired::do_argfile(e, i);
                    }
                    if field::<i32>(window(h), 14, h) != i {
                        break;
                    }
                } else if (*e).cmdidx == id(h, 4) {
                    if !crate::command::ex_docmd_retired::win_valid(w) {
                        break;
                    }
                    assert!(!w.is_null());
                    execute = !field::<bool>(w, 10, h)
                        || (!field::<bool>(w, 11, h) && field::<bool>(w, 12, h));
                    if execute {
                        crate::command::ex_docmd_retired::win_goto(w);
                        if window(h) != w {
                            break;
                        }
                    }
                    w = super::ranges::read(w, 5, &*h.range());
                } else if (*e).cmdidx == id(h, 5) {
                    if !crate::command::ex_docmd_retired::valid_tabpage(t) {
                        break;
                    }
                    assert!(!t.is_null());
                    crate::value::window::reovim_goto_tabpage_tp(
                        t,
                        true,
                        true,
                        crate::host_tables::window(),
                    );
                    t = super::ranges::read(t, 10, &*h.range());
                } else if (*e).cmdidx == id(h, 7) {
                    next_number = -1;
                    let mut p = next(h, current(h));
                    while !p.is_null() {
                        if field::<i32>(p, 21, h) != 0 {
                            next_number = super::ranges::read(p, 3, &*h.range());
                            break;
                        }
                        p = next(h, p);
                    }
                }
                i += 1;
                if execute {
                    let getter: Option<Getter> = mem::transmute((*e).ea_getline);
                    (*h.services()).command((*e).arg, getter, (*e).cookie, id(h, 14));
                }
                if (*e).cmdidx == id(h, 7) {
                    if next_number < 0 || next_number > (*e).line2 {
                        break;
                    }
                    let mut exists = false;
                    let mut p = *(*h.range()).first_buffer();
                    while !p.is_null() {
                        if super::ranges::read::<i32>(p, 3, &*h.range()) == next_number {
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
                    if super::ranges::read::<i32>(current(h), 3, &*h.range()) != next_number {
                        break;
                    }
                }
                if is_quickfix(e, h) {
                    assert!(i >= 0);
                    if i as usize >= qf_size || i >= (*e).line2 {
                        break;
                    }
                    let index = crate::command::ex_docmd_retired::qf_get_cur_idx(e);
                    super::ex_cmds_retired::ex_cnext(e);
                    if crate::command::ex_docmd_retired::qf_get_cur_idx(e) == index {
                        break;
                    }
                }
                if (*e).cmdidx == id(h, 4) && execute {
                    crate::command::ex_docmd_retired::validate_cursor(window(h));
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
            *h.list_busy() = false;
        }
        *h.overwrite() -= 1;
        if !save_ei.is_null() {
            crate::autocmd::dispatch::reovim_autocmd_restore_event(
                save_ei,
                crate::host_tables::autocmd_dispatch(),
            );
            let mut b = *(*h.range()).first_buffer();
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
                    following = *(*h.range()).first_buffer();
                }
                b = following;
            }
        }
    }
}
unsafe fn is_quickfix(e: *mut Exarg, h: &BufferCommandHost) -> bool {
    unsafe { [8, 9, 10, 11].iter().any(|i| (*e).cmdidx == id(h, *i)) }
}
