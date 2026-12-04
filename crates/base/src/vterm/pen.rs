//! Pen state (SGR attributes and colours), ported from libvterm `pen.c`.

use super::parser::{CSI_ARG_FLAG_MORE, CSI_ARG_MISSING};
use super::state::{State, StateCallbacks, csi_arg, csi_arg_has_more, csi_arg_is_missing};

/// `VTERM_COLOR_RGB`: the low bit of `type_` is clear.
pub const COLOR_RGB: u8 = 0x00;
/// `VTERM_COLOR_INDEXED`: the colour is an index into the 256-colour palette.
pub const COLOR_INDEXED: u8 = 0x01;
/// `VTERM_COLOR_TYPE_MASK`: extracts the RGB/indexed bit.
pub const COLOR_TYPE_MASK: u8 = 0x01;
/// `VTERM_COLOR_DEFAULT_FG`.
pub const COLOR_DEFAULT_FG: u8 = 0x02;
/// `VTERM_COLOR_DEFAULT_BG`.
pub const COLOR_DEFAULT_BG: u8 = 0x04;
/// `VTERM_COLOR_DEFAULT_MASK`.
pub const COLOR_DEFAULT_MASK: u8 = 0x06;

pub const UNDERLINE_OFF: u8 = 0;
pub const UNDERLINE_SINGLE: u8 = 1;
pub const UNDERLINE_DOUBLE: u8 = 2;
pub const UNDERLINE_CURLY: u8 = 3;

pub const BASELINE_NORMAL: u8 = 0;
pub const BASELINE_RAISE: u8 = 1;
pub const BASELINE_LOWER: u8 = 2;

/// `VTermColor`. The C union keeps the palette index in the byte that holds
/// `red` for RGB colours, so an indexed colour stores its index in `red`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color {
    pub type_: u8,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    /// `vterm_color_rgb` on a fresh colour.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            type_: COLOR_RGB,
            red,
            green,
            blue,
        }
    }

    /// `vterm_color_rgb`.
    pub fn set_rgb(&mut self, red: u8, green: u8, blue: u8) {
        *self = Self::rgb(red, green, blue);
    }

    /// `vterm_color_indexed`. Like the C union write, `green` and `blue` keep
    /// their previous values.
    pub fn set_indexed(&mut self, idx: u8) {
        self.type_ = COLOR_INDEXED;
        self.red = idx;
    }

    pub fn is_indexed(&self) -> bool {
        (self.type_ & COLOR_TYPE_MASK) == COLOR_INDEXED
    }

    pub fn is_rgb(&self) -> bool {
        (self.type_ & COLOR_TYPE_MASK) == COLOR_RGB
    }

    pub fn is_default_fg(&self) -> bool {
        (self.type_ & COLOR_DEFAULT_FG) != 0
    }

    pub fn is_default_bg(&self) -> bool {
        (self.type_ & COLOR_DEFAULT_BG) != 0
    }
}

/// `struct VTermPen`. Each attribute keeps the width of its C bitfield, so
/// stores truncate like the C does.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pen {
    pub fg: Color,
    pub bg: Color,
    pub uri: i32,
    /// 1 bit.
    pub bold: u8,
    /// 2 bits.
    pub underline: u8,
    pub italic: u8,
    pub blink: u8,
    pub reverse: u8,
    pub conceal: u8,
    pub strike: u8,
    /// 4 bits.
    pub font: u8,
    pub small: u8,
    /// 2 bits.
    pub baseline: u8,
    pub dim: u8,
    pub overline: u8,
}

/// A 1-bit bitfield store.
fn bits1(v: i32) -> u8 {
    (v & 0x1) as u8
}

/// A 2-bit bitfield store.
fn bits2(v: i32) -> u8 {
    (v & 0x3) as u8
}

/// A 4-bit bitfield store.
fn bits4(v: i32) -> u8 {
    (v & 0xf) as u8
}

