//! Command parsing composes Rust byte kernels while borrowing Native search and mark state.
use super::{
    arguments::{
        reovim_cmd_check_nextcmd, reovim_cmd_checkforcmd, reovim_cmd_has_expr_args,
        reovim_cmd_parse_bang, reovim_cmd_parse_register,
    },
    dispatch::{DispatchHost, NativeModifiers, reovim_undo_cmdmod},
    filename::{reovim_append_command, reovim_separate_nextcmd},
    lines::reovim_cmd_getline_equal,
    lookup::reovim_cmd_after_range,
    normal::NormalCommandHost,
    operations::cursor,
    ranges::{
        Exarg, lines, read, reovim_cmd_all_range, reovim_cmd_current_tab,
        reovim_cmd_current_window, reovim_cmd_default_range, reovim_cmd_parse_count,
        reovim_cmd_set_address,
    },
    substitution::reovim_vimgrep_pattern,
};
use crate::{
    allocation::reovim_xstrdup, garray::string_len, regex::Prog, text::reovim_text_skipwhite,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct ParseInfo {
    pub modifiers: NativeModifiers,
    pub file: bool,
    pub bar: bool,
}
#[repr(C)]
pub struct ParserHost {
    pub dispatch: *const DispatchHost,
    pub normal: *const NormalCommandHost,
    pub ids: *const i32,
    pub skip_flags: *const u8,
    pub skip_count: usize,
    pub pressed_return: *mut bool,
    pub message_skip: *mut i32,
    pub ex_getter: *const c_void,
    pub compile: unsafe extern "C-unwind" fn(*mut u8, i32) -> *mut Prog,
    pub visual_mark: unsafe extern "C" fn(*mut c_void, i32) -> *mut c_void,
    pub mark_check: unsafe extern "C" fn(*mut c_void, *mut *const u8) -> bool,
    pub mark_line_offset: usize,
    pub check_cursor: unsafe extern "C" fn(*mut c_void),
    pub save_search: unsafe extern "C" fn(),
    pub restore_search: unsafe extern "C" fn(),
    pub mark_get:
        unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, *mut c_void, i32, i32) -> *mut c_void,
    pub mark_move: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub mark_number_offset: usize,
    pub buffer_handle_offset: usize,
    pub skip_regexp: unsafe extern "C" fn(*mut u8, i32, i32) -> *mut u8,
    pub search_length: *mut i32,
    pub search: unsafe extern "C-unwind" fn(
        *mut c_void,
        i32,
        i32,
        *mut u8,
        usize,
        i32,
        i32,
        *mut c_void,
    ) -> i32,
    pub search_at: unsafe extern "C-unwind" fn(
        *mut c_void,
        *mut c_void,
        *mut crate::value::mbyte::Position,
        *mut crate::value::mbyte::Position,
        i32,
        *mut u8,
        usize,
        i32,
        i32,
        i32,
        *mut c_void,
    ) -> i32,
    pub message: unsafe extern "C-unwind" fn(*const u8, i32) -> bool,
    pub quickfix_size: unsafe extern "C" fn(*mut Exarg) -> usize,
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
unsafe fn parse_c_atoi(mut p: *const u8) -> i32 {
    unsafe {
        let mut acc: i64 = 0;
        while (*p).is_ascii_digit() {
            acc = acc.wrapping_mul(10).wrapping_add(i64::from(*p - b'0'));
            p = p.add(1);
        }
        acc as i32
    }
}
unsafe fn id(h: &ParserHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
fn ends(c: u8) -> bool {
    matches!(c, 0 | b'|' | b'"' | b'\n')
}
/// # Safety
/// The host command identifiers describe the live Native command table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_skip_command(e: *const Exarg, host: *const ParserHost) -> bool {
    unsafe {
        (*e).skip != 0
            && ((*e).cmdidx < 0
                || (*e).cmdidx as usize >= (*host).skip_count
                || *(*host).skip_flags.add((*e).cmdidx as usize) == 0)
    }
}
/// # Safety
/// Command storage permits the original visual-range rewrite; modifiers are writable and search callbacks may reenter Native.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_parse_modifiers(
    e: *mut Exarg,
    error: *mut *const u8,
    mods: *mut NativeModifiers,
    skip_only: bool,
    host: *const ParserHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let d = &*h.dispatch;
        let n = &*h.normal;
        let r = &*d.range;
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
                && *d.exmode
                && reovim_cmd_getline_equal((*e).ea_getline, (*e).cookie, h.ex_getter, n.lines)
                && (*cursor(&*d.operations)).line < lines(r)
            {
                (*e).cmd = d.exmode_plus;
                plus = true;
                if !skip_only {
                    *h.pressed_return = true;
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
                        *h.pressed_return = true;
                    }
                    return 0;
                }
                _ => {}
            }
            let mut p = super::reovim_ex_range((*e).cmd, ptr::null_mut(), 0);
            // Ordered rules preserve abbreviation precedence without allocating or crossing C for byte parsing.
            let mut matched = false;
            for (name, min, split, index) in MODIFIERS {
                if *p == name[0] && reovim_cmd_checkforcmd(&raw mut (*e).cmd, name.as_ptr(), *min) {
                    if *split {
                        (*mods).split |= id(h, *index);
                    } else {
                        (*mods).flags |= id(h, *index);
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
                        (*d.filename).substitution,
                    );
                    if p.is_null() || *p == 0 {
                        break;
                    }
                    if !skip_only {
                        (*mods).filter_pattern =
                            reovim_xstrdup(pattern, (*(*r.lookup).arguments).allocation);
                        let prog = (h.compile)(pattern, id(h, 20));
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
                    (*mods).flags |= id(h, 10);
                    continue;
                }
                b's' => {
                    if !reovim_cmd_checkforcmd(&raw mut (*e).cmd, c"silent".as_ptr().cast(), 3) {
                        break;
                    }
                    (*mods).flags |= id(h, 15);
                    if *(*e).cmd == b'!' && !matches!(*(*e).cmd.sub(1), b' ' | b'\t') {
                        (*e).cmd = reovim_text_skipwhite((*e).cmd.add(1));
                        (*mods).flags |= id(h, 16);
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
                            h,
                        );
                        if (*e).cmd.is_null() {
                            return 0;
                        }
                        if nr == i32::MAX {
                            (*mods).tab = reovim_cmd_current_tab(*r.tab, r) + 1;
                        } else {
                            if nr < 0 || nr > reovim_cmd_current_tab(ptr::null(), r) {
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
                        parse_c_atoi((*e).cmd).wrapping_add(1)
                    } else {
                        2
                    };
                    (*e).cmd = p;
                    continue;
                }
                _ => break,
            }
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
            (*e).cmd = d.exmode_plus;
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
/// # Safety
/// Address callbacks preserve Native search/mark state; buffer/window chains and Exarg remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_parse_address(
    e: *mut Exarg,
    error: *mut *const u8,
    silent: bool,
    host: *const ParserHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let d = &*h.dispatch;
        let r = &*d.range;
        let mut count = 1;
        let mut number;
        let mut check = false;
        let result = 'parse: {
            loop {
                (*e).line1 = (*e).line2;
                (*e).line2 = reovim_cmd_default_range(e, r);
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
                    h,
                );
                count += 1;
                if (*e).cmd.is_null() {
                    break 'parse 0;
                }
                if number == i32::MAX {
                    match *(*e).cmd {
                        b'%' => {
                            (*e).cmd = (*e).cmd.add(1);
                            match (*e).addr_type {
                                0 | 10 => {
                                    (*e).line1 = 1;
                                    (*e).line2 = lines(r);
                                }
                                3 => {
                                    let mut b = *r.first_buffer;
                                    while !read::<*mut c_void>(b, 0, r).is_null()
                                        && read::<*mut c_void>(b, 2, r).is_null()
                                    {
                                        b = read(b, 0, r);
                                    }
                                    (*e).line1 = read(b, 3, r);
                                    b = *r.last_buffer;
                                    while !read::<*mut c_void>(b, 1, r).is_null()
                                        && read::<*mut c_void>(b, 2, r).is_null()
                                    {
                                        b = read(b, 1, r);
                                    }
                                    (*e).line2 = read(b, 3, r);
                                }
                                4 => {
                                    (*e).line1 = read(*r.first_buffer, 3, r);
                                    (*e).line2 = read(*r.last_buffer, 3, r);
                                }
                                1 | 5 => {
                                    if (*e).cmdidx >= 0 {
                                        *error = parser_error_text(0);
                                        break 'parse 0;
                                    }
                                    (*e).line1 = 1;
                                    (*e).line2 = if (*e).addr_type == 1 {
                                        reovim_cmd_current_window(ptr::null(), r)
                                    } else {
                                        reovim_cmd_current_tab(ptr::null(), r)
                                    };
                                }
                                6 | 9 | 8 => {
                                    *error = parser_error_text(0);
                                    break 'parse 0;
                                }
                                2 => {
                                    let len = read::<i32>(read(*r.window, 8, r), 9, r);
                                    (*e).line1 = i32::from(len != 0);
                                    (*e).line2 = len;
                                }
                                7 => {
                                    (*e).line1 = 1;
                                    let size = (r.quickfix_size)(e) as i32;
                                    (*e).line2 = if size == 0 { 1 } else { size };
                                }
                                _ => {}
                            }
                            (*e).addr_count += 1;
                        }
                        b'*' => {
                            if (*e).addr_type != 0 {
                                *error = parser_error_text(0);
                                break 'parse 0;
                            }
                            (*e).cmd = (*e).cmd.add(1);
                            if (*e).skip == 0 {
                                let mark = (h.visual_mark)(*r.buffer, i32::from(b'<'));
                                if !(h.mark_check)(mark, error) {
                                    break 'parse 0;
                                }
                                assert!(!mark.is_null());
                                (*e).line1 =
                                    *mark.cast::<u8>().add(h.mark_line_offset).cast::<i32>();
                                let mark = (h.visual_mark)(*r.buffer, i32::from(b'>'));
                                if !(h.mark_check)(mark, error) {
                                    break 'parse 0;
                                }
                                assert!(!mark.is_null());
                                (*e).line2 =
                                    *mark.cast::<u8>().add(h.mark_line_offset).cast::<i32>();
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
                        (*cursor(&*d.operations)).line = (*e).line2;
                        if (*e).line2 > 0 {
                            (h.check_cursor)(*r.window);
                        } else {
                            (*crate::host_tables::window()).check_cursor_col(*r.window);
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
            (h.check_cursor)(*r.window);
        }
        result
    }
}
/// # Safety
/// Writable command storage, output structs and host globals obey the Native parse_cmdline contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_parse_cmdline(
    cmdline: *mut *mut u8,
    e: *mut Exarg,
    info: *mut ParseInfo,
    error: *mut *const u8,
    host: *const ParserHost,
) -> bool {
    unsafe {
        let h = &*host;
        let d = &*h.dispatch;
        let r = &*d.range;
        let f = &*d.filename;
        let a = (*r.lookup).arguments;
        let saved_return = *h.pressed_return;
        let saved_cursor = *cursor(&*d.operations);
        (h.save_search)();
        ptr::write_bytes(info, 0, 1);
        ptr::write_bytes(e, 0, 1);
        (*e).line1 = 1;
        (*e).line2 = 1;
        (*e).cmd = *cmdline;
        (*e).cmdlinep = cmdline;
        let original = (*e).cmd;
        let mods = ptr::addr_of_mut!((*info).modifiers);
        let result = 'parse: {
            let parsed = reovim_parse_modifiers(e, error, mods, false, h);
            let after = (*e).cmd;
            if parsed == 0 && after == original {
                break 'parse false;
            }
            let mut p = reovim_cmd_after_range(e.cast(), r.lookup);
            if p.is_null() {
                *error = parser_error_text(1);
                break 'parse false;
            }
            reovim_cmd_set_address(e, p, r);
            if reovim_parse_address(e, error, true, h) == 0 {
                break 'parse false;
            }
            (*e).cmd = super::colon_white((*e).cmd, true);
            if *(*e).cmd == b'"' || (*(*e).cmd == 0 && (*e).addr_count == 0 && after == *cmdline) {
                break 'parse false;
            }
            if *(*e).cmd == 0 && (*e).cmdidx == id(h, 21) {
                (*e).arg = (*e).cmd;
                if (*e).addr_count > 0 {
                    (*e).argt = id(h, 22) as u32;
                } else {
                    (*e).argt = 0;
                    (*e).addr_type = 11;
                }
                break 'parse true;
            }
            if (*e).cmdidx == id(h, 21) {
                let message = parser_error_text(2);
                let len = string_len(message).min(f.io_size - 1);
                ptr::copy_nonoverlapping(message, f.io, len);
                *f.io.add(len) = 0;
                reovim_append_command(if after.is_null() { *cmdline } else { after }, f);
                *error = f.io;
                break 'parse false;
            }
            (*e).forceit = i32::from(reovim_cmd_parse_bang(e.cast(), &mut p, a));
            if (*e).cmdidx >= 0 {
                (*e).argt = (*(*r.lookup).commands.add((*e).cmdidx as usize)).flags;
            }
            (*e).arg = if (*e).cmdidx == id(h, 23) {
                p
            } else {
                reovim_text_skipwhite(p)
            };
            if (*e).cmdidx == id(h, 24) && (*e).forceit != 0 {
                (*e).forceit = 0;
            }
            if (*e).argt & id(h, 25) as u32 != 0 {
                reovim_separate_nextcmd(e, f);
            } else if reovim_cmd_has_expr_args((*e).cmdidx, a) {
                let mut p = (*e).arg;
                while !matches!(*p, 0 | b'|' | b'\n') {
                    let before = p;
                    *h.message_skip += 1;
                    (f.skip_expression)(&mut p, ptr::null_mut());
                    *h.message_skip -= 1;
                    if p == before {
                        p = p.add(1);
                    }
                }
                if matches!(*p, b'|' | b'\n') {
                    (*e).nextcmd = reovim_cmd_check_nextcmd(p);
                    *p = 0;
                }
            }
            if (*e).argt & id(h, 26) as u32 == 0 && (*e).forceit != 0 {
                *error = parser_error_text(3);
                break 'parse false;
            }
            if (*e).argt & id(h, 22) as u32 == 0 && (*e).addr_count > 0 {
                *error = parser_error_text(4);
                break 'parse false;
            }
            if (*e).argt & id(h, 27) as u32 != 0 && (*e).addr_count == 0 {
                reovim_cmd_all_range(e, r);
            }
            reovim_cmd_parse_register(e.cast(), a);
            if reovim_cmd_parse_count(e, error, false, r) == 0 {
                break 'parse false;
            }
            if !(*e).nextcmd.is_null() {
                (*e).nextcmd = super::colon_white((*e).nextcmd, true);
            }
            (*info).file = (*e).argt & id(h, 28) as u32 != 0;
            (*info).bar = (*e).argt & id(h, 25) as u32 != 0;
            true
        };
        if !result {
            reovim_undo_cmdmod(mods, d);
        }
        *h.pressed_return = saved_return;
        *cursor(&*d.operations) = saved_cursor;
        (h.restore_search)();
        result
    }
}

crate::foundations::layout!(
    reovim_ex_parse_info_layout,
    ParseInfo {
        modifiers,
        file,
        bar
    }
);
unsafe fn current_address(e: *mut Exarg, domain: i32, h: &ParserHost) -> i32 {
    unsafe {
        let d = &*h.dispatch;
        let r = &*d.range;
        match domain {
            0 | 10 => (*cursor(&*d.operations)).line,
            1 => reovim_cmd_current_window(*r.window, r),
            2 => read::<i32>(*r.window, 7, r) + 1,
            3 | 4 => read(*r.buffer, 3, r),
            5 => reovim_cmd_current_tab(*r.tab, r),
            8 => (r.quickfix_index)(e) as i32,
            7 => (r.quickfix_valid_index)(e),
            6 => 1,
            _ => 0,
        }
    }
}
/// # Safety
/// Search and mark callbacks may switch the current window/buffer; cursor restoration reads live host state after each callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_get_address(
    e: *mut Exarg,
    output: *mut *mut u8,
    domain: i32,
    skip: bool,
    silent: bool,
    other: i32,
    address_count: i32,
    error: *mut *const u8,
    host: *const ParserHost,
) -> i32 {
    unsafe {
        use super::ranges::{reovim_cmd_addr_error, reovim_cmd_buffer_count};
        use crate::value::{
            expression::text::{reovim_getdigits, reovim_getdigits_int32},
            mbyte::Position,
        };
        let h = &*host;
        let d = &*h.dispatch;
        let r = &*d.range;
        let mut cmd = reovim_text_skipwhite(*output);
        let mut line = i32::MAX;
        'address: loop {
            match *cmd {
                b'.' | b'$' => {
                    let last = *cmd == b'$';
                    cmd = cmd.add(1);
                    if matches!(domain, 11 | 6 | 9) {
                        *error = reovim_cmd_addr_error(domain, r);
                        cmd = ptr::null_mut();
                        break;
                    }
                    line = if !last {
                        current_address(e, domain, h)
                    } else {
                        match domain {
                            0 | 10 => lines(r),
                            1 => reovim_cmd_current_window(ptr::null(), r),
                            2 => read::<i32>(read(*r.window, 8, r), 9, r),
                            3 => {
                                let mut b = *r.last_buffer;
                                while read::<*mut c_void>(b, 2, r).is_null() {
                                    let previous = read::<*mut c_void>(b, 1, r);
                                    if previous.is_null() {
                                        break;
                                    }
                                    b = previous;
                                }
                                read(b, 3, r)
                            }
                            4 => read(*r.last_buffer, 3, r),
                            5 => reovim_cmd_current_tab(ptr::null(), r),
                            8 => {
                                // every entry counts here; the range host only has the valid size
                                let size = (h.quickfix_size)(e) as i32;
                                if size == 0 { 1 } else { size }
                            }
                            7 => {
                                let size = (r.quickfix_size)(e) as i32;
                                if size == 0 { 1 } else { size }
                            }
                            _ => line,
                        }
                    };
                }
                b'\'' => {
                    cmd = cmd.add(1);
                    if *cmd == 0 {
                        cmd = ptr::null_mut();
                        break;
                    }
                    if domain != 0 {
                        *error = reovim_cmd_addr_error(domain, r);
                        cmd = ptr::null_mut();
                        break;
                    }
                    if skip {
                        cmd = cmd.add(1);
                    } else {
                        let flag = if other != 0 && *cmd.add(1) == 0 {
                            id(h, 29)
                        } else {
                            id(h, 30)
                        };
                        let mark = (h.mark_get)(
                            *r.buffer,
                            *r.window,
                            ptr::null_mut(),
                            flag,
                            i32::from(*cmd as i8),
                        );
                        cmd = cmd.add(1);
                        if !mark.is_null()
                            && *mark.cast::<u8>().add(h.mark_number_offset).cast::<i32>()
                                != *(*r.buffer)
                                    .cast::<u8>()
                                    .add(h.buffer_handle_offset)
                                    .cast::<i32>()
                        {
                            (h.mark_move)(mark, 0);
                            line = (*cursor(&*d.operations)).line;
                        } else {
                            if !(h.mark_check)(mark, error) {
                                cmd = ptr::null_mut();
                                break;
                            }
                            assert!(!mark.is_null());
                            line = *mark.cast::<u8>().add(h.mark_line_offset).cast::<i32>();
                        }
                    }
                }
                b'/' | b'?' => {
                    let direction = i32::from(*cmd);
                    cmd = cmd.add(1);
                    if domain != 0 {
                        *error = reovim_cmd_addr_error(domain, r);
                        cmd = ptr::null_mut();
                        break;
                    }
                    if skip {
                        cmd = (h.skip_regexp)(
                            cmd,
                            direction,
                            i32::from(crate::options::magic_isset()),
                        );
                        if i32::from(*cmd) == direction {
                            cmd = cmd.add(1);
                        }
                    } else {
                        let saved = *cursor(&*d.operations);
                        if line > 0 && line != i32::MAX {
                            (*cursor(&*d.operations)).line = line.min(lines(r));
                        }
                        (*cursor(&*d.operations)).col =
                            if direction == i32::from(b'/') && (*cursor(&*d.operations)).line > 0 {
                                id(h, 31)
                            } else {
                                0
                            };
                        *h.search_length = 0;
                        let flags = if silent {
                            id(h, 32)
                        } else {
                            id(h, 33) | id(h, 34)
                        };
                        if (h.search)(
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
                            *cursor(&*d.operations) = saved;
                            cmd = ptr::null_mut();
                            break;
                        }
                        line = (*cursor(&*d.operations)).line;
                        *cursor(&*d.operations) = saved;
                        cmd = cmd.add(*h.search_length as usize);
                    }
                }
                b'\\' => {
                    cmd = cmd.add(1);
                    if domain != 0 {
                        *error = reovim_cmd_addr_error(domain, r);
                        cmd = ptr::null_mut();
                        break;
                    }
                    let pattern = match *cmd {
                        b'&' => id(h, 35),
                        b'?' | b'/' => id(h, 36),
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
                                (*cursor(&*d.operations)).line
                            },
                            col: if *cmd != b'?' { id(h, 31) } else { 0 },
                            extra: 0,
                        };
                        let direction = if *cmd == b'?' { id(h, 37) } else { id(h, 38) };
                        if (h.search_at)(
                            *r.window,
                            *r.buffer,
                            &mut pos,
                            ptr::null_mut(),
                            direction,
                            c"".as_ptr().cast_mut().cast(),
                            0,
                            1,
                            id(h, 34),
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
                        line = reovim_getdigits(r.text, &mut cmd, false, 0) as i32;
                    }
                }
            }
            loop {
                cmd = reovim_text_skipwhite(cmd);
                if !matches!(*cmd, b'-' | b'+') && !(*cmd).is_ascii_digit() {
                    break;
                }
                if line == i32::MAX {
                    line = current_address(e, domain, h);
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
                    let n = reovim_getdigits_int32(r.text, &mut cmd, false, i32::MAX);
                    if n == i32::MAX {
                        *error = parser_error_text(6);
                        cmd = ptr::null_mut();
                        break 'address;
                    }
                    n
                };
                if domain == 6 {
                    *error = parser_error_text(0);
                    cmd = ptr::null_mut();
                    break 'address;
                }
                if matches!(domain, 3 | 4) {
                    line = reovim_cmd_buffer_count(
                        domain,
                        line,
                        if sign == b'-' { -delta } else { delta },
                        r,
                    );
                } else {
                    if domain == 0 && matches!(sign, b'-' | b'+') && address_count >= 2 {
                        (d.folding)(*r.window, line, ptr::null_mut(), &mut line);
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

crate::foundations::layout!(
    reovim_ex_parser_host_layout,
    ParserHost {
        dispatch,
        normal,
        ids,
        skip_flags,
        skip_count,
        pressed_return,
        message_skip,
        ex_getter,
        compile,
        visual_mark,
        mark_check,
        mark_line_offset,
        check_cursor,
        save_search,
        restore_search,
        mark_get,
        mark_move,
        mark_number_offset,
        buffer_handle_offset,
        skip_regexp,
        search_length,
        search,
        search_at,
        message,
        quickfix_size
    }
);

/// # Safety
/// Command is NUL terminated; message callbacks follow Native display ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_verify_command(cmd: *const u8, host: *const ParserHost) {
    unsafe {
        if core::ffi::CStr::from_ptr(cmd.cast()).to_bytes() != b"smile" {
            return;
        }
        for text in SMILE {
            ((*host).message)(text.as_ptr(), id(&*host, 39));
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
