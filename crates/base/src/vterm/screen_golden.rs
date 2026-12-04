//! Replays `tests/fixtures/vendored/vterm/inputs/screen.cases` through the
//! Rust screen layer and compares the records byte for byte with
//! `screen.golden`, captured from the C libvterm with the printers of upstream
//! `test/unit/fixtures/vterm_test.c` (`vterm_screen_get_text`,
//! `vterm_screen_is_eol` and `vterm_screen_get_attrs_extent` live there too
//! and are ported below). Host answers come from `screen.oracle`, extended the
//! same way as `state.oracle` (see `state_golden.rs`).

use super::pen::Color;
use super::screen::{
    BASELINE, BLINK, BOLD, CONCEAL, Cell, DHL, DIM, DWL, DamageSize, FONT, ITALIC, OVERLINE,
    REVERSE, SMALL, STRIKE, ScreenCallbacks, ScreenCell, UNDERLINE, Vterm, color_is_equal,
};
use super::state::{LineInfo, Pos, Prop, PropValue, Rect, State, StateCallbacks};
use super::state_golden::{
    Oracle, color_text, fixture_dir, golden_body, hex_bytes, schar_text, unhex,
};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

#[derive(Default)]
struct Want {
    scrollback: bool,
    movecursor: bool,
    damage: bool,
    moverect: bool,
    settermprop: bool,
    resize: bool,
    bell: bool,
}

struct Rec<'o> {
    out: Vec<u8>,
    want: Want,
    oracle: &'o Oracle,
    keys_file: Option<PathBuf>,
    missing: usize,
    /// Glyph cache for graphemes longer than 4 bytes.
    glyphs: Vec<Vec<u8>>,
}

impl Rec<'_> {
    fn line(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
    }

    fn miss(&mut self, key: &str) {
        let Some(path) = &self.keys_file else {
            panic!("screen.oracle has no answer for `{key}`; rerun with VTERM_ORACLE_KEYS=<file>");
        };
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("open oracle keys file");
        writeln!(f, "{key}").expect("write oracle key");
        self.missing += 1;
    }

    /// `schar_get`.
    fn schar_get(&self, sc: u32) -> Vec<u8> {
        if sc & 0xff == 0xff {
            return self.glyphs[(sc >> 8) as usize].clone();
        }
        let b = sc.to_ne_bytes();
        let n = b.iter().position(|&x| x == 0).unwrap_or(4);
        b[..n].to_vec()
    }

    fn schar_text(&self, sc: u32) -> String {
        schar_text(&self.schar_get(sc))
    }
}

