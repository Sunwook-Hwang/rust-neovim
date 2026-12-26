//! Tag jumps compose canonical window/search controllers and retain recursive state rules.
use super::{TagLine, matches::TagMatch};
use crate::value::mbyte::Position;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const LINE_SIZE: usize = 512;
const MAGIC_OFF: i32 = 2;
const KEEP_SEARCH: i32 = 1024;
pub(super) const FOLD_TAG: u32 = 128;
const VALID_REDRAW: i32 = 10;
const BUFREAD_EVENT: i32 = 12;
use crate::options::field as slot;
fn search(dir: i32, p: *mut u8, len: usize, flags: i32) -> i32 {
    // SAFETY: `p` points to a readable `len`-byte search pattern on the editor main thread.
    unsafe {
        crate::search::patterns::reovim_do_search(
            ptr::null_mut(),
            dir,
            dir,
            p,
            len,
            1,
            flags,
            ptr::null_mut(),
        )
    }
}
/// Pure Safe Rust formatter for fallback tag-jump guess regexes (`^<name>\s*(` or
/// `^\[#a-zA-Z_]\.\*\<<name>\s*(`), NUL-terminated into `dst`.
fn format_tag_guess_pattern(dst: &mut [u8], name: &[u8], fallback: bool) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let prefix: &[u8] = if fallback {
        b"^\\[#a-zA-Z_]\\.\\*\\<"
    } else {
        b"^"
    };
    let mut pos = 0usize;
    for part in [prefix, name, b"\\s\\*(".as_slice()] {
        let take = part.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
}

