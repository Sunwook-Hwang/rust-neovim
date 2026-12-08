//! Tag jumps compose canonical window/search controllers and retain recursive state rules.
use super::Pointers;
use crate::value::mbyte::Position;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
const LINE_SIZE: usize = 512;
const MAGIC_OFF: i32 = 2;
const KEEP_SEARCH: i32 = 1024;
pub(super) const FOLD_TAG: u32 = 128;
const VALID_REDRAW: i32 = 10;
const BUFREAD_EVENT: i32 = 12;
use crate::options::field as slot;
unsafe fn search(dir: i32, p: *mut u8, len: usize, flags: i32) -> i32 {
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
pub(crate) unsafe fn reovim_tag_jump(
    source: *const u8,
    force: i32,
    keep_help: bool,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        if reovim_base::editor_globals::postponed_split() == 0
            && !crate::value::window::reovim_check_can_set_curbuf_forceit(force)
        {
            return 0;
        }
        let old_typed = *crate::search::patterns::retired::key_typed();
        let preview = reovim_base::editor_globals::g_do_tagpreview();
        let len = super::packed_len(source) + 1;
        let line = crate::regex::alloc(len).cast::<u8>();
        ptr::copy(source, line, len);
        let pattern = crate::regex::alloc(LINE_SIZE).cast::<u8>();
        let mut owned_filename = ptr::null_mut();
        let mut full = ptr::null_mut();
        let mut ret = 0;
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        'work: {
            if super::parse_match(line, t) == 0 {
                (*t).filename_end = ptr::null_mut();
                break 'work;
            }
            *(*t).filename_end = 0;
            let mut end = pattern;
            let mut text = (*t).command;
            while !matches!(*text, 0 | b'\r' | b'\n') {
                *end = *text;
                end = end.add(1);
                text = text.add(1);
                if end.offset_from(pattern) as usize + 1 >= LINE_SIZE {
                    break;
                }
            }
            *end = 0;
            let mut extra = pattern;
            if super::extra(&mut extra) == 1 {
                end = extra;
                *end = 0;
            }
            let mut filename = super::files::expand((*t).filename, (*t).tag_filename, true, frame);
            owned_filename = filename;
            if !crate::filesystem::reovim_os_path_exists(filename)
                && !crate::autocmd::execution::reovim_autocmd_has_match(
                    BUFREAD_EVENT,
                    filename,
                    ptr::null_mut(),
                    core::ptr::null(),
                )
            {
                ret = 99;
                crate::regex::free((*super::retired::nofile_fname.get()).cast());
                let n = crate::text::length(filename) + 1;
                *super::retired::nofile_fname.get() = crate::regex::alloc(n).cast();
                ptr::copy_nonoverlapping(filename, *super::retired::nofile_fname.get(), n);
                break 'work;
            }
            *crate::value::window::host::redrawing_disabled() += 1;
            let mut saved_window = ptr::null_mut();
            let mut getfile = 8;
            if preview != 0 {
                reovim_base::editor_globals::set_postponed_split(0);
                saved_window = *crate::value::window::host::current_win();
                if *slot::<i32>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::WIN_PREVIEW,
                ) == 0
                {
                    full = crate::paths::full_name_save(filename, false);
                    filename = full;
                    crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
                }
            }
            if reovim_base::editor_globals::postponed_split() != 0
                && *crate::value::window::host::switchbuf_flags()
                    & (crate::value::window::SWITCHBUF_USEOPEN
                        | crate::value::window::SWITCHBUF_USETAB)
                    != 0
            {
                let buffer = crate::value::window::reovim_buflist_findname_exp(filename);
                if !buffer.is_null()
                    && !crate::value::window::reovim_swbuf_goto_win_with_buf(buffer).is_null()
                {
                    getfile = 0;
                }
            }
            if getfile == 8
                && (reovim_base::editor_globals::postponed_split() != 0
                    || *crate::value::window::host::tab_modifier() != 0)
            {
                if *crate::value::window::host::switchbuf_flags()
                    & crate::value::window::SWITCHBUF_VSPLIT
                    != 0
                {
                    *crate::value::window::host::split_modifiers().cast_mut() |=
                        crate::value::window::SPLIT_VERTICAL;
                }
                if *crate::value::window::host::switchbuf_flags()
                    & crate::value::window::SWITCHBUF_NEWTAB
                    != 0
                    && *crate::value::window::host::tab_modifier() == 0
                {
                    *crate::value::window::host::tab_modifier() =
                        crate::value::window::reovim_tabpage_index(
                            *crate::value::window::host::current_tab(),
                        ) + 1;
                }
                if crate::value::window::reovim_win_split(
                    (reovim_base::editor_globals::postponed_split()).max(0),
                    *super::retired::postponed_split_flags_ptr(),
                ) == 0
                {
                    *crate::value::window::host::redrawing_disabled() -= 1;
                    break 'work;
                }
                *slot::<i32>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::WIN_SCROLLBIND,
                ) = 0;
                *slot::<i32>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::WIN_CURSORBIND,
                ) = 0;
            }
            if keep_help {
                reovim_base::editor_globals::set_keep_help_flag(if preview != 0 {
                    crate::value::window::eval_retired::reovim_window_help_buffer(*slot::<
                        *mut c_void,
                    >(
                        saved_window,
                        crate::value::window::WIN_BUFFER,
                    ))
                } else {
                    *slot::<bool>(
                        *crate::value::window::host::current_buf(),
                        super::files::BUFFER_HELP,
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
                    *crate::value::window::host::current_win(),
                    crate::value::window::WIN_SET_CURSWANT,
                ) = 1;
                reovim_base::editor_globals::set_postponed_split(0);
                let old_magic = reovim_base::editor_globals::magic_overruled();
                reovim_base::editor_globals::set_magic_overruled(MAGIC_OFF);
                let old_highlight = reovim_base::editor_globals::no_hlsearch();
                let flags = if crate::text_unicode::entry_vim_strchr(
                    *crate::search::patterns::retired::cpo(),
                    i32::from(b't'),
                )
                .is_null()
                {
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
                    let old_wrap = *crate::search::patterns::retired::wrapscan() != 0;
                    let old_ic = *crate::search::patterns::retired::ignorecase();
                    let old_scs = *crate::search::patterns::retired::smartcase();
                    *crate::search::patterns::retired::wrapscan().cast_mut() = 1;
                    *crate::search::patterns::retired::ignorecase().cast_mut() = 0;
                    *crate::search::patterns::retired::smartcase().cast_mut() = 0;
                    let old_line = (*slot::<Position>(
                        *crate::value::window::host::current_win(),
                        super::function::WINDOW_CURSOR,
                    ))
                    .line;
                    (*slot::<Position>(
                        *crate::value::window::host::current_win(),
                        super::function::WINDOW_CURSOR,
                    ))
                    .line = if (*t).line > 0 { (*t).line - 1 } else { 0 };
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
                        *crate::search::patterns::retired::ignorecase().cast_mut() = 1;
                        if search(
                            i32::from(*pattern),
                            pattern.add(1),
                            len.wrapping_sub(1),
                            flags,
                        ) == 0
                        {
                            found = 2;
                            super::static_tag(t);
                            let name_len = (*t).name_end.offset_from((*t).name).max(0) as usize;
                            let name_bytes = core::slice::from_raw_parts((*t).name, name_len);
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
                            crate::message::reovim_emsg(super::display::translate(
                                c"E434: Can't find tag pattern".as_ptr().cast(),
                            ));
                            (*slot::<Position>(
                                *crate::value::window::host::current_win(),
                                super::function::WINDOW_CURSOR,
                            ))
                            .line = old_line;
                        } else {
                            if found == 2 || old_ic == 0 {
                                crate::message::reovim_msg(
                                    super::display::translate(
                                        c"E435: Couldn't find tag, just guessing!".as_ptr().cast(),
                                    ),
                                    0,
                                );
                                if *crate::message::host::scrolled() == 0
                                    && reovim_base::editor_globals::msg_silent() == 0
                                {
                                    crate::message::reovim_msg_delay(1010, true);
                                }
                            }
                            ret = 1;
                        }
                    }
                    *crate::search::patterns::retired::wrapscan().cast_mut() = i32::from(old_wrap);
                    *crate::search::patterns::retired::ignorecase().cast_mut() = old_ic;
                    *crate::search::patterns::retired::smartcase().cast_mut() = old_scs;
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
                        *crate::value::window::host::current_win(),
                    );
                } else {
                    let secure = crate::startup::globals_retired::secure.get().cast::<i32>();
                    let old_secure = *secure;
                    *secure = 1;
                    *super::retired::sandbox_ptr() += 1;
                    let cursor = slot::<Position>(
                        *crate::value::window::host::current_win(),
                        super::function::WINDOW_CURSOR,
                    );
                    (*cursor).line = 1;
                    (*cursor).col = 0;
                    (*cursor).extra = 0;
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(pattern);
                    ret = 1;
                    if *secure == 2 {
                        crate::message::reovim_wait_return(1);
                    }
                    *secure = old_secure;
                    *super::retired::sandbox_ptr() -= 1;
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
                        *crate::value::window::host::current_buf(),
                        super::files::BUFFER_HELP,
                    ) {
                        let line = (*slot::<Position>(
                            *crate::value::window::host::current_win(),
                            super::function::WINDOW_CURSOR,
                        ))
                        .line;
                        crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(
                            *crate::value::window::host::current_win(),
                            line,
                        );
                    }
                    if *crate::search::patterns::retired::fold_flags() & FOLD_TAG != 0 && old_typed
                    {
                        crate::fold::reovim_fold_open_cursor();
                    }
                }
                if preview != 0
                    && *crate::value::window::host::current_win() != saved_window
                    && crate::value::window::control::reovim_win_valid(saved_window)
                {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
                        *crate::value::window::host::current_win(),
                    );
                    crate::value::window::eval_retired::reovim_window_redraw_level(
                        *crate::value::window::host::current_win(),
                        VALID_REDRAW,
                    );
                    crate::value::window::control::reovim_win_enter(saved_window, true);
                }
                *crate::value::window::host::redrawing_disabled() -= 1;
            } else {
                *crate::value::window::host::redrawing_disabled() -= 1;
                if reovim_base::editor_globals::postponed_split() != 0 {
                    crate::value::window::reovim_win_close(
                        *crate::value::window::host::current_win(),
                        false,
                        false,
                    );
                    reovim_base::editor_globals::set_postponed_split(0);
                }
            }
        }
        reovim_base::editor_globals::set_g_do_tagpreview(0);
        crate::regex::free(line.cast());
        crate::regex::free(pattern.cast());
        crate::regex::free(owned_filename.cast());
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