impl ScreenCallbacks for Rec<'_> {
    fn damage(&mut self, r: Rect) {
        if self.want.damage {
            self.line(&format!(
                "damage {}..{},{}..{}\n",
                r.start_row, r.end_row, r.start_col, r.end_col
            ));
        }
    }

    fn moverect(&mut self, dest: Rect, src: Rect) -> bool {
        if !self.want.moverect {
            return false;
        }
        self.line(&format!(
            "moverect {}..{},{}..{} -> {}..{},{}..{}\n",
            src.start_row,
            src.end_row,
            src.start_col,
            src.end_col,
            dest.start_row,
            dest.end_row,
            dest.start_col,
            dest.end_col
        ));
        true
    }

    fn movecursor(&mut self, pos: Pos, _oldpos: Pos, _visible: bool) {
        if self.want.movecursor {
            self.line(&format!("movecursor {},{}\n", pos.row, pos.col));
        }
    }

    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        if !self.want.settermprop {
            return true;
        }
        let p = prop as i32;
        match val {
            PropValue::Bool(b) => {
                let v = if *b { "true" } else { "false" };
                self.line(&format!("settermprop {p} {v}\n"));
                true
            }
            PropValue::Int(n) => {
                self.line(&format!("settermprop {p} {n}\n"));
                true
            }
            PropValue::Str(frag) => {
                self.line(&format!("settermprop {p} "));
                if frag.initial {
                    self.line("[");
                }
                self.line("\"");
                self.out.extend_from_slice(frag.bytes);
                self.line("\"");
                if frag.final_ {
                    self.line("]");
                }
                self.line("\n");
                false
            }
        }
    }

    fn bell(&mut self) {
        if self.want.bell {
            self.line("bell\n");
        }
    }

    fn resize(&mut self, rows: i32, cols: i32) {
        if self.want.resize {
            self.line(&format!("resize {rows} {cols}\n"));
        }
    }

    fn sb_pushline(&mut self, cells: &[ScreenCell]) {
        if !self.want.scrollback {
            return;
        }
        let eol = cells
            .iter()
            .rposition(|c| c.schar != 0)
            .map_or(0, |i| i + 1);
        let mut s = format!("sb_pushline {} =", cells.len());
        for c in &cells[..eol] {
            s.push(' ');
            s.push_str(&self.schar_text(c.schar));
        }
        s.push('\n');
        self.line(&s);
    }

    fn sb_popline(&mut self, cells: &mut [ScreenCell]) -> bool {
        if !self.want.scrollback {
            return false;
        }
        // All lines of scrollback contain "ABCDE"
        for (col, c) in cells.iter_mut().enumerate() {
            c.schar = if col < 5 {
                u32::from(b'A') + col as u32
            } else {
                0
            };
            c.width = 1;
        }
        self.line(&format!("sb_popline {}\n", cells.len()));
        true
    }

    fn sb_clear(&mut self) -> bool {
        if !self.want.scrollback {
            return true;
        }
        self.line("sb_clear\n");
        false
    }

    fn output(&mut self, bytes: &[u8]) {
        let hex: Vec<String> = bytes.iter().map(|b| format!("{b:x}")).collect();
        self.line("output ");
        if !hex.is_empty() {
            self.line(&hex.join(","));
            self.line("\n");
        }
    }

    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool {
        let key = format!("compose {prev:x} {c:x} {}", *state);
        if let Some(&(r, st)) = self.oracle.compose.get(&key) {
            *state = st;
            return r;
        }
        self.miss(&key);
        false
    }

    fn cells(&mut self, grapheme: &[u8]) -> i32 {
        let key = format!("cells {}", hex_bytes(grapheme));
        if let Some(&n) = self.oracle.cells.get(&key) {
            return n;
        }
        self.miss(&key);
        1
    }

    fn schar_from_buf(&mut self, grapheme: &[u8]) -> u32 {
        let idx = match self.glyphs.iter().position(|g| g == grapheme) {
            Some(i) => i,
            None => {
                self.glyphs.push(grapheme.to_vec());
                self.glyphs.len() - 1
            }
        };
        0xff + ((idx as u32) << 8)
    }
}

/// State callbacks of `wantstate -` before the screen takes over. The flags
/// left by earlier directives still apply, as with the C globals.
struct Quiet<'a, 'o>(&'a mut Rec<'o>);
impl StateCallbacks for Quiet<'_, '_> {
    fn movecursor(&mut self, pos: Pos, oldpos: Pos, visible: bool) -> bool {
        self.0.movecursor(pos, oldpos, visible);
        true
    }
    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        ScreenCallbacks::settermprop(self.0, prop, val)
    }
    fn output(&mut self, bytes: &[u8]) {
        self.0.output(bytes);
    }
    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool {
        self.0.is_composing(prev, c, state)
    }
    fn cells(&mut self, grapheme: &[u8]) -> i32 {
        self.0.cells(grapheme)
    }
}

