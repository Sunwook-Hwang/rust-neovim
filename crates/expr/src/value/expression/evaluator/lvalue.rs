//! What an assignment, `:unlet`, `:lockvar`, `:redir =>` or `:function` names: a variable, or a
//! place inside its value.
use super::scope::Variable;
use super::*;
use core::cell::Cell;
use core::ffi::CStr;
use reovim_features::safe_facade::{ListRef, TypvalRef};
use std::ffi::CString;

pub type LValueHost = u8;

const GLV_QUIET: i32 = 2;
const GLV_NO_AUTOLOAD: i32 = 4;
const GLV_READ_ONLY: i32 = 16;
/// Item flag of a variable under `:lockvar`.
const DI_FLAGS_LOCK: u8 = 8;

/// Where an lvalue points. It has a counted reference to the container, which so outlives a script
/// that drops it, and an item of it by its place. That is the item that [`get_lval`] found until a
/// script changes the container; from then on there may be another item, or none.
pub(super) enum Target {
    /// The variable itself.
    Whole,
    /// The value of a variable, for `name.=` without a space: the dot makes it a place, as if a key
    /// followed. Locks of the variable, watchers and the text of messages differ from [`Whole`].
    ///
    /// [`Whole`]: Target::Whole
    Variable,
    /// `$NAME`, which only `:unlet` and `:lockvar` take here.
    Environment,
    /// `v:lua`, followed by the name of a Lua function.
    Lua,
    /// An item that a Dictionary has, in this slot of its table.
    Item {
        dict: Value,
        at: usize,
    },
    /// An item that a Dictionary does not have yet.
    NewKey {
        dict: Value,
        key: CString,
    },
    ListItem {
        list: Value,
        at: usize,
    },
    /// `last` is `None` for `[first:]`, and may lie behind the end of the List.
    ListRange {
        list: Value,
        first: usize,
        last: Option<usize>,
    },
    BlobIndex {
        blob: Value,
        index: i32,
    },
    /// `last` is `None` for `[first:]`.
    BlobRange {
        blob: Value,
        first: i32,
        last: Option<i32>,
    },
}

/// What has the value of a [`Target`], for one use.
#[derive(Clone)]
pub(super) enum Slot<'t> {
    Variable(Variable),
    Item { dict: &'t Value, at: usize },
    ListItem { list: &'t Value, at: usize },
}

impl Slot<'_> {
    /// A copy of the value. `None` when it is there no more.
    #[inline]
    pub(super) fn value(&self) -> Option<Value> {
        match *self {
            Self::Variable(ref variable) => variable.value(),
            Self::Item { dict, at } => dict.as_dict()?.value_at(at),
            Self::ListItem { list, at } => list.as_list()?.items.get(at),
        }
    }

    #[inline]
    fn lock(&self) -> Option<i32> {
        match *self {
            Self::Variable(ref variable) => variable.state().map(|state| state.lock),
            Self::Item { dict, at } => dict.as_dict()?.state_at(at).map(|state| state.lock),
            Self::ListItem { list, at } => list.as_list()?.items.lock_of(at),
        }
    }

    /// Puts `value` in the place of the old one and gives that; gives `value` back when there is no place.
    #[inline]
    #[must_use = "a value is released when nobody looks at its container"]
    fn replace(&self, value: Value) -> Value {
        match *self {
            Self::Variable(ref variable) => variable.replace(value),
            Self::Item { dict, at } => match dict.as_dict() {
                Some(dict) => dict.replace_at(at, value),
                None => value,
            },
            Self::ListItem { list, at } => match list.as_list() {
                Some(list) => list.items.replace(at, value),
                None => value,
            },
        }
    }

    /// As [`Self::replace`], but the place keeps its lock.
    #[inline]
    #[must_use = "a value is released when nobody looks at its container"]
    fn put(&self, value: Value) -> Value {
        match *self {
            Self::Variable(ref variable) => variable.put(value),
            Self::Item { dict, at } => match dict.as_dict() {
                Some(dict) => dict.put_at(at, value),
                None => value,
            },
            Self::ListItem { list, at } => match list.as_list() {
                Some(list) => list.items.put(at, value),
                None => value,
            },
        }
    }

    /// Takes the value for a change, until [`Self::put`], when it is a Number, a Float or a String.
    #[inline]
    fn take_scalar(&self) -> Option<Value> {
        match *self {
            Self::Variable(ref variable) => variable.take_scalar(),
            Self::Item { dict, at } => dict.as_dict()?.take_scalar_at(at),
            Self::ListItem { list, at } => list.as_list()?.items.take_scalar(at),
        }
    }

    /// Locks or unlocks the value; see [`crate::value::Dict::relock_at`].
    pub(super) fn relock(&self, lock: bool) -> Option<Value> {
        match *self {
            Self::Variable(ref variable) => variable.relock(lock),
            Self::Item { dict, at } => dict.as_dict()?.relock_at(at, lock),
            Self::ListItem { list, at } => list.as_list()?.items.relock(at, lock),
        }
    }

    /// The container in this place. One that is null becomes an empty one, with the lock of the place. A List
    /// takes that lock away: nvim makes it with `tv_list_alloc_ret()`.
    fn container(&self) -> Option<Value> {
        let value = self.value()?;
        let new: Value = match value.view() {
            ValueView::List(None) => {
                let new = Value::from(OwnedList::new());
                drop(self.replace(new.duplicate()));
                return Some(new);
            }
            ValueView::Dict(None) => OwnedDict::new().into(),
            ValueView::Blob(None) => {
                let mut blob = Value::unknown();
                blob.set_blob_bytes(Vec::new());
                blob
            }
            _ => return Some(value),
        };
        drop(self.put(new.duplicate()));
        Some(new)
    }
}

