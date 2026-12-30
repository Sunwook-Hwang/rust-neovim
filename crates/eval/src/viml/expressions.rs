//! Owned VimL expression AST backed by an indexed node vector.
use super::{HighlightSpan, Position, State};
use core::ffi::CStr;

mod diagnostics;
mod lexer;
mod parser;
mod quoted;

pub use quoted::Comparison;
pub(crate) use quoted::{QuotedToken, Token, TokenData, reovim_viml_quoted_string};

/// The first error of an expression: a format with `%.*s` for `argument`, the rest of the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError<'a> {
    pub message: &'static CStr,
    pub argument: &'a [u8],
}

/// Index into a parsed expression's node arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeId(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Figure {
    pub(crate) dictionary: bool,
    pub(crate) lambda: bool,
    pub(crate) identifier: bool,
    pub(crate) highlight: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Data<'a> {
    None,
    Figure(Figure),
    Variable { scope: i32, name: &'a [u8] },
    Environment(&'a [u8]),
    Option { scope: i32, name: &'a [u8] },
    Comparison(Comparison),
    Scalar(i32),
    Colon(bool),
    Integer(u64),
    Float(f64),
    Text(Vec<u8>),
}

/// One node of a parsed VimL expression.
pub struct Node<'a> {
    pub kind: i32,
    pub(crate) children: Option<NodeId>,
    pub(crate) next: Option<NodeId>,
    pub start: Position,
    pub length: usize,
    pub(crate) data: Data<'a>,
}

/// What a node holds besides its place in the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Content<'a> {
    /// A quoted string with its escapes resolved.
    Text(&'a [u8]),
    Option {
        scope: i32,
        name: &'a [u8],
    },
    Identifier {
        scope: i32,
        name: &'a [u8],
    },
    Key(&'a [u8]),
    Environment(&'a [u8]),
    Register(i32),
    /// The operator, the case rule and whether the result is inverted.
    Comparison {
        kind: i32,
        case: i32,
        inverted: bool,
    },
    Float(f64),
    Integer(u64),
    Assignment(i32),
    None,
}

impl<'a> Node<'a> {
    pub fn content(&self) -> Content<'_> {
        match (self.kind, &self.data) {
            (4, Data::Scalar(name)) => Content::Register(*name),
            (11, Data::Variable { scope, name }) => Content::Identifier {
                scope: *scope,
                name,
            },
            (12, Data::Variable { name, .. }) => Content::Key(name),
            (21, Data::Comparison(comparison)) => Content::Comparison {
                kind: comparison.kind,
                case: comparison.case,
                inverted: comparison.inverted,
            },
            (24, Data::Integer(number)) => Content::Integer(*number),
            (25, Data::Float(floating)) => Content::Float(*floating),
            (26 | 27, Data::Text(bytes)) => Content::Text(bytes),
            (26 | 27, Data::None) => Content::Text(&[]),
            (36, Data::Option { scope, name }) => Content::Option {
                scope: *scope,
                name,
            },
            (37, Data::Environment(name)) => Content::Environment(name),
            (38, Data::Scalar(kind)) => Content::Assignment(*kind),
            _ => Content::None,
        }
    }

    pub(crate) fn has_colon(&self) -> bool {
        matches!(self.data, Data::Colon(true))
    }

    pub(crate) fn figure(&self) -> Figure {
        match self.data {
            Data::Figure(figure) => figure,
            _ => Figure {
                dictionary: false,
                lambda: false,
                identifier: false,
                highlight: 0,
            },
        }
    }

    pub(crate) fn figure_mut(&mut self) -> &mut Figure {
        if !matches!(self.data, Data::Figure(_)) {
            self.data = Data::Figure(Figure {
                dictionary: false,
                lambda: false,
                identifier: false,
                highlight: 0,
            });
        }
        match &mut self.data {
            Data::Figure(figure) => figure,
            _ => unreachable!(),
        }
    }
}

/// Place of a link in [`Tree`] (root, first child, or next sibling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    Root,
    Children(NodeId),
    Next(NodeId),
}

pub(crate) struct Tree<'a> {
    nodes: Vec<Node<'a>>,
    root: Option<NodeId>,
}

impl<'a> Tree<'a> {
    pub(crate) fn new() -> Self {
        Self {
            nodes: Vec::new(),
            root: None,
        }
    }

