//! Values as text and bytes: what `string()`, `:echo`, `json_encode()`, `msgpackdump()` and the API
//! make of a value.
//!
//! [`write_value`] walks the value and tells a [`Sink`] what it finds. The walk has its own stack, so
//! a deep value does not end the editor. It runs no script code and shows no message: a [`Failure`]
//! and the warnings of a [`TextSink`] are reported after it.

use core::cell::Cell;
use core::ffi::CStr;
use core::iter::Peekable;
use std::ffi::CString;
use std::io::Write as _;

use super::next_copy_id;
use crate::message::{FormatArg, semsg_fmt};
use crate::value::decode::msgpack_type_kind;
use crate::value::expression::safe_tv;
use crate::value::function::PartialFunction;
pub use crate::value::list_items::Items;
use crate::value::shared::{OwnedDict, OwnedList, OwnedPartial};
use crate::value::{Dict, List, ScalarSnapshot, Value, ValueView};

/// Why a value cannot be written.
pub enum Fault {
    Message(&'static CStr),
    /// The function that met a value of an unknown type.
    Unknown(&'static CStr),
    /// A message with the name of the value and the way to the part that has no representation.
    At(&'static CStr),
    /// A message with the rest of a string from the byte that is not right.
    Text(&'static CStr, Vec<u8>),
    /// The sink has shown the error.
    Shown,
}

pub type Written = Result<(), Box<Fault>>;

pub fn refuse(fault: Fault) -> Written {
    Err(Box::new(fault))
}

/// The end of a walk that did not come to the end of the value.
pub struct Failure {
    fault: Box<Fault>,
    /// The way to the part that has no representation.
    path: Vec<u8>,
}

impl Failure {
    /// Shows the error. `label` is the name of the whole value.
    pub fn report(&self, label: &CStr) {
        match &*self.fault {
            Fault::Message(message) => safe_tv::emit_error(message),
            Fault::Unknown(function) => safe_tv::emit_internal_error(function),
            Fault::At(format) => {
                let path = [FormatArg::Str(label), FormatArg::Bytes(&self.path)];
                semsg_fmt(format, &path);
            }
            Fault::Shown => {}
            Fault::Text(format, rest) => crate::value::refusal::report(format, rest),
        }
    }
}

/// What a container is in the output: a List that stands for a map is not one there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Dict,
    List,
    Map,
}

/// Takes the parts of a value in order.
pub trait Sink {
    /// Whether a Dictionary with `_TYPE` and `_VAL` is written as the msgpack value that it stands for.
    const SPECIALS: bool;
    /// Whether anything but the walk can run while the sink takes a part, such as a finalizer of Lua. The
    /// parts then come from the containers as they were.
    const RUNS_OTHERS: bool = true;

    fn nil(&mut self);
    fn boolean(&mut self, value: bool);
    fn number(&mut self, value: i64);
    fn unsigned(&mut self, value: u64);
    /// The negative number of a Dictionary that stands for one.
    fn negative(&mut self, magnitude: u64) {
        self.number(magnitude.wrapping_neg() as i64);
    }
    fn float(&mut self, value: f64) -> Written;
    fn string(&mut self, bytes: &[u8]) -> Written;
    /// A key, or a string that is known to be text.
    fn text(&mut self, bytes: &[u8]) -> Written;
    fn ext(&mut self, kind: i8, bytes: &[u8]) -> Written;
    fn blob(&mut self, bytes: &[u8]);

    /// A function; `global` when the name needs `g:` to be found. Gives whether [`Sink::arguments`],
    /// [`Sink::own_dict`] and [`Sink::end_function`] follow.
    fn function(&mut self, name: Option<&CStr>, global: bool) -> Result<bool, Box<Fault>>;
    /// The arguments follow as a list when there are any.
    fn arguments(&mut self, _count: usize) {}
    /// The dictionary that the function is bound to follows when there is one.
    fn own_dict(&mut self, _bound: bool) {}
    fn end_function(&mut self) {}

    fn empty_list(&mut self);
    fn list(&mut self, len: usize) -> Written;
    /// Takes the first values of a list as long as they need no walk. Gives whether it took any.
    fn leaves<'v>(&mut self, _values: &mut Peekable<Items<'v>>) -> bool {
        false
    }
    fn next_value(&mut self) {}
    fn end_list(&mut self) {}

    fn empty_dict(&mut self);
    fn dict(&mut self, len: usize) -> Written;
    fn check_map_key(&self, _key: &Value) -> Written {
        Ok(())
    }
    fn after_key(&mut self) {}
    fn next_pair(&mut self) {}
    fn end_dict(&mut self) {}

    /// A container that is inside itself, `depth` levels below the top.
    fn inside_itself(&mut self, shape: Shape, depth: usize) -> Written;
    fn unknown(&self) -> Fault;
}

/// A container whose values are written now, and the mark that it had before.
enum Frame {
    Dict {
        dict: OwnedDict,
        /// The slot after that of the key that was written last.
        slot: usize,
        left: usize,
        saved: i32,
    },
    List {
        list: OwnedList,
        /// How many values were taken.
        at: usize,
        saved: i32,
    },
    Map {
        list: OwnedList,
        /// How many keys were written.
        at: usize,
        saved: i32,
    },
    Partial {
        partial: OwnedPartial,
        stage: Stage,
    },
    Arguments {
        partial: OwnedPartial,
        at: usize,
    },
}

impl Frame {
    /// The container that has a mark while its values are written.
    fn container(&self) -> Option<(Shape, usize)> {
        match self {
            Self::Dict { dict, .. } => Some((Shape::Dict, dict.address())),
            Self::List { list, .. } => Some((Shape::List, list.address())),
            Self::Map { list, .. } => Some((Shape::Map, list.address())),
            Self::Partial { .. } | Self::Arguments { .. } => None,
        }
    }
}

/// What was written of a partial.
#[derive(Clone, Copy)]
enum Stage {
    Name,
    Arguments,
    Dict,
}

/// The value that a Dictionary with `_TYPE` and `_VAL` stands for.
enum Special {
    Nil,
    Bool(bool),
    Negative(u64),
    Uint(u64),
    Float(f64),
    Text(Vec<u8>),
    Ext(i8, Vec<u8>),
    List(Option<OwnedList>),
    Map(Option<OwnedList>),
}

/// A value with values in it, which are written next.
enum Inner {
    List(OwnedList),
    /// A list of pairs, each of which was seen to be a list of two.
    Map(OwnedList),
    Dict(OwnedDict),
    Partial(OwnedPartial),
    Arguments(OwnedPartial),
}

struct Walker<'s, S> {
    sink: &'s mut S,
    /// None of them is borrowed while the sink begins a container: it can show an error then.
    stack: Vec<Frame>,
    /// The mark of the containers that are written now.
    mark: i32,
}

/// What follows from a part that was written: the container to go into, if there is one.
type Next = Result<Option<Inner>, Box<Fault>>;

/// Writes `value` to `sink`.
pub fn write_value<S: Sink>(value: &Value, sink: &mut S) -> Result<(), Failure> {
    let mut walker = Walker {
        sink,
        stack: Vec::new(),
        mark: next_copy_id(),
    };
    walker.walk(value).map_err(|fault| Failure {
        path: match *fault {
            Fault::At(_) => path(&walker.stack),
            _ => Vec::new(),
        },
        fault,
    })
}

impl<S: Sink> Walker<'_, S> {
    /// Marks a container and gives its old mark; `None` when it is inside itself.
    #[inline]
    fn enter(&self, mark: &Cell<i32>) -> Option<i32> {
        (mark.get() != self.mark).then(|| mark.replace(self.mark))
    }

