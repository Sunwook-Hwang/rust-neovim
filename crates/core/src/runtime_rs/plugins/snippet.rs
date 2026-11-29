//! LSP/TextMate snippet parser, renderer, and session state machine.
//!
//! Replaces `upstream/neovim/runtime/lua/vim/snippet.lua` and
//! `upstream/neovim/runtime/lua/vim/lsp/_snippet_grammar.lua`, providing the
//! pure-Rust backing for `snippet/expand`, `snippet/active?`, `snippet/jump`,
//! and `snippet/stop`.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

/// Error returned when parsing or expanding a snippet fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnippetError {
    UnexpectedEof { pos: usize, expected: &'static str },
    InvalidSyntax { pos: usize, message: String },
    InvalidTabstop { pos: usize, raw: String },
    MultipleZeroTabstops,
}

impl fmt::Display for SnippetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof { pos, expected } => {
                write!(
                    f,
                    "unexpected end of snippet at byte {pos}, expected {expected}"
                )
            }
            Self::InvalidSyntax { pos, message } => {
                write!(f, "invalid snippet syntax at byte {pos}: {message}")
            }
            Self::InvalidTabstop { pos, raw } => {
                write!(f, "invalid tabstop index `{raw}` at byte {pos}")
            }
            Self::MultipleZeroTabstops => {
                write!(f, "snippet has multiple $0 tabstops")
            }
        }
    }
}

impl std::error::Error for SnippetError {}

/// Parsed LSP/TextMate snippet syntax tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnippetAst {
    pub nodes: Vec<SnippetNode>,
}

/// A single node in a parsed [`SnippetAst`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnippetNode {
    Text(String),
    Tabstop {
        index: u32,
    },
    Placeholder {
        index: u32,
        children: Vec<SnippetNode>,
    },
    Choice {
        index: u32,
        values: Vec<String>,
    },
    Variable {
        name: String,
        default: Option<Vec<SnippetNode>>,
    },
}

/// Variable lookup interface used when rendering snippet variables such as
/// `$TM_FILENAME` or `${TM_FILENAME:fallback}`.
pub trait SnippetVars {
    fn get(&self, name: &str) -> Option<String>;
}

/// Map-backed [`SnippetVars`] environment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnippetEnv {
    vars: HashMap<String, String>,
}

impl SnippetEnv {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<String>) -> Option<String> {
        self.vars.insert(name.into(), value.into())
    }

    pub fn with_var(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.insert(name, value);
        self
    }
}

impl From<HashMap<String, String>> for SnippetEnv {
    fn from(vars: HashMap<String, String>) -> Self {
        Self { vars }
    }
}

impl SnippetVars for SnippetEnv {
    fn get(&self, name: &str) -> Option<String> {
        self.vars.get(name).cloned()
    }
}

impl SnippetVars for HashMap<String, String> {
    fn get(&self, name: &str) -> Option<String> {
        self.get(name).cloned()
    }
}

impl SnippetVars for BTreeMap<String, String> {
    fn get(&self, name: &str) -> Option<String> {
        self.get(name).cloned()
    }
}

/// A single tabstop span within rendered snippet text and buffer coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnippetSpan {
    pub index: u32,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_row: usize,
    pub start_col: usize,
    pub end_row: usize,
    pub end_col: usize,
    pub choices: Option<Vec<String>>,
    placement: usize,
}

impl SnippetSpan {
    pub fn byte_len(&self) -> usize {
        self.end_byte.saturating_sub(self.start_byte)
    }
}

/// Output of [`render_snippet`]: expanded text and tabstop spans sorted in
/// jump order (`1, 2, ..., 0` last).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedSnippet {
    pub text: String,
    pub tabstops: Vec<SnippetSpan>,
}

