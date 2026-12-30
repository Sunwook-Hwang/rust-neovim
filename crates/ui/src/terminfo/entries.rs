//! Terminal families, optional database capabilities, and the verbose startup report.
use super::reader::Terminfo;
use crate::{input::tui::stream::KeyStrings, value::expression::text::transstr_vec};
use core::ffi::CStr;
use std::{borrow::Cow, ffi::CString, io::Write as _};

pub(super) const CAPS: usize = 49;
pub(super) const STANDARD: usize = 41;
pub(super) const KEYS: usize = 16;
pub(super) const FKEYS: usize = 63;

/// A terminfo entry: the built-in tables hold `&CStr`, a loaded entry owns its texts.
pub(crate) struct Entry<Text> {
    pub(crate) bce: bool,
    pub(super) rgb: bool,
    pub(crate) underline: bool,
    pub(crate) max_colors: i32,
    pub(super) lines: i32,
    pub(super) columns: i32,
    pub(super) caps: [Option<Text>; CAPS],
    pub(super) keys: [[Option<Text>; 2]; KEYS],
    pub(super) fkeys: [Option<Text>; FKEYS],
}
pub(super) struct Builtin {
    pub(super) name: &'static CStr,
    pub(super) entry: &'static Entry<&'static CStr>,
}
pub(super) struct Database {
    pub(super) bce: i32,
    pub(super) max_colors: i32,
    pub(super) lines: i32,
    pub(super) columns: i32,
    pub(super) no_shift: i32,
    pub(super) caps: [i32; STANDARD],
    pub(super) keys: [[i32; 2]; KEYS],
    pub(super) fkeys: [i32; FKEYS],
    pub(super) ext_names: [&'static CStr; CAPS - STANDARD],
}

pub(crate) fn family(term: &[u8], name: &[u8]) -> bool {
    matches!(term.strip_prefix(name), Some([] | [b'-' | b'.', ..]))
}

pub(crate) fn is_bsd_console(_term: &[u8]) -> bool {
    #[cfg(any(
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    if matches!(_term, b"vt220" | b"vt100") {
        return true;
    }
    #[cfg(target_os = "freebsd")]
    if _term == b"xterm" {
        return std::env::var_os("XTERM_VERSION").is_some_and(|version| !version.is_empty());
    }
    false
}

/// Capability slots, in `Entry::caps` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Cap {
    CarriageReturn,
    ChangeScrollRegion,
    ClearScreen,
    ClrEol,
    ClrEos,
    CursorAddress,
    CursorDown,
    CursorInvisible,
    CursorLeft,
    CursorHome,
    CursorNormal,
    CursorUp,
    CursorRight,
    DeleteLine,
    EnterBlinkMode,
    EnterBoldMode,
    EnterCaMode,
    EnterDimMode,
    EnterItalicsMode,
    EnterReverseMode,
    EnterSecureMode,
    EnterStandoutMode,
    EnterUnderlineMode,
    EraseChars,
    ExitAttributeMode,
    ExitCaMode,
    FromStatusLine,
    InsertLine,
    KeypadLocal,
    KeypadXmit,
    ParmDeleteLine,
    ParmDownCursor,
    ParmInsertLine,
    ParmLeftCursor,
    ParmRightCursor,
    ParmUpCursor,
    SetABackground,
    SetAForeground,
    SetAttributes,
    SetLrMargin,
    ToStatusLine,
    ResetCursorStyle,
    SetCursorStyle,
    EnterStrikethroughMode,
    SetRgbForeground,
    SetRgbBackground,
    SetCursorColor,
    ResetCursorColor,
    SetUnderlineStyle,
}

/// The capabilities of the running terminal.
pub(crate) struct TermCaps {
    entry: Entry<Cow<'static, CStr>>,
}

impl TermCaps {
    pub(crate) const fn new() -> Self {
        Self {
            entry: Entry {
                bce: false,
                rgb: false,
                underline: false,
                max_colors: 0,
                lines: 0,
                columns: 0,
                caps: [const { None }; CAPS],
                keys: [const { [const { None }; 2] }; KEYS],
                fkeys: [const { None }; FKEYS],
            },
        }
    }

