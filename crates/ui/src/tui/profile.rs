//! Correct and augment terminfo capabilities for terminal families and versions.
use super::{
    Tui,
    output::{self, cap},
    reovim_tui_enable_extended_underline, write,
};
use crate::{
    allocation::reovim_arena_memdupz,
    environment::reovim_os_env_exists as os_env_exists,
    terminfo::entries::{self, Entry},
};
use core::{ffi::CStr, ptr};
#[repr(C)]
pub(super) struct Profile {
    pub(super) ti: usize,
    pub(super) ti_arena: usize,
    pub(super) can_resize_screen: usize,
    pub(super) reset_scroll_region: usize,
    pub(super) enter_altfont_mode: usize,
    pub(super) set_cursor_color_as_str: usize,
    pub(super) can_set_title: usize,
    pub(super) enable_focus_reporting: usize,
    pub(super) disable_focus_reporting: usize,
    pub(super) key_encoding: usize,
    pub(super) cursor_normal: i32,
    pub(super) cursor_invisible: i32,
    pub(super) to_status_line: i32,
    pub(super) from_status_line: i32,
    pub(super) enter_italics_mode: i32,
    pub(super) set_lr_margin: i32,
    pub(super) cursor_down: i32,
    pub(super) enter_ca_mode: i32,
    pub(super) exit_ca_mode: i32,
    pub(super) reset_cursor_style: i32,
    pub(super) set_cursor_style: i32,
    pub(super) carriage_return: i32,
    pub(super) parm_up_cursor: i32,
    pub(super) parm_down_cursor: i32,
    pub(super) parm_right_cursor: i32,
    pub(super) parm_left_cursor: i32,
    pub(super) set_a_foreground: i32,
    pub(super) set_a_background: i32,
    pub(super) set_rgb_foreground: i32,
    pub(super) set_rgb_background: i32,
    pub(super) set_cursor_color: i32,
    pub(super) reset_cursor_color: i32,
    pub(super) set_underline_style: i32,
}
unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    if p.is_null() {
        &[]
    } else {
        unsafe { CStr::from_ptr(p.cast()).to_bytes() }
    }
}
unsafe fn set(tui: Tui, id: i32, val: &'static CStr) {
    unsafe {
        output::reovim_tui_terminfo_set_str(tui, id, val.as_ptr().cast());
    }
}
unsafe fn missing(tui: Tui, id: i32, val: &'static CStr) {
    unsafe {
        output::reovim_tui_terminfo_set_if_empty(tui, id, val.as_ptr().cast());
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
unsafe fn remove_linux_suffix(tui: Tui, id: i32, suffix: &[u8]) {
    unsafe {
        let slot = cap(tui, id);
        let source = *slot;
        if let Some(normal) = bytes(source).strip_suffix(suffix) {
            *slot = reovim_arena_memdupz(
                tui.byte_add(super::retired::profile_host().ti_arena).cast(),
                source,
                normal.len(),
                crate::allocation::host(),
            );
        }
    }
}

pub(super) unsafe extern "C" fn reovim_tui_patch_terminfo_bugs(
    tui: Tui,
    term: *const u8,
    color: *const u8,
    vte: i32,
    konsole: i32,
    iterm_env: bool,
    nsterm: bool,
) {
    unsafe {
        let h = super::retired::profile_host();
        let entry = tui.byte_add(h.ti).cast::<Entry>();
        let bsd = entries::terminfo_is_bsd_console(term.cast());
        let term = bytes(term);
        let is = |name: &[u8]| entries::family(term, name);
        let xterm = is(b"xterm") || nsterm;
        let hterm = is(b"hterm");
        let linux = is(b"linux");
        let rxvt = is(b"rxvt");
        let screen = is(b"screen");
        let tmux = is(b"tmux") || os_env_exists(c"TMUX".as_ptr().cast(), true);
        let kitty = is(b"xterm-kitty");
        let native_iterm = iterm(term);
        let as_iterm = xterm && iterm_env;
        let xterm_version = os_env_exists(c"XTERM_VERSION".as_ptr().cast(), true);
        // Cursor visibility capabilities must leave the user-selected shape alone.
        let normal = *cap(tui, h.cursor_normal);
        let prefix = b"\x1b[?12l";
        if bytes(normal).starts_with(prefix) {
            *cap(tui, h.cursor_normal) = normal.add(prefix.len());
        }
        if linux {
            remove_linux_suffix(tui, h.cursor_normal, b"\x1b[?0c");
            remove_linux_suffix(tui, h.cursor_invisible, b"\x1b[?1c");
        }
        if tmux || screen || kitty {
            (*entry).bce = false;
        }
        if xterm || hterm {
            if !hterm {
                missing(tui, h.to_status_line, c"\x1b]0;");
                missing(tui, h.from_status_line, c"\x07");
            }
            missing(tui, h.enter_italics_mode, c"\x1b[3m");
            missing(tui, h.set_lr_margin, c"\x1b[%i%p1%d;%p2%ds");
            #[cfg(windows)]
            set(tui, h.cursor_down, c"\x1b[B");
        } else if rxvt {
            missing(tui, h.enter_italics_mode, c"\x1b[3m");
            missing(tui, h.to_status_line, c"\x1b]2");
            missing(tui, h.from_status_line, c"\x07");
            set(tui, h.enter_ca_mode, c"\x1b[?1049h");
            set(tui, h.exit_ca_mode, c"\x1b[?1049l");
            set(tui, h.reset_cursor_style, c"\x1b[2 q");
            set(tui, h.set_cursor_style, c"\x1b[%p1%d q");
        } else if screen || tmux {
            missing(tui, h.to_status_line, c"\x1b_");
            missing(tui, h.from_status_line, c"\x1b\\");
            if !screen {
                missing(tui, h.enter_italics_mode, c"\x1b[3m");
            }
        } else if is(b"interix") {
            missing(tui, h.carriage_return, c"\x0d");
        } else if linux {
            for (id, seq) in [
                (h.parm_up_cursor, c"\x1b[%p1%dA"),
                (h.parm_down_cursor, c"\x1b[%p1%dB"),
                (h.parm_right_cursor, c"\x1b[%p1%dC"),
                (h.parm_left_cursor, c"\x1b[%p1%dD"),
            ] {
                missing(tui, id, seq);
            }
        } else if native_iterm {
            set(tui, h.enter_ca_mode, c"\x1b[?1049h");
            set(tui, h.exit_ca_mode, c"\x1b[?1049l");
            missing(tui, h.enter_italics_mode, c"\x1b[3m");
        }
        let color_bytes = bytes(color);
        if (*entry).max_colors < 256 {
            if xterm && xterm_version && !bsd || native_iterm || as_iterm {
                (*entry).max_colors = 256;
                set(tui, h.set_a_foreground, XTERM_SETAF_256_COLON);
                set(tui, h.set_a_background, XTERM_SETAB_256_COLON);
            } else if konsole != 0
                || xterm
                || is(b"gnome")
                || is(b"vte")
                || rxvt
                || is(b"st")
                || is(b"putty")
                || linux
                || tmux
                || color_bytes.windows(3).any(|s| s == b"256")
                || term.windows(3).any(|s| s == b"256")
            {
                (*entry).max_colors = 256;
                set(tui, h.set_a_foreground, XTERM_SETAF_256);
                set(tui, h.set_a_background, XTERM_SETAB_256);
            }
        }
        if (*entry).max_colors < 16 && !color.is_null() {
            (*entry).max_colors = 16;
            missing(tui, h.set_a_foreground, XTERM_SETAF_16);
            missing(tui, h.set_a_background, XTERM_SETAB_16);
        }
        if is(b"st") || vte != 0 && vte < 3900 || konsole != 0 {
            *cap(tui, h.reset_cursor_style) = ptr::null();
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
                || linux && (xterm_version || !color.is_null()))
        {
            set(tui, h.set_cursor_style, c"\x1b[%p1%d q");
            set(tui, h.reset_cursor_style, c"\x1b[0 q");
        } else if linux {
            // Translate the DECSCUSR index into a Linux console cursor shape.
            const LINUX_CURSOR_STYLE: &CStr = c"\x1b[?%?%p1%{2}%<%t%{8}%e%p1%{2}%=%t%{112}%e%p1%{3}%=%t%{4}%e%p1%{4}%=%t%{4}%e%p1%{5}%=%t%{2}%e%p1%{6}%=%t%{2}%e%{0}%;%dc";
            set(tui, h.set_cursor_style, LINUX_CURSOR_STYLE);
            set(tui, h.reset_cursor_style, c"\x1b[?c");
        }
    }
}
pub(super) unsafe extern "C" fn reovim_tui_augment_terminfo(
    tui: Tui,
    term: *const u8,
    vte: i32,
    konsole: i32,
    wez: *const u8,
    iterm_env: bool,
    nsterm: bool,
) {
    unsafe {
        let h = super::retired::profile_host();
        let entry = tui.byte_add(h.ti).cast::<Entry>();
        let bsd = entries::terminfo_is_bsd_console(term.cast());
        let term = bytes(term);
        let is = |name: &[u8]| entries::family(term, name);
        let xterm = is(b"xterm") || nsterm;
        let hterm = is(b"hterm");
        let rxvt = is(b"rxvt");
        let screen = is(b"screen");
        let tmux = is(b"tmux") || os_env_exists(c"TMUX".as_ptr().cast(), true);
        let is_iterm = iterm(term) || xterm && iterm_env;
        if is(b"dtterm") || xterm || konsole != 0 || is(b"teraterm") || rxvt {
            write(tui, h.can_resize_screen, true);
        }
        if is(b"putty") || xterm || hterm || rxvt {
            write(tui, h.reset_scroll_region, c"\x1b[r".as_ptr());
        }
        write(tui, h.enter_altfont_mode, c"\x1b[11m".as_ptr());
        let true_xterm = xterm && os_env_exists(c"XTERM_VERSION".as_ptr().cast(), true) && !bsd;
        // Old VTE leaks memory for colon-delimited RGB parameters.
        let colon = !tmux && !screen && vte == 0 && (is_iterm || true_xterm);
        missing(
            tui,
            h.set_rgb_foreground,
            if colon {
                c"\x1b[38:2:%p1%d:%p2%d:%p3%dm"
            } else {
                c"\x1b[38;2;%p1%d;%p2%d;%p3%dm"
            },
        );
        missing(
            tui,
            h.set_rgb_background,
            if colon {
                c"\x1b[48:2:%p1%d:%p2%d:%p3%dm"
            } else {
                c"\x1b[48;2;%p1%d;%p2%d;%p3%dm"
            },
        );
        if is_iterm {
            missing(
                tui,
                h.set_cursor_color,
                if tmux {
                    c"\x1bPtmux;\x1b\x1b]Pl%p1%06x\x1b\\\x1b\\"
                } else {
                    c"\x1b]Pl%p1%06x\x1b\\"
                },
            );
        } else if (xterm || hterm || rxvt || tmux || is(b"alacritty") || is(b"st"))
            && (vte == 0 || vte >= 3900)
        {
            missing(tui, h.set_cursor_color, c"\x1b]12;%p1%s\x07");
        }
        // Cs takes a string in some entries and a numeric color in others.
        let color = *cap(tui, h.set_cursor_color);
        if !color.is_null() {
            write(
                tui,
                h.set_cursor_color_as_str,
                bytes(color).windows(2).any(|x| x == b"%s"),
            );
            missing(tui, h.reset_cursor_color, c"\x1b]112\x07");
        }
        if !(*cap(tui, h.to_status_line)).is_null() && !(*cap(tui, h.from_status_line)).is_null() {
            write(tui, h.can_set_title, true);
        }
        write(
            tui,
            h.enable_focus_reporting,
            if rxvt {
                c"\x1b[?1004h\x1b]777;focus;on\x07"
            } else {
                c"\x1b[?1004h"
            }
            .as_ptr(),
        );
        write(
            tui,
            h.disable_focus_reporting,
            if rxvt {
                c"\x1b[?1004l\x1b]777;focus;off\x07"
            } else {
                c"\x1b[?1004l"
            }
            .as_ptr(),
        );
        if !(*cap(tui, h.set_underline_style)).is_null()
            || vte >= 5102
            || konsole >= 221170
            || (*entry).underline
            || bytes(wez) > b"20210203-095643".as_slice()
        {
            reovim_tui_enable_extended_underline(tui);
        }
        write(
            tui,
            h.key_encoding,
            if is(b"xterm-kitty") || vte != 0 && vte < 5400 {
                0i32
            } else {
                2i32
            },
        );
    }
}
