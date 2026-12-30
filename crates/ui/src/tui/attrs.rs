//! Convert cell highlighting to terminal attributes, colors and OSC 8 hyperlinks.
use super::{Tui, render::events::DEFAULT_HL_ATTRS};
use crate::{
    highlight::HlAttrs,
    terminfo::{Param, entries::Cap},
};
use core::cell::RefCell;
use std::collections::HashMap;

/// Safe Rust OSC 8 URL intern table, replacing the C `maps::Set` + `xstrdup`/`xfree` table.
#[derive(Default)]
struct UrlTable {
    entries: Vec<Vec<u8>>,
    index: HashMap<Vec<u8>, i32>,
}

impl UrlTable {
    fn intern(&mut self, url: &[u8]) -> i32 {
        if let Some(&id) = self.index.get(url) {
            return id;
        }
        let id = self.entries.len() as i32;
        let owned = url.to_owned();
        self.entries.push(owned.clone());
        self.index.insert(owned, id);
        id
    }

    fn get(&self, id: i32) -> Option<&[u8]> {
        usize::try_from(id)
            .ok()
            .and_then(|i| self.entries.get(i))
            .map(Vec::as_slice)
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
}

thread_local! {
    static URL_TABLE: RefCell<UrlTable> = RefCell::new(UrlTable::default());
}

pub(super) fn clear_urls() {
    URL_TABLE.with(|t| t.borrow_mut().clear());
}

/// The attribute id for hyperlink `url`.
pub(crate) fn add_url(url: &[u8]) -> i32 {
    URL_TABLE.with(|t| t.borrow_mut().intern(url))
}
impl Tui {
    fn hl_attrs(&self, id: i32) -> HlAttrs {
        usize::try_from(id)
            .ok()
            .and_then(|id| self.attrs.get(id).copied())
            .unwrap_or(DEFAULT_HL_ATTRS)
    }

    pub(super) fn attrs_differ(&self, id: i32, previous: i32, rgb: bool) -> bool {
        if id == previous {
            return false;
        }
        if id < 0 || previous < 0 {
            return true;
        }
        let a = self.hl_attrs(id);
        let b = self.hl_attrs(previous);
        a.url != b.url
            || if rgb {
                a.rgb_fg_color != b.rgb_fg_color
                    || a.rgb_bg_color != b.rgb_bg_color
                    || a.rgb_ae_attr != b.rgb_ae_attr
                    || a.rgb_sp_color != b.rgb_sp_color
            } else {
                a.cterm_fg_color != b.cterm_fg_color
                    || a.cterm_bg_color != b.cterm_bg_color
                    || a.cterm_ae_attr != b.cterm_ae_attr
                    || a.cterm_ae_attr & 0x38 != 0 && a.rgb_sp_color != b.rgb_sp_color
            }
    }

    /// Something else than `update_attrs` set attributes: the next cell printed resets them.
    pub(super) fn forget_attrs(&mut self) {
        self.print_attr_id = -1;
        self.default_attr = false;
    }

