//! What an assignment, `:unlet`, `:lockvar`, `:redir =>` or `:function` names: a variable, or a
//! place inside its value.
use super::*;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;
use std::ffi::CString;

pub type LValueHost = u8;

const GLV_QUIET: i32 = 2;
const GLV_NO_AUTOLOAD: i32 = 4;
const GLV_READ_ONLY: i32 = 16;
/// Item flag of a variable under `:lockvar`.
const DI_FLAGS_LOCK: u8 = 8;

/// Where an lvalue points. The containers and items belong to the evaluator; they are those that
/// [`get_lval`] found, and stay valid until a script removes them.
pub(super) enum Target {
    /// The variable itself.
    Whole,
    /// `$NAME`, which only `:unlet` and `:lockvar` take here.
    Environment,
    /// `v:lua`, followed by the name of a Lua function.
    Lua(*mut Value),
    /// An item that a Dictionary has.
    Item {
        dict: *mut Dict,
        item: *mut DictItem,
    },
    /// An item that a Dictionary does not have yet.
    NewKey {
        dict: *mut Dict,
        key: CString,
    },
    ListItem {
        list: *mut List,
        item: *mut ListItem,
    },
    /// `item` is the one at `first`; `last` is `None` for `[first:]`.
    ListRange {
        list: *mut List,
        item: *mut ListItem,
        first: i32,
        last: Option<i32>,
    },
    BlobIndex {
        blob: *mut Blob,
        index: i32,
    },
    /// `last` is `None` for `[first:]`.
    BlobRange {
        blob: *mut Blob,
        first: i32,
        last: Option<i32>,
    },
}

/// A resolved lvalue. A [`Name::Source`] covers the subscripts too, as messages quote it.
pub(super) struct LValue<'a> {
    pub(super) name: Name<'a>,
    pub(super) target: Target,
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
    Key { text: &'a CStr, len: usize },
    /// `[first]`, `[first:]` or `[first:last]`; without `first` it counts from 0.
    Index {
        first: Option<OwnedValue>,
        end: RangeEnd,
    },
}

enum RangeEnd {
    /// Not a range.
    None,
    Open,
    At(OwnedValue),
}

/// RAII wrapper around an owned `Value` that clears its payload on drop.
pub(super) struct OwnedValue(Value);

impl OwnedValue {
    #[inline]
    pub(super) const fn empty() -> Self {
        Self(userfunc::empty_value())
    }

    #[inline]
    pub(super) fn as_ref(&self) -> &Value {
        &self.0
    }

    #[inline]
    pub(super) fn as_mut(&mut self) -> &mut Value {
        &mut self.0
    }

    #[inline]
    pub(super) fn as_ptr(&self) -> *const Value {
        &self.0
    }

    #[inline]
    pub(super) fn as_mut_ptr(&mut self) -> *mut Value {
        &mut self.0
    }

