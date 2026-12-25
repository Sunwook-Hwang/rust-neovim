//! Stuffed keys, redo text and typeahead: what is read by `vgetc()`.
#![allow(clippy::while_immutable_condition, unused_variables)]
use super::state::reovim_state_no_longer_safe;
use crate::options::OptionString;
use crate::runtime_rs::uv::error::UvError;
use crate::value::TypedPayload;
pub use crate::value::abi_types::OperatorArguments;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};
use core::ptr;
use reovim_base::key_input::{self, change_redo};
pub use reovim_base::key_text::RecordingState;
use reovim_base::key_text::*;
use reovim_base::live_state::{MappingOff, UnmappedKeys, mode_state, replace_mode_state};
use reovim_state::typed_refs::win;
pub const WINDOW_CURSOR: usize = 136;
pub(crate) const INITIAL_LENGTH: i32 = 265;
pub(crate) const MAX_MAPPING: i32 = 50;
pub(crate) const MAXIMUM_SCRIPTS: i32 = 15;
pub(crate) const SCRIPT_FILE_STRIDE: usize = 48;
pub(crate) const NAME_CAPACITY: i32 = 4096;
pub(crate) const READ_ONLY: i32 = 1;
pub(crate) const NONBLOCKING: i32 = 128;
pub use retired::buffer_hf;
pub(crate) mod host {
    use super::*;
    pub(crate) use crate::environment::expand::reovim_expand_env as expand_environment;
    #[inline]
    pub(crate) fn open_file(fp: *mut c_void, fname: &CStr, flags: i32, mode: i32) -> i32 {
        // SAFETY: `fp` is a valid `FileDescriptor` slot from `script_files`/`script_file` and `fname` is NUL-terminated.
        unsafe {
            crate::filesystem::buffered::entry_file_open(
                fp.cast(),
                fname.as_ptr().cast(),
                flags,
                mode,
            )
        }
    }
    #[inline]
    pub(crate) fn close_file(fp: *mut c_void) {
        // SAFETY: `fp` is an open `FileDescriptor` slot from `script_file()`.
        unsafe {
            crate::filesystem::buffered::entry_file_close(fp.cast(), false);
        }
    }
    #[inline]
    pub(crate) fn read_script_byte(fp: *mut c_void) -> (isize, u8) {
        let mut byte = 0u8;
        // SAFETY: `fp` is a live open `FileDescriptor` slot from `script_file()`.
        let read = unsafe { crate::filesystem::buffered::entry_file_read(fp.cast(), &mut byte, 1) };
        (read, byte)
    }
    pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd as show_character;
    #[inline]
    pub(crate) fn paste_lines(bytes: &mut [u8], count: i32) {
        let text = crate::decoration::ApiString {
            data: if bytes.is_empty() {
                ptr::null_mut()
            } else {
                bytes.as_mut_ptr()
            },
            size: bytes.len(),
        };
        let mut arena = crate::script::api_object::UiArena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut error = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: `text`, `arena`, and `error` are valid stack-owned structs on the main thread;
        // `cmdline_arena_finish`/`cmdline_arena_free` release any blocks allocated by the paste API.
        unsafe {
            for _ in 0..count {
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_buffer_paste(
                    text,
                    (&raw mut arena).cast(),
                    &mut error,
                );
                if error.kind != -1 {
                    break;
                }
            }
            clear_error(&mut error);
            let memory = crate::options::host::cmdline_arena_finish(&mut arena);
            crate::options::host::cmdline_arena_free(memory);
        }
    }
    pub(crate) use crate::storage::memline::lifecycle::reovim_storage_sync_all as file_sync;
    pub(crate) use crate::storage::undo::reovim_undo_sync as undo_sync;
    pub(crate) use crate::value::expression::evaluator::gc::collect;
    #[inline]
    pub(crate) fn open_error(name: &CStr, error: i32) {
        semsg_fmt(
            c"E484: Can't open file %s: %s",
            &[
                FormatArg::Str(name),
                FormatArg::Bytes(UvError(error).message().as_bytes()),
            ],
        );
    }
    pub(crate) use crate::command::display::reovim_update_topline_cursor as update_topline;
    #[inline]
    pub(crate) fn invalid_number_option() {
        crate::input::argument_error(c"E475: Invalid argument: %s", c"number");
    }
    #[inline]
    pub(crate) fn invalid_cursor_option(value: &CStr) {
        semsg_fmt(
            c"E475: Invalid value for argument %s: %s",
            &[FormatArg::Str(c"cursor"), FormatArg::Str(value)],
        );
    }

    pub(crate) use crate::message::internal_error;
    use crate::message::{FormatArg, semsg_fmt};
    #[inline]
    pub(crate) fn error(text: &CStr) -> bool {
        crate::message::emsg_cstr(text)
    }
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor as set_cursor;
    #[inline]
    pub(crate) fn call_lua_and_report(reference: i32) {
        let mut error = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: Single-threaded editor runtime; `error` is a valid stack `ApiError` and
        // `error.message` (when `error.kind != -1`) is a NUL-terminated C string.
        unsafe {
            crate::upcalls::reovim_lua_call_ref(
                reference,
                ptr::null(),
                crate::decoration::ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
                1,
                ptr::null_mut(),
                &mut error,
            );
            if error.kind != -1 {
                report_lua_error(CStr::from_ptr(error.message.cast()));
                clear_error(&mut error);
            }
        }
    }
    pub(crate) use crate::decoration::clear_api_error as clear_error;
    pub(crate) use crate::input::mapping::host::report_lua_error;
    #[inline]
    pub(crate) fn read_input(
        bytes: Option<&mut [u8]>,
        wait: i32,
        change: i32,
        events: *mut c_void,
    ) -> i32 {
        let (ptr, len) = match bytes {
            Some(slice) => (slice.as_mut_ptr(), slice.len() as i32),
            None => (ptr::null_mut(), 0),
        };
        // SAFETY: `ptr` (when `Some`) is writable for `len` bytes and `events` is null or live.
        unsafe { super::super::os::reovim_input_get(ptr, len, wait, change, events) }
    }
    #[inline]
    pub(crate) fn on_key(character: i32, typed: &mut [u8]) -> bool {
        // SAFETY: `typed` is a NUL-terminated buffer on the main editor thread.
        unsafe { crate::upcalls::reovim_lua_execute_on_key(character, typed.as_mut_ptr()) }
    }
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush_ui;
    #[inline]
    pub(crate) fn busy(busy: bool) {
        if busy {
            crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start();
        } else {
            crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
        }
    }
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_goto as cursor;
    pub(crate) use crate::value::expression::evaluator::vars::reovim_vars_set_number as set_variable;
}

