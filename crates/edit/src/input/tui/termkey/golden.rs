//! Golden fixture replay and ported `neovim/test/unit/termkey_spec.lua` tests.

use super::{terminfo::SPECIAL_KEYS, *};
use core::ffi::CStr;
use std::{collections::BTreeMap, ffi::CString};

// ---------------------------------------------------------------------------
// Minimal self-contained JSON parser (zero external crate dependencies)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool,
    Int(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    fn as_obj(&self) -> &BTreeMap<String, Json> {
        match self {
            Json::Obj(m) => m,
            other => panic!("expected object, got {other:?}"),
        }
    }
    fn as_arr(&self) -> &[Json] {
        match self {
            Json::Arr(a) => a,
            other => panic!("expected array, got {other:?}"),
        }
    }
    fn as_str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            other => panic!("expected string, got {other:?}"),
        }
    }
    fn as_i64(&self) -> i64 {
        match self {
            Json::Int(i) => *i,
            other => panic!("expected int, got {other:?}"),
        }
    }
    fn get(&self, k: &str) -> Option<&Json> {
        self.as_obj().get(k)
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn parse_val(&mut self) -> Json {
        self.skip_ws();
        match self.b[self.i] {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => Json::Str(self.parse_str()),
            b't' => {
                self.i += 4;
                Json::Bool
            }
            b'f' => {
                self.i += 5;
                Json::Bool
            }
            b'n' => {
                self.i += 4;
                Json::Null
            }
            _ => self.parse_int(),
        }
    }
    fn parse_obj(&mut self) -> Json {
        self.i += 1; // '{'
        let mut map = BTreeMap::new();
        loop {
            self.skip_ws();
            if self.b[self.i] == b'}' {
                self.i += 1;
                break;
            }
            let k = self.parse_str();
            self.skip_ws();
            assert_eq!(self.b[self.i], b':');
            self.i += 1;
            let v = self.parse_val();
            map.insert(k, v);
            self.skip_ws();
            if self.b[self.i] == b',' {
                self.i += 1;
            }
        }
        Json::Obj(map)
    }
    fn parse_arr(&mut self) -> Json {
        self.i += 1; // '['
        let mut arr = Vec::new();
        loop {
            self.skip_ws();
            if self.b[self.i] == b']' {
                self.i += 1;
                break;
            }
            arr.push(self.parse_val());
            self.skip_ws();
            if self.b[self.i] == b',' {
                self.i += 1;
            }
        }
        Json::Arr(arr)
    }
    fn parse_str(&mut self) -> String {
        assert_eq!(self.b[self.i], b'"');
        self.i += 1;
        let mut raw = Vec::new();
        while self.b[self.i] != b'"' {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'\\' {
                let esc = self.b[self.i];
                self.i += 1;
                match esc {
                    b'"' => raw.push(b'"'),
                    b'\\' => raw.push(b'\\'),
                    b'/' => raw.push(b'/'),
                    b'b' => raw.push(0x08),
                    b'f' => raw.push(0x0c),
                    b'n' => raw.push(b'\n'),
                    b'r' => raw.push(b'\r'),
                    b't' => raw.push(b'\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap();
                        let cp = u32::from_str_radix(hex, 16).unwrap();
                        self.i += 4;
                        let mut ubuf = [0u8; 4];
                        let s = char::from_u32(cp).unwrap().encode_utf8(&mut ubuf);
                        raw.extend_from_slice(s.as_bytes());
                    }
                    other => panic!("unknown escape \\{}", other as char),
                }
            } else {
                raw.push(c);
            }
        }
        self.i += 1;
        String::from_utf8(raw).unwrap()
    }
    fn parse_int(&mut self) -> Json {
        let start = self.i;
        if self.b[self.i] == b'-' {
            self.i += 1;
        }
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).unwrap();
        Json::Int(s.parse().unwrap())
    }
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn key_zero() -> Key {
    Key {
        kind: 0,
        code: 0,
        modifiers: 0,
        event: 0,
        utf8: [0; 7],
    }
}

fn cstr_bytes(buf: &[u8]) -> &[u8] {
    let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..n]
}

