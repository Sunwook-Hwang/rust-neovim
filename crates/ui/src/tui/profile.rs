//! Correct and augment terminfo capabilities for terminal families and versions.
use super::{Tui, env};
use crate::terminfo::entries::{self, Cap};
use core::ffi::CStr;

/// What the environment says about the terminal beyond its terminfo entry.
pub(super) struct Terminal<'a> {
    pub(super) term: &'a [u8],
    pub(super) colorterm: Option<&'a [u8]>,
    pub(super) vte: i32,
    pub(super) konsole: i32,
    pub(super) wezterm: Option<&'a [u8]>,
    pub(super) iterm: bool,
    pub(super) nsterm: bool,
}

impl Tui {
    fn set(&mut self, cap: Cap, text: &'static CStr) {
        self.ti.set(cap, Some(text));
    }

    fn missing(&mut self, cap: Cap, text: &'static CStr) {
        self.ti.set_if_missing(cap, text);
    }

    fn remove_linux_suffix(&mut self, cap: Cap, suffix: &[u8]) {
        self.ti.rewrite(cap, |text| text.strip_suffix(suffix));
    }

    pub(super) fn patch_terminfo_bugs(&mut self, terminal: &Terminal<'_>) {
        let &Terminal {
            term,
            colorterm,
            vte,
            konsole,
            iterm: iterm_env,
            nsterm,
            ..
        } = terminal;
        let bsd = entries::is_bsd_console(term);
        let is = |name: &[u8]| entries::family(term, name);
        let xterm = is(b"xterm") || nsterm;
        let hterm = is(b"hterm");
        let linux = is(b"linux");
        let rxvt = is(b"rxvt");
        let screen = is(b"screen");
        let tmux = is(b"tmux") || env("TMUX").is_some();
        let kitty = is(b"xterm-kitty");
        let native_iterm = iterm(term);
        let as_iterm = xterm && iterm_env;
        let xterm_version = env("XTERM_VERSION").is_some();
        // Cursor visibility capabilities must leave the user-selected shape alone.
        self.ti
            .rewrite(Cap::CursorNormal, |text| text.strip_prefix(b"\x1b[?12l"));
        if linux {
            self.remove_linux_suffix(Cap::CursorNormal, b"\x1b[?0c");
            self.remove_linux_suffix(Cap::CursorInvisible, b"\x1b[?1c");
        }
        if tmux || screen || kitty {
            self.ti.set_bce(false);
        }
        if xterm || hterm {
            if !hterm {
                self.missing(Cap::ToStatusLine, c"\x1b]0;");
                self.missing(Cap::FromStatusLine, c"\x07");
            }
            self.missing(Cap::EnterItalicsMode, c"\x1b[3m");
            self.missing(Cap::SetLrMargin, c"\x1b[%i%p1%d;%p2%ds");
            #[cfg(windows)]
            self.set(Cap::CursorDown, c"\x1b[B");
        } else if rxvt {
            self.missing(Cap::EnterItalicsMode, c"\x1b[3m");
            self.missing(Cap::ToStatusLine, c"\x1b]2");
            self.missing(Cap::FromStatusLine, c"\x07");
            self.set(Cap::EnterCaMode, c"\x1b[?1049h");
            self.set(Cap::ExitCaMode, c"\x1b[?1049l");
            self.set(Cap::ResetCursorStyle, c"\x1b[2 q");
            self.set(Cap::SetCursorStyle, c"\x1b[%p1%d q");
        } else if screen || tmux {
            self.missing(Cap::ToStatusLine, c"\x1b_");
            self.missing(Cap::FromStatusLine, c"\x1b\\");
            if !screen {
                self.missing(Cap::EnterItalicsMode, c"\x1b[3m");
            }
        } else if is(b"interix") {
            self.missing(Cap::CarriageReturn, c"\x0d");
        } else if linux {
            for (id, seq) in [
                (Cap::ParmUpCursor, c"\x1b[%p1%dA"),
                (Cap::ParmDownCursor, c"\x1b[%p1%dB"),
                (Cap::ParmRightCursor, c"\x1b[%p1%dC"),
                (Cap::ParmLeftCursor, c"\x1b[%p1%dD"),
            ] {
                self.missing(id, seq);
            }
        } else if native_iterm {
            self.set(Cap::EnterCaMode, c"\x1b[?1049h");
            self.set(Cap::ExitCaMode, c"\x1b[?1049l");
            self.missing(Cap::EnterItalicsMode, c"\x1b[3m");
        }
        if self.ti.entry().max_colors < 256 {
            if xterm && xterm_version && !bsd || native_iterm || as_iterm {
                self.ti.set_max_colors(256);
                self.set(Cap::SetAForeground, XTERM_SETAF_256_COLON);
                self.set(Cap::SetABackground, XTERM_SETAB_256_COLON);
            } else if konsole != 0
                || xterm
                || is(b"gnome")
                || is(b"vte")
                || rxvt
                || is(b"st")
                || is(b"putty")
                || linux
                || tmux
                || colorterm.is_some_and(|color| color.windows(3).any(|s| s == b"256"))
                || term.windows(3).any(|s| s == b"256")
            {
                self.ti.set_max_colors(256);
                self.set(Cap::SetAForeground, XTERM_SETAF_256);
                self.set(Cap::SetABackground, XTERM_SETAB_256);
            }
        }
        if self.ti.entry().max_colors < 16 && colorterm.is_some() {
            self.ti.set_max_colors(16);
            self.missing(Cap::SetAForeground, XTERM_SETAF_16);
            self.missing(Cap::SetABackground, XTERM_SETAB_16);
        }
        if is(b"st") || vte != 0 && vte < 3900 || konsole != 0 {
            self.ti.set(Cap::ResetCursorStyle, None);
        }
        if !bsd
            && (xterm
                || is(b"putty")
                || hterm
                || vte != 0
                || konsole != 0
                || tmux
                || screen
                || is(b"st")
                || native_iterm
                || is(b"teraterm")
                || is(b"alacritty")
                || is(b"cygwin")
                || is(b"foot")
                || kitty
                || is(b"xterm-ghostty")
                || linux && (xterm_version || colorterm.is_some()))
        {
            self.set(Cap::SetCursorStyle, c"\x1b[%p1%d q");
            self.set(Cap::ResetCursorStyle, c"\x1b[0 q");
        } else if linux {
            // Translate the DECSCUSR index into a Linux console cursor shape.
            const LINUX_CURSOR_STYLE: &CStr = c"\x1b[?%?%p1%{2}%<%t%{8}%e%p1%{2}%=%t%{112}%e%p1%{3}%=%t%{4}%e%p1%{4}%=%t%{4}%e%p1%{5}%=%t%{2}%e%p1%{6}%=%t%{2}%e%{0}%;%dc";
            self.set(Cap::SetCursorStyle, LINUX_CURSOR_STYLE);
            self.set(Cap::ResetCursorStyle, c"\x1b[?c");
        }
    }

