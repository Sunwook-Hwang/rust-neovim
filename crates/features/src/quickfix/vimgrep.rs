//! Internal grep keeps file loading, matching, list invalidation and jump ownership connected.
use super::{
    List, Stack, buffer, command, dummy, flow, intake, jump, render, retired, window_state,
};
use crate::options::field;
use crate::{
    autocmd::{context, dispatch},
    fold,
    garray::string_len,
    regex::{self, MultiMatch},
    search::patterns::state,
    storage::memline,
    text,
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};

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

enum VimgrepError {
    NoPreviousRegex,
    InvalidPattern,
    MissingFilename,
    NoMatch,
    LocationListChanged,
    CannotOpenFile(*const u8),
    NoMatchPattern(*const u8),
}

impl VimgrepError {
    unsafe fn emit(self) {
        // SAFETY: Message strings are static C literals or valid NUL-terminated Vim strings.
        unsafe {
            match self {
                Self::NoPreviousRegex => {
                    crate::message::emsg(c"E35: No previous regular expression".as_ptr().cast());
                }
                Self::InvalidPattern => {
                    crate::message::emsg(
                        c"E682: Invalid search pattern or delimiter".as_ptr().cast(),
                    );
                }
                Self::MissingFilename => {
                    crate::message::emsg(
                        c"E683: File name missing or invalid pattern"
                            .as_ptr()
                            .cast(),
                    );
                }
                Self::NoMatch => {
                    crate::message::emsg(c"E479: No match".as_ptr().cast());
                }
                Self::LocationListChanged => {
                    crate::message::emsg(
                        c"E926: Current location list was changed".as_ptr().cast(),
                    );
                }
                Self::CannotOpenFile(value) => {
                    crate::message::smsg_fmt(
                        0,
                        c"Cannot open file \"%s\"".as_ptr().cast(),
                        &[crate::message::FormatArg::Str(value)],
                    );
                }
                Self::NoMatchPattern(value) => {
                    crate::message::semsg_fmt(
                        c"E480: No match: %s".as_ptr().cast(),
                        &[crate::message::FormatArg::Str(value)],
                    );
                }
            }
        }
    }
}

struct Arguments {
    maximum: i32,
    pattern: *mut u8,
    flags: i32,
    names: *mut *mut u8,
    count: i32,
    matched: MultiMatch,
    title: Vec<u8>,
}

impl Arguments {
    fn new() -> Self {
        // SAFETY: `MultiMatch` is a `#[repr(C)]` POD struct whose zero state is empty/uncompiled.
        let matched = unsafe { mem::zeroed() };
        Self {
            maximum: 0,
            pattern: ptr::null_mut(),
            flags: 0,
            names: ptr::null_mut(),
            count: 0,
            matched,
            title: Vec::new(),
        }
    }

    fn title_ptr(&mut self) -> *mut u8 {
        if self.title.is_empty() {
            ptr::null_mut()
        } else {
            self.title.as_mut_ptr()
        }
    }
}

unsafe fn initialize(m: *mut MultiMatch, s: *mut u8) {
    // SAFETY: `m` is a valid writable `MultiMatch` and `s` is null or NUL-terminated.
    unsafe {
        (*m).prog = ptr::null_mut();
        let mut pattern = s;
        if pattern.is_null() || *pattern == 0 {
            pattern = state::reovim_search_last_used_pattern();
            if pattern.is_null() {
                VimgrepError::NoPreviousRegex.emit();
                return;
            }
        }
        (*m).prog = regex::reovim_vim_regcomp(pattern, RE_MAGIC);
        (*m).ic = *retired::p_ic_ptr();
        (*m).maxcol = 0;
    }
}