    #[cold]
    fn inside_itself(&mut self, shape: Shape, container: usize) -> Written {
        let is_it = |frame: &Frame| frame.container() == Some((shape, container));
        let depth = self.stack.iter().position(is_it);
        self.sink
            .inside_itself(shape, depth.unwrap_or(self.stack.len()))
    }

    /// Writes the start of a container. Its values follow from the stack.
    fn begin(&mut self, inner: Inner) -> Written {
        let frame = match inner {
            Inner::List(list) => {
                let Some(saved) = self.enter(&list.copy_id) else {
                    return self.inside_itself(Shape::List, list.address());
                };
                self.sink.list(list.items.len())?;
                Frame::List { list, at: 0, saved }
            }
            Inner::Map(list) => {
                let Some(saved) = self.enter(&list.copy_id) else {
                    return self.inside_itself(Shape::Map, list.address());
                };
                self.sink.dict(list.items.len())?;
                Frame::Map { list, at: 0, saved }
            }
            Inner::Dict(dict) => {
                let Some(saved) = self.enter(&dict.copy_id) else {
                    return self.inside_itself(Shape::Dict, dict.address());
                };
                let left = dict.len();
                self.sink.dict(left)?;
                Frame::Dict {
                    dict,
                    slot: 0,
                    left,
                    saved,
                }
            }
            Inner::Partial(partial) => {
                let stage = Stage::Name;
                Frame::Partial { partial, stage }
            }
            Inner::Arguments(partial) => {
                self.sink.list(partial.args.len())?;
                Frame::Arguments { partial, at: 0 }
            }
        };
        self.stack.push(frame);
        Ok(())
    }

    fn special(&mut self, special: Special) -> Next {
        match special {
            Special::Nil => self.sink.nil(),
            Special::Bool(value) => self.sink.boolean(value),
            Special::Negative(magnitude) => self.sink.negative(magnitude),
            Special::Uint(value) => self.sink.unsigned(value),
            Special::Float(value) => self.sink.float(value)?,
            Special::Text(bytes) => self.sink.text(&bytes)?,
            Special::Ext(kind, bytes) => self.sink.ext(kind, &bytes)?,
            Special::List(Some(list)) => return Ok(Some(Inner::List(list))),
            Special::List(None) => self.sink.empty_list(),
            Special::Map(Some(list)) => return Ok(Some(Inner::Map(list))),
            Special::Map(None) => self.sink.empty_dict(),
        }
        Ok(None)
    }

    /// Writes a value that has none in it, or gives the container to go into.
    #[inline]
    fn value(&mut self, value: &Value) -> Next {
        match value.view() {
            ValueView::Number(number) => self.sink.number(number),
            ValueView::Text(text) => self.sink.string(text.map_or(&[], CStr::to_bytes))?,
            ValueView::Float(float) => self.sink.float(float)?,
            ValueView::Bool(small) => match small {
                0 => self.sink.boolean(false),
                1 => self.sink.boolean(true),
                _ => {}
            },
            ValueView::Special(0) => self.sink.nil(),
            ValueView::Special(_) => {}
            ValueView::List(list) => match list.filter(|list| !list.is_empty()) {
                Some(list) => return Ok(Some(Inner::List(list.clone()))),
                None => self.sink.empty_list(),
            },
            ValueView::Dict(dict) => match dict.filter(|dict| !dict.is_empty()) {
                Some(dict) => {
                    if S::SPECIALS
                        && let Some(special) = special_value(dict)
                    {
                        return self.special(special);
                    }
                    return Ok(Some(Inner::Dict(dict.clone())));
                }
                None => self.sink.empty_dict(),
            },
            ValueView::Blob(blob) => match blob {
                Some(blob) => self.sink.blob(&blob.reading(!S::RUNS_OTHERS)),
                None => self.sink.blob(&[]),
            },
            ValueView::Func(name) => {
                if self.sink.function(name, false)? {
                    self.sink.arguments(0);
                    self.sink.own_dict(false);
                    self.sink.end_function();
                }
            }
            ValueView::Partial(partial) => return self.partial(partial),
            ValueView::Unknown => return Err(Box::new(self.sink.unknown())),
        }
        Ok(None)
    }

    fn partial(&mut self, partial: Option<&OwnedPartial>) -> Next {
        let Some(partial) = partial else {
            if self.sink.function(None, false)? {
                self.sink.arguments(0);
                self.sink.own_dict(false);
                self.sink.end_function();
            }
            return Ok(None);
        };
        let name = partial.name();
        let global = matches!(partial.function, PartialFunction::Bound(_))
            && name.to_bytes().first().is_some_and(u8::is_ascii_uppercase);
        let follows = self.sink.function(Some(name), global)?;
        Ok(follows.then(|| Inner::Partial(partial.clone())))
    }

    /// Writes a key of the map on top of the stack, whose pair this is. As in nvim, the values in a key
    /// that is a container itself follow after the value of the map.
    fn key_of_map(&mut self, pair: &OwnedList) -> Written {
        let map = self.stack.len() - 1;
        let key = {
            let pair = pair.items.reading(!S::RUNS_OTHERS);
            let key = pair.iter().next().expect("a key");
            self.sink.check_map_key(key)?;
            self.value(key)?
        };
        if let Some(key) = key {
            self.begin(key)?;
        }
        self.sink.after_key();
        if let Frame::Map { at, .. } = &mut self.stack[map] {
            *at += 1;
        }
        Ok(())
    }