/// # Safety
/// Packed match bytes and canonical live globals obey Native ownership and recursive callback lifetimes.
pub(super) fn reovim_tag_jump(found: &TagMatch<'_>, force: i32, keep_help: bool) -> i32 {
    unsafe {
        if reovim_base::editor_globals::postponed_split() == 0
            && !crate::value::window::reovim_check_can_set_curbuf_forceit(force)
        {
            return 0;
        }
        let old_typed = reovim_base::editor_globals::key_typed();
        let preview = reovim_base::editor_globals::g_do_tagpreview();
        let mut full = ptr::null_mut();
        let mut ret = 0;
        'work: {
            let Some(tag) = TagLine::parse(found.line) else {
                break 'work;
            };
            let command = tag.command_and_rest();
            let line_end = command.iter().position(|b| matches!(b, b'\r' | b'\n'));
            let command = &command[..line_end.unwrap_or(command.len()).min(LINE_SIZE - 1)];
            // The search writes its patterns here too.
            let mut pattern_buffer = [0u8; LINE_SIZE];
            pattern_buffer[..command.len()].copy_from_slice(command);
            let mut length = command.len();
            let command = CStr::from_bytes_until_nul(&pattern_buffer).unwrap_or(c"");
            if let Some(end) = super::extra_fields_at(command, 0) {
                pattern_buffer[end] = 0;
                length = end;
            }
            let pattern = pattern_buffer.as_mut_ptr();
            let end = pattern.add(length);
            let owned_filename =
                super::files::expand(tag.filename(), found.tags_file.to_bytes(), true);
            let mut filename = owned_filename.as_ptr().cast_mut().cast::<u8>();
            if !crate::filesystem::os_path_exists(&owned_filename)
                && !crate::autocmd::execution::reovim_autocmd_has_match(
                    BUFREAD_EVENT,
                    filename,
                    ptr::null_mut(),
                    core::ptr::null(),
                )
            {
                ret = 99;
                super::retired::set_nofile_fname(owned_filename.to_bytes());
                break 'work;
            }
            reovim_base::editor_globals::adjust_redrawing_disabled(1);
            let mut saved_window = ptr::null_mut();
            let mut getfile = 8;
            if preview != 0 {
                reovim_base::editor_globals::set_postponed_split(0);
                saved_window = reovim_base::live_state::current_window_ptr();
                if *slot::<i32>(
                    reovim_base::live_state::current_window_ptr(),
                    crate::value::window::WIN_PREVIEW,
                ) == 0
                {
                    full = crate::paths::full_name_save(filename, false);
                    filename = full;
                    crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
                }
            }
            if reovim_base::editor_globals::postponed_split() != 0
                && reovim_base::editor_globals::SWB_FLAGS.get()
                    & (crate::value::window::SWITCHBUF_USEOPEN
                        | crate::value::window::SWITCHBUF_USETAB)
                    != 0
            {
                let buffer = crate::value::window::buflist_findname_exp(
                    (!filename.is_null()).then(|| core::ffi::CStr::from_ptr(filename.cast())),
                );
                if buffer
                    .map(|b| b.raw())
                    .and_then(crate::value::window::swbuf_goto_win_with_buf)
                    .is_some()
                {
                    getfile = 0;
                }
            }
            if getfile == 8
                && (reovim_base::editor_globals::postponed_split() != 0
                    || *crate::value::window::host::tab_modifier() != 0)
            {
                if reovim_base::editor_globals::SWB_FLAGS.get()
                    & crate::value::window::SWITCHBUF_VSPLIT
                    != 0
                {
                    *crate::value::window::host::split_modifiers().cast_mut() |=
                        crate::value::window::SPLIT_VERTICAL;
                }
                if reovim_base::editor_globals::SWB_FLAGS.get()
                    & crate::value::window::SWITCHBUF_NEWTAB
                    != 0
                    && *crate::value::window::host::tab_modifier() == 0
                {
                    *crate::value::window::host::tab_modifier() =
                        crate::value::window::tabpage_index(reovim_base::live_state::current_tab())
                            + 1;
                }
                if crate::value::window::reovim_win_split(
                    (reovim_base::editor_globals::postponed_split()).max(0),
                    reovim_base::editor_globals::postponed_split_flags(),
                ) == 0
                {
                    reovim_base::editor_globals::adjust_redrawing_disabled(-1);
                    break 'work;
                }
                *slot::<i32>(
                    reovim_base::live_state::current_window_ptr(),
                    crate::value::window::WIN_SCROLLBIND,
                ) = 0;
                *slot::<i32>(
                    reovim_base::live_state::current_window_ptr(),
                    crate::value::window::WIN_CURSORBIND,
                ) = 0;
            }
            if keep_help {
                reovim_base::editor_globals::set_keep_help_flag(if preview != 0 {
                    reovim_base::typed_refs::LiveWindow::from_raw(saved_window)
                        .and_then(|window| window.buffer())
                        .is_some_and(|buffer| buffer.is_help())
                } else {
                    *slot::<bool>(
                        reovim_base::live_state::current_buffer_ptr(),
                        reovim_base::options_consts::BUFFER_HELP,
                    )
                });
            }
            if getfile == 8 {
                getfile = crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                    0,
                    filename,
                    ptr::null_mut(),
                    true,
                    0,
                    force != 0,
                );
            }
            reovim_base::editor_globals::set_keep_help_flag(false);
            if getfile <= 0 {
                *slot::<i32>(
                    reovim_base::live_state::current_window_ptr(),
                    crate::value::window::WIN_SET_CURSWANT,
                ) = 1;
                reovim_base::editor_globals::set_postponed_split(0);
                let old_magic = reovim_base::editor_globals::magic_overruled();
                reovim_base::editor_globals::set_magic_overruled(MAGIC_OFF);
                let old_highlight = reovim_base::editor_globals::no_hlsearch();
                let flags = if !reovim_base::option_values::CPOPTIONS.has_flag(b't') {
                    KEEP_SEARCH
                } else {
                    0
                };
                let mut text = pattern;
                if matches!(*pattern, b'/' | b'?') {
                    text = crate::regex::boundaries::reovim_regex_skip(
                        pattern.add(1),
                        i32::from(*pattern),
                        0,
                    )
                    .add(1);
                }
                if text > end.wrapping_sub(1) {
                    let mut len = end.offset_from(pattern) as usize;
                    let old_wrap = reovim_base::option_values::WRAPSCAN.get();
                    let old_ic = reovim_base::option_values::IGNORECASE.get();
                    let old_scs = reovim_base::option_values::SMARTCASE.get();
                    reovim_base::option_values::WRAPSCAN.set(true);
                    reovim_base::option_values::IGNORECASE.set(false);
                    reovim_base::option_values::SMARTCASE.set(false);
                    let old_line = (*slot::<Position>(
                        reovim_base::live_state::current_window_ptr(),
                        super::function::WINDOW_CURSOR,
                    ))
                    .line;
                    (*slot::<Position>(
                        reovim_base::live_state::current_window_ptr(),
                        super::function::WINDOW_CURSOR,
                    ))
                    .line = if tag.line > 0 { tag.line - 1 } else { 0 };
                    if search(
                        i32::from(*pattern),
                        pattern.add(1),
                        len.wrapping_sub(1),
                        flags,
                    ) != 0
                    {
                        ret = 1;
                    } else {
                        let mut found = 1;
                        reovim_base::option_values::IGNORECASE.set(true);
                        if search(
                            i32::from(*pattern),
                            pattern.add(1),
                            len.wrapping_sub(1),
                            flags,
                        ) == 0
                        {
                            found = 2;
                            let name_bytes = tag.name();
                            let pat_buf = core::slice::from_raw_parts_mut(pattern, LINE_SIZE);
                            len = format_tag_guess_pattern(pat_buf, name_bytes, false);
                            if search(47, pattern, len, flags) == 0 {
                                len = format_tag_guess_pattern(pat_buf, name_bytes, true);
                                if search(47, pattern, len, flags) == 0 {
                                    found = 0;
                                }
                            }
                        }
                        if found == 0 {
                            crate::message::emsg_cstr(c"E434: Can't find tag pattern");
                            (*slot::<Position>(
                                reovim_base::live_state::current_window_ptr(),
                                super::function::WINDOW_CURSOR,
                            ))
                            .line = old_line;
                        } else {
                            if found == 2 || !old_ic {
                                crate::message::msg_cstr(
                                    c"E435: Couldn't find tag, just guessing!",
                                    0,
                                );
                                if reovim_base::editor_globals::msg_scrolled() == 0
                                    && reovim_base::editor_globals::msg_silent() == 0
                                {
                                    crate::message::reovim_msg_delay(1010, true);
                                }
                            }
                            ret = 1;
                        }
                    }
                    reovim_base::option_values::WRAPSCAN.set(old_wrap);
                    reovim_base::option_values::IGNORECASE.set(old_ic);
                    reovim_base::option_values::SMARTCASE.set(old_scs);
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
                        crate::value::window::host::curwin(),
                    );
                } else {
                    let old_secure = reovim_base::editor_globals::secure();
                    reovim_base::editor_globals::set_secure(1);
                    reovim_base::editor_globals::adjust_sandbox(1);
                    let cursor = slot::<Position>(
                        reovim_base::live_state::current_window_ptr(),
                        super::function::WINDOW_CURSOR,
                    );
                    (*cursor).line = 1;
                    (*cursor).col = 0;
                    (*cursor).extra = 0;
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                        core::ffi::CStr::from_ptr(pattern.cast()),
                    );
                    ret = 1;
                    if reovim_base::editor_globals::secure() == 2 {
                        crate::message::reovim_wait_return(1);
                    }
                    reovim_base::editor_globals::set_secure(old_secure);
                    reovim_base::editor_globals::adjust_sandbox(-1);
                }
                reovim_base::editor_globals::set_magic_overruled(old_magic);
                if flags != 0 {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(old_highlight);
                }
                if getfile == -1 {
                    ret = 1;
                }
                if ret == 1 {
                    if *slot::<bool>(
                        reovim_base::live_state::current_buffer_ptr(),
                        reovim_base::options_consts::BUFFER_HELP,
                    ) {
                        let line = (*slot::<Position>(
                            reovim_base::live_state::current_window_ptr(),
                            super::function::WINDOW_CURSOR,
                        ))
                        .line;
                        crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(
                            crate::value::window::host::curwin(),
                            line,
                        );
                    }
                    if reovim_base::editor_globals::FDO_FLAGS.intersects(FOLD_TAG) && old_typed {
                        crate::fold::reovim_fold_open_cursor();
                    }
                }
                if preview != 0
                    && reovim_base::live_state::current_window_ptr() != saved_window
                    && crate::value::window::control::reovim_win_valid(saved_window)
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
                        crate::value::window::host::curwin(),
                    );
                    crate::value::window::eval_retired::reovim_window_redraw_level(
                        reovim_base::live_state::current_window_ptr(),
                        VALID_REDRAW,
                    );
                    crate::value::window::control::reovim_win_enter(saved_window, true);
                }
                reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            } else {
                reovim_base::editor_globals::adjust_redrawing_disabled(-1);
                if reovim_base::editor_globals::postponed_split() != 0 {
                    crate::value::window::win_close(
                        crate::value::window::host::curwin_live(),
                        false,
                        false,
                    );
                    reovim_base::editor_globals::set_postponed_split(0);
                }
            }
        }
        reovim_base::editor_globals::set_g_do_tagpreview(0);
        crate::regex::free(full.cast());
        ret
    }
}

#[cfg(test)]
mod tests {
    use super::format_tag_guess_pattern;

    #[test]
    fn format_tag_guess_pattern_formats_primary_and_fallback() {
        let mut buf = [0xffu8; 64];
        let n = format_tag_guess_pattern(&mut buf, b"my_func", false);
        assert_eq!(&buf[..n + 1], b"^my_func\\s\\*(\0");

        let n = format_tag_guess_pattern(&mut buf, b"my_func", true);
        assert_eq!(&buf[..n + 1], b"^\\[#a-zA-Z_]\\.\\*\\<my_func\\s\\*(\0");

        let mut tiny = [0xffu8; 6];
        let n = format_tag_guess_pattern(&mut tiny, b"abcdef", false);
        assert_eq!(&tiny[..n + 1], b"^abcd\0");
    }
}