/// The slot of the capability `name`, such as `key_btab`, `key_shome` or `key_f12`.
fn key_string<'k, 'a>(keys: &'k mut KeyStrings<'a>, name: &str) -> &'k mut Option<&'a CStr> {
    const NAMES: [&str; SPECIAL_KEYS] = [
        "backspace",
        "beg",
        "btab",
        "clear",
        "dc",
        "end",
        "find",
        "home",
        "ic",
        "npage",
        "ppage",
        "select",
        "suspend",
        "undo",
        "left",
        "right",
    ];
    let name = name.strip_prefix("key_").unwrap();
    let index = |name: &str| NAMES.iter().position(|&known| known == name);
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return &mut keys.function[number - 1];
    }
    match (index(name), name.strip_prefix('s').and_then(index)) {
        (Some(key), _) => &mut keys.special[key][0],
        (_, Some(key)) => &mut keys.special[key][1],
        _ => panic!("no key {name}"),
    }
}

#[test]
fn golden_matches_fixture() {
    let fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/vendored/termkey/golden.json");
    let raw = std::fs::read_to_string(&fixture_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", fixture_path.display()));
    let root = Parser {
        b: raw.as_bytes(),
        i: 0,
    }
    .parse_val();

    // 1. Replay all streaming cases
    for case in root.get("cases").unwrap().as_arr() {
        let name = case.get("name").unwrap().as_str();
        let flags = case.get("flags").unwrap().as_i64() as i32;
        let has_ti_caps = case.get("ti_caps").is_some();
        let init_flags = if has_ti_caps {
            flags | FLAG_NOSTART
        } else {
            flags
        };
        let mut tk = TermKey::new_abstract(init_flags);
        if let Some(bs) = case.get("bufsize") {
            assert!(tk.set_buffer_size(bs.as_i64() as usize));
        }
        if (init_flags & FLAG_NOSTART) != 0 {
            let caps = case.get("ti_caps").map_or(&[][..], |caps| caps.as_arr());
            let caps: Vec<(&str, CString)> = caps
                .iter()
                .map(|cap| {
                    let seq = from_hex(cap.get("seq_hex").unwrap().as_str());
                    (
                        cap.get("name").unwrap().as_str(),
                        CString::new(seq).unwrap(),
                    )
                })
                .collect();
            let mut keys = KeyStrings::NONE;
            for (cap_name, seq) in &caps {
                *key_string(&mut keys, cap_name) = Some(seq);
            }
            assert!(tk.start(&keys));
        }
        if let Some(cf) = case.get("canonflags") {
            tk.set_canonflags(cf.as_i64() as i32);
        }

        for (step_idx, step) in case.get("steps").unwrap().as_arr().iter().enumerate() {
            let op = step.get("op").unwrap().as_str();
            match op {
                "push" => {
                    let bytes = from_hex(step.get("bytes_hex").unwrap().as_str());
                    let pushed = tk.push_bytes(&bytes);
                    assert_eq!(
                        pushed,
                        step.get("pushed").unwrap().as_i64() as usize,
                        "{name}[{step_idx}] push count"
                    );
                    assert_eq!(
                        tk.get_buffer_remaining(),
                        step.get("remaining").unwrap().as_i64() as usize,
                        "{name}[{step_idx}] push remaining"
                    );
                }
                "getkey" | "force" => {
                    let mut key = key_zero();
                    let res = if op == "force" {
                        tk.getkey_force(&mut key)
                    } else {
                        tk.getkey(&mut key)
                    };
                    let exp_res = step.get("res").unwrap().as_i64() as i32;
                    assert_eq!(res, exp_res, "{name}[{step_idx}] {op} res");
                    assert_eq!(
                        tk.get_buffer_remaining(),
                        step.get("remaining").unwrap().as_i64() as usize,
                        "{name}[{step_idx}] {op} remaining"
                    );
                    if res != RES_KEY {
                        continue;
                    }
                    assert_eq!(
                        key.kind,
                        step.get("kind").unwrap().as_i64() as i32,
                        "{name}[{step_idx}] kind"
                    );
                    assert_eq!(
                        key.code,
                        step.get("code").unwrap().as_i64() as i32,
                        "{name}[{step_idx}] code"
                    );
                    assert_eq!(
                        key.modifiers,
                        step.get("modifiers").unwrap().as_i64() as i32,
                        "{name}[{step_idx}] modifiers"
                    );
                    assert_eq!(
                        key.event,
                        step.get("event").unwrap().as_i64() as i32,
                        "{name}[{step_idx}] event"
                    );
                    assert_eq!(
                        to_hex(cstr_bytes(&key.utf8)),
                        step.get("utf8_hex").unwrap().as_str(),
                        "{name}[{step_idx}] utf8"
                    );

                    // strfkey VIM_FORMAT (12)
                    let mut fbuf = [0u8; 64];
                    let mut kcopy = Key {
                        kind: key.kind,
                        code: key.code,
                        modifiers: key.modifiers,
                        event: key.event,
                        utf8: key.utf8,
                    };
                    let flen =
                        tk.strfkey(&mut fbuf, &mut kcopy, FORMAT_ALTISMETA | FORMAT_WRAPBRACKET);
                    assert_eq!(
                        flen,
                        step.get("strfkey_vim_len").unwrap().as_i64() as usize,
                        "{name}[{step_idx}] strfkey_vim_len"
                    );
                    assert_eq!(
                        std::str::from_utf8(cstr_bytes(&fbuf)).unwrap(),
                        step.get("strfkey_vim").unwrap().as_str(),
                        "{name}[{step_idx}] strfkey_vim"
                    );

                    if let Some(m) = step.get("mouse") {
                        let ev = tk.interpret_mouse(&key).expect("mouse");
                        assert_eq!(m.get("res").unwrap().as_i64(), 1);
                        assert_eq!(
                            ev.event as i32,
                            m.get("event").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mouse.event"
                        );
                        assert_eq!(
                            ev.button,
                            m.get("button").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mouse.button"
                        );
                        assert_eq!(
                            ev.row,
                            m.get("row").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mouse.row"
                        );
                        assert_eq!(
                            ev.col,
                            m.get("col").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mouse.col"
                        );
                    }
                    if let Some(p) = step.get("position") {
                        let (row, col) = tk.interpret_position(&key).expect("position");
                        assert_eq!(p.get("res").unwrap().as_i64(), 1);
                        assert_eq!(
                            row,
                            p.get("row").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] pos.row"
                        );
                        assert_eq!(
                            col,
                            p.get("col").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] pos.col"
                        );
                    }
                    if let Some(mr) = step.get("modereport") {
                        let (init, mode, val) = tk.interpret_modereport(&key).expect("modereport");
                        assert_eq!(mr.get("res").unwrap().as_i64(), 1);
                        assert_eq!(
                            init,
                            mr.get("initial").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mr.init"
                        );
                        assert_eq!(
                            mode,
                            mr.get("mode").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mr.mode"
                        );
                        assert_eq!(
                            val,
                            mr.get("value").unwrap().as_i64() as i32,
                            "{name}[{step_idx}] mr.val"
                        );
                    }
                    if let Some(st) = step.get("string") {
                        let got = tk.interpret_string(&key).expect("string");
                        assert_eq!(st.get("res").unwrap().as_i64(), 1);
                        assert_eq!(
                            to_hex(got),
                            st.get("value_hex").unwrap().as_str(),
                            "{name}[{step_idx}] string"
                        );
                    }
                    if let Some(cs) = step.get("csi") {
                        let (params, cmd) = tk.interpret_csi(&key).expect("csi");
                        assert_eq!(cs.get("res").unwrap().as_i64(), 1);
                        assert_eq!(
                            cmd,
                            cs.get("cmd").unwrap().as_i64() as u32,
                            "{name}[{step_idx}] csi.cmd"
                        );
                        let exp_params = cs.get("params").unwrap().as_arr();
                        assert_eq!(
                            params.len(),
                            exp_params.len(),
                            "{name}[{step_idx}] csi.nparams"
                        );
                        for (pi, (got_p, exp_p)) in params.iter().zip(exp_params.iter()).enumerate()
                        {
                            let (val, subs) = got_p.interpret(8);
                            assert_eq!(
                                val,
                                exp_p.get("val").unwrap().as_i64() as i32,
                                "{name}[{step_idx}] csi.p[{pi}]"
                            );
                            let exp_subs: Vec<i32> = exp_p
                                .get("subparams")
                                .unwrap()
                                .as_arr()
                                .iter()
                                .map(|x| x.as_i64() as i32)
                                .collect();
                            assert_eq!(
                                subs.as_slice(),
                                exp_subs.as_slice(),
                                "{name}[{step_idx}] csi.p[{pi}].subs"
                            );
                        }
                    }
                }
                other => panic!("unknown op {other}"),
            }
        }
    }

    // 2. Replay strfkey format matrix
    let tk = TermKey::new_abstract(0);
    for (idx, item) in root.get("strfkey").unwrap().as_arr().iter().enumerate() {
        let mut key = Key {
            kind: item.get("kind").unwrap().as_i64() as i32,
            code: item.get("code").unwrap().as_i64() as i32,
            modifiers: item.get("modifiers").unwrap().as_i64() as i32,
            event: EVENT_PRESS,
            utf8: [0; 7],
        };
        let fmt = item.get("format").unwrap().as_i64() as i32;
        let bufsz = item.get("bufsize").unwrap().as_i64() as usize;
        let mut buf = vec![0u8; bufsz];
        let len = tk.strfkey(&mut buf, &mut key, fmt);
        assert_eq!(
            len,
            item.get("len").unwrap().as_i64() as usize,
            "strfkey[{idx}] len"
        );
        assert_eq!(
            std::str::from_utf8(cstr_bytes(&buf)).unwrap(),
            item.get("out").unwrap().as_str(),
            "strfkey[{idx}] out"
        );
    }
}