    pub(crate) fn new_node(&mut self, kind: i32) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(Node {
            kind,
            children: None,
            next: None,
            start: Position { line: 0, column: 0 },
            length: 0,
            data: Data::None,
        });
        id
    }

    pub(crate) fn get(&self, link: Link) -> Option<NodeId> {
        match link {
            Link::Root => self.root,
            Link::Children(id) => self.nodes[id.0].children,
            Link::Next(id) => self.nodes[id.0].next,
        }
    }

    pub(crate) fn set(&mut self, link: Link, value: Option<NodeId>) {
        match link {
            Link::Root => self.root = value,
            Link::Children(id) => self.nodes[id.0].children = value,
            Link::Next(id) => self.nodes[id.0].next = value,
        }
    }

    pub(crate) fn node(&self, id: NodeId) -> &Node<'a> {
        &self.nodes[id.0]
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node<'a> {
        &mut self.nodes[id.0]
    }

    pub(crate) fn node_at(&self, link: Link) -> &Node<'a> {
        let id = self.get(link).expect("populated AST link");
        &self.nodes[id.0]
    }

    pub(crate) fn node_at_mut(&mut self, link: Link) -> &mut Node<'a> {
        let id = self.get(link).expect("populated AST link");
        &mut self.nodes[id.0]
    }
}

/// An expression parsed from `'a`. It owns the tree, whose nodes also borrow slices from `source`.
pub struct Parsed<'a> {
    pub error: Option<ParseError<'a>>,
    /// Empty unless asked for.
    pub highlights: Vec<HighlightSpan>,
    /// The number of source bytes the parser consumed.
    pub length: usize,
    tree: Tree<'a>,
}

/// Sibling iterator over the direct children of a node in [`Parsed`].
pub struct Children<'t, 'a> {
    tree: &'t Tree<'a>,
    next: Option<NodeId>,
}

impl<'t, 'a> Iterator for Children<'t, 'a> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let id = self.next?;
        self.next = self.tree.node(id).next;
        Some(id)
    }
}

impl<'a> Parsed<'a> {
    pub fn parse(source: &'a [u8], flags: i32, highlight: bool) -> Self {
        parser::parse_expression(source, flags, highlight)
    }

    pub fn root(&self) -> Option<NodeId> {
        self.tree.root
    }

    pub fn node(&self, id: NodeId) -> &Node<'a> {
        self.tree.node(id)
    }

    pub fn children(&self, id: NodeId) -> Children<'_, 'a> {
        Children {
            tree: &self.tree,
            next: self.tree.node(id).children,
        }
    }
}

pub(crate) fn scale(num: f64, base: u8, exponent: u64, negative: bool) -> f64 {
    if num == 0.0 || exponent == 0 {
        return num;
    }
    let mut exp = exponent;
    let mut power = f64::from(base);
    let mut result = num;
    while exp != 0 {
        if exp & 1 != 0 {
            if negative {
                result /= power;
            } else {
                result *= power;
            }
        }
        exp >>= 1;
        power *= power;
    }
    result
}

pub(crate) fn shift_position(position: Position, shift: usize) -> Position {
    Position {
        line: position.line,
        column: position.column.wrapping_add(shift),
    }
}

pub(crate) fn set_error<'a>(
    line: Option<&'a [u8]>,
    error: &mut Option<ParseError<'a>>,
    message: &'static CStr,
    column: usize,
) {
    if error.is_some() {
        return;
    }
    let argument = line.and_then(|bytes| bytes.get(column..)).unwrap_or(&[]);
    *error = Some(ParseError { message, argument });
}

const NODE_PROPERTIES: [(i32, i32); 39] = [
    (0, 110),  // kExprNodeMissing
    (13, 110), // kExprNodeOpMissing
    (8, 114),  // kExprNodeTernary
    (7, 114),  // kExprNodeTernaryValue
    (16, 110), // kExprNodeRegister
    (2, 110),  // kExprNodeSubscript
    (2, 110),  // kExprNodeListLiteral
    (14, 110), // kExprNodeUnaryPlus
    (12, 108), // kExprNodeBinaryPlus
    (2, 110),  // kExprNodeNested
    (2, 110),  // kExprNodeCall
    (16, 110), // kExprNodePlainIdentifier
    (16, 110), // kExprNodePlainKey
    (16, 108), // kExprNodeComplexIdentifier
    (2, 108),  // kExprNodeUnknownFigure
    (2, 110),  // kExprNodeLambda
    (2, 110),  // kExprNodeDictLiteral
    (1, 108),  // kExprNodeCurlyBracesIdentifier
    (5, 114),  // kExprNodeComma
    (6, 110),  // kExprNodeColon
    (4, 110),  // kExprNodeArrow
    (11, 114), // kExprNodeComparison
    (12, 108), // kExprNodeConcat
    (15, 108), // kExprNodeConcatOrSubscript
    (16, 110), // kExprNodeInteger
    (16, 110), // kExprNodeFloat
    (16, 110), // kExprNodeSingleQuotedString
    (16, 110), // kExprNodeDoubleQuotedString
    (9, 108),  // kExprNodeOr
    (10, 108), // kExprNodeAnd
    (14, 110), // kExprNodeUnaryMinus
    (12, 108), // kExprNodeBinaryMinus
    (14, 110), // kExprNodeNot
    (13, 108), // kExprNodeMultiplication
    (13, 108), // kExprNodeDivision
    (13, 108), // kExprNodeMod
    (16, 110), // kExprNodeOption
    (16, 110), // kExprNodeEnvironment
    (3, 108),  // kExprNodeAssignment
];