unsafe fn display(name: *mut u8) {
    // SAFETY: `name` is a valid NUL-terminated filename on the editor main thread.
    unsafe {
        crate::message::reovim_msg_start();
        let p = crate::message::reovim_msg_strtrunc(name, 1);
        crate::message::reovim_msg_outtrans(if p.is_null() { name } else { p }, 0, false);
        if !p.is_null() {
            crate::allocation::xfree(p.cast());
        }
        crate::message::reovim_msg_clr_eos();
        reovim_base::editor_globals::set_msg_didout(false);
        *crate::message::host::nowait() = true;
        reovim_base::editor_globals::set_msg_col(0);
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}

unsafe fn load(name: *mut u8, start: *mut u8, now: *mut u8) -> *mut c_void {
    // SAFETY: `name`, `start`, and `now` are valid main-thread buffers for dummy buffer loading.
    unsafe {
        let saved = dispatch::reovim_autocmd_disable_event(c",Filetype".as_ptr().cast_mut().cast());
        let modelines = *retired::p_mls_ptr();
        *retired::p_mls_ptr() = 0;
        let b = dummy::load(name, start, now);
        *retired::p_mls_ptr() = modelines;
        dispatch::reovim_autocmd_restore_event(saved);
        b
    }
}

unsafe fn valid(win: *mut c_void, s: *mut Stack, id: u32, title: *mut u8) -> bool {
    // SAFETY: `s` is a valid quickfix/loclist `Stack` and `win` is null or a valid `win_T*`.
    unsafe {
        if !window_state::reovim_qf_valid_id(win, id) {
            if !win.is_null() {
                VimgrepError::LocationListChanged.emit();
                return false;
            }
            super::reovim_qf_new_list(s, title);
            return true;
        }
        (*s).restore(id)
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn match_line_regex(
    list: *mut List,
    name: *mut u8,
    b: *mut c_void,
    m: *mut MultiMatch,
    line: i32,
    maximum: &mut i32,
    duplicate: bool,
    flags: i32,
    found: &mut bool,
) {
    // SAFETY: `list`, `b`, and `m` are valid main-thread pointers and `line` is in bounds of `b`.
    unsafe {
        let mut col = 0i32;
        while regex::reovim_vim_regexec_multi(
            m,
            *crate::value::window::host::current_win(),
            b,
            line,
            col,
            ptr::null_mut(),
            ptr::null_mut(),
        ) > 0
        {
            let text = memline::reovim_ml_get_buf(b, (*m).start[0].line.wrapping_add(line));
            let start = (*m).start[0];
            let end = (*m).end[0];
            let buf_nr = if duplicate {
                0
            } else {
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .field(reovim_state::typed_refs::buf::NUMBER)
            };
            if flow::reovim_qf_add_entry(
                list,
                ptr::null_mut(),
                name,
                ptr::null_mut(),
                buf_nr,
                text,
                start.line.wrapping_add(line),
                end.line.wrapping_add(line),
                start.col.wrapping_add(1),
                end.col.wrapping_add(1),
                0,
                ptr::null_mut(),
                0,
                0,
                ptr::null_mut(),
                1,
            ) == 0
            {
                *retired::got_int_ptr() = true;
                break;
            }
            *found = true;
            *maximum -= 1;
            if *maximum == 0 {
                break;
            }
            if flags & VGR_GLOBAL == 0 || (*m).end[0].line > 0 {
                break;
            }
            let end_col = (*m).end[0].col;
            col = end_col.wrapping_add(i32::from(col == end_col));
            if col > memline::reovim_ml_get_length(b, line) {
                break;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn matches(
    list: *mut List,
    name: *mut u8,
    b: *mut c_void,
    pattern: *mut u8,
    m: *mut MultiMatch,
    maximum: &mut i32,
    duplicate: bool,
    flags: i32,
) -> bool {
    // SAFETY: `list`, `name`, `b`, `pattern`, and `m` are valid main-thread pointers.
    unsafe {
        let pat_len = string_len(pattern).min(1024);
        let mut found = false;
        let total_lines = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .field(reovim_state::typed_refs::buf::LINES);
        if flags & VGR_FUZZY == 0
            && total_lines >= 1024
            && *maximum > 0
            && !(*m).prog.is_null()
            && regex::entry_re_multiline((*m).prog) == 0
        {
            let pat_bytes = core::slice::from_raw_parts(pattern, string_len(pattern));
            if let Some(sp) =
                crate::storage::parallel_search::parse_simple_pattern(pat_bytes, (*m).ic != 0)
            {
                match crate::storage::parallel_search::scan_matching_lines(
                    b,
                    1,
                    total_lines,
                    sp,
                    retired::got_int_ptr().cast_const(),
                    Some(crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck),
                ) {
                    crate::storage::parallel_search::ScanOutcome::Done(hits) => {
                        for hit in hits {
                            if *maximum <= 0 || *retired::got_int_ptr() {
                                break;
                            }
                            match_line_regex(
                                list, name, b, m, hit.lnum, maximum, duplicate, flags, &mut found,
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
        }
        let mut line = 1i32;
        while line <= total_lines && *maximum > 0 {
            if flags & VGR_FUZZY == 0 {
                match_line_regex(
                    list, name, b, m, line, maximum, duplicate, flags, &mut found,
                );
            } else {
                let mut col = 0i32;
                let text = memline::reovim_ml_get_buf(b, line);
                let len = memline::reovim_ml_get_length(b, line);
                let mut score = 0;
                let mut positions = [0u32; 1024];
                while crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match(
                    text.offset(col as isize),
                    pattern,
                    false,
                    &mut score,
                    positions.as_mut_ptr(),
                    1024,
                ) {
                    let buf_nr = if duplicate {
                        0
                    } else {
                        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                            .field(reovim_state::typed_refs::buf::NUMBER)
                    };
                    if flow::reovim_qf_add_entry(
                        list,
                        ptr::null_mut(),
                        name,
                        ptr::null_mut(),
                        buf_nr,
                        text,
                        line,
                        0,
                        (positions[0] as i32).wrapping_add(col).wrapping_add(1),
                        0,
                        0,
                        ptr::null_mut(),
                        0,
                        0,
                        ptr::null_mut(),
                        1,
                    ) == 0
                    {
                        *retired::got_int_ptr() = true;
                        break;
                    }
                    found = true;
                    *maximum -= 1;
                    if *maximum == 0 || flags & VGR_GLOBAL == 0 {
                        break;
                    }
                    col = (positions[pat_len - 1] as i32)
                        .wrapping_add(col)
                        .wrapping_add(1);
                    if col > len {
                        break;
                    }
                }
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
            if *retired::got_int_ptr() {
                break;
            }
            line = line.wrapping_add(1);
        }
        found
    }
}

unsafe fn jump_match(
    s: *mut Stack,
    force: i32,
    redraw: &mut bool,
    first: *mut c_void,
    dir: Option<&mut [u8]>,
) {
    // SAFETY: `s` is a valid quickfix/loclist `Stack`; `dir`, if present, is NUL-terminated.
    unsafe {
        let before = *crate::value::window::host::current_buf();
        jump::reovim_qf_jump(s, 0, 0, force);
        if before != *crate::value::window::host::current_buf() {
            *redraw = false;
        }
        if *crate::value::window::host::current_buf() == first
            && let Some(dir_buf) = dir
        {
            let mut e: Exarg = mem::zeroed();
            e.arg = dir_buf.as_mut_ptr();
            e.cmdidx = dummy::IDS[1];
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_cd(&raw mut e);
        }
    }
}

unsafe fn arguments(e: *mut Exarg, a: &mut Arguments) -> bool {
    // SAFETY: `e` is a valid Ex command `Exarg` on the editor main thread.
    unsafe {
        let title = command::reovim_qf_command_title(*(*e).cmdlinep);
        a.title = to_nul_vec(CStr::from_ptr(title.cast()).to_bytes());
        a.maximum = if (*e).addr_count > 0 {
            (*e).line2
        } else {
            i32::MAX
        };
        let p = crate::upcalls_l4_eval::reovim_upcall_l4e_vimgrep_pattern(
            (*e).arg,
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
        if retired::get_arglist_exp(p, &mut a.count, &mut a.names, true) == 0 || a.count == 0 {
            VimgrepError::NoMatch.emit();
            return false;
        }
        true
    }
}

unsafe fn files(
    win: *mut c_void,
    s: *mut Stack,
    a: &mut Arguments,
    redraw: &mut bool,
    first: &mut *mut c_void,
    target: &mut Option<Vec<u8>>,
) -> bool {
    // SAFETY: `s`, `win`, and `a.names[0..a.count]` are valid on the editor main thread.
    unsafe {
        let mut id = (*(*s).current_list_ptr()).id;
        let mut duplicate = false;
        let mut start = vec![0u8; 4096];
        let mut now = vec![0u8; 4096];
        crate::filesystem::operations::reovim_os_dirname(start.as_mut_ptr(), start.len());
        let mut seconds = 0i64;
        let mut status = true;
        for i in 0..a.count {
            if *retired::got_int_ptr() || a.maximum <= 0 {
                break;
            }
            let fname = super::try_shorten_fname(*a.names.add(i as usize));
            let now_time = crate::os_time::reovim_os_time() as i64;
            if now_time > seconds {
                seconds = now_time;
                display(fname);
            }
            let mut b = window::reovim_buflist_findname_exp(*a.names.add(i as usize));
            let using_dummy = b.is_null()
                || (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .field(reovim_state::typed_refs::buf::MEMFILE))
                .is_null();
            if using_dummy {
                duplicate = !b.is_null();
                *redraw = true;
                b = load(fname, start.as_mut_ptr(), now.as_mut_ptr());
            }
            if !valid(win, s, id, a.title_ptr()) {
                status = false;
                break;
            }
            id = (*(*s).current_list_ptr()).id;
            if b.is_null() {
                if !*retired::got_int_ptr() {
                    VimgrepError::CannotOpenFile(fname).emit();
                }
            } else {
                let found = matches(
                    (*s).current_list_ptr(),
                    fname,
                    b,
                    a.pattern,
                    &mut a.matched,
                    &mut a.maximum,
                    duplicate,
                    a.flags,
                );
                if using_dummy {
                    if found && first.is_null() {
                        *first = b;
                    }
                    if duplicate {
                        dummy::wipe(b, start.as_mut_ptr());
                        b = ptr::null_mut();
                    } else if *crate::startup::globals_retired::cmdmod
                        .get()
                        .cast_const()
                        .cast::<i32>()
                        & CMOD_HIDE
                        == 0
                        || matches!(
                            **reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                                .field(reovim_state::typed_refs::buf::HIDDEN),
                            b'u' | b'w' | b'd'
                        )
                    {
                        if !found {
                            dummy::wipe(b, start.as_mut_ptr());
                            b = ptr::null_mut();
                        } else if b != *first || a.flags & VGR_NOJUMP != 0 || dummy::swap(b) {
                            dummy::unload(b, start.as_mut_ptr());
                            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                                .field(reovim_state::typed_refs::buf::FLAGS) &= !dummy::FLAGS[0];
                            b = ptr::null_mut();
                        }
                    }
                    if !b.is_null() {
                        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                            .field(reovim_state::typed_refs::buf::FLAGS) &= !dummy::FLAGS[0];
                        if b == *first
                            && target.is_none()
                            && CStr::from_ptr(start.as_ptr().cast()).to_bytes()
                                != CStr::from_ptr(now.as_ptr().cast()).to_bytes()
                        {
                            *target =
                                Some(to_nul_vec(CStr::from_ptr(now.as_ptr().cast()).to_bytes()));
                        }
                        let mut saved = mem::MaybeUninit::<AutoCommandSave>::uninit();
                        context::reovim_autocmd_prepare(saved.as_mut_ptr(), b);
                        dispatch::reovim_autocmd_apply(
                            EVENT_FILETYPE,
                            *field(b, crate::value::window::BUFFER_FILETYPE),
                            *field(b, render::BUFFER_NAME),
                            true,
                            b,
                        );
                        window::reovim_do_modelines(ML_ALL);
                        context::reovim_autocmd_restore(saved.as_mut_ptr());
                    }
                }
            }
        }
        status
    }
}

/// # Safety
/// Native Ex caller supplies a valid `Exarg` pointer on the editor main thread.
pub unsafe extern "C-unwind" fn reovim_qf_vimgrep(e: *mut Exarg) {
    // SAFETY: Caller invokes `:vimgrep`/`:grep` on the editor main thread with a valid `Exarg`.
    unsafe {
        if !window::reovim_check_can_set_curbuf_forceit((*e).forceit) {
            return;
        }
        let au_name = vimgrep_autocmd_name((*e).cmdidx)
            .map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast());
        let event = |post: bool| {
            let b = *crate::value::window::host::current_buf();
            dispatch::reovim_autocmd_apply(
                intake::EVENTS[usize::from(post)],
                au_name,
                *field(b, render::BUFFER_NAME),
                true,
                b,
            )
        };
        if !au_name.is_null()
            && event(false)
            && crate::upcalls_features::reovim_upcall_feat_ex_aborting()
        {
            return;
        }
        let mut win = ptr::null_mut();
        let s = command::reovim_qf_command_allocate(e, &mut win);
        let mut target: Option<Vec<u8>> = None;
        let mut a = Arguments::new();
        if arguments(e, &mut a) {
            if !is_add_command((*e).cmdidx) || s.as_ref().is_none_or(super::Stack::is_empty) {
                super::reovim_qf_new_list(s, a.title_ptr());
            }
            super::reovim_qf_increment_busy();
            let mut redraw = false;
            let mut first = ptr::null_mut();
            let status = files(win, s, &mut a, &mut redraw, &mut first, &mut target);
            crate::paths::retired::entry_free_wild(a.count, a.names);
            if !status {
                super::reovim_qf_decrement_busy();
            } else {
                let list = (*s).current_list_ptr();
                (*list).none_valid = false;
                (*list).current = (*list).first;
                (*list).index = 1;
                (*list).bump_changed();
                buffer::reovim_qf_buffer_update(s, ptr::null_mut());
                let id = (*(*s).current_list_ptr()).id;
                if !au_name.is_null() {
                    event(true);
                }
                let valid = window_state::reovim_qf_valid_id(win, id) && (*s).restore(id);
                if valid {
                    if !(*s).current_list().is_none_or(super::List::is_empty) {
                        if a.flags & VGR_NOJUMP == 0 {
                            jump_match(s, (*e).forceit, &mut redraw, first, target.as_deref_mut());
                        }
                    } else {
                        VimgrepError::NoMatchPattern(a.pattern).emit();
                    }
                }
                super::reovim_qf_decrement_busy();
                if valid && redraw {
                    fold::reovim_fold_update_all(*crate::value::window::host::current_win());
                }
            }
        }
        regex::boundaries::reovim_regex_free_program(a.matched.prog);
    }
}

pub use reovim_qf_vimgrep as reovim_qf_vimgrep_native;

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
}
