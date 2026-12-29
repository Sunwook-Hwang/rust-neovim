//! Vimscript values and containers borrow the host's layouts and allocation services.
use self::chain::Chained;
use self::function::FunctionName;
use self::kept::Kept;
use self::list_items::{ListItems, Values};
use self::shared::{OwnedBlob, OwnedDict, OwnedList, OwnedPartial};
use core::cell::{Cell, OnceCell, Ref, RefCell};
use core::ffi::c_void;
use core::mem::{ManuallyDrop, size_of};
use core::ptr;
pub use dict_item::DictItem;
use dict_item::OwnedItem;
use reovim_base::arena::TabpageId;
use reovim_base::c_memory::{self, CText, ValueText};
use reovim_base::hash::hash_bytes;
use reovim_base::table::Table;
use std::rc::Rc;

pub const UNKNOWN: i32 = 0;
pub const NUMBER: i32 = 1;
pub const STRING: i32 = 2;
pub const FUNC: i32 = 3;
pub const LIST: i32 = 4;
pub const DICT: i32 = 5;
pub const FLOAT: i32 = 6;
pub const BOOL: i32 = 7;
pub const SPECIAL: i32 = 8;
pub const PARTIAL: i32 = 9;
pub const BLOB: i32 = 10;

/// The third word of a [`Value`]: a number, the bits of a float, a text of C or a container. The kind of
/// the value says which, and the two change only together.
#[repr(C)]
union Word {
    bits: u64,
    /// The text of a String or the name of a Funcref, or null.
    text: *mut u8,
    list: ManuallyDrop<Option<OwnedList>>,
    dict: ManuallyDrop<Option<OwnedDict>>,
    blob: ManuallyDrop<Option<OwnedBlob>>,
    partial: ManuallyDrop<Option<OwnedPartial>>,
}

/// A C reader finds `int` in the first bytes of the word and `varnumber_T` in all of it.
const _: () = assert!(size_of::<Word>() == size_of::<i64>() && cfg!(target_endian = "little"));

impl Word {
    /// Zero, no text or no container.
    const NOTHING: Self = Self { bits: 0 };
}

/// `typval_T` of nvim.
#[repr(C)]
pub struct Value {
    tag: ValueTag,
    pub lock: i32,
    data: Word,
}

/// The first word of a [`Value`]. A reader finds the kind through `Deref`; it changes only together with
/// what the value holds.
#[repr(transparent)]
pub struct ValueTag {
    pub kind: i32,
}

impl core::ops::Deref for Value {
    type Target = ValueTag;

    #[inline(always)]
    fn deref(&self) -> &ValueTag {
        &self.tag
    }
}

/// Safe tagged snapshot of scalar and null-container `Value` payloads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScalarSnapshot {
    Unknown,
    Number(i64),
    Float(f64),
    Bool(i32),
    Special(i32),
    NullContainer(i32),
}