use crate::ffi::libc_ext::fputc;

/// Takes the recorded text, without the keys that ended the recording.
pub(crate) fn take_recorded() -> Vec<u8> {
    let last_recorded = retired::with_getchar_state(|s| s.last_recorded_len);
    let restart_edit = reovim_base::editor_globals::restart_edit() != 0;
    let mut text = key_input::with(|keys| keys.recorded.take_text());
    text.truncate(trimmed_recorded_len(&text, last_recorded, restart_edit));
    text
}
/// The text of the insertion that is going on, from the redo buffer.
pub(crate) fn inserted_text() -> Option<Vec<u8>> {
    key_input::with(|keys| {
        let text = keys.redo.text(false);
        (!text.is_empty()).then(|| text.to_vec())
    })
}
pub fn reovim_stuff_empty() -> bool {
    key_input::with(|keys| keys.nothing_stuffed())
}
pub fn reovim_readbuf1_empty() -> bool {
    key_input::with(|keys| keys.stuffed.is_empty())
}
pub fn reovim_typeahead_noflush(character: i32) {
    retired::with_getchar_state(|s| s.typeahead_char = character);
}
pub fn reovim_reset_redobuff() {
    change_redo(key_input::Redo::start_command);
}
pub fn reovim_cancel_redo() {
    key_input::with(|keys| {
        if !keys.redo_blocked {
            keys.redo.cancel_command();
            keys.drop_stuffed();
        }
    });
}
/// Adds `text` to the redo buffer, unless a redo is blocked.
pub fn append_to_redobuff(text: &[u8]) {
    change_redo(|redo| redo.append(text));
}
pub fn reovim_append_char_to_redobuff(character: i32) {
    change_redo(|redo| redo.append_character(character));
}
pub fn reovim_append_number_to_redobuff(number: i32) {
    change_redo(|redo| redo.append_number(number));
}

/// Adds typed `text` to the redo buffer, unless a redo is blocked.
pub(crate) fn append_to_redobuff_literally(text: &[u8]) {
    change_redo(|redo| redo.append_literally(text, true));
}
/// Lets the next keys be read from `text`.
pub fn stuff_bytes(text: &[u8]) {
    key_input::with(|keys| keys.stuffed.append(text));
}
/// Lets keys be read from `text` after all stuffed text.
pub(crate) fn stuff_repeated_bytes(text: &[u8]) {
    key_input::with(|keys| keys.repeated.append(text));
}
pub fn reovim_stuff_char(character: i32) {
    key_input::with(|keys| keys.stuffed.append_character(character));
}
pub fn reovim_stuff_number(number: i32) {
    key_input::with(|keys| keys.stuffed.append_number(number));
}
/// Lets the next keys be read from `text`, where a control character is typed after CTRL-V when
/// `literal`.
pub(crate) fn stuff_escaped(text: &[u8], literal: bool) {
    key_input::with(|keys| {
        emit_stuff_escaped_chunks(text, literal, |chunk| match chunk {
            StuffChunk::Slice(bytes) => keys.stuffed.append(bytes),
            StuffChunk::Char(character) => keys.stuffed.append_character(character),
        });
    });
}