/// `VTermAttr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attr {
    Bold = 1,
    Underline = 2,
    Italic = 3,
    Blink = 4,
    Reverse = 5,
    Conceal = 6,
    Strike = 7,
    Font = 8,
    Foreground = 9,
    Background = 10,
    Small = 11,
    Baseline = 12,
    Uri = 13,
    Dim = 14,
    Overline = 15,
}

/// `VTermValueType`, for pen attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Bool,
    Int,
    Color,
}

impl Attr {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn from_i32(v: i32) -> Option<Self> {
        Some(match v {
            1 => Self::Bold,
            2 => Self::Underline,
            3 => Self::Italic,
            4 => Self::Blink,
            5 => Self::Reverse,
            6 => Self::Conceal,
            7 => Self::Strike,
            8 => Self::Font,
            9 => Self::Foreground,
            10 => Self::Background,
            11 => Self::Small,
            12 => Self::Baseline,
            13 => Self::Uri,
            14 => Self::Dim,
            15 => Self::Overline,
            _ => return None,
        })
    }

    /// `vterm_get_attr_type`.
    pub fn value_type(self) -> ValueType {
        match self {
            Self::Bold
            | Self::Italic
            | Self::Blink
            | Self::Reverse
            | Self::Conceal
            | Self::Strike
            | Self::Small
            | Self::Dim
            | Self::Overline => ValueType::Bool,
            Self::Underline | Self::Font | Self::Baseline | Self::Uri => ValueType::Int,
            Self::Foreground | Self::Background => ValueType::Color,
        }
    }
}

/// `VTermValue` as used for pen attributes.
#[derive(Clone, Copy, Debug)]
pub enum Value {
    Bool(i32),
    Int(i32),
    Color(Color),
}

impl Value {
    fn value_type(&self) -> ValueType {
        match self {
            Self::Bool(_) => ValueType::Bool,
            Self::Int(_) => ValueType::Int,
            Self::Color(_) => ValueType::Color,
        }
    }

    /// The integer member of the C union (`boolean` and `number` share it).
    fn int(&self) -> i32 {
        match *self {
            Self::Bool(v) | Self::Int(v) => v,
            Self::Color(_) => 0,
        }
    }
}

const ANSI_COLORS: [(u8, u8, u8); 16] = [
    (0, 0, 0),       // black
    (224, 0, 0),     // red
    (0, 224, 0),     // green
    (224, 224, 0),   // yellow
    (0, 0, 224),     // blue
    (224, 0, 224),   // magenta
    (0, 224, 224),   // cyan
    (224, 224, 224), // white == light grey
    // high intensity
    (128, 128, 128), // black
    (255, 64, 64),   // red
    (64, 255, 64),   // green
    (255, 255, 64),  // yellow
    (64, 64, 255),   // blue
    (255, 64, 255),  // magenta
    (64, 255, 255),  // cyan
    (255, 255, 255), // white for real
];

const RAMP6: [u8; 6] = [0x00, 0x33, 0x66, 0x99, 0xCC, 0xFF];

const RAMP24: [u8; 24] = [
    0x00, 0x0B, 0x16, 0x21, 0x2C, 0x37, 0x42, 0x4D, 0x58, 0x63, 0x6E, 0x79, 0x85, 0x90, 0x9B, 0xA6,
    0xB1, 0xBC, 0xC7, 0xD2, 0xDD, 0xE8, 0xF3, 0xFF,
];

fn lookup_default_colour_ansi(idx: usize, col: &mut Color) {
    if let Some(&(r, g, b)) = ANSI_COLORS.get(idx) {
        col.set_rgb(r, g, b);
    }
}

