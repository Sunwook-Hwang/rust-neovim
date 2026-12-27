//! Vimscript assertions retain Native diagnostics and reentrant command state.
use super::*;
use crate::value::TypedPayload;
use crate::value::arg_check::ArgType;
use crate::value::execution_stack::{self, SourceName};
use crate::value::expression::evaluator::{encode, pattern_match};
use crate::value::owned::OwnedDict;
use core::ffi::CStr;
use std::ffi::CString;
mod retired;

const EQUALFILE_ERROR_MAX_BYTES: usize = 1024;

fn matches_expected_bool(arg: ValueRef<'_>, truth: bool) -> bool {
    match arg.scalar_snapshot() {
        Some(ScalarSnapshot::Number(n)) => (n != 0) == truth,
        Some(ScalarSnapshot::Bool(b)) => b == i32::from(truth),
        _ => false,
    }
}

fn format_int_out_of_range(lower: i64, upper: i64, actual: i64) -> Option<String> {
    (actual < lower || actual > upper).then(|| format!("range {lower} - {upper},"))
}

/// What an assertion says about its two values.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Claim {
    Equal,
    NotEqual,
    Match,
    NotMatch,
    /// `assert_fails()`: the wanted text stands in quotes.
    Fails,
    Other,
}

/// What an assertion wanted.
#[derive(Clone, Copy)]
enum Wanted<'a> {
    Value(&'a Value),
    Text(&'a [u8]),
}

/// Adds the message of a failed assertion to `v:errors`. `message` is the last argument, if there is one.
fn fail(message: Option<&Value>, wanted: Wanted<'_>, actual: &Value, claim: Claim) -> i64 {
    let mut msg = Vec::with_capacity(100);
    reovim_testing_prepare(&mut msg);
    reovim_testing_fill(&mut msg, message, wanted, actual, claim);
    retired::assert_error(&msg);
    1
}

fn reovim_testing_equal(args: &[Value], claim: Claim) -> i64 {
    if args[0].equals(&args[1], false) == (claim == Claim::Equal) {
        return 0;
    }
    fail(args.get(2), Wanted::Value(&args[0]), &args[1], claim)
}

fn reovim_testing_match(args: &[Value], claim: Claim) -> i64 {
    let (mut first, mut second) = ([0; 65], [0; 65]);
    let pattern = args[0].text(&mut first);
    let text = args[1].text(&mut second);
    let (Some(pattern), Some(text)) = (pattern, text) else {
        return 0;
    };
    if pattern_match(pattern, text, false) == (claim == Claim::Match) {
        return 0;
    }
    fail(args.get(2), Wanted::Value(&args[0]), &args[1], claim)
}

fn reovim_testing_beeps(args: &[Value], no_beep: bool) -> i64 {
    let mut number = [0; 65];
    let command = args[0].text(&mut number);
    let mut result = 0;
    reovim_base::editor_globals::set_called_vim_beep(false);
    reovim_base::editor_globals::set_suppress_errthrow(true);
    reovim_base::editor_globals::set_emsg_silent(0);
    // Without a text the command is empty: it still clears the error of the wrong type.
    retired::do_cmdline_cmd(command.unwrap_or_default());
    if reovim_base::editor_globals::called_vim_beep() == no_beep {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        msg.extend_from_slice(if no_beep {
            b"command did beep: "
        } else {
            b"command did not beep: "
        });
        msg.extend_from_slice(command.unwrap_or_default().to_bytes());
        retired::assert_error(&msg);
        result = 1;
    }
    reovim_base::editor_globals::set_suppress_errthrow(false);
    reovim_base::editor_globals::set_emsg_on_display(false);
    result
}

/// Ends a message of `assert_fails()` with its third argument, or with the command.
fn reovim_testing_append(out: &mut Vec<u8>, args: &[Value], command: Option<&CStr>) {
    if let Some(message) = args.get(2) {
        encode::append_echo(message, out);
    } else if let Some(command) = command {
        out.extend_from_slice(command.to_bytes());
    }
}

fn reovim_testing_inrange(args: &[Value]) -> i64 {
    let mut expected = [0u8; 200];
    let text = if args[..3].iter().any(|arg| arg.kind == FLOAT) {
        let [lower, upper, actual] = [0, 1, 2].map(|at: usize| args[at].get_float());
        if !(actual < lower || actual > upper) {
            return 0;
        }
        crate::message::format_to_buf(
            &mut expected,
            c"range %g - %g,",
            &[
                crate::message::FormatArg::Float(lower),
                crate::message::FormatArg::Float(upper),
            ],
        );
        c_str_bytes(&expected).to_vec()
    } else {
        let [lower, upper, actual] =
            [0, 1, 2].map(|at: usize| ValueRef::from_value(&args[at]).number_checked());
        let (Some(lower), Some(upper), Some(actual)) = (lower, upper, actual) else {
            return 0;
        };
        let Some(text) = format_int_out_of_range(lower, upper, actual) else {
            return 0;
        };
        text.into_bytes()
    };
    fail(args.get(3), Wanted::Text(&text), &args[2], Claim::Other)
}

pub fn f_assert_equal(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_equal(args, Claim::Equal));
}
pub fn f_assert_notequal(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_equal(args, Claim::NotEqual));
}
pub fn f_assert_match(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_match(args, Claim::Match));
}
pub fn f_assert_notmatch(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_match(args, Claim::NotMatch));
}
fn reovim_testing_bool(args: &[Value], truth: bool, name: &[u8]) -> i64 {
    if matches_expected_bool(ValueRef::from_value(&args[0]), truth) {
        return 0;
    }
    fail(args.get(1), Wanted::Text(name), &args[0], Claim::Other)
}
pub fn f_assert_true(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_bool(args, true, b"True"));
}
pub fn f_assert_false(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_bool(args, false, b"False"));
}
pub fn f_assert_beeps(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_beeps(args, false));
}
pub fn f_assert_nobeep(args: &mut [Value], ret: &mut Value) {
    ret.set_number(reovim_testing_beeps(args, true));
}
pub fn f_assert_inrange(args: &mut [Value], ret: &mut Value) {
    if (0..3).all(|at| ArgType::FloatOrNumber.check(&args[at], at))
        && args
            .get(3)
            .is_none_or(|message| ArgType::String.check(message, 3))
    {
        ret.set_number(reovim_testing_inrange(args));
    }
}
pub fn f_assert_report(args: &mut [Value], ret: &mut Value) {
    let mut msg = Vec::with_capacity(100);
    reovim_testing_prepare(&mut msg);
    let mut buffer = [0; 65];
    msg.extend_from_slice(args[0].text(&mut buffer).unwrap_or_default().to_bytes());
    retired::assert_error(&msg);
    ret.set_number(1);
}
/// `test_garbagecollect_now()`: takes no argument and gives no result.
pub fn f_test_garbagecollect_now(_ret: &mut Value) {
    if retired::get_vim_var_nr(retired::VV_TESTING) == 0 {
        retired::emsg_cstr(c"E1142: Calling test_garbagecollect_now() while v:testing is not set");
    } else {
        retired::garbage_collect(true);
    }
}
/// `test_write_list_log()`: only looks at the type of its argument, as there is no list log.
pub fn f_test_write_list_log(args: &mut [Value], _ret: &mut Value) {
    let _ = args[0].text(&mut [0; 65]);
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|part| part == needle)
}