/// Stuffs the redo text, with `count` in place of its own count when that is not 0. Returns false
/// when there is nothing to repeat.
pub fn reovim_start_redo(count: i32, old: bool) -> bool {
    let start = key_input::with(|keys| {
        if !keys.start_reading_redo(old) {
            return None;
        }
        let mut character = keys.read_redo_key(old);
        let mut expression = false;
        if character == i32::from(b'"') {
            keys.repeated.append(b"\"");
            character = keys.read_redo_key(old);
            // A numbered register: use the next one.
            if (49..57).contains(&character) {
                character += 1;
            }
            keys.repeated.append_character(character);
            // The expression register asks for no new expression.
            if character == i32::from(b'=') {
                keys.repeated.append_character(13);
                expression = true;
            }
            character = keys.read_redo_key(old);
        }
        Some((character, expression))
    });
    let Some((mut character, expression)) = start else {
        return false;
    };
    if expression {
        reovim_base::editor_globals::set_cmd_silent(true);
    }
    let visual = character == i32::from(b'v');
    if visual {
        let cursor = crate::value::window::host::curwin_live()
            .expect("live curwin")
            .read(win::CURSOR);
        reovim_base::editor_globals::VISUAL.set(cursor);
        reovim_base::editor_globals::set_visual_active(true);
        reovim_base::editor_globals::set_visual_select(false);
        reovim_base::editor_globals::set_visual_reselect(1);
        reovim_base::editor_globals::set_redo_visual_busy(1);
    }
    key_input::with(|keys| {
        if visual {
            character = keys.read_redo_key(old);
        }
        if count != 0 {
            while (48..=57).contains(&character) {
                character = keys.read_redo_key(old);
            }
            keys.repeated.append_number(count);
        }
        keys.repeated.append_character(character);
        keys.repeat_rest_of_redo(old);
    });
    true
}
/// Stuffs the text of the last insert, and blocks changes of the redo text. Returns false when
/// there is nothing to repeat.
pub fn reovim_start_redo_ins() -> bool {
    key_input::with(|keys| {
        if !keys.start_reading_redo(false) {
            return false;
        }
        keys.start_stuff();
        loop {
            let character = keys.read_redo_key(false);
            if character == 0 {
                break;
            }
            if b"AaIiRrOo".iter().any(|&key| i32::from(key) == character) {
                if matches!(character, 79 | 111) {
                    keys.repeated.append(b"\n");
                }
                break;
            }
        }
        keys.repeat_rest_of_redo(false);
        keys.redo_blocked = true;
        true
    })
}
pub fn reovim_stop_redo_ins() {
    key_input::with(|keys| keys.redo_blocked = false);
}
fn typeahead_change() -> i32 {
    key_input::with(|keys| keys.typeahead.change_count())
}
fn count_typeahead_change() {
    key_input::with(|keys| keys.typeahead.count_change());
}
pub fn reovim_typebuf_changed(changed: i32) -> bool {
    changed != 0
        && (typeahead_change() != changed || reovim_base::editor_globals::typebuf_was_filled())
}
pub fn reovim_typebuf_typed() -> i32 {
    i32::from(reovim_typebuf_maplen() == 0)
}
pub fn reovim_typebuf_maplen() -> i32 {
    key_input::with(|keys| keys.typeahead.mapped())
}
pub fn reovim_noremap_keys() -> bool {
    retired::with_getchar_state(|s| s.key_noremap & 3 != 0)
}
/// Puts `keys` in the typeahead at `offset`; returns false after an error when it would become too
/// long. `noremap`: how many of them are not remapped, or a `REMAP_` value for all.
pub fn insert_typeahead(
    keys: &[u8],
    noremap: i32,
    offset: usize,
    not_typed: bool,
    silent: bool,
) -> bool {
    reovim_state_no_longer_safe(Some(c"ins_typebuf()"));
    let fits = key_input::with(|input| {
        input.typeahead.count_change();
        input
            .typeahead
            .insert(keys, noremap, offset, not_typed, silent)
    });
    if !fits {
        host::error(c"E74: Command too complex");
        host::set_cursor();
    }
    fits
}
pub fn reovim_ins_char_typebuf(character: i32, modifiers: i32, ignore: bool) -> i32 {
    let mut bytes = [0u8; 24];
    let length = crate::keycodes::special_to_buf_slice(character, modifiers, true, &mut bytes);
    debug_assert!(length < bytes.len());
    let key_noremap = retired::with_getchar_state(|s| s.key_noremap);
    let typed = reovim_base::editor_globals::key_typed();
    let silent = reovim_base::editor_globals::cmd_silent();
    insert_typeahead(&bytes[..length], key_noremap, 0, !typed, silent);
    if typed && ignore {
        retired::with_getchar_state(|s| s.on_key_ignore_len += length);
    }
    length as i32
}
/// Takes `length` bytes at `offset` out of the typeahead.
pub(crate) fn delete_typeahead(length: usize, offset: usize) {
    if length == 0 {
        return;
    }
    key_input::with(|keys| {
        keys.typeahead.delete(length, offset);
        keys.typeahead.count_change();
    });
    reovim_base::editor_globals::set_typebuf_was_filled(false);
}
pub fn reovim_flush_buffers(flush: i32) {
    key_input::with(|keys| keys.drop_stuffed());
    if flush == 2 {
        let mut discard = [0u8; INITIAL_LENGTH as usize];
        while inchar_slice(&mut discard, 10) != 0 {}
    }
    let empty = key_input::with(|keys| {
        keys.typeahead.flush(flush == 0);
        keys.typeahead.count_change();
        keys.typeahead.is_empty()
    });
    if empty {
        reovim_base::editor_globals::set_typebuf_was_filled(false);
    }
    reovim_base::editor_globals::set_cmd_silent(false);
}

fn update_script(character: i32) {
    // SAFETY: `scriptout` holds null or the `FILE*` of `-w`, written at startup on this thread.
    let scriptout = unsafe {
        *reovim_base::globals_retired::scriptout
            .get()
            .cast::<*mut c_void>()
    };
    let idle = character == 0;
    let sync = if idle {
        true
    } else {
        let uc = reovim_base::option_values::UPDATECOUNT.get();
        retired::with_getchar_state(|s| s.bump_script_count(uc))
    };
    let do_fsync = reovim_base::option_values::FSYNC.get() || idle;
    // SAFETY: Single-threaded editor runtime; `scriptout` is null or a live `FILE*` handle.
    unsafe {
        if character != 0 && !scriptout.is_null() {
            fputc(character, scriptout);
        }
        if sync {
            host::file_sync(i32::from(idle), 1, do_fsync);
        }
    }
    if sync {
        retired::with_getchar_state(|s| s.script_count = 0);
    }
}
pub fn reovim_updatescript(character: i32) {
    update_script(character);
}
fn sync_undo() {
    if (mode_state() & (16 | 8) == 0 || reovim_base::editor_globals::arrow_used())
        && retired::with_getchar_state(|s| s.curscript < 0)
    {
        host::undo_sync(false);
    }
}
pub fn reovim_may_sync_undo() {
    sync_undo();
}
/// Notes keys that were read: for `-w`, `vim.on_key()` and the recorded register.
pub(crate) fn record(characters: &[u8]) {
    for &ch in characters {
        let completed = retired::with_getchar_state(|s| {
            if !recording_byte(&mut s.recording, ch) {
                return None;
            }
            let len = s.recording.length;
            let mut buf = s.recording.bytes;
            buf[len] = 0;
            s.recording.length = 0;
            let on_key_skip = s.consume_on_key_ignore(len);
            Some((buf, len, on_key_skip))
        });
        let Some((buf, len, on_key_skip)) = completed else {
            continue;
        };
        for &byte in &buf[..len] {
            update_script(i32::from(byte));
        }
        if let Some(skip) = on_key_skip {
            retired::on_key_append(&buf[skip..len]);
        }
        if reovim_base::editor_globals::reg_recording() != 0 {
            key_input::with(|keys| keys.recorded.append(&buf[..len]));
            retired::with_getchar_state(|s| s.last_recorded_len += len);
        }
    }
    sync_undo();
    reovim_base::editor_globals::set_debug_did_msg(0);
    reovim_base::editor_globals::set_maptick(
        reovim_base::editor_globals::maptick().wrapping_add(1),
    );
}
pub fn reovim_gotchars_ignore() {
    let bytes = encode_special_key(buffer_hf::ignored_keys()[0]);
    retired::with_getchar_state(|s| s.on_key_ignore_len += 3);
    record(&bytes);
}
pub fn reovim_ungetchars(length: i32) {
    if reovim_base::editor_globals::reg_recording() == 0 {
        return;
    }
    key_input::with(|keys| keys.recorded.delete_tail(length.max(0) as usize));
    retired::with_getchar_state(|s| s.last_recorded_len -= length as usize);
}
fn safe_get() -> i32 {
    let character = reovim_vgetc();
    if character == 0 {
        // SAFETY: Single-threaded editor runtime; passing null events uses the default wait loop.
        unsafe { super::prompt::reovim_get_keystroke(ptr::null_mut()) }
    } else {
        character
    }
}
pub fn reovim_safe_vgetc() -> i32 {
    safe_get()
}
pub fn reovim_plain_vgetc() -> i32 {
    loop {
        let character = safe_get();
        if !buffer_hf::ignored_keys().contains(&character) {
            return character;
        }
    }
}

