//! Tag jumps compose canonical window/search controllers and retain recursive state rules.
use super::{Pointers, display::DisplayHost};
use crate::{
    search::patterns::SearchHost,
    value::{
        mbyte::Position,
        window::{WindowHost, control::ControlHost},
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct JumpHost {
    pub display: *const DisplayHost,
    pub windows: *const WindowHost,
    pub control: *const ControlHost,
    pub search: *const SearchHost,
    pub write: *const crate::command::write_commands::WriteHost,
    pub printing: *const crate::command::printing::PrintingHost,
    pub commands: *const crate::command::services::ServiceHost,
    pub settings: *const crate::command::settings::SettingHost,
    pub folds: *const crate::fold::QueryHost,
    pub boundary: *const crate::regex::boundaries::BoundaryHost,
    pub autocmd: *const crate::autocmd::execution::ExecutionHost,
    pub keep_help: *mut bool,
    pub magic: *mut i32,
    pub sandbox: *mut i32,
    pub nofile: *mut *mut u8,
    pub split_flags: *const i32,
    pub line_size: usize,
    pub magic_off: i32,
    pub keep_search: i32,
    pub fold_tag: u32,
    pub valid_redraw: i32,
    pub bufread_event: i32,
}
#[inline]
unsafe fn slot<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn search(h: &JumpHost, dir: i32, p: *mut u8, len: usize, flags: i32) -> i32 {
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
            h.search,
        )
    }
}
unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
unsafe fn run(
    h: &JumpHost,
    source: *const u8,
    force: i32,
    keep_help: bool,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let d = &*h.display;
        let result = &*d.results;
        let m = result.message;
        let w = &*h.windows;
        if *w.postponed_split == 0
            && !crate::value::window::reovim_check_can_set_curbuf_forceit(force, h.windows)
        {
            return 0;
        }
        let files = (*(*result.search).collect).files;
        let th = &*(*files).tag;
        let r = &*th.regex;
        let f = &*(*d.stack).function;
        let s = &*h.search;
        let old_typed = *s.key_typed;
        let preview = *w.tag_preview;
        let len = super::packed_len(th, source) + 1;
        let line = (r.alloc)(len).cast::<u8>();
        ptr::copy(source, line, len);
        let pattern = (r.alloc)(h.line_size).cast::<u8>();
        let mut owned_filename = ptr::null_mut();
        let mut full = ptr::null_mut();
        let mut ret = 0;
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        'work: {
            if super::parse_match(th, line, t) == 0 {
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
                if end.offset_from(pattern) as usize + 1 >= h.line_size {
                    break;
                }
            }
            *end = 0;
            let mut extra = pattern;
            if super::extra(th, &mut extra) == 1 {
                end = extra;
                *end = 0;
            }
            let mut filename =
                super::files::expand(&*files, (*t).filename, (*t).tag_filename, true, frame);
            owned_filename = filename;
            if !crate::filesystem::reovim_os_path_exists(filename)
                && !crate::autocmd::execution::reovim_autocmd_has_match(
                    h.bufread_event,
                    filename,
                    ptr::null_mut(),
                    h.autocmd,
                )
            {
                ret = 99;
                (r.free)((*h.nofile).cast());
                let n = crate::text::length(filename) + 1;
                *h.nofile = (r.alloc)(n).cast();
                ptr::copy_nonoverlapping(filename, *h.nofile, n);
                break 'work;
            }
            *w.redrawing_disabled += 1;
            let mut saved_window = ptr::null_mut();
            let mut getfile = 8;
            if preview != 0 {
                *w.postponed_split = 0;
                saved_window = *w.current_win;
                if *slot::<i32>(*w.current_win, w.win_preview) == 0 {
                    full = crate::paths::full_name_save(filename, false);
                    filename = full;
                    crate::command::printing::reovim_tag_prepare_preview(true, h.printing);
                }
            }
            if *w.postponed_split != 0
                && *w.switchbuf_flags & (w.switchbuf_useopen | w.switchbuf_usetab) != 0
            {
                let buffer = crate::value::window::reovim_buflist_findname_exp(filename, h.windows);
                if !buffer.is_null()
                    && !crate::value::window::reovim_swbuf_goto_win_with_buf(buffer, h.windows)
                        .is_null()
                {
                    getfile = 0;
                }
            }
            if getfile == 8 && (*w.postponed_split != 0 || *w.tab_modifier != 0) {
                if *w.switchbuf_flags & w.switchbuf_vsplit != 0 {
                    *w.split_modifiers.cast_mut() |= w.split_vertical;
                }
                if *w.switchbuf_flags & w.switchbuf_newtab != 0 && *w.tab_modifier == 0 {
                    *w.tab_modifier =
                        crate::value::window::reovim_tabpage_index(*w.current_tab, h.windows) + 1;
                }
                if crate::value::window::reovim_win_split(
                    (*w.postponed_split).max(0),
                    *h.split_flags,
                    h.windows,
                ) == 0
                {
                    *w.redrawing_disabled -= 1;
                    break 'work;
                }
                *slot::<bool>(*w.current_win, w.win_scrollbind) = false;
                *slot::<bool>(*w.current_win, w.win_cursorbind) = false;
            }
            if keep_help {
                *h.keep_help = if preview != 0 {
                    (w.help_buffer)(*slot::<*mut c_void>(saved_window, w.win_buffer))
                } else {
                    *slot::<bool>(*w.current_buf, (*files).buffer_help)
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
                    h.write,
                );
            }
            *h.keep_help = false;
            if getfile <= 0 {
                *slot::<bool>(*w.current_win, w.win_set_curswant) = true;
                *w.postponed_split = 0;
                let old_magic = *h.magic;
                *h.magic = h.magic_off;
                let old_highlight = *s.no_highlight;
                let flags =
                    if crate::text_unicode::entry_vim_strchr(*s.cpo, i32::from(b't')).is_null() {
                        h.keep_search
                    } else {
                        0
                    };
                let mut text = pattern;
                if matches!(*pattern, b'/' | b'?') {
                    text = crate::regex::boundaries::reovim_regex_skip(
                        pattern.add(1),
                        i32::from(*pattern),
                        0,
                        h.boundary,
                    )
                    .add(1);
                }
                if text > end.wrapping_sub(1) {
                    let mut len = end.offset_from(pattern) as usize;
                    let old_wrap = *s.wrapscan != 0;
                    let old_ic = *s.ignorecase;
                    let old_scs = *s.smartcase;
                    *s.wrapscan.cast_mut() = 1;
                    *s.ignorecase.cast_mut() = 0;
                    *s.smartcase.cast_mut() = 0;
                    let old_line = (*slot::<Position>(*w.current_win, f.window_cursor)).line;
                    (*slot::<Position>(*w.current_win, f.window_cursor)).line =
                        if (*t).line > 0 { (*t).line - 1 } else { 0 };
                    if search(
                        h,
                        i32::from(*pattern),
                        pattern.add(1),
                        len.wrapping_sub(1),
                        flags,
                    ) != 0
                    {
                        ret = 1;
                    } else {
                        let mut found = 1;
                        *s.ignorecase.cast_mut() = 1;
                        if search(
                            h,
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
                                h.line_size,
                                c"^%s\\s\\*(".as_ptr().cast(),
                                (*t).name,
                            ) as usize;
                            if search(h, 47, pattern, len, flags) == 0 {
                                len = snprintf(
                                    pattern,
                                    h.line_size,
                                    c"^\\[#a-zA-Z_]\\.\\*\\<%s\\s\\*(".as_ptr().cast(),
                                    (*t).name,
                                ) as usize;
                                if search(h, 47, pattern, len, flags) == 0 {
                                    found = 0;
                                }
                            }
                            *(*t).name_end = byte;
                        }
                        if found == 0 {
                            crate::message::reovim_emsg(
                                super::display::translate(
                                    d,
                                    c"E434: Can't find tag pattern".as_ptr().cast(),
                                ),
                                m,
                            );
                            (*slot::<Position>(*w.current_win, f.window_cursor)).line = old_line;
                        } else {
                            if found == 2 || old_ic == 0 {
                                crate::message::reovim_msg(
                                    super::display::translate(
                                        d,
                                        c"E435: Couldn't find tag, just guessing!".as_ptr().cast(),
                                    ),
                                    0,
                                    m,
                                );
                                if *(*m).scrolled == 0 && *(*m).silent == 0 {
                                    crate::message::reovim_msg_delay(1010, true, m);
                                }
                            }
                            ret = 1;
                        }
                    }
                    *s.wrapscan.cast_mut() = i32::from(old_wrap);
                    *s.ignorecase.cast_mut() = old_ic;
                    *s.smartcase.cast_mut() = old_scs;
                    crate::cursor::reovim_check_cursor(*w.current_win, f.cursor);
                } else {
                    let secure = (*h.write).secure;
                    let old_secure = *secure;
                    *secure = 1;
                    *h.sandbox += 1;
                    let cursor = slot::<Position>(*w.current_win, f.window_cursor);
                    (*cursor).line = 1;
                    (*cursor).col = 0;
                    (*cursor).extra = 0;
                    crate::command::services::reovim_do_cmdline_cmd(pattern, h.commands);
                    ret = 1;
                    if *secure == 2 {
                        crate::message::reovim_wait_return(1, m);
                    }
                    *secure = old_secure;
                    *h.sandbox -= 1;
                }
                *h.magic = old_magic;
                if flags != 0 {
                    crate::command::settings::reovim_set_no_hlsearch(old_highlight, h.settings);
                }
                if getfile == -1 {
                    ret = 1;
                }
                if ret == 1 {
                    if *slot::<bool>(*w.current_buf, (*files).buffer_help) {
                        let line = (*slot::<Position>(*w.current_win, f.window_cursor)).line;
                        crate::cursor::viewport::reovim_set_topline(
                            *w.current_win,
                            line,
                            (*w.mouse).viewport,
                        );
                    }
                    if *s.fold_flags & h.fold_tag != 0 && old_typed {
                        crate::fold::reovim_fold_open_cursor(h.folds);
                    }
                }
                if preview != 0
                    && *w.current_win != saved_window
                    && crate::value::window::control::reovim_win_valid(saved_window, h.control)
                {
                    crate::cursor::viewport::reovim_validate_cursor(
                        *w.current_win,
                        (*w.mouse).viewport,
                    );
                    (w.redraw_level)(*w.current_win, h.valid_redraw);
                    crate::value::window::control::reovim_win_enter(saved_window, true, h.control);
                }
                *w.redrawing_disabled -= 1;
            } else {
                *w.redrawing_disabled -= 1;
                if *w.postponed_split != 0 {
                    crate::value::window::reovim_win_close(*w.current_win, false, false, h.windows);
                    *w.postponed_split = 0;
                }
            }
        }
        *w.tag_preview = 0;
        (r.free)(line.cast());
        (r.free)(pattern.cast());
        (r.free)(owned_filename.cast());
        (r.free)(full.cast());
        ret
    }
}
/// # Safety
/// Packed match bytes and canonical live globals obey Native ownership and recursive callback lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tag_jump(
    source: *const u8,
    force: i32,
    keep_help: bool,
    frame: *mut c_void,
    host: *const JumpHost,
) -> i32 {
    unsafe { run(&*host, source, force, keep_help, frame) }
}
crate::foundations::layout!(
    reovim_tag_jump_layout,
    JumpHost {
        display,
        windows,
        control,
        search,
        write,
        printing,
        commands,
        settings,
        folds,
        boundary,
        autocmd,
        keep_help,
        magic,
        sandbox,
        nofile,
        split_flags,
        line_size,
        magic_off,
        keep_search,
        fold_tag,
        valid_redraw,
        bufread_event
    }
);
