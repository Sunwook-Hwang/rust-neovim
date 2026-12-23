//! Load, patch and activate the terminal's capabilities before starting input.
use super::{Tui, env, profile::Terminal};
use crate::terminfo::entries::{self, Cap, TermCaps};
use std::ffi::CString;

/// `atoi()` of environment variable `name`, or `fallback` when it is unset.
fn env_number(name: &str, fallback: i32) -> i32 {
    env(name).map_or(fallback, |text| crate::api::command::parse_c_atoi(&text))
}

/// `$TERM`; on Windows, falling back to a guess from the console.
fn term_name() -> Option<Vec<u8>> {
    let term = env("TERM");
    #[cfg(windows)]
    {
        let mut guessed = core::ptr::null();
        // SAFETY: the guess is null or a static NUL-terminated name.
        // UV_TTY_SUPPORTED == 0 in libuv's uv_tty_vtermstate_t.
        unsafe {
            // Also with $TERM set: this turns on the console's escape sequence processing.
            crate::os_win_console::reovim_os_tty_guess_term(&mut guessed, 1, 0);
            if term.is_none() && !guessed.is_null() {
                crate::environment::reovim_os_setenv(c"TERM".as_ptr().cast(), guessed, 1);
                let name = core::ffi::CStr::from_ptr(guessed.cast());
                return Some(name.to_bytes().to_vec());
            }
        }
    }
    term
}

impl Tui {
    pub(super) fn terminfo_start(&mut self) {
        self.bufpos = 0;
        self.default_attr = false;
        self.can_clear_attr = false;
        self.is_invisible = true;
        self.want_invisible = false;
        self.busy = false;
        self.set_cursor_color_as_str = false;
        self.cursor_has_color = false;
        self.resize_events_enabled = false;
        self.mode_grapheme_clusters = false;
        self.mode_resize_events = false;
        self.mode_theme_updates = false;
        self.showing_mode = 0;
        self.enable_focus_reporting = b"";
        self.disable_focus_reporting = b"";
        self.tty.detect();

        let term = term_name();
        let from_database = term.as_deref().and_then(TermCaps::from_database);
        self.terminfo_found_in_db = from_database.is_some();
        let term = term.unwrap_or_default();
        (self.ti, self.term) = match from_database {
            Some(caps) => (caps, CString::new(term.as_slice()).unwrap_or_default()),
            None => {
                let (caps, name) = TermCaps::from_builtin(&term);
                (caps, name.to_owned())
            }
        };

        let color = env("COLORTERM");
        let app = env("TERM_PROGRAM").unwrap_or_default();
        let version = env("TERM_PROGRAM_VERSION");
        let family = |name: &[u8]| entries::family(&term, name);
        let has_program = |name: &[u8]| app.windows(name.len()).any(|s| s == name);
        let nsterm = has_program(b"Apple_Terminal") || family(b"nsterm");
        let konsole = family(b"konsole")
            || env("KONSOLE_PROFILE_NAME").is_some()
            || env("KONSOLE_DBUS_SESSION").is_some();
        let screen = family(b"screen");
        let tmux = family(b"tmux") || env("TMUX").is_some();
        let terminal = Terminal {
            term: &term,
            colorterm: color.as_deref(),
            vte: env_number("VTE_VERSION", 0),
            konsole: env_number("KONSOLE_VERSION", i32::from(konsole)),
            wezterm: version.as_deref().filter(|_| app == b"WezTerm"),
            iterm: has_program(b"iTerm.app"),
            nsterm,
        };
        self.screen_or_tmux = screen || tmux;
        // Detect native truecolor before adding fallback RGB capabilities.
        self.rgb = self.term_has_truecolor(color.as_deref());
        self.patch_terminfo_bugs(&terminal);
        self.augment_terminfo(&terminal);
        self.can_change_scroll_region = self.ti.has(Cap::ChangeScrollRegion);
        self.can_set_lr_margin = self.ti.has(Cap::SetLrMargin);
        self.can_scroll = [
            Cap::DeleteLine,
            Cap::ParmDeleteLine,
            Cap::InsertLine,
            Cap::ParmInsertLine,
        ]
        .into_iter()
        .all(|cap| self.ti.has(cap));
        self.can_erase_chars = self.ti.has(Cap::EraseChars);
        self.immediate_wrap_after_last_column =
            family(b"conemu") || family(b"cygwin") || family(b"win32con") || family(b"interix");
        self.bce = self.ti.entry().bce;
        reovim_base::editor_globals::set_t_colors(self.ti.entry().max_colors);
        for cap in [Cap::EnterCaMode, Cap::KeypadXmit, Cap::ClearScreen] {
            self.terminfo_out(cap);
        }
        self.set_term_mode(2004, true);
        self.has_left_and_right_margin_mode = false;
        self.has_sync_mode = false;
        if !nsterm {
            for mode in [69, 2026, 2027, 2031, 2048] {
                self.request_term_mode(mode);
            }
        }
        // Screen, tmux and Terminal.app cannot reliably answer DECRQSS.
        if !(self.ti.has(Cap::SetUnderlineStyle) || screen || tmux || nsterm) {
            self.query_extended_underline();
        }
        self.query_kitty_keyboard();
        self.query_bg_color_noflush();
        self.tty.open();
        self.flush_buf();
    }
}