pub(crate) use reovim_plain_vgetc as plain_vgetc;
fn peek() -> i32 {
    if let Some(key) = key_input::with(|keys| keys.ungot_key()) {
        key.character
    } else {
        super::reader::reovim_vgetorpeek(false)
    }
}
pub fn reovim_vpeekc() -> i32 {
    peek()
}
pub fn reovim_vpeekc_any() -> i32 {
    let character = peek();
    if character == 0 && key_input::with(|keys| !keys.typeahead.is_empty()) {
        27
    } else {
        character
    }
}
pub fn reovim_char_avail() -> bool {
    if reovim_base::editor_globals::char_avail_disabled() {
        return false;
    }
    let _keys_as_typed = MappingOff::enter();
    peek() != 0
}
pub fn reovim_vungetc(character: i32) {
    let key = key_input::UngotKey {
        character,
        modifiers: reovim_base::editor_globals::mod_mask(),
        mouse_grid: reovim_base::editor_globals::mouse_grid(),
        mouse_row: reovim_base::editor_globals::mouse_row(),
        mouse_column: reovim_base::editor_globals::mouse_col(),
        stuffed: reovim_base::editor_globals::key_stuffed(),
    };
    key_input::with(|keys| keys.ungot = Some(key));
}
pub fn reovim_check_end_reg_executing(advance: bool) {
    if reovim_base::editor_globals::reg_executing() != 0
        && (reovim_typebuf_maplen() == 0
            || reovim_base::editor_globals::pending_end_reg_executing() != 0)
    {
        if advance {
            reovim_base::editor_globals::set_reg_executing(0);
            reovim_base::editor_globals::set_pending_end_reg_executing(0);
        } else {
            reovim_base::editor_globals::set_pending_end_reg_executing(1);
        }
    }
}
pub fn reovim_before_blocking() {
    update_script(0);
    if reovim_base::editor_globals::may_garbage_collect() {
        host::collect(false);
    }
}

pub(super) fn fix_input_buffer_slice(buf: &mut [u8], length: i32) -> i32 {
    if length <= 0 || retired::with_getchar_state(|s| s.curscript < 0) {
        if length >= 0
            && let Some(slot) = buf.get_mut(length as usize)
        {
            *slot = 0;
        }
        return length;
    }
    fix_input_bytes(buf, length as usize) as i32
}

/// Replaces `old_length` bytes of the typeahead at `offset` by `keys`.
fn replace_typeahead(offset: usize, old_length: usize, keys: &[u8]) -> bool {
    if keys.len() < old_length {
        delete_typeahead(old_length - keys.len(), offset);
    } else if keys.len() > old_length
        && !insert_typeahead(&keys[old_length..], 0, offset, false, false)
    {
        return false;
    }
    key_input::with(|input| {
        for (at, &byte) in keys.iter().enumerate() {
            input.typeahead.set_byte(offset + at, byte);
        }
    });
    true
}
pub fn reovim_at_ins_compl_key() -> bool {
    let special = super::complete::reovim_ctrl_x_mode_not_default();
    let local = super::complete::reovim_compl_status_local();
    if !special && !local {
        return false;
    }
    let key = key_input::with(|keys| typebuf_leading_key(keys.typeahead.text()));
    (special && super::complete::reovim_vim_is_ctrl_x_key(key)) || (local && matches!(key, 14 | 16))
}

fn script_file() -> *mut c_void {
    let idx = retired::with_getchar_state(|s| s.curscript) as usize;
    assert!(idx < MAXIMUM_SCRIPTS as usize);
    buffer_hf::script_files()
        .cast::<u8>()
        .wrapping_add(idx * SCRIPT_FILE_STRIDE)
        .cast()
}
pub fn reovim_closescript() {
    let script = retired::with_getchar_state(|s| s.curscript);
    assert!((0..MAXIMUM_SCRIPTS).contains(&script));
    key_input::with(|keys| keys.end_script());
    host::close_file(script_file());
    retired::with_getchar_state(|s| s.curscript -= 1);
}
pub fn reovim_close_all_scripts() {
    while retired::with_getchar_state(|s| s.curscript >= 0) {
        reovim_closescript();
    }
}
/// Reads keys from file `name`, or from stdin for "-" (`-s` and `-` arguments).
pub fn reovim_open_scriptin(name: &CStr) -> bool {
    assert_eq!(retired::with_getchar_state(|s| s.curscript), -1);
    retired::with_getchar_state(|s| s.curscript += 1);
    let file = buffer_hf::script_files();
    let error = if name.to_bytes() == b"-" {
        // SAFETY: `file` is the slot of the first script, which is closed.
        unsafe { crate::filesystem::buffered::entry_file_open_stdin(file.cast()) }
    } else {
        host::open_file(file, name, READ_ONLY | NONBLOCKING, 0)
    };
    if error != 0 {
        retired::reovim_script_stdin_error(name, error);
        retired::with_getchar_state(|s| s.curscript -= 1);
        return false;
    }
    key_input::with(|keys| keys.start_script());
    true
}
/// `:source!`: reads keys from file `name`; `directly`: runs them before it returns.
pub fn reovim_openscript(name: &CStr, directly: bool) {
    if retired::with_getchar_state(|s| s.curscript + 1 == MAXIMUM_SCRIPTS) {
        host::error(c"E22: Scripts nested too deep");
        return;
    }
    if crate::input::check_secure() || reovim_base::editor_globals::ignore_script() {
        return;
    }
    retired::with_getchar_state(|s| s.curscript += 1);
    let mut expanded = [0u8; NAME_CAPACITY as usize];
    // SAFETY: `name` ends with a NUL and `expanded` has room for the length given.
    unsafe {
        host::expand_environment(
            name.as_ptr().cast_mut().cast(),
            expanded.as_mut_ptr(),
            NAME_CAPACITY,
        );
    }
    let path = CStr::from_bytes_until_nul(&expanded).unwrap_or_default();
    let error = host::open_file(script_file(), path, READ_ONLY, 0);
    if error != 0 {
        host::open_error(name, error);
        retired::with_getchar_state(|s| s.curscript -= 1);
        return;
    }
    key_input::with(|keys| keys.start_script());
    if !directly {
        return;
    }
    let mut operator = OperatorArguments::empty();
    let saved_mode = mode_state();
    let saved_restart = reovim_base::editor_globals::restart_edit();
    let saved_operation = reovim_base::editor_globals::finish_op();
    let saved_scroll = reovim_base::editor_globals::msg_scroll();
    replace_mode_state(1);
    reovim_base::editor_globals::set_msg_scroll(0);
    reovim_base::editor_globals::set_restart_edit(0);
    reovim_base::editor_globals::set_finish_op(false);
    let old_script = retired::with_getchar_state(|s| s.curscript);
    loop {
        // SAFETY: the current window is live between two commands.
        unsafe { host::update_topline() };
        crate::value::normal_mode::state::reovim_normal_cmd(&mut operator, false);
        reovim_vpeekc();
        if retired::with_getchar_state(|s| s.curscript < old_script) {
            break;
        }
    }
    replace_mode_state(saved_mode);
    reovim_base::editor_globals::set_msg_scroll(saved_scroll);
    reovim_base::editor_globals::set_restart_edit(saved_restart);
    reovim_base::editor_globals::set_finish_op(saved_operation);
}

