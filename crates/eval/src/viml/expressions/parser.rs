//! Safe VimL expression parser building an owned [`Tree`] via explicit stacks.
use super::{lexer::next_token, *};

/// What the next tokens are read as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Expression,
    /// The names behind this opening brace, until it is known whether it starts a lambda.
    LambdaArguments(NodeId),
    Assignment,
    ListAssignment,
}

impl Mode {
    fn assigns(self) -> bool {
        matches!(self, Self::Assignment | Self::ListAssignment)
    }
}

fn stack_last<T: Copy>(stack: &[T]) -> T {
    stack[stack.len() - 1]
}

fn stack_back<T: Copy>(stack: &[T], offset: usize) -> T {
    stack[stack.len() - 1 - offset]
}

fn stack_pop<T>(stack: &mut Vec<T>) -> T {
    stack.pop().expect("non-empty parser stack")
}

// Recovery macros retain Native invalid-state updates, including dead stores
// after a branch has emitted its final highlight.
#[allow(unused_assignments)]
pub(crate) fn parse_expression<'a>(source: &'a [u8], flags: i32, highlight: bool) -> Parsed<'a> {
    let mut state = State::new(source, highlight);
    let mut tree = Tree::new();
    let mut error: Option<ParseError<'a>> = None;
    let mut stack: Vec<Link> = Vec::with_capacity(16);
    stack.push(Link::Root);
    let mut types: Vec<Mode> = Vec::with_capacity(4);
    types.push(Mode::Expression);
    if flags & 4 != 0 {
        types.push(Mode::Assignment);
    }
    let mut wanted = 1;
    let mut previous = Token {
        start: Position { line: 0, column: 0 },
        length: 0,
        kind: 1,
        data: TokenData::None,
    };
    let mut highlighted_spacing = false;
    let mut assignment_level = 0;

    'parse: loop {
        let concat_key =
            wanted == 1 && stack.len() > 1 && tree.node_at(stack_back(&stack, 1)).kind == 23;
        let extra = 1
            | if flags & 2 != 0 { 16 } else { 0 }
            | if wanted == 1
                && (stack.len() == 1
                    || !matches!(tree.node_at(stack_back(&stack, 1)).kind, 22 | 23))
            {
                4
            } else {
                0
            };
        let mut token = next_token(&mut state, if wanted == 1 { 8 } else { 2 } | extra);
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
                    state.highlight(token.start, token.length, group!($name))
                };
            }
            macro_rules! mark_span {
                ($position:expr, $length:expr, $name:literal) => {
                    state.highlight($position, $length, group!($name))
                };
            }
            macro_rules! error_at {
                ($message:expr, $position:expr) => {{
                    invalid = true;
                    let pos = $position;
                    set_error(state.line_bytes(pos.line), &mut error, $message, pos.column);
                }};
            }
            macro_rules! error {
                ($message:expr) => {
                    error_at!($message, token.start)
                };
            }
            macro_rules! new {
                ($kind:expr) => {{
                    let node = tree.new_node($kind);
                    let entry = tree.node_mut(node);
                    entry.start = token.start;
                    entry.length = token.length;
                    if previous.kind == 2 {
                        entry.start = previous.start;
                        entry.length += previous.length;
                    }
                    node
                }};
            }
            macro_rules! select_figure {
                ($node:expr, $kind:expr, $name:literal) => {{
                    let figure = $node;
                    tree.node_mut(figure).kind = $kind;
                    let hl_idx = tree.node(figure).figure().highlight;
                    if let Some(color) = state.colors_mut().and_then(|c| c.get_mut(hl_idx)) {
                        color.group = group!($name);
                    }
                }};
            }

            if token_kind == 2 {
                if invalid {
                    mark!("Spacing");
                }
                break 'process;
            } else if invalid && previous.kind == 2 && !highlighted_spacing {
                state.highlight(previous.start, previous.length, group!("Spacing"));
                invalid = false;
                highlighted_spacing = true;
            }

            let top = stack_last(&stack);
            let node_key = concat_key
                && (if token.kind == 20 {
                    let (scope, autoload) = token.identifier();
                    !autoload && scope == 0
                } else {
                    token.kind == 14
                })
                && previous.kind != 2;
            if concat_key && !node_key {
                tree.node_at_mut(stack_back(&stack, 1)).kind = 22;
            }

            let single_assignment = stack_last(&types) == Mode::ListAssignment;
            match stack_last(&types) {
                Mode::Expression => {}
                Mode::LambdaArguments(lambda_id) => {
                    let (ident_scope, ident_autoload) = token.identifier();
                    if (wanted == 0 && !matches!(token_kind, 24 | 25))
                        || (wanted == 1
                            && !(token.kind == 20 && ident_scope == 0 && !ident_autoload)
                            && token_kind != 25)
                    {
                        tree.node_mut(lambda_id).figure_mut().lambda = false;
                        if tree
                            .node(lambda_id)
                            .children
                            .is_some_and(|child| tree.node(child).kind == 18)
                        {
                            error!(c"E15: Expected lambda arguments list or arrow: %.*s");
                        } else {
                            types.pop();
                        }
                    }
                }
                Mode::Assignment | Mode::ListAssignment => {
                    if wanted == 1
                        && !matches!(token_kind, 21 | 20)
                        && (token_kind != 22 || token.is_closed())
                        && !(node_key && token_kind == 14)
                        && !matches!(token_kind, 17..=19)
                    {
                        error!(c"E15: Expected value part of assignment lvalue: %.*s");
                        types.pop();
                    } else if wanted == 0
                        && token_kind != 21
                        && (token_kind != 22 || token.is_closed())
                        && token_kind != 11
                        && (token_kind != 24 || !single_assignment)
                        && token_kind != 26
                        && !((token_kind == 20 || token_kind == 22 && !token.is_closed())
                            && previous.kind != 2)
                    {
                        if flags & 1 != 0 && stack.len() == 1 {
                            break 'parse;
                        }
                        error!(c"E15: Expected assignment operator or subscript: %.*s");
                        types.pop();
                    }
                }
            }

            let parse_type = stack_last(&types);
            macro_rules! add_operator {
                ($node:expr) => {{
                    invalid |= !binary_operator(
                        &state,
                        &mut tree,
                        &mut stack,
                        $node,
                        &mut wanted,
                        &mut error,
                    );
                }};
            }
            macro_rules! missing_value {
                ($message:expr) => {{
                    if wanted == 1 {
                        error!($message);
                        let missing = new!(0);
                        tree.node_mut(missing).length = 0;
                        tree.set(top, Some(missing));
                        wanted = 0;
                    }
                }};
            }
            macro_rules! missing_operator {
                () => {{
                    if flags & 1 != 0 && stack.len() == 1 {
                        break 'parse;
                    }
                    error!(c"E15: Missing operator: %.*s");
                    let missing = new!(1);
                    tree.node_mut(missing).length = 0;
                    add_operator!(missing);
                    token = next_token(&mut state, if wanted == 1 { 8 } else { 2 } | extra);
                    continue 'process;
                }};
            }
            macro_rules! ident_link {
                () => {{
                    if previous.kind == 2 {
                        missing_operator!();
                    }
                    if !matches!(tree.node_at(top).kind, 13 | 11 | 17) {
                        missing_operator!();
                    }
                    let complex = new!(13);
                    tree.node_mut(complex).length = 0;
                    let first_child = tree.get(top).expect("ident_link target");
                    tree.node_mut(complex).children = Some(first_child);
                    tree.set(top, Some(complex));
                    let link = Link::Next(first_child);
                    stack.push(link);
                    link
                }};
            }

            match token_kind {
                1..=3 => std::process::abort(),
                0 => {
                    invalid = true;
                    let (suggested, message) = token.invalid();
                    set_error(
                        state.line_bytes(token.start.line),
                        &mut error,
                        message,
                        token.start.column,
                    );
                    token_kind = suggested;
                    token = next_token(&mut state, if wanted == 1 { 8 } else { 2 } | extra);
                    continue 'process;
                }
                18 => {
                    if wanted == 0 {
                        missing_operator!();
                    }
                    let node = new!(4);
                    tree.node_mut(node).data = Data::Scalar(token.scalar());
                    tree.set(top, Some(node));
                    wanted = 0;
                    mark!("Register");
                }
                9 | 10 => {
                    if wanted == 1 {
                        let node = new!(if token_kind == 9 { 7 } else { 30 });
                        tree.set(top, Some(node));
                        stack.push(Link::Children(node));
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
                    let op = token.scalar();
                    let node = new!(33 + op);
                    match op {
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
                    let (scope, name) = token.option();
                    tree.node_mut(node).data = Data::Option { scope, name };
                    tree.set(top, Some(node));
                    wanted = 0;
                    mark_span!(token.start, 1, "OptionSigil");
                    let shift = if scope == 0 { 0 } else { 2 };
                    if shift != 0 {
                        mark_span!(shift_position(token.start, 1), 1, "OptionScope");
                        mark_span!(shift_position(token.start, 2), 1, "OptionScopeDelimiter");
                    }
                    mark_span!(
                        shift_position(token.start, shift + 1),
                        token.length.wrapping_sub(shift + 1),
                        "OptionName"
                    );
                }
                19 => {
                    if wanted == 0 {
                        missing_operator!();
                    }
                    let node = new!(37);
                    let line_bytes = state.line_bytes(token.start.line).unwrap_or(&[]);
                    let name =
                        &line_bytes[token.start.column + 1..token.start.column + token.length];
                    tree.node_mut(node).data = Data::Environment(name);
                    if name.is_empty() {
                        error!(c"E15: Environment variable name missing");
                    }
                    tree.set(top, Some(node));
                    wanted = 0;
                    mark_span!(token.start, 1, "EnvironmentSigil");
                    mark_span!(
                        shift_position(token.start, 1),
                        token.length - 1,
                        "EnvironmentName"
                    );
                }
                13 => {
                    if wanted == 0 {
                        missing_operator!();
                    }
                    let node = new!(32);
                    tree.set(top, Some(node));
                    stack.push(Link::Children(node));
                    mark!("Not");
                }
                8 => {
                    missing_value!(c"E15: Expected value, got comparison operator: %.*s");
                    let node = new!(21);
                    let comparison = if token.kind == 0 {
                        Comparison {
                            kind: 0,
                            case: 0,
                            inverted: false,
                        }
                    } else {
                        token.comparison()
                    };
                    tree.node_mut(node).data = Data::Comparison(comparison);
                    add_operator!(node);
                    if comparison.case != 0 {
                        mark_span!(token.start, token.length - 1, "Comparison");
                        mark_span!(
                            shift_position(token.start, token.length - 1),
                            1,
                            "ComparisonModifier"
                        );
                    } else {
                        mark!("Comparison");
                    }
                    wanted = 1;
                }
                24 => {
                    if wanted == 1 {
                        error!(c"E15: Expected value, got comma: %.*s");
                        let node = new!(0);
                        tree.node_mut(node).length = 0;
                        tree.set(top, Some(node));
                        wanted = 0;
                    }
                    if let Mode::LambdaArguments(lambda_id) = parse_type {
                        select_figure!(lambda_id, 15, "Lambda");
                    }
                    let mut valid = false;
                    for offset in 1..stack.len() {
                        let kind = tree.node_at(stack_back(&stack, offset)).kind;
                        let level = node_level(kind);
                        if matches!(kind, 15 | 16 | 6 | 10) {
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
                        let node = tree.get(link).expect("populated AST link");
                        let kind = tree.node(node).kind;
                        let level = node_level(kind);
                        if allowed_ternary && kind == 3 && !tree.node(node).has_colon() {
                            stack.truncate(stack.len() - offset);
                            let entry = tree.node_mut(node);
                            entry.start = token.start;
                            entry.length = token.length;
                            if previous.kind == 2 {
                                entry.start = previous.start;
                                entry.length += previous.length;
                            }
                            ternary = true;
                            entry.data = Data::Colon(true);
                            missing_value!(c"E15: Expected value, got colon: %.*s");
                            let first_child = tree.node(node).children.expect("ternary child");
                            stack.push(Link::Next(first_child));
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
                        if wanted == 1 && tree.node_at(stack_back(&stack, 1)).kind == 5 {
                            let node = new!(0);
                            tree.node_mut(node).length = 0;
                            tree.set(top, Some(node));
                            wanted = 0;
                        } else {
                            missing_value!(c"E15: Expected value, got colon: %.*s");
                        }
                        let node = new!(19);
                        add_operator!(node);
                        mark!("SubscriptColon");
                    } else {
                        if !valid {
                            error!(c"E15: Colon outside of dictionary or ternary operator: %.*s");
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
                    if token.is_closed() {
                        stack.pop();
                        let mut new_top: Link;
                        let mut closing_error = false;
                        if stack.is_empty() {
                            let node = new!(6);
                            tree.node_mut(node).length = 0;
                            if wanted != 1 {
                                tree.node_mut(node).children = tree.get(top);
                            }
                            tree.set(top, Some(node));
                            new_top = top;
                            closing_error = true;
                        } else {
                            if wanted == 1
                                && !matches!(tree.node_at(stack_last(&stack)).kind, 6 | 18 | 19)
                            {
                                error!(c"E15: Expected value, got closing bracket: %.*s");
                            }
                            loop {
                                new_top = stack_pop(&mut stack);
                                if stack.is_empty() || matches!(tree.node_at(new_top).kind, 6 | 5) {
                                    break;
                                }
                            }
                            match tree.node_at(new_top).kind {
                                6 => {
                                    if parse_type.assigns()
                                        && tree.node_at(new_top).children.is_none()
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
                            error!(c"E15: Unexpected closing figure brace: %.*s");
                            mark!("List");
                        }
                        stack.push(new_top);
                        wanted = 0;
                        if stack.len() <= assignment_level {
                            assignment_level = 0;
                            if parse_type == Mode::Expression
                                && types.len() > 1
                                && stack_back(&types, 1).assigns()
                            {
                                types.pop();
                            }
                        }
                        if parse_type == Mode::ListAssignment && stack.len() == 1 {
                            types.pop();
                        }
                    } else if wanted == 1 {
                        let node = new!(6);
                        tree.set(top, Some(node));
                        stack.push(Link::Children(node));
                        if parse_type == Mode::Assignment {
                            types.push(Mode::ListAssignment);
                        } else if parse_type == Mode::ListAssignment {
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
                        if parse_type.assigns() {
                            assignment_level = stack.len() - 1;
                            types.push(Mode::Expression);
                        }
                    }
                }
                22 => {
                    if token.is_closed() {
                        stack.pop();
                        let mut new_top: Link;
                        let mut closing_error = false;
                        if stack.is_empty() {
                            let node = new!(14);
                            let entry = tree.node_mut(node);
                            entry.data = Data::Figure(Figure {
                                lambda: false,
                                dictionary: false,
                                identifier: false,
                                highlight: 0,
                            });
                            entry.length = 0;
                            if wanted != 1 {
                                let prev = tree.get(top);
                                tree.node_mut(node).children = prev;
                            }
                            tree.set(top, Some(node));
                            new_top = top;
                            closing_error = true;
                        } else {
                            if wanted == 1
                                && !matches!(tree.node_at(stack_last(&stack)).kind, 14 | 18)
                            {
                                error!(c"E15: Expected value, got closing figure brace: %.*s");
                            }
                            loop {
                                new_top = stack_pop(&mut stack);
                                if stack.is_empty() || matches!(tree.node_at(new_top).kind, 14..=17)
                                {
                                    break;
                                }
                            }
                            let node = tree.get(new_top).expect("populated AST link");
                            match tree.node(node).kind {
                                14 => {
                                    if tree.node(node).children.is_none() {
                                        select_figure!(node, 16, "Dict");
                                        mark!("Dict");
                                    } else if tree.node(node).figure().identifier {
                                        select_figure!(node, 17, "Curly");
                                        mark!("Curly");
                                    } else {
                                        let node_start = tree.node(node).start;
                                        let hl_idx = tree.node(node).figure().highlight;
                                        error_at!(
                                            c"E15: Don't know what figure brace means: %.*s",
                                            node_start
                                        );
                                        if let Some(color) =
                                            state.colors_mut().and_then(|c| c.get_mut(hl_idx))
                                        {
                                            color.group = group!("FigureBrace");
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
                            error!(c"E15: Unexpected closing figure brace: %.*s");
                            mark!("FigureBrace");
                        }
                        stack.push(new_top);
                        wanted = 0;
                        if stack.len() <= assignment_level
                            && parse_type == Mode::Expression
                            && types.len() > 1
                            && stack_back(&types, 1).assigns()
                        {
                            types.pop();
                            assignment_level = 0;
                        }
                    } else {
                        if wanted == 1 {
                            mark!("FigureBrace");
                            let assignment = parse_type.assigns();
                            let node = new!(if assignment { 17 } else { 14 });
                            let highlight = state.colors.as_ref().map_or(0, |c| c.len() - 1);
                            tree.node_mut(node).data = Data::Figure(Figure {
                                lambda: !assignment,
                                dictionary: !assignment,
                                identifier: true,
                                highlight,
                            });
                            if assignment {
                                types.push(Mode::Expression);
                            }
                            tree.set(top, Some(node));
                            stack.push(Link::Children(node));
                            types.push(Mode::LambdaArguments(node));
                        } else {
                            let link = ident_link!();
                            let node = new!(17);
                            let highlight = state.colors.as_ref().map_or(0, Vec::len);
                            tree.node_mut(node).data = Data::Figure(Figure {
                                lambda: false,
                                dictionary: false,
                                identifier: true,
                                highlight,
                            });
                            stack.push(Link::Children(node));
                            if parse_type.assigns() {
                                types.push(Mode::Expression);
                            }
                            wanted = 1;
                            tree.set(link, Some(node));
                            mark!("Curly");
                        }
                        if parse_type.assigns() && !stack_last(&types).assigns() {
                            assignment_level = stack.len() - 1;
                        }
                    }
                }
                25 => {
                    // The arguments end here. What follows belongs to the innermost brace that is still open
                    // and can be a lambda; none is for {name->, a curly name on the left of an assignment.
                    let open = stack.len() - usize::from(wanted == 1);
                    let brace = match parse_type {
                        Mode::LambdaArguments(lambda_id) => {
                            types.pop();
                            stack[..open]
                                .iter()
                                .rposition(|&link| matches!(tree.node_at(link).kind, 14 | 15))
                                .map(|depth| (lambda_id, depth))
                        }
                        _ => None,
                    };
                    if let Some((lambda_id, depth)) = brace {
                        stack.truncate(depth + 1);
                        select_figure!(lambda_id, 15, "Lambda");
                        let node = new!(20);
                        if let Some(first_child) = tree.node(lambda_id).children {
                            tree.node_mut(first_child).next = Some(node);
                            stack.push(Link::Next(first_child));
                        } else {
                            tree.node_mut(lambda_id).children = Some(node);
                            stack.push(Link::Children(lambda_id));
                        }
                        stack.push(Link::Children(node));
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
                        token.identifier().0
                    };
                    if wanted == 1 {
                        wanted = 0;
                        let node = new!(if node_key { 12 } else { 11 });
                        let shift = if scope == 0 { 0 } else { 2 };
                        let line_bytes = state.line_bytes(token.start.line).unwrap_or(&[]);
                        let name = &line_bytes
                            [token.start.column + shift..token.start.column + token.length];
                        tree.node_mut(node).data = Data::Variable { scope, name };
                        tree.set(top, Some(node));
                        if shift != 0 {
                            mark_span!(token.start, 1, "IdentifierScope");
                            mark_span!(
                                shift_position(token.start, 1),
                                1,
                                "IdentifierScopeDelimiter"
                            );
                        }
                        if node_key {
                            mark_span!(
                                shift_position(token.start, shift),
                                token.length - shift,
                                "IdentifierKey"
                            );
                        } else {
                            mark_span!(
                                shift_position(token.start, shift),
                                token.length - shift,
                                "IdentifierName"
                            );
                        }
                    } else if scope == 0 {
                        let link = ident_link!();
                        let node = new!(11);
                        let line_bytes = state.line_bytes(token.start.line).unwrap_or(&[]);
                        let name =
                            &line_bytes[token.start.column..token.start.column + token.length];
                        tree.node_mut(node).data = Data::Variable { scope, name };
                        wanted = 0;
                        tree.set(link, Some(node));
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
                        let line_bytes = state.line_bytes(token.start.line).unwrap_or(&[]);
                        node = new!(12);
                        let name =
                            &line_bytes[token.start.column..token.start.column + token.length];
                        tree.node_mut(node).data = Data::Variable { scope: 0, name };
                        mark!("IdentifierKey");
                    } else {
                        let (value, base, is_float) = token.number();
                        if is_float {
                            node = new!(25);
                            tree.node_mut(node).data = Data::Float(f64::from_bits(value));
                            mark!("Float");
                        } else {
                            node = new!(24);
                            tree.node_mut(node).data = Data::Integer(value);
                            let prefix = match base {
                                2 | 16 => 2,
                                8 => 1,
                                _ => 0,
                            };
                            mark_span!(token.start, prefix, "NumberPrefix");
                            mark_span!(
                                shift_position(token.start, prefix),
                                token.length - prefix,
                                "Number"
                            );
                        }
                    }
                    wanted = 0;
                    tree.set(top, Some(node));
                }
                11 => {
                    missing_value!(c"E15: Unexpected dot: %.*s");
                    let node;
                    if previous.kind == 2 {
                        if parse_type == Mode::Assignment {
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
                    if token.is_closed() {
                        let mut empty_call = false;
                        if wanted == 1 {
                            if stack.len() > 1 && tree.node_at(stack_back(&stack, 1)).kind == 10 {
                                stack.pop();
                                empty_call = true;
                            }
                            if !empty_call {
                                error!(c"E15: Expected value, got parenthesis: %.*s");
                                let node = new!(0);
                                tree.node_mut(node).length = 0;
                                tree.set(top, Some(node));
                            }
                        } else {
                            stack.pop();
                        }
                        let mut new_top: Option<Link> = None;
                        while !stack.is_empty()
                            && new_top.is_none_or(|link| !matches!(tree.node_at(link).kind, 9 | 10))
                        {
                            new_top = Some(stack_pop(&mut stack));
                        }
                        let final_top = if let Some(link) =
                            new_top.filter(|&link| matches!(tree.node_at(link).kind, 9 | 10))
                        {
                            if tree.node_at(link).kind == 9 {
                                mark!("NestingParenthesis");
                            } else {
                                mark!("CallingParenthesis");
                            }
                            link
                        } else {
                            let link = new_top.unwrap_or(top);
                            error!(c"E15: Unexpected closing parenthesis: %.*s");
                            mark!("NestingParenthesis");
                            let node = tree.new_node(9);
                            let children = tree.get(link);
                            let entry = tree.node_mut(node);
                            entry.start = token.start;
                            entry.length = 0;
                            entry.children = children;
                            tree.set(link, Some(node));
                            link
                        };
                        stack.push(final_top);
                        wanted = 0;
                    } else {
                        if wanted == 1 {
                            let node = new!(9);
                            tree.set(top, Some(node));
                            stack.push(Link::Children(node));
                            mark!("NestingParenthesis");
                        } else {
                            if previous.kind == 2 && !matches!(tree.node_at(top).kind, 11 | 13 | 17)
                            {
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
                    tree.node_mut(value).data = Data::Colon(false);
                    tree.set(stack_last(&stack), Some(value));
                    stack.push(Link::Children(value));
                }
                15 | 16 => {
                    let double = token_kind == 16;
                    let closed = token.is_closed();
                    if !closed {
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
                    tree.set(top, Some(node));
                    reovim_viml_quoted_string(
                        &mut state,
                        tree.node_mut(node),
                        QuotedToken {
                            start: token.start,
                            length: token.length,
                            double,
                            closed,
                        },
                        invalid,
                    );
                    wanted = 0;
                }
                26 => {
                    if parse_type == Mode::Assignment {
                        types.pop();
                    } else if parse_type == Mode::ListAssignment {
                        types.truncate(types.len() - 2);
                        error!(
                            c"E475: Expected closing bracket to end list assignment lvalue: %.*s"
                        );
                    } else {
                        error!(c"E15: Misplaced assignment: %.*s");
                    }
                    missing_value!(c"E15: Unexpected assignment: %.*s");
                    let op = token.scalar();
                    let node = new!(38);
                    tree.node_mut(node).data = Data::Scalar(op);
                    match op {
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
        let adv_len = state.last_line_len();
        state.advance(adv_len, token.length);
    }

    if wanted == 1 && !matches!(stack_last(&types), Mode::LambdaArguments(_)) {
        let pos = state.position;
        set_error(
            state.line_bytes(pos.line),
            &mut error,
            c"E15: Expected value, got EOC: %.*s",
            pos.column,
        );
    } else if stack.len() != 1 {
        stack.pop();
        while error.is_none() && !stack.is_empty() {
            let link = stack_pop(&mut stack);
            let node = tree.node_at(link);
            let message = match node.kind {
                10 => Some(c"E116: Missing closing parenthesis for function call: %.*s"),
                9 => Some(c"E110: Missing closing parenthesis for nested expression: %.*s"),
                6 => Some(c"E697: Missing end of List ']': %.*s"),
                16 => Some(c"E723: Missing end of Dictionary '}': %.*s"),
                14 | 17 => Some(c"E15: Missing closing figure brace: %.*s"),
                15 => Some(c"E15: Missing closing figure brace for lambda: %.*s"),
                3 if !node.has_colon() => Some(c"E109: Missing ':' after '?': %.*s"),
                _ => None,
            };
            if let Some(message) = message {
                let pos = node.start;
                set_error(state.line_bytes(pos.line), &mut error, message, pos.column);
            }
        }
    }

    let length = if state.position.line == 1 {
        source.len()
    } else {
        state.position.column
    };
    Parsed {
        error,
        highlights: state.colors.unwrap_or_default(),
        length,
        tree,
    }
}