/// Borrowed, lifetime-tied projection of a [`Value`]'s payload.
pub enum ValueView<'a> {
    Unknown,
    Number(i64),
    Float(f64),
    Bool(i32),
    Special(i32),
    Text(Option<&'a core::ffi::CStr>),
    Func(Option<&'a core::ffi::CStr>),
    List(Option<&'a OwnedList>),
    Dict(Option<&'a OwnedDict>),
    Blob(Option<&'a OwnedBlob>),
    Partial(Option<&'a OwnedPartial>),
}

/// Owned payload moved out of a [`Value`] (which is atomically cleared with `forget_payload`).
pub enum OwnedPayload {
    None,
    Text(Option<CText>),
    /// Its drop gives the reference to the function back.
    Func(Option<FunctionName>),
    List(Option<OwnedList>),
    Dict(Option<OwnedDict>),
    Blob(Option<OwnedBlob>),
    Partial(Option<OwnedPartial>),
}

/// What `crates/lua` puts into a [`Value`] and reads from it.
#[derive(Debug, Clone, Copy)]
pub enum TypedPayload {
    Unknown,
    Number(i64),
    Float(f64),
    Bool(i32),
    Special(i32),
    Text(*mut u8),
    Func(*mut u8),
    /// A container, which only a [`ValueView`] shows.
    Other,
}

impl TypedPayload {
    /// The kind and the word that belong together.
    #[inline]
    const fn sealed(self) -> (i32, Word) {
        match self {
            Self::Unknown | Self::Other => (UNKNOWN, Word::NOTHING),
            Self::Number(number) => (
                NUMBER,
                Word {
                    bits: number as u64,
                },
            ),
            Self::Float(float) => {
                let bits = float.to_bits();
                (FLOAT, Word { bits })
            }
            Self::Bool(small) => (
                BOOL,
                Word {
                    bits: small as u32 as u64,
                },
            ),
            Self::Special(small) => (
                SPECIAL,
                Word {
                    bits: small as u32 as u64,
                },
            ),
            Self::Text(text) => (STRING, Word { text }),
            Self::Func(text) => (FUNC, Word { text }),
        }
    }
}

impl Value {
    /// Returns an initialized `VAR_UNKNOWN` value with zero lock and zero payload.
    #[inline]
    pub const fn unknown() -> Self {
        Self::from_scalar(ScalarSnapshot::Unknown, 0)
    }

    /// Constructs a `Value` from a safe `ScalarSnapshot` and lock level.
    #[inline]
    pub const fn from_scalar(snapshot: ScalarSnapshot, lock: i32) -> Self {
        let payload = match snapshot {
            ScalarSnapshot::Unknown => TypedPayload::Unknown,
            ScalarSnapshot::Number(number) => TypedPayload::Number(number),
            ScalarSnapshot::Float(float) => TypedPayload::Float(float),
            ScalarSnapshot::Bool(small) => TypedPayload::Bool(small),
            ScalarSnapshot::Special(small) => TypedPayload::Special(small),
            ScalarSnapshot::NullContainer(kind) => {
                return Self::empty(kind).locked(lock);
            }
        };
        Self::with_lock(payload, lock)
    }

    /// An unlocked value that owns this payload.
    ///
    /// Only the Lua bridge may give it an address (`value_payload_owner_contract.py`): the compiler cannot
    /// say here that the value gets the only reference to it. Everyone else has [`Self::empty`] and the
    /// owners, which become a value with `From`.
    #[inline]
    pub const fn new(payload: TypedPayload) -> Self {
        Self::with_lock(payload, 0)
    }

    /// A value that owns this payload, with a lock level.
    #[inline]
    pub const fn with_lock(payload: TypedPayload, lock: i32) -> Self {
        let (kind, data) = payload.sealed();
        let tag = ValueTag { kind };
        Self { tag, lock, data }
    }

    /// A value of this kind that holds nothing: zero, or no text or container.
    #[inline]
    pub const fn empty(kind: i32) -> Self {
        Self::sealed(kind, Word::NOTHING)
    }

    #[inline(always)]
    const fn sealed(kind: i32, data: Word) -> Self {
        let tag = ValueTag { kind };
        Self { tag, lock: 0, data }
    }

    /// A Number that is not locked.
    #[inline]
    pub const fn number(number: i64) -> Self {
        Self::sealed(
            NUMBER,
            Word {
                bits: number as u64,
            },
        )
    }

    /// A Float that is not locked.
    #[inline]
    pub const fn float(float: f64) -> Self {
        let bits = float.to_bits();
        Self::sealed(FLOAT, Word { bits })
    }

    /// `v:true` or `v:false`, not locked.
    #[inline]
    pub const fn boolean(on: bool) -> Self {
        Self::sealed(BOOL, Word { bits: on as u64 })
    }

    /// `v:null`, not locked.
    #[inline]
    pub const fn null() -> Self {
        Self::empty(SPECIAL)
    }

    /// A String with a copy of `text`: an empty one without a text.
    #[inline]
    pub fn string(text: Option<&[u8]>) -> Self {
        Self::new(TypedPayload::Text(c_memory::text_or_null(text)))
    }

    /// The same value with a lock level.
    #[inline]
    #[must_use]
    pub const fn locked(mut self, lock: i32) -> Self {
        self.lock = lock;
        self
    }

    /// Takes over what `value` holds and leaves `lock` as it is. What this held before is not released:
    /// clear it first.
    #[inline]
    pub fn put(&mut self, value: Self) {
        (self.tag, self.data) = (value.tag, value.data);
    }

    /// Leaves an empty value of the same kind behind, for a payload that has a new owner or is gone.
    #[inline]
    pub const fn forget_payload(&mut self) {
        self.data = Word::NOTHING;
    }

    /// What `crates/lua` reads from a value.
    #[inline(always)]
    pub fn payload(&self) -> TypedPayload {
        let address = |text: Option<&core::ffi::CStr>| {
            text.map_or(ptr::null_mut(), |text| text.as_ptr().cast_mut().cast())
        };
        match self.view() {
            ValueView::Unknown => TypedPayload::Unknown,
            ValueView::Number(number) => TypedPayload::Number(number),
            ValueView::Float(float) => TypedPayload::Float(float),
            ValueView::Bool(small) => TypedPayload::Bool(small),
            ValueView::Special(small) => TypedPayload::Special(small),
            ValueView::Text(text) => TypedPayload::Text(address(text)),
            ValueView::Func(name) => TypedPayload::Func(address(name)),
            _ => TypedPayload::Other,
        }
    }

    /// Reads a scalar or null-container payload safely according to `self.kind`.
    #[inline]
    pub fn scalar_snapshot(&self) -> Option<ScalarSnapshot> {
        match self.view() {
            ValueView::Number(number) => Some(ScalarSnapshot::Number(number)),
            ValueView::Float(float) => Some(ScalarSnapshot::Float(float)),
            ValueView::Bool(small) => Some(ScalarSnapshot::Bool(small)),
            ValueView::Special(small) => Some(ScalarSnapshot::Special(small)),
            ValueView::Unknown => Some(ScalarSnapshot::Unknown),
            ValueView::Text(None)
            | ValueView::List(None)
            | ValueView::Dict(None)
            | ValueView::Blob(None) => Some(ScalarSnapshot::NullContainer(self.kind)),
            _ => None,
        }
    }

    /// What `%p` and `id()` show: the address of the text or container, or a scalar as a word.
    #[inline]
    pub fn identity(&self) -> usize {
        match self.view() {
            ValueView::Unknown => 0,
            ValueView::Number(number) => number as usize,
            ValueView::Float(float) => float.to_bits() as usize,
            ValueView::Bool(small) | ValueView::Special(small) => small as usize,
            ValueView::Text(text) | ValueView::Func(text) => {
                text.map_or(0, |text| text.as_ptr().addr())
            }
            ValueView::List(list) => list.map_or(0, OwnedList::address),
            ValueView::Dict(dict) => dict.map_or(0, OwnedDict::address),
            ValueView::Blob(blob) => blob.map_or(0, OwnedBlob::address),
            ValueView::Partial(partial) => partial.map_or(0, OwnedPartial::address),
        }
    }

    /// What the value holds, by its kind.
    ///
    /// Part of its callers: they ask for one kind, and the rest of the match goes away there.
    #[inline(always)]
    pub fn view(&self) -> ValueView<'_> {
        let data = &self.data;
        // SAFETY: the kind and the word are only set together, so the field that is read is the one that
        // was written. A text that is not null ends with a NUL and lives as long as its value.
        unsafe {
            let text = |text: *mut u8| {
                (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast_const().cast()))
            };
            match self.tag.kind {
                NUMBER => ValueView::Number(data.bits as i64),
                FLOAT => ValueView::Float(f64::from_bits(data.bits)),
                BOOL => ValueView::Bool(data.bits as i32),
                SPECIAL => ValueView::Special(data.bits as i32),
                STRING => ValueView::Text(text(data.text)),
                FUNC => ValueView::Func(text(data.text)),
                LIST => ValueView::List(data.list.as_ref()),
                DICT => ValueView::Dict(data.dict.as_ref()),
                BLOB => ValueView::Blob(data.blob.as_ref()),
                PARTIAL => ValueView::Partial(data.partial.as_ref()),
                _ => ValueView::Unknown,
            }
        }
    }

    /// Moves what this holds out of it. The value keeps its kind and holds nothing.
    #[inline]
    pub fn take_owned(&mut self) -> OwnedPayload {
        let data = core::mem::replace(&mut self.data, Word::NOTHING);
        // SAFETY: as in `view`; the word was moved out of the value, so it has one owner.
        unsafe {
            match self.tag.kind {
                STRING => OwnedPayload::Text(CText::from_raw(data.text)),
                FUNC => {
                    let name = CText::from_raw(data.text);
                    OwnedPayload::Func(name.map(FunctionName::from_heap))
                }
                LIST => OwnedPayload::List(ManuallyDrop::into_inner(data.list)),
                DICT => OwnedPayload::Dict(ManuallyDrop::into_inner(data.dict)),
                BLOB => OwnedPayload::Blob(ManuallyDrop::into_inner(data.blob)),
                PARTIAL => OwnedPayload::Partial(ManuallyDrop::into_inner(data.partial)),
                _ => OwnedPayload::None,
            }
        }
    }

    /// The text of a String or the name of a Funcref; `None` for a null one and for other kinds.
    #[inline]
    pub fn as_text(&self) -> Option<&core::ffi::CStr> {
        match self.view() {
            ValueView::Text(text) | ValueView::Func(text) => text,
            _ => None,
        }
    }

    /// The Partial, unless it is null or this is of another kind.
    #[inline]
    pub fn as_partial(&self) -> Option<&OwnedPartial> {
        match self.view() {
            ValueView::Partial(partial) => partial,
            _ => None,
        }
    }

    /// Takes the name out of a Funcref, which has none after that. `None` for other kinds.
    pub fn take_function_name(&mut self) -> Option<FunctionName> {
        if self.kind != FUNC {
            return None;
        }
        match self.take_owned() {
            OwnedPayload::Func(name) => name,
            _ => None,
        }
    }

    /// The number of a Number.
    #[inline]
    pub fn as_number(&self) -> Option<i64> {
        match self.view() {
            ValueView::Number(number) => Some(number),
            _ => None,
        }
    }

    /// Clears any owned payload (string/list/dict/blob/partial) in this `Value` and resets it.
    #[inline]
    pub fn clear(&mut self) {
        if !clear_scalar_ref(self) {
            control::clear::release_payload(self);
        }
    }

    /// The List, unless it is null (`v:_null_list`) or this is of another kind. A clone of it is a
    /// reference of its own.
    #[inline]
    pub fn as_list(&self) -> Option<&OwnedList> {
        match self.view() {
            ValueView::List(list) => list,
            _ => None,
        }
    }

    /// The values of the List as they are now, for a reader that may run anything: none for a null one and
    /// for other kinds.
    #[inline]
    pub fn list_values(&self) -> Rc<Values> {
        self.as_list().map_or_else(Rc::default, |list| list.read())
    }

    /// The Dictionary, unless it is null or this is of another kind. A clone of it is a reference of its
    /// own.
    #[inline]
    pub fn as_dict(&self) -> Option<&OwnedDict> {
        match self.view() {
            ValueView::Dict(dict) => dict,
            _ => None,
        }
    }

    /// Sets this `Value` to a Vimscript `Number` (leaving `lock` unchanged).
    #[inline]
    pub fn set_number(&mut self, n: i64) {
        self.put(Self::new(TypedPayload::Number(n)));
    }

    /// Sets this `Value` to an empty (null-pointer) Vimscript `String` (leaving `lock` unchanged).
    #[inline]
    pub fn set_empty_string(&mut self) {
        self.put(Self::empty(STRING));
    }

    /// Makes this the String `text`, or an empty one, and leaves `lock` as it is.
    #[inline]
    pub fn set_owned_string(&mut self, text: Option<ValueText>) {
        self.put(text.into());
    }

    /// Sets this `Value` to a freshly allocated Vimscript `String` copied from `bytes`.
    #[inline]
    pub fn set_bytes(&mut self, bytes: &[u8]) {
        self.put(Self::string(Some(bytes)));
    }

    /// Makes this a new List with room for `len` values.
    #[inline]
    pub fn alloc_list(&mut self, len: isize) -> Option<&OwnedList> {
        *self = OwnedList::with_capacity(len).into();
        self.as_list()
    }

    /// Makes this a new Dictionary. The lock stays.
    #[inline]
    pub fn alloc_dict(&mut self) -> Option<&OwnedDict> {
        self.put(OwnedDict::new().into());
        self.as_dict()
    }

    /// Converts this value to `i64` using Neovim's `tv_get_number_chk` semantics.
    pub fn get_number(&self, error: Option<&mut bool>) -> i64 {
        match self.view() {
            ValueView::Number(number) => return number,
            ValueView::Text(_) => {
                let Some(text) = self.as_text() else {
                    return 0;
                };
                let Some((_, _, value, negative, _)) =
                    reovim_base::text::str2nr_bytes(text.to_bytes(), 15, false)
                else {
                    return 0;
                };
                return if value > i64::MAX as u64 {
                    if negative { i64::MIN } else { i64::MAX }
                } else if negative {
                    -(value as i64)
                } else {
                    value as i64
                };
            }
            ValueView::Bool(small) => return i64::from(small == 1),
            ValueView::Special(_) => return 0,
            ValueView::Unknown => {
                crate::message::semsg_fmt(
                    c"E685: Internal error: %s",
                    &[crate::message::FormatArg::Str(c"tv_get_number(UNKNOWN)")],
                );
            }
            _ => {
                if let Some(msg) = number_conversion_error(self.kind) {
                    crate::message::emsg_cstr(msg);
                }
            }
        }
        match error {
            None => -1,
            Some(err) => {
                *err = true;
                0
            }
        }
    }

    /// The number, 0 after the error message for a value that has none.
    #[inline]
    pub fn number_or_zero(&self) -> i64 {
        self.get_number(Some(&mut false))
    }

    /// The number, none after the error message for a value that has none.
    #[inline]
    pub fn number_checked(&self) -> Option<i64> {
        let mut error = false;
        let number = self.get_number(Some(&mut error));
        (!error).then_some(number)
    }

    /// The number, -1 after the error message for a value that has none.
    #[inline]
    pub fn number_or_minus_one(&self) -> i64 {
        self.get_number(None)
    }

    /// The bytes of [`Self::text`], for a caller that needs the length.
    #[inline]
    pub fn str_bytes<'a>(&'a self, buffer: &'a mut NumberBuffer) -> Option<&'a [u8]> {
        self.text(buffer).map(core::ffi::CStr::to_bytes)
    }

    /// Converts this value to `f64`: 0.0 after the error message for a value that is no number.
    pub fn get_float(&self) -> f64 {
        match self.view() {
            ValueView::Number(number) => return number as f64,
            ValueView::Float(float) => return float,
            ValueView::Unknown => internal_error(c"tv_get_float(UNKNOWN)"),
            _ => {
                if let Some(error) = float_conversion_error(self.kind) {
                    crate::message::emsg_cstr(error);
                }
            }
        }
        0.0
    }

    /// Whether [`Self::text`] gives a text, without an error message.
    pub fn has_text(&self) -> bool {
        string_conversion_error(self.kind).is_none()
    }

    /// The text of this value, a number or a name like `v:true` written into `buffer`. `None` after the
    /// error message for a value that has no text.
    ///
    /// Part of its callers, so that one that needs no length does not look for the end of a String.
    #[inline(always)]
    pub fn text<'a>(&'a self, buffer: &'a mut NumberBuffer) -> Option<&'a core::ffi::CStr> {
        if let ValueView::Text(_) = self.view() {
            return Some(self.as_text().unwrap_or_default());
        }
        self.text_in(buffer)
    }

    /// [`Self::text`] of a value that is no String.
    #[inline(never)]
    fn text_in<'a>(&self, buffer: &'a mut NumberBuffer) -> Option<&'a core::ffi::CStr> {
        if let ValueView::Number(number) = self.view() {
            let length = format_i64_into(buffer, number);
            return core::ffi::CStr::from_bytes_with_nul(&buffer[..=length]).ok();
        }
        match self.view() {
            ValueView::Float(float) => {
                let float = crate::message::FormatArg::Float(float);
                crate::message::format_to_buf(buffer, c"%g", &[float]);
            }
            ValueView::Bool(small) | ValueView::Special(small) => {
                let name = bool_or_special_name(self.kind, small).unwrap_or(b"\0");
                buffer[..name.len()].copy_from_slice(name);
            }
            _ => {
                if let Some(error) = string_conversion_error(self.kind) {
                    crate::message::emsg_cstr(error);
                }
                return None;
            }
        }
        core::ffi::CStr::from_bytes_until_nul(buffer).ok()
    }

    /// `tv2bool()`: whether the value is neither zero nor empty.
    pub fn is_true(&self) -> bool {
        match self.view() {
            ValueView::Number(number) => number != 0,
            ValueView::Float(float) => float != 0.0,
            ValueView::Partial(partial) => partial.is_some(),
            ValueView::Func(_) | ValueView::Text(_) => {
                self.as_text().is_some_and(|text| !text.is_empty())
            }
            ValueView::List(list) => list.is_some_and(|list| !list.is_empty()),
            ValueView::Dict(dict) => dict.is_some_and(|dict| !dict.is_empty()),
            ValueView::Bool(small) => small == 1,
            ValueView::Special(small) => small != 0,
            ValueView::Blob(blob) => blob.is_some_and(|blob| !blob.is_empty()),
            ValueView::Unknown => false,
        }
    }

    /// Puts a copy into `to`, whose content is not released before.
    #[inline]
    pub fn clone_into(&self, to: &mut Value) {
        *to = self.duplicate();
    }

    /// A copy that is not locked: with a text of its own, or one more reference to the container or
    /// function.
    #[inline]
    pub fn duplicate(&self) -> Self {
        match self.view() {
            ValueView::Number(number) => Self::number(number),
            ValueView::Text(text) => Self::string(text.map(core::ffi::CStr::to_bytes)),
            ValueView::List(Some(list)) => list.clone().into(),
            ValueView::Dict(Some(dict)) => dict.clone().into(),
            _ => self.duplicate_other(),
        }
    }

    fn duplicate_other(&self) -> Self {
        match self.view() {
            ValueView::Float(float) => Self::float(float),
            ValueView::Bool(small) => Self::from_scalar(ScalarSnapshot::Bool(small), 0),
            ValueView::Special(small) => Self::from_scalar(ScalarSnapshot::Special(small), 0),
            ValueView::Func(Some(name)) => FunctionName::new(name).into(),
            ValueView::Blob(Some(blob)) => blob.clone().into(),
            ValueView::Partial(Some(partial)) => partial.clone().into(),
            ValueView::Unknown => {
                internal_error(c"tv_copy(UNKNOWN)");
                Self::unknown()
            }
            _ => Self::empty(self.kind),
        }
    }
}

impl From<OwnedList> for Value {
    /// The value has the reference from then on and gives it back when it is cleared.
    #[inline]
    fn from(list: OwnedList) -> Self {
        let list = ManuallyDrop::new(Some(list));
        Self::sealed(LIST, Word { list })
    }
}

impl From<OwnedDict> for Value {
    /// As a List.
    #[inline]
    fn from(dict: OwnedDict) -> Self {
        let dict = ManuallyDrop::new(Some(dict));
        Self::sealed(DICT, Word { dict })
    }
}

impl From<OwnedBlob> for Value {
    /// As a List.
    #[inline]
    fn from(blob: OwnedBlob) -> Self {
        let blob = ManuallyDrop::new(Some(blob));
        Self::sealed(BLOB, Word { blob })
    }
}

impl From<OwnedPartial> for Value {
    /// As a List.
    #[inline]
    fn from(partial: OwnedPartial) -> Self {
        let partial = ManuallyDrop::new(Some(partial));
        Self::sealed(PARTIAL, Word { partial })
    }
}

impl From<Option<ValueText>> for Value {
    /// A String that takes the memory over.
    #[inline]
    fn from(text: Option<ValueText>) -> Self {
        Self::new(TypedPayload::Text(
            text.map_or(ptr::null_mut(), CText::into_raw),
        ))
    }
}

impl From<&core::ffi::CStr> for Value {
    /// A String with a copy of `text`.
    #[inline]
    fn from(text: &core::ffi::CStr) -> Self {
        Self::string(Some(text.to_bytes()))
    }
}

impl From<i64> for Value {
    #[inline]
    fn from(number: i64) -> Self {
        Self::new(TypedPayload::Number(number))
    }
}

impl Default for Value {
    #[inline]
    fn default() -> Self {
        Self::unknown()
    }
}

/// A value that is cleared when this is dropped.
pub struct OwnedValue(pub Value);

impl core::ops::Deref for OwnedValue {
    type Target = Value;

    #[inline(always)]
    fn deref(&self) -> &Value {
        &self.0
    }
}

impl core::ops::DerefMut for OwnedValue {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut Value {
        &mut self.0
    }
}

impl OwnedValue {
    /// The value, which somebody else clears.
    #[inline]
    pub fn into_inner(mut self) -> Value {
        core::mem::take(&mut self.0)
    }
}

impl Default for OwnedValue {
    #[inline]
    fn default() -> Self {
        Self(Value::unknown())
    }
}

impl Drop for OwnedValue {
    #[inline]
    fn drop(&mut self) {
        self.0.clear();
    }
}

/// Borrowed read-only view of a live Vimscript `Value`.
#[derive(Clone, Copy)]
pub struct ValueRef<'a>(&'a Value);

