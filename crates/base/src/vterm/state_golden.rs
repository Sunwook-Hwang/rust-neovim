//! Replays `tests/fixtures/vendored/vterm/inputs/state.cases` through the Rust
//! state layer and compares the callback records byte for byte with
//! `state.golden`, which was captured from the C libvterm with the printers of
//! upstream `test/unit/fixtures/vterm_test.c`.
//!
//! The state asks its host whether characters compose and how wide a grapheme
//! is. The C build answers with nvim's Unicode tables; this test answers from
//! `state.oracle`, which holds the C answers for every question the cases ask.
//! To extend it, run the test with `VTERM_ORACLE_KEYS=<file>`: missing
//! questions are appended to that file and answered with placeholders, and the
//! test fails with the number of missing keys. The C recorder then turns that
//! file into new oracle rows.

use super::parser::{
    CSI_ARG_FLAG_MORE, CSI_ARG_MASK, CSI_ARG_MISSING, ParserCallbacks, StringFragment,
};
use super::pen::{Attr, Color, Value};
use super::state::{GlyphInfo, LineInfo, Pos, Prop, PropValue, Rect, State, StateCallbacks};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub(super) fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vendored/vterm")
}

pub(super) fn hex_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

pub(super) fn unhex(h: &str) -> Vec<u8> {
    if h == "-" {
        return Vec::new();
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).expect("hex"))
        .collect()
}

/// Host-function answers recorded from the C build.
#[derive(Default)]
pub(super) struct Oracle {
    /// `compose A B STATE` -> (result, new state).
    pub(super) compose: HashMap<String, (bool, i32)>,
    /// `cells HEX` -> width.
    pub(super) cells: HashMap<String, i32>,
}

impl Oracle {
    pub(super) fn load(path: &Path) -> Self {
        let mut oracle = Self::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return oracle;
        };
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let w: Vec<&str> = line.split(' ').collect();
            match w[0] {
                "compose" => {
                    let key = w[..4].join(" ");
                    let r = w[4] == "1";
                    let st: i32 = w[5].parse().expect("compose state");
                    oracle.compose.insert(key, (r, st));
                }
                "cells" => {
                    let key = w[..2].join(" ");
                    oracle.cells.insert(key, w[2].parse().expect("cells"));
                }
                other => panic!("bad oracle row {other}"),
            }
        }
        oracle
    }
}

/// nvim's `utf8len_tab`.
fn utf8_len(first: u8) -> usize {
    match first {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        0xf8..=0xfb => 5,
        0xfc..=0xfd => 6,
        _ => 1,
    }
}

/// nvim's `utf_ptr2CharInfo`: (value, length). Illegal sequences give a
/// negative value and length 1. Bytes past the end read as NUL.
fn ptr2char(p: &[u8]) -> (i32, usize) {
    let at = |i: usize| p.get(i).copied().unwrap_or(0);
    let first = at(0);
    if first < 0x80 {
        return (i32::from(first), 1);
    }
    let len = utf8_len(first);
    let corr: u32 = match len {
        2 => 0u32.wrapping_sub(0x80 + (0xc0 << 6)),
        3 => 0u32.wrapping_sub(0x80 + (0x80 << 6) + (0xe0 << 12)),
        4 => 0u32.wrapping_sub(0x80 + (0x80 << 6) + (0x80 << 12) + (0xf0 << 18)),
        5 => 0u32.wrapping_sub(0x80 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0xf8u32 << 24)),
        6 => 0u32.wrapping_sub(0x80 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0x80 << 24)),
        _ => 1 << 31,
    };
    let mut code_point = u32::from(first);
    let mut i = 1;
    loop {
        let cur = at(i);
        code_point = (code_point << 6).wrapping_add(u32::from(cur));
        if (cur & 0xc0) != 0x80 {
            return (-1, 1);
        }
        i += 1;
        if i >= len.max(2) {
            break;
        }
    }
    let value = code_point.wrapping_add(corr) as i32;
    if value < 0 { (value, 1) } else { (value, len) }
}

/// `print_schar`: the codepoints of a grapheme.
pub(super) fn schar_text(g: &[u8]) -> String {
    let mut s = String::new();
    let mut p = 0;
    while p < g.len() && g[p] != 0 {
        let (value, len) = ptr2char(&g[p..]);
        if p > 0 {
            s.push(',');
        }
        if len == 1 && value >= 0x80 {
            let _ = write!(s, "??{value:x}");
        } else {
            let _ = write!(s, "{value:x}");
        }
        p += len;
    }
    s
}

