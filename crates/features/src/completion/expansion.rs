//! User-command quoting and replacement tokens (`<args>`, `<q-args>`, `<mods>`, ...).
use super::modifiers::{CommandModifiers, reovim_uc_mods};

/// What the replacement tokens of one user-command call stand for.
pub struct ExpansionState<'a> {
    pub argument: &'a [u8],
    /// The arguments as `nvim_cmd()` split them; `None` when `argument` is still to be split.
    pub arguments: Option<Vec<&'a [u8]>>,
    pub line1: i64,
    pub line2: i64,
    pub default: i64,
    pub address_count: i32,
    pub register: i32,
    pub force: bool,
    pub single_argument: bool,
    pub modifiers: CommandModifiers,
}

/// The `q-` or `f-` in front of a token name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    None,
    Quoted,
    Split,
}

#[derive(Clone, Copy)]
enum Token {
    Arguments,
    Bang,
    Count,
    Line1,
    Line2,
    Range,
    LessThan,
    Register,
    Modifiers,
}

const TOKENS: [(&[u8], Token); 10] = [
    (b"args>", Token::Arguments),
    (b"bang>", Token::Bang),
    (b"count>", Token::Count),
    (b"line1>", Token::Line1),
    (b"line2>", Token::Line2),
    (b"range>", Token::Range),
    (b"lt>", Token::LessThan),
    (b"reg>", Token::Register),
    (b"register>", Token::Register),
    (b"mods>", Token::Modifiers),
];

/// Appends `text` with a backslash before every backslash and double quote.
fn escape(text: &[u8], out: &mut Vec<u8>) {
    let mut rest = text;
    while let Some(at) = rest.iter().position(|byte| matches!(byte, b'\\' | b'"')) {
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(&[b'\\', rest[at]]);
        rest = &rest[at + 1..];
    }
    out.extend_from_slice(rest);
}

/// Appends the unsplit `text` with `", "` for each run of blanks. `\\` stays as it is and an
/// escaped blank belongs to its argument; blanks at the end are dropped.
///
/// A multibyte character and its composing characters hold no ASCII byte after the first one, so
/// every byte that is not special here is copied as it is.
fn escape_and_split(text: &[u8], out: &mut Vec<u8>) {
    let mut rest = text;
    while let Some(at) = rest
        .iter()
        .position(|byte| matches!(byte, b'\\' | b'"' | b' ' | b'\t'))
    {
        out.extend_from_slice(&rest[..at]);
        rest = &rest[at..];
        match *rest {
            [b'\\', b'\\', ref tail @ ..] => {
                out.extend_from_slice(b"\\\\");
                rest = tail;
            }
            [b'\\', blank @ (b' ' | b'\t'), ref tail @ ..] => {
                out.push(blank);
                rest = tail;
            }
            [special @ (b'\\' | b'"'), ref tail @ ..] => {
                out.extend_from_slice(&[b'\\', special]);
                rest = tail;
            }
            _ => {
                let blanks = rest.iter().take_while(|byte| matches!(byte, b' ' | b'\t'));
                rest = &rest[blanks.count()..];
                if rest.is_empty() {
                    return;
                }
                out.extend_from_slice(b"\", \"");
            }
        }
    }
    out.extend_from_slice(rest);
}

/// `<f-args>`: the arguments as a list of quoted strings, `"a", "b"`.
fn split_arguments(state: &ExpansionState<'_>, out: &mut Vec<u8>) {
    out.push(b'"');
    match &state.arguments {
        None => escape_and_split(state.argument, out),
        Some(arguments) => {
            for (index, argument) in arguments.iter().enumerate() {
                if index != 0 {
                    out.extend_from_slice(b"\", \"");
                }
                escape(argument, out);
            }
        }
    }
    out.push(b'"');
}

/// Appends `text`, between two `mark`s when the token had a `q-` or `f-`.
fn enclose(text: &[u8], mark: u8, quote: Quote, out: &mut Vec<u8>) {
    if quote == Quote::None {
        out.extend_from_slice(text);
    } else {
        out.push(mark);
        out.extend_from_slice(text);
        out.push(mark);
    }
}