impl<'a> ValueRef<'a> {
    /// Wraps a borrowed `Value` without `unsafe`.
    #[inline]
    pub const fn from_value(value: &'a Value) -> Self {
        Self(value)
    }

    /// Returns the raw pointer for legacy interop.
    #[inline]
    pub const fn as_ptr(self) -> *mut Value {
        (self.0 as *const Value).cast_mut()
    }

    #[inline]
    pub const fn value(self) -> &'a Value {
        self.0
    }

    /// Returns the raw Vimscript type tag (`UNKNOWN`, `NUMBER`, `STRING`, ...).
    #[inline]
    pub const fn kind(self) -> i32 {
        self.0.tag.kind
    }

    /// Returns `true` when this argument slot is the `VAR_UNKNOWN` sentinel.
    #[inline]
    pub const fn is_unknown(self) -> bool {
        self.0.tag.kind == UNKNOWN
    }

    /// Reads a scalar or null-container snapshot safely.
    #[inline]
    pub fn scalar_snapshot(self) -> Option<ScalarSnapshot> {
        self.0.scalar_snapshot()
    }

    /// See [`Value::as_dict`].
    #[inline]
    pub fn as_dict(self) -> Option<&'a OwnedDict> {
        self.0.as_dict()
    }

    /// A copy of the value that owns its text or holds a reference of its own.
    #[inline]
    pub fn duplicate(self) -> Value {
        self.0.duplicate()
    }

    /// Borrowed list for a non-null `List` value (`None` for other kinds and a NULL list).
    #[inline]
    pub fn as_list(self) -> Option<&'a OwnedList> {
        self.0.as_list()
    }

    /// See [`Value::number_or_zero`].
    #[inline]
    pub fn number_or_zero(self) -> i64 {
        self.0.number_or_zero()
    }

    /// See [`Value::number_checked`].
    #[inline]
    pub fn number_checked(self) -> Option<i64> {
        self.0.number_checked()
    }

    /// See [`Value::number_or_minus_one`].
    #[inline]
    pub fn number_or_minus_one(self) -> i64 {
        self.0.number_or_minus_one()
    }

    /// See [`Value::str_bytes`].
    #[inline]
    pub fn str_bytes<'b>(self, numbuf: &'b mut NumberBuffer) -> Option<&'b [u8]>
    where
        'a: 'b,
    {
        self.0.str_bytes(numbuf)
    }
}

