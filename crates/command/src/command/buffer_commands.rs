//! Changed-buffer ownership, autowrite and command-list iteration.
use super::{lines::Getter, ranges::Exarg};
use crate::allocation::{reovim_xfree, reovim_xstrdup};
use core::{ffi::c_void, mem, ptr};
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveBufferMut, LiveTabpage, LiveWindow, buf, tab, win,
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
enum BufferMessage<'a> {
    EnteredOtherBuffer,
    NoFileName,
    JobRunning(Option<&'a [u8]>),
    NoWriteSinceLastChange(Option<&'a [u8]>),
    CompilerNotSupported(&'a [u8]),
    Winfixbuf,
}

fn format_buffer_emsg_slice(
    dst: &mut [u8],
    prefix: &[u8],
    arg: Option<&[u8]>,
    suffix: &[u8],
) -> usize {
    super::shell_controller::bounded_write_slice(dst, &[prefix, arg.unwrap_or(b"[NULL]"), suffix])
}

fn buffer_message(msg: BufferMessage<'_>) -> bool {
    use crate::message::{emsg_cstr, msg_cstr};
    let (prefix, arg, suffix) = match msg {
        BufferMessage::EnteredOtherBuffer => {
            return msg_cstr(
                c"Warning: Entered other buffer unexpectedly (check autocommands)",
                0,
            );
        }
        BufferMessage::NoFileName => return emsg_cstr(c"E32: No file name"),
        BufferMessage::Winfixbuf => {
            return emsg_cstr(c"E1513: Cannot switch buffer. 'winfixbuf' is enabled");
        }
        BufferMessage::JobRunning(arg) => (
            b"E947: Job still running in buffer \"".as_slice(),
            arg,
            b"\"".as_slice(),
        ),
        BufferMessage::NoWriteSinceLastChange(arg) => (
            b"E162: No write since last change for buffer \"".as_slice(),
            arg,
            b"\"".as_slice(),
        ),
        BufferMessage::CompilerNotSupported(arg) => (
            b"E666: Compiler not supported: ".as_slice(),
            Some(arg),
            b"".as_slice(),
        ),
    };
    let mut buf = [0u8; 1025];
    format_buffer_emsg_slice(&mut buf, prefix, arg, suffix);
    core::ffi::CStr::from_bytes_until_nul(&buf).is_ok_and(emsg_cstr)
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
fn buffer_dialog(all: bool, text: &core::ffi::CStr) -> i32 {
    const VIM_QUESTION: i32 = 4;
    let text_ptr = text.as_ptr().cast_mut().cast();
    // SAFETY: `text` is a valid NUL-terminated dialog prompt string on the editor main thread.
    unsafe {
        if all {
            crate::message::reovim_vim_dialog_yesnoallcancel(
                VIM_QUESTION,
                ptr::null_mut(),
                text_ptr,
                1,
            )
        } else {
            crate::message::reovim_vim_dialog_yesnocancel(
                VIM_QUESTION,
                ptr::null_mut(),
                text_ptr,
                1,
            )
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
fn confirmed() -> bool {
    // SAFETY: Main-thread confirm/cmdmod globals are initialized.
    unsafe { *confirm() != 0 || *modifier_flags() & id(0) != 0 }
}
/// # Safety
/// Native buffer remains live until a write callback; buffer references track deletion.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_autowrite(b: *mut c_void, force: bool) -> i32 {
    use crate::value::window::host;
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(live_b) = LiveBuffer::from_raw(b) else {
            return 0;
        };
        if (*autowrite() == 0 && *autowrite_all() == 0)
            || *write() == 0
            || super::ex_cmds_retired::bt_dontwrite(b)
            || (!force && live_b.read(buf::READONLY) != 0)
            || live_b.read(buf::FULL_NAME).is_null()
        {
            return 0;
        }
        let mut r = reference(live_b);
        let result = reovim_cmd_write_all(b, force);
        if super::ex_cmds_retired::bufref_valid((&raw mut r).cast())
            && host::is_buffer_changed(live_b)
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
    use crate::value::window::host;
    // SAFETY: Main-thread buffer list and write globals are initialized.
    unsafe {
        if (*autowrite() == 0 && *autowrite_all() == 0) || *write() == 0 {
            return;
        }
        let mut cur = host::firstbuf_live();
        while let Some(live_b) = cur {
            let b = live_b.as_ptr();
            if host::is_buffer_changed(live_b)
                && live_b.read(buf::READONLY) == 0
                && !super::ex_cmds_retired::bt_dontwrite(b)
            {
                let mut r = reference(live_b);
                reovim_cmd_write_all(b, false);
                if !super::ex_cmds_retired::bufref_valid((&raw mut r).cast()) {
                    cur = host::firstbuf_live();
                    continue;
                }
            }
            cur = live_b.next();
        }
    }
}
fn count_named_changed_buffers() -> usize {
    use crate::value::window::host;
    host::buffers_live_iter()
        .filter(|live_p| host::is_buffer_changed(*live_p) && !live_p.read(buf::FULL_NAME).is_null())
        .count()
}
/// # Safety
/// Callers use CCGD flags; buffer validity is checked after writing and dialogs.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_check_changed(
    b: *mut c_void,
    flags: i32,
) -> bool {
    use crate::value::window::host;
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        let force = flags & 4 != 0;
        let live_b = LiveBuffer::from_raw(b).expect("check_changed buf non-null");
        let mut r = reference(live_b);
        if !force
            && host::is_buffer_changed(live_b)
            && (flags & 2 != 0 || live_b.read(buf::WINDOWS) <= 1)
            && (flags & 1 == 0 || reovim_cmd_autowrite(b, force) == 0)
        {
            if confirmed() && *write() != 0 {
                let count = if flags & 8 != 0 {
                    count_named_changed_buffers()
                } else {
                    0
                };
                if !super::ex_cmds_retired::bufref_valid((&raw mut r).cast()) {
                    return false;
                }
                reovim_cmd_dialog_changed(b, count > 1);
                if !super::ex_cmds_retired::bufref_valid((&raw mut r).cast()) {
                    return false;
                }
                return host::is_buffer_changed(live_b);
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
    use crate::value::window::host;
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread; buffer refs guard reentry.
    unsafe {
        let mut text = [0u8; 1000];
        let mut e = super::ex_docmd_retired::empty_exarg();
        let live_b = LiveBuffer::from_raw(b).expect("dialog_changed buf non-null");
        let name = (!live_b.read(buf::FNAME).is_null()).then(|| live_b.read_cstr_bytes(buf::FNAME));
        format_dialog_message_slice(&mut text, b"Save changes to \"", name, b"\"?");
        let prompt = core::ffi::CStr::from_bytes_until_nul(&text).unwrap_or(c"");
        match buffer_dialog(all, prompt) {
            2 => {
                let empty = live_b.read(buf::FNAME).is_null();
                if empty {
                    crate::value::window::reovim_buf_set_name(
                        live_b.number(),
                        c"Untitled".as_ptr().cast_mut().cast(),
                    );
                }
                if super::ex_cmds_retired::retired_check_overwrite(
                    &mut e,
                    b,
                    live_b.read(buf::FNAME),
                    live_b.read(buf::FULL_NAME),
                    false,
                ) == 1
                    && reovim_cmd_write_all(b, false) == 1
                {
                    return;
                }
                if empty && let Some(mut live_mut) = LiveBufferMut::from_raw(b) {
                    live_mut.write(buf::FNAME, ptr::null_mut());
                    let full = live_mut.read(buf::FULL_NAME);
                    reovim_xfree(full.cast());
                    live_mut.write(buf::FULL_NAME, ptr::null_mut());
                    let short = live_mut.read(buf::SFNAME);
                    reovim_xfree(short.cast());
                    live_mut.write(buf::SFNAME, ptr::null_mut());
                }
            }
            3 => crate::storage::change::reovim_change_unchanged(b, true, false),
            5 => {
                let mut cur = host::firstbuf_live();
                while let Some(live_p) = cur {
                    let p = live_p.as_ptr();
                    if host::is_buffer_changed(live_p)
                        && !live_p.read(buf::FULL_NAME).is_null()
                        && live_p.read(buf::READONLY) == 0
                    {
                        let mut r = reference(live_p);
                        let fname = live_p.read(buf::FNAME);
                        if !fname.is_null()
                            && super::ex_cmds_retired::retired_check_overwrite(
                                &mut e,
                                p,
                                fname,
                                live_p.read(buf::FULL_NAME),
                                false,
                            ) == 1
                        {
                            reovim_cmd_write_all(p, false);
                        }
                        if !super::ex_cmds_retired::bufref_valid((&raw mut r).cast()) {
                            cur = host::firstbuf_live();
                            continue;
                        }
                    }
                    cur = live_p.next();
                }
            }
            6 => {
                for live_p in host::buffers_live_iter() {
                    crate::storage::change::reovim_change_unchanged(live_p.as_ptr(), true, false);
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
    let Some(live_b) = (unsafe { LiveBuffer::from_raw(b) }) else {
        return false;
    };
    let label = if live_b.read(buf::FNAME).is_null() {
        b"?".as_slice()
    } else {
        live_b.read_cstr_bytes(buf::FNAME)
    };
    let mut text = [0u8; 1000];
    format_dialog_message_slice(&mut text, b"Close \"", Some(label), b"\"?");
    let prompt = core::ffi::CStr::from_bytes_until_nul(&text).unwrap_or(c"");
    buffer_dialog(false, prompt) == 2
}
/// # Safety
/// Buffer and Native write callbacks obey abandonment contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_cmd_can_abandon(b: *mut c_void, force: bool) -> bool {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(live_b) = LiveBuffer::from_raw(b) else {
            return true;
        };
        super::ex_cmds_retired::buf_hide(b)
            || !crate::value::window::host::is_buffer_changed(live_b)
            || live_b.read(buf::WINDOWS) > 1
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
    use crate::value::window::host;
    let old = host::curbuf_live().map(LiveBuffer::raw);
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    let result = unsafe {
        let live_b = LiveBuffer::from_raw(b).expect("write_all buf non-null");
        super::ex_cmds_retired::buf_write(
            b,
            live_b.read(buf::FULL_NAME),
            live_b.read(buf::FNAME),
            1,
            live_b.line_count(),
            ptr::null_mut(),
            false,
            force,
            true,
            false,
        )
    };
    if host::curbuf_live().map(LiveBuffer::raw) != old {
        // SAFETY: Main-thread message source highlight update with valid highlight id.
        unsafe { crate::message::reovim_msg_source(id(1)) };
        buffer_message(BufferMessage::EnteredOtherBuffer);
    }
    result
}
pub fn reovim_cmd_check_filename() -> i32 {
    let missing =
        crate::value::window::host::curbuf_live().is_some_and(|b| b.read(buf::FULL_NAME).is_null());
    if missing {
        buffer_message(BufferMessage::NoFileName);
        0
    } else {
        1
    }
}
/// # Safety
/// Native timestamp callbacks may change current state; suppression is restored afterward.
pub(crate) fn reovim_ex_checktime(e: *mut Exarg) {
    let saved = reovim_base::editor_globals::no_check_timestamps();
    reovim_base::editor_globals::set_no_check_timestamps(0);
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:checktime`.
    unsafe {
        if (*e).addr_count == 0 {
            super::ex_cmds_retired::check_timestamps(0);
        } else {
            let b = crate::value::window::reovim_buflist_findnr((*e).line2);
            if !b.is_null() {
                super::ex_cmds_retired::reovim_buffer_check_timestamp(b);
            }
        }
    }
    reovim_base::editor_globals::set_no_check_timestamps(saved);
}
fn argument_count() -> i32 {
    super::ranges::win_arglist_len(window())
}
fn tab_first_live<'a>(t: LiveTabpage<'a>) -> Option<LiveWindow<'a>> {
    use crate::value::window::host;
    if Some(t) == host::curtab_live() {
        host::firstwin_live()
    } else {
        t.read_linked(tab::FIRST)
    }
}
fn tab_windows_live<'a>(t: LiveTabpage<'a>) -> impl Iterator<Item = LiveWindow<'a>> {
    core::iter::successors(tab_first_live(t), |w| w.next())
}
fn find_buffer_tab_win<'a>(target: BufferRef) -> Option<(LiveTabpage<'a>, LiveWindow<'a>)> {
    for t in crate::value::window::host::tabpages_live_iter() {
        if let Some(w) = tab_windows_live(t).find(|w| w.buffer().is_some_and(|b| b.raw() == target))
        {
            return Some((t, w));
        }
    }
    None
}
fn collect_changed_check_buf_nrs() -> Vec<i32> {
    use crate::value::window::host;
    let count = host::buffers_live_iter().count();
    if count == 0 {
        return Vec::new();
    }
    let Some(cur_buf) = host::curbuf_live() else {
        return Vec::new();
    };
    let mut numbers = Vec::with_capacity(count);
    numbers.push(cur_buf.number());
    for win_ref in host::windows_live_iter() {
        if let Some(wb) = win_ref.buffer()
            && wb.raw() != cur_buf.raw()
        {
            push_unique_buf_nr(&mut numbers, wb.number());
        }
    }
    let cur_tab = host::curtab_live();
    for live_t in host::tabpages_live_iter() {
        if Some(live_t) != cur_tab {
            for win_ref in tab_windows_live(live_t) {
                if let Some(wb) = win_ref.buffer() {
                    push_unique_buf_nr(&mut numbers, wb.number());
                }
            }
        }
    }
    for live_b in host::buffers_live_iter() {
        push_unique_buf_nr(&mut numbers, live_b.number());
    }
    numbers
}
/// # Safety
/// Snapshot buffer numbers survive callback deletion; refs guard later dereferences.
pub(crate) fn reovim_cmd_changed_any(hidden: bool, unload: bool) -> bool {
    use crate::value::window::host;
    let numbers = collect_changed_check_buf_nrs();
    if numbers.is_empty() {
        return false;
    }
    // SAFETY: Main-thread buffer/window/tabpage lists are initialized.
    unsafe {
        let mut found = None;
        for nr in numbers {
            let b = crate::value::window::reovim_buflist_findnr(nr);
            let Some(live_b) = LiveBuffer::from_raw(b) else {
                continue;
            };
            if (!hidden || live_b.read(buf::WINDOWS) == 0) && host::is_buffer_changed(live_b) {
                let mut r = reference(live_b);
                if reovim_cmd_check_changed(b, (if *autowrite_all() != 0 { 1 } else { 0 }) | 2 | 8)
                    && super::ex_cmds_retired::bufref_valid((&raw mut r).cast())
                {
                    found = Some(live_b);
                    break;
                }
            }
        }
        let Some(found_live) = found else {
            return false;
        };
        *exiting() = false;
        if !confirmed() {
            if reovim_base::editor_globals::vgetc_busy() > 0 {
                *message_row() = *command_row();
                reovim_base::editor_globals::set_msg_col(0);
                reovim_base::editor_globals::set_msg_didout(false);
            }
            let emitted = if let Some(ch) = found_live.terminal_channel()
                && crate::event::channel::reovim_channel_job_running_native(ch)
            {
                let fname = (!found_live.read(buf::FNAME).is_null())
                    .then(|| found_live.read_cstr_bytes(buf::FNAME));
                buffer_message(BufferMessage::JobRunning(fname))
            } else {
                let special = super::ex_cmds_retired::buf_spname(found_live.as_ptr());
                let name = if !special.is_null() {
                    Some(core::ffi::CStr::from_ptr(special.cast()).to_bytes())
                } else {
                    (!found_live.read(buf::FNAME).is_null())
                        .then(|| found_live.read_cstr_bytes(buf::FNAME))
                };
                buffer_message(BufferMessage::NoWriteSinceLastChange(name))
            };
            if emitted && reovim_base::editor_globals::msg_didany() {
                let saved = *no_wait();
                *no_wait() = 0;
                crate::message::reovim_wait_return(0);
                *no_wait() = saved;
            }
        }
        let mut live = true;
        if Some(found_live.raw()) != host::curbuf_live().map(LiveBuffer::raw)
            && let Some((t, w)) = find_buffer_tab_win(found_live.raw())
        {
            let mut r = reference(found_live);
            crate::value::window::reovim_goto_tabpage_win(t.as_ptr(), w.as_ptr());
            live = super::ex_cmds_retired::bufref_valid((&raw mut r).cast());
        }
        if live && Some(found_live.raw()) != host::curbuf_live().map(LiveBuffer::raw) {
            crate::value::window::frame::direct::set_curbuf(
                found_live.as_ptr(),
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
        let mut path = vec![0u8; capacity];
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
        for name in [c"g:current_compiler", c"b:current_compiler"] {
            crate::value::expression::evaluator::parser::reovim_do_unlet(
                name.as_ptr().cast(),
                name.count_bytes(),
                true,
            );
        }
        // snprintf truncation contract: callbacks may alter e.arg after capacity was computed.
        let arg_bytes = core::ffi::CStr::from_ptr((*e).arg.cast()).to_bytes();
        format_compiler_path_slice(&mut path, arg_bytes);
        if crate::command::ex_docmd_retired::source_runtime_vim_lua(path.as_mut_ptr(), id(16)) == 0
        {
            let err_arg = core::ffi::CStr::from_ptr((*e).arg.cast()).to_bytes();
            buffer_message(BufferMessage::CompilerNotSupported(err_arg));
        }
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
                    c"g:current_compiler".to_bytes().len(),
                    true,
                );
            }
        }
    }
}
#[derive(Clone, Copy)]
enum ScriptHostOp {
    Execute,
    File,
    Range,
}

fn script_host_invoke(name: *const u8, e: *mut Exarg, op: ScriptHostOp) {
    // SAFETY: `name` is a static provider name and `e` is a valid main-thread `Exarg*`.
    unsafe {
        if !matches!(op, ScriptHostOp::Execute) && (*e).skip != 0 {
            return;
        }
        let method = match op {
            ScriptHostOp::Execute => {
                let mut len = 0;
                let script = crate::completion::reovim_script_get(e.cast(), &mut len);
                if script.is_null() {
                    return;
                }
                let args = crate::value::tv_list_alloc(3);
                crate::value::tv_list_append_allocated_string(args, script);
                crate::value::reovim_tv_list_append_number(args, i64::from((*e).line1));
                crate::value::reovim_tv_list_append_number(args, i64::from((*e).line2));
                (c"execute", args)
            }
            ScriptHostOp::File => {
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
                (c"execute_file", args)
            }
            ScriptHostOp::Range => {
                let args = crate::value::tv_list_alloc(3);
                crate::value::reovim_tv_list_append_number(args, i64::from((*e).line1));
                crate::value::reovim_tv_list_append_number(args, i64::from((*e).line2));
                crate::value::tv_list_append_string(args, (*e).arg, -1);
                (c"do_range", args)
            }
        };
        crate::value::expression::evaluator::provider::reovim_provider_call(
            crate::host_tables::provider(),
            name.cast_mut(),
            method.0.as_ptr().cast_mut().cast(),
            method.1,
            true,
        );
    }
}
/// # Safety
/// Script allocation is transferred to the provider argument list exactly once.
pub(crate) fn reovim_script_host_execute(name: *const u8, e: *mut Exarg) {
    script_host_invoke(name, e, ScriptHostOp::Execute);
}
/// # Safety
/// Full filename buffer capacity follows the Native MAXPATHL constant.
pub(crate) fn reovim_script_host_file(name: *const u8, e: *mut Exarg) {
    script_host_invoke(name, e, ScriptHostOp::File);
}
/// # Safety
/// Borrowed argument strings are copied into a provider-owned list.
pub(crate) fn reovim_script_host_range(name: *const u8, e: *mut Exarg) {
    script_host_invoke(name, e, ScriptHostOp::Range);
}
/// # Safety
/// Argument list and Native window references follow drop-command reentry contracts.
pub(crate) fn reovim_ex_drop(e: *mut Exarg) {
    use crate::value::window::host;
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
        #[repr(C)]
        struct AlistEntry {
            _name: *mut u8,
            fnum: i32,
        }
        let alist = host::curwin_live()
            .and_then(LiveWindow::alist)
            .expect("drop curwin alist non-null");
        let ga = &*alist.as_ptr().cast::<crate::garray::GArray>();
        let entries = if ga.len > 0 && !ga.data.is_null() {
            core::slice::from_raw_parts(ga.data.cast::<AlistEntry>(), ga.len as usize)
        } else {
            &[]
        };
        let fnum = entries.first().map_or(0, |entry| entry.fnum);
        if let Some(target) = BufferRef::from_raw(crate::value::window::reovim_buflist_findnr(fnum))
            && let Some((t, w)) = find_buffer_tab_win(target)
        {
            crate::value::window::reovim_goto_tabpage_win(t.as_ptr(), w.as_ptr());
            if let Some(mut cur_win) = host::curwin_live_mut() {
                cur_win.write(win::ARG_INDEX, 0);
            }
            if let Some(mut cur_buf) = host::curbuf_live_mut() {
                if !host::is_buffer_changed(cur_buf.as_ref()) {
                    let saved = cur_buf.read(buf::AUTOREAD);
                    cur_buf.write(buf::AUTOREAD, 1);
                    super::ex_cmds_retired::reovim_buffer_check_timestamp(cur_buf.as_ptr());
                    if let Some(mut reloaded_buf) = host::curbuf_live_mut() {
                        reloaded_buf.write(buf::AUTOREAD, saved);
                    }
                }
                if host::curbuf_live().is_some_and(|b| b.read(buf::MLFLAGS) & id(21) != 0) {
                    super::ex_cmds_retired::ex_rewind(e);
                }
            }
            if !(*e).do_ecmd_cmd.is_null() {
                let did = super::ex_cmds_retired::retired_set_swapcommand((*e).do_ecmd_cmd, 0);
                super::services::command((*e).do_ecmd_cmd, None, ptr::null_mut(), id(18));
                if did {
                    super::ex_cmds_retired::set_vim_var_string(id(17), ptr::null(), -1);
                }
            }
            return;
        }
        let mut split = false;
        if !super::ex_cmds_retired::buf_hide(current()) {
            reovim_base::editor_globals::add_emsg_off(1);
            split = reovim_cmd_check_changed(current(), 1 | 16);
            reovim_base::editor_globals::add_emsg_off(-1);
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
fn nth_window_from<'a>(n: i32) -> Option<LiveWindow<'a>> {
    let steps = usize::try_from(n.saturating_sub(1)).unwrap_or(0);
    crate::value::window::host::windows_live_iter().nth(steps)
}
fn nth_tabpage_from<'a>(n: i32) -> Option<LiveTabpage<'a>> {
    let steps = usize::try_from(n.saturating_sub(1)).unwrap_or(0);
    crate::value::window::host::tabpages_live_iter().nth(steps)
}
fn find_first_listed_buf_in_range<'a>(min_nr: i32, max_nr: i32) -> Option<LiveBuffer<'a>> {
    for live_b in crate::value::window::host::buffers_live_iter() {
        let bnr = live_b.number();
        if bnr >= min_nr && live_b.read(buf::LISTED) != 0 {
            return Some(live_b);
        }
        if bnr > max_nr {
            return None;
        }
    }
    None
}
fn find_next_listed_buf_nr(cur: LiveBuffer<'_>) -> i32 {
    core::iter::successors(cur.next(), |b| b.next())
        .find(|b| b.read(buf::LISTED) != 0)
        .map_or(-1, LiveBuffer::number)
}
fn has_buf_nr(nr: i32) -> bool {
    crate::value::window::host::buffers_live_iter().any(|b| b.number() == nr)
}
fn listdo_step_limit_reached(
    cmdidx: i32,
    i: i32,
    line2: i32,
    win_id: i32,
    tab_id: i32,
    arg_id: i32,
) -> bool {
    ((cmdidx == win_id || cmdidx == tab_id) && i + 1 > line2) || (cmdidx == arg_id && i >= line2)
}
/// # Safety
/// Iterator nodes are validated or replaced after commands that may close windows/buffers.
pub(crate) fn reovim_ex_listdo(e: *mut Exarg) {
    use crate::value::window::host;
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:argdo`/`:bufdo`/`:windo`/`:tabdo`/`:cdo`/`:ldo`.
    unsafe {
        if host::curwin_live().is_some_and(|w| w.read(win::FIXBUF) != 0) {
            if ((*e).cmdidx == id(9) || (*e).cmdidx == id(11)) && (*e).forceit == 0 {
                buffer_message(BufferMessage::Winfixbuf);
                return;
            }
            if let Some(prev) = host::prevwin_live()
                && crate::command::ex_docmd_retired::win_valid(prev.as_ptr())
                && prev.read(win::FIXBUF) == 0
            {
                crate::command::ex_docmd_retired::win_goto(prev.as_ptr());
            }
            if host::curwin_live().is_some_and(|w| w.read(win::FIXBUF) != 0) {
                crate::value::window::reovim_win_split(0, 0);
                if host::curwin_live().is_some_and(|w| w.read(win::FIXBUF) != 0) {
                    buffer_message(BufferMessage::Winfixbuf);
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
            for live_b in host::buffers_live_iter() {
                let flags = live_b.read(buf::FLAGS);
                if let Some(mut live_mut) = LiveBufferMut::from_raw(live_b.as_ptr()) {
                    live_mut.write(buf::FLAGS, flags & !id(12));
                }
            }
        }
        if (*e).cmdidx == id(4)
            || (*e).cmdidx == id(5)
            || super::ex_cmds_retired::buf_hide(current())
            || !reovim_cmd_check_changed(current(), 1 | if (*e).forceit != 0 { 4 } else { 0 } | 16)
        {
            let mut next_number = 0;
            let mut i = if (*e).cmdidx == id(4) || (*e).cmdidx == id(5) {
                ((*e).line1 - 1).max(0)
            } else if (*e).cmdidx == id(6) {
                (*e).line1 - 1
            } else {
                0
            };
            let mut w = if (*e).cmdidx == id(4) {
                nth_window_from((*e).line1).map_or(ptr::null_mut(), LiveWindow::as_ptr)
            } else {
                host::firstwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)
            };
            let mut t = if (*e).cmdidx == id(5) {
                nth_tabpage_from((*e).line1).map_or(ptr::null_mut(), LiveTabpage::as_ptr)
            } else {
                host::firsttab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr)
            };
            let mut has_target = !current().is_null();
            let mut qf_size = 0;
            if (*e).cmdidx == id(7) {
                let found = find_first_listed_buf_in_range((*e).line1, (*e).line2);
                has_target = found.is_some();
                if let Some(live_b) = found {
                    crate::value::window::frame::reovim_goto_buffer(
                        e.cast(),
                        id(13),
                        1,
                        live_b.number(),
                    );
                }
            } else if is_quickfix(&*e) {
                qf_size = crate::command::ex_docmd_retired::qf_get_valid_size(e.cast());
                assert!((*e).line1 >= 0);
                if qf_size == 0 || (*e).line1 as usize > qf_size {
                    has_target = false;
                } else {
                    super::ex_cmds_retired::ex_cc(e.cast());
                    has_target = !current().is_null();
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
            while !*interrupted() && has_target {
                let mut execute = true;
                if (*e).cmdidx == id(6) {
                    if i == argument_count() {
                        break;
                    }
                    if host::curwin_live().is_some_and(|cw| cw.read(win::ARG_INDEX) != i)
                        || !super::ex_cmds_retired::editing_arg_idx(window())
                    {
                        super::ex_cmds_retired::do_argfile(e, i);
                    }
                    if host::curwin_live().is_some_and(|cw| cw.read(win::ARG_INDEX) != i) {
                        break;
                    }
                } else if (*e).cmdidx == id(4) {
                    if !crate::command::ex_docmd_retired::win_valid(w) {
                        break;
                    }
                    let win_ref = LiveWindow::from_raw(w).expect("valid win non-null");
                    execute =
                        !win_ref.is_floating() || (!win_ref.is_hidden() && win_ref.is_focusable());
                    if execute {
                        crate::command::ex_docmd_retired::win_goto(w);
                        if window() != w {
                            break;
                        }
                    }
                    w = win_ref.next().map_or(ptr::null_mut(), LiveWindow::as_ptr);
                } else if (*e).cmdidx == id(5) {
                    if !crate::value::window::reovim_valid_tabpage(t) {
                        break;
                    }
                    let tp_ref = LiveTabpage::from_raw(t).expect("valid tabpage non-null");
                    crate::value::window::reovim_goto_tabpage_tp(t, true, true);
                    t = tp_ref.next().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
                } else if (*e).cmdidx == id(7) {
                    next_number = host::curbuf_live().map_or(-1, find_next_listed_buf_nr);
                }
                i += 1;
                if execute {
                    let getter: Option<Getter> = mem::transmute((*e).ea_getline);
                    super::services::command((*e).arg, getter, (*e).cookie, id(14));
                }
                if (*e).cmdidx == id(7) {
                    if next_number < 0 || next_number > (*e).line2 || !has_buf_nr(next_number) {
                        break;
                    }
                    crate::value::window::frame::reovim_goto_buffer(
                        e.cast(),
                        id(13),
                        1,
                        next_number,
                    );
                    if host::curbuf_live().is_some_and(|cb| cb.number() != next_number) {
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
                    if host::curwin_live().is_some_and(|cw| cw.read(win::SCROLLBIND) != 0) {
                        crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_check_scrollbind(true);
                    }
                }
                if listdo_step_limit_reached((*e).cmdidx, i, (*e).line2, id(4), id(5), id(6)) {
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
            let mut cur = host::firstbuf_live();
            while let Some(live_b) = cur {
                let mut following = live_b.next();
                if live_b.read(buf::WINDOWS) > 0 && live_b.read(buf::FLAGS) & id(12) != 0 {
                    let b_ptr = live_b.as_ptr();
                    let flags = live_b.read(buf::FLAGS);
                    if let Some(mut live_mut) = LiveBufferMut::from_raw(b_ptr) {
                        live_mut.write(buf::FLAGS, flags & !id(12));
                    }
                    if Some(live_b.raw()) == host::curbuf_live().map(LiveBuffer::raw) {
                        crate::autocmd::dispatch::reovim_autocmd_apply(
                            id(22),
                            live_b.read(buf::SYNTAX_OPTION),
                            live_b.read(buf::FNAME),
                            true,
                            b_ptr,
                        );
                    } else {
                        let mut aco = super::ex_docmd_retired::empty_autocmd_save();
                        crate::autocmd::context::reovim_autocmd_prepare(&raw mut aco, b_ptr);
                        crate::autocmd::dispatch::reovim_autocmd_apply(
                            id(22),
                            live_b.read(buf::SYNTAX_OPTION),
                            live_b.read(buf::FNAME),
                            true,
                            b_ptr,
                        );
                        crate::autocmd::context::reovim_autocmd_restore(&raw mut aco);
                    }
                    following = host::firstbuf_live();
                }
                cur = following;
            }
        }
    }
}
fn is_quickfix(e: &Exarg) -> bool {
    [8, 9, 10, 11].iter().any(|&i| e.cmdidx == id(i))
}

#[cfg(test)]
mod tests {
    use super::{
        format_buffer_emsg_slice, format_compiler_path_slice, format_dialog_message_slice,
        listdo_step_limit_reached, push_unique_buf_nr,
    };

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

    #[test]
    fn listdo_step_limit_reached_checks_window_tab_and_arg_bounds() {
        assert!(!listdo_step_limit_reached(4, 1, 2, 4, 5, 6));
        assert!(listdo_step_limit_reached(4, 2, 2, 4, 5, 6));
        assert!(listdo_step_limit_reached(5, 2, 2, 4, 5, 6));
        assert!(!listdo_step_limit_reached(6, 1, 2, 4, 5, 6));
        assert!(listdo_step_limit_reached(6, 2, 2, 4, 5, 6));
        assert!(!listdo_step_limit_reached(7, 10, 2, 4, 5, 6));
    }

    #[test]
    fn format_buffer_emsg_slice_handles_some_none_and_truncation() {
        let mut buf = [0u8; 64];
        format_buffer_emsg_slice(
            &mut buf,
            b"E162: No write since last change for buffer \"",
            Some(b"foo.rs"),
            b"\"",
        );
        assert!(buf.starts_with(b"E162: No write since last change for buffer \"foo.rs\"\0"));

        format_buffer_emsg_slice(&mut buf, b"E947: Job \"", None, b"\"");
        assert!(buf.starts_with(b"E947: Job \"[NULL]\"\0"));

        let mut small = [0xAAu8; 12];
        format_buffer_emsg_slice(&mut small, b"E666: ", Some(b"very_long"), b"");
        assert_eq!(&small, b"E666: very_\0");
    }
}
