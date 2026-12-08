//! Help subjects, windows and translated tag generation.
pub mod retired;
use super::ranges::Exarg;
use crate::ffi::libc_ext::fprintf;
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    decoration::ApiError,
    garray::string_len,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, buf, win};
#[inline(always)]
fn io() -> *mut u8 {
    crate::startup::globals_retired::IObuff.get().cast::<u8>()
}
const IO_SIZE: usize = 1025;
#[inline(always)]
fn name() -> *mut u8 {
    crate::startup::globals_retired::NameBuff.get().cast::<u8>()
}
const PATH_SIZE: usize = 4096;
#[inline(always)]
fn language() -> *const *mut u8 {
    crate::startup::globals_retired::p_hlg
        .get()
        .cast_const()
        .cast::<*mut u8>()
}
#[inline(always)]
fn runtime() -> *const *mut u8 {
    crate::startup::globals_retired::p_rtp
        .get()
        .cast_const()
        .cast::<*mut u8>()
}
#[inline(always)]
fn helpfile() -> *const *mut u8 {
    crate::startup::globals_retired::p_hf
        .get()
        .cast_const()
        .cast::<*mut u8>()
}
#[inline(always)]
fn key_typed() -> *mut bool {
    crate::startup::globals_retired::KeyTyped
        .get()
        .cast::<bool>()
}
#[inline(always)]
fn modifier_tab() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .wrapping_byte_add(mem::offset_of!(super::dispatch::NativeModifiers, tab))
    .cast()
}
#[inline(always)]
fn modifier_split() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .wrapping_byte_add(mem::offset_of!(super::dispatch::NativeModifiers, split))
    .cast()
}
#[inline(always)]
fn modifier_flags() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .wrapping_byte_add(mem::offset_of!(super::dispatch::NativeModifiers, flags))
    .cast()
}
#[inline(always)]
fn height() -> *const i64 {
    crate::startup::globals_retired::p_hh
        .get()
        .cast_const()
        .cast::<i64>()
}
#[inline(always)]
fn interrupted() -> *const bool {
    crate::startup::globals_retired::got_int
        .get()
        .cast_const()
        .cast::<bool>()
}
enum HelpError<'a> {
    NoIdentifier,
    NoLangHelp { lang: &'a [u8], subject: &'a [u8] },
    NoHelp { subject: &'a [u8] },
    HelpfileNotFound { path: &'a [u8] },
    FilenameTooLong,
    NoMatch { pattern: &'a [u8] },
    CannotOpenWrite { path: &'a [u8] },
    UnableToOpenRead { path: &'a [u8] },
    RawMsg(&'a CStr),
    NotADirectory { path: &'a [u8] },
}

fn emit_formatted_msg(parts: &[&[u8]], is_info: bool) {
    let mut buf = [0u8; IO_SIZE];
    super::shell_controller::bounded_write_slice(&mut buf, parts);
    let cstr = CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    if is_info {
        crate::message::msg_cstr(cstr, 0);
    } else {
        crate::message::emsg_cstr(cstr);
    }
}

fn emit_help_error(err: HelpError<'_>) {
    match err {
        HelpError::NoIdentifier => {
            crate::message::emsg_cstr(c"E349: No identifier under cursor");
        }
        HelpError::NoLangHelp { lang, subject } => {
            emit_formatted_msg(&[b"E661: No '", lang, b"' help for ", subject], false);
        }
        HelpError::NoHelp { subject } => {
            emit_formatted_msg(&[b"E149: No help for ", subject], false);
        }
        HelpError::HelpfileNotFound { path } => {
            emit_formatted_msg(&[b"Help file \"", path, b"\" not found"], true);
        }
        HelpError::FilenameTooLong => {
            crate::message::emsg_cstr(c"E856: Filename too long");
        }
        HelpError::NoMatch { pattern } => {
            emit_formatted_msg(&[b"E151: No match: ", pattern], false);
        }
        HelpError::CannotOpenWrite { path } => {
            emit_formatted_msg(&[b"E152: Cannot open ", path, b" for writing"], false);
        }
        HelpError::UnableToOpenRead { path } => {
            emit_formatted_msg(&[b"E153: Unable to open ", path, b" for reading"], false);
        }
        HelpError::RawMsg(msg) => {
            crate::message::emsg_cstr(msg);
        }
        HelpError::NotADirectory { path } => {
            emit_formatted_msg(&[b"E150: Not a directory: ", path], false);
        }
    }
}
/// Format `"E154: Duplicate tag \"<tag>\" in file <dir>/<file>\0"` into `out`,
/// returning the number of bytes written excluding the trailing NUL.
pub(crate) fn format_duplicate_tag_slice(
    out: &mut [u8],
    tag: &[u8],
    dir: &[u8],
    file: &[u8],
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let parts: [&[u8]; 6] = [
        b"E154: Duplicate tag \"",
        tag,
        b"\" in file ",
        dir,
        b"/",
        file,
    ];
    let mut pos = 0usize;
    for part in parts {
        let take = part.len().min(cap - pos);
        out[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for the synthetic `help-tags` header entry.
pub(crate) fn format_help_tags_header(tagfile: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(13 + tagfile.len());
    out.extend_from_slice(b"help-tags\t");
    out.extend_from_slice(tagfile);
    out.extend_from_slice(b"\t1\n");
    out
}

/// Pure Safe Rust formatter for a single sorted help-tag output line (`<tag>\t<file>\t/*<escaped>*\n`).
pub(crate) fn format_help_tag_output_line(entry: &[u8]) -> Vec<u8> {
    if entry.starts_with(b"help-tags\t") {
        return entry.to_vec();
    }
    let tag_end = entry
        .iter()
        .position(|&b| b == b'\t')
        .unwrap_or(entry.len());
    let tag = &entry[..tag_end];
    let mut out = Vec::with_capacity(entry.len() + tag.len() + 6);
    out.extend_from_slice(entry);
    out.extend_from_slice(b"\t/*");
    for &b in tag {
        if matches!(b, b'\\' | b'/') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.extend_from_slice(b"*\n");
    out
}
fn id(i: usize) -> i32 {
    self::retired::reovim_help_ids[i]
}
fn alpha(c: u8) -> bool {
    c.is_ascii_alphabetic()
}
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
/// If `arg` ends with `@<letter><letter>`, return the byte index of `@`.
pub(crate) fn help_language_suffix_offset(arg: &[u8]) -> Option<usize> {
    if arg.len() >= 3 {
        let at = arg.len() - 3;
        if arg[at] == b'@' && alpha(arg[at + 1]) && alpha(arg[at + 2]) {
            return Some(at);
        }
    }
    None
}

/// Return `true` if `tag` has a `@<lang>` suffix matching `lang` case-insensitively.
pub(crate) fn help_tag_matches_lang(tag: &[u8], lang: &[u8]) -> bool {
    tag.len() > 3 && tag[tag.len() - 3] == b'@' && tag[tag.len() - 2..].eq_ignore_ascii_case(lang)
}

/// Extract the two-letter language code from a help file extension (`.txt` -> `en`, `.<alpha><alpha>x` -> `<alpha><alpha>`).
pub(crate) fn help_file_lang(path: &[u8]) -> Option<[u8; 2]> {
    if path.len() <= 4 {
        return None;
    }
    let ext = &path[path.len() - 4..];
    if ext.eq_ignore_ascii_case(b".txt") {
        Some(*b"en")
    } else if ext[0] == b'.' && alpha(ext[1]) && alpha(ext[2]) && ext[3].eq_ignore_ascii_case(&b'x')
    {
        Some([ext[1].to_ascii_lowercase(), ext[2].to_ascii_lowercase()])
    } else {
        None
    }
}

/// Return `true` if `:helptags` target argument is the special `ALL` sentinel.
pub(crate) fn is_helptags_all(arg: &[u8]) -> bool {
    arg == b"ALL"
}

/// Return `true` if a help line ends with `>` (or `>[a-z0-9]+`) preceding an example block.
pub(crate) fn help_line_starts_example(line: &[u8]) -> bool {
    let Some(mut off) = line.len().checked_sub(2) else {
        return false;
    };
    if line[line.len() - 1] != b'\n' {
        return false;
    }
    while off > 0 && (line[off].is_ascii_lowercase() || line[off].is_ascii_digit()) {
        off -= 1;
    }
    line[off] == b'>' && (off == 0 || line[off - 1] == b' ')
}

/// Compute Neovim's help-tag match quality score for `subject` matched at `offset`.
pub(crate) fn help_heuristic_score(subject: &[u8], mut offset: i32, wrong: bool) -> i32 {
    if subject.is_empty() {
        return offset + if wrong { 5000 } else { 0 };
    }
    if subject.len() == 1 {
        return 100 * i32::from(subject[0].is_ascii_alphanumeric())
            + 1
            + offset
            + if wrong { 5000 } else { 0 };
    }
    let letters: i32 = subject
        .iter()
        .map(|b| i32::from(b.is_ascii_alphanumeric()))
        .sum();
    if offset > 0
        && let Some(idx) = usize::try_from(offset).ok()
        && idx < subject.len()
        && subject[idx].is_ascii_alphanumeric()
        && subject[idx - 1].is_ascii_alphanumeric()
    {
        offset += 10000;
    } else if offset > 2 {
        offset *= 200;
    }
    if wrong {
        offset += 5000;
    }
    if subject[0] == b'+' {
        offset += 100;
    }
    100 * letters + subject.len() as i32 + offset
}

/// Order two help tag entries by heuristic key first, breaking ties by tag name.
pub(crate) fn help_tag_compare(
    a_tag: &[u8],
    a_key: &[u8],
    b_tag: &[u8],
    b_key: &[u8],
) -> core::cmp::Ordering {
    a_key.cmp(b_key).then_with(|| a_tag.cmp(b_tag))
}

/// # Safety
/// Subject is writable and terminated; language result remains borrowed inside it.
pub unsafe extern "C" fn reovim_help_language(arg: *mut u8) -> *mut u8 {
    // SAFETY: `arg` is a writable NUL-terminated string.
    unsafe {
        let len = string_len(arg);
        let bytes = core::slice::from_raw_parts_mut(arg, len);
        if let Some(at) = help_language_suffix_offset(bytes) {
            bytes[at] = 0;
            arg.add(at + 1)
        } else {
            ptr::null_mut()
        }
    }
}
/// # Safety
/// offset identifies a position inside the already matched terminated subject.
pub unsafe extern "C" fn reovim_help_heuristic(
    subject: *const u8,
    offset: i32,
    wrong: bool,
) -> i32 {
    // SAFETY: `subject` is a valid NUL-terminated C string.
    unsafe {
        let bytes = CStr::from_ptr(subject.cast()).to_bytes();
        help_heuristic_score(bytes, offset, wrong)
    }
}
/// # Safety
/// Each sort item points to a tag followed by a second terminated heuristic string.
pub unsafe extern "C" fn reovim_help_compare(a: *const c_void, b: *const c_void) -> i32 {
    // SAFETY: `a` and `b` point to `*const u8` entries each holding `tag\0key\0`.
    unsafe {
        let a_ptr = *a.cast::<*const u8>();
        let b_ptr = *b.cast::<*const u8>();
        let a_tag = CStr::from_ptr(a_ptr.cast()).to_bytes();
        let b_tag = CStr::from_ptr(b_ptr.cast()).to_bytes();
        let a_key = CStr::from_ptr(a_ptr.add(a_tag.len() + 1).cast()).to_bytes();
        let b_key = CStr::from_ptr(b_ptr.add(b_tag.len() + 1).cast()).to_bytes();
        match help_tag_compare(a_tag, a_key, b_tag, b_key) {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }
    }
}
/// Compute post-cleanup byte lengths for `:help` tag completions, stripping `@en` when no
/// other `@<lang>` variant shares the base and stripping the active non-English `default_lang`.
pub(crate) fn cleanup_help_tag_lengths(
    entries: &[&[u8]],
    default_lang: Option<[u8; 2]>,
) -> Vec<usize> {
    let mut lens: Vec<usize> = entries.iter().map(|s| s.len()).collect();
    for i in 0..entries.len() {
        let Some(len) = lens[i].checked_sub(3).filter(|&l| l > 0) else {
            continue;
        };
        if &entries[i][len..lens[i]] == b"@en" {
            let has_other_lang = (0..entries.len())
                .any(|j| j != i && lens[j] == len + 3 && entries[j][..=len] == entries[i][..=len]);
            if !has_other_lang {
                lens[i] = len;
            }
        }
    }
    if let Some(lang) = default_lang {
        let suffix = [b'@', lang[0], lang[1]];
        for i in 0..entries.len() {
            if let Some(len) = lens[i].checked_sub(3).filter(|&l| l > 0)
                && entries[i][len..lens[i]] == suffix
            {
                lens[i] = len;
            }
        }
    }
    lens
}

/// # Safety
/// Returned match array follows Native ownership; Lua errors retain original cleanup order.
pub unsafe extern "C-unwind" fn reovim_help_find_tags(
    arg: *const u8,
    count: *mut i32,
    matches: *mut *mut *mut u8,
    keep: bool,
) -> i32 {
    // SAFETY: `arg` is a NUL-terminated query, and `count`/`matches` are valid writable out-slots.
    unsafe {
        let word = CStr::from_ptr(arg.cast()).to_bytes();
        let mut pattern = Vec::new();
        crate::upcalls_l6_api::reovim_upcall_l6a_help_escape_subject(
            word.as_ptr(),
            word.len(),
            &raw mut pattern,
        );
        pattern.push(0);
        crate::text::reovim_text_strlcpy(io(), pattern.as_ptr(), IO_SIZE);
        *matches = ptr::null_mut();
        *count = 0;
        let flags = id(0) | if keep { id(1) } else { 0 };
        if retired::find_tags(io(), count, matches, flags, i32::MAX, ptr::null_mut()) == 1
            && *count > 0
        {
            let slice = core::slice::from_raw_parts_mut(*matches, *count as usize);
            let mut entries: Vec<(*mut u8, &[u8], &[u8])> = slice
                .iter()
                .map(|&p| {
                    let tag = CStr::from_ptr(p.cast()).to_bytes();
                    let key = CStr::from_ptr(p.add(tag.len() + 1).cast()).to_bytes();
                    (p, tag, key)
                })
                .collect();
            entries.sort_unstable_by(|a, b| help_tag_compare(a.1, a.2, b.1, b.2));
            for (slot, (p, _, _)) in slice.iter_mut().zip(entries.iter()) {
                *slot = *p;
            }
            let limit = usize::try_from(id(2)).unwrap_or(0);
            if slice.len() > limit {
                for &p in &slice[limit..] {
                    reovim_xfree(p.cast());
                }
                *count = limit as i32;
            }
        }
        1
    }
}
/// Extract the non-English two-letter `'helplang'` code when present.
fn parse_non_en_help_lang(lang: &[u8]) -> Option<[u8; 2]> {
    let first = lang.first().copied().unwrap_or(0);
    let second = lang.get(1).copied().unwrap_or(0);
    (first != 0 && (first != b'e' || second != b'n')).then_some([first, second])
}

/// # Safety
/// Match entries and helplang are terminated; Native sequential trimming order is retained.
pub unsafe extern "C" fn reovim_help_cleanup(count: i32, files: *mut *mut u8) {
    if count <= 0 || files.is_null() {
        return;
    }
    // SAFETY: `files` holds `count` mutable NUL-terminated strings and `helplang` is initialized.
    unsafe {
        let lang = CStr::from_ptr((*language()).cast()).to_bytes();
        let default_lang = parse_non_en_help_lang(lang);
        let raw_files = core::slice::from_raw_parts(files, count as usize);
        let entries: Vec<&[u8]> = raw_files
            .iter()
            .map(|&p| CStr::from_ptr(p.cast()).to_bytes())
            .collect();
        let new_lens = cleanup_help_tag_lengths(&entries, default_lang);
        for ((&p, orig), new_len) in raw_files.iter().zip(entries.iter()).zip(new_lens) {
            if new_len < orig.len() {
                core::slice::from_raw_parts_mut(p, orig.len())[new_len] = 0;
            }
        }
    }
}
/// Prepare the current buffer and window for displaying Vim help.
pub fn reovim_help_prepare_buffer() {
    use crate::value::window::host;
    let Some(mut cur_buf) = host::curbuf_live_mut() else {
        return;
    };
    cur_buf.write(buf::HELP, true);
    retired::reovim_help_native_set_option(id(3), c"help".as_ptr().cast(), id(6), 0);
    let keyword_bytes = b"!-~,^*,^|,^\",192-255";
    let needs_isk = cur_buf.read_cstr_bytes(buf::KEYWORD_OPTION) != keyword_bytes;
    if needs_isk {
        let keyword = c"!-~,^*,^|,^\",192-255".as_ptr().cast();
        retired::reovim_help_native_set_option(id(4), keyword, id(6), 0);
        let buf_ptr = cur_buf.as_ptr();
        // SAFETY: `buf_ptr` is the live `curbuf` on the editor main thread after setting `'iskeyword'`.
        unsafe {
            crate::options::reovim_check_buf_options(buf_ptr);
            crate::value::expression::text::reovim_buf_init_chartab(buf_ptr, false);
        }
    }
    retired::reovim_help_native_set_option(id(5), c"manual".as_ptr().cast(), id(6), 0);
    if let Some(mut cur_buf) = host::curbuf_live_mut() {
        cur_buf.write(buf::TABSTOP_VALUE, 8);
        cur_buf.write(buf::MODIFIABLE, 0);
        cur_buf.write(buf::BINARY, 0);
    }
    if let Some(mut cur_win) = host::curwin_live_mut() {
        cur_win.write(win::LIST, 0);
        cur_win.write(win::NUMBER, 0);
        cur_win.write(win::RELATIVENUMBER, 0);
        cur_win.write(win::SCROLLBIND, 0);
        cur_win.write(win::CURSORBIND, 0);
        cur_win.write(win::ARABIC, 0);
        cur_win.write(win::RIGHTLEFT, 0);
        cur_win.write(win::FOLDENABLE, 0);
        cur_win.write(win::DIFF, 0);
        cur_win.write(win::SPELL, 0);
    }
    crate::value::window::frame::direct::set_buflisted(0);
}
/// # Safety
/// API objects and errors returned by the Lua service are freed in original order.
pub extern "C-unwind" fn reovim_help_local_additions() {
    // SAFETY: Main-thread Lua help service initializes and frees `ApiError`/`Object` consistently.
    unsafe {
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let result = retired::help_lua(2, &mut error);
        if error.kind != -1 {
            crate::message::reovim_emsg_multiline(
                error.message,
                c"lua_error".as_ptr().cast(),
                6,
                true,
            );
        }
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(result);
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_clear_error(&mut error);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_helpclose(e: *mut Exarg) {
    let Some(help_win) = crate::value::window::host::windows_live_iter()
        .find(|w| w.buffer().is_some_and(LiveBuffer::is_help))
    else {
        return;
    };
    // SAFETY: `help_win` is a live `win_T` and `e` is a live `Exarg*` on the editor main thread.
    unsafe {
        crate::value::window::frame::direct::win_close(help_win.as_ptr(), false, (*e).forceit != 0);
    }
}
/// Split a `:help` command argument at `\n`, `\r`, or an unescaped `|` (returning the byte
/// offset of the trailing command if split, and NUL-terminating at the split point).
fn split_help_nextcmd(bytes: &mut [u8]) -> Option<usize> {
    let idx = bytes.iter().enumerate().position(|(i, &b)| {
        b == b'\n' || b == b'\r' || (b == b'|' && bytes.get(i + 1).is_some_and(|&n| n != b'|'))
    })?;
    bytes[idx] = 0;
    Some(idx + 1)
}

/// Trim trailing unescaped whitespace from a `:help` argument slice (preserving at least 1 byte
/// if non-empty, matching upstream `p > arg`).
fn trim_help_arg_trailing_whitespace(bytes: &mut [u8]) -> usize {
    let mut end = bytes.len();
    while end > 1 && white(bytes[end - 1]) && bytes[end - 2] != b'\\' {
        end -= 1;
        bytes[end] = 0;
    }
    end
}

/// Trim trailing unescaped whitespace from `arg` and split any `@<lang>` suffix in-place,
/// returning the byte offset of the two-letter language suffix inside `arg`.
fn trim_and_split_help_lang(arg: &mut [u8]) -> Option<usize> {
    let trimmed_len = trim_help_arg_trailing_whitespace(arg);
    let at = help_language_suffix_offset(&arg[..trimmed_len])?;
    arg[at] = 0;
    Some(at + 1)
}

/// Select the index of the first matching help tag, preferring `lang` when specified.
fn select_help_match_index(tags: &[&[u8]], lang: Option<&[u8]>) -> Option<usize> {
    if let Some(lang) = lang {
        tags.iter().position(|tag| help_tag_matches_lang(tag, lang))
    } else {
        (!tags.is_empty()).then_some(0)
    }
}

/// Compute `win_split` flags for opening the help window based on layout and `'splitbelow'`.
fn help_split_flags(
    base_flags: i32,
    mod_split: i32,
    cur_win_width: i32,
    columns: i32,
    split_below: bool,
    bot_flag: i32,
    top_flag: i32,
) -> i32 {
    if mod_split == 0 && cur_win_width != columns && cur_win_width < 80 {
        base_flags | if split_below { bot_flag } else { top_flag }
    } else {
        base_flags
    }
}

fn helpfile_exists_bytes(bytes: &[u8]) -> bool {
    // Upstream opens 'helpfile' (`os_fopen(p_hf, READBIN)`) and closes it again: a
    // directory passes, an unreadable or missing file does not.
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        std::fs::File::open(std::ffi::OsStr::from_bytes(bytes)).is_ok()
    }
    #[cfg(not(unix))]
    {
        core::str::from_utf8(bytes).is_ok_and(|s| std::fs::File::open(s).is_ok())
    }
}

/// # Safety
/// Borrowed arguments and tag allocations retain Native ownership across window callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_help(e: *mut Exarg) {
    use crate::value::window::host;
    // SAFETY: `e` is null or a live `Exarg*` on the editor main thread.
    unsafe {
        let old_key = *key_typed();
        let (mut arg, lang) = if e.is_null() {
            (c"".as_ptr().cast_mut().cast(), ptr::null_mut())
        } else {
            let arg_ptr = (*e).arg;
            let len = string_len(arg_ptr);
            let arg_slice = core::slice::from_raw_parts_mut(arg_ptr, len);
            let next_off = split_help_nextcmd(arg_slice);
            if let Some(off) = next_off {
                (*e).nextcmd = arg_ptr.add(off);
            }
            if (*e).skip != 0 {
                return;
            }
            let active_len = next_off.map_or(len, |off| off - 1);
            let lang = trim_and_split_help_lang(&mut arg_slice[..active_len])
                .map_or(ptr::null_mut(), |off| arg_ptr.add(off));
            (arg_ptr, lang)
        };
        let bang = !e.is_null() && (*e).forceit != 0 && *arg == 0;
        if *arg == 0 && !bang {
            arg = c"help.txt".as_ptr().cast_mut().cast();
        }
        let mut owned = ptr::null_mut();
        if bang {
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let result = retired::help_lua(0, &mut error);
            if error.kind == -1 && result.kind == 4 && result.data.string.size > 0 {
                owned = reovim_xstrdup(result.data.string.data);
                arg = owned;
            }
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(result);
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_clear_error(&mut error);
            if owned.is_null() {
                emit_help_error(HelpError::NoIdentifier);
                return;
            }
        }
        let mut count = 0;
        let mut matches = ptr::null_mut();
        let mut n = reovim_help_find_tags(
            arg,
            &mut count,
            &mut matches,
            !e.is_null() && (*e).forceit != 0,
        );
        let match_slice: &[*mut u8] = if n != 0 && count > 0 && !matches.is_null() {
            core::slice::from_raw_parts(matches, count as usize)
        } else {
            &[]
        };
        let match_tags: Vec<&[u8]> = match_slice
            .iter()
            .map(|&p| CStr::from_ptr(p.cast()).to_bytes())
            .collect();
        let lang_opt = (!lang.is_null()).then(|| CStr::from_ptr(lang.cast()).to_bytes());
        let Some(idx) = select_help_match_index(&match_tags, lang_opt) else {
            let subject = CStr::from_ptr(arg.cast()).to_bytes();
            if let Some(lang_bytes) = lang_opt {
                emit_help_error(HelpError::NoLangHelp {
                    lang: lang_bytes,
                    subject,
                });
            } else {
                emit_help_error(HelpError::NoHelp { subject });
            }
            if n != 0 {
                retired::FreeWild(count, matches);
            }
            reovim_xfree(owned.cast());
            return;
        };
        let tag = reovim_xstrdup(match_slice[idx]);
        retired::FreeWild(count, matches);
        let mut empty = 0;
        let mut alt = 0;
        let mut proceed = true;
        let in_help_win = host::curwin_live()
            .and_then(LiveWindow::buffer)
            .is_some_and(LiveBuffer::is_help);
        let tab_mod = *modifier_tab();
        if !in_help_win || tab_mod != 0 {
            let target = (tab_mod == 0)
                .then(|| {
                    host::windows_live_iter().find(|w| {
                        w.buffer().is_some_and(LiveBuffer::is_help)
                            && !w.is_hidden()
                            && w.is_focusable()
                    })
                })
                .flatten();
            if let Some(target_win) = target
                && target_win
                    .buffer()
                    .is_some_and(|b| b.read(buf::WINDOWS) > 0)
            {
                crate::command::ex_docmd_retired::win_enter(target_win.as_ptr(), true);
            } else {
                let hf_ptr = *helpfile();
                let helpfile_exists = !hf_ptr.is_null()
                    && helpfile_exists_bytes(CStr::from_ptr(hf_ptr.cast()).to_bytes());
                if !helpfile_exists {
                    let path = if hf_ptr.is_null() {
                        b"[NULL]".as_slice()
                    } else {
                        CStr::from_ptr(hf_ptr.cast()).to_bytes()
                    };
                    emit_help_error(HelpError::HelpfileNotFound { path });
                    proceed = false;
                } else {
                    n = help_split_flags(
                        id(7),
                        *modifier_split(),
                        host::curwin_live().map_or(0, LiveWindow::width),
                        host::columns_val(),
                        host::split_below_val(),
                        id(8),
                        id(9),
                    );
                    if retired::win_split(0, n) == 0 {
                        proceed = false;
                    } else {
                        let cur_h = host::curwin_live().map_or(0, LiveWindow::height);
                        if i64::from(cur_h) < *height() {
                            crate::value::window::control::reovim_win_setheight(*height() as i32);
                        }
                        alt = host::curbuf_live().map_or(0, LiveBuffer::number);
                        crate::command::file_edit::reovim_do_ecmd(
                            0,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            id(10),
                            id(11),
                            ptr::null_mut(),
                        );
                        if *modifier_flags() & id(12) == 0
                            && let Some(mut cur_win) = host::curwin_live_mut()
                        {
                            cur_win.write(win::ALT_FNUM, alt);
                        }
                        empty = host::curbuf_live().map_or(0, LiveBuffer::number);
                    }
                }
            }
        }
        if proceed {
            reovim_base::editor_globals::set_restart_edit(0);
            *key_typed() = old_key;
            retired::do_tag(tag, id(13), 1, 0, true);
            if empty != 0 && host::curbuf_live().is_some_and(|b| b.number() != empty) {
                let b = crate::value::window::frame::direct::buflist_findnr(empty);
                if LiveBuffer::from_raw(b).is_some_and(|lb| lb.read(buf::WINDOWS) == 0) {
                    crate::value::window::reovim_wipe_buffer(b, true);
                }
            }
            if alt != 0
                && host::curwin_live().is_some_and(|w| w.read(win::ALT_FNUM) == empty)
                && *modifier_flags() & id(12) == 0
                && let Some(mut cur_win) = host::curwin_live_mut()
            {
                cur_win.write(win::ALT_FNUM, alt);
            }
        }
        reovim_xfree(tag.cast());
        reovim_xfree(owned.cast());
    }
}
/// Pure Safe Rust mapping from a 2-byte help language code (`b"en"`, `b"ja"`, ...)
/// to its NUL-terminated `(tag_filename, doc_extension)` pair.
fn help_lang_tag_and_ext(lang: [u8; 2]) -> ([u8; 8], [u8; 5]) {
    if lang == *b"en" {
        (*b"tags\0\0\0\0", *b".txt\0")
    } else {
        (
            [b't', b'a', b'g', b's', b'-', lang[0], lang[1], 0],
            [b'.', lang[0], lang[1], b'x', 0],
        )
    }
}

/// Pure Safe Rust check for the `++t ` prefix on `:helptags`.
fn has_add_tags_flag(arg: &[u8]) -> bool {
    arg.len() >= 4 && arg[0] == b'+' && arg[1] == b'+' && arg[2] == b't' && white(arg[3])
}

/// Write `parts` sequentially into `out` with a trailing NUL, returning the total byte length
/// (excluding NUL) or `None` if `out` cannot hold all bytes plus the NUL terminator.
fn format_nul_terminated_path(out: &mut [u8], parts: &[&[u8]]) -> Option<usize> {
    let mut pos = 0usize;
    for part in parts {
        let next = pos.checked_add(part.len())?;
        if next >= out.len() {
            return None;
        }
        out[pos..next].copy_from_slice(part);
        pos = next;
    }
    if pos >= out.len() {
        return None;
    }
    out[pos] = 0;
    Some(pos)
}

/// Append `suffix` to an existing NUL-terminated string inside `buf`, returning the new byte length
/// (excluding NUL) or `None` if `buf` lacks a NUL terminator or capacity.
fn append_nul_terminated_suffix(buf: &mut [u8], suffix: &[u8]) -> Option<usize> {
    let cur_len = buf.iter().position(|&b| b == 0)?;
    let next = cur_len.checked_add(suffix.len())?;
    if next >= buf.len() {
        return None;
    }
    buf[cur_len..next].copy_from_slice(suffix);
    buf[next] = 0;
    Some(next)
}

/// Return the filename relative to a directory path of `dir_len` bytes.
fn relative_help_filename(file_path: &[u8], dir_len: usize) -> &[u8] {
    file_path.get(dir_len + 1..).unwrap_or(b"")
}

/// Process a single help file line for tag extraction while tracking `>` example blocks.
fn process_help_tag_line(
    line: &[u8],
    filename: &[u8],
    in_example: &mut bool,
    tag_entries: &mut Vec<Vec<u8>>,
) {
    if *in_example {
        if matches!(line.first().copied(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            return;
        }
        *in_example = false;
    }
    let (tags_found, effective_len) = extract_help_tags(line);
    for tag in tags_found {
        let mut entry = Vec::with_capacity(tag.len() + 1 + filename.len());
        entry.extend_from_slice(tag);
        entry.push(b'\t');
        entry.extend_from_slice(filename);
        tag_entries.push(entry);
    }
    if help_line_starts_example(&line[..effective_len]) {
        *in_example = true;
    }
}

/// Emit `E154: Duplicate tag` errors for consecutive entries sharing the same tag name.
fn report_duplicate_help_tags(dir: &[u8], tag_entries: &[Vec<u8>]) {
    let mut msg_buf = [0u8; PATH_SIZE];
    for pair in tag_entries.windows(2) {
        if let Some(tab) = duplicate_help_tag_tab_offset(&pair[0], &pair[1]) {
            format_duplicate_tag_slice(&mut msg_buf, &pair[1][..tab], dir, &pair[1][tab + 1..]);
            if let Ok(cstr) = CStr::from_bytes_until_nul(&msg_buf) {
                emit_help_error(HelpError::RawMsg(cstr));
            }
        }
    }
}

/// Parse optional `++t ` flag on `:helptags`, returning `(add_tags, target_offset)`.
fn parse_helptags_args(arg: &[u8]) -> (bool, usize) {
    if has_add_tags_flag(arg) {
        let rest_start = 3 + arg[3..]
            .iter()
            .position(|&b| !white(b))
            .unwrap_or(arg.len() - 3);
        (true, rest_start)
    } else {
        (false, 0)
    }
}

fn helptags_one(dir: &CStr, extension: &[u8], tagfile: &[u8], add: bool, ignore: bool) {
    let dir_bytes = dir.to_bytes();
    let dirlen = dir_bytes.len();
    // SAFETY: `dir` is NUL-terminated and all C wildcard/stdio calls run on the editor thread.
    unsafe {
        if format_nul_terminated_path(
            core::slice::from_raw_parts_mut(name(), PATH_SIZE),
            &[dir_bytes, b"/**/*", extension],
        )
        .is_none()
        {
            emit_help_error(HelpError::FilenameTooLong);
            return;
        }
        let mut patterns = [name()];
        let mut count = 0;
        let mut files = ptr::null_mut();
        let result =
            retired::gen_expand_wildcards(1, patterns.as_mut_ptr(), &mut count, &mut files, id(14));
        if result == 0 || count == 0 {
            if !*interrupted() {
                emit_help_error(HelpError::NoMatch {
                    pattern: CStr::from_ptr(name().cast()).to_bytes(),
                });
            }
            if result != 0 {
                retired::FreeWild(count, files);
            }
            return;
        }
        let _ = format_nul_terminated_path(
            core::slice::from_raw_parts_mut(name(), PATH_SIZE),
            &[dir_bytes],
        );
        if !retired::add_pathsep(name())
            || append_nul_terminated_suffix(
                core::slice::from_raw_parts_mut(name(), PATH_SIZE),
                tagfile,
            )
            .is_none()
        {
            emit_help_error(HelpError::FilenameTooLong);
            retired::FreeWild(count, files);
            return;
        }
        let tags = retired::os_fopen(name(), c"w".as_ptr().cast());
        if tags.is_null() {
            if !ignore {
                emit_help_error(HelpError::CannotOpenWrite {
                    path: CStr::from_ptr(name().cast()).to_bytes(),
                });
            }
            retired::FreeWild(count, files);
            return;
        }
        let mut tag_entries: Vec<Vec<u8>> = Vec::with_capacity(100);
        if add
            || retired::path_full_compare(
                c"$VIMRUNTIME/doc".as_ptr().cast::<u8>().cast_mut(),
                dir.as_ptr().cast_mut().cast(),
                false,
                true,
            ) == id(15)
        {
            tag_entries.push(format_help_tags_header(tagfile));
        }
        for &file in core::slice::from_raw_parts(files, count as usize) {
            if *interrupted() {
                break;
            }
            let input = retired::os_fopen(file, c"r".as_ptr().cast());
            if input.is_null() {
                emit_help_error(HelpError::UnableToOpenRead {
                    path: CStr::from_ptr(file.cast()).to_bytes(),
                });
                continue;
            }
            let file_bytes = CStr::from_ptr(file.cast()).to_bytes();
            let filename_bytes = relative_help_filename(file_bytes, dirlen);
            let mut in_example = false;
            while !retired::vim_fgets(io(), IO_SIZE as i32, input) && !*interrupted() {
                let line_bytes = CStr::from_ptr(io().cast()).to_bytes();
                process_help_tag_line(
                    line_bytes,
                    filename_bytes,
                    &mut in_example,
                    &mut tag_entries,
                );
                retired::line_breakcheck();
            }
            retired::fclose(input);
        }
        retired::FreeWild(count, files);
        if !*interrupted() && !tag_entries.is_empty() {
            tag_entries.sort();
            report_duplicate_help_tags(dir_bytes, &tag_entries);
            for entry in &tag_entries {
                let mut formatted = format_help_tag_output_line(entry);
                formatted.push(0);
                fprintf(tags, c"%s".as_ptr().cast(), formatted.as_ptr());
            }
        }
        retired::fclose(tags);
    }
}
fn extract_help_tags(line: &[u8]) -> (Vec<&[u8]>, usize) {
    let mut tags = Vec::new();
    let mut first_trunc = None;
    let mut start = line.iter().position(|&b| b == b'*');
    while let Some(s) = start {
        let end = line[s + 1..]
            .iter()
            .position(|&b| b == b'*')
            .map(|rel| s + 1 + rel);
        if let Some(e) = end
            && e > s + 1
        {
            let tag = &line[s + 1..e];
            let valid_chars = !tag.iter().any(|&b| matches!(b, b' ' | b'\t' | b'|'));
            let valid_before = s == 0 || white(line[s - 1]);
            let valid_after =
                e + 1 == line.len() || matches!(line[e + 1], b' ' | b'\t' | b'\n' | b'\r');
            if valid_chars && valid_before && valid_after {
                first_trunc.get_or_insert(e);
                tags.push(tag);
                start = line[e + 1..]
                    .iter()
                    .position(|&b| b == b'*')
                    .map(|rel| e + 1 + rel);
                continue;
            }
        }
        start = end;
    }
    (tags, first_trunc.unwrap_or(line.len()))
}

fn duplicate_help_tag_tab_offset(prev: &[u8], curr: &[u8]) -> Option<usize> {
    let tab = curr.iter().position(|&b| b == b'\t')?;
    (prev.get(..=tab) == Some(&curr[..=tab])).then_some(tab)
}

/// Collect unique two-letter language codes from a list of help file paths.
fn collect_help_langs<'a>(paths: impl IntoIterator<Item = &'a [u8]>) -> Vec<[u8; 2]> {
    let mut langs = Vec::new();
    for path in paths {
        if let Some(lang) = help_file_lang(path)
            && !langs.contains(&lang)
        {
            langs.push(lang);
        }
    }
    langs
}

fn helptags_directory(dir: &CStr, add: bool, ignore: bool) {
    let dir_bytes = dir.to_bytes();
    // SAFETY: `dir` is a NUL-terminated directory path; `files` is owned and freed by `FreeWild`.
    unsafe {
        if format_nul_terminated_path(
            core::slice::from_raw_parts_mut(name(), PATH_SIZE),
            &[dir_bytes],
        )
        .is_none()
            || !retired::add_pathsep(name())
            || append_nul_terminated_suffix(
                core::slice::from_raw_parts_mut(name(), PATH_SIZE),
                b"**",
            )
            .is_none()
        {
            emit_help_error(HelpError::FilenameTooLong);
            return;
        }
        let mut patterns = [name()];
        let mut count = 0;
        let mut files = ptr::null_mut();
        if retired::gen_expand_wildcards(1, patterns.as_mut_ptr(), &mut count, &mut files, id(14))
            == 0
            || count == 0
        {
            emit_help_error(HelpError::NoMatch {
                pattern: CStr::from_ptr(name().cast()).to_bytes(),
            });
            return;
        }
        let langs = collect_help_langs(
            core::slice::from_raw_parts(files, count as usize)
                .iter()
                .map(|&p| CStr::from_ptr(p.cast()).to_bytes()),
        );
        for lang in langs {
            let (tag_name, extension) = help_lang_tag_and_ext(lang);
            let tag_bytes =
                CStr::from_bytes_until_nul(&tag_name).map_or(&tag_name[..], CStr::to_bytes);
            let ext_bytes =
                CStr::from_bytes_until_nul(&extension).map_or(&extension[..], CStr::to_bytes);
            helptags_one(dir, ext_bytes, tag_bytes, add, ignore);
        }
        retired::FreeWild(count, files);
    }
}
/// # Safety
/// Cookie points to the add-help-tags boolean.
pub unsafe extern "C-unwind" fn reovim_helptags_callback(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    // SAFETY: `files` holds `count` NUL-terminated paths and `cookie` points to a `bool`.
    unsafe {
        let add = *cookie.cast::<bool>();
        for &file in core::slice::from_raw_parts(files, usize::try_from(count).unwrap_or(0)) {
            helptags_directory(CStr::from_ptr(file.cast()), add, true);
            if !all {
                return true;
            }
        }
        count > 0
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_helptags(e: *mut Exarg) {
    // SAFETY: `e` is a valid `Exarg` with a NUL-terminated `arg` pointer on the editor thread.
    unsafe {
        let arg = (*e).arg;
        let initial_bytes = CStr::from_ptr(arg.cast()).to_bytes();
        let (mut add, offset) = parse_helptags_args(initial_bytes);
        if add {
            (*e).arg = arg.add(offset);
        }
        let arg_bytes = &initial_bytes[offset..];
        if is_helptags_all(arg_bytes) {
            retired::do_in_path(
                *runtime(),
                c"".as_ptr().cast(),
                c"doc".as_ptr().cast(),
                id(16),
                reovim_helptags_callback,
                (&raw mut add).cast(),
            );
        } else {
            let dir = retired::help_expand_directory((*e).arg, id(17), id(18), id(19));
            if dir.is_null() || !crate::filesystem::os_isdir(dir) {
                emit_help_error(HelpError::NotADirectory { path: arg_bytes });
            } else {
                helptags_directory(CStr::from_ptr(dir.cast()), add, false);
            }
            reovim_xfree(dir.cast());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_language_suffix_detects_at_two_letters() {
        assert_eq!(help_language_suffix_offset(b"foo@en"), Some(3));
        assert_eq!(help_language_suffix_offset(b"@ja"), Some(0));
        assert_eq!(help_language_suffix_offset(b"foo@12"), None);
        assert_eq!(help_language_suffix_offset(b"foo@e"), None);
        assert_eq!(help_language_suffix_offset(b""), None);
    }

    #[test]
    fn help_heuristic_score_matches_neovim_rules() {
        assert_eq!(help_heuristic_score(b"", 3, false), 3);
        assert_eq!(help_heuristic_score(b"", 3, true), 5003);
        assert_eq!(help_heuristic_score(b"a", 0, false), 101);
        assert_eq!(help_heuristic_score(b":", 0, false), 1);
        // Mid-word match adds +10000 penalty.
        assert_eq!(help_heuristic_score(b"foobar", 3, false), 600 + 6 + 10003);
        // Leading '+' with len > 1 adds +100.
        assert_eq!(help_heuristic_score(b"+cmd", 1, false), 300 + 4 + 1 + 100);
        // Offset > 2 without mid-word match scales by 200.
        assert_eq!(
            help_heuristic_score(b"---foo", 3, true),
            300 + 6 + 600 + 5000
        );
    }

    #[test]
    fn format_duplicate_tag_formats_and_truncates_safely() {
        let mut buf = [0u8; 64];
        let n = format_duplicate_tag_slice(&mut buf, b"mytag", b"/doc", b"help.txt");
        assert_eq!(
            &buf[..n],
            b"E154: Duplicate tag \"mytag\" in file /doc/help.txt"
        );
        assert_eq!(buf[n], 0);

        let mut small = [0xFFu8; 10];
        let n2 = format_duplicate_tag_slice(&mut small, b"t", b"d", b"f");
        assert_eq!(n2, 9);
        assert_eq!(&small, b"E154: Dup\0");
    }

    #[test]
    fn help_tag_compare_orders_by_key_then_tag() {
        use core::cmp::Ordering;
        assert_eq!(help_tag_compare(b"z", b"001", b"a", b"002"), Ordering::Less);
        assert_eq!(help_tag_compare(b"a", b"001", b"b", b"001"), Ordering::Less);
        assert_eq!(
            help_tag_compare(b"a", b"001", b"a", b"001"),
            Ordering::Equal
        );
    }

    #[test]
    fn help_tag_matches_lang_checks_at_suffix_case_insensitively() {
        assert!(help_tag_matches_lang(b"foo@en", b"en"));
        assert!(help_tag_matches_lang(b"foo@JA", b"ja"));
        assert!(!help_tag_matches_lang(b"@en", b"en"));
        assert!(!help_tag_matches_lang(b"foo_en", b"en"));
        assert!(!help_tag_matches_lang(b"foo@fr", b"en"));
    }

    #[test]
    fn help_file_lang_extracts_txt_and_two_letter_x_extensions() {
        assert_eq!(help_file_lang(b"help.txt"), Some(*b"en"));
        assert_eq!(help_file_lang(b"HELP.TXT"), Some(*b"en"));
        assert_eq!(help_file_lang(b"intro.jaX"), Some(*b"ja"));
        assert_eq!(help_file_lang(b"a.frx"), Some(*b"fr"));
        assert_eq!(help_file_lang(b".txt"), None);
        assert_eq!(help_file_lang(b"foo.12x"), None);
        assert_eq!(help_file_lang(b"foo.md"), None);
    }

    #[test]
    fn is_helptags_all_matches_exact_all_only() {
        assert!(is_helptags_all(b"ALL"));
        assert!(!is_helptags_all(b"all"));
        assert!(!is_helptags_all(b"ALL "));
        assert!(!is_helptags_all(b""));
    }

    #[test]
    fn help_line_starts_example_detects_trailing_gt_markers() {
        assert!(help_line_starts_example(b">\n"));
        assert!(help_line_starts_example(b"example >\n"));
        assert!(help_line_starts_example(b"example >lua\n"));
        assert!(help_line_starts_example(b">vim9\n"));
        assert!(!help_line_starts_example(b"foo>\n"));
        assert!(!help_line_starts_example(b"example >"));
        assert!(!help_line_starts_example(b"\n"));
    }

    #[test]
    fn extract_help_tags_scans_valid_tags_and_preserves_truncation() {
        let (tags, len) = extract_help_tags(b"*foo*   *bar-baz*\n");
        assert_eq!(tags, vec![b"foo".as_slice(), b"bar-baz".as_slice()]);
        assert_eq!(len, 4);

        let (tags, len) = extract_help_tags(b"not*a*tag *has space* *has|bar* *ok*\n");
        assert_eq!(tags, vec![b"ok".as_slice()]);
        assert_eq!(len, 35);

        let (tags, len) = extract_help_tags(b"plain line >\n");
        assert!(tags.is_empty());
        assert_eq!(len, 13);
    }

    #[test]
    fn duplicate_help_tag_tab_offset_detects_matching_tag_prefix() {
        assert_eq!(
            duplicate_help_tag_tab_offset(b"foo\ta.txt", b"foo\tb.txt"),
            Some(3)
        );
        assert_eq!(
            duplicate_help_tag_tab_offset(b"foo\ta.txt", b"foobar\tb.txt"),
            None
        );
        assert_eq!(duplicate_help_tag_tab_offset(b"foo", b"foo"), None);
    }

    #[test]
    fn format_help_tags_header_and_output_line_escape_slashes_and_backslashes() {
        assert_eq!(format_help_tags_header(b"tags"), b"help-tags\ttags\t1\n");
        assert_eq!(
            format_help_tag_output_line(b"help-tags\ttags\t1\n"),
            b"help-tags\ttags\t1\n"
        );
        assert_eq!(
            format_help_tag_output_line(b"a/b\\c\tdoc.txt"),
            b"a/b\\c\tdoc.txt\t/*a\\/b\\\\c*\n"
        );
    }

    #[test]
    fn help_lang_tag_and_ext_and_add_flag_match_vim_rules() {
        assert_eq!(
            help_lang_tag_and_ext(*b"en"),
            (*b"tags\0\0\0\0", *b".txt\0")
        );
        assert_eq!(help_lang_tag_and_ext(*b"ja"), (*b"tags-ja\0", *b".jax\0"));
        assert!(has_add_tags_flag(b"++t doc"));
        assert!(has_add_tags_flag(b"++t\tdoc"));
        assert!(!has_add_tags_flag(b"++t"));
        assert!(!has_add_tags_flag(b"++tx"));
        assert!(!has_add_tags_flag(b"doc"));
    }

    #[test]
    fn cleanup_help_tag_lengths_strips_redundant_en_and_active_lang() {
        let en_only: &[&[u8]] = &[b"foo@en", b"bar@en", b"baz"];
        assert_eq!(cleanup_help_tag_lengths(en_only, None), vec![3, 3, 3]);

        // Keep `@en` when another language variant shares the same base.
        let mixed: &[&[u8]] = &[b"foo@en", b"foo@ja", b"bar@en"];
        assert_eq!(cleanup_help_tag_lengths(mixed, Some(*b"ja")), vec![6, 3, 3]);
    }

    #[test]
    fn split_and_trim_help_arg_handles_separators_and_escaped_whitespace() {
        let mut buf = *b"topic  |next";
        assert_eq!(split_help_nextcmd(&mut buf), Some(8));
        assert_eq!(&buf[..7], b"topic  ");
        assert_eq!(trim_help_arg_trailing_whitespace(&mut buf[..7]), 5);

        let mut escaped = *b"topic\\ ";
        assert_eq!(split_help_nextcmd(&mut escaped), None);
        assert_eq!(trim_help_arg_trailing_whitespace(&mut escaped), 7);

        let mut bar_bar = *b"a||b";
        assert_eq!(split_help_nextcmd(&mut bar_bar), None);
    }

    #[test]
    fn collect_help_langs_preserves_first_seen_order_and_dedups() {
        let paths: &[&[u8]] = &[b"a.txt", b"b.jax", b"c.txt", b"d.frx", b"e.md", b"f.jaX"];
        assert_eq!(
            collect_help_langs(paths.iter().copied()),
            vec![*b"en", *b"ja", *b"fr"]
        );
    }

    #[test]
    fn parse_non_en_help_lang_extracts_active_non_english_code() {
        assert_eq!(parse_non_en_help_lang(b""), None);
        assert_eq!(parse_non_en_help_lang(b"en"), None);
        assert_eq!(parse_non_en_help_lang(b"ja"), Some(*b"ja"));
        assert_eq!(parse_non_en_help_lang(b"fr"), Some(*b"fr"));
        assert_eq!(parse_non_en_help_lang(b"c"), Some([b'c', 0]));
    }

    #[test]
    fn trim_and_split_help_lang_trims_and_splits_suffix() {
        let mut with_lang = *b"topic@ja  ";
        assert_eq!(trim_and_split_help_lang(&mut with_lang), Some(6));
        assert_eq!(&with_lang[..5], b"topic");
        assert_eq!(with_lang[5], 0);
        assert_eq!(&with_lang[6..8], b"ja");

        let mut no_lang = *b"topic  ";
        assert_eq!(trim_and_split_help_lang(&mut no_lang), None);
        assert_eq!(&no_lang[..5], b"topic");

        let mut empty = *b"";
        assert_eq!(trim_and_split_help_lang(&mut empty), None);
    }

    #[test]
    fn select_help_match_index_prefers_requested_language() {
        let tags: &[&[u8]] = &[b"help@en", b"help@ja", b"help@fr"];
        assert_eq!(select_help_match_index(tags, None), Some(0));
        assert_eq!(select_help_match_index(tags, Some(b"ja")), Some(1));
        assert_eq!(select_help_match_index(tags, Some(b"de")), None);
        assert_eq!(select_help_match_index(&[], None), None);
    }

    #[test]
    fn help_split_flags_respects_width_and_splitbelow() {
        assert_eq!(help_split_flags(32, 0, 60, 120, true, 16, 8), 32 | 16);
        assert_eq!(help_split_flags(32, 0, 60, 120, false, 16, 8), 32 | 8);
        assert_eq!(help_split_flags(32, 0, 80, 120, true, 16, 8), 32);
        assert_eq!(help_split_flags(32, 0, 60, 60, true, 16, 8), 32);
        assert_eq!(help_split_flags(32, 1, 60, 120, true, 16, 8), 32);
    }

    #[test]
    fn format_and_append_nul_terminated_path_enforce_bounds() {
        let mut buf = [0xFFu8; 12];
        assert_eq!(
            format_nul_terminated_path(&mut buf, &[b"/doc", b"/**/*", b".txt"]),
            None
        );
        assert_eq!(
            format_nul_terminated_path(&mut buf, &[b"/doc", b"/", b"tags"]),
            Some(9)
        );
        assert_eq!(&buf[..10], b"/doc/tags\0");
        assert_eq!(append_nul_terminated_suffix(&mut buf, b"-ja"), None);

        let mut buf2 = [0u8; 16];
        assert_eq!(format_nul_terminated_path(&mut buf2, &[b"/doc/"]), Some(5));
        assert_eq!(
            append_nul_terminated_suffix(&mut buf2, b"tags-ja"),
            Some(12)
        );
        assert_eq!(&buf2[..13], b"/doc/tags-ja\0");
        assert_eq!(append_nul_terminated_suffix(&mut [1u8; 4], b"a"), None);
    }

    #[test]
    fn process_help_tag_line_extracts_tags_and_tracks_example_blocks() {
        let mut entries = Vec::new();
        let mut in_example = false;
        process_help_tag_line(
            b"*tag1* intro >\n",
            b"doc.txt",
            &mut in_example,
            &mut entries,
        );
        assert!(in_example);
        assert_eq!(entries, vec![b"tag1\tdoc.txt".to_vec()]);

        process_help_tag_line(
            b"  *not_a_tag*\n",
            b"doc.txt",
            &mut in_example,
            &mut entries,
        );
        assert!(in_example);
        assert_eq!(entries.len(), 1);

        process_help_tag_line(b"*tag2*\n", b"doc.txt", &mut in_example, &mut entries);
        assert!(!in_example);
        assert_eq!(
            entries,
            vec![b"tag1\tdoc.txt".to_vec(), b"tag2\tdoc.txt".to_vec()]
        );
    }

    #[test]
    fn relative_help_filename_and_parse_helptags_args_handle_edges() {
        assert_eq!(relative_help_filename(b"/doc/intro.txt", 4), b"intro.txt");
        assert_eq!(relative_help_filename(b"/doc", 4), b"");
        assert_eq!(parse_helptags_args(b"++t   doc"), (true, 6));
        assert_eq!(parse_helptags_args(b"++t\t "), (true, 5));
        assert_eq!(parse_helptags_args(b"ALL"), (false, 0));
    }
}