    /// Writes the values of `list` from number `at` on, up to one to go into.
    fn values(&mut self, list: &List, at: &mut usize) -> Next {
        let values = list.items.reading(!S::RUNS_OTHERS);
        if *at == 0 {
            let mut leaves = values.iter().peekable();
            if self.sink.leaves(&mut leaves) {
                *at = values.len() - leaves.len();
            }
        }
        for value in values.iter_from(*at) {
            if *at > 0 {
                self.sink.next_value();
            }
            *at += 1;
            if let Some(inner) = self.value(value)? {
                return Ok(Some(inner));
            }
        }
        Ok(None)
    }

    /// Writes the items of `dict` from `slot` on, up to one to go into.
    fn items(&mut self, dict: &Dict, slot: &mut usize, left: &mut usize) -> Next {
        let items = dict.reading(!S::RUNS_OTHERS);
        for (at, item, _) in items.table().entries_from(*slot).take(*left) {
            if *slot > 0 {
                self.sink.next_pair();
            }
            *slot = at + 1;
            *left -= 1;
            self.sink.text(item.name().to_bytes())?;
            self.sink.after_key();
            if let Some(inner) = self.value(&item.value)? {
                return Ok(Some(inner));
            }
        }
        Ok(None)
    }

    /// Goes on with a container, which is not on the stack meanwhile, up to a value to go into. `None` at
    /// its end.
    fn go_on(&mut self, frame: &mut Frame) -> Next {
        match frame {
            Frame::List { list, at, saved } => {
                let next = self.values(list, at)?;
                if next.is_none() {
                    list.copy_id.set(*saved);
                    self.sink.end_list();
                }
                Ok(next)
            }
            Frame::Dict {
                dict,
                slot,
                left,
                saved,
            } => {
                let next = self.items(dict, slot, left)?;
                if next.is_none() {
                    dict.copy_id.set(*saved);
                    self.sink.end_dict();
                }
                Ok(next)
            }
            Frame::Arguments { partial, at } => {
                for value in &partial.args[*at..] {
                    if *at > 0 {
                        self.sink.next_value();
                    }
                    *at += 1;
                    if let Some(inner) = self.value(value)? {
                        return Ok(Some(inner));
                    }
                }
                self.sink.end_list();
                Ok(None)
            }
            Frame::Partial { partial, stage } => {
                if let Stage::Name = stage {
                    *stage = Stage::Arguments;
                    self.sink.arguments(partial.args.len());
                    if !partial.args.is_empty() {
                        return Ok(Some(Inner::Arguments(partial.clone())));
                    }
                }
                if let Stage::Arguments = stage {
                    *stage = Stage::Dict;
                    self.sink.own_dict(partial.dict.is_some());
                    match &partial.dict {
                        Some(dict) if dict.is_empty() => self.sink.empty_dict(),
                        Some(dict) => return Ok(Some(Inner::Dict(dict.clone()))),
                        None => {}
                    }
                }
                self.sink.end_function();
                Ok(None)
            }
            Frame::Map { .. } => unreachable!("a map goes on from the stack"),
        }
    }

    /// Goes on with the map on top of the stack: its key can be a container that comes above it.
    fn map(&mut self) -> Written {
        while let Some(Frame::Map { list, at, saved }) = self.stack.last() {
            let pair = list.look().get(*at).and_then(Value::as_list).cloned();
            // The values were pairs when the map began; only the sink of Lua lets anything change them.
            let Some(pair) = pair.filter(|pair| pair.len() == 2) else {
                list.copy_id.set(*saved);
                self.sink.end_dict();
                self.stack.pop();
                return Ok(());
            };
            if *at > 0 {
                self.sink.next_pair();
            }
            self.key_of_map(&pair)?;
            let next = {
                let pair = pair.items.reading(!S::RUNS_OTHERS);
                let value = pair.get(1).expect("a value");
                self.value(value)?
            };
            if let Some(next) = next {
                return self.begin(next);
            }
        }
        Ok(())
    }

    fn walk(&mut self, root: &Value) -> Written {
        if let Some(inner) = self.value(root)? {
            self.begin(inner)?;
        }
        while let Some(frame) = self.stack.last() {
            if let Frame::Map { .. } = frame {
                self.map()?;
                continue;
            }
            let Some(mut frame) = self.stack.pop() else {
                break;
            };
            match self.go_on(&mut frame) {
                Ok(None) => {}
                Ok(Some(inner)) => {
                    self.stack.push(frame);
                    self.begin(inner)?;
                }
                Err(fault) => {
                    self.stack.push(frame);
                    return Err(fault);
                }
            }
        }
        Ok(())
    }
}

/// The way through `stack` to the value that is written now.
#[cold]
fn path(stack: &[Frame]) -> Vec<u8> {
    if stack.is_empty() {
        return b"itself".to_vec();
    }
    let mut out = Vec::new();
    // Writing to a vector does not fail.
    for (depth, frame) in stack.iter().enumerate() {
        if depth > 0 {
            out.extend_from_slice(b", ");
        }
        match frame {
            Frame::Dict { dict, slot, .. } => {
                let items = dict.look();
                let item = slot.checked_sub(1).and_then(|at| items.item_at(at));
                out.extend_from_slice(b"key ");
                quoted(&mut out, item.map_or(&[], |item| item.name().to_bytes()));
            }
            Frame::Map { list, at, .. } if *at > 0 => {
                let pair = list.look().get(*at - 1).and_then(Value::as_list).cloned();
                out.extend_from_slice(b"key ");
                if let Some(key) = pair.and_then(|pair| pair.front()) {
                    append_echo(&key, &mut out);
                }
                let _ = write!(out, " at index {} from special map", *at - 1);
            }
            Frame::Map { .. } => out.extend_from_slice(b"index 0"),
            Frame::List { at, .. } => {
                let _ = write!(out, "index {}", at.saturating_sub(1));
            }
            Frame::Partial { stage, .. } => out.extend_from_slice(match stage {
                Stage::Name | Stage::Arguments => b"partial".as_slice(),
                Stage::Dict => b"partial self dictionary",
            }),
            Frame::Arguments { at, .. } => {
                let _ = write!(out, "argument {}", *at as i64 - 1);
            }
        }
    }
    out
}

/// The msgpack type that a value of `_TYPE` names, as an index of `v:msgpack_types`.
fn msgpack_type(value: &Value) -> Option<usize> {
    msgpack_type_kind(value.as_list()?)
}

