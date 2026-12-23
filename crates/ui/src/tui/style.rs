//! Cursor shapes, terminal UI options, and screen capture.
use super::{Tui, log, uv_message};
use crate::{
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    event_args::Arg,
    input::tui::stream::{boolean, send, string},
    runtime_rs::uv::os,
    terminfo::{
        Param,
        entries::{Cap, terminfo_info_msg},
    },
};
use std::{
    borrow::Cow,
    fs::File,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

/// The part of a 'guicursor' mode the terminal can show.
#[derive(Clone, Copy, Default)]
pub(super) struct CursorShape {
    shape: i32,
    blinkon: i32,
    blinkoff: i32,
    attr_id: i32,
}

static ENABLED: AtomicBool = AtomicBool::new(false);

fn decode_cursor_shape_bytes(name: &[u8]) -> Option<i32> {
    match name {
        b"block" => Some(0),
        b"horizontal" => Some(1),
        b"vertical" => Some(2),
        _ => None,
    }
}

fn decode_cursor_shape(name: &[u8]) -> i32 {
    decode_cursor_shape_bytes(name).unwrap_or_else(|| {
        log(
            3,
            c"tui_cursor_decode_shape",
            format_args!("Unknown shape value '{}'", String::from_utf8_lossy(name)),
        );
        0
    })
}

fn decode_cursor_entry(info: &[ApiPair], default: CursorShape) -> CursorShape {
    let mut shape = default;
    for (key, value) in crate::event_args::pairs(info) {
        match (key, value) {
            (b"cursor_shape", Arg::Str(name)) => shape.shape = decode_cursor_shape(name),
            (b"blinkon", Arg::Int(ms)) => shape.blinkon = ms as i32,
            (b"blinkoff", Arg::Int(ms)) => shape.blinkoff = ms as i32,
            (b"attr_id", Arg::Int(id)) => shape.attr_id = id as i32,
            _ => {}
        }
    }
    shape
}

/// The bytes of `path` as an OS path, up to a NUL as C would read it.
fn os_path(path: &[u8]) -> PathBuf {
    let path = path.split(|&byte| byte == 0).next().unwrap_or_default();
    #[cfg(unix)]
    let path = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(path).into();
    #[cfg(not(unix))]
    let path = String::from_utf8_lossy(path).into_owned().into();
    path
}

impl Tui {
    fn cursor_reset_style(&mut self) {
        self.terminfo_out(Cap::ResetCursorStyle);
    }

    pub(crate) fn mode_info_set(&mut self, enabled: bool, modes: &[ApiObject]) {
        ENABLED.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.cursor_reset_style();
            return;
        }
        let default = CursorShape::initial();
        for (slot, mode) in self.cursor_shapes.iter_mut().zip(modes) {
            if let Arg::Dict(info) = Arg::from(mode) {
                *slot = decode_cursor_entry(info, default);
            }
        }
        self.set_mode(self.showing_mode);
    }

    fn set_mode(&mut self, mode: i32) {
        if !ENABLED.load(Ordering::Relaxed) {
            self.cursor_reset_style();
            return;
        }
        let c = self
            .cursor_shapes
            .get(mode as usize)
            .copied()
            .unwrap_or_default();
        let attrs = usize::try_from(c.attr_id)
            .ok()
            .filter(|&id| id > 0 && self.rgb)
            .and_then(|id| self.attrs.get(id).copied());
        if let Some(a) = attrs {
            let hide = a.hl_blend == 100;
            self.want_invisible = hide;
            if !hide && a.rgb_ae_attr & 1 != 0 {
                self.terminfo_out(Cap::ResetCursorColor);
            } else if !hide && a.rgb_bg_color >= 0 {
                let mut params = [Param::default(); 9];
                let hex = format!("#{:06x}", a.rgb_bg_color);
                params[0] = if self.set_cursor_color_as_str {
                    Param::text(hex.as_bytes())
                } else {
                    Param::number(a.rgb_bg_color.into())
                };
                self.terminfo_print(Cap::SetCursorColor, &mut params);
                self.cursor_has_color = true;
            }
        } else if c.attr_id == 0 && (self.want_invisible || self.cursor_has_color) {
            self.want_invisible = false;
            self.cursor_has_color = false;
            self.terminfo_out(Cap::ResetCursorColor);
        }
        let shape = match c.shape {
            0 => 1,
            1 => 3,
            _ => 5,
        };
        let steady = i32::from(c.blinkon == 0 || c.blinkoff == 0);
        self.terminfo_print_num(Cap::SetCursorStyle, shape + steady, 0, 0);
    }

    pub(crate) fn mode_change(&mut self, mode: i32) {
        let starting = self.is_starting;
        if cfg!(unix)
            && starting
            && self.tty.is_tty()
            && !reovim_base::editor_globals::stdin_isatty()
        {
            for tty_mode in [0, 2] {
                let code = self.tty.set_mode(tty_mode);
                if code != 0 {
                    log(
                        4,
                        c"tui_mode_change",
                        format_args!("uv_tty_set_mode failed: {}", uv_message(code)),
                    );
                }
            }
        }
        self.set_mode(mode);
        if starting && self.verbose >= 3 {
            self.show_verbose_terminfo();
        }
        self.is_starting = false;
        self.showing_mode = mode;
    }

    pub(crate) fn set_title(&mut self, title: &[u8]) {
        if !self.can_set_title {
            return;
        }
        if title.len() > 4096 {
            log(
                4,
                c"tui_set_title",
                format_args!("set_title: title string too long!"),
            );
        }
        if (1..=4096).contains(&title.len()) {
            if !self.title_enabled {
                self.out(b"\x1b[22;0t");
                self.title_enabled = true;
            }
            if self.buf.len() - self.bufpos < title.len() + 256 {
                self.flush_buf();
            }
            self.terminfo_out(Cap::ToStatusLine);
            self.out(title);
            self.terminfo_out(Cap::FromStatusLine);
        } else if self.title_enabled {
            self.out(b"\x1b[23;0t");
            self.title_enabled = false;
        }
    }

    pub(crate) fn screenshot(&mut self, path: &[u8]) {
        let Ok(mut file) = File::create(os_path(path)) else {
            return;
        };
        self.flush_buf();
        self.grid.row = 0;
        self.grid.col = 0;
        let newline = if cfg!(windows) { "\r\n" } else { "\n" };
        let _ = write!(file, "{},{}{newline}", self.grid.height, self.grid.width);
        self.screenshot = Some(file);
        self.terminfo_out(Cap::ClearScreen);
        for row in 0..self.grid.height {
            self.cursor_goto(row, 0);
            for col in 0..self.grid.width as usize {
                self.print_cell(self.grid.row_slice(row as usize)[col]);
            }
        }
        self.flush_buf();
        self.screenshot = None;
    }

    pub(crate) fn option_set(&mut self, name: &[u8], value: &Arg<'_>) {
        match (name, value) {
            (b"mousemoveevent", &Arg::Bool(on)) => {
                if self.mouse_move_enabled != on {
                    let enabled = self.mouse_enabled;
                    if enabled {
                        self.mouse_off();
                    }
                    self.mouse_move_enabled = on;
                    if enabled {
                        self.mouse_on();
                    }
                }
            }
            (b"termguicolors", &Arg::Bool(rgb)) => {
                self.rgb = rgb;
                self.print_attr_id = -1;
                self.invalidate_all();
                if reovim_base::editor_globals::ui_client_channel_id() != 0 {
                    send(
                        c"nvim_ui_set_option",
                        &mut [string(b"rgb".as_ptr(), 3), boolean(rgb)],
                    );
                }
            }
            (b"ttimeout", &Arg::Bool(on)) => self.input.ttimeout = on,
            (b"ttimeoutlen", &Arg::Int(ms)) => self.input.ttimeoutlen = ms,
            (b"verbose", &Arg::Int(level)) => self.verbose = level,
            (b"termsync", &Arg::Bool(on)) => self.sync_output = on,
            _ => {}
        }
    }

    /// Echo the terminfo in use, as `nvim -V3` does.
    fn show_verbose_terminfo(&self) {
        // SAFETY: the name and entry are live for the call; the text it returns is ours to free.
        let text = unsafe {
            terminfo_info_msg(
                self.ti.entry(),
                self.term.as_ptr(),
                self.terminfo_found_in_db,
            )
        };
        let title = string(b"Title".as_ptr(), 5);
        let banner = b"\n\n--- Terminal info --- {{{\n";
        let mut first = [string(banner.as_ptr(), banner.len()), title];
        let mut info = [string(text.data, text.size)];
        let mut end = [string(b"}}}\n".as_ptr(), 4), title];
        let mut chunks = [array(&mut first), array(&mut info), array(&mut end)];
        let mut opts = [ApiPair {
            key: ApiString {
                data: b"verbose".as_ptr().cast_mut(),
                size: 7,
            },
            value: boolean(true),
        }];
        let dict = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: 1,
                    capacity: 1,
                    items: opts.as_mut_ptr(),
                },
            },
        };
        send(c"nvim_echo", &mut [array(&mut chunks), boolean(true), dict]);
        // SAFETY: allocated by `terminfo_info_msg`.
        unsafe { crate::allocation::xfree(text.data.cast()) };
    }
}