    /// The built-in entry that fits `term`, and its name.
    pub(crate) fn from_builtin(term: &[u8]) -> (Self, &'static CStr) {
        let term = match term {
            b"xterm-ghostty" => &b"ghostty"[..],
            _ if [b"iterm2".as_slice(), b"iTerm.app", b"iTerm2.app"]
                .iter()
                .any(|alias| family(term, alias)) =>
            {
                b"iterm"
            }
            _ if family(term, b"gnome") => b"vte",
            _ => term,
        };
        let selected = super::retired::reovim_ti_builtins
            .iter()
            .find(|e| match e.name.to_bytes() {
                b"ghostty" => term == b"ghostty",
                name => family(term, name),
            })
            .unwrap_or(&super::retired::reovim_ti_builtins[0]);
        let entry = selected.entry;
        let text = |text: Option<&'static CStr>| text.map(Cow::Borrowed);
        let caps = Self {
            entry: Entry {
                caps: entry.caps.map(text),
                keys: entry.keys.map(|key| key.map(text)),
                fkeys: entry.fkeys.map(text),
                bce: entry.bce,
                rgb: entry.rgb,
                underline: entry.underline,
                max_colors: entry.max_colors,
                lines: entry.lines,
                columns: entry.columns,
            },
        };
        (caps, selected.name)
    }

    /// The system terminfo entry for `name`.
    pub(crate) fn from_database(name: &[u8]) -> Option<Self> {
        let owned = |text: Option<&CStr>| text.map(|text| Cow::Owned(text.to_owned()));
        let db = super::retired::reovim_ti_database;
        let term = Terminfo::from_term(name)?;
        let mut this = Self::new();
        this.entry.bce = term.get_bool(db.bce);
        this.entry.max_colors = term.get_num(db.max_colors);
        this.entry.lines = term.get_num(db.lines);
        this.entry.columns = term.get_num(db.columns);
        for name in term.ext_bool_names() {
            match name.to_bytes() {
                b"Tc" | b"RGB" => this.entry.rgb = true,
                b"Su" => this.entry.underline = true,
                _ => {}
            }
        }
        for (i, &id) in db.caps.iter().enumerate() {
            this.entry.caps[i] = owned(term.get_str(id));
        }
        for (i, &cap) in db.ext_names.iter().enumerate() {
            if let Some((_, value)) = term.ext_strs().find(|&(name, _)| name == cap) {
                this.entry.caps[STANDARD + i] = owned(value);
            }
        }
        for (i, &[key, shift]) in db.keys.iter().enumerate() {
            if let Some(data) = term.get_str(key) {
                this.entry.keys[i][0] = owned(Some(data));
                if shift != db.no_shift {
                    this.entry.keys[i][1] = owned(term.get_str(shift));
                }
            }
        }
        for (i, &key) in db.fkeys.iter().enumerate() {
            this.entry.fkeys[i] = owned(term.get_str(key));
        }
        Some(this)
    }

