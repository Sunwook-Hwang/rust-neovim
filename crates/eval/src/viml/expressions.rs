//! Expression AST ownership uses the shared inline vector and parser reader.
use super::*;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StringValue {
    pub value: *mut u8,
    pub size: usize,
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
    pub scope: i32,
    pub identifier: *const u8,
    pub length: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Environment {
    pub identifier: *const u8,
    pub length: usize,
}
#[repr(C)]
pub union Data {
    pub figure: Figure,
    pub variable: Variable,
    pub environment: Environment,
    pub option: quoted::OptionToken,
    pub comparison: quoted::Comparison,
    pub scalar: i32,
    pub colon: bool,
    pub number: u64,
    pub string: StringValue,
    pub raw: [MaybeUninit<u64>; 3],
}
#[repr(C)]
pub struct Node {
    pub kind: i32,
    pub children: *mut Node,
    pub next: *mut Node,
    pub start: Position,
    pub length: usize,
    pub data: Data,
}
#[repr(C)]
pub struct Error {
    pub message: *const u8,
    pub argument: *const u8,
    pub length: i32,
}
#[repr(C)]
pub struct Ast {
    pub error: Error,
    pub root: *mut Node,
}
pub(crate) fn reovim_viml_scale(num: f64, base: u8, exponent: u64, negative: bool) -> f64 {
    if num == 0.0 || exponent == 0 {
        return num;
    }
    crate::viml::retired::reovim_viml_check(base != 0);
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
pub(crate) fn reovim_viml_new_node(kind: i32) -> *mut Node {
    // SAFETY: `xmalloc` returns valid storage for `Node`, which we fully initialize before returning.
    unsafe {
        let node = crate::allocation::xmalloc(size_of::<Node>()).cast::<Node>();
        ptr::write(
            node,
            Node {
                kind,
                children: ptr::null_mut(),
                next: ptr::null_mut(),
                start: Position { line: 0, column: 0 },
                length: 0,
                data: Data {
                    raw: [MaybeUninit::new(0); 3],
                },
            },
        );
        node
    }
}
/// # Safety
/// AST is acyclic, owns all nodes and only string nodes own their data allocation.
pub unsafe fn reovim_viml_free_ast(mut ast: Ast) {
    // SAFETY: Caller guarantees `ast` is acyclic and owns all nodes and string buffers.
    unsafe {
        let mut stack: Vec<*mut *mut Node> = Vec::with_capacity(16);
        stack.push(ptr::addr_of_mut!(ast.root));
        while let Some(&current) = stack.last() {
            if false {
                for &item in &stack[..stack.len() - 1] {
                    crate::viml::retired::reovim_viml_check(*item != *current);
                }
            }
            if (*current).is_null() {
                crate::viml::retired::reovim_viml_check(stack.len() == 1);
                stack.pop();
            } else if !(*(*current)).children.is_null() {
                if false {
                    let maximum = *(&raw const crate::viml::expressions::retired::node_maxchildren
                        as *const u8)
                        .add((*(*current)).kind as usize);
                    crate::viml::retired::reovim_viml_check(maximum > 0);
                    crate::viml::retired::reovim_viml_check(maximum <= 2);
                    let child = (*(*current)).children;
                    crate::viml::retired::reovim_viml_check(if maximum == 1 {
                        (*child).next.is_null()
                    } else {
                        (*child).next.is_null() || (*(*child).next).next.is_null()
                    });
                }
                stack.push(ptr::addr_of_mut!((*(*current)).children));
            } else if !(*(*current)).next.is_null() {
                stack.push(ptr::addr_of_mut!((*(*current)).next));
            } else {
                stack.pop();
                if matches!((*(*current)).kind, 26 | 27) {
                    crate::allocation::xfree((*(*current)).data.string.value.cast());
                }
                crate::allocation::xfree((*current).cast());
                *current = ptr::null_mut();
            }
        }
    }
}
pub(crate) fn reovim_viml_shift_position(position: Position, shift: usize) -> Position {
    Position {
        line: position.line,
        column: position.column.wrapping_add(shift),
    }
}
pub(crate) fn reovim_viml_set_error(
    line: Option<&[u8]>,
    error: &mut Error,
    message: *const u8,
    column: usize,
) {
    if !error.message.is_null() {
        return;
    }
    error.message = message;
    match line {
        None => {
            error.length = 0usize.wrapping_sub(column) as i32;
            error.argument = ptr::null();
        }
        Some(bytes) => {
            error.length = bytes.len().wrapping_sub(column) as i32;
            error.argument = bytes.get(column..).map_or(ptr::null(), <[u8]>::as_ptr);
        }
    }
}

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
pub use quoted::Token;
pub(crate) use quoted::reovim_viml_quoted_string;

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

pub(crate) fn reovim_viml_node_level(kind: i32) -> i32 {
    NODE_PROPERTIES[kind as usize].0
}
pub(crate) fn reovim_viml_assignment_parse(kind: i32) -> bool {
    matches!(kind, 2 | 3)
}
/// # Safety
/// Stack contains initialized, acyclic AST links. New operator is uniquely owned.
pub(crate) unsafe fn reovim_viml_binary_operator(
    state: &State,
    stack: &mut Vec<*mut *mut Node>,
    operator: *mut Node,
    wanted: &mut i32,
    error: &mut Error,
) -> bool {
    // SAFETY: Caller guarantees `stack` holds valid acyclic AST links, `operator` is uniquely owned, and `state` is valid.
    unsafe {
        crate::viml::retired::reovim_viml_check(!stack.is_empty());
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
            let new_link = stack[stack.len() - 1];
            let new_top = *new_link;
            crate::viml::retired::reovim_viml_check(!new_top.is_null());
            let (new_level, new_ass) = NODE_PROPERTIES[(*new_top).kind as usize];
            if !top_link.is_null()
                && (level > new_level || (level == new_level && new_ass == i32::from(b'n')))
            {
                break;
            }
            stack.pop();
            top_link = new_link;
            top = new_top;
            top_level = new_level;
            top_ass = new_ass;
            if level == top_level && top_ass == i32::from(b'r') || stack.is_empty() {
                break;
            }
        }
        let mut result = true;
        if top_ass == i32::from(b'l') || top_level != level {
            *top_link = operator;
            (*operator).children = top;
            crate::viml::retired::reovim_viml_check((*top).next.is_null());
            stack.push(top_link);
            stack.push(ptr::addr_of_mut!((*top).next));
        } else {
            crate::viml::retired::reovim_viml_check(
                top_level == level && top_ass == i32::from(b'r'),
            );
            crate::viml::retired::reovim_viml_check(
                !(*top).children.is_null() && !(*(*top).children).next.is_null(),
            );
            (*operator).children = (*(*top).children).next;
            (*(*top).children).next = operator;
            crate::viml::retired::reovim_viml_check((*(*operator).children).next.is_null());
            stack.push(top_link);
            stack.push(ptr::addr_of_mut!((*(*top).children).next));
            stack.push(ptr::addr_of_mut!((*(*operator).children).next));
            if (*operator).kind == 21 {
                let start = (*operator).start;
                let line = *state.reader.lines.items.add(start.line);
                let line_bytes = if line.data.is_null() {
                    None
                } else {
                    Some(core::slice::from_raw_parts(line.data, line.size))
                };
                reovim_viml_set_error(
                    line_bytes,
                    error,
                    crate::viml::retired::reovim_text_gettext(
                        c"E15: Operator is not associative: %.*s",
                    ),
                    start.column,
                );
                result = false;
            }
        }
        *wanted = 1;
        result
    }
}

mod lexer;
pub(crate) use lexer::reovim_viml_next_token;

mod diagnostics;

mod parser;
pub mod retired;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_error_records_first_error_and_handles_empty_or_missing_lines() {
        let line = b"a + b";
        let mut err = Error {
            message: ptr::null(),
            argument: ptr::null(),
            length: 0,
        };
        let msg = c"E15: first".as_ptr().cast();
        reovim_viml_set_error(Some(line), &mut err, msg, 2);
        assert_eq!(err.message, msg);
        assert_eq!(err.length, 3);
        assert_eq!(err.argument, line[2..].as_ptr());

        // Subsequent calls must not overwrite the first recorded error.
        reovim_viml_set_error(Some(line), &mut err, c"E15: second".as_ptr().cast(), 0);
        assert_eq!(err.message, msg);
        assert_eq!(err.length, 3);

        let mut eoc_err = Error {
            message: ptr::null(),
            argument: ptr::null(),
            length: 0,
        };
        reovim_viml_set_error(None, &mut eoc_err, msg, 0);
        assert_eq!(eoc_err.message, msg);
        assert_eq!(eoc_err.length, 0);
        assert!(eoc_err.argument.is_null());
    }
}