#[test]
fn termkey_spec_base_buffer_keyname_and_terminfo() {
    // 01base
    let mut tk = TermKey::new_abstract(0);
    assert_eq!(tk.get_buffer_size(), 256);
    assert!(tk.is_started);
    tk.stop();
    assert!(!tk.is_started);
    tk.start(&KeyStrings::NONE);
    assert!(tk.is_started);

    // 06buffer resize preserving pending bytes
    assert_eq!(tk.get_buffer_remaining(), 256);
    assert_eq!(tk.push_bytes(b"h"), 1);
    assert_eq!(tk.get_buffer_remaining(), 255);
    assert!(tk.set_buffer_size(512));
    assert_eq!(tk.get_buffer_remaining(), 511);
    assert_eq!(tk.get_buffer_size(), 512);
    let mut key = key_zero();
    assert_eq!(tk.getkey(&mut key), RES_KEY);
    assert_eq!(key.code, i32::from(b'h'));

    // 10keyname
    assert_eq!(tk.lookup_keyname("SomeUnknownKey"), None);
    assert_eq!(tk.lookup_keyname("Space"), Some((KeySym::Space as i32, "")));
    assert_eq!(tk.lookup_keyname("Up"), Some((KeySym::Up as i32, "")));
    assert_eq!(
        tk.lookup_keyname("DownMore"),
        Some((KeySym::Down as i32, "More"))
    );
    assert_eq!(tk.get_keyname(KeySym::Space as i32), "Space");

    // Terminfo trie matching & partial AGAIN
    let mut tk_ti = TermKey::new_abstract(FLAG_NOSTART);
    tk_ti.ti.load_sequences(&[
        (b"\x1b[3~", KeyInfo::sym(KeySym::Delete)),
        (b"\x1bOP", KeyInfo::func(1)),
        (b"\x7f", KeyInfo::sym(KeySym::Backspace)),
    ]);
    tk_ti.is_started = true;
    tk_ti.push_bytes(b"\x7f");
    assert_eq!(tk_ti.getkey(&mut key), RES_KEY);
    assert_eq!(key.kind, KeyKind::Keysym as i32);
    assert_eq!(key.code, KeySym::Backspace as i32);
}

