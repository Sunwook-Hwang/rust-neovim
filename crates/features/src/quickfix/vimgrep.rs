//! Internal grep keeps file loading, matching, list invalidation and jump ownership connected.
use super::{List, Stack, buffer, command, dummy, flow, intake, jump, retired, window_state};
use crate::{
    autocmd::{context, dispatch},
    ex_command::ExCommand,
    fold,
    regex::{self, MultiMatch},
    search::patterns::state,
    storage::memline,
    text,
    value::{abi_types::AutoCommandSave, window},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::found_names::FoundNames;
use reovim_state::typed_refs::{BufferRef, LiveBuffer, LiveBufferMut, LiveWindow, buf};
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

/// Copies a byte slice into an owned NUL-terminated `Vec<u8>`.
#[inline]
fn to_nul_vec(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.extend_from_slice(bytes);
    out.push(0);
    out
}

/// Returns the leading non-NUL byte slice of a NUL-terminated buffer.
#[inline]
fn cstr_bytes(buf: &[u8]) -> &[u8] {
    CStr::from_bytes_until_nul(buf).map_or(buf, CStr::to_bytes)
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
    pattern: *mut u8,
    flags: i32,
    names: FoundNames,
    matched: MultiMatch,
    title: Vec<u8>,
}

impl Arguments {
    fn new() -> Self {
        Self {
            maximum: 0,
            pattern: ptr::null_mut(),
            flags: 0,
            names: FoundNames::default(),
            matched: retired::empty_multi_match(),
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

fn initialize(m: &mut MultiMatch, s: *mut u8) {
    m.prog = ptr::null_mut();
    m.maxcol = 0;
    // SAFETY: `m` is a valid writable `MultiMatch` and `s` is null or NUL-terminated.
    unsafe {
        let last;
        let pattern = if s.is_null() || *s == 0 {
            last = state::last_used_pattern();
            let Some(last) = &last else {
                VimgrepError::NoPreviousRegex.emit();
                return;
            };
            last.as_cstr().as_ptr().cast_mut().cast()
        } else {
            s
        };
        m.prog = regex::reovim_vim_regcomp(pattern, RE_MAGIC);
        m.ic = i32::from(reovim_base::option_values::IGNORECASE.get());
    }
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

fn load(name: &CStr, start: &mut [u8], now: &mut [u8]) -> *mut c_void {
    // SAFETY: `name`, `start`, and `now` are valid main-thread buffers for dummy buffer loading.
    unsafe {
        let saved = dispatch::reovim_autocmd_disable_event(c",Filetype".as_ptr().cast_mut().cast());
        let modelines = reovim_base::option_values::MODELINES.get();
        reovim_base::option_values::MODELINES.set(0);
        let b = dummy::load(name, start.as_mut_ptr(), now);
        reovim_base::option_values::MODELINES.set(modelines);
        dispatch::reovim_autocmd_restore_event(saved);
        b
    }
}

fn valid(win: Option<LiveWindow<'_>>, s: &mut Stack, id: u32, title: Option<&CStr>) -> bool {
    let win_ptr = win.map_or(ptr::null_mut(), LiveWindow::as_ptr);
    if !window_state::reovim_qf_valid_id(win_ptr, id) {
        if win.is_some() {
            VimgrepError::LocationListChanged.emit();
            return false;
        }
        let title_ptr = title.map_or(ptr::null(), CStr::as_ptr).cast();
        // SAFETY: `s` is a valid quickfix `Stack` and `title_ptr` is null or NUL-terminated.
        unsafe {
            super::reovim_qf_new_list(s, title_ptr);
        }
        return true;
    }
    s.restore(id)
}

fn record_match_entry(
    list: *mut List,
    name: *mut u8,
    buf_nr: i32,
    text: *mut u8,
    span: MatchSpan,
    maximum: &mut i32,
    found: &mut bool,
) -> bool {
    if flow::reovim_qf_add_entry(
        list,
        ptr::null_mut(),
        name,
        ptr::null_mut(),
        buf_nr,
        text,
        span.lnum,
        span.end_lnum,
        span.col,
        span.end_col,
        0,
        ptr::null_mut(),
        0,
        0,
        ptr::null_mut(),
        1,
    ) == 0
    {
        return false;
    }
    *found = true;
    *maximum -= 1;
    true
}

#[allow(clippy::too_many_arguments)]
fn match_line_regex(
    list: *mut List,
    name: *mut u8,
    b: LiveBuffer<'_>,
    m: &mut MultiMatch,
    line: i32,
    maximum: &mut i32,
    duplicate: bool,
    flags: i32,
    found: &mut bool,
) {
    let curwin_ptr = window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let buf_nr = if duplicate { 0 } else { b.number() };
    // SAFETY: `list`, `b`, and `m` are valid main-thread pointers and `line` is in bounds of `b`.
    unsafe {
        let mut col = 0i32;
        while regex::reovim_vim_regexec_multi(
            m,
            curwin_ptr,
            b.as_ptr(),
            line,
            col,
            ptr::null_mut(),
            ptr::null_mut(),
        ) > 0
        {
            let text = memline::buf_line_ptr(b, m.start[0].line.wrapping_add(line));
            let start = m.start[0];
            let end = m.end[0];
            if !record_match_entry(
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
            ) {
                reovim_base::editor_globals::set_got_int(true);
                break;
            }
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
}

#[allow(clippy::too_many_arguments)]
fn matches(
    list: *mut List,
    name: *mut u8,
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
    // SAFETY: `list`, `name`, `b`, `pattern`, and `m` are valid main-thread references/pointers.
    unsafe {
        if flags & VGR_FUZZY == 0
            && total_lines >= 1024
            && *maximum > 0
            && !m.prog.is_null()
            && regex::entry_re_multiline(m.prog) == 0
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
        let mut line = 1i32;
        while line <= total_lines && *maximum > 0 {
            if flags & VGR_FUZZY == 0 {
                match_line_regex(
                    list,
                    name,
                    b.as_ref(),
                    m,
                    line,
                    maximum,
                    duplicate,
                    flags,
                    &mut found,
                );
            } else {
                let mut col = 0i32;
                let text = memline::buf_line_ptr(b.as_ref(), line);
                let len = memline::buf_line_len(b.as_ref(), line);
                let mut positions = [0u32; 1024];
                while memline::with_buf_line(b.as_ref(), line, |text| {
                    crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_words(
                        &text[col as usize..],
                        pat_bytes,
                        &mut positions,
                    )
                }) {
                    if !record_match_entry(
                        list,
                        name,
                        buf_nr,
                        text,
                        MatchSpan {
                            lnum: line,
                            end_lnum: 0,
                            col: (positions[0] as i32).wrapping_add(col).wrapping_add(1),
                            end_col: 0,
                        },
                        maximum,
                        &mut found,
                    ) {
                        reovim_base::editor_globals::set_got_int(true);
                        break;
                    }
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

/// `s` stays a raw pointer: the jump runs autocommands that may change the stack.
fn jump_match(
    s: *mut Stack,
    force: i32,
    redraw: &mut bool,
    first: Option<BufferRef>,
    dir: Option<&mut [u8]>,
) {
    let before = window::host::curbuf_live().map(LiveBuffer::as_ptr);
    jump::reovim_qf_jump(s, 0, 0, force);
    let after = window::host::curbuf_live().map(LiveBuffer::as_ptr);
    if before != after {
        *redraw = false;
    }
    if after == first.map(BufferRef::as_ptr)
        && let Some(dir_buf) = dir
    {
        let mut e = crate::value::abi_types::Exarg::new();
        e.cmdidx = dummy::IDS[1];
        if let Some(mut command) = ExCommand::with_line(&mut e, dir_buf, 0) {
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_cd(&mut command);
        }
    }
}

fn arguments(e: &ExCommand<'_>, a: &mut Arguments) -> bool {
    a.maximum = if e.addr_count > 0 { e.line2 } else { i32::MAX };
    a.title = command::title_of(e.line()).into_bytes_with_nul();
    // SAFETY: `e.arg` is the writable NUL-terminated argument; the parts found in it stay in it.
    unsafe {
        let p = crate::upcalls_l4_eval::reovim_upcall_l4e_vimgrep_pattern(
            e.arg,
            &mut a.pattern,
            &mut a.flags,
        );
        if p.is_null() {
            VimgrepError::InvalidPattern.emit();
            return false;
        }
        initialize(&mut a.matched, a.pattern);
        if a.matched.prog.is_null() {
            return false;
        }
        let p = text::reovim_text_skipwhite(p);
        if *p == 0 {
            VimgrepError::MissingFilename.emit();
            return false;
        }
        a.names = retired::get_arglist_exp(CStr::from_ptr(p.cast()), true).unwrap_or_default();
        if a.names.is_empty() {
            VimgrepError::NoMatch.emit();
            return false;
        }
    }
    true
}

fn files(
    win: Option<LiveWindow<'_>>,
    s: *mut Stack,
    a: &mut Arguments,
    redraw: &mut bool,
    first: &mut Option<BufferRef>,
    target: &mut Option<Vec<u8>>,
) -> bool {
    let mut duplicate = false;
    let mut start = vec![0u8; 4096];
    let mut now = vec![0u8; 4096];
    let mut seconds = 0i64;
    let mut status = true;
    // SAFETY: `s` and `win` are valid on the editor main thread.
    unsafe {
        let mut id = s.as_ref().and_then(Stack::current_slot).map_or(0, |l| l.id);
        dummy::current_directory(&mut start);
        for name in a.names.names() {
            if reovim_base::editor_globals::got_int() || a.maximum <= 0 {
                break;
            }
            let raw_name = name.as_ptr().cast_mut().cast();
            let fname = super::try_shorten_fname(raw_name);
            let now_time = crate::os_time::reovim_os_time() as i64;
            if now_time > seconds {
                seconds = now_time;
                display(core::ffi::CStr::from_ptr(fname.cast()));
            }
            let mut b = window::buflist_findname_exp(
                (!raw_name.is_null()).then(|| core::ffi::CStr::from_ptr(raw_name.cast())),
            )
            .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            let using_dummy = LiveBuffer::from_raw(b).is_none_or(|buf| !buf.is_loaded());
            if using_dummy {
                duplicate = !b.is_null();
                *redraw = true;
                b = load(CStr::from_ptr(fname.cast()), &mut start, &mut now);
            }
            let Some(stack) = s.as_mut() else {
                status = false;
                break;
            };
            if !valid(win, stack, id, a.title_cstr()) {
                status = false;
                break;
            }
            id = stack.current_slot().map_or(0, |l| l.id);
            let Some(mut buf_live) = LiveBufferMut::from_raw(b) else {
                if !reovim_base::editor_globals::got_int() {
                    let fname_bytes = if fname.is_null() {
                        &b"[NULL]"[..]
                    } else {
                        CStr::from_ptr(fname.cast()).to_bytes()
                    };
                    VimgrepError::CannotOpenFile(fname_bytes).emit();
                }
                continue;
            };
            let list = stack.current_list_ptr();
            let pat_cstr = CStr::from_ptr(a.pattern.cast());
            let found = matches(
                list,
                fname,
                &mut buf_live,
                pat_cstr,
                &mut a.matched,
                &mut a.maximum,
                duplicate,
                a.flags,
            );
            if using_dummy {
                if found && first.is_none() {
                    *first = Some(buf_live.raw());
                }
                let hide_cmdmod = *crate::startup::globals_retired::cmdmod
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    & CMOD_HIDE
                    != 0;
                let hidden_byte = buf_live
                    .read_cstr_bytes(buf::HIDDEN)
                    .first()
                    .copied()
                    .unwrap_or(0);
                match dummy_disposition(
                    duplicate,
                    hide_cmdmod,
                    hidden_byte,
                    found,
                    first.is_some_and(|f| f == buf_live.raw()),
                    a.no_jump(),
                    dummy::swap(b),
                ) {
                    DummyDisposition::Wipe => {
                        dummy::wipe(b, start.as_mut_ptr());
                        b = ptr::null_mut();
                    }
                    DummyDisposition::Unload => {
                        if let Some(b) = LiveBuffer::from_raw(b) {
                            dummy::unload(b, start.as_mut_ptr());
                        }
                        if let Some(mut buf_mut) = LiveBufferMut::from_raw(b) {
                            let flags = buf_mut.read(buf::FLAGS);
                            buf_mut.write(buf::FLAGS, flags & !dummy::FLAGS[0]);
                        }
                        b = ptr::null_mut();
                    }
                    DummyDisposition::Keep => {}
                }
                if let Some(mut buf_mut) = LiveBufferMut::from_raw(b) {
                    let flags = buf_mut.read(buf::FLAGS);
                    buf_mut.write(buf::FLAGS, flags & !dummy::FLAGS[0]);
                    if first.is_some_and(|f| f == buf_mut.raw())
                        && target.is_none()
                        && cstr_bytes(&start) != cstr_bytes(&now)
                    {
                        *target = Some(to_nul_vec(cstr_bytes(&now)));
                    }
                    let mut saved = AutoCommandSave::default();
                    context::reovim_autocmd_prepare(&raw mut saved, buf_mut.as_ptr());
                    let filetype = buf_mut.read_cstr(buf::FILETYPE).map(CStr::to_owned);
                    crate::autocmd::fire(
                        crate::autocmd::AutoEvent::new(
                            EVENT_FILETYPE,
                            reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()),
                        )
                        .named(filetype.as_deref())
                        .file(crate::autocmd::AutoText::BufferName)
                        .forced(),
                    );
                    window::reovim_do_modelines(ML_ALL);
                    context::reovim_autocmd_restore(&raw mut saved);
                }
            }
        }
    }
    status
}

/// `:vimgrep`, `:vimgrepadd` and their `:l...` forms, and `:grep` with an internal 'grepprg'.
pub fn reovim_qf_vimgrep(e: &mut ExCommand<'_>) {
    // SAFETY: Caller invokes `:vimgrep`/`:grep` on the editor main thread; the stack and its lists are live.
    unsafe {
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
        let (s, win) = command::allocated_stack(e.cmdidx);
        let mut target: Option<Vec<u8>> = None;
        let mut a = Arguments::new();
        if arguments(e, &mut a) {
            if !is_add_command(e.cmdidx) || s.as_ref().is_none_or(Stack::is_empty) {
                let title_ptr = a.title_cstr().map_or(ptr::null(), CStr::as_ptr).cast();
                super::reovim_qf_new_list(s, title_ptr);
            }
            super::reovim_qf_increment_busy();
            let mut redraw = false;
            let mut first: Option<BufferRef> = None;
            let win_live = LiveWindow::from_raw(win);
            let status = files(win_live, s, &mut a, &mut redraw, &mut first, &mut target);
            if !status {
                super::reovim_qf_decrement_busy();
            } else {
                if let Some(stack) = s.as_mut()
                    && let Some(list) = stack.current_slot_mut()
                {
                    list.none_valid = false;
                    list.current = list.first;
                    list.index = 1;
                    list.bump_changed();
                }
                buffer::reovim_qf_buffer_update(s, None);
                let id = s.as_ref().and_then(Stack::current_slot).map_or(0, |l| l.id);
                if au_name.is_some() {
                    event(true);
                }
                let valid = window_state::reovim_qf_valid_id(win, id)
                    && s.as_mut().is_some_and(|stack| stack.restore(id));
                if valid && s.as_ref().is_some() {
                    if !s
                        .as_ref()
                        .is_some_and(|st| st.current_list().is_none_or(|list| list.is_empty()))
                    {
                        if !a.no_jump() {
                            jump_match(s, e.forceit, &mut redraw, first, target.as_deref_mut());
                        }
                    } else {
                        let pat_bytes = if a.pattern.is_null() {
                            &b"[NULL]"[..]
                        } else {
                            CStr::from_ptr(a.pattern.cast()).to_bytes()
                        };
                        VimgrepError::NoMatchPattern(pat_bytes).emit();
                    }
                }
                super::reovim_qf_decrement_busy();
                if valid
                    && redraw
                    && let Some(mut curwin) = window::host::curwin_live_mut()
                {
                    fold::update_all(&mut curwin);
                }
            }
        }
        regex::boundaries::reovim_regex_free_program(a.matched.prog);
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
    fn to_nul_vec_appends_single_nul_terminator() {
        assert_eq!(to_nul_vec(b""), b"\0");
        assert_eq!(to_nul_vec(b":vimgrep foo *"), b":vimgrep foo *\0");
    }

    #[test]
    fn cstr_bytes_reads_until_first_nul() {
        assert_eq!(cstr_bytes(b"/tmp/work\0extra"), b"/tmp/work");
        assert_eq!(cstr_bytes(b"\0ignored"), b"");
        assert_eq!(cstr_bytes(b"unterminated"), b"unterminated");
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
