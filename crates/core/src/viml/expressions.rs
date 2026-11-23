//! Expression AST ownership uses the shared inline vector and parser reader.
use super::*;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StringValue {
    pub(crate) value: *mut u8,
    pub(crate) size: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Figure {
    dictionary: bool,
    lambda: bool,
    identifier: bool,
    highlight: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Variable {
    pub(crate) scope: i32,
    pub(crate) identifier: *const u8,
    pub(crate) length: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Environment {
    pub(crate) identifier: *const u8,
    pub(crate) length: usize,
}
#[repr(C)]
pub union Data {
    pub(crate) figure: Figure,
    pub(crate) variable: Variable,
    pub(crate) environment: Environment,
    pub(crate) option: quoted::OptionToken,
    pub(crate) comparison: quoted::Comparison,
    pub(crate) scalar: i32,
    pub(crate) colon: bool,
    pub(crate) number: u64,
    pub(crate) string: StringValue,
    pub(crate) raw: [MaybeUninit<u64>; 3],
}
#[repr(C)]
pub struct Node {
    pub(crate) kind: i32,
    pub(crate) children: *mut Node,
    pub(crate) next: *mut Node,
    pub(crate) start: Position,
    pub(crate) length: usize,
    pub(crate) data: Data,
}
#[repr(C)]
pub struct Error {
    pub(crate) message: *const u8,
    pub(crate) argument: *const u8,
    pub(crate) length: i32,
}
#[repr(C)]
pub struct Ast {
    pub(crate) error: Error,
    pub(crate) root: *mut Node,
}
#[repr(C)]
pub struct Host {
    reader: *const super::Host,
    max_children: *const u8,
    debug_checks: bool,
    keys: *const crate::keycodes::KeyHost,
    translate: unsafe extern "C" fn(*const u8) -> *const u8,
    debug_stream: unsafe extern "C" fn() -> *mut c_void,
    node_names: *const *const u8,
}
/// # Safety
/// Base is nonzero unless the original zero-value or zero-exponent shortcut applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_scale(
    num: f64,
    base: u8,
    exponent: u64,
    negative: bool,
    host: *const Host,
) -> f64 {
    unsafe {
        if num == 0.0 || exponent == 0 {
            return num;
        }
        ((*(*host).reader).check)(base != 0);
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
}
/// # Safety
/// The caller initializes remaining span/payload fields before reading them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_new_node(kind: i32, host: *const Host) -> *mut Node {
    unsafe {
        let node = ((*(*host).reader).malloc)(size_of::<Node>()).cast::<Node>();
        ptr::write(ptr::addr_of_mut!((*node).kind), kind);
        ptr::write(ptr::addr_of_mut!((*node).children), ptr::null_mut());
        ptr::write(ptr::addr_of_mut!((*node).next), ptr::null_mut());
        node
    }
}
/// # Safety
/// AST is acyclic, owns all nodes and only string nodes own their data allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_free_ast(mut ast: Ast, host: *const Host) {
    unsafe {
        let h = &*host;
        let reader = &*h.reader;
        let mut storage = MaybeUninit::<Vector<*mut *mut Node, 16>>::uninit();
        let stack = storage.as_mut_ptr();
        initialize(stack);
        push(stack, ptr::addr_of_mut!(ast.root), reader);
        while (*stack).size != 0 {
            let current = *(*stack).items.add((*stack).size - 1);
            if h.debug_checks {
                for index in 0..(*stack).size - 1 {
                    (reader.check)(**(*stack).items.add(index) != *current);
                }
            }
            if (*current).is_null() {
                (reader.check)((*stack).size == 1);
                (*stack).size -= 1;
            } else if !(*(*current)).children.is_null() {
                if h.debug_checks {
                    let maximum = *h.max_children.add((*(*current)).kind as usize);
                    (reader.check)(maximum > 0);
                    (reader.check)(maximum <= 2);
                    let child = (*(*current)).children;
                    (reader.check)(if maximum == 1 {
                        (*child).next.is_null()
                    } else {
                        (*child).next.is_null() || (*(*child).next).next.is_null()
                    });
                }
                push(stack, ptr::addr_of_mut!((*(*current)).children), reader);
            } else if !(*(*current)).next.is_null() {
                push(stack, ptr::addr_of_mut!((*(*current)).next), reader);
            } else {
                (*stack).size -= 1;
                if matches!((*(*current)).kind, 26 | 27) {
                    (reader.free)((*(*current)).data.string.value.cast());
                }
                (reader.free)((*current).cast());
                *current = ptr::null_mut();
            }
        }
        destroy(stack, reader);
    }
}
/// # Safety
/// Position is an initialized Native value; columns use unsigned wrapping arithmetic.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_shift_position(position: Position, shift: usize) -> Position {
    Position {
        line: position.line,
        column: position.column.wrapping_add(shift),
    }
}
/// # Safety
/// Position is an initialized Native value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_recolumn(position: Position, column: usize) -> Position {
    Position {
        line: position.line,
        column,
    }
}
/// # Safety
/// Start points into a parser reader line; error text retains its original borrowed lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_set_error(
    state: *const State,
    error: *mut Error,
    message: *const u8,
    start: Position,
) {
    unsafe {
        if !(*error).message.is_null() {
            return;
        }
        let line = *(*state).reader.lines.items.add(start.line);
        (*error).message = message;
        (*error).length = line.size.wrapping_sub(start.column) as i32;
        (*error).argument = if line.data.is_null() {
            ptr::null()
        } else {
            line.data.add(start.column)
        };
    }
}

