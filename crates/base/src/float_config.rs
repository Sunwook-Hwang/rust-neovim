//! The configuration of a window as `nvim_open_win()` and `nvim_win_set_config()` set it
//! (nvim's `WinConfig`).
//!
//! It is a plain value that owns its texts. A window has exactly one; the window store hands it out
//! as a shared snapshot, so a reader keeps what it read when a callback changes the window.

use std::ffi::{CStr, CString};
use std::rc::Rc;

/// The place of windows that do not say one (`kZIndexFloatDefault`).
const DEFAULT_ZINDEX: i32 = 50;

/// The configuration of one window. A window that was never configured has the default one.
#[derive(Clone, Debug)]
pub struct FloatConfig {
    /// The window that `relative` names, by handle.
    pub window: i32,
    /// A place in the text of `window` that the float stays next to.
    pub bufpos: Option<TextPlace>,
    pub height: i32,
    pub width: i32,
    pub row: f64,
    pub col: f64,
    pub anchor: Anchor,
    pub relative: RelativeTo,
    /// A UI shows the window outside of the screen.
    pub external: bool,
    pub focusable: bool,
    pub mouse: bool,
    pub split: SplitDir,
    pub zindex: i32,
    pub style: WinStyle,
    pub border: Option<Rc<Border>>,
    pub title: Option<BorderText>,
    pub title_pos: TextAlign,
    pub footer: Option<BorderText>,
    pub footer_pos: TextAlign,
    pub noautocmd: bool,
    pub fixed: bool,
    pub hide: bool,
    /// Where the command line starts in a window that shows it.
    pub cmdline_offset: Option<i32>,
}

impl Default for FloatConfig {
    fn default() -> Self {
        Self {
            window: 0,
            bufpos: None,
            height: 0,
            width: 0,
            row: 0.0,
            col: 0.0,
            anchor: Anchor::Nw,
            relative: RelativeTo::Editor,
            external: false,
            focusable: true,
            mouse: true,
            split: SplitDir::Left,
            zindex: DEFAULT_ZINDEX,
            style: WinStyle::Default,
            border: None,
            title: None,
            title_pos: TextAlign::Left,
            footer: None,
            footer_pos: TextAlign::Left,
            noautocmd: false,
            fixed: false,
            hide: false,
            cmdline_offset: None,
        }
    }
}

impl FloatConfig {
    /// What stays of the configuration when the float becomes a split.
    pub fn as_split(&self) -> Self {
        Self {
            style: self.style,
            cmdline_offset: self.cmdline_offset,
            ..Self::default()
        }
    }

    pub fn facts(&self) -> FloatFacts {
        FloatFacts {
            window: self.window,
            zindex: self.zindex,
            relative: self.relative,
            style: self.style,
            external: self.external,
            focusable: self.focusable,
            hide: self.hide,
            mouse: self.mouse,
            bordered: self.border.is_some(),
        }
    }
}

/// The plain part of a configuration, for the loops over all windows: it is read like any other
/// field of a window, without asking the store. The store writes it whenever it takes a
/// configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatFacts {
    pub window: i32,
    pub zindex: i32,
    pub relative: RelativeTo,
    pub style: WinStyle,
    pub external: bool,
    pub focusable: bool,
    pub hide: bool,
    pub mouse: bool,
    pub bordered: bool,
}

impl FloatFacts {
    pub(crate) const ZERO: Self = Self {
        window: 0,
        zindex: 0,
        relative: RelativeTo::Editor,
        style: WinStyle::Default,
        external: false,
        focusable: false,
        hide: false,
        mouse: false,
        bordered: false,
    };
}

/// A place in a text: both numbers count from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextPlace {
    pub line: i32,
    pub col: i32,
}

/// The border of a float: eight cells, clockwise from the top left corner.
#[derive(Clone, Debug, Default)]
pub struct Border {
    /// The character of each cell, ended by a NUL. An empty one leaves its side out.
    pub chars: [[u8; 32]; 8],
    /// The highlight group of each cell, 0 for the default one.
    pub hl_ids: [i32; 8],
}

/// Whether a window that changes from the border `one` to `other` has other highlights then.
pub fn border_differs(one: Option<&Border>, other: Option<&Border>) -> bool {
    one.map(|border| &border.hl_ids) != other.map(|border| &border.hl_ids)
}