/// Pure Safe Rust reader for `:map <Cmd>...<CR>` key payloads, returning `None` if aborted.
fn read_cmdkey_line() -> Option<Vec<u8>> {
    let mut line: Vec<u8> = Vec::with_capacity(32);
    let mut character = -1;
    let mut modifiers = 0;
    let mut aborted = false;
    let keys_as_typed = MappingOff::enter();
    reovim_base::editor_globals::set_got_int(false);
    while character != 0 && !aborted {
        if super::reader::reovim_vgetorpeek(false) == 0 {
            host::error(c"E1255: <Cmd> mapping must end with <CR>");
            aborted = true;
            break;
        }
        character = super::reader::reovim_vgetorpeek(true);
        if character == 128 {
            character = super::reader::reovim_vgetorpeek(true);
            let third = super::reader::reovim_vgetorpeek(true);
            if character == 252 {
                modifiers = third;
                continue;
            }
            character = decode_special_key_pair(character, third, buffer_hf::paste_keys()[2]);
        }
        if reovim_base::editor_globals::got_int() {
            aborted = true;
        } else if matches!(character, 10 | 13) {
            character = 0;
        } else if character == 27 {
            aborted = true;
        } else if character == buffer_hf::command_keys()[0] {
            host::error(c"E1136: <Cmd> mapping must end with <CR> before second <Cmd>");
            aborted = true;
        } else if character == buffer_hf::command_keys()[1] {
            line.extend_from_slice(b"<SNR>");
        } else {
            push_cmdkey_bytes(&mut line, modifiers, character);
        }
        modifiers = 0;
    }
    drop(keys_as_typed);
    (!aborted).then_some(line)
}

/// The command of a `<Cmd>` mapping as an allocated string, null when it is not complete.
pub fn reovim_getcmdkeycmd(
    _prompt: i32,
    _cookie: *mut c_void,
    _indent: i32,
    _concatenate: bool,
) -> *mut u8 {
    read_cmdkey_line().map_or(ptr::null_mut(), |line| {
        // SAFETY: the pointer and the length are those of a live Vec.
        unsafe { crate::allocation::reovim_xmemdupz(line.as_ptr().cast(), line.len()).cast() }
    })
}