/// `lookup_colour`: parses the arguments after `38;P` / `48;P` and returns how
/// many it consumed.
fn lookup_colour(palette: i32, args: &[i64], col: &mut Color) -> usize {
    let argcount = args.len();
    if argcount == 0 {
        return 0;
    }

    match palette {
        2 => {
            // RGB mode - 3 args contain colour values directly. ITU-T T.416 puts a colour
            // space id before R:G:B ("38:2::R:G:B"): skip it when this colon-separated
            // group holds more than three arguments (Neovim #41491).
            let group = args
                .iter()
                .position(|&a| !csi_arg_has_more(a))
                .map_or(argcount, |last| last + 1);
            let skip = usize::from(group > 3);
            let Some(&[r, g, b]) = args.get(skip..skip + 3) else {
                return argcount;
            };
            col.set_rgb(csi_arg(r) as u8, csi_arg(g) as u8, csi_arg(b) as u8);
            skip + 3
        }
        5 => {
            // XTerm 256-colour mode
            if csi_arg_is_missing(args[0]) {
                return 1;
            }
            col.set_indexed(args[0] as u8);
            1
        }
        _ => 0,
    }
}

fn setpenattr(cb: &mut impl StateCallbacks, attr: Attr, val: Value) {
    cb.setpenattr(attr, &val);
}

fn setpenattr_bool(cb: &mut impl StateCallbacks, attr: Attr, v: u8) {
    setpenattr(cb, attr, Value::Bool(i32::from(v)));
}

fn setpenattr_int(cb: &mut impl StateCallbacks, attr: Attr, v: i32) {
    setpenattr(cb, attr, Value::Int(v));
}

fn setpenattr_col(cb: &mut impl StateCallbacks, attr: Attr, col: Color) {
    setpenattr(cb, attr, Value::Color(col));
}

/// Appends the SGR arguments for one colour (`vterm_state_getpen_color`).
fn getpen_color(col: &Color, args: &mut Vec<i64>, fg: bool) {
    // Do nothing if the given color is the default color
    if (fg && col.is_default_fg()) || (!fg && col.is_default_bg()) {
        return;
    }

    if col.is_indexed() {
        let idx = i64::from(col.red);
        if idx < 8 {
            args.push(idx + if fg { 30 } else { 40 });
        } else if idx < 16 {
            args.push(idx - 8 + if fg { 90 } else { 100 });
        } else {
            args.push(CSI_ARG_FLAG_MORE | if fg { 38 } else { 48 });
            args.push(CSI_ARG_FLAG_MORE | 5);
            args.push(idx);
        }
    } else if col.is_rgb() {
        args.push(CSI_ARG_FLAG_MORE | if fg { 38 } else { 48 });
        args.push(CSI_ARG_FLAG_MORE | 2);
        args.push(CSI_ARG_FLAG_MORE | i64::from(col.red));
        args.push(CSI_ARG_FLAG_MORE | i64::from(col.green));
        args.push(i64::from(col.blue));
    }
}

impl State {
    fn lookup_colour_ansi(&self, index: i64, col: &mut Color) -> bool {
        if (0..16).contains(&index) {
            *col = self.colors[index as usize];
            return true;
        }
        false
    }

    fn lookup_colour_palette(&self, index: i64, col: &mut Color) -> bool {
        if (0..16).contains(&index) {
            // Normal 8 colours or high intensity - parse as palette 0
            self.lookup_colour_ansi(index, col)
        } else if (16..232).contains(&index) {
            // 216-colour cube
            let i = (index - 16) as usize;
            col.set_rgb(RAMP6[i / 6 / 6 % 6], RAMP6[i / 6 % 6], RAMP6[i % 6]);
            true
        } else if (232..256).contains(&index) {
            // 24 greyscales
            let g = RAMP24[(index - 232) as usize];
            col.set_rgb(g, g, g);
            true
        } else {
            false
        }
    }

    fn set_pen_col_ansi(&mut self, cb: &mut impl StateCallbacks, attr: Attr, col: i64) {
        let colp = if attr == Attr::Background {
            &mut self.pen.bg
        } else {
            &mut self.pen.fg
        };
        colp.set_indexed(col as u8);
        let c = *colp;
        setpenattr_col(cb, attr, c);
    }