/// Borrowed slice of Vimscript builtin arguments (`argvars`), stopped at the first `UNKNOWN` sentinel.
#[derive(Clone, Copy)]
pub struct EvalArgs<'a> {
    args: &'a [Value],
}

impl<'a> EvalArgs<'a> {
    /// The arguments of a call: all of `args`.
    #[inline]
    pub const fn new(args: &'a [Value]) -> Self {
        Self { args }
    }

    /// Creates `EvalArgs` from a safe Rust slice of `Value`s, truncating at the first `UNKNOWN`.
    #[inline]
    pub fn from_slice(values: &'a [Value]) -> Self {
        let len = values
            .iter()
            .position(|v| v.kind == UNKNOWN)
            .unwrap_or(values.len());
        Self {
            args: &values[..len],
        }
    }

    /// Number of present arguments before the `UNKNOWN` sentinel.
    #[inline]
    pub const fn len(self) -> usize {
        self.args.len()
    }

    /// Returns `true` when no arguments were passed.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.args.is_empty()
    }

    /// Returns the `idx`-th argument if present.
    #[inline]
    pub fn get(self, idx: usize) -> Option<ValueRef<'a>> {
        self.args.get(idx).map(ValueRef)
    }

    /// Whether argument `idx` has type `ty`; a mismatch is reported to the user.
    #[inline]
    pub fn check(self, idx: usize, ty: arg_check::ArgType) -> bool {
        ty.check_slot(self.args, idx)
    }

    /// Returns the `idx`-th argument converted via [`ValueRef::number_or_zero`], or `0` if absent.
    #[inline]
    pub fn number_or_zero(self, idx: usize) -> i64 {
        self.get(idx).map_or(0, ValueRef::number_or_zero)
    }

    /// Returns the raw `argvars` pointer for legacy interop when non-empty.
    #[inline]
    pub fn as_ptr(self) -> *mut Value {
        self.args.as_ptr().cast_mut()
    }

    /// The Vimscript `Dict` in argument `idx`, or `None`: with the type error of
    /// `tv_check_for_dict_arg()` for another type, silently for a null `Dict`.
    #[inline]
    pub fn dict(self, idx: usize) -> Option<&'a OwnedDict> {
        let slot = self.args.get(idx)?;
        if slot.kind == DICT {
            return slot.as_dict();
        }
        self.check_dict(idx)
    }

    /// Validates that argument `idx` is a non-null Vimscript `Dict` (emitting the standard
    /// Neovim type error if not) and returns it when valid.
    #[inline]
    pub fn check_dict(self, idx: usize) -> Option<&'a OwnedDict> {
        let slot = self.args.get(idx)?;
        if !arg_check::ArgType::NonNullDict.check(slot, idx) {
            return None;
        }
        slot.as_dict()
    }

    /// Returns the `idx`-th argument converted via [`ValueRef::number_or_minus_one`], or `0` if absent.
    #[inline]
    pub fn number_or_minus_one(self, idx: usize) -> i64 {
        self.get(idx).map_or(0, ValueRef::number_or_minus_one)
    }
}

/// A live editor object that owns a scope: `b:`, `w:` or `t:`.
pub trait LiveVarsOwner {
    /// The dictionary of the scope, none when the object is freed.
    fn variables(self) -> Option<OwnedDict>;
}

impl LiveVarsOwner for reovim_base::typed_refs::LiveBuffer<'_> {
    #[inline]
    fn variables(self) -> Option<OwnedDict> {
        window::scope_vars::of_buffer(self)
    }
}

impl LiveVarsOwner for reovim_base::typed_refs::LiveWindow<'_> {
    #[inline]
    fn variables(self) -> Option<OwnedDict> {
        window::scope_vars::of_window(self)
    }
}

impl LiveVarsOwner for TabpageId {
    #[inline]
    fn variables(self) -> Option<OwnedDict> {
        window::scope_vars::of_tab(self)
    }
}

/// Borrowed mutable view of a Vimscript builtin return slot (`rettv`).
pub struct ValueMut<'a>(&'a mut Value);

impl<'a> ValueMut<'a> {
    /// Wraps a borrowed mutable `Value` without `unsafe`.
    #[inline]
    pub fn from_value(value: &'a mut Value) -> Self {
        Self(value)
    }

    /// Returns the raw `*mut Value` pointer for legacy interop.
    #[inline]
    pub fn as_ptr(&mut self) -> *mut Value {
        self.0 as *mut Value
    }

    /// Sets the return value to a Vimscript `Number`.
    #[inline]
    pub fn set_number(&mut self, n: i64) {
        self.0.set_number(n);
    }

    /// Sets the return value to an empty (null-pointer) Vimscript `String`.
    #[inline]
    pub fn set_empty_string(&mut self) {
        self.0.set_empty_string();
    }

    /// Makes the return value the String `text`, or an empty one.
    #[inline]
    pub fn set_owned_string(&mut self, text: Option<ValueText>) {
        self.0.set_owned_string(text);
    }

    /// Sets the return value to a freshly allocated Vimscript `String` copied from `bytes`.
    #[inline]
    pub fn set_bytes(&mut self, bytes: &[u8]) {
        self.0.set_bytes(bytes);
    }

    /// Allocates a Vimscript `List` into this return slot and returns a mutable handle.
    #[inline]
    pub fn alloc_list(&mut self, len: isize) -> Option<&OwnedList> {
        self.0.alloc_list(len)
    }