    pub(super) fn update_attrs(&mut self, id: i32) {
        let rgb = self.rgb;
        let prev = self.print_attr_id;
        self.print_attr_id = id;
        if !self.attrs_differ(id, prev, rgb) {
            return;
        }
        let a = self.hl_attrs(id);
        let bits = if rgb { a.rgb_ae_attr } else { a.cterm_ae_attr };
        let bold = bits & 2 != 0;
        let italic = bits & 4 != 0;
        let reverse = bits & 1 != 0;
        let standout = bits & 0x40 != 0;
        let strike = bits & 0x80 != 0;
        let alt = bits & 0x100 != 0;
        let dim = bits & 0x200 != 0;
        let blink = bits & 0x8000 != 0;
        let conceal = bits & 0x10000 != 0;
        let over = bits & 0x20000 != 0;
        let ul = bits & 0x38;
        let extended = self.ti.has(Cap::SetUnderlineStyle);
        let underline = if extended { ul == 0x08 } else { ul != 0 };
        let style = if extended {
            match ul {
                0x10 => 3,
                0x18 => 2,
                0x20 => 4,
                0x28 => 5,
                _ => 0,
            }
        } else {
            0
        };
        let any_ul = underline || style != 0;
        if self.ti.has(Cap::SetAttributes) {
            if bold || dim || blink || reverse || underline || standout {
                let mut params = [Param::default(); 9];
                for (v, val) in params
                    .iter_mut()
                    .zip([standout, underline, reverse, blink, dim, bold])
                {
                    *v = Param::number(val.into());
                }
                self.terminfo_print(Cap::SetAttributes, &mut params);
            } else if !self.default_attr {
                self.terminfo_out(Cap::ExitAttributeMode);
            }
        } else {
            if !self.default_attr {
                self.terminfo_out(Cap::ExitAttributeMode);
            }
            for (enabled, cap) in [
                (bold, Cap::EnterBoldMode),
                (underline, Cap::EnterUnderlineMode),
                (standout, Cap::EnterStandoutMode),
                (reverse, Cap::EnterReverseMode),
                (dim, Cap::EnterDimMode),
                (blink, Cap::EnterBlinkMode),
            ] {
                if enabled {
                    self.terminfo_out(cap);
                }
            }
        }
        if italic {
            self.terminfo_out(Cap::EnterItalicsMode);
        }
        if alt {
            self.out(self.enter_altfont_mode);
        }
        if strike {
            self.terminfo_out(Cap::EnterStrikethroughMode);
        }
        if conceal {
            self.terminfo_out(Cap::EnterSecureMode);
        }
        if over {
            self.out(b"\x1b[53m");
        }
        if style != 0 {
            self.terminfo_print_num(Cap::SetUnderlineStyle, style, 0, 0);
        }
        if any_ul && self.can_set_underline_color && a.rgb_sp_color != -1 {
            let c = a.rgb_sp_color;
            self.out_fmt(format_args!(
                "\x1b[58:2::{}:{}:{}m",
                (c >> 16) & 255,
                (c >> 8) & 255,
                c & 255
            ));
        }
        let clear = self.clear_attrs;
        let mut colors = [-1, -1];
        for (color, (direct, indexed, default, default_idx, cap_direct, cap_idx, mask)) in
            colors.iter_mut().zip([
                (
                    a.rgb_fg_color,
                    a.cterm_fg_color,
                    clear.rgb_fg_color,
                    clear.cterm_fg_color,
                    Cap::SetRgbForeground,
                    Cap::SetAForeground,
                    0x1000,
                ),
                (
                    a.rgb_bg_color,
                    a.cterm_bg_color,
                    clear.rgb_bg_color,
                    clear.cterm_bg_color,
                    Cap::SetRgbBackground,
                    Cap::SetABackground,
                    0x800,
                ),
            ])
        {
            if rgb && bits & mask == 0 {
                *color = if direct == -1 { default } else { direct };
                if *color != -1 {
                    self.terminfo_print_num(
                        cap_direct,
                        (*color >> 16) & 255,
                        (*color >> 8) & 255,
                        *color & 255,
                    );
                }
            } else {
                *color = i32::from(if indexed == 0 { default_idx } else { indexed }) - 1;
                if *color != -1 {
                    self.terminfo_print_num(cap_idx, *color, 0, 0);
                }
            }
        }
        if self.url != a.url {
            if a.url >= 0 {
                let mut buf = core::mem::take(&mut self.urlbuf);
                buf.clear();
                URL_TABLE.with(|t| {
                    if let Some(url) = t.borrow().get(a.url) {
                        let id = 0xe1ea0000u32.wrapping_add(a.url as u32);
                        buf.extend_from_slice(format!("\x1b]8;id={id};").as_bytes());
                        buf.extend_from_slice(url);
                        buf.extend_from_slice(b"\x1b\\");
                    }
                });
                self.out(&buf);
                self.urlbuf = buf;
            } else {
                self.out(b"\x1b]8;;\x1b\\");
            }
            self.url = a.url;
        }
        let clearable =
            !(reverse || standout || dim || blink || conceal || over || any_ul || strike);
        self.default_attr = colors == [-1, -1] && !bold && !italic && clearable;
        self.can_clear_attr = clearable && (self.bce || colors[1] == -1);
    }
}

#[cfg(test)]
mod tests {
    use super::UrlTable;

    #[test]
    fn url_table_interns_deduplicates_looks_up_and_clears() {
        let mut table = UrlTable::default();
        assert_eq!(table.get(-1), None);
        assert_eq!(table.get(0), None);

        let a = table.intern(b"https://example.com");
        let b = table.intern(b"https://neovim.io");
        let a2 = table.intern(b"https://example.com");
        assert_eq!(a, 0);
        assert_eq!(b, 1);
        assert_eq!(a2, 0);
        assert_eq!(table.get(a), Some(&b"https://example.com"[..]));
        assert_eq!(table.get(b), Some(&b"https://neovim.io"[..]));
        assert_eq!(table.get(2), None);

        table.clear();
        assert_eq!(table.get(0), None);
        assert_eq!(table.intern(b"https://neovim.io"), 0);
    }
}