/// What the border of a window looks like with the highlights of that window. A window knows it
/// once its highlights are updated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BorderLook {
    /// The attribute of each cell.
    pub attrs: [i32; 8],
    /// A cell is blended with what lies below.
    pub shadow: bool,
}

/// The title or the footer in a border.
#[derive(Clone, Debug)]
pub struct BorderText {
    pub chunks: Rc<[BorderChunk]>,
    /// Cells of all chunks together.
    pub width: i32,
}

/// A part of a title or footer in one highlight.
#[derive(Clone, Debug)]
pub struct BorderChunk {
    pub text: CString,
    /// The highlight groups, each over the one before; a negative one is none.
    pub highlights: Box<[i32]>,
}

/// The corner of the float that lies at its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Anchor {
    #[default]
    Nw,
    Ne,
    Sw,
    Se,
}

impl Anchor {
    /// The place is that of the right side.
    pub const fn is_east(self) -> bool {
        matches!(self, Self::Ne | Self::Se)
    }

    /// The place is that of the lower side.
    pub const fn is_south(self) -> bool {
        matches!(self, Self::Sw | Self::Se)
    }

    pub fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"NW") {
            Some(Self::Nw)
        } else if value.eq_ignore_ascii_case(b"NE") {
            Some(Self::Ne)
        } else if value.eq_ignore_ascii_case(b"SW") {
            Some(Self::Sw)
        } else if value.eq_ignore_ascii_case(b"SE") {
            Some(Self::Se)
        } else {
            None
        }
    }

    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Nw => c"NW",
            Self::Ne => c"NE",
            Self::Sw => c"SW",
            Self::Se => c"SE",
        }
    }

    pub const fn default_bufpos_row(self) -> f64 {
        match self {
            Self::Sw | Self::Se => 0.0,
            Self::Nw | Self::Ne => 1.0,
        }
    }
}

/// What the place of the float counts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RelativeTo {
    #[default]
    Editor,
    Win,
    Cursor,
    Mouse,
    Tabline,
    Laststatus,
}

impl RelativeTo {
    pub fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"editor") {
            Some(Self::Editor)
        } else if value.eq_ignore_ascii_case(b"win") {
            Some(Self::Win)
        } else if value.eq_ignore_ascii_case(b"cursor") {
            Some(Self::Cursor)
        } else if value.eq_ignore_ascii_case(b"mouse") {
            Some(Self::Mouse)
        } else if value.eq_ignore_ascii_case(b"tabline") {
            Some(Self::Tabline)
        } else if value.eq_ignore_ascii_case(b"laststatus") {
            Some(Self::Laststatus)
        } else {
            None
        }
    }

    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Editor => c"editor",
            Self::Win => c"win",
            Self::Cursor => c"cursor",
            Self::Mouse => c"mouse",
            Self::Tabline => c"tabline",
            Self::Laststatus => c"laststatus",
        }
    }
}

/// Where a split opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SplitDir {
    #[default]
    Left,
    Right,
    Above,
    Below,
}

impl SplitDir {
    pub fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"left") {
            Some(Self::Left)
        } else if value.eq_ignore_ascii_case(b"right") {
            Some(Self::Right)
        } else if value.eq_ignore_ascii_case(b"above") {
            Some(Self::Above)
        } else if value.eq_ignore_ascii_case(b"below") {
            Some(Self::Below)
        } else {
            None
        }
    }

    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Left => c"left",
            Self::Right => c"right",
            Self::Above => c"above",
            Self::Below => c"below",
        }
    }

    pub const fn split_flags(self, toplevel: bool) -> i32 {
        const WSP_VERT: i32 = 2;
        const WSP_HOR: i32 = 4;
        const WSP_TOP: i32 = 8;
        const WSP_BOT: i32 = 16;
        const WSP_BELOW: i32 = 64;
        const WSP_ABOVE: i32 = 128;
        let orient = match self {
            Self::Above | Self::Below => WSP_HOR,
            Self::Left | Self::Right => WSP_VERT,
        };
        let pos = match (toplevel, self) {
            (true, Self::Above | Self::Left) => WSP_TOP,
            (true, Self::Below | Self::Right) => WSP_BOT,
            (false, Self::Above | Self::Left) => WSP_ABOVE,
            (false, Self::Below | Self::Right) => WSP_BELOW,
        };
        orient | pos
    }

    pub const fn resolve_vertical(
        vertical: bool,
        old: Option<Self>,
        split_right: bool,
        split_below: bool,
    ) -> Self {
        if vertical {
            if matches!(old, Some(Self::Right)) || split_right {
                Self::Right
            } else {
                Self::Left
            }
        } else if matches!(old, Some(Self::Below)) || split_below {
            Self::Below
        } else {
            Self::Above
        }
    }
}