/// Parses an LSP/TextMate snippet string into a [`SnippetAst`].
pub fn parse_snippet(input: &str) -> Result<SnippetAst, SnippetError> {
    let mut parser = Parser::new(input);
    let nodes = parser.parse_nodes(false)?;
    if !parser.is_eof() {
        return Err(SnippetError::InvalidSyntax {
            pos: parser.pos,
            message: format!(
                "unexpected character `{}`",
                parser.peek_char().unwrap_or('\0')
            ),
        });
    }
    Ok(SnippetAst { nodes })
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek_byte(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_char(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn parse_nodes(&mut self, stop_at_rbrace: bool) -> Result<Vec<SnippetNode>, SnippetError> {
        let mut nodes = Vec::new();
        let mut text = String::new();

        while let Some(b) = self.peek_byte() {
            if stop_at_rbrace && b == b'}' {
                break;
            }
            match b {
                b'\\' => {
                    self.pos += 1;
                    if let Some(ch) = self.next_char() {
                        if matches!(ch, '$' | '}' | '\\') {
                            text.push(ch);
                        } else {
                            text.push('\\');
                            text.push(ch);
                        }
                    } else {
                        text.push('\\');
                    }
                }
                b'$' => {
                    if !text.is_empty() {
                        nodes.push(SnippetNode::Text(std::mem::take(&mut text)));
                    }
                    nodes.push(self.parse_dollar()?);
                }
                _ => {
                    if let Some(ch) = self.next_char() {
                        text.push(ch);
                    }
                }
            }
        }

        if !text.is_empty() {
            nodes.push(SnippetNode::Text(text));
        }
        Ok(nodes)
    }

    fn parse_dollar(&mut self) -> Result<SnippetNode, SnippetError> {
        let dollar_pos = self.pos;
        debug_assert_eq!(self.peek_byte(), Some(b'$'));
        self.pos += 1;

        match self.peek_byte() {
            Some(b'{') => self.parse_braced(dollar_pos),
            Some(b) if b.is_ascii_digit() => {
                let index = self.parse_int()?;
                Ok(SnippetNode::Tabstop { index })
            }
            Some(b) if is_ident_start(b) => {
                let name = self.parse_ident();
                Ok(SnippetNode::Variable {
                    name,
                    default: None,
                })
            }
            Some(_) => Err(SnippetError::InvalidSyntax {
                pos: dollar_pos,
                message: "expected tabstop, variable, or `{` after `$`".to_string(),
            }),
            None => Err(SnippetError::UnexpectedEof {
                pos: dollar_pos,
                expected: "tabstop, variable, or `{` after `$`",
            }),
        }
    }

    fn parse_braced(&mut self, dollar_pos: usize) -> Result<SnippetNode, SnippetError> {
        debug_assert_eq!(self.peek_byte(), Some(b'{'));
        self.pos += 1;

        match self.peek_byte() {
            Some(b) if b.is_ascii_digit() => {
                let index = self.parse_int()?;
                match self.peek_byte() {
                    Some(b'}') => {
                        self.pos += 1;
                        Ok(SnippetNode::Tabstop { index })
                    }
                    Some(b':') => {
                        self.pos += 1;
                        let children = self.parse_nodes(true)?;
                        self.expect_rbrace(dollar_pos)?;
                        Ok(SnippetNode::Placeholder { index, children })
                    }
                    Some(b'|') => {
                        self.pos += 1;
                        let values = self.parse_choices(dollar_pos)?;
                        self.expect_rbrace(dollar_pos)?;
                        Ok(SnippetNode::Choice { index, values })
                    }
                    Some(_) => Err(SnippetError::InvalidSyntax {
                        pos: self.pos,
                        message: "expected `}`, `:`, or `|` after tabstop index".to_string(),
                    }),
                    None => Err(SnippetError::UnexpectedEof {
                        pos: dollar_pos,
                        expected: "`}` to close tabstop",
                    }),
                }
            }
            Some(b) if is_ident_start(b) => {
                let name = self.parse_ident();
                match self.peek_byte() {
                    Some(b'}') => {
                        self.pos += 1;
                        Ok(SnippetNode::Variable {
                            name,
                            default: None,
                        })
                    }
                    Some(b':') => {
                        self.pos += 1;
                        let default = self.parse_nodes(true)?;
                        self.expect_rbrace(dollar_pos)?;
                        Ok(SnippetNode::Variable {
                            name,
                            default: Some(default),
                        })
                    }
                    Some(_) => Err(SnippetError::InvalidSyntax {
                        pos: self.pos,
                        message: "expected `}` or `:` after variable name".to_string(),
                    }),
                    None => Err(SnippetError::UnexpectedEof {
                        pos: dollar_pos,
                        expected: "`}` to close variable",
                    }),
                }
            }
            Some(_) => Err(SnippetError::InvalidSyntax {
                pos: self.pos,
                message: "expected tabstop index or variable name after `${`".to_string(),
            }),
            None => Err(SnippetError::UnexpectedEof {
                pos: dollar_pos,
                expected: "tabstop index or variable name after `${`",
            }),
        }
    }

    fn parse_choices(&mut self, open_pos: usize) -> Result<Vec<String>, SnippetError> {
        let mut values = Vec::new();
        let mut current = String::new();

        while let Some(b) = self.peek_byte() {
            match b {
                b'\\' => {
                    self.pos += 1;
                    if let Some(ch) = self.next_char() {
                        if matches!(ch, '$' | '}' | '\\' | ',' | '|') {
                            current.push(ch);
                        } else {
                            current.push('\\');
                            current.push(ch);
                        }
                    } else {
                        return Err(SnippetError::UnexpectedEof {
                            pos: open_pos,
                            expected: "`|}` to close choice",
                        });
                    }
                }
                b',' => {
                    self.pos += 1;
                    values.push(std::mem::take(&mut current));
                }
                b'|' => {
                    self.pos += 1;
                    values.push(current);
                    if values.iter().all(String::is_empty) && values.len() == 1 {
                        return Err(SnippetError::InvalidSyntax {
                            pos: open_pos,
                            message: "choice list cannot be empty".to_string(),
                        });
                    }
                    return Ok(values);
                }
                _ => {
                    if let Some(ch) = self.next_char() {
                        current.push(ch);
                    }
                }
            }
        }

        Err(SnippetError::UnexpectedEof {
            pos: open_pos,
            expected: "`|}` to close choice",
        })
    }

    fn expect_rbrace(&mut self, open_pos: usize) -> Result<(), SnippetError> {
        match self.peek_byte() {
            Some(b'}') => {
                self.pos += 1;
                Ok(())
            }
            Some(_) => Err(SnippetError::InvalidSyntax {
                pos: self.pos,
                message: "expected `}`".to_string(),
            }),
            None => Err(SnippetError::UnexpectedEof {
                pos: open_pos,
                expected: "`}`",
            }),
        }
    }

    fn parse_int(&mut self) -> Result<u32, SnippetError> {
        let start = self.pos;
        while let Some(b) = self.peek_byte() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw = &self.input[start..self.pos];
        raw.parse::<u32>()
            .map_err(|_| SnippetError::InvalidTabstop {
                pos: start,
                raw: raw.to_string(),
            })
    }

    fn parse_ident(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek_byte() {
            if is_ident_continue(b) {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.input[start..self.pos].to_string()
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_known_tm_variable(name: &str) -> bool {
    matches!(
        name,
        "TM_SELECTED_TEXT"
            | "TM_CURRENT_LINE"
            | "TM_CURRENT_WORD"
            | "TM_LINE_INDEX"
            | "TM_LINE_NUMBER"
            | "TM_FILENAME"
            | "TM_FILENAME_BASE"
            | "TM_DIRECTORY"
            | "TM_FILEPATH"
    )
}

fn tabstop_sort_key(index: u32) -> (u8, u32) {
    if index == 0 { (1, 0) } else { (0, index) }
}

fn byte_offset_to_pos(
    text: &str,
    origin_row: usize,
    origin_col: usize,
    byte_offset: usize,
) -> (usize, usize) {
    let clamped = text.floor_char_boundary(byte_offset.min(text.len()));
    let prefix = &text[..clamped];
    let mut row = origin_row;
    let mut col = origin_col;
    if let Some(last_nl) = prefix.rfind('\n') {
        row += prefix.bytes().filter(|&b| b == b'\n').count();
        col = prefix.len() - last_nl - 1;
    } else {
        col += prefix.len();
    }
    (row, col)
}

fn pos_to_byte_offset(
    text: &str,
    origin_row: usize,
    origin_col: usize,
    row: usize,
    col: usize,
) -> Option<usize> {
    if row < origin_row {
        return None;
    }
    let rel_row = row - origin_row;
    if rel_row == 0 {
        if col < origin_col {
            return None;
        }
        let line_len = text.find('\n').unwrap_or(text.len());
        let rel_col = col - origin_col;
        return (rel_col <= line_len).then_some(rel_col);
    }

    let mut cur_row = 0;
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            cur_row += 1;
            if cur_row == rel_row {
                let line_start = idx + 1;
                let rest = &text[line_start..];
                let line_len = rest.find('\n').unwrap_or(rest.len());
                return (col <= line_len).then_some(line_start + col);
            }
        }
    }
    None
}

/// Renders a parsed [`SnippetAst`] using `vars` for variable lookup.
///
/// Tabstop spans are sorted in jump order (`1, 2, ..., 0` last), with linked
/// tabstops sharing the same index ordered by `start_byte`. An implicit `$0`
/// span is appended at the end of the snippet if none was present.
pub fn render_snippet(ast: &SnippetAst, vars: &dyn SnippetVars) -> RenderedSnippet {
    let mut defaults: HashMap<u32, String> = HashMap::new();
    collect_placeholder_defaults(&ast.nodes, vars, &mut defaults);

    let mut renderer = Renderer {
        vars,
        defaults: &defaults,
        out: String::new(),
        spans: Vec::new(),
        next_placement: 0,
    };
    renderer.render_nodes(&ast.nodes);

    if !renderer.spans.iter().any(|s| s.index == 0) {
        let end = renderer.out.len();
        let placement = renderer.next_placement;
        renderer.spans.push(SnippetSpan {
            index: 0,
            start_byte: end,
            end_byte: end,
            start_row: 0,
            start_col: 0,
            end_row: 0,
            end_col: 0,
            choices: None,
            placement,
        });
    }

    let text = renderer.out;
    let mut tabstops = renderer.spans;
    for span in &mut tabstops {
        let (sr, sc) = byte_offset_to_pos(&text, 0, 0, span.start_byte);
        let (er, ec) = byte_offset_to_pos(&text, 0, 0, span.end_byte);
        span.start_row = sr;
        span.start_col = sc;
        span.end_row = er;
        span.end_col = ec;
    }

    sort_snippet_spans(&mut tabstops, &mut |a, b| {
        let key = |s: &SnippetSpan| {
            (
                tabstop_sort_key(s.index),
                s.start_byte,
                s.end_byte,
                s.placement,
            )
        };
        key(a).cmp(&key(b))
    });

    RenderedSnippet { text, tabstops }
}

fn collect_placeholder_defaults(
    nodes: &[SnippetNode],
    vars: &dyn SnippetVars,
    defaults: &mut HashMap<u32, String>,
) {
    for node in nodes {
        match node {
            SnippetNode::Placeholder { index, children } => {
                collect_placeholder_defaults(children, vars, defaults);
                if !defaults.contains_key(index) {
                    let rendered = render_plain_text(children, vars, defaults);
                    defaults.insert(*index, rendered);
                }
            }
            SnippetNode::Choice { index, values } => {
                if let Some(first) = values.first() {
                    defaults.entry(*index).or_insert_with(|| first.clone());
                }
            }
            SnippetNode::Variable {
                default: Some(children),
                ..
            } => {
                collect_placeholder_defaults(children, vars, defaults);
            }
            SnippetNode::Text(_)
            | SnippetNode::Tabstop { .. }
            | SnippetNode::Variable { default: None, .. } => {}
        }
    }
}

fn render_plain_text(
    nodes: &[SnippetNode],
    vars: &dyn SnippetVars,
    defaults: &HashMap<u32, String>,
) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            SnippetNode::Text(s) => out.push_str(s),
            SnippetNode::Tabstop { index } => {
                if let Some(val) = defaults.get(index) {
                    out.push_str(val);
                }
            }
            SnippetNode::Placeholder { children, .. } => {
                out.push_str(&render_plain_text(children, vars, defaults));
            }
            SnippetNode::Choice { values, .. } => {
                if let Some(first) = values.first() {
                    out.push_str(first);
                }
            }
            SnippetNode::Variable { name, default } => {
                if let Some(val) = vars.get(name).filter(|v| !v.is_empty()) {
                    out.push_str(&val);
                } else if let Some(default_nodes) = default {
                    out.push_str(&render_plain_text(default_nodes, vars, defaults));
                } else if !is_known_tm_variable(name) {
                    out.push_str(name);
                }
            }
        }
    }
    out
}

struct Renderer<'a> {
    vars: &'a dyn SnippetVars,
    defaults: &'a HashMap<u32, String>,
    out: String,
    spans: Vec<SnippetSpan>,
    next_placement: usize,
}