    /// `vterm_state_newpen`.
    pub fn newpen(&mut self) {
        // 90% grey so that pure white is brighter
        let fg = Color::rgb(240, 240, 240);
        let bg = Color::rgb(0, 0, 0);
        self.set_default_colors(Some(&fg), Some(&bg));

        for (i, col) in self.colors.iter_mut().enumerate() {
            lookup_default_colour_ansi(i, col);
        }
    }

    /// `vterm_state_resetpen`.
    pub fn resetpen(&mut self, cb: &mut impl StateCallbacks) {
        self.pen.bold = 0;
        setpenattr_bool(cb, Attr::Bold, 0);
        self.pen.underline = UNDERLINE_OFF;
        setpenattr_int(cb, Attr::Underline, 0);
        self.pen.italic = 0;
        setpenattr_bool(cb, Attr::Italic, 0);
        self.pen.blink = 0;
        setpenattr_bool(cb, Attr::Blink, 0);
        self.pen.reverse = 0;
        setpenattr_bool(cb, Attr::Reverse, 0);
        self.pen.conceal = 0;
        setpenattr_bool(cb, Attr::Conceal, 0);
        self.pen.strike = 0;
        setpenattr_bool(cb, Attr::Strike, 0);
        self.pen.font = 0;
        setpenattr_int(cb, Attr::Font, 0);
        self.pen.small = 0;
        setpenattr_bool(cb, Attr::Small, 0);
        self.pen.baseline = BASELINE_NORMAL;
        setpenattr_int(cb, Attr::Baseline, 0);
        self.pen.dim = 0;
        setpenattr_bool(cb, Attr::Dim, 0);
        self.pen.overline = 0;
        setpenattr_bool(cb, Attr::Overline, 0);

        self.pen.fg = self.default_fg;
        setpenattr_col(cb, Attr::Foreground, self.default_fg);
        self.pen.bg = self.default_bg;
        setpenattr_col(cb, Attr::Background, self.default_bg);

        self.pen.uri = 0;
        setpenattr_int(cb, Attr::Uri, 0);
    }

    /// `vterm_state_savepen`.
    pub fn savepen(&mut self, save: bool, cb: &mut impl StateCallbacks) {
        if save {
            self.saved.pen = self.pen;
            return;
        }
        self.pen = self.saved.pen;
        let p = self.pen;

        setpenattr_bool(cb, Attr::Bold, p.bold);
        setpenattr_int(cb, Attr::Underline, i32::from(p.underline));
        setpenattr_bool(cb, Attr::Italic, p.italic);
        setpenattr_bool(cb, Attr::Blink, p.blink);
        setpenattr_bool(cb, Attr::Reverse, p.reverse);
        setpenattr_bool(cb, Attr::Conceal, p.conceal);
        setpenattr_bool(cb, Attr::Strike, p.strike);
        setpenattr_int(cb, Attr::Font, i32::from(p.font));
        setpenattr_bool(cb, Attr::Small, p.small);
        setpenattr_int(cb, Attr::Baseline, i32::from(p.baseline));
        setpenattr_bool(cb, Attr::Dim, p.dim);
        setpenattr_bool(cb, Attr::Overline, p.overline);

        setpenattr_col(cb, Attr::Foreground, p.fg);
        setpenattr_col(cb, Attr::Background, p.bg);

        setpenattr_int(cb, Attr::Uri, p.uri);
    }

    /// `vterm_state_set_default_colors`.
    pub fn set_default_colors(&mut self, default_fg: Option<&Color>, default_bg: Option<&Color>) {
        if let Some(fg) = default_fg {
            self.default_fg = *fg;
            self.default_fg.type_ =
                (self.default_fg.type_ & !COLOR_DEFAULT_MASK) | COLOR_DEFAULT_FG;
        }
        if let Some(bg) = default_bg {
            self.default_bg = *bg;
            self.default_bg.type_ =
                (self.default_bg.type_ & !COLOR_DEFAULT_MASK) | COLOR_DEFAULT_BG;
        }
    }