/// A resolved lvalue. A [`Name::Source`] covers the subscripts too, as messages quote it.
pub(super) struct LValue<'a> {
    pub(super) name: Name<'a>,
    pub(super) target: Target,
    /// An index may have run a script, which can have changed anything.
    pub(super) ran_script: bool,
}

/// What the caller of [`get_lval`] does with the result.
#[derive(Clone, Copy)]
pub(super) enum Purpose<'v> {
    /// Assigns this value: it decides whether a range fits and which names are allowed.
    Assign(&'v Value),
    /// Looks the place up, or creates it with a value that is not known yet.
    Find,
    /// Removes or locks the place, which has to exist.
    Unlet,
}

/// Why there is no [`LValue`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LvalueError {
    /// The text is wrong, which was reported unless the caller asked for silence.
    Invalid,
    /// The `expr` of a `name{expr}` failed; the cursor is after the name.
    NameExpansion,
}

/// One `.key` or `[...]`.
enum Subscript<'a> {
    /// `.key`: the first `len` bytes of `text`.
    Key { text: LineText<'a>, len: usize },
    /// `[first]`, `[first:]` or `[first:last]`; without `first` it counts from 0.
    Index { first: Option<Value>, end: RangeEnd },
}

enum RangeEnd {
    /// Not a range.
    None,
    Open,
    At(Value),
}

impl Subscript<'_> {
    /// The key this is in a Dictionary, and the text that messages about it quote: that of a
    /// `.key` goes on after the key.
    fn key<'k>(&'k self, buffer: &'k mut [u8; 65]) -> (LineText<'k>, &'k [u8]) {
        match self {
            Subscript::Key { text, len } => (*text, &text.to_bytes_with_nul()[..*len]),
            Subscript::Index { first, .. } => {
                let text = first
                    .as_ref()
                    .and_then(|first| safe_tv::get_string_buf(first, buffer))
                    .unwrap_or(c"");
                (text.into(), text.to_bytes())
            }
        }
    }

    const fn is_range(&self) -> bool {
        matches!(self, Subscript::Index { end, .. } if !matches!(end, RangeEnd::None))
    }

    /// The number of `[first]` or `[first:last]`.
    fn first(&self) -> i32 {
        match self {
            Subscript::Key { .. } => 0,
            Subscript::Index { first, .. } => index_number(first.as_ref()),
        }
    }
}

/// The variable or item that holds the container being indexed.
struct Place<'p> {
    slot: Slot<'p>,
    /// Set when the index may run a script, which can remove that variable or item.
    way: Option<Way<'p>>,
}

/// How to find a [`Place`] again.
struct Way<'p> {
    name: &'p Name<'p>,
    /// The container that the place is in, unless it is the variable itself.
    within: Option<&'p (Target, Subscript<'p>)>,
    /// Follows that place when it is in a List.
    walk: Option<ListWalk>,
    quiet: bool,
}

impl<'p> Place<'p> {
    /// Looks the place up again after an index ran a script: that may have removed the variable or
    /// item, or have put another one there. A list item is the same one at any index.
    fn find_again(&mut self) -> Result<(), LvalueError> {
        let Some(Way {
            name,
            within,
            walk,
            quiet,
        }) = &self.way
        else {
            return Ok(());
        };
        self.slot = match within {
            None => Slot::Variable(variable_place(name, false, *quiet)?),
            Some((Target::Item { dict, .. }, subscript)) => {
                let mut buffer = [0u8; 65];
                let (text, key) = subscript.key(&mut buffer);
                let at = dict.as_dict().and_then(|dict| dict.place_of(key));
                let Some(at) = at else {
                    return Err(invalid(*quiet, || {
                        safe_tv::emit_string_error(reovim_base::errors::E_DICTKEY, text);
                    }));
                };
                Slot::Item { dict, at }
            }
            Some((Target::ListItem { list, .. }, subscript)) => {
                let Some(at) = walk.as_ref().and_then(ListWalk::position) else {
                    return Err(invalid(*quiet, || {
                        let index = i64::from(subscript.first());
                        safe_tv::emit_number_error(safe_tv::list_index_err_fmt(), index);
                    }));
                };
                Slot::ListItem { list, at }
            }
            // Nothing else can be indexed.
            Some(_) => return Err(LvalueError::Invalid),
        };
        Ok(())
    }

    fn kind(&self) -> Option<i32> {
        self.slot.value().map(|value| value.kind())
    }
}