/// Appends what `code` (`<...>`, up to the first `>`) stands for. Returns false, with `out`
/// untouched, when it is not a replacement token.
pub(super) fn expand_token(code: &[u8], state: &ExpansionState<'_>, out: &mut Vec<u8>) -> bool {
    let (quote, name) = match code.get(1..).unwrap_or_default() {
        [b'q' | b'Q', b'-', name @ ..] => (Quote::Quoted, name),
        [b'f' | b'F', b'-', name @ ..] => (Quote::Split, name),
        name => (Quote::None, name),
    };
    let Some(&(_, token)) = TOKENS
        .iter()
        .find(|(token, _)| token.eq_ignore_ascii_case(name))
    else {
        return false;
    };
    match token {
        Token::Arguments => {
            if state.argument.is_empty() {
                if quote == Quote::Quoted {
                    out.extend_from_slice(b"''");
                }
                return true;
            }
            match quote {
                Quote::None => out.extend_from_slice(state.argument),
                Quote::Split if !state.single_argument => split_arguments(state, out),
                Quote::Quoted | Quote::Split => {
                    out.push(b'"');
                    escape(state.argument, out);
                    out.push(b'"');
                }
            }
        }
        Token::Bang => {
            let bang: &[u8] = if state.force { b"!" } else { b"" };
            enclose(bang, b'"', quote, out);
        }
        Token::Count | Token::Line1 | Token::Line2 | Token::Range => {
            let number = match token {
                Token::Count if state.address_count > 0 => state.line2,
                Token::Count => state.default,
                Token::Line1 => state.line1,
                Token::Line2 => state.line2,
                _ => i64::from(state.address_count),
            };
            // nvim formats into 20 bytes including the NUL, which cuts the last digit of i64::MIN.
            let text = number.to_string();
            enclose(&text.as_bytes()[..text.len().min(19)], b'"', quote, out);
        }
        Token::LessThan => out.push(b'<'),
        Token::Register => {
            let name = [state.register as u8];
            let name: &[u8] = if state.register != 0 { &name } else { b"" };
            enclose(name, b'\'', quote, out);
        }
        Token::Modifiers => {
            out.extend_from_slice(&reovim_uc_mods(&state.modifiers, quote != Quote::None));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(argument: &[u8]) -> ExpansionState<'_> {
        ExpansionState {
            argument,
            arguments: None,
            line1: 3,
            line2: i64::MIN,
            default: 7,
            address_count: 0,
            register: 0,
            force: true,
            single_argument: false,
            modifiers: CommandModifiers {
                flags: 0,
                split: 0,
                tab: 0,
                verbose: 0,
            },
        }
    }

    fn expand(code: &[u8], state: &ExpansionState<'_>) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        expand_token(code, state, &mut out).then_some(out)
    }

    #[test]
    fn arguments_are_quoted_and_split() {
        let text = state(br#"a\ b  c\\d "e\f "#);
        assert_eq!(expand(b"<args>", &text).unwrap(), text.argument);
        assert_eq!(
            expand(b"<Q-ARGS>", &text).unwrap(),
            br#""a\\ b  c\\\\d \"e\\f ""#
        );
        assert_eq!(
            expand(b"<f-args>", &text).unwrap(),
            br#""a b", "c\\d", "\"e\\f""#
        );
        let mut split = state(b"a b c");
        split.arguments = Some(vec![b"a b", b"c\\"]);
        assert_eq!(expand(b"<f-args>", &split).unwrap(), br#""a b", "c\\""#);
        split.single_argument = true;
        assert_eq!(expand(b"<f-args>", &split).unwrap(), br#""a b c""#);
    }

    #[test]
    fn empty_arguments_and_unknown_tokens() {
        let empty = state(b"");
        assert_eq!(expand(b"<args>", &empty).unwrap(), b"");
        assert_eq!(expand(b"<q-args>", &empty).unwrap(), b"''");
        assert_eq!(expand(b"<f-args>", &empty).unwrap(), b"");
        let mut single = state(b"");
        single.single_argument = true;
        assert_eq!(expand(b"<f-args>", &single).unwrap(), b"");
        for code in [b"<>".as_slice(), b"<q->", b"<arg>", b"<argss>", b"<x-args>"] {
            assert_eq!(expand(code, &empty), None);
        }
    }

    #[test]
    fn numbers_marks_and_registers() {
        let mut call = state(b"");
        assert_eq!(expand(b"<count>", &call).unwrap(), b"7");
        assert_eq!(expand(b"<q-line1>", &call).unwrap(), b"\"3\"");
        assert_eq!(expand(b"<line2>", &call).unwrap(), b"-922337203685477580");
        assert_eq!(expand(b"<q-bang>", &call).unwrap(), b"\"!\"");
        assert_eq!(expand(b"<q-reg>", &call).unwrap(), b"''");
        call.register = i32::from(b'x');
        assert_eq!(expand(b"<f-register>", &call).unwrap(), b"'x'");
        assert_eq!(expand(b"<reg>", &call).unwrap(), b"x");
        assert_eq!(expand(b"<lt>", &call).unwrap(), b"<");
    }
}