pub fn reovim_check_simplify_modifier(maximum: i32) -> i32 {
    if mode_state() & 128 != 0 || retired::with_getchar_state(|s| s.no_reduce_keys > 0) {
        return 0;
    }
    let found = key_input::with(|keys| {
        let text = keys.typeahead.text();
        let starts = (0..maximum.max(0) as usize).take_while(|offset| offset + 3 < text.len());
        for offset in starts {
            let &[128, 252, modifiers, key] = &text[offset..offset + 4] else {
                continue;
            };
            let mut left = i32::from(modifiers);
            let merged = merge_ctrl_modifiers(i32::from(key), &mut left);
            if merged != i32::from(key) {
                if left != 0 {
                    keys.typeahead.set_byte(offset + 2, left as u8);
                }
                return Some((offset, modifiers, key, merged, left));
            }
        }
        None
    });
    let Some((offset, modifiers, key, merged, left)) = found else {
        return 0;
    };
    if offset == 0 {
        reovim_base::editor_globals::set_vgetc_char(i32::from(key));
        reovim_base::editor_globals::set_vgetc_mod_mask(i32::from(modifiers));
    }
    let mut encoded = [0u8; 6];
    let length = if merged < 0 {
        encoded[..3].copy_from_slice(&encode_special_key(merged));
        3
    } else {
        crate::unicode::char2bytes_slice(merged, &mut encoded)
    };
    // The modifier prefix goes when no modifier is left.
    let (at, replaced) = if left == 0 {
        (offset, 4)
    } else {
        (offset + 3, 1)
    };
    if replace_typeahead(at, replaced, &encoded[..length]) {
        length as i32
    } else {
        -1
    }
}
pub fn reovim_add_byte_to_showcmd(byte: u8) {
    if !reovim_base::option_values::SHOWCMD.get() || reovim_base::editor_globals::msg_silent() != 0
    {
        return;
    }
    let completed = retired::with_getchar_state(|s| {
        if !recording_byte(&mut s.showcmd, byte) {
            return None;
        }
        let len = s.showcmd.length;
        let mut buf = s.showcmd.bytes;
        buf[len] = 0;
        s.showcmd.length = 0;
        Some((buf, len))
    });
    let Some((buf, len)) = completed else {
        return;
    };
    decode_showcmd_sequence(&buf[..len], |c| {
        let _ = host::show_character(c);
    });
}
pub fn reovim_map_execute_lua(may_repeat: bool, discard: bool) -> bool {
    let mut buf = [0u8; 32];
    let mut len = 0usize;
    let mut character = -1;
    let mut aborted = false;
    let keys_as_typed = MappingOff::enter();
    reovim_base::editor_globals::set_got_int(false);
    while character != 0 && !aborted {
        character = super::reader::reovim_vgetorpeek(true);
        if reovim_base::editor_globals::got_int() {
            aborted = true;
        } else if matches!(character, 10 | 13) {
            character = 0;
        } else if len < 31 {
            buf[len] = character as u8;
            len += 1;
        }
    }
    drop(keys_as_typed);
    if aborted || discard {
        return !aborted;
    }
    let reference = reovim_base::text::atoi(&buf[..len]);
    if may_repeat {
        reovim_base::editor_globals::set_repeat_luaref(reference);
    }
    host::call_lua_and_report(reference);
    true
}
/// Notes pasted text for a redo and in the recorded register. `state`: 0 where a paste starts, 1
/// where it ends, -1 for its `text`.
pub fn reovim_paste_store(channel: u64, state: i32, text: &[u8], crlf: bool) {
    let mode = mode_state();
    if mode & 8 != 0 {
        return;
    }
    let redo = !key_input::with(|keys| keys.redo_blocked);
    let record = reovim_base::editor_globals::reg_recording() != 0
        && channel & buffer_hf::internal_call_mask() == 0;
    if !redo && !record {
        return;
    }
    if state != -1 {
        let character = if state == 0 {
            buffer_hf::paste_keys()[0]
        } else {
            buffer_hf::paste_keys()[1]
        };
        if redo {
            if state == 0 && mode & 16 == 0 {
                reovim_reset_redobuff();
            }
            key_input::with(|keys| keys.redo.append_character(character));
        }
        if record {
            key_input::with(|keys| keys.recorded.append_character(character));
        }
        return;
    }
    key_input::with(|keys| {
        emit_paste_chunks(text, crlf, |chunk| match chunk {
            StuffChunk::Slice(bytes) => {
                if redo {
                    keys.redo.append(bytes);
                }
                if record {
                    keys.recorded.append(bytes);
                }
            }
            StuffChunk::Char(key) => {
                if redo {
                    keys.redo.append_key(key);
                }
                if record {
                    keys.recorded.append_key(key);
                }
            }
        });
    });
}
pub fn reovim_paste_repeat(count: i32) {
    let mut line: Vec<u8> = Vec::with_capacity(32);
    let mut aborted = false;
    let keys_as_typed = MappingOff::enter();
    reovim_base::editor_globals::set_got_int(false);
    while !aborted {
        let mut byte = super::reader::reovim_vgetorpeek(true) as u8;
        if byte == 128 {
            byte = super::reader::reovim_vgetorpeek(true) as u8;
            let third = super::reader::reovim_vgetorpeek(true) as u8;
            let character = decode_special_key_pair(
                i32::from(byte),
                i32::from(third),
                buffer_hf::paste_keys()[2],
            );
            if character == buffer_hf::paste_keys()[1] {
                break;
            } else if character == buffer_hf::paste_keys()[2] {
                line.push(0);
            } else if character == 128 {
                line.push(128);
            } else {
                line.extend_from_slice(&[128, byte, third]);
            }
        } else {
            line.push(byte);
        }
        aborted = reovim_base::editor_globals::got_int();
    }
    drop(keys_as_typed);
    if !aborted && count > 0 {
        host::paste_lines(&mut line, count);
    }
}
/// Drain pending raw input bytes after an interrupt until input empties or a bare Ctrl-C arrives.
fn drain_interrupted_input() {
    let mut discarded = [0u8; 154];
    loop {
        let count = host::read_input(
            Some(&mut discarded[..(MAX_MAPPING * 3 + 3) as usize]),
            0,
            0,
            ptr::null_mut(),
        );
        if count == 0 || (count == 1 && discarded[0] == 3) {
            break;
        }
    }
}

/// Reads typed keys, or the keys of a script, into `buf`: at most a third of it, as each may need
/// an escape. Returns 0 when there are none or when the typeahead changed while it waited.
pub(super) fn inchar_slice(buf: &mut [u8], wait: isize) -> i32 {
    let mut length = 0;
    let mut escape = false;
    let change = typeahead_change();
    if wait == -1 || wait > 100 {
        host::flush_ui();
    }
    if mode_state() != 8193 {
        reovim_base::editor_globals::set_did_outofmem_msg(false);
        reovim_base::editor_globals::set_did_swapwrite_msg(false);
    }
    let mut read = -1;
    while retired::with_getchar_state(|s| s.curscript >= 0)
        && read <= 0
        && !reovim_base::editor_globals::ignore_script()
    {
        let (nread, byte) = if reovim_base::editor_globals::got_int() {
            (-1, 0)
        } else {
            host::read_script_byte(script_file())
        };
        read = nread;
        if reovim_base::editor_globals::got_int() || read != 1 {
            reovim_closescript();
            if reovim_base::editor_globals::got_int() {
                escape = true;
            } else {
                return -1;
            }
        } else {
            if let Some(first) = buf.first_mut() {
                *first = byte;
            }
            length = 1;
        }
    }
    if read <= 0 {
        if reovim_base::editor_globals::got_int() {
            drain_interrupted_input();
            return i32::from(escape);
        }
        if wait == -1 || wait > 10 {
            host::flush_ui();
        }
        let max_read = (buf.len().saturating_sub(1)) / 3;
        length = host::read_input(
            Some(&mut buf[..max_read]),
            wait as i32,
            change,
            ptr::null_mut(),
        );
    }
    if reovim_typebuf_changed(change) {
        return 0;
    }
    if length > 0 {
        count_typeahead_change();
    }
    fix_input_buffer_slice(buf, length)
}

/// Normalize keypad/Home/End keys and aliases in `vgetc`, clearing `mod_mask` when folded.
fn normalize_vgetc_key(character: i32, mod_mask: &mut i32) -> i32 {
    let group = if buffer_hf::home_keys()[..2].contains(&character) {
        Some(buffer_hf::home_keys())
    } else if buffer_hf::end_keys()[..2].contains(&character) {
        Some(buffer_hf::end_keys())
    } else {
        None
    };
    if let Some(keys) = group {
        if *mod_mask == buffer_hf::modifier_flags()[1] {
            *mod_mask = 0;
            keys[2]
        } else if *mod_mask == buffer_hf::modifier_flags()[2] {
            *mod_mask = 0;
            keys[3]
        } else {
            keys[4]
        }
    } else if let Some(alias) = buffer_hf::key_aliases()
        .iter()
        .find(|pair| pair[0] == character)
    {
        alias[1]
    } else {
        character
    }
}

