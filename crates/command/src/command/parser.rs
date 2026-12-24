//! Command parsing composes Rust byte kernels while borrowing Native search and mark state.
use super::ex_docmd_retired::parser_native as native;
use super::{
    arguments::{
        reovim_cmd_check_nextcmd, reovim_cmd_checkforcmd, reovim_cmd_has_expr_args,
        reovim_cmd_parse_bang, reovim_cmd_parse_register,
    },
    dispatch::{NativeModifiers, reovim_undo_cmdmod},
    filename::{reovim_append_command, reovim_separate_nextcmd},
    lines::reovim_cmd_getline_equal,
    lookup::reovim_cmd_after_range,
    operations::cursor,
    ranges::{
        AddrDomain, Exarg, current_tab_nr, lines, reovim_cmd_all_range, reovim_cmd_current_window,
        reovim_cmd_default_range, reovim_cmd_parse_count, reovim_cmd_set_address, win_arglist_len,
    },
    substitution::reovim_vimgrep_pattern,
};
use crate::command::ex_docmd_retired::dispatch_native;
use crate::{allocation::reovim_xstrdup, garray::string_len, text::reovim_text_skipwhite};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct ParseInfo {
    pub modifiers: NativeModifiers,
    pub file: bool,
    pub bar: bool,
}
fn parser_error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E16: Invalid range".as_ptr().cast(),
        1 => c"E464: Ambiguous use of user-defined command"
            .as_ptr()
            .cast(),
        2 => c"E492: Not an editor command".as_ptr().cast(),
        3 => c"E477: No ! allowed".as_ptr().cast(),
        4 => c"E481: No range allowed".as_ptr().cast(),
        5 => c"E10: \\ should be followed by /, ? or &".as_ptr().cast(),
        _ => c"E1247: Line number out of range".as_ptr().cast(),
    }
}
/// Parses a leading unsigned ASCII decimal integer with wrapping `i64 -> i32` semantics
/// matching C `atoi` on non-negative digit prefixes.
pub(crate) fn parse_ascii_decimal(bytes: &[u8]) -> i32 {
    let mut acc: i64 = 0;
    for &b in bytes.iter().take_while(|b| b.is_ascii_digit()) {
        acc = acc.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    acc as i32
}
fn id(i: usize) -> i32 {
    native::id(i)
}
fn ends(c: u8) -> bool {
    matches!(c, 0 | b'|' | b'"' | b'\n')
}
/// # Safety
/// The host command identifiers describe the live Native command table.
pub unsafe extern "C" fn reovim_skip_command(e: *const Exarg) -> bool {
    unsafe {
        (*e).skip != 0
            && ((*e).cmdidx < 0
                || (*e).cmdidx as usize >= native::SKIP_COUNT
                || native::skip_flag((*e).cmdidx as usize) == 0)
    }
}
/// # Safety
/// Command storage permits the original visual-range rewrite; modifiers are writable and search callbacks may reenter Native.
pub unsafe extern "C-unwind" fn reovim_parse_modifiers(
    e: *mut Exarg,
    error: *mut *const u8,
    mods: *mut NativeModifiers,
    skip_only: bool,
) -> i32 {
    unsafe {
        let original = (*e).cmd;
        let mut start = ptr::null_mut();
        let mut plus = false;
        ptr::write_bytes(mods, 0, 1);
        let visual = b"'<,'>"
            .iter()
            .enumerate()
            .all(|(i, b)| *original.add(i) == *b);
        if visual {
            let p = reovim_text_skipwhite(original.add(5));
            if !matches!(*p, 0 | b'|') {
                (*e).cmd = original.add(5);
                start = (*e).cmd;
            }
        }
        loop {
            while matches!(*(*e).cmd, b' ' | b'\t' | b':') {
                (*e).cmd = (*e).cmd.add(1);
            }
            if *(*e).cmd == 0
                && reovim_base::editor_globals::exmode_active()
                && reovim_cmd_getline_equal((*e).ea_getline, (*e).cookie, native::ex_getter())
                && (*cursor()).line < lines()
            {
                (*e).cmd = dispatch_native::exmode_plus();
                plus = true;
                if !skip_only {
                    super::ex_docmd_retired::set_ex_pressedreturn(true);
                }
                break;
            }
            match *(*e).cmd {
                b'"' => {
                    let mut p = (*e).cmd;
                    while !matches!(*p, 0 | b'\n') {
                        p = p.add(1);
                    }
                    (*e).nextcmd = if *p == 0 { ptr::null_mut() } else { p.add(1) };
                    return 0;
                }
                b'\n' => {
                    (*e).nextcmd = (*e).cmd.add(1);
                    return 0;
                }
                0 => {
                    if !skip_only {
                        super::ex_docmd_retired::set_ex_pressedreturn(true);
                    }
                    return 0;
                }
                _ => {}
            }
            let mut p = super::reovim_ex_range((*e).cmd);
            // Ordered rules preserve abbreviation precedence without allocating or crossing C for byte parsing.
            let mut matched = false;
            let candidates = if may_be_modifier(*p) { MODIFIERS } else { &[] };
            for (name, min, split, index) in candidates {
                if *p == name[0] && reovim_cmd_checkforcmd(&raw mut (*e).cmd, name.as_ptr(), *min) {
                    if *split {
                        (*mods).split |= id(*index);
                    } else {
                        (*mods).flags |= id(*index);
                    }
                    matched = true;
                    break;
                }
            }
            if matched {
                continue;
            }
            match *p {
                b'f' => {
                    if !reovim_cmd_checkforcmd(&mut p, c"filter".as_ptr().cast(), 4) || ends(*p) {
                        break;
                    }
                    if *p == b'!' {
                        (*mods).filter_force = true;
                        p = reovim_text_skipwhite(p.add(1));
                        if ends(*p) {
                            break;
                        }
                    }
                    let mut pattern = ptr::null_mut();
                    p = reovim_vimgrep_pattern(
                        p,
                        if skip_only {
                            ptr::null_mut()
                        } else {
                            &mut pattern
                        },
                        ptr::null_mut(),
                    );
                    if p.is_null() || *p == 0 {
                        break;
                    }
                    if !skip_only {
                        (*mods).filter_pattern = reovim_xstrdup(pattern);
                        let prog = super::ex_docmd_retired::vim_regcomp(pattern, id(20));
                        ptr::addr_of_mut!((*(*mods).filter_match.as_mut_ptr()).prog).write(prog);
                        if prog.is_null() {
                            break;
                        }
                    }
                    (*e).cmd = p;
                    continue;
                }
                b'h' => {
                    if p != (*e).cmd
                        || !reovim_cmd_checkforcmd(&mut p, c"hide".as_ptr().cast(), 3)
                        || ends(*p)
                    {
                        break;
                    }
                    (*e).cmd = p;
                    (*mods).flags |= id(10);
                    continue;
                }
                b's' => {
                    if !reovim_cmd_checkforcmd(&raw mut (*e).cmd, c"silent".as_ptr().cast(), 3) {
                        break;
                    }
                    (*mods).flags |= id(15);
                    if *(*e).cmd == b'!' && !matches!(*(*e).cmd.sub(1), b' ' | b'\t') {
                        (*e).cmd = reovim_text_skipwhite((*e).cmd.add(1));
                        (*mods).flags |= id(16);
                    }
                    continue;
                }
                b't' => {
                    if !reovim_cmd_checkforcmd(&mut p, c"tab".as_ptr().cast(), 3) {
                        break;
                    }
                    if !skip_only {
                        let nr = reovim_get_address(
                            e,
                            &raw mut (*e).cmd,
                            5,
                            (*e).skip != 0,
                            skip_only,
                            0,
                            1,
                            error,
                        );
                        if (*e).cmd.is_null() {
                            return 0;
                        }
                        if nr == i32::MAX {
                            (*mods).tab =
                                current_tab_nr(reovim_base::live_state::current_tab()) + 1;
                        } else {
                            if nr < 0 || nr > current_tab_nr(None) {
                                *error = parser_error_text(0);
                                return 0;
                            }
                            (*mods).tab = nr + 1;
                        }
                    }
                    (*e).cmd = p;
                    continue;
                }
                b'v' => {
                    if !reovim_cmd_checkforcmd(&mut p, c"verbose".as_ptr().cast(), 4) {
                        break;
                    }
                    (*mods).verbose = if (*(*e).cmd).is_ascii_digit() {
                        let bytes = super::arguments::leading((*e).cmd, |b| b.is_ascii_digit());
                        parse_ascii_decimal(bytes).wrapping_add(1)
                    } else {
                        2
                    };
                    (*e).cmd = p;
                    continue;
                }
                _ => break,
            }
        }
        if plus {
            // The command gets longer, or becomes text outside the line.
            (*e).line_end = ptr::null_mut();
        }
        if !start.is_null() {
            if (*e).cmd > start {
                if plus {
                    let len = string_len(start);
                    ptr::copy(start, original, len);
                    ptr::copy_nonoverlapping(c" *+".as_ptr().cast::<u8>(), original.add(len), 4);
                } else {
                    ptr::copy(start, start.sub(5), (*e).cmd.offset_from(start) as usize);
                    (*e).cmd = (*e).cmd.sub(5);
                    ptr::copy_nonoverlapping(b":'<,'>".as_ptr(), (*e).cmd.sub(1), 6);
                }
            } else {
                (*e).cmd = if plus {
                    c"'<,'>+".as_ptr().cast_mut().cast()
                } else {
                    original
                };
            }
        } else if plus {
            (*e).cmd = dispatch_native::exmode_plus();
        }
        1
    }
}

const MODIFIERS: &[(&[u8], i32, bool, usize)] = &[
    (b"aboveleft\0", 3, true, 0),
    (b"belowright\0", 3, true, 1),
    (b"browse\0", 3, false, 2),
    (b"botright\0", 2, true, 3),
    (b"confirm\0", 4, false, 4),
    (b"keepmarks\0", 3, false, 5),
    (b"keepalt\0", 5, false, 6),
    (b"keeppatterns\0", 5, false, 7),
    (b"keepjumps\0", 5, false, 8),
    (b"horizontal\0", 3, true, 9),
    (b"lockmarks\0", 3, false, 11),
    (b"leftabove\0", 5, true, 0),
    (b"noautocmd\0", 3, false, 12),
    (b"noswapfile\0", 3, false, 13),
    (b"rightbelow\0", 6, true, 1),
    (b"sandbox\0", 3, false, 14),
    (b"unsilent\0", 3, false, 17),
    (b"vertical\0", 4, true, 18),
    (b"topleft\0", 2, true, 19),
];
/// The first letters of the names in `MODIFIERS`, one bit each: most commands have no modifier.
const MODIFIER_INITIALS: u32 = {
    let (mut set, mut i) = (0, 0);
    while i < MODIFIERS.len() {
        set |= 1 << (MODIFIERS[i].0[0] - b'a');
        i += 1;
    }
    set
};
fn may_be_modifier(first: u8) -> bool {
    first.is_ascii_lowercase() && MODIFIER_INITIALS & 1 << (first - b'a') != 0
}
/// # Safety
/// Address callbacks preserve Native search/mark state; buffer/window chains and Exarg remain live.
pub unsafe extern "C-unwind" fn reovim_parse_address(
    e: *mut Exarg,
    error: *mut *const u8,
    silent: bool,
) -> i32 {
    unsafe {
        let start = reovim_text_skipwhite((*e).cmd);
        if (*e).addr_count == 0 && (*start).is_ascii_alphabetic() {
            // No address starts with a letter: the range is the default one.
            (*e).cmd = start;
            (*e).line2 = reovim_cmd_default_range(e);
            (*e).line1 = (*e).line2;
            return 1;
        }
        let mut count = 1;
        let mut number;
        let mut check = false;
        let result = 'parse: {
            loop {
                (*e).line1 = (*e).line2;
                (*e).line2 = reovim_cmd_default_range(e);
                (*e).cmd = reovim_text_skipwhite((*e).cmd);
                number = reovim_get_address(
                    e,
                    &raw mut (*e).cmd,
                    (*e).addr_type,
                    (*e).skip != 0,
                    silent,
                    i32::from((*e).addr_count == 0),
                    count,
                    error,
                );
                count += 1;
                if (*e).cmd.is_null() {
                    break 'parse 0;
                }
                if number == i32::MAX {
                    match *(*e).cmd {
                        b'%' => {
                            (*e).cmd = (*e).cmd.add(1);
                            let addr = AddrDomain::from_raw((*e).addr_type);
                            match addr {
                                Some(AddrDomain::Lines | AddrDomain::Other) => {
                                    (*e).line1 = 1;
                                    (*e).line2 = lines();
                                }
                                Some(AddrDomain::Loaded) => {
                                    let mut b = *super::ranges::first_buffer();
                                    while !reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                        b,
                                    )
                                    .read(reovim_state::typed_refs::buf::NEXT)
                                    .is_null()
                                        && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                            b,
                                        )
                                        .read(reovim_state::typed_refs::buf::MEMFILE)
                                        .is_null()
                                    {
                                        b = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                                            .read(reovim_state::typed_refs::buf::NEXT);
                                    }
                                    (*e).line1 =
                                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                                            .read(reovim_state::typed_refs::buf::NUMBER);
                                    (*e).line2 = last_address(e, addr).unwrap_or_default();
                                }
                                Some(AddrDomain::Buffers) => {
                                    (*e).line1 =
                                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                            *super::ranges::first_buffer(),
                                        )
                                        .read(reovim_state::typed_refs::buf::NUMBER);
                                    (*e).line2 = last_address(e, addr).unwrap_or_default();
                                }
                                Some(AddrDomain::Windows | AddrDomain::Tabs) => {
                                    // No builtin command takes '%' with window/tab addresses.
                                    if (*e).cmdidx >= 0 {
                                        *error = parser_error_text(0);
                                        break 'parse 0;
                                    }
                                    (*e).line1 = 1;
                                    (*e).line2 = last_address(e, addr).unwrap_or_default();
                                }
                                Some(
                                    AddrDomain::Relative
                                    | AddrDomain::Unsigned
                                    | AddrDomain::Quickfix,
                                ) => {
                                    *error = parser_error_text(0);
                                    break 'parse 0;
                                }
                                Some(AddrDomain::Arguments) => {
                                    let len = win_arglist_len(super::ranges::cur_window());
                                    (*e).line1 = i32::from(len != 0);
                                    (*e).line2 = len;
                                }
                                Some(AddrDomain::Valid) => {
                                    (*e).line1 = 1;
                                    (*e).line2 = last_address(e, addr).unwrap_or(1);
                                }
                                // ADDR_NONE gives its error later if a range was found.
                                Some(AddrDomain::None) | None => {}
                            }
                            (*e).addr_count += 1;
                        }
                        b'*' => {
                            if AddrDomain::from_raw((*e).addr_type) != Some(AddrDomain::Lines) {
                                *error = parser_error_text(0);
                                break 'parse 0;
                            }
                            (*e).cmd = (*e).cmd.add(1);
                            if (*e).skip == 0 {
                                let mark = super::ex_docmd_retired::mark_get_visual(
                                    super::ranges::cur_buffer(),
                                    i32::from(b'<'),
                                );
                                if !native::mark_check(mark, error) {
                                    break 'parse 0;
                                }
                                assert!(!mark.is_null());
                                (*e).line1 = *mark
                                    .cast::<u8>()
                                    .add(native::MARK_LINE_OFFSET)
                                    .cast::<i32>();
                                let mark = super::ex_docmd_retired::mark_get_visual(
                                    super::ranges::cur_buffer(),
                                    i32::from(b'>'),
                                );
                                if !native::mark_check(mark, error) {
                                    break 'parse 0;
                                }
                                assert!(!mark.is_null());
                                (*e).line2 = *mark
                                    .cast::<u8>()
                                    .add(native::MARK_LINE_OFFSET)
                                    .cast::<i32>();
                                (*e).addr_count += 1;
                            }
                        }
                        _ => {}
                    }
                } else {
                    (*e).line2 = number;
                }
                (*e).addr_count += 1;
                if *(*e).cmd == b';' {
                    if (*e).skip == 0 {
                        (*cursor()).line = (*e).line2;
                        if (*e).line2 > 0 {
                            native::check_cursor(super::ranges::cur_window());
                        } else {
                            crate::value::window::host::check_cursor_col(
                                super::ranges::cur_window(),
                            );
                        }
                        check = true;
                    }
                } else if *(*e).cmd != b',' {
                    break;
                }
                (*e).cmd = (*e).cmd.add(1);
            }
            if (*e).addr_count == 1 {
                (*e).line1 = (*e).line2;
                if number == i32::MAX {
                    (*e).addr_count = 0;
                }
            }
            1
        };
        if check {
            native::check_cursor(super::ranges::cur_window());
        }
        result
    }
}
/// # Safety
/// Writable command storage, output structs and host globals obey the Native parse_cmdline contract.
pub unsafe extern "C-unwind" fn reovim_parse_cmdline(
    cmdline: *mut *mut u8,
    e: *mut Exarg,
    info: *mut ParseInfo,
    error: *mut *const u8,
) -> bool {
    // SAFETY: Caller passes valid `cmdline`, `e`, `info`, and `error` pointers on the editor thread.
    unsafe {
        let saved_return = super::ex_docmd_retired::ex_pressedreturn();
        let saved_cursor = *cursor();
        super::ex_docmd_retired::save_last_search_pattern();
        ptr::write_bytes(info, 0, 1);
        ptr::write_bytes(e, 0, 1);
        (*e).line1 = 1;
        (*e).line2 = 1;
        (*e).cmd = *cmdline;
        (*e).cmdlinep = cmdline;
        let original = (*e).cmd;
        let mods = ptr::addr_of_mut!((*info).modifiers);
        let result = 'parse: {
            let parsed = reovim_parse_modifiers(e, error, mods, false);
            let after = (*e).cmd;
            if parsed == 0 && after == original {
                break 'parse false;
            }
            let mut p = reovim_cmd_after_range(e.cast());
            if p.is_null() {
                *error = parser_error_text(1);
                break 'parse false;
            }
            reovim_cmd_set_address(e, p);
            if reovim_parse_address(e, error, true) == 0 {
                break 'parse false;
            }
            (*e).cmd = super::colon_white((*e).cmd, true);
            if *(*e).cmd == b'"' || (*(*e).cmd == 0 && (*e).addr_count == 0 && after == *cmdline) {
                break 'parse false;
            }
            if *(*e).cmd == 0 && (*e).cmdidx == id(21) {
                (*e).arg = (*e).cmd;
                if (*e).addr_count > 0 {
                    (*e).argt = id(22) as u32;
                } else {
                    (*e).argt = 0;
                    (*e).addr_type = 11;
                }
                break 'parse true;
            }
            if (*e).cmdidx == id(21) {
                let message = parser_error_text(2);
                let len = string_len(message)
                    .min(crate::command::ex_docmd_retired::filename_native::IO_SIZE - 1);
                ptr::copy_nonoverlapping(
                    message,
                    crate::command::ex_docmd_retired::filename_native::io(),
                    len,
                );
                *crate::command::ex_docmd_retired::filename_native::io().add(len) = 0;
                reovim_append_command(if after.is_null() { *cmdline } else { after });
                *error = crate::command::ex_docmd_retired::filename_native::io();
                break 'parse false;
            }
            (*e).forceit = i32::from(reovim_cmd_parse_bang(e.cast(), &mut p));
            if (*e).cmdidx >= 0 {
                (*e).argt = super::lookup::commands()[(*e).cmdidx as usize].flags;
            }
            (*e).arg = if (*e).cmdidx == id(23) {
                p
            } else {
                reovim_text_skipwhite(p)
            };
            if (*e).cmdidx == id(24) && (*e).forceit != 0 {
                (*e).forceit = 0;
            }
            if (*e).argt & id(25) as u32 != 0 {
                reovim_separate_nextcmd(e);
            } else if reovim_cmd_has_expr_args((*e).cmdidx) {
                let mut p = (*e).arg;
                while !matches!(*p, 0 | b'|' | b'\n') {
                    let before = p;
                    reovim_base::editor_globals::add_emsg_skip(1);
                    super::ex_docmd_retired::skip_expr((&raw mut p).cast(), ptr::null_mut());
                    reovim_base::editor_globals::add_emsg_skip(-1);
                    if p == before {
                        p = p.add(1);
                    }
                }
                if matches!(*p, b'|' | b'\n') {
                    (*e).nextcmd = reovim_cmd_check_nextcmd(p);
                    *p = 0;
                }
            }
            if (*e).argt & id(26) as u32 == 0 && (*e).forceit != 0 {
                *error = parser_error_text(3);
                break 'parse false;
            }
            if (*e).argt & id(22) as u32 == 0 && (*e).addr_count > 0 {
                *error = parser_error_text(4);
                break 'parse false;
            }
            if (*e).argt & id(27) as u32 != 0 && (*e).addr_count == 0 {
                reovim_cmd_all_range(e);
            }
            reovim_cmd_parse_register(e.cast());
            if reovim_cmd_parse_count(e, error, false) == 0 {
                break 'parse false;
            }
            if !(*e).nextcmd.is_null() {
                (*e).nextcmd = super::colon_white((*e).nextcmd, true);
            }
            (*info).file = (*e).argt & id(28) as u32 != 0;
            (*info).bar = (*e).argt & id(25) as u32 != 0;
            true
        };
        if !result {
            reovim_undo_cmdmod(mods);
        }
        super::ex_docmd_retired::set_ex_pressedreturn(saved_return);
        *cursor() = saved_cursor;
        super::ex_docmd_retired::restore_last_search_pattern();
        result
    }
}