/// `attrs_differ`: `mask` uses the `VTERM_ATTR_*_MASK` bits.
fn attrs_differ(mask: i32, a: &Cell, b: &Cell) -> bool {
    let fields = [
        (1 << 0, BOLD),
        (1 << 1, UNDERLINE),
        (1 << 2, ITALIC),
        (1 << 3, BLINK),
        (1 << 4, REVERSE),
        (1 << 9, CONCEAL),
        (1 << 5, STRIKE),
        (1 << 6, FONT),
        (1 << 10, SMALL),
        (1 << 11, BASELINE),
        (1 << 13, DIM),
        (1 << 14, OVERLINE),
    ];
    for (bit, f) in fields {
        if mask & bit != 0 && a.pen.attrs.get(f) != b.pen.attrs.get(f) {
            return true;
        }
    }
    (mask & (1 << 7) != 0 && !color_is_equal(&a.pen.fg, &b.pen.fg))
        || (mask & (1 << 8) != 0 && !color_is_equal(&a.pen.bg, &b.pen.bg))
        || (mask & (1 << 12) != 0 && a.pen.uri != b.pen.uri)
}

struct Term {
    vt: Vterm,
    screen: bool,
    rows: i32,
    cols: i32,
}

impl Term {
    fn new(rows: i32, cols: i32) -> Self {
        Self {
            vt: Vterm::with_state(Self::state(rows, cols)),
            screen: false,
            rows,
            cols,
        }
    }

    fn state(rows: i32, cols: i32) -> State {
        let mut st = State::new(rows, cols);
        st.set_utf8(true);
        st
    }

    /// `vterm_screen_get_text`.
    fn text(&self, rec: &Rec<'_>, r: Rect) -> Vec<u8> {
        let mut out = Vec::new();
        let mut padding = 0;
        for row in r.start_row..r.end_row {
            for col in r.start_col..r.end_col {
                let Some(cell) = self.vt.screen.cell_at(row, col) else {
                    continue;
                };
                if cell.schar == 0 {
                    padding += 1;
                } else if cell.schar != u32::MAX {
                    out.extend(std::iter::repeat_n(b' ', padding));
                    padding = 0;
                    out.extend(rec.schar_get(cell.schar));
                }
            }
            if row < r.end_row - 1 {
                out.push(b'\n');
                padding = 0;
            }
        }
        out
    }
}

fn hex_join(bytes: &[u8], sep: &str) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(sep)
}