/// What a Dictionary with only `_TYPE` and `_VAL` stands for; `None` when it is an ordinary one.
fn special_value(dict: &Dict) -> Option<Special> {
    if dict.len() != 2 {
        return None;
    }
    let items = dict.look();
    let kind = msgpack_type(items.find_value(b"_TYPE")?)?;
    let value = items.find_value(b"_VAL")?;
    let list = || matches!(value.view(), ValueView::List(_)).then(|| value.as_list());
    Some(match kind {
        0 => Special::Nil,
        1 => Special::Bool(value.as_number()? != 0),
        2 => {
            let parts = list()??;
            if parts.len() != 4 {
                return None;
            }
            let mut numbers = [0; 4];
            for (number, part) in numbers.iter_mut().zip(parts.look().iter()) {
                *number = part.as_number()?;
            }
            match decode_msgpack_int_parts(numbers)? {
                (true, magnitude) => Special::Uint(magnitude),
                (false, magnitude) => Special::Negative(magnitude),
            }
        }
        3 => Special::Float(safe_tv::as_float(value)?),
        4 => Special::Text(list()?.map_or(Some(Vec::new()), |list| lines_to_bytes(list))?),
        5 => Special::List(list()?.filter(|list| !list.is_empty()).cloned()),
        6 => {
            let pairs = list()?.filter(|pairs| !pairs.is_empty());
            let is_pair = |value: &Value| value.as_list().is_some_and(|pair| pair.len() == 2);
            if pairs.is_some_and(|pairs| !pairs.look().iter().all(is_pair)) {
                return None;
            }
            Special::Map(pairs.cloned())
        }
        _ => {
            let pair = list()?.filter(|pair| pair.len() == 2)?.look();
            let (kind, lines) = (pair.get(0)?, pair.get(1)?);
            let kind = i8::try_from(kind.as_number()?).ok()?;
            let ValueView::List(_) = lines.view() else {
                return None;
            };
            Special::Ext(
                kind,
                lines
                    .as_list()
                    .map_or(Some(Vec::new()), |lines| lines_to_bytes(lines))?,
            )
        }
    })
}

/// Whether `json_encode()` takes `key` as the key of a map: a string, or what stands for one.
fn is_json_key(key: &Value) -> bool {
    const TEXT: usize = 4;
    if let ValueView::Text(_) = key.view() {
        return true;
    }
    let Some(dict) = key.as_dict().filter(|dict| dict.len() == 2) else {
        return false;
    };
    let items = dict.look();
    let is_text = items
        .find_value(b"_TYPE")
        .is_some_and(|value| msgpack_type(value) == Some(TEXT));
    let Some(value) = items.find_value(b"_VAL") else {
        return false;
    };
    let is_string = |value: &Value| matches!(value.view(), ValueView::Text(_));
    is_text
        && matches!(value.view(), ValueView::List(_))
        && value
            .as_list()
            .is_none_or(|lines| lines.look().iter().all(is_string))
}

/// How the text differs between the functions that give one.
const STRING: u8 = 0;
const ECHO: u8 = 1;
const JSON: u8 = 2;

enum Warning {
    InsideItself,
    NoFunctionName,
}

/// Writes a value as `string()`, `:echo` or `json_encode()` does.
struct TextSink<'a, const STYLE: u8> {
    out: &'a mut Vec<u8>,
    /// What is wrong with the text, which has all the same come to its end.
    warnings: Vec<Warning>,
}

impl<const STYLE: u8> TextSink<'_, STYLE> {
    const IS_JSON: bool = STYLE == JSON;

    fn write(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    fn decimal(&mut self, number: u64, negative: bool) {
        let mut digits = [0; 21];
        self.out
            .extend_from_slice(format_decimal_bytes(number, negative, &mut digits));
    }
}

impl<const STYLE: u8> Sink for TextSink<'_, STYLE> {
    const SPECIALS: bool = Self::IS_JSON;
    const RUNS_OTHERS: bool = false;

    fn nil(&mut self) {
        self.write(if Self::IS_JSON { b"null" } else { b"v:null" });
    }

    fn boolean(&mut self, value: bool) {
        if !Self::IS_JSON {
            self.write(b"v:");
        }
        self.write(if value { b"true" } else { b"false" });
    }

    #[inline]
    fn number(&mut self, value: i64) {
        self.decimal(value.unsigned_abs(), value < 0);
    }

    fn unsigned(&mut self, value: u64) {
        self.decimal(value, false);
    }

    fn float(&mut self, value: f64) -> Written {
        if value.is_finite() {
            let value = Value::from_scalar(ScalarSnapshot::Float(value), 0);
            if let Some(text) = safe_tv::get_string_buf(&value, &mut [0; 65]) {
                self.write(text.to_bytes());
            }
        } else if Self::IS_JSON {
            return refuse(Fault::Message(if value.is_nan() {
                c"E474: Unable to represent NaN value in JSON"
            } else {
                c"E474: Unable to represent infinity in JSON"
            }));
        } else if value.is_nan() {
            self.write(b"str2float('nan')");
        } else {
            if value.is_sign_negative() {
                self.write(b"-");
            }
            self.write(b"str2float('inf')");
        }
        Ok(())
    }

    #[inline]
    fn string(&mut self, bytes: &[u8]) -> Written {
        if Self::IS_JSON {
            return append_json_string(self.out, bytes);
        }
        quoted(self.out, bytes);
        Ok(())
    }

    fn text(&mut self, bytes: &[u8]) -> Written {
        self.string(bytes)
    }

    fn ext(&mut self, _kind: i8, _bytes: &[u8]) -> Written {
        refuse(Fault::Message(
            c"E474: Unable to convert EXT string to JSON",
        ))
    }

    fn blob(&mut self, bytes: &[u8]) {
        append_blob(self.out, bytes, Self::IS_JSON);
    }

    fn function(&mut self, name: Option<&CStr>, global: bool) -> Result<bool, Box<Fault>> {
        if Self::IS_JSON {
            return Err(Box::new(Fault::At(
                c"E474: Error while dumping %s, %s: attempt to dump function reference",
            )));
        }
        if let Some(name) = name {
            self.write(b"function(");
            self.write(if global { b"'g:" } else { b"'" });
            quoted_inner(self.out, name.to_bytes());
            self.write(b"'");
        } else {
            self.warnings.push(Warning::NoFunctionName);
            self.write(b"function(NULL");
        }
        Ok(true)
    }

    fn arguments(&mut self, count: usize) {
        if count > 0 {
            self.write(b", ");
        }
    }

    fn own_dict(&mut self, bound: bool) {
        if bound {
            self.write(b", ");
        }
    }

    fn end_function(&mut self) {
        self.write(b")");
    }

    fn empty_list(&mut self) {
        self.write(b"[]");
    }

    fn list(&mut self, _len: usize) -> Written {
        self.write(b"[");
        Ok(())
    }

    fn next_value(&mut self) {
        self.write(b", ");
    }

    fn end_list(&mut self) {
        self.write(b"]");
    }

    fn empty_dict(&mut self) {
        self.write(b"{}");
    }

    fn dict(&mut self, _len: usize) -> Written {
        self.write(b"{");
        Ok(())
    }

    fn check_map_key(&self, key: &Value) -> Written {
        if Self::IS_JSON && !is_json_key(key) {
            return refuse(Fault::Message(c"E474: Invalid key in special dictionary"));
        }
        Ok(())
    }

    fn after_key(&mut self) {
        self.write(b": ");
    }

    fn next_pair(&mut self) {
        self.write(b", ");
    }

    fn end_dict(&mut self) {
        self.write(b"}");
    }

    fn inside_itself(&mut self, shape: Shape, depth: usize) -> Written {
        let warned = |warning: &Warning| matches!(warning, Warning::InsideItself);
        if STYLE != ECHO && !self.warnings.iter().any(warned) {
            self.warnings.push(Warning::InsideItself);
        }
        let end: &[u8] = match (STYLE, shape) {
            (JSON, _) => return Ok(()),
            (ECHO, Shape::Dict) => {
                self.write(b"{...@");
                b"}"
            }
            (ECHO, _) => {
                self.write(b"[...@");
                b"]"
            }
            _ => {
                self.write(b"{E724@");
                b"}"
            }
        };
        self.decimal(depth as u64, false);
        self.write(end);
        Ok(())
    }

    fn unknown(&self) -> Fault {
        Fault::Unknown(match STYLE {
            STRING => c"_typval_encode_string_convert_one_value()",
            ECHO => c"_typval_encode_echo_convert_one_value()",
            _ => c"_typval_encode_json_convert_one_value()",
        })
    }
}