/// `print_color`.
pub(super) fn color_text(col: &Color) -> String {
    let mut s = if col.is_rgb() {
        format!("rgb({},{},{}", col.red, col.green, col.blue)
    } else if col.is_indexed() {
        format!("idx({}", col.red)
    } else {
        format!("invalid({}", col.type_)
    };
    if col.is_default_fg() {
        s.push_str(",is_default_fg");
    }
    if col.is_default_bg() {
        s.push_str(",is_default_bg");
    }
    s.push(')');
    s
}

/// Which callbacks print, as set by `wantstate`. Like the C globals, the
/// flags outlive `init`.
#[derive(Default)]
struct Want {
    putglyph: bool,
    moverect: bool,
    scrollrect: bool,
    erase: bool,
    settermprop: bool,
    scrollback: bool,
    fallbacks: bool,
    movecursor: bool,
    bell: bool,
    lineinfo: bool,
}

struct Recorder<'o> {
    out: Vec<u8>,
    want: Want,
    oracle: &'o Oracle,
    keys_file: Option<PathBuf>,
    missing: usize,
}

impl Recorder<'_> {
    fn line(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
    }

    fn fragment(&mut self, kind: &str, prefix: &[u8], frag: StringFragment<'_>) {
        self.line(kind);
        self.line(" ");
        if frag.initial {
            self.out.extend_from_slice(prefix);
        }
        self.out.extend_from_slice(frag.bytes);
        if frag.final_ {
            self.line("]");
        }
        self.line("\n");
    }

    fn rect_text(r: Rect) -> String {
        format!(
            "{}..{},{}..{}",
            r.start_row, r.end_row, r.start_col, r.end_col
        )
    }

    /// Records a question the oracle cannot answer.
    fn miss(&mut self, key: &str) {
        let Some(path) = &self.keys_file else {
            panic!("state.oracle has no answer for `{key}`; rerun with VTERM_ORACLE_KEYS=<file>");
        };
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("open oracle keys file");
        writeln!(f, "{key}").expect("write oracle key");
        self.missing += 1;
    }
}