fn c_str_bytes(buf: &[u8]) -> &[u8] {
    buf.split(|&b| b == 0).next().unwrap_or(buf)
}

const fn wrong_argument_msg(argument: i32) -> &'static core::ffi::CStr {
    match argument {
        2 => c"E856: \"assert_fails()\" second argument must be a string or a list with one or two strings",
        4 => c"E1115: \"assert_fails()\" fourth argument must be a number",
        _ => c"E1116: \"assert_fails()\" fifth argument must be a string",
    }
}

/// Begins the message of a failed assertion with the place of the script.
fn reovim_testing_prepare(out: &mut Vec<u8>) {
    let source = retired::estack_sfile(SourceName::Here);
    let line = execution_stack::line();
    if let Some(source) = &source {
        out.extend_from_slice(source.to_bytes());
        if line > 0 {
            out.push(b' ');
        }
    }
    if line > 0 {
        out.extend_from_slice(format!("line {line}").as_bytes());
    }
    if source.is_some() || line > 0 {
        out.extend_from_slice(b": ");
    }
}
/// Appends a single character (1-byte ASCII or multi-byte UTF-8 sequence) to `out`,
/// escaping control characters and backslashes in Vim's `assert_*` diagnostic format.
fn push_escaped_char(out: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.len() > 1 {
        out.extend_from_slice(bytes);
        return;
    }
    let Some(&b) = bytes.first() else {
        return;
    };
    match b {
        8 => out.extend_from_slice(b"\\b"),
        27 => out.extend_from_slice(b"\\e"),
        12 => out.extend_from_slice(b"\\f"),
        10 => out.extend_from_slice(b"\\n"),
        9 => out.extend_from_slice(b"\\t"),
        13 => out.extend_from_slice(b"\\r"),
        b'\\' => out.extend_from_slice(b"\\\\"),
        b if b < b' ' || b == 127 => {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            out.extend_from_slice(&[b'\\', b'x', HEX[(b >> 4) as usize], HEX[(b & 15) as usize]]);
        }
        b => out.push(b),
    }
}