#[test]
fn csi_u_empty_params_does_not_stall_input() {
    // Regression: `ESC [ u` and 8-bit `0x9b u` have empty CSI params.
    // Returning RES_ERROR would stall controller::getkeys without consuming bytes.
    // Must treat as unknown CSI (RES_NONE -> unknown CSI consumed) so subsequent 'a' is decoded.
    for seq in [&b"\x1b[ua"[..], &b"\x9bua"[..]] {
        let mut tk = TermKey::new_abstract(FLAG_UTF8);
        assert_eq!(tk.push_bytes(seq), seq.len());

        let mut saw_a = false;
        for _ in 0..8 {
            let mut key = key_zero();
            let res = tk.getkey(&mut key);
            assert_ne!(res, RES_ERROR, "must never return RES_ERROR for {seq:?}");
            if res == RES_NONE {
                break;
            }
            if res == RES_KEY && key.kind == KeyKind::Unicode as i32 && key.code == i32::from(b'a')
            {
                saw_a = true;
                break;
            }
        }
        assert!(saw_a, "expected 'a' after empty-param CSI u in {seq:?}");
    }
}

#[test]
fn csi_modifier_i32_min_wrapping_no_panic() {
    // Regression: modifier parameter 2147483648 wraps to i32::MIN; `arg - 1` must not overflow-panic
    // in any of the three CSI handler forms (SS3/letter `A`, csifunc `~`, CSI-u `u`).
    for seq in [
        &b"\x1b[1;2147483648A"[..],
        &b"\x1b[3;2147483648~"[..],
        &b"\x1b[97;2147483648u"[..],
    ] {
        let mut tk = TermKey::new_abstract(FLAG_UTF8);
        assert_eq!(tk.push_bytes(seq), seq.len());
        let mut key = key_zero();
        let res = tk.getkey(&mut key);
        assert_eq!(res, RES_KEY, "expected RES_KEY for {seq:?}");
        assert_eq!(
            key.modifiers,
            i32::MAX,
            "i32::MIN.wrapping_sub(1) == i32::MAX"
        );
    }
}

