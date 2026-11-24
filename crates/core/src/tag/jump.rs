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
#[inline]
unsafe fn slot<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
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
            &raw const super::retired::reovim_search_host,
        )
    }
}
use crate::ffi::libc_ext::snprintf;
/// # Safety
/// Packed match bytes and canonical live globals obey Native ownership and recursive callback lifetimes.
pub(crate) unsafe fn reovim_tag_jump(
    source: *const u8,
    force: i32,
    keep_help: bool,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let m = &raw const super::retired::reovim_message_core_host;
        let w = super::retired::window_host();
        let wp = super::retired::window_host() as *const _;
        if *w.postponed_split() == 0
            && !crate::value::window::reovim_check_can_set_curbuf_forceit(force, wp)
        {
            return 0;
        }
        let r = &super::retired::reovim_regex_host;
        let s = &super::retired::reovim_search_host;
        let old_typed = *s.key_typed();
        let preview = *w.tag_preview();
        let len = super::packed_len(source) + 1;
        let line = r.alloc(len).cast::<u8>();
        ptr::copy(source, line, len);
        let pattern = r.alloc(LINE_SIZE).cast::<u8>();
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
                r.free(super::retired::nofile_fname.cast());
                let n = crate::text::length(filename) + 1;
                super::retired::nofile_fname = r.alloc(n).cast();
                ptr::copy_nonoverlapping(filename, super::retired::nofile_fname, n);
                break 'work;
            }
            *w.redrawing_disabled() += 1;
            let mut saved_window = ptr::null_mut();
            let mut getfile = 8;
            if preview != 0 {
                *w.postponed_split() = 0;
                saved_window = *w.current_win();
                if *slot::<i32>(*w.current_win(), crate::value::window::WIN_PREVIEW) == 0 {
                    full = crate::paths::full_name_save(filename, false);
                    filename = full;
                    crate::command::printing::reovim_tag_prepare_preview(
                        true,
                        &raw const super::retired::reovim_printing_host,
                    );
                }
            }
            if *w.postponed_split() != 0
                && *w.switchbuf_flags()
                    & (crate::value::window::SWITCHBUF_USEOPEN
                        | crate::value::window::SWITCHBUF_USETAB)
                    != 0
            {
                let buffer = crate::value::window::reovim_buflist_findname_exp(filename, wp);
                if !buffer.is_null()
                    && !crate::value::window::reovim_swbuf_goto_win_with_buf(buffer, wp).is_null()
                {
                    getfile = 0;
                }
            }
            if getfile == 8 && (*w.postponed_split() != 0 || *w.tab_modifier() != 0) {
                if *w.switchbuf_flags() & crate::value::window::SWITCHBUF_VSPLIT != 0 {
                    *w.split_modifiers().cast_mut() |= crate::value::window::SPLIT_VERTICAL;
                }
                if *w.switchbuf_flags() & crate::value::window::SWITCHBUF_NEWTAB != 0
                    && *w.tab_modifier() == 0
                {
                    *w.tab_modifier() =
                        crate::value::window::reovim_tabpage_index(*w.current_tab(), wp) + 1;
                }
                if crate::value::window::reovim_win_split(
                    (*w.postponed_split()).max(0),
                    *super::retired::postponed_split_flags_ptr(),
                    wp,
                ) == 0
                {
                    *w.redrawing_disabled() -= 1;
                    break 'work;
                }
                *slot::<bool>(*w.current_win(), crate::value::window::WIN_SCROLLBIND) = false;
                *slot::<bool>(*w.current_win(), crate::value::window::WIN_CURSORBIND) = false;
            }
            if keep_help {
                *super::retired::keep_help_flag_ptr() = if preview != 0 {
                    crate::value::window::eval_retired::reovim_window_help_buffer(*slot::<
                        *mut c_void,
                    >(
                        saved_window,
                        crate::value::window::WIN_BUFFER,
                    ))
                } else {
                    *slot::<bool>(*w.current_buf(), super::files::BUFFER_HELP)
                };
            }
            if getfile == 8 {
                getfile = crate::command::write_commands::reovim_write_getfile(
                    0,
                    filename,
                    ptr::null_mut(),
                    true,
                    0,
                    force != 0,
                    &raw const super::retired::reovim_write_host,
                );
            }
            *super::retired::keep_help_flag_ptr() = false;
            if getfile <= 0 {
                *slot::<bool>(*w.current_win(), crate::value::window::WIN_SET_CURSWANT) = true;
                *w.postponed_split() = 0;
                let old_magic = *super::retired::magic_overruled_ptr();
                *super::retired::magic_overruled_ptr() = MAGIC_OFF;
                let old_highlight = *s.no_highlight();
                let flags =
                    if crate::text_unicode::entry_vim_strchr(*s.cpo(), i32::from(b't')).is_null() {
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
                        &raw const super::retired::reovim_regex_boundary_host,
                    )
                    .add(1);
                }
                if text > end.wrapping_sub(1) {
                    let mut len = end.offset_from(pattern) as usize;
                    let old_wrap = *s.wrapscan() != 0;
                    let old_ic = *s.ignorecase();
                    let old_scs = *s.smartcase();
                    *s.wrapscan().cast_mut() = 1;
                    *s.ignorecase().cast_mut() = 0;
                    *s.smartcase().cast_mut() = 0;
                    let old_line =
                        (*slot::<Position>(*w.current_win(), super::function::WINDOW_CURSOR)).line;
                    (*slot::<Position>(*w.current_win(), super::function::WINDOW_CURSOR)).line =
                        if (*t).line > 0 { (*t).line - 1 } else { 0 };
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
                        *s.ignorecase().cast_mut() = 1;
                        if search(
                            i32::from(*pattern),
                            pattern.add(1),
                            len.wrapping_sub(1),
                            flags,
                        ) == 0
                        {
                            found = 2;
                            super::static_tag(t);
                            let byte = *(*t).name_end;
                            *(*t).name_end = 0;
                            len = snprintf(
                                pattern,
                                LINE_SIZE,
                                c"^%s\\s\\*(".as_ptr().cast(),
                                (*t).name,
                            ) as usize;
                            if search(47, pattern, len, flags) == 0 {
                                len = snprintf(
                                    pattern,
                                    LINE_SIZE,
                                    c"^\\[#a-zA-Z_]\\.\\*\\<%s\\s\\*(".as_ptr().cast(),
                                    (*t).name,
                                ) as usize;
                                if search(47, pattern, len, flags) == 0 {
                                    found = 0;
                                }
                            }
                            *(*t).name_end = byte;
                        }
                        if found == 0 {
                            crate::message::reovim_emsg(
                                super::display::translate(
                                    c"E434: Can't find tag pattern".as_ptr().cast(),
                                ),
                                m,
                            );
                            (*slot::<Position>(*w.current_win(), super::function::WINDOW_CURSOR))
                                .line = old_line;
                        } else {
                            if found == 2 || old_ic == 0 {
                                crate::message::reovim_msg(
                                    super::display::translate(
                                        c"E435: Couldn't find tag, just guessing!".as_ptr().cast(),
                                    ),
                                    0,
                                    m,
                                );
                                if *(*m).scrolled() == 0 && *(*m).silent() == 0 {
                                    crate::message::reovim_msg_delay(1010, true, m);
                                }
                            }
                            ret = 1;
                        }
                    }
                    *s.wrapscan().cast_mut() = i32::from(old_wrap);
                    *s.ignorecase().cast_mut() = old_ic;
                    *s.smartcase().cast_mut() = old_scs;
                    crate::cursor::reovim_check_cursor(
                        *w.current_win(),
                        &raw const super::retired::reovim_cursor_host,
                    );
                } else {
                    let secure = super::retired::reovim_write_host.secure();
                    let old_secure = *secure;
                    *secure = 1;
                    *super::retired::sandbox_ptr() += 1;
                    let cursor = slot::<Position>(*w.current_win(), super::function::WINDOW_CURSOR);
                    (*cursor).line = 1;
                    (*cursor).col = 0;
                    (*cursor).extra = 0;
                    crate::command::services::reovim_do_cmdline_cmd(
                        pattern,
                        &raw const super::retired::reovim_ex_service_host,
                    );
                    ret = 1;
                    if *secure == 2 {
                        crate::message::reovim_wait_return(1, m);
                    }
                    *secure = old_secure;
                    *super::retired::sandbox_ptr() -= 1;
                }
                *super::retired::magic_overruled_ptr() = old_magic;
                if flags != 0 {
                    crate::command::settings::reovim_set_no_hlsearch(
                        old_highlight,
                        &raw const super::retired::reovim_ex_setting_host,
                    );
                }
                if getfile == -1 {
                    ret = 1;
                }
                if ret == 1 {
                    if *slot::<bool>(*w.current_buf(), super::files::BUFFER_HELP) {
                        let line =
                            (*slot::<Position>(*w.current_win(), super::function::WINDOW_CURSOR))
                                .line;
                        crate::cursor::viewport::reovim_set_topline(
                            *w.current_win(),
                            line,
                            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                        );
                    }
                    if *s.fold_flags() & FOLD_TAG != 0 && old_typed {
                        crate::fold::reovim_fold_open_cursor(
                            &raw const crate::fold::retired::reovim_fold_query_host,
                        );
                    }
                }
                if preview != 0
                    && *w.current_win() != saved_window
                    && crate::value::window::control::reovim_win_valid(
                        saved_window,
                        &raw const super::retired::reovim_window_control_host,
                    )
                {
                    crate::cursor::viewport::reovim_validate_cursor(
                        *w.current_win(),
                        (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                    );
                    crate::value::window::eval_retired::reovim_window_redraw_level(
                        *w.current_win(),
                        VALID_REDRAW,
                    );
                    crate::value::window::control::reovim_win_enter(
                        saved_window,
                        true,
                        &raw const super::retired::reovim_window_control_host,
                    );
                }
                *w.redrawing_disabled() -= 1;
            } else {
                *w.redrawing_disabled() -= 1;
                if *w.postponed_split() != 0 {
                    crate::value::window::reovim_win_close(*w.current_win(), false, false, wp);
                    *w.postponed_split() = 0;
                }
            }
        }
        *w.tag_preview() = 0;
        r.free(line.cast());
        r.free(pattern.cast());
        r.free(owned_filename.cast());
        r.free(full.cast());
        ret
    }
}