/// Formats `text` for `assert_*` diagnostics, escaping control characters and collapsing
/// runs of more than 20 identical characters into `\[<char> occurs <N> times]`.
fn format_shortened_text(text: Option<&[u8]>) -> Vec<u8> {
    let Some(mut rest) = text else {
        return b"NULL".to_vec();
    };
    let mut out = Vec::with_capacity(rest.len());
    while !rest.is_empty() {
        let char_len = match core::str::from_utf8(rest) {
            Ok(s) => s.chars().next().map_or(1, char::len_utf8),
            Err(e) => {
                if e.valid_up_to() > 0 {
                    rest[..e.valid_up_to()]
                        .iter()
                        .next()
                        .and_then(|_| {
                            core::str::from_utf8(&rest[..e.valid_up_to()])
                                .ok()
                                .and_then(|s| s.chars().next())
                                .map(char::len_utf8)
                        })
                        .unwrap_or(1)
                } else {
                    1
                }
            }
        };
        let unit = &rest[..char_len];
        let mut repeats = 1usize;
        let mut next = &rest[char_len..];
        while next.starts_with(unit) {
            repeats += 1;
            next = &next[char_len..];
        }
        if repeats > 20 {
            out.extend_from_slice(b"\\[");
            push_escaped_char(&mut out, unit);
            out.extend_from_slice(b" occurs ");
            out.extend_from_slice(repeats.to_string().as_bytes());
            out.extend_from_slice(b" times]");
            rest = next;
        } else {
            push_escaped_char(&mut out, unit);
            rest = &rest[char_len..];
        }
    }
    out
}
/// The items of `left` and `right` that are not the same in both, and how many are.
fn differing_items(left: &Dict, right: &Dict) -> (OwnedDict, OwnedDict, usize) {
    let (mut wanted, mut got) = (OwnedDict::new(), OwnedDict::new());
    let mut omitted = 0;
    for (item, hash) in left.items() {
        let name = item.name().to_bytes();
        let other = right.find_hashed(name, hash).map(|other| &other.value);
        if other.is_some_and(|other| item.value.equals(other, false)) {
            omitted += 1;
            continue;
        }
        wanted.insert(name, item.value.duplicate());
        if let Some(other) = other {
            got.insert(name, other.duplicate());
        }
    }
    for (item, hash) in right.items() {
        let name = item.name().to_bytes();
        if left.find_hashed(name, hash).is_none() {
            got.insert(name, item.value.duplicate());
        }
    }
    (wanted, got, omitted)
}