impl StateCallbacks for Recorder<'_> {
    fn putglyph(&mut self, info: &GlyphInfo<'_>, pos: Pos) -> bool {
        if !self.want.putglyph {
            return true;
        }
        let mut s = format!(
            "putglyph {} {} {},{}",
            schar_text(info.grapheme),
            info.width,
            pos.row,
            pos.col
        );
        if info.protected_cell {
            s.push_str(" prot");
        }
        if info.dwl {
            s.push_str(" dwl");
        }
        if info.dhl != 0 {
            let which = match info.dhl {
                1 => "top",
                2 => "bottom",
                _ => "?",
            };
            let _ = write!(s, " dhl-{which}");
        }
        s.push('\n');
        self.line(&s);
        true
    }

    fn movecursor(&mut self, pos: Pos, _oldpos: Pos, _visible: bool) -> bool {
        if self.want.movecursor {
            self.line(&format!("movecursor {},{}\n", pos.row, pos.col));
        }
        true
    }

    fn scrollrect(
        &mut self,
        rect: Rect,
        downward: i32,
        rightward: i32,
        _lines: &[LineInfo],
    ) -> bool {
        if !self.want.scrollrect {
            return false;
        }
        let r = Self::rect_text(rect);
        self.line(&format!("scrollrect {r} => {downward:+},{rightward:+}\n"));
        true
    }

    fn moverect(&mut self, dest: Rect, src: Rect) -> bool {
        if !self.want.moverect {
            return false;
        }
        let (s, d) = (Self::rect_text(src), Self::rect_text(dest));
        self.line(&format!("moverect {s} -> {d}\n"));
        true
    }

    fn erase(&mut self, rect: Rect, selective: bool, _lines: &[LineInfo]) -> bool {
        if !self.want.erase {
            return true;
        }
        let r = Self::rect_text(rect);
        let sel = if selective { " selective" } else { "" };
        self.line(&format!("erase {r}{sel}\n"));
        true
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

    fn setlineinfo(&mut self, row: i32, new: &LineInfo, _old: &LineInfo) -> bool {
        if self.want.lineinfo {
            self.line(&format!(
                "setlineinfo {row} {} {} {}\n",
                i32::from(new.doublewidth),
                new.doubleheight,
                i32::from(new.continuation)
            ));
        }
        true
    }

    fn sb_clear(&mut self) -> bool {
        if !self.want.scrollback {
            return true;
        }
        self.line("sb_clear\n");
        false
    }

    fn fallback_control(&mut self, control: u8) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        self.line(&format!("control {control:02x}\n"));
        true
    }

    fn fallback_csi(&mut self, leader: &[u8], args: &[i64], intermed: &[u8], command: u8) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        let mut s = format!("csi {command:02x}");
        if !leader.is_empty() {
            s.push_str(" L=");
            for b in leader {
                let _ = write!(s, "{b:02x}");
            }
        }
        for (i, &a) in args.iter().enumerate() {
            s.push(if i > 0 { ',' } else { ' ' });
            if a == CSI_ARG_MISSING {
                s.push('*');
            } else {
                let _ = write!(s, "{}", a & CSI_ARG_MASK);
                if a & CSI_ARG_FLAG_MORE != 0 {
                    s.push('+');
                }
            }
        }
        if !intermed.is_empty() {
            s.push_str(" I=");
            for b in intermed {
                let _ = write!(s, "{b:02x}");
            }
        }
        s.push('\n');
        self.line(&s);
        true
    }

    fn fallback_osc(&mut self, command: i32, frag: StringFragment<'_>) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        let prefix = if command == -1 {
            "[".to_owned()
        } else {
            format!("[{command};")
        };
        self.fragment("osc", prefix.as_bytes(), frag);
        true
    }

    fn fallback_dcs(&mut self, command: &[u8], frag: StringFragment<'_>) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        let mut prefix = b"[".to_vec();
        prefix.extend_from_slice(command);
        self.fragment("dcs", &prefix, frag);
        true
    }

    fn fallback_apc(&mut self, frag: StringFragment<'_>) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        self.fragment("apc", b"[", frag);
        true
    }

    fn fallback_pm(&mut self, frag: StringFragment<'_>) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        self.fragment("pm", b"[", frag);
        true
    }

    fn fallback_sos(&mut self, frag: StringFragment<'_>) -> bool {
        if !self.want.fallbacks {
            return false;
        }
        self.fragment("sos", b"[", frag);
        true
    }

    fn selection_set(&mut self, mask: u16, frag: StringFragment<'_>) {
        self.line(&format!("selection-set mask={mask:04X} "));
        if frag.initial {
            self.line("[");
        }
        self.out.extend_from_slice(frag.bytes);
        if frag.final_ {
            self.line("]");
        }
        self.line("\n");
    }

    fn selection_query(&mut self, mask: u16) {
        self.line(&format!("selection-query mask={mask:04X}\n"));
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
}

/// Parser callbacks for a terminal whose state has not been obtained yet.
struct NoState;
impl ParserCallbacks for NoState {}

/// The terminal under test: libvterm creates the state lazily, at `wantstate`.
struct Term {
    st: State,
    obtained: bool,
    rows: i32,
    cols: i32,
    utf8: bool,
}

impl Term {
    fn new(rows: i32, cols: i32) -> Self {
        let mut st = State::new(rows, cols);
        st.set_utf8(true);
        Self {
            st,
            obtained: false,
            rows,
            cols,
            utf8: true,
        }
    }

    fn push(&mut self, bytes: &[u8], rec: &mut Recorder<'_>) {
        if self.obtained {
            self.st.input_write(bytes, rec);
        } else {
            if let Some(p) = self.st.parser.as_deref_mut() {
                p.feed(bytes, &mut NoState);
            }
        }
    }
}

