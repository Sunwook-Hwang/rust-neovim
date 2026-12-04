//! Minimal recursive-descent parser for Neovim's declarative Lua data tables
//! (`ex_cmds.lua`, `options.lua`, `eval.lua`, etc.).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaValue {
    Nil,
    Bool(bool),
    Int(i64),
    Str(Vec<u8>),
    Ident(String),
    Call(String, Vec<LuaValue>),
    Table(LuaTable),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LuaTable {
    pub list: Vec<LuaValue>,
    pub map: BTreeMap<String, LuaValue>,
}

impl LuaTable {
    pub fn get(&self, key: &str) -> Option<&LuaValue> {
        self.map.get(key)
    }

    pub fn get_str(&self, key: &str) -> Option<String> {
        match self.map.get(key)? {
            LuaValue::Str(b) => Some(String::from_utf8(b.clone()).expect("utf-8 lua string")),
            other => panic!("expected string for key {key:?}, got {other:?}"),
        }
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.map.get(key)? {
            LuaValue::Bool(b) => Some(*b),
            other => panic!("expected bool for key {key:?}, got {other:?}"),
        }
    }
}

pub struct LuaParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> LuaParser<'a> {
    pub fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
        }
    }

    pub fn new_at(src: &'a str, pos: usize) -> Self {
        Self {
            src: src.as_bytes(),
            pos,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.src.get(self.pos + offset).copied()
    }

    pub fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'-') && self.peek_at(1) == Some(b'-') {
                self.pos += 2;
                if self.try_skip_long_bracket() {
                    continue;
                }
                while let Some(b) = self.peek() {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }

    /// Checks whether the current position starts a Lua long bracket `[=[` and returns
    /// the number of `=` signs if so (without advancing `self.pos`).
    fn long_bracket_level(&self) -> Option<usize> {
        if self.peek() != Some(b'[') {
            return None;
        }
        let mut eq = 0;
        while self.peek_at(1 + eq) == Some(b'=') {
            eq += 1;
        }
        if self.peek_at(1 + eq) == Some(b'[') {
            Some(eq)
        } else {
            None
        }
    }

    fn try_skip_long_bracket(&mut self) -> bool {
        if self.long_bracket_level().is_some() {
            let _ = self.parse_long_string();
            true
        } else {
            false
        }
    }

    fn parse_long_string(&mut self) -> Vec<u8> {
        let eq = self.long_bracket_level().expect("long bracket");
        self.pos += eq + 2; // skip `[=...[`
        // Lua strips a single immediately-following newline.
        if self.peek() == Some(b'\r') && self.peek_at(1) == Some(b'\n') {
            self.pos += 2;
        } else if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
        let start = self.pos;
        while self.pos < self.src.len() {
            if self.src[self.pos] == b']' {
                let mut matched = true;
                for k in 0..eq {
                    if self.src.get(self.pos + 1 + k) != Some(&b'=') {
                        matched = false;
                        break;
                    }
                }
                if matched && self.src.get(self.pos + 1 + eq) == Some(&b']') {
                    let out = self.src[start..self.pos].to_vec();
                    self.pos += eq + 2;
                    return out;
                }
            }
            self.pos += 1;
        }
        panic!("unterminated Lua long string");
    }

    fn parse_quoted_string(&mut self) -> Vec<u8> {
        let quote = self.peek().expect("quote");
        assert!(quote == b'\'' || quote == b'"');
        self.pos += 1;
        let mut out = Vec::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == quote {
                return out;
            }
            if b != b'\\' {
                out.push(b);
                continue;
            }
            let esc = self.peek().expect("escape char");
            self.pos += 1;
            match esc {
                b'a' => out.push(0x07),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0c),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'v' => out.push(0x0b),
                b'\\' | b'\'' | b'"' => out.push(esc),
                b'\n' => out.push(b'\n'),
                b'\r' => {
                    if self.peek() == Some(b'\n') {
                        self.pos += 1;
                    }
                    out.push(b'\n');
                }
                b'z' => {
                    while let Some(ws) = self.peek() {
                        if ws.is_ascii_whitespace() {
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                }
                b'x' => {
                    let hi = self.peek().expect("hex escape");
                    let lo = self.peek_at(1).expect("hex escape");
                    self.pos += 2;
                    let hex = [hi, lo];
                    let s = std::str::from_utf8(&hex).expect("hex utf-8");
                    out.push(u8::from_str_radix(s, 16).expect("hex byte"));
                }
                b'0'..=b'9' => {
                    let mut val = u32::from(esc - b'0');
                    for _ in 0..2 {
                        if let Some(d @ b'0'..=b'9') = self.peek() {
                            val = val * 10 + u32::from(d - b'0');
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    out.push(u8::try_from(val).expect("decimal escape"));
                }
                other => panic!("unsupported Lua escape \\{}", other as char),
            }
        }
        panic!("unterminated Lua string");
    }

    pub fn parse_ident(&mut self) -> String {
        self.skip_ws_and_comments();
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        assert!(self.pos > start, "expected identifier at {}", self.pos);
        std::str::from_utf8(&self.src[start..self.pos])
            .expect("ascii ident")
            .to_owned()
    }

    fn parse_number(&mut self) -> i64 {
        let neg = if self.peek() == Some(b'-') {
            self.pos += 1;
            true
        } else {
            false
        };
        let start = self.pos;
        if self.peek() == Some(b'0') && matches!(self.peek_at(1), Some(b'x' | b'X')) {
            self.pos += 2;
            let hex_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_hexdigit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let s = std::str::from_utf8(&self.src[hex_start..self.pos]).expect("hex");
            let v = i64::from_str_radix(s, 16).expect("hex int");
            return if neg { -v } else { v };
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.src[start..self.pos]).expect("int");
        let v: i64 = s.parse().expect("decimal int");
        if neg { -v } else { v }
    }

    pub fn parse_value(&mut self) -> LuaValue {
        let mut val = self.parse_atom();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b'.') && self.peek_at(1) == Some(b'.') {
                self.pos += 2;
                let rhs = self.parse_atom();
                match (&mut val, rhs) {
                    (LuaValue::Str(lhs), LuaValue::Str(rhs_bytes)) => {
                        lhs.extend_from_slice(&rhs_bytes);
                    }
                    other => panic!("unsupported `..` operands: {other:?}"),
                }
            } else {
                break;
            }
        }
        val
    }

    fn parse_atom(&mut self) -> LuaValue {
        self.skip_ws_and_comments();
        let b = self.peek().expect("unexpected EOF in Lua value");
        if b == b'{' {
            return LuaValue::Table(self.parse_table());
        }
        if b == b'\'' || b == b'"' {
            return LuaValue::Str(self.parse_quoted_string());
        }
        if b == b'[' && self.long_bracket_level().is_some() {
            return LuaValue::Str(self.parse_long_string());
        }
        if b.is_ascii_digit() || (b == b'-' && self.peek_at(1).is_some_and(|c| c.is_ascii_digit()))
        {
            return LuaValue::Int(self.parse_number());
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let mut name = self.parse_ident();
            loop {
                self.skip_ws_and_comments();
                if self.peek() == Some(b'.') && self.peek_at(1) != Some(b'.') {
                    self.pos += 1;
                    name.push('.');
                    name.push_str(&self.parse_ident());
                } else {
                    break;
                }
            }
            self.skip_ws_and_comments();
            if self.peek() == Some(b'(') {
                self.pos += 1;
                let mut args = Vec::new();
                loop {
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b')') {
                        self.pos += 1;
                        break;
                    }
                    args.push(self.parse_value());
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                    } else if self.peek() == Some(b')') {
                        self.pos += 1;
                        break;
                    } else {
                        panic!("expected `,` or `)` in call {name} at {}", self.pos);
                    }
                }
                if name == "table.concat"
                    && args.len() == 1
                    && let LuaValue::Table(tbl) = &args[0]
                {
                    let mut joined = Vec::new();
                    for item in &tbl.list {
                        match item {
                            LuaValue::Str(s) => joined.extend_from_slice(s),
                            other => panic!("table.concat non-string item: {other:?}"),
                        }
                    }
                    return LuaValue::Str(joined);
                }
                return LuaValue::Call(name, args);
            }
            return match name.as_str() {
                "true" => LuaValue::Bool(true),
                "false" => LuaValue::Bool(false),
                "nil" => LuaValue::Nil,
                _ => LuaValue::Ident(name),
            };
        }
        panic!(
            "unexpected byte {:?} at offset {} in Lua source",
            b as char, self.pos
        );
    }

    pub fn parse_table(&mut self) -> LuaTable {
        self.skip_ws_and_comments();
        assert_eq!(self.peek(), Some(b'{'), "expected `{{` at {}", self.pos);
        self.pos += 1;
        let mut table = LuaTable::default();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            // Bracketed key: `['key'] = val`
            if self.peek() == Some(b'[') && self.long_bracket_level().is_none() {
                self.pos += 1;
                let key_val = self.parse_value();
                self.skip_ws_and_comments();
                assert_eq!(self.peek(), Some(b']'), "expected `]` at {}", self.pos);
                self.pos += 1;
                self.skip_ws_and_comments();
                assert_eq!(self.peek(), Some(b'='), "expected `=` at {}", self.pos);
                self.pos += 1;
                let val = self.parse_value();
                let key = match key_val {
                    LuaValue::Str(b) => String::from_utf8(b).expect("utf-8 key"),
                    LuaValue::Int(n) => n.to_string(),
                    other => panic!("unsupported table key {other:?}"),
                };
                table.map.insert(key, val);
            } else {
                // Could be `ident = value` or a positional expression.
                let save = self.pos;
                if self
                    .peek()
                    .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
                {
                    let ident = self.parse_ident();
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b'=') && self.peek_at(1) != Some(b'=') {
                        self.pos += 1;
                        let val = self.parse_value();
                        table.map.insert(ident, val);
                    } else {
                        self.pos = save;
                        let val = self.parse_value();
                        table.list.push(val);
                    }
                } else {
                    let val = self.parse_value();
                    table.list.push(val);
                }
            }
            self.skip_ws_and_comments();
            if matches!(self.peek(), Some(b',' | b';')) {
                self.pos += 1;
            }
        }
        table
    }
}