fn replay(cases: &str, rec: &mut Rec<'_>) -> Vec<u8> {
    let mut term: Option<Term> = None;
    macro_rules! t {
        () => {
            term.as_mut().expect("init first")
        };
    }
    for line in cases.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        rec.line(&format!("> {line}\n"));
        let w: Vec<&str> = line.split(' ').collect();
        let num = |i: usize| -> i32 { w[i].parse().expect("number") };
        match w[0] {
            "init" => term = Some(Term::new(num(1), num(2))),
            "wantstate" => {
                assert_eq!(w[1], "-", "screen cases only obtain the state quietly");
                let t = t!();
                let st = &mut t.vt.state;
                st.set_selection_callbacks(16);
                st.set_bold_highbright(true);
                st.reset(true, &mut Quiet(rec));
                // `rec_wantstate` sets its flags after the reset.
                rec.want.scrollback = false;
                rec.want.movecursor = false;
                rec.want.moverect = false;
                rec.want.settermprop = false;
                rec.want.bell = false;
            }
            "wantscreen" => {
                let t = t!();
                let flags = if w[1] == "-" { "" } else { w[1] };
                t.screen = true;
                t.vt.screen.enable_altscreen(flags.contains('a'));
                t.vt.screen.enable_reflow(flags.contains('r'));
                // `rec_wantscreen` sets its flags after the reset.
                t.vt.screen_reset(true, rec);
                rec.want = Want {
                    scrollback: flags.contains('b'),
                    movecursor: flags.contains('c'),
                    damage: flags.contains('d'),
                    moverect: flags.contains('m'),
                    settermprop: flags.contains('p'),
                    resize: flags.contains('R'),
                    bell: flags.contains('B'),
                };
            }
            "screen_reset" => t!().vt.screen_reset(true, rec),
            "damage_merge" => t!()
                .vt
                .screen
                .set_damage_merge(rec, DamageSize::from_i32(num(1))),
            "flush_damage" => t!().vt.screen.flush_damage(rec),
            "push" => {
                let t = t!();
                assert!(t.screen, "push before wantscreen");
                t.vt.input_write(&unhex(w[1]), rec);
                assert_char_at_matches_get_cell(&t.vt);
            }
            "resize" => {
                let t = t!();
                t.cols = num(2);
                t.rows = num(1);
                t.vt.set_size(t.rows, t.cols, rec);
            }
            "reset" => t!().vt.state_reset(true, rec),
            "?cursor" => {
                let pos = t!().vt.state.get_cursorpos();
                rec.line(&format!("cursor {},{}\n", pos.row, pos.col));
            }
            "?lineinfo" => {
                let row = num(1);
                let info: LineInfo = t!().vt.state.get_lineinfo(row);
                rec.line(&format!(
                    "lineinfo {row} {} {} {}\n",
                    i32::from(info.doublewidth),
                    info.doubleheight,
                    i32::from(info.continuation)
                ));
            }
            "?screen_chars" | "?screen_text" => {
                let r = Rect {
                    start_row: num(1),
                    start_col: num(2),
                    end_row: num(3),
                    end_col: num(4),
                };
                let text = t!().text(rec, r);
                if w[0] == "?screen_chars" {
                    rec.line(&format!("screen_chars {}\n", hex_join(&text, "")));
                } else {
                    rec.line(&format!("screen_text {}\n", hex_join(&text, ",")));
                }
            }
            "?screen_row" => {
                let t = t!();
                let row = num(1);
                let ec = w
                    .get(2)
                    .map_or(t.cols, |v| v.parse().expect("col"))
                    .min(t.cols);
                let r = Rect {
                    start_row: row,
                    end_row: row + 1,
                    start_col: 0,
                    end_col: ec,
                };
                let text = t.text(rec, r);
                rec.line(&format!("screen_row {row} {}\n", hex_join(&text, "")));
            }
            "?screen_cell" => {
                let (row, col) = (num(1), num(2));
                let t = t!();
                let cell = t.vt.screen.get_cell(Pos { row, col }).unwrap_or_default();
                let a = cell.attrs;
                let mut s = format!(
                    "screen_cell {row},{col} {{{}}} width={} attrs={{",
                    rec.schar_text(cell.schar),
                    cell.width
                );
                if a.get(BOLD) != 0 {
                    s.push('B');
                }
                if a.get(DIM) != 0 {
                    s.push('D');
                }
                if a.get(UNDERLINE) != 0 {
                    let _ = write!(s, "U{}", a.get(UNDERLINE));
                }
                if a.get(ITALIC) != 0 {
                    s.push('I');
                }
                if a.get(BLINK) != 0 {
                    s.push('K');
                }
                if a.get(REVERSE) != 0 {
                    s.push('R');
                }
                if a.get(OVERLINE) != 0 {
                    s.push('O');
                }
                if a.get(FONT) != 0 {
                    let _ = write!(s, "F{}", a.get(FONT));
                }
                if a.get(SMALL) != 0 {
                    s.push('S');
                }
                match a.get(BASELINE) {
                    0 => {}
                    1 => s.push('^'),
                    _ => s.push('_'),
                }
                s.push_str("} ");
                if a.get(DWL) != 0 {
                    s.push_str("dwl ");
                }
                if a.get(DHL) != 0 {
                    let which = if a.get(DHL) == 2 { "bottom" } else { "top" };
                    let _ = write!(s, "dhl-{which} ");
                }
                let (mut fg, mut bg): (Color, Color) = (cell.fg, cell.bg);
                t.vt.state.convert_color_to_rgb(&mut fg);
                t.vt.state.convert_color_to_rgb(&mut bg);
                let _ = writeln!(s, "fg={} bg={}", color_text(&fg), color_text(&bg));
                rec.line(&s);
            }
            "?screen_eol" => {
                let (row, col) = (num(1), num(2));
                let scr = &t!().vt.screen;
                let eol = (col..scr.cols).all(|c| scr.cell_at(row, c).is_none_or(|x| x.schar == 0));
                rec.line(&format!("screen_eol {row},{col} {}\n", i32::from(eol)));
            }
            "?screen_attrs_extent" => {
                let (row, col) = (num(1), num(2));
                let mask = w.get(3).map_or(1, |v| v.parse().expect("mask"));
                let scr = &t!().vt.screen;
                let target = *scr.cell_at(row, col).expect("cell in range");
                let differs = |c: i32| {
                    scr.cell_at(row, c)
                        .is_some_and(|x| attrs_differ(mask, &target, x))
                };
                let mut c = col - 1;
                while c >= 0 && !differs(c) {
                    c -= 1;
                }
                let start = c + 1;
                c = col + 1;
                while c < scr.cols && !differs(c) {
                    c += 1;
                }
                let end = c - 1;
                rec.line(&format!(
                    "screen_attrs_extent {row},{col} {row},{start}-{},{end}\n",
                    row + 1
                ));
            }
            other => panic!("bad directive {other}"),
        }
    }
    std::mem::take(&mut rec.out)
}

