//! Values of `'listchars'` and `'fillchars'`: the characters that stand for unprintable text and
//! for the parts of the screen that hold none.

use core::ffi::CStr;
use std::sync::{Mutex, PoisonError};

use crate::options_consts::{FILL_CHAR_TABLE_COUNT, LIST_CHAR_TABLE_COUNT, ListChars};

/// Fields of `'listchars'` in the order in which command-line completion offers them.
pub static LIST_NAMES: [&CStr; LIST_CHAR_TABLE_COUNT] = [
    c"eol",
    c"extends",
    c"nbsp",
    c"precedes",
    c"space",
    c"tab",
    c"leadtab",
    c"lead",
    c"trail",
    c"conceal",
    c"multispace",
    c"leadmultispace",
];

/// A field of `'fillchars'`: its default, and the ASCII character used when `'ambiwidth'` or
/// `setcellwidths()` makes the default two cells wide.
#[derive(Debug)]
pub struct FillField {
    pub name: &'static CStr,
    pub default: &'static CStr,
    pub fallback: &'static CStr,
}

const fn fill(name: &'static CStr, default: &'static CStr, fallback: &'static CStr) -> FillField {
    FillField {
        name,
        default,
        fallback,
    }
}

/// Fields of `'fillchars'`. A field has the same place here as its character in `FillChars`.
pub static FILL_FIELDS: [FillField; FILL_CHAR_TABLE_COUNT] = [
    fill(c"stl", c" ", c""),
    fill(c"stlnc", c" ", c""),
    fill(c"wbr", c" ", c""),
    fill(c"horiz", c"─", c"-"),
    fill(c"horizup", c"┴", c"-"),
    fill(c"horizdown", c"┬", c"-"),
    fill(c"vert", c"│", c"|"),
    fill(c"vertleft", c"┤", c"|"),
    fill(c"vertright", c"├", c"|"),
    fill(c"verthoriz", c"┼", c"+"),
    fill(c"fold", c"·", c"-"),
    fill(c"foldopen", c"-", c""),
    fill(c"foldclose", c"+", c""),
    fill(c"foldsep", c"│", c"|"),
    fill(c"foldinner", c"", c""),
    fill(c"diff", c"-", c""),
    fill(c"msgsep", c" ", c""),
    fill(c"eob", c"~", c""),
    fill(c"lastline", c"@", c""),
    fill(c"trunc", c">", c""),
    fill(c"truncrl", c"<", c""),
];

/// What is wrong with a value.
#[derive(Debug, PartialEq, Eq)]
pub enum CharsError {
    /// Not `name:` of a known field.
    UnknownField,
    /// The field has a character that is not one cell wide.
    Width(&'static CStr),
    /// The field has too few or too many characters.
    Count(&'static CStr),
    /// "leadtab" needs "tab".
    LeadTabWithoutTab,
}

/// The glyphs drawn for a run of spaces, starting again after the last one.
///
/// Runs are interned like the glyphs themselves: there is one for every sequence that was set, and
/// it lives as long as the editor, so windows can share it.
#[derive(Debug, PartialEq, Eq)]
pub struct GlyphRun(Box<[u32]>);

impl GlyphRun {
    /// The run of `glyphs`, `None` when there are none.
    pub fn intern(glyphs: &[u32]) -> Option<&'static Self> {
        static RUNS: Mutex<Vec<&'static GlyphRun>> = Mutex::new(Vec::new());
        if glyphs.is_empty() {
            return None;
        }
        let mut runs = RUNS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(run) = runs.iter().find(|run| *run.0 == *glyphs) {
            return Some(run);
        }
        let run: &'static Self = Box::leak(Box::new(Self(glyphs.into())));
        runs.push(run);
        Some(run)
    }

    /// The glyphs, at least one.
    pub fn glyphs(&self) -> &[u32] {
        &self.0
    }

    /// The glyph at `position`, which moves on to the one after it.
    #[inline]
    pub fn next_glyph(&self, position: &mut usize) -> u32 {
        let (glyph, after) = match self.0.get(*position) {
            Some(&glyph) => (glyph, *position + 1),
            // The position is left over from a longer run.
            None => (self.0[0], 1),
        };
        *position = if after < self.0.len() { after } else { 0 };
        glyph
    }
}

/// Reads characters off the front of a value. `next_glyph` returns the glyph at the start of a
/// text, 0 if it is not one cell wide, and the number of bytes it takes.
struct Characters<'a, F> {
    rest: &'a CStr,
    next_glyph: F,
}