    /// `vterm_state_set_palette_color`.
    pub fn set_palette_color(&mut self, index: i32, col: &Color) {
        if let Some(slot) = usize::try_from(index)
            .ok()
            .and_then(|i| self.colors.get_mut(i))
        {
            *slot = *col;
        }
    }

    /// `vterm_state_convert_color_to_rgb`: turns an indexed colour into RGB and
    /// clears every flag but the type.
    pub fn convert_color_to_rgb(&self, col: &mut Color) {
        if col.is_indexed() {
            let idx = i64::from(col.red);
            self.lookup_colour_palette(idx, col);
        }
        col.type_ &= COLOR_TYPE_MASK;
    }

    /// `vterm_state_setpen`: SGR - ECMA-48 8.3.117.
    pub fn setpen(&mut self, args: &[i64], cb: &mut impl StateCallbacks) {
        let argcount = args.len();
        let mut argi = 0usize;

        while argi < argcount {
            let arg = csi_arg(args[argi]);
            match arg {
                CSI_ARG_MISSING | 0 => self.resetpen(cb), // Reset
                1 => {
                    // Bold on
                    self.pen.bold = 1;
                    setpenattr_bool(cb, Attr::Bold, 1);
                    let fg = self.pen.fg;
                    if !fg.is_default_fg()
                        && fg.is_indexed()
                        && fg.red < 8
                        && self.bold_is_highbright
                    {
                        let bump = if self.pen.bold != 0 { 8 } else { 0 };
                        self.set_pen_col_ansi(cb, Attr::Foreground, i64::from(fg.red) + bump);
                    }
                }
                2 => {
                    // Dim/faint on
                    self.pen.dim = 1;
                    setpenattr_bool(cb, Attr::Dim, 1);
                }
                3 => {
                    // Italic on
                    self.pen.italic = 1;
                    setpenattr_bool(cb, Attr::Italic, 1);
                }
                4 => {
                    // Underline
                    self.pen.underline = UNDERLINE_SINGLE;
                    if csi_arg_has_more(args[argi]) {
                        argi += 1;
                        match args.get(argi).map(|&a| csi_arg(a)) {
                            Some(0) => self.pen.underline = UNDERLINE_OFF,
                            Some(1) => self.pen.underline = UNDERLINE_SINGLE,
                            Some(2) => self.pen.underline = UNDERLINE_DOUBLE,
                            Some(3) => self.pen.underline = UNDERLINE_CURLY,
                            _ => {}
                        }
                    }
                    setpenattr_int(cb, Attr::Underline, i32::from(self.pen.underline));
                }
                5 => {
                    // Blink
                    self.pen.blink = 1;
                    setpenattr_bool(cb, Attr::Blink, 1);
                }
                7 => {
                    // Reverse on
                    self.pen.reverse = 1;
                    setpenattr_bool(cb, Attr::Reverse, 1);
                }
                8 => {
                    // Conceal on
                    self.pen.conceal = 1;
                    setpenattr_bool(cb, Attr::Conceal, 1);
                }
                9 => {
                    // Strikethrough on
                    self.pen.strike = 1;
                    setpenattr_bool(cb, Attr::Strike, 1);
                }
                10..=19 => {
                    // Select font
                    self.pen.font = bits4((arg - 10) as i32);
                    setpenattr_int(cb, Attr::Font, i32::from(self.pen.font));
                }
                21 => {
                    // Underline double
                    self.pen.underline = UNDERLINE_DOUBLE;
                    setpenattr_int(cb, Attr::Underline, i32::from(self.pen.underline));
                }
                22 => {
                    // Normal intensity (bold and dim off)
                    self.pen.bold = 0;
                    setpenattr_bool(cb, Attr::Bold, 0);
                    self.pen.dim = 0;
                    setpenattr_bool(cb, Attr::Dim, 0);
                }
                23 => {
                    // Italic and Gothic (currently unsupported) off
                    self.pen.italic = 0;
                    setpenattr_bool(cb, Attr::Italic, 0);
                }
                24 => {
                    // Underline off
                    self.pen.underline = UNDERLINE_OFF;
                    setpenattr_int(cb, Attr::Underline, 0);
                }
                25 => {
                    // Blink off
                    self.pen.blink = 0;
                    setpenattr_bool(cb, Attr::Blink, 0);
                }
                27 => {
                    // Reverse off
                    self.pen.reverse = 0;
                    setpenattr_bool(cb, Attr::Reverse, 0);
                }
                28 => {
                    // Conceal off (Reveal)
                    self.pen.conceal = 0;
                    setpenattr_bool(cb, Attr::Conceal, 0);
                }
                29 => {
                    // Strikethrough off
                    self.pen.strike = 0;
                    setpenattr_bool(cb, Attr::Strike, 0);
                }
                30..=37 => {
                    // Foreground colour palette
                    let mut value = arg - 30;
                    if self.pen.bold != 0 && self.bold_is_highbright {
                        value += 8;
                    }
                    self.set_pen_col_ansi(cb, Attr::Foreground, value);
                }
                38 => {
                    // Foreground colour alternative palette
                    if argcount - argi < 2 {
                        // needs the palette sub-argument
                        return;
                    }
                    let palette = csi_arg(args[argi + 1]) as i32;
                    let used = lookup_colour(palette, &args[argi + 2..], &mut self.pen.fg);
                    argi += 1 + used;
                    setpenattr_col(cb, Attr::Foreground, self.pen.fg);
                }
                39 => {
                    // Foreground colour default
                    self.pen.fg = self.default_fg;
                    setpenattr_col(cb, Attr::Foreground, self.pen.fg);
                }
                40..=47 => {
                    // Background colour palette
                    self.set_pen_col_ansi(cb, Attr::Background, arg - 40);
                }
                48 => {
                    // Background colour alternative palette
                    if argcount - argi < 2 {
                        // needs the palette sub-argument
                        return;
                    }
                    let palette = csi_arg(args[argi + 1]) as i32;
                    let used = lookup_colour(palette, &args[argi + 2..], &mut self.pen.bg);
                    argi += 1 + used;
                    setpenattr_col(cb, Attr::Background, self.pen.bg);
                }
                49 => {
                    // Default background
                    self.pen.bg = self.default_bg;
                    setpenattr_col(cb, Attr::Background, self.pen.bg);
                }
                53 => {
                    // Overline on
                    self.pen.overline = 1;
                    setpenattr_bool(cb, Attr::Overline, 1);
                }
                55 => {
                    // Overline off
                    self.pen.overline = 0;
                    setpenattr_bool(cb, Attr::Overline, 0);
                }
                73..=75 => {
                    // Superscript, subscript, superscript/subscript off
                    self.pen.small = u8::from(arg != 75);
                    self.pen.baseline = match arg {
                        73 => BASELINE_RAISE,
                        74 => BASELINE_LOWER,
                        _ => BASELINE_NORMAL,
                    };
                    setpenattr_bool(cb, Attr::Small, self.pen.small);
                    setpenattr_int(cb, Attr::Baseline, i32::from(self.pen.baseline));
                }
                90..=97 => {
                    // Foreground colour high-intensity palette
                    self.set_pen_col_ansi(cb, Attr::Foreground, arg - 90 + 8);
                }
                100..=107 => {
                    // Background colour high-intensity palette
                    self.set_pen_col_ansi(cb, Attr::Background, arg - 100 + 8);
                }
                _ => {}
            }

            // Skip the sub-parameters of this argument.
            loop {
                let more = args.get(argi).is_some_and(|&a| csi_arg_has_more(a));
                argi += 1;
                if !more {
                    break;
                }
            }
        }
    }