/// Value of `.`, and the base of a bare `+N`/`-N`, in `domain` (nvim's `get_address()`).
fn current_address(e: *mut Exarg, domain: Option<AddrDomain>) -> i32 {
    // SAFETY: `e` is a valid `Exarg*` and current window/buffer/tab globals are initialized.
    unsafe {
        match domain {
            Some(AddrDomain::Lines | AddrDomain::Other) => (*cursor()).line,
            Some(AddrDomain::Windows) => reovim_cmd_current_window(super::ranges::cur_window()),
            Some(AddrDomain::Arguments) => {
                crate::command::ranges::live_window().read(reovim_state::typed_refs::win::ARG_INDEX)
                    + 1
            }
            Some(AddrDomain::Loaded | AddrDomain::Buffers) => {
                crate::command::ranges::live_buffer().read(reovim_state::typed_refs::buf::NUMBER)
            }
            Some(AddrDomain::Tabs) => current_tab_nr(reovim_base::live_state::current_tab()),
            Some(AddrDomain::Quickfix) => {
                crate::command::ex_docmd_retired::qf_get_cur_idx(e.cast()) as i32
            }
            Some(AddrDomain::Valid) => super::ex_docmd_retired::qf_get_cur_valid_idx(e.cast()),
            Some(AddrDomain::Relative) => 1,
            Some(AddrDomain::Unsigned | AddrDomain::None) | None => 0,
        }
    }
}