/// Whether the index at the start of `text` is a literal, or made of variables and numbers only:
/// evaluating that cannot run a script. Anything else has to be taken for a call.
fn runs_no_script(text: &[u8]) -> bool {
    let text = text.trim_ascii_start();
    let rest = match text {
        [quote @ (b'\'' | b'"'), string @ ..] => {
            let end = string
                .iter()
                .position(|byte| byte == quote || *byte == b'\\');
            let rest = end.map_or(&[][..], |end| &string[end..]);
            rest.strip_prefix(core::slice::from_ref(quote))
                .unwrap_or(&[])
        }
        _ => {
            let inner = |byte: &u8| byte.is_ascii_alphanumeric() || b"_:.+-* \t".contains(byte);
            &text[text.iter().take_while(|byte| inner(byte)).count()..]
        }
    };
    rest.trim_ascii_start().first() == Some(&b']')
}

/// Returns `true` when `first`/`second` begin an lvalue subscript (`[...]` or `.key`, not `.=`/`..`).
#[inline]
fn is_subscript_start(first: u8, second: u8) -> bool {
    first == b'[' || (first == b'.' && !matches!(second, b'=' | b'.'))
}

/// Returns the length of the leading ASCII identifier (`[A-Za-z0-9_]*`) after `.`.
#[inline]
fn scan_dot_key_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_')
        .count()
}

/// Validates a numeric byte assignment into a Blob (`0..=255`).
#[inline]
fn blob_byte_from_number(number: i64) -> Option<u8> {
    u8::try_from(number).ok()
}

/// Returns `true` when `byte` is a valid delimiter immediately following an expanded `:unlet` name.
#[inline]
fn is_valid_unlet_tail(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'[' | b'.')
}

/// Returns `true` when a compound assignment operator (not `=`) is active.
#[inline]
fn is_compound_op(op_byte: Option<u8>) -> bool {
    op_byte.is_some_and(|b| b != b'=')
}

/// Reports an error unless the caller asked for silence.
#[inline]
fn invalid(quiet: bool, report: impl FnOnce()) -> LvalueError {
    if !quiet {
        report();
    }
    LvalueError::Invalid
}

/// Reads one `expr` of a subscript of `place`, which has to be usable as a String.
fn read_index(cursor: &mut Cursor<'_>, place: &mut Place<'_>) -> Result<Value, LvalueError> {
    let mut value = Value::unknown();
    // Every index has its own context: a failing `&&` must not switch evaluation off for the next.
    let mut context = EvalArg::parsing();
    context.flags = 1;
    if eval1(
        &EvaluatorFrame::new(),
        cursor,
        &mut value,
        Some(&mut context),
    ) && safe_tv::check_str(&value)
    {
        if place.way.is_some() {
            place.find_again()?;
        }
        Ok(value)
    } else {
        Err(LvalueError::Invalid)
    }
}

/// Reads the subscript at the cursor, of the container at `place`.
fn read_subscript<'a>(
    cursor: &mut Cursor<'a>,
    place: &mut Place<'_>,
    purpose: Purpose<'_>,
    quiet: bool,
) -> Result<Subscript<'a>, LvalueError> {
    let dot = cursor.peek() == b'.';
    cursor.advance(1);
    if dot {
        let text = cursor.rest();
        let len = scan_dot_key_len(cursor.bytes());
        if len == 0 {
            return Err(invalid(quiet, || {
                safe_tv::emit_error(c"E713: Cannot use empty key after .");
            }));
        }
        cursor.advance(len);
        return Ok(Subscript::Key { text, len });
    }
    cursor.skip_white();
    let first = if cursor.peek() == b':' {
        None
    } else {
        let first = read_index(cursor, place)?;
        cursor.skip_white();
        Some(first)
    };
    let end = if cursor.peek() == b':' {
        if place.kind() == Some(DICT) {
            return Err(invalid(quiet, cannot_slice));
        }
        if let Purpose::Assign(value) = purpose
            && !is_range_source(value)
        {
            return Err(invalid(quiet, || safe_tv::emit_error(RANGE_VALUE)));
        }
        cursor.advance_white(1);
        if cursor.peek() == b']' {
            RangeEnd::Open
        } else {
            RangeEnd::At(read_index(cursor, place)?)
        }
    } else {
        RangeEnd::None
    };
    if cursor.peek() != b']' {
        return Err(invalid(quiet, || {
            safe_tv::emit_error(c"E111: Missing ']'");
        }));
    }
    cursor.advance(1);
    Ok(Subscript::Index { first, end })
}

fn cannot_slice() {
    safe_tv::emit_error(c"E719: Cannot slice a Dictionary");
}

const RANGE_VALUE: &CStr = c"E709: [:] requires a List or Blob value";

/// Whether `[:]` can be assigned `value`: a List or Blob that is not null.
fn is_range_source(value: &Value) -> bool {
    value.as_list().is_some() || value.as_blob().is_some()
}

fn index_number(value: Option<&Value>) -> i32 {
    value.map_or(0, |value| safe_tv::number_or_zero(value) as i32)
}

