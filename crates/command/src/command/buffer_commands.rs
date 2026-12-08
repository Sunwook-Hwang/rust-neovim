//! Changed-buffer ownership, autowrite and command-list iteration.
use super::{lines::Getter, ranges::Exarg};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup};
use core::{ffi::c_void, mem, ptr};
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveTabpage, TabpageRef, WindowRef, buf, tab, win,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferReference {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}

impl Default for BufferReference {
    fn default() -> Self {
        Self {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        }
    }
}

#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    (&raw const super::ex_cmds_retired::reovim_buffer_command_ids).cast()
}
#[inline(always)]
pub(crate) fn autowrite() -> *const i32 {
    crate::startup::globals_retired::p_aw
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn autowrite_all() -> *const i32 {
    crate::startup::globals_retired::p_awa
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn write() -> *const i32 {
    crate::startup::globals_retired::p_write
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn confirm() -> *const i32 {
    crate::startup::globals_retired::p_confirm
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn modifier_flags() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .cast()
}
#[inline(always)]
pub(crate) fn modifier_tab() -> *mut i32 {
    (crate::startup::globals_retired::cmdmod.get().cast::<u8>())
        .wrapping_byte_add(8)
        .cast()
}
#[inline(always)]
pub(crate) fn exiting() -> *mut bool {
    crate::startup::globals_retired::exiting
        .get()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn message_row() -> *mut i32 {
    crate::startup::globals_retired::msg_row.get().cast::<i32>()
}
#[inline(always)]
pub(crate) fn command_row() -> *const i32 {
    crate::startup::globals_retired::cmdline_row
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn no_wait() -> *mut i32 {
    crate::startup::globals_retired::no_wait_return
        .get()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn interrupted() -> *const bool {
    crate::startup::globals_retired::got_int
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn previous_window() -> *const *mut c_void {
    crate::startup::globals_retired::prevwin
        .get()
        .cast_const()
        .cast::<*mut c_void>()
}
fn buffer_message(kind: i32, arg: *const u8) -> bool {
    use crate::message::FormatArg;
    // SAFETY: Static error strings are NUL-terminated; `arg` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => crate::message::reovim_msg(
                c"Warning: Entered other buffer unexpectedly (check autocommands)"
                    .as_ptr()
                    .cast(),
                0,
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
/// Format a confirmation dialog prompt into `dst`, defaulting `None` buffer names to `"Untitled"`.
pub(crate) fn format_dialog_message_slice(
    dst: &mut [u8],
    prefix: &[u8],
    name: Option<&[u8]>,
    suffix: &[u8],
) -> usize {
    super::shell_controller::bounded_write_slice(
        dst,
        &[prefix, name.unwrap_or(b"Untitled"), suffix],
    )
}

/// Format `"compiler/<arg>.*"` into `dst` with bounded truncation and NUL termination.
pub(crate) fn format_compiler_path_slice(dst: &mut [u8], arg: &[u8]) -> usize {
    super::shell_controller::bounded_write_slice(dst, &[b"compiler/", arg, b".*"])
}
fn buffer_dialog(all: bool, text: *mut u8) -> i32 {
    const VIM_QUESTION: i32 = 4;
    // SAFETY: Caller supplies a valid NUL-terminated dialog prompt string on the editor main thread.
    unsafe {
        if all {
            crate::message::reovim_vim_dialog_yesnoallcancel(VIM_QUESTION, ptr::null_mut(), text, 1)
        } else {
            crate::message::reovim_vim_dialog_yesnocancel(VIM_QUESTION, ptr::null_mut(), text, 1)
        }
    }
}
fn id(i: usize) -> i32 {
    super::ex_cmds_retired::reovim_buffer_command_ids[i]
}
use super::ranges::cur_buffer as current;
use super::ranges::cur_window as window;
fn reference(b: LiveBuffer<'_>) -> BufferReference {
    // SAFETY: `LiveBuffer` guarantees `b` is a live `buf_T*` on the editor main thread.
    unsafe {
        let mut r = BufferReference::default();
        super::ex_cmds_retired::set_bufref((&mut r as *mut BufferReference).cast(), b.as_ptr());
        r
    }
}
fn next(b: LiveBuffer<'_>) -> *mut c_void {
    b.read(buf::NEXT)
}
fn confirmed() -> bool {
    // SAFETY: Main-thread confirm/cmdmod globals are initialized.
    unsafe { *confirm() != 0 || *modifier_flags() & id(0) != 0 }
}
/// # Safety
/// Native buffer remains live until a write callback; buffer references track deletion.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_autowrite(b: *mut c_void, force: bool) -> i32 {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        let buf_ref = BufferRef::from_raw_unchecked(b);
        if (*autowrite() == 0 && *autowrite_all() == 0)
            || *write() == 0
            || super::ex_cmds_retired::bt_dontwrite(b)
            || (!force && buf_ref.read(buf::READONLY) != 0)
            || buf_ref.read(buf::FULL_NAME).is_null()
        {
            return 0;
        }
        let mut r = reference(LiveBuffer::from_raw(b).expect("autowrite buf non-null"));
        let result = reovim_cmd_write_all(b, force);
        if super::ex_cmds_retired::bufref_valid((&mut r as *mut BufferReference).cast())
            && super::ex_cmds_retired::bufIsChanged(b)
        {
            0
        } else {
            result
        }
    }
}
/// # Safety
/// Traversal follows Native restart semantics when autocommands delete a buffer.
pub(crate) extern "C-unwind" fn reovim_cmd_autowrite_all() {
    // SAFETY: Main-thread buffer list and write globals are initialized.
    unsafe {
        if (*autowrite() == 0 && *autowrite_all() == 0) || *write() == 0 {
            return;
        }
        let mut b = *super::ranges::first_buffer();
        while let Some(live_b) = LiveBuffer::from_raw(b) {
            if super::ex_cmds_retired::bufIsChanged(b)
                && live_b.read(buf::READONLY) == 0
                && !super::ex_cmds_retired::bt_dontwrite(b)
            {
                let mut r = reference(live_b);
                reovim_cmd_write_all(b, false);
                if !super::ex_cmds_retired::bufref_valid((&mut r as *mut BufferReference).cast()) {
                    b = *super::ranges::first_buffer();
                }
            }
            b = LiveBuffer::from_raw(b).map_or(ptr::null_mut(), next);
        }
    }
}
/// # Safety
/// Callers use CCGD flags; buffer validity is checked after writing and dialogs.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_check_changed(
    b: *mut c_void,
    flags: i32,
) -> bool {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        let force = flags & 4 != 0;
        let live_b = LiveBuffer::from_raw(b).expect("check_changed buf non-null");
        let mut r = reference(live_b);
        if !force
            && super::ex_cmds_retired::bufIsChanged(b)
            && (flags & 2 != 0 || live_b.read(buf::WINDOWS) <= 1)
            && (flags & 1 == 0 || reovim_cmd_autowrite(b, force) == 0)
        {
            if confirmed() && *write() != 0 {
                let mut count = 0;
                if flags & 8 != 0 {
                    let mut p = *super::ranges::first_buffer();
                    while let Some(live_p) = LiveBuffer::from_raw(p) {
                        if super::ex_cmds_retired::bufIsChanged(p)
                            && !live_p.read(buf::FULL_NAME).is_null()
                        {
                            count += 1;
                        }
                        p = next(live_p);
                    }
                }
                if !super::ex_cmds_retired::bufref_valid((&mut r as *mut BufferReference).cast()) {
                    return false;
                }
                reovim_cmd_dialog_changed(b, count > 1);
                if !super::ex_cmds_retired::bufref_valid((&mut r as *mut BufferReference).cast()) {
                    return false;
                }
                return super::ex_cmds_retired::bufIsChanged(b);
            }
            if flags & 16 != 0 {
                super::ex_cmds_retired::no_write_message()
            } else {
                crate::storage::buffer::reovim_buffer_no_write(current(), false);
            }
            return true;
        }
        false
    }
}
/// # Safety
/// Dialog callbacks follow the original Native buffer lifetime and overwrite contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_dialog_changed(b: *mut c_void, all: bool) {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread; buffer refs guard reentry.
    unsafe {
        let mut text = [0u8; 1000];
        let mut e = super::ex_docmd_retired::empty_exarg();
        let buf_ref = BufferRef::from_raw_unchecked(b);
        let name_ptr = buf_ref.read(buf::FNAME);
        let name =
            (!name_ptr.is_null()).then(|| core::ffi::CStr::from_ptr(name_ptr.cast()).to_bytes());
        format_dialog_message_slice(&mut text, b"Save changes to \"", name, b"\"?");
        match buffer_dialog(all, text.as_mut_ptr()) {
            2 => {
                let empty = buf_ref.read(buf::FNAME).is_null();
                if empty {
                    crate::value::window::reovim_buf_set_name(
                        buf_ref.read(buf::NUMBER),
                        c"Untitled".as_ptr().cast_mut().cast(),
                    );
                }
                if super::ex_cmds_retired::retired_check_overwrite(
                    &mut e,
                    b,
                    buf_ref.read(buf::FNAME),
                    buf_ref.read(buf::FULL_NAME),
                    false,
                ) == 1
                    && reovim_cmd_write_all(b, false) == 1
                {
                    return;
                }
                if empty {
                    buf_ref.write(buf::FNAME, ptr::null_mut());
                    let full = buf_ref.read(buf::FULL_NAME);
                    reovim_xfree(full.cast());
                    buf_ref.write(buf::FULL_NAME, ptr::null_mut());
                    let short = buf_ref.read(buf::SFNAME);
                    reovim_xfree(short.cast());
                    buf_ref.write(buf::SFNAME, ptr::null_mut());
                }
            }
            3 => crate::storage::change::reovim_change_unchanged(b, true, false),
            5 => {
                let mut p = *super::ranges::first_buffer();
                while let Some(live_p) = LiveBuffer::from_raw(p) {
                    if super::ex_cmds_retired::bufIsChanged(p)
                        && !live_p.read(buf::FULL_NAME).is_null()
                        && live_p.read(buf::READONLY) == 0
                    {
                        let mut r = reference(live_p);
                        if !live_p.read(buf::FNAME).is_null()
                            && super::ex_cmds_retired::retired_check_overwrite(
                                &mut e,
                                p,
                                live_p.read(buf::FNAME),
                                live_p.read(buf::FULL_NAME),
                                false,
                            ) == 1
                        {
                            reovim_cmd_write_all(p, false);
                        }
                        if !super::ex_cmds_retired::bufref_valid(
                            (&mut r as *mut BufferReference).cast(),
                        ) {
                            p = *super::ranges::first_buffer();
                        }
                    }
                    p = LiveBuffer::from_raw(p).map_or(ptr::null_mut(), next);
                }
            }
            6 => {
                let mut p = *super::ranges::first_buffer();
                while let Some(live_p) = LiveBuffer::from_raw(p) {
                    crate::storage::change::reovim_change_unchanged(p, true, false);
                    p = next(live_p);
                }
            }
            _ => {}
        }
    }
}
/// # Safety
/// The terminal name is borrowed for the duration of the Native dialog.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_close_terminal(b: *mut c_void) -> bool {
    // SAFETY: Caller supplies a live `buf_T*` with null or NUL-terminated `b_fname`.
    unsafe {
        let mut text = [0u8; 1000];
        let name = BufferRef::from_raw_unchecked(b).read(buf::FNAME);
        let label = if name.is_null() {
            b"?".as_slice()
        } else {
            core::ffi::CStr::from_ptr(name.cast()).to_bytes()
        };
        format_dialog_message_slice(&mut text, b"Close \"", Some(label), b"\"?");
        buffer_dialog(false, text.as_mut_ptr()) == 2
    }
}
/// # Safety
/// Buffer and Native write callbacks obey abandonment contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_can_abandon(b: *mut c_void, force: bool) -> bool {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        super::ex_cmds_retired::buf_hide(b)
            || !super::ex_cmds_retired::bufIsChanged(b)
            || BufferRef::from_raw_unchecked(b).read(buf::WINDOWS) > 1
            || reovim_cmd_autowrite(b, force) == 1
            || force
    }
}
/// Append `number` to `numbers` if not already present (preserves first-seen order).
fn push_unique_buf_nr(numbers: &mut Vec<i32>, number: i32) {
    if !numbers.contains(&number) {
        numbers.push(number);
    }
}
/// # Safety
/// Buffer names and line count are reread before entering the Native write service.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_write_all(b: *mut c_void, force: bool) -> i32 {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        let old = current();
        let buf_ref = BufferRef::from_raw_unchecked(b);
        let result = super::ex_cmds_retired::buf_write(
            b,
            buf_ref.read(buf::FULL_NAME),
            buf_ref.read(buf::FNAME),
            1,
            buf_ref.read(buf::LINES),
            ptr::null_mut(),
            false,
            force,
            true,
            false,
        );
        if current() != old {
            crate::message::reovim_msg_source(id(1));
            buffer_message(0, ptr::null());
        }
        result
    }
}
pub fn reovim_cmd_check_filename() -> i32 {
    // SAFETY: Main-thread `curbuf` is initialized.
    let missing = unsafe {
        BufferRef::from_raw_unchecked(current())
            .read(buf::FULL_NAME)
            .is_null()
    };
    if missing {
        buffer_message(1, ptr::null());
        0
    } else {
        1
    }
}
/// # Safety
/// Native timestamp callbacks may change current state; suppression is restored afterward.
pub(crate) fn reovim_ex_checktime(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:checktime`.
    unsafe {
        let saved = reovim_base::editor_globals::no_check_timestamps();
        reovim_base::editor_globals::set_no_check_timestamps(0);
        if (*e).addr_count == 0 {
            super::ex_cmds_retired::check_timestamps(0);
        } else {
            let b = super::ex_cmds_retired::buflist_findnr((*e).line2);
            if !b.is_null() {
                super::ex_cmds_retired::reovim_buffer_check_timestamp(b);
            }
        }
        reovim_base::editor_globals::set_no_check_timestamps(saved);
    }
}
fn argument_count() -> i32 {
    super::ranges::win_arglist_len(window())
}
fn tab_first(t: LiveTabpage<'_>) -> *mut c_void {
    // SAFETY: Main-thread `curtab`/`firstwin` globals are initialized; `LiveTabpage` guarantees `t` is live.
    unsafe {
        if t.as_ptr() == *super::ranges::tab() {
            *super::ranges::first_window()
        } else {
            t.read(tab::FIRST)
        }
    }
}
/// # Safety
/// Snapshot buffer numbers survive callback deletion; refs guard later dereferences.
pub(crate) fn reovim_cmd_changed_any(hidden: bool, unload: bool) -> bool {
    // SAFETY: Main-thread buffer/window/tabpage lists are initialized.
    unsafe {
        let mut count = 0usize;
        let mut b = *super::ranges::first_buffer();
        while let Some(live_b) = LiveBuffer::from_raw(b) {
            count += 1;
            b = next(live_b);
        }
        if count == 0 {
            return false;
        }
        let mut numbers = Vec::with_capacity(count);
        numbers.push(BufferRef::from_raw_unchecked(current()).read(buf::NUMBER));
        let mut w = *super::ranges::first_window();
        while !w.is_null() {
            let win_ref = WindowRef::from_raw_unchecked(w);
            let wb = win_ref.read(win::BUFFER);
            if wb != current() {
                push_unique_buf_nr(
                    &mut numbers,
                    BufferRef::from_raw_unchecked(wb).read(buf::NUMBER),
                );
            }
            w = win_ref.read(win::NEXT);
        }
        let mut t = *super::ranges::first_tab();
        while let Some(live_t) = LiveTabpage::from_raw(t) {
            if t != *super::ranges::tab() {
                let mut w = tab_first(live_t);
                while !w.is_null() {
                    let win_ref = WindowRef::from_raw_unchecked(w);
                    push_unique_buf_nr(
                        &mut numbers,
                        BufferRef::from_raw_unchecked(win_ref.read(win::BUFFER)).read(buf::NUMBER),
                    );
                    w = win_ref.read(win::NEXT);
                }
            }
            t = live_t.read(tab::NEXT);
        }
        b = *super::ranges::first_buffer();
        while let Some(live_b) = LiveBuffer::from_raw(b) {
            push_unique_buf_nr(&mut numbers, live_b.read(buf::NUMBER));
            b = next(live_b);
        }
        let mut found = ptr::null_mut();
        for nr in numbers {
            b = super::ex_cmds_retired::buflist_findnr(nr);
            let Some(live_b) = LiveBuffer::from_raw(b) else {
                continue;
            };
            if (!hidden || live_b.read(buf::WINDOWS) == 0)
                && super::ex_cmds_retired::bufIsChanged(b)
            {
                let mut r = reference(live_b);
                if reovim_cmd_check_changed(b, (if *autowrite_all() != 0 { 1 } else { 0 }) | 2 | 8)
                    && super::ex_cmds_retired::bufref_valid((&mut r as *mut BufferReference).cast())
                {
                    found = b;
                    break;
                }
            }
        }
        if found.is_null() {
            return false;
        }
        *exiting() = false;
        if !confirmed() {
            if reovim_base::editor_globals::vgetc_busy() > 0 {
                *message_row() = *command_row();
                reovim_base::editor_globals::set_msg_col(0);
                reovim_base::editor_globals::set_msg_didout(false);
            }
            let found_ref = BufferRef::from_raw_unchecked(found);
            let emitted = if !found_ref.read(buf::TERMINAL).is_null()
                && crate::event::channel::reovim_channel_job_running_native(
                    found_ref.read(buf::CHANNEL) as u64,
                ) {
                buffer_message(2, found_ref.read(buf::FNAME).cast_const())
            } else {
                let special = super::ex_cmds_retired::buf_spname(found);
                let name = if !special.is_null() {
                    super::ex_cmds_retired::buf_spname(found)
                } else {
                    found_ref.read(buf::FNAME)
                };
                buffer_message(3, name)
            };
            if emitted && reovim_base::editor_globals::msg_didany() {
                let saved = *no_wait();
                *no_wait() = 0;
                crate::message::reovim_wait_return(0);
                *no_wait() = saved;
            }
        }
        let mut live = true;
        if found != current() {
            let mut t = *super::ranges::first_tab();
            'tabs: while let Some(live_t) = LiveTabpage::from_raw(t) {
                let mut w = tab_first(live_t);
                while !w.is_null() {
                    let win_ref = WindowRef::from_raw_unchecked(w);
                    if win_ref.read(win::BUFFER) == found {
                        let mut r =
                            reference(LiveBuffer::from_raw(found).expect("found buf non-null"));
                        crate::value::window::reovim_goto_tabpage_win(t, w);
                        live = super::ex_cmds_retired::bufref_valid(
                            (&mut r as *mut BufferReference).cast(),
                        );
                        break 'tabs;
                    }
                    w = win_ref.read(win::NEXT);
                }
                t = live_t.read(tab::NEXT);
            }
        }
        if live && found != current() {
            crate::value::window::frame::direct::set_curbuf(
                found,
                if unload { id(2) } else { id(3) },
                true,
            );
        }
        true
    }
}
/// # Safety
/// Compiler runtime callbacks may mutate variables and Exarg; all state is reread.
pub(crate) fn reovim_ex_compiler(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:compiler`.
    unsafe {
        if *(*e).arg == 0 {
            super::services::command(
                c"echo globpath(&rtp, 'compiler/*.vim')"
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                None,
                ptr::null_mut(),
                super::services::command_flags(),
            );
            super::services::command(
                c"echo globpath(&rtp, 'compiler/*.lua')"
                    .as_ptr()
                    .cast_mut()
                    .cast(),
                None,
                ptr::null_mut(),
                super::services::command_flags(),
            );
            return;
        }
        let len = core::ffi::CStr::from_ptr((*e).arg.cast()).count_bytes();
        let capacity = len + 14;
        let path = reovim_xmalloc(capacity).cast::<u8>();
        let mut old = ptr::null_mut();
        if (*e).forceit != 0 {
            super::services::reovim_do_cmdline_cmd(
                c"command -nargs=* -keepscript CompilerSet set <args>"
                    .as_ptr()
                    .cast(),
            );
        } else {
            old = crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
                c"g:current_compiler".as_ptr().cast(),
            );
            if !old.is_null() {
                old = reovim_xstrdup(old);
            }
            super::services::reovim_do_cmdline_cmd(
                c"command -nargs=* -keepscript CompilerSet setlocal <args>"
                    .as_ptr()
                    .cast(),
            );
        }
        crate::value::expression::evaluator::parser::reovim_do_unlet(
            c"g:current_compiler".as_ptr().cast(),
            18,
            true,
        );
        crate::value::expression::evaluator::parser::reovim_do_unlet(
            c"b:current_compiler".as_ptr().cast(),
            18,
            true,
        );
        // snprintf truncation contract: callbacks may alter e.arg after capacity was computed.
        let arg_bytes = core::ffi::CStr::from_ptr((*e).arg.cast()).to_bytes();
        let path_slice = core::slice::from_raw_parts_mut(path, capacity);
        format_compiler_path_slice(path_slice, arg_bytes);
        if crate::command::ex_docmd_retired::source_runtime_vim_lua(path, id(16)) == 0 {
            buffer_message(4, (*e).arg);
        }
        reovim_xfree(path.cast());
        super::services::reovim_do_cmdline_cmd(c":delcommand CompilerSet".as_ptr().cast());
        let value = crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
            c"g:current_compiler".as_ptr().cast(),
        );
        if !value.is_null() {
            crate::value::expression::evaluator::vars::reovim_vars_internal_string(
                c"b:current_compiler".as_ptr().cast(),
                value,
            );
        }
        if (*e).forceit == 0 {
            if !old.is_null() {
                crate::value::expression::evaluator::vars::reovim_vars_internal_string(
                    c"g:current_compiler".as_ptr().cast(),
                    old,
                );
                reovim_xfree(old.cast());
            } else {
                crate::value::expression::evaluator::parser::reovim_do_unlet(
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
pub(crate) fn reovim_script_host_execute(name: *const u8, e: *mut Exarg) {
    // SAFETY: `name` is a static provider name and `e` is a valid main-thread `Exarg*`.
    unsafe {
        let mut len = 0;
        let script = crate::completion::reovim_script_get(e.cast(), &mut len);
        if !script.is_null() {
            let args = crate::value::tv_list_alloc(3);
            crate::value::tv_list_append_allocated_string(args, script);
            crate::value::reovim_tv_list_append_number(args, i64::from((*e).line1));
            crate::value::reovim_tv_list_append_number(args, i64::from((*e).line2));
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
pub(crate) fn reovim_script_host_file(name: *const u8, e: *mut Exarg) {
    // SAFETY: `name` is a static provider name and `e` is a valid main-thread `Exarg*`.
    unsafe {
        if (*e).skip == 0 {
            let mut path = [0u8; 4096];
            assert!(id(15) as usize <= path.len());
            super::ex_cmds_retired::reovim_buffer_full_name(
                (*e).arg,
                path.as_mut_ptr(),
                id(15) as usize,
                false,
            );
            let args = crate::value::tv_list_alloc(3);
            crate::value::tv_list_append_string(args, path.as_ptr(), -1);
            crate::value::reovim_tv_list_append_number(args, i64::from((*e).line1));
            crate::value::reovim_tv_list_append_number(args, i64::from((*e).line2));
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
pub(crate) fn reovim_script_host_range(name: *const u8, e: *mut Exarg) {
    // SAFETY: `name` is a static provider name and `e` is a valid main-thread `Exarg*`.
    unsafe {
        if (*e).skip == 0 {
            let args = crate::value::tv_list_alloc(3);
            crate::value::reovim_tv_list_append_number(args, i64::from((*e).line1));
            crate::value::reovim_tv_list_append_number(args, i64::from((*e).line2));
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
pub(crate) fn reovim_ex_drop(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:drop`.
    unsafe {
        super::ex_cmds_retired::set_arglist((*e).arg);
        if argument_count() == 0 {
            return;
        }
        if *modifier_tab() != 0 {
            super::ex_cmds_retired::ex_all(e);
            *modifier_tab() = 0;
            super::ex_cmds_retired::ex_rewind(e);
            return;
        }
        let alist = WindowRef::from_raw_unchecked(window()).read(win::ALIST);
        let entries = *alist.cast::<u8>().add(16).cast::<*mut c_void>();
        let fnum = *entries.cast::<u8>().add(8).cast::<i32>();
        let b = super::ex_cmds_retired::buflist_findnr(fnum);
        let mut t = *super::ranges::first_tab();
        while let Some(live_t) = LiveTabpage::from_raw(t) {
            let mut w = tab_first(live_t);
            while !w.is_null() {
                if WindowRef::from_raw_unchecked(w).read(win::BUFFER) == b {
                    crate::value::window::reovim_goto_tabpage_win(t, w);
                    WindowRef::from_raw_unchecked(window()).write(win::ARG_INDEX, 0);
                    if !super::ex_cmds_retired::bufIsChanged(current()) {
                        let cur_ref = BufferRef::from_raw_unchecked(current());
                        let saved = cur_ref.read(buf::AUTOREAD);
                        cur_ref.write(buf::AUTOREAD, 1);
                        super::ex_cmds_retired::reovim_buffer_check_timestamp(current());
                        BufferRef::from_raw_unchecked(current()).write(buf::AUTOREAD, saved);
                    }
                    if BufferRef::from_raw_unchecked(current()).read(buf::MLFLAGS) & id(21) != 0 {
                        super::ex_cmds_retired::ex_rewind(e);
                    }
                    if !(*e).do_ecmd_cmd.is_null() {
                        let did =
                            super::ex_cmds_retired::retired_set_swapcommand((*e).do_ecmd_cmd, 0);
                        super::services::command((*e).do_ecmd_cmd, None, ptr::null_mut(), id(18));
                        if did {
                            super::ex_cmds_retired::set_vim_var_string(id(17), ptr::null(), -1);
                        }
                    }
                    return;
                }
                w = WindowRef::from_raw_unchecked(w).read(win::NEXT);
            }
            t = TabpageRef::from_raw_unchecked(t).read(tab::NEXT);
        }
        let mut split = false;
        if !super::ex_cmds_retired::buf_hide(current()) {
            reovim_base::editor_globals::add_emsg_off(1);
            split = reovim_cmd_check_changed(current(), 1 | 16);
            reovim_base::editor_globals::add_emsg_off(-(1));
        }
        if split {
            (*e).cmdidx = id(19);
            *(*e).cmd = b's';
        } else {
            (*e).cmdidx = id(20);
        }
        super::ex_cmds_retired::ex_rewind(e);
    }
}
/// # Safety
/// Iterator nodes are validated or replaced after commands that may close windows/buffers.
pub(crate) fn reovim_ex_listdo(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:argdo`/`:bufdo`/`:windo`/`:tabdo`/`:cdo`/`:ldo`.
    unsafe {
        if WindowRef::from_raw_unchecked(window()).read(win::FIXBUF) != 0 {
            if ((*e).cmdidx == id(9) || (*e).cmdidx == id(11)) && (*e).forceit == 0 {
                buffer_message(5, ptr::null());
                return;
            }
            if crate::command::ex_docmd_retired::win_valid(*previous_window())
                && WindowRef::from_raw_unchecked(*previous_window()).read(win::FIXBUF) == 0
            {
                crate::command::ex_docmd_retired::win_goto(*previous_window());
            }
            if WindowRef::from_raw_unchecked(window()).read(win::FIXBUF) != 0 {
                crate::value::window::reovim_win_split(0, 0);
                if WindowRef::from_raw_unchecked(window()).read(win::FIXBUF) != 0 {
                    buffer_message(5, ptr::null());
                    return;
                }
            }
        }
        let mut save_ei = ptr::null_mut();
        reovim_base::editor_globals::set_msg_listdo_overwrite(
            reovim_base::editor_globals::msg_listdo_overwrite() + 1,
        );
        if (*e).cmdidx != id(4) && (*e).cmdidx != id(5) {
            save_ei = crate::autocmd::dispatch::reovim_autocmd_disable_event(
                c",Syntax".as_ptr().cast_mut().cast(),
            );
            let mut b = *super::ranges::first_buffer();
            while let Some(live_b) = LiveBuffer::from_raw(b) {
                let buf_ref = BufferRef::from_raw_unchecked(b);
                let flags = buf_ref.read(buf::FLAGS);
                buf_ref.write(buf::FLAGS, flags & !id(12));
                b = next(live_b);
            }
        }
        if (*e).cmdidx == id(4)
            || (*e).cmdidx == id(5)
            || super::ex_cmds_retired::buf_hide(current())
            || !reovim_cmd_check_changed(current(), 1 | if (*e).forceit != 0 { 4 } else { 0 } | 16)
        {
            let mut next_number = 0;
            let mut i = 0;
            let mut w = *super::ranges::first_window();
            let mut t = *super::ranges::first_tab();
            if (*e).cmdidx == id(4) {
                while !w.is_null() && i + 1 < (*e).line1 {
                    i += 1;
                    w = WindowRef::from_raw_unchecked(w).read(win::NEXT);
                }
            } else if (*e).cmdidx == id(5) {
                while !t.is_null() && i + 1 < (*e).line1 {
                    i += 1;
                    t = TabpageRef::from_raw_unchecked(t).read(tab::NEXT);
                }
            } else if (*e).cmdidx == id(6) {
                i = (*e).line1 - 1;
            }
            let mut b = current();
            let mut qf_size = 0;
            if (*e).cmdidx == id(7) {
                b = *super::ranges::first_buffer();
                while let Some(live_b) = LiveBuffer::from_raw(b) {
                    let bnr = live_b.read(buf::NUMBER);
                    if bnr >= (*e).line1 && live_b.read(buf::LISTED) != 0 {
                        break;
                    }
                    if bnr > (*e).line2 {
                        b = ptr::null_mut();
                        break;
                    }
                    b = next(live_b);
                }
                if let Some(live_b) = LiveBuffer::from_raw(b) {
                    crate::value::window::frame::reovim_goto_buffer(
                        e.cast(),
                        id(13),
                        1,
                        live_b.read(buf::NUMBER),
                    );
                }
            } else if is_quickfix(&*e) {
                qf_size = crate::command::ex_docmd_retired::qf_get_valid_size(e.cast());
                assert!((*e).line1 >= 0);
                if qf_size == 0 || (*e).line1 as usize > qf_size {
                    b = ptr::null_mut();
                } else {
                    super::ex_cmds_retired::ex_cc(e.cast());
                    b = current();
                    i = (*e).line1 - 1;
                    if (*e).addr_count <= 0 {
                        assert!(qf_size < i32::MAX as usize);
                        (*e).line2 = qf_size as i32;
                    }
                }
            } else {
                super::ex_cmds_retired::setpcmark();
            }
            reovim_base::editor_globals::set_listcmd_busy(true);
            while !*interrupted() && !b.is_null() {
                let mut execute = true;
                if (*e).cmdidx == id(6) {
                    if i == argument_count() {
                        break;
                    }
                    if WindowRef::from_raw_unchecked(window()).read(win::ARG_INDEX) != i
                        || !super::ex_cmds_retired::editing_arg_idx(window())
                    {
                        super::ex_cmds_retired::do_argfile(e, i);
                    }
                    if WindowRef::from_raw_unchecked(window()).read(win::ARG_INDEX) != i {
                        break;
                    }
                } else if (*e).cmdidx == id(4) {
                    if !crate::command::ex_docmd_retired::win_valid(w) {
                        break;
                    }
                    assert!(!w.is_null());
                    let win_ref = WindowRef::from_raw_unchecked(w);
                    execute = !win_ref.read(win::FLOATING)
                        || (!win_ref.read(win::HIDE) && win_ref.read(win::FOCUSABLE));
                    if execute {
                        crate::command::ex_docmd_retired::win_goto(w);
                        if window() != w {
                            break;
                        }
                    }
                    w = WindowRef::from_raw_unchecked(w).read(win::NEXT);
                } else if (*e).cmdidx == id(5) {
                    if !crate::command::ex_docmd_retired::valid_tabpage(t) {
                        break;
                    }
                    assert!(!t.is_null());
                    crate::value::window::reovim_goto_tabpage_tp(t, true, true);
                    t = TabpageRef::from_raw_unchecked(t).read(tab::NEXT);
                } else if (*e).cmdidx == id(7) {
                    next_number = -1;
                    let mut p = LiveBuffer::from_raw(current()).map_or(ptr::null_mut(), next);
                    while let Some(live_p) = LiveBuffer::from_raw(p) {
                        if live_p.read(buf::LISTED) != 0 {
                            next_number = live_p.read(buf::NUMBER);
                            break;
                        }
                        p = next(live_p);
                    }
                }
                i += 1;
                if execute {
                    let getter: Option<Getter> = mem::transmute((*e).ea_getline);
                    super::services::command((*e).arg, getter, (*e).cookie, id(14));
                }
                if (*e).cmdidx == id(7) {
                    if next_number < 0 || next_number > (*e).line2 {
                        break;
                    }
                    let mut exists = false;
                    let mut p = *super::ranges::first_buffer();
                    while let Some(live_p) = LiveBuffer::from_raw(p) {
                        if live_p.read(buf::NUMBER) == next_number {
                            exists = true;
                            break;
                        }
                        p = next(live_p);
                    }
                    if !exists {
                        break;
                    }
                    crate::value::window::frame::reovim_goto_buffer(
                        e.cast(),
                        id(13),
                        1,
                        next_number,
                    );
                    if BufferRef::from_raw_unchecked(current()).read(buf::NUMBER) != next_number {
                        break;
                    }
                }
                if is_quickfix(&*e) {
                    assert!(i >= 0);
                    if i as usize >= qf_size || i >= (*e).line2 {
                        break;
                    }
                    let index = crate::command::ex_docmd_retired::qf_get_cur_idx(e.cast());
                    super::ex_cmds_retired::ex_cnext(e.cast());
                    if crate::command::ex_docmd_retired::qf_get_cur_idx(e.cast()) == index {
                        break;
                    }
                }
                if (*e).cmdidx == id(4) && execute {
                    crate::command::ex_docmd_retired::validate_cursor(window());
                    if WindowRef::from_raw_unchecked(window()).read(win::SCROLLBIND) != 0 {
                        crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_check_scrollbind(true);
                    }
                }
                if ((*e).cmdidx == id(4) || (*e).cmdidx == id(5)) && i + 1 > (*e).line2 {
                    break;
                }
                if (*e).cmdidx == id(6) && i >= (*e).line2 {
                    break;
                }
            }
            reovim_base::editor_globals::set_listcmd_busy(false);
        }
        reovim_base::editor_globals::set_msg_listdo_overwrite(
            reovim_base::editor_globals::msg_listdo_overwrite() - 1,
        );
        if !save_ei.is_null() {
            crate::autocmd::dispatch::reovim_autocmd_restore_event(save_ei);
            let mut b = *super::ranges::first_buffer();
            while let Some(live_b) = LiveBuffer::from_raw(b) {
                let mut following = next(live_b);
                if live_b.read(buf::WINDOWS) > 0 && live_b.read(buf::FLAGS) & id(12) != 0 {
                    let buf_ref = BufferRef::from_raw_unchecked(b);
                    let flags = buf_ref.read(buf::FLAGS);
                    buf_ref.write(buf::FLAGS, flags & !id(12));
                    if b == current() {
                        let cur_ref = BufferRef::from_raw_unchecked(current());
                        crate::autocmd::dispatch::reovim_autocmd_apply(
                            id(22),
                            cur_ref.read(buf::SYNTAX_OPTION),
                            cur_ref.read(buf::FNAME),
                            true,
                            current(),
                        );
                    } else {
                        let mut aco = super::ex_docmd_retired::empty_autocmd_save();
                        crate::autocmd::context::reovim_autocmd_prepare(&raw mut aco, b);
                        crate::autocmd::dispatch::reovim_autocmd_apply(
                            id(22),
                            buf_ref.read(buf::SYNTAX_OPTION),
                            buf_ref.read(buf::FNAME),
                            true,
                            b,
                        );
                        crate::autocmd::context::reovim_autocmd_restore(&raw mut aco);
                    }
                    following = *super::ranges::first_buffer();
                }
                b = following;
            }
        }
    }
}
fn is_quickfix(e: &Exarg) -> bool {
    [8, 9, 10, 11].iter().any(|&i| e.cmdidx == id(i))
}

#[cfg(test)]
mod tests {
    use super::{format_compiler_path_slice, format_dialog_message_slice, push_unique_buf_nr};

    #[test]
    fn push_unique_buf_nr_deduplicates_preserving_first_seen_order() {
        let mut numbers = Vec::new();
        for nr in [3, 1, 3, 2, 1, 5, 2] {
            push_unique_buf_nr(&mut numbers, nr);
        }
        assert_eq!(numbers, vec![3, 1, 2, 5]);
    }

    #[test]
    fn format_dialog_message_slice_uses_untitled_for_none_and_truncates() {
        let mut buf = [0u8; 64];
        format_dialog_message_slice(&mut buf, b"Save changes to \"", None, b"\"?");
        assert!(buf.starts_with(b"Save changes to \"Untitled\"?\0"));

        let mut small = [0xAAu8; 10];
        format_dialog_message_slice(&mut small, b"Close \"", Some(b"term"), b"\"?");
        assert_eq!(&small, b"Close \"te\0");
    }

    #[test]
    fn format_compiler_path_slice_formats_and_truncates_on_reentry() {
        let mut buf = [0u8; 32];
        format_compiler_path_slice(&mut buf, b"gcc");
        assert!(buf.starts_with(b"compiler/gcc.*\0"));

        let mut short = [0xAAu8; 14];
        format_compiler_path_slice(&mut short, b"much_longer_name");
        assert_eq!(&short, b"compiler/much\0");
    }
}