pub(crate) fn node_level(kind: i32) -> i32 {
    NODE_PROPERTIES[kind as usize].0
}

/// The operand at `slot`. A wrong closing bracket, as in ",}", leaves an operator without one: it gets a
/// `Missing` node in front of `operator`.
fn operand(tree: &mut Tree, slot: Link, operator: NodeId) -> NodeId {
    if let Some(node) = tree.get(slot) {
        return node;
    }
    let node = tree.new_node(0);
    tree.node_mut(node).start = tree.node(operator).start;
    tree.set(slot, Some(node));
    node
}

pub(crate) fn binary_operator<'a>(
    state: &State<'a>,
    tree: &mut Tree<'a>,
    stack: &mut Vec<Link>,
    operator: NodeId,
    wanted: &mut i32,
    error: &mut Option<ParseError<'a>>,
) -> bool {
    let op_kind = tree.node(operator).kind;
    let level = if matches!(op_kind, 5 | 10) {
        15
    } else {
        node_level(op_kind)
    };
    let mut top_link: Option<Link> = None;
    let mut top = NodeId(0);
    let mut top_level = 0;
    let mut top_ass = 0;
    loop {
        let new_link = stack[stack.len() - 1];
        let new_top = tree.get(new_link).expect("populated AST link");
        let (new_level, new_ass) = NODE_PROPERTIES[tree.node(new_top).kind as usize];
        if top_link.is_some()
            && (level > new_level || (level == new_level && new_ass == i32::from(b'n')))
        {
            break;
        }
        stack.pop();
        top_link = Some(new_link);
        top = new_top;
        top_level = new_level;
        top_ass = new_ass;
        if level == top_level && top_ass == i32::from(b'r') || stack.is_empty() {
            break;
        }
    }
    let top_link = top_link.expect("non-empty parser stack");
    let mut result = true;
    if top_ass == i32::from(b'l') || top_level != level {
        tree.set(top_link, Some(operator));
        tree.node_mut(operator).children = Some(top);
        stack.push(top_link);
        stack.push(Link::Next(top));
    } else {
        let first_child = operand(tree, Link::Children(top), operator);
        let second_child = operand(tree, Link::Next(first_child), operator);
        tree.node_mut(operator).children = Some(second_child);
        tree.node_mut(first_child).next = Some(operator);
        stack.push(top_link);
        stack.push(Link::Next(first_child));
        stack.push(Link::Next(second_child));
        if op_kind == 21 {
            let start = tree.node(operator).start;
            set_error(
                state.line_bytes(start.line),
                error,
                c"E15: Operator is not associative: %.*s",
                start.column,
            );
            result = false;
        }
    }
    *wanted = 1;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_error_records_first_error_and_handles_empty_or_missing_lines() {
        let line = b"a + b";
        let mut err = None;
        set_error(Some(line), &mut err, c"E15: first", 2);
        assert_eq!(
            err,
            Some(ParseError {
                message: c"E15: first",
                argument: b"+ b",
            })
        );

        // Subsequent calls must not overwrite the first recorded error.
        set_error(Some(line), &mut err, c"E15: second", 0);
        assert_eq!(
            err,
            Some(ParseError {
                message: c"E15: first",
                argument: b"+ b",
            })
        );

        let mut eoc_err = None;
        set_error(None, &mut eoc_err, c"E15: first", 0);
        assert_eq!(
            eoc_err,
            Some(ParseError {
                message: c"E15: first",
                argument: b"",
            })
        );
    }

    #[test]
    fn invalid_option_preserves_scope_highlights_for_scoped_and_unscoped() {
        let scoped = Parsed::parse(b"&l:1", 0, true);
        let err = scoped.error.expect("E112 error");
        assert_eq!(err.message, c"E112: Option name missing: %.*s");
        assert_eq!(err.argument, b"&l:1");
        let groups: Vec<_> = scoped
            .highlights
            .iter()
            .map(|h| (h.start.column, h.end, h.group))
            .collect();
        assert_eq!(
            groups,
            vec![
                (0, 1, c"NvimInvalidOptionSigil"),
                (1, 2, c"NvimInvalidOptionScope"),
                (2, 3, c"NvimInvalidOptionScopeDelimiter"),
                (3, 4, c"NvimInvalidNumber"),
            ]
        );
        let root = scoped.root().expect("root");
        let first_child = scoped.children(root).next().expect("option node");
        assert_eq!(
            scoped.node(first_child).content(),
            Content::Option {
                scope: i32::from(b'l'),
                name: b"",
            }
        );

        let unscoped = Parsed::parse(b"&1", 0, true);
        let groups: Vec<_> = unscoped
            .highlights
            .iter()
            .map(|h| (h.start.column, h.end, h.group))
            .collect();
        assert_eq!(
            groups,
            vec![
                (0, 1, c"NvimInvalidOptionSigil"),
                (1, 2, c"NvimInvalidNumber")
            ]
        );
    }
}