/// Ends the editor with E41 when a text of `len` bytes and its NUL are more than the `int` counts that
/// nvim keeps the length of these texts in.
#[inline]
fn check_length(len: usize) {
    crate::allocation::int_length(len + 1);
}

/// Adds the text of `value` in one style to `out` and shows the errors on the way. `false` when the
/// text ends before the value does.
fn write_text<const STYLE: u8>(value: &Value, label: &CStr, out: &mut Vec<u8>) -> bool {
    let mut sink = TextSink::<STYLE> {
        out,
        warnings: Vec::new(),
    };
    let written = write_value(value, &mut sink);
    for warning in &sink.warnings {
        match warning {
            Warning::InsideItself => safe_tv::emit_error(
                c"E724: unable to correctly dump variable with self-referencing container",
            ),
            Warning::NoFunctionName => {
                safe_tv::emit_internal_error(c"string(): NULL function name");
            }
        }
    }
    if let Err(failure) = &written {
        failure.report(label);
    }
    written.is_ok()
}

/// `value` as `string()` gives it.
pub fn string(value: &Value) -> Vec<u8> {
    let mut out = Vec::with_capacity(80);
    write_text::<STRING>(value, c"encode_tv2string() argument", &mut out);
    check_length(out.len());
    out
}

/// Adds `value` to `out` as `:echo` shows it.
pub fn append_echo(value: &Value, out: &mut Vec<u8>) {
    let start = out.len();
    if let ValueView::Text(_) | ValueView::Func(_) = value.view() {
        out.extend_from_slice(value.as_text().map_or(&[], CStr::to_bytes));
    } else {
        write_text::<ECHO>(value, c":echo argument", out);
    }
    check_length(out.len() - start);
}

/// `value` as `:echo` shows it.
pub fn echo(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    append_echo(value, &mut out);
    out
}

/// `value` as `json_encode()` gives it: nothing when a part of it has no representation.
pub fn json(value: &Value) -> Vec<u8> {
    let mut out = Vec::with_capacity(80);
    if !write_text::<JSON>(value, c"encode_tv2json() argument", &mut out) {
        out.clear();
    }
    check_length(out.len());
    out
}

/// Writes values as msgpack.
struct Msgpack<'a>(&'a mut Vec<u8>);

impl Msgpack<'_> {
    #[inline]
    fn write<const N: usize>(&mut self, (bytes, len): ([u8; N], usize)) {
        self.0.extend_from_slice(&bytes[..len]);
    }
}