    /// Allocates a Vimscript `Dict` into this return slot and returns a mutable handle.
    #[inline]
    pub fn alloc_dict(&mut self) -> Option<&OwnedDict> {
        self.0.alloc_dict()
    }
}
/// The Lua table that a container was made from, for `crates/lua`.
pub struct LuaTable {
    /// Its reference, or [`typval_retired::LUA_NOREF`].
    pub lua_ref: i32,
}

/// A reference to a Lua table that is set at most once.
#[derive(Default)]
struct LuaTableCell(OnceCell<LuaTable>);

impl LuaTableCell {
    #[inline]
    fn get(&self) -> &LuaTable {
        const NONE: &LuaTable = &LuaTable {
            lua_ref: typval_retired::LUA_NOREF,
        };
        self.0.get().unwrap_or(NONE)
    }
}

impl Drop for LuaTableCell {
    #[inline]
    fn drop(&mut self) {
        if let Some(table) = self.0.get() {
            typval_retired::clear_lua(table.lua_ref);
        }
    }
}

pub struct List {
    pub items: ListItems,
    /// Which copy is its own, while `copy_id` is the one of a copy under way.
    copy_at: Cell<usize>,
    slot: chain::Slot,
    pub copy_id: Cell<i32>,
    pub lock: Cell<i32>,
    table: LuaTableCell,
}

/// The items of a dictionary, by their names.
#[derive(Default)]
pub struct DictItems(Table<OwnedItem>);

pub struct Dict {
    items: Kept<DictItems>,
    pub lock: Cell<i32>,
    /// `VAR_NO_SCOPE`, `VAR_SCOPE` or `VAR_DEF_SCOPE` of nvim.
    pub scope: Cell<i32>,
    pub copy_id: Cell<i32>,
    /// Which copy is its own, while `copy_id` is the one of a copy under way.
    copy_at: Cell<usize>,
    slot: chain::Slot,
    watchers: RefCell<dict_watch::Watchers>,
    table: LuaTableCell,
}

/// `lua_ref` of the table that a container was made from.
impl core::ops::Deref for List {
    type Target = LuaTable;

    #[inline]
    fn deref(&self) -> &LuaTable {
        self.table.get()
    }
}

impl core::ops::Deref for Dict {
    type Target = LuaTable;

    #[inline]
    fn deref(&self) -> &LuaTable {
        self.table.get()
    }
}

impl List {
    /// Notes the Lua table that this list stands for, whose reference it gives back at its end. A list
    /// that has one keeps that.
    pub(crate) fn set_lua_table(&self, lua_ref: i32) {
        let _ = self.table.0.set(LuaTable { lua_ref });
    }

    /// The values for a short look: see [`kept::Kept::look`].
    #[inline(always)]
    pub fn look(&self) -> Ref<'_, Values> {
        self.items.look()
    }

    /// The values as they are now, whatever becomes of the list: see [`kept::Kept::read`].
    #[inline]
    pub fn read(&self) -> Rc<Values> {
        self.items.read()
    }

    /// The number of values.
    #[inline]
    pub fn len(&self) -> i32 {
        self.items.len() as i32
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// A copy of the value at `index`, where a negative index counts from the end.
    #[inline]
    pub fn find(&self, index: i32) -> Option<OwnedValue> {
        let copy = |value: &Value| OwnedValue(value.duplicate());
        self.look().find(index).map(copy)
    }

    /// Where a range of values starts. A start before the first value means the first one. The
    /// error is the index to name in E684.
    pub fn range_start(&self, index: i32) -> Result<usize, i32> {
        match self.items.position(index.into()) {
            Some(at) => Ok(at),
            None if index < 0 => self.items.position(0).ok_or(0),
            None => Err(index),
        }
    }

    /// The last index of a range that starts at `start`. It may lie behind the end of the list.
    /// The error is the index to name in E684.
    pub fn range_end(&self, start: usize, index: i32) -> Result<usize, i32> {
        let end = if index < 0 {
            self.items.position(index.into()).ok_or(index)?
        } else {
            index as usize
        };
        if end < start {
            return Err(end as i32);
        }
        Ok(end)
    }

    /// Moves `value` to the end of this list.
    #[inline]
    pub fn append_owned(&self, value: Value) {
        self.items.push(value);
    }

    /// Clones `value` and appends it to this list.
    #[inline]
    pub fn append_clone(&self, value: &Value) {
        self.append_owned(value.duplicate());
    }

    /// Appends the String `text`, or an empty one.
    #[inline]
    pub fn append_owned_text(&self, text: Option<ValueText>) {
        self.append_owned(text.into());
    }

    /// Appends an `i64` number to this list.
    #[inline]
    pub fn append_number(&self, number: i64) {
        self.append_owned(Value::new(TypedPayload::Number(number)));
    }

    /// Appends a copied byte string to this list.
    #[inline]
    pub fn append_bytes(&self, bytes: &[u8]) {
        self.append_owned(Value::string(Some(bytes)));
    }

    /// Appends a copy of `text`: an empty string without one.
    #[inline]
    pub fn append_text(&self, text: Option<&core::ffi::CStr>) {
        self.append_owned(Value::string(text.map(core::ffi::CStr::to_bytes)));
    }

    /// Appends a list to this one.
    #[inline]
    pub fn append_list(&self, inner: OwnedList) {
        self.append_owned(inner.into());
    }

    /// Appends a new list with room for `len` values, and gives it.
    #[inline]
    pub fn append_new_list(&self, len: isize) -> OwnedList {
        let inner = OwnedList::with_capacity(len);
        self.append_list(inner.clone());
        inner
    }

    /// Appends a dictionary to this list.
    #[inline]
    pub fn append_dict(&self, dict: OwnedDict) {
        self.append_owned(dict.into());
    }
}

impl Dict {
    /// A dictionary for a scope of the kind `scope` that is there for good. The garbage collector does
    /// not visit it.
    pub fn permanent_scope(scope: i32) -> OwnedDict {
        let dict = <Self as Chained>::empty();
        dict.scope.set(scope);
        OwnedDict::of(dict)
    }

    /// See [`List::set_lua_table`].
    pub(crate) fn set_lua_table(&self, lua_ref: i32) {
        let _ = self.table.0.set(LuaTable { lua_ref });
    }

    /// Makes this the dictionary of a scope of the kind `scope`.
    #[inline]
    pub fn begin_scope(&self, scope: i32) {
        self.lock.set(0);
        self.scope.set(scope);
        self.watchers.take();
    }

    /// Takes all items out, one after the other, and releases their values. A walk that is under way
    /// notices it.
    pub fn clear_variables(&self) {
        let mut at = 0;
        loop {
            let item = self.change().table_mut().drain_next(&mut at);
            let Some(item) = item else {
                return;
            };
            item.into_value().clear();
        }
    }

    /// Moves `value` under `key`, with the reference that a list or dictionary value holds. Returns
    /// whether the key was free; if not, `value` is released, after the error message.
    ///
    /// The inserters by name are always inlined, down to [`hash_bytes`]: see [`Self::find_item`].
    #[inline(always)]
    pub fn insert(&self, key: &[u8], value: Value) -> bool {
        self.insert_named(key, hash_bytes(key), value)
    }

    /// Adds a numeric entry (`key -> n`) to this dictionary.
    #[inline(always)]
    pub fn add_number(&self, key: &[u8], number: i64) -> bool {
        self.insert(key, Value::new(TypedPayload::Number(number)))
    }

    /// Adds a float entry (`key -> float`) to this dictionary.
    #[inline(always)]
    pub fn add_float(&self, key: &[u8], float: f64) -> bool {
        self.insert(key, Value::new(TypedPayload::Float(float)))
    }

    /// Adds `v:true` or `v:false` under `key`.
    #[inline(always)]
    pub fn add_bool(&self, key: &[u8], on: bool) -> bool {
        self.insert(key, Value::new(TypedPayload::Bool(i32::from(on))))
    }

    /// Adds a copy of `text` under `key`: an empty string without one.
    #[inline(always)]
    pub fn add_text(&self, key: &[u8], text: Option<&core::ffi::CStr>) -> bool {
        self.insert(key, Value::string(text.map(core::ffi::CStr::to_bytes)))
    }

    /// Adds a copy of `bytes` up to the first NUL under `key`.
    #[inline(always)]
    pub fn add_bytes(&self, key: &[u8], bytes: &[u8]) -> bool {
        self.insert(key, Value::string(Some(bytes)))
    }

