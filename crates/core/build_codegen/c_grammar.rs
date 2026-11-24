//! Pure-Rust port of Neovim's `src/gen/c_grammar.lua`.
//!
//! Parses C API headers/sources (`api/*.h`, `api/*.c`, `api/ui_events.in.h`,
//! `api/keysets_defs.h`) for function prototypes (`Proto`) and `typedef struct { ... } Dict(name);`
//! keyset definitions (`Keyset`), plus `typed_container` / `real_type` helpers.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proto {
    pub name: String,
    pub return_type: String,
    pub parameters: Vec<(String, String)>,
    pub is_static: bool,
    pub is_inline: bool,
    pub since: Option<i64>,
    pub deprecated_since: Option<i64>,
    pub fast: bool,
    pub ret_alloc: bool,
    pub noexport: bool,
    pub remote_only: bool,
    pub lua_only: bool,
    pub textlock_allow_cmdwin: bool,
    pub textlock: bool,
    pub remote_impl: bool,
    pub compositor_impl: bool,
    pub client_impl: bool,
    pub client_ignore: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysetField {
    pub ty: String,
    pub name: String,
    pub dict_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyset {
    pub keyset_name: String,
    pub fields: Vec<KeysetField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CItem {
    Proto(Proto),
    Keyset(Keyset),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedContainer {
    Union(Vec<String>),
    Enum(Vec<String>),
    Tuple(Vec<String>),
    ArrayOf(String, Option<String>),
    DictOf(String),
    LuaRefOf(Vec<(String, String)>, Option<String>),
    Dict(String),
    DictAs(String),
    Set(String),
    PMap(String),
}

/// Exact port of `gen_api_dispatch.lua`'s `real_type(type, exported)`.
pub fn real_type(ty: &str, exported: bool) -> String {
    if let Some(container) = parse_typed_container(ty) {
        return match container {
            TypedContainer::Union(_) => "Object".to_owned(),
            TypedContainer::Tuple(_) => "Array".to_owned(),
            TypedContainer::ArrayOf(elem, count) => {
                if exported {
                    let elem_rt = real_type(&elem, true);
                    if let Some(n) = count {
                        format!("ArrayOf({elem_rt}, {n})")
                    } else {
                        format!("ArrayOf({elem_rt})")
                    }
                } else {
                    "Array".to_owned()
                }
            }
            TypedContainer::DictOf(_) | TypedContainer::DictAs(_) => "Dict".to_owned(),
            TypedContainer::LuaRefOf(_, _) => "LuaRef".to_owned(),
            TypedContainer::Enum(_) => "String".to_owned(),
            TypedContainer::Dict(name) => {
                if exported {
                    "Dict".to_owned()
                } else {
                    format!("KeyDict_{name}")
                }
            }
            TypedContainer::Set(_) | TypedContainer::PMap(_) => ty.trim().to_owned(),
        };
    }
    ty.trim().to_owned()
}

pub fn parse_typed_container(ty: &str) -> Option<TypedContainer> {
    let mut p = CParser::new(ty);
    p.skip_fill();
    p.parse_typed_container()
}

pub fn parse_c_file(src: &str) -> Vec<CItem> {
    let mut p = CParser::new(src);
    p.parse_all()
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// Normalizes whitespace in a captured C type string to match `gen_declarations.lua`'s
/// `process_decl` (single spaces, no spaces inside parens, `, ` after commas).
fn normalize_ctype(raw: &str) -> String {
    let mut no_comments = String::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            no_comments.push(' ');
        } else if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'/' {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            no_comments.push(' ');
        } else if b[i] == b'#' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            no_comments.push(' ');
        } else {
            no_comments.push(b[i] as char);
            i += 1;
        }
    }
    let collapsed = no_comments.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(collapsed.len());
    let cb = collapsed.as_bytes();
    let mut j = 0;
    while j < cb.len() {
        match cb[j] {
            b' ' if cb.get(j + 1) == Some(&b'(') || cb.get(j + 1) == Some(&b',') => {
                j += 1;
            }
            b'(' => {
                out.push('(');
                j += 1;
                if cb.get(j) == Some(&b' ') {
                    j += 1;
                }
            }
            b',' => {
                out.push(',');
                out.push(' ');
                j += 1;
                if cb.get(j) == Some(&b' ') {
                    j += 1;
                }
            }
            c => {
                out.push(c as char);
                j += 1;
            }
        }
    }
    out.trim().to_owned()
}

struct CParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> CParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn peek_at(&self, off: usize) -> Option<u8> {
        self.src.get(self.pos + off).copied()
    }

    fn starts_with(&self, s: &[u8]) -> bool {
        self.src.get(self.pos..self.pos + s.len()) == Some(s)
    }

    fn starts_with_word(&self, s: &[u8]) -> bool {
        self.starts_with(s)
            && !self
                .src
                .get(self.pos + s.len())
                .copied()
                .is_some_and(is_ident_cont)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn skip_fill(&mut self) {
        loop {
            let start = self.pos;
            self.skip_ws();
            if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'*') {
                self.pos += 2;
                while self.pos + 1 < self.src.len()
                    && !(self.src[self.pos] == b'*' && self.src[self.pos + 1] == b'/')
                {
                    self.pos += 1;
                }
                self.pos = (self.pos + 2).min(self.src.len());
            } else if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'/') {
                self.pos += 2;
                while let Some(b) = self.peek() {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
            } else if self.peek() == Some(b'#') {
                self.pos += 1;
                while let Some(b) = self.peek() {
                    if b == b'\\' && self.peek_at(1) == Some(b'\n') {
                        self.pos += 2;
                        continue;
                    }
                    if b == b'\\'
                        && self.peek_at(1) == Some(b'\r')
                        && self.peek_at(2) == Some(b'\n')
                    {
                        self.pos += 3;
                        continue;
                    }
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
            }
            if self.pos == start {
                break;
            }
        }
    }

    fn skip_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        let start = self.pos;
        self.pos += 1;
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'\\' {
                if self.pos < self.src.len() {
                    self.pos += 1;
                }
            } else if b == b'"' {
                return Some(
                    std::str::from_utf8(&self.src[start..self.pos])
                        .expect("utf8")
                        .to_owned(),
                );
            }
        }
        None
    }

    fn skip_char(&mut self) -> bool {
        if self.peek() != Some(b'\'') {
            return false;
        }
        self.pos += 1;
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'\\' {
                if self.pos < self.src.len() {
                    self.pos += 1;
                }
            } else if b == b'\'' {
                return true;
            }
        }
        false
    }

    fn skip_braces(&mut self) -> bool {
        if self.peek() != Some(b'{') {
            return false;
        }
        let mut depth = 0usize;
        while self.pos < self.src.len() {
            match self.src[self.pos] {
                b'{' => {
                    depth += 1;
                    self.pos += 1;
                }
                b'}' => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return true;
                    }
                }
                b'"' => {
                    let _ = self.skip_string();
                }
                b'\'' => {
                    let _ = self.skip_char();
                }
                b'/' if self.peek_at(1) == Some(b'*') => {
                    self.pos += 2;
                    while self.pos + 1 < self.src.len()
                        && !(self.src[self.pos] == b'*' && self.src[self.pos + 1] == b'/')
                    {
                        self.pos += 1;
                    }
                    self.pos = (self.pos + 2).min(self.src.len());
                }
                b'/' if self.peek_at(1) == Some(b'/') => {
                    self.pos += 2;
                    while let Some(b) = self.peek() {
                        self.pos += 1;
                        if b == b'\n' {
                            break;
                        }
                    }
                }
                b'#' => {
                    self.pos += 1;
                    while let Some(b) = self.peek() {
                        self.pos += 1;
                        if b == b'\n' {
                            break;
                        }
                    }
                }
                _ => self.pos += 1,
            }
        }
        false
    }

    fn parse_ident(&mut self) -> Option<String> {
        let start = self.pos;
        if !self.peek().is_some_and(is_ident_start) {
            return None;
        }
        self.pos += 1;
        while self.peek().is_some_and(is_ident_cont) {
            self.pos += 1;
        }
        Some(
            std::str::from_utf8(&self.src[start..self.pos])
                .expect("utf8")
                .to_owned(),
        )
    }

    fn eat_word(&mut self, w: &[u8]) -> bool {
        let save = self.pos;
        self.skip_fill();
        if self.starts_with_word(w) {
            self.pos += w.len();
            self.skip_fill();
            true
        } else {
            self.pos = save;
            false
        }
    }

    fn eat_char(&mut self, ch: u8) -> bool {
        let save = self.pos;
        self.skip_fill();
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            self.pos = save;
            false
        }
    }

    fn skip_opt_ptr(&mut self) {
        loop {
            let save = self.pos;
            self.skip_fill();
            if self.peek() == Some(b'*') {
                self.pos += 1;
                let _ = self.eat_word(b"restrict")
                    || self.eat_word(b"__restrict")
                    || self.eat_word(b"const");
            } else {
                self.pos = save;
                break;
            }
        }
    }

    fn parse_ty_elem(&mut self) -> Option<String> {
        self.skip_fill();
        let start = self.pos;
        if self.parse_typed_container().is_some() {
            return Some(normalize_ctype(
                std::str::from_utf8(&self.src[start..self.pos]).expect("utf8"),
            ));
        }
        self.pos = start;
        if self.peek() == Some(b'*') {
            self.pos += 1;
        }
        if self.parse_ident().is_some() {
            return Some(
                std::str::from_utf8(&self.src[start..self.pos])
                    .expect("utf8")
                    .to_owned(),
            );
        }
        self.pos = start;
        None
    }

    fn parse_typed_container(&mut self) -> Option<TypedContainer> {
        let save = self.pos;
        self.skip_fill();
        if self.peek() == Some(b'*') {
            self.pos += 1;
        }
        let name = self.parse_ident()?;
        if !matches!(
            name.as_str(),
            "Union"
                | "Enum"
                | "Tuple"
                | "ArrayOf"
                | "DictOf"
                | "LuaRefOf"
                | "Dict"
                | "DictAs"
                | "Set"
                | "PMap"
        ) {
            self.pos = save;
            return None;
        }
        if self.peek() != Some(b'(') {
            self.pos = save;
            return None;
        }
        self.pos += 1; // '('
        self.skip_fill();

        let result = match name.as_str() {
            "Union" | "Tuple" => {
                let mut items = Vec::new();
                items.push(self.parse_ty_elem()?);
                loop {
                    self.skip_fill();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                        items.push(self.parse_ty_elem()?);
                    } else {
                        break;
                    }
                }
                if name == "Union" {
                    TypedContainer::Union(items)
                } else {
                    TypedContainer::Tuple(items)
                }
            }
            "Enum" => {
                let mut items = Vec::new();
                items.push(self.skip_string()?);
                loop {
                    self.skip_fill();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                        self.skip_fill();
                        items.push(self.skip_string()?);
                    } else {
                        break;
                    }
                }
                TypedContainer::Enum(items)
            }
            "ArrayOf" => {
                let elem = self.parse_ty_elem()?;
                self.skip_fill();
                let count = if self.peek() == Some(b',') {
                    self.pos += 1;
                    self.skip_fill();
                    let dstart = self.pos;
                    while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                        self.pos += 1;
                    }
                    if self.pos == dstart {
                        self.pos = save;
                        return None;
                    }
                    Some(
                        std::str::from_utf8(&self.src[dstart..self.pos])
                            .expect("utf8")
                            .to_owned(),
                    )
                } else {
                    None
                };
                TypedContainer::ArrayOf(elem, count)
            }
            "DictOf" => {
                let elem = self.parse_ty_elem()?;
                TypedContainer::DictOf(elem)
            }
            "LuaRefOf" => {
                if !self.eat_char(b'(') {
                    self.pos = save;
                    return None;
                }
                let mut args = Vec::new();
                loop {
                    self.skip_fill();
                    let ty = if self.peek() == Some(b'"') {
                        self.skip_string()?
                    } else {
                        self.parse_ty_elem()?
                    };
                    self.skip_ws();
                    let id_start = self.pos;
                    if self.peek() == Some(b'*') {
                        self.pos += 1;
                    }
                    self.parse_ident()?;
                    let id = std::str::from_utf8(&self.src[id_start..self.pos])
                        .expect("utf8")
                        .to_owned();
                    args.push((ty, id));
                    self.skip_fill();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if !self.eat_char(b')') {
                    self.pos = save;
                    return None;
                }
                self.skip_fill();
                let ret = if self.peek() == Some(b',') {
                    self.pos += 1;
                    Some(self.parse_ty_elem()?)
                } else {
                    None
                };
                TypedContainer::LuaRefOf(args, ret)
            }
            "Dict" | "DictAs" | "Set" | "PMap" => {
                let id = self.parse_ident()?;
                match name.as_str() {
                    "Dict" => TypedContainer::Dict(id),
                    "DictAs" => TypedContainer::DictAs(id),
                    "Set" => TypedContainer::Set(id),
                    "PMap" => TypedContainer::PMap(id),
                    _ => unreachable!(),
                }
            }
            _ => unreachable!(),
        };

        self.skip_fill();
        if self.peek() == Some(b')') {
            self.pos += 1;
            Some(result)
        } else {
            self.pos = save;
            None
        }
    }

    fn parse_ctype(&mut self) -> Option<String> {
        let save = self.pos;
        self.skip_fill();
        let start = self.pos;
        let _ = self.eat_word(b"const");

        if self.parse_typed_container().is_some() {
            // matched container
        } else if self.eat_word(b"unsigned") {
            let _ = self.eat_word(b"char");
        } else if self.eat_word(b"struct") {
            self.skip_fill();
            if self.parse_ident().is_none() {
                self.pos = save;
                return None;
            }
        } else if self.parse_ident().is_none() {
            self.pos = save;
            return None;
        }

        let _ = self.eat_word(b"const");
        self.skip_opt_ptr();
        let raw = std::str::from_utf8(&self.src[start..self.pos]).expect("utf8");
        Some(normalize_ctype(raw))
    }

    fn parse_api_param_type(&mut self) -> Option<&'static str> {
        let save = self.pos;
        if self.eat_word(b"Error") {
            self.skip_opt_ptr();
            return Some("error");
        }
        self.pos = save;
        if self.eat_word(b"Arena") {
            self.skip_opt_ptr();
            return Some("arena");
        }
        self.pos = save;
        if self.eat_word(b"lua_State") {
            self.skip_opt_ptr();
            return Some("lstate");
        }
        self.pos = save;
        None
    }

    fn parse_fattr(&mut self, proto: &mut Proto) -> bool {
        let save = self.pos;
        self.skip_fill();
        if !self.starts_with(b"FUNC_") {
            self.pos = save;
            return false;
        }
        let Some(name) = self.parse_ident() else {
            self.pos = save;
            return false;
        };
        let parse_num_paren = |p: &mut CParser<'a>| -> Option<i64> {
            p.skip_fill();
            if p.peek() != Some(b'(') {
                return None;
            }
            p.pos += 1;
            p.skip_fill();
            let dstart = p.pos;
            while p.peek().is_some_and(|b| b.is_ascii_digit()) {
                p.pos += 1;
            }
            if p.pos == dstart {
                return None;
            }
            let num: i64 = std::str::from_utf8(&p.src[dstart..p.pos])
                .ok()?
                .parse()
                .ok()?;
            p.skip_fill();
            if p.peek() != Some(b')') {
                return None;
            }
            p.pos += 1;
            Some(num)
        };
        match name.as_str() {
            "FUNC_API_SINCE" => {
                if let Some(n) = parse_num_paren(self) {
                    proto.since = Some(n);
                    true
                } else {
                    self.pos = save;
                    false
                }
            }
            "FUNC_API_DEPRECATED_SINCE" => {
                if let Some(n) = parse_num_paren(self) {
                    proto.deprecated_since = Some(n);
                    true
                } else {
                    self.pos = save;
                    false
                }
            }
            "FUNC_API_FAST" => {
                proto.fast = true;
                true
            }
            "FUNC_API_RET_ALLOC" => {
                proto.ret_alloc = true;
                true
            }
            "FUNC_API_NOEXPORT" => {
                proto.noexport = true;
                true
            }
            "FUNC_API_REMOTE_ONLY" => {
                proto.remote_only = true;
                true
            }
            "FUNC_API_LUA_ONLY" => {
                proto.lua_only = true;
                true
            }
            "FUNC_API_TEXTLOCK_ALLOW_CMDWIN" => {
                proto.textlock_allow_cmdwin = true;
                true
            }
            "FUNC_API_TEXTLOCK" => {
                proto.textlock = true;
                true
            }
            "FUNC_API_REMOTE_IMPL" => {
                proto.remote_impl = true;
                true
            }
            "FUNC_API_COMPOSITOR_IMPL" => {
                proto.compositor_impl = true;
                true
            }
            "FUNC_API_CLIENT_IMPL" => {
                proto.client_impl = true;
                true
            }
            "FUNC_API_CLIENT_IGNORE" => {
                proto.client_ignore = true;
                true
            }
            _ => {
                // Generic `FUNC_*(...)` attribute
                let before_paren = self.pos;
                self.skip_fill();
                if self.peek() == Some(b'(') {
                    self.pos += 1;
                    let mut depth = 1usize;
                    while self.pos < self.src.len() && depth > 0 {
                        match self.src[self.pos] {
                            b'(' => depth += 1,
                            b')' => depth -= 1,
                            _ => {}
                        }
                        self.pos += 1;
                    }
                } else {
                    self.pos = before_paren;
                }
                true
            }
        }
    }

    fn parse_keyset(&mut self) -> Option<Keyset> {
        let save = self.pos;
        if !self.starts_with_word(b"typedef") {
            return None;
        }
        self.pos += b"typedef".len();
        if !self.eat_word(b"struct") {
            self.pos = save;
            return None;
        }
        if !self.eat_char(b'{') {
            self.pos = save;
            return None;
        }
        let mut fields = Vec::new();
        loop {
            self.skip_fill();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            let Some(ty) = self.parse_ctype() else {
                self.pos = save;
                return None;
            };
            self.skip_fill();
            let Some(name) = self.parse_ident() else {
                self.pos = save;
                return None;
            };
            self.skip_fill();
            let dict_key = if self.starts_with_word(b"DictKey") {
                self.pos += b"DictKey".len();
                self.skip_fill();
                if self.peek() != Some(b'(') {
                    self.pos = save;
                    return None;
                }
                self.pos += 1;
                let kstart = self.pos;
                while self.pos < self.src.len() && self.src[self.pos] != b')' {
                    self.pos += 1;
                }
                let k = std::str::from_utf8(&self.src[kstart..self.pos])
                    .expect("utf8")
                    .trim()
                    .to_owned();
                if self.peek() != Some(b')') {
                    self.pos = save;
                    return None;
                }
                self.pos += 1;
                Some(k)
            } else {
                None
            };
            if !self.eat_char(b';') {
                self.pos = save;
                return None;
            }
            fields.push(KeysetField { ty, name, dict_key });
        }
        if fields.is_empty() {
            self.pos = save;
            return None;
        }
        self.skip_fill();
        if !self.starts_with(b"Dict") {
            self.pos = save;
            return None;
        }
        self.pos += b"Dict".len();
        if !self.eat_char(b'(') {
            self.pos = save;
            return None;
        }
        self.skip_fill();
        let Some(keyset_name) = self.parse_ident() else {
            self.pos = save;
            return None;
        };
        if !self.eat_char(b')') || !self.eat_char(b';') {
            self.pos = save;
            return None;
        }
        Some(Keyset {
            keyset_name,
            fields,
        })
    }

    fn parse_proto(&mut self) -> Option<Proto> {
        let save = self.pos;
        if self.starts_with_word(b"typedef") || !self.peek().is_some_and(is_ident_start) {
            return None;
        }

        if self.starts_with_word(b"DLLEXPORT") {
            self.pos += b"DLLEXPORT".len();
            self.skip_ws();
        }

        let mut is_static = false;
        let mut is_inline = false;
        loop {
            if self.eat_word(b"static") {
                is_static = true;
            } else if self.eat_word(b"inline") || self.eat_word(b"__inline") {
                is_inline = true;
            } else {
                break;
            }
        }

        let return_type = if self.starts_with_word(b"void") {
            let after_void = self.pos + b"void".len();
            // Could be `void *func(...)` or `void func(...)`
            let mut look = CParser {
                src: self.src,
                pos: after_void,
            };
            look.skip_fill();
            if look.peek() == Some(b'*') {
                self.parse_ctype()?
            } else {
                self.pos = after_void;
                self.skip_fill();
                "void".to_owned()
            }
        } else {
            self.parse_ctype()?
        };

        self.skip_fill();
        self.skip_opt_ptr();
        self.skip_fill();
        let Some(name) = self.parse_ident() else {
            self.pos = save;
            return None;
        };
        self.skip_fill();
        if self.peek() != Some(b'(') {
            self.pos = save;
            return None;
        }
        self.pos += 1;
        self.skip_fill();

        let mut parameters = Vec::new();
        let mut dummy_proto = Proto {
            name: String::new(),
            return_type: String::new(),
            parameters: Vec::new(),
            is_static: false,
            is_inline: false,
            since: None,
            deprecated_since: None,
            fast: false,
            ret_alloc: false,
            noexport: false,
            remote_only: false,
            lua_only: false,
            textlock_allow_cmdwin: false,
            textlock: false,
            remote_impl: false,
            compositor_impl: false,
            client_impl: false,
            client_ignore: false,
        };

        // Check `(void)`
        let void_save = self.pos;
        if self.starts_with_word(b"void") {
            self.pos += b"void".len();
            self.skip_fill();
            if self.peek() == Some(b')') {
                self.pos += 1;
            } else {
                self.pos = void_save;
                if !self.parse_param_list(&mut parameters, &mut dummy_proto) {
                    self.pos = save;
                    return None;
                }
            }
        } else if self.peek() == Some(b')') {
            self.pos += 1;
        } else if !self.parse_param_list(&mut parameters, &mut dummy_proto) {
            self.pos = save;
            return None;
        }

        let mut proto = Proto {
            name,
            return_type,
            parameters,
            is_static,
            is_inline,
            since: None,
            deprecated_since: None,
            fast: false,
            ret_alloc: false,
            noexport: false,
            remote_only: false,
            lua_only: false,
            textlock_allow_cmdwin: false,
            textlock: false,
            remote_impl: false,
            compositor_impl: false,
            client_impl: false,
            client_ignore: false,
        };

        while self.parse_fattr(&mut proto) {}

        self.skip_fill();
        if self.peek() == Some(b';') {
            self.pos += 1;
            Some(proto)
        } else if self.peek() == Some(b'{') {
            if self.skip_braces() {
                Some(proto)
            } else {
                self.pos = save;
                None
            }
        } else {
            self.pos = save;
            None
        }
    }

    fn parse_param_list(&mut self, out: &mut Vec<(String, String)>, dummy: &mut Proto) -> bool {
        loop {
            self.skip_fill();
            if self.starts_with(b"...") {
                self.pos += 3;
                self.skip_fill();
                return self.eat_char(b')');
            }
            let ty = if let Some(api_ty) = self.parse_api_param_type() {
                api_ty.to_owned()
            } else if let Some(ct) = self.parse_ctype() {
                ct
            } else {
                return false;
            };
            self.skip_fill();
            let Some(pname) = self.parse_ident() else {
                return false;
            };
            // Optional array brackets `[N]`
            loop {
                self.skip_fill();
                if self.peek() == Some(b'[') {
                    self.pos += 1;
                    while self.pos < self.src.len() && self.src[self.pos] != b']' {
                        self.pos += 1;
                    }
                    if self.peek() != Some(b']') {
                        return false;
                    }
                    self.pos += 1;
                } else {
                    break;
                }
            }
            while self.parse_fattr(dummy) {}
            out.push((ty, pname));
            self.skip_fill();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else if self.peek() == Some(b')') {
                self.pos += 1;
                return true;
            } else {
                return false;
            }
        }
    }

    fn skip_line(&mut self) {
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'\n' {
                break;
            }
        }
    }

    fn parse_all(&mut self) -> Vec<CItem> {
        let mut items = Vec::new();
        while self.pos < self.src.len() {
            self.skip_fill();
            if self.pos >= self.src.len() {
                break;
            }
            if let Some(ks) = self.parse_keyset() {
                items.push(CItem::Keyset(ks));
                continue;
            }
            if let Some(proto) = self.parse_proto() {
                items.push(CItem::Proto(proto));
                continue;
            }
            self.skip_line();
        }
        items
    }
}
