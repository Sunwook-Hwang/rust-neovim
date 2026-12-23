//! Terminal families, optional database capabilities, and the verbose startup report.
use super::reader::Terminfo;
use crate::{
    decoration::ApiString, format::output::Builder, value::expression::text::reovim_kv_transstr,
};
use core::{
    ffi::{CStr, c_char},
    ptr,
};
use std::ffi::CString;

pub(super) const CAPS: usize = 49;
pub(super) const STANDARD: usize = 41;
pub(super) const KEYS: usize = 16;
pub(super) const FKEYS: usize = 63;
pub(super) type Text = *const c_char;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Entry {
    pub(crate) bce: bool,
    pub(super) rgb: bool,
    pub(crate) underline: bool,
    pub(crate) max_colors: i32,
    pub(super) lines: i32,
    pub(super) columns: i32,
    pub(super) caps: [Text; CAPS],
    pub(super) keys: [[Text; 2]; KEYS],
    pub(super) fkeys: [Text; FKEYS],
}
pub(super) struct Builtin {
    pub(super) name: &'static CStr,
    pub(super) entry: &'static Entry,
}
#[repr(C)]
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

#[allow(dead_code)]
unsafe extern "C" fn terminfo_is_term_family(term: Text, name: Text) -> bool {
    !term.is_null()
        && unsafe {
            family(
                CStr::from_ptr(term).to_bytes(),
                CStr::from_ptr(name).to_bytes(),
            )
        }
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

/// The capabilities of the running terminal: the C-layout table libtermkey reads, and the
/// storage behind every string that did not come from a static table.
pub(crate) struct TermCaps {
    entry: Entry,
    owned: Vec<CString>,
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
                caps: [ptr::null(); CAPS],
                keys: [[ptr::null(); 2]; KEYS],
                fkeys: [ptr::null(); FKEYS],
            },
            owned: Vec::new(),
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
        let caps = Self {
            entry: *selected.entry,
            owned: Vec::new(),
        };
        (caps, selected.name)
    }

    /// The system terminfo entry for `name`.
    pub(crate) fn from_database(name: &[u8]) -> Option<Self> {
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
            this.entry.caps[i] = this.keep(term.get_str(id));
        }
        for (i, &cap) in db.ext_names.iter().enumerate() {
            if let Some((_, value)) = term.ext_strs().find(|&(name, _)| name == cap) {
                this.entry.caps[STANDARD + i] = this.keep(value);
            }
        }
        for (i, &[key, shift]) in db.keys.iter().enumerate() {
            if let Some(data) = term.get_str(key) {
                this.entry.keys[i][0] = this.keep(Some(data));
                if shift != db.no_shift {
                    this.entry.keys[i][1] = this.keep(term.get_str(shift));
                }
            }
        }
        for (i, &key) in db.fkeys.iter().enumerate() {
            this.entry.fkeys[i] = this.keep(term.get_str(key));
        }
        Some(this)
    }

    fn keep(&mut self, text: Option<&CStr>) -> Text {
        text.map_or(ptr::null(), |text| {
            self.owned.push(text.to_owned());
            self.owned[self.owned.len() - 1].as_ptr()
        })
    }

    pub(crate) fn entry(&self) -> &Entry {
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
        !self.entry.caps[cap as usize].is_null()
    }
    pub(crate) fn get(&self, cap: Cap) -> Option<&[u8]> {
        let text = self.entry.caps[cap as usize];
        // SAFETY: `caps` is private to this module and `retired`, which store only NUL-terminated
        // strings that are static or held by `owned` for as long as `self` lives.
        (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) }.to_bytes())
    }
    pub(crate) fn set(&mut self, cap: Cap, text: Option<&'static CStr>) {
        self.entry.caps[cap as usize] = text.map_or(ptr::null(), CStr::as_ptr);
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
            self.entry.caps[cap as usize] = self.keep(Some(&text));
        }
    }
}

fn fmt(value: bool) -> Text {
    if value {
        c"true".as_ptr()
    } else {
        c"false".as_ptr()
    }
}

pub(crate) unsafe extern "C" fn terminfo_info_msg(
    ti: &Entry,
    termname: Text,
    from_db: bool,
) -> ApiString {
    let mut data = Builder {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    let out = &raw mut data;
    unsafe {
        let out_b = out.cast::<crate::format::output::Builder>();
        let cstr = |p: Text| crate::logging::cstr_lossy(p.cast());
        let source = if from_db {
            "terminfo database"
        } else {
            "builtin terminfo"
        };
        crate::format::output::kv_push_fmt(
            out_b,
            format_args!("&term: {}\nusing {source}\n\n", cstr(termname)),
        );
        crate::format::output::kv_push_fmt(
            out_b,
            format_args!(
                "Boolean capabilities:\n  back_color_erase: {}\n  truecolor ('Tc' or 'RGB'): {}\n  extended underline ('Su'): {}\n\n",
                cstr(fmt(ti.bce)),
                cstr(fmt(ti.rgb)),
                cstr(fmt(ti.underline)),
            ),
        );
        // The upstream diagnostic displays the column count on both of the last two lines.
        crate::format::output::kv_push_fmt(
            out_b,
            format_args!(
                "Numeric capabilities: (-1 for unknown)\n  lines: {}\n  columns: {}\n  max_colors: {}\n\nString capabilities:\n",
                ti.lines, ti.columns, ti.columns,
            ),
        );
        let translate = |s: Text| {
            reovim_kv_transstr(out.cast(), s.cast(), false);
        };
        for (i, &cap) in ti.caps.iter().enumerate() {
            if !cap.is_null() {
                crate::format::output::kv_push_fmt(
                    out_b,
                    format_args!(
                        "  {:<31} = ",
                        cstr(super::retired::reovim_ti_cap_names[i].0)
                    ),
                );
                translate(cap);
                crate::format::output::kv_push_bytes(out_b, b"\n");
            }
        }
        for (i, &[key, shift]) in ti.keys.iter().enumerate().skip(1) {
            if !key.is_null() {
                let kname = cstr(super::retired::reovim_ti_key_names[i].0);
                crate::format::output::kv_push_fmt(out_b, format_args!("  key_{kname:<27} = "));
                translate(key);
                if !shift.is_null() {
                    crate::format::output::kv_push_fmt(out_b, format_args!(", key_s{kname} = "));
                    translate(shift);
                }
                crate::format::output::kv_push_bytes(out_b, b"\n");
            }
        }
        for (i, &key) in ti.fkeys.iter().enumerate().skip(1) {
            if !key.is_null() {
                let fname = cstr(super::retired::reovim_ti_fkey_names[i].0);
                crate::format::output::kv_push_fmt(out_b, format_args!("  key_{fname:<27} = "));
                translate(key);
                crate::format::output::kv_push_bytes(out_b, b"\n");
            }
        }
    }
    ApiString {
        data: data.items,
        size: data.size,
    }
}
