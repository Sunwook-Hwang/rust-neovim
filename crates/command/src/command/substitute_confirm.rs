//! The question `:s///c` asks at each match, and its answer.
use super::{
    ex_cmds_retired::{
        do_check_cursorbind, getcmdline_prompt, getvcol, gotocmdline, scrolldown_clamp,
        scrollup_clamp,
    },
    ex_docmd_retired::{directory_native, empty_callback, normal_native, setmouse, update_topline},
    operations::cursor,
    printing::reovim_print_line_body,
    ranges::{cur_window, live_buffer, live_window},
    substitute_controller::UI_MESSAGES,
    substitute_matches::move_cursor,
    substitution::Flags,
};
use crate::{
    allocation::reovim_xfree,
    regex::Pos,
    startup::globals_retired::{search_match_endcol, search_match_lines},
    storage::memline::{native::with_buf_line, replace_current_line},
};
use core::{ffi::CStr, ptr};
use reovim_base::{editor_globals, option_values::LAZYREDRAW, text::stored_text};
use reovim_state::typed_refs::win;

const EXPAND_NOTHING: i32 = 0;
const HLF_R: i32 = 18;
const REDRAW_SOME_VALID: i32 = 35;

/// A key typed at the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Decided(Decision),
    ScrollUp,
    ScrollDown,
    /// Asks again.
    Other,
}

/// What happens to the match, and to those after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Yes,
    No,
    /// This one and all others, without asking.
    All,
    /// This one and no other.
    Last,
    Quit,
}

impl Answer {
    fn from_key(key: i32) -> Self {
        const CTRL_C: u8 = 3;
        const CTRL_E: u8 = 5;
        const CTRL_Y: u8 = 25;
        const ESC: u8 = 27;
        match u8::try_from(key) {
            Ok(b'y') => Self::Decided(Decision::Yes),
            Ok(b'n') => Self::Decided(Decision::No),
            Ok(b'a') => Self::Decided(Decision::All),
            Ok(b'l') => Self::Decided(Decision::Last),
            Ok(b'q' | ESC | CTRL_C) => Self::Decided(Decision::Quit),
            Ok(CTRL_E) => Self::ScrollUp,
            Ok(CTRL_Y) => Self::ScrollDown,
            _ => Self::Other,
        }
    }
}

/// A match the user is asked about.
pub(super) struct Question<'a> {
    pub(super) line: i32,
    pub(super) start: Pos,
    pub(super) end: Pos,
    /// The line with the replacements made in it so far, when there are any.
    pub(super) so_far: Option<Vec<u8>>,
    pub(super) new_text: &'a [u8],
    pub(super) flags: Flags,
}

/// Keeps `u` in 'cpoptions' from starting a new undo entry while the question is open.
fn holds_undo_sync() -> bool {
    reovim_base::option_values::CPOPTIONS.has_flag(b'u')
}