impl<'a> Renderer<'a> {
    fn alloc_placement(&mut self) -> usize {
        let p = self.next_placement;
        self.next_placement += 1;
        p
    }

    fn next_synthetic_tabstop_index(&self) -> u32 {
        self.spans
            .iter()
            .map(|s| s.index)
            .chain(self.defaults.keys().copied())
            .max()
            .unwrap_or(0)
            + 1
    }

    fn render_nodes(&mut self, nodes: &[SnippetNode]) {
        for node in nodes {
            match node {
                SnippetNode::Text(s) => self.out.push_str(s),
                SnippetNode::Tabstop { index } => {
                    let placement = self.alloc_placement();
                    let start_byte = self.out.len();
                    if let Some(default_text) = self.defaults.get(index) {
                        self.out.push_str(default_text);
                    }
                    let end_byte = self.out.len();
                    self.spans.push(SnippetSpan {
                        index: *index,
                        start_byte,
                        end_byte,
                        start_row: 0,
                        start_col: 0,
                        end_row: 0,
                        end_col: 0,
                        choices: None,
                        placement,
                    });
                }
                SnippetNode::Placeholder { index, children } => {
                    let placement = self.alloc_placement();
                    let start_byte = self.out.len();
                    self.render_nodes(children);
                    let end_byte = self.out.len();
                    self.spans.push(SnippetSpan {
                        index: *index,
                        start_byte,
                        end_byte,
                        start_row: 0,
                        start_col: 0,
                        end_row: 0,
                        end_col: 0,
                        choices: None,
                        placement,
                    });
                }
                SnippetNode::Choice { index, values } => {
                    let placement = self.alloc_placement();
                    let start_byte = self.out.len();
                    if let Some(first) = values.first() {
                        self.out.push_str(first);
                    }
                    let end_byte = self.out.len();
                    self.spans.push(SnippetSpan {
                        index: *index,
                        start_byte,
                        end_byte,
                        start_row: 0,
                        start_col: 0,
                        end_row: 0,
                        end_col: 0,
                        choices: Some(values.clone()),
                        placement,
                    });
                }
                SnippetNode::Variable { name, default } => {
                    if let Some(val) = self.vars.get(name).filter(|v| !v.is_empty()) {
                        self.out.push_str(&val);
                    } else if let Some(default_nodes) = default {
                        self.render_nodes(default_nodes);
                    } else if !is_known_tm_variable(name) {
                        let placement = self.alloc_placement();
                        let index = self.next_synthetic_tabstop_index();
                        let start_byte = self.out.len();
                        self.out.push_str(name);
                        let end_byte = self.out.len();
                        self.spans.push(SnippetSpan {
                            index,
                            start_byte,
                            end_byte,
                            start_row: 0,
                            start_col: 0,
                            end_row: 0,
                            end_col: 0,
                            choices: None,
                            placement,
                        });
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveState {
    text: String,
    origin_row: usize,
    origin_col: usize,
    spans: Vec<SnippetSpan>,
    ordered_indices: Vec<u32>,
    current_pos: usize,
}

/// Interactive snippet expansion session corresponding to Neovim's
/// `vim.snippet` (`expand`, `active`, `jump`, `stop`).
#[derive(Debug, Clone, Default)]
pub struct SnippetSession {
    state: Option<ActiveState>,
}

impl SnippetSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// Expands `input` at `(cursor_row, cursor_col)` using `vars`.
    ///
    /// Returns the rendered snippet text and the initial tabstop span. If the
    /// snippet has only a final `$0` tabstop, the session stops immediately
    /// after returning that `$0` span.
    pub fn expand(
        &mut self,
        input: &str,
        cursor_row: usize,
        cursor_col: usize,
        vars: &dyn SnippetVars,
    ) -> Result<(String, SnippetSpan), SnippetError> {
        let ast = parse_snippet(input)?;
        let mut rendered = render_snippet(&ast, vars);

        let zero_count = rendered.tabstops.iter().filter(|s| s.index == 0).count();
        if zero_count > 1 {
            return Err(SnippetError::MultipleZeroTabstops);
        }

        let mut ordered_indices = Vec::new();
        for span in &mut rendered.tabstops {
            let (sr, sc) =
                byte_offset_to_pos(&rendered.text, cursor_row, cursor_col, span.start_byte);
            let (er, ec) =
                byte_offset_to_pos(&rendered.text, cursor_row, cursor_col, span.end_byte);
            span.start_row = sr;
            span.start_col = sc;
            span.end_row = er;
            span.end_col = ec;
            if ordered_indices.last().copied() != Some(span.index) {
                ordered_indices.push(span.index);
            }
        }

        let first_index = ordered_indices[0];
        let first_span = rendered
            .tabstops
            .iter()
            .find(|s| s.index == first_index)
            .cloned()
            .expect("rendered snippet always contains at least $0");

        let text = rendered.text;
        if first_index == 0 {
            self.state = None;
        } else {
            self.state = Some(ActiveState {
                text: text.clone(),
                origin_row: cursor_row,
                origin_col: cursor_col,
                spans: rendered.tabstops,
                ordered_indices,
                current_pos: 0,
            });
        }

        Ok((text, first_span))
    }

    /// Returns `true` if a snippet session is active (and, when `direction` is
    /// `Some`, if jumping in that direction is possible).
    pub fn active(&self, direction: Option<i32>) -> bool {
        let Some(state) = &self.state else {
            return false;
        };
        match direction {
            None => true,
            Some(dir) => dest_pos(state, dir).is_some(),
        }
    }

    /// Jumps to the next (`direction > 0`) or previous (`direction < 0`)
    /// tabstop. Stops the session if landing on the final `$0` tabstop.
    pub fn jump(&mut self, direction: i32) -> Option<SnippetSpan> {
        let state = self.state.as_mut()?;
        let next_pos = dest_pos(state, direction)?;
        state.current_pos = next_pos;
        let dest_index = state.ordered_indices[next_pos];
        let dest_span = primary_span(&state.spans, dest_index)?;

        if dest_index == 0 {
            self.stop();
        }
        Some(dest_span)
    }

    /// Clears the active snippet session.
    pub fn stop(&mut self) {
        self.state = None;
    }

    /// Returns the currently tracked tabstop spans (if a session is active).
    pub fn spans(&self) -> Option<&[SnippetSpan]> {
        self.state.as_ref().map(|s| s.spans.as_slice())
    }

    /// Returns the current active tabstop index (if a session is active).
    pub fn current_tabstop_index(&self) -> Option<u32> {
        self.state
            .as_ref()
            .map(|s| s.ordered_indices[s.current_pos])
    }

    /// Updates the current active tabstop index when the cursor moves to
    /// another tabstop in the buffer.
    pub fn set_current_tabstop_index(&mut self, index: u32) {
        if let Some(state) = self.state.as_mut()
            && let Some(pos) = state.ordered_indices.iter().position(|&i| i == index)
        {
            state.current_pos = pos;
        }
    }

    /// Updates tabstop byte ranges and coordinates after a buffer edit at
    /// `(row, col)` replacing `old_len` bytes with `new_len` bytes, and
    /// synchronizes all linked tabstops sharing the active tabstop index.
    pub fn on_text_change(&mut self, row: usize, col: usize, old_len: usize, new_len: usize) {
        let Some(state) = self.state.as_mut() else {
            return;
        };

        if row < state.origin_row {
            return;
        }
        if row == state.origin_row && col < state.origin_col {
            let delta = new_len as isize - old_len as isize;
            state.origin_col = (state.origin_col as isize + delta).max(0) as usize;
            recompute_positions(state);
            return;
        }

        let Some(edit_start) =
            pos_to_byte_offset(&state.text, state.origin_row, state.origin_col, row, col)
        else {
            return;
        };

        let active_index = state.ordered_indices[state.current_pos];
        let target_idx = state
            .spans
            .iter()
            .position(|s| {
                s.index == active_index && edit_start >= s.start_byte && edit_start <= s.end_byte
            })
            .or_else(|| {
                state
                    .spans
                    .iter()
                    .position(|s| edit_start >= s.start_byte && edit_start <= s.end_byte)
            });

        let Some(target_idx) = target_idx else {
            apply_edit_to_state(state, edit_start, old_len, new_len, None);
            recompute_positions(state);
            return;
        };

        let target_index = state.spans[target_idx].index;
        apply_edit_to_state(state, edit_start, old_len, new_len, Some(target_idx));

        let synced_len = state.spans[target_idx].byte_len();
        let linked_indices: Vec<usize> = state
            .spans
            .iter()
            .enumerate()
            .filter(|&(i, s)| i != target_idx && s.index == target_index)
            .map(|(i, _)| i)
            .collect();

        for linked_idx in linked_indices {
            let linked_start = state.spans[linked_idx].start_byte;
            let linked_old_len = state.spans[linked_idx].byte_len();
            if linked_old_len != synced_len {
                apply_edit_to_state(
                    state,
                    linked_start,
                    linked_old_len,
                    synced_len,
                    Some(linked_idx),
                );
            }
        }

        recompute_positions(state);
    }
}

fn dest_pos(state: &ActiveState, direction: i32) -> Option<usize> {
    if direction > 0 {
        let next = state.current_pos + 1;
        (next < state.ordered_indices.len()).then_some(next)
    } else if direction < 0 {
        state.current_pos.checked_sub(1)
    } else {
        None
    }
}

fn primary_span(spans: &[SnippetSpan], index: u32) -> Option<SnippetSpan> {
    spans
        .iter()
        .filter(|s| s.index == index)
        .min_by_key(|s| (s.start_byte, s.end_byte, s.placement))
        .cloned()
}

fn apply_edit_to_state(
    state: &mut ActiveState,
    edit_start: usize,
    old_len: usize,
    new_len: usize,
    target_idx: Option<usize>,
) {
    let raw_end = edit_start.saturating_add(old_len).min(state.text.len());
    let edit_start = state
        .text
        .floor_char_boundary(edit_start.min(state.text.len()));
    let edit_end = state.text.ceil_char_boundary(raw_end).max(edit_start);
    let actual_old_len = edit_end.saturating_sub(edit_start);
    let delta = new_len as isize - actual_old_len as isize;
    let new_end = edit_start + new_len;

    let replacement = " ".repeat(new_len);
    state.text.replace_range(edit_start..edit_end, &replacement);

    let target_placement = target_idx.map(|i| state.spans[i].placement);

    for (i, span) in state.spans.iter_mut().enumerate() {
        if Some(i) == target_idx {
            span.end_byte = (span.end_byte as isize + delta).max(span.start_byte as isize) as usize;
            continue;
        }

        let s = span.start_byte;
        let e = span.end_byte;

        if e < edit_start || (e == edit_start && s < edit_start) {
            continue;
        }

        if s == edit_start && e == edit_start && actual_old_len == 0 {
            if let Some(tp) = target_placement {
                if span.placement > tp {
                    span.start_byte = shift_byte(s, delta);
                    span.end_byte = shift_byte(e, delta);
                }
            } else {
                span.start_byte = shift_byte(s, delta);
                span.end_byte = shift_byte(e, delta);
            }
            continue;
        }

        if s >= edit_end {
            span.start_byte = shift_byte(s, delta);
            span.end_byte = shift_byte(e, delta);
        } else if s <= edit_start && e >= edit_end {
            span.end_byte = shift_byte(e, delta).max(s);
        } else {
            let new_s = if s <= edit_start {
                s
            } else if s >= edit_end {
                shift_byte(s, delta)
            } else {
                new_end
            };
            let new_e = if e <= edit_start {
                e
            } else if e >= edit_end {
                shift_byte(e, delta)
            } else {
                new_end
            };
            span.start_byte = new_s;
            span.end_byte = new_e.max(new_s);
        }
    }
}

fn shift_byte(pos: usize, delta: isize) -> usize {
    (pos as isize + delta).max(0) as usize
}

fn recompute_positions(state: &mut ActiveState) {
    for span in &mut state.spans {
        let (sr, sc) = byte_offset_to_pos(
            &state.text,
            state.origin_row,
            state.origin_col,
            span.start_byte,
        );
        let (er, ec) = byte_offset_to_pos(
            &state.text,
            state.origin_row,
            state.origin_col,
            span.end_byte,
        );
        span.start_row = sr;
        span.start_col = sc;
        span.end_row = er;
        span.end_col = ec;
    }
}

/// Stable sort of snippet spans. Every caller's comparator goes through one `dyn` type, so the
/// sort is instantiated once instead of once per closure.
pub(crate) fn sort_snippet_spans(
    spans: &mut [SnippetSpan],
    cmp: &mut dyn FnMut(&SnippetSpan, &SnippetSpan) -> std::cmp::Ordering,
) {
    spans.sort_by(|a, b| cmp(a, b));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_render_simple_tabstops_with_zero_last() {
        let ast = parse_snippet("fn $1($2) {\n    $0\n}").expect("parse should succeed");
        let env = SnippetEnv::new();
        let rendered = render_snippet(&ast, &env);

        assert_eq!(rendered.text, "fn () {\n    \n}");
        assert_eq!(rendered.tabstops.len(), 3);
        assert_eq!(rendered.tabstops[0].index, 1);
        assert_eq!(
            (
                rendered.tabstops[0].start_byte,
                rendered.tabstops[0].end_byte
            ),
            (3, 3)
        );
        assert_eq!(rendered.tabstops[1].index, 2);
        assert_eq!(
            (
                rendered.tabstops[1].start_byte,
                rendered.tabstops[1].end_byte
            ),
            (4, 4)
        );
        assert_eq!(rendered.tabstops[2].index, 0);
        assert_eq!(
            (
                rendered.tabstops[2].start_byte,
                rendered.tabstops[2].end_byte
            ),
            (12, 12)
        );
    }

    #[test]
    fn parse_braced_tabstops_and_implicit_zero() {
        let ast = parse_snippet("let ${2} = ${1};").expect("parse should succeed");
        let rendered = render_snippet(&ast, &SnippetEnv::new());

        assert_eq!(rendered.text, "let  = ;");
        let indices: Vec<u32> = rendered.tabstops.iter().map(|s| s.index).collect();
        assert_eq!(indices, vec![1, 2, 0]);
        assert_eq!(rendered.tabstops[0].start_byte, 7);
        assert_eq!(rendered.tabstops[1].start_byte, 4);
        assert_eq!(rendered.tabstops[2].start_byte, rendered.text.len());
    }

    #[test]
    fn parse_and_render_nested_placeholders() {
        let ast = parse_snippet("${1:outer ${2:inner}}!").expect("parse should succeed");
        let rendered = render_snippet(&ast, &SnippetEnv::new());

        assert_eq!(rendered.text, "outer inner!");
        assert_eq!(rendered.tabstops.len(), 3);

        assert_eq!(rendered.tabstops[0].index, 1);
        assert_eq!(
            &rendered.text[rendered.tabstops[0].start_byte..rendered.tabstops[0].end_byte],
            "outer inner"
        );

        assert_eq!(rendered.tabstops[1].index, 2);
        assert_eq!(
            &rendered.text[rendered.tabstops[1].start_byte..rendered.tabstops[1].end_byte],
            "inner"
        );

        assert_eq!(rendered.tabstops[2].index, 0);
        assert_eq!(
            (
                rendered.tabstops[2].start_byte,
                rendered.tabstops[2].end_byte
            ),
            (12, 12)
        );
    }

    #[test]
    fn parse_and_render_choice_lists_with_escapes() {
        let ast = parse_snippet("vis: ${1|pub,pub(crate),a\\,b,c\\|d|};")
            .expect("choice snippet should parse");
        let rendered = render_snippet(&ast, &SnippetEnv::new());

        assert_eq!(rendered.text, "vis: pub;");
        assert_eq!(rendered.tabstops[0].index, 1);
        assert_eq!(
            rendered.tabstops[0].choices.as_deref(),
            Some(
                &[
                    "pub".to_string(),
                    "pub(crate)".to_string(),
                    "a,b".to_string(),
                    "c|d".to_string()
                ][..]
            )
        );
        assert_eq!(
            &rendered.text[rendered.tabstops[0].start_byte..rendered.tabstops[0].end_byte],
            "pub"
        );
    }

    #[test]
    fn parse_and_render_variables_and_fallbacks() {
        let ast = parse_snippet(
            "// $TM_FILENAME | ${TM_FILENAME} | ${TM_FILENAME_BASE:fallback} | ${MISSING:default}",
        )
        .expect("variable snippet should parse");
        let env = SnippetEnv::new().with_var("TM_FILENAME", "snippet.rs");
        let rendered = render_snippet(&ast, &env);

        assert_eq!(
            rendered.text,
            "// snippet.rs | snippet.rs | fallback | default"
        );
        assert_eq!(rendered.tabstops.len(), 1);
        assert_eq!(rendered.tabstops[0].index, 0);
    }

    #[test]
    fn unknown_variable_without_default_becomes_placeholder_tabstop() {
        let ast = parse_snippet("hello $CUSTOM_VAR!").expect("parse should succeed");
        let rendered = render_snippet(&ast, &SnippetEnv::new());

        assert_eq!(rendered.text, "hello CUSTOM_VAR!");
        assert_eq!(rendered.tabstops.len(), 2);
        assert_eq!(rendered.tabstops[0].index, 1);
        assert_eq!(
            &rendered.text[rendered.tabstops[0].start_byte..rendered.tabstops[0].end_byte],
            "CUSTOM_VAR"
        );
        assert_eq!(rendered.tabstops[1].index, 0);
    }

    #[test]
    fn parse_escaped_dollar_brace_and_backslash() {
        let ast = parse_snippet(r"cost: \$5, brace: \}, slash: \\, keep: \n, ${1:a\}b}")
            .expect("escaped snippet should parse");
        let rendered = render_snippet(&ast, &SnippetEnv::new());

        assert_eq!(
            rendered.text,
            r"cost: $5, brace: }, slash: \, keep: \n, a}b"
        );
        assert_eq!(rendered.tabstops[0].index, 1);
        assert_eq!(
            &rendered.text[rendered.tabstops[0].start_byte..rendered.tabstops[0].end_byte],
            "a}b"
        );
    }

    #[test]
    fn parse_rejects_malformed_snippets() {
        assert!(parse_snippet("${1:unclosed").is_err());
        assert!(parse_snippet("${1|a,b}").is_err());
        assert!(parse_snippet("${1||}").is_err());
        assert!(parse_snippet("trailing $").is_err());
        assert!(parse_snippet("bad $!").is_err());
    }

    #[test]
    fn session_lifecycle_expand_active_jump_and_stop() {
        let mut session = SnippetSession::new();
        assert!(!session.active(None));
        assert!(!session.active(Some(1)));
        assert!(!session.active(Some(-1)));

        let env = SnippetEnv::new();
        let (text, first) = session
            .expand("fn ${1:name}(${2:arg}) {$0}", 5, 4, &env)
            .expect("expand should succeed");

        assert_eq!(text, "fn name(arg) {}");
        assert_eq!(first.index, 1);
        assert_eq!(
            (
                first.start_row,
                first.start_col,
                first.end_row,
                first.end_col
            ),
            (5, 7, 5, 11)
        );

        assert!(session.active(None));
        assert!(session.active(Some(1)));
        assert!(!session.active(Some(-1)));
        assert_eq!(session.current_tabstop_index(), Some(1));

        let second = session.jump(1).expect("should jump to $2");
        assert_eq!(second.index, 2);
        assert_eq!(
            (
                second.start_row,
                second.start_col,
                second.end_row,
                second.end_col
            ),
            (5, 12, 5, 15)
        );
        assert!(session.active(Some(1)));
        assert!(session.active(Some(-1)));

        let back = session.jump(-1).expect("should jump back to $1");
        assert_eq!(back.index, 1);
        assert!(!session.active(Some(-1)));
        assert!(session.active(Some(1)));

        let second_again = session.jump(1).expect("should jump forward to $2");
        assert_eq!(second_again.index, 2);

        let exit = session.jump(1).expect("should jump to final $0");
        assert_eq!(exit.index, 0);
        assert_eq!(
            (exit.start_row, exit.start_col, exit.end_row, exit.end_col),
            (5, 18, 5, 18)
        );
        assert!(!session.active(None));
        assert!(!session.active(Some(1)));
        assert!(session.jump(1).is_none());

        session.stop();
        assert!(!session.active(None));
    }

    #[test]
    fn session_stop_clears_active_state() {
        let mut session = SnippetSession::new();
        session
            .expand("${1:a} ${2:b}", 0, 0, &SnippetEnv::new())
            .expect("expand should succeed");
        assert!(session.active(None));

        session.stop();
        assert!(!session.active(None));
        assert!(!session.active(Some(1)));
        assert!(session.jump(1).is_none());
    }

    #[test]
    fn session_only_zero_tabstop_stops_immediately() {
        let mut session = SnippetSession::new();
        let (text, span) = session
            .expand("plain $0text", 2, 3, &SnippetEnv::new())
            .expect("expand should succeed");

        assert_eq!(text, "plain text");
        assert_eq!(span.index, 0);
        assert_eq!((span.start_row, span.start_col), (2, 9));
        assert!(!session.active(None));
    }

    #[test]
    fn session_rejects_multiple_zero_tabstops() {
        let mut session = SnippetSession::new();
        let err = session
            .expand("$0 and $0", 0, 0, &SnippetEnv::new())
            .expect_err("multiple $0 should fail");
        assert_eq!(err, SnippetError::MultipleZeroTabstops);
    }

    #[test]
    fn linked_tabstop_synchronization_on_text_change() {
        let mut session = SnippetSession::new();
        let (text, first) = session
            .expand("fn ${1:foo}() {\n    $1();\n}$0", 10, 0, &SnippetEnv::new())
            .expect("expand should succeed");

        assert_eq!(text, "fn foo() {\n    foo();\n}");
        assert_eq!(first.index, 1);
        assert_eq!((first.start_byte, first.end_byte), (3, 6));

        // Replace "foo" (len 3) with a 7-byte identifier at (row=10, col=3).
        session.on_text_change(10, 3, 3, 7);

        let spans = session.spans().expect("session should remain active");
        let ones: Vec<&SnippetSpan> = spans.iter().filter(|s| s.index == 1).collect();
        assert_eq!(ones.len(), 2);

        // Primary $1: 3..10 on row 10, cols 3..10
        assert_eq!((ones[0].start_byte, ones[0].end_byte), (3, 10));
        assert_eq!(
            (
                ones[0].start_row,
                ones[0].start_col,
                ones[0].end_row,
                ones[0].end_col
            ),
            (10, 3, 10, 10)
        );

        // Linked $1: shifted by +4 from primary, then expanded from len 3 to len 7 -> 19..26 on row 11, cols 4..11
        assert_eq!((ones[1].start_byte, ones[1].end_byte), (19, 26));
        assert_eq!(
            (
                ones[1].start_row,
                ones[1].start_col,
                ones[1].end_row,
                ones[1].end_col
            ),
            (11, 4, 11, 11)
        );

        // $0 shifted by +4 (primary) + +4 (linked) = +8 -> from 23..23 to 31..31 on row 12, col 1
        let zero = session.jump(1).expect("should jump to $0");
        assert_eq!(zero.index, 0);
        assert_eq!((zero.start_byte, zero.end_byte), (31, 31));
        assert_eq!((zero.start_row, zero.start_col), (12, 1));
    }

    #[test]
    fn linked_tabstop_shrinking_updates_ranges() {
        let mut session = SnippetSession::new();
        session
            .expand("${1:hello} + $1", 0, 0, &SnippetEnv::new())
            .expect("expand should succeed");

        // Shrink "hello" (5 bytes) to 2 bytes ("hi")
        session.on_text_change(0, 0, 5, 2);

        let spans = session.spans().expect("session should be active");
        let ones: Vec<&SnippetSpan> = spans.iter().filter(|s| s.index == 1).collect();
        assert_eq!((ones[0].start_byte, ones[0].end_byte), (0, 2));
        assert_eq!((ones[1].start_byte, ones[1].end_byte), (5, 7));

        let zero = session.jump(1).expect("should jump to $0");
        assert_eq!((zero.start_byte, zero.end_byte), (7, 7));
    }

    #[test]
    fn byte_offset_to_pos_snaps_mid_multibyte_char() {
        // "한글" = 6 UTF-8 bytes (3 + 3); byte 1 is inside '한', byte 4 is inside '글'.
        assert_eq!(byte_offset_to_pos("한글", 2, 5, 1), (2, 5));
        assert_eq!(byte_offset_to_pos("한글", 2, 5, 4), (2, 8));
        // "🚀a" = 5 UTF-8 bytes (4 + 1); bytes 1..=3 are inside '🚀'.
        assert_eq!(byte_offset_to_pos("🚀a", 0, 0, 1), (0, 0));
        assert_eq!(byte_offset_to_pos("🚀a", 0, 0, 3), (0, 0));
        assert_eq!(byte_offset_to_pos("🚀a", 0, 0, 4), (0, 4));
    }

    #[test]
    fn on_text_change_snaps_mid_utf8_boundaries_for_hangul_and_emoji() {
        let mut hangul = SnippetSession::new();
        hangul
            .expand("${1:한글} $0", 0, 0, &SnippetEnv::new())
            .expect("expand hangul");
        // Byte col 1 is mid-'한', old_len 1 lands inside '한'; must not panic.
        hangul.on_text_change(0, 1, 1, 2);
        let spans = hangul.spans().expect("hangul session stays active");
        assert!(spans.iter().any(|s| s.index == 0));

        let mut emoji = SnippetSession::new();
        emoji
            .expand("${1:🚀✨} $0", 0, 0, &SnippetEnv::new())
            .expect("expand emoji");
        // Byte col 2 is mid-'🚀', old_len 3 lands inside '✨'; must not panic.
        emoji.on_text_change(0, 2, 3, 1);
        let spans = emoji.spans().expect("emoji session stays active");
        assert!(spans.iter().any(|s| s.index == 0));
    }
}
