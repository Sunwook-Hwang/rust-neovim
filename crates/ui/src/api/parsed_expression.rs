//! A parsed expression as an owner with safe views of its tree.
use crate::viml::{
    self, Highlight, Line, Position, State, Vector,
    expressions::{Ast, Error, Node, Variable, reovim_viml_free_ast, reovim_viml_parse},
};
use core::{ffi::CStr, marker::PhantomData, mem::MaybeUninit, ptr};

/// The first error of an expression: a format with `%.*s` for `argument`, the rest of the source.
pub(super) struct ParseError<'a> {
    pub(super) message: &'static CStr,
    pub(super) argument: &'a [u8],
}

/// Part of a line and the highlight group that the parser gave it.
pub(super) struct HighlightSpan {
    pub(super) start: Position,
    pub(super) end: usize,
    pub(super) group: &'static CStr,
}

/// An expression parsed from `'a`. It owns the tree, whose nodes also refer to the source.
pub(super) struct Parsed<'a> {
    pub(super) error: Option<ParseError<'a>>,
    /// Empty unless asked for.
    pub(super) highlights: Vec<HighlightSpan>,
    /// The number of source bytes the parser consumed.
    pub(super) length: usize,
    root: *mut Node,
}

impl<'a> Parsed<'a> {
    pub(super) fn new(source: &'a [u8], flags: i32, highlight: bool) -> Self {
        let lines = [
            Line {
                data: source.as_ptr(),
                size: source.len(),
                allocated: false,
            },
            Line {
                data: ptr::null(),
                size: 0,
                allocated: false,
            },
        ];
        let mut line_cursor = lines.as_ptr();
        let mut colors = MaybeUninit::<Vector<Highlight, 16>>::uninit();
        let mut state = MaybeUninit::<State>::uninit();
        let colors = colors.as_mut_ptr();
        let state = state.as_mut_ptr();
        // SAFETY: the parser state, its colours and the line cursor stay in place and live until
        // `reovim_viml_destroy`. Messages and group names are static, and the argument of an error
        // is a part of `source`.
        unsafe {
            viml::initialize(colors);
            viml::reovim_viml_init(
                state,
                viml::reovim_viml_simple_line,
                ptr::addr_of_mut!(line_cursor).cast(),
                if highlight { colors } else { ptr::null_mut() },
            );
            let Ast { error, root } = reovim_viml_parse(state, flags);
            let error = (!error.message.is_null()).then(|| ParseError {
                message: CStr::from_ptr(error.message.cast()),
                argument: match usize::try_from(error.length) {
                    Ok(length) if !error.argument.is_null() => {
                        core::slice::from_raw_parts(error.argument, length)
                    }
                    _ => &[],
                },
            });
            let highlights = (0..(*colors).size)
                .map(|i| {
                    let Highlight { start, end, group } = *(*colors).items.add(i);
                    HighlightSpan {
                        start,
                        end,
                        group: CStr::from_ptr(group.cast()),
                    }
                })
                .collect();
            let end = (*state).position;
            viml::destroy(colors);
            viml::reovim_viml_destroy(state);
            Self {
                error,
                highlights,
                length: if end.line == 1 {
                    source.len()
                } else {
                    end.column
                },
                root,
            }
        }
    }

    pub(super) fn root(&self) -> Option<&Node> {
        Siblings {
            next: self.root,
            tree: PhantomData,
        }
        .next()
    }
}

impl Drop for Parsed<'_> {
    fn drop(&mut self) {
        let ast = Ast {
            error: Error {
                message: ptr::null(),
                argument: ptr::null(),
                length: 0,
            },
            root: self.root,
        };
        // SAFETY: the parser returned this tree to `self` alone, and no view of it is left.
        unsafe { reovim_viml_free_ast(ast) }
    }
}

/// A node and the siblings after it.
struct Siblings<'a> {
    next: *const Node,
    tree: PhantomData<&'a Node>,
}

impl<'a> Iterator for Siblings<'a> {
    type Item = &'a Node;

    fn next(&mut self) -> Option<&'a Node> {
        // SAFETY: the links of a tree are null or name live nodes, and the tree is borrowed for `'a`.
        let node = unsafe { self.next.as_ref()? };
        self.next = node.next;
        Some(node)
    }
}

/// What a node holds besides its place in the source.
pub(super) enum Content<'a> {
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

pub(super) fn children(node: &Node) -> impl Iterator<Item = &Node> {
    Siblings {
        next: node.children,
        tree: PhantomData,
    }
}

impl<'a> Content<'a> {
    pub(super) fn of(node: &'a Node) -> Self {
        // SAFETY: the parser initializes the payload that belongs to the kind of a node. A text is
        // null or `length` bytes of the source or of the node's own string.
        unsafe {
            let text = |data: *const u8, length: usize| {
                if data.is_null() || length == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(data, length)
                }
            };
            match node.kind {
                4 => Self::Register(node.data.scalar),
                11 => {
                    let Variable {
                        scope,
                        identifier,
                        length,
                    } = node.data.variable;
                    Self::Identifier {
                        scope,
                        name: text(identifier, length),
                    }
                }
                12 => {
                    let key = node.data.variable;
                    Self::Key(text(key.identifier, key.length))
                }
                21 => {
                    let comparison = node.data.comparison;
                    Self::Comparison {
                        kind: comparison.kind,
                        case: comparison.case,
                        inverted: comparison.inverted,
                    }
                }
                24 => Self::Integer(node.data.number),
                25 => Self::Float(f64::from_bits(node.data.number)),
                26 | 27 => {
                    let string = node.data.string;
                    Self::Text(text(string.value, string.size))
                }
                36 => {
                    let option = node.data.option;
                    Self::Option {
                        scope: option.scope,
                        name: text(option.name, option.length),
                    }
                }
                37 => {
                    let variable = node.data.environment;
                    Self::Environment(text(variable.identifier, variable.length))
                }
                38 => Self::Assignment(node.data.scalar),
                _ => Self::None,
            }
        }
    }
}
