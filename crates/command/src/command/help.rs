//! `:help` and its window, `:helpclose`, `:helptags`, and what is special about a help buffer.
use super::{
    dispatch::NativeModifiers, ex_docmd_retired::set_local_string_option, services::run_command,
};
use crate::{
    decoration::{ApiArray, ApiError, ApiString},
    message::{emsg_cstr, msg_cstr},
    paths::native::is_after_pathsep_slice,
    startup::globals_retired::cmdmod,
    value::window::{frame, host},
};
use core::{
    ffi::{CStr, c_char},
    mem::offset_of,
    ptr,
};
use reovim_base::{
    editor_globals::got_int,
    help_subject::{is_in_language, next_command, split_argument},
    help_tags::{self, TagList},
};
use reovim_features::{completion::expand_files, ex_command::ExCommand, tag::help::HelpTags};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, buf, win};
use std::{ffi::CString, path::Path};

const OPT_BUFTYPE: i32 = 29;
const OPT_FOLDMETHOD: i32 = 109;
const OPT_ISKEYWORD: i32 = 154;
const SPLIT_TOP: i32 = 8;
const SPLIT_BOTTOM: i32 = 16;
const SPLIT_HELP: i32 = 32;
const KEEP_ALTERNATE: i32 = 256;
/// `ECMD_HIDE | ECMD_SET_HELP`.
const EDIT_HELP_BUFFER: i32 = 1 | 2;
/// `DT_HELP`: jump to a tag of the help files.
const JUMP_TO_HELP: i32 = 8;
/// `EW_FILE | EW_SILENT`.
const FILES_SILENTLY: i32 = 2 | 32;
/// `WEE_UNDO_SYNC | WEE_TRIGGER_ENTER_AUTOCMDS | WEE_TRIGGER_LEAVE_AUTOCMDS`.
const ENTER: i32 = 1 | 8 | 16;
/// `kEqualFiles`.
const SAME_FILE: i32 = 1;
/// `kRetObject` and `kRetNilBool`: what a Lua chunk returns.
const RETURN_OBJECT: i32 = 0;
const RETURN_BOOL: i32 = 1;
/// `kObjectTypeString`.
const OBJECT_STRING: i32 = 4;
/// A longer message is cut.
const MESSAGE_MAX: usize = 1024;
/// A path has to be shorter.
const PATH_MAX: usize = 4096;

fn message_text(parts: &[&[u8]], max: usize) -> CString {
    let mut text = parts.concat();
    text.truncate(max);
    CString::new(text).unwrap_or_default()
}

fn error(parts: &[&[u8]]) {
    emsg_cstr(&message_text(parts, MESSAGE_MAX));
}

/// `:help`.
pub(crate) fn ex_help(e: &mut ExCommand<'_>) {
    // Not the parser, which knows no `|` in a subject, but this command says where it ends.
    if let Some(next) = next_command(e.arg()) {
        e.split_arg_at(next - 1);
        e.set_next_after_split(Some(0));
    }
    if e.skip == 0 {
        let (subject, language) = split_argument(e.arg());
        open_help(subject, language, e.forceit != 0);
    }
}

/// Shows the help for `subject`: the start of the help when it is empty, or, with `bang`, the help for
/// the text at the cursor.
pub fn open_help(subject: &[u8], language: Option<&[u8]>, bang: bool) {
    let key_typed = reovim_base::editor_globals::key_typed();
    let at_cursor;
    let subject = if !subject.is_empty() {
        subject
    } else if bang {
        at_cursor = subject_at_cursor();
        let Some(subject) = &at_cursor else {
            emsg_cstr(c"E349: No identifier under cursor");
            return;
        };
        subject.to_bytes()
    } else {
        b"help.txt"
    };
    let tags = HelpTags::find(subject, bang);
    let tag = tags
        .names()
        .find(|tag| language.is_none_or(|language| is_in_language(tag.to_bytes(), language)));
    let Some(tag) = tag.map(CStr::to_owned) else {
        match language {
            Some(language) => error(&[b"E661: No '", language, b"' help for ", subject]),
            None => error(&[b"E149: No help for ", subject]),
        }
        return;
    };
    drop(tags);
    let Some(window) = enter_help_window() else {
        return;
    };
    reovim_base::editor_globals::set_restart_edit(0);
    reovim_base::editor_globals::set_key_typed(key_typed);
    reovim_features::tag::jump_to(&tag, JUMP_TO_HELP, 1, false, true);
    if let HelpWindow::New { empty, alternate } = window {
        tidy_up(empty, alternate);
    }
}