impl Sink for Msgpack<'_> {
    const SPECIALS: bool = true;
    const RUNS_OTHERS: bool = false;

    fn nil(&mut self) {
        self.0.push(0xc0);
    }

    fn boolean(&mut self, value: bool) {
        self.0.push(0xc2 | u8::from(value));
    }

    #[inline]
    fn number(&mut self, value: i64) {
        self.write(encode_msgpack_int(value));
    }

    fn unsigned(&mut self, value: u64) {
        self.write(encode_msgpack_uint(value));
    }

    fn float(&mut self, value: f64) -> Written {
        self.0.push(0xcb);
        self.0.extend_from_slice(&value.to_be_bytes());
        Ok(())
    }

    fn string(&mut self, bytes: &[u8]) -> Written {
        self.blob(bytes);
        Ok(())
    }

    fn text(&mut self, bytes: &[u8]) -> Written {
        self.write(encode_msgpack_str_header(bytes.len(), true));
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn ext(&mut self, kind: i8, bytes: &[u8]) -> Written {
        self.write(encode_msgpack_ext_header(bytes.len(), kind));
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn blob(&mut self, bytes: &[u8]) {
        self.write(encode_msgpack_str_header(bytes.len(), false));
        self.0.extend_from_slice(bytes);
    }

    fn function(&mut self, _name: Option<&CStr>, _global: bool) -> Result<bool, Box<Fault>> {
        Err(Box::new(Fault::At(
            c"E5004: Error while dumping %s, %s: attempt to dump function reference",
        )))
    }

    fn empty_list(&mut self) {
        self.write(encode_msgpack_count(0, false));
    }

    fn list(&mut self, len: usize) -> Written {
        self.write(encode_msgpack_count(len, false));
        Ok(())
    }

    fn empty_dict(&mut self) {
        self.write(encode_msgpack_count(0, true));
    }

    fn dict(&mut self, len: usize) -> Written {
        self.write(encode_msgpack_count(len, true));
        Ok(())
    }

    fn inside_itself(&mut self, _shape: Shape, _depth: usize) -> Written {
        refuse(Fault::At(
            c"E5005: Unable to dump %s: container references itself in %s",
        ))
    }

    fn unknown(&self) -> Fault {
        Fault::Unknown(c"_typval_encode_msgpack_convert_one_value()")
    }
}

/// Adds `value` to `out` as msgpack. Gives `false` after an error, which names the value `label`; `out`
/// then ends with the part before it.
pub fn msgpack(value: &Value, label: &CStr, out: &mut Vec<u8>) -> bool {
    let written = write_value(value, &mut Msgpack(out));
    written.map_err(|failure| failure.report(label)).is_ok()
}

/// Formats an unsigned integer (with optional leading `-`) into `buf`, returning the used slice.
fn format_decimal_bytes(mut number: u64, negative: bool, buf: &mut [u8; 21]) -> &[u8] {
    let mut index = buf.len();
    loop {
        index -= 1;
        buf[index] = b'0' + (number % 10) as u8;
        number /= 10;
        if number == 0 {
            break;
        }
    }
    if negative {
        index -= 1;
        buf[index] = b'-';
    }
    &buf[index..]
}

/// Decodes a 4-element msgpack special integer tuple `[sign, hi, mid, lo]` into `(is_positive, mag)`.
fn decode_msgpack_int_parts(numbers: [i64; 4]) -> Option<(bool, u64)> {
    if numbers[0] == 0 || numbers[1..].iter().any(|&n| n < 0) {
        return None;
    }
    let unsigned = ((numbers[1] as u64) << 62) | ((numbers[2] as u64) << 31) | (numbers[3] as u64);
    Some((numbers[0] > 0, unsigned))
}

#[inline]
fn encode_msgpack_ext_header(length: usize, ext_type: i8) -> ([u8; 6], usize) {
    let mut buf = [0u8; 6];
    let n = if length == 1 {
        buf[0] = 0xd4;
        1
    } else if length == 2 {
        buf[0] = 0xd5;
        1
    } else if length <= 0xff {
        buf[0] = 0xc7;
        1
    } else if length < 0xffff {
        buf[0] = 0xc8;
        buf[1..3].copy_from_slice(&(length as u16).to_be_bytes());
        3
    } else if length < 0xffff_ffff {
        buf[0] = 0xc9;
        buf[1..5].copy_from_slice(&(length as u32).to_be_bytes());
        5
    } else {
        std::process::abort();
    };
    buf[n] = ext_type as u8;
    (buf, n + 1)
}

#[inline]
fn encode_msgpack_uint(number: u64) -> ([u8; 9], usize) {
    let mut buf = [0u8; 9];
    if number > 0x0fff_ffff {
        buf[0] = 0xcf;
        buf[1..9].copy_from_slice(&number.to_be_bytes());
        (buf, 9)
    } else if number > 0xffff {
        buf[0] = 0xce;
        buf[1..5].copy_from_slice(&(number as u32).to_be_bytes());
        (buf, 5)
    } else if number > 0xff {
        buf[0] = 0xcd;
        buf[1..3].copy_from_slice(&(number as u16).to_be_bytes());
        (buf, 3)
    } else if number > 0x7f {
        buf[0] = 0xcc;
        buf[1] = number as u8;
        (buf, 2)
    } else {
        buf[0] = number as u8;
        (buf, 1)
    }
}

#[inline]
fn encode_msgpack_int(number: i64) -> ([u8; 9], usize) {
    if number >= 0 {
        return encode_msgpack_uint(number as u64);
    }
    let mut buf = [0u8; 9];
    if number < -0x8000_0000 {
        buf[0] = 0xd3;
        buf[1..9].copy_from_slice(&number.to_be_bytes());
        (buf, 9)
    } else if number < -0x8000 {
        buf[0] = 0xd2;
        buf[1..5].copy_from_slice(&(number as i32).to_be_bytes());
        (buf, 5)
    } else if number < -0x80 {
        buf[0] = 0xd1;
        buf[1..3].copy_from_slice(&(number as i16).to_be_bytes());
        (buf, 3)
    } else if number < -0x20 {
        buf[0] = 0xd0;
        buf[1] = number as u8;
        (buf, 2)
    } else {
        buf[0] = number as u8;
        (buf, 1)
    }
}

#[inline]
fn encode_msgpack_count(count: usize, map: bool) -> ([u8; 5], usize) {
    let mut buf = [0u8; 5];
    let count = count as u32;
    if count < 16 {
        buf[0] = (if map { 0x80 } else { 0x90 }) | count as u8;
        (buf, 1)
    } else if count < 0x10000 {
        buf[0] = if map { 0xde } else { 0xdc };
        buf[1..3].copy_from_slice(&(count as u16).to_be_bytes());
        (buf, 3)
    } else {
        buf[0] = if map { 0xdf } else { 0xdd };
        buf[1..5].copy_from_slice(&count.to_be_bytes());
        (buf, 5)
    }
}

#[inline]
fn encode_msgpack_str_header(length: usize, string: bool) -> ([u8; 5], usize) {
    let mut buf = [0u8; 5];
    if string && length < 32 {
        buf[0] = 0xa0 | length as u8;
        (buf, 1)
    } else if length < 0xff {
        buf[0] = if string { 0xd9 } else { 0xc4 };
        buf[1] = length as u8;
        (buf, 2)
    } else if length < 0xffff {
        buf[0] = if string { 0xda } else { 0xc5 };
        buf[1..3].copy_from_slice(&(length as u16).to_be_bytes());
        (buf, 3)
    } else if length < 0xffff_ffff {
        buf[0] = if string { 0xdb } else { 0xc6 };
        buf[1..5].copy_from_slice(&(length as u32).to_be_bytes());
        (buf, 5)
    } else {
        std::process::abort();
    }
}

/// Adds the inside of a string in single quotes, where a quote is doubled.
fn quoted_inner(out: &mut Vec<u8>, bytes: &[u8]) {
    for part in bytes.split_inclusive(|&byte| byte == b'\'') {
        out.extend_from_slice(part);
        if part.ends_with(b"'") {
            out.push(b'\'');
        }
    }
}

fn quoted(out: &mut Vec<u8>, bytes: &[u8]) {
    out.reserve(bytes.len() + 2);
    out.push(b'\'');
    quoted_inner(out, bytes);
    out.push(b'\'');
}

/// Adds a Blob as JSON has it, `[1, 2]`, or as a script has it, `0z0102.03`.
fn append_blob(out: &mut Vec<u8>, bytes: &[u8], is_json: bool) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    if is_json {
        out.push(b'[');
        for (at, &byte) in bytes.iter().enumerate() {
            if at > 0 {
                out.extend_from_slice(b", ");
            }
            out.extend_from_slice(format_decimal_bytes(byte.into(), false, &mut [0; 21]));
        }
        out.push(b']');
        return;
    }
    out.reserve(2 + bytes.len() * 2 + bytes.len() / 4);
    out.extend_from_slice(b"0z");
    for (at, &byte) in bytes.iter().enumerate() {
        if at > 0 && at % 4 == 0 {
            out.push(b'.');
        }
        out.extend_from_slice(&[HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 15)]]);
    }
}