/// The place `subscript` has in the Dictionary `container`; `start` is where the lvalue starts.
fn dict_target(
    owner: Value,
    subscript: &Subscript<'_>,
    cursor: &Cursor<'_>,
    start: Cursor<'_>,
    purpose: Purpose<'_>,
    flags: i32,
) -> Result<Target, LvalueError> {
    let quiet = flags & GLV_QUIET != 0;
    let mut buffer = [0u8; 65];
    let (text, key) = subscript.key(&mut buffer);
    let Some(dict) = owner.as_dict() else {
        return Err(LvalueError::Invalid);
    };
    let found = dict.place_of(key);
    if let Purpose::Assign(value) = purpose
        && dict.scope.get() != 0
    {
        let name = CString::new(key).unwrap_or_default();
        let function = dict.scope.get() == 2 && matches!(value.kind(), FUNC | PARTIAL);
        if function && wrong_func_name(&name, found.is_none()) || refuse_variable_name(&name) {
            return Err(LvalueError::Invalid);
        }
    }
    let found = found.and_then(|at| {
        let state = dict.state_at(at)?;
        let is_lua = state.kind == PARTIAL
            && dict
                .value_at(at)
                .is_some_and(|value| parser::is_lua_callable(&value));
        Some((at, i32::from(state.flags), is_lua))
    });
    let Some((at, item_flags, is_lua)) = found else {
        if super::eval_host::is_vim_scope(dict)
            || userfunc::args_in_view().is_some_and(|args| args.same(dict))
        {
            safe_tv::emit_string_error(reovim_base::errors::E_ILLVAR, start.rest());
            return Err(LvalueError::Invalid);
        }
        if matches!(cursor.peek(), b'[' | b'.') || matches!(purpose, Purpose::Unlet) {
            return Err(invalid(quiet, || {
                safe_tv::emit_string_error(reovim_base::errors::E_DICTKEY, text);
            }));
        }
        let key = CString::new(key).unwrap_or_default();
        return Ok(Target::NewKey { dict: owner, key });
    };
    if matches!(subscript, Subscript::Index { .. })
        && !matches!(purpose, Purpose::Assign(_))
        && is_lua
    {
        safe_tv::emit_string_error(reovim_base::errors::E_ILLVAR, c"v:['lua']");
        return Err(LvalueError::Invalid);
    }
    let name = cursor.since(start);
    if flags & GLV_READ_ONLY == 0
        && let Some(message) = read_only_error(item_flags).or_else(|| locked_error(item_flags))
    {
        variable_error(message, VarErrName::Bytes(name));
        return Err(LvalueError::Invalid);
    }
    Ok(Target::Item { dict: owner, at })
}

fn blob_target(
    blob: Value,
    first: i32,
    end: &RangeEnd,
    quiet: bool,
) -> Result<Target, LvalueError> {
    let out_of_range = |index: i32| {
        invalid(quiet, || {
            safe_tv::emit_number_error(c"E979: Blob index out of range: %lld", i64::from(index));
        })
    };
    let len = safe_tv::with_blob(&blob, |blob| blob.len()).unwrap_or(0);
    if !crate::value::validate_blob_index(len, i64::from(first)) {
        return Err(out_of_range(first));
    }
    let last = match end {
        RangeEnd::None => return Ok(Target::BlobIndex { blob, index: first }),
        RangeEnd::Open => None,
        RangeEnd::At(last) => {
            let last = index_number(Some(last));
            if !crate::value::validate_blob_range(len, i64::from(first), i64::from(last)) {
                return Err(out_of_range(last));
            }
            Some(last)
        }
    };
    Ok(Target::BlobRange { blob, first, last })
}

fn list_target(
    owner: Value,
    first: i32,
    end: &RangeEnd,
    quiet: bool,
) -> Result<Target, LvalueError> {
    let out_of_range = |index: i32| {
        invalid(quiet, || {
            safe_tv::emit_number_error(safe_tv::list_index_err_fmt(), i64::from(index));
        })
    };
    let Some(list) = owner.as_list() else {
        return Err(out_of_range(first));
    };
    let first = list.range_start(first).map_err(out_of_range)?;
    let last = match end {
        RangeEnd::None => {
            return Ok(Target::ListItem {
                list: owner,
                at: first,
            });
        }
        RangeEnd::Open => None,
        RangeEnd::At(last) => {
            let last = list.range_end(first, index_number(Some(last)));
            Some(last.map_err(out_of_range)?)
        }
    };
    Ok(Target::ListRange {
        list: owner,
        first,
        last,
    })
}

/// The variable `name`.
fn variable_place(name: &Name<'_>, autoload: bool, quiet: bool) -> Result<Variable, LvalueError> {
    find_variable(name.bytes(), autoload).ok_or_else(|| {
        invalid(quiet, || {
            safe_tv::emit_string_error(
                c"E121: Undefined variable: %s",
                CString::new(name.bytes()).unwrap_or_default(),
            );
        })
    })
}