impl<F: FnMut(&CStr) -> (u32, usize)> Characters<'_, F> {
    /// Step over the `name:` of one of `names`.
    fn field(
        &mut self,
        names: impl IntoIterator<Item = &'static CStr>,
    ) -> Result<(usize, &'static CStr), CharsError> {
        let text = self.rest.to_bytes();
        let (index, name) = names
            .into_iter()
            .enumerate()
            .find(|(_, name)| {
                text.strip_prefix(name.to_bytes())
                    .is_some_and(|value| value.starts_with(b":"))
            })
            .ok_or(CharsError::UnknownField)?;
        self.rest = &self.rest[name.count_bytes() + 1..];
        Ok((index, name))
    }

    fn at_field_end(&self) -> bool {
        matches!(self.rest.to_bytes_with_nul()[0], 0 | b',')
    }

    fn glyph(&mut self, name: &'static CStr) -> Result<u32, CharsError> {
        let (glyph, length) = (self.next_glyph)(self.rest);
        self.rest = &self.rest[length..];
        if glyph == 0 {
            return Err(CharsError::Width(name));
        }
        Ok(glyph)
    }

    /// A glyph that has to be there. Like in nvim it may be a comma.
    fn required(&mut self, name: &'static CStr) -> Result<u32, CharsError> {
        if self.rest.is_empty() {
            return Err(CharsError::Count(name));
        }
        self.glyph(name)
    }

    /// Two or three glyphs.
    fn tab(&mut self, name: &'static CStr) -> Result<[u32; 3], CharsError> {
        let first = self.required(name)?;
        let second = self.required(name)?;
        let third = if self.at_field_end() {
            0
        } else {
            self.glyph(name)?
        };
        Ok([first, second, third])
    }

    /// One or more glyphs up to the next comma.
    fn sequence(&mut self, name: &'static CStr) -> Result<Vec<u32>, CharsError> {
        let mut glyphs = Vec::new();
        while !self.at_field_end() {
            glyphs.push(self.glyph(name)?);
        }
        if glyphs.is_empty() {
            return Err(CharsError::Count(name));
        }
        Ok(glyphs)
    }

    /// Step over the comma after the field `name`.
    fn end_field(&mut self, name: &'static CStr) -> Result<(), CharsError> {
        if !self.at_field_end() {
            return Err(CharsError::Count(name));
        }
        if !self.rest.is_empty() {
            self.rest = &self.rest[1..];
        }
        Ok(())
    }
}

/// Parse a `'listchars'` value.
pub fn parse_list(
    value: &CStr,
    next_glyph: impl FnMut(&CStr) -> (u32, usize),
) -> Result<ListChars, CharsError> {
    let mut text = Characters {
        rest: value,
        next_glyph,
    };
    let mut parsed = ListChars::default();
    let (mut multispace, mut leadmultispace) = (Vec::new(), Vec::new());
    let (mut has_tab, mut has_leadtab) = (false, false);
    while !text.rest.is_empty() {
        let (_, name) = text.field(LIST_NAMES)?;
        match name.to_bytes() {
            b"tab" => {
                [parsed.tab1, parsed.tab2, parsed.tab3] = text.tab(name)?;
                has_tab = true;
            }
            b"leadtab" => {
                [parsed.leadtab1, parsed.leadtab2, parsed.leadtab3] = text.tab(name)?;
                has_leadtab = true;
            }
            b"multispace" => multispace = text.sequence(name)?,
            b"leadmultispace" => leadmultispace = text.sequence(name)?,
            single => {
                let glyph = text.required(name)?;
                match single {
                    b"eol" => parsed.eol = glyph,
                    b"extends" => parsed.extends = glyph,
                    b"nbsp" => parsed.nbsp = glyph,
                    b"precedes" => parsed.precedes = glyph,
                    b"space" => parsed.space = glyph,
                    b"lead" => parsed.lead = glyph,
                    b"trail" => parsed.trail = glyph,
                    _ => parsed.conceal = glyph,
                }
            }
        }
        text.end_field(name)?;
    }
    if has_leadtab && !has_tab {
        return Err(CharsError::LeadTabWithoutTab);
    }
    parsed.multispace = GlyphRun::intern(&multispace);
    parsed.leadmultispace = GlyphRun::intern(&leadmultispace);
    Ok(parsed)
}