    pub(super) fn augment_terminfo(&mut self, terminal: &Terminal<'_>) {
        let &Terminal {
            term,
            vte,
            konsole,
            wezterm,
            iterm: iterm_env,
            nsterm,
            ..
        } = terminal;
        let bsd = entries::is_bsd_console(term);
        let is = |name: &[u8]| entries::family(term, name);
        let xterm = is(b"xterm") || nsterm;
        let hterm = is(b"hterm");
        let rxvt = is(b"rxvt");
        let screen = is(b"screen");
        let tmux = is(b"tmux") || env("TMUX").is_some();
        let is_iterm = iterm(term) || xterm && iterm_env;
        if is(b"dtterm") || xterm || konsole != 0 || is(b"teraterm") || rxvt {
            self.can_resize_screen = true;
        }
        if is(b"putty") || xterm || hterm || rxvt {
            self.reset_scroll_region = b"\x1b[r";
        }
        self.enter_altfont_mode = b"\x1b[11m";
        let true_xterm = xterm && env("XTERM_VERSION").is_some() && !bsd;
        // Old VTE leaks memory for colon-delimited RGB parameters.
        let colon = !tmux && !screen && vte == 0 && (is_iterm || true_xterm);
        self.missing(
            Cap::SetRgbForeground,
            if colon {
                c"\x1b[38:2:%p1%d:%p2%d:%p3%dm"
            } else {
                c"\x1b[38;2;%p1%d;%p2%d;%p3%dm"
            },
        );
        self.missing(
            Cap::SetRgbBackground,
            if colon {
                c"\x1b[48:2:%p1%d:%p2%d:%p3%dm"
            } else {
                c"\x1b[48;2;%p1%d;%p2%d;%p3%dm"
            },
        );
        if is_iterm {
            self.missing(
                Cap::SetCursorColor,
                if tmux {
                    c"\x1bPtmux;\x1b\x1b]Pl%p1%06x\x1b\\\x1b\\"
                } else {
                    c"\x1b]Pl%p1%06x\x1b\\"
                },
            );
        } else if (xterm || hterm || rxvt || tmux || is(b"alacritty") || is(b"st"))
            && (vte == 0 || vte >= 3900)
        {
            self.missing(Cap::SetCursorColor, c"\x1b]12;%p1%s\x07");
        }
        // Cs takes a string in some entries and a numeric color in others.
        if let Some(color) = self.ti.get(Cap::SetCursorColor) {
            self.set_cursor_color_as_str = color.windows(2).any(|x| x == b"%s");
            self.missing(Cap::ResetCursorColor, c"\x1b]112\x07");
        }
        if self.ti.has(Cap::ToStatusLine) && self.ti.has(Cap::FromStatusLine) {
            self.can_set_title = true;
        }
        self.enable_focus_reporting = if rxvt {
            b"\x1b[?1004h\x1b]777;focus;on\x07".as_slice()
        } else {
            b"\x1b[?1004h"
        };
        self.disable_focus_reporting = if rxvt {
            b"\x1b[?1004l\x1b]777;focus;off\x07".as_slice()
        } else {
            b"\x1b[?1004l"
        };
        if self.ti.has(Cap::SetUnderlineStyle)
            || vte >= 5102
            || konsole >= 221170
            || self.ti.entry().underline
            || wezterm.is_some_and(|version| version > b"20210203-095643")
        {
            self.enable_extended_underline();
        }
        self.input.key_encoding = if is(b"xterm-kitty") || vte != 0 && vte < 5400 {
            0
        } else {
            2
        };
    }
}