crate::foundations::layout!(
    reovim_final_layout_14,
    Host {
        reader,
        max_children,
        debug_checks,
        keys,
        translate,
        debug_stream,
        node_names
    }
);

crate::foundations::layout!(
    reovim_final_layout_53,
    Node {
        kind,
        children,
        next,
        start,
        length,
        data
    }
);

crate::foundations::layout!(
    reovim_final_layout_54,
    Error {
        message,
        argument,
        length
    }
);

crate::foundations::layout!(reovim_final_layout_55, Ast { error, root });

mod quoted;
pub use quoted::{Token, reovim_viml_quoted_string};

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

/// # Safety
/// Kind is one of the original ExprASTNodeType values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_node_level(kind: i32) -> i32 {
    NODE_PROPERTIES[kind as usize].0
}
/// # Safety
/// Kind is one of the original ExprASTNodeType values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_node_associativity(kind: i32) -> i32 {
    NODE_PROPERTIES[kind as usize].1
}
/// # Safety
/// Parse type is an initialized original enum value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_assignment_parse(kind: i32) -> bool {
    matches!(kind, 2 | 3)
}
/// # Safety
/// Stack contains initialized, acyclic AST links. New operator is uniquely owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viml_binary_operator(
    state: *const State,
    stack: *mut Vector<*mut *mut Node, 16>,
    operator: *mut Node,
    wanted: *mut i32,
    error: *mut Error,
    host: *const Host,
) -> bool {
    unsafe {
        let h = &*host;
        let reader = &*h.reader;
        (reader.check)((*stack).size != 0);
        let level = if matches!((*operator).kind, 5 | 10) {
            15
        } else {
            reovim_viml_node_level((*operator).kind)
        };
        let mut top_link = ptr::null_mut::<*mut Node>();
        let mut top = ptr::null_mut::<Node>();
        let mut top_level = 0;
        let mut top_ass = 0;
        loop {
            let new_link = *(*stack).items.add((*stack).size - 1);
            let new_top = *new_link;
            (reader.check)(!new_top.is_null());
            let (new_level, new_ass) = NODE_PROPERTIES[(*new_top).kind as usize];
            if !top_link.is_null()
                && (level > new_level || (level == new_level && new_ass == i32::from(b'n')))
            {
                break;
            }
            (*stack).size -= 1;
            top_link = new_link;
            top = new_top;
            top_level = new_level;
            top_ass = new_ass;
            if level == top_level && top_ass == i32::from(b'r') || (*stack).size == 0 {
                break;
            }
        }
        let mut result = true;
        if top_ass == i32::from(b'l') || top_level != level {
            *top_link = operator;
            (*operator).children = top;
            (reader.check)((*top).next.is_null());
            push(stack, top_link, reader);
            push(stack, ptr::addr_of_mut!((*top).next), reader);
        } else {
            (reader.check)(top_level == level && top_ass == i32::from(b'r'));
            (reader.check)(!(*top).children.is_null() && !(*(*top).children).next.is_null());
            (*operator).children = (*(*top).children).next;
            (*(*top).children).next = operator;
            (reader.check)((*(*operator).children).next.is_null());
            push(stack, top_link, reader);
            push(stack, ptr::addr_of_mut!((*(*top).children).next), reader);
            push(
                stack,
                ptr::addr_of_mut!((*(*operator).children).next),
                reader,
            );
            if (*operator).kind == 21 {
                reovim_viml_set_error(
                    state,
                    error,
                    (h.translate)(c"E15: Operator is not associative: %.*s".as_ptr().cast()),
                    (*operator).start,
                );
                result = false;
            }
        }
        *wanted = 1;
        result
    }
}

mod lexer;
pub use lexer::reovim_viml_next_token;

mod diagnostics;
pub use diagnostics::{reovim_viml_character_string, reovim_viml_token_string};

pub use diagnostics::{reovim_viml_debug_node, reovim_viml_debug_stack, reovim_viml_debug_token};

mod parser;
mod retired;
pub use parser::reovim_viml_parse;

crate::foundations::layout!(
    reovim_parser_figure_layout,
    Figure {
        dictionary,
        lambda,
        identifier,
        highlight
    }
);
crate::foundations::layout!(
    reovim_parser_variable_layout,
    Variable {
        scope,
        identifier,
        length
    }
);
crate::foundations::layout!(
    reovim_parser_environment_layout,
    Environment { identifier, length }
);