/// Value of `$` in `domain` (nvim's `get_address()`); `None` where `$` is not an address.
fn last_address(e: *mut Exarg, domain: Option<AddrDomain>) -> Option<i32> {
    // SAFETY: `e` is a valid `Exarg*` and buffer/window/tab/quickfix globals are initialized.
    unsafe {
        Some(match domain? {
            AddrDomain::Lines | AddrDomain::Other => lines(),
            AddrDomain::Windows => reovim_cmd_current_window(ptr::null()),
            AddrDomain::Arguments => win_arglist_len(super::ranges::cur_window()),
            AddrDomain::Loaded => {
                let mut b = *super::ranges::last_buffer();
                while reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::MEMFILE)
                    .is_null()
                {
                    let previous = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                        .read(reovim_state::typed_refs::buf::PREV);
                    if previous.is_null() {
                        break;
                    }
                    b = previous;
                }
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::NUMBER)
            }
            AddrDomain::Buffers => reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *super::ranges::last_buffer(),
            )
            .read(reovim_state::typed_refs::buf::NUMBER),
            AddrDomain::Tabs => current_tab_nr(None),
            // Every entry counts for ADDR_QUICKFIX; only valid entries (or, for
            // :cfdo/:lfdo, files) for ADDR_QUICKFIX_VALID.
            AddrDomain::Quickfix => (super::ex_docmd_retired::qf_get_size(e.cast()) as i32).max(1),
            AddrDomain::Valid => {
                (super::ex_docmd_retired::qf_get_valid_size(e.cast()) as i32).max(1)
            }
            AddrDomain::Relative | AddrDomain::Unsigned | AddrDomain::None => return None,
        })
    }
}
/// # Safety
/// Search and mark callbacks may switch the current window/buffer; cursor restoration reads live host state after each callback.
pub unsafe extern "C-unwind" fn reovim_get_address(
    e: *mut Exarg,
    output: *mut *mut u8,
    domain: i32,
    skip: bool,
    silent: bool,
    other: i32,
    address_count: i32,
    error: *mut *const u8,
) -> i32 {
    unsafe {
        use super::ranges::{reovim_cmd_addr_error, reovim_cmd_buffer_count};
        use crate::value::{
            expression::text::{reovim_getdigits, reovim_getdigits_int32},
            mbyte::Position,
        };
        let mut cmd = reovim_text_skipwhite(*output);
        let addr = AddrDomain::from_raw(domain);
        let mut line = i32::MAX;
        'address: loop {
            match *cmd {
                b'.' | b'$' => {
                    let last = *cmd == b'$';
                    cmd = cmd.add(1);
                    if matches!(
                        addr,
                        Some(AddrDomain::Relative | AddrDomain::Unsigned | AddrDomain::None)
                    ) {
                        *error = reovim_cmd_addr_error(domain);
                        cmd = ptr::null_mut();
                        break;
                    }
                    line = if last {
                        last_address(e, addr).unwrap_or(line)
                    } else {
                        current_address(e, addr)
                    };
                }
                b'\'' => {
                    cmd = cmd.add(1);
                    if *cmd == 0 {
                        cmd = ptr::null_mut();
                        break;
                    }
                    if addr != Some(AddrDomain::Lines) {
                        *error = reovim_cmd_addr_error(domain);
                        cmd = ptr::null_mut();
                        break;
                    }
                    if skip {
                        cmd = cmd.add(1);
                    } else {
                        let flag = if other != 0 && *cmd.add(1) == 0 {
                            id(29)
                        } else {
                            id(30)
                        };
                        let mark = native::mark_get(
                            super::ranges::cur_buffer(),
                            super::ranges::cur_window(),
                            ptr::null_mut(),
                            flag,
                            i32::from(*cmd as i8),
                        );
                        cmd = cmd.add(1);
                        if !mark.is_null()
                            && *mark
                                .cast::<u8>()
                                .add(native::MARK_NUMBER_OFFSET)
                                .cast::<i32>()
                                != crate::command::ranges::live_buffer()
                                    .read(reovim_state::typed_refs::buf::NUMBER)
                        {
                            super::ex_docmd_retired::mark_move_to(mark.cast(), 0);
                            line = (*cursor()).line;
                        } else {
                            if !native::mark_check(mark, error) {
                                cmd = ptr::null_mut();
                                break;
                            }
                            assert!(!mark.is_null());
                            line = *mark
                                .cast::<u8>()
                                .add(native::MARK_LINE_OFFSET)
                                .cast::<i32>();
                        }
                    }
                }
                b'/' | b'?' => {
                    let direction = i32::from(*cmd);
                    cmd = cmd.add(1);
                    if addr != Some(AddrDomain::Lines) {
                        *error = reovim_cmd_addr_error(domain);
                        cmd = ptr::null_mut();
                        break;
                    }
                    if skip {
                        cmd = native::skip_regexp(
                            cmd,
                            direction,
                            i32::from(crate::options::magic_isset()),
                        );
                        if i32::from(*cmd) == direction {
                            cmd = cmd.add(1);
                        }
                    } else {
                        let saved = *cursor();
                        if line > 0 && line != i32::MAX {
                            (*cursor()).line = line.min(lines());
                        }
                        (*cursor()).col = if direction == i32::from(b'/') && (*cursor()).line > 0 {
                            id(31)
                        } else {
                            0
                        };
                        reovim_base::editor_globals::set_searchcmdlen(0);
                        let flags = if silent { id(32) } else { id(33) | id(34) };
                        if super::ex_docmd_retired::do_search(
                            ptr::null_mut(),
                            direction,
                            direction,
                            cmd,
                            string_len(cmd),
                            1,
                            flags,
                            ptr::null_mut(),
                        ) == 0
                        {
                            *cursor() = saved;
                            cmd = ptr::null_mut();
                            break;
                        }
                        line = (*cursor()).line;
                        *cursor() = saved;
                        cmd = cmd.add(reovim_base::editor_globals::searchcmdlen() as usize);
                    }
                }
                b'\\' => {
                    cmd = cmd.add(1);
                    if addr != Some(AddrDomain::Lines) {
                        *error = reovim_cmd_addr_error(domain);
                        cmd = ptr::null_mut();
                        break;
                    }
                    let pattern = match *cmd {
                        b'&' => id(35),
                        b'?' | b'/' => id(36),
                        _ => {
                            *error = parser_error_text(5);
                            cmd = ptr::null_mut();
                            break;
                        }
                    };
                    if !skip {
                        let mut pos = Position {
                            line: if line != i32::MAX {
                                line
                            } else {
                                (*cursor()).line
                            },
                            col: if *cmd != b'?' { id(31) } else { 0 },
                            extra: 0,
                        };
                        let direction = if *cmd == b'?' { id(37) } else { id(38) };
                        if super::ex_docmd_retired::searchit(
                            super::ranges::cur_window(),
                            super::ranges::cur_buffer(),
                            &mut pos,
                            ptr::null_mut(),
                            direction,
                            c"".as_ptr().cast_mut().cast(),
                            0,
                            1,
                            id(34),
                            pattern,
                            ptr::null_mut(),
                        ) != 0
                        {
                            line = pos.line;
                        } else {
                            cmd = ptr::null_mut();
                            break;
                        }
                    }
                    cmd = cmd.add(1);
                }
                _ => {
                    if (*cmd).is_ascii_digit() {
                        line = reovim_getdigits(&mut cmd, false, 0) as i32;
                    }
                }
            }
            loop {
                cmd = reovim_text_skipwhite(cmd);
                if !matches!(*cmd, b'-' | b'+') && !(*cmd).is_ascii_digit() {
                    break;
                }
                if line == i32::MAX {
                    line = current_address(e, addr);
                }
                let sign = if (*cmd).is_ascii_digit() {
                    b'+'
                } else {
                    let c = *cmd;
                    cmd = cmd.add(1);
                    c
                };
                let delta = if !(*cmd).is_ascii_digit() {
                    1
                } else {
                    let n = reovim_getdigits_int32(&mut cmd, false, i32::MAX);
                    if n == i32::MAX {
                        *error = parser_error_text(6);
                        cmd = ptr::null_mut();
                        break 'address;
                    }
                    n
                };
                if addr == Some(AddrDomain::Relative) {
                    *error = parser_error_text(0);
                    cmd = ptr::null_mut();
                    break 'address;
                }
                if matches!(addr, Some(AddrDomain::Loaded | AddrDomain::Buffers)) {
                    line = reovim_cmd_buffer_count(
                        domain,
                        line,
                        if sign == b'-' { -delta } else { delta },
                    );
                } else {
                    if addr == Some(AddrDomain::Lines)
                        && matches!(sign, b'-' | b'+')
                        && address_count >= 2
                    {
                        crate::command::ex_docmd_retired::hasFolding(
                            super::ranges::cur_window().cast(),
                            line,
                            ptr::null_mut(),
                            &mut line,
                        );
                    }
                    if sign == b'-' {
                        line = line.wrapping_sub(delta);
                    } else {
                        if line >= 0 && delta >= i32::MAX - line {
                            *error = parser_error_text(6);
                            cmd = ptr::null_mut();
                            break 'address;
                        }
                        line = line.wrapping_add(delta);
                    }
                }
            }
            if !matches!(*cmd, b'/' | b'?') {
                break;
            }
        }
        *output = cmd;
        line
    }
}