impl CursorShape {
    /// The normal mode's shape, which every mode starts from.
    fn initial() -> Self {
        // SAFETY: `shape_table` is a static table; its first row is plain data.
        let normal = unsafe {
            &*crate::cursor::shape_retired::shape_table
                .get()
                .cast::<crate::cursor::shape::Entry>()
        };
        Self {
            shape: normal.shape,
            blinkon: normal.blinkon,
            blinkoff: normal.blinkoff,
            attr_id: normal.id,
        }
    }
}

pub(crate) fn chdir(path: &[u8]) {
    let name: Cow<'_, str> = String::from_utf8_lossy(path);
    let Ok(target) = std::ffi::CString::new(path) else {
        return;
    };
    // SAFETY: `target` is NUL-terminated.
    let code = unsafe { os::chdir_legacy(target.as_ptr().cast()) };
    if code != 0 {
        log(
            4,
            c"tui_chdir",
            format_args!("Failed to chdir to {name}: {}", uv_message(code)),
        );
    }
}

fn array(parts: &mut [ApiObject]) -> ApiObject {
    ApiObject {
        kind: 5,
        data: ApiData {
            array: ApiArray {
                size: parts.len(),
                capacity: parts.len(),
                items: parts.as_mut_ptr(),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::decode_cursor_shape_bytes;

    #[test]
    fn decode_cursor_shape_bytes_cases() {
        assert_eq!(decode_cursor_shape_bytes(b"block"), Some(0));
        assert_eq!(decode_cursor_shape_bytes(b"horizontal"), Some(1));
        assert_eq!(decode_cursor_shape_bytes(b"vertical"), Some(2));
        assert_eq!(decode_cursor_shape_bytes(b""), None);
        assert_eq!(decode_cursor_shape_bytes(b"BLOCK"), None);
        assert_eq!(decode_cursor_shape_bytes(b"underline"), None);
    }
}
