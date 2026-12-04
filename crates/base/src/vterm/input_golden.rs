//! Replays `tests/fixtures/vendored/vterm/inputs/input.cases` through the Rust
//! keyboard and mouse encoders (`keyboard.rs`, `mouse.rs`) and compares every
//! output/property record byte for byte with `input.golden` (captured from C).

use super::state::{Prop, PropValue, State, StateCallbacks};
use std::fmt::Write as _;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vendored/vterm")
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

struct InputSink {
    out: String,
    want_settermprop: bool,
}

impl InputSink {
    fn new() -> Self {
        Self {
            out: String::new(),
            want_settermprop: false,
        }
    }
}

impl StateCallbacks for InputSink {
    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        if self.want_settermprop {
            let _ = write!(self.out, "settermprop {} ", prop as i32);
            match *val {
                PropValue::Bool(b) => {
                    let _ = writeln!(self.out, "{}", if b { "true" } else { "false" });
                }
                PropValue::Int(n) => {
                    let _ = writeln!(self.out, "{n}");
                }
                PropValue::Str(f) => {
                    let _ = writeln!(
                        self.out,
                        "{}\"{}\"{}",
                        if f.initial { "[" } else { "" },
                        String::from_utf8_lossy(f.bytes),
                        if f.final_ { "]" } else { "" }
                    );
                }
            }
        }
        true
    }

    fn output(&mut self, bytes: &[u8]) {
        self.out.push_str("output ");
        for (i, b) in bytes.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            let _ = write!(self.out, "{b:x}");
        }
        self.out.push('\n');
    }

    fn is_composing(&mut self, _prev: u32, _c: u32, _state: &mut i32) -> bool {
        false
    }

    fn cells(&mut self, _grapheme: &[u8]) -> i32 {
        1
    }
}

fn replay_input(cases: &str) -> String {
    let mut sink = InputSink::new();
    let mut state: Option<State> = None;

    for raw in cases.lines() {
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let _ = writeln!(sink.out, "> {raw}");
        let w: Vec<&str> = raw.split(' ').collect();
        match w[0] {
            "init" => {
                let rows: i32 = w[1].parse().expect("rows");
                let cols: i32 = w[2].parse().expect("cols");
                let mut st = State::new(rows, cols);
                st.set_utf8(true);
                state = Some(st);
            }
            "wantstate" => {
                let flags = if w[1] == "-" { "" } else { w[1] };
                let st = state.as_mut().expect("state");
                st.bold_is_highbright = true;
                st.reset(true, &mut sink);
                sink.want_settermprop = flags.contains('p');
            }
            "reset" => {
                state.as_mut().expect("state").reset(true, &mut sink);
            }
            "push" => {
                let bytes = unhex(w[1]);
                state
                    .as_mut()
                    .expect("state")
                    .input_write(&bytes, &mut sink);
            }
            "utf8" => {
                state.as_mut().expect("state").set_utf8(w[1] == "1");
            }
            "focus" => {
                let st = state.as_mut().expect("state");
                if w[1] == "in" {
                    st.focus_in(&mut sink);
                } else {
                    st.focus_out(&mut sink);
                }
            }
            "inchar" => {
                let cp = u32::from_str_radix(w[1], 16).expect("hex cp");
                let mods: u32 = w.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                state
                    .as_ref()
                    .expect("state")
                    .keyboard_unichar(cp, mods, &mut sink);
            }
            "inkey" => {
                let key: u32 = w[1].parse().expect("key");
                let mods: u32 = w.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                state
                    .as_ref()
                    .expect("state")
                    .keyboard_key(key, mods, &mut sink);
            }
            "startpaste" => {
                state
                    .as_ref()
                    .expect("state")
                    .keyboard_start_paste(&mut sink);
            }
            "endpaste" => {
                state.as_ref().expect("state").keyboard_end_paste(&mut sink);
            }
            "mousemove" => {
                let row: i32 = w[1].parse().expect("row");
                let col: i32 = w[2].parse().expect("col");
                let mods: u32 = w.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
                state
                    .as_mut()
                    .expect("state")
                    .mouse_move(row, col, mods, &mut sink);
            }
            "mousebtn" => {
                let pressed = matches!(w[1], "d" | "D");
                let button: i32 = w[2].parse().expect("button");
                let mods: u32 = w.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
                state
                    .as_mut()
                    .expect("state")
                    .mouse_button(button, pressed, mods, &mut sink);
            }
            other => panic!("unknown input directive: {other}"),
        }
    }
    sink.out
}

#[test]
fn input_golden_matches_c_libvterm() {
    let dir = fixture_dir();
    let cases = std::fs::read_to_string(dir.join("inputs/input.cases")).expect("read input.cases");
    let expected_raw =
        std::fs::read_to_string(dir.join("input.golden")).expect("read input.golden");
    let expected: String = expected_raw
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect();
    let actual = replay_input(&cases);

    if actual != expected {
        let mut exp_lines = expected.lines();
        let mut act_lines = actual.lines();
        let mut lineno = 1usize;
        loop {
            match (exp_lines.next(), act_lines.next()) {
                (Some(e), Some(a)) if e == a => lineno += 1,
                (e, a) => panic!(
                    "input.golden mismatch at line {lineno}:\n  expected: {e:?}\n  actual:   {a:?}"
                ),
            }
        }
    }
}

/// Throughput of `State::{keyboard_unichar, keyboard_key, mouse_move}` with SGR drag
/// and kitty `disambiguate` enabled, hashing every emitted byte to verify work parity.
/// Run with `VTERM_BENCH_N=500000 CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=256 cargo test --release --offline --locked -p reovim-core --lib input_throughput -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn input_throughput() {
    struct BenchCb {
        hash: u64,
        bytes: u64,
    }
    impl StateCallbacks for BenchCb {
        fn output(&mut self, bytes: &[u8]) {
            let mut h = self.hash;
            for &b in bytes {
                h = h.wrapping_mul(131).wrapping_add(u64::from(b));
            }
            self.hash = h;
            self.bytes += bytes.len() as u64;
        }
        fn is_composing(&mut self, _prev: u32, _c: u32, _state: &mut i32) -> bool {
            false
        }
        fn cells(&mut self, _grapheme: &[u8]) -> i32 {
            1
        }
    }

    let n: u32 = std::env::var("VTERM_BENCH_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500_000);

    let mut st = State::new(25, 80);
    let mut cb = BenchCb { hash: 0, bytes: 0 };
    st.reset(true, &mut cb);
    st.input_write(b"\x1b[?1002;1006h\x1b[>1u", &mut cb);
    st.mouse_button(1, true, 0, &mut cb);
    cb.hash = 0;
    cb.bytes = 0;

    let start = std::time::Instant::now();
    for i in 0..n {
        let m = i & 7;
        st.keyboard_unichar(0x61 + (i % 26), m, &mut cb);
        st.keyboard_key(5 + (i & 3), m, &mut cb);
        st.mouse_move((i % 25) as i32, (i % 80) as i32, m, &mut cb);
    }
    let elapsed = start.elapsed();
    let bytes = std::hint::black_box(cb.bytes);
    let hash = std::hint::black_box(cb.hash);
    eprintln!(
        "input: {n} x 3 ops in {:.2} ms ({:.1} ns/op, bytes={bytes}, hash={hash})",
        elapsed.as_secs_f64() * 1e3,
        elapsed.as_secs_f64() * 1e9 / (f64::from(n) * 3.0).max(1.0),
    );
}
