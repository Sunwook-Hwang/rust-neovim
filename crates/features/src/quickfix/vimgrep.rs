//! Internal grep keeps file loading, matching, list invalidation and jump ownership connected.
use super::{
    ListHandle, Stack, buffer, command, dummy, flow, intake, jump, render::skip_blanks, retired,
    window_state,
};
use crate::{
    autocmd::{context, dispatch},
    ex_command::ExCommand,
    fold,
    regex::{self, MultiMatch},
    search::{
        ahead::{Ahead, Follow},
        patterns::state,
    },
    storage::memline,
    value::{abi_types::AutoCommandSave, window},
};
use core::ffi::CStr;
use reovim_base::{arena::WindowId, buffer_store::BufferNumber, found_names::FoundNames};
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, buf};
use std::ffi::CString;

const CMD_VIMGREP: i32 = 510;
const CMD_LVIMGREP: i32 = 267;
const CMD_VIMGREPADD: i32 = 511;
const CMD_LVIMGREPADD: i32 = 268;
const CMD_GREP: i32 = 172;
const CMD_LGREP: i32 = 239;
const CMD_GREPADD: i32 = 173;
const CMD_LGREPADD: i32 = 240;

const VGR_FUZZY: i32 = 4;
const VGR_GLOBAL: i32 = 1;
const VGR_NOJUMP: i32 = 2;
const CMOD_HIDE: i32 = 32;
const ML_ALL: i32 = 16;
const RE_MAGIC: i32 = 1;
const EVENT_FILETYPE: i32 = 58;

/// Returns the QuickFixCmdPre/Post autocmd pattern name for a vimgrep/grep command index.
#[inline]
fn vimgrep_autocmd_name(cmdidx: i32) -> Option<&'static CStr> {
    match cmdidx {
        CMD_VIMGREP => Some(c"vimgrep"),
        CMD_LVIMGREP => Some(c"lvimgrep"),
        CMD_VIMGREPADD => Some(c"vimgrepadd"),
        CMD_LVIMGREPADD => Some(c"lvimgrepadd"),
        CMD_GREP => Some(c"grep"),
        CMD_LGREP => Some(c"lgrep"),
        CMD_GREPADD => Some(c"grepadd"),
        CMD_LGREPADD => Some(c"lgrepadd"),
        _ => None,
    }
}

/// Returns true for `:vimgrepadd`, `:lvimgrepadd`, `:grepadd`, and `:lgrepadd`.
#[inline]
const fn is_add_command(cmdidx: i32) -> bool {
    matches!(
        cmdidx,
        CMD_VIMGREPADD | CMD_LVIMGREPADD | CMD_GREPADD | CMD_LGREPADD
    )
}

/// Formats `prefix + value + suffix` capped to 1024 bytes (`IOSIZE - 1`) as an owned `CString`.
fn format_capped_cstr(prefix: &[u8], value: &[u8], suffix: &[u8]) -> CString {
    const MAX_MSG_BYTES: usize = 1024;
    let total = (prefix.len() + value.len() + suffix.len()).min(MAX_MSG_BYTES);
    let mut out = Vec::with_capacity(total);
    for part in [prefix, value, suffix] {
        let remaining = MAX_MSG_BYTES.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        let nul_end = part.iter().position(|&b| b == 0).unwrap_or(part.len());
        out.extend_from_slice(&part[..nul_end.min(remaining)]);
    }
    CString::new(out).unwrap_or_default()
}

enum VimgrepError<'a> {
    NoPreviousRegex,
    InvalidPattern,
    MissingFilename,
    NoMatch,
    LocationListChanged,
    CannotOpenFile(&'a [u8]),
    NoMatchPattern(&'a [u8]),
}

impl VimgrepError<'_> {
    fn emit(self) {
        match self {
            Self::NoPreviousRegex => {
                crate::message::emsg_cstr(c"E35: No previous regular expression");
            }
            Self::InvalidPattern => {
                crate::message::emsg_cstr(c"E682: Invalid search pattern or delimiter");
            }
            Self::MissingFilename => {
                crate::message::emsg_cstr(c"E683: File name missing or invalid pattern");
            }
            Self::NoMatch => {
                crate::message::emsg_cstr(c"E479: No match");
            }
            Self::LocationListChanged => {
                crate::message::emsg_cstr(c"E926: Current location list was changed");
            }
            Self::CannotOpenFile(value) => {
                let msg = format_capped_cstr(b"Cannot open file \"", value, b"\"");
                crate::message::msg_cstr(&msg, 0);
            }
            Self::NoMatchPattern(value) => {
                let msg = format_capped_cstr(b"E480: No match: ", value, b"");
                crate::message::emsg_cstr(&msg);
            }
        }
    }
}