fn is_help(window: LiveWindow<'_>) -> bool {
    window.buffer().is_some_and(LiveBuffer::is_help)
}

fn keeps_alternate() -> bool {
    cmdmod.int(offset_of!(NativeModifiers, flags)) & KEEP_ALTERNATE != 0
}

fn set_alternate(number: i32) {
    if let Some(mut window) = host::curwin_live_mut() {
        window.write(win::ALT_FNUM, number);
    }
}

/// The current window, where the help goes.
enum HelpWindow {
    Shown,
    /// Split off, with the buffer `empty`, from a window with the buffer `alternate`.
    New {
        empty: i32,
        alternate: i32,
    },
}

/// Goes to the window that shows help, or to a new one when there is none or `:tab` asks for it. `None`
/// when that cannot be, which was reported.
fn enter_help_window() -> Option<HelpWindow> {
    if cmdmod.int(offset_of!(NativeModifiers, tab)) == 0 {
        if host::curwin_live().is_some_and(is_help) {
            return Some(HelpWindow::Shown);
        }
        let shown = host::windows_live_iter()
            .find(|&window| is_help(window) && !window.is_hidden() && window.is_focusable());
        if let Some(window) = shown
            && window
                .buffer()
                .is_some_and(|buffer| buffer.read(buf::WINDOWS) > 0)
        {
            frame::win_enter_ext(Some(window), ENTER);
            return Some(HelpWindow::Shown);
        }
    }
    let helpfile = reovim_base::option_values::HELPFILE.read().to_owned();
    // A directory will do, as it does for nvim.
    if std::fs::File::open(path_of(helpfile.to_bytes())).is_err() {
        let parts: [&[u8]; 3] = [b"Help file \"", helpfile.to_bytes(), b"\" not found"];
        msg_cstr(&message_text(&parts, MESSAGE_MAX), 0);
        return None;
    }
    let flags = split_flags(
        cmdmod.int(offset_of!(NativeModifiers, split)) != 0,
        host::curwin_live().map_or(0, LiveWindow::width),
        host::columns_val(),
        host::split_below_val(),
    );
    if frame::win_split(0, flags) == 0 {
        return None;
    }
    let height = reovim_base::option_values::HELPHEIGHT.get();
    if host::curwin_live().is_some_and(|window| i64::from(window.height()) < height) {
        frame::win_setheight_win(height as i32, host::curwin_live_mut());
    }
    let current = || host::curbuf_live().map_or(0, LiveBuffer::number);
    let alternate = current();
    super::file_edit::edit_new_buffer(EDIT_HELP_BUFFER);
    if !keeps_alternate() {
        set_alternate(alternate);
    }
    let empty = current();
    Some(HelpWindow::New { empty, alternate })
}

/// Forgets the buffer that a new help window started with, once a help file is in it.
fn tidy_up(empty: i32, alternate: i32) {
    if host::curbuf_live().is_some_and(|buffer| buffer.number() != empty) {
        frame::wipe_unused_buffer(empty);
    }
    let is_alternate =
        host::curwin_live().is_some_and(|window| window.read(win::ALT_FNUM) == empty);
    if is_alternate && !keeps_alternate() {
        set_alternate(alternate);
    }
}

/// Where the help window goes: over or under a window that is narrower than the screen and than 80
/// columns, unless a modifier names a place.
fn split_flags(has_place: bool, width: i32, columns: i32, split_below: bool) -> i32 {
    if has_place || width == columns || width >= 80 {
        SPLIT_HELP
    } else if split_below {
        SPLIT_HELP | SPLIT_BOTTOM
    } else {
        SPLIT_HELP | SPLIT_TOP
    }
}

/// `:exusage`.
pub(crate) fn ex_exusage() {
    run_command(c"help ex-cmd-index");
}

/// `:viusage`.
pub(crate) fn ex_viusage() {
    run_command(c"help normal-index");
}

/// `:helpclose`.
pub(crate) fn ex_helpclose(e: &mut ExCommand<'_>) {
    if let Some(window) = host::windows_live_iter().find(|&window| is_help(window)) {
        frame::win_close(Some(window), false, e.forceit != 0);
    }
}

