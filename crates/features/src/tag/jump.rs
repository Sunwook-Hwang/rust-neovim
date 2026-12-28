//! Tag jumps compose canonical window/search controllers and retain recursive state rules.
use super::{TagLine, matches::TagMatch};
use crate::value::mbyte::Position;
use core::ffi::CStr;
use reovim_base::arena::WindowId;
use reovim_base::globals_retired::{CMDMOD_SPLIT, CMDMOD_TAB, cmdmod};
use reovim_base::live_state::{current_buffer, current_window, current_window_mut};
use reovim_base::typed_refs::{LiveWindow, win};
const LINE_SIZE: usize = 512;
const MAGIC_OFF: i32 = 2;
const KEEP_SEARCH: i32 = 1024;
pub(super) const FOLD_TAG: u32 = 128;
const VALID_REDRAW: i32 = 10;
const BUFREAD_EVENT: i32 = 12;
/// The pattern that a buffer holds up to its NUL.
fn pattern_text(buffer: &[u8]) -> &CStr {
    CStr::from_bytes_until_nul(buffer).unwrap_or(c"")
}
fn search(dir: i32, pattern: &CStr, flags: i32) -> bool {
    crate::search::patterns::do_search(None, dir, dir, pattern, 1, flags, None) != 0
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

pub(super) fn reovim_tag_jump(found: &TagMatch<'_>, force: i32, keep_help: bool) -> i32 {
    if reovim_base::editor_globals::postponed_split() == 0
        && !crate::value::window::reovim_check_can_set_curbuf_forceit(force)
    {
        return 0;
    }
    let old_typed = reovim_base::editor_globals::key_typed();
    let preview = reovim_base::editor_globals::g_do_tagpreview();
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
        let mut filename = super::files::expand(tag.filename(), found.tags_file.to_bytes(), true);
        if !crate::filesystem::os_path_exists(&filename)
            && !crate::autocmd::retired::has_autocmd(BUFREAD_EVENT, &filename, None)
        {
            ret = 99;
            super::retired::set_nofile_fname(filename.to_bytes());
            break 'work;
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(1);
        let mut saved_window: Option<WindowId> = None;
        let mut getfile = 8;
        if preview != 0 {
            reovim_base::editor_globals::set_postponed_split(0);
            let cur = current_window();
            saved_window = cur.and_then(LiveWindow::id);
            if cur.is_some_and(|w| w.read(win::PREVIEW) == 0) {
                filename = crate::paths::native::full_name_text(&filename, false);
                crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
            }
        }
        if reovim_base::editor_globals::postponed_split() != 0
            && reovim_base::editor_globals::SWB_FLAGS.get()
                & (crate::value::window::SWITCHBUF_USEOPEN | crate::value::window::SWITCHBUF_USETAB)
                != 0
        {
            let buffer = crate::value::window::buflist_findname_exp(Some(&filename));
            if buffer
                .map(|b| b.raw())
                .and_then(crate::value::window::swbuf_goto_win_with_buf)
                .is_some()
            {
                getfile = 0;
            }
        }
        if getfile == 8
            && (reovim_base::editor_globals::postponed_split() != 0 || cmdmod.int(CMDMOD_TAB) != 0)
        {
            if reovim_base::editor_globals::SWB_FLAGS.get() & crate::value::window::SWITCHBUF_VSPLIT
                != 0
            {
                cmdmod.set_int(
                    CMDMOD_SPLIT,
                    cmdmod.int(CMDMOD_SPLIT) | crate::value::window::SPLIT_VERTICAL,
                );
            }
            if reovim_base::editor_globals::SWB_FLAGS.get() & crate::value::window::SWITCHBUF_NEWTAB
                != 0
                && cmdmod.int(CMDMOD_TAB) == 0
            {
                cmdmod.set_int(
                    CMDMOD_TAB,
                    crate::value::window::tabpage_index(reovim_base::live_state::current_tab()) + 1,
                );
            }
            if crate::value::window::reovim_win_split(
                reovim_base::editor_globals::postponed_split().max(0),
                reovim_base::editor_globals::postponed_split_flags(),
            ) == 0
            {
                reovim_base::editor_globals::adjust_redrawing_disabled(-1);
                break 'work;
            }
            if let Some(mut cur) = current_window_mut() {
                cur.write(win::SCROLLBIND, 0);
                cur.write(win::CURSORBIND, 0);
            }
        }
        if keep_help {
            reovim_base::editor_globals::set_keep_help_flag(if preview != 0 {
                saved_window
                    .and_then(WindowId::live)
                    .and_then(|window| window.buffer())
                    .is_some_and(|buffer| buffer.is_help())
            } else {
                current_buffer().is_some_and(|buffer| buffer.is_help())
            });
        }
        if getfile == 8 {
            getfile = crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                0,
                Some(&filename),
                true,
                0,
                force != 0,
            );
        }
        reovim_base::editor_globals::set_keep_help_flag(false);
        if getfile <= 0 {
            if let Some(mut cur) = current_window_mut() {
                cur.write(win::SET_CURSWANT, 1);
            }
            reovim_base::editor_globals::set_postponed_split(0);
            let old_magic = reovim_base::editor_globals::magic_overruled();
            reovim_base::editor_globals::set_magic_overruled(MAGIC_OFF);
            let old_highlight = reovim_base::editor_globals::no_hlsearch();
            let flags = if !reovim_base::option_values::CPOPTIONS.has_flag(b't') {
                KEEP_SEARCH
            } else {
                0
            };
            let text_offset = if matches!(pattern_buffer[0], b'/' | b'?') {
                let body = pattern_text(&pattern_buffer[1..]).to_bytes();
                2 + crate::regex::split_pattern(body, pattern_buffer[0], false).end
            } else {
                0
            };
            if text_offset >= length {
                let old_wrap = reovim_base::option_values::WRAPSCAN.get();
                let old_ic = reovim_base::option_values::IGNORECASE.get();
                let old_scs = reovim_base::option_values::SMARTCASE.get();
                reovim_base::option_values::WRAPSCAN.set(true);
                reovim_base::option_values::IGNORECASE.set(false);
                reovim_base::option_values::SMARTCASE.set(false);
                let old_line = {
                    let mut cur = current_window_mut().expect("curwin is non-null");
                    let mut pos = cur.read(win::CURSOR);
                    let old_line = pos.line;
                    pos.line = if tag.line > 0 { tag.line - 1 } else { 0 };
                    cur.write(win::CURSOR, pos);
                    old_line
                };
                if search(
                    i32::from(pattern_buffer[0]),
                    pattern_text(&pattern_buffer[1..]),
                    flags,
                ) {
                    ret = 1;
                } else {
                    let mut found_tag = 1;
                    reovim_base::option_values::IGNORECASE.set(true);
                    if !search(
                        i32::from(pattern_buffer[0]),
                        pattern_text(&pattern_buffer[1..]),
                        flags,
                    ) {
                        found_tag = 2;
                        let name_bytes = tag.name();
                        format_tag_guess_pattern(&mut pattern_buffer, name_bytes, false);
                        if !search(47, pattern_text(&pattern_buffer), flags) {
                            format_tag_guess_pattern(&mut pattern_buffer, name_bytes, true);
                            if !search(47, pattern_text(&pattern_buffer), flags) {
                                found_tag = 0;
                            }
                        }
                    }
                    if found_tag == 0 {
                        crate::message::emsg_cstr(c"E434: Can't find tag pattern");
                        let mut cur = current_window_mut().expect("curwin is non-null");
                        let mut pos = cur.read(win::CURSOR);
                        pos.line = old_line;
                        cur.write(win::CURSOR, pos);
                    } else {
                        if found_tag == 2 || !old_ic {
                            crate::message::msg_cstr(c"E435: Couldn't find tag, just guessing!", 0);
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
                if let Some(mut cur) = current_window_mut() {
                    cur.write(
                        win::CURSOR,
                        Position {
                            line: 1,
                            col: 0,
                            extra: 0,
                        },
                    );
                }
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(pattern_text(
                    &pattern_buffer,
                ));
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
                if current_buffer().is_some_and(|buffer| buffer.is_help())
                    && let Some(cur) = current_window()
                {
                    let line = cur.read(win::CURSOR).line;
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(cur, line);
                }
                if reovim_base::editor_globals::FDO_FLAGS.intersects(FOLD_TAG) && old_typed {
                    crate::fold::reovim_fold_open_cursor();
                }
            }
            if preview != 0
                && current_window().and_then(LiveWindow::id) != saved_window
                && let Some(saved) = saved_window.and_then(WindowId::live)
                && crate::value::window::control::reovim_win_valid(saved.as_ptr())
            {
                if let Some(cur) = current_window() {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(cur);
                    crate::value::window::eval_retired::reovim_window_redraw_level(
                        Some(cur),
                        VALID_REDRAW,
                    );
                }
                crate::value::window::win_enter_ext(Some(saved), 1 | 8 | 16);
            }
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
        } else {
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            if reovim_base::editor_globals::postponed_split() != 0 {
                crate::value::window::win_close(current_window(), false, false);
                reovim_base::editor_globals::set_postponed_split(0);
            }
        }
    }
    reovim_base::editor_globals::set_g_do_tagpreview(0);
    ret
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