    /// `vterm_state_getpen`: the SGR arguments that recreate the current pen.
    /// Arguments that have sub-parameters carry [`CSI_ARG_FLAG_MORE`].
    pub fn getpen(&self) -> Vec<i64> {
        let p = &self.pen;
        let mut args = Vec::new();

        if p.bold != 0 {
            args.push(1);
        }
        if p.dim != 0 {
            args.push(2);
        }
        if p.italic != 0 {
            args.push(3);
        }
        if p.underline == UNDERLINE_SINGLE {
            args.push(4);
        }
        if p.underline == UNDERLINE_CURLY {
            args.push(4 | CSI_ARG_FLAG_MORE);
            args.push(3);
        }
        if p.blink != 0 {
            args.push(5);
        }
        if p.reverse != 0 {
            args.push(7);
        }
        if p.conceal != 0 {
            args.push(8);
        }
        if p.strike != 0 {
            args.push(9);
        }
        if p.font != 0 {
            args.push(10 + i64::from(p.font));
        }
        if p.underline == UNDERLINE_DOUBLE {
            args.push(21);
        }

        getpen_color(&p.fg, &mut args, true);
        getpen_color(&p.bg, &mut args, false);

        if p.overline != 0 {
            args.push(53);
        }
        if p.small != 0 {
            if p.baseline == BASELINE_RAISE {
                args.push(73);
            } else if p.baseline == BASELINE_LOWER {
                args.push(74);
            }
        }
        args
    }