/// Follows the subscripts at the cursor from the value of the variable `name`. Also tells whether
/// that may have run a script.
fn resolve_subscripts(
    name: &Name<'_>,
    cursor: &mut Cursor<'_>,
    start: Cursor<'_>,
    purpose: Purpose<'_>,
    flags: i32,
) -> Result<(Target, bool), LvalueError> {
    let quiet = flags & GLV_QUIET != 0;
    // A variable to change is not looked for in autoload scripts.
    let autoload = flags & GLV_READ_ONLY != 0 && flags & GLV_NO_AUTOLOAD == 0;
    let variable = variable_place(name, autoload, quiet)?;
    if variable
        .value()
        .is_some_and(|value| parser::is_lua_callable(&value))
    {
        return Ok((Target::Lua, false));
    }
    let mut found: Option<(Target, Subscript<'_>)> = None;
    let mut ran_script = false;
    while is_subscript_start(cursor.peek(), cursor.peek_at(1)) {
        let slot = match &found {
            None => Slot::Variable(variable.clone()),
            Some((Target::ListRange { list, first, .. }, _)) => Slot::ListItem { list, at: *first },
            Some((target, _)) => match target.slot() {
                Some(slot) => slot,
                None => {
                    return Ok((
                        found.map_or(Target::Whole, |(target, _)| target),
                        ran_script,
                    ));
                }
            },
        };
        let dot = cursor.peek() == b'.';
        // A null container becomes an empty one, even when the assignment fails later on.
        let kind = slot.value().and_then(|value| match value.view() {
            ValueView::List(None) | ValueView::Blob(None) if !dot => {
                slot.container().map(|value| value.kind())
            }
            _ => Some(value.kind()),
        });
        if dot && kind != Some(DICT) {
            return Err(invalid(quiet, || {
                safe_tv::emit_string_error(
                    c"E1203: Dot can only be used on a dictionary: %s",
                    start.rest(),
                );
            }));
        }
        if !matches!(kind, Some(DICT | LIST | BLOB)) {
            return Err(invalid(quiet, not_a_container));
        }
        if matches!(found, Some((Target::ListRange { .. }, _))) {
            return Err(invalid(quiet, || {
                safe_tv::emit_error(c"E708: [:] must come last");
            }));
        }
        let mut place = Place { slot, way: None };
        if !dot && !runs_no_script(&cursor.bytes()[1..]) {
            let within = found.as_ref();
            let walk = match within {
                Some((Target::ListItem { list, at }, _)) => ListWalk::standing_on(list, *at),
                _ => None,
            };
            place.way = Some(Way {
                name,
                within,
                walk,
                quiet,
            });
            ran_script = true;
        }
        let subscript = read_subscript(cursor, &mut place, purpose, quiet)?;
        // An index may have changed the type of the container.
        let Some(container) = place.slot.container() else {
            return Err(LvalueError::Invalid);
        };
        let target = match (container.kind(), &subscript) {
            (DICT, _) => {
                let target = dict_target(container, &subscript, cursor, start, purpose, flags)?;
                if subscript.is_range() {
                    return Err(invalid(quiet, cannot_slice));
                }
                target
            }
            (BLOB, Subscript::Index { end, .. }) => {
                let target = blob_target(container, subscript.first(), end, quiet)?;
                return Ok((target, ran_script));
            }
            (LIST, Subscript::Index { end, .. }) => {
                list_target(container, subscript.first(), end, quiet)?
            }
            _ => return Err(invalid(quiet, not_a_container)),
        };
        found = Some((target, subscript));
    }
    let target = match found {
        Some((target, _)) => target,
        // Nobody asks here whether the variable is read-only: `v:version.='x'` changes it, and a
        // Number becomes a String, until the editor stores the next number there.
        // `name..` leads to the value of the variable, which has to be a Funcref then.
        None if matches!(purpose, Purpose::Assign(_) | Purpose::Find) => Target::Variable,
        None => Target::Whole,
    };
    Ok((target, ran_script))
}

fn not_a_container() {
    safe_tv::emit_error(c"E689: Can only index a List, Dictionary or Blob");
}

/// Reads the name at the cursor with its subscripts, up to the first byte that is not part of
/// them. `name_flags` are those of `find_name_end`.
pub(super) fn get_lval<'a>(
    cursor: &mut Cursor<'a>,
    purpose: Purpose<'_>,
    flags: i32,
    name_flags: i32,
) -> Result<LValue<'a>, LvalueError> {
    let start = *cursor;
    let text = start.rest();
    let span = super::find_name_end_bytes(text.to_bytes_with_nul(), name_flags);
    cursor.advance(span.end);
    let mut name = if span.expr_start.is_some() {
        if matches!(purpose, Purpose::Unlet)
            && !is_valid_unlet_tail(cursor.peek())
            && !super::eval_host::ends_command(i32::from(cursor.peek()))
        {
            safe_tv::emit_string_error(reovim_base::errors::E_TRAILING_ARG, cursor.rest());
            return Err(LvalueError::Invalid);
        }
        match super::expand_curly_name(&EvaluatorFrame::new(), b"", text.to_bytes(), span) {
            Some(name) => Name::Expanded(name),
            None if flags & GLV_QUIET == 0 && !safe_tv::is_aborting() => {
                reovim_base::editor_globals::set_emsg_severe(1);
                safe_tv::emit_string_error(reovim_base::errors::E_INVARG2, text);
                return Err(LvalueError::Invalid);
            }
            None => return Err(LvalueError::NameExpansion),
        }
    } else {
        Name::Source {
            text,
            len: span.end,
        }
    };
    let (target, ran_script) = if matches!(cursor.peek(), b'[' | b'.') {
        resolve_subscripts(&name, cursor, start, purpose, flags)?
    } else {
        (Target::Whole, false)
    };
    if !matches!(target, Target::Lua)
        && let Name::Source { len, .. } = &mut name
    {
        *len = cursor.since(start).len();
    }
    Ok(LValue {
        name,
        target,
        ran_script,
    })
}