    #[inline]
    pub(super) fn reset(&mut self) {
        *self = Self::empty();
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        reovim_features::safe_facade::TypvalMut::from_mut(&mut self.0).clear();
    }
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

/// Returns `true` when `tv` (or its List/Dict container, excluding Blob) has `lock == 1`.
#[inline]
fn is_value_locked(tv: &Value) -> bool {
    tv.lock == 1
        || match tv.kind {
            LIST => safe_tv::list_lock_val(tv) == 1,
            DICT => safe_tv::dict_lock_val(tv) == 1,
            _ => false,
        }
}

/// Reports an error unless the caller asked for silence.
#[inline]
fn invalid(quiet: bool, report: impl FnOnce()) -> LvalueError {
    if !quiet {
        report();
    }
    LvalueError::Invalid
}

/// Reads one `expr` of a subscript, which has to be usable as a String.
fn read_index(cursor: &mut Cursor<'_>) -> Result<OwnedValue, LvalueError> {
    let mut value = OwnedValue::empty();
    // Every index has its own context: a failing `&&` must not switch evaluation off for the next.
    let mut context = EvalArg::parsing();
    context.flags = 1;
    if eval1(
        &EvaluatorFrame::new(),
        cursor,
        value.as_mut(),
        Some(&mut context),
    ) && safe_tv::check_str(value.as_ref())
    {
        Ok(value)
    } else {
        Err(LvalueError::Invalid)
    }
}

/// Reads the subscript at the cursor, of a container of type `kind`.
fn read_subscript<'a>(
    cursor: &mut Cursor<'a>,
    kind: i32,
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
        let first = read_index(cursor)?;
        cursor.skip_white();
        Some(first)
    };
    let end = if cursor.peek() == b':' {
        if kind == DICT {
            return Err(invalid(quiet, || {
                safe_tv::emit_error(c"E719: Cannot slice a Dictionary");
            }));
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
            RangeEnd::At(read_index(cursor)?)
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

const RANGE_VALUE: &CStr = c"E709: [:] requires a List or Blob value";

/// Whether `[:]` can be assigned `value`: a List or Blob that is not null.
fn is_range_source(value: &Value) -> bool {
    value.as_list().is_some() || safe_tv::with_blob_mut(value, |_| ()).is_some()
}

fn index_number(value: Option<&OwnedValue>) -> i32 {
    value.map_or(0, |value| safe_tv::number_or_zero(value.as_ref()) as i32)
}

/// The place `subscript` has in the Dictionary `container`; `start` is where the lvalue starts.
fn dict_target(
    container: &mut Value,
    subscript: &Subscript<'_>,
    cursor: &Cursor<'_>,
    start: Cursor<'_>,
    purpose: Purpose<'_>,
    flags: i32,
) -> Result<Target, LvalueError> {
    let quiet = flags & GLV_QUIET != 0;
    let mut buffer = [0u8; 65];
    // The text of a `.key` goes on after the key, and so does the message about it.
    let (text, key) = match subscript {
        Subscript::Key { text, len } => (*text, &text.to_bytes()[..*len]),
        Subscript::Index { first, .. } => {
            let text = first
                .as_ref()
                .and_then(|first| safe_tv::get_string_buf(first.as_ref(), &mut buffer))
                .unwrap_or(c"");
            (text, text.to_bytes())
        }
    };
    if container.as_dict().is_none() {
        let _ = container.alloc_dict();
    }
    let Some(dict) = container.as_dict() else {
        return Err(LvalueError::Invalid);
    };
    let dict_ptr = ptr::from_ref(dict).cast_mut();
    let item = dict.find_item(key);
    if let Purpose::Assign(value) = purpose
        && dict.scope != 0
    {
        let name = CString::new(key).unwrap_or_default();
        let function = dict.scope == 2 && matches!(value.kind, FUNC | PARTIAL);
        if function && wrong_func_name(&name, item.is_none()) || !valid_varname_cstr(&name) {
            return Err(LvalueError::Invalid);
        }
    }
    let Some(item) = item else {
        if dict_ptr == retired::hosts::get_vimvar_dict()
            || ptr::eq(&dict.table, userfunc::reovim_user_get_funccal_args_ht())
        {
            safe_tv::emit_string_error(reovim_base::errors::E_ILLVAR, start.rest());
            return Err(LvalueError::Invalid);
        }
        if matches!(cursor.peek(), b'[' | b'.') || matches!(purpose, Purpose::Unlet) {
            return Err(invalid(quiet, || {
                safe_tv::emit_string_error(reovim_base::errors::E_DICTKEY, text);
            }));
        }
        return Ok(Target::NewKey {
            dict: dict_ptr,
            key: CString::new(key).unwrap_or_default(),
        });
    };
    if matches!(subscript, Subscript::Index { .. })
        && !matches!(purpose, Purpose::Assign(_))
        && parser::is_lua_callable(&item.value)
    {
        safe_tv::emit_string_error(reovim_base::errors::E_ILLVAR, c"v:['lua']");
        return Err(LvalueError::Invalid);
    }
    let name = cursor.since(start);
    if flags & GLV_READ_ONLY == 0 {
        let item_flags = i32::from(item.flags);
        if let Some(message) = read_only_error(item_flags).or_else(|| locked_error(item_flags)) {
            variable_error(message, VarErrName::Bytes(name));
            return Err(LvalueError::Invalid);
        }
    }
    Ok(Target::Item {
        dict: dict_ptr,
        item: ptr::from_ref(item).cast_mut(),
    })
}

fn blob_target(
    container: &Value,
    first: i32,
    end: &RangeEnd,
    quiet: bool,
) -> Result<Target, LvalueError> {
    let out_of_range = |index: i32| {
        invalid(quiet, || {
            safe_tv::emit_number_error(c"E979: Blob index out of range: %lld", i64::from(index));
        })
    };
    let blob = safe_tv::with_blob_mut(container, |blob| (blob.len(), ptr::from_mut(blob)));
    let Some((len, blob)) = blob else {
        return Err(out_of_range(first));
    };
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
    container: &Value,
    mut first: i32,
    end: &RangeEnd,
    quiet: bool,
) -> Result<Target, LvalueError> {
    let list = TypvalRef::from_ref(container)
        .as_list_ptr()
        .unwrap_or(ptr::null_mut());
    // SAFETY: the List of a live value, or null; the checks only read it and correct the indexes.
    unsafe {
        let item = crate::value::reovim_tv_list_check_range_index_one(list, &mut first, quiet);
        if item.is_null() {
            return Err(LvalueError::Invalid);
        }
        let last = match end {
            RangeEnd::None => return Ok(Target::ListItem { list, item }),
            RangeEnd::Open => None,
            RangeEnd::At(last) => {
                let mut last = index_number(Some(last));
                if crate::value::reovim_tv_list_check_range_index_two(
                    list, &mut first, item, &mut last, quiet,
                ) == 0
                {
                    return Err(LvalueError::Invalid);
                }
                Some(last)
            }
        };
        Ok(Target::ListRange {
            list,
            item,
            first,
            last,
        })
    }
}

/// Follows the subscripts at the cursor from the value of the variable `name`.
fn resolve_subscripts(
    name: &Name<'_>,
    cursor: &mut Cursor<'_>,
    start: Cursor<'_>,
    purpose: Purpose<'_>,
    flags: i32,
) -> Result<Target, LvalueError> {
    let quiet = flags & GLV_QUIET != 0;
    let mut table = ptr::null_mut();
    let table_out = if flags & GLV_READ_ONLY != 0 {
        ptr::null_mut()
    } else {
        &raw mut table
    };
    // SAFETY: the name is readable for its length; the item found is live.
    let mut value = unsafe {
        let item = reovim_find_var(
            name.as_cstr().as_ptr().cast(),
            name.len(),
            table_out,
            flags & GLV_NO_AUTOLOAD,
        );
        if item.is_null() {
            return Err(invalid(quiet, || {
                let name = &name.as_cstr().to_bytes()[..name.len()];
                safe_tv::emit_string_error(
                    c"E121: Undefined variable: %s",
                    &CString::new(name).unwrap_or_default(),
                );
            }));
        }
        if parser::is_lua_callable(&(*item).value) {
            return Ok(Target::Lua(&raw mut (*item).value));
        }
        &raw mut (*item).value
    };
    let mut target = Target::Whole;
    while is_subscript_start(cursor.peek(), cursor.peek_at(1)) {
        // SAFETY: the value of a variable or item that was just found.
        let container = unsafe { &mut *value };
        let kind = container.kind;
        if cursor.peek() == b'.' && kind != DICT {
            return Err(invalid(quiet, || {
                safe_tv::emit_string_error(
                    c"E1203: Dot can only be used on a dictionary: %s",
                    start.rest(),
                );
            }));
        }
        // A null container becomes an empty one, even when the assignment fails later on.
        match kind {
            DICT => {}
            LIST if container.as_list().is_none() => _ = container.alloc_list(-1),
            BLOB if safe_tv::with_blob_mut(container, |_| ()).is_none() => {
                _ = container.alloc_blob()
            }
            LIST | BLOB => {}
            _ => {
                return Err(invalid(quiet, || {
                    safe_tv::emit_error(c"E689: Can only index a List, Dictionary or Blob");
                }));
            }
        }
        if matches!(target, Target::ListRange { .. }) {
            return Err(invalid(quiet, || {
                safe_tv::emit_error(c"E708: [:] must come last");
            }));
        }
        let subscript = read_subscript(cursor, kind, purpose, quiet)?;
        // SAFETY: as above; an index that removes its own container is as undefined as in C.
        let container = unsafe { &mut *value };
        target = match (container.kind, &subscript) {
            (DICT, _) => dict_target(container, &subscript, cursor, start, purpose, flags)?,
            (BLOB, Subscript::Index { first, end }) => {
                return blob_target(container, index_number(first.as_ref()), end, quiet);
            }
            (LIST, Subscript::Index { first, end }) => {
                list_target(container, index_number(first.as_ref()), end, quiet)?
            }
            // The index gave the variable another type.
            _ => return Err(LvalueError::Invalid),
        };
        value = match &target {
            Target::Item { item, .. } => item.wrapping_byte_add(offset_of!(DictItem, value)).cast(),
            Target::ListItem { item, .. } | Target::ListRange { item, .. } => {
                item.wrapping_byte_add(offset_of!(ListItem, value)).cast()
            }
            _ => return Ok(target),
        };
    }
    Ok(target)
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
    let target = if matches!(cursor.peek(), b'[' | b'.') {
        resolve_subscripts(&name, cursor, start, purpose, flags)?
    } else {
        Target::Whole
    };
    if !matches!(target, Target::Lua(_))
        && let Name::Source { len, .. } = &mut name
    {
        *len = cursor.since(start).len();
    }
    Ok(LValue { name, target })
}

/// Moves the cursor over an lvalue without looking anything up.
pub(super) fn skip_lval(cursor: &mut Cursor<'_>, name_flags: i32) {
    let end = super::find_name_end_bytes(cursor.rest().to_bytes_with_nul(), 1 | name_flags).end;
    cursor.advance(end);
}

/// Reports a locked container or value; `name` is quoted to its end.
fn is_locked(lock: i32, name: &CStr) -> bool {
    let Some(message) = crate::value::expression::classify_lock_error(lock, true) else {
        return false;
    };
    variable_error(message, VarErrName::CStr(name));
    true
}

impl LValue<'_> {
    /// Whether this is a place inside a value that has a type: not a variable, nor bytes.
    pub(super) const fn is_place(&self) -> bool {
        !matches!(
            self.target,
            Target::Whole
                | Target::Environment
                | Target::BlobIndex { .. }
                | Target::BlobRange { .. }
        )
    }

    pub(super) const fn is_range(&self) -> bool {
        matches!(self.target, Target::ListRange { .. })
    }

    /// Runs `f` on the name without the text that follows it in the source.
    pub(super) fn with_terminated_name<R>(&self, f: impl FnOnce(&CStr) -> R) -> R {
        let Name::Source { text, len } = &self.name else {
            return f(self.name.as_cstr());
        };
        let name = &text.to_bytes()[..*len];
        // Most names fit here, which saves an allocation for every `:let`.
        let mut buffer = [0u8; 64];
        if let Some(start) = buffer[..63].get_mut(..name.len()) {
            start.copy_from_slice(name);
            f(CStr::from_bytes_until_nul(&buffer).unwrap_or_default())
        } else {
            f(&CString::new(name).unwrap_or_default())
        }
    }

    /// Assigns `result`, or applies the compound operator `op` with it. Without `copy` the value
    /// is moved out of `result`.
    ///
    /// # Safety
    /// No script ran since [`get_lval`]: the containers of the target are still there.
    pub(super) unsafe fn assign(
        &self,
        result: &mut Value,
        copy: bool,
        constant: bool,
        op: Option<&CStr>,
    ) {
        let compound = op.filter(|op| is_compound_op(op.to_bytes().first().copied()));
        // Messages quote the command to its end, except for a variable or a Blob.
        let name = self.name.as_cstr();
        // SAFETY: the caller vouches for the containers.
        unsafe {
            let (dict, item) = match &self.target {
                Target::Whole | Target::Environment => {
                    self.with_terminated_name(|name| {
                        assign_variable(name, result, copy, constant, compound);
                    });
                    return;
                }
                Target::BlobIndex { blob, index } => {
                    let blob = &mut **blob;
                    self.with_terminated_name(|name| {
                        assign_blob(blob, *index, None, name, result, compound);
                    });
                    return;
                }
                Target::BlobRange { blob, first, last } => {
                    let blob = &mut **blob;
                    let last = last.unwrap_or(blob.len() - 1);
                    self.with_terminated_name(|name| {
                        assign_blob(blob, *first, Some(last), name, result, compound);
                    });
                    return;
                }
                Target::ListRange {
                    list,
                    item,
                    first,
                    last,
                } => {
                    if is_locked((**item).value.lock, name) {
                        return;
                    }
                    if constant {
                        safe_tv::emit_error(c"E996: Cannot lock a range");
                        return;
                    }
                    // get_lval lets a Blob through for any range, and :redir assigns a String
                    // without asking.
                    let Some(source) = TypvalRef::from_ref(result).as_list_ptr() else {
                        safe_tv::emit_error(RANGE_VALUE);
                        return;
                    };
                    crate::value::reovim_tv_list_assign_range(
                        *list,
                        source,
                        *first,
                        last.unwrap_or(0),
                        last.is_none(),
                        op.map_or(ptr::null(), |op| op.as_ptr().cast()),
                        name.as_ptr().cast(),
                    );
                    return;
                }
                Target::NewKey { dict, key } => {
                    if !is_locked((**dict).lock, name) {
                        add_item(&mut **dict, key, result, copy, constant, compound);
                    }
                    return;
                }
                Target::Item { dict, item } => (dict.as_mut(), &raw mut (**item).value),
                Target::ListItem { item, .. } => (None, &raw mut (**item).value),
                Target::Lua(value) => (None, *value),
            };
            if is_locked((*item).lock, name) {
                return;
            }
            if constant {
                safe_tv::emit_error(c"E996: Cannot lock a list or dict");
                return;
            }
            let watched_dict = dict.filter(|dict| parser::watched(Some(dict)));
            let mut old = OwnedValue::empty();
            if watched_dict.is_some() {
                (*item).clone_into(old.as_mut());
            }
            if let Some(op) = compound {
                (crate::value::expression::executor::entry_eexe_mod_op)(
                    item,
                    result,
                    op.as_ptr().cast(),
                );
            } else {
                (*item).clear();
                store(&mut *item, result, copy);
            }
            if let (Some(dict), Target::Item { item: entry, .. }) = (watched_dict, &self.target) {
                let key = (&raw const (**entry).key).cast();
                crate::value::expression::reovim_tv_dict_watcher_notify(
                    dict,
                    key,
                    item,
                    old.as_mut_ptr(),
                );
            }
        }
    }
}

/// Puts `result` in `slot`, which holds no value of its own.
fn store(slot: &mut Value, result: &mut Value, copy: bool) {
    if copy {
        result.clone_into(slot);
    } else {
        *slot = core::mem::replace(result, userfunc::empty_value());
        slot.lock = 0;
    }
}

fn assign_variable(
    name: &CStr,
    result: &mut Value,
    copy: bool,
    constant: bool,
    compound: Option<&CStr>,
) {
    let len = name.to_bytes().len();
    let text = name.as_ptr().cast::<u8>();
    let Some(op) = compound else {
        // SAFETY: `name` is NUL-terminated and `result` a value of the caller.
        unsafe { retired::hosts::set_var_const(text, len, result, copy, constant) };
        return;
    };
    if constant {
        safe_tv::emit_error(reovim_base::errors::E_CANNOT_MOD);
        return;
    }
    let mut item = ptr::null_mut();
    let mut value = OwnedValue::empty();
    // SAFETY: as above; `item` is null or the live variable.
    unsafe {
        if reovim_eval_variable(text, len as i32, value.as_mut_ptr(), &mut item, true, false) == 1
            && item.as_ref().is_none_or(|item| {
                !reovim_var_check_ro(i32::from(item.flags), text, crate::value::TV_CSTRING)
                    && !crate::value::expression::reovim_tv_check_lock(
                        &item.value,
                        text,
                        crate::value::TV_CSTRING,
                    )
            })
            && (crate::value::expression::executor::entry_eexe_mod_op)(
                value.as_mut_ptr(),
                result,
                op.as_ptr().cast(),
            ) == 1
        {
            super::eval_host::set_var(text, len, value.as_mut_ptr(), false);
        }
    }
}

/// Sets the byte at `first`, or the bytes from `first` to `last` when that is a range.
fn assign_blob(
    blob: &mut Blob,
    first: i32,
    last: Option<i32>,
    name: &CStr,
    result: &Value,
    compound: Option<&CStr>,
) {
    if let Some(op) = compound {
        safe_tv::emit_string_error(reovim_base::errors::E_LETWRONG, op);
        return;
    }
    if is_locked(blob.lock, name) {
        return;
    }
    if let Some(last) = last
        && result.kind == BLOB
    {
        // SAFETY: a live Blob and value; the kernel checks the range and the length.
        unsafe {
            crate::value::reovim_tv_blob_set_range(blob, first.into(), last.into(), result);
        }
        return;
    }
    let (number, failed) = safe_tv::get_number_checked(result);
    if failed {
        return;
    }
    match blob_byte_from_number(number) {
        // SAFETY: a live Blob, whose length `get_lval` checked `first` against.
        Some(byte) => unsafe { crate::value::reovim_tv_blob_set_append(blob, first, byte) },
        None => {
            safe_tv::emit_number_error(reovim_base::errors::E_INVALID_VALUE_FOR_BLOB_NR, number);
        }
    }
}

/// Adds `key` with the value `result` to `dict`.
fn add_item(
    dict: &mut Dict,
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
    let name = key.as_ptr().cast();
    let in_scope = ptr::eq(dict, super::eval_host::global_dict())
        || ptr::eq(&dict.table, userfunc::reovim_user_get_funccal_local_ht());
    // SAFETY: `key` is NUL-terminated; the item is new and goes to `dict` or is freed.
    unsafe {
        if in_scope && matches!(result.kind, FUNC | PARTIAL) && wrong_func_name(key, true) {
            return;
        }
        let item = crate::value::reovim_tv_dict_item_alloc_len(name, key.to_bytes().len());
        if crate::value::reovim_tv_dict_add(dict, item) == 0 {
            crate::allocation::xfree(item.cast());
            return;
        }
        store(&mut (*item).value, result, copy);
        if parser::watched(Some(dict)) {
            let value = &raw mut (*item).value;
            crate::value::expression::reovim_tv_dict_watcher_notify(
                dict,
                name,
                value,
                ptr::null_mut(),
            );
        }
    }
}

pub(crate) fn reovim_f_islocked(args: &mut [Value], ret: &mut Value) {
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
    // SAFETY: the variable and items are live: nothing ran since they were found.
    let locked = unsafe {
        match &lv.target {
            Target::Whole => {
                let name = lv.name.as_cstr().as_ptr().cast();
                reovim_find_var(name, lv.name.len(), ptr::null_mut(), 1)
                    .as_ref()
                    .map(|item| item.flags & DI_FLAGS_LOCK != 0 || is_value_locked(&item.value))
            }
            Target::Item { item, .. } => Some(is_value_locked(&(**item).value)),
            Target::ListItem { item, .. } => Some(is_value_locked(&(**item).value)),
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
            | Target::Lua(_) => None,
        }
    };
    if let Some(locked) = locked {
        safe_tv::set_number(ret, i64::from(locked));
    }
}

#[cfg(test)]
mod lvalue_safe_tests {
    use super::{
        OwnedValue, blob_byte_from_number, is_compound_op, is_subscript_start, is_valid_unlet_tail,
        is_value_locked, scan_dot_key_len,
    };
    use crate::value::{BLOB, DICT, LIST, ScalarSnapshot, UNKNOWN, Value};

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
    fn value_locked_and_owned_value_helpers_are_pure_safe() {
        let unlocked = Value::from_scalar(ScalarSnapshot::Number(7), 0);
        let locked = Value::from_scalar(ScalarSnapshot::Number(7), 1);
        let fixed = Value::from_scalar(ScalarSnapshot::Number(7), 2);
        let null_list = Value::from_scalar(ScalarSnapshot::NullContainer(LIST), 0);
        let null_dict = Value::from_scalar(ScalarSnapshot::NullContainer(DICT), 0);
        let null_blob_unlocked = Value::from_scalar(ScalarSnapshot::NullContainer(BLOB), 0);
        let null_blob_locked = Value::from_scalar(ScalarSnapshot::NullContainer(BLOB), 1);

        assert!(!is_value_locked(&unlocked));
        assert!(is_value_locked(&locked));
        assert!(!is_value_locked(&fixed));
        assert!(!is_value_locked(&null_list));
        assert!(!is_value_locked(&null_dict));
        assert!(!is_value_locked(&null_blob_unlocked));
        assert!(is_value_locked(&null_blob_locked));

        let mut owned = OwnedValue::empty();
        assert_eq!(owned.as_ref().kind, UNKNOWN);
        *owned.as_mut() = unlocked;
        assert_eq!(
            owned.as_ref().scalar_snapshot(),
            Some(ScalarSnapshot::Number(7))
        );
        owned.reset();
        assert_eq!(owned.as_ref().kind, UNKNOWN);
    }
}