/// `Screen::char_at` (the `:terminal` row text path) must agree with the
/// `schar` and `width` of `get_cell` on every cell.
fn assert_char_at_matches_get_cell(vt: &Vterm) {
    for row in 0..vt.state.rows {
        let cells = vt.screen.row_cells(row).expect("valid row_cells");
        assert_eq!(cells.len(), vt.state.cols as usize);
        for col in 0..vt.state.cols {
            let pos = Pos { row, col };
            let full = vt.screen.get_cell(pos).expect("valid get_cell");
            assert_eq!(
                vt.screen.char_at(pos),
                Some((full.schar, full.width)),
                "row {row} col {col}"
            );
            let (rschar, rwidth) = super::screen::Screen::row_char_at(cells, col as usize);
            assert_eq!(
                (rschar, rwidth as i8),
                (full.schar, full.width),
                "row_char_at row {row} col {col}"
            );
            let pen = cells[col as usize].pen;
            assert_eq!(
                (vt.screen.export_attrs(pen.attrs), pen.fg, pen.bg, pen.uri),
                (full.attrs, full.fg, full.bg, full.uri),
                "row_cells pen row {row} col {col}"
            );
        }
    }
}

#[test]
fn screen_golden_matches_c_libvterm() {
    let dir = fixture_dir();
    let cases = std::fs::read_to_string(dir.join("inputs/screen.cases")).expect("cases");
    let oracle = Oracle::load(&dir.join("screen.oracle"));
    let mut rec = Rec {
        out: Vec::new(),
        want: Want::default(),
        oracle: &oracle,
        keys_file: std::env::var_os("VTERM_ORACLE_KEYS").map(PathBuf::from),
        missing: 0,
        glyphs: Vec::new(),
    };
    let actual = replay(&cases, &mut rec);
    assert!(rec.missing == 0, "{} oracle keys missing", rec.missing);

    let golden = std::fs::read(dir.join("screen.golden")).expect("golden");
    let expected = golden_body(&golden);
    if actual != expected {
        let a = String::from_utf8_lossy(&actual);
        let e = String::from_utf8_lossy(expected);
        let (line, (got, want)) = a
            .lines()
            .zip(e.lines())
            .enumerate()
            .find(|(_, (x, y))| x != y)
            .unwrap_or((a.lines().count().min(e.lines().count()), ("<end>", "<end>")));
        panic!(
            "screen.golden differs at body line {}:\n  rust: {got}\n  C:    {want}",
            line + 1
        );
    }
}