/// Makes the current buffer a help buffer, and its window one that shows help.
pub(super) fn prepare_help_buffer() {
    const KEYWORD: &CStr = c"!-~,^*,^|,^\",192-255";
    let Some(mut buffer) = host::curbuf_live_mut() else {
        return;
    };
    buffer.write(buf::HELP, true);
    set_local_string_option(OPT_BUFTYPE, c"help");
    if buffer.read_cstr_bytes(buf::ISKEYWORD) != KEYWORD.to_bytes() {
        set_local_string_option(OPT_ISKEYWORD, KEYWORD);
        let buffer = buffer.as_ptr();
        // SAFETY: this is the current buffer, which setting its option does not free.
        unsafe {
            crate::options::reovim_check_buf_options(buffer);
            crate::value::expression::text::reovim_buf_init_chartab(buffer, false);
        }
    }
    set_local_string_option(OPT_FOLDMETHOD, c"manual");
    if let Some(mut buffer) = host::curbuf_live_mut() {
        buffer.write(buf::TABSTOP_VALUE, 8);
        buffer.write(buf::MODIFIABLE, 0);
        buffer.write(buf::BINARY, 0);
    }
    if let Some(window) = host::curwin_live_mut() {
        clear_options(window);
    }
    frame::direct::set_buflisted(0);
}

fn clear_options(mut window: LiveWindowMut<'_>) {
    window.write(win::LIST, 0);
    window.write(win::NUMBER, 0);
    window.write(win::RELATIVENUMBER, 0);
    window.write(win::SCROLLBIND, 0);
    window.write(win::CURSORBIND, 0);
    window.write(win::ARABIC, 0);
    window.write(win::RIGHTLEFT, 0);
    window.write(win::FOLDENABLE, 0);
    window.write(win::DIFF, 0);
    window.write(win::SPELL, 0);
}

/// Decoded value returned from a Lua chunk across the FFI boundary.
enum LuaValue<'a> {
    String(&'a CStr),
    Other,
}