/// Moves the cursor over an lvalue without looking anything up.
pub(super) fn skip_lval(cursor: &mut Cursor<'_>, name_flags: i32) {
    let end = super::find_name_end_bytes(cursor.rest().to_bytes_with_nul(), 1 | name_flags).end;
    cursor.advance(end);
}

/// Runs `f` on a copy of `name` with a NUL after it.
pub(super) fn with_terminated<R>(name: &[u8], f: impl FnOnce(&CStr) -> R) -> R {
    // Most names fit here, which saves an allocation for every `:let`.
    let mut buffer = [0u8; 64];
    if let Some(start) = buffer[..63].get_mut(..name.len()) {
        start.copy_from_slice(name);
        f(CStr::from_bytes_until_nul(&buffer[..=name.len()]).unwrap_or_default())
    } else {
        f(&CString::new(name).unwrap_or_default())
    }
}

/// Reports a locked container or value; `name` is quoted to its end.
pub(super) fn is_locked(lock: i32, name: LineText<'_>) -> bool {
    let Some(message) = crate::value::refusal::lock_error(lock, true) else {
        return false;
    };
    variable_error(message, VarErrName::CStr(name.into()));
    true
}

impl Target {
    /// The item that this is in a List or Dictionary.
    #[inline]
    fn slot(&self) -> Option<Slot<'_>> {
        match self {
            Self::Item { dict, at } => Some(Slot::Item { dict, at: *at }),
            Self::ListItem { list, at } => Some(Slot::ListItem { list, at: *at }),
            _ => None,
        }
    }
}

impl LValue<'_> {
    /// What has the one value that a subscript or dot led to; for a name that is the variable that
    /// has it now.
    pub(super) fn slot(&self) -> Option<Slot<'_>> {
        match &self.target {
            Target::Variable | Target::Lua => {
                find_variable(self.name.bytes(), false).map(Slot::Variable)
            }
            target => target.slot(),
        }
    }

    /// Whether this is a place inside a value that has a type: not a variable, nor bytes.
    pub(super) const fn is_place(&self) -> bool {
        !matches!(
            self.target,
            Target::Whole
                | Target::Variable
                | Target::Environment
                | Target::BlobIndex { .. }
                | Target::BlobRange { .. }
        )
    }

    /// Whether a subscript, or the dot of `name..` and `name.=`, led to a value: a variable too then.
    pub(super) const fn is_value(&self) -> bool {
        self.is_place() || matches!(self.target, Target::Variable)
    }

    pub(super) const fn is_range(&self) -> bool {
        matches!(self.target, Target::ListRange { .. })
    }

    /// Runs `f` on the name without the text that follows it in the source.
    pub(super) fn with_terminated_name<R>(&self, f: impl FnOnce(&CStr) -> R) -> R {
        let Name::Source { text, len } = &self.name else {
            return f(self.name.text().into());
        };
        let name = &text.to_bytes_with_nul()[..*len];
        with_terminated(name, f)
    }

    /// Assigns `result`, or applies the compound operator `op` with it. Without `copy` the value
    /// is moved out of `result`.
    ///
    /// False after an error for a Blob behind which nvim does not find the next target of a `[...]`:
    /// `set_var_lval()` returns with its NUL still at the end of this one.
    pub(super) fn assign(
        &self,
        result: &mut Value,
        copy: bool,
        constant: bool,
        op: Option<&CStr>,
    ) -> bool {
        let compound = op.filter(|op| is_compound_op(op.to_bytes().first().copied()));
        // Messages quote the command to its end, except for a variable or a Blob.
        let name = self.name.text();
        match &self.target {
            Target::Whole | Target::Environment => self.with_terminated_name(|name| {
                assign_variable(name, result, copy, constant, compound);
            }),
            Target::BlobIndex { blob, index } => {
                return self.with_terminated_name(|name| {
                    safe_tv::with_blob(blob, |blob| {
                        assign_blob(blob, *index, None, name, result, compound)
                    })
                    .unwrap_or(true)
                });
            }
            Target::BlobRange { blob, first, last } => {
                return self.with_terminated_name(|name| {
                    safe_tv::with_blob(blob, |blob| {
                        let last = last.unwrap_or(blob.len() - 1);
                        assign_blob(blob, *first, Some(last), name, result, compound)
                    })
                    .unwrap_or(true)
                });
            }
            Target::ListRange { list, first, last } => {
                let lock = safe_tv::list_ref(list).and_then(|list| list.items.lock_of(*first));
                let Some(lock) = lock else {
                    return true;
                };
                if is_locked(lock, name) {
                    return true;
                }
                if constant {
                    safe_tv::emit_error(c"E996: Cannot lock a range");
                    return true;
                }
                // get_lval lets a Blob through for any range, and :redir assigns a String
                // without asking. Neither is a List.
                let dest = list.as_list().cloned();
                let (Some(source), Some(dest)) = (result.as_list(), dest) else {
                    safe_tv::emit_error(RANGE_VALUE);
                    return true;
                };
                dest.assign_range(
                    (!source.same(&dest)).then_some(&**source),
                    *first as i32,
                    last.map(|last| last as i32),
                    op,
                    name.into(),
                );
            }
            Target::NewKey { dict, key } => {
                if !is_locked(safe_tv::dict_lock_val(dict), name) {
                    add_item(dict, key, result, copy, constant, compound);
                }
            }
            Target::Item { .. } | Target::ListItem { .. } | Target::Lua | Target::Variable => {
                if let Some(slot) = self.slot() {
                    assign_slot(slot, result, copy, constant, compound, name);
                }
            }
        }
        true
    }
}

