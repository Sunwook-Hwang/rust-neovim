//! Ex autocmd, fold, digraph, tag and path-search controllers.
use super::ranges::cur_window as window;
use super::{
    arguments::reovim_cmd_check_nextcmd, ex_docmd_retired::feature_native as native, ranges::Exarg,
};
use crate::{
    completion::user::reovim_ends_excmd,
    text::reovim_text_skipwhite,
    value::{expression::text::reovim_getdigits_int, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use native::id;

/// Pure Safe Rust mapping from an Ex tag command name (`tag`, `tjump`, `tselect`,
/// `tprevious`, `tnext`, `tfirst`, `tlast`, `ltag`, etc.) to `do_tag()` action code.
fn tag_command_kind(name: &[u8]) -> i32 {
    if name.first() == Some(&b'l') {
        return 11;
    }
    match name.get(1).copied().unwrap_or(0) {
        b'j' => 9,
        b's' => 7,
        b'p' | b'N' => 4,
        b'n' => 3,
        b'o' => 2,
        b'f' | b'r' => 5,
        b'l' => 6,
        _ => 1,
    }
}

/// Pure Safe Rust mapping from an Ex include/define search command name (`isearch`,
/// `dsearch`, `ilist`, `dlist`, `ijump`, `djump`, `isplit`, `dsplit`, `psearch`) to
/// `find_pattern_in_path()` action code.
fn findpat_action(command: &[u8]) -> i32 {
    match command.get(2).copied().unwrap_or(0) {
        b'e' => {
            if command.first() == Some(&b'p') {
                2
            } else {
                1
            }
        }
        b'i' => 4,
        b'u' => 2,
        _ => 3,
    }
}

unsafe fn name(e: *mut Exarg) -> *mut u8 {
    // SAFETY: `(*e).cmdidx` indexes the static Ex command table.
    unsafe { (*super::lookup::commands().add((*e).cmdidx as usize)).name }
}
/// # Safety
/// Exarg and secure/autocmd state preserve Native dispatch/reentry contracts.
pub unsafe extern "C-unwind" fn reovim_ex_autocmd(e: *mut Exarg) {
    unsafe {
        if *native::secure() != 0 {
            *native::secure() = 2;
            (*e).errmsg = c"E12: Command not allowed in secure mode in current dir or tag search"
                .as_ptr()
                .cast_mut()
                .cast();
        } else if (*e).cmdidx == id(0) {
            super::ex_docmd_retired::do_autocmd(e.cast(), (*e).arg, (*e).forceit);
        } else {
            super::ex_docmd_retired::do_augroup((*e).arg, (*e).forceit != 0);
        }
    }
}
/// # Safety
/// Autocmd result and modeline services retain Native ordering.
pub unsafe extern "C-unwind" fn reovim_ex_doautocmd(e: *mut Exarg) {
    unsafe {
        let mut arg = (*e).arg;
        let modeline = super::ex_docmd_retired::check_nomodeline(&raw mut arg);
        let mut did = false;
        crate::command::ex_docmd_retired::do_doautocmd(arg, false, &raw mut did);
        if modeline && did {
            crate::value::window::frame::direct::do_modelines(0);
        }
    }
}
/// # Safety
/// Current window is reacquired after the manual-fold permission callback.
pub unsafe extern "C-unwind" fn reovim_ex_fold(e: *mut Exarg) {
    unsafe {
        if super::ex_docmd_retired::foldManualAllowed(true) != 0 {
            let first = Position {
                line: (*e).line1,
                col: 1,
                extra: 0,
            };
            let last = Position {
                line: (*e).line2,
                col: 1,
                extra: 0,
            };
            super::ex_docmd_retired::foldCreate(window(), first, last);
        }
    }
}
/// # Safety
/// Exarg ranges and fold services preserve Native argument types.
pub unsafe extern "C-unwind" fn reovim_ex_foldopen(e: *mut Exarg) {
    unsafe {
        let first = Position {
            line: (*e).line1,
            col: 1,
            extra: 0,
        };
        let last = Position {
            line: (*e).line2,
            col: 1,
            extra: 0,
        };
        super::ex_docmd_retired::opFoldRange(
            first,
            last,
            i32::from((*e).cmdidx == id(1)),
            (*e).forceit,
            false,
        );
    }
}
/// # Safety
/// Current window/exarg values are reread after fold/mark callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_folddo(e: *mut Exarg) {
    unsafe {
        let mut line = (*e).line1;
        while line <= (*e).line2 {
            if super::ex_docmd_retired::hasFolding(
                window().cast(),
                line,
                ptr::null_mut(),
                ptr::null_mut(),
            ) == ((*e).cmdidx == id(2))
            {
                super::ex_docmd_retired::ml_setmarked(line);
            }
            line += 1;
        }
        super::ex_docmd_retired::global_exe((*e).arg);
        super::ex_docmd_retired::ml_clearmarked();
    }
}
/// # Safety
/// Digraph input strings remain borrowed through Native services.
pub unsafe extern "C-unwind" fn reovim_ex_digraphs(e: *mut Exarg) {
    unsafe {
        if *(*e).arg != 0 {
            super::ex_docmd_retired::putdigraph((*e).arg);
        } else {
            super::ex_docmd_retired::listdigraphs((*e).forceit != 0);
        }
    }
}
/// # Safety
/// Name is a Native command name with at least two readable bytes.
pub unsafe extern "C-unwind" fn reovim_ex_tag_command(e: *mut Exarg, name: *const u8) {
    // SAFETY: `e` is a valid `Exarg` and `name` is a NUL-terminated command name.
    unsafe {
        let command = tag_command_kind(CStr::from_ptr(name.cast()).to_bytes());
        super::ex_docmd_retired::do_tag(
            (*e).arg,
            command,
            if (*e).addr_count > 0 { (*e).line2 } else { 1 },
            (*e).forceit,
            true,
        );
    }
}
/// # Safety
/// Exarg command index addresses the Native table and tag services remain live.
pub unsafe extern "C-unwind" fn reovim_ex_tag(e: *mut Exarg) {
    unsafe {
        reovim_ex_tag_command(e, name(e));
    }
}
/// # Safety
/// Split flags and tab state are restored after the Native tag callback.
pub unsafe extern "C-unwind" fn reovim_ex_stag(e: *mut Exarg) {
    unsafe {
        reovim_base::editor_globals::set_postponed_split(-1);
        *native::postponed_flags() = *super::navigation::split();
        reovim_base::editor_globals::set_postponed_split_tab(*native::split_tab());
        reovim_ex_tag_command(e, name(e).add(1));
        *native::postponed_flags() = 0;
        reovim_base::editor_globals::set_postponed_split_tab(0);
    }
}
/// # Safety
/// Preview height and tag command services retain Native state ordering.
pub unsafe extern "C-unwind" fn reovim_ex_ptag(e: *mut Exarg) {
    unsafe {
        reovim_base::editor_globals::set_g_do_tagpreview(
            *super::navigation::preview_height() as i32
        );
        reovim_ex_tag_command(e, name(e).add(1));
    }
}
/// # Safety
/// Writable pattern/exarg storage and regexp/path callbacks follow Native contracts.
pub unsafe extern "C-unwind" fn reovim_ex_findpat(e: *mut Exarg) {
    // SAFETY: `e` is a valid writable `Exarg` on the editor main thread.
    unsafe {
        let mut whole = true;
        let command = name(e);
        let action = findpat_action(CStr::from_ptr(command.cast()).to_bytes());
        let mut count = 1;
        if (*(*e).arg).is_ascii_digit() {
            count = reovim_getdigits_int(&raw mut (*e).arg, false, 0);
            (*e).arg = reovim_text_skipwhite((*e).arg);
        }
        if *(*e).arg == b'/' {
            whole = false;
            (*e).arg = (*e).arg.add(1);
            let mut p = super::ex_docmd_retired::skip_regexp(
                (*e).arg,
                i32::from(b'/'),
                i32::from(crate::options::magic_isset()),
            );
            if *p != 0 {
                *p = 0;
                p = reovim_text_skipwhite(p.add(1));
                if reovim_ends_excmd(i32::from(*p as i8)) == 0 {
                    (*e).errmsg = super::services::reovim_ex_errmsg(
                        c"E488: Trailing characters: %s".as_ptr().cast(),
                        p,
                    );
                } else {
                    (*e).nextcmd = reovim_cmd_check_nextcmd(p);
                }
            }
        }
        if (*e).skip == 0 {
            native::find(
                (*e).arg,
                0,
                CStr::from_ptr((*e).arg.cast()).count_bytes(),
                whole,
                (*e).forceit == 0,
                if *(*e).cmd == b'd' { 2 } else { 1 },
                count,
                action,
                (*e).line1,
                (*e).line2,
                (*e).forceit != 0,
                false,
            );
        }
    }
}
/// # Safety
/// Preview state is cleared after Native pattern search services.
pub unsafe extern "C-unwind" fn reovim_ex_psearch(e: *mut Exarg) {
    unsafe {
        reovim_base::editor_globals::set_g_do_tagpreview(
            *super::navigation::preview_height() as i32
        );
        reovim_ex_findpat(e);
        reovim_base::editor_globals::set_g_do_tagpreview(0);
    }
}
/// # Safety
/// Exarg flags and Native include-path search callbacks retain original contracts.
pub unsafe extern "C-unwind" fn reovim_ex_checkpath(e: *mut Exarg) {
    unsafe {
        native::find(
            ptr::null_mut(),
            0,
            0,
            false,
            false,
            3,
            1,
            if (*e).forceit != 0 { 4 } else { 1 },
            1,
            i32::MAX,
            (*e).forceit != 0,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_command_kind_classifies_all_tag_commands_safely() {
        assert_eq!(tag_command_kind(b"ltag"), 11);
        assert_eq!(tag_command_kind(b"tjump"), 9);
        assert_eq!(tag_command_kind(b"tselect"), 7);
        assert_eq!(tag_command_kind(b"tprevious"), 4);
        assert_eq!(tag_command_kind(b"tNext"), 4);
        assert_eq!(tag_command_kind(b"tnext"), 3);
        assert_eq!(tag_command_kind(b"pop"), 2);
        assert_eq!(tag_command_kind(b"tfirst"), 5);
        assert_eq!(tag_command_kind(b"trewind"), 5);
        assert_eq!(tag_command_kind(b"tlast"), 6);
        assert_eq!(tag_command_kind(b"tag"), 1);
        assert_eq!(tag_command_kind(b""), 1);
    }

    #[test]
    fn findpat_action_classifies_search_list_jump_and_split() {
        assert_eq!(findpat_action(b"isearch"), 1);
        assert_eq!(findpat_action(b"psearch"), 2);
        assert_eq!(findpat_action(b"ilist"), 4);
        assert_eq!(findpat_action(b"ijump"), 2);
        assert_eq!(findpat_action(b"isplit"), 3);
        assert_eq!(findpat_action(b""), 3);
    }
}