    pub(crate) fn entry(&self) -> &Entry<Cow<'static, CStr>> {
        &self.entry
    }
    pub(crate) fn has_rgb(&self) -> bool {
        self.entry.rgb
    }
    /// The size the entry declares, as `(lines, columns)`.
    pub(crate) fn size(&self) -> (i32, i32) {
        (self.entry.lines, self.entry.columns)
    }
    pub(crate) fn set_bce(&mut self, bce: bool) {
        self.entry.bce = bce;
    }
    pub(crate) fn set_max_colors(&mut self, colors: i32) {
        self.entry.max_colors = colors;
    }

    pub(crate) fn has(&self, cap: Cap) -> bool {
        self.entry.caps[cap as usize].is_some()
    }
    pub(crate) fn get(&self, cap: Cap) -> Option<&[u8]> {
        self.entry.caps[cap as usize]
            .as_ref()
            .map(|text| text.to_bytes())
    }
    pub(crate) fn set(&mut self, cap: Cap, text: Option<&'static CStr>) {
        self.entry.caps[cap as usize] = text.map(Cow::Borrowed);
    }
    pub(crate) fn set_if_missing(&mut self, cap: Cap, text: &'static CStr) {
        if !self.has(cap) {
            self.set(cap, Some(text));
        }
    }
    /// Replace a present capability with `edit` of its text; `None` leaves it alone.
    pub(crate) fn rewrite(&mut self, cap: Cap, edit: impl FnOnce(&[u8]) -> Option<&[u8]>) {
        let text = self
            .get(cap)
            .and_then(edit)
            .and_then(|text| CString::new(text).ok());
        if let Some(text) = text {
            self.entry.caps[cap as usize] = Some(Cow::Owned(text));
        }
    }

    /// The strings of the special keys, with the ones corrected that terminals commonly
    /// misreport. `erase` is the character the tty erases with, or empty.
    pub(crate) fn key_strings<'a>(&'a self, erase: &'a CStr) -> KeyStrings<'a> {
        let mut special = self
            .entry
            .keys
            .each_ref()
            .map(|key| key.each_ref().map(Option::as_deref));
        if !erase.is_empty() {
            special[KeyStrings::BACKSPACE][0] = Some(erase);
        }
        let delete = &mut special[KeyStrings::DELETE][0];
        if *delete == Some(erase) {
            *delete = Some(if erase == c"\x7f" { c"\x08" } else { c"\x7f" });
        }
        KeyStrings {
            special,
            function: self.entry.fkeys.each_ref().map(Option::as_deref),
        }
    }

    /// The report of `nvim -V3` on the entry in use, which came from the system's terminfo
    /// database or from the built-in tables.
    pub(crate) fn report(&self, term: &CStr, from_database: bool) -> Vec<u8> {
        let ti = &self.entry;
        let mut out = b"&term: ".to_vec();
        out.extend_from_slice(term.to_bytes());
        let source = if from_database {
            "terminfo database"
        } else {
            "builtin terminfo"
        };
        // The upstream diagnostic displays the column count on both of the last two lines.
        let _ = write!(
            out,
            "\nusing {source}\n\n\
             Boolean capabilities:\n  \
               back_color_erase: {}\n  \
               truecolor ('Tc' or 'RGB'): {}\n  \
               extended underline ('Su'): {}\n\n\
             Numeric capabilities: (-1 for unknown)\n  \
               lines: {}\n  \
               columns: {}\n  \
               max_colors: {}\n\n\
             String capabilities:\n",
            ti.bce, ti.rgb, ti.underline, ti.lines, ti.columns, ti.columns,
        );
        let mut line = |label: std::fmt::Arguments<'_>, text: &CStr| {
            let _ = out.write_fmt(label);
            out.extend_from_slice(&transstr_vec(text.to_bytes(), false));
        };
        let name = |name: &'static CStr| name.to_str().unwrap_or_default();
        for (cap, &known) in ti.caps.iter().zip(&super::retired::reovim_ti_cap_names) {
            if let Some(cap) = cap {
                line(format_args!("  {:<31} = ", name(known)), cap);
                line(format_args!("\n"), c"");
            }
        }
        for (key, &known) in ti
            .keys
            .iter()
            .zip(&super::retired::reovim_ti_key_names)
            .skip(1)
        {
            if let [Some(key), shift] = key {
                line(format_args!("  key_{:<27} = ", name(known)), key);
                if let Some(shift) = shift {
                    line(format_args!(", key_s{} = ", name(known)), shift);
                }
                line(format_args!("\n"), c"");
            }
        }
        for (key, &known) in ti
            .fkeys
            .iter()
            .zip(&super::retired::reovim_ti_fkey_names)
            .skip(1)
        {
            if let Some(key) = key {
                line(format_args!("  key_{:<27} = ", name(known)), key);
                line(format_args!("\n"), c"");
            }
        }
        out
    }
}