impl Question<'_> {
    pub(super) fn ask(&self) -> Decision {
        let state = normal_native::state();
        move_cursor(|cursor| cursor.col = self.start.col);
        if live_window().read(win::CURSORBIND) != 0 {
            do_check_cursorbind();
        }
        if holds_undo_sync() {
            editor_globals::set_no_u_sync(editor_globals::no_u_sync() + 1);
        }
        let decision = loop {
            let key = if editor_globals::exmode_active() {
                self.key_in_ex_mode()
            } else {
                self.key_on_screen()
            };
            editor_globals::set_need_wait_return(false);
            match Answer::from_key(key) {
                Answer::Decided(decision) => break decision,
                Answer::ScrollUp => scrollup_clamp(),
                Answer::ScrollDown => scrolldown_clamp(),
                Answer::Other => {}
            }
        };
        normal_native::set_state(state);
        setmouse();
        if holds_undo_sync() {
            editor_globals::set_no_u_sync(editor_globals::no_u_sync() - 1);
        }
        decision
    }

    /// Prints the line with carets below the match and reads an answer in a line of its own.
    fn key_in_ex_mode(&self) -> i32 {
        let flags = self.flags;
        reovim_print_line_body(self.line, flags.do_number, flags.do_list);
        let numbered = flags.do_number || live_window().read(win::NUMBER) != 0;
        let (mut first, mut last) = (0, 0);
        // SAFETY: The current window and its cursor are live and the columns are locals.
        unsafe {
            let none = ptr::null_mut();
            getvcol(cur_window(), cursor(), &mut first, none, none);
            move_cursor(|cursor| cursor.col = (self.end.col - 1).max(0));
            getvcol(cur_window(), cursor(), none, none, &mut last);
            if numbered {
                let width = crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(cur_window());
                first += width + 1;
                last += width + 1;
            }
        }
        move_cursor(|cursor| cursor.col = self.start.col);
        let prompt = build_confirm_caret_prompt(first, last);
        // SAFETY: The answer is null or a text that is freed here.
        let key = unsafe {
            let answer = getcmdline_prompt(
                -1,
                CStr::from_bytes_until_nul(&prompt).ok(),
                0,
                EXPAND_NOTHING,
                None,
                empty_callback(),
                reovim_base::expand::PromptKeys::default(),
            );
            if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_MESSAGES) {
                crate::message::msg_putchar(10);
            }
            let key = answer.as_ref().map_or(0, |&key| i32::from(key));
            reovim_xfree(answer.cast());
            key
        };
        if editor_globals::ex_normal_busy() != 0 && key == 0 {
            return i32::from(b'q');
        }
        key
    }

    /// Shows the match highlighted, in the line as it is so far, and reads a key.
    fn key_on_screen(&self) -> i32 {
        let write_fold = |value: i32| {
            if let Some(mut window) = crate::value::window::host::curwin_live_mut() {
                window.write(win::FOLDENABLE, value);
            }
        };
        let lazy = LAZYREDRAW.get();
        let fold = live_window().read(win::FOLDENABLE);
        write_fold(0);
        let disabled = editor_globals::redrawing_disabled();
        editor_globals::set_redrawing_disabled(0);
        LAZYREDRAW.set(false);
        let mut longer = 0;
        let original = self.so_far.as_ref().map(|so_far| {
            let original =
                with_buf_line(live_buffer(), self.line, |line| stored_text(line).to_vec());
            longer = so_far.len() as i32 - original.len() as i32;
            move_cursor(|cursor| cursor.col += longer);
            replace_current_line(self.line, so_far);
            original
        });
        let rows = self.end.line - self.start.line;
        let end = self.end.col + longer;
        search_match_lines.set_int(0, rows);
        // An empty match at the start of the line shows as one column.
        search_match_endcol.set_int(0, if rows == 0 && end == 0 { 1 } else { end });
        editor_globals::set_highlight_match(1);
        update_topline(super::ranges::live_window());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(super::ranges::live_window());
        // SAFETY: The current window is live.
        unsafe {
            use crate::upcalls_l6_screen as screen;
            screen::reovim_upcall_l6s_redraw_later(cur_window(), REDRAW_SOME_VALID);
            screen::reovim_upcall_l6s_show_cursor_info_later(true);
            crate::upcalls_ui::reovim_upcall_l6s_update_screen();
            screen::reovim_upcall_l6s_redraw_later(cur_window(), REDRAW_SOME_VALID);
        }
        write_fold(fold);
        let prompt = build_replace_confirm_prompt(self.new_text);
        let prompt = CStr::from_bytes_until_nul(&prompt).ok();
        let key = super::services::prompt_for_input(prompt, HLF_R, true);
        editor_globals::set_highlight_match(0);
        editor_globals::set_msg_didout(false);
        gotocmdline(true);
        LAZYREDRAW.set(lazy);
        editor_globals::set_redrawing_disabled(disabled);
        if let Some(original) = original {
            replace_current_line(self.line, &original);
        }
        key
    }
}
/// Carets below the columns from `start_col` to `end_col`, NUL-terminated.
fn build_confirm_caret_prompt(start_col: i32, end_col: i32) -> Vec<u8> {
    let sc = start_col.max(0) as usize;
    let ec = end_col.max(start_col.max(0)) as usize;
    let carets = ec - sc + 1;
    let mut out = Vec::with_capacity(sc + carets + 1);
    out.resize(sc, b' ');
    out.resize(sc + carets, b'^');
    out.push(0);
    out
}

/// Pure Safe Rust builder for the `:substitute` interactive confirm prompt, capped at 1024 bytes + NUL.
fn build_replace_confirm_prompt(sub: &[u8]) -> Vec<u8> {
    const MAX_LEN: usize = 1024;
    const PREFIX: &[u8] = b"replace with ";
    const SUFFIX: &[u8] = b"? (y)es/(n)o/(a)ll/(q)uit/(l)ast/scroll up(^E)/down(^Y)";
    let mut out = Vec::with_capacity((PREFIX.len() + sub.len() + SUFFIX.len()).min(MAX_LEN) + 1);
    for part in [PREFIX, sub, SUFFIX] {
        let remaining = MAX_LEN.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        out.extend_from_slice(&part[..part.len().min(remaining)]);
    }
    out.push(0);
    out
}

#[cfg(test)]
mod confirm_prompt_tests {
    use super::{build_confirm_caret_prompt, build_replace_confirm_prompt};

    #[test]
    fn confirm_caret_prompt_handles_normal_and_clamped_columns() {
        assert_eq!(build_confirm_caret_prompt(2, 4), b"  ^^^\0");
        assert_eq!(build_confirm_caret_prompt(0, 0), b"^\0");
        assert_eq!(build_confirm_caret_prompt(5, 2), b"     ^\0");
        assert_eq!(build_confirm_caret_prompt(-2, 1), b"^^\0");
    }

    #[test]
    fn replace_confirm_prompt_formats_and_caps_at_iosize() {
        assert_eq!(
            build_replace_confirm_prompt(b"foo"),
            b"replace with foo? (y)es/(n)o/(a)ll/(q)uit/(l)ast/scroll up(^E)/down(^Y)\0"
        );
        let huge = vec![b'x'; 2000];
        let capped = build_replace_confirm_prompt(&huge);
        assert_eq!(capped.len(), 1025);
        assert_eq!(capped[1024], 0);
        assert!(capped.starts_with(b"replace with xxx"));
    }
}
