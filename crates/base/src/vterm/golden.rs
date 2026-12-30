//! Replays `tests/fixtures/vendored/vterm/inputs/parser.cases` through the Rust
//! parser and decoders, and compares the callback records byte for byte with
//! `parser.golden`, which was captured from the C libvterm.

use super::encoding::{EncodingInstance, EncodingType, lookup_encoding};
use super::parser::{
    CSI_ARG_FLAG_MORE, CSI_ARG_MASK, CSI_ARG_MISSING, Parser, ParserCallbacks,
    StringFragment,
};
use std::fmt::Write as _;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vendored/vterm")
}

/// Prints callbacks in the line format of upstream `test/unit/fixtures/vterm_test.c`.
#[derive(Default)]
struct Recorder {
    out: Vec<u8>,
}

impl Recorder {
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
}

impl ParserCallbacks for Recorder {
    fn text(&mut self, bytes: &[u8]) -> usize {
        let n = bytes
            .iter()
            .position(|&b| b < 0x20 || b == 0x7f || (0x80..0xa0).contains(&b))
            .unwrap_or(bytes.len());
        let hex: Vec<String> = bytes[..n].iter().map(|b| format!("{b:x}")).collect();
        self.line(&format!("text {}\n", hex.join(",")));
        n
    }

    fn control(&mut self, control: u8) {
        self.line(&format!("control {control:02x}\n"));
    }

    fn escape(&mut self, bytes: &[u8]) {
        self.line("escape ");
        self.out.extend_from_slice(bytes);
        self.line("\n");
    }

    fn csi(&mut self, leader: &[u8], args: &[i64], intermed: &[u8], command: u8) {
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
    }

    fn osc(&mut self, command: i32, frag: StringFragment<'_>) {
        let prefix = if command == -1 {
            "[".to_owned()
        } else {
            format!("[{command};")
        };
        self.fragment("osc", prefix.as_bytes(), frag);
    }

    fn dcs(&mut self, command: &[u8], frag: StringFragment<'_>) {
        let mut prefix = b"[".to_vec();
        prefix.extend_from_slice(command);
        self.fragment("dcs", &prefix, frag);
    }

    fn apc(&mut self, frag: StringFragment<'_>) {
        self.fragment("apc", b"[", frag);
    }

    fn pm(&mut self, frag: StringFragment<'_>) {
        self.fragment("pm", b"[", frag);
    }

    fn sos(&mut self, frag: StringFragment<'_>) {
        self.fragment("sos", b"[", frag);
    }

    fn resize(&mut self, rows: i32, cols: i32) {
        self.line(&format!("resize {rows} {cols}\n"));
    }
}

fn unhex(h: &str) -> Vec<u8> {
    if h == "-" {
        return Vec::new();
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).expect("hex"))
        .collect()
}

/// Runs every directive of the cases file and returns the records.
fn replay(cases: &str) -> Vec<u8> {
    let dir = fixture_dir().join("inputs");
    let mut rec = Recorder::default();
    let mut parser = Parser::new();
    let mut enc: Option<EncodingInstance> = None;
    for line in cases.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        rec.line(&format!("> {line}\n"));
        let w: Vec<&str> = line.split(' ').collect();
        match w[0] {
            "vt" => {
                parser = Parser::new();
                parser.utf8 = w[1] != "0";
            }
            "push" => {
                parser.feed(&unhex(w[1]), &mut rec);
            }
            "pushfile" => {
                let data = std::fs::read(dir.join(w[1])).expect("read recording");
                let chunk: usize = w[2].parse().expect("chunk");
                for piece in data.chunks(chunk) {
                    parser.feed(piece, &mut rec);
                }
            }
            // `vterm_set_size` only forwards the size to the parser callback.
            "resize" => parser.resize(
                w[1].parse().expect("rows"),
                w[2].parse().expect("cols"),
                &mut rec,
            ),
            "emitnul" => parser.emit_nul = w[1] == "1",
            "enc" => {
                let kind = if w[1] == "utf8" {
                    EncodingType::Utf8
                } else {
                    EncodingType::Single94
                };
                enc = lookup_encoding(kind, w[2].as_bytes()[0]).map(EncodingInstance::new);
                if enc.is_none() {
                    rec.line("enc none\n");
                }
            }
            "encin" => {
                let bytes = unhex(w[1]);
                let cplen = w.get(2).map_or(bytes.len(), |n| n.parse().expect("cplen"));
                let mut cp = Vec::new();
                let mut pos = 0;
                enc.as_mut()
                    .expect("encoding")
                    .decode(&mut cp, cplen, &bytes, &mut pos);
                if !cp.is_empty() {
                    let hex: Vec<String> = cp.iter().map(|c| format!("{c:x}")).collect();
                    rec.line(&format!("encout {}\n", hex.join(",")));
                }
                rec.line(&format!("encpos {pos}\n"));
            }
            other => panic!("bad directive {other}"),
        }
    }
    rec.out
}

/// Strips the `#` header block at the top of the golden file.
fn golden_body(golden: &[u8]) -> &[u8] {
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
fn parser_golden_matches_c_libvterm() {
    let dir = fixture_dir();
    let cases = std::fs::read_to_string(dir.join("inputs/parser.cases")).expect("cases");
    let golden = std::fs::read(dir.join("parser.golden")).expect("golden");
    let expected = golden_body(&golden);
    let actual = replay(&cases);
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
            "parser.golden differs at body line {}:\n  rust: {got}\n  C:    {want}",
            line + 1
        );
    }
}

#[test]
fn string_terminators_are_reported() {
    use super::parser::Terminator;

    #[derive(Default)]
    struct Terms(Vec<(bool, Terminator)>);
    impl ParserCallbacks for Terms {
        fn osc(&mut self, _command: i32, frag: StringFragment<'_>) {
            self.0.push((frag.final_, frag.terminator));
        }
    }

    let mut t = Terms::default();
    let mut p = Parser::new();
    p.feed(b"\x1b]0;a\x07\x1b]0;b\x1b\\\x1b]0;c", &mut t);
    p.feed(b"d\x9c", &mut t);
    assert_eq!(
        t.0,
        [
            (true, Terminator::Bel),
            (true, Terminator::St),
            (false, Terminator::St),
            (true, Terminator::St),
        ]
    );
}