    /// `vterm_state_set_penattr`. Returns false when the value has the wrong
    /// type for `attr`.
    pub fn set_penattr(&mut self, attr: Attr, val: &Value, cb: &mut impl StateCallbacks) -> bool {
        if val.value_type() != attr.value_type() {
            return false;
        }

        let n = val.int();
        match attr {
            Attr::Bold => self.pen.bold = bits1(n),
            Attr::Underline => self.pen.underline = bits2(n),
            Attr::Italic => self.pen.italic = bits1(n),
            Attr::Blink => self.pen.blink = bits1(n),
            Attr::Reverse => self.pen.reverse = bits1(n),
            Attr::Conceal => self.pen.conceal = bits1(n),
            Attr::Strike => self.pen.strike = bits1(n),
            Attr::Font => self.pen.font = bits4(n),
            Attr::Foreground => {
                if let Value::Color(c) = val {
                    self.pen.fg = *c;
                }
            }
            Attr::Background => {
                if let Value::Color(c) = val {
                    self.pen.bg = *c;
                }
            }
            Attr::Small => self.pen.small = bits1(n),
            Attr::Baseline => self.pen.baseline = bits2(n),
            Attr::Uri => self.pen.uri = n,
            Attr::Dim => self.pen.dim = bits1(n),
            Attr::Overline => self.pen.overline = bits1(n),
        }

        cb.setpenattr(attr, val);
        true
    }