    /// Adds a copy of `value` under `key`; a list or dictionary counts one more reference.
    #[inline(always)]
    pub fn add_copy(&self, key: &[u8], value: &Value) -> bool {
        self.insert(key, value.duplicate())
    }

    /// Adds the String `text`, or an empty one, under `key`.
    #[inline(always)]
    pub fn add_owned_text(&self, key: &[u8], text: Option<ValueText>) -> bool {
        self.insert(key, text.into())
    }

    /// Adds a list entry (`key -> list`) to this dictionary, which counts a reference to it.
    #[inline(always)]
    pub fn add_list(&self, key: &[u8], list: OwnedList) -> bool {
        self.insert(key, list.into())
    }

    /// Adds the variables of a live buffer, window or tab page under `key`.
    #[inline]
    pub fn add_vars(&self, key: &[u8], owner: impl LiveVarsOwner) -> bool {
        owner
            .variables()
            .is_some_and(|vars| self.insert(key, vars.into()))
    }

    /// Adds a new list under `key` that has room for `len` values, after `fill` has filled it.
    #[inline]
    pub fn add_new_list(&self, key: &[u8], len: isize, fill: impl FnOnce(&OwnedList)) -> bool {
        let list = OwnedList::with_capacity(len);
        fill(&list);
        self.add_list(key, list)
    }

    /// Adds a dictionary entry (`key -> dict`) to this dictionary, which counts a reference to it.
    #[inline(always)]
    pub fn add_dict(&self, key: &[u8], dict: OwnedDict) -> bool {
        self.insert(key, dict.into())
    }
}

impl OwnedDict {
    /// The callback under `key`, with a reference of its own: no callback without such a key, `None`
    /// after the error message for a value that is no function. A function that takes the dictionary
    /// as `self` counts a reference on it.
    pub fn callback(&self, key: &[u8]) -> Option<Callback> {
        let Some(mut value) = self.find_value(key) else {
            return Some(Callback::None);
        };
        if !matches!(value.kind, FUNC | PARTIAL | STRING) {
            crate::message::emsg_cstr(c"E6000: Argument is not a function or function name");
            return None;
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_p_set_selfdict(&mut value, self);
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(&value)
    }
}

pub mod host {
    pub use super::typval_retired::host_fns::*;
}

// Separate Rust kernels let adjacent operations inline without crossing an ABI boundary.

/// Room for the text of a value that is a number.
pub type NumberBuffer = [u8; 65];

fn internal_error(place: &core::ffi::CStr) {
    let place = crate::message::FormatArg::Str(place);
    crate::message::semsg_fmt(c"E685: Internal error: %s", &[place]);
}

/// The name of the entry that `key`, a text with a length, finds in a dictionary: in nvim one of NULs
/// only has the hash of the empty name and is equal to it.
#[inline]
pub fn name_found_by(key: &[u8]) -> &[u8] {
    if key.first() == Some(&0) && key.iter().all(|&byte| byte == 0) {
        b""
    } else {
        key
    }
}

#[inline]
pub fn duplicate_bytes(bytes: &[u8]) -> *mut u8 {
    c_memory::text(bytes)
}

fn clear_scalar_ref(tv: &mut Value) -> bool {
    match tv.scalar_snapshot() {
        Some(ScalarSnapshot::Unknown) => return true,
        Some(_) => tv.forget_payload(),
        None => return false,
    }
    tv.lock = 0;
    true
}

impl Chained for List {
    #[inline]
    fn empty() -> Self {
        Self {
            items: ListItems::default(),
            copy_at: Cell::new(0),
            slot: chain::Slot::NONE,
            copy_id: Cell::new(0),
            lock: Cell::new(0),
            table: LuaTableCell::default(),
        }
    }

    fn release_items(&self) {
        self.items.release();
    }

    #[inline]
    fn slot(&self) -> &chain::Slot {
        &self.slot
    }

    #[inline]
    fn chain() -> &'static std::thread::LocalKey<chain::Registry<Self>> {
        &chain::LISTS
    }
}

/// The values go with [`Values`], then the reference to the Lua table.
impl Drop for List {
    #[inline]
    fn drop(&mut self) {
        chain::leave(self);
    }
}

/// Pure Safe Rust diagnostic message for converting a non-numeric `Value` kind to Number.
#[inline]
fn number_conversion_error(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        UNKNOWN => Some(c"E685: using an invalid value as a Number"),
        FUNC | PARTIAL => Some(c"E703: Using a Funcref as a Number"),
        LIST => Some(c"E745: Using a List as a Number"),
        DICT => Some(c"E728: Using a Dictionary as a Number"),
        FLOAT => Some(c"E805: Using a Float as a Number"),
        BLOB => Some(c"E974: Using a Blob as a Number"),
        _ => None,
    }
}

/// Pure Safe Rust diagnostic message for converting a non-string `Value` kind to String.
#[inline]
fn string_conversion_error(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        UNKNOWN => Some(c"E908: Using an invalid value as a String"),
        FUNC | PARTIAL => Some(c"E729: Using a Funcref as a String"),
        LIST => Some(c"E730: Using a List as a String"),
        DICT => Some(c"E731: Using a Dictionary as a String"),
        BLOB => Some(c"E976: Using a Blob as a String"),
        _ => None,
    }
}

/// Pure Safe Rust diagnostic message for converting a non-numeric `Value` kind to Float.
#[inline]
pub fn float_conversion_error(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        PARTIAL | FUNC => Some(c"E891: Using a Funcref as a Float"),
        STRING => Some(c"E892: Using a String as a Float"),
        LIST => Some(c"E893: Using a List as a Float"),
        DICT => Some(c"E894: Using a Dictionary as a Float"),
        BOOL => Some(c"E362: Using a boolean value as a Float"),
        SPECIAL => Some(c"E907: Using a special value as a Float"),
        BLOB => Some(c"E975: Using a Blob as a Float"),
        _ => None,
    }
}

/// Pure Safe Rust decimal `i64` formatter into a NUL-terminated byte slice.
/// Returns the number of non-NUL bytes written (0 if `dst` is empty).
#[inline]
pub fn format_i64_into(dst: &mut [u8], number: i64) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let mut digits = [0u8; 21];
    let mut n = number.unsigned_abs();
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if number < 0 {
        i -= 1;
        digits[i] = b'-';
    }
    let text = &digits[i..];
    let len = text.len().min(dst.len() - 1);
    dst[..len].copy_from_slice(&text[..len]);
    dst[len] = 0;
    len
}

/// Pure Safe Rust name lookup for Vimscript `BOOL` (`v:false`/`v:true`) and `SPECIAL` (`v:null`),
/// returning the NUL-terminated static byte slice.
#[inline]
pub fn bool_or_special_name(kind: i32, val: i32) -> Option<&'static [u8]> {
    match (kind, val) {
        (BOOL, 0) => Some(b"v:false\0"),
        (BOOL, 1) => Some(b"v:true\0"),
        (SPECIAL, 0) => Some(b"v:null\0"),
        _ => None,
    }
}

impl Chained for Dict {
    #[inline]
    fn empty() -> Self {
        Self {
            items: Kept::new(DictItems::EMPTY),
            lock: Cell::new(0),
            scope: Cell::new(0),
            copy_id: Cell::new(0),
            copy_at: Cell::new(0),
            slot: chain::Slot::NONE,
            watchers: RefCell::default(),
            table: LuaTableCell::default(),
        }
    }

    fn release_items(&self) {
        self.clear_variables();
        drop(self.watchers.take());
    }

    #[inline]
    fn slot(&self) -> &chain::Slot {
        &self.slot
    }

    #[inline]
    fn chain() -> &'static std::thread::LocalKey<chain::Registry<Self>> {
        &chain::DICTS
    }
}

/// The items go with [`DictItems`], then the watchers and the reference to the Lua table.
impl Drop for Dict {
    #[inline]
    fn drop(&mut self) {
        chain::leave(self);
    }
}

/// A function name held by a [`Callback`]. Copies share the name and its one reference on a numbered
/// function; `release` of the last copy gives both back. Dropping a copy releases nothing.
#[repr(transparent)]
#[derive(Debug)]
pub struct FuncName(ManuallyDrop<std::rc::Rc<std::ffi::CString>>);

impl FuncName {
    /// Holds `name` without taking a reference on the function.
    pub fn new(name: &core::ffi::CStr) -> Self {
        Self(ManuallyDrop::new(std::rc::Rc::new(name.to_owned())))
    }