/// Assigns to the value in `slot`, and tells the watchers of the Dictionary that this is in.
fn assign_slot(
    slot: Slot<'_>,
    result: &mut Value,
    copy: bool,
    constant: bool,
    compound: Option<&CStr>,
    name: LineText<'_>,
) {
    if slot.lock().is_none_or(|lock| is_locked(lock, name)) {
        return;
    }
    if constant {
        safe_tv::emit_error(c"E996: Cannot lock a list or dict");
        return;
    }
    let watched = match &slot {
        &Slot::Item { dict, at } => dict
            .as_dict()
            .filter(|dict| dict.is_watched())
            .and_then(|dict| dict.name_at(at))
            .zip(dict.as_dict().cloned()),
        _ => None,
    };
    let old = match compound {
        Some(op) => {
            let old = watched
                .as_ref()
                .and_then(|_| slot.value())
                .map(Value::known);
            modify(&slot, result, op);
            old
        }
        None => {
            let new = vars::value_to_store(result, copy);
            Some(slot.replace(new))
        }
    };
    if let Some((key, dict)) = watched
        && let Some(new) = slot.value()
    {
        let change = watcher_change(Some(&new), old.as_ref());
        notify_watchers(&dict, &key, change);
    }
}

/// Applies the compound operator `op` to the value in `slot`.
fn modify(slot: &Slot<'_>, result: &Value, op: &CStr) {
    if let Some(mut value) = slot.take_scalar() {
        let done = executor::mod_op_in_place(&mut value, result, op);
        drop(slot.put(value));
        if done {
            return;
        }
    }
    // The operator may report an error, which can run a script, or change the container that `slot`
    // is in. So it gets a value of its own; that of a container is a reference to the same one.
    let Some(mut value) = slot.value() else {
        return;
    };
    if executor::mod_op_value(&mut value, result, op) == 1 {
        drop(slot.put(value));
    }
}

fn assign_variable(
    name: &CStr,
    result: &mut Value,
    copy: bool,
    constant: bool,
    compound: Option<&CStr>,
) {
    let Some(op) = compound else {
        return vars::set_variable(name, result, copy, constant);
    };
    if constant {
        safe_tv::emit_error(reovim_base::errors::E_CANNOT_MOD);
        return;
    }
    if vars::modify_variable(name, result, op) {
        return;
    }
    let Some(mut value) = parser::read_or_report(name.to_bytes()) else {
        return;
    };
    let ItemState { lock, flags, .. } = variable_state(name.to_bytes(), false).unwrap_or_default();
    if let Some(message) = read_only_error(i32::from(flags)) {
        variable_error(message, VarErrName::CStr(name));
        return;
    }
    // The copy has the containers of the variable, but not its own lock.
    if is_locked(lock, name.into()) || is_locked(container_lock(&value), name.into()) {
        return;
    }
    if executor::mod_op_value(&mut value, result, op) == 1 {
        vars::set_variable(name, &mut value, false, false);
    }
}

/// Sets the byte at `first`, or the bytes from `first` to `last` when that is a range. The result
/// is that of [`LValue::assign`].
fn assign_blob(
    blob: &Blob,
    first: i32,
    last: Option<i32>,
    name: &CStr,
    result: &Value,
    compound: Option<&CStr>,
) -> bool {
    if let Some(op) = compound {
        safe_tv::emit_string_error(reovim_base::errors::E_LETWRONG, op);
        return false;
    }
    if is_locked(blob.lock.get(), name.into()) {
        return false;
    }
    if let Some(last) = last
        && result.kind() == BLOB
    {
        return crate::value::blob::blob_set_range(blob, first.into(), last.into(), result);
    }
    let (number, failed) = safe_tv::get_number_checked(result);
    if failed {
        return true;
    }
    match blob_byte_from_number(number) {
        Some(byte) => blob.set_or_append(first as usize, byte),
        None => {
            safe_tv::emit_number_error(reovim_base::errors::E_INVALID_VALUE_FOR_BLOB_NR, number);
        }
    }
    true
}

