//! AST assembly owns explicit stacks and keeps parser recovery/precedence order.
use super::*;
fn stack_last<T: Copy>(stack: &[T]) -> T {
    stack[stack.len() - 1]
}
fn stack_back<T: Copy>(stack: &[T], offset: usize) -> T {
    stack[stack.len() - 1 - offset]
}
fn stack_pop<T>(stack: &mut Vec<T>) -> T {
    stack.pop().expect("non-empty parser stack")
}
/// # Safety
/// State reader, allocator and host tables are initialized. Returned AST owns all
/// nodes and decoded string storage until reovim_viml_free_ast is called.
// Recovery macros retain Native invalid-state updates, including dead stores
// after a branch has emitted its final highlight.
#[allow(unused_assignments)]
pub unsafe fn reovim_viml_parse(state: *mut State, flags: i32) -> Ast {
    // SAFETY: Caller guarantees `state` is initialized and valid for the duration of parsing.
    unsafe {
        let mut ast = Ast {
            error: Error {
                message: ptr::null(),
                argument: ptr::null(),
                length: 0,
            },
            root: ptr::null_mut(),
        };
        let mut stack: Vec<*mut *mut Node> = Vec::with_capacity(16);
        stack.push(ptr::addr_of_mut!(ast.root));
        let mut types: Vec<i32> = Vec::with_capacity(4);
        types.push(0);
        if flags & 4 != 0 {
            types.push(2);
        }
        let mut wanted = 1;
        let mut previous = Token {
            start: Position { line: 0, column: 0 },
            length: 0,
            kind: 1,
            data: quoted::TokenData {
                raw: [core::mem::MaybeUninit::new(0); 3],
            },
        };
        let mut highlighted_spacing = false;
        let mut lambda = ptr::null_mut::<Node>();
        let mut assignment_level = 0;
        'parse: loop {
            let concat_key = wanted == 1 && stack.len() > 1 && (**stack_back(&stack, 1)).kind == 23;
            let extra = 1
                | if flags & 2 != 0 { 16 } else { 0 }
                | if wanted == 1
                    && (stack.len() == 1 || !matches!((**stack_back(&stack, 1)).kind, 22 | 23))
                {
                    4
                } else {
                    0
                };
            let mut token =
                reovim_viml_next_token(&mut *state, if wanted == 1 { 8 } else { 2 } | extra);
            if token.kind == 3 {
                break;
            }
            let mut token_kind = token.kind;
            let token_invalid = token_kind == 0;
            let mut invalid = token_invalid;
            'process: loop {
                macro_rules! cstr_lit {
                    ($s:expr) => {
                        const {
                            match core::ffi::CStr::from_bytes_with_nul($s.as_bytes()) {
                                Ok(c) => c,
                                Err(_) => panic!("invalid highlight group CStr"),
                            }
                        }
                    };
                }
                macro_rules! group {
                    ($name:literal) => {
                        if invalid {
                            cstr_lit!(concat!("NvimInvalid", $name, "\0"))
                        } else {
                            cstr_lit!(concat!("Nvim", $name, "\0"))
                        }
                    };
                }
                macro_rules! mark {
                    ($name:literal) => {
                        super::super::reovim_viml_highlight(
                            &mut *state,
                            token.start,
                            token.length,
                            group!($name),
                        )
                    };
                }
                macro_rules! mark_span {
                    ($position:expr,$length:expr,$name:literal) => {
                        super::super::reovim_viml_highlight(
                            &mut *state,
                            $position,
                            $length,
                            group!($name),
                        )
                    };
                }
                macro_rules! error_at {
                    ($message:expr,$position:expr) => {{
                        invalid = true;
                        let pos = $position;
                        let err_line = *(*state).reader.lines.items.add(pos.line);
                        let err_bytes = if err_line.data.is_null() {
                            None
                        } else {
                            Some(core::slice::from_raw_parts(err_line.data, err_line.size))
                        };
                        reovim_viml_set_error(
                            err_bytes,
                            &mut ast.error,
                            crate::viml::retired::reovim_text_gettext($message),
                            pos.column,
                        );
                    }};
                }
                macro_rules! error {
                    ($message:expr) => {
                        error_at!($message, token.start)
                    };
                }
                macro_rules! new {
                    ($kind:expr) => {{
                        let node = reovim_viml_new_node($kind);
                        (*node).start = token.start;
                        (*node).length = token.length;
                        if previous.kind == 2 {
                            (*node).start = previous.start;
                            (*node).length += previous.length;
                        }
                        node
                    }};
                }
                macro_rules! select_figure {
                    ($node:expr,$kind:expr,$name:literal) => {{
                        let figure = $node;
                        crate::viml::retired::reovim_viml_check(
                            (*figure).kind == 14 || (*figure).kind == $kind,
                        );
                        (*figure).kind = $kind;
                        if !(*state).colors.is_null() {
                            (*(*(*state).colors)
                                .items
                                .add((*figure).data.figure.highlight))
                            .group = group!($name).as_ptr().cast();
                        }
                    }};
                }
                if token_kind == 2 {
                    if invalid {
                        mark!("Spacing");
                    }
                    break 'process;
                } else if invalid && previous.kind == 2 && !highlighted_spacing {
                    super::super::reovim_viml_highlight(
                        &mut *state,
                        previous.start,
                        previous.length,
                        group!("Spacing"),
                    );
                    invalid = false;
                    highlighted_spacing = true;
                }
                let line = *(*state).reader.lines.items.add(token.start.line);
                let line_bytes = if line.data.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(line.data, line.size)
                };
                let top = stack_last(&stack);
                crate::viml::retired::reovim_viml_check(!stack.is_empty());
                if false {
                    let want_value = wanted == 1;
                    crate::viml::retired::reovim_viml_check(want_value == (*top).is_null());
                    crate::viml::retired::reovim_viml_check(
                        stack[0] == ptr::addr_of_mut!(ast.root),
                    );
                    for index in 0..stack.len() - 1 {
                        let parent = *stack[index];
                        let child_link = stack[index + 1];
                        let last_null = want_value && index + 2 == stack.len();
                        let first = ptr::addr_of_mut!((*parent).children) == child_link
                            && (if last_null {
                                (*parent).children.is_null()
                            } else {
                                (*(*parent).children).next.is_null()
                            });
                        let second = !first
                            && ptr::addr_of_mut!((*(*parent).children).next) == child_link
                            && (if last_null {
                                (*(*parent).children).next.is_null()
                            } else {
                                (*(*(*parent).children).next).next.is_null()
                            });
                        crate::viml::retired::reovim_viml_check(first || second);
                    }
                }
                let node_key = concat_key
                    && (if token.kind == 20 {
                        !token.data.identifier.autoload && token.data.identifier.scope == 0
                    } else {
                        token.kind == 14
                    })
                    && previous.kind != 2;
                if concat_key && !node_key {
                    (**stack_back(&stack, 1)).kind = 22;
                }
                let single_assignment = stack_last(&types) == 3;
                match stack_last(&types) {
                    0 => {}
                    1 => {
                        if (wanted == 0 && !matches!(token_kind, 24 | 25))
                            || (wanted == 1
                                && !(token.kind == 20
                                    && token.data.identifier.scope == 0
                                    && !token.data.identifier.autoload)
                                && token_kind != 25)
                        {
                            (*lambda).data.figure.lambda = false;
                            if !(*lambda).children.is_null() && (*(*lambda).children).kind == 18 {
                                error!(c"E15: Expected lambda arguments list or arrow: %.*s");
                            } else {
                                lambda = ptr::null_mut();
                                types.pop();
                            }
                        }
                    }
                    2 | 3 => {
                        if wanted == 1
                            && !matches!(token_kind, 21 | 20)
                            && (token_kind != 22 || token.data.closed)
                            && !(node_key && token_kind == 14)
                            && !matches!(token_kind, 17..=19)
                        {
                            error!(c"E15: Expected value part of assignment lvalue: %.*s");
                            types.pop();
                        } else if wanted == 0
                            && token_kind != 21
                            && (token_kind != 22 || token.data.closed)
                            && token_kind != 11
                            && (token_kind != 24 || !single_assignment)
                            && token_kind != 26
                            && !((token_kind == 20 || token_kind == 22 && !token.data.closed)
                                && previous.kind != 2)
                        {
                            if flags & 1 != 0 && stack.len() == 1 {
                                break 'parse;
                            }
                            error!(c"E15: Expected assignment operator or subscript: %.*s");
                            types.pop();
                        }
                        crate::viml::retired::reovim_viml_check(!types.is_empty());
                    }
                    _ => unreachable!(),
                }
                crate::viml::retired::reovim_viml_check(!types.is_empty());
                let parse_type = stack_last(&types);
                crate::viml::retired::reovim_viml_check(lambda.is_null() || parse_type == 1);
                macro_rules! add_operator {
                    ($node:expr) => {{
                        invalid |= !reovim_viml_binary_operator(
                            &*state,
                            &mut stack,
                            $node,
                            &mut wanted,
                            &mut ast.error,
                        );
                    }};
                }
                macro_rules! missing_value {
                    ($message:expr) => {{
                        if wanted == 1 {
                            error!($message);
                            let missing = new!(0);
                            (*missing).length = 0;
                            *top = missing;
                            wanted = 0;
                        }
                    }};
                }
                macro_rules! missing_operator {
                    () => {{
                        if flags & 1 != 0 && stack.len() == 1 {
                            break 'parse;
                        }
                        crate::viml::retired::reovim_viml_check(!(*top).is_null());
                        error!(c"E15: Missing operator: %.*s");
                        let missing = new!(1);
                        (*missing).length = 0;
                        add_operator!(missing);
                        token = reovim_viml_next_token(
                            &mut *state,
                            if wanted == 1 { 8 } else { 2 } | extra,
                        );
                        continue 'process;
                    }};
                }
                macro_rules! ident_link {
                    () => {{
                        crate::viml::retired::reovim_viml_check(wanted == 0);
                        if previous.kind == 2 {
                            missing_operator!();
                        }
                        if !matches!((**top).kind, 13 | 11 | 17) {
                            missing_operator!();
                        }
                        let complex = new!(13);
                        (*complex).length = 0;
                        (*complex).children = *top;
                        *top = complex;
                        stack.push(ptr::addr_of_mut!((*(*complex).children).next));
                        let link = stack_last(&stack);
                        crate::viml::retired::reovim_viml_check((*link).is_null());
                        link
                    }};
                }
                match token_kind {
                    1..=3 => std::process::abort(),
                    0 => {
                        invalid = true;
                        reovim_viml_set_error(
                            if line.data.is_null() {
                                None
                            } else {
                                Some(line_bytes)
                            },
                            &mut ast.error,
                            token.data.error.message,
                            token.start.column,
                        );
                        token_kind = token.data.error.kind;
                        token = reovim_viml_next_token(
                            &mut *state,
                            if wanted == 1 { 8 } else { 2 } | extra,
                        );
                        continue 'process;
                    }
                    18 => {
                        if wanted == 0 {
                            missing_operator!();
                        }
                        let node = new!(4);
                        (*node).data.scalar = token.data.scalar;
                        *top = node;
                        wanted = 0;
                        mark!("Register");
                    }
                    9 | 10 => {
                        if wanted == 1 {
                            let node = new!(if token_kind == 9 { 7 } else { 30 });
                            *top = node;
                            stack.push(ptr::addr_of_mut!((*node).children));
                            if token_kind == 9 {
                                mark!("UnaryPlus");
                            } else {
                                mark!("UnaryMinus");
                            }
                        } else {
                            let node = new!(if token_kind == 9 { 8 } else { 31 });
                            add_operator!(node);
                            if token_kind == 9 {
                                mark!("BinaryPlus");
                            } else {
                                mark!("BinaryMinus");
                            }
                        }
                        wanted = 1;
                    }
                    6 | 7 => {
                        if token_kind == 6 {
                            missing_value!(c"E15: Unexpected or operator: %.*s");
                        } else {
                            missing_value!(c"E15: Unexpected and operator: %.*s");
                        }
                        let node = new!(if token_kind == 6 { 28 } else { 29 });
                        if token_kind == 6 {
                            mark!("Or");
                        } else {
                            mark!("And");
                        }
                        add_operator!(node);
                    }
                    12 => {
                        missing_value!(c"E15: Unexpected multiplication-like operator: %.*s");
                        let node = new!(33 + token.data.scalar);
                        match token.data.scalar {
                            0 => mark!("Multiplication"),
                            1 => mark!("Division"),
                            2 => mark!("Mod"),
                            _ => unreachable!(),
                        };
                        add_operator!(node);
                    }
                    17 => {
                        if wanted == 0 {
                            missing_operator!();
                        }
                        let node = new!(36);
                        if token.kind == 0 {
                            crate::viml::retired::reovim_viml_check(
                                token.length == 1
                                    || token.length == 3
                                        && line_bytes[token.start.column + 2] == b':',
                            );
                            (*node).data.option = quoted::OptionToken {
                                name: line_bytes[token.start.column + token.length..].as_ptr(),
                                length: 0,
                                scope: if token.length == 3 {
                                    i32::from(line_bytes[token.start.column + 1])
                                } else {
                                    0
                                },
                            };
                        } else {
                            (*node).data.option = token.data.option;
                        }
                        *top = node;
                        wanted = 0;
                        mark_span!(token.start, 1, "OptionSigil");
                        let shift = if token.data.option.scope == 0 { 0 } else { 2 };
                        if shift != 0 {
                            mark_span!(
                                reovim_viml_shift_position(token.start, 1),
                                1,
                                "OptionScope"
                            );
                            mark_span!(
                                reovim_viml_shift_position(token.start, 2),
                                1,
                                "OptionScopeDelimiter"
                            );
                        }
                        mark_span!(
                            reovim_viml_shift_position(token.start, shift + 1),
                            token.length.wrapping_sub(shift + 1),
                            "OptionName"
                        );
                    }
                    19 => {
                        if wanted == 0 {
                            missing_operator!();
                        }
                        let node = new!(37);
                        (*node).data.environment = Environment {
                            identifier: line_bytes[token.start.column + 1..].as_ptr(),
                            length: token.length - 1,
                        };
                        if (*node).data.environment.length == 0 {
                            error!(c"E15: Environment variable name missing");
                        }
                        *top = node;
                        wanted = 0;
                        mark_span!(token.start, 1, "EnvironmentSigil");
                        mark_span!(
                            reovim_viml_shift_position(token.start, 1),
                            token.length - 1,
                            "EnvironmentName"
                        );
                    }
                    13 => {
                        if wanted == 0 {
                            missing_operator!();
                        }
                        let node = new!(32);
                        *top = node;
                        stack.push(ptr::addr_of_mut!((*node).children));
                        mark!("Not");
                    }
                    8 => {
                        missing_value!(c"E15: Expected value, got comparison operator: %.*s");
                        let node = new!(21);
                        (*node).data.comparison = if token.kind == 0 {
                            quoted::Comparison {
                                kind: 0,
                                case: 0,
                                inverted: false,
                            }
                        } else {
                            token.data.comparison
                        };
                        add_operator!(node);
                        if token.data.comparison.case != 0 {
                            mark_span!(token.start, token.length - 1, "Comparison");
                            mark_span!(
                                reovim_viml_shift_position(token.start, token.length - 1),
                                1,
                                "ComparisonModifier"
                            );
                        } else {
                            mark!("Comparison");
                        }
                        wanted = 1;
                    }
                    24 => {
                        crate::viml::retired::reovim_viml_check(!(wanted == 1 && parse_type == 1));
                        if wanted == 1 {
                            error!(c"E15: Expected value, got comma: %.*s");
                            let node = new!(0);
                            (*node).length = 0;
                            *top = node;
                            wanted = 0;
                        }
                        if parse_type == 1 {
                            crate::viml::retired::reovim_viml_check(!lambda.is_null());
                            crate::viml::retired::reovim_viml_check((*lambda).data.figure.lambda);
                            select_figure!(lambda, 15, "Lambda");
                        }
                        let mut valid = false;
                        for offset in 1..stack.len() {
                            let node = *stack_back(&stack, offset);
                            let kind = (*node).kind;
                            let level = reovim_viml_node_level(kind);
                            if kind == 15 {
                                crate::viml::retired::reovim_viml_check(
                                    parse_type == 1 && wanted == 0,
                                );
                                valid = true;
                                break;
                            }
                            if matches!(kind, 16 | 6 | 10) {
                                valid = true;
                                break;
                            }
                            if !(matches!(kind, 18 | 19) || level > 5) {
                                break;
                            }
                        }
                        if !valid {
                            error!(c"E15: Comma outside of call, lambda or literal: %.*s");
                        }
                        let node = new!(18);
                        add_operator!(node);
                        mark!("Comma");
                    }
                    5 => {
                        let mut ternary = false;
                        let mut allowed_ternary = true;
                        let mut subscript = false;
                        let mut valid = false;
                        for offset in 1..stack.len() {
                            let link = stack_back(&stack, offset);
                            let node = *link;
                            let kind = (*node).kind;
                            let level = reovim_viml_node_level(kind);
                            if allowed_ternary && kind == 3 && !(*node).data.colon {
                                stack.truncate(stack.len() - offset);
                                (*node).start = token.start;
                                (*node).length = token.length;
                                if previous.kind == 2 {
                                    (*node).start = previous.start;
                                    (*node).length += previous.length;
                                }
                                ternary = true;
                                (*node).data.colon = true;
                                missing_value!(c"E15: Expected value, got colon: %.*s");
                                crate::viml::retired::reovim_viml_check(
                                    !(*node).children.is_null(),
                                );
                                crate::viml::retired::reovim_viml_check(
                                    (*(*node).children).next.is_null(),
                                );
                                stack.push(ptr::addr_of_mut!((*(*node).children).next));
                                valid = true;
                                break;
                            } else if kind == 14 {
                                select_figure!(node, 16, "Dict");
                                valid = true;
                                break;
                            } else if kind == 16 {
                                valid = true;
                                break;
                            } else if kind == 5 {
                                subscript = true;
                                crate::viml::retired::reovim_viml_check(!ternary);
                                valid = true;
                                break;
                            } else if kind == 19 {
                                break;
                            } else if level >= 7 {
                            } else if level >= 5 {
                                allowed_ternary = false;
                            } else {
                                break;
                            }
                        }
                        if subscript {
                            crate::viml::retired::reovim_viml_check(stack.len() > 1);
                            if wanted == 1 && (**stack_back(&stack, 1)).kind == 5 {
                                let node = new!(0);
                                (*node).length = 0;
                                *top = node;
                                wanted = 0;
                            } else {
                                missing_value!(c"E15: Expected value, got colon: %.*s");
                            }
                            let node = new!(19);
                            add_operator!(node);
                            mark!("SubscriptColon");
                        } else {
                            if !valid {
                                error!(
                                    c"E15: Colon outside of dictionary or ternary operator: %.*s"
                                );
                            }
                            missing_value!(c"E15: Expected value, got colon: %.*s");
                            if ternary {
                                mark!("TernaryColon");
                            } else {
                                let node = new!(19);
                                add_operator!(node);
                                mark!("Colon");
                            }
                        }
                        wanted = 1;
                    }
                    21 => {
                        if token.data.closed {
                            stack.pop();
                            let mut new_top: *mut *mut Node;
                            let mut closing_error = false;
                            if stack.is_empty() {
                                let node = new!(6);
                                (*node).length = 0;
                                if wanted != 1 {
                                    (*node).children = *top;
                                }
                                *top = node;
                                new_top = top;
                                closing_error = true;
                            } else {
                                if wanted == 1
                                    && !matches!((**stack_last(&stack)).kind, 6 | 18 | 19)
                                {
                                    error!(c"E15: Expected value, got closing bracket: %.*s");
                                }
                                loop {
                                    new_top = stack_pop(&mut stack);
                                    if stack.is_empty()
                                        || !new_top.is_null() && matches!((**new_top).kind, 6 | 5)
                                    {
                                        break;
                                    }
                                }
                                match (**new_top).kind {
                                    6 => {
                                        if reovim_viml_assignment_parse(parse_type)
                                            && (**new_top).children.is_null()
                                        {
                                            error!(c"E475: Unable to assign to empty list: %.*s");
                                        }
                                        mark!("List");
                                    }
                                    5 => mark!("SubscriptBracket"),
                                    _ => closing_error = true,
                                }
                            }
                            if closing_error {
                                crate::viml::retired::reovim_viml_check(stack.is_empty());
                                error!(c"E15: Unexpected closing figure brace: %.*s");
                                mark!("List");
                            }
                            stack.push(new_top);
                            wanted = 0;
                            if stack.len() <= assignment_level {
                                crate::viml::retired::reovim_viml_check(
                                    stack.len() == assignment_level,
                                );
                                assignment_level = 0;
                                if parse_type == 2 {
                                    crate::viml::retired::reovim_viml_check(
                                        !ast.error.message.is_null(),
                                    );
                                } else if parse_type == 0
                                    && types.len() > 1
                                    && reovim_viml_assignment_parse(stack_back(&types, 1))
                                {
                                    types.pop();
                                }
                            }
                            if parse_type == 3 && stack.len() == 1 {
                                types.pop();
                            }
                        } else if wanted == 1 {
                            let node = new!(6);
                            *top = node;
                            stack.push(ptr::addr_of_mut!((*node).children));
                            if parse_type == 2 {
                                types.push(3);
                            } else if parse_type == 3 {
                                error!(c"E475: Nested lists not allowed when assigning: %.*s");
                            }
                            mark!("List");
                        } else {
                            if previous.kind == 2 {
                                missing_operator!();
                            }
                            let node = new!(5);
                            add_operator!(node);
                            mark!("SubscriptBracket");
                            if reovim_viml_assignment_parse(parse_type) {
                                crate::viml::retired::reovim_viml_check(wanted == 1);
                                assignment_level = stack.len() - 1;
                                types.push(0);
                            }
                        }
                    }
                    22 => {
                        if token.data.closed {
                            stack.pop();
                            let mut new_top: *mut *mut Node;
                            let mut closing_error = false;
                            if stack.is_empty() {
                                let node = new!(14);
                                (*node).data.figure.lambda = false;
                                (*node).data.figure.dictionary = false;
                                (*node).data.figure.identifier = false;
                                (*node).length = 0;
                                if wanted != 1 {
                                    (*node).children = *top;
                                }
                                *top = node;
                                new_top = top;
                                closing_error = true;
                            } else {
                                if wanted == 1 && !matches!((**stack_last(&stack)).kind, 14 | 18) {
                                    error!(c"E15: Expected value, got closing figure brace: %.*s");
                                }
                                loop {
                                    new_top = stack_pop(&mut stack);
                                    if stack.is_empty()
                                        || !new_top.is_null() && matches!((**new_top).kind, 14..=17)
                                    {
                                        break;
                                    }
                                }
                                let node = *new_top;
                                match (*node).kind {
                                    14 => {
                                        if (*node).children.is_null() {
                                            crate::viml::retired::reovim_viml_check(wanted == 1);
                                            crate::viml::retired::reovim_viml_check(
                                                (*node).data.figure.dictionary,
                                            );
                                            select_figure!(node, 16, "Dict");
                                            mark!("Dict");
                                        } else if (*node).data.figure.identifier {
                                            select_figure!(node, 17, "Curly");
                                            mark!("Curly");
                                        } else {
                                            error_at!(
                                                c"E15: Don't know what figure brace means: %.*s",
                                                (*node).start
                                            );
                                            if !(*state).colors.is_null() {
                                                (*(*(*state).colors)
                                                    .items
                                                    .add((*node).data.figure.highlight))
                                                .group = group!("FigureBrace").as_ptr().cast();
                                            }
                                            mark!("FigureBrace");
                                        }
                                    }
                                    16 => mark!("Dict"),
                                    17 => mark!("Curly"),
                                    15 => mark!("Lambda"),
                                    _ => closing_error = true,
                                }
                            }
                            if closing_error {
                                crate::viml::retired::reovim_viml_check(stack.is_empty());
                                error!(c"E15: Unexpected closing figure brace: %.*s");
                                mark!("FigureBrace");
                            }
                            stack.push(new_top);
                            wanted = 0;
                            if stack.len() <= assignment_level {
                                crate::viml::retired::reovim_viml_check(
                                    stack.len() == assignment_level,
                                );
                                if parse_type == 0
                                    && types.len() > 1
                                    && reovim_viml_assignment_parse(stack_back(&types, 1))
                                {
                                    types.pop();
                                    assignment_level = 0;
                                }
                            }
                        } else {
                            if wanted == 1 {
                                mark!("FigureBrace");
                                let assignment = reovim_viml_assignment_parse(parse_type);
                                let node = new!(if assignment { 17 } else { 14 });
                                (*node).data.figure.lambda = !assignment;
                                (*node).data.figure.dictionary = !assignment;
                                (*node).data.figure.identifier = true;
                                if assignment {
                                    types.push(0);
                                }
                                if !(*state).colors.is_null() {
                                    (*node).data.figure.highlight = (*(*state).colors).size - 1;
                                }
                                *top = node;
                                stack.push(ptr::addr_of_mut!((*node).children));
                                types.push(1);
                                lambda = node;
                            } else {
                                let link = ident_link!();
                                let node = new!(17);
                                if !(*state).colors.is_null() {
                                    (*node).data.figure.highlight = (*(*state).colors).size;
                                }
                                (*node).data.figure.lambda = false;
                                (*node).data.figure.dictionary = false;
                                (*node).data.figure.identifier = true;
                                stack.push(ptr::addr_of_mut!((*node).children));
                                if reovim_viml_assignment_parse(parse_type) {
                                    types.push(0);
                                }
                                wanted = 1;
                                *link = node;
                                mark!("Curly");
                            }
                            if reovim_viml_assignment_parse(parse_type)
                                && !reovim_viml_assignment_parse(stack_last(&types))
                            {
                                crate::viml::retired::reovim_viml_check(wanted == 1);
                                assignment_level = stack.len() - 1;
                            }
                        }
                    }
                    25 => {
                        // Assignment braces represent a curly identifier, not a lambda.
                        // Leave argument mode before arrow recovery: searching for a
                        // Lambda/UnknownFigure ancestor would exhaust this stack.
                        if parse_type == 1 && !lambda.is_null() && (*lambda).kind == 17 {
                            types.pop();
                            lambda = ptr::null_mut();
                        }
                        if parse_type == 1 && !lambda.is_null() {
                            types.pop();
                            crate::viml::retired::reovim_viml_check(!types.is_empty());
                            if wanted == 1 {
                                stack.pop();
                            }
                            crate::viml::retired::reovim_viml_check(!stack.is_empty());
                            while !matches!((**stack_last(&stack)).kind, 15 | 14) {
                                stack.pop();
                            }
                            crate::viml::retired::reovim_viml_check(*stack_last(&stack) == lambda);
                            select_figure!(lambda, 15, "Lambda");
                            let node = new!(20);
                            if (*lambda).children.is_null() {
                                crate::viml::retired::reovim_viml_check(wanted == 1);
                                (*lambda).children = node;
                                stack.push(ptr::addr_of_mut!((*lambda).children));
                            } else {
                                crate::viml::retired::reovim_viml_check(
                                    (*(*lambda).children).next.is_null(),
                                );
                                (*(*lambda).children).next = node;
                                stack.push(ptr::addr_of_mut!((*(*lambda).children).next));
                            }
                            stack.push(ptr::addr_of_mut!((*node).children));
                            lambda = ptr::null_mut();
                        } else {
                            missing_value!(c"E15: Unexpected arrow: %.*s");
                            error!(c"E15: Arrow outside of lambda: %.*s");
                            let node = new!(20);
                            add_operator!(node);
                        }
                        wanted = 1;
                        mark!("Arrow");
                    }
                    20 => {
                        let scope = if token.kind == 0 {
                            0
                        } else {
                            token.data.identifier.scope
                        };
                        if wanted == 1 {
                            wanted = 0;
                            let node = new!(if node_key { 12 } else { 11 });
                            let shift = if scope == 0 { 0 } else { 2 };
                            (*node).data.variable = Variable {
                                scope,
                                identifier: line_bytes[token.start.column + shift..].as_ptr(),
                                length: token.length - shift,
                            };
                            *top = node;
                            if shift != 0 {
                                crate::viml::retired::reovim_viml_check(!node_key);
                                mark_span!(token.start, 1, "IdentifierScope");
                                mark_span!(
                                    reovim_viml_shift_position(token.start, 1),
                                    1,
                                    "IdentifierScopeDelimiter"
                                );
                            }
                            if node_key {
                                mark_span!(
                                    reovim_viml_shift_position(token.start, shift),
                                    token.length - shift,
                                    "IdentifierKey"
                                );
                            } else {
                                mark_span!(
                                    reovim_viml_shift_position(token.start, shift),
                                    token.length - shift,
                                    "IdentifierName"
                                );
                            }
                        } else if scope == 0 {
                            let link = ident_link!();
                            let node = new!(11);
                            (*node).data.variable = Variable {
                                scope,
                                identifier: line_bytes[token.start.column..].as_ptr(),
                                length: token.length,
                            };
                            wanted = 0;
                            *link = node;
                            mark!("IdentifierName");
                        } else {
                            missing_operator!();
                        }
                    }
                    14 => {
                        if wanted != 1 {
                            missing_operator!();
                        }
                        let node;
                        if node_key {
                            node = new!(12);
                            (*node).data.variable.identifier =
                                line_bytes[token.start.column..].as_ptr();
                            (*node).data.variable.length = token.length;
                            mark!("IdentifierKey");
                        } else if token.data.number.float {
                            node = new!(25);
                            (*node).data.number = token.data.number.value;
                            mark!("Float");
                        } else {
                            node = new!(24);
                            (*node).data.number = token.data.number.value;
                            let prefix = match token.data.number.base {
                                2 | 16 => 2,
                                8 => 1,
                                _ => 0,
                            };
                            mark_span!(token.start, prefix, "NumberPrefix");
                            mark_span!(
                                reovim_viml_shift_position(token.start, prefix),
                                token.length - prefix,
                                "Number"
                            );
                        }
                        wanted = 0;
                        *top = node;
                    }
                    11 => {
                        missing_value!(c"E15: Unexpected dot: %.*s");
                        let node;
                        if previous.kind == 2 {
                            if parse_type == 2 {
                                error!(c"E15: Cannot concatenate in assignments: %.*s");
                            }
                            node = new!(22);
                            mark!("Concat");
                        } else {
                            node = new!(23);
                            mark!("ConcatOrSubscript");
                        }
                        add_operator!(node);
                    }
                    23 => {
                        if token.data.closed {
                            let mut empty_call = false;
                            if wanted == 1 {
                                if stack.len() > 1 && (**stack_back(&stack, 1)).kind == 10 {
                                    stack.pop();
                                    empty_call = true;
                                }
                                if !empty_call {
                                    error!(c"E15: Expected value, got parenthesis: %.*s");
                                    let node = new!(0);
                                    (*node).length = 0;
                                    *top = node;
                                }
                            } else {
                                stack.pop();
                            }
                            let mut new_top = ptr::null_mut::<*mut Node>();
                            while !stack.is_empty()
                                && (new_top.is_null() || !matches!((**new_top).kind, 9 | 10))
                            {
                                new_top = stack_pop(&mut stack);
                            }
                            if !new_top.is_null() && matches!((**new_top).kind, 9 | 10) {
                                if (**new_top).kind == 9 {
                                    mark!("NestingParenthesis");
                                } else {
                                    mark!("CallingParenthesis");
                                }
                            } else {
                                if new_top.is_null() {
                                    new_top = top;
                                }
                                error!(c"E15: Unexpected closing parenthesis: %.*s");
                                mark!("NestingParenthesis");
                                let node = reovim_viml_new_node(9);
                                (*node).start = token.start;
                                (*node).length = 0;
                                (*node).children = *new_top;
                                *new_top = node;
                                crate::viml::retired::reovim_viml_check((*node).next.is_null());
                            }
                            stack.push(new_top);
                            wanted = 0;
                        } else {
                            if wanted == 1 {
                                let node = new!(9);
                                *top = node;
                                stack.push(ptr::addr_of_mut!((*node).children));
                                mark!("NestingParenthesis");
                            } else {
                                if previous.kind == 2 && !matches!((**top).kind, 11 | 13 | 17) {
                                    missing_operator!();
                                }
                                let node = new!(10);
                                add_operator!(node);
                                mark!("CallingParenthesis");
                            }
                            wanted = 1;
                        }
                    }
                    4 => {
                        missing_value!(c"E15: Expected value, got question mark: %.*s");
                        let node = new!(2);
                        add_operator!(node);
                        mark!("Ternary");
                        let value = new!(3);
                        (*value).data.colon = false;
                        crate::viml::retired::reovim_viml_check(!(*node).children.is_null());
                        crate::viml::retired::reovim_viml_check((*(*node).children).next.is_null());
                        crate::viml::retired::reovim_viml_check(
                            stack_last(&stack) == ptr::addr_of_mut!((*(*node).children).next),
                        );
                        *stack_last(&stack) = value;
                        stack.push(ptr::addr_of_mut!((*value).children));
                    }
                    15 | 16 => {
                        let double = token_kind == 16;
                        if !token.data.closed {
                            if double {
                                error!(c"E114: Missing double quote: %.*s");
                            } else {
                                error!(c"E115: Missing single quote: %.*s");
                            }
                        }
                        if wanted == 0 {
                            missing_operator!();
                        }
                        let node = new!(if double { 27 } else { 26 });
                        *top = node;
                        reovim_viml_quoted_string(&mut *state, &mut *node, token, invalid);
                        wanted = 0;
                    }
                    26 => {
                        if parse_type == 2 {
                            types.pop();
                        } else if parse_type == 3 {
                            types.truncate(types.len() - 2);
                            error!(c"E475: Expected closing bracket to end list assignment lvalue: %.*s");
                        } else {
                            error!(c"E15: Misplaced assignment: %.*s");
                        }
                        crate::viml::retired::reovim_viml_check(!types.is_empty());
                        crate::viml::retired::reovim_viml_check(stack_last(&types) == 0);
                        missing_value!(c"E15: Unexpected assignment: %.*s");
                        let node = new!(38);
                        (*node).data.scalar = token.data.scalar;
                        match token.data.scalar {
                            0 => mark!("PlainAssignment"),
                            1 => mark!("AssignmentWithAddition"),
                            2 => mark!("AssignmentWithSubtraction"),
                            3 => mark!("AssignmentWithConcatenation"),
                            _ => unreachable!(),
                        };
                        add_operator!(node);
                    }
                    _ => unreachable!(),
                }
                break 'process;
            }
            previous = token;
            highlighted_spacing = false;
            let adv_line = *(*state)
                .reader
                .lines
                .items
                .add((*state).reader.lines.size.wrapping_sub(1));
            super::super::reovim_viml_advance(&mut *state, adv_line.size, token.length);
        }
        crate::viml::retired::reovim_viml_check(!types.is_empty());
        crate::viml::retired::reovim_viml_check(!stack.is_empty());
        if wanted == 1 && stack_last(&types) != 1 {
            let pos = (*state).position;
            let err_line = *(*state).reader.lines.items.add(pos.line);
            let err_bytes = if err_line.data.is_null() {
                None
            } else {
                Some(core::slice::from_raw_parts(err_line.data, err_line.size))
            };
            reovim_viml_set_error(
                err_bytes,
                &mut ast.error,
                crate::viml::retired::reovim_text_gettext(c"E15: Expected value, got EOC: %.*s"),
                pos.column,
            );
        } else if stack.len() != 1 {
            crate::viml::retired::reovim_viml_check(!stack.is_empty());
            stack.pop();
            while ast.error.message.is_null() && !stack.is_empty() {
                let node = *stack_pop(&mut stack);
                crate::viml::retired::reovim_viml_check(!node.is_null());
                let message = match (*node).kind {
                    10 => Some(c"E116: Missing closing parenthesis for function call: %.*s"),
                    9 => Some(c"E110: Missing closing parenthesis for nested expression: %.*s"),
                    6 => Some(c"E697: Missing end of List ']': %.*s"),
                    16 => Some(c"E723: Missing end of Dictionary '}': %.*s"),
                    14 => Some(c"E15: Missing closing figure brace: %.*s"),
                    15 => Some(c"E15: Missing closing figure brace for lambda: %.*s"),
                    17 | 24..=27 | 36 | 37 | 4 | 11 | 12 => std::process::abort(),
                    3 if !(*node).data.colon => Some(c"E109: Missing ':' after '?': %.*s"),
                    _ => None,
                };
                if let Some(message) = message {
                    let pos = (*node).start;
                    let err_line = *(*state).reader.lines.items.add(pos.line);
                    let err_bytes = if err_line.data.is_null() {
                        None
                    } else {
                        Some(core::slice::from_raw_parts(err_line.data, err_line.size))
                    };
                    reovim_viml_set_error(
                        err_bytes,
                        &mut ast.error,
                        crate::viml::retired::reovim_text_gettext(message),
                        pos.column,
                    );
                }
            }
        }
        ast
    }
}