/// # Safety
/// Command is NUL terminated; message callbacks follow Native display ordering.
pub unsafe extern "C-unwind" fn reovim_verify_command(cmd: *const u8) {
    unsafe {
        if core::ffi::CStr::from_ptr(cmd.cast()).to_bytes() != b"smile" {
            return;
        }
        for text in SMILE {
            native::message(text.as_ptr(), id(39));
        }
    }
}
const SMILE:&[&[u8]]=&[
b" #xxn`          #xnxx`        ,+x@##@Mz;`        .xxxxxxxxxnz+,      znnnnnnnnnnnnnnnn.\0",
b" n###z          x####`      :x##########W+`      ,#############M;    W################.\0",
b" n####;         x####`    `z##############W:     ,################   W################.\0",
b" n####W.        x####`   ,W#################+    ,#################  W################.\0",
b" n#####n        x####`   @###################    ,#################i W################.\0",
b" n######i       x####`  .#########@W@########*   ,#################W`W################.\0",
b" n######@.      x####`  x######W*.  `;n#######:  ,####x,,,,:*M######iW###@:,,,,,,,,,,,`\0",
b" n#######n      x####` *######+`       :M#####M  ,####n      `x#####xW###@`\0",
b" n########*     x####``@####@;          `x#####i ,####n       ,#####@W###@`\0",
b" n########@     x####`*#####i            `M####M ,####n        x#########@`\0",
b" n#########     x####`M####z              :#####:,####n        z#########@`\0",
b" n#########*    x####,#####.               n####+,####n        n#########@`\0",
b" n####@####@,   x####i####x                ;####x,####n       `W#####@####+++++++++++i\0",
b" n####*#####M`  x#########*                `####@,####n       i#####MW###############W\0",
b" n####.######+  x####z####;                 W####,####n      i@######W###############W\0",
b" n####.`W#####: x####n####:                 M####:####@nnnnnW#######,W###############W\0",
b" n####. :#####M`x####z####;                 W####,#################z W###############W\0",
b" n####.  #######x#########*                `####W,################W` W###############W\0",
b" n####.  `M#####W####i####x                ;####x,###############W,  W####+**********i\0",
b" n####.   ,##########,#####.               n####+,##############n.   W###@`\0",
b" n####.    ##########`M####z              :#####:,###########Wz:     W###@`\0",
b" n####.    x#########`*#####i            `M####M ,####x.....`        W###@`\0",
b" n####.    ,@########``@####@;          `x#####i ,####n              W###@`\0",
b" n####.     *########` *#####@+`       ,M#####M  ,####n              W###@`\0",
b" n####.      x#######`  x######W*.  `;n######@:  ,####n              W###@,,,,,,,,,,,,`\0",
b" n####.      .@######`  .#########@W@########*   ,####n              W################,\0",
b" n####.       i######`   @###################    ,####n              W################,\0",
b" n####.        n#####`   ,W#################+    ,####n              W################,\0",
b" n####.        .@####`    .n##############W;     ,####n              W################,\0",
b" n####.         i####`      :x##########W+`      ,####n              W################,\0",
b" +nnnn`          +nnn`        ,+x@##@Mz;`        .nnnn+              zxxxxxxxxxxxxxxxx.\0",
b" \0",
b"                                                                                   ,+M@#Mi\0",
b"                                                                                 .z########\0",
b"                                                                                i@#########i\0",
b"                                                                              `############W`\0",
b"                                                                             `n#############i\0",
b"                                                                            `n##############n\0",
b"     ``                                                                     z###############@`\0",
b"    `W@z,                                                                  ##################,\0",
b"    *#####`                                                               i############@x@###i\0",
b"    ######M.                                                             :#############n`,W##+\0",
b"    +######@:                                                           .W#########M@##+  *##z\0",
b"    :#######@:                                                         `x########@#x###*  ,##n\0",
b"    `@#######@;                                                        z#########M*@nW#i  .##x\0",
b"     z########@i                                                      *###########WM#@#,  `##x\0",
b"     i##########+                                                    ;###########*n###@   `##x\0",
b"     `@#MM#######x,                                                 ,@#########zM,`z##M   `@#x\0",
b"      n##M#W#######n.               `.:i*+#zzzz##+i:.`             ,W#########Wii,`n@#@` n@##n\0",
b"      ;###@#x#######n         `,i#nW@#####@@WWW@@####@Mzi.        ,W##########@z.. ;zM#+i####z\0",
b"       x####nz########    .;#x@##@Wn#*;,.`      ``,:*#x@##M+,    ;@########xz@WM+#` `n@#######\0",
b"       ,@####M########xi#@##@Mzi,`                     .+x###Mi:n##########Mz```.:i  *@######*\0",
b"        *#####W#########ix+:`                             :n#############z:       `*.`M######i\0",
b"        i#W##nW@+@##@#M@;                                   ;W@@##########W,        i`x@#####,\0",
b"        `@@n@Wn#@iMW*#*:                                     `iz#z@######x.           M######`\0",
b"         z##zM###x`*, .`                                          `iW#####W;:`        +#####M\0",
b"         ,###nn##n`                                                ,#####x;`        ,;@######\0",
b"          x###xz#.                                                   in###+        `:######@.\0",
b"          ;####n+                                                    `Mnx##xi`   , zM#######\0",
b"          `W####+                i.                                   `.+x###@#. :n,z######:\0",
b"           z####@`              ;#:                                     .ii@###@;.*M*z####@`\0",
b"           i####M         `   `i@#,           ::                           +#n##@+@##W####n\0",
b"           :####x    ,i. ##xzM###@`     i.   .@@,                           .z####x#######*\0",
b"           ,###W;   i##Wz#########     :##   z##n                           ,@########x###:\0",
b"            n##n   `W###########M`;n,  i#x  ,###@i                           *W########W#@`\0",
b"           .@##+  `x###########@. z#+ .M#W``x#####n`                         `;#######@z#x\0",
b"           n###z :W############@  z#*  @##xM#######@n;                        `########nW+\0",
b"          ;####nW##############W :@#* `@#############*                        :########z@i`\0",
b"          M##################### M##:  @#############@:                       *W########M#\0",
b"         ;#####################i.##x`  W#############W,                       :n########zx\0",
b"         x####################@.`x;    @#############z.                       .@########W#\0",
b"        ,######################`       W###############x*,`                    W######zM#i\0",
b"        #######################:       z##################@x+*#zzi            `@#########.\0",
b"        W########W#z#M#########;       *##########################z            :@#######@`\0",
b"       `@#######x`;#z ,x#######;       z###########M###xnM@########*            :M######@\0",
b"       i########, x#@`  z######;       *##########i *#@`  `+########+`            n######.\0",
b"       n#######@` M##,  `W#####.       *#########z  ###;    z########M:           :W####n\0",
b"       M#######M  n##.   x####x        `x########:  z##+    M#########@;           .n###+\0",
b"       W#######@` :#W   `@####:         `@######W   i###   ;###########@.            n##n\0",
b"       W########z` ,,  .x####z           @######@`  `W#;  `W############*            *###;\0",
b"      `@#########Mi,:*n@####W`           W#######*   ..  `n#############i            i###x\0",
b"      .#####################z           `@#######@*`    .x############n:`            ;####.\0",
b"      :####################x`,,`        `W#########@x#+#@#############i              ,####:\0",
b"      ;###################x#@###xi`      *############################:              `####i\0",
b"      i##################+########M,      x##########################@`               W###i\0",
b"      *################@; @########@,     .W#########################@                x###:\0",
b"      .+M#############z.  M#########x      ,W########################@`               ####.\0",
b"      *M*;z@########x:    :W#######i        .M########################i               i###:\0",
b"      *##@z;#@####x:        :z###@i          `########################x               .###;\0",
b"      *#####n;#@##            ;##*             ,x#####################@`               W##*\0",
b"      *#######n;*            :M##W*,             *W####################`               n##z\0",
b"      i########@.         ,*n#######M*`           `###################M                *##M\0",
b"      i########n        `z#####@@#####Wi            ,M################;                ,##@`\0",
b"      ;WMWW@###*       .x##@ni.``.:+zW##z`           `n##############z                  @##,\0",
b"      .*++*i;;;.      .M#@+`          .##n            `x############x`                  n##i\0",
b"      :########*      x#W,              *#+            *###########M`                   +##+\0",
b"      ,#########     :#@:                ##:           #nzzzzzzzzzz.                    :##x\0",
b"      .#####Wz+`     ##+                 `MM`          .znnnnnnnnn.                     `@#@`\0",
b"      `@@ni;*nMz`    @W`                  :#+           .x#######n                       x##,\0",
b"       i;z@#####,   .#*                    z#:           ;;;*zW##;                       ###i\0",
b"       z########:   :#;                    `Wx          +###Wni;n.                       ;##z\0",
b"       n########W:  .#*                     ,#,        ;#######@+                        `@#M\0",
b"      .###########n;.MM                      n*        ;iM#######*                        x#@`\0",
b"      :#############@;;                      .n`      ,#W*iW#####W`                       +##,\0",
b"      ,##############.                        ix.    `x###M;#######                       ,##i\0",
b"      .#############@`                         x@n**#W######z;M###@.                       W##\0",
b"      .##############W:                        .x############@*;zW#;                       z#x\0",
b"      ,###############@;                        `##############@n*;.                       i#@\0",
b"      ,#################i                         :n##############W`                       .##,\0",
b"      ,###################`                         .+W##########W,                        `##i\0",
b"      :###################@zi,`                        ;zM@@@WMn*`                          @#z\0",
b"      :#######################@x+*i;;:i#M,                 ``                               M#W\0",
b"      ;################################@x.                                                  n##,\0",
b"      i#####################@W@@@@Wxz*:`                                                    *##+\0",
b"      *######################+```                                                           :##M\0",
b"      ########################M;                                                            `@##,\0",
b"      z#########################x,                                                           z###\0",
b"      n###########################n:                                                         ;##W`\0",
b"      x#############################Mz#++##*                                                 `W##i\0",
b"      M####################################@`                                                 ###x\0",
b"      W#####################################`                                                 .###,\0",
b"      @####################################M                                                   n##z\0",
b"      @##################z*i@WMMMx#x@#####,.                                                   :##@.\0",
b"     `#####################@xi`     `::,*                                                       x##+\0",
b"     .#####################@#M.                                                                 ;##@`\0",
b"     ,#####################:.                                                                    M##i\0",
b"     ;###################ni`                                                                     i##M\0",
b"     *#################W#`                                                                       `W##,\0",
b"     z#################@Wx+.                                                                      +###\0",
b"     x######################z.                                                                    .@#@`\0",
b"    `@#######################@;                                                                    z##;\0",
b"    :##########################:                                                                   :##z\0",
b"    +#########################W#                                                                    M#W\0",
b"    W################@n+*i;:,`                                                                      +##,\0",
b"   :##################WMxz+,                                                                        ,##i\0",
b"   n#######################W..,                                                                      W##\0",
b"  +#########################WW@+. .:.                                                                z#x\0",
b" `@#############################@@###:                                                               *#W\0",
b" #################################Wz:                                                                :#@\0",
b",@###############################i                                                                   .##\0",
b"n@@@@@@@#########################+                                                                   `##\0",
b"`      `.:.`.,:iii;;;;;;;;iii;;;:`       `.``                                                        `nW\0",
];

#[cfg(test)]
mod tests {
    use super::parse_ascii_decimal;

    #[test]
    fn parse_ascii_decimal_handles_prefixes_and_non_digits() {
        assert_eq!(parse_ascii_decimal(b""), 0);
        assert_eq!(parse_ascii_decimal(b"verbose"), 0);
        assert_eq!(parse_ascii_decimal(b"0"), 0);
        assert_eq!(parse_ascii_decimal(b"15verbose"), 15);
        assert_eq!(parse_ascii_decimal(b"0042 foo"), 42);
    }
}