/// Adds `key` with the value `result` to `dict`.
fn add_item(
    dict: &Value,
    key: &CStr,
    result: &mut Value,
    copy: bool,
    constant: bool,
    compound: Option<&CStr>,
) {
    if constant {
        safe_tv::emit_error(c"E996: Cannot lock a list or dict");
        return;
    }
    if compound.is_some() {
        safe_tv::emit_string_error(reovim_base::errors::E_DICTKEY, key);
        return;
    }
    let refused = |dict: &OwnedDict| refuses_function_name(dict, key);
    if matches!(result.kind(), FUNC | PARTIAL) && dict.as_dict().is_some_and(refused) {
        return;
    }
    let value = vars::value_to_store(result, copy);
    let added = safe_tv::with_dict(dict, |dict| dict.add_item(key.to_bytes(), value, 0).is_ok());
    if added == Some(true)
        && let Some(dict) = dict.as_dict()
        && dict.is_watched()
    {
        let change = watcher_change(dict.find_value(key.to_bytes()).as_ref(), None);
        notify_watchers(dict, key, change);
    }
}

/// The lock of the container in `value` that `islocked()` shows: a Blob shows none (`tv_islocked()`).
fn shown_lock(value: &Value) -> i32 {
    match value.kind() {
        BLOB => 0,
        _ => container_lock(value),
    }
}

pub fn reovim_f_islocked(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_number(-1);
    let mut buffer = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buffer).unwrap_or(c"");
    let mut cursor = Cursor::new(text);
    let Ok(lv) = get_lval(
        &mut cursor,
        Purpose::Find,
        GLV_NO_AUTOLOAD | GLV_READ_ONLY,
        2,
    ) else {
        return;
    };
    if cursor.peek() != 0 {
        let message = if lv.name.len() == 0 {
            reovim_base::errors::E_INVARG2
        } else {
            reovim_base::errors::E_TRAILING_ARG
        };
        safe_tv::emit_string_error(message, cursor.rest());
        return;
    }
    let locked = match &lv.target {
        Target::Whole => variable_state(lv.name.bytes(), false).map(|state| {
            state.flags & DI_FLAGS_LOCK != 0
                || state.lock == 1
                || variable_value(lv.name.bytes(), false)
                    .is_some_and(|value| shown_lock(&value) == 1)
        }),
        Target::Item { .. } | Target::ListItem { .. } => lv
            .slot()
            .and_then(|slot| Some(slot.lock()? == 1 || shown_lock(&slot.value()?) == 1)),
        Target::ListRange { .. } => {
            safe_tv::emit_error(c"E786: Range not allowed");
            None
        }
        Target::NewKey { key, .. } => {
            safe_tv::emit_string_error(reovim_base::errors::E_DICTKEY, key);
            None
        }
        // Bytes of a Blob have no lock of their own: -1, as for a missing variable.
        Target::BlobIndex { .. }
        | Target::BlobRange { .. }
        | Target::Environment
        | Target::Variable
        | Target::Lua => None,
    };
    if let Some(locked) = locked {
        safe_tv::set_number(ret, i64::from(locked));
    }
}

#[cfg(test)]
mod lvalue_safe_tests {
    use super::{
        blob_byte_from_number, is_compound_op, is_subscript_start, is_valid_unlet_tail,
        runs_no_script, scan_dot_key_len,
    };

    #[test]
    fn subscript_and_dot_key_helpers_match_vimscript_rules() {
        assert!(is_subscript_start(b'[', b'0'));
        assert!(is_subscript_start(b'.', b'a'));
        assert!(!is_subscript_start(b'.', b'='));
        assert!(!is_subscript_start(b'.', b'.'));
        assert!(!is_subscript_start(b' ', b'a'));

        assert_eq!(scan_dot_key_len(b"foo_123.bar"), 7);
        assert_eq!(scan_dot_key_len(b"foo-bar"), 3);
        assert_eq!(scan_dot_key_len(b".bad"), 0);
        assert_eq!(scan_dot_key_len(b""), 0);

        assert_eq!(blob_byte_from_number(0), Some(0));
        assert_eq!(blob_byte_from_number(255), Some(255));
        assert_eq!(blob_byte_from_number(-1), None);
        assert_eq!(blob_byte_from_number(256), None);

        assert!(is_valid_unlet_tail(b' '));
        assert!(is_valid_unlet_tail(b'\t'));
        assert!(is_valid_unlet_tail(b'['));
        assert!(is_valid_unlet_tail(b'.'));
        assert!(!is_valid_unlet_tail(b'='));

        assert!(!is_compound_op(None));
        assert!(!is_compound_op(Some(b'=')));
        assert!(is_compound_op(Some(b'+')));
        assert!(is_compound_op(Some(b'.')));
    }

    #[test]
    fn only_literals_and_plain_variables_run_no_script() {
        for quiet in [
            "0]", " -1 ]", "i + 1]", "g:n]", "a:b]", "1:]", "'k']", "\"k\" ]", "'a]b']", "x.y]",
        ] {
            assert!(runs_no_script(quiet.as_bytes()), "{quiet}");
        }
        for call in [
            "F()]",
            "x->F()]",
            "0:F()]",
            "'a'.F()]",
            "'a''b']",
            "\"\\<C-R>\"]",
            "'a]' .. F()]",
            "g:l[F()]]",
            "$\"{F()}\"]",
            "auto#load]",
            "@+]",
            "{-> 1}()]",
            "'open",
            "0",
            "",
        ] {
            assert!(!runs_no_script(call.as_bytes()), "{call}");
        }
    }
}