/// Which options a new window starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WinStyle {
    #[default]
    Default,
    Minimal,
}

impl WinStyle {
    pub fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.is_empty() {
            Some(Self::Default)
        } else if value.eq_ignore_ascii_case(b"minimal") {
            Some(Self::Minimal)
        } else {
            None
        }
    }

    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Default => c"",
            Self::Minimal => c"minimal",
        }
    }
}

/// Where the title or footer lies in its border.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn from_bytes(value: &[u8]) -> Option<Self> {
        match value {
            b"left" => Some(Self::Left),
            b"center" => Some(Self::Center),
            b"right" => Some(Self::Right),
            _ => None,
        }
    }

    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Left => c"left",
            Self::Center => c"center",
            Self::Right => c"right",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_was_not_configured_takes_focus_and_mouse() {
        let config = FloatConfig::default();
        assert!(config.focusable && config.mouse && !config.hide);
        assert_eq!((config.zindex, config.cmdline_offset), (50, None));
        assert!(config.border.is_none() && config.title.is_none() && config.bufpos.is_none());
    }

    #[test]
    fn a_split_keeps_only_the_style_and_the_command_line_offset() {
        let config = FloatConfig {
            width: 4,
            style: WinStyle::Minimal,
            border: Some(Rc::default()),
            cmdline_offset: Some(3),
            ..FloatConfig::default()
        };
        let split = config.as_split();
        assert_eq!(
            (split.width, split.style, split.cmdline_offset),
            (0, WinStyle::Minimal, Some(3))
        );
        assert!(split.border.is_none());
    }

    #[test]
    fn a_border_differs_by_presence_and_highlights() {
        let [zero, two, same] = [0, 2, 2].map(|hl| Border {
            hl_ids: [hl; 8],
            ..Border::default()
        });
        assert!(border_differs(Some(&zero), None));
        assert!(border_differs(Some(&zero), Some(&two)));
        assert!(!border_differs(Some(&two), Some(&same)));
        assert!(!border_differs(None, None));
    }

    #[test]
    fn names_ignore_case() {
        assert_eq!(Anchor::from_bytes(b"se"), Some(Anchor::Se));
        assert_eq!(
            RelativeTo::from_bytes(b"LastStatus"),
            Some(RelativeTo::Laststatus)
        );
        assert_eq!(SplitDir::from_bytes(b"up"), None);
        assert_eq!(WinStyle::from_bytes(b""), Some(WinStyle::Default));
        assert_eq!(TextAlign::from_bytes(b"Center"), None);
    }

    #[test]
    fn a_float_next_to_a_text_place_does_not_cover_it() {
        let rows = [Anchor::Nw, Anchor::Ne, Anchor::Sw, Anchor::Se].map(Anchor::default_bufpos_row);
        assert_eq!(rows, [1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn split_flags_name_orientation_and_side() {
        let flags = |toplevel| {
            [
                SplitDir::Left,
                SplitDir::Right,
                SplitDir::Above,
                SplitDir::Below,
            ]
            .map(|dir| dir.split_flags(toplevel))
        };
        assert_eq!(flags(false), [2 | 128, 2 | 64, 4 | 128, 4 | 64]);
        assert_eq!(flags(true), [2 | 8, 2 | 16, 4 | 8, 4 | 16]);
    }

    #[test]
    fn vertical_alone_keeps_the_side_or_follows_the_options() {
        let old = SplitDir::resolve_vertical;
        assert_eq!(old(true, None, false, false), SplitDir::Left);
        assert_eq!(old(true, None, true, false), SplitDir::Right);
        assert_eq!(
            old(true, Some(SplitDir::Right), false, false),
            SplitDir::Right
        );
        assert_eq!(old(false, None, false, true), SplitDir::Below);
        assert_eq!(
            old(false, Some(SplitDir::Below), false, false),
            SplitDir::Below
        );
        assert_eq!(
            old(false, Some(SplitDir::Above), false, false),
            SplitDir::Above
        );
    }
}