    pub fn as_cstr(&self) -> &core::ffi::CStr {
        &self.0
    }

    /// Takes the reference on the function that `release` gives back.
    pub fn referenced(self) -> Self {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_ref(self.as_cstr());
        self
    }

    pub fn retained(&self) -> Self {
        Self(ManuallyDrop::new(std::rc::Rc::clone(&self.0)))
    }

    pub fn release(self) {
        let name = ManuallyDrop::into_inner(self.0);
        if let Some(name) = std::rc::Rc::into_inner(name) {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_unref(&name);
        }
    }
}

/// What an option, timer, autocommand, channel or watcher calls, with the reference it holds.
/// The numbers are Neovim's `CallbackType`: zeroed memory is `None`. Dropping one does not give
/// the reference back; the owner releases it (`callback_release`).
#[repr(C, i32)]
#[derive(Debug, Default)]
pub enum Callback {
    #[default]
    None = 0,
    Func(FuncName) = 1,
    Partial(ManuallyDrop<OwnedPartial>) = 2,
    Lua(i32) = crate::script::CALLBACK_LUA,
    Native(i32) = crate::script::CALLBACK_NATIVE,
}

// Buffers keep callbacks at fixed offsets.
const _: () = assert!(size_of::<Callback>() == 16 && align_of::<Callback>() == 8);

impl Callback {
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn from_script(engine: crate::script::ScriptEngine, id: i32) -> Self {
        match engine {
            crate::script::ScriptEngine::Lua => Self::Lua(id),
            crate::script::ScriptEngine::Native => Self::Native(id),
        }
    }

    /// The engine and the reference of a script callback.
    pub const fn script(&self) -> Option<(crate::script::ScriptEngine, i32)> {
        match self {
            Self::Lua(id) => Some((crate::script::ScriptEngine::Lua, *id)),
            Self::Native(id) => Some((crate::script::ScriptEngine::Native, *id)),
            Self::None | Self::Func(_) | Self::Partial(_) => None,
        }
    }

    /// Whether both call the same: a partial is the same only as itself.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::Func(a), Self::Func(b)) => a.as_cstr() == b.as_cstr(),
            (Self::Partial(a), Self::Partial(b)) => a.same(b),
            (Self::Lua(a), Self::Lua(b)) | (Self::Native(a), Self::Native(b)) => a == b,
            _ => false,
        }
    }

    /// Drops the reference that this holds and leaves it empty.
    pub fn release(&mut self) {
        match core::mem::take(self) {
            Self::Func(name) => name.release(),
            Self::Partial(partial) => Value::from(ManuallyDrop::into_inner(partial)).clear(),
            old => {
                if let Some((engine, id)) = old.script() {
                    crate::script::free_ref(engine, id);
                }
            }
        }
    }
}

pub mod abi_types;

pub mod arg_check;
pub mod blob;
pub use blob::{
    Blob, blob_equal, resolve_blob_index, resolve_blob_remove_end, validate_blob_index,
    validate_blob_range,
};

pub mod conditionals;
pub mod ex_command;
pub mod exception;

pub mod expr_types;

pub mod function;

pub mod mbyte;

pub mod window;

pub mod control;

pub mod kept;
pub mod list;

pub mod chain;
pub mod copy;
pub mod dict_item;
pub mod dict_items;
pub mod dict_walk;
pub mod dict_watch;
pub mod equal;
pub mod event;
pub mod execution_stack;
pub mod list_change;
pub mod list_items;
pub mod list_walk;
pub mod refusal;
pub mod shared;
/// What `crates/lua` calls the owners of containers. Everyone else has [`shared`].
pub mod owned {
    pub use crate::script::bridge_value::{OwnedDict, OwnedList};
}
pub mod script_table;
pub mod sort;
pub use reovim_base::c_sort as sorting;

pub mod typval_retired;

#[cfg(test)]
mod layout_tests {
    use super::*;
    use core::mem::{offset_of, size_of};

    #[test]
    fn value_struct_invariants() {
        assert_eq!(offset_of!(Value, tag), 0);
        assert_eq!(offset_of!(Value, data), 8);
        assert_eq!(size_of::<Value>(), 16);
        assert_eq!(offset_of!(DictItem, value), 0);
    }

    #[test]
    fn scalar_clearing_preserves_locks_and_fallback_values() {
        for lock in 0i32..3i32 {
            let mut unknown = Value::from_scalar(ScalarSnapshot::Unknown, lock);
            assert!(clear_scalar_ref(&mut unknown));
            assert_eq!(unknown.kind, UNKNOWN);
            assert_eq!(unknown.lock, lock);

            let mut num = Value::from_scalar(ScalarSnapshot::Number(42), lock);
            assert!(clear_scalar_ref(&mut num));
            assert_eq!(num.lock, 0);
            assert_eq!(num.scalar_snapshot(), Some(ScalarSnapshot::Number(0)));

            let mut flt = Value::from_scalar(ScalarSnapshot::Float(3.5), lock);
            assert!(clear_scalar_ref(&mut flt));
            assert_eq!(flt.lock, 0);
            assert_eq!(flt.scalar_snapshot(), Some(ScalarSnapshot::Float(0.0)));

            let mut bval = Value::from_scalar(ScalarSnapshot::Bool(1), lock);
            assert!(clear_scalar_ref(&mut bval));
            assert_eq!(bval.lock, 0);
            assert_eq!(bval.scalar_snapshot(), Some(ScalarSnapshot::Bool(0)));

            let mut spec = Value::from_scalar(ScalarSnapshot::Special(2), lock);
            assert!(clear_scalar_ref(&mut spec));
            assert_eq!(spec.lock, 0);
            assert_eq!(spec.scalar_snapshot(), Some(ScalarSnapshot::Special(0)));

            for kind in [STRING, LIST, DICT, BLOB] {
                let mut null_c = Value::from_scalar(ScalarSnapshot::NullContainer(kind), lock);
                assert!(clear_scalar_ref(&mut null_c));
                assert_eq!(null_c.lock, 0);
                assert_eq!(
                    null_c.scalar_snapshot(),
                    Some(ScalarSnapshot::NullContainer(kind))
                );
            }

            for kind in [FUNC, PARTIAL] {
                let mut unsupported = Value::from_scalar(ScalarSnapshot::NullContainer(kind), lock);
                assert!(!clear_scalar_ref(&mut unsupported));
                assert_eq!(unsupported.lock, lock);
            }
        }
    }

    #[test]
    fn a_range_of_a_list_names_the_index_that_is_out_of_range() {
        let mut list = OwnedList::new();
        assert_eq!(list.range_start(0), Err(0));
        assert_eq!(list.range_start(-1), Err(0));
        for n in 0..4 {
            list.append_number(n);
        }
        let starts = [-9, -4, -1, 0, 3, 4].map(|n| list.range_start(n));
        assert_eq!(starts, [Ok(0), Ok(0), Ok(3), Ok(0), Ok(3), Err(4)]);
        let ends = [-9, -4, -1, 0, 2, 9].map(|n| list.range_end(2, n));
        assert_eq!(ends, [Err(-9), Err(0), Ok(3), Err(0), Ok(2), Ok(9)]);
        let found = [-5, -4, 3, 4].map(|n| list.find(n).map(|value| value.get_number(None)));
        assert_eq!(found, [None, Some(0), Some(3), None]);
    }

    #[test]
    fn format_i64_into_covers_extremes_and_truncation() {
        let mut buf = [0u8; 32];
        for (val, expected) in [
            (0i64, &b"0"[..]),
            (42, b"42"),
            (-1, b"-1"),
            (i64::MAX, b"9223372036854775807"),
            (i64::MIN, b"-9223372036854775808"),
        ] {
            let n = format_i64_into(&mut buf, val);
            assert_eq!(n, expected.len());
            assert_eq!(&buf[..n], expected);
            assert_eq!(buf[n], 0);
        }
        let mut tiny = [0xAAu8; 4];
        assert_eq!(format_i64_into(&mut tiny, -12345), 3);
        assert_eq!(&tiny, b"-12\0");
        assert_eq!(format_i64_into(&mut [], 7), 0);
    }