fn iterm(term: &[u8]) -> bool {
    [b"iterm".as_slice(), b"iterm2", b"iTerm.app", b"iTerm2.app"]
        .iter()
        .any(|name| entries::family(term, name))
}
const XTERM_SETAF_256_COLON: &CStr =
    c"\x1b[%?%p1%{8}%<%t3%p1%d%e%p1%{16}%<%t9%p1%{8}%-%d%e38:5:%p1%d%;m";
const XTERM_SETAB_256_COLON: &CStr =
    c"\x1b[%?%p1%{8}%<%t4%p1%d%e%p1%{16}%<%t10%p1%{8}%-%d%e48:5:%p1%d%;m";
const XTERM_SETAF_256: &CStr = c"\x1b[%?%p1%{8}%<%t3%p1%d%e%p1%{16}%<%t9%p1%{8}%-%d%e38;5;%p1%d%;m";
const XTERM_SETAB_256: &CStr =
    c"\x1b[%?%p1%{8}%<%t4%p1%d%e%p1%{16}%<%t10%p1%{8}%-%d%e48;5;%p1%d%;m";
const XTERM_SETAF_16: &CStr = c"\x1b[%?%p1%{8}%<%t3%p1%d%e%p1%{16}%<%t9%p1%{8}%-%d%e39%;m";
const XTERM_SETAB_16: &CStr = c"\x1b[%?%p1%{8}%<%t4%p1%d%e%p1%{16}%<%t10%p1%{8}%-%d%e39%;m";
