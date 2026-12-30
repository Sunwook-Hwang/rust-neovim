//! `sort()` and `uniq()`.
use super::arg_check::ArgType;
use super::expr_types;
use super::list_walk::ListWalk;
use super::shared::OwnedList;
use super::sorting::{compare_in_locale, sort_indices};
use super::{
    FUNC, List, ListItems, NUMBER, NumberBuffer, PARTIAL, STRING, UNKNOWN, Value, ValueView,
    Values, refusal,
};
use crate::message::emsg_cstr;
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_string_of as string_of;
use core::cmp::Ordering;
use core::ffi::CStr;
use std::borrow::Cow;

/// What a comparison of two values goes by.
enum SortBy<'a> {
    Text,
    /// The text without regard to case.
    Fold,
    /// The text in the order of the locale.
    Locale,
    Numeric,
    Numbers,
    Floats,
    Function(Callee<'a>),
}

/// The function of a script that compares. The arguments of `sort()` keep it.
struct Callee<'a> {
    name: Cow<'a, CStr>,
    /// The Partial, which has the name too.
    partial: Option<&'a Value>,
    /// The dictionary that is `self` in the function.
    selfdict: Option<&'a Value>,
}

impl<'a> SortBy<'a> {
    /// What the arguments behind the list ask for; `None` after an error message.
    fn from_args(args: &'a [Value]) -> Option<Self> {
        let Some(how) = args.get(1) else {
            return Some(Self::Text);
        };
        let mut by = match how.kind() {
            UNKNOWN => return Some(Self::Text),
            FUNC => how
                .as_text()
                .map_or(Self::Text, |name| Self::called(name.into())),
            PARTIAL if how.as_partial().is_none() => Self::Text,
            PARTIAL => Self::Function(Callee {
                name: c"".into(),
                partial: Some(how),
                selfdict: None,
            }),
            _ => {
                let mut error = false;
                let number = how.get_number(Some(&mut error)) as i32;
                if error {
                    return None;
                }
                match number {
                    1 => Self::Fold,
                    0 if how.kind() == NUMBER => Self::Text,
                    _ if how.kind() == NUMBER => {
                        emsg_cstr(c"E474: Invalid argument");
                        return None;
                    }
                    _ => Self::from_name(how),
                }
            }
        };
        if let Some(dict) = args.get(2).filter(|dict| dict.kind() != UNKNOWN) {
            if !ArgType::Dict.check(dict, 2) {
                return None;
            }
            if let Self::Function(callee) = &mut by {
                callee.selfdict = Some(dict);
            }
        }
        Some(by)
    }

    fn called(name: Cow<'a, CStr>) -> Self {
        Self::Function(Callee {
            name,
            partial: None,
            selfdict: None,
        })
    }

    /// One of the letters for a mode, or the name of a function.
    fn from_name(name: &Value) -> Self {
        let mut buffer = [0; 65];
        let name = name.text(&mut buffer).unwrap_or_default();
        match name.to_bytes() {
            b"" => Self::Text,
            b"n" => Self::Numeric,
            b"N" => Self::Numbers,
            b"f" => Self::Floats,
            b"i" => Self::Fold,
            b"l" => Self::Locale,
            _ => Self::called(name.to_owned().into()),
        }
    }

    /// Compares two values without a function of the script: no script code runs.
    #[inline(always)]
    fn compare(&self, first: &Value, second: &Value) -> Ordering {
        let order = |first: f64, second: f64| {
            if first == second {
                Ordering::Equal
            } else if first > second {
                Ordering::Greater
            } else {
                Ordering::Less
            }
        };
        match self {
            Self::Numbers => {
                let number = |value: &Value| value.get_number(Some(&mut false));
                number(first).cmp(&number(second))
            }
            Self::Floats => order(first.get_float(), second.get_float()),
            Self::Numeric => {
                let rank = |value: &Value| {
                    if !value.is_leaf() {
                        // The text starts with no digit, but the attempt can raise an error.
                        string_of(value);
                    }
                    numeric_rank(value)
                };
                order(rank(first), rank(second))
            }
            _ if first.kind() == STRING && second.kind() == STRING => {
                let (first, second) = (first.as_text(), second.as_text());
                self.compare_texts(first.unwrap_or_default(), second.unwrap_or_default())
            }
            _ => {
                let (mut one, mut two) = ([0; 65], [0; 65]);
                let one = sort_text(first, second, &mut one);
                let two = sort_text(second, first, &mut two);
                self.compare_texts(&one, &two)
            }
        }
    }

    /// Whether the bytes of a text tell its place.
    fn is_by_bytes(&self) -> bool {
        matches!(self, Self::Text | Self::Fold)
    }

    /// [`Self::compare`] for two values with the text that each has alone.
    #[inline]
    fn compare_alone(&self, one: &TextAlone, two: &TextAlone) -> Ordering {
        if one.is_string == two.is_string {
            self.compare_texts(&one.text, &two.text)
        } else if one.is_string {
            self.compare_texts(NEXT_TO_OTHER, &two.text)
        } else {
            self.compare_texts(&one.text, NEXT_TO_OTHER)
        }
    }