#[inline]
fn format_json_unicode_escape(c: i32) -> [u8; 6] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    [
        b'\\',
        b'u',
        HEX[((c >> 12) & 15) as usize],
        HEX[((c >> 8) & 15) as usize],
        HEX[((c >> 4) & 15) as usize],
        HEX[(c & 15) as usize],
    ]
}

/// Why a string is not one that JSON can have, and the byte where that begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonError {
    NotUtf8(usize),
    Surrogate(usize),
}

/// What JSON output has to know of a character.
struct CharTable<D, P, L> {
    /// The length and the character at the start of bytes that do not start with an ASCII one; `None`
    /// when they do not start with a whole character.
    decode: D,
    is_printable: P,
    len: L,
}

/// Adds `source` as a JSON string to `out`, which is not whole after an error.
fn json_string(
    out: &mut Vec<u8>,
    source: &[u8],
    chars: &CharTable<
        impl Fn(&[u8]) -> Option<(usize, i32)>,
        impl Fn(i32) -> bool,
        impl Fn(i32) -> usize,
    >,
) -> Result<(), JsonError> {
    out.reserve(source.len() + 2);
    out.push(b'"');
    let is_plain = |&byte: &u8| matches!(byte, b' '..=b'~') && byte != b'"' && byte != b'\\';
    if source.iter().all(is_plain) {
        out.extend_from_slice(source);
        out.push(b'"');
        return Ok(());
    }
    let char_at = |at: usize| match source[at] {
        byte @ 0..=0x7f => (1, i32::from(byte)),
        byte => (chars.decode)(&source[at..]).unwrap_or((1, i32::from(byte))),
    };
    let mut at = 0;
    while at < source.len() {
        let (width, c) = char_at(at);
        // An overlong NUL advances one byte, as in C.
        let width = if c == 0 { 1 } else { width };
        if c > 127 && width == 1 {
            return Err(JsonError::NotUtf8(at));
        }
        if (0xd800..=0xdfff).contains(&c) {
            return Err(JsonError::Surrogate(at));
        }
        at += width;
    }
    let (mut at, mut copied) = (0, 0);
    while at < source.len() {
        let (_, c) = char_at(at);
        // Output copies source spans. As in C, it advances by the length of
        // the decoded character, which is shorter than an overlong sequence.
        let next = at + if c < 0x80 { 1 } else { (chars.len)(c) };
        let short = match c {
            8 => Some(b'b'),
            9 => Some(b't'),
            10 => Some(b'n'),
            12 => Some(b'f'),
            13 => Some(b'r'),
            34 | 92 => Some(c as u8),
            _ => None,
        };
        if short.is_some() || c < 32 || !(chars.is_printable)(c) {
            out.extend_from_slice(&source[copied..at]);
            copied = next;
            if let Some(letter) = short {
                out.extend_from_slice(&[b'\\', letter]);
            } else if c < 0x10000 {
                out.extend_from_slice(&format_json_unicode_escape(c));
            } else {
                let c = c - 0x10000;
                out.extend_from_slice(&format_json_unicode_escape(0xd800 + ((c >> 10) & 1023)));
                out.extend_from_slice(&format_json_unicode_escape(0xdfff + (c & 1023)));
            }
        }
        at = next;
    }
    out.extend_from_slice(source.get(copied..).unwrap_or_default());
    if at > source.len() && copied <= source.len() {
        // C copies the terminating NUL with a trail byte left over at the end.
        out.push(0);
    }
    out.push(b'"');
    Ok(())
}

fn append_json_string(out: &mut Vec<u8>, bytes: &[u8]) -> Written {
    let chars = CharTable {
        decode: crate::render::decode_bounded_slice,
        is_printable: crate::unicode::reovim_utf_printable,
        len: |c| crate::text_unicode::reovim_text_charlen(c) as usize,
    };
    json_string(out, bytes, &chars).map_err(|error| {
        let (format, at) = match error {
            JsonError::NotUtf8(at) => (
                c"E474: String \"%.*s\" contains byte that does not start any UTF-8 character",
                at,
            ),
            JsonError::Surrogate(at) => (
                c"E474: UTF-8 string contains code point which belongs to a surrogate pair: %.*s",
                at,
            ),
        };
        Box::new(Fault::Text(format, bytes[at..].to_vec()))
    })
}

/// `text` as a C string: up to its first NUL.
pub fn to_c_string(mut text: Vec<u8>) -> CString {
    text.push(0);
    CStr::from_bytes_until_nul(&text).map_or_else(|_| CString::default(), CStr::to_owned)
}

/// Copies the start of `text` that fits to the start of `out` and gives its length. A line feed in a
/// line of text stands for a NUL.
pub fn copy_line(text: &[u8], out: &mut [u8]) -> usize {
    for (out, &byte) in out.iter_mut().zip(text) {
        *out = if byte == b'\n' { 0 } else { byte };
    }
    text.len().min(out.len())
}

/// The bytes of a file that has the values of `list` as its lines; `None` when one is not a String.
pub fn lines_to_bytes(list: &List) -> Option<Vec<u8>> {
    fn text(value: &Value) -> Option<&[u8]> {
        matches!(value.view(), ValueView::Text(_))
            .then(|| value.as_text().map_or(&[][..], CStr::to_bytes))
    }
    let values = list.look();
    let mut size = 0;
    for value in values.iter() {
        size += text(value)?.len() + 1;
    }
    let mut out = Vec::with_capacity(size);
    for (at, line) in values.iter().filter_map(text).enumerate() {
        if at > 0 {
            out.push(b'\n');
        }
        out.extend(line.iter().map(|&b| if b == b'\n' { 0 } else { b }));
    }
    Some(out)
}