/// `fill_assert_error()`.
fn reovim_testing_fill(
    out: &mut Vec<u8>,
    message: Option<&Value>,
    wanted: Wanted<'_>,
    actual: &Value,
    claim: Claim,
) {
    let is_empty = |message: &Value| {
        message.kind == STRING && message.as_text().unwrap_or_default().is_empty()
    };
    if let Some(message) = message.filter(|message| !is_empty(message)) {
        encode::append_echo(message, out);
        out.extend_from_slice(b": ");
    }
    out.extend_from_slice(match claim {
        Claim::Match | Claim::NotMatch => b"Pattern ",
        Claim::NotEqual => b"Expected not equal to ",
        _ => b"Expected ",
    });
    let mut omitted = 0;
    let mut actual_text = None;
    match wanted {
        Wanted::Value(expected) => {
            let text = if claim != Claim::NotEqual
                && let (Some(left), Some(right)) = (expected.as_dict(), actual.as_dict())
            {
                let (wanted, got, same) = differing_items(left, right);
                omitted = same;
                let text = encode::string(&wanted.as_value());
                actual_text = Some(encode::string(&got.as_value()));
                text
            } else {
                encode::string(expected)
            };
            out.extend_from_slice(&format_shortened_text(Some(&text)));
        }
        Wanted::Text(text) => {
            let quote: &[u8] = if claim == Claim::Fails { b"'" } else { b"" };
            out.extend_from_slice(quote);
            out.extend_from_slice(&format_shortened_text(Some(text)));
            out.extend_from_slice(quote);
        }
    }
    if claim == Claim::NotEqual {
        return;
    }
    out.extend_from_slice(match claim {
        Claim::Match => b" does not match ",
        Claim::NotMatch => b" does match ",
        _ => b" but got ",
    });
    let text = actual_text.unwrap_or_else(|| encode::string(actual));
    out.extend_from_slice(&format_shortened_text(Some(&text)));
    if omitted != 0 {
        let suffix = if omitted == 1 { "" } else { "s" };
        out.extend_from_slice(format!(" - {omitted} equal item{suffix} omitted").as_bytes());
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EqualFileDiff {
    summary: Vec<u8>,
    line1: Vec<u8>,
    line2: Vec<u8>,
}

fn open_binary_file(path: &[u8]) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        std::fs::File::open(std::ffi::OsStr::from_bytes(path))
    }
    #[cfg(not(unix))]
    {
        let text = core::str::from_utf8(path)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidInput, err))?;
        std::fs::File::open(text)
    }
}

fn cant_read_file_diff(path: &[u8]) -> EqualFileDiff {
    let mut summary = Vec::with_capacity(22 + path.len());
    summary.extend_from_slice(b"E485: Can't read file ");
    summary.extend_from_slice(path);
    summary.truncate(EQUALFILE_ERROR_MAX_BYTES);
    EqualFileDiff {
        summary,
        line1: Vec::new(),
        line2: Vec::new(),
    }
}