    #[test]
    fn float_conversion_error_covers_all_non_numeric_kinds() {
        assert_eq!(float_conversion_error(NUMBER), None);
        assert_eq!(float_conversion_error(FLOAT), None);
        assert_eq!(float_conversion_error(UNKNOWN), None);
        assert_eq!(
            float_conversion_error(FUNC),
            Some(c"E891: Using a Funcref as a Float")
        );
        assert_eq!(
            float_conversion_error(PARTIAL),
            Some(c"E891: Using a Funcref as a Float")
        );
        assert_eq!(
            float_conversion_error(STRING),
            Some(c"E892: Using a String as a Float")
        );
        assert_eq!(
            float_conversion_error(LIST),
            Some(c"E893: Using a List as a Float")
        );
        assert_eq!(
            float_conversion_error(DICT),
            Some(c"E894: Using a Dictionary as a Float")
        );
        assert_eq!(
            float_conversion_error(BOOL),
            Some(c"E362: Using a boolean value as a Float")
        );
        assert_eq!(
            float_conversion_error(SPECIAL),
            Some(c"E907: Using a special value as a Float")
        );
        assert_eq!(
            float_conversion_error(BLOB),
            Some(c"E975: Using a Blob as a Float")
        );
    }

    #[test]
    fn eval_args_and_value_mut_safe_roundtrip() {
        let storage = [
            Value::from_scalar(ScalarSnapshot::Number(17), 0),
            Value::from_scalar(ScalarSnapshot::Bool(1), 0),
            Value::from_scalar(ScalarSnapshot::Unknown, 0),
            Value::from_scalar(ScalarSnapshot::Number(99), 0),
        ];
        let args = EvalArgs::from_slice(&storage);
        assert_eq!(args.len(), 2);
        assert!(!args.is_empty());
        assert_eq!(
            args.get(0).and_then(ValueRef::scalar_snapshot),
            Some(ScalarSnapshot::Number(17))
        );
        assert_eq!(
            args.get(1).and_then(ValueRef::scalar_snapshot),
            Some(ScalarSnapshot::Bool(1))
        );
        assert!(args.get(2).is_none());

        let empty_raw = [Value::from_scalar(ScalarSnapshot::Unknown, 0)];
        let empty = EvalArgs::from_slice(&empty_raw);
        assert!(empty.is_empty());
        assert!(empty.get(0).is_none());

        let mut ret_val = Value::from_scalar(ScalarSnapshot::Unknown, 0);
        let mut ret = ValueMut::from_value(&mut ret_val);
        ret.set_number(-42);
        assert_eq!(
            ValueRef::from_value(&ret_val).scalar_snapshot(),
            Some(ScalarSnapshot::Number(-42))
        );

        let mut ret = ValueMut::from_value(&mut ret_val);
        ret.set_empty_string();
        assert_eq!(
            ValueRef::from_value(&ret_val).scalar_snapshot(),
            Some(ScalarSnapshot::NullContainer(STRING))
        );
    }

    #[test]
    fn value_default_and_unknown_match() {
        let d = Value::default();
        let u = Value::unknown();
        assert_eq!(d.kind, UNKNOWN);
        assert_eq!(d.lock, 0);
        assert_eq!(d.scalar_snapshot(), Some(ScalarSnapshot::Unknown));
        assert_eq!(u.scalar_snapshot(), Some(ScalarSnapshot::Unknown));
    }

    #[test]
    fn resolve_blob_remove_bounds() {
        assert_eq!(resolve_blob_index(5, 0), Ok(0));
        assert_eq!(resolve_blob_index(5, -1), Ok(4));
        assert_eq!(resolve_blob_index(5, 5), Err(5));
        assert_eq!(resolve_blob_index(5, -6), Err(-1));
        assert_eq!(resolve_blob_index(0, 0), Err(0));

        assert_eq!(resolve_blob_remove_end(5, 1, 3), Ok(3));
        assert_eq!(resolve_blob_remove_end(5, 2, -1), Ok(4));
        assert_eq!(resolve_blob_remove_end(5, 3, 1), Err(1));
        assert_eq!(resolve_blob_remove_end(5, 1, 5), Err(5));
        assert_eq!(resolve_blob_remove_end(5, 1, -6), Err(-1));
    }

    #[test]
    fn bool_or_special_name_and_list_defaults_match_abi() {
        assert_eq!(bool_or_special_name(BOOL, 0), Some(&b"v:false\0"[..]));
        assert_eq!(bool_or_special_name(BOOL, 1), Some(&b"v:true\0"[..]));
        assert_eq!(bool_or_special_name(SPECIAL, 0), Some(&b"v:null\0"[..]));
        assert_eq!(bool_or_special_name(BOOL, 2), None);
        assert_eq!(bool_or_special_name(NUMBER, 0), None);
    }

    #[test]
    fn value_scalar_methods_preserve_invariants() {
        let mut src = Value::from_scalar(ScalarSnapshot::Number(77), 1);
        let mut dst = Value::unknown();
        src.clone_into(&mut dst);
        assert_eq!(dst.lock, 0);
        assert_eq!(dst.scalar_snapshot(), Some(ScalarSnapshot::Number(77)));

        src.set_empty_string();
        assert_eq!(
            src.scalar_snapshot(),
            Some(ScalarSnapshot::NullContainer(STRING))
        );
        src.set_number(-9);
        assert_eq!(src.scalar_snapshot(), Some(ScalarSnapshot::Number(-9)));
    }

    #[test]
    fn number_conversion_error_and_scalar_get_number() {
        assert_eq!(
            number_conversion_error(LIST),
            Some(c"E745: Using a List as a Number")
        );
        assert_eq!(
            number_conversion_error(DICT),
            Some(c"E728: Using a Dictionary as a Number")
        );
        assert_eq!(
            number_conversion_error(FLOAT),
            Some(c"E805: Using a Float as a Number")
        );
        assert_eq!(
            number_conversion_error(BLOB),
            Some(c"E974: Using a Blob as a Number")
        );
        assert_eq!(
            number_conversion_error(FUNC),
            Some(c"E703: Using a Funcref as a Number")
        );
        assert_eq!(
            number_conversion_error(PARTIAL),
            Some(c"E703: Using a Funcref as a Number")
        );
        assert_eq!(number_conversion_error(NUMBER), None);
        assert_eq!(number_conversion_error(STRING), None);
        assert_eq!(number_conversion_error(99), None);

        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Number(-42), 0).get_number(None),
            -42
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Bool(1), 0).get_number(None),
            1
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Bool(0), 0).get_number(None),
            0
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::Special(0), 0).get_number(None),
            0
        );
        assert_eq!(
            Value::from_scalar(ScalarSnapshot::NullContainer(STRING), 0).get_number(None),
            0
        );
    }

    #[test]
    fn string_conversion_error_and_safe_str_bytes() {
        assert_eq!(
            string_conversion_error(UNKNOWN),
            Some(c"E908: Using an invalid value as a String")
        );
        assert_eq!(
            string_conversion_error(LIST),
            Some(c"E730: Using a List as a String")
        );
        assert_eq!(
            string_conversion_error(DICT),
            Some(c"E731: Using a Dictionary as a String")
        );
        assert_eq!(
            string_conversion_error(BLOB),
            Some(c"E976: Using a Blob as a String")
        );
        assert_eq!(string_conversion_error(STRING), None);
        assert_eq!(string_conversion_error(NUMBER), None);

        let mut buf = [0u8; 65];
        let num = Value::from_scalar(ScalarSnapshot::Number(-12345), 0);
        assert_eq!(
            ValueRef::from_value(&num).str_bytes(&mut buf),
            Some(&b"-12345"[..])
        );
        let b_true = Value::from_scalar(ScalarSnapshot::Bool(1), 0);
        assert_eq!(
            ValueRef::from_value(&b_true).str_bytes(&mut buf),
            Some(&b"v:true"[..])
        );
        let b_false = Value::from_scalar(ScalarSnapshot::Bool(0), 0);
        assert_eq!(
            ValueRef::from_value(&b_false).str_bytes(&mut buf),
            Some(&b"v:false"[..])
        );
        let null_val = Value::from_scalar(ScalarSnapshot::Special(0), 0);
        assert_eq!(
            ValueRef::from_value(&null_val).str_bytes(&mut buf),
            Some(&b"v:null"[..])
        );
        let empty_str = Value::from_scalar(ScalarSnapshot::NullContainer(STRING), 0);
        assert_eq!(
            ValueRef::from_value(&empty_str).str_bytes(&mut buf),
            Some(&b""[..])
        );
    }
}