/// Runs a Lua chunk and lends `take` its decoded value, or the message of its error.
fn run_lua<R>(
    chunk: &CStr,
    returns: i32,
    take: impl FnOnce(Result<LuaValue<'_>, &CStr>) -> R,
) -> R {
    let text = ApiString {
        data: chunk.as_ptr().cast_mut().cast(),
        size: chunk.count_bytes(),
    };
    let no_arguments = ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    let mut error = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: the chunk outlives the call, an error has a message, a string object holds a
    // NUL-terminated string when non-null, and both results are freed once after their last use.
    unsafe {
        let result = crate::upcalls::nlua_exec(
            text,
            ptr::null(),
            no_arguments,
            returns,
            ptr::null_mut(),
            &mut error,
        );
        let taken = if error.kind == -1 {
            let value = if result.kind == OBJECT_STRING {
                let data = result.data.string.data;
                let s = if data.is_null() {
                    c""
                } else {
                    CStr::from_ptr(data.cast::<c_char>())
                };
                LuaValue::String(s)
            } else {
                LuaValue::Other
            };
            take(Ok(value))
        } else {
            take(Err(CStr::from_ptr(error.message.cast())))
        };
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(result);
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_clear_error(&mut error);
        taken
    }
}

/// The subject that the text at the cursor stands for.
fn subject_at_cursor() -> Option<CString> {
    let chunk = c"return require'vim._core.help'.resolve_tag()";
    run_lua(chunk, RETURN_OBJECT, |result| match result.ok()? {
        LuaValue::String(subject) if !subject.is_empty() => Some(subject.to_owned()),
        _ => None,
    })
}

/// Fills the list of local additions in the current buffer, the start of the help.
pub fn add_local_additions() {
    let chunk = c"return require'vim._core.help'.local_additions()";
    run_lua(chunk, RETURN_BOOL, |result| {
        if let Err(message) = result {
            let kind = reovim_base::message_kind::MessageKind::LuaError;
            crate::message::reovim_emsg_multiline(message, Some(kind.into()), 6, true);
        }
    });
}

/// `:helptags`.
pub(crate) fn ex_helptags(e: &mut ExCommand<'_>) {
    let flag = help_tags::after_add_flag(e.arg()).map(|rest| e.arg().len() - rest.len());
    if let Some(len) = flag {
        e.advance_arg(len);
    }
    let add = flag.is_some();
    if e.arg() == b"ALL" {
        crate::upcalls_runtime::reovim_upcall_rt_visit_directories(c"doc", &mut |directory| {
            write_tags_files(directory, add, true);
        });
        return;
    }
    let directory = CString::new(e.arg()).ok().and_then(|name| {
        reovim_features::completion::expand_directory(&name)
            .filter(|directory| crate::filesystem::os_isdir(directory))
    });
    match directory {
        Some(directory) => write_tags_files(&directory, add, false),
        None => error(&[b"E150: Not a directory: ", e.arg()]),
    }
}

/// `directory` with `tail` behind a path separator, or `None` when that is too long for a path.
fn path_in(directory: &[u8], tail: &[u8]) -> Option<CString> {
    let mut path = directory.to_vec();
    if !path.is_empty() && !is_after_pathsep_slice(&path, path.len()) {
        path.push(std::path::MAIN_SEPARATOR as u8);
    }
    path.extend_from_slice(tail);
    checked_path(path)
}

/// `path`, unless it is too long, which is reported.
fn checked_path(path: Vec<u8>) -> Option<CString> {
    if path.len() >= PATH_MAX {
        emsg_cstr(c"E856: Filename too long");
        return None;
    }
    CString::new(path).ok()
}

fn help_files(pattern: &CStr) -> Option<Vec<CString>> {
    expand_files(pattern, FILES_SILENTLY).filter(|files| !files.is_empty())
}

fn no_match(pattern: &CStr) {
    error(&[b"E151: No match: ", pattern.to_bytes()]);
}

/// Writes a tags file for every language that `directory` has help files in. `add`: with a tag for the
/// tags file itself. `ignore_unwritable`: say nothing when it cannot be written.
fn write_tags_files(directory: &CStr, add: bool, ignore_unwritable: bool) {
    let Some(pattern) = path_in(directory.to_bytes(), b"**") else {
        return;
    };
    let Some(files) = help_files(&pattern) else {
        no_match(&pattern);
        return;
    };
    for language in help_tags::languages(files.iter().map(|file| file.to_bytes())) {
        write_tags_file(directory, language, add, ignore_unwritable);
    }
}

/// Whether `directory` holds the help of the editor.
fn is_own_help(directory: &CStr) -> bool {
    let own = c"$VIMRUNTIME/doc".as_ptr().cast_mut().cast();
    let directory = directory.as_ptr().cast_mut().cast();
    // SAFETY: both paths are NUL-terminated, and the comparison does not change them.
    let same =
        unsafe { crate::paths::retired::entry_path_full_compare(own, directory, false, true) };
    same == SAME_FILE
}

fn write_tags_file(directory: &CStr, language: [u8; 2], add: bool, ignore_unwritable: bool) {
    let (tags_file, extension) = help_tags::file_names(language);
    let pattern = [directory.to_bytes(), b"/**/*", &extension].concat();
    let Some(pattern) = checked_path(pattern) else {
        return;
    };
    let Some(files) = help_files(&pattern) else {
        if !got_int() {
            no_match(&pattern);
        }
        return;
    };
    let Some(path) = path_in(directory.to_bytes(), &tags_file) else {
        return;
    };
    // It is empty while the help files are read, and stays that way after an interrupt.
    let Ok(mut output) = std::fs::File::create(path_of(path.to_bytes())) else {
        if !ignore_unwritable {
            error(&[b"E152: Cannot open ", path.to_bytes(), b" for writing"]);
        }
        return;
    };
    let mut tags = TagList::default();
    if add || is_own_help(directory) {
        tags.add_header(&tags_file);
    }
    for file in files.iter().map(|file| file.to_bytes()) {
        if got_int() {
            break;
        }
        let Ok(text) = std::fs::read(path_of(file)) else {
            error(&[b"E153: Unable to open ", file, b" for reading"]);
            continue;
        };
        let name = file.get(directory.count_bytes() + 1..).unwrap_or(b"");
        let lines = help_tags::lines(&text).take_while(|_| {
            crate::upcalls_edit::reovim_upcall_l5i_os_line_breakcheck();
            !got_int()
        });
        tags.add_file(name, lines);
    }
    if got_int() {
        return;
    }
    tags.sort();
    for (tag, file) in tags.duplicates() {
        let parts = [
            b"E154: Duplicate tag \"",
            tag,
            b"\" in file ",
            directory.to_bytes(),
            b"/",
            file,
        ];
        emsg_cstr(&message_text(&parts, PATH_MAX - 1));
    }
    // As nvim, say nothing when the disk is full.
    let _ = std::io::Write::write_all(&mut output, &tags.to_text());
}

#[cfg(unix)]
fn path_of(name: &[u8]) -> &Path {
    use std::os::unix::ffi::OsStrExt as _;
    Path::new(std::ffi::OsStr::from_bytes(name))
}

#[cfg(not(unix))]
fn path_of(name: &[u8]) -> &Path {
    Path::new(core::str::from_utf8(name).unwrap_or(""))
}