    #[inline]
    fn compare_texts(&self, one: &CStr, two: &CStr) -> Ordering {
        let (first, second) = (one.to_bytes(), two.to_bytes());
        match self {
            Self::Locale => compare_in_locale(one, two),
            // Bytes, and not the characters that `==?` compares.
            Self::Fold => crate::text::case_compare::strcasecmp_bytes(first, second).cmp(&0),
            _ => first.cmp(second),
        }
    }
}

/// What a String is compared by with a value of another kind: it is less than all of those but a quoted one.
const NEXT_TO_OTHER: &CStr = c"'";

/// The text that `value` is compared by with `other`.
#[inline]
fn sort_text<'a>(value: &'a Value, other: &Value, buffer: &'a mut NumberBuffer) -> Cow<'a, CStr> {
    match value.kind() {
        STRING if other.kind() != STRING => Cow::Borrowed(NEXT_TO_OTHER),
        STRING | NUMBER => Cow::Borrowed(value.text(buffer).unwrap_or_default()),
        _ => {
            let mut text = string_of(value);
            text.push(0);
            Cow::Owned(
                CStr::from_bytes_until_nul(&text)
                    .unwrap_or_default()
                    .to_owned(),
            )
        }
    }
}

/// What a value with nothing below it counts as in the mode "n": a Number as itself, a Float as the
/// digits that `string()` shows, and any other as zero.
fn numeric_rank(value: &Value) -> f64 {
    match value.view() {
        ValueView::Number(number) => number as f64,
        ValueView::Float(float) if float.is_finite() => {
            let float = crate::message::FormatArg::Float(float);
            let text = crate::message::format_message(c"%g", &[float]);
            core::str::from_utf8(&text)
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(0.0)
        }
        _ => 0.0,
    }
}

/// The rank of every value in the mode "n". `None` when one is a container: its text can raise an
/// error, and does so at every comparison.
fn numeric_ranks(list: &Values) -> Option<Vec<f64>> {
    list.iter()
        .map(|value| value.is_leaf().then(|| numeric_rank(value)))
        .collect()
}

/// The text of a value next to one of its own kind.
struct TextAlone<'a> {
    text: Cow<'a, CStr>,
    is_string: bool,
}

/// The text of every value. `None` when a container is among them, as in [`numeric_ranks`].
fn texts_alone(list: &Values) -> Option<Vec<TextAlone<'_>>> {
    let alone = |value| match value {
        value if !Value::is_leaf(value) => None,
        value if value.kind() == STRING => Some(TextAlone {
            text: value.as_text().unwrap_or_default().into(),
            is_string: true,
        }),
        value => Some(TextAlone {
            text: Cow::Owned(sort_text(value, value, &mut [0; 65]).into_owned()),
            is_string: false,
        }),
    };
    let mut texts = Vec::with_capacity(list.len());
    for value in list {
        texts.push(alone(value)?);
    }
    Some(texts)
}

impl Callee<'_> {
    /// What the function says about the two values that `fill` puts into its arguments, which this
    /// releases. `None` when it fails. The function may change the list.
    fn compare(&self, fill: impl FnOnce(&mut [Value; 3])) -> Option<i64> {
        let partial = self.partial.and_then(Value::as_partial);
        let name = partial.map_or(&*self.name, |partial| partial.name());
        let mut argv = [const { Value::unknown() }; 3];
        fill(&mut argv);
        let mut value = Value::unknown();
        let mut execution = expr_types::FuncExec {
            partial: self.partial.and_then(Value::as_partial).cloned(),
            selfdict: self.selfdict.and_then(Value::as_dict).cloned(),
            ..expr_types::FuncExec::evaluated()
        };
        let name = name.to_bytes();
        let called = crate::upcalls_l4_eval::reovim_upcall_l4e_x_user_call_func(
            name,
            &mut argv,
            2,
            &mut value,
            &mut execution,
        );
        argv[0].clear();
        argv[1].clear();
        let mut error = !called;
        let number = if error {
            0
        } else {
            value.get_number(Some(&mut error))
        };
        value.clear();
        (!error).then_some(number)
    }
}

/// Two values that compare as equal stay in the order that they have.
fn stable(result: Ordering, a: usize, b: usize) -> i32 {
    result.then(a.cmp(&b)) as i32
}

impl List {
    /// The order for values that are compared without a message; `None` for others.
    fn plain_order(&self, by: &SortBy) -> Option<Vec<usize>> {
        let values = self.look();
        let mut order: Vec<usize> = (0..values.len()).collect();
        if matches!(by, SortBy::Numeric) {
            let ranks = numeric_ranks(&values)?;
            let rank = |at: &usize| ranks.get(*at);
            // No rank is NaN, and the two zeros are equal.
            order.sort_by(|a, b| rank(a).partial_cmp(&rank(b)).unwrap_or(Ordering::Equal));
        } else if by.is_by_bytes() {
            let texts = texts_alone(&values)?;
            order.sort_by(|&a, &b| by.compare_alone(&texts[a], &texts[b]));
        } else {
            return None;
        }
        Some(order)
    }