/// Runs every directive of the cases file; returns the records.
fn replay(cases: &str, rec: &mut Recorder<'_>) -> Vec<u8> {
    let dir = fixture_dir().join("inputs");
    let mut term: Option<Term> = None;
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
                let t = term.as_mut().expect("init before wantstate");
                if !t.obtained {
                    let parser = t.st.parser.take();
                    t.st = State::new(t.rows, t.cols);
                    t.st.parser = parser;
                    t.st.set_utf8(t.utf8);
                    t.obtained = true;
                }
                t.st.set_selection_callbacks(16);
                t.st.set_bold_highbright(true);
                t.st.reset(true, rec);
                let flags = if w[1] == "-" { "" } else { w[1] };
                rec.want = Want {
                    putglyph: flags.contains('g'),
                    moverect: flags.contains('m'),
                    scrollrect: flags.contains('s'),
                    erase: flags.contains('e'),
                    settermprop: flags.contains('p'),
                    scrollback: flags.contains('b'),
                    fallbacks: flags.contains('f'),
                    movecursor: flags.contains('c'),
                    bell: flags.contains('B'),
                    lineinfo: flags.contains('l'),
                };
            }
            "push" => term.as_mut().expect("init").push(&unhex(w[1]), rec),
            "pushfile" => {
                let data = std::fs::read(dir.join(w[1])).expect("read recording");
                let chunk: usize = w[2].parse().expect("chunk");
                let t = term.as_mut().expect("init");
                for piece in data.chunks(chunk) {
                    t.push(piece, rec);
                }
            }
            "resize" => {
                let t = term.as_mut().expect("init");
                let (rows, cols) = (num(1), num(2));
                if t.obtained {
                    t.st.set_size(rows, cols, rec);
                } else if rows >= 1 && cols >= 1 {
                    t.rows = rows;
                    t.cols = cols;
                }
            }
            "utf8" => {
                let t = term.as_mut().expect("init");
                t.utf8 = w[1] != "0";
                t.st.set_utf8(t.utf8);
            }
            "reset" => term.as_mut().expect("init").st.reset(true, rec),
            "focus" => {
                let st = &term.as_ref().expect("init").st;
                if w[1] == "in" {
                    st.focus_in(rec);
                } else {
                    st.focus_out(rec);
                }
            }
            "?cursor" => {
                let pos = term.as_ref().expect("init").st.get_cursorpos();
                rec.line(&format!("cursor {},{}\n", pos.row, pos.col));
            }
            "?lineinfo" => {
                let row = num(1);
                let info = term.as_ref().expect("init").st.get_lineinfo(row);
                rec.line(&format!(
                    "lineinfo {row} {} {} {}\n",
                    i32::from(info.doublewidth),
                    info.doubleheight,
                    i32::from(info.continuation)
                ));
            }
            "?pen" => {
                let attr = num(1);
                let st = &term.as_ref().expect("init").st;
                let text = match Attr::from_i32(attr).map(|a| st.get_penattr(a)) {
                    Some(Value::Color(c)) => color_text(&c),
                    Some(Value::Bool(v) | Value::Int(v)) => v.to_string(),
                    None => "0".to_owned(),
                };
                rec.line(&format!("pen {attr} {text}\n"));
            }
            "?getpen" => {
                let args = term.as_ref().expect("init").st.getpen();
                let mut s = "getpen".to_owned();
                for (i, &a) in args.iter().enumerate() {
                    s.push(if i > 0 { ',' } else { ' ' });
                    let _ = write!(s, "{}", a & CSI_ARG_MASK);
                    if a & CSI_ARG_FLAG_MORE != 0 {
                        s.push('+');
                    }
                }
                s.push('\n');
                rec.line(&s);
            }
            // Parser-only directives; the state cases do not use them.
            "vt" | "enc" | "encin" | "emitnul" => {}
            other => panic!("bad directive {other}"),
        }
    }
    std::mem::take(&mut rec.out)
}

/// Strips the `#` header block at the top of the golden file.
pub(super) fn golden_body(golden: &[u8]) -> &[u8] {
    let mut rest = golden;
    while rest.starts_with(b"#") {
        let nl = rest
            .iter()
            .position(|&b| b == b'\n')
            .map_or(rest.len(), |i| i + 1);
        rest = &rest[nl..];
    }
    rest
}

#[test]
fn state_golden_matches_c_libvterm() {
    let dir = fixture_dir();
    let cases = std::fs::read_to_string(dir.join("inputs/state.cases")).expect("cases");
    let oracle = Oracle::load(&dir.join("state.oracle"));
    let mut rec = Recorder {
        out: Vec::new(),
        want: Want::default(),
        oracle: &oracle,
        keys_file: std::env::var_os("VTERM_ORACLE_KEYS").map(PathBuf::from),
        missing: 0,
    };
    let actual = replay(&cases, &mut rec);
    assert!(rec.missing == 0, "{} oracle keys missing", rec.missing);

    let golden = std::fs::read(dir.join("state.golden")).expect("golden");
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
            "state.golden differs at body line {}:\n  rust: {got}\n  C:    {want}",
            line + 1
        );
    }
}