#[test]
fn negative_codepoint_csi_u_matches_c_single_byte() {
    // `ESC [ ; u` passes missing arg0 (-1) into emit_codepoint(-1).
    // C's utf_char2bytes checks `c < 0x80` signed -> writes 1 byte (0xff) + NUL.
    let mut tk = TermKey::new_abstract(FLAG_UTF8);
    tk.push_bytes(b"\x1b[;u");
    let mut key = key_zero();
    assert_eq!(tk.getkey(&mut key), RES_KEY);
    assert_eq!(key.kind, KeyKind::Unicode as i32);
    assert_eq!(key.code, -1);
    assert_eq!(key.utf8[0], 0xff);
    assert_eq!(key.utf8[1], 0);
}

#[test]
fn buffer_growth_shrink_half_slide_and_hightide() {
    let mut tk = TermKey::new_abstract(FLAG_UTF8);
    assert_eq!(tk.get_buffer_size(), 256);

    // Grow buffer and verify pending bytes survive.
    assert_eq!(tk.push_bytes(b"abc"), 3);
    assert!(tk.set_buffer_size(512));
    assert_eq!(tk.get_buffer_size(), 512);
    assert_eq!(tk.get_buffer_remaining(), 509);

    // Shrinking below current buffered byte count must fail and preserve state.
    assert!(!tk.set_buffer_size(2));
    assert_eq!(tk.get_buffer_size(), 512);

    // Shrinking to >= buffcount succeeds and preserves bytes.
    assert!(tk.set_buffer_size(16));
    assert_eq!(tk.get_buffer_size(), 16);
    assert_eq!(tk.get_buffer_remaining(), 13);

    // Consume 'a', 'b', 'c' and push enough bytes to cross half-buffer slide (buffstart > 8)
    // and exercise hightide advancement on subsequent getkey calls.
    let mut key = key_zero();
    for &ch in b"abc" {
        assert_eq!(tk.getkey(&mut key), RES_KEY);
        assert_eq!(key.code, i32::from(ch));
    }
    // Now hightide is 1 (for 'c'); push 10 bytes and read them all across the half-buffer boundary.
    assert_eq!(tk.push_bytes(b"0123456789"), 10);
    for &ch in b"0123456789" {
        assert_eq!(tk.getkey(&mut key), RES_KEY);
        assert_eq!(key.code, i32::from(ch));
    }
    assert_eq!(tk.getkey(&mut key), RES_NONE);
    assert_eq!(tk.buffcount, 0);
    assert_eq!(tk.hightide, 0);
    // Verify half-buffer slide kept buffstart <= buffsize / 2.
    assert!(tk.buffstart <= tk.buffsize / 2);
}

/// Neovim ff75740e3d (#41770): an ESC byte before a kitty repeat/release event is a plain
/// `<Esc>` press, not the Alt modifier of that event (whose modifiers are in its own sequence).
#[test]
fn esc_before_kitty_repeat_or_release_is_a_plain_esc() {
    for (seq, event) in [
        (&b"\x1b\x1b[97;1:2u"[..], EVENT_REPEAT),
        (&b"\x1b\x1b[97;1:3u"[..], EVENT_RELEASE),
    ] {
        let mut tk = TermKey::new_abstract(0);
        tk.push_bytes(seq);
        let mut key = key_zero();
        assert_eq!(tk.getkey(&mut key), RES_KEY);
        assert_eq!(key.code, KeySym::Escape as i32, "{seq:?}");
        assert_eq!(key.modifiers & MOD_ALT, 0, "{seq:?}");
        assert_eq!(key.event, EVENT_PRESS, "{seq:?}");
        assert_eq!(tk.getkey(&mut key), RES_KEY);
        assert_eq!(key.code, i32::from(b'a'), "{seq:?}");
        assert_eq!(key.event, event, "{seq:?}");
        assert_eq!(key.modifiers & MOD_ALT, 0, "{seq:?}");
    }
    // A press event after ESC still takes ESC as Alt.
    let mut tk = TermKey::new_abstract(0);
    tk.push_bytes(b"\x1b\x1b[97;1:1u");
    let mut key = key_zero();
    assert_eq!(tk.getkey(&mut key), RES_KEY);
    assert_eq!(key.code, i32::from(b'a'));
    assert_ne!(key.modifiers & MOD_ALT, 0);
}