pub fn reovim_vgetc() -> i32 {
    if reovim_base::editor_globals::may_garbage_collect()
        && reovim_base::editor_globals::want_garbage_collect()
    {
        host::collect(false);
    }
    let mut character;
    let ungot = key_input::with(|keys| {
        let key = keys.ungot_key()?;
        keys.ungot = None;
        Some(key)
    });
    if let Some(key) = ungot {
        character = key.character;
        reovim_base::editor_globals::set_mod_mask(key.modifiers);
        reovim_base::editor_globals::set_mouse_grid(key.mouse_grid);
        reovim_base::editor_globals::set_mouse_row(key.mouse_row);
        reovim_base::editor_globals::set_mouse_col(key.mouse_column);
    } else {
        reovim_base::editor_globals::set_mod_mask(0);
        reovim_base::editor_globals::set_vgetc_mod_mask(0);
        reovim_base::editor_globals::set_vgetc_char(0);
        retired::with_getchar_state(|s| s.last_recorded_len -= s.last_get_recorded);
        loop {
            let modified = reovim_base::editor_globals::mod_mask() != 0;
            let key_of_modifier = modified.then(UnmappedKeys::enter);
            character = super::reader::reovim_vgetorpeek(true);
            drop(key_of_modifier);
            if character == 128 {
                let allow = reovim_base::editor_globals::allow_keys();
                let keys_as_typed = MappingOff::enter();
                reovim_base::editor_globals::set_allow_keys(0);
                let second = super::reader::reovim_vgetorpeek(true);
                character = super::reader::reovim_vgetorpeek(true);
                drop(keys_as_typed);
                reovim_base::editor_globals::set_allow_keys(allow);
                if second == 252 {
                    reovim_base::editor_globals::set_mod_mask(character);
                    continue;
                }
                character = decode_special_key_pair(second, character, buffer_hf::paste_keys()[2]);
            }
            let length = if (0..=255).contains(&character) {
                crate::utf8::lead_length(character as u8)
            } else {
                1
            };
            if length > 1 {
                let mut encoded = [0u8; 7];
                let keys_as_typed = MappingOff::enter();
                encoded[0] = character as u8;
                for byte in encoded.iter_mut().take(length).skip(1) {
                    *byte = super::reader::reovim_vgetorpeek(true) as u8;
                    if *byte == 128 {
                        super::reader::reovim_vgetorpeek(true);
                        super::reader::reovim_vgetorpeek(true);
                    }
                }
                drop(keys_as_typed);
                character = crate::utf8::decode_with_length_slice(&encoded[..length]).1;
            }
            if !MappingOff::is_active()
                && reovim_base::editor_globals::key_typed()
                && reovim_base::editor_globals::mod_mask() == buffer_hf::modifier_flags()[0]
                && mode_state() & 128 == 0
                && !crate::cursor::mouse::reovim_is_mouse_key(character)
            {
                reovim_base::editor_globals::set_mod_mask(0);
                let length = reovim_ins_char_typebuf(character, 0, false);
                reovim_ins_char_typebuf(27, 0, false);
                let old_length = length + 3;
                reovim_ungetchars(old_length);
                retired::on_key_pop_tail(old_length as usize);
                continue;
            }
            if reovim_base::editor_globals::vgetc_char() == 0 {
                reovim_base::editor_globals::set_vgetc_mod_mask(
                    reovim_base::editor_globals::mod_mask(),
                );
                reovim_base::editor_globals::set_vgetc_char(character);
            }
            let mut mods = reovim_base::editor_globals::mod_mask();
            character = normalize_vgetc_key(character, &mut mods);
            reovim_base::editor_globals::set_mod_mask(mods);
            break;
        }
        retired::with_getchar_state(|s| s.last_get_recorded = s.last_recorded_len);
    }
    reovim_base::editor_globals::set_may_garbage_collect(false);
    let mut on_key_cstr = retired::on_key_take_cstr();
    if host::on_key(character, &mut on_key_cstr) {
        if character == buffer_hf::command_keys()[0] {
            let _ = read_cmdkey_line();
        } else if character == crate::input::complete::host::deferred_keys()[2] {
            reovim_map_execute_lua(false, true);
        } else if character == buffer_hf::paste_keys()[0] {
            reovim_paste_repeat(0);
        }
        character = buffer_hf::ignored_keys()[0];
    }
    retired::on_key_reset_with(on_key_cstr);
    if character != buffer_hf::ignored_keys()[0] {
        reovim_state_no_longer_safe(Some(c"key typed"));
    }
    character
}