fn next_byte(reader: &mut impl std::io::BufRead) -> Option<u8> {
    let buf = loop {
        match reader.fill_buf() {
            Ok(bytes) => break bytes,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    };
    let byte = *buf.first()?;
    reader.consume(1);
    Some(byte)
}

fn compare_readers(
    first: &mut impl std::io::BufRead,
    second: &mut impl std::io::BufRead,
) -> Option<EqualFileDiff> {
    let mut line = 1i64;
    let mut count = 0i64;
    let mut line1 = [0u8; 200];
    let mut line2 = [0u8; 200];
    let mut index = 0usize;
    loop {
        match (next_byte(first), next_byte(second)) {
            (None, None) => return None,
            (None, Some(_)) => {
                return Some(EqualFileDiff {
                    summary: b"first file is shorter".to_vec(),
                    line1: line1[..index].to_vec(),
                    line2: line2[..index].to_vec(),
                });
            }
            (Some(_), None) => {
                return Some(EqualFileDiff {
                    summary: b"second file is shorter".to_vec(),
                    line1: line1[..index].to_vec(),
                    line2: line2[..index].to_vec(),
                });
            }
            (Some(left), Some(right)) => {
                line1[index] = left;
                line2[index] = right;
                index += 1;
                if left != right {
                    return Some(EqualFileDiff {
                        summary: format!("difference at byte {count}, line {line}").into_bytes(),
                        line1: line1[..index].to_vec(),
                        line2: line2[..index].to_vec(),
                    });
                }
                if left == b'\n' {
                    line = line.wrapping_add(1);
                    index = 0;
                } else if index + 2 == line1.len() {
                    line1.copy_within(100..index, 0);
                    line2.copy_within(100..index, 0);
                    index -= 100;
                }
                count = count.wrapping_add(1);
            }
        }
    }
}

fn compare_files_for_assert(path1: &[u8], path2: &[u8]) -> Option<EqualFileDiff> {
    let Ok(file1) = open_binary_file(path1) else {
        return Some(cant_read_file_diff(path1));
    };
    let Ok(file2) = open_binary_file(path2) else {
        return Some(cant_read_file_diff(path2));
    };
    let mut reader1 = std::io::BufReader::new(file1);
    let mut reader2 = std::io::BufReader::new(file2);
    compare_readers(&mut reader1, &mut reader2)
}

fn format_equalfile_diff(diff: &EqualFileDiff, out: &mut Vec<u8>) {
    out.extend_from_slice(&diff.summary);
    if !diff.line1.is_empty() {
        out.extend_from_slice(b" after \"");
        out.extend_from_slice(&diff.line1);
        if c_str_bytes(&diff.line1) != c_str_bytes(&diff.line2) {
            out.extend_from_slice(b"\" vs \"");
            out.extend_from_slice(&diff.line2);
        }
        out.extend_from_slice(b"\"");
    }
}

pub fn f_assert_equalfile(args: &mut [Value], ret: &mut Value) {
    let mut first = [0u8; 65];
    let mut second = [0u8; 65];
    let name1 = ValueRef::from_value(&args[0]).str_bytes(&mut first);
    let name2 = ValueRef::from_value(&args[1]).str_bytes(&mut second);
    let (Some(name1), Some(name2)) = (name1, name2) else {
        return;
    };
    if let Some(diff) = compare_files_for_assert(name1, name2) {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        if let Some(message) = args.get(2) {
            encode::append_echo(message, &mut msg);
            msg.extend_from_slice(b": ");
        }
        format_equalfile_diff(&diff, &mut msg);
        retired::assert_error(&msg);
        ret.set_number(1);
    }
}
pub fn f_assert_exception(args: &mut [Value], ret: &mut Value) {
    let mut buffer = [0; 65];
    let error = args[0].text(&mut buffer);
    let exception = retired::vim_var_text(retired::VV_EXCEPTION);
    if exception.is_empty() {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        msg.extend_from_slice(b"v:exception is not set");
        retired::assert_error(&msg);
        ret.set_number(1);
    } else if let Some(error) = error
        && !contains_bytes(exception.to_bytes(), error.to_bytes())
    {
        ret.set_number(fail(
            args.get(1),
            Wanted::Value(&args[0]),
            &borrowed_text(Some(&exception)),
            Claim::Other,
        ));
    }
}

/// `text` as a value that does not own it: it is not cleared, and it does not outlive the text.
fn borrowed_text(text: Option<&CStr>) -> Value {
    Value::new(TypedPayload::Text(
        text.map_or(ptr::null_mut(), |text| text.as_ptr().cast_mut().cast()),
    ))
}

/// What `assert_fails()` wanted and did not get: one of its arguments, or a pattern out of the list.
enum WantedError {
    Argument(usize),
    Pattern(CString),
}
enum Actual {
    Message(CString),
    Line(i64),
    Context(Option<CString>),
}

/// Compares the error of the command of `assert_fails()` with the arguments after it. `Err` has the
/// number of an argument of a wrong type, 0 when its error was given already.
fn fails_difference(args: &[Value]) -> Result<Option<(WantedError, Actual)>, i32> {
    use reovim_base::editor_globals as editor;
    let mut actual = editor::EMSG_ASSERT_FAILS_MSG
        .get()
        .unwrap_or_else(|| c"[unknown]".to_owned());
    let mut wanted = None;
    if args[1].kind == STRING {
        let expected = args[1].as_text().unwrap_or_default();
        if !contains_bytes(actual.to_bytes(), expected.to_bytes()) {
            wanted = Some(WantedError::Argument(1));
        }
    } else if args[1].kind == LIST {
        let list = args[1].as_list().filter(|list| list.len() <= 2);
        let Some((list, first)) = list.and_then(|list| Some((list, list.front()?))) else {
            return Err(2);
        };
        let mut buffer = [0; 65];
        let Some(expected) = first.text(&mut buffer) else {
            return Err(0);
        };
        if !pattern_match(expected, &actual, false) {
            wanted = Some(WantedError::Pattern(expected.to_owned()));
        } else if let Some(second) = list.find(1) {
            actual = retired::vim_var_text(retired::VV_ERRMSG);
            let Some(expected) = second.text(&mut buffer) else {
                return Err(0);
            };
            if !pattern_match(expected, &actual, false) {
                wanted = Some(WantedError::Pattern(expected.to_owned()));
            }
        }
    } else {
        return Err(2);
    }
    if let Some(wanted) = wanted {
        return Ok(Some((wanted, Actual::Message(actual))));
    }
    let Some(line) = args.get(3) else {
        return Ok(None);
    };
    let Some(number) = line.as_number().filter(|_| line.kind == NUMBER) else {
        return Err(4);
    };
    let actual_line = editor::emsg_assert_fails_lnum();
    if number >= 0 && number != actual_line {
        return Ok(Some((WantedError::Argument(3), Actual::Line(actual_line))));
    }
    let Some(context) = args.get(4) else {
        return Ok(None);
    };
    if context.kind != STRING {
        return Err(5);
    }
    let actual_context = editor::EMSG_ASSERT_FAILS_CONTEXT.get();
    let differs = context.as_text().is_some_and(|pattern| {
        !pattern_match(
            pattern,
            actual_context.as_deref().unwrap_or_default(),
            false,
        )
    });
    Ok(differs.then_some((WantedError::Argument(4), Actual::Context(actual_context))))
}

/// The command and the patterns may run other code, so the state of the error is read again after each.
pub fn f_assert_fails(args: &mut [Value], ret: &mut Value) {
    use reovim_base::editor_globals as editor;
    let args = &*args;
    let saved = editor::trylevel();
    let before = editor::called_emsg();
    let fits = |at: usize, kind: ArgType| args.get(at).is_none_or(|arg| kind.check(arg, at));
    if !ArgType::StringOrNumber.check(&args[0], 0)
        || !fits(1, ArgType::StringOrList)
        || !fits(3, ArgType::Number)
        || !fits(4, ArgType::String)
    {
        return;
    }
    editor::set_trylevel(0);
    editor::set_suppress_errthrow(true);
    editor::set_in_assert_fails(true);
    editor::adjust_no_wait_return(1);
    let mut number = [0; 65];
    let command = args[0].text(&mut number);
    // Without a text the command is empty: it still clears the error of the wrong type.
    retired::do_cmdline_cmd(command.unwrap_or_default());
    editor::set_trylevel(saved);
    editor::set_suppress_errthrow(false);
    let mut wrong = 0;
    if editor::called_emsg() == before {
        let mut msg = Vec::with_capacity(100);
        reovim_testing_prepare(&mut msg);
        msg.extend_from_slice(b"command did not fail: ");
        reovim_testing_append(&mut msg, args, command);
        retired::assert_error(&msg);
        ret.set_number(1);
    } else if args.len() > 1 {
        match fails_difference(args) {
            Err(argument) => wrong = argument,
            Ok(None) => {}
            Ok(Some((wanted, actual))) => {
                let actual = match &actual {
                    Actual::Message(text) => borrowed_text(Some(text)),
                    Actual::Line(line) => Value::new(TypedPayload::Number(*line)),
                    Actual::Context(text) => borrowed_text(text.as_deref()),
                };
                let wanted = match &wanted {
                    WantedError::Argument(at) => Wanted::Value(&args[*at]),
                    WantedError::Pattern(pattern) => Wanted::Text(pattern.to_bytes()),
                };
                let mut msg = Vec::with_capacity(100);
                reovim_testing_prepare(&mut msg);
                reovim_testing_fill(&mut msg, args.get(2), wanted, &actual, Claim::Fails);
                msg.extend_from_slice(b": ");
                reovim_testing_append(&mut msg, args, command);
                retired::assert_error(&msg);
                ret.set_number(1);
            }
        }
    }
    editor::set_trylevel(saved);
    editor::set_suppress_errthrow(false);
    editor::set_in_assert_fails(false);
    editor::set_did_emsg(0);
    editor::set_got_int(false);
    editor::set_msg_col(0);
    editor::adjust_no_wait_return(-1);
    editor::set_need_wait_return(false);
    editor::set_emsg_on_display(false);
    retired::msg_reset_scroll();
    editor::set_lines_left(reovim_base::live_state::screen_rows());
    editor::EMSG_ASSERT_FAILS_MSG.take();
    retired::set_vim_string(retired::VV_ERRMSG, None);
    if wrong != 0 {
        retired::emsg_cstr(wrong_argument_msg(wrong));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BOOL, DICT, NUMBER, STRING, TypedPayload, Value, ValueRef, compare_files_for_assert,
        compare_readers, format_equalfile_diff, format_int_out_of_range, format_shortened_text,
        matches_expected_bool, push_escaped_char,
    };
    use core::ptr;
    use std::io::BufReader;

    #[test]
    fn matches_expected_bool_handles_numbers_bools_and_other_kinds() {
        let num_zero = Value::new(TypedPayload::Number(0));
        let num_nonzero = Value::new(TypedPayload::Number(42));
        let bool_false = Value::new(TypedPayload::Bool(0));
        let bool_true = Value::new(TypedPayload::Bool(1));
        let null_dict = Value::new(TypedPayload::Dict(ptr::null_mut()));
        let empty_str = Value::new(TypedPayload::Text(ptr::null_mut()));

        assert!(!matches_expected_bool(
            ValueRef::from_value(&num_zero),
            true
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&num_zero),
            false
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&num_nonzero),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&num_nonzero),
            false
        ));

        assert!(!matches_expected_bool(
            ValueRef::from_value(&bool_false),
            true
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&bool_false),
            false
        ));
        assert!(matches_expected_bool(
            ValueRef::from_value(&bool_true),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&bool_true),
            false
        ));

        assert!(!matches_expected_bool(
            ValueRef::from_value(&null_dict),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&null_dict),
            false
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&empty_str),
            true
        ));
        assert!(!matches_expected_bool(
            ValueRef::from_value(&empty_str),
            false
        ));
    }

    #[test]
    fn format_int_out_of_range_checks_inclusive_bounds() {
        assert_eq!(format_int_out_of_range(1, 5, 1), None);
        assert_eq!(format_int_out_of_range(1, 5, 5), None);
        assert_eq!(
            format_int_out_of_range(1, 5, 0).as_deref(),
            Some("range 1 - 5,")
        );
        assert_eq!(
            format_int_out_of_range(1, 5, 6).as_deref(),
            Some("range 1 - 5,")
        );
    }

    #[test]
    fn compare_readers_detects_equal_shorter_and_byte_diffs() {
        let mut r1 = BufReader::new(b"abc\ndef\n".as_slice());
        let mut r2 = BufReader::new(b"abc\ndef\n".as_slice());
        assert_eq!(compare_readers(&mut r1, &mut r2), None);

        let mut r1 = BufReader::new(b"abc\n".as_slice());
        let mut r2 = BufReader::new(b"abc\ndef\n".as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("first shorter");
        assert_eq!(diff.summary, b"first file is shorter");
        assert!(diff.line1.is_empty());

        let mut r1 = BufReader::new(b"abc\ndef\n".as_slice());
        let mut r2 = BufReader::new(b"abc\n".as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("second shorter");
        assert_eq!(diff.summary, b"second file is shorter");
        assert!(diff.line1.is_empty());

        let mut r1 = BufReader::new(b"abc\ndef\n".as_slice());
        let mut r2 = BufReader::new(b"abc\ndxf\n".as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("byte difference");
        let mut formatted = Vec::new();
        format_equalfile_diff(&diff, &mut formatted);
        assert_eq!(
            formatted,
            b"difference at byte 5, line 2 after \"de\" vs \"dx\""
        );
    }

    #[test]
    fn compare_readers_slides_long_line_context_and_missing_file_reports_e485() {
        let left = vec![b'a'; 220];
        let mut right = left.clone();
        right[210] = b'b';
        let mut r1 = BufReader::new(left.as_slice());
        let mut r2 = BufReader::new(right.as_slice());
        let diff = compare_readers(&mut r1, &mut r2).expect("long line diff");
        assert_eq!(diff.summary, b"difference at byte 210, line 1");
        assert_eq!(diff.line1.len(), 111);
        assert_eq!(diff.line2.last(), Some(&b'b'));

        let missing = compare_files_for_assert(b"/nonexistent/reovim-a", b"/nonexistent/reovim-b")
            .expect("missing file");
        assert_eq!(
            missing.summary,
            b"E485: Can't read file /nonexistent/reovim-a"
        );
        assert!(missing.line1.is_empty());
    }

    #[test]
    fn push_escaped_char_formats_controls_and_utf8() {
        let mut out = Vec::new();
        for ch in [
            b"\x08".as_slice(),
            b"\x1b",
            b"\x0c",
            b"\n",
            b"\t",
            b"\r",
            b"\\",
            b"\x01",
            b"\x7f",
            b"A",
            "한".as_bytes(),
        ] {
            push_escaped_char(&mut out, ch);
        }
        assert_eq!(out, "\\b\\e\\f\\n\\t\\r\\\\\\x01\\x7fA한".as_bytes());
    }

    #[test]
    fn format_shortened_text_handles_null_escapes_and_repeats() {
        assert_eq!(format_shortened_text(None), b"NULL");
        assert_eq!(format_shortened_text(Some(b"a\nb\tc")), b"a\\nb\\tc");

        let twenty = vec![b'x'; 20];
        assert_eq!(format_shortened_text(Some(&twenty)), twenty);

        let twenty_one = vec![b'x'; 21];
        assert_eq!(
            format_shortened_text(Some(&twenty_one)),
            b"\\[x occurs 21 times]"
        );

        let repeated_tabs = vec![b'\t'; 25];
        assert_eq!(
            format_shortened_text(Some(&repeated_tabs)),
            b"\\[\\t occurs 25 times]"
        );

        let repeated_utf8 = "한".repeat(22);
        assert_eq!(
            format_shortened_text(Some(repeated_utf8.as_bytes())),
            "\\[한 occurs 22 times]".as_bytes()
        );
    }
}