#[test]
fn schar_text_matches_nvim_decoding() {
    assert_eq!(schar_text(b"E"), "45");
    assert_eq!(schar_text("e\u{301}".as_bytes()), "65,301");
    assert_eq!(schar_text("\u{1f600}".as_bytes()), "1f600");
    // A stray continuation byte is an illegal one-byte sequence.
    assert_eq!(schar_text(&[0x80]), "ffffffff");
}

/// State callbacks that do nothing: every grapheme is one cell wide and
/// nothing composes, and there is no resize callback.
struct NoopHost;
impl StateCallbacks for NoopHost {
    fn is_composing(&mut self, _prev: u32, _c: u32, _state: &mut i32) -> bool {
        false
    }
    fn cells(&mut self, _grapheme: &[u8]) -> i32 {
        1
    }
}

/// Resize keeps line info for grown rows when the host has no resize
/// callback, on both the primary and the alternate screen. The C side of the
/// same scenario runs in `tests/terminal_state_stability_verify.py`.
#[test]
fn resize_keeps_line_info_for_grown_rows() {
    let mut host = NoopHost;
    let mut st = State::new(4, 20);
    st.reset(true, &mut host);
    st.set_size(32, 20, &mut host);
    assert_eq!(st.get_lineinfo(31), LineInfo::default());

    // A 25-cell line from row 31 wraps into row 32.
    let wrap = |ch: &str| format!("\x1b[31;1H{}", ch.repeat(25));
    st.input_write(wrap("a").as_bytes(), &mut host);
    assert!(st.get_lineinfo(31).continuation);

    // DECVSSM on and off touches the line info of every row.
    st.input_write(b"\x1b[?69h\x1b[?69l", &mut host);

    st.input_write(format!("\x1b[?1049h{}", wrap("b")).as_bytes(), &mut host);
    assert!(st.get_lineinfo(31).continuation);

    st.input_write(b"\x1b[?1049l", &mut host);
    assert!(st.get_lineinfo(31).continuation);
}

/// The captured application outputs, concatenated, and the repeat count
/// from `VTERM_BENCH_N` (default 1000).
fn bench_input() -> (Vec<u8>, usize) {
    let dir = fixture_dir().join("inputs");
    let mut all = Vec::new();
    for name in ["nvim", "vim", "htop", "less"] {
        all.extend(std::fs::read(dir.join(format!("{name}.raw"))).expect("raw input"));
    }
    let n = std::env::var("VTERM_BENCH_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000);
    (all, n)
}

fn report(what: &str, bytes: usize, n: usize, start: std::time::Instant) {
    let secs = start.elapsed().as_secs_f64();
    let total = (bytes * n) as f64;
    eprintln!(
        "{what}: {n} x {bytes} B in {secs:.3} s ({:.1} MiB/s)",
        total / secs.max(1e-9) / (1024.0 * 1024.0)
    );
}

/// Throughput of `State::input_write` on 24x80, fed in 4096-byte chunks.
/// Run with `cargo test --release ... -- --ignored --nocapture state_throughput`.
#[test]
#[ignore = "benchmark"]
fn state_throughput() {
    let (input, n) = bench_input();
    let mut host = NoopHost;
    let mut st = State::new(24, 80);
    st.set_utf8(true);
    st.reset(true, &mut host);
    let start = std::time::Instant::now();
    for _ in 0..n {
        for chunk in input.chunks(4096) {
            std::hint::black_box(st.input_write(std::hint::black_box(chunk), &mut host));
        }
    }
    report("state", input.len(), n, start);
}

/// Parser callbacks that consume each printable run up to the next C0
/// control or DEL, as the state layer would, and ignore everything else.
struct RunText;
impl ParserCallbacks for RunText {
    fn text(&mut self, bytes: &[u8]) -> usize {
        bytes
            .iter()
            .position(|&b| b < 0x20 || b == 0x7f)
            .unwrap_or(bytes.len())
    }
}

/// Throughput of the parser alone (`Parser::feed` with no-op callbacks).
#[test]
#[ignore = "benchmark"]
fn parser_throughput() {
    let (input, n) = bench_input();
    let mut parser = super::parser::Parser::new();
    parser.utf8 = true;
    let start = std::time::Instant::now();
    for _ in 0..n {
        for chunk in input.chunks(4096) {
            parser.feed(std::hint::black_box(chunk), &mut RunText);
        }
    }
    report("parser", input.len(), n, start);
}