/// `getchar()` and `getcharstr()`: `wait` is the first argument, `options` the second one when
/// there is a first.
fn getchar_common(
    wait: &crate::value::Value,
    options: Option<&crate::value::Value>,
    result: &mut crate::value::Value,
    mut allow_number: bool,
) {
    let previous_error = reovim_base::editor_globals::called_emsg();
    let mut error = false;
    let mut simplify = true;
    let mut cursor = 0u8;
    if let Some(options) = options {
        if !crate::value::arg_check::ArgType::Dict.check_optional(options, 1) {
            return;
        }
        if options.kind == 5 {
            let dictionary = options.dict_ptr();
            let flag = |name: &CStr| {
                // SAFETY: a Dictionary value holds null or a live dictionary, and null is allowed.
                unsafe {
                    crate::value::reovim_tv_dict_get_bool(dictionary, name.as_ptr().cast(), 1) != 0
                }
            };
            // SAFETY: as above.
            let options = unsafe { dictionary.as_ref() };
            // SAFETY: as above.
            let number = unsafe {
                crate::value::reovim_tv_dict_find(dictionary, c"number".as_ptr().cast(), -1)
            };
            if allow_number {
                allow_number = flag(c"number");
            } else if !number.is_null() {
                host::invalid_number_option();
            }
            simplify = flag(c"simplify");
            let setting =
                crate::input::complete::host::dictionary_string(options, c"cursor", false);
            if !setting.is_null() {
                // SAFETY: a string that is not null ends with a NUL.
                let setting = unsafe { CStr::from_ptr(setting.cast()) };
                match parse_getchar_cursor_option(setting.to_bytes()) {
                    Some(mode) => cursor = mode,
                    None => host::invalid_cursor_option(setting),
                }
            }
        }
    }
    if reovim_base::editor_globals::called_emsg() != previous_error {
        return;
    }
    if cursor == b'h' {
        host::busy(true);
    }
    let keys_as_typed = UnmappedKeys::enter();
    let _no_reduce = retired::NoReduceGuard::enter(!simplify);
    let number = loop {
        if cursor == b'm' || (cursor == 0 && reovim_base::editor_globals::msg_col() > 0) {
            host::cursor(
                reovim_base::editor_globals::msg_row(),
                reovim_base::editor_globals::msg_col(),
            );
        }
        let number = if wait.kind == 0 || wait.as_number() == Some(-1) {
            if !reovim_char_avail() {
                host::flush_ui();
                // SAFETY: this global is set at startup, on this thread.
                let events = unsafe { *crate::input::state::state_hf::events() };
                host::read_input(None, -1, typeahead_change(), events);
                if super::os::reovim_input_available() == 0 && !super::state::main_queue_empty() {
                    super::state::reovim_state_handle_k_event();
                    continue;
                }
            }
            reovim_safe_vgetc()
        } else if unsafe {
            // SAFETY: both are references.
            crate::input::value_number_checked(wait, &mut error) == 1
        } {
            reovim_vpeekc_any()
        } else if error || reovim_vpeekc_any() == 0 {
            0
        } else {
            reovim_safe_vgetc()
        };
        if !buffer_hf::ignored_keys().contains(&number) {
            break number;
        }
    };
    drop(keys_as_typed);
    drop(_no_reduce);
    if cursor == b'h' {
        host::busy(false);
    }
    for variable in buffer_hf::mouse_variables() {
        // SAFETY: `variable` is one of the `v:mouse_` variables.
        unsafe { host::set_variable(variable, 0) };
    }
    if number != 0 && (!allow_number || number < 0 || reovim_base::editor_globals::mod_mask() != 0)
    {
        let (bytes, length) =
            encode_getchar_result(number, reovim_base::editor_globals::mod_mask());
        // SAFETY: the pointer and the length are those of a live array.
        let text = unsafe {
            crate::allocation::reovim_xmemdupz(bytes.as_ptr().cast(), length).cast::<u8>()
        };
        result.set_payload(TypedPayload::Text(text));
        if crate::cursor::mouse::reovim_is_mouse_key(number) {
            let mut row = reovim_base::editor_globals::mouse_row();
            let mut column = reovim_base::editor_globals::mouse_col();
            let mut grid = reovim_base::editor_globals::mouse_grid();
            if row >= 0 && column >= 0 {
                // SAFETY: the windows are live, and the rest are references.
                let window = unsafe {
                    crate::cursor::mouse::reovim_mouse_find_win_inner(
                        &mut grid,
                        &mut row,
                        &mut column,
                    )
                };
                if window.is_null() {
                    return;
                }
                let mut line = 0;
                // SAFETY: `window` was found above and is live.
                unsafe {
                    crate::cursor::mouse::reovim_mouse_comp_pos(
                        window,
                        &mut row,
                        &mut column,
                        &mut line,
                    );
                }
                if let Some((zero_idx, win)) = crate::value::window::host::windows_live_iter()
                    .enumerate()
                    .find(|(_, w)| w.raw().as_ptr() == window.cast())
                {
                    let index = (zero_idx + 1) as i64;
                    let handle = win.handle();
                    for (variable, value) in buffer_hf::mouse_variables().into_iter().zip([
                        index,
                        i64::from(handle),
                        i64::from(line),
                        i64::from(column + 1),
                    ]) {
                        // SAFETY: as above.
                        unsafe { host::set_variable(variable, value) };
                    }
                }
            }
        }
    } else if !allow_number {
        result.kind = 2;
    } else {
        result.set_number(number as i64);
    }
}
/// # Safety
/// `arguments` are those of a builtin function: the first one, which is unknown when there are none,
/// and after it the second one or an unknown value. `result` is its result.
pub unsafe fn getchar_builtin(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    allow_number: bool,
) {
    // SAFETY: the caller's promise.
    let (wait, options, result) = unsafe {
        let wait = &*arguments;
        let options = (wait.kind != 0).then(|| &*arguments.add(1));
        (wait, options, &mut *result)
    };
    getchar_common(wait, options, result, allow_number);
}

pub use reovim_ins_char_typebuf as ins_char_typebuf;
pub use reovim_map_execute_lua as map_execute_lua;
pub use reovim_paste_repeat as paste_repeat;
pub use reovim_ungetchars as ungetchars;
pub(crate) use reovim_vgetc as vgetc;

#[path = "getchar_retired.rs"]
pub mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_vgetc_key_resolves_home_end_modifiers_and_aliases() {
        let mut mods = buffer_hf::modifier_flags()[1];
        assert_eq!(
            normalize_vgetc_key(buffer_hf::home_keys()[0], &mut mods),
            buffer_hf::home_keys()[2]
        );
        assert_eq!(mods, 0);

        let mut mods = buffer_hf::modifier_flags()[2];
        assert_eq!(
            normalize_vgetc_key(buffer_hf::end_keys()[1], &mut mods),
            buffer_hf::end_keys()[3]
        );
        assert_eq!(mods, 0);

        let mut mods = 1;
        assert_eq!(
            normalize_vgetc_key(buffer_hf::home_keys()[0], &mut mods),
            buffer_hf::home_keys()[4]
        );
        assert_eq!(mods, 1);

        let alias = buffer_hf::key_aliases()[0];
        assert_eq!(normalize_vgetc_key(alias[0], &mut mods), alias[1]);
        assert_eq!(normalize_vgetc_key(b'z' as i32, &mut mods), b'z' as i32);
    }

    #[test]
    fn fix_input_buffer_slice_handles_empty_and_non_script() {
        let mut buf = [b'x', b'y', 99];
        assert_eq!(fix_input_buffer_slice(&mut buf, 2), 2);
        assert_eq!(buf[2], 0);
        assert_eq!(fix_input_buffer_slice(&mut buf, 0), 0);
        assert_eq!(buf[0], 0);
    }
}