    fn sort(&self, by: &SortBy) {
        if let Some(order) = self.plain_order(by) {
            self.items.reorder(&order);
            return;
        }
        let mut order: Vec<usize> = (0..self.items.len()).collect();
        if let SortBy::Function(callee) = by {
            // The function may change the list. The values it had before are sorted, those that
            // left it meanwhile too, and what came to it does not stay.
            let held = self.items.hold();
            let mut error = false;
            sort_indices(&mut order, |a, b| {
                if error {
                    return 0;
                }
                let result = callee.compare(|argv| {
                    for (arg, at) in argv.iter_mut().zip([a, b]) {
                        *arg = self
                            .items
                            .held(&held, at)
                            .map(Value::known)
                            .unwrap_or_default();
                    }
                });
                error = result.is_none();
                // A failed comparison counts as "greater".
                stable(result.unwrap_or(1).cmp(&0), a, b)
            });
            if error {
                self.items.unhold(&held);
                emsg_cstr(c"E702: Sort compare function failed");
                return;
            }
            self.items.settle(&held, &order);
            return;
        } else {
            // A value of a wrong kind shows a message, which can run script code.
            let values = self.read();
            let compare = |a, b| Some(by.compare(values.get(a)?, values.get(b)?));
            sort_indices(&mut order, |a, b| {
                stable(compare(a, b).unwrap_or(Ordering::Equal), a, b)
            });
            if self.items.len() != order.len() {
                return;
            }
        }
        self.items.reorder(&order);
    }
}

/// Whether two values compare as the same. On its own, so that a list of Numbers does not pay for it.
#[inline(never)]
fn are_same(by: &SortBy, first: &Value, second: &Value) -> bool {
    by.compare(first, second).is_eq()
}

/// uniq() without a function of the script. The list stays as it is while the values are compared.
fn uniq_plain(items: &ListItems, by: &SortBy) {
    let as_text = by.is_by_bytes();
    let mut same = Vec::new();
    // A value of a wrong kind shows a message, which can run script code.
    let read = items.read();
    let mut values = read.iter();
    let Some(mut last) = values.next() else {
        return;
    };
    let mut at = 0;
    values.for_each(|value| {
        at += 1;
        // Two Numbers have the same text only when they are the same.
        let is_same = if as_text && last.kind() == NUMBER && value.kind() == NUMBER {
            last.as_number() == value.as_number()
        } else {
            are_same(by, last, value)
        };
        if is_same {
            same.push(at);
        } else {
            last = value;
        }
    });
    drop(read);
    if same.last().is_some_and(|&last| last < items.len()) {
        items.remove_all(&same);
    }
}

/// uniq() with a function of the script, which may change the list.
fn uniq_by(list: &Value, callee: &Callee) {
    let Some(mut walk) = ListWalk::starting_at(list, 1) else {
        return;
    };
    while walk.step_to_new().is_some() {
        // The first value of the list has none before it that could be the same.
        let places = walk
            .position()
            .and_then(|at| Some([at.checked_sub(1)?, at]));
        let result = places.map_or(Some(1), |places| {
            callee.compare(|argv| {
                for (arg, at) in argv.iter_mut().zip(places) {
                    if let Some(value) = list.as_list().and_then(|list| list.items.get(at)) {
                        *arg = value.known();
                    }
                }
            })
        });
        if result == Some(0) {
            if let Some(mut same) = walk.take() {
                same.clear();
            }
        } else {
            walk.keep();
        }
        if result.is_none() {
            emsg_cstr(c"E882: Uniq compare function failed");
            break;
        }
    }
}

/// Gives the list in `args` as the result, after `change` when it has more than one value and is not
/// locked.
fn change_list(
    args: &[Value],
    result: &mut Value,
    name: &CStr,
    what: &[u8],
    change: impl FnOnce(&OwnedList, &SortBy),
) {
    let list = &args[0];
    let ValueView::List(_) = list.view() else {
        crate::message::semsg_fmt(
            c"E686: Argument of %s must be a List",
            &[crate::message::FormatArg::Str(name)],
        );
        return;
    };
    // No list is one that nothing can change.
    let locked = list.as_list().map_or(2, |list| list.lock.get());
    if refusal::refuse_locked(locked, what) {
        return;
    }
    let list = list.as_list().cloned();
    let returned = list.clone();
    *result = returned.map_or(Value::empty(super::LIST), Value::from);
    if let Some(list) = &list
        && list.len() > 1
        && let Some(by) = SortBy::from_args(args)
    {
        change(list, &by);
    }
}

pub fn f_sort(args: &mut [Value], result: &mut Value) {
    change_list(args, result, c"sort()", b"sort() argument", |list, by| {
        list.sort(by)
    });
}

pub fn f_uniq(args: &mut [Value], result: &mut Value) {
    change_list(
        args,
        result,
        c"uniq()",
        b"uniq() argument",
        |list, by| match by {
            SortBy::Function(callee) => uniq_by(&list.as_value(), callee),
            by => uniq_plain(&list.items, by),
        },
    );
}