/// Adds `bytes` to `list` as lines of a file: the first one continues the last String of the list.
pub fn append_lines(list: &List, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    // Command output rarely has a NUL: look once instead of once for each line.
    let has_nul = memchr::memchr(0, bytes).is_some();
    let without_nul = |line: &[u8]| -> Vec<u8> {
        let line = line.iter();
        line.map(|&byte| if byte == 0 { b'\n' } else { byte })
            .collect()
    };
    let mut ends = memchr::memchr_iter(b'\n', bytes).chain([bytes.len()]);
    let mut start = 0;
    if let Some(last) = list.items.len().checked_sub(1) {
        let end = ends.next().unwrap_or(bytes.len());
        if end > 0
            && let Some(last) = list.items.change().get_mut(last)
        {
            let mut text = last.as_text().map_or(&[][..], CStr::to_bytes).to_vec();
            if has_nul {
                text.extend(without_nul(&bytes[..end]));
            } else {
                text.extend_from_slice(&bytes[..end]);
            }
            let lock = last.lock;
            last.clear();
            last.set_bytes(&text);
            last.lock = lock;
        }
        start = end + 1;
    }
    for end in ends {
        match &bytes[start..end] {
            [] => list.append_text(None),
            line if has_nul => list.append_bytes(&without_nul(line)),
            line => list.append_bytes(line),
        }
        start = end + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_msgpack_int_boundaries() {
        let (b, n) = encode_msgpack_int(0);
        assert_eq!(&b[..n], &[0x00]);
        let (b, n) = encode_msgpack_int(0x7f);
        assert_eq!(&b[..n], &[0x7f]);
        let (b, n) = encode_msgpack_int(0x80);
        assert_eq!(&b[..n], &[0xcc, 0x80]);
        let (b, n) = encode_msgpack_int(0x100);
        assert_eq!(&b[..n], &[0xcd, 0x01, 0x00]);
        let (b, n) = encode_msgpack_int(0x1_0000);
        assert_eq!(&b[..n], &[0xce, 0x00, 0x01, 0x00, 0x00]);
        let (b, n) = encode_msgpack_int(0x1000_0000);
        assert_eq!(&b[..n], &[0xcf, 0, 0, 0, 0, 0x10, 0, 0, 0]);
        let (b, n) = encode_msgpack_int(-1);
        assert_eq!(&b[..n], &[0xff]);
        let (b, n) = encode_msgpack_int(-32);
        assert_eq!(&b[..n], &[0xe0]);
        let (b, n) = encode_msgpack_int(-33);
        assert_eq!(&b[..n], &[0xd0, 0xdf]);
        let (b, n) = encode_msgpack_int(-129);
        assert_eq!(&b[..n], &[0xd1, 0xff, 0x7f]);
    }

    #[test]
    fn encodes_msgpack_count_and_str_headers() {
        let (b, n) = encode_msgpack_count(5, false);
        assert_eq!(&b[..n], &[0x95]);
        let (b, n) = encode_msgpack_count(5, true);
        assert_eq!(&b[..n], &[0x85]);
        let (b, n) = encode_msgpack_count(16, false);
        assert_eq!(&b[..n], &[0xdc, 0x00, 0x10]);
        let (b, n) = encode_msgpack_str_header(3, true);
        assert_eq!(&b[..n], &[0xa3]);
        let (b, n) = encode_msgpack_str_header(3, false);
        assert_eq!(&b[..n], &[0xc4, 0x03]);
        let (b, n) = encode_msgpack_str_header(300, true);
        assert_eq!(&b[..n], &[0xda, 0x01, 0x2c]);
    }

    #[test]
    fn formats_decimal_and_vim_quoted_bytes() {
        let mut buf = [0u8; 21];
        assert_eq!(format_decimal_bytes(0, false, &mut buf), b"0");
        assert_eq!(format_decimal_bytes(42, false, &mut buf), b"42");
        assert_eq!(format_decimal_bytes(42, true, &mut buf), b"-42");
        assert_eq!(
            format_decimal_bytes(u64::MAX, false, &mut buf),
            b"18446744073709551615"
        );

        let mut out = Vec::new();
        quoted(&mut out, b"a'b''c");
        assert_eq!(out, b"'a''b''''c'");

        out.clear();
        quoted(&mut out, b"");
        assert_eq!(out, b"''");

        out.clear();
        quoted_inner(&mut out, b"g:a'b");
        assert_eq!(out, b"g:a''b");
    }

    #[test]
    fn decodes_msgpack_int_parts_and_ext_headers() {
        assert_eq!(decode_msgpack_int_parts([0, 0, 0, 1]), None);
        assert_eq!(decode_msgpack_int_parts([1, -1, 0, 0]), None);
        assert_eq!(decode_msgpack_int_parts([1, 0, 0, 42]), Some((true, 42)));
        assert_eq!(
            decode_msgpack_int_parts([-1, 0, 1, 5]),
            Some((false, (1 << 31) | 5))
        );

        let (b, n) = encode_msgpack_ext_header(1, -5);
        assert_eq!(&b[..n], &[0xd4, (-5i8) as u8]);
        let (b, n) = encode_msgpack_ext_header(2, 7);
        assert_eq!(&b[..n], &[0xd5, 7]);
        let (b, n) = encode_msgpack_ext_header(300, 3);
        assert_eq!(&b[..n], &[0xc8, 0x01, 0x2c, 3]);
    }

    #[test]
    fn formats_blob_text_in_vim_and_json_modes() {
        let mut out = Vec::new();
        append_blob(&mut out, &[0x01, 0x23, 0x45, 0x67, 0x89], false);
        assert_eq!(out, b"0z01234567.89");

        out.clear();
        append_blob(&mut out, &[1, 25, 255], true);
        assert_eq!(out, b"[1, 25, 255]");
    }

    #[test]
    fn a_json_string_escapes_controls_and_rejects_invalid_utf8() {
        let decode = |bytes: &[u8]| {
            let text = core::str::from_utf8(bytes).ok()?;
            text.chars().next().map(|c| (c.len_utf8(), c as i32))
        };
        let chars = CharTable {
            decode,
            is_printable: |c| c >= 32,
            len: |c| char::from_u32(c as u32).map_or(1, char::len_utf8),
        };
        let encode = |bytes| {
            let mut out = Vec::new();
            json_string(&mut out, bytes, &chars).map(|()| out)
        };
        assert_eq!(
            encode(b"a\"b\\c\n\t\x01"),
            Ok(b"\"a\\\"b\\\\c\\n\\t\\u0001\"".to_vec())
        );
        assert_eq!(encode(b"plain"), Ok(b"\"plain\"".to_vec()));
        assert_eq!(encode(&[b'a', 0xff]), Err(JsonError::NotUtf8(1)));
    }

    #[test]
    fn format_json_unicode_escape_matches_uppercase_hex() {
        assert_eq!(&format_json_unicode_escape(0x0000), b"\\u0000");
        assert_eq!(&format_json_unicode_escape(0x001f), b"\\u001F");
        assert_eq!(&format_json_unicode_escape(0x2028), b"\\u2028");
    }

    #[test]
    fn a_line_feed_in_a_line_is_a_nul_in_the_file() {
        let mut out = [0xff; 4];
        assert_eq!(copy_line(b"a\nb\nc", &mut out), 4);
        assert_eq!(&out, b"a\0b\0");
        let mut out = [0xff; 6];
        assert_eq!(copy_line(b"xy", &mut out), 2);
        assert_eq!(&out[..2], b"xy");
    }
}