/// Parse a `'fillchars'` value into the characters it sets, in the order of [`FILL_FIELDS`].
pub fn parse_fill(
    value: &CStr,
    next_glyph: impl FnMut(&CStr) -> (u32, usize),
) -> Result<[Option<u32>; FILL_CHAR_TABLE_COUNT], CharsError> {
    let mut text = Characters {
        rest: value,
        next_glyph,
    };
    let mut parsed = [None; FILL_CHAR_TABLE_COUNT];
    while !text.rest.is_empty() {
        let (index, name) = text.field(FILL_FIELDS.iter().map(|field| field.name))?;
        parsed[index] = Some(text.required(name)?);
        text.end_field(name)?;
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ASCII glyphs; `W` stands for a double-width character.
    fn glyph(text: &CStr) -> (u32, usize) {
        let c = text.to_bytes_with_nul()[0];
        (if c == b'W' { 0 } else { u32::from(c) }, 1)
    }

    #[test]
    fn list_fields() {
        let parsed = parse_list(
            c"tab:>-,leadtab:<.|,eol:$,multispace:ab,multispace:xyz,",
            glyph,
        );
        assert_eq!(
            parsed,
            Ok(ListChars {
                eol: u32::from(b'$'),
                tab1: u32::from(b'>'),
                tab2: u32::from(b'-'),
                leadtab1: u32::from(b'<'),
                leadtab2: u32::from(b'.'),
                leadtab3: u32::from(b'|'),
                multispace: GlyphRun::intern(&b"xyz".map(u32::from)),
                ..ListChars::default()
            })
        );
        // A comma is a character where one is required.
        assert_eq!(parse_list(c"eol:,", glyph).unwrap().eol, u32::from(b','));
    }

    #[test]
    fn glyph_runs() {
        assert_eq!(GlyphRun::intern(&[]), None);
        let run = GlyphRun::intern(&[1, 2, 3]).unwrap();
        assert!(core::ptr::eq(run, GlyphRun::intern(&[1, 2, 3]).unwrap()));
        let mut position = 0;
        assert_eq!(
            [(); 4].map(|()| run.next_glyph(&mut position)),
            [1, 2, 3, 1]
        );
        // A position left over from a longer run.
        position = 7;
        assert_eq!([(); 2].map(|()| run.next_glyph(&mut position)), [1, 2]);
    }

    #[test]
    fn list_errors() {
        for (value, error) in [
            (c"eol", CharsError::UnknownField),
            (c"foo:x", CharsError::UnknownField),
            (c",eol:$", CharsError::UnknownField),
            (c"eol:", CharsError::Count(c"eol")),
            (c"eol:ab", CharsError::Count(c"eol")),
            (c"eol:W", CharsError::Width(c"eol")),
            (c"tab:a", CharsError::Count(c"tab")),
            (c"tab:abW", CharsError::Width(c"tab")),
            (c"tab:abcd", CharsError::Count(c"tab")),
            (c"multispace:,", CharsError::Count(c"multispace")),
            (c"leadmultispace:aW", CharsError::Width(c"leadmultispace")),
            (c"leadtab:ab", CharsError::LeadTabWithoutTab),
        ] {
            assert_eq!(parse_list(value, glyph), Err(error), "{value:?}");
        }
    }

    #[test]
    fn fill_fields() {
        let parsed = parse_fill(c"vert:|,eob: ", glyph).unwrap();
        assert_eq!(parsed.iter().flatten().count(), 2);
        assert_eq!((parsed[6], parsed[17]), (Some(124), Some(32)));
        assert_eq!(
            parse_fill(c"vertical:|", glyph),
            Err(CharsError::UnknownField)
        );
        assert_eq!(FILL_FIELDS[17].name, c"eob");
    }
}