struct MatchSpan {
    lnum: i32,
    end_lnum: i32,
    col: i32,
    end_col: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DummyDisposition {
    Wipe,
    Unload,
    Keep,
}

fn dummy_disposition(
    duplicate: bool,
    hide_cmdmod: bool,
    buf_hidden_first_byte: u8,
    found: bool,
    is_first: bool,
    no_jump: bool,
    has_swap_collision: bool,
) -> DummyDisposition {
    if duplicate {
        return DummyDisposition::Wipe;
    }
    let hidden_allows_keep = hide_cmdmod && !matches!(buf_hidden_first_byte, b'u' | b'w' | b'd');
    if hidden_allows_keep {
        return DummyDisposition::Keep;
    }
    if !found {
        DummyDisposition::Wipe
    } else if !is_first || no_jump || has_swap_collision {
        DummyDisposition::Unload
    } else {
        DummyDisposition::Keep
    }
}

struct Arguments {
    maximum: i32,
    pattern: CString,
    flags: i32,
    names: FoundNames,
    matched: MultiMatch,
    title: Vec<u8>,
}

impl Arguments {
    fn new() -> Self {
        Self {
            maximum: 0,
            pattern: CString::default(),
            flags: 0,
            names: FoundNames::default(),
            matched: MultiMatch::new(None, 0),
            title: Vec::new(),
        }
    }

    #[inline]
    fn title_cstr(&self) -> Option<&CStr> {
        CStr::from_bytes_until_nul(&self.title).ok()
    }

