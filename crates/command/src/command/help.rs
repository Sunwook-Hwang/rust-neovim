//! Help subjects, windows and translated tag generation.
pub mod retired;
use super::ranges::Exarg;
use crate::ffi::libc_ext::fprintf;
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    decoration::ApiError,
    garray::string_len,
};
use core::{ffi::c_void, ptr};
#[inline(always)]
fn ids() -> *const i32 {
    (&raw const self::retired::reovim_help_ids).cast()
}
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
    .wrapping_byte_add(8)
    .cast()
}
#[inline(always)]
fn modifier_split() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .wrapping_byte_add(4)
    .cast()
}
#[inline(always)]
fn modifier_flags() -> *const i32 {
    (crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>())
    .cast()
}
#[inline(always)]
fn split_below() -> *const i32 {
    crate::startup::globals_retired::p_sb
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
fn columns() -> *const i32 {
    crate::startup::globals_retired::Columns
        .get()
        .cast_const()
        .cast::<i32>()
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
fn help_error(kind: i32, a: *const u8, b: *const u8) {
    use crate::message::FormatArg;
    // SAFETY: Static format strings are NUL-terminated; `a`/`b` are valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                crate::message::reovim_emsg_multiline(a, c"lua_error".as_ptr().cast(), 6, true);
            }
            1 => {
                crate::message::emsg(c"E349: No identifier under cursor".as_ptr().cast());
            }
            2 => {
                crate::message::semsg_fmt(
                    c"E661: No '%s' help for %s".as_ptr().cast(),
                    &[FormatArg::Str(a), FormatArg::Str(b)],
                );
            }
            3 => {
                crate::message::semsg_fmt(
                    c"E149: No help for %s".as_ptr().cast(),
                    &[FormatArg::Str(b)],
                );
            }
            4 => {
                crate::message::smsg_fmt(
                    0,
                    c"Help file \"%s\" not found".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            5 => {
                crate::message::emsg(c"E856: Filename too long".as_ptr().cast());
            }
            6 => {
                crate::message::semsg_fmt(
                    c"E151: No match: %s".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            7 => {
                crate::message::semsg_fmt(
                    c"E152: Cannot open %s for writing".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            8 => {
                crate::message::semsg_fmt(
                    c"E153: Unable to open %s for reading".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            9 => {
                crate::message::emsg(a);
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E150: Not a directory: %s".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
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
fn is_help_buffer(b: reovim_state::typed_refs::LiveBuffer<'_>) -> bool {
    // SAFETY: `LiveBuffer` guarantees `b` is a live `buf_T*` on the editor main thread.
    unsafe { crate::storage::buffer::reovim_buffer_type(b.as_ptr(), 0) }
}
fn id(i: usize) -> i32 {
    self::retired::reovim_help_ids[i]
}
use super::ranges::cur_buffer as buffer;
use super::ranges::cur_window as window;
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
        let bytes = core::slice::from_raw_parts(arg, len);
        if let Some(at) = help_language_suffix_offset(bytes) {
            *arg.add(at) = 0;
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
        let bytes = core::slice::from_raw_parts(subject, string_len(subject));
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
        let a_tag_len = string_len(a_ptr);
        let b_tag_len = string_len(b_ptr);
        let a_key_ptr = a_ptr.add(a_tag_len + 1);
        let b_key_ptr = b_ptr.add(b_tag_len + 1);
        let a_tag = core::slice::from_raw_parts(a_ptr, a_tag_len);
        let b_tag = core::slice::from_raw_parts(b_ptr, b_tag_len);
        let a_key = core::slice::from_raw_parts(a_key_ptr, string_len(a_key_ptr));
        let b_key = core::slice::from_raw_parts(b_key_ptr, string_len(b_key_ptr));
        match help_tag_compare(a_tag, a_key, b_tag, b_key) {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }
    }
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
        // SAFETY: `arg` is the NUL-terminated `:help` argument the C caller passes.
        let word = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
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
            fn cmp_help_tag(a: &*mut u8, b: &*mut u8) -> core::cmp::Ordering {
                // SAFETY: `a` and `b` point to valid NUL-terminated tag entries in `*matches`.
                unsafe {
                    reovim_help_compare((a as *const *mut u8).cast(), (b as *const *mut u8).cast())
                        .cmp(&0)
                }
            }
            let slice = core::slice::from_raw_parts_mut(*matches, *count as usize);
            let cmp: fn(&*mut u8, &*mut u8) -> core::cmp::Ordering = cmp_help_tag;
            slice.sort_unstable_by(cmp);
            while *count > id(2) {
                *count -= 1;
                reovim_xfree((*(*matches).add(*count as usize)).cast());
            }
        }
        1
    }
}
/// # Safety
/// Match entries and helplang are terminated; Native sequential trimming order is retained.
pub unsafe extern "C" fn reovim_help_cleanup(count: i32, files: *mut *mut u8) {
    // SAFETY: `files` holds `count` mutable NUL-terminated strings and `helplang` is initialized.
    unsafe {
        let lang = *language();
        let default = if *lang != 0 && (*lang != b'e' || *lang.add(1) != b'n') {
            Some([b'@', *lang, *lang.add(1)])
        } else {
            None
        };
        for i in 0..count {
            let p = *files.add(i as usize);
            let len = string_len(p) as i32 - 3;
            if len <= 0 {
                continue;
            }
            let end = p.add(len as usize);
            if *end == b'@' && *end.add(1) == b'e' && *end.add(2) == b'n' && *end.add(3) == 0 {
                let mut found = false;
                for j in 0..count {
                    if j == i {
                        continue;
                    }
                    let other = *files.add(j as usize);
                    if string_len(other) == len as usize + 3
                        && (0..=len as usize).all(|k| *p.add(k) == *other.add(k))
                    {
                        found = true;
                        break;
                    }
                }
                if !found {
                    *end = 0;
                }
            }
        }
        if let Some(lang) = default {
            for i in 0..count {
                let p = *files.add(i as usize);
                let len = string_len(p) as i32 - 3;
                if len > 0
                    && (0..3).all(|k| *p.add(len as usize + k) == lang[k])
                    && *p.add(len as usize + 3) == 0
                {
                    *p.add(len as usize) = 0;
                }
            }
        }
    }
}
/// # Safety
/// Current option/buffer globals are refreshed after each option callback.
pub fn reovim_help_prepare_buffer() {
    // SAFETY: Main-thread `curbuf` and option APIs are initialized.
    unsafe {
        use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};
        let cur_buf = BufferRef::from_raw_unchecked(buffer());
        cur_buf.write(buf::HELP, true);
        retired::reovim_help_native_set_option(id(3), c"help".as_ptr().cast(), id(6), 0);
        let keyword = c"!-~,^*,^|,^\",192-255".as_ptr().cast();
        let current_isk =
            core::ffi::CStr::from_ptr(cur_buf.read(buf::KEYWORD_OPTION).cast()).to_bytes();
        if current_isk != b"!-~,^*,^|,^\",192-255" {
            retired::reovim_help_native_set_option(id(4), keyword, id(6), 0);
            crate::options::reovim_check_buf_options(buffer());
            crate::value::expression::text::reovim_buf_init_chartab(buffer(), false);
        }
        retired::reovim_help_native_set_option(id(5), c"manual".as_ptr().cast(), id(6), 0);
        let cur_buf = BufferRef::from_raw_unchecked(buffer());
        let cur_win = WindowRef::from_raw_unchecked(window());
        cur_buf.write(buf::TABSTOP_VALUE, 8);
        cur_win.write(win::LIST, 0);
        cur_buf.write(buf::MODIFIABLE, 0);
        cur_buf.write(buf::BINARY, 0);
        cur_win.write(win::NUMBER, 0);
        cur_win.write(win::RELATIVENUMBER, 0);
        cur_win.write(win::SCROLLBIND, 0);
        cur_win.write(win::CURSORBIND, 0);
        cur_win.write(win::ARABIC, 0);
        cur_win.write(win::RIGHTLEFT, 0);
        cur_win.write(win::FOLDENABLE, 0);
        cur_win.write(win::DIFF, 0);
        cur_win.write(win::SPELL, 0);
        crate::value::window::frame::direct::set_buflisted(0);
    }
}
/// Show a native port's error the way a Lua error from `vim._core.help` is shown.
fn native_error(message: &str) {
    let message = std::ffi::CString::new(message.replace('\0', " ")).unwrap_or_default();
    help_error(0, message.as_ptr().cast(), ptr::null());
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
            help_error(0, error.message, ptr::null());
        }
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(result);
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_clear_error(&mut error);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_helpclose(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` and window list on the editor main thread.
    unsafe {
        let mut w = *super::ranges::first_window();
        while !w.is_null() {
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
            if reovim_state::typed_refs::LiveBuffer::from_raw(
                win_ref.read(reovim_state::typed_refs::win::BUFFER),
            )
            .is_some_and(is_help_buffer)
            {
                crate::value::window::frame::direct::win_close(w, false, (*e).forceit != 0);
                return;
            }
            w = win_ref.read(reovim_state::typed_refs::win::NEXT);
        }
    }
}
/// # Safety
/// Borrowed arguments and tag allocations retain Native ownership across window callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_help(e: *mut Exarg) {
    // SAFETY: `e` is null or a live `Exarg*` on the editor main thread.
    unsafe {
        let old_key = *key_typed();
        let mut arg = if e.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            let mut p = (*e).arg;
            while *p != 0 {
                if *p == b'\n' || *p == b'\r' || (*p == b'|' && *p.add(1) != 0 && *p.add(1) != b'|')
                {
                    *p = 0;
                    (*e).nextcmd = p.add(1);
                    break;
                }
                p = p.add(1);
            }
            if (*e).skip != 0 {
                return;
            }
            (*e).arg
        };
        let len = string_len(arg);
        if len > 0 {
            let mut p = arg.add(len - 1);
            while p > arg && white(*p) && *p.sub(1) != b'\\' {
                *p = 0;
                p = p.sub(1);
            }
        }
        let lang = reovim_help_language(arg);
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
                help_error(1, ptr::null(), ptr::null());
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
        let mut i = 0;
        if n != 0 && !lang.is_null() {
            let lang_bytes = core::ffi::CStr::from_ptr(lang.cast()).to_bytes();
            while i < count {
                let p = *matches.add(i as usize);
                let tag_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                if help_tag_matches_lang(tag_bytes, lang_bytes) {
                    break;
                }
                i += 1;
            }
        }
        if i >= count || n == 0 {
            help_error(if lang.is_null() { 3 } else { 2 }, lang, arg);
            if n != 0 {
                retired::FreeWild(count, matches);
            }
            reovim_xfree(owned.cast());
            return;
        }
        let tag = reovim_xstrdup(*matches.add(i as usize));
        retired::FreeWild(count, matches);
        let mut empty = 0;
        let mut alt = 0;
        let mut proceed = true;
        if !reovim_state::typed_refs::LiveBuffer::from_raw(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                .read(reovim_state::typed_refs::win::BUFFER),
        )
        .is_some_and(is_help_buffer)
            || *modifier_tab() != 0
        {
            let mut target = ptr::null_mut();
            if *modifier_tab() == 0 {
                let mut w = *super::ranges::first_window();
                while !w.is_null() {
                    let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
                    if reovim_state::typed_refs::LiveBuffer::from_raw(
                        win_ref.read(reovim_state::typed_refs::win::BUFFER),
                    )
                    .is_some_and(is_help_buffer)
                        && !win_ref.read(reovim_state::typed_refs::win::HIDE)
                        && win_ref.read(reovim_state::typed_refs::win::FOCUSABLE)
                    {
                        target = w;
                        break;
                    }
                    w = win_ref.read(reovim_state::typed_refs::win::NEXT);
                }
            }
            if !target.is_null()
                && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                        .read(reovim_state::typed_refs::win::BUFFER),
                )
                .read(reovim_state::typed_refs::buf::WINDOWS)
                    > 0
            {
                crate::command::ex_docmd_retired::win_enter(target, true);
            } else {
                // Upstream opens 'helpfile' (`os_fopen(p_hf, READBIN)`) and closes it again: a
                // directory passes, an unreadable or missing file does not.
                let helpfile_exists = !(*helpfile()).is_null() && {
                    let bytes = core::ffi::CStr::from_ptr((*helpfile()).cast()).to_bytes();
                    #[cfg(unix)]
                    let opened = {
                        use std::os::unix::ffi::OsStrExt as _;
                        std::fs::File::open(std::ffi::OsStr::from_bytes(bytes)).is_ok()
                    };
                    #[cfg(not(unix))]
                    let opened =
                        core::str::from_utf8(bytes).is_ok_and(|s| std::fs::File::open(s).is_ok());
                    opened
                };
                if !helpfile_exists {
                    help_error(4, *helpfile(), ptr::null());
                    proceed = false;
                } else {
                    n = id(7);
                    let cur_w = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                        .read(reovim_state::typed_refs::win::WIDTH);
                    if *modifier_split() == 0 && cur_w != *columns() && cur_w < 80 {
                        n |= if *split_below() != 0 { id(8) } else { id(9) };
                    }
                    if retired::win_split(0, n) == 0 {
                        proceed = false;
                    } else {
                        if i64::from(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                                .read(reovim_state::typed_refs::win::HEIGHT),
                        ) < *height()
                        {
                            crate::value::window::control::reovim_win_setheight(*height() as i32);
                        }
                        alt = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
                            .read(reovim_state::typed_refs::buf::NUMBER);
                        crate::command::file_edit::reovim_do_ecmd(
                            0,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            id(10),
                            id(11),
                            ptr::null_mut(),
                        );
                        if *modifier_flags() & id(12) == 0 {
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                                .write(reovim_state::typed_refs::win::ALT_FNUM, alt);
                        }
                        empty = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
                            .read(reovim_state::typed_refs::buf::NUMBER);
                    }
                }
            }
        }
        if proceed {
            reovim_base::editor_globals::set_restart_edit(0);
            *key_typed() = old_key;
            retired::do_tag(tag, id(13), 1, 0, true);
            if empty != 0
                && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
                    .read(reovim_state::typed_refs::buf::NUMBER)
                    != empty
            {
                let b = crate::value::window::frame::direct::buflist_findnr(empty);
                if !b.is_null()
                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                        .read(reovim_state::typed_refs::buf::WINDOWS)
                        == 0
                {
                    crate::value::window::reovim_wipe_buffer(b, true);
                }
            }
            if alt != 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                    .read(reovim_state::typed_refs::win::ALT_FNUM)
                    == empty
                && *modifier_flags() & id(12) == 0
            {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                    .write(reovim_state::typed_refs::win::ALT_FNUM, alt);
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

/// # Safety
/// Directory paths, wildcard arrays and streams follow Native tag generation ownership.
pub unsafe extern "C-unwind" fn reovim_helptags_one(
    dir: *mut u8,
    extension: *const u8,
    tagfile: *const u8,
    add: bool,
    ignore: bool,
) {
    // SAFETY: `dir`, `extension`, and `tagfile` are NUL-terminated C strings on the editor thread.
    unsafe {
        let dirlen = crate::text::reovim_text_strlcpy(name(), dir, PATH_SIZE);
        if dirlen >= PATH_SIZE
            || crate::text::reovim_text_strlcat(name(), c"/**/*".as_ptr().cast(), PATH_SIZE)
                >= PATH_SIZE
            || crate::text::reovim_text_strlcat(name(), extension, PATH_SIZE) >= PATH_SIZE
        {
            help_error(5, ptr::null(), ptr::null());
            return;
        }
        let mut patterns = [name()];
        let mut count = 0;
        let mut files = ptr::null_mut();
        let result =
            retired::gen_expand_wildcards(1, patterns.as_mut_ptr(), &mut count, &mut files, id(14));
        if result == 0 || count == 0 {
            if !*interrupted() {
                help_error(6, name(), ptr::null());
            }
            if result != 0 {
                retired::FreeWild(count, files);
            }
            return;
        }
        ptr::copy_nonoverlapping(dir, name(), dirlen + 1);
        if !retired::add_pathsep(name())
            || crate::text::reovim_text_strlcat(name(), tagfile, PATH_SIZE) >= PATH_SIZE
        {
            help_error(5, ptr::null(), ptr::null());
            return;
        }
        let tags = retired::os_fopen(name(), c"w".as_ptr().cast());
        if tags.is_null() {
            if !ignore {
                help_error(7, name(), ptr::null());
            }
            retired::FreeWild(count, files);
            return;
        }
        let mut tag_entries: Vec<Vec<u8>> = Vec::with_capacity(100);
        if add
            || retired::path_full_compare(
                c"$VIMRUNTIME/doc".as_ptr().cast::<u8>().cast_mut(),
                dir,
                false,
                true,
            ) == id(15)
        {
            let tagfile_bytes = core::ffi::CStr::from_ptr(tagfile.cast()).to_bytes();
            tag_entries.push(format_help_tags_header(tagfile_bytes));
        }
        for index in 0..count {
            if *interrupted() {
                break;
            }
            let file = *files.add(index as usize);
            let input = retired::os_fopen(file, c"r".as_ptr().cast());
            if input.is_null() {
                help_error(8, file, ptr::null());
                continue;
            }
            let filename = file.add(dirlen + 1);
            let mut example = false;
            while !retired::vim_fgets(io(), IO_SIZE as i32, input) && !*interrupted() {
                if example {
                    if matches!(*io(), b' ' | b'\t' | b'\n' | b'\r') {
                        continue;
                    }
                    example = false;
                }
                let line_bytes = core::slice::from_raw_parts(io(), string_len(io()));
                let filename_bytes = core::ffi::CStr::from_ptr(filename.cast()).to_bytes();
                let (tags_found, effective_len) = extract_help_tags(line_bytes);
                for tag in tags_found {
                    let mut entry = Vec::with_capacity(tag.len() + 1 + filename_bytes.len());
                    entry.extend_from_slice(tag);
                    entry.push(b'\t');
                    entry.extend_from_slice(filename_bytes);
                    tag_entries.push(entry);
                }
                if help_line_starts_example(&line_bytes[..effective_len]) {
                    example = true;
                }
                retired::line_breakcheck();
            }
            retired::fclose(input);
        }
        retired::FreeWild(count, files);
        if !*interrupted() && !tag_entries.is_empty() {
            tag_entries.sort();
            let dir_bytes = core::ffi::CStr::from_ptr(dir.cast()).to_bytes();
            for pair in tag_entries.windows(2) {
                if let Some(tab) = duplicate_help_tag_tab_offset(&pair[0], &pair[1]) {
                    let dst = core::slice::from_raw_parts_mut(name(), PATH_SIZE);
                    format_duplicate_tag_slice(
                        dst,
                        &pair[1][..tab],
                        dir_bytes,
                        &pair[1][tab + 1..],
                    );
                    help_error(9, name(), ptr::null());
                }
            }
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

/// # Safety
/// Wildcard expansion and language array allocations remain owned until all tags are generated.
pub unsafe extern "C-unwind" fn reovim_helptags_directory(dir: *mut u8, add: bool, ignore: bool) {
    // SAFETY: `dir` is a NUL-terminated directory path; `files` is owned and freed by `FreeWild`.
    unsafe {
        crate::text::reovim_text_strlcpy(name(), dir, PATH_SIZE);
        if !retired::add_pathsep(name())
            || crate::text::reovim_text_strlcat(name(), c"**".as_ptr().cast(), PATH_SIZE)
                >= PATH_SIZE
        {
            help_error(5, ptr::null(), ptr::null());
            return;
        }
        let mut patterns = [name()];
        let mut count = 0;
        let mut files = ptr::null_mut();
        if retired::gen_expand_wildcards(1, patterns.as_mut_ptr(), &mut count, &mut files, id(14))
            == 0
            || count == 0
        {
            help_error(6, name(), ptr::null());
            return;
        }
        let mut langs: Vec<[u8; 2]> = Vec::new();
        for i in 0..count {
            let p = *files.add(i as usize);
            let path_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
            let Some(lang) = help_file_lang(path_bytes) else {
                continue;
            };
            if !langs.contains(&lang) {
                langs.push(lang);
            }
        }
        for lang in langs {
            let (tag_name, extension) = help_lang_tag_and_ext(lang);
            reovim_helptags_one(dir, extension.as_ptr(), tag_name.as_ptr(), add, ignore);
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
        for i in 0..count {
            reovim_helptags_directory(*files.add(i as usize), *cookie.cast::<bool>(), true);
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
        let mut add = false;
        let arg = (*e).arg;
        let initial_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        if has_add_tags_flag(initial_bytes) {
            add = true;
            (*e).arg = crate::text::reovim_text_skipwhite(arg.add(3));
        }
        let arg_bytes = core::ffi::CStr::from_ptr((*e).arg.cast()).to_bytes();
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
                help_error(10, (*e).arg, ptr::null());
            } else {
                reovim_helptags_directory(dir, add, false);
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
}