    /// `vterm_state_get_penattr`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_penattr(&self, attr: Attr) -> Value {
        let p = &self.pen;
        match attr {
            Attr::Bold => Value::Bool(i32::from(p.bold)),
            Attr::Underline => Value::Int(i32::from(p.underline)),
            Attr::Italic => Value::Bool(i32::from(p.italic)),
            Attr::Blink => Value::Bool(i32::from(p.blink)),
            Attr::Reverse => Value::Bool(i32::from(p.reverse)),
            Attr::Conceal => Value::Bool(i32::from(p.conceal)),
            Attr::Strike => Value::Bool(i32::from(p.strike)),
            Attr::Font => Value::Int(i32::from(p.font)),
            Attr::Foreground => Value::Color(p.fg),
            Attr::Background => Value::Color(p.bg),
            Attr::Small => Value::Bool(i32::from(p.small)),
            Attr::Baseline => Value::Int(i32::from(p.baseline)),
            Attr::Uri => Value::Int(p.uri),
            Attr::Dim => Value::Bool(i32::from(p.dim)),
            Attr::Overline => Value::Bool(i32::from(p.overline)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Attrs(Vec<Attr>);

    impl StateCallbacks for Attrs {
        fn setpenattr(&mut self, attr: Attr, _val: &Value) {
            self.0.push(attr);
        }
        fn is_composing(&mut self, _prev: u32, _c: u32, _state: &mut i32) -> bool {
            false
        }
        fn cells(&mut self, _grapheme: &[u8]) -> i32 {
            1
        }
    }

    #[test]
    fn palette_colours_convert_to_rgb() {
        let mut st = State::new(2, 2);
        st.set_palette_color(3, &Color::rgb(1, 2, 3));
        let mut col = Color::default();
        col.set_indexed(3);
        st.convert_color_to_rgb(&mut col);
        assert_eq!(
            (col.type_, col.red, col.green, col.blue),
            (COLOR_RGB, 1, 2, 3)
        );

        col.set_indexed(16 + 36 + 6 + 1);
        st.convert_color_to_rgb(&mut col);
        assert_eq!((col.red, col.green, col.blue), (0x33, 0x33, 0x33));

        col.set_indexed(255);
        st.convert_color_to_rgb(&mut col);
        assert_eq!((col.red, col.green, col.blue), (0xff, 0xff, 0xff));
    }

    #[test]
    fn set_penattr_checks_type_and_truncates_like_bitfields() {
        let mut st = State::new(2, 2);
        let mut cb = Attrs::default();
        assert!(!st.set_penattr(Attr::Bold, &Value::Int(1), &mut cb));
        assert!(st.set_penattr(Attr::Underline, &Value::Int(5), &mut cb));
        assert!(st.set_penattr(Attr::Bold, &Value::Bool(2), &mut cb));
        assert!(st.set_penattr(
            Attr::Foreground,
            &Value::Color(Color::rgb(9, 8, 7)),
            &mut cb
        ));
        assert_eq!(cb.0, [Attr::Underline, Attr::Bold, Attr::Foreground]);
        assert!(matches!(st.get_penattr(Attr::Underline), Value::Int(1)));
        assert!(matches!(st.get_penattr(Attr::Bold), Value::Bool(0)));
        assert!(matches!(st.get_penattr(Attr::Foreground), Value::Color(c) if c.red == 9));
    }

    #[test]
    fn sgr_truncated_colour_and_subparams_are_ignored() {
        let mut st = State::new(2, 2);
        let mut cb = Attrs::default();
        st.setpen(&[38], &mut cb);
        st.setpen(&[48, 5], &mut cb);
        st.setpen(&[4 | CSI_ARG_FLAG_MORE], &mut cb);
        st.setpen(&[38 | CSI_ARG_FLAG_MORE, 2 | CSI_ARG_FLAG_MORE, 1], &mut cb);
        assert_eq!(st.pen.underline, UNDERLINE_SINGLE);
    }

    /// Neovim 4777d27 (#41491): "38:2::R:G:B" carries an ITU-T T.416 colour space id.
    #[test]
    fn sgr_truecolor_skips_colour_space_id() {
        let more = CSI_ARG_FLAG_MORE;
        let fg = |args: &[i64]| {
            let mut st = State::new(2, 2);
            st.setpen(args, &mut Attrs::default());
            match st.get_penattr(Attr::Foreground) {
                Value::Color(c) => (c.type_, c.red, c.green, c.blue),
                _ => unreachable!(),
            }
        };
        let rgb = (COLOR_RGB, 255, 128, 0);
        let space_missing = [
            38 | more,
            2 | more,
            CSI_ARG_MISSING | more,
            255 | more,
            128 | more,
            0,
        ];
        assert_eq!(fg(&space_missing), rgb);
        assert_eq!(
            fg(&[38 | more, 2 | more, 1 | more, 255 | more, 128 | more, 0]),
            rgb
        );
        assert_eq!(fg(&[38 | more, 2 | more, 255 | more, 128 | more, 0]), rgb);
        assert_eq!(fg(&[38, 2, 255, 128, 0]), rgb);
    }
}