    #[inline]
    const fn no_jump(&self) -> bool {
        self.flags & VGR_NOJUMP != 0
    }
}

/// Compiles `pattern`; an empty one is the last used one.
fn initialize(m: &mut MultiMatch, pattern: &CStr) {
    m.prog = None;
    m.maxcol = 0;
    let last;
    let pattern = if pattern.is_empty() {
        last = state::last_used_pattern();
        let Some(last) = &last else {
            VimgrepError::NoPreviousRegex.emit();
            return;
        };
        last.as_cstr()
    } else {
        pattern
    };
    m.prog = regex::Program::compile(pattern, RE_MAGIC);
    m.ic = i32::from(reovim_base::option_values::IGNORECASE.get());
}

fn display(name: &core::ffi::CStr) {
    crate::message::reovim_msg_start();
    let short = crate::message::msg_strtrunc_cstr(name, true);
    let shown = short
        .as_deref()
        .and_then(|s| core::ffi::CStr::from_bytes_until_nul(s).ok());
    crate::message::msg_outtrans_bytes(shown.unwrap_or(name).to_bytes(), 0, false);
    crate::message::reovim_msg_clr_eos();
    reovim_base::editor_globals::set_msg_didout(false);
    reovim_base::editor_globals::set_msg_nowait(true);
    reovim_base::editor_globals::set_msg_col(0);
    crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
}

/// Loads the file into a dummy buffer without FileType autocommands and modelines.
fn load(name: &CStr, start: &CStr, now: &mut [u8]) -> Option<BufferNumber> {
    let saved = dispatch::reovim_autocmd_disable_event(c",Filetype");
    let modelines = reovim_base::option_values::MODELINES.get();
    reovim_base::option_values::MODELINES.set(0);
    let b = dummy::load(name, start, now);
    reovim_base::option_values::MODELINES.set(modelines);
    dispatch::reovim_autocmd_restore_event(&saved);
    b
}

/// Whether the list `id` is still there; makes it the current one, or a new quickfix list when an
/// autocommand has freed it.
fn valid(window: Option<WindowId>, s: &Stack, id: u32, title: Option<&CStr>) -> bool {
    if window_state::reovim_qf_valid_id(window, id) {
        return s.restore(id);
    }
    if window.is_some() {
        VimgrepError::LocationListChanged.emit();
        return false;
    }
    s.new_list(title);
    true
}

/// A copy of line `line`: the autocommands of a new buffer can change it.
fn line_text(b: LiveBuffer<'_>, line: i32) -> CString {
    memline::with_buf_line(b, line, |text| CString::new(text).unwrap_or_default())
}

fn record_match_entry(
    list: &ListHandle,
    name: &CStr,
    buf_nr: i32,
    text: CString,
    span: MatchSpan,
    maximum: &mut i32,
    found: &mut bool,
) {
    let new = flow::NewEntry {
        buffer: buf_nr,
        name: Some(name),
        text: text.into(),
        line: span.lnum,
        end_line: span.end_lnum,
        column: span.col,
        end_column: span.end_col,
        valid: true,
        ..flow::NewEntry::default()
    };
    flow::reovim_qf_add_entry(list, new);
    *found = true;
    *maximum -= 1;
}

#[allow(clippy::too_many_arguments)]
fn match_line_regex(
    list: &ListHandle,
    name: &CStr,
    b: LiveBuffer<'_>,
    m: &mut MultiMatch,
    ahead: &mut Ahead,
    line: i32,
    maximum: &mut i32,
    duplicate: bool,
    flags: i32,
    found: &mut bool,
) {
    let win = window::host::curwin_live();
    let buf_nr = if duplicate { 0 } else { b.number() };
    let mut col = 0i32;
    let mut find = |m: &mut MultiMatch, col| {
        let place = regex::Place {
            win,
            buf: b,
            line,
            col,
        };
        ahead.find(m, place, None).lines
    };
    while find(m, col) > 0 {
        let text = line_text(b, m.start[0].line.wrapping_add(line));
        let start = m.start[0];
        let end = m.end[0];
        record_match_entry(
            list,
            name,
            buf_nr,
            text,
            MatchSpan {
                lnum: start.line.wrapping_add(line),
                end_lnum: end.line.wrapping_add(line),
                col: start.col.wrapping_add(1),
                end_col: end.col.wrapping_add(1),
            },
            maximum,
            found,
        );
        if *maximum == 0 {
            break;
        }
        if flags & VGR_GLOBAL == 0 || m.end[0].line > 0 {
            break;
        }
        let end_col = m.end[0].col;
        col = end_col.wrapping_add(i32::from(col == end_col));
        if col > memline::buf_line_len(b, line) {
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn matches(
    list: &ListHandle,
    name: &CStr,
    b: &mut LiveBufferMut<'_>,
    pattern: &CStr,
    m: &mut MultiMatch,
    maximum: &mut i32,
    duplicate: bool,
    flags: i32,
) -> bool {
    let pat_bytes = pattern.to_bytes();
    let pat_len = pat_bytes.len().min(1024);
    let mut found = false;
    let total_lines = b.as_ref().line_count();
    let buf_nr = if duplicate { 0 } else { b.as_ref().number() };
    {
        if flags & VGR_FUZZY == 0
            && total_lines >= 1024
            && *maximum > 0
            && m.prog.is_some()
            && !m.is_multiline()
            && let Some(sp) =
                crate::storage::parallel_search::parse_simple_pattern(pat_bytes, m.ic != 0)
        {
            match crate::storage::parallel_search::scan_matching_lines(b, 1, total_lines, sp, None)
            {
                crate::storage::parallel_search::ScanOutcome::Done(hits) => {
                    for hit in hits {
                        if *maximum <= 0 || reovim_base::editor_globals::got_int() {
                            break;
                        }
                        match_line_regex(
                            list,
                            name,
                            b.as_ref(),
                            m,
                            &mut Ahead::off(),
                            hit.lnum,
                            maximum,
                            duplicate,
                            flags,
                            &mut found,
                        );
                    }
                    return found;
                }
                crate::storage::parallel_search::ScanOutcome::Interrupted => {
                    return found;
                }
                crate::storage::parallel_search::ScanOutcome::Fallback => {}
            }
        }
        let follow = if flags & VGR_GLOBAL == 0 {
            Follow::First
        } else {
            Follow::Vimgrep
        };
        let mut ahead = Ahead::new(total_lines, 1, follow);
        let mut line = 1i32;
        while line <= total_lines && *maximum > 0 {
            if flags & VGR_FUZZY == 0 {
                match_line_regex(
                    list,
                    name,
                    b.as_ref(),
                    m,
                    &mut ahead,
                    line,
                    maximum,
                    duplicate,
                    flags,
                    &mut found,
                );
            } else {
                let mut col = 0i32;
                let len = memline::buf_line_len(b.as_ref(), line);
                let mut positions = [0u32; 1024];
                while memline::with_buf_line(b.as_ref(), line, |text| {
                    crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_words(
                        &text[col as usize..],
                        pat_bytes,
                        &mut positions,
                    )
                }) {
                    record_match_entry(
                        list,
                        name,
                        buf_nr,
                        line_text(b.as_ref(), line),
                        MatchSpan {
                            lnum: line,
                            end_lnum: 0,
                            col: (positions[0] as i32).wrapping_add(col).wrapping_add(1),
                            end_col: 0,
                        },
                        maximum,
                        &mut found,
                    );
                    if *maximum == 0 || flags & VGR_GLOBAL == 0 {
                        break;
                    }
                    col = (positions[pat_len.saturating_sub(1)] as i32)
                        .wrapping_add(col)
                        .wrapping_add(1);
                    if col > len {
                        break;
                    }
                }
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
            if reovim_base::editor_globals::got_int() {
                break;
            }
            line = line.wrapping_add(1);
        }
    }
    found
}

/// Jumps to the first match. When that is in the buffer that was loaded `first`, the window goes to
/// the directory `dir` that its autocommands had gone to.
fn jump_match(
    s: &Stack,
    force: i32,
    redraw: &mut bool,
    first: Option<BufferNumber>,
    dir: Option<&CStr>,
) {
    let before = BufferNumber::of_opt(window::host::curbuf_live());
    jump::reovim_qf_jump(s, 0, 0, force);
    let after = BufferNumber::of_opt(window::host::curbuf_live());
    // If the autocommands of the jump changed the buffer, it has been redrawn.
    if before != after {
        *redraw = false;
    }
    if first == Some(after)
        && let Some(dir) = dir
    {
        dummy::change_directory(dir, true);
    }
}

fn arguments(e: &ExCommand<'_>, a: &mut Arguments) -> bool {
    a.maximum = if e.addr_count > 0 { e.line2 } else { i32::MAX };
    a.title = command::title_of(e.line()).into_bytes_with_nul();
    let text = e.arg_cstr();
    let Some(found) = crate::upcalls_l4_eval::reovim_upcall_l4e_vimgrep_pattern(text, true) else {
        VimgrepError::InvalidPattern.emit();
        return false;
    };
    a.pattern = CString::new(&text.to_bytes()[found.start..found.end]).unwrap_or_default();
    a.flags |= found.flags;
    initialize(&mut a.matched, &a.pattern);
    if a.matched.prog.is_none() {
        return false;
    }
    let names = &text[found.next..];
    let names = &names[names.count_bytes() - skip_blanks(names.to_bytes()).len()..];
    if names.is_empty() {
        VimgrepError::MissingFilename.emit();
        return false;
    }
    a.names = retired::get_arglist_exp(names, true).unwrap_or_default();
    if a.names.is_empty() {
        VimgrepError::NoMatch.emit();
        return false;
    }
    true
}

/// The first of the buffers that were loaded for a match, and the directory that its autocommands
/// had gone to, when that is another one.
#[derive(Default)]
struct FirstMatch {
    buffer: Option<BufferNumber>,
    directory: Option<CString>,
}

/// Looks for the pattern in each file. False when the list is gone.
fn files(
    window: Option<WindowId>,
    s: &Stack,
    a: &mut Arguments,
    redraw: &mut bool,
    first: &mut FirstMatch,
) -> bool {
    let mut duplicate = false;
    let mut start = vec![0u8; 4096];
    let mut now = vec![0u8; 4096];
    let mut seconds = 0i64;
    let mut id = s.current_id();
    dummy::current_directory(&mut start);
    let start = CStr::from_bytes_until_nul(&start).unwrap_or_default();
    for name in a.names.names() {
        if reovim_base::editor_globals::got_int() || a.maximum <= 0 {
            break;
        }
        let fname = super::try_shorten_fname(name);
        let now_time = crate::os_time::reovim_os_time() as i64;
        if now_time > seconds {
            seconds = now_time;
            display(fname);
        }
        let known = window::buflist_findname_exp(Some(name));
        let using_dummy = known.is_none_or(|buf| !buf.is_loaded());
        let b = if using_dummy {
            duplicate = known.is_some();
            *redraw = true;
            load(fname, start, &mut now)
        } else {
            known.map(BufferNumber::of)
        };
        if !valid(window, s, id, a.title_cstr()) {
            return false;
        }
        id = s.current_id();
        let Some((b, mut buffer)) = b.and_then(|b| Some((b, b.get_mut()?))) else {
            if !reovim_base::editor_globals::got_int() {
                VimgrepError::CannotOpenFile(fname.to_bytes()).emit();
            }
            continue;
        };
        let Some(list) = s.current_place() else {
            return false;
        };
        let found = matches(
            &list,
            fname,
            &mut buffer,
            &a.pattern,
            &mut a.matched,
            &mut a.maximum,
            duplicate,
            a.flags,
        );
        if !using_dummy {
            continue;
        }
        if found && first.buffer.is_none() {
            first.buffer = Some(b);
        }
        let is_first = first.buffer == Some(b);
        let disposition = dummy_disposition(
            duplicate,
            reovim_base::cmdmod::flags() & CMOD_HIDE != 0,
            buffer.as_ref().first_byte(buf::HIDDEN),
            found,
            is_first,
            a.no_jump(),
            dummy::swap(b),
        );
        match disposition {
            DummyDisposition::Wipe => dummy::wipe(b, Some(start)),
            DummyDisposition::Unload => {
                dummy::unload(b, start);
                dummy::keep(b);
            }
            DummyDisposition::Keep => {
                dummy::keep(b);
                let now = CStr::from_bytes_until_nul(&now).unwrap_or_default();
                if is_first && first.directory.is_none() && start != now {
                    first.directory = Some(now.to_owned());
                }
                detect_filetype(b);
            }
        }
    }
    true
}

/// Runs the FileType autocommands and the modelines that did not run while `b` was loaded.
fn detect_filetype(b: BufferNumber) {
    let Some(buffer) = b.get() else {
        return;
    };
    let mut saved = AutoCommandSave::default();
    context::reovim_autocmd_prepare(&mut saved, buffer);
    let filetype = buffer.read_cstr(buf::FILETYPE).map(|name| name.to_owned());
    crate::autocmd::fire(
        crate::autocmd::AutoEvent::new(EVENT_FILETYPE, b)
            .named(filetype.as_deref())
            .file(crate::autocmd::AutoText::BufferName)
            .forced(),
    );
    window::reovim_do_modelines(ML_ALL);
    context::reovim_autocmd_restore(&mut saved);
}

/// `:vimgrep`, `:vimgrepadd` and their `:l...` forms, and `:grep` with an internal 'grepprg'.
pub fn reovim_qf_vimgrep(e: &mut ExCommand<'_>) {
    if !window::reovim_check_can_set_curbuf_forceit(e.forceit) {
        return;
    }
    let au_name = vimgrep_autocmd_name(e.cmdidx);
    let event = |post: bool| {
        crate::autocmd::fire(
            crate::autocmd::AutoEvent::current(intake::EVENTS[usize::from(post)])
                .named(au_name)
                .file(crate::autocmd::AutoText::BufferName)
                .forced(),
        )
    };
    if au_name.is_some()
        && event(false)
        && crate::upcalls_features::reovim_upcall_feat_ex_aborting()
    {
        return;
    }
    let (s, window) = command::allocated_stack(e.cmdidx);
    let mut a = Arguments::new();
    if arguments(e, &mut a) {
        if !is_add_command(e.cmdidx) || s.is_empty() {
            s.new_list(a.title_cstr());
        }
        super::stacks::enter();
        let mut redraw = false;
        let mut first = FirstMatch::default();
        let status = files(window, &s, &mut a, &mut redraw, &mut first);
        if !status {
            super::stacks::leave();
        } else {
            s.with_current(|list| {
                list.none_valid = false;
                list.select_first();
                list.bump_changed();
            });
            buffer::reovim_qf_buffer_update(&s, None);
            let id = s.current_id();
            if au_name.is_some() {
                event(true);
            }
            let valid = window_state::reovim_qf_valid_id(window, id) && s.restore(id);
            if valid {
                if !s.has_no_entries() {
                    if !a.no_jump() {
                        jump_match(
                            &s,
                            e.forceit,
                            &mut redraw,
                            first.buffer,
                            first.directory.as_deref(),
                        );
                    }
                } else {
                    VimgrepError::NoMatchPattern(a.pattern.to_bytes()).emit();
                }
            }
            super::stacks::leave();
            if valid
                && redraw
                && let Some(mut curwin) = window::host::curwin_live_mut()
            {
                fold::update_all(&mut curwin);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vimgrep_autocmd_name_and_add_flag_match_all_command_ids() {
        assert_eq!(vimgrep_autocmd_name(CMD_VIMGREP), Some(c"vimgrep"));
        assert_eq!(vimgrep_autocmd_name(CMD_LVIMGREP), Some(c"lvimgrep"));
        assert_eq!(vimgrep_autocmd_name(CMD_VIMGREPADD), Some(c"vimgrepadd"));
        assert_eq!(vimgrep_autocmd_name(CMD_LVIMGREPADD), Some(c"lvimgrepadd"));
        assert_eq!(vimgrep_autocmd_name(CMD_GREP), Some(c"grep"));
        assert_eq!(vimgrep_autocmd_name(CMD_LGREP), Some(c"lgrep"));
        assert_eq!(vimgrep_autocmd_name(CMD_GREPADD), Some(c"grepadd"));
        assert_eq!(vimgrep_autocmd_name(CMD_LGREPADD), Some(c"lgrepadd"));
        assert_eq!(vimgrep_autocmd_name(9999), None);

        assert!(!is_add_command(CMD_VIMGREP));
        assert!(!is_add_command(CMD_LVIMGREP));
        assert!(is_add_command(CMD_VIMGREPADD));
        assert!(is_add_command(CMD_LVIMGREPADD));
        assert!(!is_add_command(CMD_GREP));
        assert!(!is_add_command(CMD_LGREP));
        assert!(is_add_command(CMD_GREPADD));
        assert!(is_add_command(CMD_LGREPADD));
    }

    #[test]
    fn format_capped_cstr_formats_and_caps_at_1024_bytes() {
        assert_eq!(
            format_capped_cstr(b"E480: No match: ", b"foo", b"").as_bytes(),
            b"E480: No match: foo"
        );
        assert_eq!(
            format_capped_cstr(b"Cannot open file \"", b"a\0b", b"\"").as_bytes(),
            b"Cannot open file \"a\""
        );
        let long = vec![b'x'; 2000];
        let capped = format_capped_cstr(b"E480: No match: ", &long, b"");
        assert_eq!(capped.as_bytes().len(), 1024);
    }

    #[test]
    fn dummy_disposition_covers_duplicate_hide_found_first_nojump_and_swap() {
        assert_eq!(
            dummy_disposition(true, true, 0, true, true, false, false),
            DummyDisposition::Wipe
        );
        assert_eq!(
            dummy_disposition(false, true, 0, false, false, false, false),
            DummyDisposition::Keep
        );
        assert_eq!(
            dummy_disposition(false, true, b'u', false, false, false, false),
            DummyDisposition::Wipe
        );
        assert_eq!(
            dummy_disposition(false, false, 0, false, false, false, false),
            DummyDisposition::Wipe
        );
        assert_eq!(
            dummy_disposition(false, false, 0, true, false, false, false),
            DummyDisposition::Unload
        );
        assert_eq!(
            dummy_disposition(false, false, 0, true, true, true, false),
            DummyDisposition::Unload
        );
        assert_eq!(
            dummy_disposition(false, false, 0, true, true, false, true),
            DummyDisposition::Unload
        );
        assert_eq!(
            dummy_disposition(false, false, 0, true, true, false, false),
            DummyDisposition::Keep
        );
    }
}
